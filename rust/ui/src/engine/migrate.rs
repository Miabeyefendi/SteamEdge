//! Files and backups of older versions: key names that were Turkish and settings that were renamed, merged or removed. The rules are migrateKeys of
//! src/core/keyMigration.js and migrateSettings of src/backend/settingsstore.js; the names come from key-migration.json, which
//! tests/unit/rust-settings.test.js keeps the same as those files.

use serde_json::{Map, Value};
use std::sync::OnceLock;

fn table() -> &'static Value {
    static TABLE: OnceLock<Value> = OnceLock::new();
    TABLE.get_or_init(|| serde_json::from_str(include_str!("../../key-migration.json")).expect("key-migration.json is valid"))
}

/// Renames old keys everywhere in a value; a feed entry with an old kind name gets the new one.
pub fn keys(v: Value) -> Value {
    match v {
        Value::Array(list) => Value::Array(list.into_iter().map(keys).collect()),
        Value::Object(map) => {
            let names = &table()["oldToNew"];
            let mut out = Map::new();
            for (k, v) in map {
                let k = names[&k].as_str().map_or(k, str::to_owned);
                out.insert(k, keys(v));
            }
            let kind = out.get("kind").and_then(Value::as_str).and_then(|k| table()["kindToNew"][k].as_str());
            if let (Some(kind), true) = (kind, out.contains_key("title")) {
                out.insert("kind".into(), kind.into());
            }
            Value::Object(out)
        }
        other => other,
    }
}

fn number(v: Option<&Value>) -> f64 {
    v.and_then(|v| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())).unwrap_or(f64::NAN)
}

fn nearest_delay(seconds: f64) -> u64 {
    let choices: Vec<u64> = table()["achDelayChoices"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
    if seconds.is_nan() || seconds <= 0.0 {
        return choices.first().copied().unwrap_or(15);
    }
    choices.iter().copied().fold(choices[0], |best, c| if (c as f64 - seconds).abs() < (best as f64 - seconds).abs() { c } else { best })
}

/// Carries removed and merged settings over; returns whether anything changed.
pub fn settings(v: &mut Map<String, Value>) -> bool {
    let mut changed = false;
    let version = |v: &Map<String, Value>| {
        let n = number(v.get("settingsVersion"));
        if n.is_nan() || n == 0.0 { 1.0 } else { n }
    };
    let set = |v: &mut Map<String, Value>, k: &str, x: Value| {
        v.insert(k.into(), x);
    };
    if version(v) < 2.0 {
        // "Automatic reconnect" and "retry" became one choice
        if v.get("autoReconnect") == Some(&Value::Bool(false)) {
            set(v, "reconnectPolicy", "off".into());
        }
        if v.get("dontAsk_achSingle") == Some(&Value::Bool(true)) {
            set(v, "achConfirmSingle", false.into());
        }
        // the old default was 10; Steam's known limit is 32
        if number(v.get("cardMaxGames")) == 10.0 {
            set(v, "cardMaxGames", 32.into());
        }
        if v.get("dblAction").and_then(Value::as_str) == Some("open") {
            set(v, "dblAction", "steam".into());
        }
        if v.get("saleMode").and_then(Value::as_str) == Some("lowest") {
            set(v, "saleMode", "match".into());
        }
        set(v, "settingsVersion", 2.into());
        changed = true;
    }
    // the unlock interval choices were cut down: an old value moves to the nearest new one
    if version(v) < 3.0 {
        if v.get("achDelay").is_some_and(|d| !d.is_null()) {
            let near = nearest_delay(number(v.get("achDelay")));
            set(v, "achDelay", near.to_string().into());
        }
        set(v, "settingsVersion", 3.into());
        changed = true;
    }
    if version(v) < 4.0 {
        if v.get("density").and_then(Value::as_str) == Some("comfortable") {
            set(v, "density", "auto".into());
        }
        set(v, "settingsVersion", 4.into());
        changed = true;
    }
    if version(v) < 5.0 {
        if v.get("gpuComposition") == Some(&Value::Bool(true)) {
            set(v, "gpuComposition", false.into());
        }
        set(v, "settingsVersion", 5.into());
        changed = true;
    }
    if version(v) < 6.0 {
        set(v, "hwAccel", false.into());
        set(v, "settingsVersion", 6.into());
        changed = true;
    }
    // values that were Turkish
    for (key, names) in table()["oldSettingValues"].as_object().into_iter().flatten() {
        let new = v.get(key).and_then(Value::as_str).and_then(|old| names[old].as_str()).map(str::to_owned);
        if let Some(new) = new {
            set(v, key, new.into());
            changed = true;
        }
    }
    // "Compact rows" is the interface density now
    let density = v.get("density").and_then(Value::as_str).unwrap_or("auto");
    if v.get("compactRows") == Some(&Value::Bool(true)) && (density.is_empty() || density == "auto") {
        set(v, "density", "compact".into());
    }
    // fast mode moves every 10-15 s now (it was 90-120 s)
    if number(v.get("fastRotateMinSec")) == 90.0 && number(v.get("fastRotateMaxSec")) == 120.0 && v["fastRotateMinSec"].is_number() {
        set(v, "fastRotateMinSec", 10.into());
        set(v, "fastRotateMaxSec", 15.into());
        changed = true;
    }
    // only VantaBlack (dark) and VantaWhite (white) are left
    let theme = v.get("theme").and_then(Value::as_str).unwrap_or_default();
    if ["midnight", "contrast", "r34", "crimson", "olive", "indigo"].contains(&theme) {
        set(v, "theme", "dark".into());
        changed = true;
    }
    // the next batch of a sale always starts by itself now: 0 meant "ask after every batch"
    // as JS reads +x: null and empty text are 0, a missing key is NaN and stays
    let wait = match v.get("sellBatchWaitMin") {
        Some(Value::Null) => 0.0,
        Some(Value::String(t)) if t.trim().is_empty() => 0.0,
        other => number(other),
    };
    if wait <= 0.0 {
        set(v, "sellBatchWaitMin", 5.into());
        changed = true;
    }
    for key in table()["removedSettings"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        if v.remove(key).is_some() {
            changed = true;
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn old_names_are_renamed_everywhere() {
        let old = json!({ "akis": [{ "kind": "kart", "title": "x" }, { "kind": "kart" }], "adet": 2 });
        assert_eq!(keys(old), json!({ "feedEntry": [{ "kind": "card", "title": "x" }, { "kind": "kart" }], "itemCount": 2 }));
    }

    #[test]
    fn an_old_settings_file_is_carried_over() {
        let mut v = json!({ "autoReconnect": false, "cardMaxGames": 10, "achDelay": 50, "density": "comfortable", "theme": "olive",
            "reconnectPolicy": "x", "notifSound": "bell", "fastRotateMinSec": 90, "fastRotateMaxSec": 120, "sellBatchWaitMin": 0, "debugLogs": true })
        .as_object()
        .cloned()
        .unwrap();
        assert!(settings(&mut v));
        let want = json!({ "reconnectPolicy": "off", "cardMaxGames": 32, "achDelay": "45", "density": "auto", "theme": "dark", "notifSound": "knock",
            "fastRotateMinSec": 10, "fastRotateMaxSec": 15, "sellBatchWaitMin": 5, "settingsVersion": 6, "hwAccel": false });
        assert_eq!(Value::Object(v), want);
        let mut current = json!({ "settingsVersion": 6, "sellBatchWaitMin": 5 }).as_object().cloned().unwrap();
        assert!(!settings(&mut current));
        let mut missing = json!({ "settingsVersion": 6 }).as_object().cloned().unwrap();
        assert!(!settings(&mut missing), "a missing wait stays missing, as in JS");
    }
}
