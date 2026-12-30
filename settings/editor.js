/* Settings page (its scripts share one scope: see base.js): the pill editor, Try it, the icon picker, removing and duplicating pills, Undo. */
'use strict';

/* ---------- The pill editor fills the Rings page: the pill's flow on a dotted canvas, its
   first card the pill itself, the steps top to bottom with a + above each and a branching step's lanes side by side; the picked
   card's fields on the right (the inspector) with its last run; Back top left; Run on a card runs the pill up to it.
   Back and Escape return to the ring with its right pane ---------- */
let previewPaint = null, pillColorPaint = null;
function openPill(id, select) {
  const rg = ringOfPill(id);
  if (!rg) return;
  // From another page: Rings first (with no pill open), then the pill; nothing changes before what it holds is asked about
  if (S.page !== 'rings') { askLeave('ring', () => { S.ringId = rg.id; showPage('rings'); openPill(id, select); }); return; }
  S.ringId = rg.id; S.pillId = id; S.addSlot = null; S.shelf = false; S.replaceId = ''; S.addTap = false;
  closePopup(false);
  editorHooks = {};
  renderPage();
  focusName(60, select);
}
/* The opened pill's name gets focus once the repaint settles, unless focus went somewhere meanwhile (a click, a test) */
const focusName = (ms, select) => setTimeout(() => { refocus('#pillName'); const n = $('#pillName'); if (select && n && document.activeElement === n) n.select(); }, ms);
/* The editor lets go of the page: the ring and its pane are painted again by the caller */
function leaveEditor() {
  S.pillId = '';
  closePopup(false);
  editorHooks = {};
  previewPaint = pillColorPaint = tryPaint = null;
}
/* Back (the button, Escape): the ring again, with the pane's tab you were on, focus on the pill */
function closePill() {
  const id = S.pillId;
  if (!id) return;
  leaveEditor();
  renderPage();
  refocus(`.rpill[data-id="${CSS.escape(id)}"]`);
}
/* A ring pill and its editor's own card are one thing: the clicked pill morphs into the card (a view transition on
   --spring-flat), and Back sends the card home to its spot. The rest of the page fades across. Only between the ring on
   screen and the editor; a deep link, the nav or a tap-only pill just fades in. */
function morph(fromSel, toSel, change) {
  const from = $(fromSel);
  if (!from || still() || calm() || !document.startViewTransition) { change(); return; }
  from.style.viewTransitionName = 'pill-hero';
  els.view.style.viewTransitionName = 'pill-page';
  const vt = document.startViewTransition(() => {
    change();
    const page = $('#view > .page'), to = $(toSel);
    if (page) page.classList.remove('fade-in');   // the page fades across already
    if (to) to.style.viewTransitionName = 'pill-hero';
  });
  vt.finished.finally(() => { els.view.style.viewTransitionName = ''; const to = $(toSel); if (to) to.style.viewTransitionName = ''; });
}
// a folder pill goes to its ring (Edit in its right-click menu opens the pill)
const openPillFromRing = id => {
  const sub = folderTarget(pillById(id));
  if (sub) openRing(sub.id);
  else morph(`.ring-stage .rpill[data-id="${CSS.escape(id)}"]`, '.ed-pill', () => openPill(id));
};
const closePillToRing = () => (S.page === 'shortcuts' ? closeLibPill() : askLeave('pill', () => { const id = S.pillId; morph('.ed-pill', `.ring-stage .rpill[data-id="${CSS.escape(id)}"]`, closePill); }));
/* A library pill's editor on Shortcuts (the page and the nav stay; Back is the list again). fresh: a new pill (Add a pill's
   Basic or ready-made), out of the file till it's saved: left as it was made it goes without asking (askLeave), Don't
   save or Discard take it out, Save keeps it, with a key or not; it opens on its first step (at: what gets focus, Build
   with agent's the builder's bar) */
function openLibPill(p, fresh, at = '#edInsp .step-body :is(input, [contenteditable="true"], button)') {
  closePopup(false);
  editorHooks = {};
  S.pillId = p.id;
  if (fresh) {
    syncPlaces();   // (its place first: what the file has is no such pill)
    S.settings.library.pills.push(p);
    const pl = libPlace();
    pl.entry = UNDO.snap = undoState();
    pl.fresh = true;
    scListed.push(p.id);
    S.deepOpen = true;
  }
  renderPage();
  if (fresh) setTimeout(() => refocus(at), 60);
  else focusName(60);
}
// the list again, focus on the pill's row (else Add a pill: a new pill not kept)
const closeLibPill = () => askLeave('ring', () => {
  const id = S.pillId;
  leaveEditor();
  renderPage();
  // (after the Save changes modal has closed: the page is inert under it)
  queueMicrotask(() => { refocus(`.sc-row[data-ref="${CSS.escape(id)}"] .sc-name`); refocus('.sc-card:last-child > .sc-add'); });
});
// Delete pill in a library pill's editor: out of the library (its toast's Undo brings it back), the list again, no question;
// a new one never saved goes as Don't save takes it, with no toast
function deleteLibPill(p) {
  const lp = libPlace();
  if (lp && lp.fresh) dropPlaces(0);
  else libraryRemove({ item: p, title: pillName(p) });
  leaveEditor();
  renderPage();
  refocus('.sc-card:last-child > .sc-add');
}
// kept for older callers (deep links): opening a pill is the editor now
const openEdit = id => openPill(id);
function changed() {
  const p = S.pillId && pillById(S.pillId);
  if (p) { giveIds(p.steps); syncInput(p); }   // a new or copied step has its id at once (a reference to it needs one)
  touch(); refreshPills(); if (pillColorPaint) pillColorPaint();
  if (editorHooks.bar) editorHooks.bar();
  if (editorHooks.stale) editorHooks.stale();
}
/* The bar opens when a step asks for what you type: {prompt} anywhere in a step, an Ask AI in the chat panel with no Prompt of its
   own (Rondell asks it what you type), or Find on screen. No switch to keep in step with the steps. */
const usesPrompt = p => flatSteps(p.steps || []).some(stepAsks);
/* This step itself (not its lanes) asks for what you type */
function stepAsks(st) {
  // (lanes are steps of their own; an If's conds are this step's)
  const has = v => (typeof v === 'string' ? v.includes('{prompt}') : Array.isArray(v) ? v.some(x => x && typeof x === 'object' && !Array.isArray(x) && has(x)) : v && typeof v === 'object' ? Object.values(v).some(has) : false);
  return Object.entries(st).some(([k, v]) => !LANES.some(([, key]) => key === k) && has(v)) || (isPanelAi(st) && !String(st.message || '').trim())
    || (st.type === 'files' && !String(st.query || '').trim()) || st.type === 'find' || (st.type === 'ask' && askChoices(st).some(o => o.includes('{prompt}')))
    // (an empty Find looks for what you type, as Find on screen did; Looks at may be several texts)
    || (isDecide(st) && (st.questions.some(q => qTexts(q).some(has) || (q.kind === 'find' && !String(q.text || '').trim())) || (Array.isArray(st.input) && st.input.some(has))));
}
function syncInput(p) { p.input = usesPrompt(p) ? 'prompt' : 'none'; }
/* A pill whose icon is known not to be picked by hand (iconSet false: a premade, or one this picked for; none and Auto: never
   picked) wears the icon its name names (nameIcon); a name that names none gives back the icon it had before its first such
   pick (nameIconWas, by pill), so a name typed past a brand leaves no stray icon. An older pill's own icon (iconSet missing)
   and an uploaded one are never replaced. True when the icon changed */
const nameIconWas = new Map();
function followName(p) {
  if (!(p.iconSet === false || (p.iconSet == null && p.icon === 'auto')) || String(p.icon).startsWith('file:')) return false;
  const v = nameIcon(p.label);
  if (v && !nameIconWas.has(p.id)) nameIconWas.set(p.id, p.icon);
  const want = v || (nameIconWas.has(p.id) ? nameIconWas.get(p.id) : p.icon);
  if (want === p.icon) return false;
  p.icon = want;
  p.iconSet = false;   // (not a hand pick: it follows the name on)
  if (!iconName(p)) delete p.iconOnly;
  return true;
}


// Show it when: what it tests (SHOW_BY its tests); '' = always shown
const SHOW_IF = [['', 'Always'], ['selection', 'Selected text'], ['clipboard', 'Clipboard'], ['title', 'Window title'], ['panel', 'Chat panel'], ['app', 'App in front'], ['site', 'Site'], ['time', 'Day and time']];

const MORE_OPEN = new Set();   // the step types whose More options are open
/* rg null: a library pill (box: the Shortcuts page's), run only by its key, which copies the selection (hook.rs): no ring,
   dial, Show it when or Where; the builder works on it in the library (builder.js AGENT_LIB) */
function renderEditor(rg, p, box = ringsHost) {
  const lib = !rg, kind = lib ? 'selection' : ringKind(rg);
  REF_PILL = p;
  askMakesNew();   // (a preset can come by a key or an import too)
  /* The picked card, by its path in the pill's steps (null: the pill's own card, where a pill opens), so it outlives
     Undo and a repaint. A deep link's open=1 picks the first step. */
  if (!S.sel || S.sel.pill !== p.id) S.sel = { pill: p.id, path: S.deepOpen && p.steps.length ? [0] : null };
  S.deepOpen = false;
  let sel = S.sel.path ? stepAt(p, S.sel.path) : null;
  if (!sel) S.sel.path = null;
  box.className = 'rb editing';
  pillHost = h('div.pill-panel.editor' + (lib ? '.lib' : ''), { role: 'region', 'aria-label': `Pill: ${pillName(p)}` });
  setKids(box, pillHost);

  /* Top row: Back to the ring (Shortcuts), then the pill's name as the title */
  const backTo = lib ? 'Shortcuts' : rg.name || 'the ring';
  const back = h('button.icon-btn.fill.ed-back', { type: 'button', 'aria-label': `Back to ${backTo}`, title: `Back to ${backTo}`, onclick: closePillToRing },
    ico('back', 16));
  const crumbName = h('h2.ed-name', pillName(p));
  // another pill: its last run is gone; a run still going keeps the Run buttons off (one at a time) and its reply is dropped
  if (TRY.pill !== p.id) { TRY.pill = p.id; TRY.res = null; }
  const top = h('div.ed-top.page-top.drag-zone', back, crumbName);
  /* The pill's own pane ends in what can be done with the pill: Duplicate, Copy as text, in or out of the ring, Delete */
  const ringAct = h('button.btn.ghost.sm', { type: 'button', onclick: () => {
    if (p.slot) { undoBreak(); p.slot = ''; touch(); refreshPills(); } else movePillTo(rg, p.id, Infinity);
  } });
  const paintActs = () => {
    if (lib) return;
    setKids(ringAct, ico(p.slot ? 'keys' : 'pills', 13), p.slot ? 'Take out of the ring' : 'Put in the ring');
    ringAct.disabled = !p.slot && !ringRoom(rg);
    // out of the ring only a shortcut or the quick tap reaches it (else Move to library is the way out)
    ringAct.hidden = !!p.slot && !p.hotkey && !p.gesture && !p.abbrev && rg.tap !== p.id;
  };
  // (none on the builder's draft: Apply or Discard it first; a library pill: Copy as text and Delete)
  const pillActs = agentDraftOf(p) ? null : h('div.ed-acts',
    lib ? null : h('button.btn.ghost.sm', { type: 'button', onclick: () => duplicatePill(p.id) }, ico('dup', 13), 'Duplicate'),
    h('button.btn.ghost.sm', { type: 'button', onclick: () => copyPillText(p) }, ico('copy', 13), 'Copy as text'),
    lib ? null : ringAct,
    lib ? null : h('button.btn.ghost.sm', { type: 'button', onclick: () => libraryAdd(p) }, ico('library', 13), 'Save to library'),
    lib || folderTarget(p) ? null : h('button.btn.ghost.sm', { type: 'button', onclick: () => moveToLibrary(p) }, ico('library', 13), 'Move to library'),
    h('button.btn.sm.danger', { type: 'button', onclick: () => (lib ? deleteLibPill(p) : removePill(p, false)) }, ico('trash', 13), 'Delete pill'));

  /* The pill itself under its trigger card: its icon and name on its model colour, 40 high: a click opens its own
     settings in the inspector; picked, its rim takes the full colour */
  const pillBtn = h('button.rpill.ed-pill', { type: 'button', 'aria-controls': 'edInsp', onclick: () => pick(null) });
  previewPaint = () => {
    const only = onlyIcon(p, rg);
    pillBtn.classList.toggle('only', only);
    pillBtn.style.cssText = colorVars(pillColor(p));
    pillBtn.setAttribute('aria-label', `Pill settings: ${pillName(p)}`);
    setKids(pillBtn, pillIcon(p, 16), only || !p.label ? null : h('span.rl', p.label));
    crumbName.textContent = pillName(p);
    paintStart(); paintActs();
  };
  /* The trigger card, "Picked from [ring] or with [keys]": the ring chip goes back to the ring, the keys are the pill's shortcut */
  const startRing = h('button.chip.fs-ring', { type: 'button', onclick: closePillToRing });
  // (a library pill: "Runs with [key]", its key alone: hook.rs build gives it no gesture or abbreviation)
  const startCard = lib ? h('div.flow-start', h('span.when-l#pillHkLbl', 'Runs with'),
    h('span.pp-hk', shortcutControl(p, { title: () => pillName(p), labelledby: 'pillHkLbl', keysOnly: true, onChange: changed }).el))
    : h('div.flow-start', h('span.when-l', 'Picked from'), startRing,
      h('span.when-w#pillHkLbl', { title: 'Runs this pill right away, without the ring' }, 'or with'),
      h('span.pp-hk', shortcutControl(p, { title: () => pillName(p), labelledby: 'pillHkLbl', onChange: () => { changed(); paintStart(); paintActs(); } }).el));
  function paintStart() {
    if (lib) return;
    const name = rg.name || 'Untitled ring';
    // a dial is only turned in its ring: no shortcut runs it
    for (const e of startCard.querySelectorAll('.when-w, .pp-hk')) e.hidden = !!p.dial;
    // (a new pill from the builder goes into the ring on Apply)
    setKids(startRing, trunc(name, 24) + (p.slot || (agentDraftOf(p) && !agentDraftOf(p).orig && ringRoom(rg)) ? '' : rg.tap === p.id ? ' · quick tap' : ' · not in the ring'));
    startRing.title = `Back to ${name}`;
  }
  const nameInput = h('input.input.pp-name', { id: 'pillName', type: 'text', maxlength: '28', value: p.label, placeholder: 'Name', autocomplete: 'off', 'aria-label': 'Pill name',
    oninput: () => {
      p.label = nameInput.value;
      // a sub ring only this pill opens has the pill's name (renameRing is the ring's side); an empty name keeps the ring's
      const sub = ownSub(p), v = p.label.trim();
      if (sub && folderTarget(p) === sub && v && !agentDraftOf(p)) sub.name = v;   // (never from the builder's draft, N59)
      followName(p);
      changed();
    } });
  const iconHost = h('div.pp-row.ic-row'), onlyHost = h('div.pp-row.only-row');
  const paintIcon = () => {
    const btn = h('button.ic-pick', { type: 'button', 'aria-haspopup': 'dialog', 'aria-label': `Icon: ${iconLabel(p.icon == null ? 'auto' : p.icon)}. Change`,
      onclick: () => openIconPicker(p.icon == null ? 'auto' : p.icon, v => { p.icon = v; p.iconSet = true; if (!iconName(p)) delete p.iconOnly; paintIcon(); changed(); refocus('.ic-pick'); },
        // its colour (not an icon pick): Auto is today's, the label's ink or the logo's own
        { get: () => p.iconColor || '', set: v => { if (v) p.iconColor = v; else delete p.iconColor; changed(); },
          dot: () => (LOGO_NAMES[iconName(p)] && (S.icons[iconName(p)] || {}).color) || tokenColor('--t1', document.body, 'dark') }) },   // (the ring pill's ink: the dark --t1)
    h('span.ic-cur', pillIcon(p, 18) || h('span.ic-none', '—')), h('span.grow', iconLabel(p.icon == null ? 'auto' : p.icon)), ico('chev', 14));
    const only = toggle({ checked: onlyIcon(p, rg), labelledby: 'onlyLbl', onChange: v => { if (v) p.iconOnly = true; else delete p.iconOnly; changed(); },
      help: 'The ring shows a round pill with just the icon.' + (ringIconsOnly(rg) ? ' This ring shows icons only (Ring settings).' : '') });
    if (!iconName(p) || ringIconsOnly(rg)) only.disabled = true;
    setKids(iconHost, h('span.pp-l#iconLbl', 'Icon'), btn);
    setKids(onlyHost, h('span.pp-l#onlyLbl', 'Only the icon'), only);
  };
  paintIcon();
  const colorCtl = colorSeg({ labelledby: 'colorLbl', name: 'Auto', label: 'Auto colour', title: () => themeHover(p) ? 'Theme hover colour' : `Model color · ${PILL_FAMILIES[pillFamily(p)].name}`,
    dot: () => autoColor(p), get: () => (isHex(p.color) ? p.color : ''), set: v => { if (v) p.color = v; else delete p.color; changed(); } });
  const colorRow = h('div.pp-row', h('span.pp-l#colorLbl', 'Hover colour'), colorCtl);
  const paintColor = colorCtl.paint;
  // its named look: its ring's unless picked (Global or a named one; a library pill's: Global unless picked); Edit looks… opens Settings → Theme on it
  const lookRow = h('div.pp-row.look-row', h('span.pp-l#pillLookLbl', 'Look'), lookPicker({ value: p.lookId === 'global' ? 'global' : lookOf(p.lookId, null) || (lib ? 'global' : ''), ring: lib ? null : rg.lookId, labelledby: 'pillLookLbl',
    onChange: v => { if (v) p.lookId = v; else delete p.lookId; changed(); } }));
  pillColorPaint = () => { if (colorRow.isConnected) { paintColor(); paintIcon(); } };
  /* The bar: it opens when a step uses what you type (usesPrompt); here is what it says before you type */
  const hintInput = h('input.input', { type: 'text', value: p.hint, placeholder: 'Ask anything', autocomplete: 'off', 'aria-label': 'What the bar says',
    oninput: () => { p.hint = hintInput.value; touch(); } });
  // Shown in the picked step when it's the one that asks for what you type: "The bar says ___"
  const barLine = h('div.field.ed-bar', h('label', { for: 'barHint' }, 'The bar says'), hintInput);
  hintInput.id = 'barHint';
  const placeBar = () => {
    const body = sel && sel === flatSteps(p.steps).find(stepAsks) && $('.step-body', insp);
    if (!body) barLine.remove();
    else if (barLine.parentNode !== body) body.insertBefore(barLine, $(':scope > .more-b', body) || givesEl);   // with the settings: above More options, else above Gives
  };
  editorHooks.bar = () => { barLine.hidden = p.input !== 'prompt'; placeBar(); };
  syncInput(p);
  /* Show it when: the selected text (not in a ring for when nothing is selected), the clipboard, the window title, the answer
     panel, the app in front, the site or the time, with the If step's tests; the ring leaves the pill out otherwise (Rondell's rings.rs
     pill_shown) */
  const showHost = h('div.field.show-if');
  function paintShowIf() {
    const si = p.showIf, src = !si ? '' : si.source || 'selection';
    const set = o => { p.showIf = o; paintShowIf(); touch(); };   // its value starts as the test needs it, then it's saved
    const srcDD = dropdown({ labelledby: 'showLbl', value: src, cls: 'inline si-src',
      items: () => SHOW_IF.filter(([v]) => v !== 'selection' || kind !== 'empty' || v === src).map(([value, label]) => ({ value, label })),
      onChange: v => {
        if (!v) { delete p.showIf; paintShowIf(); touch(); return; }
        const t = SHOW_BY[v];
        set({ ...(v === 'selection' ? {} : { source: v }), test: si && t.includes(si.test) ? si.test : v === 'title' ? 'contains' : t[0] });
      } });
    const testDD = si && dropdown({ label: 'Test', value: si.test, cls: 'inline si-test', items: () => SHOW_BY[src].map(v => ({ value: v, label: IF_TESTS.find(t => t[0] === v)[1] })),
      onChange: v => set({ ...(si.source ? { source: si.source } : {}), test: v }) });
    setKids(showHost, h('label#showLbl', 'Show it when'), h('div.si-row', srcDD, testDD), h('div.si-val', si ? ifValue(si, { refresh: touch }) : null));
  }
  paintShowIf();
  // only in some apps: the ring leaves it out elsewhere (Rondell's rings.rs pill_shown)
  const appsRow = h('div.pp-row.apps-row', h('span.pp-l', { title: 'The ring shows it only while one of these apps is active' }, 'Show it in'), appsButton(p, () => touch(), ONLY_IN, true));   // (a dropdown, as Look, Where and Under)
  // where the cursor is and what it's over as the ring opens (rings.js cursorConds)
  const cc = cursorConds(p, () => touch());
  const whereRow = h('div.pp-row.where-row', h('span.pp-l', 'Where'), cc.where), underRow = h('div.pp-row.under-row', h('span.pp-l', 'Under'), cc.under);
  /* A dial (docs/rings-and-pills.md): runs on Scroll, its steps as the wheel turns it over the ring ({scroll}: the
     notches × Per notch), never on a click; it fills to the level its last step gives */
  const dialRow = h('div.pp-row.dial-row'), notchRow = h('div.pp-row.notch-row');
  function paintDial() {
    setKids(dialRow, h('span.pp-l', 'Runs on'), segmented({ label: 'Runs on', value: p.dial ? 'scroll' : 'click', options: [{ value: 'click', label: 'Click' }, { value: 'scroll', label: 'Scroll' }],
      // a dial is only turned in its ring: its shortcut goes
      onChange: v => { if (v === 'scroll') { p.dial = { notch: 5 }; delete p.hotkey; delete p.gesture; delete p.abbrev; } else delete p.dial; paintDial(); paintStart(); renderSteps(); changed(); } }));
    notchRow.hidden = !p.dial;
    setKids(notchRow, p.dial ? [h('span.pp-l#notchLbl', 'Per notch'), h('div.if-n', h('input.input.notch-in', { type: 'number', min: '1', max: '100', step: '1', value: p.dial.notch, 'aria-labelledby': 'notchLbl',
      oninput: e => { const n = Math.round(parseFloat(e.target.value)); if (isFinite(n)) { p.dial.notch = Math.min(100, Math.max(1, n)); changed(); } } }))] : null);
  }
  paintDial();
  const pillFields = [h('div.field.ed-namef', h('label', { for: 'pillName' }, 'Name'), nameInput),
    // (a library pill: no key runs a dial, and pill_direct never asks pill_shown)
    h('div.ed-rows', iconHost, onlyHost, colorRow, lookRow, ...(lib ? [] : [dialRow, notchRow, showHost, appsRow, whereRow, underRow])), pillActs];

  /* The flow: the pill's card, then its steps */
  const stepsHost = h('div.steps');
  const addBtn = h('button.icon-btn.round.add-step', { type: 'button', 'aria-label': 'Add an action', title: 'Add an action', 'aria-controls': 'edInsp', 'aria-expanded': 'false',
    onclick: () => addMenu(addBtn, () => p.steps) }, ico('plus', 12));
  const cardOf = new WeakMap(), apiOf = new WeakMap(), sumOf = new WeakMap();   // step -> its card, its fields' api, its summary's repaint
  /* Data flow: what a step reads comes from the steps on its path (its api's path), an old
     name from the latest step before it (before, lanes too) */
  const cxOf = (st, want) => { const a = apiOf.get(st); return { path: a ? a.path() : [], before: a ? a.before() : [], all: flatSteps(p.steps), want }; };
  // the pill's own data there is: no selection in a ring for when nothing is selected, a link only with a rule that finds one
  const ownHere = k => (k === 'selection' || k === 'files' ? kind !== 'empty' : k === 'link' ? kind !== 'empty' && !lib && hasLinkRule(rg) : k === 'scroll' ? !!p.dial : true);
  // a datum as this step reads it, with its number (dataNo), its last Try it value and what its hover lights (dk)
  function resolveAt(st, v, want = 'text') {
    // a key reaches only an API call (anywhere else it is empty text: N84)
    if (keyRef(v) && st.type !== 'api') return { ...resolve(v, cxOf(st, want)), state: 'wrong', msg: 'Only an API call uses a key', n: 0, dk: {}, val: '' };
    const r = resolve(v, cxOf(st, want)), f = r.step && fieldOf(r.step, r.key);
    return { ...r, n: r.step ? dataNo(p.steps, r.step) : 0, dk: { step: r.step, key: r.key }, val: r.step && f && f.key !== '*' ? fmtVal(f, tryVal(r.step, r.key)) : '' };
  }
  /* Everything a step reads: the data it reads by itself (its takes) and the data in its template fields (an empty one: its
     default, STEPS[t].empty), with the kind each wants (Render element's numbers) */
  const NOT_TPL = new Set(['type', 'id', 'model', 'mode', 'units', 'of', 'command', 'keys', 'capture', 'color', 'animation', 'action', 'player', 'ring', 'test', 'source', 'yes', 'no', 'pattern', 'question',
    'op', 'what', 'target', 'app', 'name', 'from', 'to', 'values', 'apps', 'days', 'where', 'part', 'button', 'dx', 'dy', 'do', 'note', 'noteTitle', 'show']);   // where, a Note's what: their takes
  function readsOf(st) {
    const T = STEPS[st.type] || {}, out = (T.takes ? T.takes(st) : []).map(t => ({ want: 'text', ...t }));
    for (const [k, v] of Object.entries(st)) {
      // Ask me's choices are a list of templates, as several things an Ask AI looks at are
      if (NOT_TPL.has(k) || (typeof v !== 'string' && !((k === 'options' || k === 'input') && Array.isArray(v)))) continue;
      for (const s of [].concat(v).map(String)) {
        const dflt = !s.trim() && T.empty && (typeof T.empty === 'function' ? T.empty(st) : T.empty)[k];
        // an Ask AI looks at a text or a picture; Paste's, Copy's and Save's Text alone may be a picture or a model's file
        const want = st.type === 'box' && BOX_KEYS.includes(k) ? 'number' : k === 'input' && isDecide(st) ? 'look' : ['paste', 'copy', 'savefile'].includes(st.type) && k === 'text' ? copyWant(st) : st.type === 'convert' && k === 'files' ? convertWant(st) : st.type === 'convert' && k === 'like' ? 'picture' : 'text';
        for (const use of dflt ? [dflt] : [...s.matchAll(VAR_RE)].map(m => m[1]).filter(isDatum)) out.push({ use: want === 'picture' ? loneDatum(use, st) : use, want, f: k });
      }
    }
    // and its questions' wordings, meanings, choices and levels
    if (isDecide(st)) for (const s of st.questions.flatMap(qTexts)) for (const m of s.matchAll(VAR_RE)) if (isDatum(m[1])) out.push({ use: m[1], want: 'text' });
    return out;
  }
  /* What a step lacks: a datum nothing gives (need: the step that would; it can be put right before it), one from a step that
     doesn't run before it or of a kind it can't take, and a Render element or Click with no place yet (or a Find on screen's
     spot with no Screenshot to give it: an attached image has none). [{msg, need, field}], one per message; field: the step's
     field it is about (the pane says it there), none = Takes' */
  function problemsOf(st) {
    // first what the step itself still lacks (Agent.lacks: a program, a recording, an address, a key…), then its data
    // a model's key in an API call's body is refused (lacks' notice on body), saved or not: not also "No key named" with Add key
    // (a model that makes something takes its Prompt as all it needs to be told; one that can't be used says why; with no
    // model yet, whether it needs telling isn't known)
    const writes = st.type === 'ai' && !isDecide(st), noModel = writes && !modelName(st.model), makes = writes ? aiMakes(st) : {}, making = !!(makes.outs || []).length;
    const lacked = Agent.lacks(st, agentHasKey).filter(x => !((making || noModel) && x.field === 'instruction')), bodyKeyOut = lacked.some(x => x.field === 'body');
    const bad = [...lacked, ...(noModel ? [{ msg: 'No model chosen' }] : []), ...(makes.problem ? [{ msg: makes.problem }] : []),
      ...readsOf(st).filter(t => !t.optional && !(bodyKeyOut && t.f === 'body' && keyRef(t.use) && Agent.bodyKeyRefused(keyRef(t.use), st.url))).map(t => ({ ...resolveAt(st, t.use, t.want), field: t.f })).filter(r => r.state !== 'ok')];
    if (isDecide(st)) {
      const one = oneVar(String(st.input || '').trim()), pic = String(st.input || '').trim() === '{picture}' || (!!one && resolveAt(st, one, 'look').kind === 'picture');
      bad.push(...askProblems(st, pic));
    }
    if (st.type === 'box' || st.type === 'click') {
      const found = (pathTo(p.steps, st) || []).some(findQ), w = whereOf(st).trim(), r = parseRef(oneVar(w)), j = spotStep(r, p.steps);
      const none = { msg: found ? (st.type === 'box' ? 'Pick where to draw' : 'Pick where to click') : 'Needs Find on screen first', need: found ? '' : 'Find on screen', field: 'where' };
      if (st.type === 'box' && st.where == null) {   // one from before still draws as it did
        if (boxV2(st) ? BOX_KEYS.some(k => !String(st[k]).trim()) : !st.value) bad.unshift(none);
        else if (boxLegacy(st) === 'custom' && boxFailed(st)) bad.unshift({ msg: `${oneVar(st.value) ? resolveAt(st, oneVar(st.value)).name : 'It'} isn’t a box` });
      } else if (!w) bad.unshift(none);
      else if (whereLost(st)) { if (!found) bad[0] = none; }   // bad[0]: its Where's read (Takes come first), said with the step it needs
      else if (j && apiOf.get(j) && !apiOf.get(j).before().some(s => s.type === 'screenshot')) bad.unshift({ msg: 'A place on the screen needs a Screenshot', field: 'where' });
      else if (!r && !new RegExp(VAR_RE.source, 'u').test(w) && !parseSpot(w)) bad.unshift({ msg: 'Not a spot', field: 'where' });
    }
    // Same as a picture needs one on its path (empty: the latest Screenshot's)
    if (st.type === 'convert' && st.resize === 'same') {
      if (!(pathTo(p.steps, st) || []).map(realStep).some(s => givesOf(s).some(f => f.kind === 'picture'))) bad.unshift({ msg: 'Needs a Screenshot first', need: 'Screenshot', field: 'like' });
      else if (!likeDatum(st)) bad.unshift({ msg: 'Pick the picture to match', field: 'like' });
    }
    return bad.filter((x, i) => bad.findIndex(y => y.msg === x.msg) === i);
  }
  /* Every problem a step has, one rule for all types: problemsOf's, then what its card line marks .warn (a value it can't
     use, a ring that's gone: "(it can't …)" as "It can't …") */
  function stepProblems(st) {
    const ps = problemsOf(st), line = h('span', stepLine(st, kind));
    const marks = [...line.querySelectorAll('.warn')].map(e => e.textContent.trim().replace(/^\((.*)\)$/, '$1')).filter(Boolean).map(t => t[0].toUpperCase() + t.slice(1));
    return [...ps, ...marks.filter(m => !ps.some(p => p.msg === m)).map(msg => ({ msg }))];
  }
  // the steps a missing datum needs, put right before the step that lacks it
  const NEED_ADD = {
    'Screenshot': () => [STEPS.screenshot.make()],
    'Find on screen': st => [...((pathTo(p.steps, st) || []).some(s => s.type === 'screenshot') ? [] : [STEPS.screenshot.make()]), askMake('find')],
    'Ask AI': () => [ST.ai(firstModelId(), '')],   // (its answer goes on to the step that needs it)
    // {decision} and {confidence}: a check from before Ask AI gives them (its question's id is "")
    'Yes or no check': () => [(({ yes, no, ...st }) => st)(askFromJev({ type: 'jev', question: '' }))],
  };
  /* A new step's main text input (T.fill) still at its stock value takes the nearest whole text on its path: a named text
     datum (AI answer, File text…), so not Window's App or Title. A card's own make(prev) value stays. If takes it unbraced.
     An Ask AI that decides looks at the nearest text or picture (a Screenshot's, when that is nearer), else in a pill that
     takes what you type at that and the selected text both (what you type alone where nothing is selected) */
  const fillText = st => {
    const T = STEPS[st.type], dec = isDecide(st), k = T && (dec ? 'input' : T.fill);
    if (!k || st[k] !== (dec ? '{selection}' : T.make(firstModelId())[k])) return;
    // (an If takes an Ask AI's yes or no answer too, and then tests is Yes)
    const whole = s => givesOf(s).find(f => (f.kind === 'text' && f.name && f.fills !== false) || (dec && f.kind === 'picture') || (st.type === 'if' && isDecide(s) && f.kind === 'yesno'));
    const s = (pathTo(p.steps, st) || []).map(realStep).reverse().find(x => x.id && whole(x));
    if (s) st[k] = st.type === 'if' ? datumOf(s, whole(s).key) : `{${s.id}.${whole(s).key}}`;
    else if (dec && flatSteps(p.steps).some(x => x !== st && stepAsks(x))) st.input = kind === 'empty' ? '{prompt}' : ['{prompt}', '{selection}'];
    if (s && st.type === 'if' && ifYesNo(st)) ifSetYN(st, 'Yes');
  };
  // a Render element or Click with no place yet takes the nearest Find on screen's spot (one from before: as the migration
  // does, then an empty one too)
  const fillPlace = st => {
    if (st.type !== 'box' && st.type !== 'click') return;
    if (st.where == null) migrateBoxes(p.steps);
    if (st.where == null ? boxV2(st) && BOX_KEYS.every(k => !String(st[k]).trim()) : !String(st.where).trim()) STEPS[st.type].placed(st, pathTo(p.steps, st) || []);
  };
  function paintSteps(focus) {
    // a move or a removal left a Where naming a step that doesn't run first: the nearest Find on screen's spot on its path
    for (const s of flatSteps(p.steps)) if ((s.type === 'box' || s.type === 'click') && whereLost(s)) STEPS[s.type].placed(s, pathTo(p.steps, s) || []);
    renderSteps(focus);
    paintInsp();
    editorHooks.bar();
  }

  /* The pill's steps; an If / Jev step's lanes are step lists of their own, side by side under its card */
  function renderSteps(focus) {
    const before = new Map([...stepsHost.querySelectorAll('.step')].map(c => [c.st, $('.step-head', c).getBoundingClientRect()]));
    if (adding && adding.btn !== addBtn) adding = null;   // its + goes with the cards (the end's + stays)
    lit(null);
    chipEls.length = 0;
    // a dial's steps are its On scroll lane: they run as the wheel turns it, never on a click
    setKids(stepsHost, p.dial ? h('div.lane-h.dial-h', h('span.lane-l', 'On scroll')) : null, p.steps.length ? stepRows(p.steps, 1, []) : null);
    outsInto(endGap, p.steps.at(-1));
    if (before.size) glideSteps(before);
    const land = landSteps;
    landSteps = null;   // once: typing, picking or Undo repaint without it
    if (land && land.pill === p.id) landCards(land.paths);
    // the picked step went (removed, moved into a step that went): the pill's card
    if (sel && !stepPath(p.steps, sel)) sel = null;
    S.sel.path = sel ? stepPath(p.steps, sel) : null;
    paintPicked(); paintRuns();
    const c = focus && cardOf.get(focus), g = c && $('.grip', c);
    if (g) g.focus();
  }
  /* Cards glide from where they were (FLIP, by step): the cards around a new, removed or moved step make room on
     --spring-flat, a new one rises from .95. A card in a lane moves with its owner, so it glides only by its own part. */
  function glideSteps(before) {
    const d = new Map();
    for (const c of stepsHost.querySelectorAll('.step')) {
      const b = before.get(c.st), head = $('.step-head', c);
      if (!b) { anim(head, [{ opacity: 0, transform: 'scale(.95)' }, { opacity: 1, transform: 'none' }], { duration: 240, delay: 40, easing: easing('--ease-out'), fill: 'backwards' }); continue; }
      const a = head.getBoundingClientRect();
      d.set(c, [b.left - a.left, b.top - a.top]);
    }
    for (const [c, [dx, dy]] of d) {
      const up = c.parentElement.closest('.step'), [ux, uy] = (up && d.get(up)) || [0, 0], x = dx - ux, y = dy - uy;
      if (Math.abs(x) > .5 || Math.abs(y) > .5) anim(c, [{ transform: `translate(${x}px, ${y}px)` }, { transform: 'none' }], { duration: 430, easing: easing('--spring-flat') });
    }
  }
  /* A builder's draft builds in (landSteps): its cards land top-down, rising 8 px, at most 1600 ms of stagger; paths null (a
     new pill) all of them, once the page's fade is under way; else only those paths (what an edit brought or changed).
     A card's wire and lane labels fade with it, its lanes' tails and join with its last card */
  function landCards(paths) {
    const on = flatSteps(p.steps).filter(st => !paths || paths.has(JSON.stringify(stepPath(p.steps, st)))).map(st => cardOf.get(st)).filter(Boolean);
    const gapMs = on.length > 1 ? Math.min(200, 1600 / (on.length - 1)) : 0, base = paths ? 0 : 100;
    const at = new Map(on.map((c, k) => [c, base + gapMs * k]));
    const fade = (el, delay) => anim(el, [{ opacity: 0 }, { opacity: 1 }], { duration: 480, delay, easing: easing('--ease-out'), fill: 'backwards' });
    for (const [c, delay] of at) {
      anim($('.step-head', c), [{ opacity: 0, transform: 'translateY(8px)' }, { opacity: 1, transform: 'none' }], { duration: 1040, delay, easing: easing('--spring-flat'), fill: 'backwards' });
      c.querySelectorAll(':scope > .flow-gap, :scope > .lanes > .lane > .lane-h').forEach(e => fade(e, delay));
      const last = Math.max(delay, ...[...c.querySelectorAll('.step')].map(x => at.get(x) ?? -1));
      c.querySelectorAll(':scope > .lanes > .lane > .lane-tail, :scope > .lane-join').forEach(e => fade(e, last));
    }
    if (!paths && on.length) fade(endGap, base + gapMs * (on.length - 1));
  }
  /* prior: the steps that run before this list (for a lane: the steps before its If / Jev step, and that step) */
  /* The data picker (docs/data-flow.md "Editor side"), for a step's input or its "+ Add data": dataGroups, plus more rows under it ("Type my
     own"); value: the datum it holds now (checked) */
  function openData(anchor, api, { want, value, more = [], rows = [], onPick }) {
    if (popupOpenFor(anchor)) { closePopup(true); return; }
    // rows: the input's own, after the data (Looks at's "What I type + Selected text")
    openList(anchor, optList({ groups: () => (rows.length ? [{ items: [...dataGroups(api, want)[0].items, ...rows] }] : dataGroups(api, want)), selected: value ? x => x === value : undefined, label: 'Data', empty: ['Nothing gives this yet.', 'No match.'],
      onPick: it => { closePopup(false); onPick(it.value); }, footer: more.map(f => ({ ...f, onClick: () => { closePopup(false); f.onClick(); } })) }));
  }
  // what a missing datum needs, put right before the step: then a Render element takes the Find on screen's place
  function addNeeded(st, need) { const a = apiOf.get(st); if (a && NEED_ADD[need]) a.insertBefore(NEED_ADD[need](st)); }
  /* A + opens the step picker in the inspector: the Add pill tab's layout (a back button, search, groups of cards) for
     steps. A pick goes in at that +'s place and opens its editor; Back or Escape shows what the inspector had.
     into: the list a new step goes to (a lane's array is made on its first step); at: where in it (end when missing) */
  let adding = null;   // {btn, into, at}
  function addMenu(btn, into, at) {
    if (adding && adding.btn === btn) { closeAdding(); return; }
    adding = { btn, into, at };
    paintAdding();
    paintInsp();
    for (const e of insp.children) anim(e, [{ opacity: 0, transform: 'translateX(8px)' }, { opacity: 1, transform: 'none' }], { duration: 200, easing: easing('--ease-out') });
    const f = $('.search input', insp); if (f) f.focus({ preventScroll: true });
  }
  function closeAdding() {
    const btn = adding && adding.btn;
    adding = null;
    paintAdding(); paintInsp(); editorHooks.bar();
    for (const e of insp.children) anim(e, [{ opacity: 0, transform: 'translateX(8px)' }, { opacity: 1, transform: 'none' }], { duration: 200, easing: easing('--ease-out') });
    if (btn && btn.isConnected) btn.focus({ preventScroll: true });
  }
  editorHooks.back = () => { if (!adding) return false; closeAdding(); return true; };
  // the + whose picker is open stays in the accent colour
  const paintAdding = () => pillHost.querySelectorAll('.gap-add, .add-step').forEach(b => b.setAttribute('aria-expanded', String(!!adding && adding.btn === b)));
  function addStep(c) {
    const { into, at } = adding, list = into(), st = c.make ? c.make(list[(at == null ? list.length : at) - 1]) : STEPS[c.t].make(firstModelId());
    adding = null;
    list.splice(at == null ? list.length : at, 0, st);
    giveIds(p.steps); fillText(st); fillPlace(st);
    sel = st;
    paintSteps(); paintAdding(); changed();
    const card = cardOf.get(st);
    if (card && card.scrollIntoView) card.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    const mb = card && $('.step-main', card); if (mb) mb.focus({ preventScroll: true });
  }
  function stepPicker() {
    const search = h('input', { type: 'search', placeholder: 'Search', 'aria-label': 'Search actions', autocomplete: 'off', oninput: () => paintList() });
    const list = h('div.sh-list.step-pick');
    // Suggested next: by the step before the +; at the pill's top (nothing before it) too, not at a lane's top
    const { into, at } = adding, steps = into(), prev = steps[(at == null ? steps.length : at) - 1];
    const next = prev || steps === p.steps ? (STEP_NEXT.find(([test]) => test(prev || null)) || [null, []])[1] : [];
    // a shortcut card (Check, Find on screen …) has its own k, title, desc and icon
    const title = c => c.title || STEPS[c.t].title, desc = c => c.desc || STEPS[c.t].desc;
    // a picker tile (the shelf's); a label cut short by its ellipsis starts the tooltip whole (set before initTips takes title)
    const card = c => {
      const label = h('span.sc-l', title(c)), main = h('button.sc-main', { type: 'button', title: desc(c), onclick: () => addStep(c) },
        c.icon ? c.icon() : ico(STEPS[c.t].icon, 15), label);
      main.addEventListener('pointerover', () => { if (main.title) main.title = (label.scrollWidth > label.clientWidth || label.scrollHeight > label.clientHeight ? title(c) + '. ' : '') + desc(c); });
      return h('div.scard', { 'data-k': c.k || c.t }, main);
    };
    const paintList = () => {
      const q = search.value.trim().toLowerCase(), match = c => !q || `${title(c)} ${desc(c)}`.toLowerCase().includes(q);
      const groups = [['Suggested next', next], ...STEP_GROUPS.map(([g, types]) => [g, types.map(t => (typeof t === 'string' ? { t } : t))])].map(([g, cs]) => [g, cs.filter(match)]).filter(([, cs]) => cs.length);
      setKids(list, groups.length ? groups.map(([g, cs], i) => [h('div.gh', h('h3', { id: 'stG' + i }, g)), h('ul.sh-grid', { 'aria-labelledby': 'stG' + i }, cs.map(c => h('li', card(c))))])
        : h('p.hint.sh-none', 'No action like that.'));
    };
    paintList();
    return [paneHead('Add an action', closeAdding), h('div.search', ico('search', 15), search), list];
  }

  /* Dragging a step card: within its list, or into another list or lane while the nesting stays within MAX_DEPTH */
  let drag = null;   // { list, i, st }
  const levels = st => 1 + (laneStep(st) ? Math.max(0, ...LANES.map(([, k]) => Math.max(0, ...(st[k] || []).map(levels)))) : 0);
  const holds = (st, list) => laneStep(st) && LANES.some(([, k]) => st[k] === list || (st[k] || []).some(x => holds(x, list)));
  const canDrop = (list, depth) => drag && (drag.list === list || (depth + levels(drag.st) - 1 <= MAX_DEPTH && !holds(drag.st, list)));
  const clearDrop = keep => stepsHost.querySelectorAll('.drop-before, .drop-after, .lane-h.over').forEach(x => { if (x !== keep) x.classList.remove('drop-before', 'drop-after', 'over'); });
  function moveTo(list, to) {
    const from = drag;
    drag = null;
    const [m] = from.list.splice(from.i, 1);
    if (from.list === list && from.i < to) to--;
    list.splice(to, 0, m);
    paintSteps(); changed();
    const c = cardOf.get(m), hd = c && $('.step-head', c);
    if (hd && !still()) { hd.classList.add('flash'); setTimeout(() => hd.classList.remove('flash'), 720); }
  }

  /* Where a step can go by keyboard (or a click on its grip): up, down, into a neighbour's lane, out of its lane or to
     the other one; owner: the If / Jev step whose lane this list is ({st, key, list}) */
  function moveMenu(anchor, st, i, list, depth, owner) {
    const to = (dest, at) => { list.splice(i, 1); dest.splice(at == null ? dest.length : at, 0, st); paintSteps(st); changed(); };
    const label = k => laneLabel(owner.st, LANES.find(([, key]) => key === k)[0]);
    const items = [
      i > 0 && { label: 'Move up', onClick: () => to(list, i - 1) },
      i < list.length - 1 && { label: 'Move down', onClick: () => to(list, i + 1) },
    ];
    if (depth + levels(st) <= MAX_DEPTH) list.forEach((sib, j) => {
      if (sib === st || !hasLanes(sib, depth)) return;
      for (const [side, key] of LANES) items.push({ label: `Into action ${j + 1} · ${laneLabel(sib, side)}`, icon: 'branch', onClick: () => to(sib[key] || (sib[key] = [])) });
    });
    if (owner) {
      const other = LANES.find(([, key]) => key !== owner.key)[1];
      items.push(items.some(Boolean) ? '-' : null, { label: `Out of ${label(owner.key)}`, icon: 'back', onClick: () => to(owner.list, owner.list.indexOf(owner.st) + 1) },
        { label: `To ${label(other)}`, icon: 'branch', onClick: () => to(owner.st[other] || (owner.st[other] = [])) });
    }
    if (!items.some(x => x && x !== '-')) items.push({ label: 'Nowhere to move', disabled: true, onClick: () => {} });
    menu(anchor, items);
  }
  /* The fields of a step: the data there is for it (path, resolve, tok, pick, own), and what its fields do to the pill */
  const stepApi = (st, i, list, prior) => {
    const api = {
      before: () => flatSteps([...prior, ...list.slice(0, i)]),   // the steps that run before this one, lanes too
      path: () => [...prior, ...list.slice(0, i)].map(realStep),   // the ones on its path (docs/data-flow.md "References")
      resolve: (v, want) => resolveAt(st, v, want),
      tok: v => resolveAt(st, v, 'text'),
      pick: (anchor, o) => openData(anchor, api, o),
      own: ownHere,
      refresh: () => { const f = sumOf.get(st); if (f) f(); if (st === sel && !adding) paintIO(); paintOuts(); changed(); },   // (a chip's name: Set a value's)
      rerender: () => paintSteps(),
      no: s => dataNo(p.steps, s),   // its data's number when another step's share the name ("AI answer 2")
      // new steps go in right before this one (what a missing input needs) and fill their own text; it stays picked, its inputs as set
      insertBefore: steps => { const at = list.indexOf(st); if (at < 0) return; list.splice(at, 0, ...steps); giveIds(p.steps); steps.forEach(fillText); fillPlace(st); paintSteps(); changed(); },
      empty: kind === 'empty',
      pill: p,
    };
    return api;
  };
  // the card fades out first (120 ms), then the others close up; then: after the steps repaint
  const removeStep = (st, i, list, depth, then) => {
    const c = cardOf.get(st), out = c && anim($('.step-head', c), [{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'scale(.96)' }], { duration: 120, easing: easing('--ease-exit'), fill: 'forwards' });
    if (out) { c.style.pointerEvents = 'none'; out.finished.then(() => removeStepNow(st, list, depth, then), () => {}); return; }
    removeStepNow(st, list, depth, then);
  };
  const removeStepNow = (st, list, depth, then) => {
    const i = list.indexOf(st);
    if (i < 0) return;
    undoBreak();
    const T = STEPS[st.type] || { title: st.type };
    list.splice(i, 1);
    paintSteps(); changed();
    if (then) then();
    // a step's branches go with it: that's worth an Undo
    const n = flatSteps([st], depth).length - 1;
    if (n) toast({ text: `Removed ${T.title.replace(/…$/, '')} and ${nSteps(n)} in its branches`, action: { label: 'Undo', onClick: () => restoreStep(p, list, i, st) } });
  };
  /* A + on the line above a step (or at the end of a list): a new step goes there */
  /* The chip on the line under a step that gives something (chipOf: what it gives as one thing and, after Try it, its value:
     a thumbnail, where it found it, the answer's start); a click picks that step, a hover lights its users (lit) */
  const chipEls = [];
  // q: an Ask AI's question (its chip, qChip), i its place
  function paintChip({ el, step, q, i }) {
    const c = q ? qChip(step, q, i) : chipOf(step), n = q ? 0 : dataNo(p.steps, step), name = n ? `${c.name} ${n}` : c.name;
    setKids(el, c.thumb || dIco(c.icon, 13), name, c.val ? h('span.val', c.val) : null);
    el.setAttribute('aria-label', `${name}${c.val ? `: ${c.val}` : ''}, from ${stepTitle(step)}. Show that action`);
  }
  const paintOuts = () => chipEls.forEach(paintChip);
  /* Under an Ask AI that decides, a chip per answer; past three, the third is "+N", a menu of the rest */
  function qChips(prev) {
    const qs = prev.questions, shown = qs.length > 3 ? qs.slice(0, 2) : qs;
    const chips = shown.map((q, i) => {
      const el = h('button.token.dtok.o-chip', { type: 'button', 'data-k': qName(q, i) });
      el.dk = { step: prev, key: qKeys(q).v };
      el.addEventListener('click', () => pick(prev));
      chipEls.push({ el, step: prev, q, i });
      paintChip(chipEls.at(-1));
      return el;
    });
    if (qs.length > 3) {
      const rest = qs.slice(2).map((q, j) => [q, j + 2]);
      const more = h('button.token.dtok.o-chip.o-more', { type: 'button', 'aria-haspopup': 'menu', 'aria-expanded': 'false', 'aria-label': `${rest.length} more answers`,
        title: rest.map(([q, i]) => qName(q, i)).join(', '), onclick: () => menu(more, rest.map(([q, i]) => { const c = qChip(prev, q, i); return { label: c.val ? `${c.name} · ${c.val}` : c.name, onClick: () => pick(prev) }; })) }, `+${rest.length}`);
      more.dk = { step: prev, key: '*' };
      chips.push(more);
    }
    return chips;
  }
  function outsInto(g, prev) {
    const qs = !!prev && isDecide(prev), has = !!prev && (qs ? prev.questions.length > 0 : givesOf(prev).length > 0);
    g.classList.toggle('has-out', has);
    for (const o of g.querySelectorAll(':scope > .outs')) o.remove();
    if (!has) return g;
    if (qs) { g.prepend(h('div.outs.many', qChips(prev))); return g; }
    const chip = h('button.token.dtok.o-chip', { type: 'button', 'data-k': stepTitle(prev) });
    chip.dk = { step: prev, key: '*' };
    chip.addEventListener('click', () => pick(prev));
    chipEls.push({ el: chip, step: prev });
    paintChip(chipEls.at(-1));
    g.prepend(h('div.outs', chip));
    return g;
  }
  const gap = (btn, prev) => outsInto(h('div.flow-gap', btn), prev);
  const endGap = gap(addBtn);
  const gapAdd = (into, at, label) => {
    const b = h('button.icon-btn.round.gap-add', { type: 'button', 'aria-label': label, title: label, 'aria-controls': 'edInsp', 'aria-expanded': 'false', onclick: () => addMenu(b, into, at) }, ico('plus', 12));
    return b;
  };

  function stepRows(list, depth, prior, owner) { return list.map((st, i) => stepCard(st, i, list, depth, prior, owner)); }
  /* A lane whose last step ends the pill (Stop, Find files, Open a ring, Show bookmarks, Clipboard history, or lanes that all end) stops at
     that card on the canvas; the others flow back into the line under their card. An empty lane carries on. */
  const ends = (list, depth) => {
    const st = list.at(-1);
    return !!st && (['stop', 'files', 'ring', 'bookmarks', 'clipboard'].includes(st.type) || (hasLanes(st, depth) && LANES.every(([, k]) => ends(st[k] || [], depth + 1))));
  };
  // a lane's name on its wire: "If yes" → "Yes", "If not sure" → "Not sure"
  const wireName = label => label.replace(/^If /, '').replace(/^./, c => c.toUpperCase());
  /* A card's grip, Run and remove hang outside it: on hover or focus the canvas scrolls just enough to show them all.
     Not while a card is dragged (the drag scrolls it). */
  let canvas = null;
  const reveal = (head, e) => {
    if (!canvas || stepsHost.querySelector('.step.dragging')) return;
    const c = canvas.getBoundingClientRect();
    const l = c.left + canvas.clientLeft, t = c.top + canvas.clientTop, r = l + canvas.clientWidth;
    const u = [head, ...head.querySelectorAll(':scope > button')].map(x => x.getBoundingClientRect())
      .reduce((a, x) => ({ l: Math.min(a.l, x.left), t: Math.min(a.t, x.top), r: Math.max(a.r, x.right), b: Math.max(a.b, x.bottom) }), { l: Infinity, t: Infinity, r: -Infinity, b: -Infinity });
    const b = t + canvas.clientHeight;
    // past both edges (wider than the canvas): its left or top edge wins
    let dx = u.l < l ? u.l - l : u.r > r ? Math.min(u.r - r, u.l - l) : 0, dy = u.t < t ? u.t - t : u.b > b ? Math.min(u.b - b, u.t - t) : 0;
    // the card stays under the pointer that came in on it, or its controls would go again
    const want = [dx, dy];
    if (e) { const hr = head.getBoundingClientRect(), k = (d, lo, hi, at) => Math.max(lo - at + 1, Math.min(hi - at - 1, d));
      dx = k(dx, hr.left, hr.right, e.clientX); dy = k(dy, hr.top, hr.bottom, e.clientY); }
    // whole pixels, rounded outward: a scroll rounded to the nearer pixel can leave a control a fraction past the edge
    const out = d => (d < 0 ? Math.floor(d) : Math.ceil(d));
    if (dx || dy) canvas.scrollBy({ left: out(dx), top: out(dy), behavior: still() || calm() ? 'instant' : 'smooth' });
    return dx === want[0] && dy === want[1];   // false: the pointer held some back
  };
  // the cards' glides and rises have ended (endless ones aside), so a card measures where it lands
  const settled = () => Promise.all(stepsHost.getAnimations({ subtree: true }).filter(a => a.effect && a.effect.getComputedTiming().endTime !== Infinity).map(a => a.finished.catch(() => {})));
  function stepCard(st, i, list, depth, prior, owner) {
    const sum = h('span.step-sum'), icoEl = h('span.step-ico'), run = h('span.st-run');
    // what it lacks shows after its line, outside the part a narrow card cuts
    // a step with problems (stepProblems) says them only in its pane: on the card a warning glyph (they are its tooltip) and a
    // faint rim; what its line marks .warn goes from the line
    const paintSum = () => {
      const line = h('span.step-line', stepLine(st, kind)), ps = stepProblems(st), tip = ps.map(x => x.msg).join('\n');
      line.querySelectorAll('.warn').forEach(e => e.remove());
      const set = line.querySelector('.step-set');
      if (set && !set.textContent.trim()) { set.remove(); line.querySelector('.step-dot').remove(); }   // (nothing left to say)
      setKids(sum, line, ps.length ? h('span.step-warn', { role: 'img', 'aria-label': tip, title: tip }, ico('alert', 16)) : null);
      setKids(icoEl, stepIco(st, 16));
      card.classList.toggle('fill', ps.length > 0);
    };
    sumOf.set(st, paintSum);
    apiOf.set(st, stepApi(st, i, list, prior));
    const card = h('div.step', { 'data-open': 'false', 'data-depth': String(depth) });
    card.st = st;
    cardOf.set(st, card);
    const main = h('button.step-main', { type: 'button', 'aria-expanded': 'false', 'aria-controls': 'edInsp', onclick: () => pick(st) },
      icoEl, sum, run);
    const grip = h('button.icon-btn.sm.grip', {
      type: 'button', 'aria-label': `Move action ${i + 1}. Up and down arrow keys, Enter for more, or drag.`, 'aria-haspopup': 'menu',
      onpointerdown: () => { card.draggable = true; },
      onclick: () => moveMenu(grip, st, i, list, depth, owner),
      onkeydown: e => {
        const d = e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 1 : 0;
        if (!d) return;
        e.preventDefault();
        const j = i + d;
        if (j < 0 || j >= list.length) return;
        [list[i], list[j]] = [list[j], list[i]];
        paintSteps(st); changed();
      },
    }, ico('grip', 14));
    const del = h('button.icon-btn.sm.danger', {
      type: 'button', 'aria-label': `Remove action ${i + 1}`, title: 'Remove this action',
      onclick: () => removeStep(st, i, list, depth, () => (stepsHost.querySelector('.step-main') || addBtn).focus()),
    }, ico('trash', 14));
    // Run: the pill dry, up to and including this step
    const go = h('button.icon-btn.sm.st-go', { type: 'button', 'aria-label': 'Run up to this action', title: 'Run up to here', disabled: !!(TRY.busy || TRY.ask),
      onclick: () => runTo(st) }, ico('play', 14));
    /* nothing scrolls away from under the pointer: the first real move over the card's face reveals, once per visit (a
       wheel scroll moves nothing, and over a grip, Run or remove it's aiming at that one); a pointer that came in near an
       edge held some back, which its next moves bring in; not a button it presses (a press focuses it, and a drag starts
       there); keyboard focus reveals once the cards stop gliding and focus has scrolled */
    let shown = false;
    const head = h('div.step-head', {
      onfocusin: e => { if (e.target.matches(':focus-visible')) settled().then(() => requestAnimationFrame(() => { if (head.isConnected) reveal(head); })); },
      onpointermove: e => { if (shown || !(e.movementX || e.movementY) || e.target.closest('.grip, .st-go, .icon-btn.danger')) return; shown = reveal(head, e) !== false; },
      onpointerleave: () => { shown = false; } }, grip, main, go, del);
    card.append(gap(gapAdd(() => list, i, 'Add an action here'), list[i - 1]), head);
    if (hasLanes(st, depth)) {
      const lanePrior = [...prior, ...list.slice(0, i), { type: st.type, mode: st.mode, ...(isDecide(st) ? { questions: st.questions } : {}), src: st }];   // a copy without lanes; src names the step
      // the card's line forks to each lane, its name a label on the wire; the lanes that carry on meet again at a dot
      const lanes = LANES.map(([side, key]) => {
        const label = laneLabel(st, side), steps = st[key] || [];
        const into = () => st[key] || (st[key] = []);
        const lh = h('div.lane-h', h('span.lane-l', wireName(label)));
        // dropping on a lane's label puts the step at the end of that lane
        lh.addEventListener('dragover', e => {
          if (!canDrop(st[key] || [], depth + 1)) return;
          e.preventDefault(); e.stopPropagation();
          clearDrop(lh); lh.classList.add('over');
        });
        lh.addEventListener('dragleave', e => { if (!lh.contains(e.relatedTarget)) lh.classList.remove('over'); });
        lh.addEventListener('drop', e => {
          if (!drag) return;
          e.preventDefault(); e.stopPropagation();
          const lane = into();
          if (canDrop(lane, depth + 1)) moveTo(lane, lane.length);
        });
        // its last gap runs down to where the lanes meet (its + adds at the lane's end); a lane that ends has none
        let tail = null;
        if (!ends(steps, depth + 1)) {
          const add = gapAdd(into, null, `Add an action ${label.toLowerCase()}`);
          add.classList.add('lane-add');
          tail = gap(add, steps.at(-1));
          tail.classList.add('lane-tail');
        }
        return h('div.lane', { 'data-side': side, 'data-ends': String(!tail) }, lh,
          steps.length ? h('div.steps', stepRows(steps, depth + 1, lanePrior, { st, key, list })) : null, tail);
      });
      // (lanes that all end: the line under them starts at the next +, as nothing reaches it)
      const joins = lanes.some(l => l.dataset.ends === 'false');
      card.classList.toggle('no-join', !joins);
      card.append(h('div.lanes', lanes), joins ? h('div.lane-join') : null);
    }
    paintSum();

    card.addEventListener('dragstart', e => {
      if (!card.draggable || e.target !== card) return;
      drag = { list, i, st }; rowDragging = true; e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', 'step');
      setTimeout(() => card.classList.add('dragging'), 0);
    });
    card.addEventListener('dragend', e => {
      if (e.target !== card) return;
      card.draggable = false; drag = null; rowDragging = false;
      stepsHost.querySelectorAll('.step').forEach(x => x.classList.remove('dragging'));
      clearDrop();
    });
    // before or after this step: by the half of its card the pointer is over (its lanes are other lists)
    const after = e => { const r = head.getBoundingClientRect(); return e.clientY > r.top + r.height / 2; };
    card.addEventListener('dragover', e => {
      if (!canDrop(list, depth)) return;
      e.preventDefault(); e.stopPropagation();
      clearDrop(card);
      card.classList.toggle('drop-after', after(e)); card.classList.toggle('drop-before', !after(e));
    });
    card.addEventListener('dragleave', e => { if (!card.contains(e.relatedTarget)) card.classList.remove('drop-before', 'drop-after'); });
    card.addEventListener('drop', e => {
      if (!drag) return;
      e.preventDefault(); e.stopPropagation();
      if (!canDrop(list, depth)) { drag = null; return; }
      moveTo(list, i + (after(e) ? 1 : 0));
    });
    return card;
  }

  /* A card's Run: the inspector opens on the step and the pill runs dry up to it. A pill that asks for what you type
     asks for it first in the real prompt bar (askBar): what's sent runs it; a cancel puts focus back on Run. */
  function runTo(st) {
    if (TRY.busy || TRY.ask) return;
    const go = prompt => { pick(st); const m = cardOf.get(st); if (m) $('.step-main', m).focus({ preventScroll: true }); runTry(p, st, prompt); };
    if (!usesPrompt(p)) { go(); return; }
    askBar(p, text => { if (TRY.pill === p.id && insp.isConnected) go(text); },
      () => { const c = cardOf.get(st), b = c && $('.st-go', c); if (b && b.isConnected) b.focus({ preventScroll: true }); });
  }

  /* Picking a card: its fields in the inspector */
  function pick(st) {
    const was = adding ? undefined : sel;
    sel = st || null;
    S.sel.path = sel ? stepPath(p.steps, sel) : null;
    if (adding) { adding = null; paintAdding(); }
    paintPicked(); paintInsp(); editorHooks.bar();
    // another card: the inspector's content comes in from 6 px right
    if (sel !== was) [...insp.children].filter(e => e !== runHost).forEach(e =>
      anim(e, [{ opacity: 0, transform: 'translateX(6px)' }, { opacity: 1, transform: 'none' }], { duration: 160, delay: 40, easing: easing('--ease-out'), fill: 'backwards' }));
  }
  function paintPicked() {
    pillBtn.classList.toggle('hot', !sel); pillBtn.classList.toggle('sel', !sel);
    pillBtn.setAttribute('aria-expanded', String(!sel));
    stepsHost.querySelectorAll('.step').forEach(c => { c.dataset.open = 'false'; $('.step-main', c).setAttribute('aria-expanded', 'false'); });
    const c = sel && cardOf.get(sel);
    if (c) { c.dataset.open = 'true'; $('.step-main', c).setAttribute('aria-expanded', 'true'); }
  }

  /* Try it's lines by the step they came from (TRY.res.of: step -> lines), so a step keeps its lines when it moves;
     null before a run, or from a Rondell without paths */
  const runLines = () => (TRY.res && TRY.res.of) || null;
  /* The last step that ran (where the result came from, or where it broke off), while it's still in the pill */
  const lastRun = () => { const st = TRY.res && TRY.res.last; return st && flatSteps(p.steps).includes(st) ? st : null; };
  const secs = ms => `${(ms / 1000).toFixed(1)} s`;
  /* Each card says how its step went in the last run: ✓ and its time (a check: its answer), ✗, or Skipped. A step
     added since (or brought back by Undo) says nothing. */
  function paintRuns() {
    const m = runLines(), fresh = TRY.fresh, busy = TRY.busy && TRY.busy.pill === p.id ? TRY.busy : null;
    TRY.fresh = false;
    paintOuts();
    stepsHost.querySelectorAll('.st-go').forEach(b => { b.disabled = !!(TRY.busy || TRY.ask); });
    clearInterval(tryTick);
    let k = 0;
    for (const st of flatSteps(p.steps)) {
      const c = cardOf.get(st), el = c && $('.st-run', c);
      if (!el) continue;
      // running: the step it runs up to says so and counts the seconds
      if (busy && busy.to === st) {
        c.dataset.run = 'busy'; el.removeAttribute('title');
        const t0 = busy.t0, tick = () => { if (!el.isConnected) { clearInterval(tryTick); return; } setKids(el, `Running ${secs(Date.now() - t0)}`); };
        tick(); tryTick = setInterval(tick, 100);
        continue;
      }
      const lines = m && m.get(st);
      // a step after the one it ran up to wasn't meant to run: it says nothing
      if (!lines && !(m && TRY.res.ran.has(st) && !TRY.res.past.has(st))) { delete c.dataset.run; setKids(el); el.removeAttribute('title'); continue; }
      // a run that just ended lands on the cards top to bottom, 70 ms apart
      const delay = fresh ? 70 * k++ : 0;
      if (!lines) {
        c.dataset.run = 'skip'; setKids(el, 'Skipped'); el.title = 'Not reached in the last run';
        if (fresh) anim($('.step-head', c), [{ opacity: 1 }, { opacity: .45 }], { duration: 240, delay, easing: easing('--ease-out'), fill: 'backwards' });
        continue;
      }
      const bad = lines.some(t => t.ok === false), ms = lines.reduce((a, t) => a + (t.ms || 0), 0);
      const text = lines.map(t => String(t.text || '')).filter(Boolean).join(' · ');
      c.dataset.run = bad ? 'bad' : 'ok';
      el.title = text;
      // a step that decides says what it decided, its first line up to the why ("Yes", "Not sure", Ask me's "Took English");
      // Find on screen says how it went ("Found · Confidence 85%")
      // (an error's "Jev: " / "If text: " prefix dropped first)
      // (an Ask AI with one question as Ask Jev or Find on screen did; with more, its time)
      const first = lines.map(t => String(t.text || '')).find(Boolean) || '', plain = s => s.replace(/^(Jev|If text): /, '');
      const one = isDecide(st) && st.questions.length === 1 ? st.questions[0].kind : '';
      const said = !text ? '' : st.type === 'find' || one === 'find' ? plain(text) : one ? plain(first).split(', ')[0]
        : !LANE_STEPS.includes(st.type) || st.type === 'ai' ? '' : plain(first).split(', ')[0];
      setKids(el, ico(bad ? 'alert' : 'check', 13), said ? h('span', trunc(said, 22)) : ms ? secs(ms) : null);
      if (!fresh) continue;
      anim(el, [{ opacity: 0, transform: 'scale(.6)' }, { opacity: 1, transform: 'none' }], { duration: 510, delay, easing: easing('--spring'), fill: 'backwards' });
      if (bad) anim($('.step-head', c), [{ transform: 'none' }, { transform: 'translateX(-4px)' }, { transform: 'translateX(4px)' }, { transform: 'translateX(-3px)' }, { transform: 'translateX(2px)' }, { transform: 'none' }],
        { duration: 400, delay: delay + 80, easing: 'ease-in-out' });
    }
    paintStale();
  }
  /* A step changed since the last run: its card's status dims and its Last run says it's from before (on every change) */
  function paintStale() {
    const m = runLines(), old = st => !!(m && m.get(st)) && staleRun(st);
    for (const st of flatSteps(p.steps)) { const c = cardOf.get(st); if (c) c.classList.toggle('stale', old(st)); }
    if (sel && !adding && runOld !== old(sel)) paintRun();
  }

  /* The inspector: the picked card's fields, then how it went in the last run (its own host: a run that ends repaints
     only that, so a field being typed in keeps its focus) */
  const insp = h('aside.insp#edInsp', { 'aria-label': 'Picked action' });
  const runHost = h('div.ins-run', { role: 'status', 'aria-live': 'polite' });
  /* One pane for every step (docs/pill-editor.md): its name and what it does, its lead fields (a mode, the model), Takes
     (what it lacks, the data it reads by itself, its input fields), its other fields, More options (collapsed), then Gives (its
     fields with the last Try it's values, right above Last run). Takes' fields are built here once, so one being typed in keeps its focus while
     paintIO repaints the rest. */
  /* A row (a control beside its label) joins its neighbours in one group (.g-row); CSS can't tell, :has doesn't nest */
  const ROWS = ':is(.field:has(> .dd, > .switch, > .switch-row, > .btn, > .chip, > .pc-seg, > input[type=number], > .num-f), .switch-row, .flags)';
  const IN_ROWS = ':is(.in-row, .field:has(> .dd, > input))';
  const markRows = (host, sel) => { for (const e of host.children) e.classList.toggle('g-row', e.matches(sel)); };
  function paintInsp() {
    insp.classList.toggle('shelf', !!adding);
    insp.setAttribute('aria-label', adding ? 'Add an action' : 'Picked action');
    if (adding) setKids(insp, ...stepPicker());
    else if (!sel) {
      paintColor(); paintIcon();   // a step's model may have changed the auto colour and icon meanwhile
      setKids(insp, ...pillFields, runHost);
    } else {
      const T = STEPS[sel.type] || { title: sel.type, icon: 'blank', fields: () => [] }, api = apiOf.get(sel) || stepApi(sel, 0, [], []);
      const fields = T.fields(sel, api).filter(Boolean), isLead = (f, i) => i < (T.lead || 0) || (f.dataset && f.dataset.sec === 'lead');
      const lead = fields.filter(isLead), rest = fields.filter((f, i) => !isLead(f, i));
      const ins = rest.filter(f => f.dataset && f.dataset.sec === 'takes'), more = T.more ? T.more(sel, api).filter(Boolean) : [];
      setKids(takesIn, ins);
      const body = h('div.step-body', lead, takesEl, rest.filter(f => !ins.includes(f)), more.length ? moreOpts(sel.type, more) : null, givesEl);
      const about = T.about ? T.about(sel) : T.desc;
      setKids(insp, h('div.ins-head', h('b', T.title.replace(/…$/, '')), about ? h('p.ins-desc', about) : null), body, runHost);
      markRows(body, ROWS);
      paintIO();
      // a problem in a field under More options opens it (only this once, not remembered)
      const mb = $('.more-b', body);
      if (mb && mb.classList.contains('need')) mb.set(true, false);
    }
    paintRun();
  }
  /* More options: a ghost button that opens the fields under it (open stays open for that kind of step while Settings is
     open); closed over a problem's notice it carries the warning glyph */
  function moreOpts(type, items) {
    const mark = () => btn.classList.toggle('need', btn.getAttribute('aria-expanded') !== 'true' && items.some(x => x.querySelector('.df-need:not([hidden])')));
    const set = (o, keep = true) => {
      btn.setAttribute('aria-expanded', String(o)); items.forEach(x => { x.hidden = !o; });
      if (keep) { if (o) MORE_OPEN.add(type); else MORE_OPEN.delete(type); }
      mark();
    };
    const btn = h('button.btn.ghost.sm.more-b', { type: 'button', onclick: () => set(btn.getAttribute('aria-expanded') !== 'true') }, h('span', 'More options'),
      h('span.more-w', { role: 'img', 'aria-label': 'Something to fill in' }, ico('alert', 14)), ico('chevdown', 14));
    Object.assign(btn, { set, mark });
    set(MORE_OPEN.has(type));
    return [btn, ...items];
  }

  /* Takes (right under the lead fields): a row for each datum it reads by itself (where it comes from as a token, the value
     it got in the last run in grey), then its input fields. What the step lacks is a warn mark after the label of the field
     it is about (a button under the field puts the step it needs before it, or adds a key), else after Takes' heading. Gives
     (last in the body, after the settings): a row for each field, its last value (before a run: its unit); a picture is
     shown big. */
  // a step's problems' warn marks (helpTip's, .df-need): one per field, made the first time it has one and kept with it, so a
  // repaint only says (sayTip) and never moves a mark or the field being typed in; Takes' own after its heading
  const needTip = () => { const t = helpTip('', false, 'Problem'); t[0].classList.add('df-need'); t[0].tip = t; return t; };
  const looseTip = needTip();
  const takesEl = h('div.df'), takesHead = h('div.df-hd', h('div.ins-rh', h('span.lbl', 'Takes'), looseTip)), takesRows = h('div.df-rows'), takesIn = h('div.df-in'), takesPic = h('div.df-zoom'), givesEl = h('div.df.df-gives');
  takesEl.append(takesHead, takesRows, takesIn, takesPic);
  function paintIO() {
    const st = sel;
    if (!st || adding) return;
    // every problem a warn mark at its field (the card shows only a glyph), one with no field at Takes' heading; the first
    // with a step to add gets its button under that field, a key not saved yet Add key
    const T = STEPS[st.type] || {}, ps = stepProblems(st), top = ps.find(x => NEED_ADD[x.need]);
    if (T.paint) T.paint(st, insp);
    for (const n of insp.querySelectorAll('.df-fix')) n.remove();
    const says = new Map(), loose = [], fixes = [];
    for (const x of ps) {
      const fix = x === top ? h('button.btn.ghost.sm.df-add', { type: 'button', onclick: () => addNeeded(st, top.need) }, ico('plus', 13), `Add ${top.need}`)
        : x.key ? h('button.btn.ghost.sm', { type: 'button', onclick: () => addNamedKey(x.key, st.url) }, ico('key', 14), 'Add key') : null;
      const at = x.field && $(`.step-body [data-f="${CSS.escape(x.field)}"]`, insp), f = at && (at.closest('.field, .in-row') || at);
      if (!f) { loose.push(x.msg); if (fix) fixes.push(fix); continue; }
      // after the field's label (no label: right after the control), its fix under the field
      if (!f.needTip) {
        f.needTip = needTip();
        const l = $(':scope > label, :scope > .in-l', f);
        if (l) l.after(...f.needTip); else at.after(...f.needTip);
      }
      says.set(f.needTip, [...(says.get(f.needTip) || []), x.msg]);
      if (fix) f.append(h('div.df-fix', fix));
    }
    for (const m of insp.querySelectorAll('.df-need')) if (m.tip !== looseTip) sayTip(m.tip, (says.get(m.tip) || []).join('. '));
    sayTip(looseTip, loose.join('. '));
    const mb = $('.more-b', insp);
    if (mb && mb.mark) mb.mark();
    const own = (T.takes ? T.takes(st) : []).filter(t => !t.hidden).map(t => ({ t, r: resolveAt(st, t.use, t.want || 'text') })).filter(x => !(x.t.optional && x.r.state !== 'ok'));
    const any = own.length || takesIn.children.length;
    takesEl.hidden = !any && !loose.length;
    takesHead.append(...fixes.map(b => h('div.df-fix', b)));
    setKids(takesRows, own.map(({ t, r }) => {
      const ok = r.state === 'ok', tok = dataTok({ name: r.name, icon: r.icon, n: r.n, val: r.val, bad: ok ? '' : r.msg, tag: ok && r.step ? 'button' : 'span' });
      if (ok) { tok.dk = r.dk; if (r.step) { tok.title = `Show ${stepTitle(r.step)}`; tok.addEventListener('click', () => pick(r.step)); } }
      return h('div.df-row', h('span.df-l', t.label), tok);
    }));
    markRows(takesIn, IN_ROWS);
    for (const r of takesIn.querySelectorAll('.in-row')) if (r.repaint) r.repaint();   // (a question's Name row is a plain one)
    for (const ed of takesIn.querySelectorAll('.tpl-edit')) if (!ed.contains(document.activeElement) && ed.repaint) ed.repaint();
    for (const f of document.querySelectorAll('.insp .num-f')) f.repaint();   // a number from data: its last value
    if (st.type === 'ai') for (const e of insp.querySelectorAll('.ai-talk')) e.hidden = aiMade(st).length > 0;
    setKids(takesPic, T.zoom ? T.zoom(st) : null);   // Click: where it clicks, after a run
    paintGives(st);
  }
  function paintGives(st) {
    // a value's parts (a spot's, a window's) are picked where they are used, not listed
    const g = givesOf(st).filter(x => !x.part), f = (tryOut(st) || {}).fields, fp = findQ(st) && foundPic(st);
    givesEl.hidden = !g.length;
    const row = x => {
      // its one name (its own, as chips and tokens show it; else its label in its step's pane), no kind word; a percent's value
      // carries its % (fmtVal), so only a pixel or picture unit is said
      const v = f ? fmtVal(x, f[x.key]) : '', u = x.unit && x.unit !== 'pct' ? UNIT[x.unit] : '';
      const el = h('div.gv-row', { 'data-k': dataName(st, x), title: dataName(st, x) }, dIco(x.icon || DKIND[x.kind][1], 13), h('span.gv-l', x.name || x.label),
        f ? h('span.gv-v', v || '—', v && u ? h('span.gv-u', ' ' + u) : null) : u ? h('span.gv-k', u) : null);
      el.dk = { step: st, key: x.key };
      return el;
    };
    // a picture after its row (the Screenshot's, a placeholder before a run); Find on screen's box over the picture it looked in;
    // Try it never generates, so a model's picture has neither
    setKids(givesEl, g.length ? [h('div.ins-rh', h('span.lbl', 'Gives')), fp ? h('div.df-pic.big', dthumb(fp.pic, fp.box, true)) : null, g.map(x => (x.kind === 'picture' && st.type !== 'ai' && st.type !== 'convert'
      ? [row(x), f && f[x.key] ? h('div.df-pic.big', dthumb(f[x.key], null, true)) : h('div.dpvw.empty', { 'aria-hidden': 'true' }, ico('screenshot', 20))] : row(x)))] : null);
  }

  /* Hovering (or focusing) a data token, chip or field lights the step that gave it (src) and every step that reads it (use),
     and the tokens of the same data; the rest steps back. el: the element under the pointer, its .dk = {step, key} (key '*':
     anything the step gives) */
  let litEl = null;
  const sameDatum = (a, b) => !!a && !!b && a.step === b.step && (a.key === b.key || (!!a.step && (a.key === '*' || b.key === '*')));
  function lit(el) {
    if (el === litEl || !pillHost) return;   // (no host: the page was just replaced, its focused field's blur lands here)
    litEl = el;
    pillHost.classList.toggle('hl', !!el);
    for (const c of pillHost.querySelectorAll('.src, .use')) c.classList.remove('src', 'use');
    for (const t of pillHost.querySelectorAll('[data-k]')) t.classList.toggle('hi', !!el && sameDatum(t.dk, el.dk));
    if (!el) return;
    const mark = (c, k) => { if (c) c.classList.add(k); };
    mark(el.dk.step ? cardOf.get(el.dk.step) : startCard, 'src');
    for (const st of flatSteps(p.steps)) if (readsOf(st).some(t => { const r = resolveAt(st, t.use, t.want); return r.state === 'ok' && sameDatum(r.dk, el.dk); })) mark(cardOf.get(st), 'use');
  }
  const litUnder = e => { const t = e.target.closest && e.target.closest('[data-k]'); return t && t.dk ? t : null; };
  pillHost.addEventListener('mouseover', e => lit(litUnder(e)));
  pillHost.addEventListener('mouseleave', () => lit(null));
  pillHost.addEventListener('focusin', e => lit(litUnder(e)));
  pillHost.addEventListener('focusout', () => lit(null));
  let runOld = false;   // the Last run on screen says it's from before a change
  function paintRun() {
    const r = TRY.res;
    runOld = false;
    runHost.hidden = !r;
    if (!r) { setKids(runHost); return; }
    const err = r.error ? h('p.pat-hint.bad', { role: 'alert' }, ico('alert', 14), String(r.error)) : null;
    if (!sel) {
      setKids(runHost, h('div.ins-rh', h('span.lbl', 'Last run')), err, traceList(r.trace || []), resultField(r));
      return;
    }
    const m = runLines(), lines = m && m.get(sel), last = lastRun() === sel;
    // the run's error shows where it ended, on the step it ran to and on any step it didn't reach
    const errHere = sel === r.to || (!lines && r.ran.has(sel));
    // changed since: its lines are from before, dimmed
    const own = lines && traceList(lines, true);
    runOld = !!own && staleRun(sel);
    if (runOld) own.classList.add('old');
    setKids(runHost, h('div.ins-rh', h('span.lbl', 'Last run'), lines && lines.some(t => t.ms) ? h('span.hint', secs(lines.reduce((a, t) => a + (t.ms || 0), 0))) : null),
      runOld ? h('p.hint', 'From before your last change') : null,
      m && !lines ? h('p.hint', r.ran.has(sel) ? 'Not reached in the last run' : 'Added since the last run') : null,
      lines ? own : !m ? traceList(r.trace || []) : null,
      last || !m ? [err, resultField(r)] : errHere ? err : null);
  }
  // own: a step's own lines, timed once in the heading; the pill's whole trace times each line
  // an Ask AI's note for several questions is one line per answer under its "Answered 3 questions" (split at \n); a
  // question that failed says so in its line ("Ask AI: …", "Kind · Jev: …")
  const traceList = (lines, own) => (lines.length ? h('ol.try-trace', lines.flatMap(t => String(t.text || t.step || '').split('\n').map((text, k) => ({ ...t, text, ...(k ? { ms: 0, ok: /^Ask AI\b|· (Jev|Ask AI)\b/.test(text) ? false : t.ok } : {}) })))
    .map(t => h('li' + (t.ok === false ? '.bad' : ''),
      h('span.tt-i.sdot' + (t.ok === false ? '.bad' : '.ok'), { role: 'img', 'aria-label': t.ok === false ? 'Failed' : 'Done' }), h('span.tt-t', t.text), t.ms && !own ? h('span.tt-ms', secs(t.ms)) : null))) : null);
  const resultField = r => (r && r.result ? h('div.field.ins-result', h('label', 'Result'), h('div.try-out', String(r.result)),
    h('button.btn.ghost.sm', { type: 'button', onclick: e => { copyText(String(r.result)); copyDone(e.currentTarget); } }, h('span.swap', ico('copy', 13), ico('check', 13)), h('span.lbl', 'Copy'))) : null);

  // a run's result can turn a take into a warning (Render element couldn't read its text as a box): sentences and Takes follow it
  tryPaint = () => {
    if (!insp.isConnected) return;
    for (const st of flatSteps(p.steps)) { const f = sumOf.get(st); if (f) f(); }
    paintRuns(); paintRun();
    if (sel && !adding) paintIO();
  };
  // the card lines again (an app's name came from Rondell: appPick)
  editorHooks.sums = () => { for (const st of flatSteps(p.steps)) { const f = sumOf.get(st); if (f) f(); } };
  editorHooks.stale = paintStale;
  // what the models make came (modelMakes): what steps give and lack follows, the fields being typed in stay (T18)
  editorHooks.makes = () => { editorHooks.sums(); paintOuts(); if (sel && !adding) paintIO(); };

  setKids(pillHost,
    top,
    startCard,
    h('div.ed-main',
      canvas = h('div.ed-canvas', h('div.ed-steps', pillBtn, stepsHost, endGap)),
      undoButton(), saveBar()),
    h('div.ag-wrap', agentHost = h('div.agent.ed-agent')),
    insp);
  previewPaint();
  renderSteps();
  // a flow wider than the canvas opens on its main column (centred in .ed-steps), not on its left lane
  if (canvas.scrollWidth > canvas.clientWidth) canvas.scrollLeft = (canvas.scrollWidth - canvas.clientWidth) / 2;
  paintInsp();
  editorHooks.bar();
  paintAgent();
}

/* Run on a step: Rondell runs the pill dry up to it (what asks a model for text, tests, reads or takes a screenshot runs
   for real: docs/steps.md "Try it"; making media, pasting, opening, saving… only described; the clipboard stands in for the
   selection) and answers with a trace, a line per step with its path (docs/pill-editor.md). prompt: what the prompt bar sent, for a pill that asks for it. */
const TRY = { seq: 0, busy: null, ask: null, res: null, pill: '', fresh: false };
// {pill, paths}: agentOpenDraft's draft; the editor's next card paint lands it (landCards) and clears it
let landSteps = null;
let tryTick = 0;
let tryPaint = null;
function runTry(p, st, prompt) {
  if (TRY.busy) return;
  const id = 'try' + (++TRY.seq), upTo = st ? stepPath(p.steps, st) : null;
  // the steps as they are now, by their paths: the reply's lines go to these steps even if they move meanwhile
  const at = new Map(flatSteps(p.steps).map(s => [JSON.stringify(stepPath(p.steps, s)), s]));
  // what isn't meant to run: the steps after the one it runs up to, its lanes, and the lanes off its path
  const before = q => { for (let i = 0; i < Math.min(q.length, upTo.length); i++) if (q[i] !== upTo[i]) return typeof q[i] === 'number' && q[i] < upTo[i]; return q.length <= upTo.length; };
  const past = new WeakSet(upTo ? [...at.entries()].filter(([q]) => !before(JSON.parse(q))).map(([, s]) => s) : []);
  // each step's settings as sent, by its path: a step changed after this says its lines are from before (staleRun)
  const sent = new Map([...at.entries()].map(([q, s]) => [q, stepSnap(s)]));
  TRY.busy = { id, at, sent, past, pill: p.id, to: st || null, t0: Date.now(),
    timer: setTimeout(() => { if (TRY.busy && TRY.busy.id === id) tryDone({ id, trace: [], result: '', error: 'No answer from Rondell. Is it running?' }); }, 130000) };
  TRY.res = null;
  if (tryPaint) tryPaint();
  const pill = clone(p);
  pill.steps = normSteps(pill.steps);
  host.post({ op: 'pillTry', id, pill, ...(upTo ? { upTo } : {}), ...(prompt != null ? { prompt } : {}) });
}
function tryDone(m) {
  if (!TRY.busy || m.id !== TRY.busy.id) return;
  const { at, sent, past, to, timer, pill } = TRY.busy;
  clearTimeout(timer);
  TRY.busy = null;
  if (pill !== TRY.pill) { if (tryPaint) tryPaint(); return; }   // for a pill that isn't open now
  const trace = m.trace || [], of = new WeakMap();
  let last = null;
  for (const t of trace) {
    const st = Array.isArray(t.path) && at.get(JSON.stringify(t.path));
    if (!st) continue;
    if (!of.has(st)) of.set(st, []);
    of.get(st).push(t);
    last = st;
  }
  const was = new WeakMap([...at.entries()].map(([q, s]) => [s, sent.get(q)]));
  TRY.res = { trace, result: m.result || '', error: m.error || '', of: last ? of : null, last, ran: new WeakSet(at.values()), past, to, was };
  TRY.fresh = true;   // paintRuns lands it on the cards one after another
  if (tryPaint) tryPaint();
}
// a step's own settings, without its lanes (a lane step's change is its own)
const stepSnap = s => JSON.stringify({ ...s, yesSteps: undefined, noSteps: undefined });
// the step's settings changed since the last run sent it: its lines are from before that change
const staleRun = st => { const w = TRY.res && TRY.res.was && TRY.res.was.get(st); return w != null && w !== stepSnap(st); };
/* What you type, for a Run: Rondell opens its prompt bar (op promptBar) and answers once, promptBarSent {text} or
   promptBarCancelled; no answer in 5 min counts as cancelled. One at a time; the Run buttons are off meanwhile. */
function askBar(p, sent, cancelled) {
  const id = 'bar' + (++TRY.seq);
  TRY.ask = { id, sent, cancelled, timer: setTimeout(() => barDone({ op: 'promptBarCancelled', id }), 300000) };
  if (tryPaint) tryPaint();
  host.post({ op: 'promptBar', id, hint: p.hint || '', label: p.label || '' });
}
function barDone(m) {
  const a = TRY.ask;
  if (!a || m.id !== a.id) return;
  clearTimeout(a.timer);
  TRY.ask = null;
  if (tryPaint) tryPaint();
  if (m.op === 'promptBarSent') a.sent(String(m.text ?? '')); else a.cancelled();
}
/* ---------- The icon picker: Auto, None, the providers' logos, the libraries (Iconoir, Lucide, Tabler, Brands) with search, and your own icons ---------- */
const ICON_PAGE = 240;
const ICON_POPULAR = 'play pause skip-prev skip-next sound-high sound-low sound-off music-double-note music-note playlist podcast headset microphone video-camera media-video camera media-image movie download upload share-android attachment link globe internet open-new-window search zoom-in translate text-box edit-pencil type page page-plus empty-page folder archive package paste-clipboard copy scissor floppy-disk trash bookmark star heart triangle-flag label bell calendar clock timer alarm mail send message message-text chat-bubble multi-bubble phone at-sign hashtag code terminal terminal-tag app-window key-command cursor-pointer settings sparks magic-wand flash light-bulb brain book open-book graduation-cap journal-page rss-feed cart shopping-bag shop credit-card wallet dollar calculator stats-up-square table view-grid database server cpu map-pin map navigator compass home user group lock lock-slash key fingerprint shield eye eye-closed sun-light half-moon cloud snow-flake fire-flame leaf coffee-cup check double-check check-circle xmark xmark-circle plus minus help-circle info-circle warning-triangle arrow-right arrow-left arrow-up arrow-down refresh restart undo more-horiz list task-list check-square quote page-edit notes design-nib erase palette design-pencil printer computer smartphone-device laptop wifi bluetooth battery-full system-shut gamepad puzzle trophy gift emoji thumbs-up suitcase car airplane train bicycle gym pharmacy-cross-circle healthcare cutlery pizza-slice glass-half rhombus git-fork filter crown rocket'.split(' ');
// (Brands with no search: these first, then the rest by name; Lucide and Tabler start by name)
const BRANDS_POPULAR = 'github gitlab google gmail googlechrome googledrive googlemaps googletranslate youtube spotify applemusic soundcloud discord telegram whatsapp signal messenger zoom notion obsidian figma trello asana jira confluence linear dropbox wikipedia reddit x instagram facebook tiktok pinterest twitch steam epicgames netflix ebay paypal stripe apple linux ubuntu firefoxbrowser brave opera duckduckgo stackoverflow npm python typescript docker anthropic claude googlegemini perplexity deepl grammarly evernote todoist'.split(' ');
/* color: the icon's colour {get, set, dot} (colorSeg), set at once, the tiles shown in it */
function openIconPicker(cur, onPick, color) {
  // the library shown first is the current icon's
  let tab = cur && cur.startsWith('file:') ? 'mine' : 'library', q = '', lib = (ICON_PREFIXED.exec(cur) || [])[1] || 'iconoir';
  const grid = h('div.ic-grid', { role: 'listbox', 'aria-label': 'Icons' });
  const more = h('p.hint.ic-more');
  const tile = (value, content, label, extra) => h('button.ic-tile' + (value === cur ? '.on' : ''), { type: 'button', role: 'option', 'aria-selected': String(value === cur), title: label, 'aria-label': label,
    onclick: () => { dlg.close(); onPick(value); } }, content, extra);
  const search = h('input', { type: 'search', 'aria-label': 'Search icons', autocomplete: 'off',
    oninput: () => { q = search.value.trim().toLowerCase(); paint(); } });
  const file = h('input', { type: 'file', accept: 'image/*,.svg,.ico', hidden: true, onchange: () => { if (file.files[0]) uploadIcon(file.files[0], v => { if (v) { dlg.close(); onPick(v); } else paint(); }); file.value = ''; } });
  const tabs = segmented({ label: 'Icons', value: tab, cls: 'ic-tabs', options: [{ value: 'library', label: 'Library' }, { value: 'mine', label: 'Your icons' }], onChange: v => { tab = v; paint(); } });
  const libs = segmented({ label: 'Icon library', value: lib, cls: 'ic-libs', options: [{ value: 'iconoir', label: 'Iconoir' }, ...Object.keys(ICON_LIBS).map(k => ({ value: k, label: ICON_LIBS[k].name }))],
    onChange: v => { lib = v; paint(); } });
  const quick = h('div.ic-quick', tile('auto', h('span.ic-word', 'Auto'), 'Auto: from the pill’s actions'), tile('', h('span.ic-word', 'None'), 'No icon'),
    ...Object.keys(LOGO_NAMES).map(k => tile(k, logo(k, 22), LOGO_NAMES[k])));
  const tint = () => { if (color) for (const s of [...quick.querySelectorAll('svg.lic, svg.logo'), ...grid.querySelectorAll('svg.lic, svg.logo')]) tintIcon(s, color.get()); };
  const colorId = nid('icc');
  const colorRow = color && h('div.ic-color', h('span.pp-l', { id: colorId }, 'Colour'),
    colorSeg({ labelledby: colorId, name: 'Auto', label: 'Auto colour', dot: color.dot, get: color.get, set: v => { color.set(v); tint(); } }));
  function paint() {
    search.parentNode.hidden = libs.hidden = tab !== 'library';
    grid.style.minHeight = '';
    if (tab === 'mine') {
      setKids(grid, S.userIcons.map(u => {
        const del = h('span.icon-btn.round.ic-del', { role: 'button', tabindex: '-1', title: 'Delete this icon', 'aria-label': 'Delete this icon',
          onclick: e => { e.stopPropagation(); deleteIcon(u.icon, paint, e.currentTarget.closest('.ic-tile')); } }, ico('close', 12));
        return tile(u.icon, h('img.uicon', { src: u.url, width: 28, height: 28, alt: '' }), 'Your icon', del);
      }), h('button.ic-tile.ic-up', { type: 'button', onclick: () => file.click(), title: 'Upload an image (PNG, JPG, SVG, ICO). It’s scaled to fit 96 × 96 and saved in Rondell’s Icons folder' }, ico('upload', 20), h('small', 'Upload')));
      setKids(more);
      return;
    }
    // another library's file loads on its first visit; one that fails to load is an empty library
    const set = lib === 'iconoir' ? LIB : window[ICON_LIBS[lib].key], pre = lib === 'iconoir' ? '' : lib + ':';
    if (!set) {
      // empty at the height it had until the file lands
      const was = lib;
      grid.style.minHeight = grid.offsetHeight + 'px';
      setKids(grid);
      setKids(more);
      search.placeholder = 'Search icons';
      loadIconLib(lib).then(s => { if (lib !== was || tab !== 'library' || !grid.isConnected) return; if (s) paint(); else { grid.style.minHeight = ''; setKids(more, 'No icon like that.'); } });
      return;
    }
    const names = Object.keys(set), pop = lib === 'brand' ? BRANDS_POPULAR.filter(n => set[n]) : [];
    search.placeholder = `Search ${names.length} icons`;
    // no search: Iconoir's everyday ones, Brands' best known then the rest; a search looks through names and their words (old Lucide names too)
    const all = q ? names.filter(n => n.includes(q) || set[n][1].includes(q)) : lib === 'iconoir' ? ICON_POPULAR.filter(n => LIB[n]) : [...pop, ...names.filter(n => !pop.includes(n))];
    setKids(grid, all.slice(0, ICON_PAGE).map(n => tile(pre + n, libIcon(pre + n, 22), n.replace(/-/g, ' '))));
    tint();
    setKids(more, !q ? '' : all.length > ICON_PAGE ? `${ICON_PAGE} of ${all.length}. Search for more of a name.` : all.length ? '' : 'No icon like that.');
  }
  const dlg = openModal({ title: 'Choose an icon', wide: true, at: document.activeElement, body: [quick, h('div.ic-bar', tabs, libs, h('div.search', ico('search', 15), search)), grid, more, file], actions: [{ label: 'Cancel', kind: 'ghost' }],
    left: colorRow, onClose: () => refocus('.ic-pick') });   // (a colour repaints the Icon row behind it)
  paint();
  tint();
  setTimeout(() => (tab === 'library' ? search : grid).focus(), 40);
}
/* An image file (SVG included) scaled to fit size × size on a canvas: centred on a square one (pad: a pill's icon) or one of
   its own shape (a picture in an Ask AI question); done(null) when it can't be read */
function fitImage(f, size, pad, done) {
  const url = URL.createObjectURL(f);
  const img = new Image();
  img.onload = () => {
    const k = Math.min(size / (img.naturalWidth || size), size / (img.naturalHeight || size));
    const w = (img.naturalWidth || size) * k, hh = (img.naturalHeight || size) * k, c = document.createElement('canvas');
    c.width = pad ? size : Math.max(1, Math.round(w)); c.height = pad ? size : Math.max(1, Math.round(hh));
    c.getContext('2d').drawImage(img, pad ? (size - w) / 2 : 0, pad ? (size - hh) / 2 : 0, pad ? w : c.width, pad ? hh : c.height);
    URL.revokeObjectURL(url);
    done(c);
  };
  img.onerror = () => { URL.revokeObjectURL(url); toast({ text: 'That image couldn’t be read.', ms: 3000 }); done(null); };
  img.src = url;
}
/* The page scales the image to fit 96 x 96 and sends it as PNG; Rondell saves it in Icons\ */
const iconWaits = new Map();
function uploadIcon(f, done) {
  fitImage(f, 96, true, c => {
    if (!c) { done(''); return; }
    const name = f.name.replace(/\.[^.]+$/, '').replace(/[^A-Za-z0-9_-]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40) || 'icon';
    const id = 'ic' + Date.now();
    iconWaits.set(id, done);
    host.post({ op: 'iconSave', id, name, data: c.toDataURL('image/png').split(',')[1] });
  });
}
function onIconSaved(m) {
  const done = iconWaits.get(m.id) || [...iconWaits.values()][0];
  iconWaits.delete(m.id); if (!m.id) iconWaits.clear();
  if (!m.ok) { toast({ text: m.error ? `Couldn’t save the icon: ${m.error}` : 'Couldn’t save the icon.', ms: 4000 }); if (done) done(''); return; }
  S.userIcons = [...S.userIcons.filter(x => x.icon !== m.icon), { icon: m.icon, url: m.url }];
  if (done) done(m.icon);
}
function deleteIcon(icon, then, at) {
  // (the library's pills too: a library pill's editor opens the picker, and a saved ring's pills lose the file as well)
  const users = [...S.settings.rings, ...S.settings.library.rings].flatMap(g => g.pills).concat(S.settings.library.pills).filter(p => p.icon === icon);
  confirmDialog({ title: 'Delete this icon?', at, danger: true, okLabel: 'Delete',
    text: users.length ? `${users.length === 1 ? `“${pillName(users[0])}” uses it and goes` : `${users.length} pills use it and go`} back to Auto.` : 'The image file is removed from the Icons folder.',
    onOk: () => {
      users.forEach(p => { p.icon = 'auto'; delete p.iconOnly; });
      if (users.length) changed();
      S.userIcons = S.userIcons.filter(x => x.icon !== icon);
      host.post({ op: 'iconDelete', icon });
      then();
    } });
}

/* Undo for a removed step: back at its place, if its pill and list are still there */
function restoreStep(p, list, i, st) {
  if (pillById(p.id) !== p) return;
  if (list !== p.steps && !pillSteps(p).some(s => LANES.some(([, k]) => s[k] === list))) return;
  list.splice(Math.min(i, list.length), 0, st);
  touch(); refreshPills();
  if (S.pillId === p.id && S.page === 'rings') paintRings();
  else if (S.pillId === p.id && S.page === 'shortcuts') renderPage(pageScroll());   // (a library pill's editor)
}
/* Remove a pill. A folder pill takes its sub ring along when that is empty; one with pills asks whether to keep it */
function removePill(p, ask) {
  const sub = ownSub(p), np = sub ? sub.pills.length : 0, name = trunc(pillName(p), 24);
  if (np) openModal({ at: document.activeElement, title: `Remove “${name}”?`, body: h('p', { style: 'color:var(--t2)' }, `Its ring has ${np} pill${np === 1 ? '' : 's'}.`),
    actions: [{ label: 'Cancel', kind: 'ghost' }, { label: 'Keep the ring', onClick: () => deletePill(p.id) }, { label: 'Remove both', kind: 'danger solid', onClick: () => deletePill(p.id, sub) }] });
  else if (ask) confirmDialog({ at: document.activeElement, title: `Remove “${name}”?`, text: sub ? 'It leaves this ring, with its empty ring. Undo brings them back.' : 'It leaves this ring. Undo brings it back.',
    okLabel: 'Remove', danger: true, onOk: () => deletePill(p.id, sub) });
  else deletePill(p.id, sub);
}
function deletePill(id, sub) {
  undoBreak();
  const rg = ringOfPill(id);
  const idx = rg.pills.findIndex(p => p.id === id);
  const p = rg.pills[idx], at = ringOrder(rg).indexOf(p);
  const wasTap = rg.tap === id;
  rg.pills.splice(idx, 1);
  if (wasTap) rg.tap = 'ring';
  const subAt = sub ? S.settings.rings.indexOf(sub) : -1;
  if (sub) S.settings.rings.splice(subAt, 1);
  S.pillId = '';
  touch();
  paintRings();
  const back = () => {
    if (!S.settings.rings.includes(rg) || rg.pills.includes(p)) return;
    // the ring filled up meanwhile: out of it the pill would be out of reach (and a folder pill's ring with it), so
    // nothing changes yet and the Undo waits for room
    if (at >= 0 && !wasTap && !ringRoom(rg)) {
      if (ringFit && ringFit.isConnected) shake(ringFit);
      toast({ text: `The ring is full: make room, then bring back “${trunc(pillName(p), 22)}”`, ms: 10000, action: { label: 'Undo', onClick: back } });
      return;
    }
    if (sub && !S.settings.rings.includes(sub)) S.settings.rings.splice(Math.min(subAt, S.settings.rings.length), 0, sub);
    // back at its place in the ring
    p.slot = '';
    rg.pills.splice(Math.min(idx, rg.pills.length), 0, p);
    if (at >= 0) insertPill(rg, p, at);
    if (wasTap) rg.tap = p.id;
    touch(); if (S.page === 'rings') paintRings();
  };
  toast({ text: `Deleted “${trunc(pillName(p), 22)}”`, action: { label: 'Undo', onClick: back } });
}
function duplicatePill(id) {
  const rg = ringOfPill(id);
  const src = pillById(id);
  const copy = clone(src);
  copy.id = uid();
  delete copy.hotkey;
  delete copy.gesture;
  delete copy.abbrev;
  copy.label = src.label ? trunc(src.label + ' copy', 28) : '';
  // next to its pill in the ring; a full ring: the library keeps the copy instead
  copy.slot = '';
  if (!ringRoom(rg)) { offerLibrary(rg, copy, () => libraryAdd(copy, ': the ring is full')); return; }
  undoBreak();
  rg.pills.push(copy);
  insertPill(rg, copy, src.slot ? ringOrder(rg).indexOf(src) + 1 : Infinity);
  touch();
  openPill(copy.id, true);
}

/* ---------- Undo: the rings and rules as they were before each burst of changes (Ctrl+Z, the editor's Undo), one history
   per place (below) ---------- */
const UNDO = { stack: [], snap: '', open: false, timer: 0, applying: false };
// a saved key's name and host too (a rename rewrites its references in the pills: one Undo for both); never its blob
// (without the builder's draft: no Undo, place or save keeps it before Apply, builder.js agentSansDraft)
// (a library pill's editor also holds that pill, lib: null while it isn't in the library; only then, so a ring's states are as before)
const undoState = () => { const lp = libPlace(); return JSON.stringify({ rings: agentSansDraft(S.settings.rings), rules: S.settings.rules, keys: (S.settings.apiKeys || []).map(e => [e.name, e.host]),
  ...(lp ? { lib: libHeld(lp) } : {}) }); };
// the lib place's pill as it holds it: under the builder's draft its orig (N59)
const libHeld = lp => { const d = AG.open; return d && d.ring === AGENT_LIB && d.id === lp.id ? d.orig : S.settings.library.pills.find(p => p.id === lp.id) || null; };
function undoMark() {
  if (UNDO.applying || !S.ready) return;
  if (!UNDO.open) {
    if (undoState() === UNDO.snap) return;   // a change elsewhere (models, keys…)
    UNDO.stack.push(UNDO.snap);
    if (UNDO.stack.length > 60) UNDO.stack.shift();
    UNDO.open = true;
    paintUndo();
  }
  clearTimeout(UNDO.timer);
  UNDO.timer = setTimeout(() => { UNDO.open = false; UNDO.snap = undoState(); }, 700);
}
/* Adding, moving or removing a pill is an Undo of its own, even right after typing */
function undoBreak() {
  if (!UNDO.open) return;
  clearTimeout(UNDO.timer);
  UNDO.open = false;
  UNDO.snap = undoState();
}
function undoReset() { UNDO.stack = []; UNDO.open = false; clearTimeout(UNDO.timer); UNDO.snap = S.settings ? undoState() : ''; paintUndo(); }
function undo() {
  if (!PLACES.length || !UNDO.stack.length || AG.open) return;   // only in a ring or a pill's editor, and only its own changes; not under a draft
  clearTimeout(UNDO.timer);
  UNDO.open = false;
  const prev = JSON.parse(UNDO.stack.pop());
  UNDO.applying = true;
  S.settings.rings = prev.rings;
  S.settings.rules = prev.rules;
  if ('lib' in prev) libSwap(S.settings.library.pills, libPlace().id, prev.lib);
  // the same keys (none added or removed since): their names and hosts as they were, their values kept
  if (prev.keys && prev.keys.length === S.settings.apiKeys.length) prev.keys.forEach(([name, host], i) => Object.assign(S.settings.apiKeys[i], { name, host }));
  UNDO.snap = undoState();
  touch();
  UNDO.applying = false;
  if (!ringById(S.ringId)) S.ringId = '';
  if (S.pillId && !pillById(S.pillId)) S.pillId = '';
  closePopup(false);
  renderPage(pageScroll());
  paintUndo();
  toast({ text: 'Undone', ms: 1500 });
}
function paintUndo() { if (els.undo) els.undo.hidden = !UNDO.stack.length || !!AG.open; paintSaveBar(); }
/* The editor's Undo (the ring page's, a pill editor's): a round button at the canvas's foot, left, shown while there is
   something to undo here */
function undoButton() {
  els.undo = h('button.icon-btn.fill.undo-b', { type: 'button', 'aria-label': 'Undo', title: 'Undo (Ctrl+Z)', onclick: undo }, libIcon('undo', 16));
  paintUndo();
  return els.undo;
}
/* Discard and Save in the canvas's bottom right corner (the ring page's, a pill editor's), shown while the ring or pill holds changes
   the file hasn't got (PLACES[0].base) and no builder draft is open; they are the Save changes modal's Don't save and Save */
function saveBar() {
  els.saveBar = h('div.save-bar', { role: 'group', 'aria-label': 'Unsaved changes' },
    h('button.btn', { type: 'button', onclick: discardPlaces }, 'Discard'),
    h('button.btn.primary', { type: 'button', onclick: () => { const lp = libPlace(); if (lp) delete lp.fresh; keepPlaces(); paintSaveBar(); } }, 'Save'));
  paintSaveBar();
  return els.saveBar;
}
/* Discard: back to what the file has, one Undo bringing the discarded state back; every place then holds that as saved
   (a pill opened after unsaved ring edits would otherwise ask about them again, and its Don't save restore them) */
function discardPlaces() {
  if (!PLACES.length) return;
  undoBreak();
  const now = undoState();
  if (now !== PLACES[0].base) { UNDO.stack.push(now); if (UNDO.stack.length > 60) UNDO.stack.shift(); }
  const lp = libPlace();
  dropPlaces(0);
  for (const pl of PLACES) pl.base = pl.entry = PLACES[0].base;
  paintUndo();
  if (lp && !PLACES.includes(lp)) refocus('.sc-card:last-child > .sc-add');   // (a new library pill went: Add a pill, as Back)
}
function paintSaveBar() {
  if (els.saveBar) els.saveBar.hidden = !(PLACES.length > 0 && !AG.open && undoState() !== PLACES[0].base);
}

/* ---------- Places: the ring page and a pill's editor in it hold their edits until you leave. Each keeps the rings and
   rules as they were on entering (entry), as last saved (base) and the Undo history of the place it came from; it has
   its own. Leaving with changes asks Save / Don't save / Cancel (askLeave). A save writes PLACES[0].base for the rings
   and rules (savePayload), so nothing held reaches the file; Save, the window hiding or closing without a person's
   click, and a way out that doesn't ask (a pill deleted, a ring duplicated) keep the edits (keepPlaces) ---------- */
const PLACES = [];   // [{kind: 'ring' | 'pill' | 'lib', id, entry, base, undo, fresh?}], the ring first; 'lib': a library pill's editor on Shortcuts, alone
const heldRings = () => (PLACES.length ? JSON.parse(PLACES[0].base) : null);
const libPlace = () => PLACES.find(pl => pl.kind === 'lib');
/* The library's list with the held pill put back as `pill` says: replaced, added, or (null) taken out, by id */
function libSwap(list, id, pill) {
  const i = list.findIndex(p => p.id === id);
  if (pill && i >= 0) list[i] = pill;
  else if (pill) list.push(pill);
  else if (i >= 0) list.splice(i, 1);
  return list;
}
function pushPlace(w) {
  undoBreak();
  // (pushed first: a library pill's place is in its own states)
  const pl = { ...w, undo: UNDO.stack };
  PLACES.push(pl);
  const now = undoState();
  pl.entry = pl.base = now;
  UNDO.stack = []; UNDO.snap = now;
}
// back in the place it came from: the changes made here are one Undo there (Shortcuts, a library pill's way out, has none)
function popPlace() {
  const pl = PLACES.pop(), now = undoState();
  clearTimeout(UNDO.timer); UNDO.open = false;
  UNDO.stack = pl.undo;
  if (now !== pl.entry && pl.kind !== 'lib') { UNDO.stack.push(pl.entry); if (UNDO.stack.length > 60) UNDO.stack.shift(); }
  UNDO.snap = now;
}
/* The places the page shows now (the ring on the Rings page, its open pill) against the ones held: a place left without
   asking keeps its edits. push: false only lets go (touch(), after an edit that is no entry's) */
function syncPlaces(push = true) {
  if (!S.ready) return;
  agentDraftLeft();   // the builder's draft goes when the page moves off it
  const rg = S.page === 'rings' && curRing();
  const want = rg ? [{ kind: 'ring', id: rg.id }].concat(S.pillId && pillById(S.pillId) ? [{ kind: 'pill', id: S.pillId }] : [])
    : S.page === 'shortcuts' && S.pillId ? [{ kind: 'lib', id: S.pillId }] : [];   // (a new one before it's in the library too: openLibPill)
  let i = 0;
  while (i < PLACES.length && i < want.length && PLACES[i].kind === want[i].kind && PLACES[i].id === want[i].id) i++;
  if (i < PLACES.length && undoState() !== PLACES[i].base) keepPlaces();
  while (PLACES.length > i) popPlace();
  if (push) for (; i < want.length; i++) pushPlace(want[i]);
  paintUndo();
}
/* Save what the places hold. False when they hold nothing */
function keepPlaces() {
  if (!PLACES.length) return false;
  // a new library pill left as it was made holds nothing: it goes, never written (the save bar's Save clears fresh first),
  // with a builder's draft on it (else libHeld still holds its orig)
  const lp = libPlace();
  if (lp && lp.fresh && undoState() === lp.entry) {
    if (AG.open && AG.open.ring === AGENT_LIB) { agentDropDraft(); agentReset(); }
    libSwap(S.settings.library.pills, lp.id, null); UNDO.snap = undoState();
  }
  const now = undoState();
  if (PLACES[0].base === now) return false;
  for (const pl of PLACES) { pl.base = now; delete pl.fresh; }
  doSave();
  return true;
}
/* Don't save: the rings and rules as place `from` last had them saved (its entry, unless a pill in it was saved); a library
   pill as the library had it (a new one goes) */
function dropPlaces(from) {
  const was = JSON.parse(PLACES[from].base);
  clearTimeout(UNDO.timer); UNDO.open = false;
  S.settings.rings = was.rings; S.settings.rules = was.rules;
  if ('lib' in was) libSwap(S.settings.library.pills, libPlace().id, was.lib);
  UNDO.snap = undoState();
  if (!ringById(S.ringId)) S.ringId = '';
  if (S.pillId && !pillById(S.pillId)) S.pillId = '';
  closePopup(false);
  renderPage(pageScroll());
}
/* Leaving the open pill ('pill': back to its ring) or the ring with its pill ('ring'): changes made since entering ask
   first ('none': nothing is left). go runs after Save or Don't save, never on Cancel */
function askLeave(level, go) {
  // the builder's draft is never kept: leaving it asks to discard it first (Keep editing stays on it), then the rest as usual
  if (AG.open && level !== 'none') {
    openModal({ title: 'Discard this pill?', at: document.activeElement, actions: [
      { label: 'Keep editing', kind: 'ghost' },
      { label: 'Discard', kind: 'primary', onClick: () => { if (AG.open) { agentDropDraft(); agentReset(); } askLeave(level, go); } }] });
    return;
  }
  const from = level === 'none' ? -1 : level === 'pill' ? PLACES.findIndex(p => p.kind === 'pill') : 0;
  // a new library pill left as it was made goes without asking (a mis-pick leaves nothing in the library)
  const lp = from === 0 && libPlace();
  if (lp && lp.fresh && undoState() === lp.entry) { dropPlaces(0); go(); return; }
  if (from < 0 || !PLACES[from] || undoState() === PLACES[from].base) { go(); return; }
  const pl = PLACES[from], p = pl.kind !== 'ring' && pillById(pl.id), rg = pl.kind === 'ring' && ringById(pl.id);
  const name = p ? pillName(p) : rg ? rg.name || 'Untitled ring' : '';
  openModal({ at: document.activeElement, title: name ? `Save changes to “${trunc(name, 28)}”?` : 'Save changes?', actions: [
    { label: 'Cancel', kind: 'ghost' },
    // (another question answered first may have let go of this place)
    { label: 'Don\'t save', kind: 'ghost', onClick: () => { if (PLACES[from] === pl) dropPlaces(from); go(); } },
    { label: 'Save', kind: 'primary', onClick: () => { if (PLACES[from] === pl) keepPlaces(); go(); } }] });
}
