//! The sign-in page. Every box on it is a slot with a sign-in of its own.

use crate::accounts::{self, Account};
use crate::host::async_runtime::{JoinHandle, spawn};
use crate::host::{AppHandle, Manager};
use crate::{App, emit, now_ms};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use steam_core::auth::{Auth, Confirm, Progress, SignIn};
use steam_core::network::Network;

/// The slot of the small window in which one saved account signs in again.
pub const AGAIN: &str = "relogin";

type Waiting = Arc<Mutex<Option<SignIn>>>;

#[derive(Default)]
pub struct Login {
    slots: Mutex<HashMap<String, (JoinHandle<()>, Waiting)>>,
    /// "Add account": the account on screen stays the one that is open
    pub adding: AtomicBool,
    /// The account that signs in again: no other one is taken in its place
    pub expected: Mutex<String>,
}

enum Start {
    Qr,
    Password(String, String),
}

impl Login {
    pub fn clear(&self) {
        self.slots.lock().unwrap().drain().for_each(|(_, (task, _))| task.abort());
        self.adding.store(false, Ordering::Relaxed);
    }

    pub fn stop(&self, slot: &str) {
        if let Some((task, _)) = self.slots.lock().unwrap().remove(slot) {
            task.abort();
        }
    }
}

// An account that signs in again goes through its own proxy, as its connection does
fn auth(app: &AppHandle, slot: &str) -> steam_core::Result<Auth> {
    let state = app.state::<App>();
    let mut proxy = String::new();
    if slot == AGAIN {
        let id = state.login.expected.lock().unwrap().clone();
        proxy = state.data_text(&id, "proxyUrl");
    }
    if proxy.is_empty() {
        proxy = state.settings.lock().unwrap().text("loginProxyUrl").to_owned();
    }
    let device = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "SteamEdge".into());
    Ok(Auth::new(Network::new(&proxy)?.http().clone(), device))
}

pub fn handle(app: &AppHandle, action: &str, data: &Value) {
    // the page counts its boxes: 0, 1, 2
    let slot = match &data["slotId"] {
        Value::String(s) => s.clone(),
        Value::Null => "0".into(),
        other => other.to_string(),
    };
    let text = |key: &str| data[key].as_str().unwrap_or_default().to_owned();
    match action {
        "startQR" => start(app, slot, Start::Qr),
        "startCredentials" => start(app, slot, Start::Password(text("accountName"), text("password"))),
        "submitGuard" => submit(app, slot, text("code")),
        _ => app.state::<App>().login.stop(&slot),
    }
}

fn start(app: &AppHandle, slot: String, how: Start) {
    let state = app.state::<App>();
    state.login.stop(&slot);
    let waiting = Waiting::default();
    let task = spawn(run(app.clone(), slot.clone(), how, Arc::clone(&waiting)));
    state.login.slots.lock().unwrap().insert(slot, (task, waiting));
}

fn submit(app: &AppHandle, slot: String, code: String) {
    let sign_in = app.state::<App>().login.slots.lock().unwrap().get(&slot).and_then(|(_, w)| w.lock().unwrap().clone());
    let Some(sign_in) = sign_in else { return };
    let app = app.clone();
    spawn(async move {
        let sent = async { auth(&app, &slot)?.submit_code(&sign_in, &code).await };
        if let Err(e) = sent.await {
            let refused = app.state::<App>().t("Kod reddedildi:");
            send(&app, &slot, "error", json!({ "message": format!("{refused} {e}") }));
        }
    });
}

fn send(app: &AppHandle, slot: &str, event: &str, mut data: Value) {
    data["slotId"] = slot.into();
    emit(app, &format!("auth:{event}"), data);
}

fn status(app: &AppHandle, slot: &str, text: &str) {
    send(app, slot, "status", json!({ "message": app.state::<App>().t(text) }));
}

fn show_qr(app: &AppHandle, slot: &str, url: &str) {
    if let Some(image) = qr_image(url) {
        send(app, slot, "qr", json!({ "image": image }));
    }
}

fn qr_image(url: &str) -> Option<String> {
    let svg = qrcode::QrCode::new(url).ok()?.render::<qrcode::render::svg::Color>().min_dimensions(220, 220).build();
    Some(format!("data:image/svg+xml;base64,{}", BASE64_STANDARD.encode(svg)))
}

async fn run(app: AppHandle, slot: String, how: Start, waiting: Waiting) {
    if let Err(e) = sign_in(&app, &slot, how, &waiting).await {
        let message = match e {
            steam_core::Error::SignInTimeout => app.state::<App>().t("Oturum zaman aşımına uğradı, tekrar dene."),
            other => app.state::<App>().explain(&other),
        };
        send(&app, &slot, "error", json!({ "message": message }));
    }
}

async fn sign_in(app: &AppHandle, slot: &str, how: Start, waiting: &Waiting) -> steam_core::Result<()> {
    let auth = auth(app, slot)?;
    let started = match how {
        Start::Qr => auth.start_qr().await?,
        Start::Password(name, password) => auth.start_password(&name, &password).await?,
    };
    *waiting.lock().unwrap() = Some(started.clone());
    match (&started.qr, started.confirm) {
        (Some(url), _) => show_qr(app, slot, url),
        (None, Confirm::AppCode | Confirm::MailCode) => {
            send(app, slot, "guard", json!({ "needCode": true, "email": started.confirm == Confirm::MailCode }));
        }
        (None, Confirm::Phone) => status(app, slot, "Steam mobil uygulamasından girişi onayla..."),
        (None, Confirm::Nothing) => {}
    }
    let done = auth
        .wait(&started, |p| match p {
            Progress::Qr(url) => show_qr(app, slot, &url),
            Progress::Scanned => status(app, slot, "QR tarandı - telefonda onay bekleniyor..."),
        })
        .await?;

    let state = app.state::<App>();
    let steam_id = done.steam_id.to_string();
    if slot == AGAIN && *state.login.expected.lock().unwrap() != steam_id {
        let message = state.t("Bu giriş başka bir hesaba ait. Yeniden giriş isteyen hesapla giriş yap.");
        send(app, slot, "error", json!({ "message": message, "wrongAccount": true }));
        return Ok(());
    }
    let account = Account {
        account_name: done.account_name,
        steam_id: steam_id.clone(),
        refresh_token: done.refresh_token,
        added_at: Some(now_ms()),
        needs_login: false,
    };
    let seal = state.settings.lock().unwrap().on("protectTokens");
    let activate = slot == "0" && !state.login.adding.load(Ordering::Relaxed);
    let shown = json!({ "accountName": account.account_name, "steamID": account.steam_id, "hasCookies": false });
    match accounts::add(&state.storage, account, activate, seal) {
        Ok(()) => {
            send(app, slot, "authenticated", shown);
            if slot == AGAIN {
                let app = app.clone();
                // not part of this sign-in: closing its window ends that
                spawn(async move {
                    tokio::join!(crate::window::close_relogin_soon(&app), crate::session::signed_in_again(&app, &steam_id));
                });
            }
        }
        Err(e) => send(app, slot, "error", json!({ "message": e.to_string() })),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_qr_code_is_an_image() {
        assert!(super::qr_image("https://s.team/q/1/2").unwrap().starts_with("data:image/svg+xml;base64,"));
    }
}
