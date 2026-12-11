//! The Community Market and the inventories as the account sees them: prices, sale history, the order book, listing and taking back, the items of an
//! inventory and the games it has items in. The rules are those of the Electron version's src/core/engine/market.js, steamEngine.js and inventorySources.js.

use crate::web::{Patience, Web};
use crate::{Error, Result};
use reqwest::StatusCode;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::Duration;

const COMMUNITY: &str = "https://steamcommunity.com";
/// The Steam community inventory: cards, backgrounds, emoticons, gems
pub const COMMUNITY_APP: u32 = 753;
pub const COMMUNITY_CONTEXT: &str = "6";
/// count=5000 gives HTTP 400 on some accounts; 2000 is the known working cap
const INVENTORY_PAGE: u32 = 2000;
const INVENTORY_MAX_PAGES: usize = 25;
const INVENTORY_PAGE_GAP: Duration = Duration::from_millis(1500);
pub const INVENTORY_UNREADABLE: &str = "Envanter okunamadı.";
pub const WALLET_UNREADABLE: &str = "Steam cüzdan bilgisi okunamadı";

/// Why a market request gave nothing, in the words of the Electron version; the app translates `text` and puts `fill` in place of '#'.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fail {
    pub text: &'static str,
    pub fill: Option<String>,
    /// added after the translated text
    pub after: Option<String>,
    /// Steam's own words, shown instead of `text` when they can be read
    pub raw: Option<String>,
    pub http: Option<u16>,
    pub rate_limited: bool,
}

impl Fail {
    fn said(text: &'static str) -> Fail {
        Fail { text, ..Fail::default() }
    }

    fn limit() -> Fail {
        Fail { text: "Steam istek sınırı aşıldı (429)", rate_limited: true, http: Some(429), ..Fail::default() }
    }

    fn http(status: StatusCode, text: &'static str) -> Fail {
        Fail { text, fill: Some(status.as_u16().to_string()), http: Some(status.as_u16()), ..Fail::default() }
    }
}

/// A transport error or a refusal the page reads.
#[derive(Debug)]
pub enum Problem {
    Request(Error),
    Refused(Fail),
}

impl From<Error> for Problem {
    fn from(e: Error) -> Self {
        Problem::Request(e)
    }
}

// ---- market keys ----
// The community items keep their plain market_hash_name ("440-Card Name", it carries the game); every other game's items get the game in front
// ("730|AK-47 | Redline (Field-Tested)"). One string is what the caches, the queue and the page pass around.

pub fn market_key(app_id: u32, hash_name: &str) -> String {
    if app_id == COMMUNITY_APP || app_id == 0 { hash_name.to_owned() } else { format!("{app_id}|{hash_name}") }
}

/// Which game's market a key belongs to, and the name Steam knows the item by.
pub fn split_market_key(key: &str) -> (u32, String) {
    if let Some((app, name)) = key.split_once('|')
        && (1..=10).contains(&app.len())
        && app.bytes().all(|b| b.is_ascii_digit())
        && !name.is_empty()
        && let Ok(app) = app.parse()
    {
        return (app, name.to_owned());
    }
    (COMMUNITY_APP, key.to_owned())
}

/// What a page asks for: a plain number and a context of at most four digits; these end up in an address. `None` means the community inventory.
pub fn valid_source(app_id: &Value, context: &Value) -> Option<(u32, String)> {
    let app = app_id.as_f64().or_else(|| app_id.as_str()?.trim().parse().ok())?;
    let context = match context {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    let ok = app.fract() == 0.0 && (1.0..=2_147_483_647.0).contains(&app);
    (ok && (1..=4).contains(&context.len()) && context.bytes().all(|b| b.is_ascii_digit())).then_some((app as u32, context))
}

// ---- money ----

/// Steam's price texts as numbers: "$1,084.65", "1.084,65 TL", "1 084,65 pуб.", "¥1,084". The last separator with one or two digits after it is the
/// decimal one, every other separator is a thousands one.
pub fn parse_money(text: &str) -> Option<f64> {
    let kept: String = text.chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',').collect();
    let t = kept.trim_end_matches(['.', ',']);
    if t.is_empty() {
        return None;
    }
    let dec = t.rfind(['.', ',']);
    let tail = dec.map(|d| t.len() - d - 1);
    let (int_part, frac_part) = match (dec, tail) {
        (Some(d), Some(1 | 2)) => (&t[..d], &t[d + 1..]),
        _ => (t, ""),
    };
    let int_part: String = int_part.chars().filter(char::is_ascii_digit).collect();
    if int_part.is_empty() && frac_part.is_empty() {
        return None;
    }
    let whole = if int_part.is_empty() { "0".to_owned() } else { int_part };
    let joined = if frac_part.is_empty() { whole } else { format!("{whole}.{frac_part}") };
    joined.parse().ok()
}

/// Steam's number of a currency, from its three letters.
pub fn currency_number(code: &str) -> Option<i32> {
    (1..=47).find(|n| crate::web::currency_name(*n) == Some(code))
}

/// The symbol a market page writes its amounts with; a currency not listed has none.
pub fn symbol(code: &str) -> Option<&'static str> {
    Some(match code {
        "USD" => "$",
        "EUR" => "€",
        "GBP" => "£",
        "TRY" => "₺",
        "RUB" => "₽",
        "BRL" => "R$",
        "JPY" | "CNY" => "¥",
        "CAD" => "CA$",
        "AUD" => "A$",
        "INR" => "₹",
        "UAH" => "₴",
        "PLN" => "zł",
        "KZT" => "₸",
        "ARS" => "AR$",
        "MXN" => "MX$",
        _ => return None,
    })
}

/// Steam's text of an error, unless it comes in a script the page cannot show (Cyrillic, CJK...): then `None` and the caller says it in its own words.
pub fn steam_message(text: &str) -> Option<String> {
    let m = text.trim();
    let readable = |c: char| matches!(c, '\u{20}'..='\u{7E}' | '\u{A0}'..='\u{24F}') || c.is_whitespace();
    (!m.is_empty() && m.chars().all(readable)).then(|| m.to_owned())
}

fn query(text: &str) -> String {
    percent_encoding::utf8_percent_encode(text, percent_encoding::NON_ALPHANUMERIC).to_string()
}

// ---- prices ----

/// The lowest and the median price of an item, in the account's currency. `Ok(None)`: Steam has no price for it.
pub async fn price(web: &Web, currency: Option<&str>, key: &str) -> std::result::Result<Option<Value>, Problem> {
    // Prices are only ever asked in the account's own currency: one in the wrong currency under the right symbol once inflated them 40 times
    let Some(number) = currency.and_then(currency_number) else { return Err(Problem::Refused(Fail::said("no currency"))) };
    let (app, name) = split_market_key(key);
    let url = format!("{COMMUNITY}/market/priceoverview/?appid={app}&currency={number}&l=english&market_hash_name={}", query(&name));
    let answer = web.once(web.get(&url), false, "Fiyat").await?;
    if answer.status() == StatusCode::TOO_MANY_REQUESTS {
        return Err(Problem::Refused(Fail::limit()));
    }
    if !answer.status().is_success() {
        return Ok(None);
    }
    let j: Value = answer.json().await.unwrap_or_default();
    if j["success"] != true && j["success"] != 1 {
        return Ok(None);
    }
    let text = |k: &str| j[k].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
    Ok(Some(json!({
        "lowest": text("lowest_price"),
        "median": text("median_price"),
        "lowestValue": text("lowest_price").and_then(|s| parse_money(&s)),
        "medianValue": text("median_price").and_then(|s| parse_money(&s)),
        "volume": text("volume"),
    })))
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Steam writes a sale's moment as "Jul 30 2026 01: +0": ms in UTC.
pub fn history_time(text: &str) -> Option<i64> {
    let mut parts = text.split_whitespace();
    let name = parts.next()?;
    let month =
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"].iter().position(|m| *m == name)? as i64 + 1;
    let day: i64 = parts.next()?.parse().ok()?;
    let year: i64 = parts.next()?.parse().ok()?;
    let hour: i64 = parts.next()?.trim_end_matches(':').parse().ok()?;
    if !(1..=31).contains(&day) || hour > 23 {
        return None;
    }
    Some((days_from_civil(year, month, day) * 24 + hour) * 3_600_000)
}

#[derive(Clone, Copy)]
struct Point {
    ts: Option<i64>,
    price: f64,
    qty: u64,
}

// weighted by quantity: 100 sold at 0.30 and one at 50 is a market at 0.30
fn weighted_median(list: &[Point]) -> Option<f64> {
    let mut sold: Vec<&Point> = list.iter().filter(|p| p.qty > 0).collect();
    sold.sort_by(|a, b| a.price.total_cmp(&b.price));
    let total: u64 = sold.iter().map(|p| p.qty).sum();
    let mut acc = 0;
    for p in &sold {
        acc += p.qty;
        if acc as f64 >= total as f64 / 2.0 {
            return Some(p.price);
        }
    }
    sold.last().map(|p| p.price)
}

fn window_stats(points: &[Point], days: u32) -> Value {
    let volume: u64 = points.iter().map(|p| p.qty).sum();
    let sum: f64 = points.iter().map(|p| p.price * p.qty as f64).sum();
    json!({
        "days": days, "volume": volume, "median": weighted_median(points),
        "avg": if volume > 0 { Some(sum / volume as f64) } else { None },
        "min": points.iter().map(|p| p.price).fold(f64::INFINITY, f64::min),
        "max": points.iter().map(|p| p.price).fold(f64::NEG_INFINITY, f64::max),
        "samples": points.len(),
    })
}

/// What the sale history says: the value of an item comes from real sales, not from listings anybody can price at anything.
pub fn read_history(j: &Value, now: i64) -> Option<Value> {
    if j["success"] != true && j["success"] != 1 {
        return None;
    }
    let points: Vec<Point> = j["prices"]
        .as_array()?
        .iter()
        .filter_map(|p| {
            let price = p[1].as_f64().or_else(|| p[1].as_str()?.trim().parse().ok())?;
            let qty = p[2]
                .as_str()
                .and_then(|q| q.trim().split(|c: char| !c.is_ascii_digit()).next()?.parse().ok())
                .or_else(|| p[2].as_u64())
                .unwrap_or(0);
            (price.is_finite() && price > 0.0).then(|| Point { ts: p[0].as_str().and_then(history_time), price, qty })
        })
        .collect();
    let last = *points.last()?;
    let in_days = |days: u32| -> Option<Value> {
        let cut = now - i64::from(days) * 86_400_000;
        let w: Vec<Point> = points.iter().copied().filter(|p| p.ts.is_some_and(|t| t >= cut)).collect();
        (!w.is_empty()).then(|| window_stats(&w, days))
    };
    // a rarely traded item still gets a value: 30 days, else 90, else all time
    let stats = in_days(30).or_else(|| in_days(90)).unwrap_or_else(|| window_stats(&points, 0));
    let total: u64 = points.iter().map(|p| p.qty).sum();
    let tail = |n: usize| &points[points.len().saturating_sub(n)..];
    Some(json!({
        "last": last.price, "lastDate": last.ts, "lastQty": last.qty,
        "totalVolume": total,
        "stats": stats,
        "recent": tail(12).iter().map(|p| json!({ "price": p.price, "qty": p.qty, "ts": p.ts })).collect::<Vec<_>>(),
        "series": tail(180).iter().map(|p| json!([p.ts, p.price, p.qty])).collect::<Vec<_>>(),
    }))
}

/// The real sales of an item, in the currency of the session. `Ok(None)`: none.
pub async fn price_history(web: &Web, key: &str, now: i64) -> std::result::Result<Option<Value>, Problem> {
    let (app, name) = split_market_key(key);
    let url = format!("{COMMUNITY}/market/pricehistory/?appid={app}&l=english&market_hash_name={}", query(&name));
    let answer = web.once(web.get(&url), true, "Satış geçmişi").await?;
    if answer.status() == StatusCode::TOO_MANY_REQUESTS {
        return Err(Problem::Refused(Fail::limit()));
    }
    if !answer.status().is_success() {
        return Ok(None);
    }
    let j: Value = answer.json().await.unwrap_or_default();
    Ok(read_history(&j, now))
}

// ---- the order book ----
// Steam's market page prints the order book into its HTML: "4 for sale starting at $22.57" and a table of prices and quantities, "6 requests to buy at $0.04
// or lower" and another. The class names change with every deploy, so the tables are read by structure and told apart by the sentence before them.

fn strip(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

// <span ...>text</span> from `at`: the first one with text and its closing tag, like a lazy regex would find it
fn span_text(s: &str, mut at: usize) -> Option<(String, usize)> {
    loop {
        let open = at + s[at..].find("<span")?;
        let close = open + s[open..].find('>')?;
        let text_end = close + 1 + s[close + 1..].find('<').unwrap_or(s.len() - close - 1);
        if text_end > close + 1 && s[text_end..].starts_with("</span>") {
            return Some((s[close + 1..text_end].to_owned(), text_end + 7));
        }
        at = close + 1;
    }
}

fn after_td(s: &str, at: usize) -> Option<usize> {
    let open = at + s[at..].find("<td")?;
    Some(open + s[open..].find('>')? + 1)
}

struct Row {
    raw: String,
    price: f64,
    qty: u64,
}

fn rows_of(body: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut from = 0;
    while let Some(found) = body[from..].find("<tr>") {
        let start = from + found;
        from = start + 4;
        let rest = body[from..].trim_start();
        if !rest.starts_with("<td") {
            continue;
        }
        let td = body.len() - rest.len();
        let Some(first) = after_td(body, td) else { continue };
        let Some((price_text, after)) = span_text(body, first) else { continue };
        let Some(second) = after_td(body, after) else { continue };
        let Some((qty_text, end)) = span_text(body, second) else { continue };
        from = end;
        let qty = qty_text.chars().filter(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0);
        if let Some(price) = parse_money(&price_text).filter(|p| *p > 0.0) {
            rows.push(Row { raw: price_text.trim().to_owned(), price, qty });
        }
    }
    rows
}

// "4 for sale": the number before the leftmost of the phrases, at least one space between
fn count_before(text: &str, phrases: &[&str]) -> Option<u64> {
    let lower = text.to_ascii_lowercase();
    let mut best: Option<(usize, u64)> = None;
    for phrase in phrases {
        let mut from = 0;
        while let Some(found) = lower[from..].find(phrase) {
            let p = from + found;
            from = p + 1;
            let before = &lower[..p];
            let trimmed = before.trim_end_matches(|c: char| c.is_whitespace());
            if trimmed.len() == before.len() {
                continue;
            }
            let number = trimmed.trim_end_matches(|c: char| c.is_ascii_digit() || c == ',' || c == '.');
            let token = &trimmed[number.len()..];
            if token.is_empty() {
                continue;
            }
            let count = token.chars().filter(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0);
            let start = number.len();
            if best.is_none_or(|(at, _)| start < at) {
                best = Some((start, count));
            }
            break;
        }
    }
    best.map(|(_, c)| c)
}

/// The order book of a market page in the account's currency `code`.
pub fn read_orders(html: &str, code: &str) -> std::result::Result<Value, Fail> {
    let mut tables = Vec::new();
    let mut from = 0;
    while let Some(found) = html[from..].find("<table") {
        let start = from + found;
        let Some(open_end) = html[start..].find('>').map(|e| start + e + 1) else { break };
        let Some(close) = html[open_end..].find("</table>").map(|e| open_end + e) else { break };
        tables.push((start, &html[open_end..close]));
        from = close + 8;
    }
    if tables.is_empty() {
        // no such item (a generic title), nothing on sale, or a page Steam has changed
        let title = html.find("<title>").and_then(|t| html[t + 7..].find("</title>").map(|e| &html[t + 7..t + 7 + e])).unwrap_or("");
        if title.trim_start().to_ascii_lowercase().starts_with("market item") {
            return Err(Fail::said("bu öğe Steam pazarında bulunamadı (pazar adı değişmiş olabilir)"));
        }
        let flat = strip(html).to_ascii_lowercase();
        if flat.contains("no listings") {
            return Err(Fail::said("bu öğe şu an satışta değil (hiç ilan yok)"));
        }
        return Err(Fail::said("pazar sayfası beklenen biçimde değil (Steam sayfayı değiştirmiş olabilir)"));
    }
    let (mut sell, mut buy) = (Vec::new(), Vec::new());
    let (mut sell_count, mut buy_count) = (0u64, 0u64);
    let mut sample: Option<String> = None;
    for (at, body) in tables {
        let mut start = at.saturating_sub(600);
        while !html.is_char_boundary(start) {
            start -= 1;
        }
        let earlier = strip(&html[start..at]);
        let rows = rows_of(body);
        if rows.is_empty() {
            continue;
        }
        if sample.is_none() {
            sample = Some(rows[0].raw.clone());
        }
        let sum: u64 = rows.iter().map(|r| r.qty).sum();
        let pick = |c: Option<u64>| c.filter(|n| *n > 0).unwrap_or(sum);
        if let Some(c) = count_before(&earlier, &["for sale"]) {
            sell_count = pick(Some(c));
            sell = rows;
        } else if let Some(c) = count_before(&earlier, &["requests to buy", "request to buy", "buy orders", "buy order"]) {
            buy_count = pick(Some(c));
            buy = rows;
        } else if sell.is_empty() {
            sell_count = sum;
            sell = rows;
        } else if buy.is_empty() {
            buy_count = sum;
            buy = rows;
        }
    }
    if sell.is_empty() && buy.is_empty() {
        return Err(Fail::said("sipariş defteri satırları okunamadı"));
    }
    // the page picks its currency from the session; one that came in another currency is said, never shown under the wrong symbol
    if let (Some(raw), Some(expected)) = (&sample, symbol(code))
        && !raw.contains(expected)
    {
        return Err(Fail {
            text: "pazar sayfası # dışında bir para biriminde geldi",
            fill: Some(code.to_owned()),
            after: Some(format!(" ({raw})")),
            ..Fail::default()
        });
    }
    let list = |rows: &[Row]| rows.iter().map(|r| json!({ "raw": r.raw, "price": r.price, "qty": r.qty })).collect::<Vec<_>>();
    Ok(json!({
        "sell": list(&sell), "buy": list(&buy), "sellCount": sell_count, "buyCount": buy_count,
        "lowestSell": sell.iter().map(|r| r.price).reduce(f64::min),
        "highestBuy": buy.iter().map(|r| r.price).reduce(f64::max),
        "currency": code,
    }))
}

pub async fn item_orders(web: &Web, currency: Option<&str>, key: &str) -> std::result::Result<Value, Problem> {
    let Some(code) = currency else { return Ok(json!({ "noCurrency": true })) };
    let (app, name) = split_market_key(key);
    let url = format!("{COMMUNITY}/market/listings/{app}/{}?l=english", query(&name));
    // the language is pinned so the sentences can be read in English
    let answer = web.once(web.get(&url).header("Accept-Language", "en-US,en;q=0.9"), true, "Pazar").await?;
    if answer.status() == StatusCode::TOO_MANY_REQUESTS {
        return Err(Problem::Refused(Fail::limit()));
    }
    if !answer.status().is_success() {
        return Err(Problem::Refused(Fail::http(answer.status(), "pazar sayfası HTTP # döndürdü")));
    }
    let html = answer.text().await.map_err(|e| Error::At("Pazar", Box::new(e.into())))?;
    read_orders(&html, code).map_err(Problem::Refused)
}

// ---- selling ----

/// Lists an item. `price_cents` is what the seller keeps; Steam adds its fee for the buyer. A listing that needs the mobile app is not confirmed here.
pub async fn sell_item(
    web: &Web,
    asset_id: &str,
    price_cents: u64,
    amount: u64,
    app: u32,
    context: &str,
) -> std::result::Result<Value, Problem> {
    let request = web
        .post(format!("{COMMUNITY}/market/sellitem/"))
        .header("Referer", format!("{}/inventory", web.profile()))
        .header("Origin", COMMUNITY)
        .form(&[
            ("sessionid", web.session_id()),
            ("appid", app.to_string()),
            ("contextid", context.to_owned()),
            ("assetid", asset_id.to_owned()),
            ("amount", amount.to_string()),
            ("price", price_cents.to_string()),
        ]);
    let answer = web.once(request, true, "Pazar").await?;
    let status = answer.status();
    let Ok(j) = answer.json::<Value>().await else {
        return Err(Problem::Refused(Fail::http(status, "Pazar yanıtı okunamadı (HTTP #)")));
    };
    if j["success"] != true && j["success"] != 1 {
        let message = j["message"].as_str().unwrap_or_default();
        return Err(Problem::Refused(Fail {
            text: "Listeleme reddedildi",
            raw: steam_message(message),
            http: Some(status.as_u16()),
            fill: Some(message.to_owned()),
            ..Fail::default()
        }));
    }
    Ok(j)
}

fn listing_of(l: &Value, assets: &Value) -> Value {
    let a = &l["asset"];
    let id_text = |v: &Value| v.as_str().map(str::to_owned).or_else(|| v.as_u64().map(|n| n.to_string()));
    let (app, context, asset) = (id_text(&a["appid"]).unwrap_or_default(), id_text(&a["contextid"]).unwrap_or_default(), id_text(&a["id"]));
    let described = &assets[&app][&context][asset.clone().unwrap_or_default()];
    let d = if described.is_object() { described } else { a };
    let number = |v: &Value| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()).unwrap_or(0.0);
    let seller = number(&l["price"]);
    let listing = id_text(&l["listingid"]).unwrap_or_default();
    let text = |k: &str| d[k].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
    json!({
        "listingId": listing,
        "name": text("name").or_else(|| text("market_hash_name")).unwrap_or_else(|| format!("#{}", asset.clone().unwrap_or(listing.clone()))),
        "marketHashName": text("market_hash_name"),
        "iconUrl": text("icon_url").map(|i| format!("https://community.cloudflare.steamstatic.com/economy/image/{i}/96fx96f")),
        "appid": number(&a["appid"]) as u64,
        "assetId": asset,
        "sellerCents": seller,
        "buyerCents": seller + number(&l["fee"]),
        "created": number(&l["time_created"]) * 1000.0,
    })
}

fn as_list(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(a) => a.iter().collect(),
        Value::Object(o) => o.values().collect(),
        _ => Vec::new(),
    }
}

/// The account's own listings: on sale, waiting for a confirmation, on hold, and the number of buy orders.
pub async fn my_listings(web: &Web) -> Result<Value> {
    const PAGE: u64 = 100;
    let (mut listings, mut to_confirm, mut on_hold, mut buy_orders) = (Vec::new(), Vec::new(), Vec::new(), 0usize);
    let mut seen = std::collections::HashSet::new();
    let mut start = 0;
    for _ in 0..30 {
        let url = format!("{COMMUNITY}/market/mylistings/?norender=1&count={PAGE}&start={start}");
        let j = web.json(&url, Patience::NORMAL, "Pazar ilanları").await?;
        if j["success"] != true && j["success"] != 1 {
            return Err(Error::Said("Pazar yanıtı beklenen biçimde değil"));
        }
        let assets = &j["assets"];
        let page = as_list(&j["listings"]);
        for l in &page {
            let id = l["listingid"].to_string();
            if !l["listingid"].is_null() && seen.insert(id) {
                listings.push(listing_of(l, assets));
            }
        }
        if start == 0 {
            to_confirm.extend(
                as_list(&j["listings_to_confirm"]).into_iter().filter(|l| !l["listingid"].is_null()).map(|l| listing_of(l, assets)),
            );
            on_hold
                .extend(as_list(&j["listings_on_hold"]).into_iter().filter(|l| !l["listingid"].is_null()).map(|l| listing_of(l, assets)));
            buy_orders = as_list(&j["buy_orders"]).len();
        }
        let total = j["total_count"].as_u64().unwrap_or(0);
        if (page.len() as u64) < PAGE || start + PAGE >= total {
            break;
        }
        start += PAGE;
    }
    Ok(json!({ "listings": listings, "toConfirm": to_confirm, "onHold": on_hold, "buyOrders": buy_orders }))
}

/// Takes one of the account's listings off the market; the item goes back to the inventory.
pub async fn remove_listing(web: &Web, listing_id: &str) -> std::result::Result<(), Problem> {
    if listing_id.is_empty() || !listing_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Problem::Refused(Fail::said("Geçersiz ilan numarası")));
    }
    let request = web
        .post(format!("{COMMUNITY}/market/removelisting/{listing_id}"))
        .header("Referer", format!("{COMMUNITY}/market/"))
        .header("Origin", COMMUNITY)
        .form(&[("sessionid", web.session_id())]);
    let answer = web.once(request, true, "Pazar").await?;
    if answer.status() == StatusCode::TOO_MANY_REQUESTS {
        return Err(Problem::Refused(Fail::limit()));
    }
    if !answer.status().is_success() {
        return Err(Problem::Refused(Fail::http(answer.status(), "Pazar yanıtı okunamadı (HTTP #)")));
    }
    Ok(())
}

// ---- the fee fields ----

/// The fee fields of `g_rgWalletInfo` on a market or inventory page; the balance is never kept.
pub fn read_wallet(html: &str) -> Option<serde_json::Map<String, Value>> {
    let at = html.find("g_rgWalletInfo")?;
    let rest = html[at + "g_rgWalletInfo".len()..].trim_start().strip_prefix('=')?.trim_start();
    if !rest.starts_with('{') {
        return None;
    }
    let raw = &rest[..rest.find("};")? + 1];
    let all: serde_json::Map<String, Value> = serde_json::from_str(raw).ok()?;
    const FIELDS: [&str; 8] = [
        "wallet_currency",
        "wallet_fee",
        "wallet_fee_minimum",
        "wallet_fee_percent",
        "wallet_publisher_fee_percent_default",
        "wallet_fee_base",
        "wallet_market_minimum",
        "wallet_currency_increment",
    ];
    let kept: serde_json::Map<String, Value> =
        FIELDS.iter().filter_map(|k| Some((k.to_string(), all.get(*k).filter(|v| !v.is_null())?.clone()))).collect();
    (kept.contains_key("wallet_fee_percent") || kept.contains_key("wallet_publisher_fee_percent_default")).then_some(kept)
}

/// The fee fields: the market page, else the inventory page (the sale window is there).
pub async fn wallet_info(web: &Web, base: &str) -> Result<serde_json::Map<String, Value>> {
    let page = web.text(&format!("{COMMUNITY}/market/?l=english"), Patience::SHORT, "Pazar").await?;
    if let Some(w) = read_wallet(&page) {
        return Ok(w);
    }
    let page = web.text(&format!("{base}/inventory/?l=english"), Patience::SHORT, "Envanter").await?;
    read_wallet(&page).ok_or(Error::Said(WALLET_UNREADABLE))
}

// ---- Steam's own fee script ----

/// economy_common.js: the fee of a listing is worked out by Steam's own functions, never by a formula of ours that goes stale.
pub const FEE_SCRIPT: &str = "https://community.akamai.steamstatic.com/public/javascript/economy_common.js";

/// The fee script, only from Steam's CDN and only when it still has the two functions the sale needs.
pub async fn fee_script(web: &Web) -> Result<String> {
    let host = url::Url::parse(FEE_SCRIPT).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default();
    let allowed = ["akamai", "cloudflare", "fastly"].iter().any(|cdn| host == format!("community.{cdn}.steamstatic.com"));
    if !allowed {
        return Err(Error::Said("izin verilmeyen adres"));
    }
    let answer = web.once(web.get(FEE_SCRIPT), false, "Steam").await?;
    if !answer.status().is_success() {
        return Err(Error::Http(answer.status().as_u16()));
    }
    let text = answer.text().await.map_err(|e| Error::At("Steam", Box::new(e.into())))?;
    if text.len() > 2 * 1024 * 1024 {
        return Err(Error::Said("betik beklenenden büyük"));
    }
    if !has_function(&text, "GetItemPriceFromTotal") || !has_function(&text, "GetTotalWithFees") {
        return Err(Error::Said("Steam ücret betiği beklenen biçimde değil"));
    }
    Ok(text)
}

// "function Name(" with any spaces between, like /function\s+Name\s*\(/
fn has_function(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].trim_end();
        let spaced = before.len() < at;
        spaced && before.ends_with("function") && text[at + name.len()..].trim_start().starts_with('(')
    })
}

/// The account's own address: a POST to /profiles/<id>/ is redirected for an account with a custom address and loses its cookies.
pub fn profile_base(web: &Web, vanity: Option<&str>) -> String {
    match vanity {
        Some(name) if !name.is_empty() => format!("{COMMUNITY}/id/{}", query(name)),
        _ => web.profile(),
    }
}

// ---- inventories ----

fn item_type(class: Option<&str>, type_text: &str) -> &'static str {
    match class {
        Some("item_class_2") => "card",
        Some("item_class_3") => "background",
        Some("item_class_4") => "emoticon",
        Some("item_class_6") => "coupon",
        Some("item_class_8" | "item_class_13" | "item_class_14" | "item_class_15" | "item_class_17") => "profile",
        _ if type_text.to_ascii_lowercase().contains("booster pack") => "booster",
        _ if type_text.to_ascii_lowercase().ends_with("gem") || type_text.to_ascii_lowercase().ends_with("gems") => "gems",
        _ => "other",
    }
}

fn id_text(v: &Value) -> String {
    v.as_str().map(str::to_owned).or_else(|| v.as_u64().map(|n| n.to_string())).unwrap_or_default()
}

/// The items of one page of an inventory, numbered from `base`.
pub fn read_inventory_page(j: &Value, app: u32, context: &str, app_name: Option<&str>, base: usize) -> Vec<Value> {
    let key = |x: &Value| format!("{}_{}", id_text(&x["classid"]), id_text(&x["instanceid"]));
    let described: HashMap<String, &Value> = j["descriptions"].as_array().into_iter().flatten().map(|d| (key(d), d)).collect();
    let community = app == COMMUNITY_APP;
    let mut items = Vec::new();
    for (index, a) in j["assets"].as_array().into_iter().flatten().enumerate() {
        let Some(d) = described.get(&key(a)) else { continue };
        let tags = d["tags"].as_array().cloned().unwrap_or_default();
        let tag = |category: &str| tags.iter().find(|t| t["category"] == category).cloned();
        let text = |k: &str| d[k].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
        let truthy = |k: &str| d[k] == true || d[k].as_u64().is_some_and(|n| n != 0);
        let amount: u64 = id_text(&a["amount"]).parse().unwrap_or(1);
        let mut item = json!({
            "assetId": id_text(&a["assetid"]),
            "order": base + index,
            "dedupKey": key(a),
            // the economy CDN makes the asked size: 330x192 fits a card and stays sharp
            "iconUrl": text("icon_url").map(|i| format!("https://community.cloudflare.steamstatic.com/economy/image/{i}/330x192")),
            "tradable": truthy("tradable"),
            "marketable": truthy("marketable"),
            "amount": amount,
            "invApp": app,
            "invContext": context,
        });
        let more = if community {
            let class = tag("item_class");
            let game = tag("Game");
            let game_app = id_text(&d["market_fee_app"])
                .parse::<u64>()
                .ok()
                .filter(|n| *n > 0)
                .or_else(|| game.as_ref()?["internal_name"].as_str()?.strip_prefix("app_")?.parse().ok());
            json!({
                "name": d["name"],
                "marketHashName": text("market_hash_name"),
                "type": item_type(class.as_ref().and_then(|c| c["internal_name"].as_str()), d["type"].as_str().unwrap_or_default()),
                "gameName": game.as_ref().map(|g| g["localized_tag_name"].clone()),
                "appid": game_app.unwrap_or(0),
            })
        } else {
            json!({
                "name": text("market_name").or_else(|| text("name")),
                "marketHashName": text("market_hash_name").map(|h| market_key(app, &h)),
                "hashName": text("market_hash_name"),
                "type": "other",
                "typeText": d["type"].as_str().unwrap_or_default(),
                "gameName": app_name.map_or_else(|| format!("App {app}"), str::to_owned),
                "appid": app,
            })
        };
        if let (Some(all), Value::Object(more)) = (item.as_object_mut(), more) {
            all.extend(more);
        }
        items.push(item);
    }
    items
}

/// An inventory, page by page. When a later page is refused the items read so far come back with `incomplete`: a part is better than an error, as long as
/// the page says it is a part.
pub async fn inventory(web: &Web, steam_id: u64, app: u32, context: &str, app_name: Option<&str>) -> Result<(Vec<Value>, bool)> {
    let mut items = Vec::new();
    let mut start: Option<String> = None;
    for page in 0..INVENTORY_MAX_PAGES {
        let mut url = format!("{COMMUNITY}/inventory/{steam_id}/{app}/{context}?l=english&count={INVENTORY_PAGE}");
        if let Some(from) = &start {
            url.push_str(&format!("&start_assetid={}", query(from)));
        }
        let j = match web.json(&url, Patience::NORMAL, "Envanter").await {
            Ok(j) => j,
            Err(e) if page == 0 => return Err(e),
            Err(_) => return Ok((items, true)),
        };
        // an empty inventory can come back as null
        if j.is_null() {
            break;
        }
        if page == 0 && (j["success"] == false || j["success"] == 0) {
            return Err(Error::Said(INVENTORY_UNREADABLE));
        }
        let base = items.len();
        items.extend(read_inventory_page(&j, app, context, app_name, base));
        let more = j["more_items"] == true || j["more_items"].as_u64().is_some_and(|n| n != 0);
        let last = id_text(&j["last_assetid"]);
        if !more || last.is_empty() {
            break;
        }
        start = Some(last);
        tokio::time::sleep(INVENTORY_PAGE_GAP).await;
    }
    Ok((items, false))
}

// the JSON object that starts at `start`: braces inside strings do not count
fn scan_object(text: &str, start: usize) -> Option<&str> {
    let bytes = text.as_bytes();
    let end = text.len().min(start + 2_000_000);
    let (mut depth, mut in_string, mut i) = (0usize, false, start);
    while i < end {
        let c = bytes[i];
        if in_string {
            if c == b'\\' {
                i += 1;
            } else if c == b'"' {
                in_string = false;
            }
        } else if c == b'"' {
            in_string = true;
        } else if c == b'{' {
            depth += 1;
        } else if c == b'}' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return text.get(start..=i);
            }
        }
        i += 1;
    }
    None
}

/// The games with items in the account, from the inventory page's g_rgAppContextData; the community inventory is left out (the page's own default).
/// `None` when the page has no such block.
pub fn parse_app_contexts(html: &str) -> Option<Vec<Value>> {
    let at = html.find("g_rgAppContextData")?;
    let open = at + html[at..].find('{')?;
    if open - at > 40 {
        return None;
    }
    let data: serde_json::Map<String, Value> = serde_json::from_str(scan_object(html, open)?).ok()?;
    let mut out: Vec<Value> = Vec::new();
    for (k, g) in &data {
        let app = g["appid"].as_f64().or_else(|| g["appid"].as_str().and_then(|s| s.parse().ok())).or_else(|| k.parse().ok());
        let Some(app) = app.filter(|a| a.fract() == 0.0 && *a >= 1.0 && *a <= f64::from(u32::MAX)).map(|a| a as u32) else { continue };
        if app == COMMUNITY_APP {
            continue;
        }
        let contexts: Vec<Value> = g["rgContexts"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(cid, c)| {
                let id = if c["id"].is_null() { cid.clone() } else { id_text(&c["id"]) };
                let count = c["asset_count"].as_f64().or_else(|| c["asset_count"].as_str().and_then(|s| s.parse().ok())).unwrap_or(0.0);
                json!({ "id": id, "name": c["name"].as_str().unwrap_or_default(), "assetCount": count })
            })
            .filter(|c| {
                let id = c["id"].as_str().unwrap_or_default();
                (1..=4).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()) && c["assetCount"].as_f64().unwrap_or(0.0) > 0.0
            })
            .collect();
        if contexts.is_empty() {
            continue;
        }
        let total: f64 = contexts.iter().map(|c| c["assetCount"].as_f64().unwrap_or(0.0)).sum();
        let name = g["name"].as_str().filter(|n| !n.is_empty()).map_or_else(|| format!("App {app}"), str::to_owned);
        out.push(json!({ "appid": app, "name": name, "assetCount": total, "contexts": contexts }));
    }
    out.sort_by(|a, b| a["name"].as_str().unwrap_or_default().to_lowercase().cmp(&b["name"].as_str().unwrap_or_default().to_lowercase()));
    Some(out)
}

/// What is offered when the page could not be read: the games most accounts have an inventory in.
pub fn fallback_sources() -> Vec<Value> {
    [(730, "Counter-Strike 2"), (570, "Dota 2"), (440, "Team Fortress 2"), (252_490, "Rust")]
        .iter()
        .map(|(app, name)| json!({ "appid": app, "name": name, "assetCount": null, "contexts": [{ "id": "2", "name": "Backpack", "assetCount": null }] }))
        .collect()
}

/// (found, list): the games with items, or the usual ones when the page had no list.
pub async fn inventory_sources(web: &Web, base: &str) -> Result<(bool, Vec<Value>)> {
    let page = web.text(&format!("{base}/inventory/?l=english"), Patience::SHORT, "Envanter").await?;
    Ok(match parse_app_contexts(&page) {
        Some(list) => (true, list),
        None => (false, fallback_sources()),
    })
}

/// Opens a booster pack; the cards it gave. `base` is the account's own address: a POST to /profiles/<id>/ is redirected for an account with a custom
/// address and loses its cookies.
pub async fn unpack_booster(web: &Web, base: &str, asset_id: &str, app: u32) -> std::result::Result<Vec<Value>, Problem> {
    let request = web
        .post(format!("{base}/ajaxunpackbooster/"))
        .header("Referer", format!("{base}/inventory"))
        .header("Origin", COMMUNITY)
        .form(&[("sessionid", web.session_id()), ("appid", app.to_string()), ("communityitemid", asset_id.to_owned())]);
    let answer = web.once(request, true, "Booster").await?;
    let ok = answer.status().is_success();
    let j: Value = answer.json().await.unwrap_or_default();
    if !ok || (j["success"] != 1 && j["success"] != true) {
        return Err(Problem::Refused(Fail::said("Booster paketi açılamadı")));
    }
    Ok(j["rgItems"]
        .as_array()
        .into_iter()
        .flatten()
        .map(
            |x| json!({ "name": x["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("?"), "foil": x["foil"] == true || x["foil"] == 1 }),
        )
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fee_functions() {
        assert!(has_function("var a;function  GetItemPriceFromTotal (x){}", "GetItemPriceFromTotal"));
        assert!(!has_function("GetItemPriceFromTotal(x)", "GetItemPriceFromTotal"));
        assert!(!has_function("functionGetItemPriceFromTotal(x)", "GetItemPriceFromTotal"));
    }

    #[test]
    fn money_in_every_format() {
        let cases = [
            ("$1,084.65", Some(1084.65)),
            ("1.084,65 TL", Some(1084.65)),
            ("1 084,65 pуб.", Some(1084.65)),
            ("¥1,084", Some(1084.0)),
            ("--", None),
            ("0,03€", Some(0.03)),
        ];
        for (text, want) in cases {
            assert_eq!(parse_money(text), want, "{text}");
        }
    }

    #[test]
    fn keys_and_sources() {
        assert_eq!(market_key(753, "440-Card"), "440-Card");
        assert_eq!(market_key(730, "AK-47 | Redline"), "730|AK-47 | Redline");
        assert_eq!(split_market_key("730|AK-47 | Redline"), (730, "AK-47 | Redline".into()));
        assert_eq!(split_market_key("440-Card"), (753, "440-Card".into()));
        assert_eq!(valid_source(&json!(730), &json!("2")), Some((730, "2".into())));
        assert_eq!(valid_source(&json!("x"), &json!("2")), None);
        assert_eq!(valid_source(&json!(730), &json!("2/../")), None);
        assert_eq!(currency_number("TRY"), Some(17));
        assert_eq!(steam_message(" You have too many listings "), Some("You have too many listings".into()));
        assert_eq!(steam_message("слишком много"), None);
    }

    #[test]
    fn sale_history() {
        let now = history_time("Jul 30 2026 01: +0").unwrap();
        assert_eq!(now, 1_785_373_200_000);
        let j = json!({ "success": true, "prices": [["Jul 01 2026 01: +0", 50.0, "1"], ["Jul 29 2026 01: +0", 0.3, "100"], ["Jul 30 2026 01: +0", 0.31, "4"]] });
        let h = read_history(&j, now).unwrap();
        assert_eq!((h["last"].as_f64(), h["totalVolume"].as_u64(), h["stats"]["days"].as_u64()), (Some(0.31), Some(105), Some(30)));
        assert_eq!(h["stats"]["median"].as_f64(), Some(0.3));
        assert!(read_history(&json!({ "success": true, "prices": [] }), now).is_none());
    }

    #[test]
    fn order_book() {
        let html = &r#"<title>Steam Community Market :: Listings for X</title>
            <div>4 for sale starting at $22.57</div>
            <table class="a"><tr><th>Price</th></tr><tr><td class="x"><span>$22.57</span></td><td><span>1</span></td></tr>
            <tr> <td><span class="y">$23.00</span></td><td><span>3</span></td></tr></table>
            <div>PADDING</div>
            <div>6 requests to buy at $0.04 or lower</div>
            <table><tr><td><span>$0.04</span></td><td><span>6</span></td></tr></table>"#
            .replace("PADDING", &"x".repeat(700));
        let html = html.as_str();
        let o = read_orders(html, "USD").unwrap();
        assert_eq!((o["sellCount"].as_u64(), o["buyCount"].as_u64()), (Some(4), Some(6)));
        assert_eq!((o["lowestSell"].as_f64(), o["highestBuy"].as_f64()), (Some(22.57), Some(0.04)));
        let wrong = read_orders(html, "EUR").unwrap_err();
        assert_eq!((wrong.text, wrong.fill.as_deref()), ("pazar sayfası # dışında bir para biriminde geldi", Some("EUR")));
        assert_eq!(
            read_orders("<title>Market Item</title>", "USD").unwrap_err().text,
            "bu öğe Steam pazarında bulunamadı (pazar adı değişmiş olabilir)"
        );
    }

    #[test]
    fn wallet_and_contexts() {
        let page =
            r#"var g_rgWalletInfo = {"wallet_currency":17,"wallet_balance":"999","wallet_fee_percent":"0.05","wallet_fee_base":"0"};"#;
        let w = read_wallet(page).unwrap();
        assert_eq!((w.len(), w.contains_key("wallet_balance")), (3, false));
        let html = r#"var g_rgAppContextData = {"730":{"appid":730,"name":"Counter-Strike 2","rgContexts":{"2":{"id":"2","name":"Backpack","asset_count":12}}},
            "753":{"appid":753,"name":"Steam","rgContexts":{"6":{"id":"6","name":"Community","asset_count":3}}},
            "440":{"appid":440,"name":"Team \"Fortress\" {2}","rgContexts":{"2":{"id":"2","name":"Backpack","asset_count":0}}}};"#;
        let list = parse_app_contexts(html).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0]["appid"].as_u64(), list[0]["assetCount"].as_f64()), (Some(730), Some(12.0)));
        assert!(parse_app_contexts("nothing").is_none());
    }

    #[test]
    fn inventory_items() {
        let j = json!({
            "assets": [{ "assetid": "11", "classid": "1", "instanceid": "0", "amount": "2" }, { "assetid": "12", "classid": "9", "instanceid": "0" }],
            "descriptions": [{ "classid": "1", "instanceid": "0", "name": "Card", "market_hash_name": "440-Card", "marketable": 1, "tradable": 1,
                "type": "Trading Card", "market_fee_app": "440", "tags": [{ "category": "item_class", "internal_name": "item_class_2" }, { "category": "Game", "internal_name": "app_440", "localized_tag_name": "TF2" }] }]
        });
        let items = read_inventory_page(&j, 753, "6", None, 0);
        assert_eq!(items.len(), 1);
        assert_eq!(
            (items[0]["type"].as_str(), items[0]["appid"].as_u64(), items[0]["amount"].as_u64()),
            (Some("card"), Some(440), Some(2))
        );
        let game = read_inventory_page(&j, 730, "2", Some("CS2"), 5);
        assert_eq!(
            (game[0]["marketHashName"].as_str(), game[0]["order"].as_u64(), game[0]["gameName"].as_str()),
            (Some("730|440-Card"), Some(5), Some("CS2"))
        );
    }
}
