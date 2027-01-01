//! The schedules of an account, the rules of src/backend/schedule.js. Card farming: with the schedule on, a connected account starts card farming when
//! its time range opens and a farm started this way stops when it closes. Realistic Mode: the setup of the last start made by hand runs in its own
//! range, cut to what is left of it. A job started by hand is never stopped, and an account is started at most once per range.

use crate::host::{AppHandle, Manager};
use crate::log::Level;
use crate::{App, jobs, realistic, session};
use chrono::{DateTime, Duration as Span, Local, Timelike};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use steam_core::farm::{Cause, Game, Mode};

const CHECK_EVERY: Duration = Duration::from_secs(30);

fn minutes_of(text: &str) -> Option<i64> {
    let mut parts = text.split(':');
    let h: i64 = parts.next()?.trim().parse().ok()?;
    let m: i64 = parts.next().map_or(Some(0), |m| m.trim().parse().ok())?;
    Some(h * 60 + m)
}

/// Inside the range `from` - `to` (hh:mm, may pass midnight): which window it is (the day it opened) and the ms until it closes.
pub fn window(now: DateTime<Local>, from: &str, to: &str) -> Option<(String, u64)> {
    let (f, t) = (minutes_of(from)?, minutes_of(to)?);
    if f == t {
        return None;
    }
    let current = i64::from(now.hour() * 60 + now.minute());
    let until_end = |minutes: i64| (minutes * 60_000 - i64::from(now.second()) * 1000).max(0) as u64;
    let key = |day: DateTime<Local>| day.format("%Y-%m-%d").to_string();
    if f < t {
        return (current >= f && current < t).then(|| (key(now), until_end(t - current)));
    }
    if current >= f {
        return Some((key(now), until_end(24 * 60 - current + t)));
    }
    if current < t {
        return Some((key(now - Span::days(1)), until_end(t - current)));
    }
    None
}

fn text(state: &App, id: &str, key: &str, fallback: &str) -> String {
    let v = state.setting_for(id, key);
    v.as_str().filter(|s| !s.is_empty()).unwrap_or(fallback).to_owned()
}

// The same order the Card farming page uses for a manual start (orderedForMode in cards.js)
fn order_for_mode(mut list: Vec<Game>, mode: &str, order: &[u32]) -> Vec<Game> {
    match mode {
        "most" => list.sort_by_key(|g| std::cmp::Reverse(g.remaining)),
        "least" => list.sort_by_key(|g| g.remaining),
        "leastPlayed" => list.sort_by_key(|g| g.playtime_min),
        "mostPlayed" => list.sort_by_key(|g| std::cmp::Reverse(g.playtime_min)),
        "priority" => list.sort_by_key(|g| order.iter().position(|a| *a == g.app_id).unwrap_or(usize::MAX)),
        _ => {}
    }
    list
}

async fn start_farm(app: &AppHandle, id: &str) {
    let state = app.state::<App>();
    let label = state.account_label(id);
    let Some(engine) = state.engine(id) else { return };
    let badges = match engine.badges().await {
        Ok(b) => b,
        Err(e) => {
            state.log.write(Level::Warn, &format!("[{label}] schedule: start failed: {}", state.explain(&e)));
            return;
        }
    };
    let mut minutes = HashMap::new();
    match engine.owned_games().await {
        Ok(owned) => minutes.extend(owned.iter().map(|o| (o.app_id, o.playtime_min))),
        Err(e) => state.log.write(Level::Warn, &format!("[{label}] schedule: could not get the playtime: {}", state.explain(&e))),
    }
    let (excluded, order): (HashSet<u32>, Vec<u32>) = state.with_data(id, |r| {
        let ids = |v: &Value| -> Vec<u32> {
            v.as_array().into_iter().flatten().filter_map(|a| a.as_u64().and_then(|a| u32::try_from(a).ok())).collect()
        };
        (ids(&r.get("farmExcluded").cloned().unwrap_or_default()).into_iter().collect(), ids(&r["entries"]["cards.queue"]["v"]["order"]))
    });
    let refunds: HashSet<u32> = if state.setting_for(id, "farmSkipRecent") == true {
        jobs::refundable(state, id, &minutes).await.into_iter().collect()
    } else {
        HashSet::new()
    };
    let skip_unplayed = state.setting_for(id, "farmSkipUnplayed") == true;
    let list: Vec<Game> = badges
        .games
        .iter()
        .map(|d| jobs::game_of(d, minutes.get(&d.app_id).copied().unwrap_or(0)))
        .filter(|g| !excluded.contains(&g.app_id) && !(skip_unplayed && g.playtime_min == 0) && !refunds.contains(&g.app_id))
        .collect();
    // the account may have been given another job while the lists were loading
    if state.engine(id).is_none() || state.with_jobs(id, |j| j.running() || j.waiting.is_some()) {
        return;
    }
    if list.is_empty() {
        state.log.write(Level::Info, &format!("[{label}] schedule: no game with cards left"));
        return;
    }
    let mode_name = text(state, id, "cardPriorityMode", "sequential");
    let ordered = order_for_mode(list, &mode_name, &order);
    let count = ordered.len();
    let duration = jobs::number(state, id, "farmMaxMinutes");
    let duration_ms = (if duration > 0.0 { duration } else { 5.0 }).max(1.0) as u64 * 60_000;
    let mode = Mode::parse(&mode_name).unwrap_or(Mode::Sequential);
    if !jobs::start_farm(app, id, mode, ordered, duration_ms, None) || !state.with_jobs(id, |j| j.farm_running()) {
        return;
    }
    state.with_jobs(id, |j| j.schedule_started = true);
    state.log.write(Level::Info, &format!("[{label}] schedule: card farming started ({count} games)"));
    session::account_event(
        app,
        id,
        json!({ "typeName": "cardStarted", "feedEntry": { "kind": "card", "title": "Kart Düşürme", "text": "Zamanlayıcı kart düşürmeyi başlattı.", "status": "Çalışıyor" } }),
    );
}

fn card_tick(app: &AppHandle, id: &str) {
    let state = app.state::<App>();
    if state.setting_for(id, "farmScheduleEnabled") != true {
        // turning the schedule off leaves a running farm alone
        state.with_jobs(id, |j| (j.schedule_started, j.schedule_key) = (false, None));
        return;
    }
    let range = window(Local::now(), &text(state, id, "farmScheduleFrom", "22:00"), &text(state, id, "farmScheduleTo", "07:00"));
    let Some((key, _)) = range else {
        let (started, running) = state.with_jobs(id, |j| {
            let started = j.schedule_started;
            // paused for a boost: it must not come back after the window
            if started {
                j.waiting = None;
            }
            (j.schedule_started, j.schedule_key) = (false, None);
            (started, j.farm_running())
        });
        if started && running {
            jobs::stop_farm(app, id, Cause::Schedule);
            state.log.write(Level::Info, &format!("[{}] schedule: window closed, card farming stopped", state.account_label(id)));
            session::account_event(
                app,
                id,
                json!({ "typeName": "cardStopped", "feedEntry": { "kind": "card", "title": "Kart Düşürme", "text": "Zamanlayıcı aralığı bitti; kart düşürme durduruldu.", "status": "Durdu" } }),
            );
        }
        return;
    };
    let connected = state.engine(id).is_some();
    let go = state.with_jobs(id, |j| {
        if j.schedule_key.as_deref() == Some(key.as_str()) || !connected || j.schedule_busy {
            return false;
        }
        j.schedule_key = Some(key);
        // a job already running (by hand, boosting, Realistic Mode) is not touched and is not the schedule's to stop
        if j.running() || j.waiting.is_some() {
            return false;
        }
        j.schedule_busy = true;
        true
    });
    if go {
        let (app, id) = (app.clone(), id.to_owned());
        crate::host::async_runtime::spawn(async move {
            start_farm(&app, &id).await;
            app.state::<App>().with_jobs(&id, |j| j.schedule_busy = false);
        });
    }
}

fn realistic_tick(app: &AppHandle, id: &str) {
    let state = app.state::<App>();
    let label = state.account_label(id);
    if state.setting_for(id, "grScheduleEnabled") != true {
        state.with_jobs(id, |j| (j.gr_schedule_started, j.gr_schedule_key) = (false, None));
        return;
    }
    let range = window(Local::now(), &text(state, id, "grScheduleFrom", "22:00"), &text(state, id, "grScheduleTo", "07:00"));
    let Some((key, ends_in)) = range else {
        let stop = state.with_jobs(id, |j| {
            let stop = j.gr_schedule_started && realistic::running(j);
            (j.gr_schedule_started, j.gr_schedule_key) = (false, None);
            stop
        });
        if stop {
            state.log.write(Level::Info, &format!("[{label}] schedule: window closed, Realistic Mode stopped"));
            realistic::finish(app, id, "schedule");
        }
        return;
    };
    let connected = state.engine(id).is_some();
    let go = state.with_jobs(id, |j| {
        if j.gr_schedule_key.as_deref() == Some(key.as_str()) || !connected || j.gr_schedule_busy {
            return false;
        }
        j.gr_schedule_key = Some(key);
        // anything already running on the account (by hand, card farming, boosting) is left alone
        !(j.running() || j.waiting.is_some())
    });
    if !go {
        return;
    }
    let last = state.with_data(id, |r| r.get("grLastRun").cloned().unwrap_or_default());
    if last["gameEntries"].as_array().is_none_or(Vec::is_empty) {
        state.log.write(Level::Info, &format!("[{label}] schedule: no Realistic Mode setup saved yet, start one by hand once"));
        session::account_event(
            app,
            id,
            json!({ "typeName": "cardStopped", "feedEntry": { "kind": "card", "title": "Gerçekçi Mod", "text": "Zamanlayıcı için kayıtlı bir Gerçekçi Mod ayarı yok; bir kez elle başlat.", "status": "Uyarı" } }),
        );
        return;
    }
    state.with_jobs(id, |j| j.gr_schedule_busy = true);
    let span = last["spanMs"].as_f64().filter(|s| *s > 0.0).unwrap_or(3_600_000.0).min(ends_in as f64).max(60_000.0);
    let request = json!({ "gameEntries": last["gameEntries"], "spanMs": span, "optionList": last["optionList"] });
    let (app, id) = (app.clone(), id.to_owned());
    crate::host::async_runtime::spawn(async move {
        let reply = realistic::start_for(&app, &id, &request, true).await;
        let state = app.state::<App>();
        if reply["ok"] == true {
            state.with_jobs(&id, |j| j.gr_schedule_started = true);
            let count = reply["gameCount"].as_u64().unwrap_or(0);
            state.log.write(Level::Info, &format!("[{label}] schedule: Realistic Mode started ({count} games)"));
            session::account_event(
                &app,
                &id,
                json!({ "typeName": "realisticStarted", "feedEntry": { "kind": "card", "title": "Gerçekçi Mod", "text": "Zamanlayıcı Gerçekçi Modu başlattı.", "status": "Çalışıyor" } }),
            );
        } else {
            let why = reply["error"].as_str().unwrap_or_default();
            state.log.write(Level::Warn, &format!("[{label}] schedule: Realistic Mode did not start: {why}"));
        }
        state.with_jobs(&id, |j| j.gr_schedule_busy = false);
    });
}

/// Every half minute, for every saved account (each has its own switch and range).
pub fn run(app: &AppHandle) {
    let app = app.clone();
    crate::host::async_runtime::spawn(async move {
        let mut every = tokio::time::interval(CHECK_EVERY);
        every.tick().await;
        loop {
            every.tick().await;
            let state = app.state::<App>();
            let ids: Vec<String> = crate::accounts::list(&state.storage).into_iter().map(|a| a.steam_id).collect();
            for id in &ids {
                card_tick(&app, id);
                realistic_tick(&app, id);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(h: u32, m: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, 11, h, m, 0).unwrap()
    }

    #[test]
    fn ranges_pass_midnight() {
        assert_eq!(window(at(23, 0), "22:00", "07:00"), Some(("2026-12-11".into(), 8 * 3_600_000)));
        assert_eq!(window(at(6, 30), "22:00", "07:00"), Some(("2026-12-10".into(), 30 * 60_000)));
        assert_eq!(window(at(12, 0), "22:00", "07:00"), None);
        assert_eq!(window(at(9, 15), "09:00", "10:00"), Some(("2026-12-11".into(), 45 * 60_000)));
        assert_eq!(window(at(10, 0), "09:00", "10:00"), None);
        assert_eq!(window(at(10, 0), "09:00", "09:00"), None);
        assert_eq!(window(at(10, 0), "x", "09:00"), None);
    }

    #[test]
    fn the_order_follows_the_mode() {
        let g = |app_id, remaining, playtime_min| Game { app_id, name: String::new(), remaining, playtime_min };
        let ids = |list: Vec<Game>| list.iter().map(|g| g.app_id).collect::<Vec<_>>();
        let list = vec![g(1, 2, 50), g(2, 5, 10), g(3, 1, 90)];
        assert_eq!(ids(order_for_mode(list.clone(), "most", &[])), [2, 1, 3]);
        assert_eq!(ids(order_for_mode(list.clone(), "leastPlayed", &[])), [2, 1, 3]);
        assert_eq!(ids(order_for_mode(list.clone(), "mostPlayed", &[])), [3, 1, 2]);
        assert_eq!(ids(order_for_mode(list.clone(), "priority", &[3, 1])), [3, 1, 2]);
        assert_eq!(ids(order_for_mode(list, "sequential", &[])), [1, 2, 3]);
    }
}
