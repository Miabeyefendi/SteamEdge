//! Starts what runs behind the window: state, sessions, timers and the update check.

use std::sync::Mutex;
use std::sync::atomic::AtomicU64;

use serde_json::Value;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::settings::Settings;
use crate::storage::Storage;
use crate::translation::Translation;
use crate::{APP, App, AppHandle, Manager, async_runtime};

pub fn start() -> (AppHandle, UnboundedReceiver<Value>) {
    let storage = Storage::open().expect("a folder for the settings");
    crate::accounts::read_electron_key(&storage);
    let settings = Settings::load(&storage);
    crate::system::register(&storage);
    let translation = Translation::new(settings.text("language"));
    let log = crate::log::Log::open(storage.root().join("logs"), settings.text("logLevel"));
    log.connection("-", "started", &[], None);
    let (app, events) = crate::host::handle(App {
        storage,
        settings: Mutex::new(settings),
        translation: Mutex::new(translation),
        login: crate::login::Login::default(),
        idle: Mutex::default(),
        log,
        data: crate::data::Data::default(),
        slots: crate::session::Slots::default(),
        active: Mutex::default(),
        switches: AtomicU64::default(),
        jobs: crate::jobs::AllJobs::default(),
    });
    let _ = APP.set(app.clone());
    let (crashed, shown) = (app.clone(), std::panic::take_hook());
    std::panic::set_hook(Box::new(move |what| {
        crashed.state::<App>().log.crash(&what.to_string());
        shown(what);
    }));
    // the timers of the modules are started from inside the runtime
    let handle = app.clone();
    async_runtime::block_on(async move {
        crate::proxy::start(handle.state::<App>());
        crate::proxy::route(&handle);
        crate::system::apply_login_item(handle.state::<App>());
        crate::arm_idle(&handle);
        crate::resume::start_up(&handle);
        crate::session::connect_early(&handle);
        crate::realistic::setup(handle.state::<App>());
        crate::market::setup(handle.state::<App>());
        crate::jobs::run(&handle);
        crate::schedule::run(&handle);
        crate::update::start_up(&handle);
    });
    (app, events)
}

/// One message to the engine, answered on its runtime. The names are those of preload.js.
pub fn call(app: &AppHandle, channel: &str, arg: Value) -> async_runtime::JoinHandle<Result<Value, String>> {
    let (app, channel) = (app.clone(), channel.to_owned());
    async_runtime::spawn(async move { crate::shared::dispatch(&app, channel, vec![arg]).await })
}

pub fn stop(app: &AppHandle) {
    crate::desktop::remove_tray();
    crate::resume::save(app, true);
    let state = app.state::<App>();
    state.save_pending();
    state.log.connection("-", "stopped", &[], None);
}
