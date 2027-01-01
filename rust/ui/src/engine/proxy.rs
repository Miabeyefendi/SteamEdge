//! The app window's traffic goes through the proxy of the account on screen, as applyActiveProxy of src/backend/accounts.js does: every window of
//! the app talks to a relay on 127.0.0.1 (a window's proxy can only be set when it is made), and the relay changes its way out when another
//! account comes on screen or the account's proxy changes.

use crate::App;
use crate::host::{AppHandle, Manager};
use crate::log::Level;
use std::sync::{Mutex, OnceLock};
use steam_core::network::Relay;

static RELAY: OnceLock<Relay> = OnceLock::new();
static APPLIED: Mutex<Option<String>> = Mutex::new(None);

/// Starts the relay before the first window; `None` when no port could be had (the windows then go out as the system says).
pub fn start(state: &App) -> Option<u16> {
    if let Some(relay) = RELAY.get() {
        return Some(relay.port());
    }
    let (relay, listener) = match Relay::bind() {
        Ok(bound) => bound,
        Err(e) => {
            state.log.write(Level::Warn, &format!("could not start the window proxy: {e}"));
            return None;
        }
    };
    let port = relay.port();
    let relay = RELAY.get_or_init(|| relay);
    crate::host::async_runtime::spawn(relay.run(listener));
    Some(port)
}

/// The port the windows use, once the relay runs.
pub fn port() -> Option<u16> {
    RELAY.get().map(Relay::port)
}

/// The account on screen or its proxy changed.
pub fn route(app: &AppHandle) {
    let Some(relay) = RELAY.get() else { return };
    let state = app.state::<App>();
    let active = state.active();
    let address = if active.is_empty() { String::new() } else { state.data_text(&active, "proxyUrl").trim().to_owned() };
    let mut applied = APPLIED.lock().unwrap();
    if applied.as_deref() == Some(address.as_str()) {
        return;
    }
    match relay.route(&address) {
        Ok(()) if address.is_empty() => state.log.write(Level::Info, "app window traffic is direct"),
        Ok(()) => state.log.write(Level::Info, "app window traffic goes through the proxy of the account on screen"),
        // an address that cannot be used: nothing goes out directly in its place
        Err(e) => {
            let _ = relay.route("http://127.0.0.1:9");
            state.log.write(Level::Warn, &format!("could not set the window proxy: {}", state.explain(&e)));
        }
    }
    *applied = Some(address);
}
