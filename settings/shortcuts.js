/* Settings page (its scripts share one scope: see base.js): mouse gestures, shortcut controls, the player and sound pickers, Settings → Media and the Shortcuts page. */
'use strict';

/* Mouse gestures (docs/hotkeys-and-gestures.md; normGesture): a shortcut control's gesture chip shows the drawing in small, or
   + Gesture, and opens the recorder (gestureDialog): the Settings window covers its monitor and the screen is the canvas.
   The page resamples the stroke to 64 points along its length and scales them to 0–1000 on the larger side, centred,
   so what is saved is what the canvas shows. The recorder works on a draft: only Done and Remove change the settings. */
const GESTURE_N = 64, GESTURE_MIN_PX = 60;   // pure::GESTURE_MIN_PX: Rondell takes no smaller stroke (60 px at 100 %, so 60 CSS px)
/* The polyline as GESTURE_N points evenly spaced along its length, its ends kept (pure::gesture_resample) */
function gestureResample(raw) {
  const len = [0];
  for (let i = 1; i < raw.length; i++) len.push(len[i - 1] + Math.hypot(raw[i][0] - raw[i - 1][0], raw[i][1] - raw[i - 1][1]));
  const total = len[len.length - 1], pts = [];
  for (let k = 0, i = 1; k < GESTURE_N; k++) {
    const at = total * k / (GESTURE_N - 1);
    while (i < raw.length - 1 && len[i] < at) i++;
    const seg = len[i] - len[i - 1], t = seg > 0 ? Math.min(1, Math.max(0, (at - len[i - 1]) / seg)) : 0;
    pts.push([raw[i - 1][0] + (raw[i][0] - raw[i - 1][0]) * t, raw[i - 1][1] + (raw[i][1] - raw[i - 1][1]) * t]);
  }
  return pts;
}
function gestureShape(raw) {
  const pts = gestureResample(raw);
  const xs = pts.map(q => q[0]), ys = pts.map(q => q[1]);
  const x0 = Math.min(...xs), x1 = Math.max(...xs), y0 = Math.min(...ys), y1 = Math.max(...ys), k = 1000 / Math.max(x1 - x0, y1 - y0, 1);
  return pts.map(q => [pickNum(500 + (q[0] - (x0 + x1) / 2) * k, 0, 1000, 500), pickNum(500 + (q[1] - (y0 + y1) / 2) * k, 0, 1000, 500)]);
}
const gestureThumb = g => h('span.gest-thumb', { html: `<svg viewBox="-90 -90 1180 1180" width="22" height="22" aria-hidden="true">`
  + `<polyline class="line" points="${g.points.map(q => q.join(',')).join(' ')}"/><circle class="dot" cx="${g.points[0][0]}" cy="${g.points[0][1]}" r="115"/></svg>` });
/* A drawing as Rondell compares it (pure::gesture_shape): 64 points, centred, the larger side 1; null when it has no length */
const gestureShapes = new WeakMap();
function gestureNorm(g) {
  if (gestureShapes.has(g.points)) return gestureShapes.get(g.points);
  const p = gestureResample(g.points), xs = p.map(q => q[0]), ys = p.map(q => q[1]);
  const x0 = Math.min(...xs), x1 = Math.max(...xs), y0 = Math.min(...ys), y1 = Math.max(...ys), size = Math.max(x1 - x0, y1 - y0);
  const out = size > 0 ? p.map(q => [(q[0] - (x0 + x1) / 2) / size, (q[1] - (y0 + y1) / 2) / size]) : null;
  gestureShapes.set(g.points, out);
  return out;
}
/* Its ends closer than a quarter of its size: it may be drawn starting anywhere along it (pure::gesture_closed) */
const gestureClosed = d => Math.hypot(d[0][0] - d[d.length - 1][0], d[0][1] - d[d.length - 1][1]) < .25;
/* Whether `stroke` can be laid along `drawing` in order, never further than `margin` from it: a bottleneck DTW answered
   yes / no row by row; a closed drawing is also tried from each of its points (pure::gesture_match) */
function gestureMatch(drawing, stroke, margin, closed) {
  const n = drawing.length, m2 = margin * margin;
  const near = (a, b) => (a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2 <= m2;
  let prev = new Array(n), cur = new Array(n);
  for (let s = 0; s < (closed ? n : 1); s++) {
    const d = j => drawing[(j + s) % n];
    if (!near(stroke[0], d(0)) || !near(stroke[stroke.length - 1], d(n - 1))) continue;   // both ends must pair first
    let dead = false;
    for (let i = 0; i < stroke.length && !dead; i++) {
      let any = false;
      for (let j = 0; j < n; j++) {
        const from = (i === 0 && j === 0) || (i > 0 && prev[j]) || (j > 0 && cur[j - 1]) || (i > 0 && j > 0 && prev[j - 1]);
        cur[j] = !!from && near(stroke[i], d(j));
        any = any || cur[j];
      }
      if (!any) dead = true;
      [prev, cur] = [cur, prev];
    }
    if (!dead && prev[n - 1]) return true;
  }
  return false;
}
/* How long a stroke may take (ms / (1 + t) to ms × (1 + t), t the time margin in %), and whether a stroke's size (its
   larger side over its monitor's height) is the recorded one's within the size margin (pure::gesture_time_window,
   gesture_size_ok; tests/fixtures/gesture-cases.json) */
const gestureTimeWindow = (ms, t) => [ms / (1 + t / 100), ms * (1 + t / 100)];
const gestureSizeOk = (saved, got, m) => saved > 0 && got >= saved / (1 + m / 100) && got <= saved * (1 + m / 100);
/* Two gestures that one stroke could match, at the larger of their margins. Shape only: Rondell checks a stroke while it is
   still being drawn, so a slower or bigger stroke passes through a faster or smaller one of the same shape on its way, and
   their time or size margins can't keep them apart */
function gesturesClash(a, b) {
  const A = gestureNorm(a), B = gestureNorm(b), m = Math.max(a.margin, b.margin) / 100;
  return !!A && !!B && (gestureMatch(A, B, m, gestureClosed(A)) || gestureMatch(B, A, m, gestureClosed(B)));
}

/* The shortcut control (docs/hotkeys-and-gestures.md), one for the global ring ("Global"), a ring or a pill (ref: S.settings, the
   ring or the pill): key chips (a ring several, a pill one; + Key when none, a + after the last; a pill's abbreviation
   chip after its key, abbrevChip) and the gesture chip
   (+ Gesture when none; the drawing with its start dot, which opens the recorder, and a remove button). Combined (the ring
   page, the pill inspector) they sit on one line, the gesture after the keys; split (the Shortcuts page) they are two
   nodes, keys and gesture, for their own columns. A clash (another owner's key, a drawing one stroke could match for both)
   flags the chip in warn ink, and a warn mark's tooltip says who: shown, not blocked. onChange runs after every change (default: save).
   offMark (the Shortcuts page): on a turned-off ring (the ring's row, or one of its pills) the chips go warn ink and the key
   mark says the shortcuts do nothing (hook.rs build skips off rings); an off owner has no clash, its keys are no one's */
const isPillRef = r => Array.isArray(r.steps);
/* The turned-off ring that is ref or holds it, else null (a library pill: none) */
const offRingOf = ref => { const g = S.settings.rings.includes(ref) ? ref : S.settings.rings.find(r => r.pills.includes(ref)); return g && g.off ? g : null; };
const scSet = {
  keys(ref, list) {
    if (ref === S.settings) S.settings.hotkeys = list;
    else if (isPillRef(ref)) { if (list[0]) ref.hotkey = list[0]; else delete ref.hotkey; }
    else if (list.length) ref.hotkeys = list; else delete ref.hotkeys;
  },
  gesture(ref, g) {
    if (ref === S.settings) { const o = S.settings.gesture; S.settings.gesture = g || { ...normGesture(), margin: o.margin, timeMargin: o.timeMargin, sizeMargin: o.sizeMargin }; }
    else if (g) ref.gesture = g; else delete ref.gesture;
  },
  // a pill's only: empty or not abbrevOk deletes it
  abbrev(ref, text) { if (abbrevOk(text)) ref.abbrev = abbrevTrim(text); else delete ref.abbrev; },
};
/* Why an abbreviation clashes, '' = it doesn't: a pill (on a ring that isn't off) with the same one, or one starting
   the other (typing the longer passes the shorter first, so the longer never runs). Said, not refused */
function abbrevUser(ref) {
  const a = ref.abbrev;
  const o = a && S.settings.rings.filter(g => !g.off).flatMap(g => g.pills)
    .find(p => p !== ref && p.abbrev && (p.abbrev.startsWith(a) || a.startsWith(p.abbrev)));
  if (!o) return '';
  const me = trunc(pillName(ref), 20), name = trunc(pillName(o), 20);
  if (o.abbrev === a) return `${name} uses ${a} too. Change one of them.`;
  const [short, long] = o.abbrev.length < a.length ? [[name, o.abbrev], [me, a]] : [[me, a], [name, o.abbrev]];
  return `Typing ${long[1]} runs ${short[0]} at ${short[1]} first, so ${long[0]} never runs. Change one of them.`;
}
/* A pill's abbreviation (pill.abbrev): + Abbreviation when none; set, a key chip (a "typed" glyph, the text, a button
   that edits it, its ×), then a clash's warn mark (a helpTip whose tooltip says why; shortcutControl paints it). Editing is a
   field of the chip's height: Enter or blur saves, one abbrevOk refuses shakes and isn't saved, Escape cancels */
function abbrevChip(ref, onChange) {
  const wrap = h('span.ab');
  const add = h('button.btn.ghost.sm.ab-add', { type: 'button', 'aria-label': 'Add an abbreviation', onclick: () => edit() }, ico('plus', 13), 'Abbreviation');
  const cap = h('span.kc-t'), text = h('button.ab-t', { type: 'button', title: 'Change abbreviation', onclick: () => edit() }, cap);
  const x = h('button.icon-btn', { type: 'button', 'aria-label': 'Remove abbreviation', onclick: () => { save(''); add.focus(); } }, ico('close', 12));
  const chip = h('span.keychip.ab-chip', ico('type', 13), text, x);
  const tip = helpTip('', false, 'Abbreviation clash');
  const save = v => { undoBreak(); scSet.abbrev(ref, v); paint(); onChange(); };
  function paint() {
    if (ref.abbrev) { cap.textContent = ref.abbrev; text.setAttribute('aria-label', `Abbreviation ${ref.abbrev}. Change`); }
    setKids(wrap, ref.abbrev ? [chip, tip] : add);
  }
  // the clash's reason, '' = none
  const clash = w => { chip.classList.toggle('bad', !!w); sayTip(tip, w); };
  function edit() {
    const inp = h('input.input.ab-in', { type: 'text', value: ref.abbrev || '', placeholder: ';addr', 'aria-label': 'Abbreviation', autocomplete: 'off', spellcheck: 'false' });
    let done = false;
    // keep: Enter or blur; a refused one stays in the field (warn rim) until it's fixed or Escape
    const end = keep => {
      if (done) return true;
      const v = abbrevTrim(inp.value);
      if (keep && v && !abbrevOk(v)) { inp.classList.add('warn'); shake(inp); return false; }
      done = true;
      if (keep && v !== (ref.abbrev || '')) save(v); else paint();
      return true;
    };
    const back = () => (ref.abbrev ? text : add).focus();
    inp.addEventListener('keydown', e => {
      if (e.key === 'Enter') { e.preventDefault(); if (end(true)) back(); }
      else if (e.key === 'Escape') { e.preventDefault(); end(false); back(); }
    });
    inp.addEventListener('input', () => inp.classList.remove('warn'));
    inp.addEventListener('blur', () => end(true));
    setKids(wrap, inp);
    inp.focus(); inp.select();
  }
  paint();
  return { el: wrap, clash };
}
const scPaints = new Set();   // every control's clash repaint: a change here can start or end a clash there
const scRefresh = () => scPaints.forEach(f => f());
/* list (a ring's pane): keyChips' rows, head (the shared rows) first, the gesture a row of its own, its × in the end
   column; + Gesture after + Key while there is none. keysOnly (a library pill: only its key runs it, hook.rs build): no
   abbreviation or gesture */
function shortcutControl(ref, { title = 'Gesture', labelledby, onChange = touch, split = false, list = false, head = null, keysOnly = false, offMark = false } = {}) {
  // a clash's warn marks: the keys' right after their chips (in a list, after the last clashing key's), the gesture's after its chip
  const pill = isPillRef(ref), kc = helpTip('', false, 'Key clash'), gc = helpTip('', false, 'Gesture clash');
  const done = () => { scRefresh(); onChange(); };
  // the gesture chip: one button that stays (focus returns to it), its look following the gesture
  const wrap = h('span.gch'), main = h('button.gest-b', { type: 'button', 'aria-haspopup': 'dialog',
    onclick: () => gestureDialog(scGesture(ref) || (ref === S.settings ? ref.gesture : normGesture()),
      g => { undoBreak(); scSet.gesture(ref, g && normGesture(g)); paintG(); done(); }, { title: typeof title === 'function' ? title() : title, clash: g => gestureUser(g, ref) }) });
  const gx = h('button.icon-btn' + (list ? '.sm' : ''), { type: 'button', 'aria-label': 'Remove gesture', onclick: () => { undoBreak(); scSet.gesture(ref, null); paintG(); done(); main.focus(); } }, ico('close', 12));
  let ks = null;
  function paintG() {
    const g = scGesture(ref);
    wrap.className = g ? 'gch keychip' : 'gch';
    main.className = g ? 'gest-b icon-btn sm' : 'gest-b btn ghost sm';
    setKids(main, g ? gestureThumb(g) : [ico('plus', 13), 'Gesture']);
    main.setAttribute('aria-label', g ? 'Gesture recorded. Change' : 'Record gesture');
    if (g) main.title = 'Change gesture'; else main.removeAttribute('title');
    setKids(wrap, main, g && !list ? gx : null);
    if (list && ks) ks.repaint();   // (the gesture's row, or + Gesture on the last row)
  }
  paintG();
  const rows = list && (() => { const g = scGesture(ref); return { head, tail: g ? h('div.lrow.kt-row', wrap, ktEnd(gx)) : null, add: g ? null : main }; });
  // a pill's abbreviation, after its key chip; its clash is its own ! mark, no line
  const ab = pill && !keysOnly ? abbrevChip(ref, done) : null;
  ks = keyChips({
    items: scKeys(ref), send: false, requireMod: true, max: pill ? 1 : 0, addLabel: 'Key', label: 'Add a key', more: 'Add another key', labelledby, rows,
    extra: [ab && ab.el, split || list || keysOnly ? null : wrap], check: c => (winKey(c) === 'kept' ? 'Windows keeps this' : ''),
    // a key Windows or another app uses: asked in a dialog; Rondell's hook sees the key first, so theirs stops working
    confirm: async c => {
      const who = winKey(c) ? 'Windows' : await keyHeldSoon(c) ? 'Another app' : '';
      return who && { title: `${who} uses ${keyCaps(c, false).text}`, warn: [`${who === 'Windows' ? "Windows'" : "That app's"} shortcut stops working`] };
    },
    onChange: list => { scSet.keys(ref, list); onChange(); queueMicrotask(scRefresh); },   // the chips are drawn after this returns
  });
  // a mark goes after its chip (a repaint of the chips drops it); moved only when it isn't there, so its focus stays
  const say = (tip, whos, at) => {
    const ns = [...new Set(whos.filter(Boolean))];
    if (ns.length && at && at.nextElementSibling !== tip[0]) at.after(...tip);   // (in place before it speaks)
    sayTip(tip, ns.length ? `${ns.join(', ')} ${ns.length > 1 ? 'use' : 'uses'} this` : '');
  };
  let first = true;
  function paintClash() {
    if (!first && !ks.isConnected) { scPaints.delete(paintClash); return; }
    first = false;
    const chips = [...ks.querySelectorAll('.keychip[data-combo]')], off = offMark && offRingOf(ref);
    const whos = chips.map(c => { const w = off ? '' : hotkeyUser(c.dataset.combo, ref); c.classList.toggle('bad', !!off || !!w); return w; });
    const gw = keysOnly || off ? '' : gestureUser(scGesture(ref), ref);
    wrap.classList.toggle('bad', (!!off || !!gw) && wrap.classList.contains('keychip'));
    kc[0].setAttribute('aria-label', off ? 'Ring off' : 'Key clash');
    if (off) {
      // after the last key chip, else the gesture's, else the abbreviation's
      const more = !!scGesture(ref) || !!(ab && ref.abbrev), at = chips.at(-1) || (scGesture(ref) ? wrap : more ? ab.el : null), n = scKeys(ref).length;
      if (at && at.nextElementSibling !== kc[0]) at.after(...kc);
      // keys alone: "this key" / "its keys"; with a gesture or an abbreviation (or only those): "its shortcuts"
      sayTip(kc, at ? `${trunc(off.name || 'Untitled ring', 20)} is off, so ${more || !n ? 'its shortcuts do' : n > 1 ? 'its keys do' : 'this key does'} nothing` : '');
    } else say(kc, whos, list ? chips.findLast((c, i) => whos[i]) : chips.at(-1));
    say(gc, [gw], wrap);
    if (ab) { ab.clash(off ? '' : abbrevUser(ref)); if (off) $('.ab-chip', ab.el)?.classList.add('bad'); }
  }
  // the gesture's host before the first paint: a mark goes after wrap, which needs a parent then (a later visit's keyProbe
  // answers are cached, so nothing repaints)
  const gHost = split && (keysOnly ? h('div.sc-g') : h('div.sc-g', wrap));
  paintClash();
  scPaints.add(paintClash);
  return split ? { keys: h('div.sc-k', ks), gesture: gHost, main }
    : { el: h('div.sc', ks), main };
}

/* The recorder: the Settings window covers its monitor (op cover) and the screen is the
   canvas: the drawing at its own size in its margin band, under it the recorded time and the times Time margin accepts,
   and a bar at the bottom with Shape margin, Time margin, Size (and Size margin with it on), Remove, Cancel and Done. A
   size is the drawing's larger side over the screen's height, the monitor's as the window covers it, which is how Rondell
   measures a stroke (core/gesture.rs). An older drawing has no size: Size waits for it to be drawn again. */
function gestureDialog(old, onDone, { title = 'Gesture', clash } = {}) {
  const d = normGesture(old);   // the draft
  let drawn = d.points.length >= 2, raw = null, dlg;
  const cv = h('canvas.gest-cv', { role: 'img', 'aria-label': 'Drawing area' }), ctx = cv.getContext('2d');
  const ink = { line: tokenColor('--t1'), band: tokenColor('--accent-soft'), dot: tokenColor('--t1'), hint: tokenColor('--t3'), glow: tokenColor('--line-hi'), font: getComputedStyle(document.body).fontFamily };
  const warn = h('p.rec-msg.gest-warn', { role: 'status' });
  // another owner's drawing this one would also match: said, not refused
  const warnClash = () => { const who = drawn && clash ? clash(d) : ''; warn.textContent = who ? `${who} uses this` : ''; };
  const field = (label, [lo, hi], key, help) => {
    const id = nid('f'), out = h('output', { for: id });
    const input = h('input', { id, type: 'range', min: String(lo), max: String(hi), step: '1', value: d[key] });
    const set = v => {
      d[key] = v; out.textContent = v + '%';
      input.style.setProperty('--fill', ((v - lo) / (hi - lo) * 100) + '%'); input.setAttribute('aria-valuetext', v + ' percent');
    };
    input.addEventListener('input', () => { set(+input.value); warnClash(); paint(); });
    set(d[key]);
    return h('div.rl-field', h('label', { for: id }, label), h('div.slider-row', input, out), helpTip(help));
  };
  const sizeField = field('Size margin', GESTURE_SIZE, 'sizeMargin', 'How much bigger or smaller than the recording a stroke may be.');
  const swId = nid('sw'), sw = toggle({ checked: d.useSize, labelledby: swId, onChange: v => { d.useSize = v; sizeField.hidden = !v; warnClash(); },
    help: 'A stroke must also be about the recorded size, not just the shape.' });
  // the duration bar, 0 to 2.2 × the recorded time: the times Time margin accepts as a band, the recorded one a tick
  const [tTrack, tWin, tNow, tMs, tLo, tHi] = ['track', 'win', 'now', 'v.main', 'v.lo', 'v.hi'].map(c => h((c[0] === 'v' ? 'span.tl-' : 'div.tl-') + c));
  const tl = h('div.gest-tl', { role: 'img' }, tTrack, tWin, tNow, tMs, tLo, tHi);
  const sec = v => (v / 1000).toFixed(1) + ' s';
  // the stroke being drawn (its own pixels), else the saved one at its recorded size (or 40 % of the height) above the
  // bar, the band's half-width margin % of its larger side
  const paint = () => {
    const w = cv.clientWidth, hh = cv.clientHeight, k = cv.width / (w || 1);
    ctx.setTransform(k, 0, 0, k, 0, 0);
    ctx.clearRect(0, 0, w, hh);
    ctx.lineCap = ctx.lineJoin = 'round';
    const room = dlg ? dlg.el.querySelector('.modal-foot').getBoundingClientRect().top : hh;
    let pts = null, D = 0, cy = 0;
    if (raw) pts = raw.map(q => [q.x, q.y]);
    else if (drawn) {
      D = Math.min(d.size ? d.size * hh : hh * .4, room * .6, w * .8);
      cy = room * .45;
      pts = d.points.map(q => [w / 2 - D / 2 + q[0] / 1000 * D, cy - D / 2 + q[1] / 1000 * D]);
    }
    tl.hidden = !D;
    if (!pts) {
      ctx.fillStyle = ink.hint; ctx.font = `600 16px ${ink.font}`; ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
      ctx.fillText('Draw here', w / 2, room / 2);
      return;
    }
    const trace = () => { ctx.beginPath(); pts.forEach((q, i) => (i ? ctx.lineTo(q[0], q[1]) : ctx.moveTo(q[0], q[1]))); if (pts.length === 1) ctx.lineTo(pts[0][0] + .01, pts[0][1]); };
    if (D) { trace(); ctx.strokeStyle = ink.band; ctx.lineWidth = 2 * d.margin / 100 * D; ctx.stroke(); }
    // the trail glows neutral (the accent fills, never glows)
    ctx.shadowColor = ink.glow; ctx.shadowBlur = 10;
    trace(); ctx.strokeStyle = ink.line; ctx.lineWidth = 3.5; ctx.stroke();
    ctx.shadowBlur = 0;
    ctx.beginPath(); ctx.arc(pts[0][0], pts[0][1], 6, 0, Math.PI * 2); ctx.fillStyle = ink.dot; ctx.fill();
    if (!D) return;
    const W = Math.max(280, Math.min(560, D)), max = d.ms * 2.2, x = v => v / max * W, [lo, hi] = gestureTimeWindow(d.ms, d.timeMargin);
    Object.assign(tl.style, { width: W + 'px', left: (w - W) / 2 + 'px', top: Math.min(cy + D / 2 + d.margin / 100 * D + 24, room - 64) + 'px' });
    Object.assign(tWin.style, { left: x(lo) + 'px', width: x(hi) - x(lo) + 'px' });
    [[tNow, d.ms], [tMs, d.ms], [tLo, lo], [tHi, hi]].forEach(([e, v]) => { e.style.left = x(v) + 'px'; });
    tMs.textContent = sec(d.ms); tLo.textContent = sec(lo); tHi.textContent = sec(hi);
    tl.setAttribute('aria-label', `${sec(d.ms)}, ${sec(lo)} to ${sec(hi)}`);
  };
  const sync = () => { dlg.btns[1].disabled = !drawn; remove.hidden = !drawn; sw.disabled = !d.size; sizeField.hidden = !d.useSize; warnClash(); };
  const at = e => { const r = cv.getBoundingClientRect(); return { x: e.clientX - r.left, y: e.clientY - r.top, t: e.timeStamp }; };
  cv.addEventListener('pointerdown', e => {
    if (e.button !== 0 || raw) return;
    cv.setPointerCapture(e.pointerId);
    raw = [at(e)]; paint();
  });
  cv.addEventListener('pointermove', e => {
    if (!raw) return;
    const q = at(e), l = raw[raw.length - 1];
    if (Math.hypot(q.x - l.x, q.y - l.y) >= 1) { raw.push(q); paint(); }
  });
  cv.addEventListener('pointerup', e => {
    if (!raw) return;
    const s = raw; raw = null;
    const xs = s.map(q => q.x), ys = s.map(q => q.y);
    // a click or a twitch keeps what was there
    const side = Math.max(Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys));
    if (s.length >= 2 && side >= GESTURE_MIN_PX) {
      Object.assign(d, { points: gestureShape(s.map(q => [q.x, q.y])), ms: pickNum(s[s.length - 1].t - s[0].t, GESTURE_MS[0], GESTURE_MS[1], 1000),
        size: Math.round(Math.min(1, side / cv.clientHeight) * 1000) / 1000 });
      drawn = true;
      sync();
    }
    paint();
  });
  cv.addEventListener('pointercancel', () => { raw = null; paint(); });
  const remove = h('button.btn.danger', { type: 'button', onclick: () => { onDone(null); dlg.close(); } }, 'Remove');
  dlg = coverModal({
    title,
    body: [cv, tl, warn],
    left: [field('Shape margin', GESTURE_MARGIN, 'margin', 'How far a stroke may stray from the drawing.'),
      field('Time margin', GESTURE_TIME, 'timeMargin', 'How much faster or slower than the recording a stroke may be.'),
      h('div.rl-field', h('label', { id: swId, onclick: () => sw.click() }, 'Size'), sw), sizeField, remove],
    actions: [{ label: 'Cancel', kind: 'ghost' }, { label: 'Done', kind: 'primary', onClick: () => onDone({ ...d, useSize: d.useSize && d.size > 0 }) }],
  });
  new ResizeObserver(() => { const k = devicePixelRatio || 1; cv.width = Math.round(cv.clientWidth * k); cv.height = Math.round(cv.clientHeight * k); paint(); }).observe(cv);
  sync();
  paint();
}

/* A player: now playing, the Windows volume, or one app by its exe, picked from the apps with sound now (Rondell: op
   mediaApps, each with its exe's icon, and a picked one's icon while it's quiet: want) or with Browse… (op mediaBrowse; a Store app's folder can't be browsed). The default
   player is media.player (the wheel's volume and every media step that doesn't pick its own); a media step's own is
   step.player ('' = the default) */
const playerNames = {}, playerIcons = {};   // exe → its own name and its icon (a data URL; null: none), from the apps with sound
let mediaAppsWait = [], mediaBrowseWait = null;
const learnApps = apps => apps.forEach(a => { if (a.name) playerNames[a.exe] = a.name; if (a.icon) playerIcons[a.exe] = a.icon; });
const isApp = p => !!p && p !== 'now-playing' && p !== 'system';
const playerName = exe => playerNames[exe] || (s => s.charAt(0).toUpperCase() + s.slice(1))(appName(exe));
const playerLabel = p => (!p ? 'Default player' : p === 'now-playing' ? 'Now playing' : p === 'system' ? 'Windows volume' : playerName(p));
/* Its glyph: the app's own icon once Rondell sent it, else the app glyph; play for now playing, the speaker for the Windows volume */
const playerIco = (p, size) => (playerIcons[p] ? h('img.pl-ico', { src: playerIcons[p], alt: '', width: String(size), height: String(size) })
  : ico(p === 'system' ? 'volup' : isApp(p) ? 'app' : 'play', size));
/* get / set: the player ('' = the default, only with own: a media step's), a dropdown: (a step's: Default player, the
   default in its tooltip) Now playing, Windows volume, then the apps with sound now (asked each time it opens; the exe in
   the tooltip; the picked app stays listed while it's quiet), and Browse… */
function playerButton(get, set, own = false) {
  let cur = get(), apps = null;
  const row = (value, label, sub) => ({ value, label, sub, icon: () => playerIco(value || S.settings.media.player, 16) });
  const name = own ? 'Player' : 'Default player';
  const b = dropdown({ label: name, title: name, value: cur, cls: own ? 'player-b' : 'inline player-b',
    groups: () => {
      const sound = apps || [], list = !isApp(cur) || sound.some(a => a.exe === cur) ? sound : [{ exe: cur }, ...sound];
      const fixed = [own ? row('', 'Default player', playerLabel(S.settings.media.player)) : null,
        row('now-playing', 'Now playing', 'The app Windows shows as playing'), row('system', 'Windows volume', 'Every app at once')].filter(Boolean);
      const playing = list.map(a => row(a.exe, a.name || playerName(a.exe), a.exe));
      // rows only (a dropdown has no headings): the page's list puts the apps after a hairline, with a line while there are none
      return own ? [{ items: [...fixed, ...playing] }]
        : [{ items: fixed }, { empty: apps ? 'No app is playing sound.' : 'Looking for apps with sound…', items: playing }];
    },
    onOpen: refill => { mediaAppsWait.push(a => { learnApps(a); apps = a; refill(); }); host.post({ op: 'mediaApps', want: [cur, S.settings.media.player].filter(isApp) }); },
    footer: [{ label: 'Browse…', icon: () => libIcon('folder', 16), onClick: () => {
      mediaBrowseWait = path => { const exe = normApps([path])[0]; if (exe) { cur = exe; b.setValue(exe); set(exe); } };
      host.post({ op: 'mediaBrowse' });
    } }],
    onChange: v => { cur = v; set(v); } });
  // the app's icon for the trigger, when this page hasn't asked for the apps yet
  const p = cur || S.settings.media.player;
  if (isApp(p) && !(p in playerIcons)) {
    mediaAppsWait.push(a => { learnApps(a); if (!(p in playerIcons)) playerIcons[p] = null; b.setValue(cur); });
    host.post({ op: 'mediaApps', want: [p] });
  }
  return b;
}

/* A sound picker (a ring's hover sound, the volume's tick): Off and the sounds as choice chips, then Volume with ▶ (Rondell
   plays it, op soundPlay, as it is picked, the volume let go, or ▶). R: {sound, volume}, changed in place */
function soundPicker(R, label) {
  const play = () => { if (R.sound !== 'off') host.post({ op: 'soundPlay', sound: R.sound, volume: R.volume }); };
  const vid = nid('f'), vout = h('output', { for: vid });
  const vol = h('input', { id: vid, type: 'range', min: '0', max: '100', step: '1', value: R.volume, oninput: () => { setVol(+vol.value); touch(); }, onchange: play });
  const playBtn = h('button.icon-btn', { type: 'button', 'aria-label': 'Play', title: 'Play', onclick: play }, ico('play', 14));
  const setVol = v => { R.volume = v; vout.textContent = v + '%'; vol.style.setProperty('--fill', v + '%'); vol.setAttribute('aria-valuetext', v + ' percent'); };
  setVol(R.volume);
  playBtn.disabled = R.sound === 'off';
  const sound = radios({
    label, wrapCls: 'chip-grid lk-snd', btnCls: 'chip', value: R.sound,
    options: [{ value: 'off', content: 'Off' }, ...RING_SOUNDS.map(k => ({ value: k, content: soundName(k) }))],
    onChange: v => { R.sound = v; playBtn.disabled = v === 'off'; touch(); play(); },
  });
  return [sound, h('div.rl-field.lk-vol', h('label', { for: vid }, 'Volume'), h('div.slider-row', vol, vout), playBtn)];
}

/* Settings → Media: one list on the canvas (the default player; the volume's keys, the Global hotkeys held while
   scrolling, as key chips that go to Shortcuts; its step and look; the song and its look), the tick each change plays in the inspector */
function mediaPage() {
  const m = S.settings.media;
  // media.volumeStep and media.brightnessStep: 1-10 per notch, as a slider and its value
  const stepSlider = (key, def) => {
    const id = nid('f'), out = h('output', { for: id }, '');
    const slider = h('input', { id, type: 'range', min: '1', max: '10', step: '1', value: m[key] || def, oninput: () => paint(true) });
    function paint(user) {
      const v = +slider.value;
      out.textContent = v + '%';
      slider.style.setProperty('--fill', ((v - 1) / 9 * 100) + '%');
      slider.setAttribute('aria-valuetext', v + ' percent');
      if (user) { m[key] = v; touch(); }
    }
    paint(false);
    return { id, row: h('div.slider-row.md-step', slider, out) };
  };
  const vol = stepSlider('volumeStep', 3), bright = stepSlider('brightnessStep', 5);
  // media.volumeLook: what shows while the volume changes; the card is the song card with its level line
  const look = segmented({
    label: 'Volume look', value: m.volumeLook,
    options: [{ value: 'card', label: 'Card' }, { value: 'round', label: 'Round' }, { value: 'bar', label: 'Bar' }],
    onChange: v => { m.volumeLook = v; paintSong(); touch(); },
  });
  // media.overlayMs: how long the volume overlay (and the song with it) stays after the last change, in seconds
  const secs = v => (v / 1000).toLocaleString('en-US');
  const overlay = rangeSlider({ value: m.overlayMs, lo: OVERLAY_MS[0], hi: OVERLAY_MS.at(-1), step: 100, show: v => secs(v) + ' s', say: v => secs(v) + ' seconds',
    onChange: v => { m.overlayMs = v; touch(); } });
  // media.showSong / songLook: the song playing, shown with the volume overlay; its look is listed only while it's on
  // and the volume look isn't the card (the card is its own song look)
  const songId = nid('f');
  const showSong = toggle({ checked: m.showSong, labelledby: songId, onChange: v => { m.showSong = v; paintSong(); touch(); },
    help: 'Shows the song that’s playing with the volume overlay.' });
  let songRow = null;
  function paintSong() {
    if (songRow) { songRow.remove(); songRow = null; }
    if (!m.showSong || m.volumeLook === 'card') return;
    const songLook = segmented({
      label: 'Song look', value: m.songLook,
      options: [{ value: 'pill', label: 'Pill' }, { value: 'card', label: 'Card' }, { value: 'tray', label: 'Tray' }],
      onChange: v => { m.songLook = v; touch(); },
    });
    songRow = h('div.lrow.fade-in', h('span.ico-c', libIcon('frame-simple', 16)), h('span.nm', 'Song look'), h('span.r', songLook));
    songShow.after(songRow);
  }
  const toKeys = () => { go('shortcuts'); const t = $('.sc-card h3'); if (t) { t.tabIndex = -1; t.focus(); } };
  // the first one; any other works too (its tooltip lists them)
  const keys = S.settings.hotkeys.map(k => keyCaps(k, false));
  // (made once per row: Volume's and Brightness's)
  const holdOf = () => (keys.length
    ? [h('span', 'Hold'), h('button.keychip.shared', { type: 'button', title: keys.map(k => k.text).join(' · '), 'aria-label': `${keys[0].text}, in Shortcuts`, onclick: toKeys },
      keyCaps(S.settings.hotkeys[0], false).words), h('span', '+ scroll')]
    : h('button.btn.ghost.sm', { type: 'button', onclick: toKeys }, ico('plus', 13), 'Hotkey'));
  const hold = holdOf();
  // media.brightnessWheel: the key that, held with the hotkey, makes the wheel the brightness of the screen under the mouse
  const bkey = dropdown({ label: 'Brightness key', value: m.brightnessWheel, items: () => [['shift', 'Shift'], ['ctrl', 'Ctrl'], ['alt', 'Alt'], ['off', 'Off']].map(([value, label]) => ({ value, label })),
    onChange: v => { m.brightnessWheel = v; touch(); paintBright(); } });
  const brightHold = h('span.r.md-hold');
  function paintBright() {
    const [held, chip, scroll] = keys.length ? holdOf() : [];
    brightHold.replaceChildren(...(m.brightnessWheel === 'off' || !keys.length ? [bkey] : [held, chip, h('span', '+'), bkey, scroll]));
  }
  paintBright();
  const songShow = h('div.lrow', h('span.ico-c', libIcon('album', 16)), h('span.nm', { id: songId }, 'Show song'), h('span.r', showSong));
  const list = h('div.lg.sys-card.md-card',
    h('div.lrow', h('span.ico-c', libIcon('music-double-note', 16)), h('span.nm', 'Default player'), h('span.r', playerButton(() => m.player, v => { m.player = v; touch(); }))),
    h('div.lrow', h('span.ico-c', libIcon('pc-mouse', 16)), h('span.nm', 'Volume'), h('span.r.md-hold', hold)),
    h('div.lrow', h('span.ico-c', libIcon('sound-high', 16)), h('label.nm', { for: vol.id }, 'Volume step'), h('span.r', vol.row)),
    h('div.lrow', h('span.ico-c', libIcon('dashboard-speed', 16)), h('span.nm', 'Volume look'), h('span.r', look)),
    h('div.lrow', h('span.ico-c', libIcon('timer', 16)),
      h('label.nm', { for: overlay.inputId }, 'Overlay time'), helpTip('How long the volume and the song stay on screen after the last change.', true), h('span.r', overlay)),
    songShow,
    h('div.lrow', h('span.ico-c', libIcon('sun-light', 16)), h('span.nm', 'Brightness'), brightHold),
    h('div.lrow', h('span.ico-c', libIcon('sun-light', 16)), h('label.nm', { for: bright.id }, 'Brightness step'), h('span.r', bright.row)));
  paintSong();
  // the chips, then Volume and ▶ as an inspector group (the ring's Look pane keeps soundPicker's bare row)
  const [sounds, volRow] = soundPicker(m.volumeSound, 'Volume sound');
  return { cls: '', canvas: h('div.col', list),
    insp: h('aside.insp', { 'aria-label': 'Volume sound' }, h('section.grp', h('h3.gh', 'Volume sound'), sounds, h('div.grp-rows', volRow))) };
}

/* The Shortcuts page (docs/hotkeys-and-gestures.md): every key and gesture in one place, the same
   data and the same control as the ring page and the pill inspector. Cards: Global, Rings (rings with a key or gesture, and
   the ones Add a ring picked or made), Pills (ring and library pills with a shortcut, and the ones Add a pill picked). A
   name opens its ring or pill (a library pill's editor opens here: editor.js openLibPill). */
let scListed = [];   // ids of pills picked or made with Add a pill on this visit: listed while they have no shortcut yet (showPage empties it)
let scRings = [];    // ids of rings picked or made with Add a ring on this visit (showPage empties it; a repaint keeps it)
let scRingAdded = () => {};   // the latest render's: New ring's dialog may outlive the render that opened it
const hasShortcut = p => !!p.hotkey || !!scGesture(p) || !!p.abbrev;
const libListed = p => !!p.hotkey || scListed.includes(p.id);
const ringListed = g => scKeys(g).length > 0 || !!scGesture(g) || scRings.includes(g.id);
/* A row of the Rings or Pills card: who (icon, name that opens it, a line under it, Off for a turned-off ring's), then its
   keys and its gesture; remove: the row's × (its key and gesture go, and the row with them) */
function scRow(ref, { icon, name, sub, open, remove, keysOnly, onChange }) {
  const nameId = nid('sc'), ctl = shortcutControl(ref, { split: true, title: name, labelledby: nameId, keysOnly, onChange, offMark: true });
  return h('div.lrow.sc-row' + (remove ? '.sc-rmv' : ''), { 'data-ref': ref.id },
    h('div.sc-who', h('span.ico-c', icon), h('div.sc-nm', open ? h('button.sc-name', { type: 'button', id: nameId, title: `Open ${name}`, onclick: open }, name) : h('span.sc-l.nm', { id: nameId }, name),
      sub ? h('small', sub) : null, offRingOf(ref) ? h('span.badge', 'Off') : null)),
    ctl.keys, ctl.gesture,
    remove ? h('button.icon-btn.sm.sc-rm', { type: 'button', 'aria-label': `Remove ${name}`, title: 'Remove', onclick: remove }, ico('close', 12)) : null);
}
const ringRows = remove => S.settings.rings.filter(ringListed).map(g => scRow(g, { icon: ico('ring', 16), name: trunc(g.name || 'Untitled ring', 28), open: () => openRing(g.id), remove: () => remove(g) }));
/* Add a ring: a searchable list of the rings that aren't listed (Off on a turned-off one), then New ring (the usual New
   ring dialog, a pasted ring too, off): added(ring) lists the pick or the new ring */
function ringPicker(anchor, added) {
  if (popupOpenFor(anchor)) { closePopup(true); return; }
  const items = S.settings.rings.filter(g => !ringListed(g)).map(g => ({ value: g.id, ring: g, label: g.name || 'Untitled ring', icon: () => ico('ring', 16), badge: g.off ? () => h('span.badge', 'Off') : null }));
  openList(anchor, optList({ label: 'Rings', empty: ['Every ring is listed.', 'No ring matches.'], groups: () => [{ items }],
    onPick: it => { closePopup(false); added(it.ring); },
    // (the dialog opens at Add a ring and gives focus back to it; onCreate runs before that, so the new row's + Key waits)
    footer: [{ label: 'New ring', icon: 'plus', onClick: () => { closePopup(false); anchor.focus(); newRingDialog({ onCreate: g => queueMicrotask(() => added(g)), onPaste: g => queueMicrotask(() => added(g)) }); } }] }));
}
function pillRows(remove) {
  const row = (p, sub, more) => scRow(p, { icon: pillIcon(p, 16) || ico('pills', 16), name: trunc(pillName(p), 28), sub: trunc(sub, 28), remove: () => remove(p), ...more });
  return [...S.settings.rings.flatMap(g => g.pills.filter(p => hasShortcut(p) || scListed.includes(p.id)).map(p => row(p, g.name || 'Untitled ring', { open: () => openPill(p.id) }))),
    ...S.settings.library.pills.filter(libListed).map(p => row(p, 'Library', { keysOnly: true, open: () => openLibPill(p) }))];
}
/* What a pill does, whatever its id, place or look: its steps but for their ids and models (a ready-made takes the first
   model there is) */
const pillJob = p => canon(JSON.parse(JSON.stringify(p.steps, (k, v) => (k === 'id' || k === 'model' ? undefined : v))));
/* Add a pill's rows, each thing once: every ring pill; a library pill unless an on ring holds its copy (placing one copies it,
   libKey the same); the Basics (New: a new pill), but the Ring card (a sub ring needs its parent); a ready-made unless an
   on ring or the library has it, by name or by what it does (an off ring's copy takes no key: hook.rs build, scOwners). A
   Basic or ready-made makes a library pill and opens its editor (fresh). A dial stays out (no key runs it), as does
   Snippet (abbrev: a library pill has none). What's listed already too. */
function pickerRows() {
  const row = (pill, tag, more) => ({ value: pill.id, pill, sub: tag, label: pillName(pill), icon: () => pillIcon(pill, 16) || ico('pills', 16), badge: () => h('span.badge', trunc(tag, 20)), ...more });
  const inRings = S.settings.rings.flatMap(g => g.pills.map(p => [p, g])), lib = S.settings.library.pills;
  const onRings = inRings.filter(([, g]) => !g.off).map(([p]) => p);
  const copies = new Set(onRings.map(libKey));
  const held = [...onRings, ...lib], names = new Set(held.map(p => p.label.trim().toLowerCase())), jobs = new Set(held.map(pillJob));
  const has = (c, p) => [c.title, p.label].some(n => names.has(n.trim().toLowerCase())) || jobs.has(pillJob(p));
  // (a turned-off ring's pill: its badge in warn ink says so; its key would do nothing till the ring is on)
  const ringRow = (p, g, name = g.name || 'Untitled ring') => row(p, name, g.off ? { sub: `${name} is off`, badge: () => h('span.badge.warn', `${trunc(name, 14)} · Off`) } : {});
  const card = (c, tag) => { const opt = c.r.option ? c.r.option.def : null, p = recipePill(c.r, 'selection', opt);
    return { p, opt, row: () => row(p, tag, { label: c.title, fresh: true, icon: () => libIcon(c.r.lib, 16) || ico('blank', 16) }) }; };
  return [...inRings.filter(([p]) => !hasShortcut(p) && !scListed.includes(p.id) && !isDial(p)).map(([p, g]) => ringRow(p, g)),
    ...lib.filter(p => !libListed(p) && !isDial(p) && !copies.has(libKey(p))).map(p => row(p, 'Library')),
    ...BASICS.filter(c => c.r.id !== 'folder' && !c.r.abbrev).flatMap(c => { const k = card(c, 'New'); return isDial(k.p) ? [] : [k.row()]; }),
    ...READY.filter(c => !c.r.abbrev).flatMap(c => {
      const k = card(c, 'Ready-made');
      return isDial(k.p) || has(c, k.p) || jobs.has(pillJob(recipePill(c.r, 'empty', k.opt))) ? [] : [k.row()];
    })];
}
/* Add a pill: a searchable list of the pills that aren't listed, a badge saying where each is; a pill picked is listed
   with + Key (and + Gesture, in a ring), focus on the first; a Basic or ready-made (fresh) opens its new pill's editor.
   Build with agent (the footer) opens an empty new one with focus in the builder's bar, which fills it */
function pillPicker(anchor, added) {
  if (popupOpenFor(anchor)) { closePopup(true); return; }
  const items = pickerRows();
  openList(anchor, optList({ label: 'Pills', empty: ['Every pill is listed.', 'No pill matches.'], groups: () => [{ items }],
    onPick: it => { closePopup(false); if (it.fresh) openLibPill(it.pill, true); else added(it.pill); },
    footer: [{ label: 'Build with agent', icon: 'pen', onClick: () => { closePopup(false); openLibPill(agentBlank(), true, '.ed-agent .ag-in'); } }] }));
}
function renderShortcuts(root) {
  scPaints.clear();
  // a library pill's editor (Add a pill's new pill, a Library row's name): the page and the nav stay Shortcuts
  const open = S.pillId && S.settings.library.pills.find(p => p.id === S.pillId);
  if (!open) S.pillId = '';
  syncPlaces();
  if (open) { const box = h('div.rb'); setKids(root, box); renderEditor(null, open, box); return; }
  // the global ring: its hotkeys and gesture
  const warn = helpTip('', false, 'No hotkey');
  const paintWarn = () => sayTip(warn, S.settings.hotkeys.length || scGesture(S.settings) ? '' : "No hotkey is set, so there's no way to open the ring. Add one.");
  paintWarn();
  const any = shortcutControl(S.settings, { split: true, title: 'Gesture', labelledby: 'anyKeysLbl', onChange: () => { paintWarn(); touch(); } });
  any.keys.append(...warn);   // after + Key (.sc-k lines its parts up)
  // Rings: Add a ring under the list (as Add a pill); "No rings yet." only while there are none
  const scRingsHost = h('div.lg.sc-rows'), noRings = h('p.hint', 'No rings yet.');
  const addRing = h('button.btn.ghost.sm.sc-add', { type: 'button', 'aria-haspopup': 'listbox', onclick: () => ringPicker(addRing, g => scRingAdded(g)) }, ico('plus', 13), 'Add a ring');
  const paintScRings = focusId => {
    const rows = ringRows(removeRing);
    setKids(scRingsHost, rows);
    scRingsHost.hidden = !rows.length;
    noRings.hidden = S.settings.rings.length > 0;
    if (focusId) { const b = $(`.sc-row[data-ref="${CSS.escape(focusId)}"] .keys button`, scRingsHost); if (b) b.focus(); }
  };
  scRingAdded = g => { scRings.push(g.id); paintScRings(g.id); };
  // A ring row's ×: the ring keeps no key or gesture, so it leaves the list; focus goes to the next row's ×, else Add a ring
  function removeRing(g) {
    const i = [...scRingsHost.querySelectorAll('.sc-row')].findIndex(r => r.dataset.ref === g.id);
    undoBreak();
    scSet.keys(g, []);
    scSet.gesture(g, null);
    scRings = scRings.filter(id => id !== g.id);
    touch();
    paintScRings();
    scRefresh();
    (scRingsHost.querySelectorAll('.sc-row .sc-rm')[i] || addRing).focus();
  }
  paintScRings();
  // Add a pill is under the list it adds to (as Add model); the list shows once it has a row
  const pillsHost = h('div.lg.sc-rows');
  const add = h('button.btn.ghost.sm.sc-add', { type: 'button', 'aria-haspopup': 'dialog', onclick: () => pillPicker(add, p => { scListed.push(p.id); paintPills(p.id); }) }, ico('plus', 13), 'Add a pill');
  const paintPills = focusId => {
    const rows = pillRows(removePill);
    setKids(pillsHost, rows);
    pillsHost.hidden = !rows.length;
    if (focusId) { const b = $(`.sc-row[data-ref="${CSS.escape(focusId)}"] .keys button`, pillsHost); if (b) b.focus(); }
  };
  // A row's ×: the pill keeps no key, gesture or abbreviation, so it leaves the list; focus goes to the next row's ×, else Add a pill
  function removePill(p) {
    const i = [...pillsHost.querySelectorAll('.sc-row')].findIndex(r => r.dataset.ref === p.id);
    undoBreak();
    scSet.keys(p, []);
    scSet.gesture(p, null);
    scSet.abbrev(p, '');
    scListed = scListed.filter(id => id !== p.id);
    touch();
    paintPills();
    scRefresh();
    const next = pillsHost.querySelectorAll('.sc-row .sc-rm')[i] || add;
    if (next) next.focus();
  }
  paintPills();
  // holdMs: a press shorter than this is a tap (core/hook.rs hold_time)
  const hold = rangeSlider({ value: S.settings.holdMs, lo: HOLD_MS[0], hi: HOLD_MS.at(-1), step: 50, show: v => v + ' ms', say: v => v + ' milliseconds',
    onChange: v => { S.settings.holdMs = v; touch(); } });
  // copyWaitMs: slow apps' extra time to copy the selection (core/capture.rs copy)
  const copyWait = rangeSlider({ value: S.settings.copyWaitMs, lo: COPY_WAIT_MS[0], hi: COPY_WAIT_MS.at(-1), step: 100, show: v => v + ' ms', say: v => v + ' milliseconds',
    onChange: v => { S.settings.copyWaitMs = v; touch(); } });
  workbench(root, { title: 'Shortcuts', canvas: h('div.col',
    h('section.sc-card',
      h('h3.gh', 'Global'),
      // the rows of the other lists' grid; each row's one control (keys, gesture, slider) starts in the keys' column
      h('div.lg', h('div.lrow.sc-row', h('div.sc-who', h('span.ico-c', libIcon('key-command', 16)), h('span.sc-l.nm#anyKeysLbl', 'Hotkeys')), any.keys),
        h('div.lrow.sc-row', h('div.sc-who', h('span.ico-c', libIcon('cursor-pointer', 16)), h('span.sc-l.nm', 'Gesture')), any.gesture),
        h('div.lrow.sc-row', h('div.sc-who', h('span.ico-c', libIcon('timer', 16)),
          h('label.sc-l.nm', { for: hold.inputId }, 'Hold time'), helpTip('Shorter presses run the ring\'s Quick tap; a longer hold picks the pill you release on.', true)), hold),
        h('div.lrow.sc-row', h('div.sc-who', h('span.ico-c', libIcon('hourglass', 16)),
          h('label.sc-l.nm', { for: copyWait.inputId }, 'Copy wait'), helpTip('Extra time slow apps, like browsers, get to copy your selection before it counts as nothing; pills may start later.', true)), copyWait))),
    h('section.sc-card', h('h3.gh', 'Rings'), scRingsHost, noRings, addRing),
    h('section.sc-card', h('h3.gh', 'Pills'), pillsHost, add)) });
}
