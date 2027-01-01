//! Hour boosting per account: simultaneous (with hour sync), sequential, and what the Hour Booster page asks for.
//! The rules are those of src/backend/hours.js. Timers are moments checked by the once-a-second step of jobs.rs.

use crate::host::{AppHandle, Manager};
use crate::jobs::{self, Jobs, broadcast, number, tick_json};
use crate::{App, data, now_ms};
use serde_json::{Value, json};
use std::time::Duration;
use steam_core::engine::Owner;
use steam_core::farm::{Cause, Farm, Game, Mode, Options, Out, Place};
use steam_core::sync::{self, Ledger, Shown, Step, Want};

const SYNC_BEAT_MS: u64 = 30_000;
const RETRY_MS: u64 = 30_000;

/// What the page asked for; kept so a setting or "renew the session" can start it again.
#[derive(Clone, Default)]
pub struct Request {
    pub appids: Vec<u32>,
    pub duration_ms: u64,
    pub games: Option<Vec<Game>>,
    /// Every game chosen on the page: a larger "at most at once" takes more of them
    pub all: Option<Vec<Game>>,
    /// Going on after a setting change keeps the start and the whole duration
    pub from: Option<u64>,
}

struct Staged {
    steps: Vec<Step>,
    i: usize,
    started_at: u64,
    step_ms: u64,
    everything: Vec<u32>,
    then_ms: u64,
}

struct SyncRun {
    ledger: Ledger,
    target_min: u32,
    staged: Option<Staged>,
    start_point: u64,
    job_total_ms: u64,
    next_at: u64,
    beat_at: u64,
    dropped_at: Option<u64>,
}

pub struct Boost {
    request: Request,
    appids: Vec<u32>,
    start_point: u64,
    span_ms: u64,
    end_at: Option<u64>,
    /// (time left, since when): another device plays a game of the account
    held: Option<(u64, u64)>,
    /// (the next game to add, when, how far apart)
    stagger: Option<(usize, u64, u64)>,
    sync: Option<SyncRun>,
}

impl Boost {
    /// [{ kind, games, more }] for the account list
    pub fn detail(&self) -> Value {
        let names: Vec<String> = match &self.request.games {
            Some(games) => games.iter().map(|g| g.name.clone()).collect(),
            None => self.request.appids.iter().map(|a| format!("App {a}")).collect(),
        };
        json!({ "kind": "hours", "games": names.iter().take(2).collect::<Vec<_>>(), "more": names.len().saturating_sub(2) })
    }
}

/// What a step decided, done after the lock is let go.
enum Do {
    Play(Vec<u32>),
    Tick(Value),
    Sync(Value),
    Info(String),
    Event(&'static str, &'static str, &'static str, &'static str),
    Finish(&'static str, bool),
    TimeUp,
}

pub fn feed_event(app: &AppHandle, id: &str, kind: &str, title: &str, text: &str, status: &str) {
    let event = json!({ "typeName": kind, "feedEntry": { "kind": "hours", "title": title, "text": text, "status": status } });
    crate::session::account_event(app, id, event);
}

fn wants(games: &[Game]) -> Vec<Want> {
    games.iter().map(|g| Want { app_id: g.app_id, name: g.name.clone(), playtime_min: g.playtime_min }).collect()
}

fn shown_json(list: &[Shown]) -> Vec<Value> {
    list.iter()
        .map(|g| {
            json!({ "appid": g.app_id, "name": g.name, "startMin": g.start_min, "currentMin": g.current_min,
                    "remainingMs": g.remaining_ms, "activeIds": g.active, "isFinished": g.finished })
        })
        .collect()
}

fn sync_json(run: &SyncRun, running: bool, done: bool, now: u64) -> Value {
    let list = run.ledger.shown(now);
    let mut out = match &run.staged {
        None => {
            let left: Vec<&Shown> = list.iter().filter(|g| !g.finished).collect();
            json!({
                "running": running, "strategyName": "parallel", "targetMin": run.target_min, "totalSum": list.len(),
                "finishedOne": list.len() - left.len(), "activeTotal": run.ledger.active.len(), "ids": run.ledger.active,
                "gameEntries": shown_json(&list), "remainingMs": left.iter().map(|g| g.remaining_ms).max().unwrap_or(0),
                "startedAt": run.start_point, "jobTotalMs": run.job_total_ms,
            })
        }
        Some(st) => {
            let step = st.steps.get(st.i);
            json!({
                "running": running, "strategyName": "staged", "step": st.i + 1, "steps": st.steps.len(), "targetMin": run.target_min,
                "ids": step.map(|s| s.ids.clone()).unwrap_or_default(), "fromMin": step.map_or(0, |s| s.from_min),
                "toMin": step.map_or(0, |s| s.to_min), "startedAt": st.started_at, "stepMs": st.step_ms,
                "gameEntries": shown_json(&list), "jobTotalMs": run.job_total_ms,
            })
        }
    };
    if done {
        out["done"] = true.into();
    }
    out
}

fn boost_running(j: &Jobs) -> bool {
    j.boost.is_some()
}

/// Hour boosting of any kind runs on the account.
pub fn running(j: &Jobs) -> bool {
    boost_running(j) || j.hours.as_ref().is_some_and(|f| f.running)
}

// ---- simultaneous boosting ----

fn sync_target(state: &App, id: &str, games: &[Game]) -> u32 {
    match state.setting_for(id, "boostSyncMode").as_str().unwrap_or("highest") {
        "manual" => (number(state, id, "boostSyncTargetHours") * 60.0).round().max(0.0) as u32,
        "library" => number(state, id, "boostSyncLibraryMaxMin").max(0.0) as u32,
        _ => games.iter().map(|g| g.playtime_min).max().unwrap_or(0),
    }
}

/// The boost and the sequential boost as a restart writes them down.
pub fn saved(j: &mut Jobs, now: u64) -> (Option<Value>, Option<Value>) {
    let boost = j.boost.as_ref().filter(|_| boost_running(j)).map(|b| {
        let r = &b.request;
        let sync = b.sync.is_some();
        json!({
            "appids": r.appids.iter().take(64).collect::<Vec<_>>(), "durationMs": r.duration_ms,
            "games": r.games.as_deref().map(jobs::games_json), "allItems": r.all.as_deref().map(jobs::games_json),
            // a synchronising boost works out its own length from the playtimes of the moment, so only the plain ones carry the time already run
            "sync": sync, "elapsedMs": if !sync && b.start_point > 0 { now.saturating_sub(b.start_point) } else { 0 },
        })
    });
    let sequential = j.hours.as_mut().filter(|f| f.running).map(|f| {
        let place = f.place(now);
        json!({
            "games": jobs::games_json(&f.games), "durationMs": f.duration_ms, "loop": f.options.looping, "index": place.index, "passedMs": place.passed_ms,
            "sessionElapsedMs": if place.session_start > 0 { now.saturating_sub(place.session_start) } else { 0 },
        })
    });
    (boost, sequential)
}

/// Starts simultaneous hour boosting, or hour sync when it is on.
pub fn start(app: &AppHandle, id: &str, request: Request) -> Value {
    let state = app.state::<App>();
    let count = request.games.as_ref().map_or(request.appids.len(), Vec::len);
    state.log.event(id, "boost.start", &format!("games={count}"));
    let Some(engine) = state.engine(id) else { return json!({ "ok": false, "error": "Bağlı değil." }) };
    let label = state.account_label(id);
    // sequential and simultaneous boosting write the same games: one of them runs
    stop_sequential(app, id, Cause::Boost);
    if state.setting_for(id, "pauseFarmOnBoost") == true {
        jobs::delay_farm(app, id, "hour boosting");
    }
    let now = now_ms();
    let mode = state.setting_for(id, "boostSyncMode").as_str().unwrap_or("highest").to_owned();
    let games = request.games.clone().filter(|g| !g.is_empty());
    let mut boost = Boost {
        request: request.clone(),
        appids: request.appids.clone(),
        start_point: now,
        span_ms: request.duration_ms,
        end_at: None,
        held: None,
        stagger: None,
        sync: None,
    };
    // "Highest of the selected" with one game has nothing to equalise: it runs like a normal boost
    if let Some(games) = games.filter(|g| state.setting_for(id, "boostSync") == true && (g.len() > 1 || mode != "highest")) {
        let target_min = sync_target(state, id, &games);
        let wanted = wants(&games);
        let ledger = Ledger::new(&wanted, target_min, now);
        let staged = state.setting_for(id, "boostSyncStrategy") == "staged";
        if ledger.entries.is_empty() {
            state.log.write(
                crate::log::Level::Info,
                &format!("[{label}] hour sync: all games are already at the target, starting them together directly"),
            );
        } else if !staged || !sync::steps(&wanted, target_min).is_empty() {
            let steps = if staged { sync::steps(&wanted, target_min) } else { Vec::new() };
            let mut run = SyncRun {
                ledger,
                target_min,
                staged: None,
                start_point: now,
                job_total_ms: 0,
                next_at: now,
                beat_at: now + SYNC_BEAT_MS,
                dropped_at: None,
            };
            if staged {
                run.job_total_ms = sync::steps_ms(&steps);
                let line = format!("[{label}] hour sync (staged): {} steps, target {target_min} min", steps.len());
                state.log.write(crate::log::Level::Info, &line);
                let everything = games.iter().map(|g| g.app_id).collect();
                run.staged = Some(Staged { steps, i: 0, started_at: 0, step_ms: 0, everything, then_ms: request.duration_ms });
            } else {
                run.job_total_ms = run.ledger.total_left_ms();
                let line = format!(
                    "[{label}] hour sync (parallel): {} games, target {target_min} min, limit {}, job total {} min",
                    run.ledger.entries.len(),
                    sync::MOST_GAMES,
                    run.job_total_ms / 60_000
                );
                state.log.write(crate::log::Level::Info, &line);
            }
            boost.sync = Some(run);
            state.with_jobs(id, |j| j.boost = Some(boost));
            // the first step runs now: the connection is there
            sync_due(app, id, now, true);
            return json!({ "ok": true });
        }
    }
    let from = request.from.unwrap_or(now);
    let left_ms = if request.duration_ms > 0 { request.duration_ms.saturating_sub(now.saturating_sub(from)).max(1000) } else { 0 };
    let every = (number(state, id, "boostStagger").max(0.0) * 1000.0) as u64;
    boost.start_point = from;
    boost.end_at = (left_ms > 0).then_some(now + left_ms);
    let all = request.appids.clone();
    let first = if every == 0 || all.len() <= 1 || request.from.is_some() {
        all.clone()
    } else {
        // "Game start interval": added one after another at this interval, not all at once
        state.log.write(crate::log::Level::Info, &format!("[{label}] boost: starting {} games {every}ms apart", all.len()));
        boost.stagger = Some((1, now + every, every));
        all[..1].to_vec()
    };
    state.with_jobs(id, |j| {
        j.boost = Some(boost);
        j.boost_play.clone_from(&first);
    });
    engine.play(Owner::Hours, &first);
    tick(app, id, &all, from, request.duration_ms, false);
    json!({ "ok": true })
}

fn tick(app: &AppHandle, id: &str, appids: &[u32], started_at: u64, duration_ms: u64, sync: bool) {
    let open = app.state::<App>().session_engine(id).map(|e| e.open_games(Owner::Hours)).unwrap_or_default();
    let mut payload =
        json!({ "running": true, "appids": appids, "activeAppids": open, "startedAt": started_at, "durationMs": duration_ms });
    if sync {
        payload["sync"] = true.into();
    }
    broadcast(app, id, "boost:tick", payload);
}

/// Stops simultaneous boosting. `defer`: card farming is not resumed now (the same boost starts again).
pub fn finish(app: &AppHandle, id: &str, cause: &str, defer: bool) {
    let state = app.state::<App>();
    let Some(boost) = state.with_jobs(id, |j| {
        j.boost_play.clear();
        j.boost.take()
    }) else {
        return;
    };
    drop(boost);
    state.log.event(id, "boost.finish", &format!("cause={cause}"));
    if let Some(engine) = state.session_engine(id) {
        engine.play(Owner::Hours, &[]);
    }
    broadcast(app, id, "boost:sync", json!({ "running": false }));
    broadcast(app, id, "boost:tick", json!({ "running": false, "cause": cause }));
    if !defer {
        jobs::resume_farm(app, id, false);
    }
}

// The time is up. "Renew the session automatically" starts the same choice again.
fn time_up(app: &AppHandle, id: &str) {
    let state = app.state::<App>();
    let Some(request) = state.with_jobs(id, |j| j.boost.as_ref().map(|b| b.request.clone())) else { return };
    finish(app, id, "duration", true);
    if state.setting_for(id, "boostAutoRestart") != true {
        feed_event(app, id, "boostFinished", "Saat Yükseltici", "Süre doldu.", "Başarılı");
        jobs::resume_farm(app, id, false);
        return;
    }
    feed_event(app, id, "boostRenewed", "Saat Yükseltici", "Süre doldu, oturum otomatik yenilendi.", "Çalışıyor");
    let (app, id) = (app.clone(), id.to_owned());
    crate::host::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let state = app.state::<App>();
        if state.engine(&id).is_some() && !state.with_jobs(&id, |j| boost_running(j)) {
            start(&app, &id, Request { from: None, ..request });
        } else {
            jobs::resume_farm(&app, &id, false);
        }
    });
}

// One step of a sync: a parallel one counts the time and picks the next games, a staged one goes to its next step.
fn sync_due(app: &AppHandle, id: &str, now: u64, first: bool) {
    let state = app.state::<App>();
    let connected = state.engine(id).is_some();
    let label = state.account_label(id);
    let todo = state.with_jobs(id, |j| {
        let mut todo = Vec::new();
        let Some(boost) = j.boost.as_mut() else { return todo };
        let Some(run) = boost.sync.as_mut() else { return todo };
        // without a connection it waits; the engine opens the games again when it is back
        if !connected {
            run.next_at = now + RETRY_MS;
            return todo;
        }
        for name in run.ledger.count(now) {
            todo.push(Do::Info(format!("[{label}] hour sync: {name} reached the target")));
        }
        let Some(staged) = run.staged.as_mut() else {
            if run.ledger.left().next().is_none() {
                todo.push(Do::Info(format!("[{label}] hour sync done: all games reached the target")));
                todo.push(Do::Sync(sync_json(run, false, true, now)));
                todo.push(Do::Event("syncFinished", "Saat Eşitleme", "Tüm oyunlar hedefe ulaştı.", "Başarılı"));
                todo.push(Do::Finish("sync", false));
                return todo;
            }
            run.ledger.active = run.ledger.next_active();
            let shortest = run.ledger.left().filter(|e| run.ledger.active.contains(&e.app_id)).map(|e| e.remaining_ms).min().unwrap_or(0);
            run.next_at = now + shortest.max(1000);
            todo.push(Do::Play(run.ledger.active.clone()));
            todo.push(Do::Sync(sync_json(run, true, false, now)));
            let ids = run.ledger.active.clone();
            todo.push(Do::Tick(json!({ "appids": ids, "startedAt": run.start_point, "durationMs": 0, "sync": true })));
            return todo;
        };
        if !first {
            staged.i += 1;
        }
        let Some(step) = staged.steps.get(staged.i).cloned() else {
            // every step is done: all are level, now they go on together
            let everything = staged.everything.clone();
            let then_ms = staged.then_ms;
            todo.push(Do::Info(format!("[{label}] hour sync done, all games are running together")));
            todo.push(Do::Sync(sync_json(run, false, true, now)));
            todo.push(Do::Event("syncFinished", "Saat Eşitleme", "Tüm oyunlar hedefe ulaştı.", "Başarılı"));
            boost.sync = None;
            boost.appids.clone_from(&everything);
            (boost.start_point, boost.span_ms) = (now, then_ms);
            boost.end_at = (then_ms > 0).then_some(now + then_ms);
            todo.push(Do::Play(everything.clone()));
            todo.push(Do::Tick(json!({ "appids": everything, "startedAt": now, "durationMs": then_ms })));
            return todo;
        };
        staged.step_ms = u64::from(step.to_min - step.from_min) * 60_000;
        staged.started_at = now;
        run.next_at = now + staged.step_ms;
        run.ledger.active.clone_from(&step.ids);
        let line = format!(
            "[{label}] hour sync step {}/{}: {} games {}min -> {}min",
            staged.i + 1,
            staged.steps.len(),
            step.ids.len(),
            step.from_min,
            step.to_min
        );
        let (started_at, step_ms) = (staged.started_at, staged.step_ms);
        todo.push(Do::Info(line));
        todo.push(Do::Play(step.ids.clone()));
        todo.push(Do::Sync(sync_json(run, true, false, now)));
        todo.push(Do::Tick(json!({ "appids": step.ids, "startedAt": started_at, "durationMs": step_ms, "sync": true })));
        todo
    });
    perform(app, id, todo);
}

fn perform(app: &AppHandle, id: &str, todo: Vec<Do>) {
    let state = app.state::<App>();
    for what in todo {
        match what {
            Do::Play(ids) => {
                state.with_jobs(id, |j| j.boost_play.clone_from(&ids));
                if let Some(engine) = state.session_engine(id) {
                    engine.play(Owner::Hours, &ids);
                }
            }
            Do::Tick(mut payload) => {
                payload["running"] = true.into();
                payload["activeAppids"] = state.session_engine(id).map(|e| e.open_games(Owner::Hours)).unwrap_or_default().into();
                broadcast(app, id, "boost:tick", payload);
            }
            Do::Sync(payload) => broadcast(app, id, "boost:sync", payload),
            Do::Info(line) => state.log.write(crate::log::Level::Info, &line),
            Do::Event(kind, title, text, status) => feed_event(app, id, kind, title, text, status),
            Do::Finish(cause, defer) => finish(app, id, cause, defer),
            Do::TimeUp => time_up(app, id),
        }
    }
}

/// The once-a-second step of hour boosting on an account. `earning`: connected and no game of the account open elsewhere.
pub fn step(app: &AppHandle, id: &str, now: u64, earning: bool) {
    let state = app.state::<App>();
    let mut sync_now = false;
    let todo = state.with_jobs(id, |j| {
        let mut todo = Vec::new();
        let Some(boost) = j.boost.as_mut() else { return todo };
        if let Some(run) = boost.sync.as_mut() {
            // the time without earning is not credited (Steam does not count it); a staged step gets that much longer
            match (earning, run.dropped_at) {
                (false, None) => {
                    run.ledger.count(now);
                    run.dropped_at = Some(now);
                }
                (true, Some(at)) => {
                    let lost = now.saturating_sub(at);
                    run.ledger.skip_to(now);
                    run.dropped_at = None;
                    if let Some(st) = run.staged.as_mut() {
                        run.next_at += lost;
                        st.started_at += lost;
                    }
                }
                _ => {}
            }
            // the percentages on screen move between two events too
            if now >= run.beat_at {
                run.beat_at = now + SYNC_BEAT_MS;
                todo.push(Do::Sync(sync_json(run, true, false, now)));
            }
            sync_now = now >= run.next_at;
        }
        if let Some((next, at, every)) = boost.stagger.filter(|(_, at, _)| now >= *at) {
            let all = boost.appids.clone();
            todo.push(Do::Play(all[..=next.min(all.len() - 1)].to_vec()));
            todo.push(Do::Tick(json!({ "appids": all, "startedAt": boost.start_point, "durationMs": boost.span_ms })));
            boost.stagger = (next + 1 < all.len()).then_some((next + 1, at + every, every));
        }
        if boost.end_at.is_some_and(|end| now >= end) {
            boost.end_at = None;
            todo.push(Do::TimeUp);
        }
        todo
    });
    perform(app, id, todo);
    if sync_now {
        sync_due(app, id, now, false);
    }
    let out = state.with_jobs(id, |j| j.hours.as_mut().filter(|f| f.running).map(|f| (f.step(now), f.tick(now))));
    if let Some((out, tick)) = out {
        handle_sequential(app, id, out);
        if let Some(tick) = tick {
            let open = state.session_engine(id).map(|e| e.open_games(Owner::Sequential)).unwrap_or_default();
            broadcast(app, id, "hoursFarm:tick", tick_json(&tick, open));
        }
    }
}

/// Another device plays a game of the account: the boost timer and the sequential clocks stand still until it ends.
pub fn playing_elsewhere(app: &AppHandle, id: &str, blocked: bool) {
    let state = app.state::<App>();
    let now = now_ms();
    let out = state.with_jobs(id, |j| {
        if let Some(b) = j.boost.as_mut() {
            match (blocked, b.end_at, b.held) {
                (true, Some(end), _) => (b.held, b.end_at) = (Some((end.saturating_sub(now).max(1000), now)), None),
                (false, _, Some((left, at))) => {
                    b.start_point += now.saturating_sub(at);
                    (b.held, b.end_at) = (None, Some(now + left));
                }
                _ => {}
            }
        }
        let farm = j.hours.as_mut()?;
        if blocked {
            farm.hold(now);
            None
        } else {
            Some(farm.release(now))
        }
    });
    if let Some(out) = out {
        handle_sequential(app, id, out);
    }
}

/// A new engine knows nothing of the games: they are given again.
pub fn games_again(app: &AppHandle, id: &str) {
    let state = app.state::<App>();
    let Some(engine) = state.session_engine(id) else { return };
    let (boost, sequential) =
        state.with_jobs(id, |j| (j.boost_play.clone(), j.hours.as_ref().filter(|f| f.running).map(|_| j.sequential_play.clone())));
    if !boost.is_empty() && state.with_jobs(id, |j| boost_running(j)) {
        engine.play(Owner::Hours, &boost);
    }
    if let Some(ids) = sequential.filter(|s| !s.is_empty()) {
        engine.play(Owner::Sequential, &ids);
    }
}

// ---- sequential boosting ----

fn handle_sequential(app: &AppHandle, id: &str, out: Vec<Out>) {
    let state = app.state::<App>();
    for o in out {
        match o {
            Out::Play(ids) => {
                state.with_jobs(id, |j| j.sequential_play.clone_from(&ids));
                if let Some(engine) = state.session_engine(id) {
                    engine.play(Owner::Sequential, &ids);
                }
            }
            Out::Note(name, detail) => state.log.event(id, name, &detail),
            Out::Stopped { cause, was_running } => {
                state.with_jobs(id, |j| j.sequential_play.clear());
                if let Some(engine) = state.session_engine(id) {
                    engine.play(Owner::Sequential, &[]);
                }
                broadcast(app, id, "hoursFarm:tick", json!({ "running": false, "cause": cause.name(), "wasRunning": was_running }));
                if !was_running {
                    continue;
                }
                if cause == Cause::Finished {
                    feed_event(app, id, "boostFinished", "Saat Yükseltici", "Sıralı kuyruk tamamlandı.", "Başarılı");
                }
                if cause != Cause::Boost && cause != Cause::Setting {
                    jobs::resume_farm(app, id, false);
                }
            }
        }
    }
}

/// Hour Booster with "simultaneous" off: the games one by one, `duration_ms` each.
/// `from`: where a run written down at the end of the app was.
pub fn start_sequential(app: &AppHandle, id: &str, games: Vec<Game>, duration_ms: u64, looping: bool, from: Option<Place>) -> Value {
    let state = app.state::<App>();
    if state.engine(id).is_none() {
        return json!({ "ok": false, "error": "Bağlı değil." });
    }
    if state.with_jobs(id, |j| boost_running(j)) {
        finish(app, id, "sequential", true);
    }
    if state.setting_for(id, "pauseFarmOnBoost") == true {
        jobs::delay_farm(app, id, "sequential hour boosting");
    }
    // the order shows on the profile here, so shuffling only means something in this mode
    let options = Options { looping, shuffle: state.setting_for(id, "shuffleBoost") == true, ..Options::default() };
    let mut farm = Farm::start(Mode::Sequential, games, duration_ms, options, from, now_ms());
    let out = farm.take();
    state.with_jobs(id, |j| j.hours = Some(farm));
    handle_sequential(app, id, out);
    json!({ "ok": true })
}

pub fn stop_sequential(app: &AppHandle, id: &str, cause: Cause) {
    let out = app.state::<App>().with_jobs(id, |j| {
        j.hours.as_mut().filter(|f| f.running).map(|f| {
            f.stop(cause);
            f.take()
        })
    });
    if let Some(out) = out {
        handle_sequential(app, id, out);
    }
}

/// Every hour job of an account ends.
pub fn stop_all(app: &AppHandle, id: &str) {
    app.state::<App>().with_jobs(id, |j| j.boost_wait = None);
    stop_sequential(app, id, Cause::User);
    finish(app, id, "user", true);
}

// ---- settings that reach a running job ----

/// "Max games at once" changed: a simultaneous boost stops for a moment and goes on with the new cut of the chosen games. Shuffling in
/// sequential boosting takes effect on the next round.
pub fn settings_changed(app: &AppHandle, id: &str, keys: &[&String]) -> Vec<Value> {
    let state = app.state::<App>();
    let label = state.account_label(id);
    let has = |key: &str| keys.iter().any(|k| *k == key);
    let mut applied = Vec::new();
    let now = now_ms();
    if has("boostMaxGames") {
        let limit = number(state, id, "boostMaxGames").clamp(1.0, 32.0) as usize;
        let again = state.with_jobs(id, |j| {
            let b = j.boost.as_ref().filter(|b| b.sync.is_none())?;
            let all = b.request.all.clone().or_else(|| b.request.games.clone()).unwrap_or_else(|| {
                b.request.appids.iter().map(|a| Game { app_id: *a, name: format!("App {a}"), remaining: 0, playtime_min: 0 }).collect()
            });
            let cut: Vec<Game> = all.into_iter().take(limit).collect();
            let ids: Vec<u32> = cut.iter().map(|g| g.app_id).collect();
            (ids != b.appids).then(|| Request { appids: ids, games: Some(cut), from: Some(b.start_point), ..b.request.clone() })
        });
        if let Some(request) = again {
            finish(app, id, "setting", true);
            state.with_jobs(id, |j| j.boost_wait = Some((now + jobs::SETTING_PAUSE_MS, request)));
            applied.push(json!({ "steamID": id, "accountRef": label, "is": "hours", "how": "paused" }));
        }
    }
    if has("shuffleBoost") {
        let on = state.setting_for(id, "shuffleBoost") == true;
        let changed = state.with_jobs(id, |j| j.hours.as_mut().filter(|f| f.running).map(|f| f.set_shuffle(on)).is_some());
        if changed {
            applied.push(json!({ "steamID": id, "accountRef": label, "is": "sequential", "how": "instant" }));
        }
    }
    if has("pauseFarmOnBoost") {
        let busy = state.with_jobs(id, |j| running(j));
        if state.setting_for(id, "pauseFarmOnBoost") == true && busy {
            if jobs::delay_farm(app, id, "setting: pause while boosting hours") {
                applied.push(json!({ "steamID": id, "accountRef": label, "is": "card", "how": "delayed" }));
            }
        } else if state.setting_for(id, "pauseFarmOnBoost") != true && state.with_jobs(id, |j| j.waiting.is_some()) {
            jobs::resume_farm(app, id, true);
            applied.push(json!({ "steamID": id, "accountRef": label, "is": "card", "how": "resumed" }));
        }
    }
    applied
}

/// A boost paused for a setting goes on when its moment comes.
pub fn waited(app: &AppHandle, id: &str, now: u64) {
    let state = app.state::<App>();
    let due = state.with_jobs(id, |j| {
        if !j.boost_wait.as_ref().is_some_and(|(at, _)| now >= *at) {
            return None;
        }
        j.boost_wait.take().map(|(_, r)| r).filter(|_| !boost_running(j))
    });
    let Some(request) = due else { return };
    if state.engine(id).is_none() {
        jobs::resume_farm(app, id, false);
        return;
    }
    start(app, id, request);
}

// ---- when the cards are done ----

/// "When all cards are collected: start hour boosting": the remembered hour-boost list starts, as the page would start it without sync.
pub async fn after_cards(app: &AppHandle, id: &str) {
    let state = app.state::<App>();
    let label = state.account_label(id);
    let Some(engine) = state.engine(id) else { return };
    if state.with_jobs(id, |j| running(j) || crate::realistic::running(j)) {
        return;
    }
    let ids: Vec<u32> = state
        .with_data(id, |r| {
            r.get("boostGameIds").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| u32::try_from(v.as_u64()?).ok()).collect())
        })
        .unwrap_or_default();
    if ids.is_empty() {
        state.log.write(crate::log::Level::Info, &format!("[{label}] cards done, no hour-boost list saved: nothing to start"));
        let text = "Saat yükseltme listesi boş olduğu için başlatılmadı.";
        let event =
            json!({ "typeName": "cardStopped", "feedEntry": { "kind": "card", "title": "Kart Düşürme", "text": text, "status": "Uyarı" } });
        crate::session::account_event(app, id, event);
        return;
    }
    let owned = match engine.owned_games().await {
        Ok(owned) => owned,
        Err(e) => {
            let why = state.explain(&e);
            state.log.write(crate::log::Level::Warn, &format!("[{label}] starting hour boosting after the cards failed: {why}"));
            return;
        }
    };
    let limit = number(state, id, "boostMaxGames").clamp(1.0, 32.0) as usize;
    let games: Vec<Game> = ids
        .iter()
        .filter_map(|a| owned.iter().find(|o| o.app_id == *a))
        .take(limit)
        .map(|o| Game { app_id: o.app_id, name: o.name.clone(), remaining: 0, playtime_min: o.playtime_min })
        .collect();
    if games.is_empty() || state.with_jobs(id, |j| running(j) || crate::realistic::running(j)) {
        return;
    }
    let count = games.len();
    let request = Request { appids: games.iter().map(|g| g.app_id).collect(), duration_ms: 0, games: Some(games), all: None, from: None };
    start(app, id, request);
    state.log.write(crate::log::Level::Info, &format!("[{label}] cards done: hour boosting started ({count} games)"));
    feed_event(app, id, "boostStarted", "Saat Yükseltme", "Kartlar bitti; saat yükseltme başladı.", "Çalışıyor");
}

// ---- the Hour Booster page ----

async fn sync_plan(app: &AppHandle, id: &str, arg: &Value) -> Value {
    let state = app.state::<App>();
    let games = jobs::games_from(&arg["games"]);
    if games.is_empty() {
        return json!({ "ok": false, "error": "Oyun seçilmedi." });
    }
    let target_min = match arg["mode"].as_str() {
        Some("manual") => {
            let hours = arg["targetHours"].as_f64().or_else(|| arg["targetHours"].as_str()?.trim().parse().ok()).unwrap_or(0.0);
            (hours * 60.0).round().max(0.0) as u32
        }
        Some("library") => {
            let Some(engine) = state.engine(id) else { return json!({ "ok": false, "error": "Bağlı değil." }) };
            match engine.owned_games().await {
                Ok(owned) => {
                    let most = owned.iter().map(|g| g.playtime_min).max().unwrap_or(0);
                    // the highest playtime of this account's library is kept with the account
                    state.with_data(id, |r| {
                        if !r.get("jobSettings").is_some_and(Value::is_object) {
                            r.insert("jobSettings".into(), json!({}));
                        }
                        r["jobSettings"]["boostSyncLibraryMaxMin"] = most.into();
                    });
                    data::save_soon(app, id);
                    most
                }
                Err(e) => return json!({ "ok": false, "error": state.explain(&e) }),
            }
        }
        _ => games.iter().map(|g| g.playtime_min).max().unwrap_or(0),
    };
    let wanted = wants(&games);
    let behind = games.iter().filter(|g| g.playtime_min < target_min).count();
    if state.setting_for(id, "boostSyncStrategy") == "staged" {
        let steps = sync::steps(&wanted, target_min);
        let listed: Vec<Value> =
            steps.iter().map(|s| json!({ "count": s.ids.len(), "ids": s.ids, "fromMin": s.from_min, "toMin": s.to_min })).collect();
        return json!({ "ok": true, "strategyName": "staged", "targetMin": target_min, "totalMs": sync::steps_ms(&steps), "steps": listed, "behind": behind });
    }
    let plan = sync::plan(&wanted, target_min, sync::MOST_GAMES);
    let name = |a: u32| games.iter().find(|g| g.app_id == a).map_or_else(|| format!("App {a}"), |g| g.name.clone());
    let finishes: Vec<Value> = plan.finishes.iter().map(|(a, ms)| json!({ "appid": a, "name": name(*a), "finishMs": ms })).collect();
    json!({
        "ok": true, "strategyName": "parallel", "targetMin": target_min, "totalMs": plan.total_ms, "limit": sync::MOST_GAMES,
        "behind": behind, "stageCount": plan.stages, "firstActive": behind.min(sync::MOST_GAMES), "finishTimes": finishes, "steps": [],
    })
}

pub async fn answer(app: &AppHandle, channel: &str, arg: &Value) -> Option<Value> {
    let state = app.state::<App>();
    let id = state.active();
    let some = !id.is_empty();
    Some(match channel {
        "engine:boostStart" => {
            if some {
                state.with_jobs(&id, |j| j.boost_wait = None);
                let games = arg["games"].is_array().then(|| jobs::games_from(&arg["games"]));
                let all = arg["allItems"].as_array().filter(|a| !a.is_empty()).map(|_| jobs::games_from(&arg["allItems"]));
                let appids = arg["appids"].as_array().into_iter().flatten().filter_map(|v| u32::try_from(v.as_u64()?).ok()).collect();
                let duration_ms = arg["durationMs"].as_f64().unwrap_or(0.0).max(0.0) as u64;
                start(app, &id, Request { appids, duration_ms, games, all, from: None });
            }
            Value::Null
        }
        "engine:boostStop" => {
            if some {
                state.with_jobs(&id, |j| j.boost_wait = None);
                finish(app, &id, "user", false);
            }
            Value::Null
        }
        "engine:boostSyncPlan" => sync_plan(app, &id, arg).await,
        "engine:boostStartSeq" => {
            if some {
                let duration_ms = arg["durationMs"].as_f64().unwrap_or(0.0).max(0.0) as u64;
                start_sequential(app, &id, jobs::games_from(&arg["games"]), duration_ms, arg["loop"] != false, None);
            }
            Value::Null
        }
        "engine:boostStopSeq" => {
            if some {
                stop_sequential(app, &id, Cause::User);
            }
            Value::Null
        }
        _ => return None,
    })
}

/// The games of a running boost, for the account list and the overview.
pub fn detail(j: &Jobs) -> Option<Value> {
    if let Some(b) = &j.boost {
        return Some(b.detail());
    }
    let farm = j.hours.as_ref().filter(|f| f.running)?;
    let names: Vec<String> = farm.games.iter().map(|g| g.name.clone()).collect();
    Some(json!({ "kind": "hours", "games": names.iter().take(2).collect::<Vec<_>>(), "more": names.len().saturating_sub(2) }))
}
