//! Window sizes and the zoom of the page: the rules of src/core/windowFit.js.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The size the panel and the sign-in page are drawn for. A smaller window zooms the page out instead of squeezing it.
pub const PANEL: Size = Size { w: 640.0, h: 560.0 };
pub const LOGIN: Size = Size { w: 900.0, h: 640.0 };
/// The first start.
pub const FIRST: Size = Size { w: 910.0, h: 1010.0 };

const FULL: Size = Size { w: 900.0, h: 560.0 };
const BIG: Size = Size { w: 2560.0, h: 1440.0 };
const MAX_BOOST: f64 = 1.5;
const MIN_ZOOM: f64 = 0.75;
const FLOOR_ZOOM: f64 = 0.65;
const RATIO_MIN: f64 = 9.0 / 21.0;
const RATIO_MAX: f64 = 21.0 / 9.0;
const SCALES: [i64; 6] = [80, 90, 100, 110, 125, 150];

pub fn min_window(design: Size) -> Size {
    Size { w: (design.w * MIN_ZOOM).ceil(), h: (design.h * MIN_ZOOM).ceil() }
}

/// A scale that is not one of the steps counts as 100.
pub fn normalize_scale(value: i64) -> i64 {
    if SCALES.contains(&value) { value } else { 100 }
}

/// The next step up or down; stays at the ends.
pub fn step_scale(current: i64, up: bool) -> i64 {
    let at = SCALES.iter().position(|s| *s == normalize_scale(current)).unwrap_or(2);
    SCALES[if up { (at + 1).min(SCALES.len() - 1) } else { at.saturating_sub(1) }]
}

pub fn zoom(content: Size, design: Size, scale: i64) -> f64 {
    if content.w <= 0.0 || content.h <= 0.0 {
        return 1.0;
    }
    let boost = (content.w / BIG.w).min(content.h / BIG.h).clamp(1.0, MAX_BOOST);
    let grow = (content.w / FULL.w).min(content.h / FULL.h).max(1.0);
    let wanted = (normalize_scale(scale) as f64 / 100.0 * boost).min(grow).min(content.w / design.w).min(content.h / design.h);
    (wanted.max(FLOOR_ZOOM) * 100.0).floor() / 100.0
}

/// A size brought between 9:21 and 21:9. The width stays, or the height with `keep_height`.
pub fn shape(w: f64, h: f64, keep_height: bool) -> Size {
    let ratio = w / h;
    if !ratio.is_finite() || ratio <= 0.0 || (RATIO_MIN..=RATIO_MAX).contains(&ratio) {
        return Size { w, h };
    }
    let limit = ratio.clamp(RATIO_MIN, RATIO_MAX);
    if keep_height { Size { w: (h * limit).round(), h } } else { Size { w, h: (w / limit).round() } }
}

// The same inside a work area
fn clamp_aspect(w: f64, h: f64, area: Rect) -> Size {
    let out = shape(w, h, false);
    if out == (Size { w, h }) || (out.w <= area.width && out.h <= area.height) {
        return out;
    }
    let k = (area.width / out.w).min(area.height / out.h);
    Size { w: (out.w * k).floor(), h: (out.h * k).floor() }
}

/// The biggest window of a shape from Settings > General that takes up to 90 % of the work area.
pub fn ratio_bounds(name: &str, area: Rect, min: Size) -> Option<Rect> {
    let r = match name {
        "16:9" => 16.0 / 9.0,
        "16:10" => 16.0 / 10.0,
        "4:3" => 4.0 / 3.0,
        "1:1" => 1.0,
        "3:4" => 3.0 / 4.0,
        "9:16" => 9.0 / 16.0,
        _ => return None,
    };
    let mut w = (area.width * 0.9).min(area.height * 0.9 * r);
    let mut h = w / r;
    if w < min.w {
        w = min.w;
        h = w / r;
    }
    if h < min.h {
        h = min.h;
        w = h * r;
    }
    Some(centered(w.min(area.width).round(), h.min(area.height).round(), area))
}

pub fn centered(width: f64, height: f64, area: Rect) -> Rect {
    Rect { x: area.x + ((area.width - width) / 2.0).round(), y: area.y + ((area.height - height) / 2.0).round(), width, height }
}

pub fn first_bounds(area: Rect) -> Rect {
    centered(FIRST.w.min(area.width - 24.0), FIRST.h.min(area.height - 24.0), area)
}

/// A saved place fitted to the work area it is on; `None` when too little of it would be visible there.
pub fn restored(want: Rect, area: Rect) -> Option<Rect> {
    let overlap = |a: f64, a_len: f64, b: f64, b_len: f64| (a + a_len).min(b + b_len) - a.max(b);
    if overlap(want.x, want.width, area.x, area.width) < 200.0 || overlap(want.y, want.height, area.y, area.height) < 120.0 {
        return None;
    }
    let min = min_window(PANEL);
    let shaped = clamp_aspect(want.width, want.height, area);
    let width = shaped.w.min(area.width).max(min.w.min(area.width));
    let height = shaped.h.min(area.height).max(min.h.min(area.height));
    Some(Rect {
        x: want.x.max(area.x).min(area.x + area.width - width),
        y: want.y.max(area.y).min(area.y + area.height - height),
        width,
        height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HD: Rect = Rect { x: 0.0, y: 0.0, width: 1920.0, height: 1040.0 };

    // The expected numbers come from src/core/windowFit.js
    #[test]
    fn same_numbers_as_the_electron_version() {
        let z = |w, h, s| zoom(Size { w, h }, PANEL, s);
        assert_eq!(z(910.0, 1010.0, 100), 1.0);
        assert_eq!(z(480.0, 420.0, 100), 0.75);
        assert_eq!(z(1920.0, 1040.0, 150), 1.5);
        assert_eq!(z(3840.0, 2160.0, 100), 1.5);
        assert_eq!(z(910.0, 1010.0, 150), 1.01);
        assert_eq!(z(910.0, 1010.0, 33), 1.0);
        assert_eq!(min_window(PANEL), Size { w: 480.0, h: 420.0 });
        assert_eq!(ratio_bounds("16:9", HD, min_window(PANEL)), Some(Rect { x: 128.0, y: 52.0, width: 1664.0, height: 936.0 }));
        assert_eq!(ratio_bounds("2:1", HD, min_window(PANEL)), None);
    }

    #[test]
    fn shapes() {
        assert_eq!(shape(1000.0, 800.0, false), Size { w: 1000.0, h: 800.0 });
        assert_eq!(shape(2100.0, 500.0, false), Size { w: 2100.0, h: 900.0 });
        assert_eq!(shape(2100.0, 450.0, true), Size { w: 1050.0, h: 450.0 });
        assert_eq!(shape(480.0, 2100.0, true), Size { w: 900.0, h: 2100.0 });
    }

    #[test]
    fn scale_steps() {
        assert_eq!((step_scale(100, true), step_scale(150, true), step_scale(80, false), step_scale(7, false)), (110, 150, 80, 90));
    }

    #[test]
    fn a_saved_place() {
        let r = |x, y, width, height| Rect { x, y, width, height };
        assert_eq!(restored(r(100.0, 50.0, 900.0, 700.0), HD), Some(r(100.0, 50.0, 900.0, 700.0)));
        assert_eq!(restored(r(1500.0, 50.0, 900.0, 700.0), HD), Some(r(1020.0, 50.0, 900.0, 700.0)));
        assert_eq!(restored(r(5000.0, 50.0, 900.0, 700.0), HD), None, "its screen is gone");
    }
}
