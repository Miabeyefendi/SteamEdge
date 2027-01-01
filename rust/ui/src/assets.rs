//! Everything the window draws is inside the exe. The icons are the ones of src/main/main.html.

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

pub struct Assets;

/// Geist and Geist Mono (OFL, ../fonts/OFL.txt). The woff2 files of the web pages cannot be read by DirectWrite.
pub const FONTS: [&[u8]; 8] = [
    include_bytes!("../fonts/Geist-Regular.ttf"),
    include_bytes!("../fonts/Geist-Medium.ttf"),
    include_bytes!("../fonts/Geist-SemiBold.ttf"),
    include_bytes!("../fonts/Geist-Bold.ttf"),
    include_bytes!("../fonts/GeistMono-Regular.ttf"),
    include_bytes!("../fonts/GeistMono-Medium.ttf"),
    include_bytes!("../fonts/GeistMono-SemiBold.ttf"),
    include_bytes!("../fonts/GeistMono-Bold.ttf"),
];

macro_rules! icon {
    ($body:literal) => {
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="1.8">"##,
            $body,
            "</svg>"
        )
    };
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let svg: &'static str = match path {
            "logo.svg" => include_str!("../../../src/assets/logo-mark.svg"),
            "logo-dark.svg" => include_str!("../../../src/assets/logo-mark-dark.svg"),
            "overview.svg" => icon!(r#"<path d="M4 10.5 12 4l8 6.5V20H4z"/><path d="M10 20v-6h4v6"/>"#),
            "card.svg" => icon!(r#"<rect x="3" y="7" width="12" height="14" rx="2"/><path d="M8 4h9a2 2 0 0 1 2 2v11"/>"#),
            "inventory.svg" => icon!(r#"<path d="M4 8h16v12H4z"/><path d="M4 8l2-4h12l2 4"/><path d="M10 12h4"/>"#),
            "hours.svg" => icon!(r#"<path d="M13 3 5 14h6l-1 7 8-11h-6z"/>"#),
            "realistic.svg" => icon!(r#"<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>"#),
            "achievements.svg" => icon!(
                r#"<path d="M8 4h8v5a4 4 0 0 1-8 0z"/><path d="M12 13v4M9 20h6"/><path d="M8 5H5v2a3 3 0 0 0 3 3M16 5h3v2a3 3 0 0 1-3 3"/>"#
            ),
            "keys.svg" => icon!(r#"<circle cx="8" cy="12" r="4"/><path d="M12 12h9M18 12v3M21 12v2"/>"#),
            "exit.svg" => icon!(r#"<path d="M14 5H6v14h8"/><path d="M17 8l3 4-3 4M11 12h9"/>"#),
            "search.svg" => icon!(r#"<circle cx="11" cy="11" r="7"/><path d="M20 20l-4.3-4.3"/>"#),
            "chat.svg" => icon!(r#"<path d="M21 12a8 8 0 0 1-8 8H7l-4 3v-5.5A8 8 0 0 1 11 4h2a8 8 0 0 1 8 8z"/>"#),
            "bell.svg" => icon!(r#"<path d="M6 10a6 6 0 0 1 12 0v5l2 2H4l2-2z"/><path d="M10 20h4"/>"#),
            "update.svg" => icon!(r#"<path d="M12 4v9"/><path d="M8.5 9.5 12 13l3.5-3.5"/><path d="M5 17a8 8 0 0 0 14 0"/>"#),
            "settings.svg" => {
                icon!(r#"<circle cx="12" cy="12" r="3.2"/><circle cx="12" cy="12" r="8"/><path d="M12 4v2M12 18v2M4 12h2M18 12h2"/>"#)
            }
            "box.svg" => icon!(r#"<path d="M4 8h16v12H4z"/><path d="M4 8l2-4h12l2 4"/>"#),
            "cup.svg" => icon!(r#"<path d="M8 4h8v5a4 4 0 0 1-8 0z"/><path d="M12 13v4M9 20h6"/>"#),
            "library.svg" => icon!(
                r#"<rect x="3" y="4" width="7" height="7" rx="1"/><rect x="14" y="4" width="7" height="7" rx="1"/><rect x="3" y="15" width="7" height="5" rx="1"/><rect x="14" y="15" width="7" height="5" rx="1"/>"#
            ),
            "clock.svg" => icon!(r#"<circle cx="12" cy="12" r="8"/><path d="M12 8v4l3 2"/>"#),
            "refresh.svg" => {
                icon!(r#"<path d="M4 12a8 8 0 0 1 13.3-6M20 12a8 8 0 0 1-13.3 6"/><path d="M17 3v3.5h-3.5M7 21v-3.5h3.5"/>"#)
            }
            "again.svg" => icon!(r#"<path d="M21 12a9 9 0 1 1-3-6.7L21 8"/><path d="M21 3v5h-5"/>"#),
            "round.svg" => icon!(r#"<path d="M3 12a9 9 0 0 1 15-6.7L21 8M21 12a9 9 0 0 1-15 6.7L3 16"/>"#),
            "chart.svg" => icon!(r#"<path d="M3 3v18h18"/><path d="m7 14 3-4 3 3 5-6"/>"#),
            "gear.svg" => icon!(r#"<circle cx="12" cy="12" r="3.2"/><circle cx="12" cy="12" r="8"/>"#),
            "down.svg" => icon!(r#"<path d="M6 9l6 6 6-6"/>"#),
            "up.svg" => icon!(r#"<path d="M6 15l6-6 6 6"/>"#),
            "step-up.svg" => icon!(r#"<path d="M6 14l6-6 6 6"/>"#),
            "step-down.svg" => icon!(r#"<path d="M6 10l6 6 6-6"/>"#),
            "top.svg" => icon!(r#"<path d="M5 5h14M6 16l6-6 6 6"/>"#),
            "group.svg" => icon!(r#"<path d="M4 6h16M7 12h13M10 18h10"/>"#),
            "grid.svg" => icon!(
                r#"<rect x="3" y="3" width="7" height="7"/><rect x="14" y="3" width="7" height="7"/><rect x="3" y="14" width="7" height="7"/><rect x="14" y="14" width="7" height="7"/>"#
            ),
            "list.svg" => icon!(r#"<path d="M4 6h16M4 12h16M4 18h16"/>"#),
            "arrow-up.svg" => icon!(r#"<path d="M12 5v14M6 11l6-6 6 6"/>"#),
            "arrow-down.svg" => icon!(r#"<path d="M12 5v14M6 13l6 6 6-6"/>"#),
            "diamond.svg" => icon!(r##"<path fill="#000" stroke="none" d="M12 0l12 12-12 12L0 12z"/>"##),
            "star.svg" => icon!(r#"<path d="M12 3l2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1L3.2 9.5l6.1-.9z"/>"#),
            "star-on.svg" => {
                icon!(r##"<path fill="#000" d="M12 3l2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1L3.2 9.5l6.1-.9z"/>"##)
            }
            "done.svg" => icon!(r#"<circle cx="12" cy="12" r="9"/><path d="M8 12l3 3 5-6"/>"#),
            "user.svg" => icon!(r#"<circle cx="12" cy="8" r="4"/><path d="M5 21c0-3.6 3.1-6 7-6s7 2.4 7 6"/>"#),
            "lock.svg" => icon!(r#"<rect x="4" y="10" width="16" height="10" rx="2"/><path d="M8 10V7a4 4 0 0 1 8 0v3"/>"#),
            "shield.svg" => icon!(r#"<path d="M12 3l8 3v6c0 4.5-3 7.5-8 9-5-1.5-8-4.5-8-9V6z"/>"#),
            "ring.svg" => icon!(r#"<circle cx="12" cy="12" r="10.8" opacity=".25"/><path d="M4.4 4.4a10.8 10.8 0 0 1 15.2 0"/>"#),
            "busy.svg" => icon!(r#"<path d="M21 12a9 9 0 1 1-9-9"/>"#),
            "info.svg" => icon!(r#"<circle cx="12" cy="12" r="9"/><path d="M12 11v6M12 7.6v.6"/>"#),
            "plus.svg" => icon!(r#"<path d="M12 5v14M5 12h14"/>"#),
            "check.svg" => icon!(r#"<path d="M5 13l4 4L19 7"/>"#),
            "next.svg" => icon!(r#"<path d="M5 12h13M13 7l5 5-5 5"/>"#),
            "counter.svg" => icon!(r#"<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="3"/>"#),
            "rail.svg" => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="19" height="38" viewBox="19 0 19 38"><path d="M19,1 A18,18 0 0,1 19,37z" fill="#000"/></svg>"##
            }
            "rail-line.svg" => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="19" height="38" viewBox="19 0 19 38"><path d="M19,1 A18,18 0 0,1 19,37" fill="none" stroke="#000"/></svg>"##
            }
            "left.svg" => icon!(r#"<path d="M14 8l-4 4 4 4"/>"#),
            "right.svg" => icon!(r#"<path d="M10 8l4 4-4 4"/>"#),
            "min.svg" => icon!(r#"<path d="M5 12h14"/>"#),
            "max.svg" => icon!(r#"<rect x="6" y="6" width="12" height="12"/>"#),
            "close.svg" => icon!(r#"<path d="M6 6l12 12M18 6 6 18"/>"#),
            _ => return Ok(None),
        };
        Ok(Some(Cow::Borrowed(svg.as_bytes())))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}
