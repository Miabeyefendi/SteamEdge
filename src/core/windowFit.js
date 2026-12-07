'use strict';
// Window fit. The layout is built for a window of at least DESIGN (CSS pixels). A smaller window does not squeeze it any further, which
// pushed buttons off the edge: the page is zoomed out as a whole instead, so every control keeps its shape and its proportions.
// MIN_ZOOM is how far that goes; the smallest window the app allows follows from it.
// The panel is drawn for 640 px and wider: between 640 and 900 px the pages stack and wrap by themselves (edge.css, the narrow window rules), so a
// small touch screen or a phone-sized side display gets readable text instead of a page zoomed out to 65 %. FULL is the size of the whole
// two-column layout: a bigger interface scale is only used while the window holds that much at it.
const DESIGN = { dash: { w: 640, h: 560 }, login: { w: 900, h: 640 } };
const FULL = { w: 900, h: 560 };
// A window bigger than a 1440p screen (a 4K screen at 100 % system scaling) grows the page with it, up to 150 %: at 100 % the text was a few
// pixels high there and the rows ran across 3000 px.
const BIG = { w: 2560, h: 1440 };
const MAX_BOOST = 1.5;
// Free resizing keeps the window between 9:21 (upright) and 21:9 (ultrawide); a maximized or full-screen window takes the screen as it is.
const RATIO_MIN = 9 / 21;
const RATIO_MAX = 21 / 9;
// The shapes Settings > General offers (width / height)
const PRESETS = { '16:9': 16 / 9, '16:10': 16 / 10, '4:3': 4 / 3, '1:1': 1, '3:4': 3 / 4, '9:16': 9 / 16 };
const MIN_ZOOM = 0.75;
// The zoom may go a little below MIN_ZOOM: the system lets a frameless window get a few pixels smaller than the minimum we ask for
// (884 x 552 for a 900 x 560 minimum), and the page must still fit there.
const FLOOR_ZOOM = 0.65;

// The smallest window (DIP) for a design size.
function minWindow(design) {
  return { w: Math.ceil(design.w * MIN_ZOOM), h: Math.ceil(design.h * MIN_ZOOM) };
}

// The interface scale the user can pick (percent). 100 is the size the layout was drawn for; a bigger one is only used while the window is
// big enough to hold the design at that size, otherwise the fit below wins.
const SCALES = [80, 90, 100, 110, 125, 150];

// Anything that is not one of the steps (an old or hand-edited settings file) is 100.
function normalizeScale(value) {
  const n = Number(value);
  return SCALES.includes(n) ? n : 100;
}

// The next step up (dir > 0) or down (dir < 0) from the current one; stays at the ends.
function stepScale(current, dir) {
  const i = SCALES.indexOf(normalizeScale(current));
  return SCALES[Math.max(0, Math.min(SCALES.length - 1, i + (dir > 0 ? 1 : -1)))];
}

// The zoom factor for a window whose content area is contentW x contentH (DIP): the wanted scale while the design fits at it, smaller
// below that. It is rounded DOWN to 1/100 so the page is never a pixel narrower than the design (a rounded-up factor cuts the last
// pixels off the right edge).
function fitZoom(contentW, contentH, design, scalePercent) {
  if (!(contentW > 0) || !(contentH > 0)) return 1;
  const boost = Math.min(MAX_BOOST, Math.max(1, Math.min(contentW / BIG.w, contentH / BIG.h)));
  // growing past 1 (a bigger scale, a very big window) only as far as the full layout still fits
  const grow = Math.max(1, Math.min(contentW / FULL.w, contentH / FULL.h));
  const wanted = Math.min((normalizeScale(scalePercent) / 100) * boost, grow, contentW / design.w, contentH / design.h);
  return Math.floor(Math.max(FLOOR_ZOOM, wanted) * 100) / 100;
}

// A size the user is dragging the window to, kept between RATIO_MIN and RATIO_MAX. The side being dragged keeps its new length and the other
// one follows; `edge` is Electron's will-resize edge ('left', 'top', 'bottom-right'...). Within the work area `wa` when one is given.
function clampAspect(w, h, edge, wa) {
  const r = w / h;
  if (!(r > 0) || (r >= RATIO_MIN && r <= RATIO_MAX)) return { w, h };
  const limit = r > RATIO_MAX ? RATIO_MAX : RATIO_MIN;
  const vertical = edge === 'top' || edge === 'bottom';
  let out = vertical ? { w: Math.round(h * limit), h } : { w, h: Math.round(w / limit) };
  if (wa && (out.w > wa.width || out.h > wa.height)) {
    const k = Math.min(wa.width / out.w, wa.height / out.h);
    out = { w: Math.floor(out.w * k), h: Math.floor(out.h * k) };
  }
  return out;
}

// The window for one of the PRESETS: the biggest of that shape that takes up to 90 % of the work area, centred, never under `min`. null for an
// unknown name.
function ratioBounds(name, wa, min) {
  const r = PRESETS[name];
  if (!r || !wa) return null;
  let w = Math.min(wa.width * 0.9, wa.height * 0.9 * r);
  let h = w / r;
  if (min) { if (w < min.w) { w = min.w; h = w / r; } if (h < min.h) { h = min.h; w = h * r; } }
  w = Math.round(Math.min(w, wa.width)); h = Math.round(Math.min(h, wa.height));
  return { x: wa.x + Math.round((wa.width - w) / 2), y: wa.y + Math.round((wa.height - h) / 2), width: w, height: h };
}

module.exports = { DESIGN, FULL, BIG, MAX_BOOST, RATIO_MIN, RATIO_MAX, PRESETS, MIN_ZOOM, FLOOR_ZOOM, SCALES, minWindow, fitZoom, normalizeScale, stepScale, clampAspect, ratioBounds };
