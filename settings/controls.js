/* Settings page (its scripts share one scope: see base.js): key combos, popups and tips, motion helpers, dropdown, segmented, toggle, modals, toasts, model lists and keys, template fields, shortcut chips. */
'use strict';

const MOD_ORDER = [['^', 'Ctrl'], ['!', 'Alt'], ['+', 'Shift'], ['#', 'Win']];
/* The symbol keys, named by scan code: a symbol is another key on another layout, and Rondell reads a one-character name
   as the key that types it there. [code, name, its US symbol, whether a recording from before named it so (state.js
   migrateKeys)]; pure::SYMBOL_KEYS. A chip shows what the key types on the user's layout (S.keyLabels, settings.rs
   loaded), else its US symbol. */
const SYMBOL_KEYS = [['Minus', 'sc00C', '-', true], ['Equal', 'sc00D', '=', true], ['BracketLeft', 'sc01A', '[', true],
  ['BracketRight', 'sc01B', ']', true], ['Semicolon', 'sc027', ';', true], ['Quote', 'sc028', "'", true], ['Backquote', 'sc029', '`', false],
  ['Backslash', 'sc02B', '\\', true], ['Comma', 'sc033', ',', true], ['Period', 'sc034', '.', true], ['Slash', 'sc035', '/', true],
  ['IntlBackslash', 'sc056', '\\', false]];
const CODE_KEYS = {
  NumpadAdd: 'NumpadAdd', NumpadSubtract: 'NumpadSub', NumpadMultiply: 'NumpadMult', NumpadDivide: 'NumpadDiv',
  NumpadDecimal: 'NumpadDot', NumpadEnter: 'NumpadEnter', Space: 'Space', Enter: 'Enter', Tab: 'Tab',
  Backspace: 'Backspace', Delete: 'Delete', Insert: 'Insert', Home: 'Home', End: 'End', PageUp: 'PgUp', PageDown: 'PgDn',
  ArrowLeft: 'Left', ArrowRight: 'Right', ArrowUp: 'Up', ArrowDown: 'Down',
  PrintScreen: 'PrintScreen', Pause: 'Pause', ScrollLock: 'ScrollLock', Escape: 'Esc',
  ...Object.fromEntries(SYMBOL_KEYS.map(([code, name]) => [code, name])),
};
/* Keys that type nothing: fine as a hotkey alone or with only Shift */
const NON_TYPING = /^(F\d+|PrintScreen|Pause|ScrollLock)$/;
/* A pen's buttons (Rondell reads them from the pen's HID input), a finger held, a mouse's side buttons: held like a key,
   typed by nothing (fine alone), and never a RegisterHotKey key (no probe) */
const PTR_KEY = /^(PenButton2?|PenEraser|TouchHold|XButton[12])$/i;
function codeToKey(code) {
  let m;
  if ((m = /^Key([A-Z])$/.exec(code))) return m[1].toLowerCase();
  if ((m = /^Digit(\d)$/.exec(code))) return m[1];
  if (/^F([1-9]|1\d|2[0-4])$/.test(code)) return code;
  if (/^Numpad\d$/.test(code)) return code;
  return CODE_KEYS[code] || '';
}
function keyLabel(k) {
  if (/^Numpad\d$/.test(k)) return 'Numpad ' + k.slice(6);
  const sym = SYMBOL_KEYS.find(x => x[1].toLowerCase() === String(k).toLowerCase());
  if (sym) return S.keyLabels[sym[1]] || sym[2];
  const named = { NumpadAdd: 'Numpad +', NumpadSub: 'Numpad −', NumpadMult: 'Numpad ×', NumpadDiv: 'Numpad ÷', NumpadDot: 'Numpad .', NumpadEnter: 'Numpad Enter', PgUp: 'Page Up', PgDn: 'Page Down', PenButton: 'Pen button 1', PenButton2: 'Pen button 2', PenEraser: 'Eraser', TouchHold: 'Touch hold', XButton1: 'Mouse back', XButton2: 'Mouse forward' };
  if (named[k]) return named[k];
  return k.length === 1 ? k.toUpperCase() : k;
}
/* Parse "^!o" (hotkey) or "^{F8}a" (Send) into [{mods:[names], key}] */
function parseCombos(str, send) {
  const out = [];
  const re = send ? /([\^!+#]*)(\{[^}]+\}|[^])/g : /^([\^!+#]*)(.+)$/g;
  let m;
  while ((m = re.exec(str || ''))) {
    let key = m[2];
    if (send && key.length > 1 && key[0] === '{') key = key.slice(1, -1);
    out.push({ mods: MOD_ORDER.filter(([c]) => m[1].includes(c)).map(x => x[1]), key });
    if (!send) break;
  }
  return out;
}
function buildCombo(mods, key, send) {
  const pre = MOD_ORDER.filter(([, n]) => mods.includes(n)).map(x => x[0]).join('');
  const k = send && (key.length > 1 || '^!+#{}'.includes(key)) ? `{${key}}` : key;
  return pre + k;
}
const comboLabelParts = c => [...c.mods, keyLabel(c.key)];

const layer = () => $('#layer');
/* The popup and the one list are menu.js (rondellMenu: the note window and the chat panel load it too); these are Settings'
   names for them. pop is the open popup ({ el, anchor, tip }) while one is, for the Escape key and fields that ask */
let pop = null;
const untrack = then => () => { pop = null; if (then) then(); };
function closePopup(restore = true) { rondellMenu.close(restore); }
function openPopup(anchor, el, opts = {}) { pop = rondellMenu.popup(anchor, el, { ...opts, onClose: untrack(opts.onClose) }); }
const popupOpenFor = a => rondellMenu.openFor(a);
const placePopup = () => rondellMenu.place();
/* rondellMenu.list with Settings' glyphs (a footer icon may be a glyph's name); every dropdown, menu and picker */
function optList(o) {
  return rondellMenu.list({ ...o, check: () => ico('check', 16), searchIcon: () => ico('search', 15),
    footer: (o.footer || []).map(f => (typeof f.icon === 'string' ? { ...f, icon: () => ico(f.icon, 16) } : f)) });
}
function openList(anchor, ol) { pop = rondellMenu.show(anchor, ol, { onClose: untrack() }); }
/* A button that waits: disabled at once, a spinner in its place after 150 ms (a fast answer never flashes one), same width.
   Returns the function that ends it. */
function busyBtn(btn) {
  btn.disabled = true;
  btn.style.minWidth = btn.offsetWidth + 'px';
  const t = setTimeout(() => btn.classList.add('busy'), 150);
  return () => { clearTimeout(t); btn.disabled = false; btn.classList.remove('busy'); btn.style.minWidth = ''; };
}
/* One shake on the field that's wrong */
function shake(el) {
  if (!el) return;
  el.classList.remove('shake'); void el.offsetWidth; el.classList.add('shake');
  el.addEventListener('animationend', () => el.classList.remove('shake'), { once: true });
}
/* A Copy button says Copied, its glyph turned into a check, for a moment */
function copyDone(btn) {
  const lbl = btn.querySelector('.lbl');
  btn.classList.add('done'); if (lbl) lbl.textContent = 'Copied';
  clearTimeout(btn.doneTimer);
  btn.doneTimer = setTimeout(() => { btn.classList.remove('done'); if (lbl) lbl.textContent = 'Copy'; }, 1500);
}
/* A part that just opened grows to its height and fades in (430 ms) */
function grow(el) {
  if (!el.isConnected || !el.offsetHeight) return;
  const a = anim(el, [{ height: 0, opacity: 0 }, { height: el.offsetHeight + 'px', opacity: 1 }], { duration: 430, easing: easing('--spring-flat') });
  if (a) { el.style.overflow = 'hidden'; a.finished.then(() => { el.style.overflow = ''; }, () => {}); }
}
/* Tooltips from title: the first waits 600 ms, then rises in; within 400 ms of another one closing it shows at once.
   The title comes back when it closes (the native one doesn't show meanwhile). */
function initTips() {
  const tip = h('div.tip', { role: 'tooltip', 'aria-hidden': 'true' });
  document.body.append(tip);
  let cur = null, timer = 0, closed = 0;
  const show = now => {
    if (!cur || !cur.isConnected || D) return;   // (no tip while a pill is dragged)
    tip.textContent = cur.dataset.tip;
    const r = cur.getBoundingClientRect(), w = tip.offsetWidth, hgt = tip.offsetHeight, below = r.top - hgt - 8 < 4;
    tip.style.left = Math.round(Math.min(innerWidth - w - 6, Math.max(6, r.left + r.width / 2 - w / 2))) + 'px';
    tip.style.top = Math.round(below ? r.bottom + 8 : r.top - hgt - 8) + 'px';
    tip.classList.toggle('below', below); tip.classList.toggle('now', now);
    tip.classList.add('on');
  };
  const hide = () => {
    clearTimeout(timer);
    if (cur) { if (!cur.title) cur.title = cur.dataset.tip; if (tip.classList.contains('on')) closed = Date.now(); }
    cur = null; tip.classList.remove('on', 'now');
  };
  document.addEventListener('pointerover', e => {
    const el = e.target.closest && e.target.closest('[title]');
    if (!el || el === cur || e.pointerType === 'touch') return;
    hide();
    cur = el; el.dataset.tip = el.title; el.removeAttribute('title');
    if (Date.now() - closed < 400) show(true); else timer = setTimeout(() => show(false), 600);
  });
  document.addEventListener('pointerout', e => { if (cur && !cur.contains(e.relatedTarget)) hide(); });
  for (const t of ['pointerdown', 'keydown', 'wheel']) document.addEventListener(t, hide, true);
  // a help "?" (helpTip) also shows its tip when the keyboard reaches it
  document.addEventListener('focusin', e => {
    const el = e.target.closest && e.target.closest('.help[title]');
    if (!el || !el.matches(':focus-visible')) return;
    hide();
    cur = el; el.dataset.tip = el.title; el.removeAttribute('title');
    show(true);
  });
  document.addEventListener('focusout', e => { if (cur && e.target === cur) hide(); });
}
/* A small "?" beside a control: its one-sentence help as a tooltip on hover and on keyboard focus (initTips), and the
   button's description for a screen reader; atLabel: it goes right after a row's label (a switch's, slider's or list's).
   warn (its name, 'Key clash'): a warning's triangle instead, right after the control it is about, hidden while it has
   nothing to say (sayTip); its span is a live region, so a new warning is heard. It never adds a line or height. */
function helpTip(text, atLabel, warn) {
  const id = nid('help');
  if (warn) return [h('button.help.warn', { type: 'button', 'aria-label': warn, 'aria-describedby': id, title: text, hidden: !text }, ico('alert', 14)), h('span.sr-only', { id, role: 'status' }, text)];
  return [h('button.help' + (atLabel ? '.at-label' : ''), { type: 'button', 'aria-label': 'Help', 'aria-describedby': id, title: text }, '?'), h('span', { id, hidden: true }, text)];
}
/* A warn helpTip's message, '' = none (the mark hides); while its tip shows, the tip's copy (initTips restores the title from it) */
function sayTip([mark, why], text) {
  if (why.textContent === text) return;   // (the same words again aren't heard again)
  mark.hidden = !text; why.textContent = text;
  if ('tip' in mark.dataset && !mark.hasAttribute('title')) mark.dataset.tip = text; else mark.title = text;
}
/* Motion from script (Web Animations): off in previews (#still=1); reduced motion keeps only the fades. Reduced motion is
   System → Reduce motion alone (Windows' Animation effects doesn't count); paintCalm keeps html.calm, which the CSS's
   reduced-motion rules match, in step with it (touch, renderPage) */
const still = () => document.documentElement.classList.contains('still');
const calm = () => !!(S.settings && S.settings.reduceMotion);
const paintCalm = () => document.documentElement.classList.toggle('calm', calm());
paintCalm();
const easing = name => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
/* A colour token as a canvas or a colour input can take it (an opaque one as #rrggbb): the tokens are light-dark() pairs,
   resolved by the scheme where el sits, or by scheme ('dark': a native surface's) */
function tokenColor(name, el = document.body, scheme = '') {
  const p = el.appendChild(document.createElement('i'));
  p.style.color = `var(${name})`;
  p.style.colorScheme = scheme;
  const c = getComputedStyle(p).color, m = c.match(/^rgb\((\d+), (\d+), (\d+)\)$/);
  p.remove();
  return m ? '#' + m.slice(1).map(x => (+x).toString(16).padStart(2, '0')).join('') : c;
}
function anim(el, frames, opts) {
  if (still() || !el.animate) return null;
  if (calm()) {
    frames = frames.map(f => { const g = { ...f }; delete g.transform; delete g.height; return g; });
    if (!frames.some(f => 'opacity' in f)) return null;
  }
  return el.animate(frames, opts);
}
/* FLIP: the items (keyed by data-k) that stay glide from where they were; new ones fade in. change() rebuilds them. */
function flip(box, sel, change) {
  const before = new Map([...box.querySelectorAll(sel)].map(e => [e.dataset.k, e.getBoundingClientRect()]));
  change();
  if (!before.size) return;
  const glide = { duration: 300, easing: easing('--spring-flat') };
  for (const e of box.querySelectorAll(sel)) {
    const b = before.get(e.dataset.k);
    if (!b) { anim(e, [{ opacity: 0, transform: 'scale(.97)' }, { opacity: 1, transform: 'none' }], { duration: 160, delay: 60, easing: easing('--ease-out'), fill: 'backwards' }); continue; }
    const a = e.getBoundingClientRect(), dx = b.left - a.left, dy = b.top - a.top;
    if (dx || dy) anim(e, [{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'none' }], glide);
  }
}
/* Runs an element's exit (its .out animation in the CSS), then removes it; at once when nothing animates (#still=1) */
function leave(el) { rondellMenu.leave(el); }

/* items: () => [{ value, label, icon?, sub?, badge?, disabled? }] (one group), or groups: () => [{ label?, empty?, items }];
   onOpen(refill): a list that comes later (refill() repaints it and the trigger); title: the trigger's own tooltip, else
   the picked row's sub */
function dropdown({ items, groups, value, onChange, footer = [], placeholder = 'Choose…', label, labelledby, id, cls = '', title, search, onOpen }) {
  let cur = value;
  const all = groups || (() => [{ items: items() }]);
  const btn = h('button.dd', { type: 'button', 'aria-haspopup': 'listbox', 'aria-expanded': 'false', 'aria-label': label, 'aria-labelledby': labelledby, id });
  if (cls) btn.classList.add(...cls.split(' '));
  const paint = () => {
    const it = all().flatMap(g => g.items).find(i => i.value === cur);
    setKids(btn,
      it && it.icon ? it.icon() : null,
      h('span.dd-label' + (it ? '' : '.ph'), it ? it.label : placeholder),
      it && it.badge ? it.badge() : null,
      h('span.dd-caret', ico('chevdown', 16)));
    const tip = title || (it && it.sub);
    if (popupOpenFor(btn)) pop.tip = tip;
    else if (tip) btn.title = tip; else btn.removeAttribute('title');
  };
  const choose = v => { cur = v; paint(); closePopup(true); onChange(v); };
  const open = () => {
    if (popupOpenFor(btn)) { closePopup(true); return; }
    const ol = optList({ groups: all, selected: v => v === cur, onPick: it => choose(it.value), label, search,
      footer: footer.map(f => ({ ...f, onClick: () => { closePopup(false); f.onClick(); } })) });
    openList(btn, ol);
    if (onOpen) onOpen(() => { paint(); if (popupOpenFor(btn)) { ol.fill(); placePopup(); } });
  };
  btn.addEventListener('click', open);
  btn.addEventListener('keydown', e => { if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && !popupOpenFor(btn)) { e.preventDefault(); open(); } });
  btn.setValue = v => { cur = v; paint(); };
  btn.get = () => cur;
  paint();
  return btn;
}

function segmented({ options, value, onChange, label, cls = '' }) {
  let cur = value;
  const wrap = h('div.seg', { role: 'radiogroup', 'aria-label': label });
  if (cls) wrap.classList.add(...cls.split(' '));
  // onChange may repaint the whole control (ring tabs, a key source): focus then goes to the new copy's choice
  const pick = n => {
    set(options[n].value, true);
    if (btns[n].isConnected) btns[n].focus();
    else if (label) refocus(`.seg[aria-label="${CSS.escape(label)}"] .seg-b.on`);
  };
  // an option can be disabled (its title says why); the arrow keys pass over it
  const btns = options.map((o, i) => h('button.seg-b', { type: 'button', role: 'radio', disabled: !!o.disabled, title: o.title || null, onclick: () => pick(i) }, o.icon ? o.icon() : null, o.label));
  // One fill slides to the picked segment: placed without motion once the control has a size, then it glides
  const ind = h('span.seg-ind');
  const placeInd = glide => {
    const b = btns.find(x => x.classList.contains('on'));
    if (!b || !b.offsetWidth) { wrap.classList.remove('has-ind'); return; }
    if (!glide) ind.style.transition = 'none';
    Object.assign(ind.style, { width: b.offsetWidth + 'px', height: b.offsetHeight + 'px', transform: `translate(${b.offsetLeft}px, ${b.offsetTop}px)` });
    wrap.classList.add('has-ind');
    if (!glide) { void ind.offsetWidth; ind.style.transition = ''; }
  };
  new ResizeObserver(() => placeInd(false)).observe(wrap);
  const paint = () => {
    btns.forEach((b, i) => {
      const on = options[i].value === cur;
      b.setAttribute('aria-checked', String(on)); b.tabIndex = on ? 0 : -1; b.classList.toggle('on', on);
    });
    if (wrap.isConnected) placeInd(true);
  };
  function set(v, user) { cur = v; paint(); if (user) onChange(v); }
  wrap.addEventListener('keydown', e => {
    const d = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (!d) return;
    e.preventDefault();
    let i = options.findIndex(o => o.value === cur);
    for (let n = 0; n < options.length; n++) { i = (i + d + options.length) % options.length; if (!options[i].disabled) break; }
    if (!options[i].disabled && options[i].value !== cur) pick(i);
  });
  append(wrap, [ind, ...btns]);
  wrap.set = v => set(v, false);
  paint();
  return wrap;
}

/* help: what the switch does when on, one plain sentence; its ? (helpTip) goes right after the label (labelledby) once
   both are on the page, and the switch is described by it too */
function toggle({ checked, onChange, labelledby, help }) {
  const b = h('button.switch', { type: 'button', role: 'switch', 'aria-checked': String(!!checked), 'aria-labelledby': labelledby }, h('span.knob'));
  b.addEventListener('click', () => { const v = b.getAttribute('aria-checked') !== 'true'; b.setAttribute('aria-checked', String(v)); onChange(v); });
  if (help) {
    const tip = helpTip(help, true);
    b.setAttribute('aria-describedby', tip[1].id);
    helpLater(b, tip);
  }
  return b;
}
/* A switch is built before its label is on the page: its ? is placed when both are (one observer, only while some wait;
   a switch a repaint threw away before it was shown is let go after 10 s) */
const helpWait = new Map();
let helpObs = null;
function helpLater(sw, tip) {
  helpWait.set(sw, { tip, t: Date.now() });
  if (!helpObs) helpObs = new MutationObserver(placeHelp);
  helpObs.observe(document.body, { childList: true, subtree: true });
}
function placeHelp() {
  for (const [sw, { tip, t }] of helpWait) {
    if (!sw.isConnected) { if (Date.now() - t > 10000) helpWait.delete(sw); continue; }
    const lab = document.getElementById(sw.getAttribute('aria-labelledby'));
    if (!lab) continue;
    lab.after(...tip);
    helpWait.delete(sw);
  }
  if (!helpWait.size) helpObs.disconnect();
}
function switchRow(text, sub, checked, onChange, help) {
  const id = nid('sw');
  const sw = toggle({ checked, onChange, labelledby: id, help });
  const row = h('div.switch-row', { onclick: e => { if (!e.target.closest('.switch, .help')) sw.click(); } },
    h('span.sw-text', { id }, text, sub ? h('span.sw-sub', sub) : null), sw);
  return row;
}
/* A slider and its value (.slider-row: the range, then its output) from lo to hi in steps of step; show(v) writes the value
   ("300 ms"), say(v) reads it out; onChange(v) as it moves. el.inputId is the range's id (a label's for). */
function rangeSlider({ value, lo, hi, step = 1, show, say = show, onChange }) {
  const id = nid('f'), out = h('output', { for: id });
  const input = h('input', { id, type: 'range', min: String(lo), max: String(hi), step: String(step), value, oninput: () => { set(+input.value); onChange(+input.value); } });
  const set = v => { input.value = v; out.textContent = show(v); input.style.setProperty('--fill', ((v - lo) / (hi - lo) * 100) + '%'); input.setAttribute('aria-valuetext', say(v)); };
  set(value);
  return Object.assign(h('div.slider-row', input, out), { inputId: id });
}

/* The app behind a modal is made inert so focus stays inside */
const modals = [];
/* full: the dialog is the whole window (the gesture recorder): no head, the title starts the foot, a bar at the bottom,
   and the page under it is hidden */
/* focus: the action whose button starts focused (default: the first of a dangerous question's, else the last) */
/* at: the control that asked, where the sheet opens (placeSheet); null: there is none, it's centred */
function openModal({ title, body, actions = [], left = null, wide = false, full = false, focus = null, at = null, onClose }) {
  const opener = document.activeElement;
  const tid = nid('mt');
  const foot = h('div.modal-foot');
  const dlg = h('div.modal' + (full ? '.full' : '') + (wide ? '.wide' : ''), { role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': tid },
    full ? null : h('div.modal-head', h('h2', { id: tid }, title)),
    body == null ? null : h('div.modal-body', body),   // (a question needs only its title)
    actions.length || left ? foot : null);
  const hole = h('i.modal-hole');
  const back = h('div.backdrop' + (full ? '.full' : ''), { onmousedown: e => { if (e.target === back) close(); } }, hole, dlg);
  if (full) { foot.append(h('h2', { id: tid }, title)); els.app.classList.add('under-full'); }
  if (left) foot.append(h('div.left', left));
  const btns = actions.map(a => {
    const b = h('button.btn' + (a.kind ? '.' + a.kind.split(' ').join('.') : ''), { type: 'button', onclick: () => { if (a.onClick && a.onClick() === false) return; close(); } }, a.label);
    foot.append(b);
    return b;
  });
  layer().append(back);
  els.app.inert = true;
  // the last place the control and its panel were: it may go while the sheet is open (a closing sheet's button)
  let rect = null, panel = null;
  const place = () => {
    if (at && at !== document.body && at.isConnected) {
      const r = at.getBoundingClientRect();
      if (r.width) { rect = r; panel = (at.closest('.side, .when, .flow-start, .rb-main, .ed-main, .ag-wrap, .insp') || at).getBoundingClientRect(); }
    }
    placeSheet(back, dlg, hole, btns[actions.findIndex(a => !a.onClick)], rect, panel, at);
  };
  const sized = full ? null : new ResizeObserver(place);
  if (sized) sized.observe(dlg);
  const api = { el: dlg, btns, close, place: full ? null : place };
  modals.push(api);
  function close() {
    const i = modals.indexOf(api);
    if (i < 0) return;
    modals.splice(i, 1);
    sheetGone = performance.now();
    if (sized) sized.disconnect();
    leave(back);
    if (!modals.length) els.app.inert = false;
    if (full) els.app.classList.remove('under-full');
    if (opener && opener.isConnected) opener.focus({ preventScroll: true });
    if (onClose) onClose();
  }
  const dangerous = actions.some(a => /danger/.test(a.kind || ''));
  const focusEl = dlg.querySelector('.modal-body [role="radio"][tabindex="0"], .modal-body input, .modal-body .dd, .modal-foot .left input')
    || (focus != null ? btns[focus] : dangerous ? btns[0] : btns[btns.length - 1]);
  if (focusEl) setTimeout(() => focusEl.focus({ preventScroll: true }), 30);
  return api;
}
/* A sheet's place, from the rects of the control (r) and its panel: its button that only closes (closer) lands on the
   control, so a second click cancels (never over the sidebar, which stays readable); else it sits beside the panel, right
   then left, the control lit through the scrim, where a click reaches the backdrop and closes too; else, or with no
   control, the backdrop's grid centres it */
function placeSheet(back, dlg, hole, closer, r, panel, at) {
  const w = dlg.offsetWidth, tall = dlg.offsetHeight, edge = 10;
  const fits = ([x, y]) => x >= edge && y >= edge && x + w <= innerWidth - edge && y + tall <= innerHeight - edge;
  const cx = r ? r.left + r.width / 2 : 0, cy = r ? r.top + r.height / 2 : 0;
  const over = r && closer && !at.closest('.side') ? [Math.round(cx - closer.offsetLeft - closer.offsetWidth / 2), Math.round(cy - closer.offsetTop - closer.offsetHeight / 2)] : null;
  const y = r ? Math.round(Math.max(edge, Math.min(r.top - 8, innerHeight - edge - tall))) : 0;
  const spot = over && fits(over) ? over : r ? [[Math.round(panel.right + edge), y], [Math.round(panel.left - edge - w), y]].find(fits) : null;
  dlg.classList.toggle('docked', !!spot);
  dlg.style.left = spot ? spot[0] + 'px' : '';
  dlg.style.top = spot ? spot[1] + 'px' : '';
  dlg.style.transformOrigin = spot ? `${cx - spot[0]}px ${cy - spot[1]}px` : '';
  back.classList.toggle('holed', !!spot && spot !== over);
  if (spot && spot !== over) Object.assign(hole.style, { left: r.left + 'px', top: r.top + 'px', width: r.width + 'px', height: r.height + 'px', borderRadius: at.isConnected ? getComputedStyle(at).borderRadius : '' });
}
addEventListener('resize', () => modals.forEach(m => { if (m.place) m.place(); }));
/* Sheets land on or beside the last click, and a review opens where the sheet before it stood: a double click's second press
   answers nothing. It never reaches a sheet's button or backdrop, nor what a closing sheet uncovered, and leaves the focus */
let sheetGone = 0;
for (const type of ['mousedown', 'click', 'dblclick']) document.addEventListener(type, e => {
  if (e.detail < 2) return;
  const answer = modals.length && (e.target.matches('.backdrop') || e.target.closest('.modal-foot > .btn'));
  if (answer || performance.now() - sheetGone < 600) { e.preventDefault(); e.stopPropagation(); }
}, true);
/* The screen as a canvas (the gesture recorder, a drawn area): the window covers its monitor (op cover, whose reply names
   it: onMonitor) under a full modal, and uncovers it as the modal closes */
let coverWait = null;
function coverModal({ onMonitor, onClose, ...o }) {
  coverWait = onMonitor || null;
  host.post({ op: 'cover', on: true });
  return openModal({ ...o, full: true, onClose: () => { coverWait = null; host.post({ op: 'cover', on: false }); if (onClose) onClose(); } });
}
// what could turn a line around on screen, so its host or program reads as something else
const DIRECTION = /[\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/g;
/* warn: lines under the text (steps that act on the computer, key sources an import changes); past 6 lines the rest fold
   into "+N more", which opens them. keep: lines shown first, each with the warning sign, that never fold (high risks), so a
   long list can't hide one. plain: lines after those that never fold, with no sign. A line past 160 characters keeps its two ends, and Show all opens it: 60 KB of host would push
   the rest off the sheet. A note in brackets at its end stays whole: it names where the line goes. review: what was pasted or imported, listed to check: Cancel is the primary and starts focused,
   the OK stays quiet */
function confirmDialog({ title, text, okLabel, danger, review, at = null, onOk, warn = [], keep = [], plain = [], onClose }) {
  const all = [...keep, ...plain, ...warn], shown = Math.max(5, keep.length) + plain.length;   // (a plain line folds no other away)
  let m;
  // a button that goes with its click leaves the focus nowhere
  const open = (label, fn) => h('button.btn.ghost.sm', { type: 'button', onclick: () => { fn(); m.btns[0].focus(); } }, label);
  const row = (l, hi) => {
    const full = String(l).replace(DIRECTION, ''), note = / \([^()]{49,1000}\)$/.exec(full), tail = note ? note[0].length : 50, long = full.length > 110 + tail;
    const li = h(hi ? 'li.hi' : 'li', hi ? ico('alert', 15) : null, long ? `${full.slice(0, 100)}…${full.slice(-tail)}` : full);
    if (long) li.append(open('Show all', () => setKids(li, hi ? ico('alert', 15) : null, full)));
    return li;
  };
  const rows = all.slice(0, all.length > shown + 1 ? shown : all.length).map((l, i) => row(l, i < keep.length));
  if (all.length > shown + 1) {
    const more = h('li', open(`+${all.length - shown} more`, () => more.replaceWith(...all.slice(shown).map(l => row(l, false)))));
    rows.push(more);
  }
  m = openModal({ title, at, onClose, focus: review ? 0 : null, body: [text ? h('p', { style: 'color:var(--t2)' }, text) : null, rows.length ? h('ul.warn-list', { 'aria-label': 'Check these' }, rows) : null], actions: [{ label: 'Cancel', kind: review ? 'primary' : 'ghost' }, { label: okLabel, kind: danger ? 'danger solid' : review ? 'ghost' : 'primary', onClick: onOk }] });
  return m;
}
document.addEventListener('keydown', e => {
  if (e.key === 'Tab' && modals.length) {
    const top = modals[modals.length - 1].el;
    const f = [...top.querySelectorAll('button, input, textarea, [tabindex="0"], [contenteditable="true"]')].filter(x => !x.disabled && x.offsetParent !== null);
    if (!f.length) return;
    const first = f[0], last = f[f.length - 1];
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
    return;
  }
  if (e.key !== 'Escape' || e.defaultPrevented || recording) return;
  if (pop) { e.preventDefault(); closePopup(true); }
  else if (modals.length) { e.preventDefault(); modals[modals.length - 1].close(); }
  else if (AG.busy && agentHost && agentHost.isConnected) { e.preventDefault(); agentCancel(); }   // building: Escape cancels, wherever the focus is; it doesn't close the pill
  // (a pill's editor: on Rings, or a library pill's on Shortcuts; other pages clear S.pillId)
  else if (S.pillId && editorHooks.back && editorHooks.back()) e.preventDefault();   // the step picker: back to what the inspector had
  else if (S.pillId && ((pillHost && pillHost.contains(document.activeElement)) || !typingIn(document.activeElement))) { e.preventDefault(); closePillToRing(); }
  else if (S.page === 'rings' && S.shelf) { e.preventDefault(); closeShelf(); }
  else if (S.page === 'rings' && S.when && !typingIn(document.activeElement)) { e.preventDefault(); closeWhen(); }
});
/* Ctrl+Z outside a text field undoes the last change to the rings */
document.addEventListener('keydown', e => {
  if (!(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || e.key.toLowerCase() !== 'z' || modals.length || recording) return;
  const a = document.activeElement;
  if (a && (a.isContentEditable || a.matches('input:not([type=checkbox]):not([type=color]), textarea'))) return;
  e.preventDefault();
  undo();
});
/* Escape closes the open pill from anywhere but a field with text outside it (the agent bar's draft) */
const typingIn = el => !!el && ((el.matches('input[type=text], input:not([type]), textarea') && el.value !== '') || (el.isContentEditable && el.textContent.replace(/\u200b/g, '') !== ''));

/* Toasts stack like cards from the page's top bar: the newest in front, older ones tucked 8 px behind it, their edges
   peeking below (3 show). Hovering the stack fans them out downward and holds them all; focus holds one (its Undo must not
   vanish under the hand). Previews show them fanned out. */
let toastsOpen = false;
function toast({ text, action, ms = 7000 }) {
  const t = h('div.toast', h('span', text));
  if (action) t.append(h('button.btn.sm.primary', { type: 'button', onclick: () => { action.onClick(); dropToast(t); } }, action.label));
  els.toasts.append(t);
  let timer = 0, end = Date.now() + ms;
  t.run = () => { clearTimeout(timer); timer = setTimeout(() => dropToast(t), Math.max(1500, end - Date.now())); };
  t.hold = () => { clearTimeout(timer); end = Date.now() + Math.max(1500, end - Date.now()); };
  t.addEventListener('focusin', t.hold);
  t.addEventListener('focusout', e => { if (!t.contains(e.relatedTarget) && !toastsOpen) t.run(); });
  if (toastsOpen) t.hold(); else t.run();
  // it drops in from above the stack
  t.style.transform = 'translateX(-50%) translateY(-16px) scale(.96)'; t.style.opacity = '0';
  void t.offsetWidth;
  t.style.opacity = '';
  layoutToasts();
}
function dropToast(t) {
  if (!t.isConnected || t.classList.contains('out')) return;
  t.hold();
  t.classList.add('out');
  if (still()) t.remove();
  else { t.style.opacity = '0'; t.style.transform += ' translateY(-8px)'; setTimeout(() => t.remove(), 220); }
  if (!els.toasts.querySelector('.toast:not(.out)')) toastsOpen = false;
  layoutToasts();
}
function layoutToasts() {
  const list = [...els.toasts.querySelectorAll('.toast:not(.out)')].reverse(), open = toastsOpen || still();
  let y = 0;
  list.forEach((t, i) => {
    t.style.transform = `translateX(-50%) translateY(${open ? y : 8 * i}px) scale(${open ? 1 : 1 - .05 * i})`;
    t.style.opacity = open || i < 3 ? '' : '0';
    t.style.zIndex = String(list.length - i);
    t.classList.toggle('behind', !open && i > 0);
    y += t.offsetHeight + 8;
  });
}
function initToasts() {
  const each = f => els.toasts.querySelectorAll('.toast:not(.out)').forEach(f);
  els.toasts.addEventListener('pointerover', e => {
    if (toastsOpen || !e.target.closest('.toast')) return;
    toastsOpen = true; each(t => t.hold()); layoutToasts();
  });
  els.toasts.addEventListener('pointerout', e => {
    if (!toastsOpen || (e.relatedTarget && e.relatedTarget.closest && e.relatedTarget.closest('.toast'))) return;
    toastsOpen = false; each(t => { if (!t.contains(document.activeElement)) t.run(); }); layoutToasts();
  });
}

const NON_CHAT = /embedding|whisper|tts|dall-e|moderation|davinci|babbage|realtime|audio|transcribe|image|search-preview|omni-moderation/i;
// OpenAI's models that make a picture or a sound (generate::id_route, a hand copy; tests/fixtures/generate/id-routes.json checks both)
const OPENAI_MAKES = /^(gpt-image-|chatgpt-image-|tts-|gpt-.*-tts)/i;
// What a model makes by its id alone, until modelMakes says (generate::id_route, a hand copy; id-routes.json checks it through mockMakes)
function idOuts(prov, model) {
  const last = String(model || '').toLowerCase().split('/').pop(), s = p => last.startsWith(p);
  const openai = prov === 'openai', google = prov === 'google', image = last.includes('-image') || last.includes('nano-banana'), tts = last.includes('-tts');
  const picture = openai ? s('gpt-image-') || s('chatgpt-image-') : google && image;
  const audio = openai ? s('tts-') || (s('gpt-') && tts) : google && tts;
  const video = google && s('gemini-omni-');
  return picture ? ['picture'] : audio ? ['audio'] : video ? ['video'] : [];
}
const API = {
  typesafe: {
    url: 'https://api.typesafe.ai/v1/models',
    headers: k => ({ Authorization: 'Bearer ' + k }),
    parse: j => (j.models || []).map(m => ({ id: m.name, name: m.name })),
  },
  anthropic: {
    url: 'https://api.anthropic.com/v1/models?limit=1000',
    headers: k => ({ 'x-api-key': k, 'anthropic-version': '2023-06-01', 'anthropic-dangerous-direct-browser-access': 'true' }),
    parse: j => (j.data || []).map(m => ({ id: m.id, name: m.display_name || m.id })),
  },
  google: {
    url: 'https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000',
    headers: k => ({ 'x-goog-api-key': k }),
    parse: j => (j.models || []).filter(m => (m.supportedGenerationMethods || []).includes('generateContent'))
      .map(m => ({ id: String(m.name).replace(/^models\//, ''), name: m.displayName || m.name })),
  },
  openai: {
    url: 'https://api.openai.com/v1/models',
    headers: k => ({ Authorization: 'Bearer ' + k }),
    parse: j => (j.data || []).map(m => m.id).filter(id => !NON_CHAT.test(id) || OPENAI_MAKES.test(id)).sort().map(id => ({ id, name: id })),
  },
};
async function getKey(prov) {
  const p = S.settings.providers[prov];
  if (p.keySource === 'paste') {
    if (S.keyPending[prov]) return S.keyPending[prov];
    return p.key ? host.keyValue({ provider: prov }) : '';
  }
  if (p.keySource === 'env' && p.env) return host.keyValue({ env: p.env });
  return '';
}
/* A local server's models, a compatible provider's or the Antigravity CLI's: Rondell asks (local servers let few web pages
   in, not every provider sends CORS headers, and the key stays in Rondell), at the address and with the key just saved.
   The Antigravity CLI may have to start first: Rust gives it a minute */
function fetchLocalModels(prov = 'local') {
  flushSave();
  const id = ++localSeq, name = provInfo(prov).name;
  return new Promise(resolve => {
    const t = setTimeout(() => { localWait.delete(id); resolve({ ok: false, error: 'Rondell didn’t answer. Try again.' }); }, prov === 'antigravity' ? 65000 : 20000);
    localWait.set(id, m => {
      clearTimeout(t);
      if (!m.ok) {
        const st = m.status;
        resolve({ ok: false, error: [400, 401, 403].includes(st) ? `${name} didn't accept this key. Double-check it.`
          : st === 429 ? `${name} says too many requests right now. Try again in a minute.`
            : st ? `${name} had a problem (code ${st}). Try again in a bit.` : `${m.error || 'The list didn’t load'}.` });
        return;
      }
      // embedding models can't chat; some providers name their models; a compatible provider's go by id
      const names = Array.isArray(m.names) ? m.names : [];
      let models = (Array.isArray(m.models) ? m.models : []).map((x, i) => ({ id: String(x), name: String(names[i] || x) })).filter(x => !/embed|minilm|rerank/i.test(x.id));
      if (prov !== 'local') models = models.filter(x => !NON_CHAT.test(x.id)).sort((a, b) => a.id.localeCompare(b.id));
      S.modelLists[prov] = models;
      resolve({ ok: true, models });
    });
    host.post({ op: 'localModels', id, ...(prov !== 'local' ? { provider: prov } : {}) });
  });
}
/* The built-in models that are downloaded, for the add-model dialog */
function fetchBuiltinModels() {
  return new Promise(resolve => {
    const t = setTimeout(() => resolve({ ok: false, error: 'Rondell didn’t answer. Try again.' }), 20000);
    builtinRefresh(b => {
      clearTimeout(t);
      if (!b.ok) { resolve({ ok: false, error: b.error || 'The catalog couldn’t be read.' }); return; }
      const here = b.models.filter(m => BUILTIN_ROLES.includes(m.role) && m.state === 'installed');
      // one switched off isn't used, so it isn't offered
      const models = here.filter(m => !builtinOff(m.id)).map(m => ({ id: m.id, name: m.name }));
      S.modelLists.builtin = models;
      resolve(models.length ? { ok: true, models } : { ok: false, error: here.length ? 'Every downloaded built-in model is off. Turn one on under Built-in models.' : 'No built-in model is downloaded yet. Download one under Built-in models.' });
    });
  });
}
async function fetchModels(prov) {
  if (prov === 'local') return fetchLocalModels();
  if (prov === 'builtin') return fetchBuiltinModels();
  if (prov === 'antigravity') return fetchLocalModels(prov);
  const name = provInfo(prov).name;
  const p = S.settings.providers[prov];
  if (p.keySource === 'none') return { ok: false, error: `${name} is switched off. Turn it on in the card above.` };
  if (isCompat(prov)) {
    const has = p.keySource === 'paste' ? !!(S.keyPending[prov] || p.key) : S.env.some(e => e.name === p.env && e.set);
    if (!has) return { ok: false, error: p.keySource === 'env' ? `No key found in ${p.env || 'that variable'}. Check the variable or paste the key instead.` : 'No key yet. Paste your key first.' };
    return fetchLocalModels(prov);
  }
  const key = await getKey(prov);
  if (!key) return { ok: false, error: p.keySource === 'env' ? `No key found in ${p.env || 'that variable'}. Check the variable or paste the key instead.` : 'No key yet. Paste your key first.' };
  try {
    const r = await fetch(API[prov].url, { headers: API[prov].headers(key) });
    if (!r.ok) {
      if ([400, 401, 403].includes(r.status)) return { ok: false, error: `${name} didn't accept this key. Double-check it.` };
      if (r.status === 429) return { ok: false, error: `${name} says too many requests right now. Try again in a minute.` };
      return { ok: false, error: `${name} had a problem (code ${r.status}). Try again in a bit.` };
    }
    const models = API[prov].parse(await r.json());
    S.modelLists[prov] = models;
    return { ok: true, models };
  } catch (e) {
    return { ok: false, error: `Couldn't reach ${name}. Check your internet connection.` };
  }
}

/* Template fields save the plain string, e.g. "Fix this: {selection}". */
const ZW = '\u200b';
const lastRange = new WeakMap();
document.addEventListener('selectionchange', () => {
  const s = getSelection();
  if (!s.rangeCount) return;
  const n = s.anchorNode && (s.anchorNode.nodeType === 1 ? s.anchorNode : s.anchorNode.parentElement);
  const ed = n && n.closest && n.closest('.tpl-edit');
  if (ed) lastRange.set(ed, s.getRangeAt(0).cloneRange());
});
/* A datum in a template field: its name and number (dataNo: "AI answer 2"), its last Try it value as the tooltip, a warning one
   when nothing gives it (the message as the tooltip). tok(v): the editor's resolve for this step; else the plain label */
function tokNode(v, tok) {
  const r = tok ? tok(v) : { name: (VARS[v] || {}).label || v, state: 'ok' }, ok = r.state === 'ok';
  const t = h('span.token' + (ok ? '' : '.warn'), { contenteditable: 'false', 'data-v': v, title: ok ? r.val || null : r.msg }, r.name, r.n ? ` ${r.n}` : '',
    ok && r.val ? h('span.tv', trunc(r.val, 24)) : null);
  if (ok && r.dk) { t.dk = r.dk; t.dataset.k = r.name; }
  return t;
}
function serialize(root) {
  let out = '';
  const walk = (n, first) => {
    for (const c of n.childNodes) {
      if (c.nodeType === 3) out += c.data.replace(/\u200b/g, '');
      else if (c.nodeType === 1) {
        if (c.dataset && c.dataset.v) out += `{${c.dataset.v}}`;
        else if (c.dataset && c.dataset.p) out += c.dataset.p;   // a picture put in: its name, rondel-pic-N
        else if (c.tagName === 'BR') out += '\n';
        else { if ((c.tagName === 'DIV' || c.tagName === 'P') && out && !out.endsWith('\n')) out += '\n'; walk(c); }
      } else if (c.nodeType === 11) walk(c);
    }
  };
  walk(root);
  return out;
}
/* A picture put into a wording (Ask AI's questions): a token with its thumbnail, saved as its name (rondel-pic-N); pic(name)
   → {url, label}, null when the step has no such picture (it stays text) */
const PIC_RE = /rondel-pic-[1-9]\d*/g;
function picNode(name, pic) {
  const p = pic(name);
  return h('span.token.pic', { contenteditable: 'false', 'data-p': name, title: `${p.label}, a picture you added` }, h('img', { src: p.url, alt: '' }), p.label);
}
function paintTpl(ed, value, tok, pic) {
  ed.replaceChildren();
  let last = 0, m;
  const re = new RegExp(pic ? `${VAR_RE.source}|${PIC_RE.source}` : VAR_RE.source, 'gu');
  const str = String(value || '');
  while ((m = re.exec(str))) {
    const isPic = !m[1];
    if (isPic ? !pic(m[0]) : !isDatum(m[1])) continue;   // an unknown {name} stays text, as the engine leaves it
    if (m.index > last) ed.append(document.createTextNode(str.slice(last, m.index)));
    ed.append(isPic ? picNode(m[0], pic) : tokNode(m[1], tok), document.createTextNode(ZW));
    last = m.index + m[0].length;
  }
  if (last < str.length) ed.append(document.createTextNode(str.slice(last)));
  if (str.endsWith('\n')) ed.append(document.createTextNode(ZW));
}
/* tok(v): what a datum in it is called and where it comes from (tokNode); pick(anchor, then): the data picker, then(v) puts the
   picked datum in at the caret (its "+ Add data"); pic and addPic(anchor, then): pictures in it (picNode) and its "+ Add
   picture", then(name) puts one in */
function tplField({ id, value, onChange, multi, placeholder, tok, pick, pic, addPic }) {
  const ed = h('div.tpl-edit' + (multi ? '.multi' : ''), { id, role: 'textbox', contenteditable: 'true', 'aria-multiline': String(!!multi), 'data-ph': placeholder || '', spellcheck: 'false' });
  paintTpl(ed, value, tok, pic);
  // while its data picker is open the field keeps its nodes, so the caret it had is where the pick goes
  let picking = false;
  ed.repaint = () => { if (!picking) paintTpl(ed, serialize(ed), tok, pic); };   // its data's names and values again (a run, a moved step)
  ed.addEventListener('focus', () => { picking = false; });
  const emit = () => onChange(serialize(ed));
  const insertAt = node => {
    const s = getSelection();
    const sv = lastRange.get(ed);
    let r = sv && ed.contains(sv.startContainer) ? sv : null;
    if (!r) { r = document.createRange(); r.selectNodeContents(ed); r.collapse(false); }
    r.deleteContents();
    r.insertNode(node);
    r.setStartAfter(node); r.collapse(true);
    ed.focus();
    s.removeAllRanges(); s.addRange(r);
    lastRange.set(ed, r.cloneRange());
  };
  ed.addEventListener('input', emit);
  ed.addEventListener('blur', () => ed.repaint());
  ed.addEventListener('keydown', e => {
    if (e.key === 'Enter') {
      e.preventDefault();
      if (!multi) return;
      const s = getSelection();
      if (!s.rangeCount) return;
      const r = s.getRangeAt(0);
      r.deleteContents();
      const nl = document.createTextNode('\n' + ZW);
      r.insertNode(nl);
      r.setStart(nl, 1); r.collapse(true);
      s.removeAllRanges(); s.addRange(r);
      emit();
    }
  });
  ed.addEventListener('paste', e => {
    e.preventDefault();
    let t = (e.clipboardData || window.clipboardData).getData('text/plain') || '';
    if (!multi) t = t.replace(/\s*\n\s*/g, ' ');
    const s = getSelection();
    if (!s.rangeCount) return;
    const r = s.getRangeAt(0);
    r.deleteContents();
    const n = document.createTextNode(t);
    r.insertNode(n);
    r.setStartAfter(n); r.collapse(true);
    s.removeAllRanges(); s.addRange(r);
    emit();
  });
  ed.addEventListener('drop', e => e.preventDefault());
  const copyOut = cut => e => {
    const s = getSelection();
    if (!s.rangeCount || s.isCollapsed) return;
    const frag = s.getRangeAt(0).cloneContents();
    e.clipboardData.setData('text/plain', serialize(frag));
    e.preventDefault();
    if (cut) { s.getRangeAt(0).deleteContents(); emit(); }
  };
  ed.addEventListener('copy', copyOut(false));
  ed.addEventListener('cut', copyOut(true));

  const wrap = h('div.tpl', ed);
  const acts = addPic ? h('div.tpl-acts') : wrap;
  if (pick) {
    const add = h('button.btn.ghost.sm.add-data', { type: 'button', 'aria-haspopup': 'listbox', 'aria-expanded': 'false', onmousedown: e => e.preventDefault(),
      onclick: () => { picking = true; pick(add, v => { insertAt(tokNode(v, tok)); insertAt(document.createTextNode(ZW)); emit(); }); } }, ico('plus', 13), 'Add data');
    acts.append(add);
  }
  if (addPic) {
    const add = h('button.btn.ghost.sm.add-data.add-pic', { type: 'button', 'aria-haspopup': 'listbox', 'aria-expanded': 'false', onmousedown: e => e.preventDefault(),
      onclick: () => { picking = true; addPic(add, name => { insertAt(picNode(name, pic)); insertAt(document.createTextNode(ZW)); emit(); }); } }, ico('plus', 13), 'Add picture');
    acts.append(add);
    wrap.append(acts);
  }
  return wrap;
}

let recording = false;

/* Shortcuts (docs/hotkeys-and-gestures.md): a key or a gesture belongs to the global ring ("Global": settings hotkeys and
   gesture), a ring (hotkeys, gesture) or a pill (hotkey, gesture). An owner is {ref, name}: ref is S.settings, the ring or
   the pill. A clash is shown where the user records, never blocked (Rondell skips the later owner's key). An off ring and its pills
   hold no key or gesture (Rondell doesn't register them), so they're no owner; a library pill owns only its key (hook.rs build). */
const hkNorm = k => String(k || '').replace(/^[$~*]+/, '').toLowerCase();
const scOwners = () => [{ ref: S.settings, name: 'Global' },
  ...S.settings.rings.filter(g => !g.off).map(g => ({ ref: g, name: `${trunc(g.name || 'Untitled ring', 20)} ring` })),
  ...S.settings.rings.filter(g => !g.off).flatMap(g => g.pills.map(p => ({ ref: p, name: trunc(pillName(p), 20) }))),
  ...S.settings.library.pills.filter(p => p.hotkey).map(p => ({ ref: p, name: trunc(pillName(p), 20) }))];
const scKeys = ref => (ref === S.settings ? S.settings.hotkeys : ref.hotkeys ? ref.hotkeys : ref.hotkey ? [ref.hotkey] : []);
const scGesture = ref => { const g = ref.gesture; return g && g.points && g.points.length >= 2 ? g : null; };
/* A hotkey as one string however it's written: "#^D", "^#d" and "<^#d" (a side) are "^#d" */
const hkCanon = k => { const c = parseCombos(hkNorm(k).replace(/[<>](?=[\^!+#])/g, ''), false)[0]; return c ? buildCombo(c.mods, c.key, false) : ''; };
/* Windows 11's own shortcuts (support.microsoft.com, "Keyboard shortcuts in Windows"), app shortcuts left out. Rondell's hook
   sees a key before Windows does, so a hotkey on one of these takes it over ('takes': said, not refused). The secure
   desktop's never reach the hook, so a hotkey there could never fire ('kept': refused). Win + J (Recall) is only on some
   PCs: the probe finds it where Explorer holds it */
const WIN_KEYS = (() => {
  const t = {}, digits = '1234567890'.split('');
  // (the symbol keys by scan code, where they are on a US keyboard: , / - . ; =)
  ['#a', '#+a', '#!b', '#b', '#c', '#^c', '#!d', '#!Down', '#!Up', '#sc033', '#^Enter', '#^f', '#^q', '#^+b', '#^Space', '#^v', '#d',
    '#Down', '#e', '#Esc', '#f', '#sc035', '#g', '#h', '#Home', '#i', '#k', '#Left', '#m', '#sc00C', '#NumpadSub', '#n', '#o', '#p', '#Pause',
    '#sc034', '#sc027', '#sc00D', '#NumpadAdd', '#PrintScreen', '#q', '#r', '#Right', '#s', '#+Down', '#+Left', '#+m', '#+r', '#+Right', '#+s',
    '#+Space', '#+Up', '#+v', '#Space', '#Tab', '#u', '#Up', '#v', '#w', '#x', '#y', '#z', '#t', '#+t', '#^d', '#^Left', '#^Right',
    '#^F4', ...['#', '#+', '#^', '#!'].flatMap(m => digits.map(d => m + d)),
    '!Tab', '^!Tab', '!Esc', '^Esc', '^+Esc', '!F4', '!Space', '!PrintScreen', 'PrintScreen'].forEach(k => { t[hkCanon(k)] = 'takes'; });
  ['#l', '^!Delete'].forEach(k => { t[hkCanon(k)] = 'kept'; });
  return t;
})();
const winKey = combo => WIN_KEYS[hkCanon(combo)] || '';
/* Keys another program holds (op keyProbe: Rondell tries RegisterHotKey), asked once per page load: a key not asked yet
   counts as free until the answer repaints the controls */
const keysHeld = new Map();
const probeWaits = new Map();   // a key asked and not answered yet: what waits for its answer (keyHeldSoon)
let probeAsk = null;
function keyHeld(combo) {
  const k = hkCanon(combo);
  if (PTR_KEY.test(k.replace(/^[\^!+#]+/, ''))) return false;
  if (!keysHeld.has(k)) {
    keysHeld.set(k, false);
    probeWaits.set(k, []);
    if (!probeAsk) { probeAsk = []; queueMicrotask(() => { host.post({ op: 'keyProbe', keys: probeAsk }); probeAsk = null; }); }
    probeAsk.push(k);
  }
  return keysHeld.get(k);
}
/* keyHeld once the probe has answered (a key just recorded); a host that doesn't answer in PROBE_WAIT ms: free */
const PROBE_WAIT = 500;
const keyHeldSoon = combo => new Promise(res => {
  const held = keyHeld(combo), w = probeWaits.get(hkCanon(combo));
  if (!w) return res(held);
  w.push(res);
  setTimeout(() => res(false), PROBE_WAIT);
});
function gotKeyProbe(m) {
  Object.entries(m.held || {}).forEach(([k, v]) => {
    keysHeld.set(k, !!v);
    (probeWaits.get(k) || []).forEach(res => res(!!v));
    probeWaits.delete(k);
  });
  scRefresh();
}
/* Who else has this key ('' = free): the owner's name, for "<name> uses this"; then Windows, then another program. Two
   rings whose rules' apps are apart share one (rings.js appsApart: the app in front picks) */
function hotkeyUser(combo, self) {
  const c = hkNorm(combo), ring = r => S.settings.rings.includes(r);
  const o = scOwners().find(x => x.ref !== self && scKeys(x.ref).some(k => hkNorm(k) === c) && !(ring(x.ref) && ring(self) && appsApart(x.ref, self)));
  return o ? o.name : winKey(combo) ? 'Windows' : keyHeld(combo) ? 'Another app' : '';
}
/* Who else has a gesture like this one: the same test Rondell runs on a stroke (pure::gesture_match), here the drawing
   against each other drawing (either way round) at the larger of the two margins */
function gestureUser(g, self) {
  if (!g || !g.points || g.points.length < 2) return '';
  const o = scOwners().find(x => { const og = x.ref !== self && scGesture(x.ref); return og && gesturesClash(g, og); });
  return o ? o.name : '';
}

/* A combo as a key chip's words (words: one .kc-t, the names with + between, for a .keychip), as text ("Alt + 0"), and
   as one key cap per key (caps: the welcome's keyboard) */
function keyCaps(it, send) {
  const c = parseCombos(it, send)[0];
  const parts = c ? comboLabelParts(c) : [it];
  const caps = [], words = [];
  parts.forEach((p, k) => { if (k) { caps.push(h('span.plus', '+')); words.push(h('span.plus', '+')); } caps.push(h('kbd', p)); words.push(p); });
  return { caps, words: h('span.kc-t', words), text: parts.join(' + ') };
}

/* A Keys list row's end: its × or the shared switch (lead: its label before it), centred in one column under each other */
const ktEnd = (kid, lead) => h('span.r', lead, h('span.kt-end', kid));
/* items: combo strings ("!0" for hotkeys, "^c" / "{Enter}" for Send). max: no add button once reached;
   check(combo): why it can't be used, or '' (a few words: the recording chip says it). label: the add button's name when its text is short; more: once there are
   items the add button is just a + with this name; extra: a node shown after the items, before that + (the gesture chip);
   confirm(combo): a promise of what to ask
   ({ title, warn }, a dialog with Use anyway and Cancel) before a recorded key is added, or of null.
   rows (a ring's Keys list): a list (.lg.kt) of a row per key, each × in the rows' end column
   (.kt-end), + Key (always its words) on the last row, where it records; rows() gives { head: rows before the keys, tail:
   rows after them, add: nodes after + Key }, read on every paint (el.repaint paints again) */
function keyChips({ items, send, onChange, addLabel, requireMod, labelledby, max = 0, check, confirm, label, more, extra, rows }) {
  items = items.slice();
  const list = h(rows ? 'div.lg.kt' : 'div.keys', { role: 'group', 'aria-labelledby': labelledby });
  const addBtn = h('button.btn.ghost.sm', { type: 'button', onclick: () => startRec() });
  const wrap = h('div', list);

  function chipFor(it, i) {
    const { words, text } = keyCaps(it, send);
    const x = h('button.icon-btn' + (rows ? '.sm' : ''), {
      type: 'button', 'aria-label': `Remove ${text}`,
      onclick: () => { items.splice(i, 1); onChange(items.slice()); render(); addBtn.focus(); },
    }, ico('close', 12));
    if (rows) return h('div.lrow.kt-row', h('span.keychip', { 'data-combo': it, title: text }, words), ktEnd(x));
    return h('span.keychip', { 'data-combo': it }, words, x);
  }
  function render() {
    const bare = !rows && more && items.length;
    setKids(addBtn, ico('plus', 13), bare ? null : addLabel);
    addBtn.className = bare ? 'icon-btn sm' : 'btn ghost sm';   // just a +: an icon button
    const name = bare || (rows && items.length && more) ? more : label;
    if (name) addBtn.setAttribute('aria-label', name); else addBtn.removeAttribute('aria-label');
    const add = max && items.length >= max ? null : addBtn;
    if (rows) { const r = rows(); setKids(list, r.head, items.map(chipFor), r.tail, h('div.lrow.kt-add', add, r.add)); return; }
    // empty: the add button first (+ Key, + Gesture); else the keys, the extra, then the +
    setKids(list, items.length ? [items.map(chipFor), extra, add] : [add, extra]);
  }
  wrap.repaint = render;

  function startRec() {
    recording = true;
    // a Press keys step records Esc like any key, so it has a Cancel button instead
    const cancel = h('button.btn.ghost.sm.rec-cancel', { type: 'button', title: send ? null : 'Cancel (Esc)', onclick: () => { stop(); addBtn.focus(); } }, 'Cancel');
    const live = h('span.keychip.rec', { role: 'status' }, h('span.rec-dot'), h('span.live', 'Press your keys…'), cancel);
    addBtn.replaceWith(live);
    let done = false, lastPtr = '', downAt = 0, catchMods = [];
    const stop = () => {
      recording = false;
      done = true;
      document.removeEventListener('keydown', onKey, true);
      document.removeEventListener('pointerdown', onPtr, true);
      document.removeEventListener('pointerup', onUp, true);
      // a long press's context menu may come just after the finger lifts (Windows shows it on release)
      setTimeout(() => document.removeEventListener('contextmenu', onMenu, true), 600);
      if (keyCatcher === onCatch) { keyCatcher = null; host.post({ op: 'keyCatch', on: false }); }
      live.replaceWith(addBtn);
    };
    // Rondell's key catch swallows the modifiers, so a pointer event doesn't see them: the last ones it reported count too
    const ptrMods = e => [...new Set([...catchMods, ...[e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Win'].filter(Boolean)])];
    // A hotkey may be a pen's button or a mouse's side one (Rondell reports them: onCatch) or a finger held (its long press
    // is a contextmenu); a finger's tap elsewhere ends the recording on its lift, like a click does on its press. A pen
    // press never ends it: the pen is in the hand to press its buttons
    const onPtr = e => {
      lastPtr = e.pointerType; downAt = e.timeStamp;
      // the side button, a pen's or a mouse's, as the page sees it (the mock host, no Rondell to report it)
      if (!send && e.pointerType === 'pen' && (e.button === 2 || e.buttons & 2)) { e.preventDefault(); e.stopPropagation(); got(ptrMods(e), 'PenButton'); return; }
      const side = e.pointerType === 'mouse' && { 3: 'XButton1', 4: 'XButton2' }[e.button];
      if (!send && side) {
        e.preventDefault(); e.stopPropagation();
        document.addEventListener('pointerup', u => u.preventDefault(), { capture: true, once: true });   // the browser goes back on its release
        got(ptrMods(e), side);
        return;
      }
      if (!send && (e.pointerType === 'touch' || e.pointerType === 'pen')) return;
      if (!live.contains(e.target)) { stop(); }
    };
    const onUp = e => {
      if (send || e.pointerType !== 'touch' || lastPtr !== 'touch') return;
      if (cancel.contains(e.target)) { lastPtr = ''; return; }   // a slow tap on Cancel is no hold
      if (e.timeStamp - downAt >= 500) got(ptrMods(e), 'TouchHold');
      else if (!live.contains(e.target)) stop();
      lastPtr = '';
    };
    const onMenu = e => {
      if (lastPtr === 'mouse' && done) return;   // a right-click that ended the recording opens its menu as before
      e.preventDefault(); e.stopPropagation();
      if (done || send || cancel.contains(e.target)) return;
      // a pen's menu is the tip held, not a button (Rondell reports those): nothing
      if (lastPtr === 'touch') { lastPtr = ''; got(ptrMods(e), 'TouchHold'); }
    };
    const held = mods => { $('.live', live).textContent = mods.length ? mods.join(' + ') + ' + …' : 'Press your keys…'; };
    const onKey = e => {
      e.preventDefault(); e.stopPropagation();
      const mods = [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Win'].filter(Boolean);
      if (['Control', 'Alt', 'Shift', 'Meta'].includes(e.key)) { held(mods); return; }
      if (e.key === 'Escape' && !send && !mods.length) { stop(); addBtn.focus(); return; }
      got(mods, codeToKey(e.code));
    };
    // A hotkey's keys come from Rondell while it records (op keyCatch: its own hook, so Windows doesn't act on a combo of
    // its own, Win + V, before the page sees it): the held modifiers, a key with them, a key it can't use, or the end
    // (Settings lost the focus, a minute without keys). The page's own keydowns still count (the mock host, no catcher).
    // A pen or side button (pen) carries no modifiers: the ones last reported are held with it.
    const onCatch = m => {
      if (m.end) { stop(); return; }
      if (m.pen) { got([...catchMods], m.pen); return; }
      catchMods = m.mods || [];
      if (m.bad) got(m.mods || [], '');
      else if (m.key) got(m.mods || [], m.key);
      else if (m.mods) held(m.mods);
    };
    // why a key isn't taken: the chip's own words (its live region, so it is heard), until the next key or the end; a mark
    // after it would never be read, as the recorder has every key, Tab too
    const say = t => { $('.live', live).textContent = t; };
    const got = (mods, key) => {
      if (!key) { say("Can't use that key"); return; }
      // Shift alone still types (Shift + A is "A")
      if (requireMod && !mods.some(x => x !== 'Shift') && !NON_TYPING.test(key) && !PTR_KEY.test(key)) { say('Add Ctrl, Alt or Win'); return; }
      const combo = buildCombo(mods, key, send);
      const why = check ? check(combo) : '';
      if (why) { say(why); return; }
      stop();
      // a key it has already: nothing to paint (stop put + Key back), so the marks the caller put among the chips stay
      const take = () => { if (items.includes(combo)) return; items.push(combo); onChange(items.slice()); render(); };
      const focusAfter = () => (max && items.length >= max ? list.querySelector('.keychip .icon-btn') || addBtn : addBtn).focus();
      if (!confirm || items.includes(combo)) { take(); focusAfter(); return; }
      addBtn.focus();   // the dialog's opener: Cancel returns here
      confirm(combo).then(ask => {
        if (!ask) { take(); focusAfter(); return; }
        let used = false;
        confirmDialog({ ...ask, at: addBtn, okLabel: 'Use anyway', onOk: () => { used = true; take(); }, onClose: () => { if (used) focusAfter(); } });
      });
    };
    document.addEventListener('keydown', onKey, true);
    document.addEventListener('pointerdown', onPtr, true);
    document.addEventListener('pointerup', onUp, true);
    document.addEventListener('contextmenu', onMenu, true);
    if (!send) { keyCatcher = onCatch; host.post({ op: 'keyCatch', on: true }); }
  }
  render();
  return wrap;
}
/* The recorder Rondell's key catch reports to (op keyCatch), while one records a hotkey */
let keyCatcher = null;
function gotKeyCatch(m) {
  if (keyCatcher && !('started' in m)) keyCatcher(m);
}
