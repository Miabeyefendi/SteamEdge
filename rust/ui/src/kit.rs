//! The parts every page is made of, with the sizes of src/main/style/edge.css.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, AvailableSpace, Bounds, Context, Div, Element, ElementId, Entity, Focusable, FontWeight, GlobalElementId, InspectorElementId,
    LayoutId, Pixels, Rgba, ScrollHandle, ShapedLine, SharedString, Size, Stateful, Style, TextAlign, TextStyle, WhiteSpace, Window,
    anchored, deferred, div, point, prelude::*, size, svg,
};
use gpui_component::input::{Input, InputState, Textarea, TextareaState};
use gpui_component::scroll::ScrollableElement;

use crate::shell::Shell;
use crate::theme::Theme;

pub const MONO: &str = "Geist Mono";

thread_local! {
    static ZOOM: Cell<f32> = const { Cell::new(1.0) };
    static TURKISH: Cell<bool> = const { Cell::new(true) };
}

/// The whole page grows and shrinks with the window, as the page zoom of Electron does (fit::zoom).
pub fn set_zoom(zoom: f32) {
    ZOOM.set(zoom);
}

pub fn zoom() -> f32 {
    ZOOM.get()
}

/// A length of the layout. What is measured on the window itself stays gpui::px.
pub fn px(value: f32) -> Pixels {
    gpui::px(value * ZOOM.get())
}

pub fn set_language(code: &str) {
    TURKISH.set(!matches!(code, "en" | "de" | "es" | "ru" | "zh"));
}

pub fn upper(text: &str) -> String {
    if TURKISH.get() { text.replace('i', "İ").to_uppercase() } else { text.to_uppercase() }
}

/// Text with space between its letters, which gpui has no style for. Size, weight and color come from around it.
pub struct Spaced {
    text: SharedString,
    em: f32,
}

/// Capital letters, `em` apart.
pub fn caps(text: impl AsRef<str>, em: f32) -> Spaced {
    Spaced { text: upper(text.as_ref()).into(), em }
}

pub fn spaced(text: impl Into<SharedString>, em: f32) -> Spaced {
    Spaced { text: text.into(), em }
}

/// DirectWrite leaves the letter pairs apart unless it is asked.
pub fn kerning() -> gpui::FontFeatures {
    static KERN: std::sync::LazyLock<std::sync::Arc<Vec<(String, u32)>>> = std::sync::LazyLock::new(|| vec![("kern".into(), 1)].into());
    gpui::FontFeatures(KERN.clone())
}

struct Laid {
    letters: Vec<(Pixels, usize, ShapedLine)>,
    size: Size<Pixels>,
    line: Pixels,
}

fn lay(text: &SharedString, em: f32, style: &TextStyle, width: Option<Pixels>, window: &Window) -> Laid {
    let rem = window.rem_size();
    let font = style.font_size.to_pixels(rem);
    let line = style.line_height_in_pixels(rem);
    let gap = font * em;
    let width = if style.white_space == WhiteSpace::Nowrap { None } else { width };
    let (mut letters, mut x, mut row, mut widest) = (Vec::new(), Pixels::ZERO, 0usize, Pixels::ZERO);
    for word in text.split_inclusive(' ') {
        let shape = |text: String| {
            let run = style.to_run(text.len());
            window.text_system().shape_line(text.into(), font, &[run], None)
        };
        let chars: Vec<char> = word.chars().collect();
        let alone: Vec<ShapedLine> = chars.iter().map(|c| shape(c.to_string())).collect();
        // two letters side by side can stand closer than each on its own
        let shaped: Vec<(ShapedLine, Pixels)> = alone
            .iter()
            .enumerate()
            .map(|(n, letter)| {
                let step = match alone.get(n + 1) {
                    Some(next) => shape(format!("{}{}", chars[n], chars[n + 1])).width - next.width,
                    None => letter.width,
                };
                (letter.clone(), step + gap)
            })
            .collect();
        let visible: Pixels =
            shaped.iter().zip(&chars).filter(|(_, c)| **c != ' ').map(|((_, step), _)| *step).fold(Pixels::ZERO, |a, b| a + b);
        if x > Pixels::ZERO && width.is_some_and(|w| x + visible > w + gpui::px(0.5)) {
            (x, row) = (Pixels::ZERO, row + 1);
        }
        widest = widest.max(x + visible);
        for (letter, step) in shaped {
            letters.push((x, row, letter));
            x += step;
        }
    }
    Laid { letters, size: size(widest, line * (row + 1) as f32), line }
}

impl Element for Spaced {
    type RequestLayoutState = TextStyle;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, TextStyle) {
        let (text, em, style) = (self.text.clone(), self.em, window.text_style());
        let own = style.clone();
        let id = window.request_measured_layout(Style::default(), move |known, room, window, _| {
            let width = known.width.or(match room.width {
                AvailableSpace::Definite(w) => Some(w),
                AvailableSpace::MinContent => Some(Pixels::ZERO),
                AvailableSpace::MaxContent => None,
            });
            lay(&text, em, &style, width, window).size
        });
        (id, own)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut TextStyle,
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut TextStyle,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        // the color of a hover is only known while painting
        let style = window.text_style();
        let laid = lay(&self.text, self.em, &style, Some(bounds.size.width), window);
        let mut ends = Vec::new();
        for (x, row, letter) in &laid.letters {
            ends.resize(row + 1, Pixels::ZERO);
            ends[*row] = *x + letter.width;
        }
        for (x, row, letter) in laid.letters {
            let free = if style.text_align == TextAlign::Center { (bounds.size.width - ends[row]) / 2.0 } else { Pixels::ZERO };
            let at = point(bounds.origin.x + x + free, bounds.origin.y + laid.line * row as f32);
            let _ = letter.paint(at, laid.line, TextAlign::Left, None, window, cx);
        }
    }
}

/// How wide the page is, for the steps of the narrow window rules.
#[derive(Clone, Copy)]
pub struct Room {
    pub w: f32,
    pub h: f32,
    /// The side menu takes its share
    pub page: f32,
    pub compact: bool,
}

impl Room {
    /// Top, right, bottom and left space of the bar with the title of a page.
    pub fn head(self) -> [f32; 4] {
        match (self.w, self.compact) {
            (w, false) if w > 1280.0 => [20.0, 26.0, 16.0, 44.0],
            (w, true) if w > 1280.0 => [12.0, 18.0, 10.0, 30.0],
            (w, false) if w > 1080.0 => [16.0, 20.0, 12.0, 24.0],
            (w, true) if w > 1080.0 => [12.0, 20.0, 10.0, 24.0],
            (_, false) => [12.0, 14.0, 10.0, 16.0],
            (_, true) => [10.0, 14.0, 8.0, 16.0],
        }
    }

    /// The same around a page without such a bar.
    pub fn around(self) -> [f32; 4] {
        match (self.w, self.compact) {
            (w, false) if w > 1280.0 => [24.0, 26.0, 30.0, 44.0],
            (w, true) if w > 1280.0 => [14.0, 18.0, 18.0, 30.0],
            (w, false) if w > 1080.0 => [18.0, 20.0, 22.0, 24.0],
            (w, true) if w > 1080.0 => [14.0, 20.0, 18.0, 24.0],
            (_, false) => [14.0, 14.0, 18.0, 16.0],
            (_, true) => [12.0, 14.0, 14.0, 16.0],
        }
    }

    /// Right and left space of the strip over a list.
    pub fn strip(self) -> [f32; 2] {
        match self.w {
            w if w > 1280.0 => [22.0, 44.0],
            w if w > 1080.0 => [18.0, 24.0],
            _ => [14.0, 16.0],
        }
    }

    /// The space around the rows of a list.
    pub fn list(self) -> [f32; 4] {
        match (self.w, self.compact) {
            (w, false) if w > 1280.0 => [18.0, 22.0, 18.0, 44.0],
            (w, true) if w > 1280.0 => [11.0, 16.0, 11.0, 30.0],
            (w, _) if w > 1080.0 => [14.0, 18.0, 14.0, 24.0],
            (_, false) => [12.0, 14.0, 12.0, 16.0],
            (_, true) => [10.0, 14.0, 10.0, 16.0],
        }
    }

    /// A column of 290, 320 or 280 in the widest window.
    pub fn column(self, full: f32) -> f32 {
        let steps = match full as u32 {
            290 => (230.0, 200.0),
            320 => (250.0, 215.0),
            _ => (224.0, 200.0),
        };
        match self.w {
            w if w > 1280.0 => full,
            w if w > 1080.0 => steps.0,
            _ => steps.1,
        }
    }

    /// The columns go under each other.
    pub fn stacked(self) -> bool {
        self.w <= 940.0
    }

    pub fn narrow(self) -> bool {
        self.w <= 760.0
    }

    pub fn gap(self, full: f32) -> f32 {
        match full as u32 {
            18 if self.compact => 11.0,
            14 if self.compact => 9.0,
            _ => full,
        }
    }
}

pub fn pad<E: Styled>(element: E, [top, right, bottom, left]: [f32; 4]) -> E {
    element.pt(px(top)).pr(px(right)).pb(px(bottom)).pl(px(left))
}

/// A small heading in capitals.
pub fn label(t: Theme, text: impl AsRef<str>, em: f32) -> Div {
    div().text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(t.muted).child(caps(text, em))
}

pub fn title(t: Theme, room: Room, eyebrow: &str, text: String) -> Div {
    div().flex().flex_col().gap(px(6.0)).min_w_0().when(!room.compact && !eyebrow.is_empty(), |d| d.child(label(t, eyebrow, 0.18))).child(
        div()
            .text_size(px(if room.compact { 19.0 } else { 22.0 }))
            .line_height(px(if room.compact { 24.0 } else { 28.0 }))
            .font_weight(FontWeight::BOLD)
            .text_color(t.title)
            .child(spaced(text, -0.015)),
    )
}

/// The bar with the title and what stands at its right end.
pub fn page_bar(t: Theme, room: Room, eyebrow: &str, text: String) -> Div {
    pad(div(), room.head())
        .flex_shrink_0()
        .flex()
        .items_start()
        .justify_between()
        .gap(px(room.gap(20.0)))
        .when(room.narrow(), |d| d.flex_wrap().gap_y(px(10.0)))
        .bg(t.bar)
        .border_b_1()
        .border_color(t.line)
        .child(title(t, room, eyebrow, text))
}

/// The line over a list: what it holds, and its button.
pub fn strip(t: Theme, room: Room, text: impl AsRef<str>) -> Div {
    strip_with(t, room, label(t, text, 0.16))
}

pub fn strip_with(t: Theme, room: Room, first: Div) -> Div {
    let [right, left] = room.strip();
    div()
        .min_h(px(46.0))
        .pr(px(right))
        .pl(px(left))
        .py(px(5.0))
        .flex()
        .flex_wrap()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .gap(px(4.0))
        .border_b_1()
        .border_color(t.line)
        .child(first)
}

/// The column at the right of a page.
pub fn side_column(t: Theme, width: f32) -> Div {
    div().w(px(width)).min_h_0().flex_shrink_0().flex().flex_col().bg(t.bar).border_l_1().border_color(t.line)
}

/// The heading of a box in such a column.
pub fn box_head(t: Theme, text: impl AsRef<str>) -> Div {
    div()
        .min_h(px(44.0))
        .px(px(16.0))
        .py(px(6.0))
        .flex()
        .flex_wrap()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .gap_x(px(10.0))
        .gap_y(px(2.0))
        .border_b_1()
        .border_color(t.line)
        .child(label(t, text, 0.16))
}

/// What a switch is for; the switch itself is added after it.
pub fn option_row(t: Theme, name: String, about: String, size: f32) -> Div {
    div().py(px(14.0)).flex().items_center().justify_between().gap(px(14.0)).text_size(px(12.0)).child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(div().text_size(px(size)).font_weight(FontWeight::SEMIBOLD).text_color(t.title).child(name))
            .when(!about.is_empty(), |d| d.child(div().text_color(t.muted).child(about))),
    )
}

/// One line of a list of which one is picked.
pub fn choice(t: Theme, id: impl Into<ElementId>, text: String, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(36.0))
        .px(px(14.0))
        .flex()
        .flex_shrink_0()
        .items_center()
        .rounded_full()
        .border_1()
        .cursor_pointer()
        .text_size(px(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .map(|d| {
            if on {
                d.bg(t.selected).border_color(t.accent).text_color(t.title)
            } else {
                d.border_color(gpui::transparent_black()).text_color(t.muted).hover(move |s| s.text_color(t.title))
            }
        })
        .child(text)
}

pub fn upright(t: Theme, height: f32) -> Div {
    div().w(gpui::px(1.0)).h(px(height)).flex_shrink_0().bg(t.line)
}

pub fn button(id: impl Into<ElementId>, height: f32, side: f32) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(height))
        .px(px(side))
        .flex_shrink_0()
        .rounded_full()
        .border_1()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .whitespace_nowrap()
        .cursor_pointer()
        .text_size(px(11.0))
}

/// The quiet button: dark with a thin edge.
pub fn plain(t: Theme, id: impl Into<ElementId>, text: impl AsRef<str>) -> Stateful<Div> {
    plain_with(t, id, None, text)
}

pub fn plain_with(t: Theme, id: impl Into<ElementId>, icon: Option<&'static str>, text: impl AsRef<str>) -> Stateful<Div> {
    button(id, 36.0, 16.0)
        .bg(t.bar)
        .border_color(t.raised)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text)
        .hover(move |s| s.border_color(t.brand_line).text_color(t.title))
        .when_some(icon, |d, icon| d.child(svg().path(icon).size(px(14.0)).flex_shrink_0().text_color(t.text)))
        .child(caps(text, 0.1))
}

/// The one inside a panel heading.
pub fn small(t: Theme, id: impl Into<ElementId>, text: impl AsRef<str>) -> Stateful<Div> {
    button(id, 28.0, 12.0)
        .border_color(t.line_strong)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.muted)
        .hover(move |s| s.border_color(t.brand_line).text_color(t.title))
        .child(caps(text, 0.12))
}

/// A small button in plain letters.
pub fn quiet(t: Theme, id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    button(id, 28.0, 12.0)
        .bg(t.bar)
        .border_color(t.raised)
        .text_size(px(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text)
        .hover(move |s| s.border_color(t.brand_line).text_color(t.title))
        .child(text.into())
}

/// The quiet button in red.
pub fn small_danger(t: Theme, id: impl Into<ElementId>, text: impl AsRef<str>) -> Stateful<Div> {
    button(id, 28.0, 12.0)
        .border_color(t.danger)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.bad)
        .hover(move |s| s.bg(t.danger_hover).border_color(t.danger_hover).text_color(t.on_danger))
        .child(caps(text, 0.12))
}

/// A small button in the color of what it does.
pub fn outlined(t: Theme, id: impl Into<ElementId>, text: impl AsRef<str>, color: Rgba) -> Stateful<Div> {
    button(id, 28.0, 12.0)
        .border_color(color)
        .font_weight(FontWeight::BOLD)
        .text_color(color)
        .hover(move |s| s.border_color(t.brand_line).text_color(t.title))
        .child(caps(text, 0.08))
}

/// A color as it looks when the whole thing it is part of fades into the bar behind it. The opacity of an element
/// fades its text and its background one by one, which takes the contrast between the two.
pub fn faded(t: Theme, color: Rgba, part: f32) -> Rgba {
    let mix = |a: f32, b: f32| a * part + b * (1.0 - part);
    Rgba { r: mix(color.r, t.bar.r), g: mix(color.g, t.bar.g), b: mix(color.b, t.bar.b), a: 1.0 }
}

pub fn primary(t: Theme, id: impl Into<ElementId>, text: impl AsRef<str>, on: bool) -> Stateful<Div> {
    let shade = |color| if on { color } else { faded(t, color, 0.4) };
    button(id, 36.0, 20.0)
        .bg(shade(t.button))
        .border_color(shade(t.brand_line))
        .font_weight(FontWeight::BOLD)
        .text_color(shade(t.button_text))
        .map(|d| if on { d.hover(move |s| s.bg(t.focus)) } else { d.cursor_default() })
        .child(caps(text, 0.14))
}

pub fn danger(t: Theme, id: impl Into<ElementId>, text: impl AsRef<str>, on: bool) -> Stateful<Div> {
    let shade = |color| if on { color } else { faded(t, color, 0.4) };
    button(id, 36.0, 20.0)
        .bg(shade(t.danger))
        .border_color(shade(t.danger))
        .font_weight(FontWeight::BOLD)
        .text_color(shade(t.on_danger))
        .map(|d| if on { d.hover(move |s| s.bg(t.stop_hover).border_color(t.stop_hover)) } else { d.cursor_default() })
        .child(caps(text, 0.14))
}

/// The state of something, in its color.
pub fn pill(text: impl AsRef<str>, color: Rgba) -> Div {
    div()
        .h(px(22.0))
        .px(px(10.0))
        .flex()
        .flex_shrink_0()
        .items_center()
        .rounded(px(12.0))
        .border_1()
        .border_color(color)
        .bg(Rgba { a: 0.16, ..color })
        .text_size(px(11.0))
        .font_weight(FontWeight::BOLD)
        .text_color(color)
        .whitespace_nowrap()
        .child(caps(text, 0.12))
}

pub fn panel(t: Theme) -> Div {
    div().rounded(px(12.0)).bg(t.boxed).border_1().border_color(t.line_strong)
}

pub fn panel_head(t: Theme, room: Room, text: impl AsRef<str>) -> Div {
    div()
        .h(px(if room.compact { 40.0 } else { 48.0 }))
        .px(px(18.0))
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .border_b_1()
        .border_color(t.line)
        .child(label(t, text, 0.16))
}

pub fn dot(size: f32, color: Rgba) -> Div {
    div().size(px(size)).rounded_full().flex_shrink_0().bg(color)
}

/// The switch of edge.css (.e-toggle).
pub fn switch(t: Theme, id: impl Into<ElementId>, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(38.0))
        .h(px(22.0))
        .p(px(2.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .rounded_full()
        .border_1()
        .cursor_pointer()
        .border_color(if on { t.accent } else { t.line_strong })
        .bg(if on { t.accent } else { t.selected })
        .when(on, |d| d.justify_end())
        .child(dot(16.0, if on { t.knob } else { t.off }))
}

pub fn progress(t: Theme, height: f32, part: f32, color: Rgba) -> Div {
    div()
        .h(px(height))
        .rounded_full()
        .overflow_hidden()
        .border_1()
        .border_color(t.line)
        .bg(t.bar)
        .child(div().h_full().rounded_full().w(gpui::relative(part.clamp(0.0, 1.0))).bg(color))
}

/// The striped place of a picture that is not there.
pub fn striped(t: Theme, radius: f32) -> Div {
    striped_by(t, radius, 5.0)
}

pub fn striped_by(t: Theme, radius: f32, step: f32) -> Div {
    let lines = div().absolute().inset_0().rounded(px(radius)).bg(gpui::pattern_slash(t.selected, step * zoom(), step * zoom()));
    div().relative().overflow_hidden().rounded(px(radius)).bg(t.hover).border_1().border_color(t.line_strong).child(lines)
}

pub fn field(t: Theme, height: f32, focused: bool) -> Div {
    div()
        .h(px(height))
        .flex()
        .items_center()
        .rounded(px(12.0))
        .bg(t.boxed)
        .border_1()
        .border_color(if focused { t.focus } else { t.field })
        .text_size(px(12.0))
        .text_color(t.title)
}

pub fn text_field(t: Theme, input: &Entity<InputState>, window: &Window, cx: &App) -> Div {
    let focused = input.focus_handle(cx).is_focused(window);
    field(t, 36.0, focused).child(Input::new(input).appearance(false).text_size(px(12.0)).h(px(34.0)).px(px(12.0)))
}

/// The inside of a box of several lines; its frame is drawn around it.
pub fn textarea(input: &Entity<TextareaState>, size: f32) -> Textarea {
    // the component adds its own 10 and 8 around the text
    Textarea::new(input)
        .appearance(false)
        .px(px(12.0) - gpui::px(10.0))
        .py(px(10.0) - gpui::px(8.0))
        .text_size(px(size))
        .line_height(px((size * 1.4).ceil().max(18.0)))
}

/// The same with a magnifying glass.
pub fn search_field(t: Theme, input: &Entity<InputState>, window: &Window, cx: &App) -> Div {
    let focused = input.focus_handle(cx).is_focused(window);
    field(t, 36.0, focused).pl(px(11.0)).child(svg().path("search.svg").size(px(14.0)).flex_shrink_0().text_color(t.text)).child(
        div().flex_1().min_w_0().child(Input::new(input).appearance(false).text_size(px(12.0)).h(px(34.0)).pl(px(10.0)).pr(px(12.0))),
    )
}

/// The box with hours, minutes and seconds.
pub fn clock_field(t: Theme, inputs: [&Entity<InputState>; 3], names: [String; 3], off: bool) -> Div {
    let mut out = panel(t).h(px(48.0)).px(px(12.0)).flex().items_center().justify_center().gap(px(8.0));
    for (at, (input, name)) in inputs.into_iter().zip(names).enumerate() {
        if at > 0 {
            out = out.child(div().font_family(MONO).text_size(px(16.0)).text_color(t.title).child(":"));
        }
        let figures = Input::new(input)
            .appearance(false)
            .disabled(off)
            .h(px(22.0))
            .px(px(0.0))
            .text_align(TextAlign::Center)
            .font_family(MONO)
            .font_weight(FontWeight::BOLD)
            .text_size(px(16.0));
        let name = div()
            .absolute()
            .bottom(px(3.0))
            .left(px(-10.0))
            .right(px(-10.0))
            .flex()
            .justify_center()
            .text_size(px(12.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(t.off)
            .child(spaced(name, 0.1));
        out = out
            .child(div().relative().w(px(34.0)).h_full().child(div().absolute().top(px(2.0)).left_0().w_full().child(figures)).child(name));
    }
    out
}

/// The box of a question over the window: its bar, then what is added.
pub fn modal(t: Theme, width: f32, mark: Rgba, tag: String) -> Div {
    div()
        .occlude()
        .w_full()
        .max_w(px(width))
        .max_h_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(px(12.0))
        .bg(t.boxed)
        .border_1()
        .border_color(t.line_strong)
        .shadow_2xl()
        .child(
            div()
                .h(px(48.0))
                .px(px(18.0))
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(10.0))
                .rounded_t(px(11.0))
                .bg(t.bar)
                .border_b_1()
                .border_color(t.line)
                .child(dot(7.0, mark))
                .child(label(t, tag, 0.16)),
        )
}

pub fn modal_foot(t: Theme) -> Div {
    div()
        .px(px(18.0))
        .py(px(14.0))
        .flex()
        .flex_wrap()
        .flex_shrink_0()
        .items_center()
        .justify_end()
        .gap(px(10.0))
        .rounded_b(px(11.0))
        .bg(t.bar)
        .border_t_1()
        .border_color(t.line)
}

pub fn modal_back(inside: Div) -> Div {
    div()
        .absolute()
        .inset_0()
        .occlude()
        .bg(Rgba { a: 0.72, ..gpui::rgb(0x030305) })
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.0))
        .child(inside)
}

pub fn cancel(t: Theme, id: impl Into<ElementId>, text: impl AsRef<str>) -> Stateful<Div> {
    small(t, id, text).h(px(36.0)).px(px(18.0)).font_weight(FontWeight::BOLD)
}

/// The box of a choice that can be ticked.
pub fn tick(t: Theme, on: bool) -> Div {
    div()
        .size(px(16.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.0))
        .border_1()
        .border_color(if on { t.brand_line } else { t.line_strong })
        .when(on, |d| d.bg(t.button).child(svg().path("check.svg").size(px(10.0)).text_color(t.button_text)))
}

/// A word in a thin frame of its color.
pub fn badge(text: impl AsRef<str>, color: Rgba) -> Div {
    div()
        .flex_shrink_0()
        .px(px(8.0))
        .py(px(2.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(color)
        .text_size(px(11.0))
        .line_height(px(14.0))
        .font_weight(FontWeight::BOLD)
        .text_color(color)
        .whitespace_nowrap()
        .child(caps(text, 0.1))
}

/// The diamond that stands for an achievement, from corner to corner.
pub fn gem(size: f32, color: Rgba) -> gpui::Svg {
    svg().path("diamond.svg").size(px(size)).text_color(color)
}

/// A list with nothing in it, and why.
pub fn empty(t: Theme, title: String, about: String) -> Div {
    panel(t)
        .px(px(22.0))
        .py(px(64.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(10.0))
        .text_center()
        .child(div().text_size(px(14.0)).font_weight(FontWeight::BOLD).text_color(t.text).child(title))
        .child(div().max_w(px(280.0)).text_size(px(12.0)).text_color(t.muted).child(about))
}

/// A box of lines: a name and what sets it.
pub fn rows(t: Theme) -> Div {
    panel(t).px(px(14.0)).py(px(4.0)).flex().flex_col().text_size(px(12.0)).text_color(t.text)
}

pub fn row(t: Theme, space: f32, last: bool) -> Div {
    div().py(px(space)).flex().items_center().justify_between().gap(px(10.0)).when(!last, |d| d.border_b_1().border_color(t.hover))
}

/// Takes something out of a list.
pub fn minus(t: Theme, id: impl Into<ElementId>, bg: Rgba) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(22.0))
        .flex_shrink_0()
        .rounded(px(12.0))
        .border_1()
        .border_color(t.line_strong)
        .bg(bg)
        .flex()
        .items_center()
        .justify_center()
        .font_family(MONO)
        .text_size(px(14.0))
        .line_height(px(14.0))
        .font_weight(FontWeight::BOLD)
        .text_color(t.muted)
        .cursor_pointer()
        .hover(move |s| s.bg(t.stop_hover).border_color(t.stop_hover).text_color(t.on_danger))
        .child("−")
}

/// Marks a game as a favorite.
pub fn star(t: Theme, id: impl Into<ElementId>, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(24.0))
        .h(px(28.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(svg().path(if on { "star-on.svg" } else { "star.svg" }).size(px(14.0)).text_color(if on { t.warn } else { t.off }))
}

/// A value that stands out in a sentence; `marked` draws the sentence.
pub fn mark(color: Rgba, bold: bool, value: &str) -> String {
    marking(color, if bold { 'b' } else { 'n' }, value)
}

/// The same in the letters of the sentence, bold.
pub fn strong(color: Rgba, value: &str) -> String {
    marking(color, 's', value)
}

fn marking(color: Rgba, kind: char, value: &str) -> String {
    let [r, g, b] = [color.r, color.g, color.b].map(|v| char::from_u32(0xE000 + (v * 255.0).round() as u32).unwrap_or(' '));
    format!("\u{1}{kind}{r}{g}{b}{value}\u{2}")
}

/// The value without what `mark` put around it.
pub fn unmarked(value: &str) -> &str {
    match value.strip_suffix('\u{2}') {
        Some(value) => value.char_indices().nth(5).map_or("", |(at, _)| &value[at..]),
        None => value,
    }
}

pub fn marked(text: &str, color: Rgba) -> gpui::StyledText {
    let run = |len, family: &'static str, bold, color: Rgba| gpui::TextRun {
        len,
        font: gpui::Font { weight: if bold { FontWeight::BOLD } else { FontWeight::NORMAL }, features: kerning(), ..gpui::font(family) },
        color: color.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let (mut out, mut runs) = (String::new(), Vec::new());
    for part in text.split_inclusive(['\u{1}', '\u{2}']) {
        let Some(value) = part.strip_suffix('\u{2}') else {
            let plain = part.trim_end_matches('\u{1}');
            if !plain.is_empty() {
                out.push_str(plain);
                runs.push(run(plain.len(), "Geist", false, color));
            }
            continue;
        };
        let mut letters = value.chars();
        let kind = letters.next();
        let mut shade = || letters.next().map_or(0.0, |c| (c as u32).saturating_sub(0xE000) as f32 / 255.0);
        let color = Rgba { r: shade(), g: shade(), b: shade(), a: 1.0 };
        let value = letters.as_str();
        out.push_str(value);
        runs.push(run(value.len(), if kind == Some('s') { "Geist" } else { MONO }, kind != Some('n'), color));
    }
    gpui::StyledText::new(out).with_runs(runs)
}

/// A picture of a game in its striped place.
pub fn cover(t: Theme, id: u64, width: f32, height: f32, radius: f32) -> Div {
    striped(t, radius).w(px(width)).h(px(height)).flex_shrink_0().child(crate::images::game(id).size_full().rounded(px(radius - 1.0)))
}

/// The group of round buttons of which one is picked.
pub fn segment(t: Theme, id: impl Into<ElementId>, text: impl Into<SharedString>, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(28.0))
        .px(px(12.0))
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .cursor_pointer()
        .whitespace_nowrap()
        .text_size(px(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .map(|d| {
            if on {
                d.bg(t.button).border_color(t.brand_line).text_color(t.button_text)
            } else {
                d.border_color(gpui::transparent_black()).text_color(t.muted).hover(move |s| s.text_color(t.title))
            }
        })
        .child(text.into())
}

pub fn segment_icon(t: Theme, id: impl Into<ElementId>, icon: &'static str, on: bool) -> Stateful<Div> {
    let color = if on { t.button_text } else { t.muted };
    segment(t, id, "", on).w(px(32.0)).px(px(0.0)).child(svg().path(icon).size(px(14.0)).text_color(color))
}

pub fn segments(t: Theme) -> Div {
    div().p(px(4.0)).flex().items_center().gap(px(4.0)).rounded(px(12.0)).bg(t.boxed).border_1().border_color(t.line_strong)
}

pub fn scrolls(handle: &ScrollHandle) -> bool {
    handle.max_offset().y > Pixels::ZERO
}

/// Which of `count` rows of one height can be seen in a scrolled column, and the room the others take before and after them.
/// `above` is what stands over the rows in the same column.
pub fn on_screen(handle: &ScrollHandle, above: f32, count: usize, tall: f32, view: f32) -> (std::ops::Range<usize>, f32, f32) {
    let gone = f32::from(-handle.offset().y) / zoom() - above;
    let first = ((gone / tall).floor() as isize - 4).clamp(0, count as isize) as usize;
    let last = (((gone + view) / tall).ceil() as isize + 4).clamp(first as isize, count as isize) as usize;
    (first..last, first as f32 * tall, (count - last) as f32 * tall)
}

/// A column that scrolls, with the scroll bar of the pages.
pub fn scroll(id: impl Into<ElementId>, handle: &ScrollHandle, inside: Div) -> Div {
    div()
        .relative()
        .min_h_0()
        .flex()
        .flex_col()
        // the bar takes its own room, it does not lie on the content
        .when(scrolls(handle), |d| d.pr(gpui::px(12.0)))
        .vertical_scrollbar(handle)
        .child(inside.id(id).size_full().overflow_y_scroll().track_scroll(handle))
}

/// How a select box looks: the color behind it, its height, rounding and side space.
#[derive(Clone, Copy)]
pub struct Look {
    pub bg: Rgba,
    pub height: f32,
    pub radius: f32,
    pub side: f32,
}

impl Look {
    /// On a page
    pub fn open(t: Theme) -> Self {
        Self { bg: t.boxed, height: 36.0, radius: 12.0, side: 12.0 }
    }

    /// In a box of settings
    pub fn inner(t: Theme) -> Self {
        Self { bg: t.bar, ..Self::open(t) }
    }
}

/// A box for a number, its text in the middle.
pub fn number_field(t: Theme, input: &Entity<InputState>, look: Look, size: f32) -> Div {
    field(t, look.height, false).bg(look.bg).rounded(px(look.radius)).child(
        Input::new(input)
            .appearance(false)
            .h(px(look.height - 2.0))
            .px(px(look.side))
            .text_align(TextAlign::Center)
            .font_family(MONO)
            .font_weight(FontWeight::BOLD)
            .text_size(px(size)),
    )
}

/// The box of an explanation (.e-tipbox).
pub struct Tip {
    pub theme: Theme,
    pub text: String,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        div().pt(px(10.0)).pl(px(8.0)).child(
            div()
                .max_w(px(264.0))
                .px(px(11.0))
                .py(px(9.0))
                .rounded(px(12.0))
                .bg(t.boxed)
                .border_1()
                .border_color(t.line_strong)
                .shadow_lg()
                .font_family("Geist")
                .text_size(px(12.0))
                .line_height(gpui::relative(1.5))
                .text_color(t.text)
                .child(self.text.clone()),
        )
    }
}

type Picked = Rc<dyn Fn(&mut Shell, String, &mut Window, &mut Context<Shell>)>;

/// The list that opens under a select box; which one is open belongs to the window.
#[derive(Default)]
pub struct Selects {
    pub open: Option<SharedString>,
    /// The box a press outside its list has just closed: the click that follows must not open it again
    closed: Option<(SharedString, std::time::Instant)>,
    handles: std::cell::RefCell<std::collections::HashMap<SharedString, ScrollHandle>>,
}

impl Selects {
    /// Where a scrolled column stands, by its name.
    pub fn handle(&self, name: impl Into<SharedString>) -> ScrollHandle {
        self.handles.borrow_mut().entry(name.into()).or_default().clone()
    }

    /// Which columns have a scroll bar, as far as they are laid out.
    pub fn bars(&self) -> Vec<SharedString> {
        let handles = self.handles.borrow();
        let mut out: Vec<_> = handles.iter().filter(|(_, h)| h.max_offset().y > Pixels::ZERO).map(|(n, _)| n.clone()).collect();
        out.sort_unstable();
        out
    }
}

impl Shell {
    pub fn select(
        &self,
        name: impl Into<SharedString>,
        look: Look,
        value: &str,
        choices: Vec<(String, String)>,
        cx: &mut Context<Self>,
        picked: impl Fn(&mut Shell, String, &mut Window, &mut Context<Shell>) + 'static,
    ) -> Div {
        let t = self.theme;
        let name: SharedString = name.into();
        let open = self.selects.open.as_ref() == Some(&name);
        let shown = choices.iter().find(|(v, _)| v == value).or(choices.first()).map_or(String::new(), |(_, text)| text.clone());
        let toggle = name.clone();
        let trigger = field(t, look.height, open)
            .id(SharedString::from(format!("select-{name}")))
            .w_full()
            .bg(look.bg)
            .rounded(px(look.radius))
            .px(px(look.side))
            .text_color(t.text)
            .cursor_pointer()
            .child(div().min_w_0().truncate().child(shown))
            .on_click(cx.listener(move |s, _, _, cx| {
                let just = s.selects.closed.take().is_some_and(|(name, at)| name == toggle && at.elapsed().as_millis() < 400);
                s.selects.open = (!just).then(|| toggle.clone());
                cx.notify();
            }));
        let out = div().relative().min_w_0().child(trigger);
        if !open {
            return out;
        }
        let picked: Picked = Rc::new(picked);
        let mut list = div().flex().flex_col().p(px(4.0));
        for (at, (key, text)) in choices.into_iter().enumerate() {
            let (on, picked) = (key == value, picked.clone());
            list = list.child(
                div()
                    .id(at)
                    .px(px(10.0))
                    .py(px(7.0))
                    .flex_shrink_0()
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .text_size(px(12.0))
                    .text_color(if on { t.title } else { t.text })
                    .when(on, |d| d.bg(t.selected).font_weight(FontWeight::SEMIBOLD))
                    .hover(move |s| s.bg(t.selected))
                    .child(text)
                    .on_click(cx.listener(move |s, _, window, cx| {
                        s.selects.open = None;
                        picked(s, key.clone(), window, cx);
                        cx.notify();
                    })),
            );
        }
        let close = name.clone();
        let menu = div()
            .occlude()
            .min_w(px(150.0))
            .mt(px(4.0))
            .rounded(px(12.0))
            .bg(t.boxed)
            .border_1()
            .border_color(t.line_strong)
            .shadow_lg()
            .on_mouse_down_out(cx.listener(move |s, _, _, cx| {
                s.selects.open = None;
                s.selects.closed = Some((close.clone(), std::time::Instant::now()));
                cx.notify();
            }))
            .child(scroll(SharedString::from(format!("list-{name}")), &self.selects.handle(format!("list-{name}")), list).max_h(px(300.0)));
        out.child(deferred(anchored().snap_to_window_with_margin(gpui::px(8.0)).child(menu)).with_priority(2))
    }
}
