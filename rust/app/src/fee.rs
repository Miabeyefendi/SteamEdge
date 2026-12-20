//! Steam's market fee, worked out by Steam's own script (economy_common.js) as src/services/steamFee.js does it. The script runs in a hidden window of
//! its own: no capability gives it the app's ipc, it keeps no cookies and it cannot go anywhere else. Its answers come back through the window's title,
//! the one thing such a window can still tell.

use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use steam_core::web::Web;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::oneshot;

const LABEL: &str = "fee";
// an empty page of the app (build.rs). Tauri refuses a data: address, and about:blank never says it has loaded
const BLANK: &str = "fee.html";
/// the window closes after a sale session ends
const SHUTDOWN: Duration = Duration::from_secs(5 * 60);
const ANSWER: Duration = Duration::from_secs(25);
/// a title carries an answer in pieces of this many characters
const PIECE: usize = 8000;

static WAITING: Mutex<Option<HashMap<u64, oneshot::Sender<String>>>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);
static LAST_USE: AtomicU64 = AtomicU64::new(0);
// one sale session at a time prepares the window
static PREPARING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn waiting<R>(work: impl FnOnce(&mut HashMap<u64, oneshot::Sender<String>>) -> R) -> R {
    work(WAITING.lock().unwrap().get_or_insert_with(HashMap::new))
}

// "<id>:<text>" from the window
fn heard(title: &str) {
    let Some((id, text)) = title.split_once(':') else { return };
    let Ok(id) = id.parse::<u64>() else { return };
    if let Some(answer) = waiting(|w| w.remove(&id)) {
        let _ = answer.send(text.to_owned());
    }
}

// Runs `code` in the window; it must set document.title to "<ID>:<answer>" with ID in place
async fn ask(app: &AppHandle, code: &str) -> Result<String, String> {
    let win = app.get_webview_window(LABEL).ok_or("Steam ücret işlevi yüklenemedi")?;
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let (tell, hear) = oneshot::channel();
    waiting(|w| w.insert(id, tell));
    if let Err(e) = win.eval(code.replace("<ID>", &id.to_string())) {
        waiting(|w| w.remove(&id));
        return Err(e.to_string());
    }
    let answer = tokio::time::timeout(ANSWER, hear).await;
    waiting(|w| w.remove(&id));
    match answer {
        Ok(Ok(text)) => Ok(text),
        _ => Err("zaman aşımı".into()),
    }
}

// The value of an expression as text, read back piece by piece
async fn value_of(app: &AppHandle, expression: &str) -> Result<String, String> {
    let count = ask(
        app,
        &format!(
            "(function(){{try{{window.__fee=String({expression});}}catch(e){{window.__fee='!'+e;}}\
             document.title='<ID>:'+Math.ceil(window.__fee.length/{PIECE});}})()"
        ),
    )
    .await?;
    let count: usize = count.parse().map_err(|_| "Steam ücret hesabı sonuç vermedi".to_owned())?;
    let mut text = String::new();
    for i in 0..count {
        text.push_str(&ask(app, &format!("document.title='<ID>:'+window.__fee.substr({},{PIECE});", i * PIECE)).await?);
    }
    match text.strip_prefix('!') {
        Some(error) => Err(error.to_owned()),
        None => Ok(text),
    }
}

fn shut_down(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(LABEL) {
        let _ = win.destroy();
    }
}

async fn prepare(app: &AppHandle, web: &Web) -> Result<(), String> {
    let _one = PREPARING.lock().await;
    if app.get_webview_window(LABEL).is_some() {
        return Ok(());
    }
    let script = steam_core::market::fee_script(web).await.map_err(|e| e.to_string())?;
    let (loaded, ready) = oneshot::channel();
    let loaded = Mutex::new(Some(loaded));
    let built = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(BLANK.into()))
        .visible(false)
        .focused(false)
        .skip_taskbar(true)
        .incognito(true)
        .inner_size(100.0, 100.0)
        .on_navigation(|url| url.host_str() == Some("tauri.localhost") && url.path().strip_prefix('/') == Some(BLANK))
        .on_document_title_changed(|_, title| heard(&title))
        .on_page_load(move |_, load| {
            if load.event() == PageLoadEvent::Finished
                && let Some(tell) = loaded.lock().unwrap().take()
            {
                let _ = tell.send(());
            }
        })
        .build();
    if let Err(e) = built {
        return Err(e.to_string());
    }
    if tokio::time::timeout(ANSWER, ready).await.is_err() {
        shut_down(app);
        return Err("zaman aşımı".into());
    }
    // the script runs at the top level, where its functions stay for the sums; the check then names what it left behind
    let ran = app.get_webview_window(LABEL).map(|win| win.eval(script));
    let kind = match ran {
        Some(Ok(())) => value_of(app, "typeof GetItemPriceFromTotal").await,
        _ => Err(String::new()),
    };
    if kind.as_deref() != Ok("function") {
        shut_down(app);
        return Err("Steam ücret işlevi yüklenemedi".into());
    }
    Ok(())
}

// A sale session that ends leaves the window alone for five minutes, then it goes
fn close_later(app: &AppHandle) {
    let used = crate::now_ms();
    LAST_USE.store(used, Ordering::Relaxed);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SHUTDOWN).await;
        if LAST_USE.load(Ordering::Relaxed) == used {
            shut_down(&app);
        }
    });
}

/// wallet: the fee fields of g_rgWalletInfo; totals: what the buyer pays, in cents. For each: the amount to send to Steam (seller) and the price a
/// listing made with it shows on the market (buyer), with Steam's own rounding.
pub async fn compute(app: &AppHandle, web: &Web, wallet: &Value, totals: &[u64]) -> Result<Vec<Value>, String> {
    prepare(app, web).await?;
    close_later(app);
    let code = format!(
        "(function(){{var W={wallet};var L={totals};\
         var pp=parseFloat(W.wallet_publisher_fee_percent_default!=null?W.wallet_publisher_fee_percent_default:0.10);\
         var sp=parseFloat(W.wallet_fee_percent!=null?W.wallet_fee_percent:0.05);\
         return JSON.stringify(L.map(function(t){{var s=GetItemPriceFromTotal(t,W);return {{totalSum:t,seller:s,buyer:GetTotalWithFees(s,pp,sp,W)}};}}));}})()",
        totals = json!(totals),
    );
    let text = value_of(app, &code).await?;
    let list: Vec<Value> = serde_json::from_str(&text).map_err(|_| "Steam ücret hesabı sonuç vermedi".to_owned())?;
    let number = |v: &Value| v.as_f64().filter(|n| n.is_finite()).unwrap_or(0.0);
    Ok(list
        .iter()
        .map(|x| json!({ "totalSum": number(&x["totalSum"]), "seller": number(&x["seller"]), "buyer": number(&x["buyer"]) }))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_reach_who_asked() {
        let (tell, mut hear) = oneshot::channel();
        waiting(|w| w.insert(42, tell));
        heard("0");
        heard("x:1");
        heard("42:a:b");
        assert_eq!(hear.try_recv().as_deref(), Ok("a:b"));
    }
}
