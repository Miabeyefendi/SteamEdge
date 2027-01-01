//! What belongs to one account: its lists, its own values of the job settings, its statistics and what the pages remember.
//! One file per account, settings/accounts/<steamID>.json, with the fields of src/backend/accountdata.js.

use crate::accounts::{open_text, seal_text};
use crate::host::{AppHandle, Manager};
use crate::storage::{Read, Storage};
use crate::{App, now_ms};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use steam_core::client::Persona;

/// Generated from src/backend/accountdata.js; tests/unit/rust-settings.test.js checks that it is the same.
static SOURCE: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../account-defaults.json")).expect("account-defaults.json is valid"));
// Sealed together with the login tokens
const SECRET: [&str; 2] = ["parentalPin", "proxyUrl"];
const LOG_MAX: usize = 2000;

pub type Record = Map<String, Value>;

#[derive(Default)]
pub struct Data {
    known: Mutex<HashMap<String, Record>>,
    pending: Mutex<HashSet<String>>,
    // from the copy to the file, so that an older copy never ends up over a newer one
    saving: Mutex<()>,
}

fn listed(list: &str, key: &str) -> bool {
    SOURCE[list].as_array().is_some_and(|l| l.iter().any(|k| k == key))
}

/// A value the settings page shows that is the account's alone.
pub fn is_own(key: &str) -> bool {
    listed("own", key)
}

/// A job setting: each account can have its own value, the general one counts until then.
pub fn is_scoped(key: &str) -> bool {
    listed("scoped", key)
}

// The name becomes part of a path
fn file(id: &str) -> Option<String> {
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then(|| format!("accounts/{id}.json"))
}

fn load(storage: &Storage, id: &str, hide_game: bool) -> Record {
    let mut record = SOURCE["data"].as_object().cloned().unwrap_or_default();
    if let Some(Read::Found(Value::Object(saved))) = file(id).map(|f| storage.read(&f)) {
        record.extend(saved);
    }
    for key in SECRET {
        let plain = record[key].as_str().and_then(open_text).unwrap_or_default();
        record.insert(key.into(), plain.into());
    }
    for (key, value) in SOURCE["data"].as_object().into_iter().flatten() {
        // a list or a table stays one, whatever the file says
        let broken = (value.is_array() && !record[key].is_array()) || (value.is_object() && !record[key].is_object());
        if broken {
            record.insert(key.clone(), value.clone());
        }
    }
    if !record["hideGameName"].is_boolean() {
        record.insert("hideGameName".into(), hide_game.into());
    }
    if let Some(own) = record["jobSettings"].as_object_mut() {
        own.retain(|key, _| is_scoped(key));
    }
    record
}

impl App {
    /// Reads or changes the data of an account. Nothing else of the app may be locked inside.
    pub fn with_data<R>(&self, id: &str, work: impl FnOnce(&mut Record) -> R) -> R {
        let hide_game = self.settings.lock().unwrap().on("hideGameName");
        let mut known = self.data.known.lock().unwrap();
        // without an account a container that is never written
        work(known.entry(id.to_owned()).or_insert_with(|| load(&self.storage, id, hide_game)))
    }

    pub fn save_data(&self, id: &str) {
        let _one = self.data.saving.lock().unwrap();
        self.data.pending.lock().unwrap().remove(id);
        let Some(file) = file(id) else { return };
        let seal = self.settings.lock().unwrap().on("protectTokens");
        let mut out = self.with_data(id, |r| r.clone());
        for key in SECRET {
            let plain = out[key].as_str().unwrap_or_default().to_owned();
            out.insert(key.into(), seal_text(&plain, seal).into());
        }
        if let Err(e) = self.storage.write(&file, &Value::Object(out)) {
            self.log.write(crate::log::Level::Error, &format!("the data of account {id} could not be written: {e}"));
        } else if seal {
            self.storage.forget_backups(&file);
        }
    }

    /// Everything that waits to be written, before the program ends.
    pub fn save_pending(&self) {
        let waiting: Vec<String> = self.data.pending.lock().unwrap().iter().cloned().collect();
        waiting.iter().for_each(|id| self.save_data(id));
    }

    /// Writes the files of every account again, after "Seal login tokens" changed.
    pub fn reseal_data(&self, ids: &[String]) {
        ids.iter().filter(|id| file(id).is_some_and(|f| self.storage.exists(&f))).for_each(|id| self.save_data(id));
    }

    pub fn forget_data(&self, id: &str) {
        self.data.pending.lock().unwrap().remove(id);
        self.data.known.lock().unwrap().remove(id);
        if let Some(file) = file(id) {
            self.storage.remove(&file);
        }
    }

    /// The danger zone: every account's data is dropped without being written.
    pub fn forget_all_data(&self) {
        self.data.pending.lock().unwrap().clear();
        self.data.known.lock().unwrap().clear();
    }

    pub fn data_text(&self, id: &str, key: &str) -> String {
        self.with_data(id, |r| r[key].as_str().unwrap_or_default().to_owned())
    }

    /// What friends see of the account, and whether a game hides it.
    pub fn privacy(&self, id: &str) -> (Persona, bool) {
        let hide = self.with_data(id, |r| r["hideGameName"] == true);
        let persona = match self.data_text(id, "personaState").as_str() {
            "away" => Persona::Away,
            "invisible" => Persona::Invisible,
            _ => Persona::Online,
        };
        (persona, hide)
    }

    /// The value of a setting for an account: its own one when it has one.
    pub fn setting_for(&self, id: &str, key: &str) -> Value {
        let own = if is_scoped(key) { self.with_data(id, |r| r["jobSettings"].get(key).cloned()) } else { None };
        own.unwrap_or_else(|| self.settings.lock().unwrap().value(key))
    }

    /// The settings as the pages get them: the account's values over the general ones.
    pub fn settings_of(&self, id: &str) -> Value {
        let mut out = self.settings.lock().unwrap().public();
        self.with_data(id, |r| {
            for key in SOURCE["own"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                out[key] = r[key].clone();
            }
            for (key, value) in r["jobSettings"].as_object().into_iter().flatten() {
                out[key] = value.clone();
            }
        });
        out
    }

    fn retention_ms(&self) -> Option<u64> {
        let days = self.settings.lock().unwrap().number("dataRetentionDays");
        (days > 0.0).then_some((days * 86_400_000.0) as u64)
    }

    /// Drops what is older than the time the settings keep it; returns how many.
    pub fn prune(&self, id: &str) -> usize {
        let Some(keep) = self.retention_ms() else { return 0 };
        let oldest = now_ms().saturating_sub(keep);
        self.with_data(id, |r| prune(r, oldest))
    }
}

fn prune(record: &mut Record, oldest: u64) -> usize {
    let fresh = |v: &Value| v["ts"].as_f64().is_some_and(|ts| ts > oldest as f64);
    let mut dropped = 0;
    if let Some(entries) = record["entries"].as_object_mut() {
        let before = entries.len();
        entries.retain(|_, v| fresh(v));
        dropped += before - entries.len();
    }
    if let Some(log) = record["achLog"].as_array_mut() {
        let before = log.len();
        log.retain(fresh);
        dropped += before - log.len();
    }
    dropped
}

/// Writes the data of an account within 1.5 seconds: what changes often is gathered.
pub fn save_soon(app: &AppHandle, id: &str) {
    if app.state::<App>().data.pending.lock().unwrap().insert(id.to_owned()) {
        let (app, id) = (app.clone(), id.to_owned());
        crate::host::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            let state = app.state::<App>();
            let still = state.data.pending.lock().unwrap().contains(&id);
            if still {
                state.save_data(&id);
            }
        });
    }
}

/// A list of games from a page: positive whole numbers, each once.
pub fn clean_app_ids(value: &Value) -> Value {
    let mut seen = HashSet::new();
    let number = |v: &Value| v.as_u64().or_else(|| v.as_str()?.trim().parse().ok()).filter(|n| *n > 0);
    value.as_array().into_iter().flatten().filter_map(number).filter(|n| seen.insert(*n)).collect()
}

/// The statistics of an account that has none yet.
pub fn default_stats() -> Value {
    SOURCE["stats"].clone()
}

pub fn stats(app: &App, id: &str) -> Value {
    let mut out = SOURCE["stats"].clone();
    out["steamID"] = id.into();
    app.with_data(id, |r| {
        if r["stats"].is_null() {
            let mut first = SOURCE["stats"].clone();
            first["since"] = now_ms().into();
            r.insert("stats".into(), first);
        }
        for (key, value) in r["stats"].as_object().into_iter().flatten() {
            out[key] = value.clone();
        }
    });
    out
}

/// The messages stats:* and state:* of the pages, for the account on screen.
pub fn answer(app: &AppHandle, id: &str, channel: &str, arg: &Value) -> Option<Value> {
    let state = app.state::<App>();
    let reply = match channel {
        "stats:get" if id.is_empty() => SOURCE["stats"].clone(),
        "stats:get" => stats(state, id),
        "stats:reset" => {
            state.with_data(id, |r| r.insert("stats".into(), Value::Null));
            let fresh = stats(state, id);
            state.save_data(id);
            crate::emit(app, "stats:changed", fresh.clone());
            fresh
        }
        "state:get" => {
            state.prune(id);
            let key = arg.as_str().unwrap_or_default();
            let entry = state.with_data(id, |r| r["entries"].get(key).cloned());
            // a key without a value has to reach the page as undefined
            match entry {
                Some(e) => json!({ "ok": true, "value": e["v"], "ts": e["ts"] }),
                None => json!({ "ok": true, "ts": null }),
            }
        }
        "state:set" => {
            let key = arg["key"].as_str().unwrap_or_default();
            state.with_data(id, |r| r["entries"][key] = json!({ "v": arg["value"], "ts": now_ms() }));
            state.prune(id);
            save_soon(app, id);
            json!({ "ok": true })
        }
        "state:achLog" => {
            let mut entry = arg.as_object().cloned().unwrap_or_default();
            // a bulk operation names the account it runs on, whatever is on screen now
            let named = entry.remove("steamID").and_then(|v| v.as_str().map(str::to_owned));
            let owner = named.filter(|n| state.slots.lock().unwrap().contains_key(n)).unwrap_or_else(|| id.to_owned());
            let what = if entry.get("unlock") == Some(&false.into()) { "ach.lock" } else { "ach.unlock" };
            let shown = |k: &str| entry.get(k).map_or("?".into(), |v| v.as_str().map_or_else(|| v.to_string(), str::to_owned));
            state.log.event(&owner, what, &format!("app={} api={}", shown("appid"), shown("apiName")));
            entry.insert("ts".into(), now_ms().into());
            state.with_data(&owner, |r| {
                if let Some(log) = r["achLog"].as_array_mut() {
                    log.insert(0, Value::Object(entry));
                    log.truncate(LOG_MAX);
                }
            });
            state.prune(&owner);
            save_soon(app, &owner);
            json!({ "ok": true })
        }
        "state:achLogGet" => {
            state.prune(id);
            let mut list = state.with_data(id, |r| r["achLog"].clone());
            if let (Some(app_id), Some(all)) = (arg.as_u64().filter(|a| *a > 0), list.as_array_mut()) {
                all.retain(|e| e["appid"] == app_id);
            }
            json!({ "ok": true, "list": list })
        }
        "state:clear" => {
            state.with_data(id, |r| {
                r.insert("entries".into(), json!({}));
                r.insert("achLog".into(), json!([]));
            });
            state.save_data(id);
            json!({ "ok": true })
        }
        _ => return None,
    };
    Some(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::temporary;

    #[test]
    fn a_new_account_and_a_damaged_one() {
        let s = temporary("data");
        let new = load(&s, "7", true);
        assert_eq!((&new["hideGameName"], &new["entries"], &new["favoriteGames"]), (&json!(true), &json!({}), &json!([])));
        let saved =
            json!({ "entries": 3, "hideGameName": false, "proxyUrl": "dpapi1:AAAA", "jobSettings": { "boostMaxGames": 5, "theme": "x" } });
        s.write("accounts/7.json", &saved).unwrap();
        let r = load(&s, "7", true);
        assert_eq!((&r["entries"], &r["hideGameName"]), (&json!({}), &json!(false)));
        assert_eq!(r["proxyUrl"], "", "sealed for somebody else");
        assert_eq!(r["jobSettings"], json!({ "boostMaxGames": 5 }), "the theme is not a job setting");
    }

    #[test]
    fn only_a_number_names_a_file() {
        assert_eq!(file("76561197960287930").unwrap(), "accounts/76561197960287930.json");
        for bad in ["", "../settings", "1/2", "1.json"] {
            assert!(file(bad).is_none());
        }
    }

    #[test]
    fn old_records_go() {
        let mut r = Record::new();
        r.insert("entries".into(), json!({ "old": { "ts": 5 }, "new": { "ts": 20 }, "none": null }));
        r.insert("achLog".into(), json!([{ "ts": 20 }, { "ts": 1 }]));
        assert_eq!(prune(&mut r, 10), 3);
        assert_eq!((&r["entries"], &r["achLog"]), (&json!({ "new": { "ts": 20 } }), &json!([{ "ts": 20 }])));
    }

    #[test]
    fn games_from_a_page() {
        assert_eq!(clean_app_ids(&json!([730, "570", 730, 0, -1, 1.5, "x", null])), json!([730, 570]));
        assert_eq!(clean_app_ids(&Value::Null), json!([]));
    }
}
