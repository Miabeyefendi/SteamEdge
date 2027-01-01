//! The Achievements page: read the achievements of a game and write the changes. A request that names an account stays on it.
//! The rules are those of src/backend/achievements.js.

use crate::App;
use crate::host::{AppHandle, Manager};
use serde_json::{Value, json};
use std::sync::Arc;
use steam_core::Error;
use steam_core::achievements::{List, PROTECTED};
use steam_core::engine::Engine;

const NOT_CONNECTED: &str = "Bağlı değil.";

/// A write refused by Steam, in the words the Electron version uses; anything else as usual.
pub fn explain_write(state: &App, e: &Error) -> String {
    match e {
        Error::Steam(code) if *code != 84 => state.t("Steam kaydı reddetti (EResult #)").replace('#', &code.to_string()),
        other => state.explain(other),
    }
}

// The account the page names, connected; the one on screen without a name
fn engine_for(state: &App, arg: &Value) -> Option<Arc<Engine>> {
    let named = arg["steamID"].as_str().map(str::to_owned).or_else(|| arg["steamID"].as_u64().map(|n| n.to_string()));
    state.engine(&named.unwrap_or_else(|| state.active()))
}

fn app_id_of(v: &Value) -> Option<u32> {
    let n = v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())?;
    (n >= 1.0 && n.fract() == 0.0 && n <= f64::from(u32::MAX)).then_some(n as u32)
}

pub fn list_json(list: &List) -> Value {
    let achievements: Vec<Value> = list
        .achievements
        .iter()
        .map(|a| {
            json!({ "apiName": a.api_name, "name": a.name, "desc": a.description, "achieved": a.achieved, "icon": a.icon,
                    "unlockTime": a.unlock_time, "rarityPct": a.rarity, "protectedFlag": a.protected, "isHidden": a.hidden })
        })
        .collect();
    json!({
        "gameName": Value::Null,
        "logo": Value::Null,
        "total": achievements.len(),
        "unlocked": list.achievements.iter().filter(|a| a.achieved).count(),
        "achievements": achievements,
        "rarityOk": list.rarity_ok,
        "rarityKnown": list.achievements.iter().filter(|a| a.rarity.is_some()).count(),
    })
}

pub async fn answer(app: &AppHandle, channel: &str, arg: &Value) -> Option<Value> {
    let state = app.state::<App>();
    Some(match channel {
        "engine:achievements" => {
            // the page also sends the number alone
            let app_id = if arg.is_object() { app_id_of(&arg["appid"]) } else { app_id_of(arg) };
            let Some(engine) = engine_for(state, arg) else { return Some(json!({ "ok": false, "error": NOT_CONNECTED })) };
            let Some(app_id) = app_id else { return Some(json!({ "ok": true, "data": Value::Null })) };
            // freshFlag: read again from Steam; the check after a bulk run would otherwise get back its own guess
            let fresh = arg["freshFlag"] == true;
            match engine.achievements(app_id, fresh).await {
                Ok(list) => json!({ "ok": true, "data": list.as_ref().map(list_json) }),
                Err(e) => json!({ "ok": false, "error": state.explain(&e) }),
            }
        }
        "engine:setAchievements" => {
            // notConnected / refused: a bulk run waits for the connection and sends again a write that got no answer, but not one Steam refused
            let Some(engine) = engine_for(state, arg) else {
                return Some(json!({ "ok": false, "error": NOT_CONNECTED, "notConnected": true }));
            };
            let Some(app_id) = app_id_of(&arg["appid"]) else { return Some(json!({ "ok": false, "error": "Oyun seçilmedi." })) };
            let changes: Vec<(String, bool)> = arg["changes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| Some((c["apiName"].as_str()?.to_owned(), c["unlock"] == true)))
                .filter(|(name, _)| !name.is_empty())
                .collect();
            match engine.set_achievements(app_id, &changes).await {
                Ok(changed) => json!({ "ok": true, "result": { "ok": true, "changed": changed } }),
                Err(e) => json!({
                    "ok": false,
                    "error": explain_write(state, &e),
                    "refused": matches!(e, Error::Steam(_) | Error::Said(PROTECTED)),
                    "notConnected": !engine.connected(),
                }),
            }
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use steam_core::achievements::Shown;

    #[test]
    fn the_shape_the_page_reads() {
        let a = |name: &str, achieved: bool, rarity: Option<f64>| Shown {
            api_name: name.into(),
            name: name.into(),
            description: String::new(),
            achieved,
            icon: None,
            unlock_time: achieved.then_some(1000),
            rarity,
            protected: false,
            hidden: false,
        };
        let list = List { achievements: vec![a("A", true, Some(40.0)), a("B", false, None)], rarity_ok: true };
        let out = list_json(&list);
        assert_eq!(
            (&out["total"], &out["unlocked"], &out["rarityKnown"], &out["rarityOk"]),
            (&json!(2), &json!(1), &json!(1), &json!(true))
        );
        assert_eq!(out["achievements"][0]["unlockTime"], 1000);
        assert_eq!(out["achievements"][1]["rarityPct"], Value::Null);
        assert_eq!((app_id_of(&json!("440")), app_id_of(&json!(-1))), (Some(440), None));
    }
}
