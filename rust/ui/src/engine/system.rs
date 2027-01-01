//! What Windows does for the app: notifications, starting with Windows, opening links and folders, figures about the machine.

use crate::App;
use crate::host::{AppHandle, Manager};
use crate::storage::Storage;
use crate::window::{self, START_HIDDEN};
use serde_json::{Value, json};
use std::path::Path;
use tauri_winrt_notification::Toast;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::UI::Shell::{SetCurrentProcessExplicitAppUserModelID, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, h};
use windows_registry::CURRENT_USER;

// Not the id of the Electron version: both can be on one computer
const APP_ID: &str = if cfg!(debug_assertions) { "com.miabeyefendi.steamedge.rust.dev" } else { "com.miabeyefendi.steamedge.rust" };
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "SteamEdge Rust";

/// Windows drops the notifications of a program it has no name for.
pub fn register(storage: &Storage) {
    let icon = storage.cache("icon.png");
    let _ = std::fs::write(&icon, include_bytes!("../../../../src/assets/icon.png"));
    if let Ok(key) = CURRENT_USER.create(format!(r"Software\Classes\AppUserModelId\{APP_ID}")) {
        let _ = key.set_string("DisplayName", "SteamEdge");
        let _ = key.set_string("IconUri", icon.to_string_lossy());
    }
    // SAFETY: the text lives as long as the call.
    let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(APP_ID)) };
}

pub fn notify(app: &AppHandle, title: &str, body: &str) -> Value {
    let app = app.clone();
    let shown = Toast::new(APP_ID)
        .title(if title.is_empty() { "SteamEdge" } else { title })
        .text1(body)
        .sound(None) // the page plays the tone chosen in the settings
        .on_activated(move |_| {
            window::show(&app);
            Ok(())
        })
        .show();
    match shown {
        Ok(()) => json!({ "ok": true }),
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

/// "Start with Windows". Only a finished build touches the entry, and turning it off removes it only when it is this copy's.
pub fn apply_login_item(state: &App) {
    if cfg!(debug_assertions) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let Ok(key) = CURRENT_USER.create(RUN) else { return };
    let (on, hidden) = {
        let s = state.settings.lock().unwrap();
        (s.on("autoLaunch"), s.on("startInTray"))
    };
    let mine = format!("\"{}\"", exe.display());
    if on {
        let _ = key.set_string(RUN_NAME, if hidden { format!("{mine} {START_HIDDEN}") } else { mine });
    } else if key.get_string(RUN_NAME).is_ok_and(|v| v.to_lowercase().starts_with(&mine.to_lowercase())) {
        let _ = key.remove_value(RUN_NAME);
    }
}

/// Only the addresses the app itself links to.
pub fn open_external(url: &str) {
    if allowed(url) {
        shell_open(&HSTRING::from(url));
    }
}

fn allowed(url: &str) -> bool {
    let plain = |s: &str, more: &str| s.chars().all(|c| c.is_ascii_alphanumeric() || more.contains(c));
    if url.starts_with("https://steamcommunity.com/") {
        return true;
    }
    let Some(rest) = url.strip_prefix("https://github.com/") else { return false };
    let user = rest.strip_suffix('/').unwrap_or(rest);
    (!user.is_empty() && plain(user, "_.-"))
        || rest.strip_prefix("Miabeyefendi/SteamEdge/releases").is_some_and(|r| r.is_empty() || (r.starts_with('/') && plain(r, "_./-")))
}

pub fn open_path(path: &Path) -> bool {
    path.exists() && shell_open(&HSTRING::from(path))
}

fn shell_open(target: &HSTRING) -> bool {
    // SAFETY: the texts live as long as the call. The function answers with a number above 32 when it worked.
    unsafe { ShellExecuteW(None, h!("open"), target, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL).0 as usize > 32 }
}

pub fn hardware(app: &AppHandle) -> Value {
    let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: the structure says its own size, as the call asks for.
    let _ = unsafe { GlobalMemoryStatusEx(&mut memory) };
    let gpu = app.state::<App>().settings.lock().unwrap().on("gpuComposition");
    json!({
        "cores": std::thread::available_parallelism().map_or(0, usize::from),
        "memGB": (memory.ullTotalPhys as f64 / f64::from(1 << 30)).round() as u64,
        "gpuCompositing": if gpu { "enabled" } else { "disabled_software" },
    })
}

#[cfg(test)]
mod tests {
    use super::allowed;

    #[test]
    fn links() {
        for good in [
            "https://steamcommunity.com/market/",
            "https://github.com/Miabeyefendi",
            "https://github.com/Miabeyefendi/",
            "https://github.com/Miabeyefendi/SteamEdge/releases",
            "https://github.com/Miabeyefendi/SteamEdge/releases/tag/5.0.0",
        ] {
            assert!(allowed(good), "{good}");
        }
        for bad in [
            "https://steamcommunity.com.example/",
            "http://steamcommunity.com/",
            "https://github.com/",
            "https://github.com/other/project",
            "https://github.com/Miabeyefendi/SteamEdge/releasesX",
            "file:///C:/Windows",
        ] {
            assert!(!allowed(bad), "{bad}");
        }
    }
}
