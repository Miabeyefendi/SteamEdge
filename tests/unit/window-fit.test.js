// Window fit: below the size the layout was drawn for, the page is scaled as a whole. These are the numbers behind it.
// Run with `npm test` (tests/run.js).
const path = require('path');
const { DESIGN, MIN_ZOOM, FLOOR_ZOOM, SCALES, RATIO_MIN, RATIO_MAX, minWindow, fitZoom, normalizeScale, stepScale, clampAspect, ratioBounds } = require(path.resolve(__dirname, '..', '..', 'src', 'core', 'windowFit.js'));
let failures = 0;
const check = (name, condition, extra) => { if (!condition) failures++; console.log((condition ? 'PASS ' : 'FAIL ') + name + (extra ? '  ' + extra : '')); };

check('the panel is drawn for 640x560 (it stacks below 900), the login screen for 900x640', DESIGN.dash.w === 640 && DESIGN.dash.h === 560 && DESIGN.login.w === 900 && DESIGN.login.h === 640);
check('the smallest window is three quarters of that: 480x420 and 675x480', JSON.stringify(minWindow(DESIGN.dash)) === '{"w":480,"h":420}' && JSON.stringify(minWindow(DESIGN.login)) === '{"w":675,"h":480}');
check('a window as big as the design, or bigger, is not zoomed', fitZoom(900, 560, DESIGN.dash) === 1 && fitZoom(1716, 1144, DESIGN.dash) === 1 && fitZoom(900, 5000, DESIGN.dash) === 1);
check('the smallest window shows the whole design at 0.75', fitZoom(480, 420, DESIGN.dash) === MIN_ZOOM && fitZoom(675, 480, DESIGN.login) === MIN_ZOOM);
check('a window between 640 and 900 wide is not zoomed, the page stacks instead', fitZoom(720, 700, DESIGN.dash) === 1 && fitZoom(640, 560, DESIGN.dash) === 1);
check('the narrower side decides: 576 wide and 700 high is 0.9', fitZoom(576, 700, DESIGN.dash) === 0.9);
check('and the lower side too: 1200 wide and 448 high is 0.8', fitZoom(1200, 448, DESIGN.dash) === 0.8);
check('the login screen needs more height than the panel', fitZoom(1000, 576, DESIGN.login) === 0.9 && fitZoom(1000, 576, DESIGN.dash) === 1);
check('the factor is cut down to 1/100, never rounded up', fitZoom(800, 500, DESIGN.dash) === 0.89);
check('a few pixels below the minimum (the system allows them) are still covered', fitZoom(659, 412, DESIGN.dash) === 0.73);
check('nothing goes below the floor', fitZoom(100, 100, DESIGN.dash) === FLOOR_ZOOM && FLOOR_ZOOM < MIN_ZOOM);
check('a size that is not there yet changes nothing', fitZoom(0, 0, DESIGN.dash) === 1 && fitZoom(NaN, 300, DESIGN.dash) === 1 && fitZoom(undefined, undefined, DESIGN.dash) === 1);

// The interface scale the user picks: the window zooms the page to it while the design still fits at that size
check('the scale steps are 80 to 150 percent', JSON.stringify(SCALES) === '[80,90,100,110,125,150]');
check('anything that is not a step is 100', normalizeScale(undefined) === 100 && normalizeScale('abc') === 100 && normalizeScale(120) === 100 && normalizeScale('125') === 125 && normalizeScale(150) === 150);
check('a big window shows the page at the chosen scale', fitZoom(1716, 1144, DESIGN.dash, 125) === 1.25 && fitZoom(1716, 1144, DESIGN.dash, 80) === 0.8 && fitZoom(1716, 1144, DESIGN.dash, '110') === 1.1);
check('a window too small for the design at that scale gives way: 1000 x 700 at 150 percent is 1.11', fitZoom(1000, 700, DESIGN.dash, 150) === 1.11);
check('and at the smallest window the scale does not matter', fitZoom(480, 420, DESIGN.dash, 150) === MIN_ZOOM && fitZoom(480, 420, DESIGN.dash, 80) === MIN_ZOOM);
check('a bigger scale never pushes the page under the full two-column layout: 1000 x 700 at 150 is 1.11', fitZoom(1000, 700, DESIGN.dash, 150) === 1.11 && fitZoom(900, 560, DESIGN.dash, 150) === 1);
check('no scale given is 100 percent', fitZoom(1716, 1144, DESIGN.dash) === 1 && fitZoom(800, 500, DESIGN.dash) === 0.89);
// a window bigger than 1440p grows the page with it (4K at 100 percent system scaling)
check('up to 2560 x 1440 nothing grows', fitZoom(2560, 1400, DESIGN.dash) === 1 && fitZoom(1920, 1050, DESIGN.dash) === 1);
check('a 4K window shows the page at about 145 percent, never past 150', fitZoom(3840, 2100, DESIGN.dash) === 1.45 && fitZoom(5120, 2880, DESIGN.dash) === 1.5 && fitZoom(3840, 2100, DESIGN.dash, 80) === 1.16);
// the window shape
check('a shape between 9:21 and 21:9 is left alone', JSON.stringify(clampAspect(1600, 900)) === '{"w":1600,"h":900}' && JSON.stringify(clampAspect(450, 1050)) === '{"w":450,"h":1050}');
check('too wide: dragging a side makes it taller, dragging the top makes it narrower', JSON.stringify(clampAspect(3000, 1000, 'right')) === '{"w":3000,"h":1286}' && JSON.stringify(clampAspect(3000, 1000, 'top')) === '{"w":2333,"h":1000}');
check('too tall: dragging the bottom makes it wider', JSON.stringify(clampAspect(400, 1200, 'bottom')) === '{"w":514,"h":1200}');
check('and it stays inside the screen', (() => { const r = clampAspect(3000, 1000, 'right', { width: 2560, height: 1040 }); return r.w <= 2560 && r.h <= 1040 && Math.abs(r.w / r.h - RATIO_MAX) < 0.01; })());
const wa = { x: 0, y: 0, width: 1920, height: 1040 };
const b169 = ratioBounds('16:9', wa), b916 = ratioBounds('9:16', wa, { w: 480, h: 420 }), b11 = ratioBounds('1:1', wa);
check('16:9 on a 1080p screen is 1664 x 936, centred', b169.width === 1664 && b169.height === 936 && b169.x === 128 && b169.y === 52, JSON.stringify(b169));
check('9:16 is an upright window, never under the minimum width', b916.width === 527 && b916.height === 936, JSON.stringify(b916));
check('1:1 is square, an unknown name is nothing', b11.width === b11.height && ratioBounds('7:3', wa) === null);
check('Ctrl + steps up, Ctrl - steps down, and the ends stay', stepScale(100, 1) === 110 && stepScale(100, -1) === 90 && stepScale(150, 1) === 150 && stepScale(80, -1) === 80 && stepScale(undefined, 1) === 110);
// for every scale and every window the page keeps at least the design size, so nothing is cut at the edge
let worstScaled = Infinity;
for (const sc of SCALES) for (let w = 640; w <= 1800; w += 40) for (let h = 400; h <= 1200; h += 40) {
  const z = fitZoom(w, h, DESIGN.dash, sc);
  if (z < FLOOR_ZOOM + 0.0001) continue;      // below the smallest window the floor decides, not the scale
  worstScaled = Math.min(worstScaled, w / z - DESIGN.dash.w, h / z - DESIGN.dash.h);
}
check('at every scale the page keeps the design size', worstScaled >= -0.5, 'worst ' + worstScaled.toFixed(2));

// For every window the app can end up with (from the minimum, minus the few pixels the system allows, up to well past the design) the page keeps
// at least the design size: nothing is cut at the edge
let worst = Infinity, worstAt = '';
for (const d of [DESIGN.dash, DESIGN.login]) {
  const min = minWindow(d);
  for (let w = min.w - 16; w <= 1100; w += 3) {
    for (let h = min.h - 8; h <= 800; h += 3) {
      const z = fitZoom(w, h, d);
      const room = Math.min(w / z - d.w, h / z - d.h);
      if (room < worst) { worst = room; worstAt = d.w + 'x' + d.h + ' design, window ' + w + 'x' + h + ', zoom ' + z; }
    }
  }
}
check('the page never gets less than the design size, from the minimum up', worst >= -1e-9, 'tightest: ' + worst.toFixed(2) + ' px at ' + worstAt);
process.exit(failures ? 1 : 0);
