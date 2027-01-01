//! What runs per account: its card farm, what the pages are told about it, the statistics it earns and keeping the computer awake.
//! The rules are those of src/backend/accountjobs.js and cardfarm.js.
//!
//! One task moves every farm once a second. Nothing here is locked across an await.

use crate::host::{AppHandle, Manager};
use crate::{App, data, emit, hours, now_ms, realistic};
use chrono::Local;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;
use steam_core::engine::Owner;
use steam_core::farm::{Cause, Farm, Game, Mode, Options, Out, Place, Tick};

const CARD_WATCH_MS: u64 = 3 * 60_000;
const ACHIEVEMENT_CHECK_MS: u64 = 60_000;
const STATS_EVERY_MS: u64 = 30_000;
/// A pause shorter than this does not end an uninterrupted run.
const SHORT_BREAK_MS: u64 = 60_000;
/// A job stops for this long when one of its settings changes, then goes on with the new one.
pub const SETTING_PAUSE_MS: u64 = 5000;
const CARD_SETTINGS: [&str; 6] =
    ["cardMaxGames", "farmMaxMinutes", "autoNextGame", "fastMinPlaytimeMin", "fastRotateMinSec", "fastRotateMaxSec"];
const CHANNELS: [&str; 5] = ["farm:tick", "boost:tick", "hoursFarm:tick", "boost:sync", "realistic:tick"];

/// A farm that waits: for a setting, for the connection, for hour boosting.
#[derive(Clone)]
pub struct Waiting {
    mode: Mode,
    games: Vec<Game>,
    duration_ms: u64,
    place: Place,
}

#[derive(Default)]
struct Watch {
    leftover: HashMap<u32, u32>,
    names: HashMap<u32, String>,
    session_dropped: u32,
    next_read: u64,
    reading: bool,
    last_achievement: u64,
    achievement_wait: u64,
    next_achievement: u64,
    unlocking: bool,
}

#[derive(Default)]
pub struct Jobs {
    farm: Option<Farm>,
    watch: Option<Watch>,
    pub waiting: Option<Waiting>,
    /// Counts the starts and stops of the page: a stop pressed while the badge page is read wins
    starts: u64,
    setting_pause: Option<u64>,
    last_play: Vec<u32>,
    last: HashMap<&'static str, Value>,
    was_running: bool,
    last_detail: String,
    last_kinds: Vec<&'static str>,
    finished: Option<Value>,
    run_from: Option<u64>,
    run_until: Option<u64>,
    earned_ms: u64,
    stats_at: u64,
    refundable: Option<(u64, HashSet<u32>)>,
    pub(crate) boost: Option<hours::Boost>,
    pub(crate) hours: Option<Farm>,
    pub(crate) boost_wait: Option<(u64, hours::Request)>,
    pub(crate) boost_play: Vec<u32>,
    pub(crate) sequential_play: Vec<u32>,
    boost_earned_ms: u64,
    pub(crate) realistic: Option<realistic::Run>,
    /// The schedule started this farm: it stops it when its range closes, and a restart does not write it down
    pub(crate) schedule_started: bool,
    pub(crate) schedule_key: Option<String>,
    pub(crate) schedule_busy: bool,
    pub(crate) gr_schedule_started: bool,
    pub(crate) gr_schedule_key: Option<String>,
    pub(crate) gr_schedule_busy: bool,
}

impl Jobs {
    pub fn farm_running(&self) -> bool {
        self.farm.as_ref().is_some_and(|f| f.running)
    }

    pub fn running(&self) -> bool {
        self.farm_running() || hours::running(self) || realistic::running(self)
    }

    pub fn kinds(&self) -> Vec<&'static str> {
        let mut kinds = Vec::new();
        if self.farm_running() {
            kinds.push("card");
        }
        if hours::running(self) {
            kinds.push("hours");
        }
        if realistic::running(self) {
            kinds.push("realistic");
        }
        kinds
    }

    /// What runs, with its games, for the account list: [{ kind, games: [names], more }].
    pub fn detail(&self) -> Value {
        let mut out = Vec::new();
        if let Some(farm) = self.farm.as_ref().filter(|f| f.running) {
            let game = farm.games.iter().find(|g| Some(g.app_id) == farm.current).or_else(|| farm.games.first());
            let names: Vec<String> =
                game.map(|g| if g.name.is_empty() { format!("App {}", g.app_id) } else { g.name.clone() }).into_iter().collect();
            out.push(json!({ "kind": "card", "games": names, "more": 0 }));
        }
        out.extend(hours::detail(self));
        out.extend(realistic::detail(self));
        out.into()
    }

    pub fn finished(&self) -> Value {
        self.finished.clone().unwrap_or(Value::Null)
    }
}

pub type AllJobs = Mutex<HashMap<String, Jobs>>;

impl App {
    pub fn with_jobs<R>(&self, id: &str, work: impl FnOnce(&mut Jobs) -> R) -> R {
        work(self.jobs.lock().unwrap().entry(id.to_owned()).or_default())
    }

    pub fn any_job_running(&self) -> bool {
        self.jobs.lock().unwrap().values().any(Jobs::running)
    }
}

pub(crate) fn number(app: &App, id: &str, key: &str) -> f64 {
    let value = app.setting_for(id, key);
    value.as_f64().or_else(|| value.as_str()?.trim().parse().ok()).unwrap_or(0.0)
}

fn card_options(app: &App, id: &str) -> Options {
    let defaults = Options::default();
    let or = |n: f64, default: u64| if n > 0.0 { n as u64 } else { default };
    Options {
        auto_next: app.setting_for(id, "autoNextGame") != false,
        max_games: or(number(app, id, "cardMaxGames"), 32) as usize,
        min_playtime_min: if app.setting_for(id, "fastMinPlaytimeMin").is_null() {
            120
        } else {
            number(app, id, "fastMinPlaytimeMin").max(0.0) as u32
        },
        rotate_min_ms: or(number(app, id, "fastRotateMinSec"), 10) * 1000,
        rotate_max_ms: or(number(app, id, "fastRotateMaxSec"), 15) * 1000,
        ..defaults
    }
}

// ---- what the page is told ----

pub(crate) fn tick_json(tick: &Tick, open: Vec<u32>) -> Value {
    let mut out = json!({
        "running": true, "mode": tick.mode.name(), "activeAppids": tick.open.clone().unwrap_or(open), "currentAppid": tick.current,
        "elapsedMs": tick.elapsed_ms, "durationMs": tick.duration_ms, "held": tick.held, "sessionStart": tick.session_start, "gameCount": tick.game_count,
    });
    if let Some(phase) = &tick.phase {
        out["phase"] = phase.clone().into();
    }
    out
}

/// A job message of an account: kept for when the account comes on screen, sent now when it is on screen.
pub(crate) fn broadcast(app: &AppHandle, id: &str, channel: &'static str, mut payload: Value) {
    let state = app.state::<App>();
    payload["steamID"] = id.into();
    state.with_jobs(id, |j| j.last.insert(channel, payload.clone()));
    if state.active() == id {
        emit(app, channel, payload);
    }
    activity(app, id);
}

// The account list and the overview follow what runs where
fn activity(app: &AppHandle, id: &str) {
    let state = app.state::<App>();
    let active = state.active() == id;
    let now = now_ms();
    let (changed, message) = state.with_jobs(id, |j| {
        let running = j.running();
        let kinds = j.kinds();
        if !kinds.is_empty() {
            j.last_kinds.clone_from(&kinds);
        }
        let detail = j.detail();
        let key = detail.to_string();
        let switched = running != j.was_running;
        if !switched && (key == j.last_detail || !running) {
            return (false, Value::Null);
        }
        j.last_detail = key;
        // What ran on an account that is not on screen and has stopped is remembered until that account is opened: nothing else shows it ended
        if switched && !running && !active && !j.last_kinds.is_empty() {
            j.finished = Some(json!({ "jobs": j.last_kinds, "ts": now }));
        }
        j.was_running = running;
        uninterrupted(j, running, now);
        (switched, json!({ "steamID": id, "running": running, "jobs": kinds, "detail": detail, "finished": j.finished() }))
    });
    if message.is_null() {
        return;
    }
    emit(app, "accounts:activity", message);
    if changed {
        keep_awake(app);
        if !state.with_jobs(id, |j| j.running()) {
            longest_run(state, id, now);
        }
    }
}

// "Uninterrupted run": the longest time a job of an account ran without a break of a minute or more
fn uninterrupted(j: &mut Jobs, running: bool, now: u64) {
    if running {
        if j.run_from.is_none() || j.run_until.is_some_and(|end| now - end > SHORT_BREAK_MS) {
            j.run_from = Some(now);
        }
        j.run_until = None;
    } else if j.run_from.is_some() && j.run_until.is_none() {
        j.run_until = Some(now);
    }
}

fn longest_run(state: &App, id: &str, now: u64) {
    let Some(from) = state.with_jobs(id, |j| j.run_from) else { return };
    let run = now.saturating_sub(from);
    let longer = state.with_data(id, |r| {
        let stats = stats_of(r);
        let longer = run > stats["longestRunMs"].as_u64().unwrap_or(0);
        if longer {
            stats["longestRunMs"] = run.into();
        }
        longer
    });
    if longer {
        state.save_data(id);
    }
}

/// The live state of the jobs of the account that has come on screen; a stopped one goes empty.
pub fn send_status(app: &AppHandle, id: &str) {
    let state = app.state::<App>();
    let last = state.with_jobs(id, |j| {
        // it is open now: what ended in the background has been seen
        j.finished = None;
        j.last.clone()
    });
    for channel in CHANNELS {
        let live = last.get(channel).filter(|d| d["running"] == true || d["runningFlag"] == true);
        let empty = if channel == "realistic:tick" { json!({ "runningFlag": false }) } else { json!({ "running": false }) };
        let mut payload = live.cloned().unwrap_or(empty);
        payload["steamID"] = id.into();
        emit(app, channel, payload);
    }
}

/// Something the user should hear about; see session::account_event.
fn event(app: &AppHandle, id: &str, kind: &str, text: &str, status: &str, title: &str, extra: Value) {
    let mut event = json!({ "typeName": kind, "feedEntry": { "kind": "card", "title": title, "text": text, "status": status } });
    if let (Some(all), Some(more)) = (event.as_object_mut(), extra.as_object()) {
        all.extend(more.clone());
    }
    crate::session::account_event(app, id, event);
}

// ---- statistics ----

fn stats_of(record: &mut data::Record) -> &mut Value {
    if !record.get("stats").is_some_and(Value::is_object) {
        let mut fresh = data::default_stats();
        fresh["since"] = now_ms().into();
        record.insert("stats".into(), fresh);
    }
    record.get_mut("stats").expect("just made")
}

pub fn add_stat(app: &AppHandle, id: &str, patch: &[(&str, u64)]) {
    let state = app.state::<App>();
    state.with_data(id, |r| {
        let stats = stats_of(r);
        for (key, more) in patch {
            stats[*key] = (stats[*key].as_u64().unwrap_or(0) + more).into();
        }
    });
    data::save_soon(app, id);
    if state.active() == id {
        emit(app, "stats:changed", data::stats(state, id));
    }
}

/// Cards dropped day by day, in the user's own days, for "Best day". 400 days are kept.
fn add_daily_cards(app: &AppHandle, id: &str, count: u32) {
    let day = Local::now().format("%Y-%m-%d").to_string();
    app.state::<App>().with_data(id, |r| {
        let stats = stats_of(r);
        if !stats["dailyCards"].is_object() {
            stats["dailyCards"] = json!({});
        }
        let days = stats["dailyCards"].as_object_mut().expect("just made");
        let today = days.get(&day).and_then(Value::as_u64).unwrap_or(0);
        days.insert(day, (today + u64::from(count)).into());
        while days.len() > 400 {
            let oldest = days.keys().min().cloned().unwrap_or_default();
            days.remove(&oldest);
        }
    });
}

// ---- the farm ----

/// Opens what a farm asks for and tells what it did.
fn handle(app: &AppHandle, id: &str, out: Vec<Out>) {
    let state = app.state::<App>();
    for o in out {
        match o {
            Out::Play(ids) => {
                state.with_jobs(id, |j| j.last_play.clone_from(&ids));
                if let Some(engine) = state.session_engine(id) {
                    engine.play(Owner::Card, &ids);
                }
            }
            Out::Note(name, detail) => state.log.event(id, name, &detail),
            Out::Stopped { cause, was_running } => {
                state.with_jobs(id, |j| {
                    j.watch = None;
                    j.last_play.clear();
                });
                if let Some(engine) = state.session_engine(id) {
                    engine.play(Owner::Card, &[]);
                }
                broadcast(app, id, "farm:tick", json!({ "running": false, "cause": cause.name(), "wasRunning": was_running }));
                farm_ended(app, id, cause, was_running);
            }
        }
    }
}

fn farm_ended(app: &AppHandle, id: &str, cause: Cause, was_running: bool) {
    if !was_running {
        return;
    }
    let state = app.state::<App>();
    let name = state.account_label(id);
    match cause {
        Cause::Finished => {
            state.log.write(crate::log::Level::Info, &format!("[{name}] card farming done: all cards collected"));
            event(app, id, "cardsDone", "Tüm kartlar toplandı.", "Başarılı", "Kart Düşürme", json!({}));
            match state.setting_for(id, "farmFinishedAction").as_str() {
                Some("exit") => exit_when_idle(app, id),
                Some("boost") => {
                    let (app, id) = (app.clone(), id.to_owned());
                    crate::host::async_runtime::spawn(async move { hours::after_cards(&app, &id).await });
                }
                _ => {}
            }
        }
        Cause::Duration | Cause::GameFinished => {
            let text = if cause == Cause::Duration {
                "Oyunun süresi doldu; sıradakine geçme kapalı olduğundan durdu."
            } else {
                "Oyunun kartları bitti; sıradakine geçme kapalı olduğundan durdu."
            };
            event(app, id, "cardStopped", text, "Durdu", "Kart Düşürme", json!({}));
        }
        _ => {}
    }
}

// "When all cards are collected: close the app". Looked at again after 20 s: a job of another account keeps the app open.
fn exit_when_idle(app: &AppHandle, id: &str) {
    let state = app.state::<App>();
    state.log.write(crate::log::Level::Info, "all cards collected: closing the app in 20 s if nothing else is running");
    let (app, id) = (app.clone(), id.to_owned());
    crate::host::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(20)).await;
        let state = app.state::<App>();
        if state.setting_for(&id, "farmFinishedAction") != "exit" {
            return;
        }
        let busy = state.jobs.lock().unwrap().values().any(|j| j.running() || j.waiting.is_some());
        if busy {
            state.log.write(crate::log::Level::Info, "close cancelled: a job is still running");
            return;
        }
        state.log.write(crate::log::Level::Info, "closing the app: every job is finished");
        app.exit(0);
    });
}

pub fn start_farm(app: &AppHandle, id: &str, mode: Mode, games: Vec<Game>, duration_ms: u64, from: Option<Place>) -> bool {
    let state = app.state::<App>();
    if state.engine(id).is_none() {
        return false;
    }
    let options = card_options(state, id);
    let now = now_ms();
    let label = state.account_label(id);
    let what = if from.is_some() { "resume" } else { "start" };
    state.log.write(
        crate::log::Level::Info,
        &format!("[{label}] farm {what}: mode={} games={} duration={duration_ms}ms", mode.name(), games.len()),
    );
    let mut farm = Farm::start(mode, games, duration_ms, options, from, now);
    let out = farm.take();
    let running = farm.running;
    let names: HashMap<u32, String> = farm.games.iter().map(|g| (g.app_id, g.name.clone())).collect();
    let leftover: HashMap<u32, u32> = farm.games.iter().map(|g| (g.app_id, g.remaining)).collect();
    // The wait for the next achievement counts from the last unlock of the account, kept in its file: it would start again with every start of the app
    let unlocked_at = state.with_data(id, |r| {
        let at = r.get("farmAchAt").and_then(Value::as_u64).filter(|a| *a > 0);
        if at.is_none() {
            r.insert("farmAchAt".into(), now.into());
        }
        at.unwrap_or(now)
    });
    data::save_soon(app, id);
    state.with_jobs(id, |j| {
        // going on after a pause keeps what was measured, or the drops in between would be lost
        let old = j.watch.take().filter(|_| from.is_some());
        let mut watch = old.unwrap_or(Watch { leftover, names, last_achievement: unlocked_at, ..Watch::default() });
        (watch.next_read, watch.next_achievement) = (now + CARD_WATCH_MS, now + ACHIEVEMENT_CHECK_MS);
        j.watch = running.then_some(watch);
        j.farm = Some(farm);
        j.stats_at = now;
    });
    handle(app, id, out);
    if running && from.is_none() {
        add_stat(app, id, &[("sessions", 1)]);
    }
    step_one(app, id, now);
    running
}

pub fn stop_farm(app: &AppHandle, id: &str, cause: Cause) {
    let state = app.state::<App>();
    let out = state.with_jobs(id, |j| {
        j.starts += 1;
        j.setting_pause = None;
        if cause == Cause::User {
            j.waiting = None;
        }
        let farm = j.farm.as_mut().filter(|f| f.running);
        farm.map(|f| {
            f.stop(cause);
            f.take()
        })
    });
    if let Some(out) = out {
        handle(app, id, out);
    }
}

/// Every job of an account ends: the account was disconnected, removed or signed out.
pub fn stop_all(app: &AppHandle, id: &str) {
    stop_farm(app, id, Cause::User);
    hours::stop_all(app, id);
    realistic::finish(app, id, "user stopped");
    crate::keys::stop(id);
    app.state::<App>().with_jobs(id, |j| j.waiting = None);
    flush_stats(app, id);
}

/// "Pause card farming while boosting hours": the farm stops and is kept, to go on where it was when the boosting ends.
pub fn delay_farm(app: &AppHandle, id: &str, why: &str) -> bool {
    let state = app.state::<App>();
    let now = now_ms();
    let out = state.with_jobs(id, |j| {
        let farm = j.farm.as_mut().filter(|f| f.running)?;
        let place = farm.place(now);
        j.waiting = Some(Waiting { mode: farm.mode, games: farm.games.clone(), duration_ms: farm.duration_ms, place });
        farm.stop(Cause::Boost);
        Some(farm.take())
    });
    let Some(out) = out else { return false };
    handle(app, id, out);
    state.log.write(crate::log::Level::Info, &format!("[{}] card farming paused: {why}", state.account_label(id)));
    event(app, id, "cardPaused", "Saat yükseltme sürerken duraklatıldı.", "Uyarı", "Kart Düşürme", json!({}));
    true
}

/// The farm as a restart writes it down: the running one, else the one that waits (`paused`). Not one the schedule started.
pub fn farm_saved(j: &mut Jobs, now: u64) -> Option<Value> {
    if j.schedule_started {
        return None;
    }
    let entry = |mode: Mode, games: &[Game], duration_ms: u64, place: &Place, paused: bool| {
        json!({
            "mode": mode.name(), "games": games_json(games), "durationMs": duration_ms, "index": place.index, "passedMs": place.passed_ms,
            "sessionElapsedMs": if place.session_start > 0 { now.saturating_sub(place.session_start) } else { 0 }, "paused": paused,
        })
    };
    if let Some(farm) = j.farm.as_mut().filter(|f| f.running) {
        let place = farm.place(now);
        return Some(entry(farm.mode, &farm.games, farm.duration_ms, &place, false));
    }
    j.waiting.as_ref().map(|w| entry(w.mode, &w.games, w.duration_ms, &w.place, true))
}

/// A farm written down while it waited goes back to waiting, to go on when what paused it ends.
pub fn hold_farm(app: &AppHandle, id: &str, mode: Mode, games: Vec<Game>, duration_ms: u64, place: Place) {
    app.state::<App>().with_jobs(id, |j| j.waiting = Some(Waiting { mode, games, duration_ms, place }));
}

/// The paused farm goes on, never while Realistic Mode runs. `force`: even while hour boosting runs (the pause setting was turned off).
pub fn resume_farm(app: &AppHandle, id: &str, force: bool) {
    let state = app.state::<App>();
    if state.engine(id).is_none() {
        return;
    }
    let Some(w) = state.with_jobs(id, |j| if realistic::running(j) || (!force && hours::running(j)) { None } else { j.waiting.take() })
    else {
        return;
    };
    start_farm(app, id, w.mode, w.games, w.duration_ms, Some(w.place));
    event(app, id, "cardResumed", "Kaldığı yerden sürüyor.", "Çalışıyor", "Kart Düşürme", json!({}));
}

fn step_one(app: &AppHandle, id: &str, now: u64) {
    let state = app.state::<App>();
    let engine = state.session_engine(id);
    let (out, tick, read, unlock) = state.with_jobs(id, |j| {
        let Some(farm) = j.farm.as_mut().filter(|f| f.running) else { return (Vec::new(), None, false, false) };
        let out = farm.step(now);
        let tick = farm.tick(now);
        let Some(watch) = j.watch.as_mut() else { return (out, tick, false, false) };
        let read = !watch.reading && now >= watch.next_read;
        if read {
            (watch.reading, watch.next_read) = (true, now + CARD_WATCH_MS);
        }
        let unlock = !watch.unlocking && now >= watch.next_achievement;
        if unlock {
            watch.next_achievement = now + ACHIEVEMENT_CHECK_MS;
        }
        (out, tick, read, unlock)
    });
    handle(app, id, out);
    if let Some(tick) = tick {
        let open = engine.map(|e| e.open_games(Owner::Card)).unwrap_or_default();
        broadcast(app, id, "farm:tick", tick_json(&tick, open));
    }
    if read {
        let (app, id) = (app.clone(), id.to_owned());
        crate::host::async_runtime::spawn(async move { watch_cards(&app, &id).await });
    }
    if unlock && app.state::<App>().setting_for(id, "farmAchUnlock") == true {
        let (app, id) = (app.clone(), id.to_owned());
        crate::host::async_runtime::spawn(async move { unlock_one(&app, &id).await });
    }
}

// The time a job earns: connected, and no game of the account open elsewhere. Card farming is `totalRuntimeMs`, hour boosting `boostRuntimeMs`.
fn count_time(app: &AppHandle, id: &str, now: u64, earning: bool) {
    let flush = app.state::<App>().with_jobs(id, |j| {
        let since = now.saturating_sub(j.stats_at);
        j.stats_at = now;
        if earning && since < 10 * 60_000 {
            if j.farm_running() {
                j.earned_ms += since;
            }
            if hours::running(j) {
                j.boost_earned_ms += since;
            }
        }
        j.earned_ms + j.boost_earned_ms >= STATS_EVERY_MS
    });
    if flush {
        flush_stats(app, id);
    }
}

fn flush_stats(app: &AppHandle, id: &str) {
    let (cards, boost) = app.state::<App>().with_jobs(id, |j| (std::mem::take(&mut j.earned_ms), std::mem::take(&mut j.boost_earned_ms)));
    let patch: Vec<(&str, u64)> = [("totalRuntimeMs", cards), ("boostRuntimeMs", boost)].into_iter().filter(|(_, ms)| *ms > 0).collect();
    if !patch.is_empty() {
        add_stat(app, id, &patch);
    }
}

/// Moves every farm, once a second, for as long as the app runs.
pub fn run(app: &AppHandle) {
    let app = app.clone();
    crate::host::async_runtime::spawn(async move {
        let mut every = tokio::time::interval(Duration::from_secs(1));
        loop {
            every.tick().await;
            let now = now_ms();
            let state = app.state::<App>();
            let ids: Vec<String> = state
                .jobs
                .lock()
                .unwrap()
                .iter()
                .filter(|(_, j)| j.running() || j.boost_wait.is_some())
                .map(|(id, _)| id.clone())
                .collect();
            for id in &ids {
                let earning = state.session_engine(id).is_some_and(|e| e.connected() && !e.playing_blocked());
                step_one(&app, id, now);
                hours::step(&app, id, now, earning);
                hours::waited(&app, id, now);
                realistic::step(&app, id, now);
                count_time(&app, id, now, earning);
            }
            let due: Vec<(String, Waiting)> = state
                .jobs
                .lock()
                .unwrap()
                .iter_mut()
                .filter(|(_, j)| j.setting_pause.is_some_and(|at| now >= at))
                .filter_map(|(id, j)| {
                    j.setting_pause = None;
                    Some((id.clone(), j.waiting.clone()?))
                })
                .collect();
            for (id, w) in due {
                // it was started by hand in the meantime, or the connection is down: it stays waiting for the connection
                if state.with_jobs(&id, |j| j.farm_running()) || state.engine(&id).is_none() {
                    continue;
                }
                state.with_jobs(&id, |j| j.waiting = None);
                start_farm(&app, &id, w.mode, w.games, w.duration_ms, Some(w.place));
            }
        }
    });
}

/// The connection came back, or another device stopped playing.
pub fn connection_changed(app: &AppHandle, id: &str) {
    let state = app.state::<App>();
    let Some(engine) = state.session_engine(id) else { return };
    // a new engine knows nothing of the games: they are given again
    let play = state.with_jobs(id, |j| j.farm_running().then(|| j.last_play.clone()));
    if let Some(ids) = play.filter(|p| !p.is_empty()) {
        engine.play(Owner::Card, &ids);
    }
    hours::games_again(app, id);
    realistic::games_again(app, id);
    crate::keys::resume(app, id);
    if engine.connected() {
        crate::resume::after_connect(app, id);
    }
    let waiting = state.with_jobs(id, |j| {
        let busy = j.farm_running() || hours::running(j) || realistic::running(j);
        j.waiting.clone().filter(|_| j.setting_pause.is_none() && !busy)
    });
    if let Some(w) = waiting.filter(|_| engine.connected()) {
        state.with_jobs(id, |j| j.waiting = None);
        start_farm(app, id, w.mode, w.games, w.duration_ms, Some(w.place));
        event(app, id, "cardResumed", "Kaldığı yerden sürüyor.", "Çalışıyor", "Kart Düşürme", json!({}));
    }
}

/// Another device plays a game of the account: the clocks of the farm stand still until it ends.
pub fn playing_elsewhere(app: &AppHandle, id: &str, blocked: bool) {
    let state = app.state::<App>();
    let now = now_ms();
    let out = state.with_jobs(id, |j| {
        let farm = j.farm.as_mut()?;
        if blocked {
            farm.hold(now);
            None
        } else {
            Some(farm.release(now))
        }
    });
    if let Some(out) = out {
        handle(app, id, out);
    }
    hours::playing_elsewhere(app, id, blocked);
}

/// Settings that reach running jobs: card farming pauses and goes on, hour boosting takes the new limit or order.
pub fn settings_changed(app: &AppHandle, keys: &[String], only: Option<&str>) -> Vec<Value> {
    let mut applied = card_settings_changed(app, keys, only);
    let state = app.state::<App>();
    let ids: Vec<String> = state.jobs.lock().unwrap().keys().cloned().collect();
    for id in ids.into_iter().filter(|id| only.is_none_or(|o| o == id)) {
        let own = state.with_data(&id, |r| r.get("jobSettings").and_then(Value::as_object).cloned().unwrap_or_default());
        let here: Vec<&String> = keys.iter().filter(|k| only.is_some() || !data::is_scoped(k) || !own.contains_key(*k)).collect();
        if !here.is_empty() {
            applied.extend(hours::settings_changed(app, &id, &here));
        }
    }
    applied
}

/// The card settings changed: a running farm stops for a moment and goes on with them where it was.
fn card_settings_changed(app: &AppHandle, keys: &[String], only: Option<&str>) -> Vec<Value> {
    let state = app.state::<App>();
    if !keys.iter().any(|k| CARD_SETTINGS.contains(&k.as_str())) {
        return Vec::new();
    }
    let now = now_ms();
    let ids: Vec<String> = state.jobs.lock().unwrap().iter().filter(|(_, j)| j.farm_running()).map(|(id, _)| id.clone()).collect();
    let mut applied = Vec::new();
    for id in ids.into_iter().filter(|id| only.is_none_or(|o| o == id)) {
        // a general value changes nothing on an account that has its own
        let own = state.with_data(&id, |r| r.get("jobSettings").and_then(Value::as_object).cloned().unwrap_or_default());
        let here: Vec<&String> = keys.iter().filter(|k| only.is_some() || !data::is_scoped(k) || !own.contains_key(*k)).collect();
        if !here.iter().any(|k| CARD_SETTINGS.contains(&k.as_str())) {
            continue;
        }
        let minutes = number(state, &id, "farmMaxMinutes");
        let new_time = here.iter().any(|k| *k == "farmMaxMinutes") && minutes > 0.0;
        let out = state.with_jobs(&id, |j| {
            let farm = j.farm.as_mut()?;
            let place = farm.place(now);
            let duration_ms = if new_time { (minutes * 60_000.0) as u64 } else { farm.duration_ms };
            j.waiting = Some(Waiting { mode: farm.mode, games: farm.games.clone(), duration_ms, place });
            farm.stop(Cause::Setting);
            j.setting_pause = Some(now + SETTING_PAUSE_MS);
            Some(farm.take())
        });
        if let Some(out) = out {
            // what was measured stays for the farm that goes on
            let watch = state.with_jobs(&id, |j| j.watch.take());
            handle(app, &id, out);
            state.with_jobs(&id, |j| j.watch = watch);
            applied.push(json!({ "steamID": id, "accountRef": state.account_label(&id), "is": "card", "how": "paused" }));
        }
    }
    applied
}

// ---- the badge page ----

pub(crate) fn game_of(drop: &steam_core::library::Drop, playtime: u32) -> Game {
    Game { app_id: drop.app_id, name: drop.name.clone(), remaining: drop.remaining, playtime_min: playtime }
}

/// The badge page has no playtime: it comes from the last known list and the queue (fast mode needs it).
fn playtimes(state: &App, id: &str, queue: &[Game]) -> HashMap<u32, u32> {
    let mut known: HashMap<u32, u32> = HashMap::new();
    let listed = state.with_data(id, |r| r.get("lists").and_then(|l| l["drop"].as_array()).cloned().unwrap_or_default());
    for g in listed {
        if let Some(app_id) = g["appid"].as_u64() {
            known.insert(app_id as u32, g["playtimeMin"].as_u64().unwrap_or(0) as u32);
        }
    }
    for g in queue {
        let earlier = known.get(&g.app_id).copied().unwrap_or(0);
        known.insert(g.app_id, if g.playtime_min > 0 { g.playtime_min } else { earlier });
    }
    known
}

pub fn games_json(games: &[Game]) -> Value {
    games.iter().map(|g| json!({ "appid": g.app_id, "name": g.name, "remaining": g.remaining, "playtimeMin": g.playtime_min })).collect()
}

pub fn games_from(value: &Value) -> Vec<Game> {
    let game = |g: &Value| {
        let app_id = u32::try_from(g["appid"].as_u64()?).ok().filter(|a| *a > 0)?;
        let number = |key: &str| g[key].as_u64().map_or(0, |n| u32::try_from(n).unwrap_or(u32::MAX));
        let name = g["name"].as_str().map_or_else(|| format!("App {app_id}"), str::to_owned);
        Some(Game { app_id, name, remaining: number("remaining"), playtime_min: number("playtimeMin") })
    };
    value.as_array().into_iter().flatten().filter_map(game).collect()
}

/// The last lists of an account, so the overview is not empty while Steam answers.
pub fn store_list(app: &AppHandle, id: &str, field: &str, list: Value) {
    app.state::<App>().with_data(id, |r| {
        if !r.get("lists").is_some_and(Value::is_object) {
            r.insert("lists".into(), json!({}));
        }
        let lists = r.get_mut("lists").expect("just made");
        lists[field] = list;
        lists[format!("{field}Ts")] = now_ms().into();
    });
    data::save_soon(app, id);
}

async fn watch_cards(app: &AppHandle, id: &str) {
    let state = app.state::<App>();
    let read = match state.engine(id) {
        Some(engine) => engine.badges().await,
        None => Err(steam_core::Error::NotConnected),
    };
    state.with_jobs(id, |j| j.watch.as_mut().map(|w| w.reading = false));
    let badges = match read {
        Ok(b) => b,
        Err(e) => {
            let label = state.account_label(id);
            state.log.write(crate::log::Level::Warn, &format!("[{label}] badge watcher: {}", state.explain(&e)));
            return;
        }
    };
    let queue = state.with_jobs(id, |j| j.farm.as_ref().map(|f| f.games.clone()).unwrap_or_default());
    let times = playtimes(state, id, &queue);
    let current: Vec<Game> = badges.games.iter().map(|d| game_of(d, times.get(&d.app_id).copied().unwrap_or(0))).collect();
    let finished: HashSet<u32> = badges.finished.iter().copied().collect();
    let now = now_ms();
    let (drops, session_dropped, out) = state.with_jobs(id, |j| {
        let Some(watch) = j.watch.as_mut() else { return (Vec::new(), 0, Vec::new()) };
        let by_id: HashMap<u32, &Game> = current.iter().map(|g| (g.app_id, g)).collect();
        let mut drops = Vec::new();
        for (app_id, before) in &watch.leftover {
            let now_left = by_id.get(app_id).map(|g| g.remaining).or_else(|| finished.contains(app_id).then_some(0));
            if let Some(left) = now_left.filter(|l| l < before) {
                let name = by_id.get(app_id).map(|g| g.name.clone()).or_else(|| watch.names.get(app_id).cloned());
                drops.push((*app_id, before - left, name.unwrap_or_else(|| format!("App {app_id}"))));
            }
        }
        for g in &current {
            watch.leftover.insert(g.app_id, g.remaining);
            watch.names.insert(g.app_id, g.name.clone());
        }
        finished.iter().for_each(|f| _ = watch.leftover.insert(*f, 0));
        let count: u32 = drops.iter().map(|d| d.1).sum();
        watch.session_dropped += count;
        let session = watch.session_dropped;
        let out = j.farm.as_mut().map(|f| {
            f.update_games(&current, &finished, badges.complete, now);
            f.take()
        });
        (drops, session, out.unwrap_or_default())
    });
    let count: u32 = drops.iter().map(|d| d.1).sum();
    for (app_id, dropped, name) in &drops {
        let title = state.t("# kart düştü").replace('#', &dropped.to_string());
        let extra = json!({ "appid": app_id, "displayName": name, "itemCount": dropped });
        crate::session::account_event(app, id, {
            let mut e =
                json!({ "typeName": "cardDropped", "feedEntry": { "kind": "card", "title": title, "text": name, "status": "Başarılı" } });
            e.as_object_mut().expect("an object").extend(extra.as_object().cloned().unwrap_or_default());
            e
        });
    }
    if count > 0 {
        add_daily_cards(app, id, count);
        add_stat(app, id, &[("cardsDropped", u64::from(count))]);
    }
    store_list(app, id, "drop", games_json(&current));
    if state.active() == id {
        let list = json!({ "steamID": id, "games": games_json(&current), "sessionDropped": session_dropped, "droppedItems": count });
        emit(app, "farm:list", list);
    }
    handle(app, id, out);
}

// "Unlock achievements while farming": one every 20 to 40 minutes, in the game that plays now
async fn unlock_one(app: &AppHandle, id: &str) {
    let state = app.state::<App>();
    let now = now_ms();
    let wanted = state.with_jobs(id, |j| {
        let current = j.farm.as_ref().filter(|f| f.running)?.current?;
        let watch = j.watch.as_mut()?;
        if watch.achievement_wait == 0 {
            watch.achievement_wait = rand_between(20 * 60_000, 40 * 60_000);
        }
        if watch.unlocking || now.saturating_sub(watch.last_achievement) < watch.achievement_wait {
            return None;
        }
        watch.unlocking = true;
        Some(current)
    });
    let Some(app_id) = wanted else { return };
    let result = unlock_in(state, id, app_id).await;
    let label = state.account_label(id);
    let done = match result {
        Ok(found) => found,
        Err(e) => {
            state.log.write(
                crate::log::Level::Warn,
                &format!("[{label}] could not unlock an achievement during farming: {}", state.explain(&e)),
            );
            None
        }
    };
    state.with_jobs(id, |j| {
        if let Some(w) = j.watch.as_mut() {
            w.unlocking = false;
            if done.is_some() {
                (w.last_achievement, w.achievement_wait) = (now, 0);
            }
        }
    });
    let Some((api_name, name)) = done else { return };
    state.with_data(id, |r| {
        r.insert("farmAchAt".into(), now.into());
        if let Some(log) = r.get_mut("achLog").and_then(Value::as_array_mut) {
            log.insert(0, json!({ "appid": app_id, "game": null, "apiName": api_name, "name": name, "unlock": true, "ts": now }));
            log.truncate(2000);
        }
    });
    state.log.event(id, "ach.unlock", &format!("app={app_id} api={api_name} by=farm"));
    data::save_soon(app, id);
    event(app, id, "achievementUnlocked", &name, "Başarılı", "Başarım açıldı", json!({ "appid": app_id, "displayName": name }));
}

async fn unlock_in(state: &App, id: &str, app_id: u32) -> steam_core::Result<Option<(String, String)>> {
    let client = state.engine(id).ok_or(steam_core::Error::NotConnected)?.client()?;
    let Some(mut stats) = client.game_stats(app_id).await? else { return Ok(None) };
    // a protected one only the game's own server can write
    let locked: Vec<_> = stats.achievements.iter().filter(|a| !a.protected && !stats.unlocked(a)).cloned().collect();
    if locked.is_empty() {
        return Ok(None);
    }
    let spread = state.setting_for(id, "achSpread") == true;
    let picked = &locked[if spread { rand_between(0, locked.len() as u64 - 1) as usize } else { 0 }];
    let values = stats.changed_values(&[(picked.api_name.as_str(), true)]);
    client.store_stats(&mut stats, values).await?;
    Ok(Some((picked.api_name.clone(), picked.name.clone())))
}

fn rand_between(low: u64, high: u64) -> u64 {
    use rand::Rng;
    rand::rng().random_range(low..=high)
}

// ---- keeping the computer awake ----

static AWAKE: Mutex<Option<isize>> = Mutex::new(None);

/// "Prevent sleep": while a job runs and the setting is on, Windows does not put the computer to sleep.
pub fn keep_awake(app: &AppHandle) {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Power::{PowerClearRequest, PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest};
    use windows::Win32::System::Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0};
    let state = app.state::<App>();
    let wanted = state.settings.lock().unwrap().on("preventSleep") && state.any_job_running();
    let mut held = AWAKE.lock().unwrap();
    match (wanted, *held) {
        (true, None) => {
            let mut reason: Vec<u16> = "SteamEdge is running a job".encode_utf16().chain([0]).collect();
            let context = REASON_CONTEXT {
                Version: 0,
                Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
                Reason: REASON_CONTEXT_0 { SimpleReasonString: windows::core::PWSTR(reason.as_mut_ptr()) },
            };
            // SAFETY: the context and its text live until the call returns; the handle is kept and closed below.
            unsafe {
                if let Ok(request) = PowerCreateRequest(&context) {
                    if PowerSetRequest(request, PowerRequestSystemRequired).is_ok() {
                        *held = Some(request.0 as isize);
                    } else {
                        let _ = CloseHandle(request);
                    }
                }
            }
        }
        (false, Some(raw)) => {
            let request = HANDLE(raw as *mut _);
            // SAFETY: the handle came from PowerCreateRequest above and is used once more, then closed.
            unsafe {
                let _ = PowerClearRequest(request, PowerRequestSystemRequired);
                let _ = CloseHandle(request);
            }
            *held = None;
        }
        _ => {}
    }
}

// ---- the messages of the Cards page ----

const REFUND_DAYS: u32 = 14;
const REFUND_MAX_MIN: u32 = 120;
const REFUND_KEEP_MS: u64 = 10 * 60_000;

// Games that can still be refunded: got in the last 14 days and played under 2 hours. Kept ten minutes; when Steam does not answer it is "none",
// so a failed lookup does not hold the farm back.
pub(crate) async fn refundable(state: &App, id: &str, playtimes: &HashMap<u32, u32>) -> Vec<u32> {
    let now = now_ms();
    let kept = state.with_jobs(id, |j| j.refundable.clone().filter(|(at, _)| now - at < REFUND_KEEP_MS));
    let ids = match kept {
        Some((_, ids)) => ids,
        None => {
            let read = match state.engine(id) {
                Some(engine) => engine.recent_app_ids(REFUND_DAYS).await,
                None => Err(steam_core::Error::NotConnected),
            };
            let (at, ids) = match read {
                Ok(ids) => (now, ids),
                Err(e) => {
                    let label = state.account_label(id);
                    state
                        .log
                        .write(crate::log::Level::Warn, &format!("[{label}] recent purchases could not be read: {}", state.explain(&e)));
                    (now - REFUND_KEEP_MS + 60_000, HashSet::new())
                }
            };
            state.with_jobs(id, |j| j.refundable = Some((at, ids.clone())));
            ids
        }
    };
    let mut out: Vec<u32> = ids.into_iter().filter(|a| playtimes.get(a).copied().unwrap_or(0) < REFUND_MAX_MIN).collect();
    out.sort_unstable();
    out
}

async fn drop_games(app: &AppHandle, id: &str) -> Value {
    let state = app.state::<App>();
    let Some(engine) = state.engine(id) else { return json!({ "ok": false, "error": "Bağlı değil." }) };
    let badges = match engine.badges().await {
        Ok(b) => b,
        Err(e) => return json!({ "ok": false, "error": state.explain(&e) }),
    };
    // fast mode needs the playtime for the 2 hour rule; without the library the games count as unplayed
    let mut minutes = HashMap::new();
    match engine.owned_games().await {
        Ok(owned) => minutes.extend(owned.iter().map(|o| (o.app_id, o.playtime_min))),
        Err(e) => state.log.write(crate::log::Level::Warn, &format!("could not get the playtime: {}", state.explain(&e))),
    }
    let games: Vec<Game> = badges.games.iter().map(|d| game_of(d, minutes.get(&d.app_id).copied().unwrap_or(0))).collect();
    let list = games_json(&games);
    store_list(app, id, "drop", list.clone());
    let refund_ids = if state.setting_for(id, "farmSkipRecent") == true { refundable(state, id, &minutes).await } else { Vec::new() };
    json!({ "ok": true, "games": list, "refundIds": refund_ids })
}

// The page sends the list it last read, which can be hours old: the badge page is read again first and a game without cards stays out
async fn start_from_page(app: &AppHandle, id: &str, mode: Mode, games: Vec<Game>, duration_ms: u64) {
    let state = app.state::<App>();
    let seq = state.with_jobs(id, |j| {
        j.starts += 1;
        (j.waiting, j.setting_pause) = (None, None);
        j.starts
    });
    let label = state.account_label(id);
    let mut queue = games.clone();
    if let (false, Some(engine)) = (queue.is_empty(), state.engine(id)) {
        match engine.badges().await {
            Ok(badges) => {
                let fresh: HashMap<u32, &steam_core::library::Drop> = badges.games.iter().map(|d| (d.app_id, d)).collect();
                let before = queue.len();
                queue.retain(|g| fresh.contains_key(&g.app_id) || (!badges.complete && !badges.finished.contains(&g.app_id)));
                for g in &mut queue {
                    if let Some(f) = fresh.get(&g.app_id) {
                        (g.remaining, g.name) = (f.remaining, f.name.clone());
                    }
                }
                if queue.len() < before {
                    state.log.write(
                        crate::log::Level::Info,
                        &format!("[{label}] farm start: {} game(s) without cards left out", before - queue.len()),
                    );
                }
                let times = playtimes(state, id, &games);
                let current: Vec<Game> = badges.games.iter().map(|d| game_of(d, times.get(&d.app_id).copied().unwrap_or(0))).collect();
                if badges.complete {
                    store_list(app, id, "drop", games_json(&current));
                }
                if state.active() == id {
                    emit(app, "farm:list", json!({ "steamID": id, "games": games_json(&current), "sessionDropped": 0, "droppedItems": 0 }));
                }
            }
            Err(e) => {
                let why = state.explain(&e);
                state.log.write(
                    crate::log::Level::Warn,
                    &format!("[{label}] farm start: the badge page could not be read, the list of the page is used: {why}"),
                );
            }
        }
    }
    // stopped, or started again, while the page was read
    if state.with_jobs(id, |j| j.starts != seq) {
        return;
    }
    if queue.is_empty() {
        state.log.write(crate::log::Level::Info, &format!("[{label}] farm start: no game with cards left"));
        broadcast(app, id, "farm:tick", json!({ "running": false, "cause": "noCards", "wasRunning": false }));
        event(app, id, "cardStopped", "Kartı kalan oyun yok.", "Uyarı", "Kart Düşürme", json!({}));
        return;
    }
    start_farm(app, id, mode, queue, duration_ms, None);
}

pub async fn answer(app: &AppHandle, channel: &str, arg: &Value) -> Option<Value> {
    let state = app.state::<App>();
    let id = state.active();
    Some(match channel {
        "engine:dropGames" => drop_games(app, &id).await,
        "engine:ownedGames" => match state.engine(&id) {
            None => json!({ "ok": false, "error": "Bağlı değil." }),
            Some(engine) => match engine.owned_games().await {
                Ok(games) => {
                    let list: Value = games
                        .iter()
                        .map(|g| json!({ "appid": g.app_id, "name": g.name, "playtimeForever": g.playtime_min, "hasStats": g.has_stats }))
                        .collect();
                    store_list(app, &id, "owned", list.clone());
                    json!({ "ok": true, "games": list })
                }
                Err(e) => json!({ "ok": false, "error": state.explain(&e) }),
            },
        },
        "engine:lastLists" => {
            let mut out = state.with_data(&id, |r| r.get("lists").cloned().unwrap_or_default());
            if !out.is_object() {
                out = json!({});
            }
            out["ok"] = true.into();
            out
        }
        "engine:startFarm" => {
            let mode = Mode::parse(arg["mode"].as_str().unwrap_or_default()).unwrap_or(Mode::Sequential);
            let games = games_from(&arg["games"]);
            let duration_ms = arg["durationMs"].as_u64().unwrap_or(0);
            if state.engine(&id).is_some() && !id.is_empty() {
                let app = app.clone();
                crate::host::async_runtime::spawn(async move { start_from_page(&app, &id, mode, games, duration_ms).await });
            }
            Value::Null
        }
        "engine:stopFarm" => {
            stop_farm(app, &id, Cause::User);
            Value::Null
        }
        "jobs:status" => {
            if !id.is_empty() {
                send_status(app, &id);
            }
            json!({ "ok": true, "steamID": Some(id).filter(|i| !i.is_empty()) })
        }
        _ => match hours::answer(app, channel, arg).await {
            Some(reply) => reply,
            None => return realistic::answer(app, channel, arg).await,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_of_a_page() {
        let page =
            json!([{ "appid": 440, "name": "TF2", "remaining": 3, "playtimeMin": 50 }, { "appid": 0 }, { "appid": "x" }, { "appid": 570 }]);
        let games = games_from(&page);
        assert_eq!(games.len(), 2);
        assert_eq!(games[1], Game { app_id: 570, name: "App 570".into(), remaining: 0, playtime_min: 0 });
        assert_eq!(games_json(&games[..1]), json!([{ "appid": 440, "name": "TF2", "remaining": 3, "playtimeMin": 50 }]));
    }

    #[test]
    fn an_uninterrupted_run() {
        let mut j = Jobs::default();
        uninterrupted(&mut j, true, 1000);
        uninterrupted(&mut j, false, 5000);
        uninterrupted(&mut j, true, 30_000);
        assert_eq!(j.run_from, Some(1000), "a short break goes on");
        uninterrupted(&mut j, false, 40_000);
        uninterrupted(&mut j, true, 200_000);
        assert_eq!(j.run_from, Some(200_000), "a long one starts again");
    }
}
