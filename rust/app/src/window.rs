//! The window and the tray icon: the rules of src/backend/mainwindow.js.

use crate::fit::{self, Rect, Size};
use crate::storage::Read;
use crate::{App, accounts, login, session};
use serde_json::json;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::{Color, NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, Wry};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    PBT_APMRESUMEAUTOMATIC, WM_POWERBROADCAST, WM_SIZING, WM_WTSSESSION_CHANGE, WMSZ_BOTTOM, WMSZ_BOTTOMLEFT, WMSZ_LEFT, WMSZ_TOP,
    WMSZ_TOPLEFT, WMSZ_TOPRIGHT, WTS_SESSION_UNLOCK,
};

const FILE: &str = "window.json";
const TRAY: &str = "tray";
pub const START_HIDDEN: &str = "--start-in-tray";
const PANEL_PAGE: &str = "src/main/main.html";
const LOGIN_PAGE: &str = "src/login/login.html";

pub struct Place {
    design: Size,
    // While the app itself moves the window, its place is not the user's choice and is not kept
    quiet_until: Instant,
    save_at: Option<Instant>,
    normal: Option<Rect>,
    start: Option<Rect>,
    maximize_on_show: bool,
    shown: bool,
}

impl Default for Place {
    fn default() -> Self {
        Place {
            design: fit::LOGIN,
            quiet_until: Instant::now(),
            save_at: None,
            normal: None,
            start: None,
            maximize_on_show: false,
            shown: false,
        }
    }
}

pub fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

fn place(app: &AppHandle) -> MutexGuard<'_, Place> {
    app.state::<App>().inner().place.lock().unwrap()
}

// ---- screens ----

fn area_of(m: &tauri::Monitor) -> Rect {
    let (s, a) = (m.scale_factor(), m.work_area());
    Rect {
        x: f64::from(a.position.x) / s,
        y: f64::from(a.position.y) / s,
        width: f64::from(a.size.width) / s,
        height: f64::from(a.size.height) / s,
    }
}

fn primary_area(app: &AppHandle) -> Rect {
    app.primary_monitor().ok().flatten().map_or(Rect { x: 0.0, y: 0.0, width: 1280.0, height: 720.0 }, |m| area_of(&m))
}

/// The work area of the screen most of the rectangle is on.
fn area_under(app: &AppHandle, r: Rect) -> Rect {
    let shared = |a: &Rect| {
        let side = |p: f64, l: f64, q: f64, m: f64| ((p + l).min(q + m) - p.max(q)).max(0.0);
        side(r.x, r.width, a.x, a.width) * side(r.y, r.height, a.y, a.height)
    };
    let areas: Vec<Rect> = app.available_monitors().unwrap_or_default().iter().map(area_of).collect();
    areas.into_iter().max_by(|a, b| shared(a).total_cmp(&shared(b))).unwrap_or_else(|| primary_area(app))
}

fn bounds(win: &WebviewWindow) -> Option<Rect> {
    let s = win.scale_factor().ok()?;
    let (p, z) = (win.inner_position().ok()?.to_logical::<f64>(s), win.inner_size().ok()?.to_logical::<f64>(s));
    Some(Rect { x: p.x.round(), y: p.y.round(), width: z.width.round(), height: z.height.round() })
}

// Windows keeps an invisible border around the window to grab it by; the place meant here is that of the visible part
fn set_bounds(win: &WebviewWindow, r: Rect) {
    let border = || {
        let s = win.scale_factor().ok()?;
        let (outer, inner) = (win.outer_position().ok()?, win.inner_position().ok()?);
        Some((f64::from(inner.x - outer.x) / s, f64::from(inner.y - outer.y) / s))
    };
    let (left, top) = border().unwrap_or_default();
    let _ = win.set_position(LogicalPosition::new(r.x - left, r.y - top));
    let _ = win.set_size(LogicalSize::new(r.width, r.height));
}

// The page has to know that nobody sees it: it stops drawing then
fn page_visible(win: &WebviewWindow, visible: bool) {
    let page: &tauri::Webview = win.as_ref();
    let _ = if visible { page.show() } else { page.hide() };
}

fn hide(win: &WebviewWindow) -> tauri::Result<()> {
    page_visible(win, false);
    win.hide()
}

// ---- the kept place ----

fn saved(app: &AppHandle) -> Option<(Rect, bool)> {
    let Read::Found(v) = app.state::<App>().storage.read_loose(FILE) else { return None };
    let maximized = v["maximized"] == true;
    let want: Rect = serde_json::from_value(v).ok()?;
    Some((fit::restored(want, area_under(app, want))?, maximized))
}

fn save(app: &AppHandle) {
    let Some(win) = main_window(app) else { return };
    let (maximized, minimized) = (win.is_maximized().unwrap_or(false), win.is_minimized().unwrap_or(false));
    let normal = {
        let mut p = place(app);
        p.save_at = None;
        if p.design != fit::PANEL || Instant::now() < p.quiet_until || !p.shown || minimized {
            return;
        }
        p.normal
    };
    if let Some(r) = normal {
        let v = json!({ "x": r.x, "y": r.y, "width": r.width, "height": r.height, "maximized": maximized });
        let _ = app.state::<App>().storage.write(FILE, &v);
    }
}

fn changed(app: &AppHandle, win: &WebviewWindow) {
    if win.is_minimized().unwrap_or(false) {
        return;
    }
    let normal = if win.is_maximized().unwrap_or(false) { None } else { bounds(win) };
    let first = {
        let mut p = place(app);
        p.normal = normal.or(p.normal);
        p.save_at.replace(Instant::now() + Duration::from_millis(800)).is_none()
    };
    if first {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            // every further move pushes the moment back
            loop {
                let Some(at) = place(&app).save_at else { return };
                let left = at.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return save(&app);
                }
                tokio::time::sleep(left).await;
            }
        });
    }
}

static LOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The main page has loaded once: what is sent to it from now on is heard.
pub fn page_loaded() -> bool {
    LOADED.load(std::sync::atomic::Ordering::Relaxed)
}

fn keep_quiet(app: &AppHandle) {
    place(app).quiet_until = Instant::now() + Duration::from_millis(1500);
}

// ---- the page in the window ----

pub fn apply_zoom(app: &AppHandle) {
    let Some(win) = main_window(app) else { return };
    let (Ok(size), Ok(scale)) = (win.inner_size(), win.scale_factor()) else { return };
    if size.width == 0 || win.is_minimized().unwrap_or(false) {
        return;
    }
    let size = size.to_logical::<f64>(scale);
    let wanted = app.state::<App>().settings.lock().unwrap().scale();
    let design = place(app).design;
    let _ = win.set_zoom(fit::zoom(Size { w: size.width, h: size.height }, design, wanted));
}

fn set_minimum(win: &WebviewWindow, design: Size, area: Rect) {
    let min = fit::min_window(design);
    let _ = win.set_min_size(Some(LogicalSize::new(min.w.min(area.width), min.h.min(area.height))));
}

fn open(app: &AppHandle, page: &str, design: Size, to: Rect, maximized: bool) {
    let Some(win) = main_window(app) else { return };
    keep_quiet(app);
    place(app).design = design;
    if win.is_maximized().unwrap_or(false) {
        let _ = win.unmaximize();
    }
    set_minimum(&win, design, area_under(app, to));
    set_bounds(&win, to);
    if maximized {
        let _ = win.maximize();
    }
    load(&win, page);
    apply_zoom(app);
}

fn load(win: &WebviewWindow, page: &str) {
    if let Ok(url) = win.url()
        && let Ok(url) = url.join(&format!("/{page}"))
    {
        let _ = win.navigate(url);
    }
}

pub fn open_panel(app: &AppHandle) {
    let (to, maximized) = saved(app).unwrap_or_else(|| (fit::first_bounds(primary_area(app)), false));
    open(app, PANEL_PAGE, fit::PANEL, to, maximized);
}

pub fn open_login(app: &AppHandle) {
    open(app, LOGIN_PAGE, fit::LOGIN, fit::first_bounds(primary_area(app)), false);
}

/// "Add account": only the page changes, the window stays as it is.
pub fn open_add_account(app: &AppHandle) {
    if let Some(win) = main_window(app) {
        load(&win, LOGIN_PAGE);
    }
}

/// What every window of the app has: the bridge, and only the app's own pages. No popups, no way out of them.
fn own_pages<'a>(state: &App, window: WebviewWindowBuilder<'a, Wry, AppHandle>) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
    let bridge = format!(
        "(() => {{\nconst APP_VERSION = '{}';\n{}\n((require, __dirname) => {{\n{}\n}})((name) => modules[name], '');\n}})();",
        env!("CARGO_PKG_VERSION"),
        include_str!("bridge.js"),
        include_str!("../../../preload.js")
    );
    window
        .browser_accelerator_keys(false)
        .data_directory(state.storage.cache("webview"))
        .additional_browser_args(&browser_args(state))
        .initialization_script(bridge)
        .on_navigation(|url| url.host_str() == Some("tauri.localhost"))
        .on_new_window(|_, _| NewWindowResponse::Deny)
}

// ---- signing in again ----

/// A small window with the sign-in of one saved account. The main window and the other accounts stay as they are.
pub fn open_relogin(app: &AppHandle, id: &str, name: &str) -> serde_json::Value {
    let state = app.state::<App>();
    let same = std::mem::replace(&mut *state.login.expected.lock().unwrap(), id.to_owned()) == id;
    if let Some(open) = app.get_webview_window(login::AGAIN) {
        if same {
            let _ = open.show();
            let _ = open.set_focus();
            return json!({ "ok": true });
        }
        let _ = open.destroy();
    }
    state.login.stop(login::AGAIN);
    let query = tauri::Url::parse_with_params("http://tauri.localhost/", [("relogin", id), ("name", name)]);
    let page = format!("{LOGIN_PAGE}?{}", query.ok().and_then(|u| u.query().map(str::to_owned)).unwrap_or_default());
    let window = own_pages(&state, WebviewWindowBuilder::new(app, login::AGAIN, WebviewUrl::App(page.into())))
        .title("SteamEdge")
        .decorations(false)
        .visible(false)
        .resizable(false)
        .skip_taskbar(true)
        .background_color(Color(0x0f, 0x17, 0x20, 0xff))
        .inner_size(460.0, 640.0)
        .center()
        .on_page_load(|win, load| {
            // it belongs to the main window: in the tray there is nothing to show it over
            let wanted = main_window(win.app_handle()).is_some_and(|m| m.is_visible().unwrap_or(false));
            if load.event() == PageLoadEvent::Finished && wanted {
                let _ = win.show();
            }
        });
    let window = match main_window(app) {
        Some(main) => window.parent(&main),
        None => Ok(window),
    };
    match window.and_then(|w| w.build()) {
        Ok(win) => {
            let app = app.clone();
            win.on_window_event(move |event| {
                if let WindowEvent::Destroyed = event
                    && app.get_webview_window(login::AGAIN).is_none()
                {
                    app.state::<App>().login.stop(login::AGAIN);
                }
            });
            json!({ "ok": true })
        }
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

pub fn close_relogin(app: &AppHandle) {
    if let Some(open) = app.get_webview_window(login::AGAIN) {
        let _ = open.destroy();
    }
}

/// The page shows that it worked for a moment.
pub async fn close_relogin_soon(app: &AppHandle) {
    tokio::time::sleep(Duration::from_millis(1500)).await;
    close_relogin(app);
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let state = app.state::<App>();
    let session = accounts::active(&state.storage).is_some();
    let kept = if session { saved(app) } else { None };
    let (start, maximized) = kept.unwrap_or_else(|| (fit::first_bounds(primary_area(app)), false));
    let (design, page) = if session { (fit::PANEL, PANEL_PAGE) } else { (fit::LOGIN, LOGIN_PAGE) };
    *place(app) = Place { design, normal: Some(start), start: Some(start), ..Place::default() };

    let first = Mutex::new(Some((session && std::env::args().any(|a| a == START_HIDDEN), maximized)));
    let win = own_pages(&state, WebviewWindowBuilder::new(app, "main", WebviewUrl::App(page.into())))
        .title("SteamEdge")
        .decorations(false)
        .visible(false)
        .background_color(Color(0x0f, 0x17, 0x20, 0xff))
        .position(start.x, start.y)
        .inner_size(start.width, start.height)
        .on_page_load(move |win, load| {
            if load.event() != PageLoadEvent::Finished {
                return;
            }
            LOADED.store(true, std::sync::atomic::Ordering::Relaxed);
            apply_zoom(win.app_handle());
            if let Some((hidden, maximized)) = first.lock().unwrap().take() {
                first_show(win.app_handle(), hidden, maximized);
            }
        })
        .build()?;
    set_minimum(&win, design, area_under(app, start));
    // SAFETY: the window belongs to this thread and `watch` lives as long as the program.
    unsafe {
        let _ = SetWindowSubclass(win.hwnd()?, Some(watch), 1, 0);
        let _ = WTSRegisterSessionNotification(win.hwnd()?, NOTIFY_FOR_THIS_SESSION);
    }
    let _ = APP.set(app.clone());
    let handle = app.clone();
    let own = win.clone();
    win.on_window_event(move |event| match event {
        WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
            page_visible(&own, !own.is_minimized().unwrap_or(false) && own.is_visible().unwrap_or(true));
            apply_zoom(&handle);
            changed(&handle, &own);
        }
        WindowEvent::Moved(_) => changed(&handle, &own),
        WindowEvent::CloseRequested { api, .. } => {
            save(&handle);
            if handle.state::<App>().settings.lock().unwrap().on("closeToTray") {
                api.prevent_close();
                let _ = hide(&own);
            }
        }
        _ => {}
    });
    Ok(())
}

fn first_show(app: &AppHandle, hidden: bool, maximized: bool) {
    keep_quiet(app);
    let start = {
        let mut p = place(app);
        p.maximize_on_show = maximized;
        p.shown = true;
        p.start
    };
    // again, now that the window has its final border
    if let (Some(win), Some(start)) = (main_window(app), start) {
        set_bounds(&win, start);
    }
    if !hidden || app.tray_by_id(TRAY).is_none() {
        show(app);
    }
}

/// Brings the window back, whatever state it is in.
pub fn show(app: &AppHandle) {
    let Some(win) = main_window(app) else { return };
    let _ = win.unminimize();
    let maximize = std::mem::take(&mut place(app).maximize_on_show);
    if maximize {
        let _ = win.maximize();
    }
    page_visible(&win, true);
    let _ = win.show();
    let _ = win.set_focus();
}

// The graphics settings, with the meaning they have in main.js
fn browser_args(state: &App) -> String {
    let s = state.settings.lock().unwrap();
    let mut args =
        String::from("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required");
    args.push_str(" --disable-gpu-shader-disk-cache --disk-cache-size=52428800");
    // the hidden tests of a development build reach the page here; WebView2 no longer adds its environment variable's arguments to ours
    #[cfg(debug_assertions)]
    if let Ok(port) = std::env::var("STEAMEDGE_DEBUG_PORT")
        && port.parse::<u16>().is_ok()
    {
        args.push_str(&format!(" --remote-debugging-port={port}"));
    }
    // the same for every window: they share one browser and its arguments
    if let Some(port) = crate::proxy::port() {
        args.push_str(&format!(" --proxy-server=http://127.0.0.1:{port} --proxy-bypass-list=<local>"));
    }
    if !s.on("hwAccel") {
        args.push_str(" --disable-gpu");
    }
    if !s.on("gpuComposition") {
        args.push_str(" --disable-gpu-compositing");
    }
    if s.on("lowMemory") {
        args.push_str(" --in-process-gpu");
    }
    if let backend @ ("d3d11" | "d3d9" | "gl") = s.text("gpuBackend") {
        args.push_str(" --use-angle=");
        args.push_str(backend);
    }
    args
}

static APP: OnceLock<AppHandle> = OnceLock::new();

// Dragging an edge keeps the window between 9:21 and 21:9; the opposite edge stays where it is. The window also hears when the computer wakes up.
unsafe extern "system" fn watch(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM, _id: usize, _data: usize) -> LRESULT {
    let woke = (msg == WM_POWERBROADCAST && w.0 as u32 == PBT_APMRESUMEAUTOMATIC)
        || (msg == WM_WTSSESSION_CHANGE && w.0 as u32 == WTS_SESSION_UNLOCK);
    if let Some(app) = APP.get().filter(|_| woke) {
        session::computer_woke(app);
    }
    if msg == WM_SIZING {
        // SAFETY: with WM_SIZING the system passes a RECT that may be changed until the call returns.
        let r = unsafe { &mut *(l.0 as *mut RECT) };
        let edge = w.0 as u32;
        let now = Size { w: f64::from(r.right - r.left), h: f64::from(r.bottom - r.top) };
        let wanted = fit::shape(now.w, now.h, matches!(edge, WMSZ_TOP | WMSZ_BOTTOM));
        if wanted != now {
            if matches!(edge, WMSZ_LEFT | WMSZ_TOPLEFT | WMSZ_BOTTOMLEFT) {
                r.left = r.right - wanted.w as i32;
            } else {
                r.right = r.left + wanted.w as i32;
            }
            if matches!(edge, WMSZ_TOP | WMSZ_TOPLEFT | WMSZ_TOPRIGHT) {
                r.top = r.bottom - wanted.h as i32;
            } else {
                r.bottom = r.top + wanted.h as i32;
            }
            return LRESULT(1);
        }
    }
    // SAFETY: passes the message on unchanged.
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}

// ---- what the page asks for ----

pub fn handle(app: &AppHandle, action: &str, arg: &serde_json::Value) {
    let Some(win) = main_window(app) else { return };
    let maximized = win.is_maximized().unwrap_or(false);
    let _ = match action {
        // to the notification area, not to the taskbar
        "minimize" if app.tray_by_id(TRAY).is_some() => hide(&win),
        "minimize" => win.minimize(),
        "maximize" if maximized => win.unmaximize(),
        "maximize" => win.maximize(),
        "close" => win.close(),
        "aspect" => {
            if maximized {
                let _ = win.unmaximize();
            }
            if let Some(now) = bounds(&win)
                && let Some(r) = fit::ratio_bounds(arg.as_str().unwrap_or_default(), area_under(app, now), fit::min_window(fit::PANEL))
            {
                set_bounds(&win, r);
            }
            Ok(())
        }
        "setWidth" | "fit" if !maximized => {
            if let (Some(now), Some(wanted)) = (bounds(&win), arg.as_f64()) {
                let area = area_under(app, now);
                keep_quiet(app);
                let (w, h) = match action {
                    "fit" => (now.width, wanted.ceil().min(area.height - 24.0)),
                    _ => (wanted.ceil().min(area.width - 24.0), now.height),
                };
                set_bounds(&win, fit::centered(w, h, area));
            }
            Ok(())
        }
        _ => Ok(()),
    };
}

// ---- tray ----

fn tray_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let state = app.state::<App>();
    Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "show", state.t("Pencereyi göster"), true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "quit", state.t("SteamEdge'i kapat"), true, None::<&str>)?,
        ],
    )
}

pub fn create_tray(app: &AppHandle) -> tauri::Result<()> {
    TrayIconBuilder::with_id(TRAY)
        .icon(tauri::image::Image::from_bytes(include_bytes!("../../../src/assets/icon.png"))?)
        .tooltip("SteamEdge")
        .menu(&tray_menu(app)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => show(app),
            "quit" => {
                save(app);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                let app = tray.app_handle();
                match main_window(app) {
                    Some(w) if w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false) => {
                        let _ = hide(&w);
                    }
                    _ => show(app),
                }
            }
        })
        .build(app)?;
    Ok(())
}

pub fn language_changed(app: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id(TRAY), tray_menu(app)) {
        let _ = tray.set_menu(Some(menu));
    }
}
