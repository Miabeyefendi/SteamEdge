//! Realistic Mode per account: the games of a queue stay open and their achievements unlock over the chosen time, from the most common to the rarest, at uneven
//! intervals. The rules are those of src/backend/realistic.js; the planning is steam_core::realistic.
//!
//! Timers are moments checked by the once-a-second step of jobs.rs; a write runs in its own task and nothing is locked across it.

use crate::jobs::{self, Jobs, broadcast};
use crate::{App, data, now_ms};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use steam_core::Error;
use steam_core::achievements::{self, PROTECTED};
use steam_core::engine::{Engine, Owner};
use steam_core::realistic::{self as plan, FAST_GAP_MS, Group, Item, Options, Prepared, Together};
use tauri::{AppHandle, Manager};

const RETRY_MS: u64 = 30_000;
/// a game with nothing left is read again after this long: it can get new achievements
const COMPLETED_RECHECK_MS: u64 = 30 * 24 * 3600 * 1000;
const NOT_CONNECTED: &str = "Bağlı değil.";

/// What comes when the timer of a run is due.
#[derive(Clone, Copy)]
enum Then {
    Unlock,
    Finish(&'static str),
}

struct Ready {
    h: Prepared,
    slot_start: u64,
    slot_ms: u64,
    paced: bool,
}

/// The game (or with the games at the same time, the merged timeline) being worked on.
struct Active {
    app_id: u32,
    title: String,
    queue: Vec<Item>,
    index: usize,
    opened: usize,
    failure: usize,
    start_point: u64,
    finish_time: u64,
    parallel: bool,
}

pub struct Run {
    serial: u64,
    games: Vec<(u32, String)>,
    index: usize,
    ready: HashMap<u32, Ready>,
    options: Options,
    total_goal: usize,
    total_unlocked: usize,
    total_errors: usize,
    average_ms: u64,
    start_point: u64,
    finish_time: u64,
    next_at: Option<u64>,
    then: Then,
    up_next_time: u64,
    groups: Vec<Group>,
    group_index: Option<usize>,
    group_at: Option<u64>,
    playing: Vec<u32>,
    active: Active,
    writing: bool,
    unlocked_now: HashMap<u32, usize>,
    /// the options as the page gave them, for a restart to write down
    option_list: Value,
}

static SERIAL: AtomicU64 = AtomicU64::new(1);

/// The run as a restart writes it down: what is still to be unlocked in each game and the time that is left. Not one the schedule started.
pub fn saved(j: &Jobs, now: u64) -> Option<Value> {
    let r = j.realistic.as_ref().filter(|_| !j.gr_schedule_started)?;
    let a = &r.active;
    let rest = a.queue.get(a.index..).unwrap_or_default();
    let mut games = Vec::new();
    for (i, (app_id, name)) in r.games.iter().enumerate().skip(r.index) {
        // the games at the same time: one merged list, what is left of it is counted per game
        let left = if a.parallel {
            rest.iter().filter(|x| x.app_id == *app_id).count()
        } else if i == r.index {
            rest.len()
        } else {
            r.ready.get(app_id).map_or(0, |g| g.h.queue.len())
        };
        if left > 0 {
            games.push(json!({ "appid": app_id, "name": name.chars().take(120).collect::<String>(), "left": left }));
        }
    }
    games.truncate(64);
    (!games.is_empty())
        .then(|| json!({ "games": games, "remainingMs": r.finish_time.saturating_sub(now).max(60_000), "options": r.option_list }))
}

pub fn running(j: &Jobs) -> bool {
    j.realistic.is_some()
}

/// The games of a run, for the account list and the overview.
pub fn detail(j: &Jobs) -> Option<Value> {
    let r = j.realistic.as_ref()?;
    let names: Vec<String> = if r.active.parallel {
        r.games.iter().filter(|(id, _)| r.playing.is_empty() || r.playing.contains(id)).map(|(_, n)| n.clone()).collect()
    } else {
        vec![r.active.title.clone()]
    };
    Some(json!({ "kind": "realistic", "games": names.iter().take(2).collect::<Vec<_>>(), "more": names.len().saturating_sub(2) }))
}

fn tick(r: &Run) -> Value {
    let a = &r.active;
    let next = a.queue.get(a.index);
    // with the games at the same time the game on screen is the one of the next unlock
    let shown = next.filter(|_| a.parallel);
    json!({
        "runningFlag": true,
        "parallel": a.parallel,
        "playingIds": if a.parallel && r.group_index.is_some() { json!(r.playing) } else { Value::Null },
        "appid": shown.map_or(a.app_id, |x| x.app_id),
        "gameTitle": shown.map_or(a.title.as_str(), |x| x.game_title.as_str()),
        "totalSum": r.total_goal,
        "openedGames": r.total_unlocked,
        "failure": r.total_errors,
        "startPoint": r.start_point,
        "finishTime": r.finish_time,
        "upNext": next.map(|x| x.name.clone()),
        "upNextPct": next.and_then(|x| x.rarity),
        "upNextPos": next.and_then(|x| x.pos),
        "upNextTime": r.up_next_time,
        "gameCount": r.games.len(),
        "gameIndex": r.index,
        "averageIntervalMs": r.average_ms,
    })
}

fn notify(app: &AppHandle, id: &str, extra: Value) {
    let Some(mut payload) = app.state::<App>().with_jobs(id, |j| j.realistic.as_ref().map(tick)) else { return };
    if let (Some(all), Some(more)) = (payload.as_object_mut(), extra.as_object()) {
        all.extend(more.clone());
    }
    broadcast(app, id, "realistic:tick", payload);
}

fn info(state: &App, text: &str) {
    state.log.write(crate::log::Level::Info, text);
}

fn warn(state: &App, text: &str) {
    state.log.write(crate::log::Level::Warn, text);
}

/// When the next unlock comes: the time the model gives, with "Randomised gaps" up to 40% either way so no fixed rhythm forms; never faster than Steam's pace.
fn next_delay(r: &Run, now: u64) -> u64 {
    let a = &r.active;
    let left = a.queue.len().saturating_sub(a.index);
    if left == 0 {
        return 0;
    }
    let goal = (a.start_point + a.queue[a.index].time) as f64;
    let mut gap = goal - now as f64;
    if gap.is_nan() || gap <= 0.0 {
        // the model's time has passed (at the start, after a delay): the rest of the time is divided
        gap = (a.finish_time as f64 - now as f64).max(0.0) / left as f64;
    }
    if r.options.random_interval {
        let deviation = gap * 0.4;
        gap = gap - deviation + rand::random::<f64>() * deviation * 2.0;
    }
    ((gap + 0.5).floor() as u64).max(FAST_GAP_MS)
}

// ---- the steps of a run ----

/// Moves the run of an account: the group whose time has come opens, a due unlock is written.
pub fn step(app: &AppHandle, id: &str, now: u64) {
    let state = app.state::<App>();
    let group_due = state.with_jobs(id, |j| j.realistic.as_ref().is_some_and(|r| r.group_at.is_some_and(|at| now >= at)));
    if group_due {
        play_group(app, id, now);
    }
    let due = state.with_jobs(id, |j| {
        let r = j.realistic.as_mut().filter(|r| !r.writing)?;
        r.next_at.filter(|at| now >= *at)?;
        r.next_at = None;
        Some(r.then)
    });
    match due {
        Some(Then::Finish(cause)) => finish(app, id, cause),
        Some(Then::Unlock) => unlock_step(app, id, now),
        None => {}
    }
}

// The games at the same time play in groups of at most five: the group whose time it is now is open; when the next one's time comes its games take its place.
fn play_group(app: &AppHandle, id: &str, now: u64) {
    let state = app.state::<App>();
    let changed = state.with_jobs(id, |j| {
        let r = j.realistic.as_mut()?;
        r.group_at = None;
        if r.groups.is_empty() {
            return None;
        }
        let elapsed = now.saturating_sub(r.start_point);
        let mut i = 0;
        while i + 1 < r.groups.len() && elapsed >= r.groups[i + 1].start_ms {
            i += 1;
        }
        // the last unlocks of a group can come a few seconds after its time: its games stay open until they are sent
        let next = r.active.queue.get(r.active.index).map(|x| x.app_id);
        if let (Some(gi), Some(next)) = (r.group_index, next)
            && i > gi
            && r.groups[gi].app_ids.contains(&next)
        {
            r.group_at = Some(now + 5000);
            return None;
        }
        let changed = r.group_index != Some(i);
        if changed {
            r.group_index = Some(i);
            r.playing = r.groups[i].app_ids.clone();
        }
        r.group_at = (i + 1 < r.groups.len()).then(|| now + r.groups[i + 1].start_ms.saturating_sub(elapsed).max(1000));
        changed.then(|| (r.playing.clone(), i, r.groups.len()))
    });
    let Some((playing, i, count)) = changed else { return };
    if let Some(engine) = state.session_engine(id) {
        engine.play(Owner::Realistic, &playing);
    }
    if i > 0 {
        let list: Vec<String> = playing.iter().map(u32::to_string).collect();
        info(&state, &format!("[{}] realistic mode: group {}/{count} opened ({})", state.account_label(id), i + 1, list.join(", ")));
    }
    notify(app, id, json!({}));
}

fn unlock_step(app: &AppHandle, id: &str, now: u64) {
    let state = app.state::<App>();
    let Some(engine) = state.session_engine(id) else {
        finish(app, id, "no connection");
        return;
    };
    // While the connection is down an achievement cannot be sent; while a game of the account plays on another device ours are not open, and opening one to
    // write would take that session
    if !engine.connected() || engine.playing_blocked() {
        state.with_jobs(id, |j| {
            if let Some(r) = j.realistic.as_mut() {
                (r.next_at, r.then) = (Some(now + RETRY_MS), Then::Unlock);
            }
        });
        return;
    }
    let goal = state.with_jobs(id, |j| {
        let r = j.realistic.as_mut()?;
        let a = &r.active;
        let title = a.title.clone();
        let found = a.queue.get(a.index).map(|x| {
            let app_id = if x.app_id > 0 { x.app_id } else { a.app_id };
            let game_title = if x.game_title.is_empty() { a.title.clone() } else { x.game_title.clone() };
            (r.serial, app_id, game_title, x.clone(), a.parallel)
        });
        r.writing = found.is_some();
        Some((found, title))
    });
    let Some((goal, title)) = goal else { return };
    let Some((serial, app_id, game_title, item, parallel)) = goal else {
        // this game's achievements are done: the next game of the queue, or the hours until the end with "Keep collecting hours"
        info(&state, &format!("[{}] realistic mode: {title} achievements done", state.account_label(id)));
        notify(app, id, json!({ "achievementsDone": true }));
        if next_game(app, id, now) {
            return;
        }
        let keep = state.with_jobs(id, |j| {
            let r = j.realistic.as_mut()?;
            let keep = r.options.continue_hours && now < r.finish_time;
            if keep {
                (r.next_at, r.then) = (Some(r.finish_time), Then::Finish("time up"));
            }
            Some((keep, now >= r.finish_time))
        });
        if let Some((false, over)) = keep {
            finish(app, id, if over { "time up" } else { "all unlocked" });
        }
        return;
    };
    let app = app.clone();
    let id = id.to_owned();
    tauri::async_runtime::spawn(async move {
        let result = engine.set_achievements(app_id, &[(item.api_name.clone(), true)]).await;
        written(&app, &id, &engine, serial, app_id, &game_title, &item, parallel, result);
    });
}

#[allow(clippy::too_many_arguments)]
fn written(
    app: &AppHandle,
    id: &str,
    engine: &Engine,
    serial: u64,
    app_id: u32,
    game_title: &str,
    item: &Item,
    parallel: bool,
    result: steam_core::Result<usize>,
) {
    let state = app.state::<App>();
    let now = now_ms();
    if !state.with_jobs(id, |j| j.realistic.as_ref().is_some_and(|r| r.serial == serial)) {
        return;
    }
    let label = state.account_label(id);
    match result {
        Ok(_) => {
            let completed = state.with_jobs(id, |j| {
                let r = j.realistic.as_mut()?;
                r.active.opened += 1;
                r.total_unlocked += 1;
                let count = r.unlocked_now.entry(app_id).or_default();
                *count += 1;
                let all = r.ready.get(&app_id).map_or(0, |g| g.h.suitable_total);
                Some(*count >= all)
            });
            if completed == Some(true) {
                game_completed(app, id, app_id, game_title);
            }
            let pct = item.rarity.map_or_else(|| "?".to_owned(), |p| format!("{p:.1}"));
            let place = if parallel { format!(" in {game_title}") } else { String::new() };
            info(&state, &format!("[{label}] realistic mode: unlocked -> {} (%{pct}){place}", item.name));
            broadcast(
                app,
                id,
                "realistic:opened",
                json!({ "appid": app_id, "gameTitle": game_title, "apiName": item.api_name, "name": item.name, "rarityPct": item.rarity }),
            );
            state.with_data(id, |r| {
                if let Some(log) = r.get_mut("achLog").and_then(Value::as_array_mut) {
                    let entry = json!({ "appid": app_id, "game": game_title, "apiName": item.api_name, "name": item.name, "unlock": true, "ts": now });
                    log.insert(0, entry);
                    log.truncate(2000);
                }
            });
            state.log.event(id, "ach.unlock", &format!("app={app_id} api={} by=realistic", item.api_name));
            data::save_soon(app, id);
            if state.active() != id {
                let text = format!("{} · {game_title}", item.name);
                crate::session::add_feed(app, id, json!({ "kind": "card", "title": "Başarım açıldı", "text": text, "status": "Başarılı" }));
            }
        }
        Err(e) => {
            // A write without Steam's answer (the connection dropped under it, a timeout) is not a refusal: the same achievement goes again, at most three times;
            // while the connection is down it waits for it and that is not a try. A refusal (an EResult, a protected achievement) is final.
            let refused = matches!(e, Error::Steam(_) | Error::Said(PROTECTED));
            let down = !engine.connected();
            let why = crate::achievements::explain_write(&state, &e);
            if !refused {
                let again = state.with_jobs(id, |j| {
                    let r = j.realistic.as_mut()?;
                    let x = r.active.queue.get_mut(r.active.index)?;
                    if !down {
                        x.retries += 1;
                    }
                    let again = down || x.retries < 3;
                    if again {
                        r.writing = false;
                        (r.next_at, r.then) = (Some(now + RETRY_MS), Then::Unlock);
                    }
                    Some(again)
                });
                if again == Some(true) {
                    warn(&state, &format!("[{label}] realistic mode: no answer for {} ({why}), sent again in 30 s", item.name));
                    return;
                }
            }
            state.with_jobs(id, |j| {
                if let Some(r) = j.realistic.as_mut() {
                    r.active.failure += 1;
                    r.total_errors += 1;
                }
            });
            warn(&state, &format!("[{label}] realistic mode: could not unlock -> {}: {why}", item.name));
        }
    }
    // the time is up: what was planned up to the end still goes, a few seconds apart; only what is later than that is left and reported
    let over = state.with_jobs(id, |j| {
        let r = j.realistic.as_mut().filter(|r| r.serial == serial)?;
        r.writing = false;
        r.active.index += 1;
        let a = &r.active;
        let due_at_end = a.queue[a.index.min(a.queue.len())..].iter().filter(|x| a.start_point + x.time <= r.finish_time).count() as u64;
        if now >= r.finish_time + due_at_end * 3000 + 5000 && a.index < a.queue.len() {
            return Some(Some(a.queue.len() - a.index));
        }
        let delay = next_delay(r, now);
        r.up_next_time = now + delay;
        (r.next_at, r.then) = (Some(now + delay), Then::Unlock);
        Some(None)
    });
    match over {
        Some(Some(left)) => finish(app, id, &format!("time up, {left} not unlocked")),
        Some(None) => notify(app, id, json!({})),
        None => {}
    }
}

// The next game of the queue (one after the other only, with "Start the queue automatically" on). The time left is divided by the achievements left.
fn next_game(app: &AppHandle, id: &str, now: u64) -> bool {
    let state = app.state::<App>();
    let moved = state.with_jobs(id, |j| {
        let r = j.realistic.as_mut()?;
        if r.active.parallel || !r.options.auto_order {
            return None;
        }
        let mut skipped = Vec::new();
        while r.index + 1 < r.games.len() {
            r.index += 1;
            let (app_id, name) = r.games[r.index].clone();
            let left_time = r.finish_time.saturating_sub(now);
            if left_time <= 5000 {
                return Some((skipped, None));
            }
            let Some(ready) = r.ready.get(&app_id) else { continue };
            // this page only unlocks achievements; boosting hours is the Hour Booster's job
            if ready.h.queue.is_empty() {
                skipped.push(name);
                continue;
            }
            let remaining: usize = r.games[r.index..].iter().map(|(g, _)| r.ready.get(g).map_or(0, |x| x.h.queue.len()).max(1)).sum();
            let this = ready.h.queue.len().max(1);
            let share = ((left_time as f64 * (this as f64 / remaining as f64)) + 0.5).floor().max(60_000.0) as u64;
            let mut queue = ready.h.queue.clone();
            let accumulation = plan::accumulation(app_id, &ready.h, &r.options);
            plan::place_times(&mut queue, share as f64, r.options.model, accumulation, &plan::timing(app_id, &r.options));
            let count = queue.len();
            r.active = Active {
                app_id,
                title: name.clone(),
                queue,
                index: 0,
                opened: 0,
                failure: 0,
                start_point: now,
                finish_time: now + share,
                parallel: false,
            };
            let delay = next_delay(r, now);
            r.up_next_time = now + delay;
            (r.next_at, r.then) = (Some(now + delay), Then::Unlock);
            return Some((skipped, Some((app_id, name, count, share))));
        }
        Some((skipped, None))
    });
    let Some((skipped, moved)) = moved else { return false };
    for name in skipped {
        info(&state, &format!("realistic mode: {name} skipped (no achievement to unlock)"));
    }
    let Some((app_id, name, count, share)) = moved else { return false };
    if let Some(engine) = state.session_engine(id) {
        engine.play(Owner::Realistic, &[app_id]);
    }
    let minutes = share as f64 / 60_000.0;
    info(&state, &format!("[{}] realistic mode: next {name} ({count} achievements, {minutes:.0} min)", state.account_label(id)));
    notify(app, id, json!({ "gameChanged": true }));
    true
}

/// The end reason, as the page shows it (translated there; the key is the Turkish text).
fn reason_text(cause: &str) -> String {
    if let Some(left) = cause.strip_prefix("time up, ").and_then(|r| r.strip_suffix(" not unlocked")) {
        return "Süre doldu, # başarım açılmadı".replace('#', left);
    }
    match cause {
        "time up" => "Süre doldu",
        "all unlocked" => "Tüm başarımlar açıldı",
        "user stopped" => "Durduruldu",
        "no connection" => "Steam bağlantısı yok",
        "schedule" => "Zamanlayıcı aralığı bitti",
        other => other,
    }
    .to_owned()
}

pub fn finish(app: &AppHandle, id: &str, cause: &str) {
    let state = app.state::<App>();
    let Some(run) = state.with_jobs(id, |j| j.realistic.take()) else { return };
    let reason = reason_text(cause);
    if let Some(engine) = state.session_engine(id) {
        engine.play(Owner::Realistic, &[]);
    }
    info(&state, &format!("[{}] realistic mode done: {cause} ({}/{})", state.account_label(id), run.total_unlocked, run.total_goal));
    broadcast(
        app,
        id,
        "realistic:tick",
        json!({ "runningFlag": false, "isFinished": true, "openedGames": run.total_unlocked, "failure": run.total_errors, "totalSum": run.total_goal, "cause": reason }),
    );
    if state.active() != id {
        let failed = run.total_errors > 0;
        let text = format!("{reason} · {} / {}", run.total_unlocked, run.total_goal);
        crate::session::add_feed(
            app,
            id,
            json!({ "kind": if failed { "error" } else { "card" }, "title": "Gerçekçi Mod", "text": text, "status": if failed { "Hata" } else { "Başarılı" } }),
        );
    }
    jobs::resume_farm(app, id, false);
}

/// A new engine knows nothing of the games: those of the run are given again.
pub fn games_again(app: &AppHandle, id: &str) {
    let state = app.state::<App>();
    let Some(engine) = state.session_engine(id) else { return };
    let open = state.with_jobs(id, |j| {
        let r = j.realistic.as_ref()?;
        Some(if r.active.parallel { r.playing.clone() } else { vec![r.active.app_id] })
    });
    if let Some(ids) = open.filter(|o| !o.is_empty()) {
        engine.play(Owner::Realistic, &ids);
    }
}

// ---- the games with nothing to unlock ----

/// A game with nothing left to unlock leaves the account's queue, the saved one and the page's.
fn game_completed(app: &AppHandle, id: &str, app_id: u32, title: &str) {
    let state = app.state::<App>();
    mark_completed(app, id, app_id);
    let queue = state.with_data(id, |r| {
        let list = r.get("grQueue").and_then(Value::as_array).cloned().unwrap_or_default();
        let kept: Vec<Value> = list.iter().filter(|v| number_of(v) != Some(app_id)).cloned().collect();
        if kept.len() == list.len() {
            return None;
        }
        r.insert("grQueue".into(), kept.clone().into());
        Some(kept)
    });
    let Some(queue) = queue else { return };
    data::save_soon(app, id);
    info(&state, &format!("[{}] realistic mode: {title} has nothing left to unlock, taken out of the queue", state.account_label(id)));
    let feed = json!({ "kind": "card", "title": "Tamamlandı, sıradan çıkarıldı", "text": title, "status": "Başarılı" });
    crate::session::account_event(
        app,
        id,
        json!({ "typeName": "realisticGameDone", "appid": app_id, "displayName": title, "feedEntry": feed }),
    );
    broadcast(app, id, "realistic:queue", json!({ "grQueue": queue, "completed": app_id }));
}

fn number_of(v: &Value) -> Option<u32> {
    let n = v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())?;
    (n >= 1.0 && n.fract() == 0.0 && n <= f64::from(u32::MAX)).then_some(n as u32)
}

fn mark_completed(app: &AppHandle, id: &str, app_id: u32) {
    let added = app.state::<App>().with_data(id, |r| {
        if !r.get("grCompleted").is_some_and(Value::is_object) {
            r.insert("grCompleted".into(), json!({}));
        }
        let all = r.get_mut("grCompleted").and_then(Value::as_object_mut).expect("just made");
        let key = app_id.to_string();
        if all.get(&key).is_some_and(|v| !v.is_null() && v != 0) {
            return false;
        }
        all.insert(key, now_ms().into());
        true
    });
    if added {
        data::save_soon(app, id);
    }
}

fn completed_of(state: &App, id: &str) -> Vec<u32> {
    let now = now_ms();
    state.with_data(id, |r| {
        r.get("grCompleted")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter(|(_, at)| now.saturating_sub(at.as_u64().unwrap_or(0)) < COMPLETED_RECHECK_MS)
            .filter_map(|(k, _)| k.parse().ok())
            .collect()
    })
}

// A game found to have no achievements never shows in this page's list again. By game, not by account: achievements belong to the game. Only the schema
// request tells the truth (the library's flag is not reliable), and that takes seconds, so the answer is kept on disk.
struct NoAchievements {
    file: PathBuf,
    ids: HashSet<u32>,
}

static NO_ACHIEVEMENTS: Mutex<Option<NoAchievements>> = Mutex::new(None);

/// Reads the kept lists from the cache folder.
pub fn setup(state: &App) {
    achievements::set_rarity_file(state.storage.cache("achievement-rarity.json"));
    let file = state.storage.cache("no-achievements.json");
    let read: Option<Value> = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let ids = read.as_ref().and_then(|r| r["appids"].as_array()).into_iter().flatten().filter_map(number_of).collect();
    *NO_ACHIEVEMENTS.lock().unwrap() = Some(NoAchievements { file, ids });
}

fn with_no_achievements<R>(work: impl FnOnce(&mut NoAchievements) -> R) -> Option<R> {
    NO_ACHIEVEMENTS.lock().unwrap().as_mut().map(work)
}

fn save_no_achievements(n: &NoAchievements) {
    let mut ids: Vec<u32> = n.ids.iter().copied().collect();
    ids.sort_unstable();
    let tmp = n.file.with_extension("json.tmp");
    if std::fs::write(&tmp, json!({ "appids": ids, "upToDate": now_ms() }).to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, &n.file);
    }
}

fn mark_no_achievements(state: &App, app_id: u32) {
    let added = with_no_achievements(|n| {
        let added = app_id > 0 && n.ids.insert(app_id);
        if added {
            save_no_achievements(n);
        }
        added
    });
    if added == Some(true) {
        info(state, &format!("realistic mode: {app_id} marked as having no achievements, dropped from the list"));
    }
}

// ---- preparing and starting ----

// The library list of the account gives the name; the achievement schema does not.
fn owned_name(state: &App, id: &str, app_id: u32) -> Option<String> {
    state.with_data(id, |r| {
        let owned = r.get("lists").and_then(|l| l.get("owned")).and_then(Value::as_array)?;
        let game = owned.iter().find(|g| number_of(&g["appid"]) == Some(app_id))?;
        game["name"].as_str().filter(|n| !n.is_empty()).map(str::to_owned)
    })
}

/// A game read for a run, or why it cannot run.
enum Read {
    Ready(Prepared),
    NoAchievements,
}

async fn read_game(state: &App, id: &str, engine: &Engine, app_id: u32, pick: &Options) -> steam_core::Result<Read> {
    let Some(list) = engine.achievements(app_id, false).await? else {
        mark_no_achievements(state, app_id);
        return Ok(Read::NoAchievements);
    };
    if !list.rarity_ok {
        warn(
            state,
            &format!(
                "realistic mode: the rarity percentages of {app_id} could not be read, the order is a guess (hidden achievements last)"
            ),
        );
    }
    let title = owned_name(state, id, app_id).unwrap_or_else(|| format!("App {app_id}"));
    Ok(Read::Ready(plan::prepare(&list.achievements, list.rarity_ok, title, pick.ultra_rare_skip, 0)))
}

/// Every game of a queue, read and planned together: the duration and each game's share depend on all of them.
async fn prepare_all(
    state: &App,
    id: &str,
    engine: &Engine,
    listing: &[u32],
    pick: &Options,
    given_ms: f64,
    auto_allowed: bool,
) -> steam_core::Result<(plan::Plan, Vec<(u32, Prepared)>, HashSet<u32>)> {
    let mut entries = Vec::new();
    let mut dropped = HashSet::new();
    for app_id in listing {
        match read_game(state, id, engine, *app_id, pick).await? {
            Read::Ready(h) => entries.push((*app_id, h)),
            Read::NoAchievements => drop(dropped.insert(*app_id)),
        }
    }
    let refs: Vec<(u32, &Prepared)> = entries.iter().map(|(a, h)| (*a, h)).collect();
    let planned = plan::plan_games(&refs, pick, given_ms, auto_allowed);
    Ok((planned, entries, dropped))
}

fn span_of(arg: &Value) -> f64 {
    let given = arg["spanMs"].as_f64().filter(|v| *v > 0.0);
    let hours = arg["hours"].as_f64().filter(|v| *v > 0.0).unwrap_or(1.0).max(1.0);
    given.unwrap_or(hours * plan::HOUR).max(60_000.0)
}

fn together(r: &HashMap<u32, Ready>, games: &[(u32, String)], pick: &Options) -> Vec<Together> {
    games
        .iter()
        .filter_map(|(app_id, name)| {
            let g = r.get(app_id)?;
            Some(Together {
                app_id: *app_id,
                game_title: name.clone(),
                queue: g.h.queue.clone(),
                slot_start: g.slot_start,
                slot_ms: g.slot_ms,
                paced: g.paced,
                accumulation: plan::accumulation(*app_id, &g.h, pick),
                timing: plan::timing(*app_id, pick),
            })
        })
        .collect()
}

/// Starts a run. `from_schedule`: the schedule (or a resume) started it; it keeps the span it was given and is not remembered as the last run.
pub async fn start_for(app: &AppHandle, id: &str, arg: &Value, from_schedule: bool) -> Value {
    let state = app.state::<App>();
    let Some(engine) = state.engine(id) else { return json!({ "ok": false, "error": NOT_CONNECTED }) };
    if state.with_jobs(id, |j| running(j)) {
        return json!({ "ok": false, "error": "Zaten çalışıyor." });
    }
    let mut pick = Options::from_json(&arg["optionList"]);
    let given = span_of(arg);
    let mut listing: Vec<u32> = arg["gameEntries"].as_array().into_iter().flatten().filter_map(number_of).collect();
    if arg["gameEntries"].as_array().is_none_or(Vec::is_empty) {
        listing = number_of(&arg["appid"]).into_iter().collect();
    }
    if listing.is_empty() {
        return json!({ "ok": false, "error": "Oyun seçilmedi." });
    }
    // all games are read first: the time can only be shared once every game's count is known, and an error shows before the first game starts
    let (planned, entries, _) = match prepare_all(&state, id, &engine, &listing, &pick, given, !from_schedule).await {
        Ok(p) => p,
        Err(e) => return json!({ "ok": false, "error": state.explain(&e) }),
    };
    let duration = planned.span_ms;
    pick.auto_span_applied = planned.auto || pick.auto_span_applied;
    let mut ready: HashMap<u32, Ready> = HashMap::new();
    let mut game_list = Vec::new();
    for g in &planned.games {
        let h = &entries[g.entry].1;
        game_list.push((g.app_id, h.game_title.clone()));
        let h = Prepared { queue: g.queue.clone(), ..h.clone() };
        ready.insert(g.app_id, Ready { h, slot_start: g.slot_start, slot_ms: g.slot_ms, paced: g.paced });
    }
    if game_list.is_empty() {
        return json!({ "ok": false, "error": "Seçilen oyunların başarım şeması okunamadı." });
    }
    // a game with no locked achievement left does not run, and leaves the saved queue too
    for (app_id, name) in &game_list {
        if ready[app_id].h.suitable_total == 0 {
            game_completed(app, id, *app_id, name);
        }
    }
    let will_run: Vec<(u32, String)> = game_list.into_iter().filter(|(a, _)| !ready[a].h.queue.is_empty()).collect();
    if will_run.is_empty() {
        return json!({ "ok": false, "error": "Seçilen oyunlarda açılabilecek kilitli başarım yok." });
    }
    let total_goal: usize = will_run.iter().map(|(a, _)| ready[a].h.queue.len()).sum();
    let total_count: usize = will_run.iter().map(|(a, _)| ready[a].h.queue.len().max(1)).sum();
    // another start came in while the games were read
    if state.with_jobs(id, |j| running(j)) {
        return json!({ "ok": false, "error": "Zaten çalışıyor." });
    }
    // card farming writes the same game list; with the setting on it waits
    if state.setting_for(id, "pauseFarmOnBoost") == true {
        jobs::delay_farm(app, id, "realistic mode");
    }
    let (first_id, first_name) = will_run[0].clone();
    let parallel = planned.parallel && will_run.len() > 1;
    let groups: Vec<Group> = if parallel {
        planned
            .groups
            .iter()
            .map(|g| Group { app_ids: g.app_ids.iter().copied().filter(|a| will_run.iter().any(|(w, _)| w == a)).collect(), ..g.clone() })
            .filter(|g| !g.app_ids.is_empty())
            .collect()
    } else {
        Vec::new()
    };
    let first = &ready[&first_id];
    let first_share = if parallel {
        duration
    } else {
        ((duration as f64 * (first.h.queue.len().max(1) as f64 / total_count as f64)) + 0.5).floor().max(60_000.0) as u64
    };
    let queue = if parallel {
        plan::merge_parallel(together(&ready, &will_run, &pick), duration, pick.model)
    } else {
        let mut q = first.h.queue.clone();
        plan::place_times(
            &mut q,
            first_share as f64,
            pick.model,
            plan::accumulation(first_id, &first.h, &pick),
            &plan::timing(first_id, &pick),
        );
        q
    };
    let now = now_ms();
    if !parallel {
        engine.play(Owner::Realistic, &[first_id]);
    }
    // the average gap is measured on the times really placed (a finished game ends its unlocks early), as the preview does
    let placed_end = queue.iter().map(|x| x.time).max().unwrap_or(0);
    let average_ms = if total_goal > 0 && first_share > 0 {
        ((duration as f64 * (placed_end as f64 / first_share as f64).min(1.0) / total_goal as f64) + 0.5).floor() as u64
    } else {
        0
    };
    let model = pick.model;
    let mut run = Run {
        serial: SERIAL.fetch_add(1, Ordering::Relaxed),
        games: will_run.clone(),
        index: 0,
        ready,
        options: pick,
        total_goal,
        total_unlocked: 0,
        total_errors: 0,
        average_ms,
        start_point: now,
        finish_time: now + duration,
        next_at: None,
        then: Then::Unlock,
        up_next_time: 0,
        groups,
        group_index: None,
        group_at: None,
        playing: Vec::new(),
        active: Active {
            app_id: first_id,
            title: first_name.clone(),
            queue,
            index: 0,
            opened: 0,
            failure: 0,
            start_point: now,
            finish_time: now + first_share,
            parallel,
        },
        writing: false,
        unlocked_now: HashMap::new(),
        option_list: if arg["optionList"].is_object() { arg["optionList"].clone() } else { json!({}) },
    };
    // the first unlock is not at once: an achievement the moment a game opens is not realistic
    let initial = if run.active.queue.is_empty() { run.active.finish_time.saturating_sub(now) } else { next_delay(&run, now) };
    run.up_next_time = now + initial;
    run.next_at = Some(now + initial);
    let rarity_missing = entries.iter().any(|(_, h)| h.rarity_missing);
    state.with_jobs(id, |j| j.realistic = Some(run));
    play_group(app, id, now);
    // what the schedule repeats: the last start made by hand
    if !from_schedule {
        let options = if arg["optionList"].is_null() { Value::Null } else { arg["optionList"].clone() };
        state.with_data(id, |r| {
            r.insert("grLastRun".into(), json!({ "gameEntries": listing, "spanMs": duration, "optionList": options }));
        });
        data::save_soon(app, id);
    }
    info(
        &state,
        &format!(
            "[{}] realistic mode started: {} games, {total_goal} achievements, {:.2} hours, model={}",
            state.account_label(id),
            will_run.len(),
            duration as f64 / plan::HOUR,
            model.name()
        ),
    );
    notify(app, id, json!({}));
    json!({ "ok": true, "totalSum": total_goal, "gameCount": will_run.len(), "gameTitle": first_name, "rarityMissing": rarity_missing })
}

// ---- the page ----

/// The preview: how many achievements, in what order, at which minute. The first game's list comes back; its share and the automatic duration depend on the
/// whole queue.
async fn preview(app: &AppHandle, id: &str, arg: &Value) -> Value {
    let state = app.state::<App>();
    let Some(engine) = state.engine(id) else { return json!({ "ok": false, "error": NOT_CONNECTED }) };
    let Some(app_id) = number_of(&arg["appid"]) else { return json!({ "ok": false, "error": "Plan alınamadı" }) };
    let mut pick = Options::from_json(&arg["optionList"]);
    let given = span_of(arg);
    let mut queue_ids: Vec<u32> = arg["queueIds"].as_array().into_iter().flatten().filter_map(number_of).collect();
    if !queue_ids.contains(&app_id) {
        queue_ids.insert(0, app_id);
    }
    let (built, entries, dropped) = match prepare_all(&state, id, &engine, &queue_ids, &pick, given, true).await {
        Ok(p) => p,
        Err(e) => return json!({ "ok": false, "error": state.explain(&e) }),
    };
    // a game of the queue with nothing left to unlock leaves it now, not only when a run starts
    for g in built.games.iter().filter(|g| entries[g.entry].1.suitable_total == 0) {
        game_completed(app, id, g.app_id, &entries[g.entry].1.game_title);
    }
    let Some(head) = built.games.iter().find(|g| g.app_id == app_id) else {
        return if dropped.contains(&app_id) {
            json!({ "ok": false, "noAchievements": true, "error": "Bu oyunun başarımı yok.", "gameTitle": Value::Null })
        } else {
            json!({ "ok": false, "error": "Plan alınamadı" })
        };
    };
    pick.auto_span_applied = built.auto;
    let h = &entries[head.entry].1;
    let total_count: usize = built.games.iter().map(|g| g.queue.len().max(1)).sum();
    let share = ((built.span_ms as f64 * (head.queue.len().max(1) as f64 / total_count as f64)) + 0.5).floor().max(60_000.0);
    let accumulation = plan::accumulation(app_id, h, &pick);
    let timing = plan::timing(app_id, &pick);
    let mut head_queue = head.queue.clone();
    plan::place_times(&mut head_queue, share, pick.model, accumulation, &timing);
    // the games at the same time: the merged timeline of all of them over the whole run, the one the engine runs
    let with_queue: Vec<&plan::Planned> = built.games.iter().filter(|g| !g.queue.is_empty()).collect();
    let merged = (built.parallel && with_queue.len() > 1).then(|| {
        let ready: HashMap<u32, Ready> = with_queue
            .iter()
            .map(|g| {
                let h = Prepared { queue: g.queue.clone(), ..entries[g.entry].1.clone() };
                (g.app_id, Ready { h, slot_start: g.slot_start, slot_ms: g.slot_ms, paced: g.paced })
            })
            .collect();
        let games: Vec<(u32, String)> = with_queue.iter().map(|g| (g.app_id, entries[g.entry].1.game_title.clone())).collect();
        plan::merge_parallel(together(&ready, &games, &pick), built.span_ms, pick.model)
    });
    let parallel = merged.is_some();
    let shown = merged.unwrap_or(head_queue);
    let shown_share = if parallel { built.span_ms as f64 } else { share };
    let window = shown.iter().map(|x| x.time).max().unwrap_or(0);
    let first = shown.iter().map(|x| x.time).min().unwrap_or(0);
    let per_game = parallel.then(|| {
        built
            .games
            .iter()
            .map(|g| {
                let e = &entries[g.entry].1;
                let figures = json!({
                    "appid": g.app_id, "gameTitle": e.game_title, "suitableTotal": e.suitable_total, "totalAchievements": e.total,
                    "unlockedState": e.unlocked, "protectedFlag": e.protected, "ultraSkipped": e.ultra_skipped, "rarityMissing": e.rarity_missing,
                    "accumulation": plan::accumulation(g.app_id, e, &pick).min(g.queue.len() as f64), "finishedFlag": plan::timing(g.app_id, &pick).finished,
                });
                (g.app_id.to_string(), figures)
            })
            .collect::<serde_json::Map<String, Value>>()
    });
    let list: Vec<Value> = shown
        .iter()
        .map(|a| {
            json!({ "name": a.name, "rarityPct": a.rarity, "pos": a.pos, "timeValue": a.time,
                    "gameTitle": if a.game_title.is_empty() { Value::Null } else { a.game_title.clone().into() },
                    "appid": if a.app_id == 0 { Value::Null } else { a.app_id.into() } })
        })
        .collect();
    json!({
        "ok": true,
        "parallel": parallel,
        "suitableQueue": built.games.iter().map(|g| entries[g.entry].1.suitable_total).sum::<usize>(),
        "firstUnlockMs": first,
        "unlockWindowMs": window,
        "unlockRatio": if shown_share > 0.0 { (window as f64 / shown_share).min(1.0) } else { 1.0 },
        "finishedFlag": timing.finished,
        "accumulation": accumulation.min(head.queue.len() as f64),
        "appid": app_id,
        "gameTitle": h.game_title,
        "totalSum": shown.len(),
        "suitableTotal": h.suitable_total,
        "totalAchievements": h.total,
        "unlockedState": h.unlocked,
        "protectedFlag": h.protected,
        "ultraSkipped": h.ultra_skipped,
        "rarityMissing": h.rarity_missing,
        "spanMs": built.span_ms,
        "autoSpan": built.auto,
        "queueTotal": built.games.iter().map(|g| g.queue.len()).sum::<usize>(),
        "model": pick.model.name(),
        "averageIntervalMs": if shown.is_empty() { 0 } else { ((window as f64 / shown.len() as f64) + 0.5).floor() as u64 },
        "perGame": per_game,
        "queueList": list,
    })
}

static CHECKING: AtomicBool = AtomicBool::new(false);

// The games the search shows that were never read: their achievements are read and the finished ones remembered, so the list drops them. At most 40 at a time.
async fn check_completed(app: &AppHandle, id: &str, arg: &Value) -> Value {
    let state = app.state::<App>();
    let Some(engine) = state.engine(id).filter(|_| !id.is_empty()) else { return json!({ "ok": false, "error": NOT_CONNECTED }) };
    if CHECKING.swap(true, Ordering::SeqCst) {
        return json!({ "ok": false, "busy": true });
    }
    let known: HashSet<u32> = completed_of(&state, id).into_iter().collect();
    let mut finished = Vec::new();
    let ids: Vec<u32> = arg.as_array().into_iter().flatten().filter_map(number_of).filter(|a| !known.contains(a)).take(40).collect();
    for app_id in ids {
        if state.active() != id {
            break;
        }
        if let Ok(Some(list)) = engine.achievements(app_id, false).await
            && !list.achievements.is_empty()
            && !list.achievements.iter().any(|a| !a.achieved && !a.protected)
        {
            mark_completed(app, id, app_id);
            finished.push(app_id);
        }
    }
    CHECKING.store(false, Ordering::SeqCst);
    json!({ "ok": true, "completed": finished })
}

pub async fn answer(app: &AppHandle, channel: &str, arg: &Value) -> Option<Value> {
    let state = app.state::<App>();
    let id = state.active();
    Some(match channel {
        "realistic:plan" => preview(app, &id, arg).await,
        "realistic:start" => start_for(app, &id, arg, false).await,
        "realistic:stop" => {
            if state.with_jobs(&id, |j| running(j)) {
                finish(app, &id, "user stopped");
            }
            Value::Null
        }
        "realistic:noAchievementsList" => {
            let mut ids = with_no_achievements(|n| n.ids.iter().copied().collect::<Vec<u32>>()).unwrap_or_default();
            ids.sort_unstable();
            json!({ "ok": true, "appids": ids })
        }
        "realistic:completedList" => {
            let ids = if id.is_empty() { Vec::new() } else { completed_of(&state, &id) };
            json!({ "ok": true, "appids": ids })
        }
        "realistic:checkCompleted" => check_completed(app, &id, arg).await,
        "realistic:noAchievementsClear" => {
            let deleted = with_no_achievements(|n| {
                let count = n.ids.len();
                n.ids.clear();
                save_no_achievements(n);
                count
            })
            .unwrap_or(0);
            info(&state, &format!("realistic mode: the no-achievement list was cleared ({deleted} games)"));
            json!({ "ok": true, "deleted": deleted })
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasons_as_the_page_reads_them() {
        assert_eq!(reason_text("time up, 4 not unlocked"), "Süre doldu, 4 başarım açılmadı");
        assert_eq!(reason_text("schedule"), "Zamanlayıcı aralığı bitti");
        assert_eq!(reason_text("odd"), "odd");
    }

    #[test]
    fn numbers_of_the_page() {
        assert_eq!(
            (number_of(&json!(440)), number_of(&json!("570")), number_of(&json!(0)), number_of(&json!(1.5))),
            (Some(440), Some(570), None, None)
        );
    }
}
