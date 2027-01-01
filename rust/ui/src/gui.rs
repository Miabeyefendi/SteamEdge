//! The GPUI window.

use crate::images;
use crate::{assets, backend, desktop, fit, i18n, shell, theme};

use gpui::{App, Bounds, Pixels, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};

/// `--name value` from the command line. Until the settings are read (part 5) this is how a look is chosen.
fn argument(name: &str) -> Option<String> {
    let mut args = std::env::args().skip_while(|a| a != name);
    args.next()?;
    args.next()
}

/// "1280x720"
fn pair(text: &str, between: char) -> Option<(f32, f32)> {
    let (a, b) = text.split_once(between)?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

fn first_bounds(cx: &App) -> Bounds<Pixels> {
    let asked = argument("--size").and_then(|v| pair(&v, 'x'));
    let mut wanted = asked.unwrap_or((fit::FIRST.w as f32, fit::FIRST.h as f32));
    if let (None, Some(screen)) = (asked, cx.primary_display()) {
        let area = screen.bounds().size;
        wanted = (wanted.0.min(f32::from(area.width) * 0.9), wanted.1.min(f32::from(area.height) * 0.9));
    }
    let shaped = fit::shape(f64::from(wanted.0), f64::from(wanted.1), false);
    Bounds::centered(None, size(px(shaped.w as f32), px(shaped.h as f32)), cx)
}

pub fn run() {
    // a capture for a check runs beside whatever is already open
    let quiet = std::env::args().any(|a| a == "--quiet");
    if !quiet && !desktop::first_copy() {
        return;
    }
    gpui_platform::application().with_assets(assets::Assets).run(move |cx: &mut App| {
        gpui_component::init(cx);
        let (app, events) = backend::start();
        use crate::Manager;
        images::keep_in(app.state::<crate::App>().storage.cache("images"));
        // an argument wins over the saved choice, for a look at another one
        let saved = |key: &str| app.state::<crate::App>().settings.lock().unwrap().text(key).to_owned();
        let chosen = argument("--theme").unwrap_or_else(|| saved("theme"));
        let light = matches!(cx.window_appearance(), gpui::WindowAppearance::Light | gpui::WindowAppearance::VibrantLight);
        let white = chosen == "white" || (chosen == "auto" && light);
        let language = argument("--lang").unwrap_or_else(|| saved("language"));
        gpui_component::Theme::change(if white { gpui_component::ThemeMode::Light } else { gpui_component::ThemeMode::Dark }, None, cx);
        cx.text_system().add_fonts(assets::FONTS.map(Into::into).to_vec()).expect("the fonts are inside the exe");
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let theme = theme::get(if white { "white" } else { "dark" });
        theme.apply(cx);
        let dictionary = i18n::Dictionary::load(&language);
        // the saved start page uses the names of the Electron pages
        let start = match saved("startPage").as_str() {
            "farm" => "card",
            "hub" => "inventory",
            "boost" => "hours",
            "ach" => "achievements",
            _ => "overview",
        };
        let page = shell::Page::from_id(&argument("--page").unwrap_or_else(|| start.to_owned()));
        let min = fit::min_window(fit::PANEL);
        use crate::window::START_HIDDEN;
        let signed_in = crate::accounts::active(&app.state::<crate::App>().storage).is_some();
        let hidden = signed_in && std::env::args().any(|a| a == START_HIDDEN);
        let kept = if signed_in && argument("--size").is_none() { desktop::saved_place(&app, cx) } else { None };
        let bounds = match kept {
            Some((place, true)) => WindowBounds::Maximized(place),
            Some((place, false)) => WindowBounds::Windowed(place),
            None => WindowBounds::Windowed(first_bounds(cx)),
        };
        let options = WindowOptions {
            window_bounds: Some(bounds),
            show: !hidden,
            // a capture for a check must not take the keyboard
            focus: !quiet && !hidden,
            window_min_size: Some(size(px(min.w as f32), px(min.h as f32))),
            titlebar: Some(TitlebarOptions { title: Some("SteamEdge".into()), appears_transparent: true, ..Default::default() }),
            ..Default::default()
        };
        let tray_app = app.clone();
        cx.open_window(options, move |window, cx| {
            let view = cx.new(|cx| shell::Shell::new(theme, dictionary, page, app, events, window, cx));
            cx.new(|cx| gpui_component::Root::new(view, window, cx))
        })
        .detach_and_log_err(cx);
        if !quiet {
            desktop::tray(tray_app);
            // the window exists once the turn that made it is over
            cx.defer(|_| desktop::attach());
        }
    });
}
