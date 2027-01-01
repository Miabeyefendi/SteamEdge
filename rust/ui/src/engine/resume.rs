//! Jobs that survive a restart. A job that is running when the app ends is written to settings/resume.json and starts again where it left off when
//! its account connects again (Settings > General > "Resume unfinished jobs"). The rules and the file are those of src/core/resumeJobs.js and
//! src/backend/resume.js, so a file of either version is read by the other. The time the app was not running does not count.

use crate::host::{AppHandle, Manager};
use crate::log::Level;
use crate::{App, hours, jobs, now_ms, realistic, session, window};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;
use steam_core::farm::{Mode, Place};

const FILE: &str = "resume.json";
const FILE_VERSION: u64 = 1;
const SAVE_EVERY: Duration = Duration::from_secs(30);
// an entry older than this is not resumed: whoever left a job running a week ago is not expecting it to start by itself
const MAX_AGE_MS: u64 = 7 * 24 * 3600 * 1000;
const MAX_GAMES: usize = 3000;
const MAX_SPAN_MS: f64 = 999.0 * 3600.0 * 1000.0;
const MIN_REALISTIC_MS: f64 = 60_000.0;
const MONTH_MS: f64 = 30.0 * 24.0 * 3600.0 * 1000.0;

#[derive(Default)]
struct Store {
    // written by an earlier run, not started again yet
    pending: BTreeMap<String, Value>,
    // what the file holds as far as is known: Some("") no file, None not known
    on_disk: Option<String>,
    // the app is ending and the last write was made
    ended: bool,
    // the setting is off and the file was removed
    wiped: bool,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);

fn with<R>(work: impl FnOnce(&mut Store) -> R) -> R {
    work(STORE.lock().unwrap().get_or_insert_with(Store::default))
}

fn enabled(state: &App) -> bool {
    state.settings.lock().unwrap().value("resumeJobs") != false
}

// ---- reading back: the file may be anything, only what is well formed and recent is taken ----

fn clamp(v: &Value, lo: f64, hi: f64, fallback: f64) -> f64 {
    let n = v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()));
    n.filter(|n| n.is_finite()).map_or(fallback, |n| n.clamp(lo, hi))
}

fn whole_id(v: &Value) -> Option<u64> {
    v.as_f64().filter(|n| n.fract() == 0.0 && *n > 0.0 && *n < 4_294_967_296.0).map(|n| n as u64)
}

fn plain_game(g: &Value) -> Option<Value> {
    let g = g.as_object()?;
    let appid = whole_id(g.get("appid")?)?;
    let mut out = Map::new();
    out.insert("appid".into(), appid.into());
    for (k, v) in g.iter().take(24) {
        let good = k != "appid"
            && k.len() <= 32
            && k.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
            && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !good {
            continue;
        }
        match v {
            Value::String(s) => {
                out.insert(k.clone(), s.chars().take(120).collect::<String>().into());
            }
            Value::Number(_) | Value::Bool(_) => {
                out.insert(k.clone(), v.clone());
            }
            _ => {}
        }
    }
    Some(Value::Object(out))
}

fn plain_games(list: &Value) -> Vec<Value> {
    list.as_array().into_iter().flatten().take(MAX_GAMES).filter_map(plain_game).collect()
}

fn sanitize_entry(raw: &Value, now: u64) -> Option<Value> {
    let raw = raw.as_object()?;
    let saved_at = raw.get("savedAt").and_then(Value::as_f64).filter(|n| n.is_finite() && *n > 0.0)?.min(now as f64) as u64;
    if now - saved_at > MAX_AGE_MS {
        return None;
    }
    let mut out = Map::new();
    out.insert("savedAt".into(), saved_at.into());
    let get = |k: &str| raw.get(k).filter(|v| v.is_object()).cloned().unwrap_or(Value::Null);
    let f = get("farm");
    let mode = f["mode"].as_str().unwrap_or_default();
    if !mode.is_empty() && mode.len() <= 32 && mode.chars().all(|c| c.is_ascii_alphabetic()) {
        let games = plain_games(&f["games"]);
        if !games.is_empty() {
            out.insert(
                "farm".into(),
                json!({
                    "mode": mode, "games": games, "durationMs": clamp(&f["durationMs"], 0.0, MAX_SPAN_MS, 0.0),
                    "index": clamp(&f["index"], 0.0, MAX_GAMES as f64, 0.0).floor(), "passedMs": clamp(&f["passedMs"], 0.0, MAX_SPAN_MS, 0.0),
                    "sessionElapsedMs": clamp(&f["sessionElapsedMs"], 0.0, MONTH_MS, 0.0), "paused": f["paused"].as_bool().unwrap_or(false),
                }),
            );
        }
    }
    let b = get("boost");
    let appids: Vec<u64> = b["appids"].as_array().into_iter().flatten().filter_map(whole_id).take(64).collect();
    if !appids.is_empty() {
        let list = |v: &Value| if v.is_array() { json!(plain_games(v)) } else { Value::Null };
        out.insert(
            "boost".into(),
            json!({
                "appids": appids, "durationMs": clamp(&b["durationMs"], 0.0, MAX_SPAN_MS, 0.0), "games": list(&b["games"]), "allItems": list(&b["allItems"]),
                "sync": b["sync"].as_bool().unwrap_or(false), "elapsedMs": clamp(&b["elapsedMs"], 0.0, MAX_SPAN_MS, 0.0),
            }),
        );
    }
    let q = get("sequential");
    let games = plain_games(&q["games"]);
    if !games.is_empty() {
        out.insert(
            "sequential".into(),
            json!({
                "games": games, "durationMs": clamp(&q["durationMs"], 0.0, MAX_SPAN_MS, 0.0), "loop": q["loop"] != false,
                "index": clamp(&q["index"], 0.0, MAX_GAMES as f64, 0.0).floor(), "passedMs": clamp(&q["passedMs"], 0.0, MAX_SPAN_MS, 0.0),
                "sessionElapsedMs": clamp(&q["sessionElapsedMs"], 0.0, MONTH_MS, 0.0),
            }),
        );
    }
    let r = get("realistic");
    let games: Vec<Value> = r["games"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|g| {
            let appid = whole_id(&g["appid"])?;
            let left = g["left"].as_f64().filter(|l| *l >= 1.0)?;
            let name: String = g["name"].as_str().unwrap_or_default().chars().take(120).collect();
            Some(json!({ "appid": appid, "name": name, "left": left.floor().min(100_000.0) }))
        })
        .take(64)
        .collect();
    if !games.is_empty() {
        let options = if r["options"].is_object() && r["options"].to_string().len() <= 20_000 { r["options"].clone() } else { json!({}) };
        out.insert(
            "realistic".into(),
            json!({ "games": games, "remainingMs": clamp(&r["remainingMs"], MIN_REALISTIC_MS, MAX_SPAN_MS, MIN_REALISTIC_MS), "options": options }),
        );
    }
    (out.len() > 1).then_some(Value::Object(out))
}

fn sanitize_file(raw: &Value, now: u64) -> BTreeMap<String, Value> {
    if raw["v"] != FILE_VERSION {
        return BTreeMap::new();
    }
    let Some(accounts) = raw["accounts"].as_object() else { return BTreeMap::new() };
    accounts
        .iter()
        .take(50)
        .filter(|(id, _)| (5..=20).contains(&id.len()) && id.chars().all(|c| c.is_ascii_digit()))
        .filter_map(|(id, e)| Some((id.clone(), sanitize_entry(e, now)?)))
        .collect()
}

// ---- writing down ----

fn describe(j: &mut jobs::Jobs, now: u64) -> Option<Value> {
    let mut out = Map::new();
    if let Some(farm) = jobs::farm_saved(j, now) {
        out.insert("farm".into(), farm);
    }
    let (boost, sequential) = hours::saved(j, now);
    if let Some(b) = boost {
        out.insert("boost".into(), b);
    }
    if let Some(q) = sequential {
        out.insert("sequential".into(), q);
    }
    if let Some(r) = realistic::saved(j, now) {
        out.insert("realistic".into(), r);
    }
    if out.is_empty() {
        return None;
    }
    out.insert("savedAt".into(), now.into());
    Some(Value::Object(out))
}

fn body(accounts: &BTreeMap<String, Value>) -> Value {
    json!({ "v": FILE_VERSION, "accounts": accounts })
}

fn clear(state: &App, s: &mut Store) {
    s.pending.clear();
    s.on_disk = Some(String::new());
    state.storage.remove(FILE);
}

/// Writes what runs now. `last`: the app is ending; what happens while it closes must not change the file.
pub fn save(app: &AppHandle, last: bool) {
    let state = app.state::<App>();
    let now = now_ms();
    let on = enabled(state);
    let live: BTreeMap<String, Value> = if on {
        state.jobs.lock().unwrap().iter_mut().filter_map(|(id, j)| Some((id.clone(), describe(j, now)?))).collect()
    } else {
        BTreeMap::new()
    };
    with(|s| {
        if s.ended {
            return;
        }
        if last {
            s.ended = true;
        }
        if !on {
            if !s.wiped {
                clear(state, s);
                s.wiped = true;
            }
            return;
        }
        s.wiped = false;
        // what an account wrote down earlier and has not started again yet stays, unless it runs something now
        for id in live.keys() {
            s.pending.remove(id);
        }
        let mut accounts = s.pending.clone();
        accounts.extend(live.clone());
        if accounts.is_empty() {
            if s.on_disk.as_deref() != Some("") {
                clear(state, s);
            }
            return;
        }
        let file = body(&accounts);
        let text = file.to_string();
        // running jobs change the file every time; entries that only wait are written once
        if live.is_empty() && s.on_disk.as_deref() == Some(text.as_str()) {
            return;
        }
        s.on_disk = Some(text);
        if let Err(e) = state.storage.write(FILE, &file) {
            state.log.write(Level::Warn, &format!("resume: not written: {e}"));
        }
    });
}

/// At the start, before the accounts connect: what an earlier run left running is read first.
pub fn start_up(app: &AppHandle) {
    let state = app.state::<App>();
    if enabled(state) {
        let read = state.storage.read_loose(FILE);
        let (pending, on_disk) = match read {
            crate::storage::Read::Found(raw) => {
                let pending = sanitize_file(&raw, now_ms());
                let text = (!pending.is_empty()).then(|| body(&pending).to_string());
                (pending, text)
            }
            _ => (BTreeMap::new(), Some(String::new())),
        };
        if !pending.is_empty() {
            state.log.write(Level::Info, &format!("resume: {} account(s) left jobs running last time", pending.len()));
        }
        with(|s| (s.pending, s.on_disk) = (pending, on_disk));
    } else {
        with(|s| {
            clear(state, s);
            s.wiped = true;
        });
    }
    let app = app.clone();
    crate::host::async_runtime::spawn(async move {
        let mut every = tokio::time::interval(SAVE_EVERY);
        every.tick().await;
        loop {
            every.tick().await;
            save(&app, false);
        }
    });
}

/// An account that had to stop its jobs without the app ending (Steam refused its login): they wait for its next connection, as after a restart.
pub fn keep(app: &AppHandle, id: &str) {
    let now = now_ms();
    if let Some(entry) = app.state::<App>().with_jobs(id, |j| describe(j, now)) {
        with(|s| s.pending.insert(id.to_owned(), entry));
    }
}

/// Every local file goes (the danger zone): nothing is written down any more until the next start.
pub fn clear_all(app: &AppHandle) {
    let state = app.state::<App>();
    with(|s| {
        clear(state, s);
        s.ended = true;
    });
}

/// What an account that is gone had left running is not started again.
pub fn forget(id: &str) {
    with(|s| s.pending.remove(id));
}

// ---- starting again ----

fn games_of(v: &Value) -> Vec<steam_core::farm::Game> {
    jobs::games_from(v)
}

fn place_of(v: &Value, now: u64) -> Place {
    let n = |k: &str| v[k].as_f64().unwrap_or(0.0).max(0.0) as u64;
    Place { index: n("index") as usize, passed_ms: n("passedMs"), session_start: now.saturating_sub(n("sessionElapsedMs")) }
}

// "Hour boosting (Counter-Strike 2)" and the like: the message names what runs again
fn resumed_text(state: &App, id: &str) -> String {
    let detail = state.with_jobs(id, |j| j.detail());
    let parts: Vec<String> = detail
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| {
            let title = match d["kind"].as_str().unwrap_or_default() {
                "card" => state.t("Kart Düşürme"),
                "hours" => state.t("Saat Yükseltme"),
                "realistic" => state.t("Gerçekçi Mod"),
                other => other.to_owned(),
            };
            let games: Vec<&str> = d["games"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let more = d["more"].as_u64().unwrap_or(0);
            if games.is_empty() {
                title
            } else {
                format!("{title} ({}{})", games.join(", "), if more > 0 { format!(" +{more}") } else { String::new() })
            }
        })
        .collect();
    if parts.is_empty() { "-".into() } else { parts.join(" · ") }
}

/// The account is connected: what it was doing when the app ended starts again. The entry stays until the account is connected and the page is up,
/// so a connection lost in between does not lose it; an account on which the user started something already is left alone.
pub fn after_connect(app: &AppHandle, id: &str) {
    let state = app.state::<App>();
    if !enabled(state) || with(|s| !s.pending.contains_key(id)) {
        return;
    }
    let (app, id) = (app.clone(), id.to_owned());
    crate::host::async_runtime::spawn(async move {
        // the page has to be listening before the first tick of a job reaches it: a boost sends one at its start
        let since = now_ms();
        while !window::page_loaded() && now_ms() - since < 60_000 {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
        run(&app, &id).await;
    });
}

async fn run(app: &AppHandle, id: &str) {
    let state = app.state::<App>();
    let label = state.account_label(id);
    let Some(engine) = state.engine(id) else { return };
    let Some(entry) = with(|s| s.pending.remove(id)) else { return };
    // the file is rewritten before anything starts: if starting a job took the app down, the same job must not start again at every start
    save(app, false);
    if state.with_jobs(id, |j| j.running() || j.waiting.is_some()) {
        state.log.write(Level::Info, &format!("[{label}] resume: skipped, something is running already"));
        return;
    }
    let now = now_ms();
    let kinds: Vec<&str> = ["farm", "boost", "sequential", "realistic"].into_iter().filter(|k| entry[*k].is_object()).collect();
    state.log.write(Level::Info, &format!("[{label}] resume: {}", kinds.join(", ")));
    let mut started = Vec::new();
    let mut failed: Vec<(&str, String)> = Vec::new();
    let mut note = |kind: &'static str, reply: Value| {
        if reply["ok"] == false {
            failed.push((kind, reply["error"].as_str().unwrap_or_default().to_owned()));
        } else {
            started.push(kind);
        }
    };
    // the order they were started in by hand: card farming first, then whatever pauses it, and a paused farm is put back last
    let farm = &entry["farm"];
    let mode = farm["mode"].as_str().and_then(Mode::parse);
    if farm.is_object() && farm["paused"] != true {
        let ok = mode.is_some_and(|m| {
            jobs::start_farm(
                app,
                id,
                m,
                games_of(&farm["games"]),
                farm["durationMs"].as_f64().unwrap_or(0.0) as u64,
                Some(place_of(farm, now)),
            )
        });
        note("farm", if ok { json!({ "ok": true }) } else { json!({ "ok": false, "error": "Bağlı değil." }) });
    }
    let b = &entry["boost"];
    let duration = b["durationMs"].as_f64().unwrap_or(0.0) as u64;
    let elapsed = b["elapsedMs"].as_f64().unwrap_or(0.0) as u64;
    let sync = b["sync"] == true;
    if b.is_object() && !(duration > 0 && !sync && elapsed >= duration) {
        let mut games = b["games"].is_array().then(|| games_of(&b["games"]));
        let mut all = b["allItems"].is_array().then(|| games_of(&b["allItems"]));
        // a boost that synchronises plans its length from the playtimes: they moved while it ran, so they are read again
        if sync && let Ok(owned) = engine.owned_games().await {
            let minutes: std::collections::HashMap<u32, u32> = owned.iter().map(|g| (g.app_id, g.playtime_min)).collect();
            for g in games.iter_mut().chain(all.iter_mut()).flatten() {
                if let Some(m) = minutes.get(&g.app_id) {
                    g.playtime_min = *m;
                }
            }
        }
        let appids = b["appids"].as_array().into_iter().flatten().filter_map(|a| a.as_u64().and_then(|a| u32::try_from(a).ok())).collect();
        let request = hours::Request { appids, duration_ms: duration, games, all, from: (!sync).then(|| now.saturating_sub(elapsed)) };
        note("boost", hours::start(app, id, request));
    }
    let q = &entry["sequential"];
    if q.is_object() {
        let reply = hours::start_sequential(
            app,
            id,
            games_of(&q["games"]),
            q["durationMs"].as_f64().unwrap_or(0.0) as u64,
            q["loop"] != false,
            Some(place_of(q, now)),
        );
        note("sequential", reply);
    }
    let r = &entry["realistic"];
    if r.is_object() {
        // what is left of the target goes in as each game's target and the time left as the span: the same plan, shorter. The unlocks already made
        // are read from Steam again, so nothing is unlocked twice
        let list = r["games"].as_array().cloned().unwrap_or_default();
        let goal: Map<String, Value> = list.iter().map(|g| (g["appid"].to_string(), g["left"].clone())).collect();
        let mut options = r["options"].as_object().cloned().unwrap_or_default();
        options.insert("goalAuto".into(), false.into());
        options.insert("autoSpan".into(), false.into());
        options.insert("goalValue".into(), 0.into());
        options.insert("goalByGame".into(), Value::Object(goal));
        let request = json!({
            "gameEntries": list.iter().map(|g| g["appid"].clone()).collect::<Vec<_>>(), "spanMs": r["remainingMs"], "optionList": options,
        });
        note("realistic", realistic::start_for(app, id, &request, true).await);
    }
    if farm.is_object() && farm["paused"] == true {
        match mode {
            Some(m) => {
                jobs::hold_farm(
                    app,
                    id,
                    m,
                    games_of(&farm["games"]),
                    farm["durationMs"].as_f64().unwrap_or(0.0) as u64,
                    place_of(farm, now),
                );
                note("farm", json!({ "ok": true }));
            }
            None => note("farm", json!({ "ok": false })),
        }
    }
    for (kind, error) in &failed {
        let why = if error.is_empty() { String::new() } else { format!(": {error}") };
        state.log.write(Level::Warn, &format!("[{label}] resume: {kind} did not start{why}"));
    }
    if !started.is_empty() {
        let text = state.t("Kaldığı yerden sürdürüldü: #").replacen('#', &resumed_text(state, id), 1);
        session::account_event(
            app,
            id,
            json!({ "typeName": "jobsResumed", "feedEntry": { "kind": "card", "title": "Yarım kalan işler", "text": text, "status": "Çalışıyor" }, "resumed": true }),
        );
    } else if !failed.is_empty() {
        session::account_event(
            app,
            id,
            json!({ "typeName": "jobsResumeFailed", "feedEntry": { "kind": "card", "title": "Yarım kalan işler", "text": "Yarım kalan iş sürdürülemedi.", "status": "Uyarı" } }),
        );
    }
    save(app, false);
    if state.active() == id {
        let (app, id) = (app.clone(), id.to_owned());
        crate::host::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            jobs::send_status(&app, &id);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_read_back_safely() {
        let now = 1_000_000_000_000;
        let raw = json!({ "v": 1, "accounts": {
            "76561198000000001": { "savedAt": now - 1000,
                "farm": { "mode": "most", "games": [{ "appid": 10, "name": "A", "remaining": 2, "bad key": 1, "obj": {} }, { "appid": -1 }], "durationMs": 5e9, "index": 2.7 },
                "boost": { "appids": [730, "x", 0], "durationMs": 3600000, "elapsedMs": 100, "sync": false },
                "realistic": { "games": [{ "appid": 20, "left": 0 }, { "appid": 30, "name": "B", "left": 4.6 }], "remainingMs": 10 } },
            "76561198000000002": { "savedAt": now - MAX_AGE_MS - 1, "farm": { "mode": "most", "games": [{ "appid": 1 }] } },
            "abc": { "savedAt": now } } });
        let read = sanitize_file(&raw, now);
        assert_eq!(read.len(), 1);
        let e = &read["76561198000000001"];
        assert_eq!(e["farm"]["games"], json!([{ "appid": 10, "name": "A", "remaining": 2 }]));
        assert_eq!((e["farm"]["index"].as_f64(), e["farm"]["durationMs"].as_f64()), (Some(2.0), Some(MAX_SPAN_MS)));
        assert_eq!(e["boost"]["appids"], json!([730]));
        assert_eq!(e["realistic"]["games"], json!([{ "appid": 30, "name": "B", "left": 4.0 }]));
        assert_eq!(e["realistic"]["remainingMs"].as_f64(), Some(MIN_REALISTIC_MS));
        assert!(sanitize_file(&json!({ "v": 2, "accounts": {} }), now).is_empty());
    }

    #[test]
    fn a_place_counts_back_from_now() {
        let p = place_of(&json!({ "index": 3, "passedMs": 500, "sessionElapsedMs": 2000 }), 10_000);
        assert_eq!((p.index, p.passed_ms, p.session_start), (3, 500, 8000));
    }
}
