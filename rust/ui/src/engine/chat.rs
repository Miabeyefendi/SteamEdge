//! Steam chat, one-to-one friend messages of the account on screen, and the messages that arrive on any account. The rules are those of
//! src/backend/chat.js, src/core/engine/chat.js and the chat part of src/backend/accounts.js.

use crate::host::{AppHandle, Manager};
use crate::log::Level;
use crate::{App, emit, now_ms, settings, system};
use chrono::Timelike;
use serde_json::{Value, json};
use std::sync::Arc;
use steam_core::engine::Engine;

const NOT_CONNECTED: &str = "Bağlı değil.";

fn active_engine(state: &App) -> Option<Arc<Engine>> {
    state.engine(&state.active())
}

fn id_of(v: &Value) -> Option<u64> {
    v.as_str().and_then(|s| s.trim().parse().ok()).or_else(|| v.as_u64())
}

/// The automatic reply of an engine from the settings. The default text goes in the language of the interface; the user's own text is left as it is.
pub fn apply(state: &App, engine: &Engine) {
    let (on, text, minutes) = {
        let s = state.settings.lock().unwrap();
        (s.on("chatAutoReply"), s.text("chatReplyText").to_owned(), s.number("chatReplyCooldown"))
    };
    let default = settings::defaults().get("chatReplyText").and_then(Value::as_str).map(str::to_owned);
    let text = if default.as_deref() == Some(text.as_str()) { state.t(&text) } else { text };
    engine.set_auto_reply(on.then_some((text, minutes)));
}

/// The chat settings changed: every engine gets them.
pub fn apply_all(app: &AppHandle) {
    let state = app.state::<App>();
    for account in crate::accounts::list(&state.storage) {
        if let Some(engine) = state.session_engine(&account.steam_id) {
            apply(state, &engine);
        }
    }
}

/// Quiet hours: notifications from the app follow the same rule as the page.
pub fn quiet_hour(state: &App) -> bool {
    let s = state.settings.lock().unwrap();
    if !s.on("quietHoursEnabled") {
        return false;
    }
    let minutes = |text: &str, fallback: &str| -> u32 {
        let text = if text.is_empty() { fallback } else { text };
        let mut parts = text.split(':').map(|p| p.trim().parse::<u32>().unwrap_or(0));
        parts.next().unwrap_or(0) * 60 + parts.next().unwrap_or(0)
    };
    let (from, to) = (minutes(s.text("quietFrom"), "23:00"), minutes(s.text("quietTo"), "08:00"));
    let now = chrono::Local::now();
    let current = now.hour() * 60 + now.minute();
    if from <= to { current >= from && current < to } else { current >= from || current < to }
}

/// A friend wrote to an account: the page gets it under the name of the account it arrived on, and a notification when they are wanted.
pub fn incoming(app: &AppHandle, id: &str, from: u64, persona: Option<String>, text: String, replied: bool) {
    let state = app.state::<App>();
    let account = state.account(id).map(|a| a.account_name).unwrap_or_default();
    state.log.write(Level::Info, &format!("[{account}] message: {}", persona.clone().unwrap_or_else(|| from.to_string())));
    emit(
        app,
        "chat:message",
        json!({ "from": from.to_string(), "persona": persona, "message": text, "replied": replied, "ts": now_ms(), "account": account, "steamID": id }),
    );
    let wanted = {
        let s = state.settings.lock().unwrap();
        s.value("notifications") != false && s.value("notifyChat") != false
    };
    if wanted && !quiet_hour(state) {
        let mut title = persona.unwrap_or_else(|| "Steam".into());
        if replied {
            title = format!("{title} · {}", state.t("otomatik yanıtlandı"));
        }
        let body: String = text.chars().take(220).collect();
        system::notify(app, &title, &body);
    }
}

// Online first, then by name
fn friends_json(state: &App, people: Vec<(u64, steam_core::client::Person)>) -> Vec<Value> {
    let mut list: Vec<(bool, String, Value)> = people
        .into_iter()
        .map(|(id, p)| {
            let sid = id.to_string();
            let persona = p.name.unwrap_or_else(|| state.t("Kullanıcı #").replace('#', &sid[sid.len().saturating_sub(4)..]));
            let condition = p.state.unwrap_or(0);
            let row = json!({ "steamid": sid, "persona": persona, "avatar": p.avatar, "condition": condition, "gameEntry": p.game });
            (condition > 0, persona.to_lowercase(), row)
        })
        .collect();
    list.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    list.into_iter().map(|(_, _, row)| row).collect()
}

pub async fn answer(app: &AppHandle, channel: &str, arg: &Value) -> Option<Value> {
    let state = app.state::<App>();
    if !channel.starts_with("chat:") {
        return None;
    }
    let engine = active_engine(state);
    Some(match (channel, engine) {
        ("chat:typing", Some(engine)) => {
            if let (Some(friend), Ok(client)) = (id_of(arg), engine.client()) {
                crate::host::async_runtime::spawn(async move {
                    let _ = client.send_message(friend, "", true).await;
                });
            }
            Value::Null
        }
        ("chat:typing", None) => Value::Null,
        ("chat:read", None) => json!({ "ok": false }),
        (_, None) => json!({ "ok": false, "error": NOT_CONNECTED }),
        ("chat:friends", Some(engine)) => match engine.friends_people().await {
            Ok(people) => json!({ "ok": true, "friends": friends_json(state, people) }),
            Err(e) => json!({ "ok": false, "error": state.explain(&e) }),
        },
        ("chat:conversations", Some(engine)) => {
            let sessions = match engine.client() {
                Ok(client) => client.message_sessions().await.unwrap_or_default(),
                Err(e) => return Some(json!({ "ok": false, "error": state.explain(&e) })),
            };
            let list: Vec<Value> = sessions
                .into_iter()
                .map(|(id, last, unread)| json!({ "steamid": id.to_string(), "lastMessageTs": u64::from(last) * 1000, "unreadCount": unread }))
                .collect();
            json!({ "ok": true, "conversationList": list })
        }
        ("chat:history", Some(engine)) => {
            let Some(friend) = id_of(&arg["steamid"]) else { return Some(json!({ "ok": false, "error": "Kişi seçilmedi." })) };
            let count = arg["itemCount"].as_f64().filter(|n| *n >= 1.0).map_or(50, |n| n.min(200.0) as u32);
            let read = match engine.client() {
                Ok(client) => client.recent_messages(friend, count).await.map(|r| (client.steam_id, r)),
                Err(e) => Err(e),
            };
            match read {
                Ok((mine, (messages, more))) => {
                    let mut list: Vec<Value> = messages
                        .into_iter()
                        .map(|(sender, at, text)| {
                            json!({ "senderName": sender.to_string(), "me": sender == mine, "textValue": text, "ts": u64::from(at) * 1000, "unreadCount": false })
                        })
                        .collect();
                    list.sort_by_key(|m| m["ts"].as_u64().unwrap_or(0));
                    json!({ "ok": true, "messageList": list, "hasMore": more })
                }
                Err(e) => json!({ "ok": false, "error": state.explain(&e) }),
            }
        }
        ("chat:send", Some(engine)) => {
            let friend = id_of(&arg["steamid"]);
            let text = arg["textValue"].as_str().unwrap_or_default().trim().to_owned();
            if text.is_empty() {
                return Some(json!({ "ok": false, "error": state.t("Boş mesaj gönderilemez.") }));
            }
            let Some(friend) = friend else { return Some(json!({ "ok": false, "error": "Kişi seçilmedi." })) };
            let sent = match engine.client() {
                Ok(client) => client.send_message(friend, &text, false).await,
                Err(e) => Err(e),
            };
            match sent {
                Ok(()) => {
                    state.log.write(Level::Info, &format!("chat: message sent -> {friend}"));
                    json!({ "ok": true, "ts": now_ms() })
                }
                Err(e) => json!({ "ok": false, "error": state.explain(&e) }),
            }
        }
        ("chat:read", Some(engine)) => {
            // read on Steam too, so the phone does not notify about it again; a failure does not matter
            if let (Some(friend), Ok(client)) = (id_of(arg), engine.client()) {
                let _ = client.ack_messages(friend, (now_ms() / 1000) as u32).await;
            }
            json!({ "ok": true })
        }
        _ => return None,
    })
}
