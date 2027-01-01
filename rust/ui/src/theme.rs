//! VantaBlack and VantaWhite: the colors src/main/js/theme.js puts on screen.

use gpui::{Rgba, rgb};

#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub bg: Rgba,
    pub bar: Rgba,
    pub boxed: Rgba,
    pub hover: Rgba,
    pub selected: Rgba,
    pub line: Rgba,
    pub line_strong: Rgba,
    pub title: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    pub off: Rgba,
    pub accent: Rgba,
    pub nav_mark: Rgba,
    pub nav_icon: Rgba,
    pub warn: Rgba,
    pub ok: Rgba,
    pub info: Rgba,
    pub away: Rgba,
    pub danger: Rgba,
    pub danger_hover: Rgba,
    pub button: Rgba,
    pub button_text: Rgba,
    /// The edge of a quiet button
    pub raised: Rgba,
    /// The edge of a box to write in
    pub field: Rgba,
    pub focus: Rgba,
    pub brand_line: Rgba,
    /// Red as text
    pub bad: Rgba,
    pub knob: Rgba,
    pub on_danger: Rgba,
    pub stop_hover: Rgba,
    pub nav_text: Rgba,
    /// The own messages of the chat
    pub own_bubble: Rgba,
    /// Behind the strips about the connection
    pub strip: Rgba,
    pub logo: &'static str,
}

impl Theme {
    /// The same colors for the boxes to write in and the scroll bars, which come from gpui-component.
    pub fn apply(self, cx: &mut gpui::App) {
        gpui_component::Theme::update(cx, |theme| {
            theme.scrollbar_mode = gpui_component::scroll::ScrollbarMode::Always;
            theme.radius = gpui::px(3.0);
            theme.font_family = "Geist".into();
            theme.foreground = self.title.into();
            theme.caret = self.title.into();
            theme.muted_foreground = self.off.into();
            theme.scrollbar = gpui::transparent_black();
            theme.scrollbar_thumb = self.line_strong.into();
            theme.scrollbar_thumb_hover = self.accent.into();
        });
    }
}

pub fn get(name: &str) -> Theme {
    if name == "white" { white() } else { black() }
}

fn black() -> Theme {
    Theme {
        bg: rgb(0x040404),
        bar: rgb(0x080808),
        boxed: rgb(0x0B0B0B),
        hover: rgb(0x0F0F0F),
        selected: rgb(0x141414),
        line: rgb(0x1A1A1A),
        line_strong: rgb(0x242424),
        title: rgb(0xF0F5F2),
        text: rgb(0xC5CAC6),
        muted: rgb(0x9BA09C),
        off: rgb(0x8A8F8B),
        accent: rgb(0xB0B5B0),
        nav_mark: rgb(0x6709E9),
        nav_icon: rgb(0xA98CF5),
        warn: rgb(0xC9A04A),
        ok: rgb(0x5FB324),
        info: rgb(0xB0B5B0),
        away: rgb(0xD8B050),
        danger: rgb(0xB32453),
        danger_hover: rgb(0xC42B5E),
        button: rgb(0xB0B5B0),
        button_text: rgb(0x0B0B0B),
        raised: rgb(0x2D2D2D),
        field: rgb(0x5A5F5B),
        focus: rgb(0xF0F5F2),
        brand_line: rgb(0x6E736F),
        bad: rgb(0xFF4D6D),
        knob: rgb(0xF0F5F2),
        on_danger: rgb(0xF0F5F2),
        stop_hover: rgb(0x8F1D42),
        nav_text: rgb(0x9AABBD),
        own_bubble: rgb(0x2A1B47),
        strip: rgb(0x1A1408),
        logo: "logo.svg",
    }
}

fn white() -> Theme {
    Theme {
        bg: rgb(0xE4E2DC),
        bar: rgb(0xF5F4F2),
        boxed: rgb(0xFFFFFF),
        hover: rgb(0xF0EEEA),
        selected: rgb(0xECEAE6),
        line: rgb(0xE0DDD6),
        line_strong: rgb(0xD8D4CC),
        title: rgb(0x1A1A1A),
        text: rgb(0x3A3A3A),
        muted: rgb(0x595959),
        off: rgb(0x5E5E5E),
        accent: rgb(0x1A1A1A),
        nav_mark: rgb(0x8A8A8A),
        nav_icon: rgb(0x4A9BFF),
        warn: rgb(0x7D5208),
        ok: rgb(0x30650D),
        info: rgb(0x0A6A6F),
        away: rgb(0xA87C00),
        danger: rgb(0xA01F4A),
        danger_hover: rgb(0xB32453),
        button: rgb(0x1A1A1A),
        button_text: rgb(0xFFFFFF),
        raised: rgb(0xC8C4BC),
        field: rgb(0x9C9B99),
        focus: rgb(0x3A3A3A),
        brand_line: rgb(0x8A8A8A),
        bad: rgb(0xA01F4A),
        knob: rgb(0xFFFFFF),
        on_danger: rgb(0xFFFFFF),
        stop_hover: rgb(0x8F1D42),
        nav_text: rgb(0x595959),
        own_bubble: rgb(0xE6DEF5),
        strip: rgb(0xF5F4F2),
        logo: "logo-dark.svg",
    }
}
