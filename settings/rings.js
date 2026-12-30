/* Settings page (its scripts share one scope: see base.js): normalizing ring looks and themes (normRingLook, THEMES), the stage, the Rings page: ring layout, menus, When rules, adding and removing rings. */
'use strict';

/* The ring's look (settings ringLook): the formation (at any pill count), how it opens and closes (motion) and how long
   the open takes (ms, whatever the motion; the default is Spring's own for 6 pills), the pill size, the gap, the
   distance from the centre, how big the circle's middle is (middle), the hover's feel (magnet, magnetIcons) and border (hoverEdge)
   and an icon-only pill's glass (iconBg) and name tag (hoverName). Same limits as src/pure.rs RingLook::parse, Middle::parse,
   Motion::parse, ring_speed and hover_edge. The pills' glass is the theme's (THEMES). */
const FORMATIONS = ['circle', 'row', 'column', 'hexagon', 'square', 'sphere'];   // older files' "classic" (Close in), "rows" and "diamond" become the circle
const MOTIONS = ['today', 'spring', 'liquid', 'frost', 'orbit'];   // how a ring opens and closes; none = spring
const MIDDLES = ['roomy', 'medium', 'snug'];   // pure.rs Middle; anything else is roomy
const LOOK_LIMITS = { w: [100, 220, 150], h: [30, 56, 40], gap: [4, 40, 12], distance: [0, 120, 0], ms: [100, 1500, 740] };
const HOVER_EDGE = [1, 4, 1, 0.5];   // look.hoverEdge: the hovered pill's border, px in halves (pure.rs hover_edge)
/* A whole number in [lo, hi], else def */
const pickNum = (v, lo, hi, def) => (Number.isFinite(+v) && v !== '' && v != null ? Math.min(hi, Math.max(lo, Math.round(+v))) : def);
function normRingLook(l) {
  l = l && typeof l === 'object' ? l : {};
  const o = { formation: FORMATIONS.includes(l.formation) ? l.formation : 'circle', motion: MOTIONS.includes(l.motion) ? l.motion : 'spring' };
  // an older look's speed (% of the motion's pace): its 6-pill open at that pace, in 10s (pure.rs speed_ms); it wins
  // over an ms, which only the globals' (merged under a ring's look, normRing) can have
  if (l.speed != null) l = { ...l, ms: Math.round(mOpenMs(o.motion) * 100 / pickNum(l.speed, 50, 200, 100) / 10) * 10 };
  for (const [k, [lo, hi, def]] of Object.entries(LOOK_LIMITS)) o[k] = pickNum(l[k], lo, hi, def);
  o.middle = MIDDLES.includes(l.middle) ? l.middle : 'roomy';
  o.magnet = l.magnet !== false;   // Magnetic pills (elastic, app.rs elastic_tick): only false turns it off (store.rs ring_hover)
  o.iconBg = l.iconBg !== false;   // an icon-only pill's glass at rest (.ring-stage.bare, app.rs Comp::bare): likewise
  o.hoverName = l.hoverName !== false;   // a hovered icon-only pill's name tag (pills.js nameTag, app.rs name_tag): likewise
  o.magnetIcons = l.magnetIcons === true;   // Magnetic icons, an icon-only pill's elastic hover: on only when true
  // (a number only, as store.rs ring_hover reads it)
  const [elo, ehi, edef] = HOVER_EDGE;
  o.hoverEdge = typeof l.hoverEdge === 'number' && Number.isFinite(l.hoverEdge) ? Math.min(ehi, Math.max(elo, Math.round(l.hoverEdge * 2) / 2)) : edef;
  // where a Row, Column or Square opens (store.rs ring_spot): at its spot only when exactly "fixed" (Cursor: absent),
  // the spot kept on its own so going back to Fixed finds it again
  if (l.position === 'fixed') o.position = 'fixed';
  const spot = normSpot(l.spot);
  if (spot) o.spot = spot;
  return o;
}
/* A ring's spot on the screen: {x, y} each 0–1 to 4 decimals, or null unless an object with two finite numbers */
const normSpot = sp => {
  const r = v => Math.round(Math.min(1, Math.max(0, v)) * 1e4) / 1e4;
  return sp && typeof sp === 'object' && Number.isFinite(sp.x) && Number.isFinite(sp.y) ? { x: r(sp.x), y: r(sp.y) } : null;
};
/* Each ring has its own look, sound and cursor (rg.look, rg.sound, rg.hideCursor). A file from before has them once for
   every ring (settings ringLook, ringSound, hideCursor): until the ring has its own, that is what it shows, and the pane
   copies it into the ring (ringPane) so an edit lands on that ring alone. */
const ringLook = () => { const g = S.settings && curRing(); return (g && g.look) || (S.settings && S.settings.ringLook) || normRingLook(); };
function ringPane(rg) {
  rg.look ||= clone(ringLook());
  rg.sound ||= clone(S.settings.ringSound);
  if (rg.hideCursor == null) rg.hideCursor = !!S.settings.hideCursor;
  rg.pick ||= clone(S.settings.ringPick);
  return rg;
}
/* The ring's hover sound (settings ringSound): Off or one of sounds (pure::RING_SOUNDS, in its order), at one
   volume for every sound, 0–100 % (store.rs normalize does the same); d: the defaults' */
const RING_SOUNDS = ['tock', 'click', 'klonk', 'clink', 'tick', 'deep'];
function normRingSound(r, d) {
  r = r && typeof r === 'object' ? r : {};
  d = d && typeof d === 'object' ? d : {};
  const ok = x => x === 'off' || RING_SOUNDS.includes(x);
  return { sound: ok(r.sound) ? r.sound : ok(d.sound) ? d.sound : 'off', volume: pickNum(r.volume, 0, 100, pickNum(d.volume, 0, 100, 50)) };
}
/* A ring sound's open and choose switches (sound.rs plays them at its volume): each r's boolean, else d's, else off
   (store.rs ring_events does the same) */
const soundEvents = (r, d) => Object.fromEntries(['open', 'choose'].map(k => [k, typeof (r && r[k]) === 'boolean' ? r[k] : !!d && d[k] === true]));
/* How a held ring picks (settings ringPick; store.rs normalize and pure::RingPick read it the same way): its folder pills
   open their sub ring once the hover rests on one hoverMs (sub 'hover'), or only on release; past: dragging that far past
   a pill picks it (0 = off). Held as a sub ring, its ways back to the ring it came from: backSwipe moving the mouse
   back that way (pure::swipe_way), backArrow a back pill toward it (back_slot), backCentre resting in the
   middle. What's missing or not valid is d's, field by field; an older back: false (its way-back slot off) is
   backSwipe off, and back goes. beside (a sub ring opens beside its parent, which stays dimmed; false: in its place) is
   kept only as the ring's own boolean, never d's: absent, on; never under a sphere parent (pure::opens_beside). */
const PICK_SUBS = ['hover', 'release'];
const PICK_MS = [100, 1500], PICK_PAST = [10, 150], PICK_PAST_ON = 40;
function normRingPick(r, d) {
  r = r && typeof r === 'object' ? r : {};
  d = d && typeof d === 'object' ? d : {};
  const num = v => (Number.isFinite(+v) && v !== '' && v != null ? +v : null);
  const ms = v => (num(v) == null ? null : Math.min(PICK_MS[1], Math.max(PICK_MS[0], Math.round(num(v) / 50) * 50)));
  const past = v => (num(v) == null ? null : Math.round(num(v)) <= 0 ? 0 : Math.min(PICK_PAST[1], Math.max(PICK_PAST[0], Math.round(num(v)))));
  const flag = v => (typeof v === 'boolean' ? v : null);
  return {
    sub: PICK_SUBS.includes(r.sub) ? r.sub : PICK_SUBS.includes(d.sub) ? d.sub : 'hover',
    hoverMs: ms(r.hoverMs) ?? ms(d.hoverMs) ?? 300,
    past: past(r.past) ?? past(d.past) ?? 0,
    backSwipe: flag(r.backSwipe) ?? (r.back === false ? false : null) ?? flag(d.backSwipe) ?? true,
    backArrow: flag(r.backArrow) ?? flag(d.backArrow) ?? false,
    backCentre: flag(r.backCentre) ?? flag(d.backCentre) ?? false,
    ...(flag(r.beside) == null ? {} : { beside: r.beside }),
  };
}
/* A mouse gesture (docs/hotkeys-and-gestures.md; settings gesture, a ring's gesture): points [x, y] whole numbers in 0–1000 (the
   recorder saves 64), ms the recording took (150–4000, 0 with no points), margin the stray allowed in % of the drawing's
   larger side (5–40), timeMargin how much faster or slower a stroke may be (10–100 %: ms / (1 + t) to ms × (1 + t)),
   size the drawing's larger side over its monitor's height (0–1; 0 = not recorded), useSize whether a stroke must be that
   size within sizeMargin (10–100 %). An older gesture gets timeMargin 60 and Size off, so it matches as it did
   (pure::GESTURE_TIME, GESTURE_SIZE). Under 2 valid points there is no gesture: points [] and ms 0 (a ring then drops it). */
const GESTURE_MARGIN = [5, 40, 20], GESTURE_MS = [150, 4000], GESTURE_TIME = [10, 100, 60], GESTURE_SIZE = [10, 100, 50];
function normGesture(g) {
  g = g && typeof g === 'object' ? g : {};
  const pts = (Array.isArray(g.points) ? g.points : []).filter(q => Array.isArray(q) && [q[0], q[1]].every(v => typeof v === 'number' && Number.isFinite(v)))
    .map(q => [pickNum(q[0], 0, 1000, 0), pickNum(q[1], 0, 1000, 0)]);
  const [mlo, mhi, mdef] = GESTURE_MARGIN, ok = pts.length >= 2;
  const size = ok && Number.isFinite(+g.size) && g.size !== '' && g.size != null ? Math.round(Math.min(1, Math.max(0, +g.size)) * 1000) / 1000 : 0;
  return { points: ok ? pts : [], ms: ok ? pickNum(g.ms, GESTURE_MS[0], GESTURE_MS[1], 1000) : 0, margin: pickNum(g.margin, mlo, mhi, mdef),
    timeMargin: pickNum(g.timeMargin, ...GESTURE_TIME), size, useSize: g.useSize === true && size > 0, sizeMargin: pickNum(g.sizeMargin, ...GESTURE_SIZE) };
}
/* How a sub ring opens from its folder pill (pick.sub, hoverMs) is the sub ring's own; it used to be the pick of the ring
   the folder sits in. A sub ring still at the template's takes the first such ring's that isn't, and a ring no folder
   opens goes back to the template's (nothing reads them there now), so a later edit back to the template sticks
   (store.rs sub_picks_from_parents does the same). */
function subPicksFromParents(rings, t) {
  const way = p => p.sub + ' ' + p.hoverMs, tw = way(t), was = rings.map(g => way(g.pick));
  const folders = rings.map((g, i) => g.pills.flatMap(p => (p.steps.length === 1 && p.steps[0].type === 'ring' ? [rings.findIndex(r => r.id === p.steps[0].ring)] : []))
    .filter(j => j >= 0 && j !== i));
  const took = new Set();
  rings.forEach((g, i) => {
    if (was[i] === tw) return;
    for (const j of folders[i]) if (!took.has(j) && was[j] === tw) { took.add(j); rings[j].pick.sub = g.pick.sub; rings[j].pick.hoverMs = g.pick.hoverMs; }
  });
  rings.forEach((g, i) => { if (folders[i].length && !folders.some(js => js.includes(i))) { g.pick.sub = t.sub; g.pick.hoverMs = t.hoverMs; } });
}

/* The theme (settings theme): the glass every floating surface wears, Clear (the default),
   Acrylic, Liquid glass or Flat, each with values of its own: [key, label, min, max, unit, default], as
   src/pure.rs THEMES. Pill: ring pills and the status pill; panel:
   the prompt bar, Find files, the answer panel and Settings. Liquid glass's Bend and Bend width (THEME_LATER) are kept,
   but the app can't bend the desktop yet. */
const THEMES = {
  clear: { name: 'Clear', rows: [['tint', 'Panel tint', 0, 100, '%', 20], ['pillTint', 'Pill tint', 0, 100, '%', 55], ['blur', 'Blur', 30, 60, ' px', 30]] },
  acrylic: { name: 'Acrylic', rows: [['tint', 'Panel tint', 0, 100, '%', 70], ['pillTint', 'Pill tint', 0, 100, '%', 35], ['blur', 'Blur', 30, 60, ' px', 30],
    ['sat', 'Saturation', 100, 250, '%', 110], ['border', 'Border', 0, 40, '%', 0]] },
  liquid: { name: 'Liquid glass', rows: [['tint', 'Panel tint', 0, 100, '%', 35], ['pillTint', 'Pill tint', 0, 100, '%', 30], ['blur', 'Blur', 30, 60, ' px', 30],
    ['sat', 'Saturation', 100, 250, '%', 171], ['bend', 'Bend', 0, 80, '', 30], ['edge', 'Bend width', 4, 40, ' px', 16], ['rim', 'Rim light', 0, 100, '%', 45],
    ['highlight', 'Highlight', 0, 60, '%', 18], ['border', 'Border', 0, 40, '%', 5], ['shadow', 'Shadow', 0, 60, '%', 25]] },
  flat: { name: 'Flat', rows: [['light', 'Panel lightness', 4, 30, '%', 10], ['pillLight', 'Pill lightness', 4, 36, '%', 15], ['border', 'Border', 0, 40, '%', 0],
    ['shadow', 'Shadow', 0, 60, '%', 30]] },
};
const THEME_LATER = ['bend', 'edge'];
/* The pills' own values (the Theme page's Pills section); with the look's pillsInherit on, the pills wear the panel's
   (tint, Flat's light) instead (pure.rs Theme::glass) */
const PILL_KEYS = ['pillTint', 'pillLight'];
const themeDefaults = name => ({ ...Object.fromEntries(THEMES[name].rows.map(r => [r[0], r[5]])), pillsInherit: false });
/* look: the file's ring look. Older files kept the pills' glass there: what was changed from its defaults (opacity 60 %,
   blur 30 px) becomes Acrylic's pill tint and blur, in Acrylic (store.rs normalize does the same) */
function normTheme(t, look) {
  const src = t && typeof t === 'object' ? t : {};
  const o = { name: THEMES[src.name] ? src.name : 'clear' };
  for (const [name, T] of Object.entries(THEMES)) {
    const v = src[name] && typeof src[name] === 'object' ? src[name] : {};
    o[name] = { ...Object.fromEntries(T.rows.map(([k, , lo, hi, , def]) => [k, pickNum(v[k], lo, hi, def)])), pillsInherit: v.pillsInherit === true };
  }
  // the pills' colour and hover colour, one pair for every kind; absent: Auto (the kind's base, the model's colour)
  for (const k of ['pillColor', 'hoverColor']) if (isHex(src[k])) o[k] = src[k].toLowerCase();
  if (!t || typeof t !== 'object') {
    const l = look && typeof look === 'object' ? look : {};
    const was = (k, def) => pickNum(l[k], -Infinity, Infinity, def) !== def;
    if (was('opacity', 60)) o.acrylic.pillTint = pickNum(l.opacity, 0, 100, 35);
    if (was('blur', 30)) o.acrylic.blur = pickNum(l.blur, 30, 60, 30);
    if (was('opacity', 60) || was('blur', 30)) o.name = 'acrylic';
  }
  return o;
}
/* Named looks (settings looks: [{ id, name, theme }], made and edited in Settings → Theme): a ring wears one by its
   lookId (none: Global, settings theme), a pill by its own ("global": Global; none: its ring's). As store.rs normalize: an
   id (not "global"), each once, a name of at most 28 code points (Rust's chars:
   never half an emoji; else "Look"), a theme as Global's */
function normLooks(v) {
  const seen = new Set();
  return (Array.isArray(v) ? v : []).filter(l => l && typeof l === 'object' && typeof l.id === 'string' && l.id && l.id !== 'global' && !seen.has(l.id) && seen.add(l.id))
    .map(l => ({ id: l.id, name: [...(typeof l.name === 'string' ? l.name.trim() : '')].slice(0, 28).join('') || 'Look', theme: normTheme(l.theme && typeof l.theme === 'object' ? l.theme : {}) }));
}
const hasLook = id => S.settings.looks.some(l => l.id === id);
/* The look a pill wears (pill: its lookId; ring: its ring's; for the ring itself pill null): the pill's, else the ring's,
   else null (Global); an id with no look counts as unset. As pure.rs look_id (tests/fixtures/look-resolve.json) */
function lookOf(pill, ring, known = hasLook) {
  if (pill === 'global') return null;
  if (pill && known(pill)) return pill;
  return ring && ring !== 'global' && known(ring) ? ring : null;
}
/* A look's theme (null: Global's, or RustyFiles' look while Rondell wears that: S.look) */
const lookTheme = id => (S.settings.looks.find(l => l.id === id) || S.look || S.settings).theme;
/* The look Settings → Theme edits ('global' or a look's id); Edit looks… opens it on a ring's or pill's */
let themeLook = 'global';
function editLooks(id) { themeLook = id || 'global'; openSection('theme'); }
/* A Look dropdown (Edit ring, the pill editor): a pill's Ring's (value ''), Global and the named looks; its footer opens
   Settings → Theme on the look picked */
function lookPicker({ value, ring = '', labelledby, onChange }) {
  const dd = dropdown({ labelledby, cls: 'inline', value,
    items: () => [...(ring == null ? [] : [{ value: '', label: 'Ring’s' }]), { value: 'global', label: 'Global' }, ...S.settings.looks.map(l => ({ value: l.id, label: l.name }))],
    footer: [{ label: 'Edit looks…', icon: 'pen', onClick: () => editLooks(dd.get() || lookOf(null, ring)) }],
    onChange });
  return dd;
}
/* The Theme page's preview (el, .th-prev; T: the look it edits), the Chat panel page's (.ap-prev; light: the light
   panel's glass) and the Rings page's ring (its look, a pill's own on that pill) wear a theme's glass; the rest of
   Settings keeps settings.css :root's, stock Acrylic's, whatever the theme. Its pills (.rpill)
   wear the pill glass: --pill-tint under a --pill-filter backdrop filter; its prompt bar and answer panel (.gl) the
   panel's: --gl-bg and --gl-filter, the border, the shadow with the rim light of Liquid glass, and its highlight
   (--gl-sheen), the numbers Rondell's shapes use (pure.rs Theme::glass, docs/native-ui.md). Clear: black, no
   saturation, border or shadow; its light panel at CLEAR_LIGHT. In RustyFiles' look (S.look, src/look.rs) every glass, a
   named look's too, stands on that look's window colour, and light or dark is its own (Theme::base). */
const CLEAR_LIGHT = 80;   // pure.rs CLEAR_LIGHT
/* [r, g, b] (0–255) → "H S%", the standard RGB → HSL hue (degrees) and saturation, to 2 decimals */
function hueSat([r, g, b]) {
  const hi = Math.max(r, g, b), lo = Math.min(r, g, b), d = hi - lo;
  const h = !d ? 0 : hi === r ? ((g - b) / d + 6) % 6 : hi === g ? (b - r) / d + 2 : (r - g) / d + 4;
  const s = !d ? 0 : d / (255 - Math.abs(hi + lo - 255));
  return `${+(h * 60).toFixed(2)} ${+(s * 100).toFixed(2)}%`;
}
function ringGlass(el, light = false, T = lookTheme(null)) {
  if (S.noBlur) T = { ...T, name: 'flat' };   // where Windows can't blur Rondell draws the look's Flat values, whatever its saved name
  const st = el.style, v = T[T.name], flat = T.name === 'flat', liquid = T.name === 'liquid', clear = T.name === 'clear';
  const white = a => `rgb(255 255 255 / ${a})`;
  const base = S.look && S.look.base.join(' ');
  if (base) light = S.look.light;
  const dark = base || (clear ? '0 0 0' : '30 29 28'), filter = flat ? 'none' : `blur(${v.blur}px)` + (clear ? '' : ` saturate(${v.sat}%)`);
  const own = !v.pillsInherit;   // the pills' own values, else the panel's
  // the look's pill colour (pillColor) takes the dark base's place: Flat keeps its hue and saturation at the pill lightness
  const pc = isHex(T.pillColor) && [1, 3, 5].map(i => parseInt(T.pillColor.slice(i, i + 2), 16));
  st.setProperty('--pill-tint', flat ? (base && !pc ? `rgb(${base})` : `hsl(${pc ? hueSat(pc) : '30 3%'} ${own ? v.pillLight : v.light}%)`) : `rgb(${pc ? pc.join(' ') : dark} / ${(own ? v.pillTint : v.tint) / 100})`);
  st.setProperty('--pill-filter', filter);
  st.setProperty('--gl-bg', flat ? (base ? `rgb(${base})` : light ? `hsl(45 23% ${97 - (v.light - 11) / 2}%)` : `hsl(30 3% ${v.light}%)`) : `rgb(${light && !base ? '245 243 238' : dark} / ${(light && clear ? CLEAR_LIGHT : v.tint) / 100})`);
  st.setProperty('--gl-filter', filter);
  st.setProperty('--gl-border', `1px solid rgb(${light ? '0 0 0' : '255 255 255'} / ${(v.border ?? 0) / 100})`);
  const shade = [...(liquid ? [`inset 1px 1px 0 ${white(v.rim / 100)}`, `inset -1px -1px 0 ${white(v.rim / 300)}`] : []), ...(!T.name || T.name === 'acrylic' || clear ? [] : [`0 10px 30px rgb(0 0 0 / ${v.shadow / 100})`])].join(', ');   // comp.rs SHADOW_Y 10, SHADOW_BLUR 15 (a CSS blur is 2 sigma)
  st.setProperty('--gl-shadow', shade || 'none');
  // the pills' edge and shadow are the panel's numbers too (white: a pill is never Rondell's own light panel). A list, never
  // none: the hovered pill adds its inset ring to it
  st.setProperty('--pill-edge', base && light ? `rgb(0 0 0 / ${(v.border ?? 0) / 100})` : white((v.border ?? 0) / 100));
  st.setProperty('--pill-sh', shade || '0 0 transparent');
  st.setProperty('--gl-sheen', liquid ? `linear-gradient(170deg, ${white(v.highlight / 100)}, transparent 30%, transparent 80%, ${white(v.highlight * .4 / 100)})` : 'none');
}
const iconD = L => Math.round(L.h * 1.15);   // an icon-only pill: a circle a little taller than a pill
/* The stage fits the widest this look gets (any count up to RING_MAX, all text pills or one round among them), so the
   ring keeps its size as pills come and go; a grid past RING_MAX (order: the ring's pills) as far as its pills and one
   more reach, all round, and its own pills as they are (a label pill widens every cell) */
function stageSize(L = ringLook(), order = []) {
  if (L.formation === 'sphere') { const g = sphereGeom(L, 0); return { w: g.w, h: g.h, cy: g.cy }; }
  const d = iconD(L);
  let x = 0, y = 0;
  const fit = (ws, hs) => ringLayout(ws, L).forEach((p, i) => { x = Math.max(x, Math.abs(p.x) + L.w / 2); y = Math.max(y, Math.abs(p.y) + hs[i] / 2); });
  for (let n = 1; n <= Math.min(formCap(L.formation), Math.max(RING_MAX, order.length + 1)); n++)
    for (const ws of n > RING_MAX ? [Array(n).fill(d)] : [Array(n).fill(L.w), [d, ...Array(n - 1).fill(L.w)], Array(n).fill(d)]) {
      const hgt = ws.some(w => w < L.w) ? Math.max(L.h, d) : L.h;
      fit(ws, ws.map(() => hgt));
    }
  if (order.length > RING_MAX) fit(order.map(pillW), order.map(pillH));
  return { w: Math.ceil(2 * x + 24), h: Math.ceil(2 * y + 24), cy: Math.ceil(2 * y + 24) / 2 };
}
let STAGE_W = 500, STAGE_H = 256, STAGE_CY = 128;   // the ring's centre is STAGE_CY down the stage (its middle, but a sphere leaves room under the ball for its caption)
let ringFit = null, ringRO = null, tapHost = null;
let ringsHost = null, whenHost = null, pillHost = null;
let editorHooks = {};
let rowDragging = false;

// a page's top bar (its title alone: N64) also moves the window
const pageHead = title => h('div.page-head.drag-zone', h('h2', title));
/* A page of the workbench: the top bar, the canvas (the page as it looks, scrolling on its own) and, when it has one, the
   inspector (the picked thing's settings) */
function workbench(root, { title, canvas, insp, cls = '', root: rootCls = '' }) {
  root.classList.add('wb');
  if (rootCls) root.classList.add(rootCls);
  root.classList.toggle('solo', !insp);
  setKids(root, pageHead(title), h('div.canvas' + cls, canvas), insp || null);
}
const rectAt = (c, w, hgt) => {
  const cx = STAGE_W / 2 + c.x, cy = STAGE_CY + c.y;
  return { l: cx - w / 2, t: cy - hgt / 2, r: cx + w / 2, b: cy + hgt / 2 };
};
/* Each pill's centre ({x, y} from the ring's centre) from the widths of the ring's pills in ring order and the look:
   evenly around the ring, whatever the count. "circle": round a round middle (ringCircle). "row" and "column"
   (ringLine): one line through the centre, centred on it, the gap apart, in ring order. "hexagon" and "square"
   (ringGrid): cells round an empty middle (gridCell). Then every pill moves out by the look's distance, on the circle
   and the sphere only (ringSpread). src/pure.rs ring_layout is the same for the real ring. */
const TAP_R = 34;   // kept clear round the cursor by the circle
/* The line a ring of these pills is laid out on, if any: a column always; a row only when every pill is an icon-only
   circle, else it is the circle (the setting stays). pure.rs ring_line. */
const ringLine = (widths, L = ringLook()) => (L.formation === 'column' ? 'column' : L.formation === 'row' && widths.every(w => w < L.w) ? 'row' : '');
/* How far every pill moves out from the centre: the distance on the circle and the sphere; the other layouts are spaced
   by the gap alone (Edit ring hides From the centre there). pure.rs RingLook::spread. */
const ringSpread = L => (L.formation === 'circle' || L.formation === 'sphere' ? L.distance : 0);
/* The grid a ring of these pills is laid out on, if any: as a row, only when every pill is an icon-only circle, else it
   is the circle; past 10 pills (RING_MAX: only a grid holds more) the grid whatever the widths. pure.rs ring_grid. (10
   written out: tests cut the layout code out of the page without base.js) */
const ringGrid = (widths, L = ringLook()) => ((L.formation === 'hexagon' || L.formation === 'square') && (widths.length > 10 || widths.every(w => w < L.w)) ? L.formation : '');
/* Cell i of a grid round its empty middle, in steps (neighbours' centres 1 apart), clockwise from the top, ring k = 1, 2,
   3 … out. A honeycomb's ring k is 6k cells: its corners k out, 60° apart from the top, k − 1 cells evenly between each
   two. A square grid's is 8k: from (0, −k) right k, down 2k, left 2k, up 2k, right k − 1. pure.rs grid_cell. */
function gridCell(grid, i) {
  const per = grid === 'square' ? 8 : 6;
  let k = 1;
  while (i >= per * k) i -= per * k++;
  if (grid === 'square') {
    let x = 0, y = -k;
    for (const [dx, dy, run] of [[1, 0, k], [0, 1, 2 * k], [-1, 0, 2 * k], [0, -1, 2 * k], [1, 0, k - 1]]) { const s = Math.min(i, run); x += dx * s; y += dy * s; i -= s; }
    return [x, y];
  }
  const corner = m => { const a = (60 * m - 90) * Math.PI / 180; return [k * Math.cos(a), k * Math.sin(a)]; };
  const m = Math.floor(i / k), t = i % k, [x0, y0] = corner(m), [x1, y1] = corner(m + 1);
  return [x0 + t * (x1 - x0) / k, y0 + t * (y1 - y0) / k];
}
/* The circle's centres, clockwise from the top: every pill's inner edge on one round middle, neighbours an even gap apart
   all round, so the middle reads round however wide the pills are (centres on an oval leave a tall slot between wide
   pills). 2, 6 and 10 put a pair either side of the top, other counts one pill on it. The
   middle is TAP_R + gap at least and, from 5 pills, half a pill's width plus half its height (fewer ramp up to it; the
   look's middle takes all, 2/3 or none of it: roomy, medium, snug), so a few wide pills don't bunch into a band; past
   that it grows only when the gap needs it. A pill is a stadium: a flat run ±a through its centre grown by r (an
   icon-only circle has no run). f64 throughout, as pure.rs ring_circle. */
function ringCircle(widths, L) {
  const n = widths.length, g = L.gap, PI = Math.PI;
  const run = widths.map(w => (w < L.w ? 0 : (w - L.h) / 2)), rad = widths.map(w => (w < L.w ? w / 2 : L.h / 2));
  // pill i's centre at angle t when its edge touches a middle of radius R: on the stadium of run a and radius R + r
  const at = (i, t, R) => {
    const a = run[i], q = R + rad[i], c = Math.cos(t), s = Math.sin(t);
    const d = q * Math.abs(c) <= a * Math.abs(s) ? q / Math.abs(s) : a * Math.abs(c) + Math.sqrt(q * q - a * a * s * s);
    return [d * c, d * s];
  };
  const gap = (i, p, j, q) => { const dx = Math.max(0, Math.abs(p[0] - q[0]) - run[i] - run[j]), dy = p[1] - q[1]; return Math.sqrt(dx * dx + dy * dy) - rad[i] - rad[j]; };
  // the angles round a middle of radius R, each pill at the first angle G clear of the one before, pill 0's again last;
  // stop: cut short once an angle is a full turn past pill 0's (they only grow, so the walk closes)
  const walk = (R, G, stop) => {
    let t0 = -PI / 2;
    if (n % 4 === 2) {   // pill 0 right of the top, G from its mirror image
      const dx = Math.max(0, rad[0] + G / 2), q = R + rad[0];
      t0 = dx >= q ? 0 : Math.atan2(-Math.sqrt(q * q - dx * dx), run[0] + dx);
    }
    const ts = [t0];
    for (let k = 1; k <= n; k++) {
      const i = k - 1, j = k % n, p = at(i, ts[i], R);
      let lo = ts[i], hi = ts[i] + PI;
      if (gap(i, p, j, at(j, hi, R)) >= G) for (let it = 0; it < 48; it++) { const m = (lo + hi) / 2; if (gap(i, p, j, at(j, m, R)) >= G) hi = m; else lo = m; }
      ts.push(hi);
      if (stop && hi >= t0 + 2 * PI) break;
    }
    return ts;
  };
  // the even gap round a middle of radius R: the one whose walk closes on pill 0. With least it
  // stops once its bounds tell whether it is at least that (lo only grows, hi only falls): the same answer, sooner
  const evenGap = (R, least = NaN) => {
    let lo = -2 * Math.max(...rad), hi = 2 * R + 2 * Math.max(...widths);
    for (let it = 0; it < 48 && !(lo >= least || hi < least); it++) { const m = (lo + hi) / 2, ts = walk(R, m, true); if (ts[ts.length - 1] >= ts[0] + 2 * PI) hi = m; else lo = m; }
    return lo;
  };
  const share = L.middle === 'snug' ? 0 : L.middle === 'medium' ? 2 / 3 : 1;
  let R = Math.max(TAP_R + g, Math.min(n - 1, 4) / 4 * share * Math.max(...widths.map((w, i) => w / 2 + rad[i])));
  const snap = v => (Math.abs(v) < 1e-6 ? 0 : v);   // (cos -90° is 6e-17, not 0)
  if (n === 1) return [at(0, -PI / 2, R).map(snap)];
  let G = evenGap(R);
  if (G < g) {   // too many for this middle: the smallest middle whose even gap is the gap
    let lo = R, hi = R + n * Math.max(...widths);
    for (let it = 0; it < 40; it++) { const m = (lo + hi) / 2; if (evenGap(m, g) >= g) hi = m; else lo = m; }
    R = hi; G = Math.max(g, evenGap(R));
  }
  return walk(R, G).slice(0, n).map((t, i) => at(i, t, R).map(snap));
}
/* A layout before the look's distance depends only on these (the look's width only says which pills are round), and a
   circle's even gap is up to 40 ms of bisection (stageSize asks for 30 on every paint, a drag for several), so each is
   worked out once */
const LAYOUTS = new Map();
function ringLayout(widths, L = ringLook()) {
  const n = widths.length, g = L.gap;
  if (!n) return [];
  const line = ringLine(widths, L), grid = !line && ringGrid(widths, L), key = `${widths.map(w => (w < L.w ? w + 'o' : w)).join()}|${line || grid}|${L.h}|${g}|${L.middle}`;
  let pos = LAYOUTS.get(key);
  if (!pos) {
    if (line) {
      // each pill's length along the line: a row's are its widths, a column's its heights (an icon-only circle's iconD)
      const size = line === 'row' ? widths : widths.map(w => (w < L.w ? iconD(L) : L.h));
      let at = -(size.reduce((a, b) => a + b, 0) + g * (n - 1)) / 2;
      pos = size.map(s => { const c = at + s / 2; at += s + g; return line === 'row' ? [c, 0] : [0, c]; });
    } else if (grid) {
      // a step is the widest pill's diameter and the gap: neighbours touch with the gap between, the middle cell is empty
      const step = Math.max(...widths) + g, snap = v => (Math.abs(v) < 1e-6 ? 0 : v * step);   // (cos -90° is 6e-17, not 0)
      pos = widths.map((_, i) => gridCell(grid, i).map(snap));
    } else pos = ringCircle(widths, L);
    if (LAYOUTS.size >= 400) LAYOUTS.clear();
    LAYOUTS.set(key, pos);
  }
  const out = ringSpread(L);
  return pos.map(([x, y]) => {
    const r = Math.hypot(x, y);
    return out > 0 && r > 0 ? { x: x + out * x / r, y: y + out * y / r } : { x, y };
  });
}
function $$(s, r = document) { return [...r.querySelectorAll(s)]; }

/* The ring tabs' order is the order Rondell checks them in: rings sort by their first rule. The rules keep
   their own order, since it decides which ring opens (a ring's rules may sit between another's) */
function orderRings(s = S.settings) {
  syncRules(s);
  const first = id => { const i = s.rules.findIndex(r => r.ring === id); return i < 0 ? Infinity : i; };
  s.rings.sort((a, b) => first(a.id) - first(b.id));
}
/* Rules of a ring that's gone never open anything */
function syncRules(s = S.settings) {
  const ids = new Set(s.rings.map(g => g.id));
  s.rules = s.rules.filter(r => ids.has(r.ring));
}
/* A new ring's rule goes before the catch-alls ("anything", "any text", "nothing"), or it would never be reached; rules
   with a file one (a pasted Images ring's) before a plain "a file" rule too, the stock File selected that would catch it.
   (Only then: other rings keep their place after Files). A corner ring wins over a place ring: a rule at a corner or edge is
   no catch-all, and rules with one (corner) go before the first rule with Under and no at too */
function catchAllAt(rules = S.settings.rules, files = false, corner = false) {
  const anyFile = r => r.when === 'files' && !(r.types || []).length && !(r.apps || []).length && !(r.sites || []).length && !r.at && !r.under;
  const edge = r => r.at && (r.at.area === 'corner' || r.at.area === 'edge');
  const i = rules.findIndex(r => !edge(r) && (r.when === 'any' || r.when === 'text' || r.when === 'nothing' || (files && anyFile(r))));
  const u = corner ? rules.findIndex(r => r.under && !r.at) : -1;
  return u >= 0 && (i < 0 || u < i) ? u : i < 0 ? rules.length : i;
}

const ruleText = r => ruleWhat(r) + (r.apps && r.apps.length ? ` in ${r.apps.map(appName).join(', ')}` : '') + (r.sites && r.sites.length ? ` on ${r.sites.join(', ')}` : '') + cursorBits(r).join('');
const ruleWhat = r => {
  if (r.when === 'any') return 'anything or nothing is selected';
  if (r.when === 'nothing') return 'nothing is selected';
  if (r.when === 'files') return normTypes(r.types).length ? `${trunc(normTypes(r.types).join(', '), 40)} files are selected` : 'files are selected';
  if (r.when === 'text') return 'any text is selected';
  if (r.when === 'contains') return `selected text contains ${trunc(r.values.join(', ') || '…', 50)}`;
  if (r.when === 'kind') return `the selection is ${KINDS[r.kind]}`;
  if (r.when === 'jev') return `${checkerName(r)} says yes to ${quoted(r.question || '…', 40)}`;
  if (r.when === 'regex') return `selected text matches ${trunc(r.pattern || '…', 40)}`;
  return `an unknown condition (${trunc(r.when || 'none', 20)})`;
};

function menu(anchor, items) {
  if (popupOpenFor(anchor)) { closePopup(true); return; }
  // '-' starts a new group: a hairline between them
  const groups = [{ items: [] }];
  items.filter(Boolean).forEach(it => (it === '-' ? groups.push({ items: [] }) : groups[groups.length - 1].items.push({ ...it, icon: it.icon ? () => ico(it.icon, 16) : null })));
  // focus goes back to the menu button first, so a dialog the item opens returns there too
  openList(anchor, optList({ mode: 'menu', search: false, groups: () => groups.filter(g => g.items.length), onPick: it => { closePopup(true); it.onClick(); } }));
}

/* The ring's rules move as a block before the previous ring's first rule, or after the next one's last: the other rings'
   rules keep their order. d: -1 earlier, 1 later (the trigger's pane's Order) */
function ringCanMove(rg, d) {
  const rs = S.settings.rings, i = rs.indexOf(rg);
  return rulesFor(rg.id).length > 0 && i + d >= 0 && i + d < rs.length && rulesFor(rs[i + d].id).length > 0;
}
function ringMove(rg, d) {
  const rs = S.settings.rings, mine = rulesFor(rg.id), theirs = rulesFor(rs[rs.indexOf(rg) + d].id);
  const rules = S.settings.rules.filter(r => r.ring !== rg.id);
  rules.splice(d < 0 ? rules.indexOf(theirs[0]) : rules.indexOf(theirs[theirs.length - 1]) + 1, 0, ...mine);
  S.settings.rules = rules;
  orderRings(); touch(); paintRings();
}
function duplicateRing(rg) {
  const g = createRing(copyName(rg), rg.id);
  S.ringId = g.id; S.pillId = ''; paintRings();
}

/* The global keys and gesture ("Global") as read-only chips on a ring the rules can open: no x (it would go from every
   ring), quieter than the ring's own, and a click goes to the Global card on the Shortcuts page (not the switch its row
   holds) */
function sharedChips() {
  const toAny = e => { e.stopPropagation(); go('shortcuts'); const t = $('.sc-card h3'); if (t) { t.tabIndex = -1; t.focus(); } };
  const chip = (sel, kids, name) => h(sel, { type: 'button', title: name, 'aria-label': name, onclick: toAny }, kids);
  const g = scGesture(S.settings);
  return S.settings.hotkeys.map(k => { const { words, text } = keyCaps(k, false); return chip('button.keychip.shared', words, text + ' · global'); })
    .concat(g ? chip('button.keychip.gch.shared', gestureThumb(g), 'Gesture · global') : []);
}

/* The trigger, read-only on the canvas: one sentence of what opens the ring ("Opens when text has todo in outlook, or any
   text" and its keys; a ring with no rule: "Opens from Tools in Links or" its keys, "Opens with" its keys, or "Opens with
   no key, Never opens"), a warning sign when the pane has a note. Edit, at the row's right, edits it all in the pane
   (paintWhenPane). */
function paintWhen() {
  if (!whenHost || !whenHost.isConnected) return;
  const rg = curRing();
  // Edit stays and only the words change: a field's commit on blur repaints this between a click's down and up
  let b = $('.when-s', whenHost), edit = $('.when-edit', whenHost);
  if (!b) setKids(whenHost, b = h('div.when-s'), edit = h('button.btn.when-edit', { type: 'button', onclick: () => (S.when ? closeWhen() : openWhen()) }, 'Edit'));
  edit.setAttribute('aria-expanded', String(!!S.when));
  // Off sits beside the sentence, which a narrow row cuts, not in it
  const off = $(':scope > .ring-off', whenHost);
  if (rg.off && !off) edit.before(h('span.ring-off', 'Off')); else if (!rg.off && off) off.remove();
  const note = rulesFor(rg.id).length ? whenNote(rg, rulesFor(rg.id)) : '';
  if (note) b.title = note; else b.removeAttribute('title');   // (the note's sign shows it here)
  setKids(b, whenSentence(rg));
  fitWhen();
  document.fonts.ready.then(fitWhen);
}
/* The card is one line: the keys that fit after the sentence, then "+N" for the rest (.when-more). A key goes while the
   sentence is cut short; one key always shows. Again when the canvas changes width (fitRing) */
function fitWhen() {
  const b = whenHost && whenHost.isConnected && $('.when-s', whenHost), more = b && $(':scope > .when-more', b);
  if (!more) return;
  const ks = [...b.querySelectorAll(':scope > .when-k')], t = $(':scope > .when-t', b);
  ks.forEach(k => { k.hidden = false; });
  more.hidden = true;
  const over = () => b.scrollWidth > b.clientWidth + 1 || (t && t.scrollWidth > t.clientWidth + 1);   // (1 px: sub-pixel widths)
  let n = ks.length;
  while (n > 1 && over()) { ks[--n].hidden = true; more.hidden = false; more.textContent = '+' + (ks.length - n); }
  // the hidden ones by name, as a tooltip and for a screen reader
  const also = more.hidden ? '' : 'Also: ' + ks.slice(n).map(k => k.dataset.name).join(', ');
  if (also) { more.title = also; more.setAttribute('aria-label', also); } else { more.removeAttribute('title'); more.removeAttribute('aria-label'); }
}
const whenB = t => h('b', t);
/* One rule as the sentence says it */
function ruleBits(r) {
  const vs = r.values || [], words = vs.slice(0, 2).flatMap((v, i) => [i ? ' or ' : '', whenB(trunc(v, 24))]);
  const what = r.when === 'contains' ? ['text has ', ...(vs.length ? words : ['…']), vs.length > 2 ? ` +${vs.length - 2}` : '']
    : r.when === 'kind' ? ['the selection is ', whenB(KINDS[r.kind] || r.kind)]
    : r.when === 'files' ? (normTypes(r.types).length ? [whenB(trunc(normTypes(r.types).join(', '), 30)), ' files'] : ['files'])
    : r.when === 'text' ? ['any text'] : r.when === 'nothing' ? ['nothing selected'] : r.when === 'any' ? ['anything']
    : r.when === 'regex' ? ['fits ', whenB(trunc(r.pattern || '…', 24))]
    : r.when === 'jev' ? [whenB(checkerName(r)), ' says yes'] : ['an unknown condition'];
  return [...what, ...(r.apps && r.apps.length ? [' in ', whenApps(r.apps)] : []),
    ...(r.sites && r.sites.length ? [' on ', whenB(trunc(r.sites[0], 24)), r.sites.length > 1 ? ` +${r.sites.length - 1}` : ''] : []), ...cursorBits(r, whenB)];
}
/* An apps list as the sentence says it: "krita +1", the app named led by its icon (its chip's, appLead) */
const whenApps = apps => h('b.when-apps', h('span.when-ico', appLead(apps[0])), appsMore(apps));
/* The keys and gesture that open the ring, as key chips (the global ones too while a rule can pick it and it shares
   them), then the "+N" chip fitWhen fills */
function whenKeys(rg, global) {
  const ks = (global ? S.settings.hotkeys : []).concat(rg.hotkeys || []), gs = [global && scGesture(S.settings), scGesture(rg)].filter(Boolean);
  const all = ks.map(k => { const { words, text } = keyCaps(k, false); return h('span.keychip.when-k', { 'data-name': text }, words); })
    .concat(gs.map(g => h('span.keychip.gch.when-k', { 'data-name': 'Gesture' }, gestureThumb(g))));
  return all.length > 1 ? all.concat(h('span.keychip.when-more', { hidden: true })) : all;
}
/* A rule that can match (rings.rs can_match): not words or a pattern still empty, an empty Jev question, an unknown kind */
const canMatch = r => ['any', 'nothing', 'text', 'files', 'kind'].includes(r.when) || (r.when === 'contains' && (r.values || []).some(v => v))
  || (r.when === 'regex' && !!r.pattern) || (r.when === 'jev' && !!r.question);
/* The apps a ring's own keys work in (rings.rs own_apps): its rules' apps when each that can match names some, else null */
const ownApps = rg => { const ls = rulesFor(rg.id).filter(canMatch).map(r => r.apps || []); return ls.length && ls.every(l => l.length) ? ls : null; };
/* Two rings' own keys never both apply (rings.rs apps_apart): no app in both; one key may be both rings' */
const appsApart = (a, b) => { const A = ownApps(a), B = ownApps(b); return !!A && !!B && !A.flat().some(n => B.some(l => l.includes(n))); };
/* A ring with rules left out of the shared keys, with no key, gesture or pill of its own to open it: it never opens */
const sharesNothing = rg => rg.shared === false && !(rg.hotkeys && rg.hotkeys.length) && !scGesture(rg) && !openersOf(rg.id).length;
// why a ring never opens, as its warn marks say it (with rules: left out of the shared keys; none: no key, gesture or pill)
const NEVER_RULES = 'Never opens. Turn Shared on, or give it a key or gesture.', NEVER_BARE = 'Never opens. Give it a key, a gesture or a condition.';
function whenSentence(rg) {
  // a problem's warn mark at the sentence's end: never opening, then the pane's note
  const rs = rulesFor(rg.id), warn = (name, ...t) => (t.some(Boolean) ? helpTip(t.filter(Boolean).join(' '), false, name) : null);
  if (rs.length) {
    const note = whenNote(rg, rs), n = rs.length, never = sharesNothing(rg);
    return [h('span.when-t', 'Opens when ', ...rs.flatMap((r, i) => [i ? (i === n - 1 ? ', or ' : ', ') : '', ...ruleBits(r)]),
      rg.notApps && rg.notApps.length ? [', not in ', whenApps(rg.notApps)] : null),
      warn(never ? 'Never opens' : 'Condition problem', never && NEVER_RULES, note), ...whenKeys(rg, rg.shared !== false)];
  }
  const keys = whenKeys(rg, false), from = openersOf(rg.id);   // (a sub ring: the folder pills in its parent)
  if (from.length) return [h('span.when-t', 'Opens from ', ...from.slice(0, 2).flatMap((p, i) => [i ? ', ' : '', whenB(pillName(p)), ' in ', ringOfPill(p.id).name || 'Untitled ring']),
    from.length > 2 ? ` +${from.length - 2}` : '', keys.length ? ' or' : ''), ...keys];
  if (keys.length) return [h('span.when-t', 'Opens with'), ...keys];
  return [h('span.when-t', 'Opens with no key'), parentRing(rg) ? null : warn('Never opens', NEVER_BARE)];   // a sub ring opens from its pill
}
/* The pane edits the trigger (it belongs to the ring shown: S.whenRing); Back or Escape returns to the tab */
function openWhen() {
  const tapList = S.addTap && S.shelf;
  S.when = true; S.whenRing = curRing().id; S.whenOpen = null; S.shelf = false; S.replaceId = ''; S.addTap = false;
  if (tapList) paintRing();   // (the tap slot was the list's: .picked)
  paintWhen(); paintShelf(true);
  const f = $('.when-pane .when-kind') || $('.when-pane .when-sum, .when-pane .sc button'); if (f) f.focus({ preventScroll: true });
}
/* The rules whose rows are open in the pane (S.whenOpen: the ring and their ids): on opening a lone rule and those that
   can't match yet; + Or opens the new one; a rule's line opens and closes it */
function whenOpen(rg) {
  if (!S.whenOpen || S.whenOpen.ring !== rg.id) {
    const rs = rulesFor(rg.id);
    S.whenOpen = { ring: rg.id, ids: new Set(rs.filter(r => rs.length === 1 || !canMatch(r)).map(r => r.id)) };
  }
  return S.whenOpen.ids;
}
function closeWhen() {
  S.when = false;
  paintWhen(); paintShelf(true);
  refocus('.when-edit');
}
/* The sentence and, while it is open, the pane: after a change that adds or removes controls */
function paintTrigger() { paintWhen(); if (S.when && shelfHost && shelfHost.isConnected) paintShelf(); }
/* The pane: "Opens when", then cards of rows, a label left and its controls right. The rules' card: a line per rule
   ("When", then "Or": what it checks in words, a click opens its rows: Selected (and ×), App, Cursor at, Cursor over,
   its words, file types, pattern or question); another ring's rule checked in between is a read-only row that opens that
   ring. + Or; Not in; Keys (the global ones read-only with the Shared switch, then its own); Order. A ring with no rule:
   "Opens with": who opens it, the keys, and a way to add a condition (not for a sub ring). Problems are warn marks, no
   lines: never opening after Keys, the note in its rule's rows (placeWhenTip) */
function paintWhenPane() {
  const rg = curRing(), rs = rulesFor(rg.id);
  shelfHost.className = 'insp when-pane';
  shelfHost.setAttribute('aria-label', rs.length ? 'Opens when' : 'Opens with');
  const addCond = () => {
    const last = S.settings.rules.map(r => r.ring).lastIndexOf(rg.id);
    const at = last >= 0 ? last + 1 : S.settings.rules.filter(r => S.settings.rings.indexOf(ringById(r.ring)) < S.settings.rings.indexOf(rg)).length;
    const r = normRule({ when: 'contains', ring: rg.id });
    S.settings.rules.splice(at, 0, r);
    whenOpen(rg).add(r.id);
    touch(); paintTrigger();
    const inps = $$('.when-pane .ci-in'); if (inps.length) inps[inps.length - 1].focus();
  };
  const addBtn = label => h('button.btn.ghost.sm.when-add', { type: 'button', onclick: addCond }, ico('plus', 13), label);
  // the ring's own keys and gesture (docs/hotkeys-and-gestures.md)
  const keyed = () => !!((rg.hotkeys && rg.hotkeys.length) || scGesture(rg));
  // never opening: a warn mark after the Keys heading, painted as the keys and the Shared switch change
  const never = helpTip('', false, 'Never opens');
  // Keys: one list, the shared rows first (a ring a rule can open), then a row per own key or
  // gesture, + Key and + Gesture last
  const keysCard = (after, shared) => {
    const sc = shortcutControl(rg, { title: () => trunc(rg.name || 'Untitled ring', 28), labelledby: 'ringScLbl', list: true, head: shared ? sharedRows(after) : null,
      onChange: () => { touch(); paintWhen(); paintRing(); if (after) after(); } }).el;
    sc.classList.add('when-keys');
    return [h('h3.gh.kt-gh', h('span#ringScLbl', 'Keys'), never), sc];
  };
  // the global keys and gesture, a row each, and whether they open it (shared: false = no; rings.rs shares): the switch,
  // its label and ? on the first row only
  const sharedRows = after => {
    const chips = sharedChips(), id = nid('sw');
    const paint = on => chips.forEach(c => c.classList.toggle('off', !on));
    const sw = toggle({ checked: rg.shared !== false, labelledby: id, help: 'When on, the shared keys open this ring too, when its rules match.',
      onChange: v => { if (v) delete rg.shared; else rg.shared = false; paint(v); touch(); paintWhen(); after(); } });
    paint(rg.shared !== false);
    // (no global key or gesture: the switch's row alone, so sharing can still be turned back on)
    return (chips.length ? chips : [null]).map((c, i) => h('div.lrow.kt-row.when-shared', c, i ? null : ktEnd(sw, h('span.sw-text', { id, onclick: () => sw.click() }, 'Shared'))));
  };
  let body;
  if (!rs.length) {
    // (From: the pills that open it, a sub ring's in its parent; a click opens that pill)
    const sub = parentRing(rg), from = openersOf(rg.id);
    const paintNever = () => sayTip(never, sub || from.length || keyed() ? '' : NEVER_BARE);   // a key or a gesture opens it
    paintNever();
    body = [
      from.length ? h('div.row.when-from', h('span.lab', 'From'), h('div.c', from.slice(0, 3).map(p => h('button.btn.ghost.sm.when-jump', { type: 'button',
        onclick: () => openOpener(p) }, ico('pills', 14), h('b', pillName(p)), h('span', 'in ' + (ringOfPill(p.id).name || 'Untitled ring')))))) : null,
      ...keysCard(paintNever, false),
      sub ? null : h('div.row.when-foot', h('span.lab', 'When'), h('div.c', addBtn(from.length ? 'Also open it when…' : 'Add a condition')))];
  } else {
    // another ring's rules between this one's are checked in between: shown in place, in file order
    const all = S.settings.rules, first = all.indexOf(rs[0]), last = all.indexOf(rs[rs.length - 1]), open = whenOpen(rg);
    const rows = all.slice(first, last + 1).map(r => {
      if (r.ring === rg.id) return condEditor(r, rs.length > 1, rs.indexOf(r), open);
      const other = ringById(r.ring);
      return h('button.lrow.when-other', { type: 'button', title: 'Checked in between. Open this ring',
        onclick: () => { S.ringId = r.ring; S.pillId = ''; paintRings(); refocus('#nav .nav-ring.on'); } },
        h('span.ico-c', ico('ring', 16)), h('span.nm', trunc((other || {}).name || 'Untitled ring', 22)), h('span.r', ruleText(r)));
    });
    // left out of the shared keys with nothing of its own to open it
    const paintNever = () => sayTip(never, sharesNothing(rg) ? NEVER_RULES : '');
    paintNever();
    // the pane's note (whenIssue): its mark, placed by placeWhenTip once the pane is in
    whenTip = helpTip('', false, 'Condition problem');
    body = [h('div.lg.when-rules', rows), h('div.when-or', addBtn('Or')),
      h('div.lg', h('div.lrow.when-f.when-not', h('span.nm', 'Not in'), h('span.c', appsClearable(rg, () => { touch(); paintWhenNote(); }, NOT_IN)))),   // the ring's: all its rules and its own keys
      ...keysCard(paintNever, true),
      h('div.row.when-order', h('span.lab', 'Order'), helpTip('When more than one ring fits, the earliest in this order opens.', true), h('div.c',   // (the page repaints: focus back on the button, or the other one at an end)
        h('button.btn.sm.when-up', { type: 'button', onclick: () => { ringMove(rg, -1); refocus('.when-up:not(:disabled), .when-down'); }, disabled: !ringCanMove(rg, -1), title: 'Check its rules before the ring above' }, ico('back', 14), 'Earlier'),
        h('button.btn.sm.when-down', { type: 'button', onclick: () => { ringMove(rg, 1); refocus('.when-down:not(:disabled), .when-up'); }, disabled: !ringCanMove(rg, 1), title: 'Check its rules after the ring below' }, ico('chev', 14), 'Later')))];
  }
  // off: the engine skips the ring whole (its rules, keys, gesture; the pills that open it hide)
  const active = switchRow('Active', null, !rg.off, v => { if (v) { delete rg.off; wakeSubs(rg); } else rg.off = true; touch(); paintWhen(); },   // (touch repaints the nav; the pane stays, the switch keeps focus)
    'When off, this ring never opens: its rules, keys and gesture are skipped and pills that open it are hidden.');
  setKids(shelfHost, paneHead(rs.length ? 'Opens when' : 'Opens with', closeWhen), h('div.wp', active, body));
  if (rs.length) placeWhenTip(); else whenTip = null;
}
let whenTip = null;   // the open pane's note mark (paintWhenPane)
/* The pane's note (whenIssue) as its warn mark: in its rule's rows, beside the field that lacks words or a question, else
   after the rule's Selected dropdown; a closed rule's after the pane's heading. Moved only when it isn't there (its focus stays) */
function placeWhenTip() {
  const wp = $('.when-pane .wp');
  if (!whenTip || !wp) return;
  const rg = curRing(), rs = rulesFor(rg.id), is = rs.length ? whenIssue(rg, rs) : { text: '' };
  const row = is.rule && $(`.when-rule.open[data-rule="${CSS.escape(is.rule.id)}"]`, wp);
  const at = !is.text ? null : (row && $(is.field ? '.when-field > .nm' : '.when-kind', row)) || $('.pane-head h2', shelfHost);
  if (at && at.nextElementSibling !== whenTip[0]) at.after(...whenTip);
  sayTip(whenTip, is.text);
}
/* What a rule checks, one flat list: the selection's kinds are picks of their own (kind:<kind>) */
const ucFirst = s => s.charAt(0).toUpperCase() + s.slice(1);
const RULE_PICKS = [{ value: 'any', label: 'Anything' }, { value: 'nothing', label: 'Nothing selected' }, { value: 'files', label: 'Files' }, { value: 'text', label: 'Any text' }, { value: 'contains', label: 'Text with words' },
  ...Object.entries(KINDS).map(([k, l]) => ({ value: 'kind:' + k, label: ucFirst(l) })), { value: 'regex', label: 'Text that fits a pattern' }, { value: 'jev', label: 'Jev says yes to' }];
/* A rule's line in the pane: the sentence's words for it, capitalised ("Nothing selected in krita") */
const ruleLine = r => { const b = ruleBits(r); return typeof b[0] === 'string' ? [ucFirst(b[0]), ...b.slice(1)] : b; };
/* One rule in the pane: its line ("When", or "Or" for the i-th, then what it checks), and while open (open: the ids) its
   rows: Selected and its ×, App, Cursor at, Cursor over, then its words, file types, pattern or question */
function condEditor(r, removable, i, open) {
  const on = open.has(r.id);
  const line = h('button.lrow.when-sum', { type: 'button', 'aria-expanded': String(on),
    onclick: () => { if (on) open.delete(r.id); else open.add(r.id); paintTrigger(); refocus(`.when-rule[data-rule="${CSS.escape(r.id)}"] .when-sum`, shelfHost); } },
    h('span.nm', i ? 'Or' : 'When'), h('span.when-sum-t', ruleLine(r)), h('span.dd-caret', ico('chevdown', 14)));
  if (!on) return h('div.when-rule', { 'data-rule': r.id }, line);
  /* Only Jev answers a yes/no check: a saved rule naming a model (value jev:<model id>) shows as it is and says the
     engine refuses it (jev.rs ONLY_JEV) until Jev is picked */
  const checkers = () => (r.when === 'jev' && r.model ? [{ value: 'jev:' + r.model, label: `${checkerName(r)} says yes to` }] : []);
  const kind = dropdown({
    label: 'Opens when', value: r.when === 'jev' && r.model ? 'jev:' + r.model : r.when === 'kind' ? 'kind:' + r.kind : r.when, cls: 'when-kind inline' + (r.when === 'jev' && r.model || !knownRule(r.when) ? ' warn' : ''),
    items: () => [...RULE_PICKS.flatMap(k => [k, ...(k.value === 'jev' ? checkers() : [])]),
      ...(knownRule(r.when) ? [] : [{ value: r.when, label: 'Unknown condition', sub: trunc(r.when || 'none', 16) }])],
    onChange: v => {
      const [when, more] = v.split(/:(.*)/s);
      r.when = when;
      if (when === 'jev') { r.question = r.question || ''; r.sure = r.sure || 0.8; if (more) r.model = more; else delete r.model; }
      if (when === 'kind') r.kind = KINDS[more] ? more : 'url';
      if (when === 'files') r.types = r.types || [];
      touch(); paintTrigger();
      refocus(`.when-kind[data-rule="${CSS.escape(r.id)}"]`, shelfHost);
    },
  });
  kind.dataset.rule = r.id;
  let field = null;
  if (r.when === 'contains') field = chipInput({ values: r.values, label: 'Words or addresses to look for', onChange: () => { touch(); paintWhenNote(); } });
  else if (r.when === 'files') {
    // "*.PDF" shows as it's saved: "pdf"
    field = chipInput({ values: r.types, label: 'File types', placeholder: 'Any type, or pdf, jpg…', onChange: () => {
      const n = normTypes(r.types), odd = n.join() !== r.types.join();
      r.types.splice(0, r.types.length, ...n);
      touch();
      if (!odd) return paintWhenNote();
      paintTrigger(); refocus(`.when-types[data-rule="${CSS.escape(r.id)}"] .ci-in`, shelfHost);
    } });
    field.classList.add('when-types'); field.dataset.rule = r.id;
  }
  else if (r.when === 'regex') field = patternField(r, () => { touch(); paintWhen(); })[0];
  else if (r.when === 'jev') field = h('input.input.when-q', { type: 'text', value: r.question || '', placeholder: 'For example: Is it code?', 'aria-label': `Question for ${checkerName(r)}`,
    oninput: e => { r.question = e.target.value; touch(); paintWhenNote(); } });
  const row = (cls, label, ...c) => h('div.lrow.when-f' + cls, h('span.nm', label), h('span.c', c));
  const { where, under } = cursorConds(r, () => { touch(); paintWhenNote(); });
  const fieldName = { contains: 'Words', files: 'File types', regex: 'Pattern', jev: 'Question' }[r.when];
  return h('div.when-rule.open', { 'data-rule': r.id }, line,
    row('.when-what', 'Selected', kind, r.when === 'jev' && r.model ? helpTip('Only Jev answers yes/no checks: pick Jev', false, 'Only Jev') : null,
      removable ? h('button.icon-btn.sm.when-x', { type: 'button', 'aria-label': 'Remove this condition', title: 'Remove',
        onclick: () => { S.settings.rules.splice(S.settings.rules.indexOf(r), 1); touch(); paintTrigger(); } }, ico('close', 14)) : null),
    row('.when-app', 'App', appsClearable(r, () => { touch(); paintWhenNote(); }, RULE_APPS)),
    row('.when-site', 'Site', siteChips(r, () => { touch(); paintWhenNote(); }, 'Any site, or youtube.com…')),
    row('.when-at', 'Cursor at', where), row('.when-over', 'Cursor over', under),
    field ? h('div.lrow.when-f.when-field', h('span.nm', fieldName), field) : null);
}
/* The pane's one note: its words, the rule it is about and whether that rule's field lacks its words or question */
function whenIssue(rg, rs) {
  const rules = S.settings.rules;
  const bare = rs.find(r => r.when === 'contains' && !r.values.length);
  if (bare) return { text: 'Add a word or address, or this never matches.', rule: bare, field: true };
  const asks = rs.find(r => r.when === 'jev' && !r.question.trim());
  if (asks) return { text: `Type a question for ${checkerName(asks)}.`, rule: asks, field: true };
  const odd = rs.find(r => !knownRule(r.when));
  if (odd) return { text: `Unknown condition “${trunc(odd.when || 'none', 16)}” never matches. Pick another.`, rule: odd };
  /* Copied files are text too (their paths), so an "any text" rule earlier also catches them; an off ring's rules are
     skipped, as are those of a ring left out of the shared keys; such a ring's own keys check only its own rules */
  for (const r of rg.shared === false ? [] : rs) {
    const by = rules.slice(0, rules.indexOf(r)).find(e => e.ring !== rg.id && !(e.apps && e.apps.length) && !(e.sites && e.sites.length) && !e.at && !e.under && !(ringById(e.ring) || {}).notApps && !(ringById(e.ring) || {}).off && (ringById(e.ring) || {}).shared !== false && (e.when === 'any' || (e.when === 'text' && r.when !== 'nothing') || (e.when === r.when && (r.when === 'nothing' || (r.when === 'files' && !normTypes(e.types).length)))));
    if (by) return { text: `“${trunc((ringById(by.ring) || {}).name || '', 20)}” comes first and catches this. Use Order: Earlier.`, rule: r };
  }
  const kinds = rs.filter(r => r.when === 'kind');
  if (kinds.length) {
    // the embedding model tells addresses and the rest apart; without it the rules and the language decide
    const e5 = S.builtin && S.builtin.ok && S.builtin.models.find(m => m.role === 'embed');
    if (S.builtin === undefined && !S.kindStatus) { S.kindStatus = true; builtinRefresh(() => paintWhenNote()); }
    if (e5 && (e5.state === 'none' || e5.state === 'partial')) return { text: `For addresses and better guesses, download ${e5.name} under Models.`, rule: kinds[0] };
    if (e5 && e5.state === 'downloading') return { text: `${e5.name} is downloading, for addresses and better guesses.`, rule: kinds[0] };
    const lang = kinds.find(r => r.kind === 'foreign' || r.kind === 'prose');
    if (lang) return { text: `Your languages: ${langNames()}. Change them under Settings.`, rule: lang };
  }
  return { text: '' };
}
const whenNote = (rg, rs) => whenIssue(rg, rs).text;
/* The user's languages as Rondell reads them (core::route::user_languages): settings.languages, else Windows' (also one
   Rondell can't tell apart, which then never counts as another language), else English */
const userLangs = () => (S.settings.languages.length ? S.settings.languages : S.winLangs && S.winLangs.length ? S.winLangs : ['en']);
const langName = c => LANGUAGES[c] || (() => { try { return new Intl.DisplayNames(['en'], { type: 'language' }).of(c); } catch (e) { return c; } })();
const langNames = () => userLangs().map(langName).join(', ');
/* After an edit that keeps the pane's controls (typing): the sentence, the rules' lines and the pane's note mark */
function paintWhenNote() {
  paintWhen();
  const wp = $('.when-pane .wp');
  if (!wp) return;
  // the rules' lines say what they check now
  $$('.when-rule[data-rule]', wp).forEach(e => { const r = S.settings.rules.find(x => x.id === e.dataset.rule); if (r) setKids($('.when-sum-t', e), ruleLine(r)); });
  placeWhenTip();
}

/* Commas, Enter and leaving the field turn typed text into chips */
/* Which apps: "Any app", or the exe names picked from the apps open now and the installed ones (Rondell: op programs) or
   browsed to (op appBrowse) */
const appName = exe => exe.replace(/\.exe$/i, '');
const appsLabel = apps => (!apps || !apps.length ? 'Any app' : apps.length === 1 ? `In ${appName(apps[0])}` : `In ${appName(apps[0])} +${apps.length - 1}`);
const appsMore = apps => appName(apps[0]) + (apps.length > 1 ? ` +${apps.length - 1}` : '');
/* Which list the chip edits: a rule's or pill's apps; a ring's notApps (never opens in them); Settings → System's
   excludedApps (Rondell leaves them alone; kept as [] when empty, as in the defaults) */
const ONLY_IN = { key: 'apps', label: appsLabel, title: 'Only in some apps', head: 'Only in these apps', reset: 'Any app' };
const RULE_APPS = { ...ONLY_IN, label: apps => (apps && apps.length ? appsMore(apps) : 'Any app') };   // (its row's label says "App")
const NOT_IN = { key: 'notApps', label: apps => (apps && apps.length ? appsMore(apps) : 'None'), title: 'Never opens in these apps', head: 'Not in these apps', reset: 'None' };
const EXCLUDED = { key: 'excludedApps', keep: true, label: apps => (apps && apps.length ? appsMore(apps) : 'None'), title: 'Their keys pass through, no ring opens', head: 'Excluded apps', reset: 'None' };
// an entry's exe name, what an apps list saves (an installed one's from its Window value; none: it has no exe)
const appExe = a => a.exe || (a.window ? normApps([a.window])[0] : null);
let appBrowseWait = null;
/* a picked app's icon: an open one's own, else its program's, asked by an installed one's run value as the pickers' rows
   (programIcon may not find the exe's name alone). Until the app lists are in (asked once), the glyph is swapped then */
function appLead(exe) {
  const L = progLists, a = L && L.open.find(o => o.exe === exe);
  if (a) return appIcon(a.icon, appPaths[exe] || exe);
  const i = L && L.installed.find(o => appExe(o) === exe);
  const g = appIcon(null, (i && i.run) || appPaths[exe] || exe);
  if (!L || L.pending) {
    if (!L && !progAsked) { progAsked = true; host.post({ op: 'programs' }); }
    programsWait.push(() => { if (g.isConnected && progLists && !progLists.pending) g.replaceWith(appLead(exe)); });
  }
  return g;
}
/* dd: the dropdown's look (the Opens when pane's rows, beside its dropdowns), else the value chip's */
function appsButton(owner, onChange, kind = ONLY_IN, dd = false) {
  const k = kind.key;
  // the first picked app's icon
  const kids = () => [owner[k] && owner[k].length ? appLead(owner[k][0]) : ico('app', 14),
    dd ? h('span.dd-label', kind.label(owner[k])) : kind.label(owner[k]), dd ? h('span.dd-caret', ico('chevdown', 16)) : h('span.caret', ico('chevdown', 12))];
  const b = h(dd ? 'button.dd.inline.apps-b' : 'button.chip.apps-b', { type: 'button', 'aria-haspopup': 'dialog', title: kind.title,
    onclick: () => openAppsPicker(b, owner, () => { b.paint(); onChange(); }, kind) },
  kids());
  b.paint = () => setKids(b, kids());
  return b;
}
/* The Opens when pane's chips: a × beside one with apps (shown on hover or focus) clears them, an Undo of its own; it's in
   the page only while there are apps. Its row is right-aligned, so the × leads and the chip stays flush right */
function appsClearable(owner, onChange, kind = ONLY_IN) {
  const has = () => !!(owner[kind.key] && owner[kind.key].length);
  const x = h('button.icon-btn.round.apps-x', { type: 'button', 'aria-label': kind === NOT_IN ? 'Clear Not in apps' : 'Clear apps',
    onclick: () => { undoBreak(); delete owner[kind.key]; b.paint(); x.remove(); b.focus(); onChange(); } }, ico('close', 12));
  const b = appsButton(owner, () => { if (!has()) x.remove(); else b.before(x); onChange(); }, kind, true);
  return h('span.apps-c', !has() ? b : [x, b]);   // (one unit: a wrapping line never strands the ×)
}
function openAppsPicker(anchor, owner, onChange, kind = ONLY_IN) {
  if (popupOpenFor(anchor)) { closePopup(true); return; }
  const k = kind.key, list = owner[k] ? owner[k].slice() : [];
  const commit = () => { const v = normApps(list); list.splice(0, list.length, ...v); if (v.length || kind.keep) owner[k] = v.slice(); else delete owner[k]; onChange(); };
  // every app (open now, installed), the picked ones first (as they were on opening, so a row stays put when unchecked);
  // the window's title is the row's tooltip; rows only (a list has no headings), the popup's head names it
  const top = list.slice();
  // Browse…: an .exe from the Open dialog joins the picked ones (an app not installed or open has no row of its own)
  const browse = () => {
    appBrowseWait = path => {
      const exe = normApps([path])[0];
      appPaths[exe] = path;
      list.push(exe);
      if (!top.includes(exe)) top.push(exe);
      commit();
      if (popupOpenFor(anchor)) { ol.fill(); placePopup(); }
    };
    host.post({ op: 'appBrowse' });
  };
  const ol = optList({ mode: 'check', label: kind.head, search: true, selected: exe => list.includes(exe), head: [h('div.dd-sec', kind.head)],
    groups: () => appRows(appExe, top),
    onPick: it => { if (list.includes(it.value)) list.splice(list.indexOf(it.value), 1); else list.push(it.value); commit(); ol.fill(); },
    footer: [{ label: 'Browse…', icon: () => libIcon('folder', 16), onClick: browse }, { label: kind.reset, icon: 'reset', onClick: () => { list.splice(0); commit(); closePopup(true); } }] });
  ol.el.setAttribute('role', 'dialog'); ol.el.setAttribute('aria-label', kind.head);
  openList(anchor, ol);
  programsWait.push(() => { if (popupOpenFor(anchor)) { ol.fill(); placePopup(); } });
  host.post({ op: 'programs' });
}
/* Where and Under (a rule's or pill's at and under: state.js normAt, normUnder): where the cursor was as the press began and
   what it was over. Each a compact dropdown with its pick beside it (a corner, an edge, a monitor, Draw for a drawn area;
   an app's window: its apps chip); Anywhere and Anything remove the field. One helper for the rule rows and the pill editor */
let screens = null, screensWait = [];   // the monitors (op monitors: {id, name, primary, w, h})
function onMonitors(m) {
  screens = (Array.isArray(m.monitors) ? m.monitors : []).filter(d => d && typeof d.id === 'string' && d.id);
  screensWait.splice(0).forEach(f => f());
}
const askScreens = then => { screensWait.push(then); host.post({ op: 'monitors' }); };
// a monitor's name: the host's, else its device's number ("\\.\DISPLAY2": Display 2)
const screenName = id => { const d = (screens || []).find(x => x.id === id), n = /(\d+)$/.exec(id); return d ? d.name || id : n ? `Display ${n[1]}` : 'A monitor'; };
const WHERE = [['', 'Anywhere'], ['corner', 'Corner'], ['edge', 'Edge'], ['monitor', 'Monitor'], ['region', 'Drawn area']];
const CORNER_NAMES = { 'top-left': 'Top left', 'top-right': 'Top right', 'bottom-left': 'Bottom left', 'bottom-right': 'Bottom right' };
const EDGE_NAMES = { top: 'Top', bottom: 'Bottom', left: 'Left', right: 'Right' };
const UNDER = [['', 'Anything'], ['taskbar', 'Taskbar'], ['desktop', 'Desktop'], ['titlebar', 'Title bar'], ['app', 'An app’s window']];
const UNDER_APP = { key: 'apps', label: apps => (apps && apps.length ? appsMore(apps) : 'Pick apps'), title: 'Over these apps’ windows', head: 'Over these apps', reset: 'Anything' };
// the sentence's words: " at the top left corner", " on Display 2", " in a drawn area", " over the taskbar"
const cursorBits = (o, b = x => x) => [
  ...(!o.at ? [] : o.at.area === 'corner' ? [' at the ', b(CORNER_NAMES[o.at.corner].toLowerCase() + ' corner')] : o.at.area === 'edge' ? [' at the ', b(EDGE_NAMES[o.at.edge].toLowerCase() + ' edge')]
    : o.at.area === 'monitor' ? [' on ', b(screenName(o.at.monitor))] : [' in ', b('a drawn area')]),
  ...(!o.under ? [] : [' over ', b(o.under.what === 'app' ? appsMore(o.under.apps) : o.under.what === 'titlebar' ? 'a title bar' : 'the ' + o.under.what)])];
function cursorConds(owner, onChange) {
  const where = h('span.cc.cc-w'), under = h('span.cc.cc-u');
  let pending = false;   // An app's window picked, no app yet (under is set once one is)
  // a repaint keeps the focus on the same control (else on the dropdown)
  const repaint = (el, kids) => {
    const a = document.activeElement, was = el.contains(a), had = was && ['cc-pick', 'cc-draw', 'apps-b'].find(c => a.classList.contains(c));
    setKids(el, kids());
    if (was) (had && $('.' + had, el) || $('.dd', el)).focus({ preventScroll: true });
  };
  const paintWhere = () => repaint(where, () => {
    const at = owner.at, area = at ? at.area : '';
    const set = v => { owner.at = v; onChange(); };
    const main = dropdown({ label: 'Where', value: area, cls: 'inline cc-at', items: () => WHERE.map(([value, label]) => ({ value, label })),
      onChange: v => {
        if (v === area && v !== 'region') return;
        if (!v) { delete owner.at; paintWhere(); onChange(); }
        else if (v === 'corner' || v === 'edge') { owner.at = v === 'corner' ? { area: v, corner: 'top-left' } : { area: v, edge: 'top' }; paintWhere(); onChange(); }
        else if (v === 'monitor') {
          const take = () => { const d = (screens || []).find(x => x.primary) || (screens || [])[0]; if (d) owner.at = { area: v, monitor: d.id }; paintWhere(); onChange(); };
          if (screens) take(); else askScreens(take);
        } else draw();
      } });
    let pick = null;
    if (area === 'corner') pick = dropdown({ label: 'Corner', value: at.corner, cls: 'inline cc-pick', items: () => CORNERS.map(c => ({ value: c, label: CORNER_NAMES[c] })), onChange: v => set({ area, corner: v }) });
    else if (area === 'edge') pick = dropdown({ label: 'Edge', value: at.edge, cls: 'inline cc-pick', items: () => EDGES.map(c => ({ value: c, label: EDGE_NAMES[c] })), onChange: v => set({ area, edge: v }) });
    else if (area === 'monitor') {
      // a saved monitor that isn't connected now shows by its name
      const gone = () => ((screens || []).some(d => d.id === at.monitor) ? [] : [{ value: at.monitor, label: screenName(at.monitor), sub: 'Not connected' }]);
      pick = dropdown({ label: 'Monitor', value: at.monitor, cls: 'inline cc-pick', onOpen: refill => askScreens(refill),
        items: () => [...(screens || []).map(d => ({ value: d.id, label: d.name || d.id, sub: d.w && d.h ? `${d.w}×${d.h}` : '' })), ...gone()],
        onChange: v => set({ area, monitor: v }) });
    } else if (area === 'region') pick = h('button.btn.cc-draw', { type: 'button', onclick: draw }, 'Draw');   // (30 px, the dropdowns' height)
    return [main, pick];
  });
  // a drawn area: kept on release, the old one (or none: Where as it was) on Escape or Cancel
  const draw = () => regionDialog(owner.at && owner.at.area === 'region' ? owner.at : null, v => { if (v) owner.at = v; paintWhere(); if (v) onChange(); });
  const paintUnder = () => repaint(under, () => {
    const u = owner.under, what = u ? u.what : pending ? 'app' : '';
    const main = dropdown({ label: 'Under', value: what, cls: 'inline cc-under', items: () => UNDER.map(([value, label]) => ({ value, label })),
      onChange: v => {
        if (v === what) return;
        pending = v === 'app';
        const had = !!owner.under;
        if (!v || pending) delete owner.under; else owner.under = { what: v };
        paintUnder();
        if (!pending || had) onChange();   // (the old one's removal is saved even if no app is picked)
        if (pending) $('.apps-b', under).click();
      } });
    if (what !== 'app') return [main];
    // the chip's list; under holds it while it has an app (Anything, the picker's reset, clears it)
    const box = { apps: u ? u.apps.slice() : [] };
    const chip = appsButton(box, () => {
      if (box.apps && box.apps.length) owner.under = { what: 'app', apps: box.apps.slice() }; else delete owner.under;
      onChange();
      queueMicrotask(() => { if (!owner.under && !popupOpenFor(chip)) { pending = false; paintUnder(); } });
    }, UNDER_APP, true);   // (a dropdown, as Under beside it)
    return [main, chip];
  });
  if (!screens && owner.at && owner.at.area === 'monitor') askScreens(() => { if (where.isConnected) paintWhere(); });   // (its name)
  paintWhere(); paintUnder();
  return { where, under };
}
/* Drawn area: the window covers its monitor (coverModal) and a drag draws the area; letting go keeps it as fractions of
   that monitor (the cover fills it: clientX / innerWidth, 4 decimals). The old one shows until a drag starts. onDone(null):
   Escape or Cancel */
function regionDialog(old, onDone) {
  let mon = '', from = null, kept = null;
  const box = h('div.region-box'), hint = h('span.region-hint', 'Draw here');
  const pane = h('div.gest-cv.region-cv', { role: 'img', 'aria-label': 'Drawing area' }, box, hint);
  const show = r => {
    box.hidden = !r; hint.hidden = !!r;
    if (r) Object.assign(box.style, { left: r[0] * 100 + '%', top: r[1] * 100 + '%', width: (r[2] - r[0]) * 100 + '%', height: (r[3] - r[1]) * 100 + '%' });
  };
  // within a pixel of the cover's edge: the edge itself (the last pixel's clientX / innerWidth is under 1)
  const fr = (v, n) => (v <= 1 ? 0 : v >= n - 1 ? 1 : Math.round(Math.min(1, Math.max(0, v / n)) * 1e4) / 1e4);
  const rectTo = e => [fr(Math.min(from.x, e.clientX), innerWidth), fr(Math.min(from.y, e.clientY), innerHeight), fr(Math.max(from.x, e.clientX), innerWidth), fr(Math.max(from.y, e.clientY), innerHeight)];
  pane.addEventListener('pointerdown', e => {
    if (e.button !== 0 || from) return;
    pane.setPointerCapture(e.pointerId);
    from = { x: e.clientX, y: e.clientY }; show(rectTo(e));
  });
  pane.addEventListener('pointermove', e => { if (from) show(rectTo(e)); });
  pane.addEventListener('pointerup', e => {
    if (!from) return;
    const r = rectTo(e), big = Math.abs(e.clientX - from.x) >= 8 && Math.abs(e.clientY - from.y) >= 8;
    from = null;
    // a click or a twitch keeps what was there
    if (!big || !mon) return show(old && old.rect);
    kept = { area: 'region', monitor: mon, rect: r };
    dlg.close();
  });
  pane.addEventListener('pointercancel', () => { from = null; show(old && old.rect); });
  const dlg = coverModal({ title: 'Drawn area', body: [pane], onMonitor: m => { mon = m; },
    actions: [{ label: 'Cancel', kind: 'ghost' }], onClose: () => onDone(kept) });
  show(old && old.rect);
}
function chipInput({ values, label, onChange, placeholder = 'For example: youtube.com' }) {
  const inp = h('input.ci-in', { type: 'text', 'aria-label': label, autocomplete: 'off', spellcheck: 'false' });
  const wrap = h('div.chip-input', { onclick: e => { if (e.target === wrap) inp.focus(); } }, inp);
  const paint = () => {
    $$('.token', wrap).forEach(c => c.remove());
    values.forEach((v, i) => inp.before(h('span.token', h('span.vt', v),
      h('button.icon-btn', { type: 'button', 'aria-label': `Remove ${v}`, onclick: () => { values.splice(i, 1); paint(); onChange(); inp.focus(); } }, ico('close', 12)))));
    inp.placeholder = values.length ? 'Add more' : placeholder;
  };
  const commit = () => {
    const add = inp.value.split(/[,\n]/).map(s => s.trim()).filter(s => s && !values.some(v => v.toLowerCase() === s.toLowerCase()));
    inp.value = '';
    if (!add.length) return;
    values.push(...new Set(add));
    paint(); onChange();
  };
  inp.addEventListener('keydown', e => {
    if (e.key === 'Enter' || e.key === ',') { e.preventDefault(); commit(); }
    else if (e.key === 'Backspace' && !inp.value && values.length) { values.pop(); paint(); onChange(); }
  });
  inp.addEventListener('input', () => { if (/[,\n]/.test(inp.value)) commit(); });
  inp.addEventListener('blur', commit);
  paint();
  return wrap;
}
/* A rule's, an If's or Show it when's sites (normSites): chips of hosts. A typed link or www. name becomes its host and what
   is no site goes, by a repaint that keeps the focus in the field when it was there */
function siteChips(owner, onChange, placeholder) {
  const values = (owner.sites || []).slice();
  const el = chipInput({ values, label: 'Sites', placeholder, onChange: () => {
    const n = normSites(values);
    if (n.length) owner.sites = n; else delete owner.sites;
    if (n.join() !== values.join()) {
      const back = el.contains(document.activeElement), fresh = siteChips(owner, onChange, placeholder);
      el.replaceWith(fresh);
      if (back) $('.ci-in', fresh).focus();
    }
    onChange();
  } });
  return el;
}

/* The browser's regex is not PCRE, so only plain mistakes are flagged */
const PCRE_ONLY = /\(\?>|\(\?\||\(\?P|\(\?[a-zA-Z]+\)|\\[AZzhKRGQE]|[*+?}]\+|\[\[:/;
function patternCheck(p) {
  if (!p.trim()) return { kind: 'info', text: '' };
  try { new RegExp(p.replace(/^[imsxADJUXSC]+\)/, '')); return { kind: 'ok', text: '' }; }
  catch (e) {
    if (PCRE_ONLY.test(p)) return { kind: 'info', text: "Can't check this one here, but it may still be fine." };
    return { kind: 'bad', text: 'This pattern looks broken: ' + String(e.message).split('/: ').pop() };
  }
}
/* The pattern's input, then a broken one's warn mark (and the input's warn rim), or a ? where this page can't check it */
function patternField(r, onEdit = touch) {
  const bad = helpTip('', false, 'Broken pattern'), odd = helpTip("Can't check this one here, but it may still be fine.");
  const inp = h('input.input.mono', {
    type: 'text', value: r.pattern, 'aria-label': 'Pattern', placeholder: 'For example: ^https?://', title: 'Start it with i) to ignore case', autocomplete: 'off', spellcheck: 'false',
    oninput: () => { r.pattern = inp.value; onEdit(); paint(); },
  });
  function paint() {
    const v = patternCheck(r.pattern);
    inp.classList.toggle('warn', v.kind === 'bad');
    sayTip(bad, v.kind === 'bad' ? v.text : '');
    odd[0].hidden = v.kind !== 'info' || !v.text;
  }
  paint();
  return [h('div.pat.tip-in', inp, bad, odd)];
}

/* A shortcut (a key or a gesture) belongs to one ring or pill: copies get none. A copy looks, sounds and hides the cursor as its source does. */
function copyRing(src, name) {
  // all of the ring's own (look, sound, cursor, pick, icons only, its named look, not-in apps …) but its id, name, rules
  // (a library ring's) and shortcuts
  const { id, name: was, tap, pills, rules, hotkeys, gesture, ...own } = clone(src);
  const g = { ...own, id: uid('ring'), name, tap: 'ring', pills };
  g.pills.forEach((p, i) => { const id = uid(); if (src.pills[i].id === src.tap) g.tap = id; p.id = id; delete p.hotkey; delete p.gesture; delete p.abbrev; });
  return g;
}
/* A sub ring: no rules, only its pill opens it. "Ring", or "Ring 2"… when the ring it sits in has one already. It looks,
   sounds, hides the cursor and picks as the ring it sits in. */
function subRing(from) {
  const used = new Set(S.settings.rings.filter(g => parentRing(g) === from).map(g => g.name));
  let name = 'Ring', k = 2;
  while (used.has(name)) name = `Ring ${k++}`;
  const g = { id: uid('ring'), name, tap: 'ring', pills: [], ...newRingStyle(from || undefined) };
  S.settings.rings.push(g);
  touch();
  return g;
}
/* The pills (in any ring) whose "Open a ring" step opens this one */
const openersOf = id => S.settings.rings.flatMap(g => g.pills.filter(p => pillSteps(p).some(st => st.type === 'ring' && st.ring === id)));
/* A sub ring and the folder pill that opens it have one name: renaming it renames its folder pills (every one when only
   one opens it; with several, those named as it was or not at all). The pill's side: the editor's Name (ownSub) */
function renameRing(rg, v) {
  const was = rg.name, ps = parentRing(rg) ? openersOf(rg.id).filter(p => folderTarget(p) === rg) : [];   // (a ring with rules keeps its own)
  rg.name = v;
  for (const p of ps) if (ps.length === 1 || !p.label || p.label === was) p.label = v;
}
/* A sub ring is a ring some pill opens and that has no conditions of its own: the nav lists it under the first ring whose
   pill opens it, and its page says where it lives. A ring with conditions stays on top even when a pill opens it. */
const parentRing = g => (rulesFor(g.id).length ? null
  : S.settings.rings.find(r => r !== g && r.pills.some(p => pillSteps(p).some(st => st.type === 'ring' && st.ring === g.id))) || null);
/* Active turned on: the sub rings its pills lead to wake too, at any depth (a pasted ring's land off, and a folder pill to an
   off ring is hidden). A ring with rules answers to its own Active, and what's past it stays as it is */
function wakeSubs(rg, seen = new Set([rg])) {
  for (const st of rg.pills.flatMap(p => keptSteps(p.steps))) {
    const to = st.type === 'ring' && ringById(st.ring);
    if (!to || seen.has(to) || rulesFor(to.id).length) continue;
    seen.add(to);
    delete to.off;
    wakeSubs(to, seen);
  }
}
/* The nav's rings in order, each with its depth: sub rings follow their parent (rings that open each other have no top: shown as they are) */
function ringTree() {
  const rs = S.settings.rings, par = new Map(rs.map(g => [g, parentRing(g)])), out = [], seen = new Set();
  const add = (g, depth) => { if (seen.has(g)) return; seen.add(g); out.push({ g, depth }); rs.filter(c => par.get(c) === g).forEach(c => add(c, depth + 1)); };
  rs.filter(g => !par.get(g)).forEach(g => add(g, 0));
  rs.forEach(g => add(g, 0));
  return out;
}
/* A folder pill: its one step opens a ring. Clicking it goes to that ring */
const folderTarget = p => (p && p.steps.length === 1 && p.steps[0].type === 'ring' && ringById(p.steps[0].ring)) || null;
/* The sub ring a removed folder pill takes with it: one nothing else opens */
const ownSub = p => { const sub = folderTarget(p); return sub && parentRing(sub) && openersOf(sub.id).every(o => o === p) ? sub : null; };
function createRing(name, fromId) {
  const src = fromId && ringById(fromId);
  const g = src ? copyRing(src, name) : { id: uid('ring'), name, tap: 'ring', pills: [], ...newRingStyle() };
  S.settings.rings.push(g);
  // a copy opens as its source does: its rules, copied right after the source's and its earlier copies' (so it's listed
  // after them: copy, copy 2); a ring with none of its own (new, or a sub ring's copy) gets a contains rule before the catch-alls
  const own = src ? rulesFor(src.id) : [], rs = S.settings.rules;
  const isCopy = r => {   // a name copyName gives src: its stem cut to fit the tail, as there
    const n = (ringById(r.ring) || {}).name || '', tail = / copy( \d+)?$/.exec(n);
    return r.ring !== g.id && !!tail && trunc(src.name || 'Untitled ring', 28 - tail[0].length) + tail[0] === n;
  };
  let at = own.length ? rs.indexOf(own[own.length - 1]) + 1 : -1;
  while (at > 0 && at < rs.length && isCopy(rs[at])) at++;
  if (own.length) rs.splice(at, 0, ...own.map(r => ({ ...clone(r), id: uid('rule'), ring: g.id })));
  else S.settings.rules.splice(catchAllAt(), 0, normRule({ when: 'contains', ring: g.id }));
  orderRings();
  touch();
  return g;
}
/* New (Name, Start from: Empty or a copy) or Paste (the paste field).
   A pasted ring comes in as Add pill's pill does (readPaste, its review), off, and shows itself (addSharedRing), so
   onCreate is for a made ring only; onPaste(ring), if given, is where a pasted one goes instead (Shortcuts lists it) */
function newRingDialog({ onCreate, onPaste }) {
  let src = '', pasting = false, dlg;
  const nameId = nid('f');
  const ok = () => dlg.btns[dlg.btns.length - 1];
  const sync = () => { if (dlg) ok().disabled = !(pasting ? paste.ta : name).value.trim(); };
  const name = h('input.input', {
    id: nameId, type: 'text', maxlength: '28', placeholder: 'For example: Work', autocomplete: 'off', oninput: sync,
    onkeydown: e => { if (e.key === 'Enter') { e.preventDefault(); ok().click(); } },
  });
  const paste = pasteField('A ring someone shared with “Copy as text”');
  paste.ta.addEventListener('input', sync);
  // the error line in the field; hidden while empty, or the field's grid leaves a gap under the text box
  paste.err.hidden = true;
  paste.field.append(paste.err);
  const say = t => { paste.err.hidden = false; paste.say(t); };
  const nameField = h('div.field', h('label', { for: nameId }, 'Name'), name);
  const dd = dropdown({
    id: nid('f'), value: src, label: 'Start from',
    items: () => [{ value: '', label: 'Empty' }, ...S.settings.rings.map(g => ({ value: g.id, label: `Copy of ${g.name || 'Untitled ring'}` }))],
    onChange: v => { src = v; },
  });
  const fromField = h('div.field', h('label', { for: dd.id }, 'Start from'), dd);
  // only the shown tab's fields are in the sheet (its fields are what it shows); each keeps what was typed
  const seg = segmented({
    options: [{ value: 'new', label: 'New' }, { value: 'paste', label: 'Paste' }], value: 'new', label: 'New ring from', cls: 'fill nr-tabs',
    onChange: v => {
      pasting = v === 'paste';
      if (pasting) { nameField.remove(); fromField.remove(); body.append(paste.field); } else { paste.field.remove(); body.append(nameField, fromField); }
      ok().textContent = pasting ? 'Add ring' : 'Create ring';
      sync();
      // a click goes on into the field (after the segmented control focuses its pick); arrow keys stay on the tabs
      if (byPointer) setTimeout(() => (pasting ? paste.ta : name).focus(), 0);
      byPointer = false;
    },
  });
  let byPointer = false;
  seg.addEventListener('pointerdown', () => { byPointer = true; });
  const body = h('div', seg, nameField, fromField);
  dlg = openModal({
    title: 'New ring', at: document.activeElement, body,
    actions: [{ label: 'Cancel', kind: 'ghost' }, { label: 'Create ring', kind: 'primary', onClick: () => {
      if (!pasting) { onCreate(createRing(name.value.trim(), src)); return; }
      const r = readPaste(paste.ta.value, 'ring');
      if (r.error) { say(r.error); return false; }
      dlg.close();
      reviewPaste(r, () => addSharedRing(r, onPaste));
    } }],
  });
  sync();
  setTimeout(() => name.focus(), 30);   // Name first, as before the tabs (openModal would pick the tab)
}
function deleteRing(rg) {
  const np = rg.pills.length, par = parentRing(rg);
  // a sub ring's folder pills go with it (the question names them; other pills that open it stay, "it's gone")
  const folders = par ? openersOf(rg.id).filter(p => folderTarget(p) === rg) : [];
  const where = [...new Set(folders.map(p => ringOfPill(p.id).name || 'Untitled ring'))].map(n => trunc(n, 22)).join(' and ');
  const also = folders.length ? `, and the pill${folders.length === 1 ? '' : 's'} that open${folders.length === 1 ? 's' : ''} it in ${where}` : '';
  confirmDialog({
    at: document.activeElement, title: `Delete “${trunc(rg.name || 'Untitled ring', 28)}”?`, text: `The ring and its ${np} pill${np === 1 ? '' : 's'} will be removed${also}.`, okLabel: 'Delete ring', danger: true,
    onOk: () => {
      // its toast's Undo puts back only what went: the ring at its place, its rules at theirs, its folder pills
      const was = S.ringId, at = S.settings.rings.indexOf(rg);
      const rules = S.settings.rules.map((r, i) => [i, r]).filter(([, r]) => r.ring === rg.id);
      const fs = folders.map(p => { const o = ringOfPill(p.id); return { o, p, idx: o.pills.indexOf(p), at: ringOrder(o).indexOf(p), tap: o.tap === p.id }; });
      for (const f of fs) { f.o.pills.splice(f.o.pills.indexOf(f.p), 1); if (f.tap) f.o.tap = 'ring'; }
      S.settings.rings = S.settings.rings.filter(x => x !== rg);
      syncRules();
      // (its page gives way to the ring it sat in)
      if (S.ringId === rg.id) { S.ringId = par ? par.id : S.settings.rings[0] ? S.settings.rings[0].id : ''; S.pillId = ''; }
      touch(); paintRings();
      const back = () => {
        if (ringById(rg.id)) return;
        const live = fs.filter(f => S.settings.rings.includes(f.o) && !f.o.pills.includes(f.p));
        // a parent filled up meanwhile: its folder pill would have no place, and the ring no way in; the Undo waits for room
        const full = live.find(f => f.at >= 0 && !f.tap && !ringRoom(f.o));
        if (full) { toast({ text: `${trunc(full.o.name || 'Untitled ring', 22)} is full: make room, then bring back “${trunc(rg.name || 'Untitled ring', 22)}”`, ms: 10000, action: { label: 'Undo', onClick: back } }); return; }
        S.settings.rings.splice(Math.min(at, S.settings.rings.length), 0, rg);
        for (const [i, r] of rules) S.settings.rules.splice(Math.min(i, S.settings.rules.length), 0, r);
        for (const f of live) {
          f.p.slot = '';
          f.o.pills.splice(Math.min(f.idx, f.o.pills.length), 0, f.p);
          if (f.at >= 0) insertPill(f.o, f.p, f.at);
          if (f.tap) f.o.tap = f.p.id;
        }
        if (ringById(was)) S.ringId = was;
        S.pillId = '';
        touch(); keepPlaces(); renderPage();   // (saved back, as the delete was)
      };
      toast({ text: `Deleted “${trunc(rg.name || 'Untitled ring', 22)}”`, ms: 7000, action: { label: 'Undo', onClick: back } });
    },
  });
}

/* ---------- Rings: the whole window is the ring, a shelf of ready-made pills beside it.
   A pill opens in the full-window editor: S.pillId is the open pill. ---------- */
function renderRings(root) {
  if (!ringById(S.ringId) && S.settings.rings[0]) S.ringId = S.settings.rings[0].id;
  ringsHost = h('div.rb');
  setKids(root, ringsHost);
  paintRings();
}

/* keep: another ring shown in place (showRing), with the tab the pane showed ('' for the trigger's pane or Replace). The
   pane's node stays (focus, scroll); only a tab that shows the ring (Edit ring, its stage at rest) repaints, and what
   gave way shows at once. */
function paintRings(keep = null) {
  if (ringRO) ringRO.disconnect();
  if (!ringsHost || !ringsHost.isConnected) return;
  const rg = curRing(), pane = keep != null && rg && !S.pillId ? $(':scope > aside.insp', ringsHost) : null;
  stageWas = ringFit && ringFit.querySelector('.ring-stage');
  ringFit = tapHost = whenHost = pillHost = shelfHost = null;
  const add = h('button.icon-btn', { type: 'button', 'aria-label': 'New ring', title: 'New ring',
    onclick: () => newRingDialog({ onCreate: g => { S.ringId = g.id; S.pillId = ''; paintRings(); } }) }, ico('plus', 16));
  paintNav();
  if (!rg) {
    ringsHost.className = 'rb';
    setKids(ringsHost, h('div.page-top.drag-zone', h('h2', 'Rings')),
      h('div.canvas', h('div.rings-empty', h('p', 'No rings yet.'), h('button.btn.primary', { type: 'button', onclick: () => add.click() }, ico('plus', 16), 'New ring'))));
    return;
  }
  if (S.pillId && !rg.pills.some(p => p.id === S.pillId)) S.pillId = '';
  syncPlaces();
  if (S.pillId) { renderEditor(rg, rg.pills.find(p => p.id === S.pillId)); return; }
  editorHooks = {}; previewPaint = pillColorPaint = tryPaint = null;   // no editor's closures left to repaint
  if (S.shelf && S.shelfRing !== rg.id) { S.shelf = false; S.replaceId = ''; S.addTap = false; }   // Replace and the quick tap's shelf belong to their ring
  if (S.when && S.whenRing !== rg.id) S.when = false;   // so does the trigger's pane
  ringsHost.className = 'rb has-pane';
  // the rings are in the left nav; here the ring's name alone (its menu is in Edit ring: paintLook)
  // a sub ring shows just its own name (the nav nests it under its parent)
  const title = h('h2.rb-title', trunc(rg.name || 'Untitled ring', 40));
  whenHost = h('div.when');
  ringFit = h('div.ring-fit');
  tapHost = h('div.tap-slot');
  agentHost = h('div.agent');
  // the right pane, always open: Add pill and Edit ring, or Replace (a pill's editor takes the whole page instead)
  shelfHost = pane || h('aside.insp');
  const top = h('div.rb-top.page-top.drag-zone', title), main = h('div.rb-main.canvas',
    h('section.rb-stage', { 'aria-label': 'Ring' }, ringFit),
    tapHost,
    undoButton(), saveBar()), builder = h('div.ag-wrap', agentHost);
  if (pane) { for (const e of [...ringsHost.children]) if (e !== pane) e.remove(); pane.before(top, whenHost, main, builder); }
  else setKids(ringsHost, top, whenHost, main, builder, shelfHost);
  ringRO = new ResizeObserver(fitRing);
  ringRO.observe(ringFit);
  paintWhen();
  paintAgent();
  paintRing();
  if (!pane) { paintShelf(); return; }
  lookRest = true;   // (Edit ring's stage doesn't replay for another ring)
  if (keep !== S.pane) paintShelf();   // (at once: no slide-in or card stagger)
  else if (keep === 'edit') { const y = pane.scrollTop; paintShelf(); pane.scrollTop = y; }
  lookRest = false;
}

/* How far the ring reaches from its centre, in the stage's px: its real pills as ringLayout places them, a hovered name's
   tag beyond them (nameTagAt may pick any side; about 7 px a character), a sphere's whole stage; plus the room the native
   ring keeps to a screen's edge (app.rs MARGIN). */
const RING_MARGIN = 12;
function ringReach(order) {
  const L = ringLook();
  if (L.formation === 'sphere') { const g = sphereGeom(L, 0); return { x: g.w / 2, up: g.cy, down: g.h - g.cy }; }
  const ws = order.map(pillW), pos = ringLayout(ws);
  let x = 0, y = 0;
  pos.forEach((q, i) => {
    const tag = L.hoverName && onlyIcon(order[i]) && order[i].label;
    x = Math.max(x, Math.abs(q.x) + ws[i] / 2 + (tag ? TAG_GAP + Math.min(240, tag.length * 7 + 26) : 0));
    y = Math.max(y, Math.abs(q.y) + pillH(order[i]) / 2 + (tag ? TAG_GAP + 28 : 0));
  });
  return { x: x + RING_MARGIN, up: y + RING_MARGIN, down: y + RING_MARGIN };
}
/* The ring at the native ring's size, so it looks as it will; smaller only where the window can't hold its real pills. A
   line is kept over the stage, as the count (.ring-count) sits in the canvas's top right corner. */
const COUNT_H = 20;
/* Undo and Discard / Save sit in the canvas's foot corners, beside the quick tap. When the slot, as wide as the look makes it, leaves
   them no room (or none shows, so the ring reaches the foot) the canvas keeps a row for them under it. Whether they show doesn't
   count: the ring and the slot don't move on the first edit */
const FOOT_ROOM = 174;   // (16 + Discard and Save's 142 + a gap, the wider corner; the slot is centred)
function placeFoot() {
  if (!tapHost || !tapHost.isConnected) return;
  const main = tapHost.parentElement;
  main.classList.toggle('foot-row', tapHost.hidden || !tapHost.firstElementChild || tapHost.getBoundingClientRect().left - main.getBoundingClientRect().left < FOOT_ROOM);
}
function fitRing() {
  if (!ringFit || !ringFit.isConnected) return;
  fitWhen();   // (the canvas's width: the row's keys)
  placeFoot();
  const stage = ringFit.querySelector(':scope > .ring-stage');
  if (!stage) return;
  const w = ringFit.clientWidth, ht = ringFit.clientHeight || STAGE_H;
  const r = ringReach(ringOrder(curRing())), tall = r.up + r.down;
  const s = Math.max(.45, Math.min(1, w / (2 * r.x), (ht - COUNT_H) / tall));
  // (the stage is the widest this look gets, so it may outgrow the fit, which clips it: what's placed is the ring's centre)
  const top = Math.round(Math.max(COUNT_H, (ht - tall * s) / 2) + (r.up - STAGE_CY) * s);
  stage.style.transform = `translateX(-50%) scale(${s})`;
  stage.style.top = top + 'px';
}
function refreshPills() {
  if (previewPaint) previewPaint();   // (a library pill's editor on Shortcuts too)
  if (S.page !== 'rings') return;
  if (ringFit && ringFit.isConnected) paintRing();
  if (formsPaint) formsPaint();   // a layout holding fewer than the ring has is off
}
