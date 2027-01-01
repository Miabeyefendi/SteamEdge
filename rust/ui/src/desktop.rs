//! What the window is to Windows: one running copy, the tray icon, hiding instead of closing and the place it was left at
//! (src/backend/mainwindow.js).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

use gpui::{App as Gpui, Bounds, Pixels, Window, WindowBounds, px, size};
use serde_json::{Value, json};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcessId};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{
    DefSubclassProc, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, SetWindowSubclass, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, w};

use crate::fit::{self, Rect};
use crate::storage::Read;
use crate::{App, AppHandle, Manager, accounts, session};

const FILE: &str = "window.json";
// a development build runs next to the installed one
const CLASS: PCWSTR = if cfg!(debug_assertions) { w!("SteamEdgeRustTrayDev") } else { w!("SteamEdgeRustTray") };
const MUTEX: PCWSTR = if cfg!(debug_assertions) { w!("SteamEdgeRustDev") } else { w!("SteamEdgeRust") };
const CLICKED: u32 = WM_APP + 1;
const SHOW: u32 = WM_APP + 2;
const ICON: &[u8] = include_bytes!("../../../src/assets/icon.ico");

static MAIN: AtomicIsize = AtomicIsize::new(0);
static APP: OnceLock<AppHandle> = OnceLock::new();
static TRAY: AtomicIsize = AtomicIsize::new(0);
/// Explorer announces itself with this message after it restarted; the icon is gone then
static RESTARTED: AtomicU32 = AtomicU32::new(0);

/// False when SteamEdge already runs; that copy is asked to show its window.
pub fn first_copy() -> bool {
    // SAFETY: the names are constants; the mutex lives until the process ends.
    unsafe {
        let made = CreateMutexW(None, false, MUTEX);
        if made.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(other) = FindWindowW(CLASS, PCWSTR::null()) {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let _ = PostMessageW(Some(other), SHOW, WPARAM(0), LPARAM(0));
            }
            return false;
        }
    }
    true
}

fn main_window() -> Option<HWND> {
    let raw = MAIN.load(Ordering::Relaxed);
    (raw != 0).then_some(HWND(raw as *mut _))
}

pub fn show() {
    let Some(hwnd) = main_window() else { return };
    // SAFETY: plain calls on a window of this process.
    unsafe {
        let _ = ShowWindowAsync(hwnd, if IsIconic(hwnd).as_bool() { SW_RESTORE } else { SW_SHOW });
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Gives the window a named shape in the middle of the screen it is on.
pub fn take_shape(name: &str) {
    let Some(hwnd) = main_window() else { return };
    // SAFETY: plain calls on a window of this process; the structure is a local that says its own size.
    unsafe {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() {
            return;
        }
        let scale = f64::from(GetDpiForWindow(hwnd).max(96)) / 96.0;
        let r = info.rcWork;
        let area = Rect {
            x: f64::from(r.left) / scale,
            y: f64::from(r.top) / scale,
            width: f64::from(r.right - r.left) / scale,
            height: f64::from(r.bottom - r.top) / scale,
        };
        let Some(b) = fit::ratio_bounds(name, area, fit::min_window(fit::PANEL)) else { return };
        if IsZoomed(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let real = |v: f64| (v * scale).round() as i32;
        let _ = SetWindowPos(hwnd, None, real(b.x), real(b.y), real(b.width), real(b.height), SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

pub fn hide() {
    let Some(hwnd) = main_window() else { return };
    // SAFETY: as above.
    unsafe {
        let _ = ShowWindowAsync(hwnd, SW_HIDE);
    }
}

fn toggle() {
    let Some(hwnd) = main_window() else { return };
    // SAFETY: as above.
    let seen = unsafe { IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() };
    if seen { hide() } else { show() }
}

// ---- the window ----

unsafe extern "system" fn own_window(hwnd: HWND, found: LPARAM) -> BOOL {
    let mut process = 0;
    let mut title = [0u16; 16];
    // SAFETY: both receivers live through the calls; `found` is the HWND of the caller below.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut process));
        let length = GetWindowTextW(hwnd, &mut title).max(0) as usize;
        if process == GetCurrentProcessId() && String::from_utf16_lossy(&title[..length]) == "SteamEdge" {
            *(found.0 as *mut HWND) = hwnd;
            return false.into();
        }
    }
    true.into()
}

/// Called on the window's own thread once it exists.
pub fn attach() {
    let mut found = HWND::default();
    // SAFETY: `found` outlives the enumeration; `watch` lives as long as the program.
    unsafe {
        let _ = EnumWindows(Some(own_window), LPARAM(&raw mut found as isize));
        if found.is_invalid() {
            return;
        }
        MAIN.store(found.0 as isize, Ordering::Relaxed);
        let _ = SetWindowSubclass(found, Some(watch), 1, 0);
        let _ = WTSRegisterSessionNotification(found, NOTIFY_FOR_THIS_SESSION);
    }
}

// Minimizing goes to the notification area; and the window is what hears that the computer woke up
unsafe extern "system" fn watch(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM, _id: usize, _data: usize) -> LRESULT {
    let woke = (msg == WM_POWERBROADCAST && w.0 as u32 == PBT_APMRESUMEAUTOMATIC)
        || (msg == WM_WTSSESSION_CHANGE && w.0 as u32 == WTS_SESSION_UNLOCK);
    if let Some(app) = APP.get().filter(|_| woke) {
        session::computer_woke(app);
    }
    if msg == WM_SIZE && w.0 as u32 == SIZE_MINIMIZED && TRAY.load(Ordering::Relaxed) != 0 {
        hide();
    }
    // SAFETY: passes the message on unchanged.
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}

// ---- its place ----

/// Where it was left, if enough of that place is still on a screen.
pub fn saved_place(app: &AppHandle, cx: &Gpui) -> Option<(Bounds<Pixels>, bool)> {
    let Read::Found(kept) = app.state::<App>().storage.read_loose(FILE) else { return None };
    let maximized = kept["maximized"] == true;
    let want: Rect = serde_json::from_value(kept).ok()?;
    let place = cx.displays().iter().find_map(|d| {
        let b = d.bounds();
        let area = Rect {
            x: f32::from(b.origin.x).into(),
            y: f32::from(b.origin.y).into(),
            width: f32::from(b.size.width).into(),
            height: f32::from(b.size.height).into(),
        };
        fit::restored(want, area)
    })?;
    let origin = gpui::point(px(place.x as f32), px(place.y as f32));
    Some((Bounds { origin, size: size(px(place.width as f32), px(place.height as f32)) }, maximized))
}

/// The sign-in screen's size is not a choice of the user's.
pub fn save_place(app: &AppHandle, window: &Window) {
    if accounts::active(&app.state::<App>().storage).is_none() {
        return;
    }
    let (b, maximized) = match window.window_bounds() {
        WindowBounds::Windowed(b) => (b, false),
        WindowBounds::Maximized(b) | WindowBounds::Fullscreen(b) => (b, true),
    };
    let n = |v: Pixels| f64::from(f32::from(v));
    let value =
        json!({ "x": n(b.origin.x), "y": n(b.origin.y), "width": n(b.size.width), "height": n(b.size.height), "maximized": maximized });
    let _ = app.state::<App>().storage.write(FILE, &value);
}

// ---- the tray icon ----

fn tell(name: &str) {
    if let Some(app) = APP.get() {
        crate::emit(app, "ui:screen", json!({ "name": name, "detail": Value::Null }));
    }
}

// the 32 pixel picture of the .ico, or its first one
fn icon() -> Option<HICON> {
    let count = usize::from(*ICON.get(4)?);
    let entry = |n: usize| ICON.get(6 + n * 16..22 + n * 16);
    let chosen = (0..count).filter_map(entry).find(|e| e[0] == 32).or_else(|| entry(0))?;
    let length = u32::from_le_bytes(chosen[8..12].try_into().ok()?) as usize;
    let start = u32::from_le_bytes(chosen[12..16].try_into().ok()?) as usize;
    let picture = ICON.get(start..start + length)?;
    // SAFETY: the bytes are a picture of an icon file.
    unsafe { CreateIconFromResourceEx(picture, true, 0x0003_0000, 0, 0, LR_DEFAULTCOLOR) }.ok()
}

fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: CLICKED,
        hIcon: icon().unwrap_or_default(),
        ..Default::default()
    };
    for (slot, unit) in data.szTip.iter_mut().zip("SteamEdge".encode_utf16()) {
        *slot = unit;
    }
    data
}

fn menu(hwnd: HWND) {
    let Some(app) = APP.get() else { return };
    let state = app.state::<App>();
    let (open, quit) = (HSTRING::from(state.t("Pencereyi göster")), HSTRING::from(state.t("SteamEdge'i kapat")));
    // SAFETY: the menu is made, shown and destroyed here; the texts outlive it.
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(menu, MF_STRING, 1, &open);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, 2, &quit);
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // without this the menu stays open when the user clicks elsewhere
        let _ = SetForegroundWindow(hwnd);
        let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, at.x, at.y, None, hwnd, None);
        let _ = DestroyMenu(menu);
        match picked.0 {
            1 => tell("show"),
            2 => tell("quit"),
            _ => {}
        }
    }
}

unsafe extern "system" fn tray_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        CLICKED if l.0 as u32 == WM_LBUTTONUP => toggle(),
        CLICKED if l.0 as u32 == WM_RBUTTONUP => menu(hwnd),
        SHOW => tell("show"),
        _ if msg != 0 && msg == RESTARTED.load(Ordering::Relaxed) => {
            // SAFETY: the data describes this window's own icon.
            let _ = unsafe { Shell_NotifyIconW(NIM_ADD, &icon_data(hwnd)) };
        }
        // SAFETY: passes the message on unchanged.
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
    LRESULT(0)
}

/// The icon lives on a thread of its own, with the window that receives its clicks.
pub fn tray(app: AppHandle) {
    let _ = APP.set(app);
    std::thread::spawn(|| {
        // SAFETY: the class and the window belong to this thread, which pumps their messages until the process ends.
        unsafe {
            let instance = GetModuleHandleW(None).unwrap_or_default().into();
            let class = WNDCLASSW { lpfnWndProc: Some(tray_proc), hInstance: instance, lpszClassName: CLASS, ..Default::default() };
            RegisterClassW(&class);
            let made = CreateWindowExW(Default::default(), CLASS, CLASS, WS_OVERLAPPED, 0, 0, 0, 0, None, None, Some(instance), None);
            let Ok(hwnd) = made else { return };
            RESTARTED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::Relaxed);
            if Shell_NotifyIconW(NIM_ADD, &icon_data(hwnd)).as_bool() {
                TRAY.store(hwnd.0 as isize, Ordering::Relaxed);
            }
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                DispatchMessageW(&message);
            }
        }
    });
}

/// Without this the icon stays in the tray until the mouse passes over it.
pub fn remove_tray() {
    let raw = TRAY.swap(0, Ordering::Relaxed);
    if raw != 0 {
        // SAFETY: names the icon by its window and number.
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &icon_data(HWND(raw as *mut _))) };
    }
}
