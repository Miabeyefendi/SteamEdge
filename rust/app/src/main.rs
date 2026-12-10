//! SteamEdge, the Rust version. The pages are those of the Electron version; everything behind window.imu is here.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod fit;
mod login;
mod settings;
mod storage;
mod system;
mod translation;
mod window;

use serde_json::{Value, json};
use settings::Settings;
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use storage::Storage;
use tauri::async_runtime::{JoinHandle, spawn};
use tauri::{AppHandle, Emitter, Manager, State};
use translation::Translation;

struct App {
    storage: Storage,
    settings: Mutex<Settings>,
    translation: Mutex<Translation>,
    place: Mutex<window::Place>,
    login: login::Login,
    idle: Mutex<Option<JoinHandle<()>>>,
}

impl App {
    fn t(&self, text: &str) -> String {
        self.translation.lock().unwrap().t(text)
    }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Sends a message to the page, where `ipcRenderer.on(channel)` gets it.
fn emit(app: &AppHandle, channel: &str, data: Value) {
    let _ = app.emit("ipc", json!({ "channel": channel, "data": data }));
}

/// Every message of the page, under the channel names of preload.js.
#[tauri::command]
async fn ipc(app: AppHandle, state: State<'_, App>, channel: String, args: Vec<Value>) -> Result<Value, String> {
    let mut reply = answer(&app, &state, &channel, args.first().unwrap_or(&Value::Null))?;
    for key in ["error", "failure"] {
        if let Some(text) = reply.get(key).and_then(Value::as_str) {
            reply[key] = state.t(text).into();
        }
    }
    Ok(reply)
}

fn answer(app: &AppHandle, state: &App, channel: &str, arg: &Value) -> Result<Value, String> {
    let text = |key: &str| arg[key].as_str().unwrap_or_default();
    let reply = match channel {
        "settings:get" => state.settings.lock().unwrap().public(),
        "settings:set" => {
            let _ = change_settings(app, state, arg);
            state.settings.lock().unwrap().public()
        }
        "settings:save" => {
            let result = change_settings(app, state, arg);
            let s = state.settings.lock().unwrap();
            let mut reply = json!({ "ok": result.is_ok(), "changedOne": [], "appliedOne": [], "settings": s.public(), "pauseMs": 5000 });
            reply["saveTime"] = s.info()["saveTime"].clone();
            match result {
                Ok(changed) => reply["changedOne"] = changed.into(),
                Err(e) => reply["error"] = e.into(),
            }
            reply
        }
        "settings:defaults" => Settings::defaults_for_page(),
        "settings:info" => state.settings.lock().unwrap().info(),
        "settings:openConfigFolder" => json!({ "ok": system::open_folder(state.storage.root()) }),
        "app:info" => json!({
            "versionStr": env!("CARGO_PKG_VERSION"),
            "chrome": tauri::webview_version().unwrap_or_default(),
            "packaged": !cfg!(debug_assertions),
        }),
        "app:hardware" => system::hardware(app),
        "notify:show" => system::notify(app, text("title"), text("body")),
        "accounts:list" => account_list(state),
        _ => {
            act(app, state, channel, arg)?;
            Value::Null
        }
    };
    Ok(reply)
}

/// The messages that get no answer.
fn act(app: &AppHandle, state: &App, channel: &str, arg: &Value) -> Result<(), String> {
    match channel {
        "win:scale" => {
            let now = state.settings.lock().unwrap().scale();
            let next = match arg.as_i64() {
                Some(0) | None => 100,
                Some(step) => fit::step_scale(now, step > 0),
            };
            let _ = change_settings(app, state, &json!({ "uiScale": next }));
        }
        "open:external" => system::open_external(arg.as_str().unwrap_or_default()),
        "go:dashboard" => {
            state.login.clear();
            window::open_panel(app);
        }
        "accounts:startAdd" => {
            state.login.clear();
            state.login.adding.store(true, Ordering::Relaxed);
            window::open_add_account(app);
        }
        "auth:logout" => sign_out(app),
        "session:activity" => arm_idle(app),
        _ => match channel.split_once(':') {
            Some(("win", action)) => window::handle(app, action, arg),
            Some(("auth", action @ ("startQR" | "startCredentials" | "submitGuard" | "cancel"))) => login::handle(app, action, arg),
            _ => return Err(format!("not in the Rust version yet: {channel}")),
        },
    }
    Ok(())
}

fn sign_out(app: &AppHandle) {
    let state = app.state::<App>();
    state.login.clear();
    accounts::clear_active(&state.storage);
    window::open_login(app);
}

/// "Session timeout": signs out when the window was not used for that many minutes. Every use starts the time again.
fn arm_idle(app: &AppHandle) {
    let state = app.state::<App>();
    let minutes: u64 = state.settings.lock().unwrap().text("sessionTimeout").parse().unwrap_or(0);
    let timer = (minutes > 0).then(|| {
        let app = app.clone();
        spawn(async move {
            tokio::time::sleep(Duration::from_secs(minutes * 60)).await;
            sign_out(&app);
        })
    });
    if let Some(old) = std::mem::replace(&mut *state.idle.lock().unwrap(), timer) {
        old.abort();
    }
}

fn change_settings(app: &AppHandle, state: &App, patch: &Value) -> Result<Vec<String>, &'static str> {
    if patch["protectTokens"] == true && !accounts::sealing_works() {
        return Err("Windows şifrelemesi bu bilgisayarda kullanılamıyor.");
    }
    let (changed, language, seal) = {
        let mut s = state.settings.lock().unwrap();
        let changed = s.apply(&state.storage, patch)?;
        (changed, s.text("language").to_owned(), s.on("protectTokens"))
    };
    for key in &changed {
        match key.as_str() {
            "language" => {
                *state.translation.lock().unwrap() = Translation::new(&language);
                window::language_changed(app);
            }
            "protectTokens" => accounts::reseal(&state.storage, seal)
                .map_err(|_| "Ayar dosyası yazılamadı. Açılışta okunamadığı için korunuyor olabilir.")?,
            "uiScale" => window::apply_zoom(app),
            "sessionTimeout" => arm_idle(app),
            "autoLaunch" | "startInTray" => system::apply_login_item(state),
            _ => {}
        }
    }
    Ok(changed)
}

fn account_list(state: &App) -> Value {
    let active = accounts::active(&state.storage).map(|a| a.steam_id);
    let row = |a: &accounts::Account| {
        json!({
            "steamID": a.steam_id,
            "accountName": a.account_name,
            "active": active.as_ref() == Some(&a.steam_id),
            "connected": false,
            "running": false,
            "jobs": [],
            "detail": null,
            "finished": null,
            "needsLogin": a.needs_login || a.token().is_none(),
        })
    };
    accounts::list(&state.storage).iter().map(row).collect()
}

fn main() {
    let storage = Storage::open().expect("a folder for the settings");
    let settings = Settings::load(&storage);
    let translation = Translation::new(settings.text("language"));
    system::register(&storage);
    let state = App {
        storage,
        settings: Mutex::new(settings),
        translation: Mutex::new(translation),
        place: Mutex::default(),
        login: login::Login::default(),
        idle: Mutex::default(),
    };
    tauri::Builder::default()
        // a second start brings the window of the first one up
        .plugin(tauri_plugin_single_instance::init(|app, _, _| window::show(app)))
        .manage(state)
        .invoke_handler(tauri::generate_handler![ipc])
        .setup(|app| {
            system::apply_login_item(&app.state::<App>());
            window::create_tray(app.handle())?;
            window::create(app.handle())?;
            arm_idle(app.handle());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("SteamEdge could not start");
}
