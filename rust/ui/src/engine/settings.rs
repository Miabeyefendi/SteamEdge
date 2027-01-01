//! The settings, with the same keys, defaults and answers as the Electron version.

use crate::fit;
use crate::storage::{Read, Storage};
use serde_json::{Map, Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

const FILE: &str = "settings.json";
// Sent to the page with the settings, never part of them
const SESSION_FIELDS: [&str; 4] = ["persona", "steamID", "accountCurrency", "settingsAccount"];

pub struct Settings {
    values: Map<String, Value>,
    saved_at: Option<u64>,
}

/// Generated from src/core/settingsDefaults.js; tests/unit/rust-settings.test.js checks that they are the same.
pub fn defaults() -> Map<String, Value> {
    serde_json::from_str(include_str!("../../settings-defaults.json")).expect("settings-defaults.json is valid")
}

/// The Setup leaves the language the app should open in next to the exe, first install only.
fn setup_language() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let code = std::fs::read_to_string(exe.parent()?.join("setup-language.txt")).ok()?.trim().to_lowercase();
    ["tr", "en", "de", "es", "zh", "ru"].contains(&code.as_str()).then_some(code)
}

impl Settings {
    pub fn load(storage: &Storage) -> Self {
        let mut values = defaults();
        match storage.read(FILE) {
            Read::Found(Value::Object(saved)) => {
                // a file of an older version: old names and removed or merged settings are carried over once
                let mut saved = crate::migrate::keys(Value::Object(saved)).as_object().cloned().unwrap_or_default();
                let moved = crate::migrate::settings(&mut saved);
                values.extend(saved);
                if moved {
                    let _ = storage.write(FILE, &Value::Object(values.clone()));
                }
            }
            // the welcome window asks which pages to use
            Read::Missing => {
                values.insert("setupDone".into(), false.into());
                // the language chosen in the Setup (an installed copy only; a portable copy has no such file), as installMode.setupLanguage
                if !cfg!(debug_assertions)
                    && let Some(code) = setup_language()
                {
                    values.insert("language".into(), code.into());
                }
            }
            _ => {}
        }
        Settings { values, saved_at: None }
    }

    pub fn text(&self, key: &str) -> &str {
        self.values.get(key).and_then(Value::as_str).unwrap_or_default()
    }

    pub fn on(&self, key: &str) -> bool {
        self.values.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    pub fn value(&self, key: &str) -> Value {
        self.values.get(key).cloned().unwrap_or_default()
    }

    /// Selectors save their numbers as text.
    pub fn number(&self, key: &str) -> f64 {
        let value = self.values.get(key);
        value.and_then(|v| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())).unwrap_or(0.0)
    }

    pub fn scale(&self) -> i64 {
        self.values.get("uiScale").and_then(whole).unwrap_or(100)
    }

    /// What the page gets.
    pub fn public(&self) -> Value {
        let mut out = self.values.clone();
        for key in SESSION_FIELDS {
            out.insert(key.into(), Value::Null);
        }
        Value::Object(out)
    }

    pub fn defaults_for_page() -> Value {
        let mut out = defaults();
        out.remove("settingsVersion");
        Value::Object(out)
    }

    pub fn info(&self) -> Value {
        json!({ "saveTime": self.saved_at })
    }

    /// Writes what really changed and returns those keys.
    pub fn apply(&mut self, storage: &Storage, patch: &Value) -> Result<Vec<String>, &'static str> {
        let mut next = self.values.clone();
        let mut changed = Vec::new();
        for (key, value) in patch.as_object().into_iter().flatten() {
            if SESSION_FIELDS.contains(&key.as_str()) {
                continue;
            }
            // the selector sends the number as text
            let value = if key == "uiScale" { fit::normalize_scale(whole(value).unwrap_or(100)).into() } else { value.clone() };
            if next.get(key) != Some(&value) {
                next.insert(key.clone(), value);
                changed.push(key.clone());
            }
        }
        if changed.is_empty() {
            return Ok(changed);
        }
        if storage.write(FILE, &Value::Object(next.clone())).is_err() {
            return Err("Ayar dosyası yazılamadı. Açılışta okunamadığı için korunuyor olabilir.");
        }
        self.values = next;
        self.saved_at = SystemTime::now().duration_since(UNIX_EPOCH).ok().map(|d| d.as_millis() as u64);
        Ok(changed)
    }
}

fn whole(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| value.as_str()?.trim().parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::temporary;

    #[test]
    fn changes_are_kept_and_session_fields_are_not() {
        let storage = temporary("settings");
        let mut s = Settings::load(&storage);
        assert!(!s.on("setupDone"), "a first start asks");
        assert_eq!(s.apply(&storage, &json!({ "language": "en" })).unwrap(), Vec::<String>::new(), "already the default");
        let changed = s.apply(&storage, &json!({ "language": "tr", "uiScale": "125", "persona": "x", "setupDone": true })).unwrap();
        assert_eq!(changed, ["language", "uiScale", "setupDone"]);
        let again = Settings::load(&storage);
        assert_eq!((again.text("language"), again.scale(), again.on("setupDone")), ("tr", 125, true));
        assert!(!again.values.contains_key("persona"));
        assert!(again.public()["settingsAccount"].is_null());
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_replaced() {
        let storage = temporary("settings-broken");
        std::fs::write(storage.cache("../settings/settings.json"), "{").unwrap();
        let mut s = Settings::load(&storage);
        assert!(s.on("setupDone"), "not a first start");
        assert!(s.apply(&storage, &json!({ "language": "tr" })).is_err());
        assert_eq!(s.text("language"), "en");
    }
}
