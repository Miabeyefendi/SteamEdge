//! The state of the program and the messages it answers.

use crate::host::async_runtime::{JoinHandle, spawn};
use crate::host::{AppHandle, Emitter, Manager};
use crate::settings::Settings;
use crate::storage::Storage;
use crate::translation::Translation;
use crate::{
    accounts, achievements, backup, chat, data, fit, jobs, keys, log, login, market, memory, proxy, session, system, update, window,
};
use serde_json::{Value, json};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The app, for the few places that are reached without one (the account on screen changing).
pub(crate) static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();

pub(crate) struct App {
    pub(crate) storage: Storage,
    pub(crate) settings: Mutex<Settings>,
    pub(crate) translation: Mutex<Translation>,
    pub(crate) login: login::Login,
    pub(crate) idle: Mutex<Option<JoinHandle<()>>>,
    pub(crate) log: log::Log,
    pub(crate) data: data::Data,
    pub(crate) slots: session::Slots,
    /// The account on screen (`App::active`)
    pub(crate) active: Mutex<String>,
    /// Counts the clicks on another account: only the last one counts
    pub(crate) switches: AtomicU64,
    pub(crate) jobs: jobs::AllJobs,
}

impl App {
    pub(crate) fn t(&self, text: &str) -> String {
        self.translation.lock().unwrap().t(text)
    }
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Sends a message to the page, where `ipcRenderer.on(channel)` gets it.
pub(crate) fn emit(app: &AppHandle, channel: &str, data: Value) {
    let _ = app.emit("ipc", json!({ "channel": channel, "data": data }));
}

/// Every message of the interface, under the channel names of preload.js.
pub(crate) async fn dispatch(app: &AppHandle, channel: String, args: Vec<Value>) -> Result<Value, String> {
    let state = app.state::<App>();
    let state: &App = state;
    let arg = args.first().unwrap_or(&Value::Null);
    let mut reply = match session::answer(app, &channel, arg).await {
        Some(reply) => reply,
        None => match jobs::answer(app, &channel, arg).await {
            Some(reply) => reply,
            None => match achievements::answer(app, &channel, arg).await {
                Some(reply) => reply,
                None => match market::answer(app, &channel, arg).await {
                    Some(reply) => reply,
                    None => match keys::answer(app, &channel, arg).await {
                        Some(reply) => reply,
                        None => match chat::answer(app, &channel, arg).await {
                            Some(reply) => reply,
                            None => match backup::answer(app, &channel).await {
                                Some(reply) => reply,
                                None => match update::answer(app, &channel).await {
                                    Some(reply) => reply,
                                    None => answer(app, state, &channel, arg, args.get(1))?,
                                },
                            },
                        },
                    },
                },
            },
        },
    };
    for key in ["error", "failure"] {
        if let Some(text) = reply.get(key).and_then(Value::as_str) {
            reply[key] = state.t(text).into();
        }
    }
    Ok(reply)
}

fn answer(app: &AppHandle, state: &App, channel: &str, arg: &Value, account: Option<&Value>) -> Result<Value, String> {
    let active = state.active();
    if let Some(reply) = data::answer(app, &active, channel, arg) {
        return Ok(reply);
    }
    let text = |key: &str| arg[key].as_str().unwrap_or_default();
    let reply = match channel {
        "settings:get" => settings_for_page(state),
        "settings:set" => {
            let _ = change_settings(app, state, arg, account);
            settings_for_page(state)
        }
        "settings:save" => {
            let result = change_settings(app, state, arg, account);
            let mut reply =
                json!({ "ok": result.is_ok(), "changedOne": [], "appliedOne": [], "settings": settings_for_page(state), "pauseMs": 5000 });
            reply["saveTime"] = state.settings.lock().unwrap().info()["saveTime"].clone();
            match result {
                Ok((changed, applied)) => {
                    reply["changedOne"] = changed.into();
                    reply["appliedOne"] = applied.into();
                }
                Err(e) => reply["error"] = e.into(),
            }
            reply
        }
        "settings:defaults" => Settings::defaults_for_page(),
        "settings:info" => state.settings.lock().unwrap().info(),
        "settings:openConfigFolder" => json!({ "ok": system::open_path(state.storage.root()) }),
        "app:info" => json!({
            "versionStr": env!("CARGO_PKG_VERSION"),
            "packaged": !cfg!(debug_assertions),
        }),
        "app:hardware" => system::hardware(app),
        "app:memory" => memory::read(app, state.settings.lock().unwrap().on("hwAccel")),
        "app:memoryClear" => {
            let reply = memory::give_back(app);
            state.log.write(log::Level::Info, &format!("memory given back: {} MB", reply["gainKb"].as_u64().unwrap_or(0) / 1024));
            reply
        }
        "notify:show" => system::notify(app, text("title"), text("body")),
        "log:write" => {
            let level = match text("level") {
                "error" => log::Level::Error,
                "warn" => log::Level::Warn,
                "debug" => log::Level::Debug,
                _ => log::Level::Info,
            };
            state.log.write(level, &format!("[ui] {}", text("msg")));
            true.into()
        }
        "log:open" => opened(state.log.dir(), "Kayıt klasörü henüz oluşmadı."),
        "log:openConnection" => opened(&state.log.connection_file(), "Bağlantı kaydı henüz oluşmadı."),
        "log:connectionSummary" if active.is_empty() => json!({ "ok": false }),
        "log:connectionSummary" => state.log.summary(&active),
        _ => {
            act(app, state, channel, arg)?;
            Value::Null
        }
    };
    Ok(reply)
}

fn opened(path: &std::path::Path, missing: &str) -> Value {
    if system::open_path(path) { json!({ "ok": true }) } else { json!({ "ok": false, "error": missing }) }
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
            let _ = change_settings(app, state, &json!({ "uiScale": next }), None);
        }
        "open:external" => system::open_external(arg.as_str().unwrap_or_default()),
        "go:dashboard" => {
            state.login.clear();
            window::open_panel(app);
            session::connect_early(app);
        }
        "accounts:startAdd" => {
            state.login.clear();
            state.login.adding.store(true, Ordering::Relaxed);
            window::open_add_account(app);
        }
        "auth:logout" => sign_out(app),
        "relogin:close" => window::close_relogin(app),
        "session:activity" => arm_idle(app),
        _ => match channel.split_once(':') {
            Some(("win", action)) => window::handle(app, action, arg),
            Some(("auth", action @ ("startQR" | "startCredentials" | "submitGuard" | "cancel"))) => login::handle(app, action, arg),
            _ => return Err(format!("not in the Rust version yet: {channel}")),
        },
    }
    Ok(())
}

pub(crate) fn sign_out(app: &AppHandle) {
    let state = app.state::<App>();
    state.login.clear();
    window::close_relogin(app);
    // first: the account on screen would be read from there again
    accounts::clear_active(&state.storage);
    session::disconnect_all(app);
    window::open_login(app);
}

/// "Session timeout": signs out when the window was not used for that many minutes. Every use starts the time again.
pub(crate) fn arm_idle(app: &AppHandle) {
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

pub(crate) fn settings_for_page(state: &App) -> Value {
    let id = state.active();
    let mut out = state.settings_of(&id);
    let engine = state.engine(&id);
    out["persona"] = engine.as_ref().and_then(|e| e.persona_name()).into();
    out["accountCurrency"] = engine.as_ref().and_then(|e| e.currency()).into();
    out["steamID"] = engine.map(|_| id.clone()).into();
    // the page sends it back with every change
    out["settingsAccount"] = Some(id).filter(|id| !id.is_empty()).into();
    out
}

/// Writes what really changed: the account's own values into its file, the rest into the settings. `from` is the account the page showed.
pub(crate) fn change_settings(
    app: &AppHandle,
    state: &App,
    patch: &Value,
    from: Option<&Value>,
) -> Result<(Vec<String>, Vec<Value>), String> {
    let mut patch = patch.as_object().cloned().unwrap_or_default();
    if patch.get("protectTokens") == Some(&true.into()) && !accounts::sealing_works() {
        return Err("Windows şifrelemesi bu bilgisayarda kullanılamıyor.".into());
    }
    for key in ["proxyUrl", "loginProxyUrl"] {
        if let Some(value) = patch.get_mut(key) {
            let address = value.as_str().unwrap_or_default().trim().to_owned();
            steam_core::network::Network::new(&address).map_err(|e| state.explain(&e))?;
            *value = address.into();
        }
    }
    let id = state.active();
    // A page that still shows another account must not write that one's values into this one
    let foreign = from.and_then(Value::as_str).is_some_and(|shown| shown != id);
    let mut mine = Vec::new();
    let mut general = serde_json::Map::new();
    for (key, value) in patch {
        match (data::is_own(&key), data::is_scoped(&key) && !id.is_empty()) {
            (false, false) => {
                general.insert(key, value);
            }
            _ if foreign => state.log.write(log::Level::Warn, &format!("settings: {key} of another account was not written")),
            (own, _) => mine.push((key, value, own)),
        }
    }
    let mut changed = change_account(state, &id, mine);
    let mut applied = jobs::settings_changed(app, &changed, Some(&id));
    let (keys, more) = apply_general(app, state, general)?;
    applied.extend(more);
    changed.extend(keys);
    Ok((changed, applied))
}

/// Writes settings that belong to no account and does what each change needs. Returns the keys that changed.
pub(crate) fn apply_general(
    app: &AppHandle,
    state: &App,
    general: serde_json::Map<String, Value>,
) -> Result<(Vec<String>, Vec<Value>), String> {
    const NOT_WRITTEN: &str = "Ayar dosyası yazılamadı. Açılışta okunamadığı için korunuyor olabilir.";
    let id = state.active();
    let mut applied = Vec::new();
    let (keys, language, seal, level) = {
        let mut s = state.settings.lock().unwrap();
        let keys = s.apply(&state.storage, &Value::Object(general))?;
        (keys, s.text("language").to_owned(), s.on("protectTokens"), s.text("logLevel").to_owned())
    };
    for key in &keys {
        match key.as_str() {
            "language" => {
                *state.translation.lock().unwrap() = Translation::new(&language);
                window::language_changed(app);
            }
            "protectTokens" => {
                accounts::reseal(&state.storage, seal).map_err(|_| NOT_WRITTEN)?;
                let ids: Vec<String> = accounts::list(&state.storage).into_iter().map(|a| a.steam_id).collect();
                state.reseal_data(&ids);
            }
            "uiScale" => window::apply_zoom(app),
            "sessionTimeout" => arm_idle(app),
            "autoLaunch" | "startInTray" => system::apply_login_item(state),
            "logLevel" => state.log.set_level(&level),
            "reconnectPolicy" => state.reconnect_limit_changed(),
            "preventSleep" => jobs::keep_awake(app),
            // shortened: what is too old now goes at once
            "dataRetentionDays" if state.prune(&id) > 0 => state.save_data(&id),
            _ => {}
        }
    }
    if !keys.is_empty() {
        state.log.event("-", "settings.general", &format!("keys={}", keys.join(",")));
    }
    applied.extend(jobs::settings_changed(app, &keys, None));
    // the default reply text follows the language
    if keys.iter().any(|k| matches!(k.as_str(), "chatAutoReply" | "chatReplyText" | "chatReplyCooldown" | "language")) {
        chat::apply_all(app);
    }
    Ok((keys, applied))
}

fn change_account(state: &App, id: &str, values: Vec<(String, Value, bool)>) -> Vec<String> {
    if values.is_empty() {
        return Vec::new();
    }
    let (mut changed, mut named) = (Vec::new(), Vec::new());
    let (mut privacy, mut pin) = (false, false);
    for (key, value, own) in values {
        if !own {
            if state.setting_for(id, &key) != value {
                state.with_data(id, |r| r["jobSettings"][&key] = value);
                changed.push(key);
            }
            continue;
        }
        let value = match key.as_str() {
            "farmExcluded" | "favoriteGames" => data::clean_app_ids(&value),
            "personaState" => session::persona_name(&value),
            "hideGameName" => (value == true).into(),
            _ => value,
        };
        let old = state.with_data(id, |r| r.insert(key.clone(), value.clone()));
        let differs = old.as_ref() != Some(&value);
        // choosing the same visibility again sets right what Steam shows
        privacy |= key == "personaState" || (key == "hideGameName" && differs);
        pin |= key == "parentalPin" && differs;
        named.push(key);
    }
    state.save_data(id);
    if privacy {
        state.apply_privacy(id);
    }
    if pin {
        state.apply_parental_pin(id);
    }
    // the window's traffic follows the account's proxy at once
    if named.iter().any(|k| k == "proxyUrl")
        && let Some(app) = APP.get()
    {
        proxy::route(app);
    }
    named.extend(changed.iter().cloned());
    state.log.event(id, "settings.account", &format!("keys={}", named.join(",")));
    changed
}
