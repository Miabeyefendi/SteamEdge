//! Backup and the danger zone, the rules of src/backend/backup.js. A backup holds the preferences and each account's statistics, chosen games, Realistic
//! Mode queue and presets and own job settings; never a login token, a user name or what belongs to the current session, so a backup that falls into
//! someone else's hands gives no access to the account. The file is the same as the Electron version's (format 2), each reads the other's.

use crate::host::{AppHandle, Manager};
use crate::log::Level;
use crate::settings::Settings;
use crate::translation::Translation;
use crate::{App, accounts, data, dialog, emit, migrate, resume, session, settings, window};
use serde_json::{Map, Value, json};
use std::path::PathBuf;

// protectTokens belongs to this Windows user and computer; a backup must not switch it on somewhere else
const EXPORT_SKIP: [&str; 5] = ["persona", "steamID", "accountCurrency", "protectTokens", "loginProxyUrl"];
const ACCOUNT_FIELDS: [&str; 3] = ["boostGameIds", "grQueue", "grPresets"];

fn payload(state: &App) -> Value {
    let mut out = state.settings.lock().unwrap().public();
    if let Some(map) = out.as_object_mut() {
        map.retain(|k, v| !EXPORT_SKIP.contains(&k.as_str()) && !(k == "settingsAccount" && v.is_null()));
    }
    let mut list = Map::new();
    for account in accounts::list(&state.storage) {
        let entry = state.with_data(&account.steam_id, |r| {
            let mut h = Map::new();
            h.insert("stats".into(), if r.get("stats").is_some_and(Value::is_object) { r["stats"].clone() } else { Value::Null });
            for key in ACCOUNT_FIELDS {
                h.insert(key.into(), if r.get(key).is_some_and(Value::is_array) { r[key].clone() } else { json!([]) });
            }
            h.insert(
                "jobSettings".into(),
                if r.get("jobSettings").is_some_and(Value::is_object) { r["jobSettings"].clone() } else { json!({}) },
            );
            Value::Object(h)
        });
        list.insert(account.steam_id, entry);
    }
    json!({
        "app": "SteamEdge", "format": 2, "version": env!("CARGO_PKG_VERSION"),
        "exportedAt": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        "settings": out, "accountList": list,
    })
}

async fn export(app: &AppHandle) -> Value {
    let state = app.state::<App>();
    let stamp = chrono::Local::now().format("%Y-%m-%d");
    let default = dialog::documents().unwrap_or_default().join(format!("steamedge-settings-{stamp}.json"));
    let file = match dialog::save(app, state.t("SteamEdge ayarlarını dışa aktar"), dialog::JSON, default).await {
        Ok(Some(file)) => file,
        Ok(None) => return json!({ "ok": false, "canceled": true }),
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    let text = serde_json::to_string_pretty(&payload(state)).unwrap_or_default();
    match std::fs::write(&file, text) {
        Ok(()) => {
            state.log.write(Level::Info, &format!("settings exported: {}", file.display()));
            json!({ "ok": true, "file": file })
        }
        Err(e) => {
            state.log.write(Level::Warn, &format!("export error: {e}"));
            json!({ "ok": false, "error": e.to_string() })
        }
    }
}

/// What a backup file changes; `Err` is the message for the page.
fn read_backup(unreadable: &str, text: &str) -> Result<(Map<String, Value>, Value), String> {
    let obj = migrate::keys(serde_json::from_str::<Value>(text).map_err(|e| format!("{unreadable} {e}"))?);
    // the new shape ({ app, settings, accountList }) and the old one (a plain settings object) are both taken
    let incoming = if obj["settings"].is_object() { &obj["settings"] } else { &obj };
    let Some(incoming) = incoming.as_object() else { return Err("Dosya bir SteamEdge yedeği değil.".into()) };
    // a backup of an old version: removed and merged settings are carried over first
    let mut temporary = incoming.clone();
    migrate::settings(&mut temporary);
    let defaults = settings::defaults();
    let clean: Map<String, Value> = defaults
        .keys()
        .filter(|k| !EXPORT_SKIP.contains(&k.as_str()) && !data::is_own(k))
        .filter_map(|k| Some((k.clone(), temporary.get(k)?.clone())))
        .collect();
    if clean.is_empty() {
        return Err("Dosyada tanınan hiçbir ayar yok.".into());
    }
    Ok((clean, obj))
}

async fn import(app: &AppHandle) -> Value {
    let state = app.state::<App>();
    let file: PathBuf = match dialog::open(app, state.t("SteamEdge yedeğini seç"), dialog::JSON).await {
        Ok(Some(file)) => file,
        Ok(None) => return json!({ "ok": false, "canceled": true }),
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) => return json!({ "ok": false, "error": format!("{} {e}", state.t("Dosya okunamadı:")) }),
    };
    let (clean, obj) = match read_backup(&state.t("Dosya okunamadı:"), text.trim_start_matches('\u{feff}')) {
        Ok(read) => read,
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    let applied = clean.len();
    // what the backup does not hold goes back to its default, as in a fresh install
    let defaults = settings::defaults();
    let mut whole = Map::new();
    for (k, v) in &defaults {
        if EXPORT_SKIP.contains(&k.as_str()) || data::is_own(k) || k == "settingsVersion" {
            continue;
        }
        whole.insert(k.clone(), clean.get(k).cloned().unwrap_or_else(|| v.clone()));
    }
    if let Err(e) = crate::apply_general(app, state, whole) {
        return json!({ "ok": false, "error": e });
    }
    // the account data goes only to accounts saved on this computer
    let saved: Vec<String> = accounts::list(&state.storage).into_iter().map(|a| a.steam_id).collect();
    let mut account_count = 0;
    if let Some(list) = obj["accountList"].as_object() {
        for (id, h) in list.iter().filter(|(id, _)| saved.contains(id)) {
            state.with_data(id, |r| {
                if let Some(stats) = h["stats"].as_object() {
                    let mut merged = data::default_stats();
                    if let Some(m) = merged.as_object_mut() {
                        m.extend(stats.clone());
                    }
                    r.insert("stats".into(), merged);
                }
                for key in ACCOUNT_FIELDS {
                    if h[key].is_array() {
                        r.insert(key.into(), h[key].clone());
                    }
                }
                if let Some(own) = h["jobSettings"].as_object() {
                    let kept: Map<String, Value> =
                        own.iter().filter(|(k, _)| data::is_scoped(k)).map(|(k, v)| (k.clone(), v.clone())).collect();
                    r.insert("jobSettings".into(), Value::Object(kept));
                }
            });
            state.save_data(id);
            account_count += 1;
        }
    } else if let (Some(stats), false) = (obj["stats"].as_object(), state.active().is_empty()) {
        // the old shape (format 1): one statistics object, written to the account on screen
        let id = state.active();
        let mut merged = data::default_stats();
        if let Some(m) = merged.as_object_mut() {
            m.extend(stats.clone());
        }
        state.with_data(&id, |r| r.insert("stats".into(), merged));
        state.save_data(&id);
        account_count = 1;
    }
    let active = state.active();
    if !active.is_empty() {
        emit(app, "stats:changed", data::stats(state, &active));
    }
    state.log.write(Level::Info, &format!("settings imported ({applied} keys, {account_count} accounts): {}", file.display()));
    json!({ "ok": true, "applied": applied, "accountCount": account_count, "settings": crate::settings_for_page(state), "file": file })
}

/// The danger zone: every local file of the app goes (session, accounts, settings, statistics, caches, logs) and the login window opens. The page
/// has asked first.
async fn wipe(app: &AppHandle) -> Value {
    let state = app.state::<App>();
    session::disconnect_all(app);
    resume::clear_all(app);
    for name in ["session.json", "web-session.json", "accounts.json", "settings.json", "stats.json", "state.json"] {
        state.storage.remove(name);
    }
    state.forget_all_data();
    let _ = std::fs::remove_dir_all(state.storage.root().join("settings").join("accounts"));
    crate::market::answer(app, "settings:clearPriceCache", &Value::Null).await;
    state.log.clear();
    let fresh = Settings::load(&state.storage);
    let language = fresh.text("language").to_owned();
    *state.settings.lock().unwrap() = fresh;
    *state.translation.lock().unwrap() = Translation::new(&language);
    state.login.clear();
    window::close_relogin(app);
    window::open_login(app);
    json!({ "ok": true })
}

pub async fn answer(app: &AppHandle, channel: &str) -> Option<Value> {
    Some(match channel {
        "settings:export" => export(app).await,
        "settings:import" => import(app).await,
        "settings:wipeAll" => wipe(app).await,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_backup_is_cleaned_before_it_is_used() {
        let (clean, obj) = read_backup(
            "Dosya okunamadı:",
            r#"{ "app": "SteamEdge", "format": 2, "settings": { "language": "de", "protectTokens": true,
            "unknownKey": 1, "personaState": "invisible", "theme": "olive" }, "accountList": {} }"#,
        )
        .unwrap();
        assert_eq!(clean.get("language"), Some(&json!("de")));
        assert_eq!(clean.get("theme"), Some(&json!("dark")), "old values are carried over");
        assert!(!clean.contains_key("protectTokens") && !clean.contains_key("unknownKey") && !clean.contains_key("personaState"));
        assert!(obj["accountList"].is_object());
        assert!(read_backup("Dosya okunamadı:", "[1]").is_err());
        // as in the Electron version: the migration adds settingsVersion and hwAccel, so an object of unknown keys still counts
        assert!(read_backup("Dosya okunamadı:", r#"{ "nothing": 1 }"#).is_ok());
        assert!(read_backup("Dosya okunamadı:", "{").is_err());
    }
}
