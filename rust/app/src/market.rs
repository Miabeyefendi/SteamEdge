//! The Inventory page and the Community Market: the items, the prices and the sale history (one queue, one request gate), the order book, the sale,
//! the account's listings and the CSV export. The rules are those of src/backend/market.js, sell.js and inventory.js.

use crate::log::Level;
use crate::{App, emit, jobs, now_ms};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use steam_core::Error;
use steam_core::engine::Engine;
use steam_core::market::{self as m, Fail, Problem};
use tauri::{AppHandle, Manager};

const NOT_CONNECTED: &str = "Bağlı değil.";
const LIMIT_TEXT: &str = "Steam istek sınırı aşıldı (429)";
// MEASURED: Steam serves 20 priceoverview requests, then 429 until about 30 s have passed; 18 leave a margin
const BATCH_SIZE: u32 = 18;
const BATCH_COOLDOWN_MS: u64 = 32_000;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(25);
const MAX_TRIES: u32 = 3;
// entries before v2 may hold amounts fetched in the wrong currency
const PRICE_VERSION: u64 = 2;
const HISTORY_VERSION: u64 = 1;
const SELL_GAP_MS: u64 = 1500;
const SELL_REPEAT_MS: u64 = 10 * 60 * 1000;
const SOURCES_LIFE_MS: u64 = 10 * 60 * 1000;
const WALLET_LIFE_MS: u64 = 60 * 60 * 1000;

struct Wanted {
    h: String,
    price: bool,
    history: bool,
}

#[derive(Default)]
struct Market {
    price_file: PathBuf,
    history_file: PathBuf,
    prices: Map<String, Value>,
    history: Map<String, Value>,
    queue: VecDeque<Wanted>,
    running: bool,
    cancel: bool,
    // Steam said 429: a request before this would only make the wait longer
    blocked_until: u64,
    strikes: u32,
    // a reset (account switch) starts a new generation: the old run drops out without touching the new one
    generation: u64,
    price_tries: HashMap<String, u32>,
    history_tries: HashMap<String, u32>,
    sources: Option<(String, u64, Value)>,
    wallets: HashMap<String, (u64, Value)>,
    sell_in_flight: HashSet<String>,
    sell_done: HashMap<String, u64>,
}

static MARKET: Mutex<Option<Market>> = Mutex::new(None);
// Every market request passes here one at a time, spaced out: the price queue, the history, the order book and the sale share Steam's one limit
static GATE: tokio::sync::Mutex<u64> = tokio::sync::Mutex::const_new(0);

fn with<R>(work: impl FnOnce(&mut Market) -> R) -> R {
    work(MARKET.lock().unwrap().get_or_insert_with(Market::default))
}

fn read_map(file: &PathBuf) -> Map<String, Value> {
    std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Reads the caches from the cache folder.
pub fn setup(state: &App) {
    let price_file = state.storage.cache("prices.json");
    let history_file = state.storage.cache("history.json");
    let (prices, history) = (read_map(&price_file), read_map(&history_file));
    with(|m| {
        m.prices = prices;
        m.history = history;
        m.price_file = price_file;
        m.history_file = history_file;
    });
}

fn write_file(file: &PathBuf, value: &Map<String, Value>) {
    let Ok(bytes) = serde_json::to_vec(value) else { return };
    let tmp = file.with_extension("json.tmp");
    if std::fs::write(&tmp, bytes).is_ok() {
        if file.exists() {
            let _ = std::fs::copy(file, file.with_extension("json.bak"));
        }
        let _ = std::fs::rename(tmp, file);
    }
}

fn save(m: &Market) {
    write_file(&m.price_file, &m.prices);
    write_file(&m.history_file, &m.history);
}

fn setting(app: &AppHandle, key: &str) -> Value {
    app.state::<App>().settings.lock().unwrap().value(key)
}

// `x || fallback` of a number setting
fn number_or(app: &AppHandle, key: &str, fallback: f64) -> f64 {
    let n = app.state::<App>().settings.lock().unwrap().number(key);
    if n == 0.0 || n.is_nan() { fallback } else { n }
}

fn active_engine(app: &AppHandle) -> Option<Arc<Engine>> {
    let state = app.state::<App>();
    state.engine(&state.active())
}

// The account a request names, else the one on screen
fn named(arg: &Value) -> Option<String> {
    arg.as_str().map(str::to_owned).or_else(|| arg.as_u64().map(|n| n.to_string())).filter(|s| !s.is_empty())
}

fn engine_for(app: &AppHandle, owner: Option<String>) -> Option<Arc<Engine>> {
    let state = app.state::<App>();
    state.engine(&owner.unwrap_or_else(|| state.active()))
}

// ---- caches ----
// An entry is stamped with the currency it was fetched in: one in another currency is not used (a TRY amount read as USD is 40 times off)

fn fresh(app: &AppHandle, e: &Value, version: u64, currency: Option<&str>, hours_key: &str, hours: f64) -> bool {
    let ttl = (number_or(app, hours_key, hours) * 3_600_000.0) as u64;
    e["v"].as_u64() == Some(version)
        && currency.is_some_and(|c| e["cur"].as_str() == Some(c))
        && now_ms().saturating_sub(e["ts"].as_u64().unwrap_or(0)) <= ttl
}

fn cached_price(app: &AppHandle, m: &Market, h: &str, currency: Option<&str>) -> Option<Value> {
    let e = m.prices.get(h)?;
    fresh(app, e, PRICE_VERSION, currency, "priceRefreshHours", 24.0).then(|| e["price"].clone())
}

// the median of real sales hardly moves in a day: it is kept longer than a price
fn cached_history(app: &AppHandle, m: &Market, h: &str, currency: Option<&str>) -> Option<Value> {
    let e = m.history.get(h)?;
    fresh(app, e, HISTORY_VERSION, currency, "historyRefreshHours", 72.0).then(|| e["hist"].clone())
}

fn add_to_queue(m: &mut Market, h: &str, price: bool, history: bool) {
    match m.queue.iter_mut().find(|w| w.h == h) {
        Some(w) => {
            w.price |= price;
            w.history |= history;
        }
        None => m.queue.push_back(Wanted { h: h.to_owned(), price, history }),
    }
}

fn in_queue(m: &Market, h: &str, price: bool) -> bool {
    m.queue.iter().any(|w| w.h == h && if price { w.price } else { w.history })
}

// ---- the gate ----

async fn gate<T>(app: &AppHandle, min_gap: u64, work: impl Future<Output = T>) -> T {
    let mut last = GATE.lock().await;
    let gap = (number_or(app, "apiRequestDelayMs", 350.0).max(0.0) as u64).max(min_gap);
    let wait = (*last + gap).saturating_sub(now_ms());
    if wait > 0 {
        tokio::time::sleep(Duration::from_millis(wait)).await;
    }
    *last = now_ms();
    work.await
}

fn is_timeout(e: &Error) -> bool {
    match e {
        Error::At(_, inner) => is_timeout(inner),
        Error::Request(r) => r.is_timeout(),
        Error::Deadline => true,
        _ => false,
    }
}

// What a refusal says, in the user's language
fn fail_text(state: &App, f: &Fail) -> String {
    if let Some(raw) = &f.raw {
        return raw.clone();
    }
    let mut text = state.t(f.text);
    if let Some(fill) = &f.fill {
        text = text.replace('#', fill);
    }
    text + f.after.as_deref().unwrap_or_default()
}

fn problem_text(state: &App, p: &Problem) -> String {
    match p {
        Problem::Request(e) => state.explain(e),
        Problem::Refused(f) => fail_text(state, f),
    }
}

// ---- the queue ----
// One queue, item by item: an item's lowest price and its sale history are fetched in the same round, then the next item

struct Fetched {
    again: bool,
    limit: bool,
}

async fn fetch_price(app: &AppHandle, engine: &Engine, h: &str) -> Fetched {
    let tries = with(|m| {
        let n = m.price_tries.entry(h.to_owned()).or_insert(0);
        *n += 1;
        *n
    });
    let state = app.state::<App>();
    let code = engine.currency();
    let mut timed_out = false;
    let mut no_currency = false;
    let mut price = Value::Null;
    if code.is_none() {
        no_currency = true;
    } else if let Ok(web) = engine.web().await {
        match gate(app, 0, tokio::time::timeout(REQUEST_TIMEOUT, m::price(&web, code, h))).await {
            Err(_) => timed_out = true,
            Ok(Err(Problem::Request(e))) => timed_out = is_timeout(&e),
            // the limit is not the item's fault: no try counted, nothing cached, the queue waits and asks again
            Ok(Err(Problem::Refused(f))) if f.rate_limited => {
                with(|m| m.price_tries.insert(h.to_owned(), tries - 1));
                return Fetched { again: true, limit: true };
            }
            Ok(Err(Problem::Refused(_))) => {}
            Ok(Ok(found)) => price = found.unwrap_or(Value::Null),
        }
    }
    if timed_out && tries < MAX_TRIES {
        state.log.write(Level::Warn, &format!("market: price request timed out, asking again: {h}"));
        return Fetched { again: true, limit: false };
    }
    if no_currency && tries < MAX_TRIES {
        state.log.write(Level::Warn, &format!("market currency not read yet, price postponed: {h}"));
        return Fetched { again: true, limit: false };
    }
    if no_currency {
        state.log.write(Level::Warn, &format!("could not get the price ({tries} attempts): {h} - no currency"));
    }
    with(|m| {
        m.price_tries.remove(h);
        m.prices.insert(h.to_owned(), json!({ "price": price, "ts": now_ms(), "cur": code, "v": PRICE_VERSION }));
    });
    emit(app, "price:one", json!({ "hashName": h, "price": price }));
    Fetched { again: false, limit: false }
}

async fn fetch_history(app: &AppHandle, engine: &Engine, h: &str) -> Fetched {
    let tries = with(|m| {
        let n = m.history_tries.entry(h.to_owned()).or_insert(0);
        *n += 1;
        *n
    });
    let mut timed_out = false;
    let mut hist = Value::Null;
    if let Ok(web) = engine.web().await {
        match gate(app, 0, tokio::time::timeout(REQUEST_TIMEOUT, m::price_history(&web, h, now_ms() as i64))).await {
            Err(_) => timed_out = true,
            Ok(Err(Problem::Request(e))) => timed_out = is_timeout(&e),
            Ok(Err(Problem::Refused(f))) if f.rate_limited => {
                with(|m| m.history_tries.insert(h.to_owned(), tries - 1));
                return Fetched { again: true, limit: true };
            }
            Ok(Err(Problem::Refused(_))) => {}
            Ok(Ok(found)) => hist = found.unwrap_or(Value::Null),
        }
    }
    if timed_out && tries < MAX_TRIES {
        app.state::<App>().log.write(Level::Warn, &format!("market: history request timed out, asking again: {h}"));
        return Fetched { again: true, limit: false };
    }
    let code = engine.currency();
    with(|m| {
        m.history_tries.remove(h);
        m.history.insert(h.to_owned(), json!({ "hist": hist, "ts": now_ms(), "cur": code, "v": HISTORY_VERSION }));
    });
    emit(app, "history:one", json!({ "hashName": h, "history": hist }));
    Fetched { again: false, limit: false }
}

// A wait the user can cut short with Cancel; a reset ends it too
async fn market_sleep(ms: u64, generation: u64) {
    let end = now_ms() + ms;
    while now_ms() < end && with(|m| !m.cancel && m.generation == generation) {
        tokio::time::sleep(Duration::from_millis((end - now_ms()).clamp(1, 1000))).await;
    }
}

fn progress(app: &AppHandle, total: usize, done: usize, left: usize, waiting: bool) {
    emit(app, "history:progress", json!({ "totalSum": total, "doneOnes": done, "leftover": left, "isWaiting": waiting }));
}

fn start_queue(app: &AppHandle) {
    let Some((generation, total)) = with(|m| {
        if m.running || m.queue.is_empty() {
            return None;
        }
        m.running = true;
        m.cancel = false;
        Some((m.generation, m.queue.len()))
    }) else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut done = 0usize;
        // the quota counts requests, not items: an item can spend two
        let mut requests = 0u32;
        loop {
            let next = with(|m| {
                if m.generation != generation {
                    return Err(true);
                }
                if m.cancel {
                    m.queue.clear();
                    return Err(false);
                }
                m.queue.pop_front().ok_or(false)
            });
            let item = match next {
                Ok(item) => item,
                Err(true) => return,
                Err(false) => break,
            };
            let Some(engine) = active_engine(&app) else {
                with(|m| {
                    m.queue.clear();
                    m.cancel = true;
                });
                break;
            };
            let code = engine.currency();
            let (mut again, mut limit) = (false, false);
            if item.price && with(|m| cached_price(&app, m, &item.h, code).is_none()) {
                requests += 1;
                let r = fetch_price(&app, &engine, &item.h).await;
                (again, limit) = (r.again, r.limit);
            }
            // same item, same round: its average does not wait for the whole list again
            if !again && item.history && with(|m| cached_history(&app, m, &item.h, code).is_none()) {
                requests += 1;
                let r = fetch_history(&app, &engine, &item.h).await;
                again = r.again;
                limit |= r.limit;
            }
            // the account changed while the request was out: nothing of this run belongs to the new one
            let Some(remaining) = with(|m| {
                if m.generation != generation {
                    return None;
                }
                if again {
                    m.queue.push_back(item);
                }
                Some(m.queue.len())
            }) else {
                return;
            };
            if !again {
                done += 1;
            }
            emit(&app, "price:progress", json!({ "remaining": remaining, "cooldown": remaining > 0 }));
            progress(&app, total, done, remaining, false);
            if done.is_multiple_of(10) {
                with(|m| save(m));
            }
            // Steam said 429: wait at once, longer each time (1, 2, 4, then 5 minutes); the first answer that works starts over
            if limit {
                let wait = with(|m| {
                    m.strikes += 1;
                    let wait = (60_000u64 << (m.strikes - 1).min(8)).min(300_000);
                    m.blocked_until = now_ms() + wait;
                    wait
                });
                requests = 0;
                app.state::<App>().log.write(Level::Warn, &format!("market: Steam request limit (429), waiting {} s", wait / 1000));
                progress(&app, total, done, remaining, true);
                market_sleep(wait, generation).await;
                with(|m| m.blocked_until = 0);
                continue;
            }
            with(|m| m.strikes = 0);
            // the window is full: wait for the quota to reset
            if remaining > 0 && requests >= BATCH_SIZE {
                requests = 0;
                progress(&app, total, done, remaining, true);
                market_sleep(BATCH_COOLDOWN_MS, generation).await;
            }
        }
        let abandoned = with(|m| {
            if m.generation != generation {
                return None;
            }
            m.running = false;
            m.blocked_until = 0;
            m.strikes = 0;
            m.price_tries.clear();
            m.history_tries.clear();
            save(m);
            Some(std::mem::take(&mut m.cancel))
        });
        if let Some(abandon) = abandoned {
            emit(&app, "price:progress", json!({ "remaining": 0, "cooldown": false }));
            emit(
                &app,
                "history:progress",
                json!({ "totalSum": total, "doneOnes": done, "leftover": 0, "isFinished": true, "abandon": abandon }),
            );
        }
    });
}

/// The account on screen changed: the queue, its waiting and its request line were the old account's.
pub fn account_changed(app: &AppHandle) {
    with(|m| {
        m.generation += 1;
        m.queue.clear();
        m.running = false;
        m.cancel = false;
        m.blocked_until = 0;
        m.strikes = 0;
        m.price_tries.clear();
        m.history_tries.clear();
    });
    if let Ok(mut last) = GATE.try_lock() {
        *last = 0;
    }
    emit(app, "price:progress", json!({ "remaining": 0, "cooldown": false }));
    emit(app, "history:progress", json!({ "totalSum": 0, "doneOnes": 0, "leftover": 0, "isFinished": true, "abandon": true }));
}

// hashNames, or { hashNames, cacheOnly }: (the unique names, cache only)
fn names_of(arg: &Value) -> (Vec<String>, bool) {
    let list = if arg.is_array() { arg } else { &arg["hashNames"] };
    let mut seen = HashSet::new();
    let names = list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|h| h.as_str().filter(|s| !s.is_empty()).map(str::to_owned))
        .filter(|h| seen.insert(h.clone()))
        .collect();
    (names, !arg.is_array() && arg["cacheOnly"] == true)
}

fn prices_for(app: &AppHandle, arg: &Value) -> Value {
    let Some(engine) = active_engine(app) else { return json!({ "ok": false, "error": NOT_CONNECTED }) };
    let (names, cache_only) = names_of(arg);
    // Settings > "Fetch the average alongside the price"
    let with_average = setting(app, "fetchAvgWithPrice") != false;
    let code = engine.currency();
    let (out, missing, queued) = with(|m| {
        let mut out = Map::new();
        let mut missing = Vec::new();
        for h in &names {
            match cached_price(app, m, h, code) {
                Some(p) => {
                    out.insert(h.clone(), p);
                }
                None if !in_queue(m, h, true) => missing.push(h.clone()),
                None => {}
            }
        }
        if !cache_only {
            for h in &missing {
                let history = with_average && cached_history(app, m, h, code).is_none();
                add_to_queue(m, h, true, history);
            }
        }
        (out, missing.len(), m.queue.len())
    });
    if cache_only {
        return json!({ "ok": true, "prices": out, "queued": 0, "lacking": missing });
    }
    start_queue(app);
    json!({ "ok": true, "prices": out, "queued": queued })
}

fn history_for(app: &AppHandle, arg: &Value) -> Value {
    let Some(engine) = active_engine(app) else { return json!({ "ok": false, "error": NOT_CONNECTED }) };
    let (names, cache_only) = names_of(arg);
    let code = engine.currency();
    let (out, lacking, queued) = with(|m| {
        let mut out = Map::new();
        let mut lacking = Vec::new();
        for h in &names {
            match cached_history(app, m, h, code) {
                Some(found) => {
                    out.insert(h.clone(), found);
                }
                None if !in_queue(m, h, false) => lacking.push(h.clone()),
                None => {}
            }
        }
        if !cache_only {
            for h in &lacking {
                add_to_queue(m, h, false, true);
            }
        }
        (out, lacking.len(), if cache_only { 0 } else { m.queue.len() })
    });
    if !cache_only {
        start_queue(app);
    }
    json!({ "ok": true, "history": out, "lacking": lacking, "queueList": queued })
}

// ---- the sale ----

// limit: Steam stopped listing (stop); skip: this item cannot be listed (next); general: unclear, twice in a row counts as a limit
fn sale_error_type(message: &str, http: Option<u16>) -> &'static str {
    let m = message.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| m.contains(w));
    if any(&["already have a listing", "no longer in your inventory", "not allowed to be traded", "specified item"]) {
        return "skip";
    }
    if matches!(http, Some(429 | 502 | 503))
        || any(&["too many", "pending confirmation", "previous action", "wallet", "maximum", "exceed", "rate limit", "try again later"])
    {
        return "limit";
    }
    "general"
}

async fn sell(app: &AppHandle, arg: &Value) -> Value {
    let state = app.state::<App>();
    // the account the sale started on: a batch that waited minutes must not list on the account on screen now
    let owner = named(&arg["steamID"]);
    let Some(engine) = engine_for(app, owner.clone()) else { return json!({ "ok": false, "error": NOT_CONNECTED, "typeName": "limit" }) };
    let source = if arg["appid"].is_null() {
        Some((m::COMMUNITY_APP, m::COMMUNITY_CONTEXT.to_owned()))
    } else {
        m::valid_source(&arg["appid"], &arg["contextId"])
    };
    let Some((app_id, context)) = source else {
        return json!({ "ok": false, "error": state.t("Geçersiz envanter."), "typeName": "skip" });
    };
    let steam_id = owner.filter(|o| state.account(o).is_some()).unwrap_or_else(|| state.active());
    let asset = named(&arg["assetId"]).unwrap_or_default();
    let key = if app_id == m::COMMUNITY_APP { format!("{steam_id}:{asset}") } else { format!("{steam_id}:{app_id}:{asset}") };
    let refused = with(|m| {
        let recent = m.sell_done.get(&key).is_some_and(|at| now_ms().saturating_sub(*at) < SELL_REPEAT_MS);
        if m.sell_in_flight.contains(&key) || recent {
            return true;
        }
        m.sell_in_flight.insert(key.clone());
        false
    });
    if refused {
        return json!({ "ok": false, "error": state.t("Bu öğe için istek zaten gönderildi."), "typeName": "skip" });
    }
    let number = |v: &Value| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()).unwrap_or(0.0);
    let price = number(&arg["priceCents"]).round().max(0.0) as u64;
    let count = Some(number(&arg["amount"]) as u64).filter(|n| *n > 0).unwrap_or(1);
    let result = match engine.web().await {
        Ok(web) => gate(app, SELL_GAP_MS, m::sell_item(&web, &asset, price, count, app_id, &context)).await,
        Err(e) => Err(Problem::Request(e)),
    };
    with(|m| {
        m.sell_in_flight.remove(&key);
        if result.is_ok() {
            m.sell_done.insert(key.clone(), now_ms());
        }
    });
    match result {
        Ok(result) => {
            // "put on sale": a listing was made, whether it sold is not known; the amount is what the seller keeps
            jobs::add_stat(app, &steam_id, &[("cardsSold", count), ("saleAmount", price * count), ("pricedForSale", count)]);
            json!({ "ok": true, "result": result })
        }
        Err(p) => {
            let (said, http) = match &p {
                Problem::Refused(f) => (f.raw.clone().or_else(|| f.fill.clone()).unwrap_or_default(), f.http),
                Problem::Request(_) => (String::new(), None),
            };
            let error = match &p {
                Problem::Refused(f) if f.raw.is_none() && f.text == "Listeleme reddedildi" => state.t("Listeleme reddedildi"),
                _ => problem_text(&state, &p),
            };
            let kind = sale_error_type(if said.is_empty() { &error } else { &said }, http);
            json!({ "ok": false, "error": error, "typeName": kind, "http": http })
        }
    }
}

fn fee_number(v: &Value, fallback: f64) -> f64 {
    if v.is_null() {
        return fallback;
    }
    v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()).unwrap_or(f64::NAN)
}

async fn wallet_of(app: &AppHandle, engine: &Engine) -> Result<Value, String> {
    let state = app.state::<App>();
    let who = state.active();
    if let Some(kept) =
        with(|m| m.wallets.get(&who).filter(|(at, _)| now_ms().saturating_sub(*at) < WALLET_LIFE_MS).map(|(_, w)| w.clone()))
    {
        return Ok(kept);
    }
    let web = engine.web().await.map_err(|e| state.explain(&e))?;
    let base = m::profile_base(&web, engine.vanity().await.as_deref());
    let read = tokio::time::timeout(REQUEST_TIMEOUT, gate(app, 0, m::wallet_info(&web, &base))).await;
    let wallet = match read {
        Err(_) => return Err(state.t("zaman aşımı")),
        Ok(Err(e)) => return Err(state.explain(&e)),
        Ok(Ok(w)) => Value::Object(w),
    };
    with(|m| m.wallets.insert(who, (now_ms(), wallet.clone())));
    Ok(wallet)
}

async fn sale_fee(app: &AppHandle, arg: &Value) -> Value {
    let state = app.state::<App>();
    let Some(engine) = active_engine(app) else { return json!({ "ok": false, "error": NOT_CONNECTED }) };
    let failed = |why: &str| format!("{} {}", state.t("Steam ücret hesabı yüklenemedi:"), state.t(why));
    let wallet = match wallet_of(app, &engine).await {
        Ok(w) => w,
        Err(why) => {
            state.log.write(Level::Warn, &format!("could not read the wallet fee fields: {why}"));
            return json!({ "ok": false, "error": failed(&why) });
        }
    };
    // the page works the amounts out with these at once while Steam's script is not answering
    let fee = json!({
        "pct": fee_number(&wallet["wallet_fee_percent"], 0.05),
        "pubPct": fee_number(&wallet["wallet_publisher_fee_percent_default"], 0.10),
        "min": fee_number(&wallet["wallet_fee_minimum"], 1.0).trunc(),
        "base": fee_number(&wallet["wallet_fee_base"], 0.0).trunc(),
    });
    let totals: Vec<u64> =
        arg.as_array().into_iter().flatten().take(5000).map(|x| x.as_f64().unwrap_or(0.0).round().max(0.0) as u64).collect();
    let web = match engine.web().await {
        Ok(web) => web,
        Err(e) => return json!({ "ok": false, "error": failed(&state.explain(&e)), "fee": fee }),
    };
    match tokio::time::timeout(REQUEST_TIMEOUT, crate::fee::compute(app, &web, &wallet, &totals)).await {
        Ok(Ok(outcome)) => json!({ "ok": true, "outcomeData": outcome, "rate": engine.currency(), "fee": fee }),
        Ok(Err(why)) => {
            state.log.write(Level::Warn, &format!("could not calculate the sale fee: {why}"));
            json!({ "ok": false, "error": failed(&why), "fee": fee })
        }
        Err(_) => json!({ "ok": false, "error": failed("zaman aşımı"), "fee": fee }),
    }
}

// ---- inventory ----

async fn inventory(app: &AppHandle, arg: &Value) -> Value {
    let state = app.state::<App>();
    let Some(engine) = active_engine(app) else { return json!({ "ok": false, "error": NOT_CONNECTED }) };
    let source = if arg.is_null() {
        Some((m::COMMUNITY_APP, m::COMMUNITY_CONTEXT.to_owned()))
    } else {
        m::valid_source(&arg["appid"], &arg["contextId"])
    };
    let Some((app_id, context)) = source else { return json!({ "ok": false, "error": state.t("Geçersiz envanter.") }) };
    let name: Option<String> = arg["appName"].as_str().filter(|n| !n.is_empty()).map(|n| n.chars().take(80).collect());
    let Ok(steam_id) = state.active().parse::<u64>() else { return json!({ "ok": false, "error": NOT_CONNECTED }) };
    let read = match engine.web().await {
        Ok(web) => m::inventory(&web, steam_id, app_id, &context, name.as_deref()).await,
        Err(e) => Err(e),
    };
    match read {
        Ok((items, incomplete)) => json!({ "ok": true, "items": items, "incomplete": incomplete }),
        Err(e) => json!({ "ok": false, "error": state.explain(&e) }),
    }
}

async fn inventory_sources(app: &AppHandle) -> Value {
    let state = app.state::<App>();
    let Some(engine) = active_engine(app) else { return json!({ "ok": false, "error": NOT_CONNECTED }) };
    let who = state.active();
    if let Some(kept) =
        with(|m| m.sources.as_ref().filter(|(id, at, _)| *id == who && now_ms().saturating_sub(*at) < SOURCES_LIFE_MS).map(|s| s.2.clone()))
    {
        return kept;
    }
    let read = match engine.web().await {
        Ok(web) => {
            let base = m::profile_base(&web, engine.vanity().await.as_deref());
            gate(app, 0, m::inventory_sources(&web, &base)).await
        }
        Err(e) => Err(e),
    };
    match read {
        Ok((found, list)) => {
            let value = json!({ "ok": true, "found": found, "list": list });
            with(|m| m.sources = Some((who, now_ms(), value.clone())));
            value
        }
        Err(e) => json!({ "ok": false, "error": state.explain(&e) }),
    }
}

async fn unpack_booster(app: &AppHandle, arg: &Value) -> Value {
    let state = app.state::<App>();
    let Some(engine) = active_engine(app) else { return json!({ "ok": false, "error": NOT_CONNECTED }) };
    let asset = named(&arg["assetId"]).unwrap_or_default();
    let app_id = arg["appid"].as_f64().or_else(|| arg["appid"].as_str()?.trim().parse().ok()).unwrap_or(0.0).max(0.0) as u32;
    let opened = match engine.web().await {
        Ok(web) => {
            let base = m::profile_base(&web, engine.vanity().await.as_deref());
            gate(app, 0, m::unpack_booster(&web, &base, &asset, app_id)).await
        }
        Err(e) => Err(Problem::Request(e)),
    };
    match opened {
        Ok(items) => json!({ "ok": true, "items": items }),
        Err(p) => json!({ "ok": false, "error": problem_text(&state, &p) }),
    }
}

// ---- CSV ----

// A text that starts with = + - or @ would run as a formula in a spreadsheet: a game or item name is chosen by other people
fn csv_cell(v: &Value) -> String {
    let text = match v {
        Value::Null => return String::new(),
        // as JavaScript writes it: 3 and 1.5, never 3.0
        Value::Number(n) => {
            return n.as_f64().filter(|f| f.is_finite()).map_or(String::new(), |f| if n.is_f64() { f.to_string() } else { n.to_string() });
        }
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let text = if text.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{text}") } else { text };
    if text.contains(['"', ',', '\r', '\n']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text }
}

pub fn to_csv(rows: &[Value]) -> String {
    let lines: Vec<String> =
        rows.iter().map(|row| row.as_array().into_iter().flatten().map(csv_cell).collect::<Vec<_>>().join(",")).collect();
    lines.join("\r\n") + "\r\n"
}

async fn export_csv(app: &AppHandle, rows: &Value) -> Value {
    let state = app.state::<App>();
    let valid =
        rows.as_array().filter(|r| !r.is_empty() && r.len() <= 200_000 && r.iter().all(|row| row.as_array().is_some_and(|c| c.len() < 40)));
    let Some(rows) = valid else { return json!({ "ok": false, "error": "Dışa aktarılacak satır yok." }) };
    let stamp = chrono::Utc::now().format("%Y-%m-%d");
    let folder = crate::dialog::documents().unwrap_or_else(|| state.storage.root().to_path_buf());
    let default = folder.join(format!("steamedge-inventory-{stamp}.csv"));
    let file = match crate::dialog::save(app, state.t("Envanteri CSV olarak kaydet"), crate::dialog::CSV, default).await {
        Ok(Some(file)) => file,
        Ok(None) => return json!({ "ok": false, "canceled": true }),
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    // the BOM makes Excel read the text as UTF-8
    match std::fs::write(&file, format!("\u{feff}{}", to_csv(rows))) {
        Ok(()) => {
            state.log.write(Level::Info, &format!("inventory exported: {} rows", rows.len()));
            json!({ "ok": true, "file": file.to_string_lossy(), "count": rows.len() - 1 })
        }
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

pub async fn answer(app: &AppHandle, channel: &str, arg: &Value) -> Option<Value> {
    let state = app.state::<App>();
    Some(match channel {
        "engine:inventory" => inventory(app, arg).await,
        "engine:inventorySources" => inventory_sources(app).await,
        "engine:unpackBooster" => unpack_booster(app, arg).await,
        "inventory:exportCsv" => export_csv(app, arg).await,
        "engine:pricesFor" => prices_for(app, arg),
        "engine:historyFor" => history_for(app, arg),
        "engine:historyCancel" => {
            with(|m| {
                if m.running {
                    m.cancel = true;
                }
                m.queue.clear();
            });
            state.log.write(Level::Info, "market fetch cancelled");
            Value::Null
        }
        "engine:priceHistory" => {
            let Some(engine) = active_engine(app) else { return Some(json!({ "ok": false, "error": NOT_CONNECTED })) };
            // the queue is waiting out Steam's limit: no new request now
            if now_ms() < with(|m| m.blocked_until) {
                return Some(json!({ "ok": true, "history": { "rateLimited": true } }));
            }
            let h = arg.as_str().unwrap_or_default();
            let read = match engine.web().await {
                Ok(web) => gate(app, 0, m::price_history(&web, h, now_ms() as i64)).await,
                Err(e) => Err(Problem::Request(e)),
            };
            match read {
                Ok(history) => json!({ "ok": true, "history": history }),
                Err(Problem::Refused(f)) if f.rate_limited => json!({ "ok": true, "history": { "rateLimited": true } }),
                Err(p) => json!({ "ok": false, "error": problem_text(&state, &p) }),
            }
        }
        "engine:itemOrders" => {
            let Some(engine) = active_engine(app) else { return Some(json!({ "ok": false, "error": NOT_CONNECTED })) };
            if now_ms() < with(|m| m.blocked_until) {
                return Some(json!({ "ok": true, "orders": { "rateLimited": true, "error": state.t(LIMIT_TEXT) } }));
            }
            let h = arg.as_str().unwrap_or_default();
            let read = match engine.web().await {
                Ok(web) => gate(app, 0, m::item_orders(&web, engine.currency(), h)).await,
                Err(e) => Err(Problem::Request(e)),
            };
            match read {
                Ok(orders) => json!({ "ok": true, "orders": orders }),
                Err(Problem::Refused(f)) => {
                    let mut orders = json!({ "error": fail_text(&state, &f) });
                    if f.rate_limited {
                        orders["rateLimited"] = true.into();
                    }
                    json!({ "ok": true, "orders": orders })
                }
                Err(p) => json!({ "ok": false, "error": problem_text(&state, &p) }),
            }
        }
        "engine:sellItem" => sell(app, arg).await,
        "engine:saleFee" => sale_fee(app, arg).await,
        "market:myListings" => {
            let Some(engine) = active_engine(app) else { return Some(json!({ "ok": false, "error": NOT_CONNECTED })) };
            let read = match engine.web().await {
                Ok(web) => gate(app, 0, m::my_listings(&web)).await,
                Err(e) => Err(e),
            };
            match read {
                Ok(data) => json!({ "ok": true, "data": data }),
                Err(e) => json!({ "ok": false, "error": state.explain(&e) }),
            }
        }
        "market:removeListing" => {
            // { listingId, steamID }: the account the listings were read from; a bare id means the account on screen
            let (listing, owner) = if arg.is_object() { (named(&arg["listingId"]), named(&arg["steamID"])) } else { (named(arg), None) };
            let Some(engine) = engine_for(app, owner) else { return Some(json!({ "ok": false, "error": NOT_CONNECTED })) };
            let listing = listing.unwrap_or_default();
            let done = match engine.web().await {
                Ok(web) => gate(app, 0, m::remove_listing(&web, &listing)).await,
                Err(e) => Err(Problem::Request(e)),
            };
            match done {
                Ok(()) => {
                    state.log.write(Level::Info, &format!("market listing removed: {listing}"));
                    json!({ "ok": true })
                }
                Err(p) => {
                    let limited = matches!(&p, Problem::Refused(f) if f.rate_limited);
                    json!({ "ok": false, "error": problem_text(&state, &p), "rateLimited": limited })
                }
            }
        }
        "settings:clearPriceCache" => {
            with(|m| {
                for file in [&m.price_file, &m.history_file] {
                    for end in ["json", "json.bak", "json.tmp"] {
                        let _ = std::fs::remove_file(file.with_extension(end));
                    }
                }
                m.prices.clear();
                m.history.clear();
            });
            json!({ "ok": true })
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_like_the_electron_version() {
        let rows = vec![json!(["Name", "Price"]), json!(["=SUM(A1)", 1.5]), json!(["a,b \"c\"", null]), json!(["-5", 3.0])];
        assert_eq!(to_csv(&rows), "Name,Price\r\n'=SUM(A1),1.5\r\n\"a,b \"\"c\"\"\",\r\n'-5,3\r\n");
    }

    #[test]
    fn sale_errors() {
        assert_eq!(sale_error_type("You already have a listing for this item pending confirmation.", Some(200)), "skip");
        assert_eq!(sale_error_type("You have too many listings pending confirmation.", Some(200)), "limit");
        assert_eq!(sale_error_type("", Some(429)), "limit");
        assert_eq!(sale_error_type("Something else", Some(500)), "general");
    }

    #[test]
    fn names_and_flags() {
        let (names, only) = names_of(&json!({ "hashNames": ["a", "", "a", "b"], "cacheOnly": true }));
        assert_eq!((names, only), (vec!["a".to_owned(), "b".to_owned()], true));
        assert!(!names_of(&json!(["a"])).1);
    }
}
