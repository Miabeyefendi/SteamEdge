#![windows_subsystem = "windows"]

mod assets;
mod backend;
mod card;
mod chat_page;
mod confirm;
mod gui;
mod host;
mod hours_page;
mod i18n;
mod overview;
mod shell;
mod signin;
mod sounds;
mod theme;

// engine/ is what runs behind the window
#[path = "engine/accounts.rs"]
mod accounts;
#[path = "engine/achievements.rs"]
mod achievements;
mod achievements_page;
#[path = "engine/backup.rs"]
mod backup;
#[path = "engine/chat.rs"]
mod chat;
#[path = "engine/data.rs"]
mod data;
mod desktop;
mod dialog;
mod extras;
mod fee;
#[path = "engine/fit.rs"]
mod fit;
mod frame;
#[path = "engine/hours.rs"]
mod hours;
mod images;
mod inventory_page;
#[path = "engine/jobs.rs"]
mod jobs;
#[path = "engine/keys.rs"]
mod keys;
mod keys_page;
mod kit;
#[path = "engine/log.rs"]
mod log;
#[path = "engine/login.rs"]
mod login;
#[path = "engine/market.rs"]
mod market;
mod memory;
#[path = "engine/migrate.rs"]
mod migrate;
mod money;
mod notify;
#[path = "engine/proxy.rs"]
mod proxy;
#[path = "engine/realistic.rs"]
mod realistic;
mod realistic_page;
#[path = "engine/resume.rs"]
mod resume;
mod sale;
#[path = "engine/schedule.rs"]
mod schedule;
#[path = "engine/session.rs"]
mod session;
#[path = "engine/settings.rs"]
mod settings;
mod settings_page;
#[path = "engine/shared.rs"]
mod shared;
#[path = "engine/storage.rs"]
mod storage;
#[path = "engine/system.rs"]
mod system;
mod toast;
#[path = "engine/translation.rs"]
mod translation;
#[path = "engine/update.rs"]
mod update;
mod update_ui;
mod window;

pub use host::{AppHandle, Emitter, Manager, async_runtime};
pub(crate) use shared::*;

fn main() {
    gui::run();
}
