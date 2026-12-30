/* The welcome window (docs/settings-window.md → Welcome). Rondell's first start opens Settings
   small at :welcome (core: pure::welcome_opens); System → Welcome opens it again in the window as it is. A step a screen:
   the question on the left, on the right a faked desktop that shows what the choice unlocks. Each step can be skipped;
   Finish, × (and Alt+F4) save onboarded: true. Try it, the first, uses the real stock rings (Rondell's copies of them): the
   ring, the selection's copy and paste, the prompt bar are real; Rondell mimics every side effect (AI answers with `canned`)
   and says which ring opened (practiceRing), so the page only ticks its beats.
   It never shows a built-in model: they power Rondell's own features. The one file search needs downloads by itself
   once it's on (core: builtin::fetch_missing); its step says how much. */
'use strict';
const WELCOME_FOCUS = ':welcome';
const WL_STEPS = ['try', 'hotkey', 'files', 'langs', 'startup', 'key'];
const WL = { on: false };
/* The practice text, in English whatever Your languages are (it must read the same as the engine's test): with stray spaces and a line break, then as
   the stock Clean up pastes it */
const WL_PRACTICE = ['The   meeting  is at\nten    tomorrow.', 'The meeting is at ten tomorrow.'];
/* What Rondell's mimicked AI steps answer in the practice, by pill id ('*': any other); Spelling's, Improve's and Reply's
   are pasted */
const wlCanned = () => {
  const said = 'A practice answer: no AI was asked.';
  return { sel_spelling: WL_PRACTICE[1], sel_improve: 'We’re meeting tomorrow at ten.', sel_translate: 'La reunión es mañana a las diez.',
    sel_reply: 'Sounds good, see you there!', sel_ask: said, empty_ask: said, '*': said };
};
/* The practice's beats, one line each (hot: the hotkey, as key chips or as text for the row's label) */
const WL_BEATS = [
  ['cursor-pointer', hot => ['Select the text, hold ', hot, ', pick Clean up']],
  ['circle', hot => ['Tap ', hot, ' with nothing selected']],
  ['refresh-circle', () => ['Draw a circle clockwise with the mouse']]];
const WL_PAUSE = 900;   // a done beat's check shows this long before the next beat starts by itself

function openWelcome() {
  if (!S.ready) return;
  closePopup(false);
  while (modals.length) modals[modals.length - 1].close();
  endWelcome();   // opened again over Try it: its practice ends first
  const fs = S.settings.files;
  Object.assign(WL, { on: true, step: 0, steps: WL_STEPS, first: !S.settings.onboarded, prov: 'anthropic', key: '',
    beat: 0, done: WL_BEATS.map(() => false),
    files: fs.on && fs.roots.length ? 'choose' : fs.on || !S.settings.onboarded ? 'recommended' : 'off' });
  host.post({ op: 'welcome', on: true });   // no ring or pill runs while it's open (Try it's practice presses do)
  if (WL.el) WL.el.remove();
  WL.el = h('section.wl', { role: 'dialog', 'aria-label': 'Welcome to Rondell', tabindex: '-1' });
  els.app.classList.add('welcome');
  els.app.append(WL.el);
  wlStep(0);
}

/* Finish, the last step's Skip, × and Alt+F4. close: the window goes too (it opened for this, or Alt+F4); else Settings
   shows the page it was on. ring: once it's gone, the user's own ring opens at the mouse */
function welcomeDone(close = WL.first, ring = false) {
  if (!WL.on) return;
  S.settings.onboarded = true;
  touch();
  endWelcome();
  if (close) keepPlaces();
  if (!close || !closeSettings(ring)) { host.post({ op: 'welcomeEnded' }); renderPage(); }   // (a window opened small for it grows to Settings' size, also when it couldn't save)
}
function endWelcome() {
  if (!WL.on) return;
  if (WL.steps[WL.step] === 'try') host.post({ op: 'practice', on: false });
  host.post({ op: 'welcome', on: false });
  clearTimeout(WL.timer);
  WL.on = false;
  WL.key = '';   // (a key typed and not kept goes; a kept one is in keyPending until the host encrypts it)
  els.app.classList.remove('welcome');
  if (WL.el) { WL.el.remove(); WL.el = null; }
}

/* Continue keeps the step's choice (a key, file search), Skip leaves it; either goes on (the last one walked is done). What
   saves as it changes (languages, the hotkey, Start with Windows: on when a fresh install shows it) stays either way. The practice's Skip goes beat by beat */
function wlNext(keep) {
  const step = WL.steps[WL.step];
  if (step === 'try' && WL.beat < WL_BEATS.length - 1) { wlBeat(WL.beat + 1); return; }
  if (keep) wlKeep(step);
  if (WL.step === WL.steps.length - 1) welcomeDone(WL.first, WL.first); else wlStep(WL.step + 1);
}
function wlKeep(step) {
  const s = S.settings;
  if (step === 'key' && WL.key.trim()) {
    const p = s.providers[WL.prov];
    p.keySource = 'paste';
    S.keyPending[WL.prov] = WL.key.trim();
    WL.key = '';
    switchPresets(s, WL.prov);
    touch();
  }
  // Choose folders with none picked (the picker cancelled) changes nothing: no folder means the whole home folder
  if (step === 'files' && !(WL.files === 'choose' && !s.files.roots.length)) {
    s.files.on = WL.files !== 'off';
    if (WL.files === 'recommended') s.files.roots = [];
    touch(); flushSave(); filesRefresh();
  }
}
const WL_TITLES = { key: 'Add AI', files: 'Search your files', langs: 'Your languages',
  hotkey: 'Hold to open the ring', startup: 'Start with Windows', try: 'Try it' };
function wlStep(i) {
  const was = WL.step;
  WL.step = i;
  const step = WL.steps[i];
  if (step === 'startup' && WL.first && !WL.startupSet) { WL.startupSet = true; S.settings.startup = true; touch(); }
  const lock = $('#titlebar .lockup');
  const left = h('div.wl-left',
    h('div.wl-top', lock ? lock.cloneNode(true) : null, h('span.wl-count', `${i + 1} of ${WL.steps.length}`)),
    h('h2.wl-title#wlTitle', WL_TITLES[step]),
    h('div.wl-body'), step === 'try' ? null : h('p.wl-note', 'Anything you choose here can be changed in Settings.'),
    h('div.wl-foot'));
  // (Try it's desk holds the practice text the user edits, so it stays readable)
  WL.canvas = h('div.canvas.desk.wl-canvas', step === 'try' ? {} : { 'aria-hidden': 'true' });
  if (S.noBlur || S.look) ringGlass(WL.canvas);   // its glass is stock Acrylic's, but Flat (the theme's values) where Windows can't blur, and RustyFiles' look's
  setKids(WL.el, h('div.wl-step', left, WL.canvas),
    h('button.icon-btn.fill.wl-close', { type: 'button', 'aria-label': 'Close', title: 'Close', onclick: () => welcomeDone() }, ico('close', 13)));
  WL.el.setAttribute('aria-labelledby', 'wlTitle');
  if (step === 'try') wlBeat(0);
  else {
    if (WL.steps[was] === 'try') host.post({ op: 'practice', on: false });
    paintWelcome();
  }
  if (i !== was) anim($('.wl-step', WL.el), [{ opacity: 0, transform: `translateX(${i > was ? 24 : -24}px)` }, { opacity: 1, transform: 'none' }], { duration: 430, easing: easing('--spring-flat') });
  // the step's start (Tab goes to its first control; no ring drawn on a row); Try it's starts in its selected text
  if (step !== 'try') WL.el.focus({ preventScroll: true });
}
/* A practice beat (WL_BEATS.length: all done). The practice is turned on again for each: the ring or bar the last one left
   open closes. Focus stays where the user is (their practice text), but for Continue */
function wlBeat(n) {
  clearTimeout(WL.timer);
  WL.beat = n;
  host.post({ op: 'practice', on: true, canned: wlCanned() });
  const t = $('.wl-try', WL.canvas), sel = getSelection();
  // the beats after the first want nothing selected (a skipped first beat leaves the text selected; a caret put in it
  // would take the focus from Skip)
  if (n && t && !sel.isCollapsed && t.contains(sel.anchorNode)) { if (document.activeElement === t) sel.collapseToEnd(); else sel.removeAllRanges(); }
  paintWelcome();
  $('.wl-beats .sel', WL.el)?.scrollIntoView({ block: 'nearest' });   // (a short window's list scrolls)
  if (!n) wlSelectTry();
  if (n === WL_BEATS.length) $('.wl-foot .btn.primary', WL.el).focus({ preventScroll: true });
  else say(wlLine(n));   // (the focus doesn't move to it)
}
/* Beat i done: its check, then the next beat a moment later by itself (twice that where the check is for a ring that
   opened: it's seen before it goes) */
function wlBeatDone(i) {
  WL.done[i] = true;
  paintWelcome();
  say('Done');
  WL.timer = setTimeout(() => { if (wlAt(i)) wlBeat(i + 1); }, i ? 2 * WL_PAUSE : WL_PAUSE);
}
/* A beat's line in words, the hotkey too */
const wlLine = i => { const hot = S.settings.hotkeys[0]; return WL_BEATS[i][1](hot ? keyCaps(hot).text : 'the hotkey').join(''); };
const wlAt = i => WL.on && WL.steps[WL.step] === 'try' && WL.beat === i;
const wlNow = i => wlAt(i) && !WL.done[i];

/* The step's controls, its foot and its preview (a choice repaints them; the language list, the hotkey and the key keep
   theirs) */
function paintWelcome() {
  const step = WL.steps[WL.step], body = $('.wl-body', WL.el), foot = $('.wl-foot', WL.el);
  if (!body) return;
  if (body.dataset.step !== step || !['langs', 'hotkey', 'key'].includes(step)) {
    body.dataset.step = step;
    setKids(body, WL_BODY[step]());
  }
  // Try it: only Skip while beats are left (each starts by itself once the last is done), then only Continue
  const tr = step === 'try', left = tr && WL.beat < WL_BEATS.length;
  if (foot.dataset.left !== String(left)) {   // (kept as it is otherwise: a focused button stays focused)
    foot.dataset.left = left;
    setKids(foot, tr && !left ? null : h('button.btn.ghost', { type: 'button', onclick: () => wlNext(false) }, 'Skip'),
      left ? null : h('button.btn.primary.big', { type: 'button', onclick: () => wlNext(true) }, WL.step === WL.steps.length - 1 ? 'Finish' : 'Continue'));
  }
  refocus('button.lrow.sel', body);   // a repainted pick list keeps the keyboard on its picked row
  paintWlPreview();
}
/* A list of rows to pick one from (radio rows, the picked one .sel; its Tab stop the picked row, else the first that
   can be picked). onPick(value, click): click is false for the arrows */
function wlPick(label, value, options, onPick) {
  const g = h('div.lg', { role: 'radiogroup', 'aria-label': label });
  const live = options.filter(o => !o.disabled), stop = live.find(o => o.value === value) || live[0];
  const rows = options.map(o => h('button.lrow' + (o.value === value ? '.sel' : ''), { type: 'button', role: 'radio', 'aria-checked': String(o.value === value),
    tabindex: o === stop ? '0' : '-1', disabled: o.disabled || null, onclick: () => onPick(o.value, true) },
  h('span.ico-c', libIcon(o.icon, 16)), h('span.nm', o.label), o.meta ? h('span.r', o.meta) : null));
  g.addEventListener('keydown', e => {
    const d = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[e.key];
    if (!d) return;
    e.preventDefault();
    const at = live.findIndex(o => o.value === value);
    const n = live[(at + d + live.length) % live.length];
    if (n) { onPick(n.value, false); refocus('.lrow.sel', $('.wl-body', WL.el)); }
  });
  append(g, rows);
  return g;
}
const wlRow = (icon, label, id, ctl) => h('div.lrow', h('span.ico-c', libIcon(icon, 16)), h('span.nm', { id }, label), ctl ? h('span.r', ctl) : null);
const wlSet = (k, v) => { WL[k] = v; paintWelcome(); };
const wlCaps = () => (S.settings.hotkeys[0] && keyCaps(S.settings.hotkeys[0]).caps) || [];

const WL_BODY = {
  // A key for the premade AI actions: the provider's equivalent models (switchPresets); none keeps them as they are
  key() {
    const saved = () => { const p = S.settings.providers[WL.prov]; return p && p.keySource === 'paste' && p.key ? 'Key saved' : 'Paste your key'; };
    const key = h('input.input', { id: 'wlKey', type: 'password', autocomplete: 'off', spellcheck: 'false', value: WL.key,
      placeholder: saved(), oninput: e => { WL.key = e.target.value; paintWlPreview(); } });
    const dd = dropdown({ labelledby: 'wlProv', value: WL.prov, onChange: v => { WL.prov = v; key.placeholder = saved(); paintWlPreview(); },
      items: () => Object.keys(PRESET_MODELS).map(k => ({ value: k, label: PROVIDERS[k].name, icon: () => logo(PROVIDERS[k].logo, 16) })) });
    return [h('div.lg', wlRow('cloud', 'Provider', 'wlProv', dd), h('div.lrow', h('span.ico-c', libIcon('key', 16)), h('label.nm', { for: 'wlKey' }, 'Key'), h('span.r', key))),
      h('p.wl-note', 'You can add more providers later in Settings.')];
  },
  files() {
    const fs = S.settings.files;
    const pick = wlPick('File search', WL.files, [
      { value: 'recommended', icon: 'home', label: 'Recommended', meta: 'Home folder' },
      { value: 'choose', icon: 'folder', label: 'Choose folders' },
      { value: 'off', icon: 'xmark', label: 'Not now' }], (v, click) => { wlSet('files', v); if (click && v === 'choose' && !fs.roots.length) host.post({ op: 'filesFolder' }); });
    const roots = WL.files === 'choose' ? [h('div.lg', fs.roots.map((r, i) => h('div.lrow', { title: r }, h('span.ico-c', libIcon('folder', 16)), h('span.nm.cut', r),
      h('span.r', h('button.icon-btn.sm', { type: 'button', 'aria-label': `Remove ${r}`, onclick: () => { fs.roots.splice(i, 1); touch(); paintWelcome(); } }, ico('close', 12)))))),
    h('button.btn.ghost.sm', { type: 'button', onclick: () => host.post({ op: 'filesFolder' }) }, ico('plus', 13), 'Add folder…')] : [];
    // What Continue starts to download (builtin::fetch_missing), to the nearest 100 MB; no line once it's all here
    const fm = S.files && S.files.model, mb = fm && !fm.off && WL.files !== 'off' ? Math.round(fm.bytes / 1e8) * 100 : 0;
    return [pick, ...roots, mb ? h('p.wl-note', `Downloads about ${mb} MB in the background.`) : null];
  },
  langs: () => h('div.lg.wl-langs', langsList(() => paintWlPreview())),
  hotkey() {
    const sc = shortcutControl(S.settings, { split: true, labelledby: 'wlHot', onChange: () => { touch(); paintWlPreview(); } });
    return h('div.lg', h('div.lrow', h('span.ico-c', libIcon('key-command', 16)), h('span.nm#wlHot', 'Hotkey'), h('span.r', sc.keys)));
  },
  startup() {
    const sw = toggle({ checked: S.settings.startup, labelledby: 'wlStart', help: 'Starts Rondell when you sign in to Windows.',
      onChange: v => { S.settings.startup = v; touch(); paintWlPreview(); } });
    return h('div.lg', wlRow('system-shut', 'Start with Windows', 'wlStart', sw));
  },
  // The beats as a list, each its one line (done ones checked, the one now picked)
  try() {
    return h('div.lg.wl-beats', { role: 'list' }, WL_BEATS.map(([icon, line], i) => h('div.lrow' + (i === WL.beat ? '.sel' : '') + (WL.done[i] ? '.done' : ''),
      { role: 'listitem', 'aria-current': i === WL.beat ? 'step' : null, 'aria-label': WL.done[i] ? `${wlLine(i)}, done` : null },
      h('span.ico-c', libIcon(WL.done[i] ? 'check-circle' : icon, 16)), h('span.nm', line(S.settings.hotkeys[0] ? wlCaps() : 'the hotkey')))));
  },
};
/* The preview: what the step's choice unlocks, on a faked desktop (the find bar, a mail being written with
   the ring over it, the tray, the practice) */
function paintWlPreview() {
  const c = WL.canvas;
  if (!c) return;
  const step = WL.steps[WL.step], text = textRing();
  const bar = (q, rows, none) => h('div.gl.wl-bar', h('div.wl-q', ico('search', 16), h('span', q)),
    rows.length ? rows.map(([n, where, dir], i) => h('div.wl-row' + (i ? '' : '.hot'), libIcon(dir ? 'folder' : 'page', 16), h('span.nm', n), h('span.r', where)))
      : h('div.wl-none', none));
  const sel = () => h('mark', WL_PRACTICE[1]);
  if (step === 'try') { wlTryDesk(c); return; }
  let kids;
  if (step === 'key') {
    const ai = aiRing(text);
    kids = [wlMail(sel()), wlRing(ai ? ringOrder(ai) : [], { prov: WL.key.trim() ? WL.prov : '' })];
  } else if (step === 'files') {
    kids = [bar('budget', WL.files === 'off' ? [] : [['Budget 2027.xlsx', 'Documents'], ['Отчёт о бюджете.pdf', 'Downloads'], ['予算メモ.docx', 'Desktop'], ['Budget', 'Documents', true]], 'File search is off')];
  } else if (step === 'langs') {
    kids = [bar('report', [['Отчёт за квартал.docx', 'Documents'], ['Quarterly report.pdf', 'Downloads'], ['Reports 2026.xlsx', 'Documents']], '')];
  } else if (step === 'hotkey') {
    // the ring as icons only (a ring's iconsOnly look): the keys open it wherever you are
    kids = [wlMail(sel()), h('div.wl-keys', wlCaps()), wlRing(text ? ringOrder(text) : [], { only: true, at: 'down' })];
  } else {
    // the lockup's ring, unturned and at the tray's 20 px (in the lockup it is the "o", smaller)
    const ring = $('#titlebar .lockup svg')?.cloneNode(true);
    if (ring) { ring.setAttribute('width', '20'); ring.setAttribute('height', '20'); }
    kids = [h('div.wl-task', S.settings.startup ? h('span.wl-tip', 'Rondell') : null,
      h('span.wl-tray' + (S.settings.startup ? '.on' : '.off'), ring || null), h('span', '12:04'))];
  }
  setKids(c, kids);
}
/* Try it's desk: the mail whose body is the practice text, an editable built once per Try it (Rondell's real paste changes
   it; a rebuild would lose that). Rondell's real ring shows on screen */
function wlTryDesk(c) {
  if ($('.wl-mail', c)) return;
  const t = h('div.wl-try', { contenteditable: 'plaintext-only', role: 'textbox', 'aria-label': 'Practice text', spellcheck: 'false', oninput: e => {
    if (!wlNow(0)) return;
    clearTimeout(WL.timer);
    // exactly as Clean up leaves it: the text differs only in its spaces (a paste may bring a non-breaking one)
    if (t.textContent.replace(/\u00a0/g, ' ').trim() === WL_PRACTICE[1]) wlBeatDone(0);
    // another pill's result, or nothing left: Clean up can't make the expected text of it, so a moment later the practice
    // text is back, selected
    else if (e.inputType === 'insertFromPaste' || !t.textContent.trim()) WL.timer = setTimeout(() => { if (wlNow(0)) { t.textContent = WL_PRACTICE[0]; wlSelectTry(); } }, WL_PAUSE);
  } }, WL_PRACTICE[0]);
  c.append(wlMail(t, '.big'));
}
/* A mail being written (a generic mail window: no app's look): To, Subject, then the body holding the selection */
function wlMail(body, cls = '') {
  return h('div.wl-mail' + cls, h('div.wl-mail-bar', h('i'), h('i'), h('i')),
    h('div.wl-mail-f', h('span', 'To'), 'sam@example.com'), h('div.wl-mail-f', h('span', 'Subject'), 'Tomorrow'),
    h('div.wl-mail-b', body));
}
/* The preview's own icon for each premade action (the real ring shows their model's logo; the welcome window tells them
   apart), by id; the other AI actions and the user's own are drawn as the ring draws them */
const WL_ICONS = { sel_spelling: 'text-box', sel_improve: 'magic-wand' };
const wlUses = (p, ids) => (p.steps || []).some(s => s.type === 'ai' && ids.includes(s.model));
/* A ring of pills as the ring draws them (pillFace: icon and label, or the icon alone in a circle), round the cursor:
   prov: a key typed for it, so the pills on the stock presets show what they'd become (switchPresets: its colour and
   logo); hot: which pill is lit (else the first on the fast preset); only: icons only; at: lower */
function wlRing(list, { prov, hot, only, at } = {}) {
  const pills = list.slice(0, 8), L = ringLook(), d = only ? iconD(L) : 0;
  const pos = ringLayout(pills.map(() => (only ? d : L.w)), L);
  const lit = hot != null ? hot : pills.findIndex(p => wlUses(p, ['fast']));
  const to = prov && PRESET_MODELS[prov] ? prov : '', fam = to && (PROV_FAMILY[to] || 'none');
  const host = h('div.wl-ring' + (at ? '.' + at : ''));
  pills.forEach((p, i) => {
    const moved = to && wlUses(p, ['fast', 'strong']);
    const color = moved ? (S.settings.pillColors || {})[fam] || PILL_FAMILIES[fam].color : pillColor(p);
    const w = only ? d : L.w, ht = only ? d : L.h;
    const own = WL_ICONS[p.id], text = only ? null : h('span.rl', p.label);
    const face = own ? [libIcon(own, only ? onlyIconPx() : 16), text] : moved && (p.icon || 'auto') === 'auto' ? [logo(PROVIDERS[to].logo, only ? onlyIconPx() : 16), text] : pillFace(p, only);
    host.append(h('span.rpill' + (only ? '.only' : '') + (i === lit ? '.hot' : ''), { style: `left:${pos[i].x - w / 2}px;top:${pos[i].y - ht / 2}px;width:${w}px;height:${ht}px;${colorVars(color)}` }, face));
  });
  host.append(h('span.wl-cur', ico('cursor', 18)));
  return host;
}
const textRing = () => { const r = S.settings.rules.find(x => x.when === 'text'); return r ? ringById(r.ring) : null; };
/* The ring whose pills a key changes: the text ring, or when none of its own do, the first ring its pills open that has some */
const aiRing = text => {
  const has = r => r && r.pills.some(p => wlUses(p, ['fast', 'strong']));
  if (!text || has(text)) return text;
  return text.pills.flatMap(p => (p.steps || []).filter(s => s.type === 'ring').map(s => ringById(s.ring))).find(has) || text;
};
/* The first beat's start: the practice text focused and selected, so Rondell's copy reads it and its paste lands in it */
function wlSelectTry() {
  const t = $('.wl-try', WL.canvas);
  if (!t) return;
  t.focus({ preventScroll: true });
  const r = document.createRange();
  r.selectNodeContents(t);
  const sel = getSelection();
  sel.removeAllRanges();
  sel.addRange(r);
}
/* Rondell, in the practice: a ring opened, by a hold or a tap (either will do for the tap's beat) or by the mouse gesture;
   each counts only for its own beat */
function onPracticeRing(m) {
  if (wlNow(1) && m.ring === 'nothing' && !m.gesture) wlBeatDone(1);
  else if (wlNow(2) && m.gesture) wlBeatDone(2);
}
// (a pill ran, a ring's tap pill, a sub ring's way: Rondell says these too, and no beat waits on them)
function onPracticed() {}
function onPracticeTap() {}
function onPracticeNav() {}
