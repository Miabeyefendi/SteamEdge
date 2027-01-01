//! What the engine asks of the windows. The request goes to the shell as an event.

use serde_json::{Value, json};

use crate::{AppHandle, emit};

pub const START_HIDDEN: &str = "--start-in-tray";

fn screen(app: &AppHandle, name: &str, detail: Value) {
    emit(app, "ui:screen", json!({ "name": name, "detail": detail }));
}

pub fn open_panel(app: &AppHandle) {
    screen(app, "panel", Value::Null);
}

pub fn open_login(app: &AppHandle) {
    screen(app, "login", Value::Null);
}

pub fn open_add_account(app: &AppHandle) {
    screen(app, "addAccount", Value::Null);
}

pub fn open_relogin(app: &AppHandle, id: &str, name: &str) -> Value {
    screen(app, "relogin", json!({ "id": id, "name": name }));
    json!({ "ok": true })
}

pub fn close_relogin(app: &AppHandle) {
    screen(app, "closeRelogin", Value::Null);
}

pub async fn close_relogin_soon(app: &AppHandle) {
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    close_relogin(app);
}

/// The window draws from its first frame; nothing has to load.
pub fn page_loaded() -> bool {
    true
}

pub fn show(app: &AppHandle) {
    screen(app, "show", Value::Null);
}

pub fn apply_zoom(_app: &AppHandle) {}

pub fn language_changed(app: &AppHandle) {
    screen(app, "language", Value::Null);
}

/// The title bar buttons are Windows' own here.
pub fn handle(_app: &AppHandle, _action: &str, _arg: &Value) {}

pub fn quit(app: &AppHandle) {
    screen(app, "quit", Value::Null);
}
