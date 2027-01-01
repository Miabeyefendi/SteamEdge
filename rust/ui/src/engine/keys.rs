//! Product keys: a queue per account worked off in the background, one key at a time. Steam stops taking keys after about 50 tries an hour and says
//! "on cooldown"; the queue then waits an hour and carries on, so a long list can be left alone. The results stay in the account file. The rules are
//! those of src/backend/keys.js.

use crate::host::{AppHandle, Manager};
use crate::log::Level;
use crate::{App, data, emit, now_ms, session};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use steam_core::client::Redeemed;
use tokio::sync::Notify;

const KEY_GAP_MS: u64 = 1500;
const KEY_COOLDOWN_MS: u64 = 60 * 60 * 1000;
const KEY_RESULT_LIMIT: usize = 1000;
const KEY_ON_COOLDOWN: i32 = 53;
const NOT_CONNECTED: &str = "Bağlı değil.";

// EPurchaseResultDetail of a refused key; anything else is "other" with the number
fn refusal(detail: i32) -> &'static str {
    match detail {
        9 => "owned",
        13 => "region",
        14 => "invalid",
        15 => "duplicate",
        24 => "needsBase",
        _ => "other",
    }
}

#[derive(Default)]
struct Run {
    running: bool,
    paused_until: u64,
    error: Option<String>,
    stop: bool,
    wake: Arc<Notify>,
}

static RUNS: Mutex<Option<HashMap<String, Run>>> = Mutex::new(None);

fn with_run<R>(id: &str, work: impl FnOnce(&mut Run) -> R) -> R {
    let mut runs = RUNS.lock().unwrap();
    work(runs.get_or_insert_with(HashMap::new).entry(id.to_owned()).or_default())
}

// ---- reading the pasted text ----

fn is_key_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-'
}

fn key_group(part: &str) -> bool {
    (4..=6).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

// The keys in a line: AAAAA-BBBBB-CCCCC, 3 to 6 groups of 4-6 upper case letters or digits, not part of a longer word
fn keys_in(line: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let mut i = 0;
    while i < chars.len() {
        let (at, c) = chars[i];
        let starts = (c.is_ascii_uppercase() || c.is_ascii_digit()) && (i == 0 || !is_key_char(chars[i - 1].1));
        if !starts {
            i += 1;
            continue;
        }
        // the longest run of groups that is a key and is not followed by more key characters
        let mut best: Option<usize> = None;
        let mut groups = 0;
        let mut j = i;
        loop {
            let begin = j;
            while j < chars.len() && (chars[j].1.is_ascii_uppercase() || chars[j].1.is_ascii_digit()) && j - begin < 6 {
                j += 1;
            }
            let len = j - begin;
            if !(4..=6).contains(&len) {
                break;
            }
            groups += 1;
            let end = chars.get(j).map_or(line.len(), |c| c.0);
            let ends_clean = chars.get(j).is_none_or(|c| !is_key_char(c.1));
            if groups >= 3 && ends_clean {
                best = Some(end);
            }
            if groups == 6 || chars.get(j).map(|c| c.1) != Some('-') {
                break;
            }
            j += 1;
        }
        match best {
            Some(end) => {
                let key = &line[at..end];
                debug_assert!(key.split('-').all(key_group));
                found.push((at, key.to_owned()));
                i = chars.iter().position(|c| c.0 == end).unwrap_or(chars.len());
            }
            None => i += 1,
        }
    }
    found
}

// A Steam store link, or "app/123", "app 123", "app:123": a request for the free license of that app
fn free_app(line: &str) -> Option<u32> {
    let lower = line.to_ascii_lowercase();
    let digits_after = |rest: &str| -> Option<u32> {
        let n: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let next = rest[n.len()..].chars().next();
        ((1..=9).contains(&n.len()) && next.is_none_or(|c| !c.is_alphanumeric() && c != '_')).then(|| n.parse().ok()).flatten()
    };
    if let Some(at) = lower.find("store.steampowered.com/app/")
        && let Some(n) = digits_after(&lower[at + "store.steampowered.com/app/".len()..])
    {
        return Some(n);
    }
    lower.match_indices("app").find_map(|(at, _)| {
        let word_start = lower[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric() && c != '_');
        let rest = &lower[at + 3..];
        let sep = rest.chars().next().filter(|c| matches!(c, '/' | ':' | ' '))?;
        word_start.then(|| digits_after(&rest[sep.len_utf8()..])).flatten()
    })
}

/// "NAME<TAB>KEY", "KEY" or several keys on one line. Keys are upper case: a name such as "Half-Life-Alyx" is not one. A line that holds nothing but a
/// (lower case) key counts too.
pub fn parse_key_text(text: &str) -> (Vec<Value>, usize) {
    let mut found = Vec::new();
    let mut invalid = 0;
    for line in text.split('\n') {
        let t = line.trim_end_matches('\r').trim();
        if t.is_empty() {
            continue;
        }
        let candidate = if !t.is_empty() && t.chars().all(is_key_char) { t.to_uppercase() } else { t.to_owned() };
        let keys = keys_in(&candidate);
        if keys.is_empty() {
            match free_app(t) {
                Some(app) => found.push(json!({ "key": format!("APP:{app}"), "name": "", "appid": app })),
                None => invalid += 1,
            }
            continue;
        }
        if keys.len() > 1 {
            found.extend(keys.into_iter().map(|(_, k)| json!({ "key": k, "name": "" })));
            continue;
        }
        let (_, key) = &keys[0];
        let at = candidate.rfind(key.as_str()).unwrap_or(0);
        let name: String = candidate[..at]
            .trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ':' | ';' | ',' | '|' | '-'))
            .trim()
            .chars()
            .take(80)
            .collect();
        found.push(json!({ "key": key, "name": name }));
    }
    (found, invalid)
}

// ---- the queue ----

fn state_of(app: &AppHandle, id: &str) -> Value {
    let state = app.state::<App>();
    let (queue, results) = state.with_data(id, |r| (r["keyQueue"].clone(), r["keyResults"].clone()));
    let results = results.as_array().cloned().unwrap_or_default();
    let used = results.iter().filter(|x| x["status"] == "used" || x["status"] == "claimed").count();
    let (running, paused_until, error) = with_run(id, |k| (k.running, k.paused_until, k.error.clone()));
    json!({
        "queue": queue.as_array().into_iter().flatten().map(|x| json!({ "key": x["key"], "name": x["name"].as_str().unwrap_or_default() })).collect::<Vec<_>>(),
        "results": results.iter().take(300).collect::<Vec<_>>(),
        "resultCount": results.len(),
        "usedCount": used,
        "running": running,
        "pausedUntil": paused_until,
        "error": error,
    })
}

fn changed(app: &AppHandle, id: &str) {
    if app.state::<App>().active() == id {
        emit(app, "keys:changed", state_of(app, id));
    }
    data::save_soon(app, id);
}

fn queue_len(app: &AppHandle, id: &str) -> usize {
    app.state::<App>().with_data(id, |r| r["keyQueue"].as_array().map_or(0, Vec::len))
}

// a wait that Stop cuts short
async fn sleep_keys(id: &str, ms: u64) {
    let wake = with_run(id, |k| k.wake.clone());
    let _ = tokio::time::timeout(Duration::from_millis(ms), wake.notified()).await;
}

fn add_keys(app: &AppHandle, id: &str, text: &str) -> (usize, usize, usize) {
    let (found, invalid) = parse_key_text(text);
    app.state::<App>().with_data(id, |r| {
        let mut known: HashSet<String> = ["keyQueue", "keyResults"]
            .iter()
            .flat_map(|f| r[*f].as_array().cloned().unwrap_or_default())
            .filter_map(|x| x["key"].as_str().map(str::to_owned))
            .collect();
        let (mut added, mut duplicates) = (0, 0);
        for x in found {
            let key = x["key"].as_str().unwrap_or_default().to_owned();
            if !known.insert(key) {
                duplicates += 1;
                continue;
            }
            if let Some(q) = r["keyQueue"].as_array_mut() {
                q.push(x);
                added += 1;
            }
        }
        (added, duplicates, invalid)
    })
}

// The next connected account that has not seen this key (not queued, not in its results, not in the key's trail)
fn forward_owned(app: &AppHandle, from: &str, item: &Value) -> Option<String> {
    let state = app.state::<App>();
    let key = item["key"].as_str().unwrap_or_default();
    let mut tried: Vec<String> = item["tried"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(str::to_owned)).collect();
    if !tried.iter().any(|t| t == from) {
        tried.push(from.to_owned());
    }
    for account in crate::accounts::list(&state.storage) {
        let id = account.steam_id;
        if tried.contains(&id) || state.engine(&id).is_none() {
            continue;
        }
        let seen = state.with_data(&id, |r| {
            ["keyQueue", "keyResults"].iter().any(|f| r[*f].as_array().is_some_and(|l| l.iter().any(|x| x["key"] == key)))
        });
        if seen {
            continue;
        }
        state.with_data(&id, |r| {
            if let Some(q) = r["keyQueue"].as_array_mut() {
                q.push(json!({ "key": key, "name": item["name"].as_str().unwrap_or_default(), "tried": tried }));
            }
            r.insert("keyActive".into(), true.into());
        });
        return Some(id);
    }
    None
}

fn process(app: &AppHandle, id: &str) {
    let started = with_run(id, |k| {
        if k.running {
            return false;
        }
        k.running = true;
        k.stop = false;
        k.error = None;
        true
    });
    if !started {
        return;
    }
    app.state::<App>().with_data(id, |r| r.insert("keyActive".into(), true.into()));
    changed(app, id);
    let (app, id) = (app.clone(), id.to_owned());
    crate::host::async_runtime::spawn(async move {
        let state = app.state::<App>();
        let label = state.account_label(&id);
        let (mut used, mut refused) = (0, 0);
        while !with_run(&id, |k| k.stop) && state.account(&id).is_some() && queue_len(&app, &id) > 0 {
            let paused = with_run(&id, |k| k.paused_until).saturating_sub(now_ms());
            if paused > 0 {
                sleep_keys(&id, paused.min(30_000)).await;
                changed(&app, &id);
                continue;
            }
            let Some(engine) = state.engine(&id) else {
                with_run(&id, |k| k.error = Some(NOT_CONNECTED.into()));
                changed(&app, &id);
                sleep_keys(&id, 30_000).await;
                continue;
            };
            let item = state.with_data(&id, |r| r["keyQueue"][0].clone());
            let free = item["appid"].as_u64().filter(|a| *a > 0).map(|a| a as u32);
            let key = item["key"].as_str().unwrap_or_default().to_owned();
            let asked = match engine.client() {
                Ok(client) => match free {
                    Some(app_id) => client.claim_free_app(app_id).await,
                    None => client.redeem_key(&key).await,
                },
                Err(e) => Err(e),
            };
            let r: Redeemed = match asked {
                Ok(r) => {
                    with_run(&id, |k| k.error = None);
                    r
                }
                // no answer from Steam: the key stays in the queue and is tried again shortly
                Err(e) => {
                    let why = state.explain(&e);
                    state.log.write(Level::Warn, &format!("[{label}] key redeem: no answer ({why})"));
                    with_run(&id, |k| k.error = Some(why));
                    changed(&app, &id);
                    sleep_keys(&id, 30_000).await;
                    continue;
                }
            };
            if !r.ok && r.detail == KEY_ON_COOLDOWN {
                with_run(&id, |k| k.paused_until = now_ms() + KEY_COOLDOWN_MS);
                state.log.write(Level::Info, &format!("[{label}] key redeem: Steam rate limit, waiting an hour"));
                changed(&app, &id);
                continue;
            }
            let status = match (free.is_some(), r.ok) {
                (true, true) if r.granted => "claimed",
                (true, true) => "notGranted",
                (true, false) => "other",
                (false, true) => "used",
                (false, false) => refusal(r.detail),
            };
            if r.ok && (free.is_none() || r.granted) {
                used += 1;
            } else {
                refused += 1;
            }
            // "already owned": with the setting on, the key goes to the next connected account that has not seen it, so a spare key is not wasted
            let forward_on = state.settings.lock().unwrap().on("keyForwardOwned");
            let forward = if status == "owned" && forward_on { forward_owned(&app, &id, &item) } else { None };
            let forwarded_to = forward.as_ref().map(|f| state.account_label(f)).unwrap_or_default();
            let name = item["name"]
                .as_str()
                .filter(|n| !n.is_empty())
                .map(str::to_owned)
                .or_else(|| free.map(|a| format!("App {a}")))
                .unwrap_or_default();
            let result = json!({ "key": key, "name": name, "status": status, "detail": r.detail, "packages": r.packages.iter().take(5).collect::<Vec<_>>(),
                                 "ts": now_ms(), "forwardedTo": forwarded_to });
            state.with_data(&id, |rec| {
                if let Some(q) = rec["keyQueue"].as_array_mut()
                    && !q.is_empty()
                {
                    q.remove(0);
                }
                if let Some(list) = rec["keyResults"].as_array_mut() {
                    list.insert(0, result);
                    list.truncate(KEY_RESULT_LIMIT);
                }
            });
            let detail = if forwarded_to.is_empty() { String::new() } else { format!(", forwarded to {forwarded_to}") };
            state.log.write(Level::Info, &format!("[{label}] key redeem: {status} ({}){detail}", r.detail));
            changed(&app, &id);
            if let Some(next) = forward {
                changed(&app, &next);
                process(&app, &next);
            }
            if queue_len(&app, &id) > 0 && !with_run(&id, |k| k.stop) {
                sleep_keys(&id, KEY_GAP_MS).await;
            }
        }
        let stopped = with_run(&id, |k| {
            k.running = false;
            k.stop
        });
        let left = queue_len(&app, &id);
        if left == 0 || stopped {
            state.with_data(&id, |r| r.insert("keyActive".into(), false.into()));
        }
        changed(&app, &id);
        state.save_data(&id);
        if left == 0 && used + refused > 0 {
            let feed = json!({ "kind": "inventory", "title": "Anahtarlar", "text": "Anahtar kuyruğu bitti. Sonuçlar Anahtarlar sayfasında.",
                               "status": if used > 0 { "Başarılı" } else { "Uyarı" } });
            session::account_event(&app, &id, json!({ "typeName": "keysDone", "feedEntry": feed }));
        }
    });
}

/// The queue was running when the app closed or the connection was lost: it carries on once the account is back.
pub fn resume(app: &AppHandle, id: &str) {
    let active = app.state::<App>().with_data(id, |r| r["keyActive"] == true);
    if active && queue_len(app, id) > 0 {
        process(app, id);
    }
}

/// The account's jobs end (removed, signed out, the app closes).
pub fn stop(id: &str) {
    with_run(id, |k| {
        k.stop = true;
        k.wake.notify_waiters();
    });
}

pub async fn answer(app: &AppHandle, channel: &str, arg: &Value) -> Option<Value> {
    let state = app.state::<App>();
    let id = state.active();
    let none = id.is_empty();
    Some(match channel {
        "keys:state" if none => {
            json!({ "queue": [], "results": [], "resultCount": 0, "usedCount": 0, "running": false, "pausedUntil": 0, "error": null })
        }
        "keys:state" => state_of(app, &id),
        "keys:add" if none => json!({ "ok": false, "error": "Oturum yok, tekrar giriş yap." }),
        "keys:add" => {
            let (added, duplicates, invalid) = add_keys(app, &id, arg.as_str().unwrap_or_default());
            changed(app, &id);
            if added > 0 {
                process(app, &id);
            }
            json!({ "ok": true, "added": added, "duplicates": duplicates, "invalid": invalid })
        }
        "keys:start" | "keys:stop" | "keys:clear" if none => json!({ "ok": false }),
        "keys:start" => {
            if arg == true {
                with_run(&id, |k| k.paused_until = 0);
            }
            process(app, &id);
            json!({ "ok": true })
        }
        "keys:stop" => {
            stop(&id);
            state.with_data(&id, |r| r.insert("keyActive".into(), false.into()));
            json!({ "ok": true })
        }
        "keys:clear" => {
            let field = match arg.as_str() {
                Some("queue") => Some("keyQueue"),
                Some("results") => Some("keyResults"),
                _ => None,
            };
            if let Some(field) = field {
                state.with_data(&id, |r| r.insert(field.into(), json!([])));
            }
            changed(app, &id);
            json!({ "ok": true })
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_keys() {
        let text = "Portal 2\tAAAAA-BBBBB-CCCCC\nabcde-fghij-klmno\nAAAA1-BBBB2-CCCC3 DDDD4-EEEE5-FFFF6\nHalf-Life-Alyx\nhttps://store.steampowered.com/app/440/TF2/\napp 570\nXAAAAAA-BBBBB-CCCCC\nHalf-Life-Alyx edition\n\n";
        let (found, invalid) = parse_key_text(text);
        let keys: Vec<&str> = found.iter().map(|x| x["key"].as_str().unwrap()).collect();
        assert_eq!(
            keys,
            ["AAAAA-BBBBB-CCCCC", "ABCDE-FGHIJ-KLMNO", "AAAA1-BBBB2-CCCC3", "DDDD4-EEEE5-FFFF6", "HALF-LIFE-ALYX", "APP:440", "APP:570"]
        );
        assert_eq!(found[0]["name"], "Portal 2");
        assert_eq!(found[5]["appid"], 440);
        assert_eq!(invalid, 2);
    }

    #[test]
    fn key_shapes() {
        assert_eq!(keys_in("AAAA-BBBB-CCCC-DDDD-EEEE").len(), 1);
        assert!(keys_in("AAAA-BBBB").is_empty());
        assert!(keys_in("AAAAAAA-BBBB-CCCC").is_empty());
        assert_eq!(keys_in("Name: AAAAA-BBBBB-CCCCC!")[0].1, "AAAAA-BBBBB-CCCCC");
        assert_eq!(refusal(9), "owned");
        assert_eq!(refusal(2), "other");
    }
}
