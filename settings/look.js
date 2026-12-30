/* Settings page (its scripts share one scope: see base.js): Rings → Look (paintLook): the layouts' drawings, the sphere, motion previews, picking. */
'use strict';

/* Rings → Look: the shown ring's look (rg.look) in the right pane, as the pill editor's inspector (the shelf takes its
   place while it is open): the layout (Circle, Row, Column, Hexagon, Square or Sphere, at any pill count), how it opens and
   closes, the pills' size and the spacing (their glass is Settings → Theme's), its sound and its cursor. The ring on the
   page is the preview. */
const FORMATION_NAMES = { circle: 'Circle', row: 'Row', column: 'Column', hexagon: 'Hexagon', square: 'Square', sphere: 'Sphere' };
let formsPaint = null;   // paintLook's: draws its layout cards again
const LOOK_GROUPS = [['Pills', [['w', 'Width'], ['h', 'Height']]], ['Spacing', [['distance', 'From the centre'], ['gap', 'Between pills']]]];
const GAP_LAYOUTS = ['row', 'column', 'hexagon', 'square'];   // spaced by look.gap (Between pills), not from the centre (ringSpread)
const FIXED_LAYOUTS = ['row', 'column', 'square'];   // can open at a fixed spot (look.position, look.spot), as pure::fixed_spot
const ROUND_LAYOUTS = ['row', 'hexagon', 'square'];   // only for round pills (ringLine, ringGrid): a ring on one is icons only (ringIconsOnly)
const soundName = k => k.charAt(0).toUpperCase() + k.slice(1);
/* Where a layout card draws its shapes ([x, y, half width, half height] round the ring's middle): [scale, dx, dy], as large
   as the art's 144 x 88 (its 160 x 100 viewBox less 8 and 6 at the sides) holds them, their bounds in its middle */
function artCentre(boxes) {
  const l = Math.min(...boxes.map(([x, , w]) => x - w)), r = Math.max(...boxes.map(([x, , w]) => x + w));
  const t = Math.min(...boxes.map(([, y, , h]) => y - h)), b = Math.max(...boxes.map(([, y, , h]) => y + h));
  const k = Math.min(144 / (r - l), 88 / (b - t));
  return [k, -k * (l + r) / 2, -k * (t + b) / 2];
}
/* A formation's art: RING_MAX pills laid out in it whatever the shown ring holds (a grid's ten fill its first ring and
   part of the next), round in an icons-only ring (a row or a grid always: it is only for one) */
function ringArt(L, formation) {
  const rg = curRing(), look = { ...L, formation }, round = ROUND_LAYOUTS.includes(formation) || !!rg.iconsOnly;
  const pw = round ? iconD(look) : look.w, ph = round ? iconD(look) : look.h, n = Math.min(RING_MAX, formCap(formation));
  if (formation === 'sphere') return sphereArt(n);
  const pos = ringLayout(Array(n).fill(pw), look);
  const [k, dx, dy] = artCentre(pos.map(p => [p.x, p.y, pw / 2, ph / 2]));
  const w = pw * k, hh = ph * k;
  return '<svg class="art" viewBox="0 0 160 100" aria-hidden="true">'
    + pos.map(p => `<rect x="${80 + dx + p.x * k - w / 2}" y="${50 + dy + p.y * k - hh / 2}" width="${w}" height="${hh}" rx="${hh / 2}" fill="currentColor" fill-opacity=".14" stroke="currentColor" stroke-opacity=".4" stroke-width="1"/>`).join('') + '</svg>';
}
/* A sphere ring at rest as Rondell draws it (pure.rs make_slots, sphere_assign, disc_pose):
   32 slots spread evenly over a ball turned to leave its middle clear, the ring's n pills on the slots nearest the front
   (spread apart, numbered clockwise from the top) and ghosts on the rest; each disc's centre in radii (y down), the
   affine that lays it on the ball, its opacity, its depth and its pill (-1: a ghost). The Layout card and the ring
   preview (sphereGeom, sphereStage) draw it. */
let sphereMemo = null;
const SPHERE_CAM = 4.2;
const sDot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const sAng = (a, b) => Math.acos(Math.min(1, Math.max(-1, sDot(a, b))));
const sUnit = a => { const l = Math.sqrt(sDot(a, a)) || 1; return [a[0] / l, a[1] / l, a[2] / l]; };
const sAxis = (ax, an) => { const s = Math.sin(an / 2) / Math.sqrt(sDot(ax, ax)); return [Math.cos(an / 2), ax[0] * s, ax[1] * s, ax[2] * s]; };
const sMul = (a, b) => [a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3], a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
  a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1], a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0]];
function sRot([w, x, y, z], v) {
  const t = [2 * (y * v[2] - z * v[1]), 2 * (z * v[0] - x * v[2]), 2 * (x * v[1] - y * v[0])];
  return [v[0] + w * t[0] + (y * t[2] - z * t[1]), v[1] + w * t[1] + (z * t[0] - x * t[2]), v[2] + w * t[2] + (x * t[1] - y * t[0])];
}
const sFib = m => Array.from({ length: m }, (_, i) => { const y = 1 - 2 * (i + 0.5) / m, r = Math.sqrt(Math.max(0, 1 - y * y)), a = i * 2.399963229728653; return [r * Math.cos(a), y, r * Math.sin(a)]; });
function sphereSlots() {
  if (sphereMemo) return sphereMemo;
  let p = sFib(32);
  for (let it = 0; it < 400; it++) {
    p = p.map((a, i) => {
      const f = [0, 0, 0];
      p.forEach((b, j) => { if (i === j) return; const d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]], l = Math.sqrt(sDot(d, d)) || 1e-6; for (let k = 0; k < 3; k++) f[k] += d[k] / (l * l * l); });
      const r = sDot(f, a), g = [f[0] - r * a[0], f[1] - r * a[1], f[2] - r * a[2]];
      return sUnit([a[0] + g[0] * 0.02, a[1] + g[1] * 0.02, a[2] + g[2] * 0.02]);
    });
  }
  let near = 9;
  p.forEach((a, i) => p.forEach((b, j) => { if (j > i) near = Math.min(near, sAng(a, b)); }));
  let best = [0, 0, 1], score = -1e9;
  for (const v of sFib(1500)) {
    let sum = 0, dmin = 9;
    for (const c of p) { const d = sDot(v, c); if (d > 0) sum += d; dmin = Math.min(dmin, Math.acos(Math.min(1, Math.max(-1, d)))); }
    const s = 1.5 * Math.min(dmin, 0.4) + 0.3 * sum / p.length;
    if (s > score) { score = s; best = v; }
  }
  const qy = sAxis([0, 1, 0], -Math.atan2(best[0], best[2])), b2 = sRot(qy, best), base = sMul(sAxis([1, 0, 0], Math.atan2(b2[1], b2[2])), qy);
  const slots = p.map(c => {
    const e = Math.sqrt(c[2] * c[2] + c[0] * c[0]) < 1e-3 ? [1, 0, 0] : sUnit([c[2], 0, -c[0]]);
    return { c, e, n: [c[1] * e[2] - c[2] * e[1], c[2] * e[0] - c[0] * e[2], c[0] * e[1] - c[1] * e[0]], rest: sRot(base, c) };
  });
  return (sphereMemo = { slots, base, radius: near * 0.5 * 0.92 });
}
function sphereRest(n) {
  const { slots, base, radius } = sphereSlots(), chosen = [];
  for (let k = 0; k < Math.min(n, slots.length); k++) {
    let bi = 0, bs = -1e9;
    slots.forEach((s, i) => {
      if (chosen.includes(i)) return;
      const far = chosen.length ? Math.min(...chosen.map(c => sAng(s.rest, slots[c].rest))) : 0, v = -sAng(s.rest, [0, 0, 1]) + 0.9 * Math.min(far, 1.7);
      if (v > bs) { bs = v; bi = i; }
    });
    chosen.push(bi);
  }
  const clock = i => (Math.atan2(slots[i].rest[0], slots[i].rest[1]) + 2 * Math.PI) % (2 * Math.PI);
  chosen.sort((a, b) => clock(a) - clock(b));
  const smooth = (a, b, x) => { const t = Math.min(1, Math.max(0, (x - a) / (b - a))); return t * t * (3 - 2 * t); };
  return slots.map((s, i) => {
    const c = sRot(base, s.c), e = sRot(base, s.e), nn = sRot(base, s.n), pill = chosen.indexOf(i);
    const k = (SPHERE_CAM - 1) / (SPHERE_CAM - c[2]), dk = k / (SPHERE_CAM - c[2]);
    const along = t => [t[0] * k + c[0] * dk * t[2], -(t[1] * k + c[1] * dk * t[2])];
    const [ex, ey] = along(e), [nx, ny] = along(nn), depth = pill >= 0 ? 1 - 0.28 * (1 - smooth(-0.1, 0.5, c[2])) : 1 - 0.65 * (1 - smooth(-0.1, 0.6, c[2]));
    const m = [ex, ey, -nx, -ny], det = Math.abs(m[0] * m[3] - m[1] * m[2]), s2 = m.reduce((a, v) => a + v * v, 0);
    const short = Math.sqrt(Math.max(0, (s2 - Math.sqrt(Math.max(0, s2 * s2 - 4 * det * det))) / 2));
    return { x: c[0] * k, y: -c[1] * k, m, o: smooth(1 / SPHERE_CAM, 1 / SPHERE_CAM + 0.12, c[2]) * depth, z: c[2], pill, r: radius,
      icon: smooth(0.12, 0.4, c[2]), facing: Math.min(Math.sqrt(det), 2 * short) };   // (the icon's opacity and its size: upright, never wider than the disc's short side)
  });
}
/* The Sphere card: the ball at rest, the ring's pills as discs lying on it (rects, as the other cards' pills) over the
   dashed ghosts of the empty slots; culled discs behind the outline aren't drawn */
function sphereArt(n) {
  const ds = sphereRest(n).filter(d => d.o > 0).sort((a, b) => a.z - b.z);
  const [K, dx, dy] = artCentre(ds.map(d => [d.x, d.y, d.r * Math.hypot(d.m[0], d.m[2]), d.r * Math.hypot(d.m[1], d.m[3])])), r = ds[0] ? ds[0].r * K : 0;
  const at = d => `transform="matrix(${d.m.map(v => v.toFixed(3)).join(' ')} ${(80 + dx + d.x * K).toFixed(2)} ${(50 + dy + d.y * K).toFixed(2)})" opacity="${d.o.toFixed(2)}" vector-effect="non-scaling-stroke"`;
  return '<svg class="art" viewBox="0 0 160 100" aria-hidden="true">'
    + ds.filter(d => d.pill < 0).map(d => `<circle r="${r.toFixed(2)}" ${at(d)} fill="currentColor" fill-opacity=".04" stroke="currentColor" stroke-opacity=".28" stroke-width="1" stroke-dasharray="2 2"/>`).join('')
    + ds.filter(d => d.pill >= 0).map(d => `<rect x="${(-r).toFixed(2)}" y="${(-r).toFixed(2)}" width="${(2 * r).toFixed(2)}" height="${(2 * r).toFixed(2)}" rx="${r.toFixed(2)}" ${at(d)} fill="currentColor" fill-opacity=".14" stroke="currentColor" stroke-opacity=".4" stroke-width="1"/>`).join('')
    + '</svg>';
}
/* The ring preview's ball, at the native size (app.rs: pure::SPHERE_R, here SPHERE_PX, a radian at the front plus the distance, discs 2 x the
   slot radius across, an icon SPHERE_ICON of its disc, the hovered disc SPHERE_HOT bigger and its icon SPHERE_HOT_ICON,
   the caption SPHERE_CAP_GAP under the ball's outline, SPHERE_CAP_H tall; settings.css .rpill.disc has the hover's 1.14 and
   1.35 / 1.14 on the icon). The stage fits every disc and the caption; the ball's centre is (STAGE_W / 2, STAGE_CY). */
const SPHERE_PX = 150, SPHERE_LIMB = 0.7844645, SPHERE_ICON = 0.36, SPHERE_HOT = 1.14, SPHERE_CAP_GAP = 20, SPHERE_CAP_H = 40;
function sphereGeom(L, n) {
  const K = SPHERE_PX + L.distance, ds = sphereRest(n).filter(d => d.o > 0).sort((a, b) => a.z - b.z);
  let ex = 0, ey = 0;
  for (const d of ds) {
    const r = d.r * K * SPHERE_HOT;
    ex = Math.max(ex, Math.abs(d.x) * K + r * Math.hypot(d.m[0], d.m[2]));
    ey = Math.max(ey, Math.abs(d.y) * K + r * Math.hypot(d.m[1], d.m[3]));
  }
  const capY = K * SPHERE_LIMB + SPHERE_CAP_GAP + SPHERE_CAP_H / 2, top = Math.ceil(ey) + 12;
  return { K, ds, d: ds.length ? 2 * ds[0].r * K : 0, capY, w: Math.ceil(2 * ex) + 24, h: top + Math.ceil(Math.max(ey, capY + SPHERE_CAP_H / 2)) + 12, cy: top };
}
/* Where the pills of a ring of n sit on the ball (px from its centre), in ring order: the spots a dragged pill lands in */
const sphereSpots = (L, n) => { const K = SPHERE_PX + L.distance; return sphereRest(n).filter(d => d.pill >= 0).sort((a, b) => a.pill - b.pill).map(d => ({ x: d.x * K, y: d.y * K })); };
/* How the ring opens and closes (ringLook.motion): one stage plays the picked style once (open, hold, close) with
   six ring pills (.rpill) named as the ring's own; the chips under it pick the style (hovering or focusing one previews it),
   the Duration slider below sets how long the open takes. The maths is a port of src/pure.rs (ring_open,
   orbit_close, liquid_close, spring, bezier, ring_speed) and app.rs close_ring: the motion's clock is the wall clock ×
   its own open's length / the duration, as in the app. */
const MOTION_NAMES = { today: 'Fade', spring: 'Spring', liquid: 'Liquid', frost: 'Frost', orbit: 'Orbit' };
const M_PW = 124, M_PH = 38, M_SEED = 38, M_N = 6, M_HOLD = 650, M_FADE = 280;   // pill size, a pill's start size, pills, ms held open, ms back to the still frame
const M_PLACES = [[-74, -60], [74, -60], [118, 0], [74, 60], [-74, 60], [-118, 0]];   // clockwise from the top left
const M_NAMES = ['Summarize', 'Translate', 'Search', 'Jev', 'Copy', 'Ask'];   // when the ring has fewer named pills
const M_EASE = [.16, 1, .3, 1], M_FALL = [.5, 0, .75, 0];
const M_STILL_IN = 180, M_STILL_OUT = 160;   // reduced motion's fade (pure::STILL_MS / STILL_OUT; not look.ms)
const mUnit = x => Math.min(1, Math.max(0, x)), mLerp = (a, b, k) => a + (b - a) * k;
function mBezier([x1, y1, x2, y2], x) {
  if (x <= 0) return 0;
  if (x >= 1) return 1;
  const f = (t, a, b) => 3 * a * t * (1 - t) * (1 - t) + 3 * b * t * t * (1 - t) + t * t * t;
  let lo = 0, hi = 1, t = x;
  for (let i = 0; i < 24; i++) { t = (lo + hi) / 2; if (f(t, x1, x2) < x) lo = t; else hi = t; }
  return f(t, y1, y2);
}
function mSpring(t, response, z) {
  if (t <= 0) return 0;
  const w = 2 * Math.PI / response;
  if (z >= 1) return 1 - (1 + w * t) * Math.exp(-w * t);
  const wd = w * Math.sqrt(1 - z * z);
  return 1 - Math.exp(-z * w * t) * (Math.cos(wd * t) + z * w / wd * Math.sin(wd * t));
}
const mSpringLen = (response, z) => Math.ceil(Math.log(500) / (Math.min(z, 1) * 2 * Math.PI / response) / 16) * 16;
const mOrbitW = k => Math.max(M_PW * k, M_PH);
/* Pill `o` (0-5) at `t` ms of the open: offset from its place, size, scale, opacity, where its label is and its alpha, and
   how far Liquid pulls its edge toward the cursor */
function mOpen(m, t, o) {
  const [px, py] = M_PLACES[o], w = M_PW, ht = M_PH, from = k => [-px * (1 - k), -py * (1 - k)];
  // reduced motion (pure::Motion::Still): all at once in place, the glass fading in, the label from 40 ms
  if (m === 'still') return { dx: 0, dy: 0, w, h: ht, scale: 1, opacity: mBezier(M_EASE, mUnit(t / M_STILL_IN)), label: [0, 0, mUnit((t - 40) / 140)], pull: 0 };
  if (m === 'today') {
    const e = mBezier(M_EASE, mUnit(t / 300)), [dx, dy] = from(e), l = t - o * 15;
    return { dx, dy, w: mLerp(M_SEED, w, e), h: mLerp(M_SEED, ht, e), scale: mLerp(.9, 1, e), opacity: mBezier(M_EASE, mUnit(l / 180)), label: [dx, dy, mUnit((l - 40) / 140)], pull: 0 };
  }
  if (m === 'spring') {
    const l = t - o * 20, s = mSpring(l, 380, .6), [dx, dy] = from(s);
    return { dx, dy, w: mLerp(M_SEED, w, s), h: mLerp(M_SEED, ht, s), scale: mLerp(.85, 1, s), opacity: mUnit(l / 120), label: [dx, dy, mUnit((l - 80) / 140)], pull: 0 };
  }
  if (m === 'liquid') {
    const s = mSpring(t, 420, .6), v = (s - mSpring(t - 8, 420, .6)) / 8, [dx, dy] = from(s), k = Math.min(1.1, Math.max(0, s));
    return { dx, dy, w: mLerp(M_SEED, w, k), h: mLerp(M_SEED, ht, k), scale: mLerp(.9, 1, mUnit(s)), opacity: mUnit(t / 60), label: [dx, dy, mUnit((t - 120) / 160)],
      pull: Math.max(-16, Math.min(16, v * Math.hypot(px, py) * 14)) };
  }
  if (m === 'frost') {
    const l = t - o * 25, e = mBezier(M_EASE, mUnit(l / 320));
    return { dx: 0, dy: 0, w, h: ht, scale: .96 + .04 * e, opacity: e, label: [0, 4 * (1 - e), mUnit((l - 80) / 200)], pull: 0 };
  }
  const l = t - o * 20, s = mSpring(l, 420, .65), a = Math.atan2(py, px) - 40 * Math.PI / 180 * (1 - s), rad = Math.hypot(px, py) * (.55 + .45 * s);
  const dx = rad * Math.cos(a) - px, dy = rad * Math.sin(a) - py;
  return { dx, dy, w: mLerp(mOrbitW(70 / 150), w, mUnit(s)), h: ht, scale: 1, opacity: mUnit(l / 150), label: [dx, dy, mUnit((l - 60) / 150)], pull: 0 };
}
const mOpenMs = m => ({ today: Math.max((M_N - 1) * 15 + 180, 300), spring: (M_N - 1) * 20 + mSpringLen(380, .6), liquid: Math.max(mSpringLen(420, .6), 280), frost: (M_N - 1) * 25 + 320, orbit: (M_N - 1) * 20 + mSpringLen(420, .65) }[m]);
/* From the pill at rest */
function mClose(m, t, o) {
  const [px, py] = M_PLACES[o], w = M_PW, ht = M_PH, rest = { dx: 0, dy: 0, w, h: ht, scale: 1, opacity: 1, label: [0, 0, 0], pull: 0 };
  if (m === 'still') return { ...rest, opacity: 1 - mUnit(t / M_STILL_OUT), label: [0, 0, 1 - mUnit(t / M_STILL_OUT)] };
  if (m === 'today') return { ...rest, scale: mLerp(1, .92, mUnit(t / 160)), opacity: 1 - mUnit(t / 160) };
  if (m === 'spring') {
    const l = t - (M_N - 1 - o) * 12, e = mBezier(M_FALL, mUnit(l / 200));
    return { ...rest, dx: -px * e, dy: -py * e, w: mLerp(w, M_SEED, e), h: mLerp(ht, M_SEED, e), scale: mLerp(1, .85, e), opacity: 1 - mUnit((l - 100) / 100) };
  }
  if (m === 'liquid') {
    const e = mBezier(M_FALL, mUnit((t - 120) / 200)), reach = 22 * mBezier(M_EASE, mUnit(t / 120));
    return { ...rest, dx: -px * e, dy: -py * e, w: mLerp(w, M_SEED, e), h: mLerp(ht, M_SEED, e), scale: mLerp(1, .9, e), opacity: 1 - mUnit((t - 260) / 80), pull: Math.min(reach * (1 - e), 16) };
  }
  if (m === 'frost') return { ...rest, scale: mLerp(1, .96, mUnit(t / 200)), opacity: 1 - mUnit(t / 200) };
  const l = t - o * 10, e = mBezier(M_FALL, mUnit(l / 220)), r = Math.hypot(px, py), a = Math.atan2(py, px) + 35 * Math.PI / 180 * e, rad = r * (1 - .35 * e);
  return { ...rest, dx: rad * Math.cos(a) - px, dy: rad * Math.sin(a) - py, w: mLerp(w, mOrbitW(90 / 150), e), opacity: 1 - e };
}
const mCloseMs = m => ({ still: M_STILL_OUT, today: 160, spring: 200 + (M_N - 1) * 12, liquid: 340, frost: 200, orbit: 220 + (M_N - 1) * 10 }[m]);
/* The ring `t` ms (the motion's clock) into its open (ph 0), held open (1) or `t` ms into its close (2), at alpha `a`: each
   ring pill (.rpill in the ring's glass, as the ring above) placed, sized, scaled and faded, its name faded and moved on its own */
function mPose(box, m, ph, t, a) {
  const W = box.clientWidth, H = box.clientHeight, ring = box.firstChild;
  if (!W || !H) return;
  ring.style.transform = `scale(${Math.min(W / 380, H / 180) * .92})`;
  [...ring.children].forEach((el, o) => {
    const [px, py] = M_PLACES[o], f = ph === 0 ? mOpen(m, t, o) : ph === 1 ? mOpen(m, 1e5, o) : mClose(m, t, o), op = f.opacity * a, st = el.style;
    st.opacity = op > .005 ? op : 0;
    if (op <= .005) return;
    // Liquid: the side facing the cursor pulled toward it by f.pull, a stretch that way with the far side kept
    let mx = [f.scale, 0, 0, f.scale], ox = 0, oy = 0;
    if (f.pull) {
      const d = Math.hypot(px, py) || 1, tx = -px / d, ty = -py / d, s = f.pull / f.scale / ((f.w - f.h) * Math.abs(tx) + f.h);
      mx = [f.scale * (1 + s * tx * tx), f.scale * s * tx * ty, f.scale * s * tx * ty, f.scale * (1 + s * ty * ty)];
      ox = tx * f.pull / 2; oy = ty * f.pull / 2;
    }
    st.width = f.w + 'px'; st.height = f.h + 'px';
    st.transform = `translate(${px + f.dx + ox - f.w / 2}px, ${py + f.dy + oy - f.h / 2}px) matrix(${mx.join(', ')}, 0, 0)`;
    // the name where the canvas put it, at the pill's scale, unstretched: the pill's matrix undone
    const lab = el.firstChild.style, det = mx[0] * mx[3] - mx[1] * mx[2], ix = [mx[3] / det, -mx[1] / det, -mx[2] / det, mx[0] / det];
    const lx = f.label[0] - f.dx - ox, ly = f.label[1] - f.dy - oy;
    lab.opacity = Math.min(1, f.label[2] * a / op);
    lab.transform = `matrix(${ix.map(v => v * f.scale).join(', ')}, ${ix[0] * lx + ix[2] * ly}, ${ix[1] * lx + ix[3] * ly})`;
  });
}
/* The stage: the ring and its replay button. It plays the style once (open, hold, close, then back to the ring held
   open with a short fade) when it first comes on screen, on show(m) (a chip picked, hovered or focused), on Replay and
   on play() (the Duration let go); at rest it shows the ring held open and runs no frames. The open takes L.ms (read as
   it starts), the close the same factor of its own length; the hold and the fade are the stage's. Under reduced motion
   (calm()) it plays what the ring does then, whatever the style: a fade in place (Still, not L.ms). #still=1 keeps the
   still frame. rest(m) shows another style held open. Another ring shown in place (lookRest, paintRings) starts at rest:
   a ring switch replays nothing. */
let lookRest = false;
function motionStage(L, rg) {
  const own = rg.pills.filter(p => p.slot && p.label).map(p => trunc(p.label, 14)), labels = [...own, ...M_NAMES.filter(n => !own.includes(n))].slice(0, M_N);
  const cv = h('div.lk-anim', { role: 'img' }, h('div', labels.map(l => h('span.rpill', h('span.rl', l)))));
  const replay = h('button.icon-btn', { type: 'button', 'aria-label': 'Replay', title: 'Replay', onclick: () => play() }, ico('reset', 15));
  const wear = () => ringGlass(cv, false, lookTheme(lookOf(null, curRing().lookId)));   // the ring's look, as the ring above (paintRing)
  wear();
  let m = L.motion, ms = L.ms, t0 = 0, raf = 0, seen = false, shown = lookRest;
  const shape = () => (calm() ? 'still' : m);
  // `E` real ms into the play: [phase, the motion's clock, alpha] (mPose), or null once it's back at rest
  const at = E => {
    const s = shape(), open = s === 'still' ? M_STILL_IN : ms, k = s === 'still' ? 1 : mOpenMs(m) / ms, close = open + M_HOLD, gone = close + mCloseMs(s) / k;
    return E < open ? [0, E * k, 1] : E < close ? [1, 0, 1] : E < gone ? [2, (E - close) * k, 1] : E < gone + M_FADE ? [1, 0, ((E - gone) / M_FADE) ** 2] : null;
  };
  const paint = (f = [1, 0, 1]) => mPose(cv, shape(), ...f);
  const stop = () => { cancelAnimationFrame(raf); raf = 0; };
  const tick = now => {
    raf = 0;
    if (!cv.isConnected) return;   // the pane was repainted
    t0 ||= now;
    const f = at(now - t0);
    paint(f || undefined);
    if (f) raf = requestAnimationFrame(tick);
  };
  const play = () => {
    stop();
    if (!seen || still()) { paint(); return; }
    ms = L.ms; t0 = 0; raf = requestAnimationFrame(tick);
  };
  const name = () => cv.setAttribute('aria-label', `Preview of ${MOTION_NAMES[m]}`);
  replay.disabled = still();
  name();
  new IntersectionObserver(([e]) => {
    seen = e.isIntersecting;
    if (seen && !shown) { shown = true; play(); } else { stop(); paint(); }
  }).observe(cv);
  new ResizeObserver(() => { if (!raf && shown) paint(); }).observe(cv);
  return {
    el: h('div.lk-stage', cv, replay),
    play,
    wear,
    show(next) { if (next === m && raf) return; m = next; name(); play(); },
    rest(next) { if (next === m) return; stop(); m = next; name(); paint(); },
  };
}
/* Picking (the ring's pick, normRingPick): on a sub ring (a folder pill opens it), how it opens from that pill while
   held, Hover (with its Hover time) or Release; on every ring but a sphere (its pick is the front disc), Pick by dragging
   past (with its Distance, the px past a pill's edge); on a sub ring Open beside (its parent) and its ways back: Swipe back, Back arrow, Back from
   the middle. Its show() follows the layout. */
function pickSection(rg) {
  const parent = S.settings.rings.find(g => g !== rg && g.pills.some(p => folderTarget(p) === rg)), P = rg.pick, isSub = !!parent;
  const slider = (key, label, [lo, hi], step, unit, spoken) => {
    const id = nid('f'), out = h('output', { for: id });
    const input = h('input', { id, type: 'range', min: String(lo), max: String(hi), step: String(step), value: P[key], oninput: () => { set(+input.value); touch(); } });
    const set = v => { P[key] = v; input.value = v; out.textContent = v + unit; input.style.setProperty('--fill', ((v - lo) / (hi - lo) * 100) + '%'); input.setAttribute('aria-valuetext', v + ' ' + spoken); };
    if (P[key] >= lo) set(P[key]);
    return Object.assign(h('div.rl-field', h('label', { for: id }, label), h('div.slider-row', input, out)), { set });
  };
  const hoverMs = slider('hoverMs', 'Hover time', PICK_MS, 50, ' ms', 'milliseconds');
  const past = slider('past', 'Distance', PICK_PAST, 5, ' px', 'pixels');
  const show = () => {
    const sphere = rg.look.formation === 'sphere';
    hoverMs.hidden = P.sub !== 'hover'; past.hidden = sphere || !(P.past > 0); drag.hidden = sphere; el.hidden = sphere && !isSub;
    if (isSub) {
      beside.hidden = swipe.hidden = arrow.hidden = sphere || (P.sub !== 'hover' && !(P.past > 0));
      centre.hidden = sphere || P.sub !== 'hover'; // a sphere's middle always goes back (app.rs show_ring)
    }
  };
  const sub = segmented({
    label: 'Sub ring opening', value: P.sub, options: [{ value: 'hover', label: 'Hover' }, { value: 'release', label: 'Release' }],
    onChange: v => { P.sub = v; show(); touch(); },
  });
  const drag = switchRow('Pick by dragging past', null, P.past > 0, v => { if (v) past.set(PICK_PAST_ON); else P.past = 0; show(); touch(); },
    'Runs a pill as soon as the mouse moves past it, with no click.');
  // a sub ring's ways back to its parent: swipe and arrow none on a sphere (it picks by turning) or where the ring is
  // never held (Release, no dragging past), as app.rs show_ring; the middle only with Hover (RingPicker)
  const way = (label, key, help) => switchRow(label, null, P[key], v => { P[key] = v; touch(); }, help);
  // opens beside its parent (dimmed) or in its place: its own beside, else on; never under a sphere parent, where it
  // shows off and can't be touched, its own choice kept for the other layouts (pure::opens_beside); hidden as Swipe back is
  const bySphere = isSub && ringPane(parent).look.formation === 'sphere';
  const beside = isSub && switchRow('Open beside', null, !bySphere && P.beside !== false,
    v => { P.beside = v; touch(); }, "Opens next to the ring it came from, which stays dimmed; off, it takes that ring's place.");
  if (bySphere) beside.querySelector('.switch').disabled = true;
  const swipe = isSub && way('Swipe back', 'backSwipe', 'Moving the mouse back toward the ring this one opened from goes back there.');
  const arrow = isSub && way('Back arrow', 'backArrow', 'Adds a back button on the side of the ring this one opened from.');
  const centre = isSub && way('Back from the middle', 'backCentre', 'Resting in the middle for the hover time goes back to the ring this one opened from (a Sphere always does).');
  const el = h('div', h('h4', 'Picking'), h('div.rl-fields', isSub ? [h('div.lk-row', h('span.sw-text', 'Sub ring opening'), sub), hoverMs] : null, drag, past,
    isSub ? [beside, swipe, arrow, centre] : null));
  show();
  return Object.assign(el, { show });
}
/* Pick on screen…: Rondell shows the ring as edited at its spot to drag (op ringPlace) until Done or Cancel (ringPlaceEnd),
   then answers ringPlaced {spot} or ringPlaceCancelled. PLACE is the one going on: its id, its ring's id, its row and the
   row's repaint (live until Done or Cancel; after Done it waits for the spot). Leaving the row (another pane or page) cancels. */
let PLACE = null, placeSeq = 0;
const placeWatch = new MutationObserver(() => { if (PLACE && PLACE.live && !PLACE.row.isConnected) placeEnd(false); });
const placeKey = e => { if (e.key === 'Escape' && PLACE && PLACE.live) { e.preventDefault(); e.stopPropagation(); placeEnd(false); } };
function placeStart(rg, row, paint) {
  if (PLACE) return;   // a Done still waiting for its spot: a new one would drop that ringPlaced
  PLACE = { id: 'place' + (++placeSeq), ringId: rg.id, row, paint, live: true };
  document.addEventListener('keydown', placeKey, true);
  placeWatch.observe(document.body, { childList: true, subtree: true });
  host.post({ op: 'ringPlace', id: PLACE.id, ring: rg, pills: ringOrder(rg) });
  paint();
}
/* Done (save) or Cancel: the button again at once; a Done's spot comes with ringPlaced */
function placeEnd(save) {
  if (!PLACE || !PLACE.live) return;
  const a = PLACE;
  document.removeEventListener('keydown', placeKey, true);
  placeWatch.disconnect();
  host.post({ op: 'ringPlaceEnd', id: a.id, save });
  if (save) a.live = false; else PLACE = null;
  if (a.row.isConnected) a.paint();
}
function placeDone(m) {
  const a = PLACE;
  if (!a || m.id !== a.id) return;
  if (a.live) { document.removeEventListener('keydown', placeKey, true); placeWatch.disconnect(); }
  PLACE = null;
  const spot = m.op === 'ringPlaced' && normSpot(m.spot);
  const g = ringById(a.ringId);
  if (spot && g && g.look) { g.look.spot = spot; touch(); }
  if (a.row.isConnected) a.paint();
}
function paintLook() {
  const rg = ringPane(curRing()), L = rg.look;
  let forms;
  // every pill in this ring that has an icon shows just the icon (a round pill); right under the layouts, as Row needs it
  const onlyRow = switchRow('Icons only', null, !!rg.iconsOnly, v => {
    undoBreak();
    if (v) rg.iconsOnly = true; else delete rg.iconsOnly;
    touch(); paintRing(); paintForms(); syncRound();
  }, 'Every pill with an icon becomes a round pill showing just its icon.');
  // A row or a grid (only for round pills) and a sphere (discs with just the icon) are always icons only: the switch
  // shows on and can't be touched there; the ring's own choice stays saved and is the switch again on the other layouts
  const syncOnly = () => {
    const sw = onlyRow.querySelector('.switch'), lock = ROUND_LAYOUTS.includes(L.formation) || L.formation === 'sphere';
    sw.disabled = lock; sw.setAttribute('aria-checked', String(lock || !!rg.iconsOnly));
  };
  const paintForms = () => {
    const f = radios({
      label: 'Layout', wrapCls: 'mode-row lk-forms', btnCls: 'mode-card', value: L.formation,
      // (a layout holding fewer than the ring has is off: nothing is dropped to fit it)
      options: FORMATIONS.map(v => ({ value: v, ...(formCap(v) < ringOrder(rg).length ? { disabled: true, title: `Holds up to ${formCap(v)} pills` } : {}), content: [h('b', FORMATION_NAMES[v]), h('span', { html: ringArt(L, v) })] })),
      onChange: v => {
        // (Row, Hexagon or Square make the pills round by themselves, onlyIcon: the ring's Icons only is left as it is)
        // a row or column ignores From the centre: a hidden one left there would become gap on the next load (distanceToGap)
        if (v === 'row' || v === 'column') L.distance = 0;
        L.formation = v; syncOnly(); syncRound(); touch(); paintRing(); showApplies();
      },
    });
    if (forms) forms.replaceWith(f);
    forms = f;
  };
  formsPaint = () => { if (forms && forms.isConnected) paintForms(); };
  const rows = [];
  // A slider's ring follows at most once a frame: the first input of a frame repaints at once, later ones in it once at the
  // next frame; the pills move in place (reflowRing), the stage sized when the slider is let go (change)
  let drawn = false, trail = 0;
  const reflow = (held = false) => { reflowRing(held); if (!held) paintForms(); };   // (the cards' ten pills on let-go: a circle of ten is slow to lay out)
  const reflowSoon = () => {
    if (!drawn) { drawn = true; reflow(true); requestAnimationFrame(() => { drawn = false; }); }
    else if (!trail) trail = requestAnimationFrame(() => { trail = 0; reflow(true); });
  };
  const reflowDone = () => { cancelAnimationFrame(trail); trail = 0; reflow(); };
  // shown: the number the output and aria-valuetext give, when it isn't the value itself (Size shows the circle);
  // limits: [min, max, default, step]
  const field = ([key, label, unit = ' px', spoken = 'pixels', shown = v => v, limits = LOOK_LIMITS[key]]) => {
    const [lo, hi, , step = 1] = limits, id = nid('f');
    const out = h('output', { for: id });
    const input = h('input', { id, type: 'range', min: String(lo), max: String(hi), step: String(step), value: L[key], oninput: () => { set(+input.value); touch(); reflowSoon(); }, onchange: reflowDone });
    const set = v => { L[key] = v; input.value = v; const n = shown(v); out.textContent = n + unit; input.style.setProperty('--fill', ((v - lo) / (hi - lo) * 100) + '%'); input.setAttribute('aria-valuetext', n + ' ' + spoken); };
    set(L[key]);
    rows.push({ key, set });
    return h('div.rl-field', h('label', { for: id }, label), h('div.slider-row', input, out));
  };
  // A switch for a look key (look.magnet …), set again by Reset as the sliders are
  const flags = [];
  const lookSwitch = (key, label, help, then = () => {}) => {
    const row = switchRow(label, null, L[key], v => { L[key] = v; touch(); then(); }, help);
    flags.push(() => row.querySelector('.switch').setAttribute('aria-checked', String(L[key])));
    return row;
  };
  // How the ring opens and closes, and how fast (Rondell draws it; the page's ring doesn't move): the stage plays the style
  // the chips pick, or the one a chip is hovered or focused on
  const stage = motionStage(L, rg);
  const motion = radios({
    label: 'Open/close animation', wrapCls: 'chip-grid lk-motion', btnCls: 'chip', value: L.motion,
    options: MOTIONS.map(v => ({ value: v, content: MOTION_NAMES[v] })),
    onChange: v => { L.motion = v; touch(); stage.show(v); },
  });
  const chipMotion = e => MOTIONS[[...motion.children].indexOf(e.target.closest('button'))];
  motion.addEventListener('pointerover', e => { const v = chipMotion(e); if (v) stage.show(v); });
  motion.addEventListener('focusin', e => { const v = chipMotion(e); if (v && e.target.matches(':focus-visible')) stage.show(v); });
  for (const t of ['pointerleave', 'focusout']) motion.addEventListener(t, () => stage.rest(L.motion));
  // Duration: how long the open takes, in 10s, whatever the style (the app fits each style and pill count to it); the
  // stage plays it once it's let go
  const [slo, shi] = LOOK_LIMITS.ms, sid = nid('f'), sout = h('output', { for: sid });
  const dur = h('input', { id: sid, type: 'range', min: String(slo), max: String(shi), step: '10', value: L.ms, oninput: () => { setDur(+dur.value); touch(); }, onchange: () => stage.play() });
  const setDur = v => { L.ms = v; sout.textContent = v + ' ms'; dur.style.setProperty('--fill', ((v - slo) / (shi - slo) * 100) + '%'); dur.setAttribute('aria-valuetext', v + ' milliseconds'); };
  setDur(L.ms);
  const reset = h('button.btn.ghost.sm', { type: 'button', onclick: () => {
    Object.assign(L, normRingLook({ formation: L.formation, motion: L.motion, ms: L.ms, position: L.position, spot: L.spot }));   // (where it opens isn't look)
    rows.forEach(r => r.set(L[r.key])); flags.forEach(f => f()); between.set(L.middle); touch(); paintRing(); paintForms();
  } }, ico('reset', 14), 'Reset');
  // The ring itself, first (a page header holds only its title): its name, pills from the clipboard, a copy,
  // delete (where its rules are checked is the trigger's pane's Order). A sub ring's look is its parent's (ringPane), but these act on the ring shown
  const own = curRing(), nameId = nid('f'), lookLbl = nid('f');
  const name = h('input.input', { id: nameId, type: 'text', maxlength: '28', value: own.name, autocomplete: 'off',
    onkeydown: e => { if (e.key === 'Enter') name.blur(); },
    onchange: () => { const v = name.value.trim(); if (!v) { name.value = own.name; return; } renameRing(own, v); touch(); paintRings(); } });
  const sbtn = (icon, label, onclick, more = {}) => h('button.btn', { type: 'button', onclick, ...more }, ico(icon, 14), label);   // (30 px, as the Name field and Look beside them)
  const ringRows = h('div.lk-ring',
    h('div.row', h('label', { for: nameId }, 'Name'), h('div.c', name)),
    h('div.row', h('span.lab', 'Add'), h('div.c', sbtn('paste', 'Paste…', () => pasteDialog(own)))),
    h('div.row', h('span.lab', 'Ring'), h('div.c', sbtn('dup', 'Duplicate', () => duplicateRing(own)),
      h('button.btn.danger', { type: 'button', onclick: () => deleteRing(own) }, ico('trash', 14), 'Delete'))),
    h('div.row', h('span.lab', 'Library'), h('div.c', sbtn('library', 'Save to library', () => ringToLibrary(own)))),
    // its named look (Global unless picked), its footer's Edit looks… opens Settings → Theme on it
    h('div.row.lk-look', h('span.lab', { id: lookLbl }, 'Look'), h('div.c', lookPicker({ value: lookOf(null, own.lookId) || 'global', ring: null, labelledby: lookLbl,
      onChange: v => { if (v === 'global') delete own.lookId; else own.lookId = v; touch(); paintRing(); stage.wear(); } }))));
  paintForms(); syncOnly();
  // A sphere opens and closes on its own, its discs' size comes from the distance and its pick is the front disc: the
  // animation, the pills' width and height and Pick by dragging past do nothing there, so they're hidden
  const anim = h('div', h('h4', 'Open/close animation'), stage.el, motion, h('div.rl-fields', h('div.rl-field', h('label', { for: sid }, 'Duration'), h('div.slider-row', dur, sout))));
  const groups = LOOK_GROUPS.map(([title, fields]) => h('div', h('h4', title), h('div.rl-fields', fields.map(field))));
  // How close the circle's actions sit (look.middle, pure.rs Middle), above From the centre; only the circle has a middle
  const between = segmented({
    label: 'Between pills', value: L.middle, options: [{ value: 'snug', label: 'Snug' }, { value: 'medium', label: 'Medium' }, { value: 'roomy', label: 'Roomy' }],
    onChange: v => { L.middle = v; touch(); reflow(); },
  });
  const betweenRow = h('div.lk-row', h('span.sw-text', 'Between pills'), between);
  // a row, a column or a grid has no middle and no centre to push from: its Between pills is the gap's slider instead
  const [distRow, gapRow] = groups[1].querySelector('.rl-fields').children;
  groups[1].querySelector('.rl-fields').prepend(betweenRow);
  // A round pill (ringArt's test) is a circle sized from the height alone (iconD), so one Size slider, showing the
  // circle's diameter, stands in for Width and Height; re-set every row so a value changed in the other mode shows
  const whBox = groups[0].querySelector('.rl-fields'), wh = [...whBox.children];
  const size = field(['h', 'Size', ' px', 'pixels', () => iconD(L)]);
  whBox.prepend(size);
  // A round pill's glass at rest (look.iconBg; off: only its icon until hovered, .ring-stage.bare, app.rs Comp::bare)
  const bg = lookSwitch('iconBg', 'Background', 'Shows the glass behind each round pill, not only while the pointer is on it.', paintRing);
  // and its name in a tag beside it while hovered (look.hoverName; pills.js nameTag, app.rs name_tag)
  const names = lookSwitch('hoverName', 'Show name on hover', "Shows a round pill's name beside it while the pointer is on it.", paintRing);
  const syncRound = () => {
    const round = ROUND_LAYOUTS.includes(L.formation) || !!rg.iconsOnly;
    wh.forEach(f => { f.hidden = round; }); size.hidden = bg.hidden = names.hidden = !round;
    rows.forEach(r => r.set(L[r.key]));
  };
  syncRound();
  // The hovered action's border (look.hoverEdge, 1 px as at rest by default; app.rs Comp::edge_width), then the
  // hovered action leaning toward the pointer and stretching after it, a named pill (look.magnet) and a round one
  // (look.magnetIcons) each by its own switch (pills.js elastic, app.rs elastic_tick)
  whBox.append(field(['hoverEdge', 'Hover border', ' px', 'pixels', v => v, HOVER_EDGE]), bg, names,
    lookSwitch('magnet', 'Magnetic pills', 'A pill with a name leans toward the pointer and stretches after it.'),
    lookSwitch('magnetIcons', 'Magnetic icons', 'A round icon-only pill leans toward the pointer and stretches after it.'));
  const pick = pickSection(rg);
  // Where it opens: at the cursor or, for a Row, Column or Square, at its spot (look.position, look.spot; no spot yet
  // is the screen's middle), picked by showing the ring there (PLACE). Other layouts keep both saved, unused.
  const posRow = h('div.lk-row', h('span.sw-text', 'Position'), segmented({
    label: 'Position', value: L.position === 'fixed' ? 'fixed' : 'cursor', options: [{ value: 'cursor', label: 'Cursor' }, { value: 'fixed', label: 'Fixed' }],
    onChange: v => { if (v === 'fixed') L.position = 'fixed'; else delete L.position; touch(); showApplies(); },
  }));
  const spotRow = h('div.lk-row.lk-spot');
  const paintSpot = () => {
    const had = spotRow.contains(document.activeElement), placing = PLACE && PLACE.live && PLACE.ringId === rg.id;
    const first = placing ? h('button.btn.primary', { type: 'button', onclick: () => placeEnd(true) }, 'Done')
      : h('button.btn', { type: 'button', onclick: () => placeStart(rg, spotRow, paintSpot) }, 'Pick on screen…');
    setKids(spotRow, h('span.sw-text'), placing ? [h('button.btn', { type: 'button', onclick: () => placeEnd(false) }, 'Cancel'), first] : first);
    if (placing || had) first.focus();   // Enter = Done while placing; back on the button after
  };
  if (PLACE && PLACE.ringId === rg.id) Object.assign(PLACE, { row: spotRow, paint: paintSpot });   // (a repaint while placing keeps it)
  paintSpot();
  const showApplies = () => {
    anim.hidden = groups[0].hidden = L.formation === 'sphere'; betweenRow.hidden = L.formation !== 'circle';
    distRow.hidden = GAP_LAYOUTS.includes(L.formation); gapRow.hidden = !distRow.hidden; pick.show();
    posRow.hidden = !FIXED_LAYOUTS.includes(L.formation); spotRow.hidden = posRow.hidden || L.position !== 'fixed';
    if (spotRow.hidden && PLACE && PLACE.ringId === rg.id) placeEnd(false);
  };
  showApplies();
  // Sound: the one the hover makes and its volume; then the open and choose sounds at that volume, each played once as
  // it's turned on (as the play button does)
  const sound = soundPicker(rg.sound, 'Sound');
  const eventRow = (k, label, help) => switchRow(label, null, rg.sound[k], v => {
    rg.sound[k] = v; touch();
    if (v) host.post({ op: 'soundPlay', sound: k, volume: rg.sound.volume });
  }, help);
  setKids(shelfHost,
    paneTabs(),
    h('div.lk',
      ringRows,
      forms, onlyRow, posRow, spotRow,
      anim,
      groups,
      pick,
      // (the chips, then Volume and the switches as one run of rows, a hairline between each)
      h('div', h('h4', 'Sound'), sound[0], h('div.rl-fields', sound[1],
        eventRow('open', 'On open', 'Plays a short sound as this ring opens, at the volume above.'),
        eventRow('choose', 'On choose', 'Plays a short sound as you choose a pill in this ring, at the volume above.'))),
      h('div', h('h4', 'Cursor'), switchRow('Hide while a ring is open', null, rg.hideCursor, v => { rg.hideCursor = v; touch(); },
        'Hides the mouse pointer while this ring is on screen.')),
      h('div.lk-foot', reset)));
}
