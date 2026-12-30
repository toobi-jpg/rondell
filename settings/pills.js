/* Settings page (its scripts share one scope: see base.js): pills on the ring: icons (AUTO_ICONS), painting, gliding, dragging, the ring's order, the Add pill shelf, sharing a pill. */
'use strict';

/* ---------- Pill icons: "auto", "" (none), a provider logo, a library icon (icons.js, Iconoir) or "file:<name>.png"
   (uploaded, in Icons\ in the app's folder). Rondell's rings.rs pill_icon resolves "auto" the same way. */
const LIB = window.ICONS || {};
const AUTO_ICONS = {
  media: { playpause: 'play', next: 'skip-next', previous: 'skip-prev', volup: 'sound-high', voldown: 'sound-low', mute: 'sound-off', volume: 'sound-high', mic: 'microphone-mute', output: 'headset' },
  open: 'globe', run: 'app-window', keys: 'key-command', append: 'page-plus', copy: 'copy',
  paste: 'paste-clipboard', notify: 'bell', stop: 'square', files: 'page-search', jev: 'typesafe', ring: 'color-wheel', actions: 'square-cursor',
  screenshot: 'frame-simple', find: 'typesafe', box: 'square-dashed', click: 'cursor-pointer',
  panel: 'layout-right', transform: 'type', set: 'code-brackets', window: 'app-window', ask: 'help-circle', readfile: 'page', system: 'computer',
  readtext: 'text-magnifying-glass', pickcolor: 'color-picker', savefile: 'floppy-disk', rename: 'edit-pencil', convert: 'media-image', note: 'notes',
  api: 'data-transfer-both', bookmarks: 'bookmark', clipboard: 'paste-clipboard',
};
/* A System step's Wi-Fi or Bluetooth: by its radio (missing = Wi-Fi); the other System actions wear computer */
const RADIO_ICONS = { wifi: 'wifi', bluetooth: 'bluetooth' };
/* A local model's pill: a server on this computer; a built-in model's: one that comes with Rondell (rings.rs LOCAL_ICON,
   BUILTIN_ICON, ANTIGRAVITY_ICON) */
const LOCAL_ICON = 'server';
const BUILTIN_ICON = 'box';
const ANTIGRAVITY_ICON = 'terminal';
/* The logo a model's name points to, like Rondell's rings.rs model_icon: a router's id names the model last */
const nameLogo = n => { const s = String(n || '').split('/').pop(); return /^claude/i.test(s) ? 'claude' : /^gemini/i.test(s) ? 'gemini' : /^(gpt|o\d|chatgpt)/i.test(s) ? 'openai' : ''; };
/* The logo follows the model's name; a local or built-in model and one of the Antigravity CLI has its icon, a compatible
   provider's other models its logo */
const modelLogo = id => {
  const m = modelById(id) || {};
  return m.provider === 'local' ? LOCAL_ICON : m.provider === 'builtin' ? BUILTIN_ICON : m.provider === 'antigravity' ? ANTIGRAVITY_ICON : nameLogo(m.model) || (isCompat(m.provider) ? m.provider : '');
};
function autoIcon(p) {
  const all = pillSteps(p), ai = all.find(s => AI_STEPS.includes(s.type) && !isDecide(s));   // the first AI step that writes
  if (ai) return modelLogo(ai.model) || 'message';
  for (const s of all) {
    // Ask AI that decides: Jev's mark (only Jev answers questions)
    if (isDecide(s)) return AUTO_ICONS.jev;
    // a panel step's icon is what it opens, so pills migrated from Open History / Open last answer keep theirs
    if (s.type === 'panel' && (!s.action || s.action === 'open')) { if (s.what === 'history') return 'clock'; if (s.what !== 'words') return 'message'; }   // any other what opens the newest (panelDo)
    if (s.type === 'system' && s.action === 'wireless') return RADIO_ICONS[s.radio === 'bluetooth' ? 'bluetooth' : 'wifi'];
    const v = AUTO_ICONS[s.type];
    if (typeof v === 'string') return v;
    if (v && v[s.action]) return v[s.action];
  }
  return '';
}
const iconName = p => (p.icon === '' ? '' : !p.icon || p.icon === 'auto' ? autoIcon(p) : p.icon);
const userIconUrl = name => (S.userIcons.find(x => x.icon === name) || {}).url || '';
/* A library icon: Iconoir by its plain name, another library's (ICON_LIBS) by "<prefix>:<name>", stroked alike (brands
   filled). One whose library isn't loaded yet is an empty slot of its size that loadIconLib fills, so nothing moves */
function libIcon(name, size = 16) {
  const m = ICON_PREFIXED.exec(name), set = m ? window[ICON_LIBS[m[1]].key] : LIB, key = m ? m[2] : name;
  const d = set && set[key] && set[key][0];
  if (!d && set) return null;
  const svg = document.createElementNS(NS, 'svg');
  for (const [k, v] of Object.entries({ viewBox: '0 0 24 24', width: size, height: size, fill: 'none', stroke: 'currentColor', 'stroke-width': 1.5,
    'stroke-linecap': 'round', 'stroke-linejoin': 'round', class: 'lic', 'aria-hidden': 'true' })) svg.setAttribute(k, v);
  if (!set) { svg.dataset.icon = name; wantIconLib(m[1]); } else inkIcon(svg, d, m && ICON_LIBS[m[1]].fill);
  return svg;
}
function inkIcon(svg, d, fill) {
  if (fill) { svg.setAttribute('fill', 'currentColor'); svg.removeAttribute('stroke'); }   // a brand: one filled shape, one ink
  const path = document.createElementNS(NS, 'path');
  path.setAttribute('d', d);
  svg.append(path);
}
/* A library's file runs once, appended as a same-origin script (CSP script-src 'self'): its icons, or null when it fails; then
   the empty slots drawn meanwhile get their paths. A pill wearing one asks after the page's first paint (wantIconLib) */
const iconLibLoads = {};
function loadIconLib(k) {
  const L = ICON_LIBS[k];
  return iconLibLoads[k] || (iconLibLoads[k] = new Promise(done => {
    if (window[L.key]) return done(window[L.key]);
    document.head.append(h('script', { src: L.file, onload: () => done(window[L.key] || null), onerror: () => done(null) }));
  }).then(set => {
    for (const svg of document.querySelectorAll(`svg.lic[data-icon^="${k}:"]`)) {
      const d = set && set[svg.dataset.icon.slice(k.length + 1)];
      delete svg.dataset.icon;
      if (d) inkIcon(svg, d[0], L.fill);
    }
    return set;
  }));
}
const wantIconLib = k => { if (!iconLibLoads[k]) requestAnimationFrame(() => setTimeout(() => loadIconLib(k))); };
function iconEl(name, size = 16) {
  if (!name) return null;
  if (LOGO_NAMES[name]) return logo(name, size);
  if (name.startsWith('file:')) { const u = userIconUrl(name); return u ? h('img.uicon', { src: u, width: size, height: size, alt: '', draggable: false }) : null; }
  return libIcon(name, size);
}
/* A pill's own icon colour (iconColor; '' Auto): a library icon's ink or a logo's fill at rest (settings.css .ic-own; a hovered
   pill's stays --hot). A picture is drawn as it is */
function tintIcon(el, c) {
  if (!(el instanceof SVGElement)) return el;
  el.classList.toggle('ic-own', !!c);
  if (c) el.style.setProperty('--ic', c); else el.style.removeProperty('--ic');
  return el;
}
const pillIcon = (p, size) => programIcon(p, size) || tintIcon(iconEl(iconName(p), size), p.iconColor);   // an Auto-icon Run pill: its program's
const iconLabel = v => (v === 'auto' ? 'Auto' : v === '' ? 'None' : LOGO_NAMES[v] || (v.startsWith('file:') ? 'Your icon' : v.replace(/^\w+:/, '').replace(/-/g, ' ')));
/* Well-known sites and apps a pill is named after (its name in lowercase letters and digits) → their icon, Brands first, else
   Tabler's. Curated, not every slug in the libraries: those hold everyday words ("note", "line", "box", "go"), and a lookup
   here loads no multi-MB library while typing (libIcon loads the one a match needs, to draw it) */
const NAME_ICONS = Object.assign(Object.create(null), {
  youtube: 'brand:youtube', gmail: 'brand:gmail', google: 'brand:google', googlemaps: 'brand:googlemaps', googledrive: 'brand:googledrive',
  googletranslate: 'brand:googletranslate', googlecalendar: 'brand:googlecalendar', googledocs: 'brand:googledocs', googlesheets: 'brand:googlesheets',
  chrome: 'brand:googlechrome', googlechrome: 'brand:googlechrome', github: 'brand:github', gitlab: 'brand:gitlab', bitbucket: 'brand:bitbucket',
  spotify: 'brand:spotify', netflix: 'brand:netflix', reddit: 'brand:reddit', wikipedia: 'brand:wikipedia', amazon: 'tabler:brand-amazon',
  ebay: 'brand:ebay', etsy: 'brand:etsy', aliexpress: 'brand:aliexpress', shopify: 'brand:shopify', paypal: 'brand:paypal',
  whatsapp: 'brand:whatsapp', telegram: 'brand:telegram', discord: 'brand:discord', messenger: 'brand:messenger', skype: 'tabler:brand-skype',
  slack: 'tabler:brand-slack', teams: 'tabler:brand-teams', microsoftteams: 'tabler:brand-teams', onedrive: 'tabler:brand-onedrive',
  notion: 'brand:notion', figma: 'brand:figma', dropbox: 'brand:dropbox', trello: 'brand:trello', jira: 'brand:jira', asana: 'brand:asana',
  evernote: 'brand:evernote', obsidian: 'brand:obsidian', todoist: 'brand:todoist', grammarly: 'brand:grammarly', wordpress: 'brand:wordpress',
  twitch: 'brand:twitch', linkedin: 'tabler:brand-linkedin', facebook: 'brand:facebook', instagram: 'brand:instagram', tiktok: 'brand:tiktok',
  pinterest: 'brand:pinterest', x: 'brand:x', twitter: 'tabler:brand-twitter', mastodon: 'brand:mastodon', bluesky: 'brand:bluesky', quora: 'brand:quora',
  chatgpt: 'openai', anthropic: 'brand:anthropic', perplexity: 'brand:perplexity', deepl: 'brand:deepl', stackoverflow: 'brand:stackoverflow',
  npm: 'brand:npm', vercel: 'brand:vercel', zoom: 'brand:zoom', steam: 'brand:steam', applemusic: 'brand:applemusic',
  soundcloud: 'brand:soundcloud', vimeo: 'brand:vimeo', imdb: 'brand:imdb', duckduckgo: 'brand:duckduckgo', bing: 'tabler:brand-bing',
  firefox: 'brand:firefox', airbnb: 'brand:airbnb', tripadvisor: 'brand:tripadvisor', uber: 'brand:uber', udemy: 'brand:udemy',
  coursera: 'brand:coursera', duolingo: 'brand:duolingo',
});
/* The icon a pill's name names exactly: a NAME_ICONS site or app, else a provider's logo; '' for none */
function nameIcon(label) {
  const k = String(label || '').toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');
  return NAME_ICONS[k] || (k && Object.hasOwn(LOGO_NAMES, k) ? k : '');
}
/* A step's icon: an AI step shows its model's provider logo, the rest a neutral glyph */
function stepIco(st, size = 16) {
  if (isDecide(st) && st.model === 'jev') return logo('typesafe', size) || ico('jev', size);
  const m = AI_STEPS.includes(st.type) && modelById(st.model), k = m && PROVIDERS[m.provider] && PROVIDERS[m.provider].logo;
  return (k && logo(k, size)) || ico((STEPS[st.type] || {}).icon || 'blank', size);
}

/* A pill's name as text (aria-labels, menus, dialogs, toasts) when it has none: its first step's title, else "Pill". On the
   ring and in the editor's preview an unnamed pill shows no text at all, just its centred icon. */
// (a folder pill with no name: its ring's)
const pillName = p => p.label || ((Array.isArray(p.steps) && folderTarget(p)) || {}).name || ((STEPS[((p.steps || [])[0] || {}).type] || {}).title || '').replace(/…$/, '') || 'Pill';
/* Round, icon only: the pill's own "Only the icon", or its ring's (a pill without an icon keeps its label). A ring is icons
   only by its "Icons only" or by its layout: a Row, Hexagon or Square (ROUND_LAYOUTS: only for round pills, ringLine,
   ringGrid) on its own look, else the global one (core rings.rs round_formation); its iconsOnly stays its choice for the others */
const ringIconsOnly = rg => !!rg && (!!rg.iconsOnly || ROUND_LAYOUTS.includes((rg.look || S.settings.ringLook || {}).formation));
const onlyIcon = (p, rg = ringOfPill(p.id)) => !!((p.iconOnly || ringIconsOnly(rg)) && iconName(p));
const pillW = p => (onlyIcon(p) ? iconD(ringLook()) : ringLook().w);
const pillH = p => (onlyIcon(p) ? iconD(ringLook()) : ringLook().h);
/* What a ring pill wears inside, as the ring draws it (the ring and the editor's pill): its icon, and its label unless round */
const pillFace = (p, only) => [pillIcon(p, only ? onlyIconPx() : 16), only || !p.label ? null : h('span.rl', p.label)];
const onlyIconPx = () => Math.round(iconD(ringLook()) * 0.4075);   // 0.4075 of the circle, as overlay.slint draws it
let ringShown = '', stageWas = null;   // stageWas: the ring's stage before paintRings rebuilt around it
function paintRing() {
  if (!ringFit || !ringFit.isConnected) return;
  const rg = curRing(), order = ringOrder(rg);
  // Pills that stay on screen glide round the ring from where they were (arcGlide), keyed by pill id
  const old = {}, prev = ringShown === rg.id && (ringFit.querySelector('.ring-stage') || stageWas);
  stageWas = null;
  if (prev) for (const el of prev.querySelectorAll('.rpill')) old[el.dataset.id] = [el.style.left, el.style.top, el.style.width, el.style.height];
  else ARC.mv.clear();
  ringShown = rg.id;
  ({ w: STAGE_W, h: STAGE_H, cy: STAGE_CY } = stageSize(ringLook(), order));
  const stage = h('div.ring-stage', { role: 'group', 'aria-label': `Ring with ${order.length} of ${ringMax(rg)} pills`, style: `width:${STAGE_W}px;height:${STAGE_H}px` });
  ringGlass(stage, false, lookTheme(lookOf(null, rg.lookId)));   // the ring's look (ringPill: a pill's own)
  stageLook(stage);
  const sphere = ringLook().formation === 'sphere';
  if (sphere) { ARC.mv.clear(); sphereStage(stage, order); }   // the discs sit where the ball puts them: nothing glides
  else order.forEach((p, i) => stage.append(ringPill(p, i, order.length)));
  if (!sphere && ringLook().hoverName) stage.append(h('div.name-tag', { 'aria-hidden': 'true' }));   // (nameTag)
  paintTap(rg);
  if (!sphere) placeRing(stage, order);
  if (prev) for (const el of stage.querySelectorAll('.rpill')) if (!old[el.dataset.id] && !el.classList.contains('new')) el.classList.add('enter');
  // a pill that left the ring (removed, replaced, made tap-only) shrinks out where it was
  const gone = prev ? [...prev.querySelectorAll('.rpill')].filter(el => !order.some(p => p.id === el.dataset.id)) : [];
  // (the stage's label says it; behind the stage, so a pill gliding up past it covers it)
  setKids(ringFit, h('div.ring-count', { 'aria-hidden': 'true' }, `${order.length}/${ringMax(rg)}`), stage);
  fitRing();
  // (a lifted pill's hidden original just goes with the old stage: its float is what the eye follows)
  for (const el of gone) { if (el.classList.contains('dragging')) continue; el.removeAttribute('data-id'); el.classList.remove('new', 'enter'); stage.append(el); leave(el); }
  if (prev && !sphere) arcGlide(stage, old, order.map(pillW));
}
/* The look's hover keys the stage's CSS reads: its icon-only pills without their glass at rest (iconBg), the hovered
   pill's border (hoverEdge) */
function stageLook(stage) {
  const L = ringLook();
  stage.classList.toggle('bare', L.iconBg === false);
  stage.style.setProperty('--hover-edge', L.hoverEdge + 'px');
}
function paintTap(rg) {
  if (!tapHost) return;
  ringGlass(tapHost, false, lookTheme(lookOf(null, rg.lookId)));   // the ring's look
  setKids(tapHost, h('span.tap-l', { 'aria-hidden': 'true' }, 'Quick tap'), tapSlot(rg));
  // a sub ring opened from its pill ignores its quick tap: only a key or gesture of its own taps it (one it has stays shown)
  tapHost.hidden = !!parentRing(rg) && rg.tap === 'ring' && !(rg.hotkeys || []).length && !scGesture(rg);
  placeFoot();
}
/* The look's size or spacing changed (Edit ring's sliders, Between actions): the same pills move and resize in place and
   glide as a repaint's would (arcGlide), with no stage rebuilt; other pills, a round one more or less or a sphere repaint.
   held: a slider still held. The stage keeps its box, grown if these pills need more: its size only scales the ring to
   the area (the middle stays put) and stageSize's 30 layouts are most of an input's cost; the let-go sizes it. */
function reflowRing(held = false) {
  const rg = curRing(), order = ringOrder(rg), stage = ringFit && ringFit.isConnected && ringFit.querySelector(':scope > .ring-stage');
  const els = stage ? [...stage.querySelectorAll(':scope > .rpill[data-id]')] : [];
  if (!stage || ringShown !== rg.id || ringLook().formation === 'sphere' || stage.querySelector('.disc') || els.length !== order.length
    || els.some((el, i) => el.dataset.id !== order[i].id || el.classList.contains('only') !== onlyIcon(order[i]))) { paintRing(); return; }
  const old = {};
  for (const el of els) old[el.dataset.id] = [el.style.left, el.style.top, el.style.width, el.style.height];
  if (held) {
    const ws = order.map(pillW), pos = ringLayout(ws);
    let x = 0, y = 0;
    pos.forEach((q, i) => { x = Math.max(x, Math.abs(q.x) + ws[i] / 2); y = Math.max(y, Math.abs(q.y) + pillH(order[i]) / 2); });
    STAGE_W = Math.max(STAGE_W, Math.ceil(2 * x + 24)); STAGE_H = Math.max(STAGE_H, Math.ceil(2 * y + 24)); STAGE_CY = STAGE_H / 2;
  } else ({ w: STAGE_W, h: STAGE_H, cy: STAGE_CY } = stageSize(ringLook(), order));
  Object.assign(stage.style, { width: STAGE_W + 'px', height: STAGE_H + 'px' });
  stageLook(stage);
  // (a new size lands at once, as a repainted pill's did: the width and height transitions aren't for this)
  for (const el of els) el.style.transition = 'none';
  placeRing(stage, order);
  els.forEach((el, i) => { if (el.classList.contains('only')) el.replaceChildren(...pillFace(order[i], true).filter(Boolean)); });   // (a round pill's icon follows its size)
  paintTap(rg);
  arcGlide(stage, old, order.map(pillW));
  fitRing();   // (its read of the fit's size styles the new size with no transition: then the transitions come back)
  for (const el of els) el.style.transition = '';
}
/* Puts the stage's pills (the ring's, in ring order) where ringLayout says */
function placeRing(stage, order) {
  const widths = order.map(pillW), pos = ringLayout(widths);
  order.forEach((p, i) => {
    const el = stage.querySelector(`.rpill[data-id="${CSS.escape(p.id)}"]`), hgt = pillH(p);
    if (!el) return;
    const r = rectAt(pos[i], widths[i], hgt);
    Object.assign(el.style, { left: r.l + 'px', top: r.t + 'px', width: widths[i] + 'px', height: hgt + 'px' });
  });
}
/* Where a pill held over the ring would land: the spot (of `spots`, centres from the stage's centre) nearest the pointer
   `at`, in the stage's px, so every spot is reached whatever the formation and however unevenly an oval spreads them.
   `cur`, the spot it is at now, is kept until another is nearer by DRAG.hold of the way between the two, so the pill
   doesn't flicker on the line between two spots. */
function dropIndex(at, spots, cur = -1) {
  const off = q => Math.hypot(q.x - at.x, q.y - at.y);
  const best = spots.reduce((b, q, i) => (off(q) < off(spots[b]) ? i : b), 0);
  if (cur < 0 || cur >= spots.length || cur === best) return best;
  const c = spots[cur], b = spots[best];
  return off(c) - off(b) > DRAG.hold * Math.hypot(c.x - b.x, c.y - b.y) ? best : cur;
}
/* The quick tap: its own slot under the ring, always a full pill (its label and icon, never a circle, even in an icons-only
   ring), and like any pill: click edits it, right-click Edit / Replace… / Remove, it drags into the ring (which then has no
   tap), and a ring pill or a shelf card dropped on it becomes the tap (makeTapPill; see Dragging a pill). With no tap pill
   (`tap: 'ring'`, a quick tap leaves the ring open) a small + beside its label whose click picks one or makes a new tap pill. */
/* A pill that opens a sub ring (its only step Open a ring, Bookmarks or Clipboard history shown as a ring, no dial), as
   rings.rs folder_of: a quick tap ignores it (tap_pill), so the tap menu doesn't offer it */
const folderPill = p => !(p.dial && typeof p.dial === 'object') && p.steps.length === 1
  && (['ring', 'bookmarks'].includes(p.steps[0].type) || (p.steps[0].type === 'clipboard' && p.steps[0].show === 'ring'));
function tapSlot(rg) {
  const p = rg.pills.find(x => x.id === rg.tap), L = ringLook(), name = p ? pillName(p) : '';
  const setTap = v => {
    if (v === rg.tap) return;
    if (tapStuck(rg)) { tapFull(rg); return; }
    undoBreak();
    const moved = retireTap(rg);
    rg.tap = v; touch(); refreshPills(); refocus('.tap-p');
    if (moved) toast({ text: moved, ms: 4000 });
  };
  const pick = () => menu(b, [{ label: 'Open the ring', icon: rg.tap === 'ring' ? 'check' : 'ring', onClick: () => setTap('ring') },
    ...rg.pills.filter(q => !folderPill(q)).map(q => ({ label: pillName(q) + (q.slot ? '' : ' (not in the ring)'), icon: rg.tap === q.id ? 'check' : null, onClick: () => setTap(q.id) })),
    '-', { label: 'New tap pill…', icon: 'plus', onClick: () => openShelf({ tap: true }) }]);
  const b = h('button.rpill.tap-p' + (p ? '.set' : '.empty') + (S.addTap && S.shelf ? '.picked' : ''), {
    type: 'button', 'aria-haspopup': p ? null : 'menu', 'data-tap': p ? p.id : null,
    style: p ? `${colorVars(pillColor(p))};width:${L.w}px;height:${L.h}px` : null,
    'aria-label': p ? `Quick tap: ${name}. Edit this pill` : 'Quick tap: opens the ring. Set one',
    title: p ? null : 'Quick tap: opens the ring. Set one',
    onclick: () => (p ? openPill(p.id) : pick()),
    oncontextmenu: e => (p ? pillMenu(e, p) : (e.preventDefault(), menu(b, [{ label: 'Set tap…', icon: 'pills', onClick: pick }]))),
  }, p ? [pillIcon(p, 16), p.label ? h('span.rl', p.label) : null] : ico('plus', 16));
  if (p) { pointerDrag(b, () => ({ id: p.id, tap: true })); elastic(b); }
  return b;
}
/* Replace… and the quick tap's New tap pill… show the shelf in the pane with a back button and their title in place of the
   tabs (S.shelf); otherwise it just shows the Add pill tab. Adding closes it. */
function openShelf({ replace = '', tap = false } = {}) {
  S.replaceId = replace; S.addTap = tap; S.when = false;
  S.shelf = !!(replace || tap); S.shelfRing = curRing().id;
  if (!S.shelf) S.pane = 'add';
  if (S.pillId) { leaveEditor(); paintRings(); }   // (a deep link's add=1 on an open pill)
  paintRing(); paintWhen(); paintShelf(true);
  const f = $('.shelf .search input');
  if (f) f.focus({ preventScroll: true });
}
function closeShelf() {
  S.shelf = false; S.replaceId = ''; S.addTap = false;
  paintRing(); paintShelf(true);
  refocus('.pane-tabs .seg-b.on');
}
/* Right-click a pill: edit, replace (the shelf opens for its place) or remove it */
function pillMenu(e, p) {
  e.preventDefault();
  const el = e.currentTarget;
  menu(el, [
    { label: 'Edit', icon: 'pen', onClick: () => openPill(p.id) },
    { label: 'Replace…', icon: 'reset', onClick: () => openShelf({ replace: p.id }) },
    folderTarget(p) ? null : { label: 'Move to library', icon: 'library', onClick: () => moveToLibrary(p) },   // (a ring pill's ring would be left with nothing to open it)
    p.label && p.label.trim() ? { label: 'Copy command', icon: 'copy', onClick: () => copyLaunch('pill', p.label) } : null,   // (--pill matches labels only)
    '-',
    { label: 'Remove', icon: 'trash', danger: true, onClick: () => removePill(p, true) },
  ]);
}
/* `disc`: a pill on a sphere ring's ball (sphereStage): { box: its left / top / width / height, glass: the .dk's style
   (the ball's affine and opacity), icon: the icon's px, io: its opacity }. Its glass is the .dk, laid on the ball; the icon
   stays upright on it and the button is only the box the drag and the hover's grow are about. */
function ringPill(p, i, n, disc = null) {
  const only = !disc && onlyIcon(p), named = only && !!p.label && ringLook().hoverName;   // (named: its tag says it, no tooltip)
  const el = h('button.rpill' + (disc ? '.disc' : '') + (only ? '.only' : '') + (S.pillId === p.id ? '.sel' : ''), {
    type: 'button', 'data-id': p.id, 'data-slot': p.slot, style: colorVars(pillColor(p)) + (disc ? `;${disc.box};--io:${disc.io}` : ''),
    'aria-label': `${pillName(p)}, ${i + 1} of ${n}. Edit this pill`, title: only && !named ? pillName(p) : null,
    'aria-keyshortcuts': 'Alt+ArrowLeft Alt+ArrowRight Alt+ArrowUp Alt+ArrowDown',
    onclick: () => openPillFromRing(p.id), oncontextmenu: e => pillMenu(e, p), onkeydown: e => movePillKey(e, p),
  }, disc ? [h('span.dk', { style: disc.glass }), pillIcon(p, disc.icon)] : pillFace(p, only));
  if (folderTarget(p)) el.setAttribute('aria-label', el.getAttribute('aria-label').replace('Edit this pill', 'Open this ring'));
  const ringLk = curRing().lookId, own = lookOf(p.lookId, ringLk);
  if (own !== lookOf(null, ringLk)) ringGlass(el, false, lookTheme(own));   // a look of its own, not the ring's
  pointerDrag(el, () => ({ id: p.id }));
  if (!disc) elastic(el);
  if (named) nameTag(el, p);
  return el;
}
/* A round pill's name in the stage's .name-tag beside it while it is hovered or focused (look.hoverName; app.rs
   name_tag): on its outer side or a side clear of the other pills (nameTagAt), inside the ring's area; the tag takes no
   pointer, so the hover stays the pill's */
const TAG_GAP = 8;   // px off the pill (app.rs TAG_GAP)
function nameTag(el, p) {
  const show = () => {
    const stage = el.parentElement, tag = stage && stage.querySelector(':scope > .name-tag');
    if (!tag || D) return;
    tag.textContent = p.label;
    // the fit's box in the stage's px (it is scaled), 8 px in
    const fit = ringFit.getBoundingClientRect(), st = stage.getBoundingClientRect(), k = st.width / stage.offsetWidth || 1;
    const area = [(fit.left - st.left) / k + 8, (fit.top - st.top) / k + 8, (fit.right - st.left) / k - 8, (fit.bottom - st.top) / k - 8];
    // (each pill's resting box: a lean or a glide is only its transform)
    const box = e => ['left', 'top', 'width', 'height'].map(s => parseFloat(e.style[s]));
    const others = [...stage.querySelectorAll(':scope > .rpill[data-id]')].filter(e => e !== el).map(box);
    const [x, y] = nameTagAt(box(el), [STAGE_W / 2, STAGE_CY], ringLine(ringOrder(curRing()).map(pillW)), [tag.offsetWidth, tag.offsetHeight], TAG_GAP, area, others);
    Object.assign(tag.style, { left: x + 'px', top: y + 'px' });
    tag.classList.add('show');
  };
  const hide = () => { const tag = el.parentElement && el.parentElement.querySelector(':scope > .name-tag'); if (tag) tag.classList.remove('show'); };
  el.addEventListener('pointerenter', e => { if (e.pointerType === 'mouse') show(); });
  el.addEventListener('focus', show);
  for (const t of ['pointerleave', 'blur', 'dragbegin']) el.addEventListener(t, hide);
}
/* Where that tag goes, the twin of pure.rs name_tag: `gap` beside the pill [x, y, w, h], clear of the ring's other pills
   (`others`, [x, y, w, h] at rest). Its outer side first: a circle's or a grid's away from the centre (left or right, or
   above or below when the pill is more up or down from it than across; a diagonal: across), a row's above, a column's
   right; then the other side on that axis, then the two across it (the one on the pill's side of the centre first).
   Along its side it is centred on the pill, kept inside the area [left, top, right, bottom]. The first side the area holds
   whose tag clears every pill, this one too, by `gap` wins; else the first where sliding it along to just clear a pill
   does, still beside this one (by half the shorter of the two along it; the slide nearest the centred place); else of
   the sides the area holds the one covering least (within half a px², the earlier), else of all. The tag's top left. */
function nameTagAt([x, y, w, h], [cx, cy], line, [tw, th], gap, [l, t, r, b], others = []) {
  const dx = x + w / 2 - cx, dy = y + h / 2 - cy;
  const [across, ahead] = line === 'row' ? [false, false] : line === 'column' ? [true, true] : Math.abs(dx) >= Math.abs(dy) ? [true, dx >= 0] : [false, dy > 0];
  const turn = across ? dy > 0 : dx >= 0;
  const keep = (v, s, lo, hi) => Math.max(lo, Math.min(hi - s, v));
  // how much of the pills the tag at [ax, ay] covers, each grown by pad (under a hundredth of a px across: none)
  const cover = ([ax, ay], pad) => [[x, y, w, h], ...others].reduce((sum, [ox, oy, ow, oh]) => {
    const cw = Math.min(ax + tw, ox + ow + pad) - Math.max(ax, ox - pad), ch = Math.min(ay + th, oy + oh + pad) - Math.max(ay, oy - pad);
    return sum + (cw > 0.01 && ch > 0.01 ? cw * ch : 0);
  }, 0);
  const sides = [[across, ahead], [across, !ahead], [!across, turn], [!across, !turn]];
  // a side's tag (beside: left or right; after: right or below) starting at `along` on the other axis (null: centred),
  // and whether the area holds that side
  const place = ([beside, after], along = null) => {
    const [start, len, size, lo, hi] = beside ? [x, w, tw, l, r] : [y, h, th, t, b];
    const s = after ? start + len + gap : start - gap - size, fits = after ? start + len + gap + size <= hi : start - gap - size >= lo;
    return { at: beside ? [keep(s, tw, l, r), keep(along ?? y + h / 2 - th / 2, th, t, b)] : [keep(along ?? x + w / 2 - tw / 2, tw, l, r), keep(s, th, t, b)], fits };
  };
  for (const side of sides) { const { at, fits } = place(side); if (fits && cover(at, gap) === 0) return at; }
  for (const side of sides.filter(s => place(s).fits)) {
    // along the side: the pill's start and length, the tag's length, where it starts centred
    const [start, len, size] = side[0] ? [y, h, th] : [x, w, tw], pick = a => (side[0] ? a[1] : a[0]), from = pick(place(side).at);
    let best = null;
    for (const [ox, oy, ow, oh] of others) {
      const [oa, ol] = side[0] ? [oy, oh] : [ox, ow];
      for (const v of [oa - gap - size, oa + ol + gap]) {
        const { at } = place(side, v), got = pick(at), off = Math.abs(got - from);
        const near = Math.min(got + size, start + len) - Math.max(got, start) >= Math.min(size, len) / 2;
        if (near && cover(at, gap) === 0 && (!best || off < best.off - 0.01)) best = { off, at };
      }
    }
    if (best) return best.at;
  }
  let best = null;
  for (const side of sides) {
    const { at, fits } = place(side), over = cover(at, 0);
    if (!best || (fits && !best.fits) || (fits === best.fits && over < best.over - 0.5)) best = { at, fits, over };
  }
  return best.at;
}
/* A sphere ring's preview: the ball at rest as Rondell draws it (sphereRest at the native size): the empty slots as dashed
   ghosts, the pills as discs on the front ones with their real icons and glass, and a pill's name and icon in a glass pill
   under the ball while its disc is hovered or focused (the caption). Click or Enter edits the pill, right-click and Alt+arrows
   work as on the circle; a drag picks the pill up as on the circle, but the others don't glide: dropped on another disc it
   swaps with that pill (dragPlan). Discs behind the outline aren't drawn, as in the app. */
function sphereStage(stage, order) {
  const g = sphereGeom(ringLook(), order.length), mat = m => `transform:matrix(${m.map(v => v.toFixed(3)).join(',')},0,0)`;
  const left = d => `left:${(STAGE_W / 2 + d.x * g.K - g.d / 2).toFixed(2)}px;top:${(STAGE_CY + d.y * g.K - g.d / 2).toFixed(2)}px;width:${g.d.toFixed(2)}px;height:${g.d.toFixed(2)}px`;
  const cap = h('div.sph-cap', { 'aria-hidden': 'true' });
  for (const d of g.ds) if (d.pill < 0) stage.append(h('div.ghost', { 'aria-hidden': 'true', style: `${left(d)};${mat(d.m)};opacity:${d.o.toFixed(2)}` }));
  const pills = g.ds.filter(d => d.pill >= 0).sort((a, b) => a.pill - b.pill);   // (ring order: the tab order)
  pills.forEach(d => {
    const p = order[d.pill], icon = Math.round(g.d * SPHERE_ICON * d.facing);
    const el = ringPill(p, d.pill, order.length, { box: `${left(d)};z-index:${3 + g.ds.indexOf(d)}`, glass: `${mat(d.m)};opacity:${d.o.toFixed(2)}`, icon, io: d.icon.toFixed(2) });
    const show = () => { setKids(cap, pillIcon(p, 16), h('span.rl', pillName(p))); cap.style.cssText = `top:${(STAGE_CY + g.capY - SPHERE_CAP_H / 2).toFixed(1)}px;${colorVars(pillColor(p))}`; cap.classList.add('show'); };
    const hide = () => cap.classList.remove('show');
    el.addEventListener('pointerenter', e => { if (e.pointerType === 'mouse' && !D) show(); });
    el.addEventListener('focus', () => { if (!D) show(); });
    for (const t of ['pointerleave', 'blur', 'dragbegin']) el.addEventListener(t, hide);
    stage.append(el);
  });
  stage.append(cap);
}
/* Alt+arrows move the focused ring pill one place (left and up: back, right and down: on) and say where it is now */
function movePillKey(e, p) {
  const d = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[e.key];
  if (!d || !e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
  e.preventDefault();   // (Alt+Left would go Back)
  const rg = curRing(), order = ringOrder(rg), i = order.findIndex(q => q.id === p.id), j = Math.max(0, Math.min(order.length - 1, i + d));
  if (i < 0) return;
  if (j !== i) movePillTo(rg, p.id, j);
  const el = $(`.rpill[data-id="${CSS.escape(p.id)}"]`);
  if (el) el.focus({ preventScroll: true });
  say(`${pillName(p)}, ${j + 1} of ${order.length}`);
}
/* A polite live region for what the eye sees and a screen reader wouldn't (a pill's new place) */
function say(text) {
  let el = $('#live');
  if (!el) { el = h('div#live.sr-only', { role: 'status', 'aria-live': 'polite' }); document.body.append(el); }
  el.textContent = '';
  setTimeout(() => { el.textContent = text; }, 30);
}
/* The ring's hover: the pill under the pointer leans toward it, its label follows further, and
   the edge nearest the pointer is pulled out after it; let go it springs back. One set of numbers, the native ring's
   (pure.rs ELASTIC: lean px, label x lean, stretch px, width px, bounce = 1 - damping ratio, speed ms). Distances are
   in the pill's own px (the stage is scaled), so it feels the same at any size. */
const ELASTIC = { lean: 20, label: .6, stretch: 10, width: 60, bounce: .35, speed: 350 };
function elastic(el) {
  const sp = () => ({ x: 0, y: 0, vx: 0, vy: 0, tx: 0, ty: 0 });
  const lean = sp(), pull = sp();
  let held = false, raf = 0, last = 0;
  const stop = () => {
    cancelAnimationFrame(raf); raf = 0; held = false;
    for (const s of [lean, pull]) Object.assign(s, sp());
    el.style.removeProperty('transform'); for (const k of el.children) k.style.removeProperty('transform');
  };
  const draw = () => {
    const W = el.offsetWidth, H = el.offsetHeight, m = Math.hypot(pull.x, pull.y);
    let k = 0, ux = 1, uy = 0, tx = lean.x, ty = lean.y;
    if (m > .05) {
      ux = pull.x / m; uy = pull.y / m;
      // How much of the edge comes along: `width` px each side of the nearest point, of the side facing the pointer
      const across = Math.abs(uy) * W + Math.abs(ux) * H, along = Math.abs(ux) * W + Math.abs(uy) * H, out = m * Math.min(1, 2 * ELASTIC.width / across);
      k = out / along; tx += ux * out / 2; ty += uy * out / 2;   // the far edge stays put
    }
    const f = n => n.toFixed(3), mx = (q, x, y) => `matrix(${f(1 + q * x * x)},${f(q * x * y)},${f(q * x * y)},${f(1 + q * y * y)}`;
    el.style.transform = `${mx(k, ux, uy)},${f(tx)},${f(ty)})`;
    // The label isn't distorted, and moves `label` x further than the pill
    const lx = lean.x * ELASTIC.label, ly = lean.y * ELASTIC.label;
    for (const c of el.children) c.style.transform = `translate(${f(lx)}px,${f(ly)}px) ${mx(1 / (1 + k) - 1, ux, uy)},0,0)`;
  };
  const tick = now => {
    if (!el.isConnected) { stop(); return; }   // repainted away while held
    const dt = Math.min(.05, (now - last) / 1000); last = now;
    let moving = false;
    // Held it follows closely (a third of the time, ratio .9); let go it wobbles back
    const w = 2 * Math.PI / ((held ? ELASTIC.speed / 3 : ELASTIC.speed) / 1000), z = held ? .9 : 1 - ELASTIC.bounce;
    for (const s of [pull, lean]) {
      for (let i = 0; i < 4; i++) {   // substeps keep a stiff spring stable at 60 Hz
        const h = dt / 4;
        s.vx += (-w * w * (s.x - s.tx) - 2 * z * w * s.vx) * h; s.vy += (-w * w * (s.y - s.ty) - 2 * z * w * s.vy) * h;
        s.x += s.vx * h; s.y += s.vy * h;
      }
      if (Math.abs(s.x - s.tx) > .03 || Math.abs(s.y - s.ty) > .03 || Math.abs(s.vx) > .3 || Math.abs(s.vy) > .3) moving = true;
      else { s.x = s.tx; s.y = s.ty; s.vx = s.vy = 0; }
    }
    if (moving || held) { draw(); raf = requestAnimationFrame(tick); } else stop();
  };
  const kick = () => { if (!raf) { last = performance.now(); raf = requestAnimationFrame(tick); } };
  const aim = e => {
    const stage = el.offsetParent, r = stage.getBoundingClientRect(), s = r.width / stage.offsetWidth || 1;
    // The pointer from the pill's resting centre (layout, so its own lean doesn't count), in the pill's px
    const rx = (e.clientX - r.left) / s - el.offsetLeft - el.offsetWidth / 2, ry = (e.clientY - r.top) / s - el.offsetTop - el.offsetHeight / 2;
    const d = Math.hypot(rx, ry) || 1, ln = ELASTIC.lean * Math.tanh(.15 * d / ELASTIC.lean);
    lean.tx = rx / d * ln; lean.ty = ry / d * ln;
    // The pointer's distance from the pill's core line less a quarter of its end radius, so pointing at an edge pulls it
    // (an edge distance is never positive with the pointer on the pill: this ring picks by pointer over the pill)
    const R = el.offsetHeight / 2, half = Math.max(0, el.offsetWidth / 2 - R);
    const ox = rx - Math.max(-half, Math.min(half, rx)), od = Math.hypot(ox, ry) || 1, dist = od - R / 4;
    if (dist > 0) { const amt = ELASTIC.stretch * Math.tanh(dist / ELASTIC.stretch); pull.tx = ox / od * amt; pull.ty = ry / od * amt; }
    else pull.tx = pull.ty = 0;
  };
  // (none with the ring's switch for its kind off, look.magnet or for a round .only pill look.magnetIcons: only the
  // hover's colours show, as under reduced motion)
  const magnet = () => (el.classList.contains('only') ? ringLook().magnetIcons === true : ringLook().magnet !== false);
  el.addEventListener('pointerenter', e => { if (e.pointerType !== 'mouse' || calm() || still() || D || !magnet()) return; held = true; aim(e); kick(); });
  el.addEventListener('pointermove', e => { if (held) { aim(e); kick(); } });
  el.addEventListener('pointerleave', () => { if (!held) return; held = false; lean.tx = lean.ty = pull.tx = pull.ty = 0; kick(); });
  for (const t of ['dragbegin', 'pointercancel']) el.addEventListener(t, stop);
}
/* ---------- Pills gliding round the ring (docs/ring-editor.md, "Dragging a pill"). A pill that has to move (the others making room for a
   dragged one, a repaint that puts them elsewhere: a drop, Alt+arrows, an added or removed pill) travels round the ring, not
   straight across it: its angle around the centre and its distance from it are two critically damped springs (settled in
   --glide). The target is eased in first (a third pole ahead of the spring), so a glide starts from rest with no push and a
   new target mid-glide bends the path instead of kicking it: speed and acceleration stay continuous. The circle's centres
   sit on a stadium round its round middle (ringCircle), so the distance is taken over that track's at the angle (asp keeps
   its shape). A row or a column (asp 0) is a line: its pills glide straight along it, the same springs (a grid's too)
   on x and y (al and r hold them). Only the pill's `translate` is written (no layout), from one rAF loop that stops when all
   are still. A mover outlives its element: a repaint hands it to the new pill of that id (arcGlide), where it is. ---------- */
const ARC = { mv: new Map(), raf: 0, t: 0, w: 0, k: 1, far: 200 };   // mover by pill id: the ones off their place or on their way; far: px beyond which a glide slows
const CALM_PACE = 1.6;   // reduced motion: glides and the drop's settle this much quicker, with no overshoot
const wrapAngle = a => a - 2 * Math.PI * Math.round(a / (2 * Math.PI));
/* The track the ring of these pills' centres sit on, as one number: 1 + the stadium's run over its radius (the text pills'
   centres, from pill 0); 0 on a line or a grid (its pills glide straight) */
function arcAsp(widths) {
  if (ringLine(widths) || ringGrid(widths)) return 0;
  const L = ringLook(), [p] = ringLayout(Array(widths.length).fill(L.w)), a = (L.w - L.h) / 2, q = Math.hypot(Math.max(0, Math.abs(p.x) - a), p.y);
  return q > 0 ? 1 + a / q : 1;
}
/* That track's distance from the centre at angle al, for a radius of 1 */
const arcTrack = (asp, al) => {
  const k = asp - 1, c = Math.abs(Math.cos(al)), s = Math.abs(Math.sin(al));
  return c <= k * s ? 1 / s : k * c + Math.sqrt(1 - k * k * s * s);
};
const arcCentre = (el, was) => {   // a pill's centre from the stage's, from its left / top / width / height (or the old ones: was)
  const f = k => parseFloat(was ? was[k] : el.style[['left', 'top', 'width', 'height'][k]]);
  return [f(0) + f(2) / 2 - STAGE_W / 2, f(1) + f(3) / 2 - STAGE_CY];
};
/* A point (from the stage's centre) as a mover holds it, and back: its angle and its distance over the track's there (the
   track's radius when on it), or x and y on a line */
const arcPolar = (asp, x, y) => { if (!asp) return [x, y]; const al = Math.atan2(y, x); return [al, Math.hypot(x, y) / arcTrack(asp, al)]; };
const arcXY = (asp, al, r) => { if (!asp) return [al, r]; const d = r * arcTrack(asp, al); return [d * Math.cos(al), d * Math.sin(al)]; };
/* The pill's mover, made if it has none (it starts at `was` if given, else where the pill stands), tied to this element */
function arcMover(el, asp, was) {
  const id = el.dataset.id, [rx, ry] = arcCentre(el);
  let m = ARC.mv.get(id);
  if (!m) {
    const [al, r] = arcPolar(asp, ...(was ? arcCentre(el, was) : [rx, ry]));
    m = { id, asp, al, r, vl: 0, vr: 0, tl: 0, tr: 0, pl: 0, pr: 0, live: false, ws: '' };
    m.tl = m.pl = m.al; m.tr = m.pr = m.r;
  } else if (m.asp !== asp) {   // another count's oval, or a line: the same place on it
    const [x, y] = arcXY(m.asp, m.al, m.r), [al, r] = arcPolar(asp, x, y);
    // (a switch to or from a line starts its springs from rest: angles and px don't mix)
    if (!m.asp !== !asp) { m.vl = m.vr = 0; m.pl = al; m.pr = r; } else { m.pl += m.al + wrapAngle(al - m.al) - m.al; m.pr += r - m.r; }
    m.asp = asp; m.al = asp ? m.al + wrapAngle(al - m.al) : al; m.r = r;
  }
  Object.assign(m, { el, rx, ry, ws: m.el === el ? m.ws : '' });
  return m;
}
/* Sets where it is headed (from the stage's centre); the way round is the short one */
function arcTo(m, x, y) {
  const [al, r] = arcPolar(m.asp, x, y);
  m.tl = m.asp ? m.al + wrapAngle(al - m.al) : al; m.tr = r;
  // a long way (a swap across the ring) takes longer, so it doesn't rush: the pace falls with the square root of the way
  const way = m.asp ? Math.abs(m.tl - m.al) * Math.max(m.r, m.tr) + Math.abs(m.tr - m.r) : Math.hypot(m.tl - m.al, m.tr - m.r);
  m.k = Math.max(.6, Math.min(1, Math.sqrt(ARC.far / Math.max(way, 1))));
  ARC.mv.set(m.id, m);
  if (still()) { m.al = m.pl = m.tl; m.r = m.pr = m.tr; m.vl = m.vr = 0; m.live = false; arcWrite(m); return; }
  m.live = true;
  // (reduced motion still glides, sooner: where a pill goes is what the move tells; it never overshoots anyway)
  if (!ARC.raf) { ARC.t = 0; ARC.k = calm() ? CALM_PACE : 1; ARC.raf = requestAnimationFrame(arcTick); }
}
/* Puts its element where it is: translate = where it is − where its left / top put it. At its place and still, nothing and the mover goes. */
function arcWrite(m) {
  const [x, y] = arcXY(m.asp, m.al, m.r), dx = x - m.rx, dy = y - m.ry, home = !m.live && Math.abs(dx) + Math.abs(dy) < .01;
  const s = home ? '' : `${dx.toFixed(2)}px ${dy.toFixed(2)}px`;
  if (s !== m.ws) { m.el.style.translate = s; m.ws = s; }
  if (home) ARC.mv.delete(m.id);
}
function arcTick(now) {
  ARC.raf = 0;
  const w0 = (ARC.w || (ARC.w = 7.5 / ((parseFloat(easing('--glide')) || 500) / 1000))) * ARC.k, dt = ARC.t ? Math.min(.05, (now - ARC.t) / 1000) : 1 / 60;   // (the first frame of a glide: one 60 Hz step)
  ARC.t = now;
  for (const m of [...ARC.mv.values()]) {
    if (!m.live) continue;
    // x' = x − target moves as (x + (v + w x) t) e^(−wt): exact for any frame length
    const w = w0 * (m.k || 1), k = Math.exp(-w * dt), f = 1 - k;   // (f: the target's own pole: p chases the target, the spring chases p)
    const go = (x, v, to) => { const e = x - to, c = v + w * e; return [to + (e + c * dt) * k, (v - w * c * dt) * k]; };
    m.pl += (m.tl - m.pl) * f; m.pr += (m.tr - m.pr) * f;
    [m.al, m.vl] = go(m.al, m.vl, m.pl); [m.r, m.vr] = go(m.r, m.vr, m.pr);
    const px = m.asp ? m.r : 1;   // (an angle's px)
    if (Math.abs(m.al - m.tl) * px < .1 && Math.abs(m.r - m.tr) < .1 && Math.abs(m.vl) * px < 2 && Math.abs(m.vr) < 2) { m.al = m.pl = m.tl; m.r = m.pr = m.tr; m.vl = m.vr = 0; m.live = false; }
    arcWrite(m);
  }
  if ([...ARC.mv.values()].some(m => m.live)) ARC.raf = requestAnimationFrame(arcTick);
}
/* After a repaint: each pill of the new stage that had a mover takes it over, and one that stands elsewhere than before (`old`:
   its left / top / width / height then) starts one from there; both head for their place. The ones that left the ring lose theirs. */
function arcGlide(stage, old, widths) {
  const gone = new Set(ARC.mv.keys());
  let asp = null;
  for (const el of stage.querySelectorAll('.rpill[data-id]')) {
    const id = el.dataset.id, was = old[id];
    gone.delete(id);
    if (!ARC.mv.has(id) && (!was || (was[0] === el.style.left && was[1] === el.style.top))) continue;
    const m = arcMover(el, asp ?? (asp = arcAsp(widths)), was);
    arcTo(m, m.rx, m.ry);
  }
  for (const id of gone) ARC.mv.delete(id);
}

/* ---------- Dragging a pill (docs/ring-editor.md, "Dragging a pill"). A ring pill, the quick tap or a shelf card is picked up with the
   pointer after DRAG.start px (a click stays a click); what follows the pointer is a real glass pill (.rpill.float, on the
   body). Over the ring a ring pill swaps with the pill under it, which glides round to its place; a card or the quick tap
   makes the others glide apart to leave a gap at the spot it would land (the spot nearest the pointer, dropIndex); over the tap slot it would become the quick tap; anywhere else nothing
   changes. One rAF loop moves the float, and a drop flies it to its place after the change is made. ---------- */
const DRAG = { start: 6, lift: 1.04, morph: 180, fly: 200, hold: .2 };
let D = null;   // the drag in progress
const lerp = (a, b, t) => a + (b - a) * t;
const clamp01 = t => Math.max(0, Math.min(1, t));
/* A CSS cubic-bezier() token as a function of progress, for motion that script drives */
function bezier(css) {
  const [x1, y1, x2, y2] = (css.match(/-?[\d.]+/g) || [0, 0, 1, 1]).map(Number);
  const f = (a, b, t) => 3 * a * (1 - t) * (1 - t) * t + 3 * b * (1 - t) * t * t + t * t * t;
  return x => {
    let lo = 0, hi = 1, t = x;
    for (let i = 0; i < 18; i++) { t = (lo + hi) / 2; if (f(x1, x2, t) < x) lo = t; else hi = t; }
    return f(y1, y2, t);
  };
}
/* Makes el a drag source: `what()` says what it carries ({id} a ring pill, {id, tap} the quick tap, {recipe} a card) or null for not now */
let gesture = null;   // the press being watched (before and during a drag): its teardown
function pointerDrag(el, what) {
  el.addEventListener('pointerdown', e => {
    if (e.button !== 0 || !e.isPrimary || D) return;
    if (gesture) gesture();   // (a press whose release was never seen)
    const x0 = e.clientX, y0 = e.clientY, id = e.pointerId;
    const off = () => { for (const [t, f] of ls) window.removeEventListener(t, f); if (gesture === off) gesture = null; };
    const ls = [['pointermove', ev => {
      if (ev.pointerId !== id) return;
      if (!(ev.buttons & 1)) { off(); return; }   // let go where the page couldn't see
      if (Math.hypot(ev.clientX - x0, ev.clientY - y0) < DRAG.start) return;
      off();
      const w = what();
      if (w) dragBegin(el, w, ev);
    }], ['pointerup', ev => { if (ev.pointerId === id) off(); }], ['pointercancel', ev => { if (ev.pointerId === id) off(); }], ['blur', off]];
    gesture = off;
    for (const [t, f] of ls) window.addEventListener(t, f);
  });
}
function dragBegin(src, what, e) {
  const rg = curRing(), stage = $('.ring-stage'), card = !!what.recipe, fromTap = !!what.tap;
  if (!rg || !stage) return;
  // (the quick tap comes into the ring like a card: from its slot, as a pill the ring doesn't have yet)
  const L = ringLook(), order = ringOrder(rg), me = card ? null : (fromTap ? rg.pills : order).find(p => p.id === what.id), morph = card || fromTap;
  if (!card && !me) return;
  let pill = me;
  if (card) {   // the pill the card would make (build is pure here: a Ring card's own ring is only made on a drop)
    const b = what.recipe.r.build(ringKind(rg), firstModelId(), what.recipe.opt);
    pill = b.whole ? normPill(clone(b.whole)) : normPill({ label: b.label, icon: recipeIcon(what.recipe.r), iconSet: false, input: b.input || 'none', hint: b.hint || '', steps: b.steps, ...(b.dial ? { dial: b.dial } : {}) });
  }
  const sph = L.formation === 'sphere', only = sph || onlyIcon(pill, rg), w = sph ? sphereGeom(L, order.length).d : only ? iconD(L) : L.w, hgt = sph ? w : only ? iconD(L) : L.h;   // (a sphere's pill is a disc)
  const els = [];
  for (const p of order) {
    if (p === me) continue;
    const el = stage.querySelector(`.rpill[data-id="${CSS.escape(p.id)}"]`);
    if (!el) return;
    els.push(el);
  }
  // (one that is still gliding from an earlier change is picked up as it is)
  const widths = [...els.map(el => parseFloat(el.style.width)), w], asp = arcAsp(widths), orig = me && !fromTap ? order.indexOf(me) : -1;
  // the ring as it is (a ring pill: its own place among them; over another it swaps with it) or with one more (a card, the tap)
  const ws = widths.slice(0, -1);
  ws.splice(orig >= 0 ? orig : ws.length, 0, w);
  const others = sph ? [] : els.map((el, i) => Object.assign(arcMover(el, asp), { w: widths[i] }));   // (a sphere's discs stay put)
  for (const q of new Set([...stage.querySelectorAll('.rpill'), src])) q.dispatchEvent(new Event('dragbegin'));   // the hover lean lets go (the tap slot's too)
  const mark = (card && src.closest('.scard')) || src, from = mark.getBoundingClientRect(), st = stage.getBoundingClientRect(), s = st.width / stage.offsetWidth || 1;
  const fl = h('div.rpill.hot.float' + (only ? '.only' : ''), { 'aria-hidden': 'true', style: `${colorVars(pillColor(pill))};width:${w}px;height:${hgt}px` },
    pillIcon(pill, sph ? Math.round(w * SPHERE_ICON) : only ? onlyIconPx() : 16), only || !pill.label ? null : h('span.rl', pill.label));
  ringGlass(fl, false, lookTheme(lookOf(pill.lookId, rg.lookId)));   // the glass it wears in this ring (paintRing)
  document.body.append(fl);
  mark.classList.add(morph ? 'lifted' : 'dragging');
  document.documentElement.classList.add('rdrag');
  try { src.setPointerCapture(e.pointerId); } catch (x) { /* already gone */ }
  const now = performance.now();
  const d = D = { rg, stage, tap: $('.tap-p'), what, card, fromTap, morph, src, mark, fl, w, h: hgt, others, me, cls: morph ? 'lifted' : 'dragging',
    orig, idx: orig, mode: fromTap ? 'tap' : me ? 'ring' : 'out', full: morph && order.length >= ringMax(rg),
    home: me && !fromTap ? { x: parseFloat(src.style.left) + w / 2, y: parseFloat(src.style.top) + hgt / 2 } : null,
    ws, sphere: sph, spots: sph ? sphereSpots(L, order.length + (morph && order.length < ringMax(rg) ? 1 : 0)) : ringLayout(ws), s, ease: bezier(easing('--ease-out')), instant: still(), calm: calm(), asp,
    px: e.clientX, py: e.clientY, off0: { x: from.left + from.width / 2 - e.clientX, y: from.top + from.height / 2 - e.clientY },
    sx0: morph ? from.width / w : s, sy0: morph ? from.height / hgt : s, t0: now, last: now, phase: 'follow', fly: null, k: -1, o: 1, cm: fromTap ? 1 : 0, slot: null, raf: 0 };
  // The press is watched until it is released: pointerup / pointercancel, the window losing the pointer (blur, capture lost), or a
  // move with no button down (let go where the page couldn't see). An Escape cancel keeps watching, so the release isn't a click.
  const pid = e.pointerId;
  const move = ev => {
    if (ev.pointerId !== pid) return;
    if (!(ev.buttons & 1)) { off(); dragCancel(); return; }
    if (D === d && d.phase === 'follow') { d.px = ev.clientX; d.py = ev.clientY; }
  };
  const lost = ev => { if (ev.pointerId !== undefined && ev.pointerId !== pid) return; off(); dragCancel(); };
  const up = ev => {
    if (ev.pointerId !== pid) return;
    off();
    // (the grabbing cover goes with the press: what is under the pointer gets its hover while the float lands, as without one)
    document.documentElement.classList.remove('rdrag');
    const eat = c => { c.stopPropagation(); c.preventDefault(); };   // the click that follows a drag isn't one
    window.addEventListener('click', eat, true);
    setTimeout(() => window.removeEventListener('click', eat, true), 80);
    if (D !== d) return;
    if (ev.type === 'pointerup') dragDrop(ev); else dragCancel();
  };
  const track = [['pointermove', move, window], ['pointerup', up, window], ['pointercancel', up, window], ['blur', lost, window], ['lostpointercapture', lost, src]];
  const off = () => { for (const [t, f, o] of track) o.removeEventListener(t, f); if (gesture === off) gesture = null; };
  gesture = off;
  for (const [t, f, o] of track) o.addEventListener(t, f);
  window.addEventListener('keydown', dragKey, true);
  dragAim();
  dragPlan();
  dragDraw(now);
  d.raf = requestAnimationFrame(dragFrame);
}
/* Where the pointer is now: over the tap slot (it'd become the quick tap), over the ring (which spot it'd land in) or
   elsewhere. Changes the plan only when that changes. final: the drop itself, so the pointer alone counts. */
function dragAim(final) {
  const d = D, r = d.stage.getBoundingClientRect(), s = d.s = r.width / d.stage.offsetWidth || 1, f = ringFit.getBoundingClientRect();
  const m = final ? 1 : dragMorph(performance.now());   // a pill still settling under the pointer counts where it is
  const x = d.px + d.off0.x * (1 - m), y = d.py + d.off0.y * (1 - m);
  let mode = 'out', idx = d.idx;
  // (an empty slot: its whole pill with the label, the + alone is a small target)
  const t = d.tap && d.tap.isConnected ? (d.tap.classList.contains('empty') ? d.tap.parentElement : d.tap).getBoundingClientRect() : null, pad = d.mode === 'tap' ? 12 : 0;   // (hysteresis)
  if (t && x >= t.left - pad && x <= t.right + pad && y >= t.top - pad && y <= t.bottom + pad) mode = 'tap';
  else if (x >= f.left && x <= f.right && y >= f.top && y <= f.bottom) {   // (the stage may outgrow the fit that clips it)
    const dx = (x - r.left) / s - STAGE_W / 2, dy = (y - r.top) / s - STAGE_CY;
    mode = 'ring';
    idx = dropIndex({ x: dx, y: dy }, d.spots, d.mode === 'ring' ? d.idx : -1);   // (a sphere's: the discs' places)
  }
  if (mode === d.mode && idx === d.idx) return;
  const entered = mode === 'ring' && d.mode !== 'ring';
  d.mode = mode; d.idx = idx;
  dragPlan();
  if (d.tap && !d.fromTap) d.tap.classList.toggle('over', mode === 'tap');
  if (entered && d.full) shake(ringFit);   // a full ring takes no new pill: it shakes and nothing makes room
}
/* Where each of the other pills is headed. A ring pill held over another swaps with it: that one glides round to the held
   pill's place, the rest stay (anywhere else, or over its own place, all stay). A card or the quick tap over the ring: the ring
   laid out with a gap for it at its index; anywhere else, none. */
function dragPlan() {
  const d = D, hole = d.morph ? (d.mode === 'ring' && !d.full ? d.idx : -1) : (d.mode === 'ring' ? d.idx : d.orig);
  if (d.sphere) { const q = d.spots[hole]; d.slot = q ? { x: STAGE_W / 2 + q.x, y: STAGE_CY + q.y } : null; return; }   // (nothing glides: the discs re-seat on the drop)
  if (!d.morph) {
    const ws = d.ws.slice();
    [ws[d.orig], ws[hole]] = [ws[hole], ws[d.orig]];
    const pos = ringLayout(ws);
    d.others.forEach((o, i) => { const k = i >= d.orig ? i + 1 : i, q = pos[k === hole ? d.orig : k]; arcTo(o, q.x, q.y); });
    d.slot = { x: STAGE_W / 2 + pos[hole].x, y: STAGE_CY + pos[hole].y };
    return;
  }
  const widths = d.others.map(o => o.w);
  if (hole >= 0) widths.splice(hole, 0, d.w);
  const pos = ringLayout(widths);
  d.others.forEach((o, i) => { const q = pos[hole >= 0 && i >= hole ? i + 1 : i]; arcTo(o, q.x, q.y); });
  d.slot = hole >= 0 ? { x: STAGE_W / 2 + pos[hole].x, y: STAGE_CY + pos[hole].y } : null;
}
const dragMorph = now => (D.instant ? 1 : D.ease(clamp01((now - D.t0) / DRAG.morph)));
/* The float's pose while it follows: it starts on what was picked up (a ring pill's place, the card, the tap slot) and
   settles under the pointer, lifted; a card's or the tap's float fades its content in as it does (the pill as the ring
   draws it, which may differ from the card or the slot, never stretched to their shape). cx, cy: its centre on screen;
   sx, sy: its scale; k: its content's opacity */
function dragPose(now) {
  const d = D, m = dragMorph(now);
  return { cx: d.px + d.off0.x * (1 - m), cy: d.py + d.off0.y * (1 - m), sx: lerp(d.sx0, d.s * DRAG.lift, m), sy: lerp(d.sy0, d.s * DRAG.lift, m), k: d.morph ? m : 1, o: 1 - .5 * d.cm };
}
function dragDraw(now) {
  const d = D;
  let p = dragPose(now);
  const f = d.fly;
  if (f && f.arc) {
    const a = f.arc, c = a.c, [x, y] = arcXY(d.asp, a.al, a.r), e = clamp01((now - f.t0) / DRAG.fly);
    p = { cx: c.x + x * c.s, cy: c.y + y * c.s, sx: f.to.sx * a.sc, sy: f.to.sy * a.sy, k: lerp(f.from.k, f.to.k, e), o: lerp(f.from.o, f.to.o, e) };
  } else if (f) { const e = d.ease(clamp01((now - f.t0) / DRAG.fly)); p = Object.fromEntries(Object.keys(f.to).map(k => [k, lerp(f.from[k], f.to[k], e)])); }
  d.fl.style.transform = `translate(${(p.cx - d.w / 2).toFixed(2)}px, ${(p.cy - d.h / 2).toFixed(2)}px) scale(${p.sx.toFixed(4)}, ${p.sy.toFixed(4)})`;
  if (p.k !== d.k) { d.k = p.k; d.fl.style.setProperty('--k', p.k.toFixed(3)); }
  if (p.o !== d.o) { d.o = p.o; d.fl.style.opacity = p.o.toFixed(3); }
}
function dragFrame(now) { 
  const d = D;
  if (!d) return;
  d.raf = requestAnimationFrame(dragFrame);
  if (!d.stage.isConnected) { dragEnd(); return; }   // the ring was repainted under it
  if (d.phase === 'follow') dragAim();
  // (the others glide by themselves: arcTick)
  const dt = Math.min(.05, (now - d.last) / 1000);
  d.cm = d.instant ? (d.mode === 'tap' ? 1 : 0) : d.cm + ((d.mode === 'tap' ? 1 : 0) - d.cm) * Math.min(1, dt * 14);   // over the tap slot the float turns glassier, so the slot shows through
  d.last = now;
  const f = d.fly;
  if (f && f.arc) flyStep(f.arc, dt);
  dragDraw(now);
  if (f && (f.arc ? f.arc.still || now - f.t0 >= SETTLE.cap : now - f.t0 >= DRAG.fly)) { d.fly = null; f.done(); }
}
/* Flies the float to a pose, then done(). arc: into a spot of the ring (a drop on it, a ring pill going home): round the
   ring's centre, settling with a short spring (flyArc); else a straight ease (onto a card or the tap slot). */
function dragLand(to, done, arc) {
  const d = D, now = performance.now(), from = dragPose(now);
  d.phase = 'fly';
  d.fly = { from, to, t0: now, done, arc: arc ? flyArc(from, to) : null };
  if (d.instant) { d.fly = null; done(); }
}
/* The flight into a spot as the ring's glides go (angle round the centre and distance, the oval squeezed round; x and y on a
   row or a column), two springs that overshoot a touch and settle, the lift's scale springing back to 1 with them. Reduced
   motion: critically damped and quicker. The stage's centre is read once here, never in the frame loop (P2). */
const SETTLE = { ms: 420, z: .72, cap: 900 };   // settled (2 %) in about ms; z: damping ratio (.72 ≈ 4 % overshoot); cap: done by then whatever
function flyArc(from, to) {
  const d = D, r = d.stage.getBoundingClientRect(), s = r.width / d.stage.offsetWidth || 1;
  const c = { x: r.left + STAGE_W / 2 * s, y: r.top + STAGE_CY * s, s };
  const pol = q => arcPolar(d.asp, (q.cx - c.x) / s, (q.cy - c.y) / s), [al, rr] = pol(from), [tl, tr] = pol(to);
  const z = d.calm ? 1 : SETTLE.z, w = 4 / (z * SETTLE.ms / 1000) * (d.calm ? CALM_PACE : 1);
  return { c, z, w, al, r: rr, sc: from.sx / to.sx, sy: from.sy / to.sy, tl: d.asp ? al + wrapAngle(tl - al) : tl, tr, vl: 0, vr: 0, vs: 0, vy: 0, still: false };
}
function flyStep(a, dt) {
  const px = d => (D.asp ? Math.max(a.r, 1) : 1) * d;   // (an angle's px)
  for (let i = 0; i < 4; i++) {   // substeps keep the spring stable at 60 Hz
    const h = dt / 4, f = (x, v, to) => v + (-a.w * a.w * (x - to) - 2 * a.z * a.w * v) * h;
    a.vl = f(a.al, a.vl, a.tl); a.vr = f(a.r, a.vr, a.tr); a.vs = f(a.sc, a.vs, 1); a.vy = f(a.sy, a.vy, 1);
    a.al += a.vl * h; a.r += a.vr * h; a.sc += a.vs * h; a.sy += a.vy * h;
  }
  if (Math.abs(px(a.al - a.tl)) < .2 && Math.abs(a.r - a.tr) < .2 && Math.abs(a.sc - 1) < .002 && Math.abs(a.sy - 1) < .002 && Math.abs(px(a.vl)) < 3 && Math.abs(a.vr) < 3 && Math.abs(a.vs) < .02 && Math.abs(a.vy) < .02) {
    a.al = a.tl; a.r = a.tr; a.sc = a.sy = 1; a.still = true;
  }
}
/* Back where it came from: a ring pill to its place, a card's or the tap's float onto the card or the slot, its content fading out */
function dragHome() {
  const d = D, r = d.stage.getBoundingClientRect(), s = r.width / d.stage.offsetWidth || 1;
  let to;
  if (d.morph) to = dragOnto(d.mark);
  else to = { cx: r.left + d.home.x * s, cy: r.top + d.home.y * s, sx: s, sy: s, k: 1, o: 1 };
  dragLand(to, dragEnd, !d.morph);
}
function dragCancel() {
  if (!D || D.phase !== 'follow') return;
  D.mode = 'out';
  dragPlan();
  if (!D.fromTap) D.tap?.classList.remove('over');
  dragHome();
}
/* The float's pose on an element (a card, the tap slot), its content faded out */
function dragOnto(el) {
  const c = el.getBoundingClientRect();
  return { cx: c.left + c.width / 2, cy: c.top + c.height / 2, sx: c.width / D.w, sy: c.height / D.h, k: 0, o: 1 };
}
function dragKey(e) {
  if (e.key !== 'Escape' || !D || D.phase === 'ask') return;   // (asking: Escape is the menu's)
  e.preventDefault(); e.stopPropagation();
  dragCancel();
}
/* Let go: on the ring it lands in its gap, on the tap slot it becomes the quick tap, anywhere else (the tap on its own slot
   too) it goes home. The change is made now (a repaint during the flight can't lose it); the float only flies on to hand
   over to the real pill, which waits hidden. */
function dragDrop(e) {
  const d = D;
  if (d.phase !== 'follow') return;
  d.px = e.clientX; d.py = e.clientY;
  dragAim(true);
  if (d.what.ask && (d.mode === 'tap' || (d.mode === 'ring' && !d.full))) dragAsk(); else dragPut();
}
/* A drop that asks first (a ring from the nav: Copy here or Link here): the float waits where it was let go and the others
   keep its gap, with no frames running; a pick makes the change and lands it, Escape or a click elsewhere sends it home */
function dragAsk() {
  const d = D;
  d.phase = 'ask';
  cancelAnimationFrame(d.raf);
  let picked = false;
  // (a repaint while it asked: the stage it aimed at is gone, so it just ends)
  const go = then => { if (D !== d) return; if (!d.stage.isConnected) { dragEnd(); return; } d.phase = 'follow'; d.last = performance.now(); d.raf = requestAnimationFrame(dragFrame); then(); };
  pop = rondellMenu.show(d.fl, optList({ mode: 'menu', search: false, label: 'Add the ring',
    groups: () => [{ items: d.what.ask.map(a => ({ ...a, icon: () => ico(a.icon, 16) })) }],
    onPick: it => { picked = true; closePopup(false); go(() => { d.what.recipe = { r: it.r, opt: null }; dragPut(); }); } }),
  { onClose: untrack(() => { if (!picked) go(() => { dragCancel(); if (d.src.isConnected) d.src.focus({ preventScroll: true }); }); }) });   // (the gap closes, it flies home)
}
function dragPut() {
  const d = D, r = d.stage.getBoundingClientRect(), s = r.width / d.stage.offsetWidth || 1;
  const at = (x, y) => ({ cx: r.left + x * s, cy: r.top + y * s });
  if (d.mode === 'tap' && !d.fromTap) {
    const held = dragTap();
    if (D === d) dragLand(held ? dragOnto(held) : dragPose(performance.now()), () => dragLanded(held));
  } else if (d.mode === 'ring' && d.full) { ringFull(); dragHome(); }
  else if (d.mode === 'ring') {
    const to = { ...at(d.slot.x, d.slot.y), sx: s, sy: s, k: 1, o: 1 }, held = dragInsert();
    if (D === d) dragLand(to, () => dragLanded(held), true);
  } else dragHome();
}
/* The change for a drop on the ring, made at once, and the real pill that now stands in its gap, hidden until the float lands
   (the repaint hands the others' glides on to their new pills as they are, so nothing jumps, flashes or moves twice). false: nothing changed. */
function dragInsert() {
  const d = D, rg = d.rg;
  if (!d.morph && d.idx === d.orig) return false;
  if (d.me && !d.fromTap) { d.src.style.left = d.slot.x - d.w / 2 + 'px'; d.src.style.top = d.slot.y - d.h / 2 + 'px'; }
  let p = d.me;
  if (d.card) p = addFromRecipe(d.what.recipe.r, rg, d.idx, d.what.recipe.opt);
  else if (d.fromTap) tapIntoRing(rg, d.me.id, d.idx);
  else swapPills(rg, d.me, ringOrder(rg)[d.idx]);
  const el = p && $(`.rpill[data-id="${CSS.escape(p.id)}"]`);
  if (el) {
    el.classList.remove('new', 'enter');
    for (const a of el.getAnimations()) a.cancel();
    el.focus({ preventScroll: true });
    say(`${pillName(p)}, ${ringOrder(rg).indexOf(p) + 1} of ${ringOrder(rg).length}`);
  }
  return dragHandover(el);
}
/* A drop on the tap slot: the quick tap (a card makes a new pill that is the tap and isn't in the ring); the new slot waits hidden */
function dragTap() {
  const d = D, rg = d.rg;
  let p = d.me;
  if (d.card) { S.addTap = true; p = addFromRecipe(d.what.recipe.r, rg, null, d.what.recipe.opt); }
  else makeTapPill(rg, d.me.id);
  if (p) say(`${pillName(p)} is the quick tap`);
  return dragHandover($('.tap-p'));
}
/* After the change the stage is a new one: the float follows that, and `el` (the real thing it lands on) is hidden until it has */
function dragHandover(el) {
  const d = D;
  d.stage = $('.ring-stage');
  d.others = [];   // (their glides go on in ARC, now on the new pills)
  d.tap = null;
  if (!d.stage) { dragEnd(); return null; }
  if (el) { el.style.transition = 'none'; el.style.opacity = '0'; }
  return el;
}
function dragLanded(el) {
  if (el) { el.style.opacity = ''; requestAnimationFrame(() => { el.style.transition = ''; }); }
  dragEnd();
}
function dragEnd() {
  const d = D;
  if (!d) return;
  D = null;
  cancelAnimationFrame(d.raf);
  window.removeEventListener('keydown', dragKey, true);
  d.fl.remove();
  document.documentElement.classList.remove('rdrag');
  d.mark.classList.remove(d.cls);
  if (d.tap && !d.fromTap) d.tap.classList.remove('over');
}

/* ---------- The ring's order: its pills clockwise from the top by slot (CLOCKWISE). A change gives the k-th pill the k-th
   slot name, so the file stays one that older builds read too. ---------- */
function ringOrder(rg) {
  return rg.pills.filter(p => p.slot).sort((a, b) => CLOCKWISE.indexOf(a.slot) - CLOCKWISE.indexOf(b.slot));
}
/* Puts a pill (the ring's own or a new one) into the ring at index (the end by default). The data only: the caller saves
   and repaints. One past the ring's cap (ringMax) is refused (false, ringFull). */
function insertPill(rg, pill, index = Infinity) {
  const order = ringOrder(rg).filter(p => p !== pill);
  if (order.length >= ringMax(rg)) { ringFull(); return false; }
  if (!rg.pills.includes(pill)) rg.pills.push(pill);
  order.splice(Math.max(0, Math.min(index, order.length)), 0, pill);
  order.forEach((p, i) => { p.slot = CLOCKWISE[i]; });
  return true;
}
/* A pill past the ring's cap: the ring shakes and a toast says where more go */
function ringFull() {
  if (ringFit && ringFit.isConnected) shake(ringFit);
  toast({ text: 'The ring is full: a Ring pill holds more', ms: 4000 });
}
const ringRoom = rg => ringOrder(rg).length < ringMax(rg);
/* A new pill that doesn't fit a full ring: the library keeps it instead (a pill out of the ring with no shortcut is out
   of reach). save runs on Save to library; Cancel changes nothing */
function offerLibrary(rg, p, save) {
  if (ringFit && ringFit.isConnected) shake(ringFit);
  confirmDialog({ title: 'The ring is full', at: document.activeElement, okLabel: 'Save to library', onOk: save,
    text: `“${trunc(pillName(p), 22)}” doesn’t fit: ${trunc(rg.name || 'this ring', 22)} has ${ringMax(rg)} pills. Save it to the library instead?` });
}
/* The quick tap is about to change: the old one, when it was only the tap (no place in the ring, no shortcut), goes into
   the ring (at, else its end), so no pill is left out of reach. Only the ring changes, so Undo and Discard undo it all.
   tapStuck: it would have nowhere to go (a full ring), so the change is refused first (tapFull). Returns the toast's text */
const tapOnly = rg => { const old = rg.pills.find(x => x.id === rg.tap); return old && !old.slot && !old.hotkey && !old.gesture && !old.abbrev ? old : null; };
const tapStuck = (rg, freed = false) => !!tapOnly(rg) && !freed && !ringRoom(rg);
function tapFull(rg) {
  if (ringFit && ringFit.isConnected) shake(ringFit);
  toast({ text: `The ring is full: make room for “${trunc(pillName(tapOnly(rg)), 22)}” first`, ms: 4000 });
}
function retireTap(rg, at = Infinity) {
  const old = tapOnly(rg);
  if (!old) return '';
  insertPill(rg, old, at);
  return `“${trunc(pillName(old), 22)}” went into the ring`;
}
/* One of the ring's pills (in it or tap-only) to that place in the ring; saved and painted */
function movePillTo(rg, id, index) {
  const p = rg.pills.find(x => x.id === id), order = ringOrder(rg);
  if (!p || (p.slot && order.indexOf(p) === Math.max(0, Math.min(index, order.length - 1)))) return;
  undoBreak();
  if (!insertPill(rg, p, index)) return;
  touch(); refreshPills();
}
/* Two of the ring's pills trade places (a ring pill dropped on another); saved and painted */
function swapPills(rg, a, b) {
  const order = ringOrder(rg), i = order.indexOf(a), j = order.indexOf(b);
  if (i < 0 || j < 0 || i === j) return;
  undoBreak();
  insertPill(rg, a, j); insertPill(rg, b, i);   // (a to b's place, then b to a's)
  touch(); refreshPills();
}
/* The pill becomes the ring's quick tap and leaves the ring, which closes the gap */
function makeTapPill(rg, id) {
  const p = rg.pills.find(x => x.id === id);
  if (!p) return;
  // (the old tap takes this pill's place: the two trade; a pill not in a full ring frees none)
  const at = ringOrder(rg).indexOf(p);
  if (rg.tap !== id && tapStuck(rg, at >= 0)) { tapFull(rg); return; }
  undoBreak();
  p.slot = '';
  const moved = rg.tap !== id ? retireTap(rg, at < 0 ? Infinity : at) : '';
  rg.tap = id;
  touch(); refreshPills(); refocus('.tap-p');
  if (moved) toast({ text: moved, ms: 4000 });
}
/* The quick tap goes into the ring at that place: the ring has no tap pill then (a quick tap leaves it open) */
function tapIntoRing(rg, id, index) {
  const p = rg.pills.find(x => x.id === id);
  if (!p) return;
  undoBreak();
  if (!insertPill(rg, p, index)) return;
  if (rg.tap === id) rg.tap = 'ring';
  touch(); refreshPills();
}

/* ---------- The right pane's Add pill tab: Basics and Ready-made cards (RECIPES) to click or drag into the ring, paste a shared
   pill, a blank one ---------- */
const SHELF = { q: '', ai: 'all' };   // ai: the All | AI | No AI filter
/* A card uses AI (stepsAi): a recipe by what it builds, a library pill by its steps, a library ring by any of its pills */
const cardAi = c => (c.ring ? (c.ring.pills || []).some(p => stepsAi(p.steps)) : c.item ? stepsAi(c.item.steps) : recipeAi(c.r));
let shelfHost = null, shelfList = null, paneTabsEl = null;
/* Add pill | Edit ring: one control kept between paints, so its fill glides */
function paneTabs() {
  if (!paneTabsEl) paneTabsEl = segmented({ label: 'Ring pane', value: S.pane, cls: 'fill pane-tabs',
    options: [{ value: 'add', label: 'Add pill' }, { value: 'edit', label: 'Edit ring' }], onChange: v => { S.pane = v; paintShelf(true); } });
  paneTabsEl.set(S.pane);
  return paneTabsEl;
}
/* The pane's top when it isn't the tabs: a back button and the title */
const paneHead = (title, onBack) => h('div.pane-head', h('button.icon-btn.pane-back', { type: 'button', 'aria-label': 'Back', title: 'Back', onclick: onBack }, libIcon('nav-arrow-left', 15)),
  h('h2', title));
/* The pane: Replace / the quick tap's shelf, else the tab you were on. fresh: the mode changed, so what came in glides in. */
function paintShelf(fresh) {
  if (!shelfHost || !shelfHost.isConnected) return;
  const rg = curRing(), old = S.replaceId && rg.pills.find(p => p.id === S.replaceId);
  if (S.replaceId && !old) { S.replaceId = ''; S.shelf = S.addTap; }
  shelfList = null;
  if (S.when) paintWhenPane();
  else if (!S.shelf && S.pane === 'edit') { shelfHost.className = 'insp'; shelfHost.setAttribute('aria-label', 'Ring settings'); paintLook(); }
  else paintAdd(old, fresh);
  if (fresh) for (const e of shelfHost.children) if (e !== paneTabsEl) anim(e, [{ opacity: 0, transform: 'translateX(8px)' }, { opacity: 1, transform: 'none' }], { duration: 200, easing: easing('--ease-out') });
}
function paintAdd(old, fresh) {
  shelfHost.className = 'insp shelf';
  shelfHost.setAttribute('aria-label', old ? 'Replace' : S.addTap ? 'Quick tap' : 'Add pill');
  // the filter: All, the cards that use AI, the ones that don't; a search looks through all of them (it sets All)
  const ai = segmented({ label: 'Uses AI', value: SHELF.ai, cls: 'fill sh-ai',
    options: [{ value: 'all', label: 'All' }, { value: 'ai', label: 'AI' }, { value: 'no', label: 'No AI' }], onChange: v => { SHELF.ai = v; paintShelfList(); } });
  const search = h('input', { type: 'search', value: SHELF.q, placeholder: 'Search', 'aria-label': 'Search pills', autocomplete: 'off',
    oninput: () => { SHELF.q = search.value; if (SHELF.q.trim() && SHELF.ai !== 'all') { SHELF.ai = 'all'; ai.set('all'); } paintShelfList(); } });
  setKids(shelfHost, S.shelf ? paneHead(old ? 'Replace' : 'Quick tap', closeShelf) : paneTabs(), h('div.search', ico('search', 15), search), ai,
    shelfList = h('div.sh-list'),
    S.shelf ? null : h('div.sh-foot',
      h('button.btn', { type: 'button', onclick: () => pasteDialog(curRing()) }, libIcon('paste-clipboard', 16), 'Paste'),
      h('button.btn', { type: 'button', onclick: () => addFromRecipe(RECIPES.find(r => r.id === 'blank'), curRing(), Infinity, null, true) }, libIcon('page-plus', 16), 'Blank')));
  paintShelfList();
  // opening is a deliberate act: its cards rise in one after another (8 at most, so it's done in 400 ms)
  if (fresh) [...shelfList.querySelectorAll('.scard')].slice(0, 8).forEach((e, i) =>
    anim(e, [{ opacity: 0, transform: 'translateY(6px)' }, { opacity: 1, transform: 'none' }], { duration: 220, delay: 60 + i * 24, easing: easing('--ease-out'), fill: 'backwards' }));
}
function paintShelfList() {
  if (!shelfList) return;
  const q = SHELF.q.trim().toLowerCase();
  const match = c => (!q || `${c.title} ${c.r ? `${c.r.title} ${c.r.desc} ${c.r.short} ${c.r.group}` : ''}`.toLowerCase().includes(q))
    && (SHELF.ai === 'all' || cardAi(c) === (SHELF.ai === 'ai'));
  // (the library's cards only where a pill is added to the ring, not while replacing one or picking the quick tap)
  const basics = BASICS.filter(match), ready = READY.filter(match), lib = S.shelf ? [] : libCards().filter(match);
  const part = (id, title, cards) => (cards.length ? [h('div.gh', h('h3', { id }, title)), h('ul.sh-grid', { 'aria-labelledby': id }, cards.map(c => h('li', c.r && !c.item ? shelfCard(c) : libCard(c))))] : null);
  const paint = () => setKids(shelfList,
    basics.length || ready.length || lib.length ? [part('shLib', 'Library', lib), part('shBasics', 'Basics', basics), part('shReady', 'Ready-made', ready)]
      : h('p.hint.sh-none', 'No pill like that.'));
  // filtering doesn't stagger: the cards that stay glide to their place, new ones fade in
  if (shelfList.querySelector('.scard')) flip(shelfList, '.scard', paint); else paint();
}
/* A card is a picker tile: the task icon and the title (a translate card's pill gets the recipe's language; the pill editor
   changes it). Click or Enter adds it at the end of the ring; dragging it into the ring puts it where it lands. */
function shelfCard(c) {
  const r = c.r, opt = r.option ? r.option.def : null;
  // (the Ring card: a click or right-click lists an empty ring, copies and links; a drag drops an empty one)
  const list = r.id === 'folder' ? e => { e.preventDefault(); subRingList(main, curRing()); } : null;
  // (the Bookmarks card: a click asks the browser and folder; a drag drops the default browser's Bookmarks bar)
  const ask = r.id === 'bookmarks' ? () => bookmarksDialog(curRing()) : null;
  const tip = list ? `${r.desc} Click for an empty ring, a copy or a link, or drag an empty one into the ring.`
    : ask ? `${r.desc} Click to pick a folder, or drag the Bookmarks bar into the ring.` : `${r.desc} Click to add, or drag it into the ring.`, label = h('span.sc-l', c.title);
  const main = h('button.sc-main', { type: 'button', title: tip,
    onclick: list || ask || (() => addFromRecipe(r, curRing(), Infinity, opt)), oncontextmenu: list },
  libIcon(r.lib, 16) || ico('blank', 16), label);
  // a label cut short by its ellipsis starts the tooltip whole: set on entering, before initTips moves title to data-tip
  main.addEventListener('pointerover', () => { if (main.title) main.title = (label.scrollWidth > label.clientWidth || label.scrollHeight > label.clientHeight ? c.title + '. ' : '') + tip; });
  pointerDrag(main, () => (S.shelf ? null : { recipe: { r, opt } }));   // (Replace and the quick tap's shelf click instead)
  return h('div.scard', { 'data-k': r.id }, main);
}
/* A library card: the same picker tile. A pill's adds a copy (click, Enter or a drag, as a recipe's); a ring's brings the
   ring back. Its menu (right-click, the menu key) gives a pill its key and removes it from the library. */
function libCard(c) {
  const icon = c.ring ? '' : iconName(c.item);   // a library ring: IC.ring below
  const main = h('button.sc-main', { type: 'button', title: c.ring ? `${c.title}. Click to add this ring back, or drag it into the ring as a sub ring.` : `${c.title}. Click to add, or drag it into the ring.`,
    onclick: () => (c.ring ? ringFromLibrary(c.ring) : addFromRecipe(c.r, curRing(), Infinity)),
    oncontextmenu: e => { e.preventDefault(); menu(main, [c.item && !isDial(c.item) ? { label: 'Key…', icon: 'keys', onClick: () => libraryKey(c.item) } : null,
      { label: 'Remove from library', icon: 'trash', danger: true, onClick: () => libraryRemove(c) }].filter(Boolean)); } },
  // (a task icon, never a provider's logo: a pill on Auto shows its first step's; an Auto Run pill its program's own)
  (!c.ring && programIcon(c.item, 16)) || (((window.ICONS && window.ICONS[icon]) || ICON_PREFIXED.test(icon)) && libIcon(icon, 16)) || ico(c.ring ? 'ring' : (STEPS[(pillSteps(c.item)[0] || {}).type] || {}).icon || 'blank', 15), h('span.sc-l', c.title));
  // (a ring's drag lands a copy of it as a sub ring)
  pointerDrag(main, () => ({ recipe: { r: c.ring ? subRecipe(c.ring, false) : c.r, opt: null } }));
  return h('div.scard', { 'data-k': c.ring ? 'lib-ring' : 'lib-pill' }, main);
}

/* ---------- Sub rings from rings there are: a folder pill that opens a copy of a ring (made as it lands, as the Ring
   card's empty one is) or that ring itself (a link: edits show wherever it opens). The Ring card's list, a library ring's
   drag, a ring dragged from the nav and the nav's menu all add one through addFromRecipe ---------- */
// "Web copy", or "Web copy 2"… when a ring has that name already (cut to fit 28)
const copyName = g => {
  const nm = g.name || 'Untitled ring', taken = new Set(S.settings.rings.map(r => launchKey(r.name)));
  for (let k = 1; ; k++) {
    const tail = k === 1 ? ' copy' : ` copy ${k}`, n = trunc(nm, 28 - tail.length) + tail;
    if (!taken.has(launchKey(n))) return n;
  }
};
const subRecipe = (src, link, name = src.name || 'Untitled ring') => ({ id: 'folder', auto: true, icon: 'ring', title: name, desc: '', short: '', group: '',
  build: (c, m, o, rg) => {
    let g = link ? ringById(src.id) : null;
    if (!link && rg) { g = copyRing(src, name); S.settings.rings.push(g); }   // (no rules: its pill opens it)
    return { label: g ? g.name : name, steps: [{ type: 'ring', ring: g ? g.id : '' }] };
  } });
/* A link from rg to g: never to rg itself or a ring it sits in (a loop), nor to the ring of the folder pill being replaced
   (Replace takes that ring away) */
const canLink = (g, rg) => !ringKin(rg, g) && !(S.replaceId && folderTarget(rg.pills.find(x => x.id === S.replaceId)) === g);
/* What ring rg can take as a sub ring, in groups: an empty one; a copy of any ring; a link to another; a library ring's copy */
function subRingItems(rg) {
  const nm = g => g.name || 'Untitled ring', rs = S.settings.rings;
  return [[{ label: 'Empty', icon: 'ring', r: RECIPES.find(x => x.id === 'folder') }],
    rs.map(g => ({ label: `Copy of ${nm(g)}`, icon: 'dup', r: subRecipe(g, false, copyName(g)) })),
    rs.filter(g => canLink(g, rg)).map(g => ({ label: `Link to ${nm(g)}`, icon: 'link', r: subRecipe(g, true) })),
    S.settings.library.rings.map(L => ({ label: nm(L), icon: 'library', r: subRecipe(L, false) }))].filter(g => g.length);
}
function subRingList(anchor, rg) {
  if (popupOpenFor(anchor)) { closePopup(true); return; }
  const groups = subRingItems(rg).map(items => ({ items: items.map(it => ({ ...it, icon: () => ico(it.icon, 16) })) }));
  openList(anchor, optList({ mode: 'menu', label: 'Ring', groups: () => groups,   // (a search shows above 7 rows)
    onPick: it => { closePopup(true); addFromRecipe(it.r, rg, Infinity); } }));
}
/* A ring dragged from the nav onto the ring: the drop asks Copy here or Link here (a link as canLink allows) */
const navDrag = g => (S.page !== 'rings' || S.pillId || S.shelf || !curRing() ? null : { recipe: { r: subRecipe(g, true), opt: null },   // (the float: the ring's own name)
  ask: [{ label: 'Copy here', icon: 'dup', r: subRecipe(g, false, copyName(g)) }, canLink(g, curRing()) && { label: 'Link here', icon: 'link', r: subRecipe(g, true) }].filter(Boolean) });
/* A recipe's pill, for a ring of that kind (ringKind), in no place yet; a library pill's is a copy with no key (libItem) */
const recipePill = (r, kind, option, rg) => {
  const b = r.build(kind, firstModelId(), option, rg);
  return b.whole ? normPill(libItem(b.whole))
    : normPill({ label: b.label, icon: recipeIcon(r), iconSet: false, input: b.input || 'none', hint: b.hint || '', steps: b.steps, ...(b.dial ? { dial: b.dial } : {}) });
};
/* at: where the new pill goes: left out (Infinity), the end of the ring; a number, that place in the ring's order (a drop);
   null (or the quick tap's New tap pill…), a pill that isn't in the ring, as a card dropped on the centre makes. Replace
   puts it where the old one was (and its quick tap). A recipe's pill wears the recipe's icon. */
function addFromRecipe(r, rg, at = Infinity, option, open, subGo) {
  const old = S.replaceId && rg.pills.find(x => x.id === S.replaceId);
  // Replace on a folder pill: its sub ring nothing else opens goes with it, as Remove has it (empty: along; with pills:
  // asked, Keep the ring or Replace both). subGo: that answer, the ring to drop or false
  const own = old && subGo === undefined && ownSub(old);
  if (own && own.pills.length) {
    const n = own.pills.length;
    openModal({ at: document.activeElement, title: `Replace “${trunc(pillName(old), 24)}”?`, body: h('p', { style: 'color:var(--t2)' }, `Its ring has ${n} pill${n === 1 ? '' : 's'}.`),
      actions: [{ label: 'Cancel', kind: 'ghost' }, { label: 'Keep the ring', onClick: () => { addFromRecipe(r, rg, at, option, open, false); } },
        { label: 'Replace both', kind: 'danger solid', onClick: () => { addFromRecipe(r, rg, at, option, open, own); } }] });
    return null;
  }
  if (own) subGo = own;
  const off = at == null || S.addTap;
  const make = () => recipePill(r, ringKind(rg), option, rg);
  // a full ring takes no more, before the recipe makes anything (a folder pill's ring). A card's click may save its pill
  // to the library instead; not the Ring card (its ring would have no way in), Blank or a library card (it is there)
  if (!old && S.addTap && tapStuck(rg)) { tapFull(rg); if (!S.shelf) S.addTap = false; return null; }   // (a new tap pill: the old one needs a place in the ring)
  if (!old && !off && !ringRoom(rg)) {
    if (at === Infinity && !['folder', 'blank', 'lib'].includes(r.id)) { const p = make(); offerLibrary(rg, p, () => libraryAdd(p, ': the ring is full')); }
    else ringFull();
    return null;
  }
  undoBreak();
  const p = make();
  let moved = '';
  if (old) {
    p.slot = old.slot;
    rg.pills.splice(rg.pills.indexOf(old), 1, p);
    if (rg.tap === old.id) rg.tap = p.id;
    if (subGo) S.settings.rings = S.settings.rings.filter(g => g !== subGo);   // (no rules: a sub ring has none)
  } else if (off) {
    rg.pills.push(p);
    if (S.addTap) { moved = retireTap(rg); rg.tap = p.id; }
  } else insertPill(rg, p, at);
  const was = S.shelf;
  S.shelf = false; S.replaceId = ''; S.addTap = false;
  touch();
  if (open != null ? open : r.open) {
    openPill(p.id, true);
    if (r.abbrev) { const b = $('.pp-hk .ab-add'); if (b) b.click(); }   // (the focus it takes keeps openPill's off the name)
    return p;
  }
  paintRing(); paintShelf(was);
  const el = $(`.rpill[data-id="${CSS.escape(p.id)}"]`);
  if (el) { el.classList.add('new'); el.focus({ preventScroll: true }); }
  const folder = pillSteps(p).find(st => st.type === 'ring');
  toast({ text: old ? `Replaced “${trunc(pillName(old), 16)}” with “${trunc(pillName(p), 16)}”`
      : `Added “${trunc(pillName(p), 22)}”${folder ? ' and its ring' : ''}${moved ? `; ${moved}` : ''}`,
    ms: 4000, action: folder ? { label: 'Open its ring', onClick: () => openRing(folder.ring) }
      : { label: 'Edit', onClick: () => openPill(p.id) } });
  return p;
}

/* ---------- The library (S.settings.library, state.js normLibrary): pills and rings kept out of every ring. Save to
   library and Move to library put them in, the Add pill shelf's Library cards bring them back, a card's menu removes one.
   The library is saved at once; what it brings into a ring is the ring's change, held like any other ---------- */
// a copy of its own: a new id, no place in a ring, no shortcut (a key or gesture belongs to one pill)
const libItem = p => { const c = clone(p); c.id = uid(); c.slot = ''; delete c.hotkey; delete c.gesture; delete c.abbrev; return c; };
// a pill and its copies compare equal: what libItem and a place in a ring change left out
const libKey = ({ id, slot, hotkey, gesture, abbrev, ...p }) => canonSteps(p);
// note: what the toast adds (why it went there)
function libraryAdd(p, note = '') {
  // the same pill twice is one card (Save to library pressed again)
  const item = libItem(p);
  if (S.settings.library.pills.some(q => libKey(q) === libKey(item))) { toast({ text: `“${trunc(pillName(p), 22)}” is in the library already`, ms: 4000 }); return; }
  S.settings.library.pills.push(item);
  touch(); paintShelf();
  toast({ text: `Saved “${trunc(pillName(p), 22)}” to the library${note}`, ms: 4000 });
}
/* Out of its ring and into the library: not deleted */
function moveToLibrary(p) {
  const rg = ringOfPill(p.id), item = libItem(p), idx = rg.pills.indexOf(p), at = ringOrder(rg).indexOf(p), wasTap = rg.tap === p.id;
  undoBreak();
  // (one card per pill: a copy the library has already stands for it)
  if (!S.settings.library.pills.some(q => libKey(q) === libKey(item))) S.settings.library.pills.push(item);
  rg.pills.splice(idx, 1);
  if (wasTap) rg.tap = 'ring';
  if (S.pillId === p.id) S.pillId = '';
  touch(); paintRings();
  // Undo: the pill itself back at its place (as deletePill's), then out of the library
  toast({ text: `Moved “${trunc(pillName(p), 22)}” to the library`, ms: 7000, action: { label: 'Undo', onClick: () => {
    if (!S.settings.rings.includes(rg) || rg.pills.includes(p)) return;
    // the ring filled up meanwhile: the pill stays in the library (out of the ring it would be out of reach)
    if (at >= 0 && !wasTap && !ringRoom(rg)) { toast({ text: `The ring is full: “${trunc(pillName(p), 22)}” stays in the library`, ms: 4000 }); return; }
    undoBreak();
    p.slot = '';
    rg.pills.splice(Math.min(idx, rg.pills.length), 0, p);
    if (at >= 0) insertPill(rg, p, at);
    if (wasTap) rg.tap = p.id;
    const lib = S.settings.library.pills, i = lib.indexOf(item);
    if (i >= 0) lib.splice(i, 1);
    touch(); if (S.page === 'rings') paintRings();
  } } });
}
/* A ring with its rules (they name the copy), so it opens as it did when it comes back */
// a library ring without its ids (its pills', its rules', the tap as a place), so the same ring saved twice compares equal
const ringKey = g => canon({ ...g, id: '', tap: g.pills.findIndex(p => p.id === g.tap), pills: g.pills.map(p => ({ ...p, id: '' })), rules: (g.rules || []).map(r => ({ ...r, id: '', ring: '' })) });
function ringToLibrary(rg) {
  const g = copyRing(rg, rg.name || 'Untitled ring');
  g.rules = rulesFor(rg.id).map(r => ({ ...clone(r), id: uid('rule'), ring: g.id }));
  if (S.settings.library.rings.some(L => ringKey(L) === ringKey(g))) { toast({ text: `“${trunc(g.name, 22)}” is in the library already`, ms: 4000 }); return; }
  S.settings.library.rings.push(g);
  touch(); paintShelf();
  toast({ text: `Saved “${trunc(g.name, 22)}” to the library`, ms: 4000 });
}
/* A library ring back as a ring of its own (a copy: the library keeps it), its rules before the catch-alls (none, a sub
   ring's: a contains rule, as a new ring gets). Saved as it's made, as a new ring is */
function ringFromLibrary(L) {
  const g = copyRing(L, L.name);
  undoBreak();
  S.settings.rings.push(g);
  let at = catchAllAt(S.settings.rules, L.rules.some(r => r.when === 'files'), L.rules.some(r => r.at));
  for (const r of L.rules.length ? L.rules : [{ when: 'contains' }]) S.settings.rules.splice(at++, 0, normRule({ ...clone(r), id: uid('rule'), ring: g.id }));
  orderRings();
  touch(); keepPlaces(); paintRings();
  toast({ text: `Added the ring “${trunc(g.name, 22)}”`, ms: 4000, action: { label: 'Open', onClick: () => openRing(g.id) } });
}
/* A library pill's editor: it has no ring to open in, so it's its key alone, the same shared control. Saved at once, as
   the library is */
function libraryKey(item) {
  const id = nid('lk');
  openModal({ title: pillName(item), at: document.activeElement, body: h('div.pp-row', h('span.pp-l', { id }, 'Key'), shortcutControl(item, { title: () => pillName(item), labelledby: id, keysOnly: true }).el),
    actions: [{ label: 'Done', kind: 'primary' }] });
}
function libraryRemove(c) {
  const list = c.ring ? S.settings.library.rings : S.settings.library.pills, x = c.ring || c.item, i = list.indexOf(x);
  if (i < 0) return;
  list.splice(i, 1);
  touch(); paintShelf();
  toast({ text: `Removed “${trunc(c.title, 22)}” from the library`, ms: 7000, action: { label: 'Undo', onClick: () => {
    list.splice(i, 0, x); touch(); paintShelf();
    if (S.page === 'shortcuts' && !S.pillId) renderPage(pageScroll());   // (its row on Shortcuts' list again)
  } } });
}
// a library pill as a shelf recipe: addFromRecipe takes it whole (its look, colour, show it when …)
const libRecipe = item => ({ id: 'lib', title: pillName(item), desc: '', short: '', group: '', build: () => ({ whole: item }) });
const libCards = () => S.settings.library.pills.map(item => ({ title: pillName(item), r: libRecipe(item), item }))
  .concat(S.settings.library.rings.map(L => ({ title: L.name || 'Untitled ring', ring: L })));

const recipeIcon = r => (r.auto || !r.lib ? 'auto' : r.lib);

/* ---------- Share a pill as text: {"rondellPill": 3, pill, models}. models: the presets its AI steps use, so a pasted pill
   finds the matching model here (same provider and model, else the provider's first, else the first) ---------- */
/* A copy of p to share, and whether its keys and pictures stayed here */
function sharePill(p) {
  const pill = clone(p);
  delete pill.id; delete pill.hotkey; delete pill.gesture; delete pill.abbrev; delete pill.slot; delete pill.dontAskFiles;
  pill.steps = normSteps(pill.steps);
  // an uploaded icon's name is the user's file name, and shared text gets public: the automatic icon instead, and a note says so
  const icons = String(pill.icon).startsWith('file:');
  if (icons) pill.icon = 'auto';
  // pictures put into Ask AI's questions stay here (text, not images, is what's shared): a note says so. First: their base64 reads as keys
  let pics = false;
  const walk = list => (list || []).forEach(st => { if (st.pics) pics = true; delete st.pics; LANES.forEach(([, k]) => walk(st[k])); });
  walk(pill.steps);
  window.RondellAgent.dropNoteTitles(pill.steps);   // (before the keys: a title that reads as one isn't "Keys left out")
  // an API call's keys, and anything key-shaped anywhere in the pill, stay here: a note says so ({key.name} references go
  // along). Not its icon's or a program's name, however long: stripped, a program's would hide the pill there
  const names = [pill, pill.showIf, pill.under].filter(o => o && o.apps).map(o => [o, 'apps', o.apps]).concat([[pill, 'icon', pill.icon]]);
  names.forEach(([o, k]) => { o[k] = ''; });
  const keys = [window.RondellAgent.blankApis(pill.steps), window.RondellAgent.stripKeys([pill]), window.RondellAgent.blankShared(pill)].some(Boolean);
  names.forEach(([o, k, v]) => { o[k] = v; });
  return { pill, keys, pics, icons };
}
const shareModels = pills => [...new Set(pills.flatMap(p => keptSteps(p.steps).filter(s => s.model).map(s => s.model)))].map(modelById).filter(Boolean).map(m => ({ id: m.id, name: Agent.stripKeyShapes(m.name), provider: m.provider, model: m.model }));
const keyInName = models => models.some(m => m.name !== modelById(m.id).name);
const shareNote = (pics, icons, keys, left) => {
  const notes = [pics && 'Pictures in questions aren’t copied', icons && 'Uploaded icons aren’t copied', keys && 'Keys left out', left && 'Pills only a key opens aren’t copied'].filter(Boolean);
  return notes.length ? { note: notes.join('. ') } : {};
};
/* The most actions a shared pill has. A paste opens it in the editor, whose cost grows with the cube of its steps: 40 Converts
   of {result} take 70 ms, 400 a minute, and 128 KB holds 2,500 */
const SHARE_STEPS_MAX = 100;
const tooLong = pills => pills.some(p => keptSteps(p.steps).length > SHARE_STEPS_MAX);
function pillShareText(p) {
  const { pill, keys, pics, icons } = sharePill(p), models = shareModels([pill]);
  return JSON.stringify({ rondellPill: 3, ...shareNote(pics, icons, keys || keyInName(models)), pill, models }, null, 2);
}
/* A ring as text: {"rondellRing": 1, note?, ring, subRings?, opens?, models?}, each ring {name, pills, tap?, iconsOnly?,
   look?, sound?, hideCursor?, pick?, notApps?}. There are no slots: pills are in ring order, a tap-only tap last, and tap is
   an index into them. A sub ring also has a ref, which ring steps name instead of its id. opens: the ring's rules that can
   match, in order, each as saved less its id, ring, model (one on this PC: Jev there) and a monitor or drawn area (at a
   corner or an edge stays); keys and gestures never travel
   (N120). Text from before opens has opensIn, the apps alone. null: a ring step leads back to a ring on its way there */
const RING_SHARE_MAX = 128 * 1024;
const utf8Size = text => new TextEncoder().encode(text).length;
function ringShareText(g) {
  const refs = new Map(), subRings = [], path = new Set(), shared = [];
  let pics = false, icons = false, keys = false, left = false;
  const share = rg => {
    const tapPill = rg.pills.find(p => p.id === rg.tap && !p.slot), src = [...ringOrder(rg), ...(tapPill ? [tapPill] : [])];
    left ||= src.length < rg.pills.length;   // only a key opens those, and keys don't travel: they'd be out of reach
    const pills = src.map(p => { const s = sharePill(p); pics ||= s.pics; icons ||= s.icons; keys ||= s.keys; return s.pill; });
    shared.push(...pills);
    path.add(rg);
    for (const st of pills.flatMap(p => keptSteps(p.steps))) {
      if (st.type !== 'ring') continue;
      const to = ringById(st.ring);
      if (path.has(to)) return null;
      if (to && !refs.has(to)) {
        const sub = { ref: `s${refs.size + 1}` };
        refs.set(to, sub.ref);
        subRings.push(sub);
        const body = share(to);
        if (!body) return null;
        Object.assign(sub, body);
      }
      st.ring = to ? refs.get(to) : '';   // (a ring that's gone: paste drops the step)
    }
    path.delete(rg);
    const tap = src.findIndex(p => p.id === rg.tap);
    const { position, spot, ...look } = rg.look;   // a new ring starts at the cursor (newRingStyle)
    const name = Agent.stripKeyShapes(rg.name);
    keys ||= name !== rg.name;
    return { name, pills, ...(tap < 0 ? {} : { tap }), ...(rg.iconsOnly ? { iconsOnly: true } : {}), look, sound: rg.sound, hideCursor: rg.hideCursor, pick: rg.pick,
      ...(rg.notApps && rg.notApps.length ? { notApps: rg.notApps } : {}) };
  };
  const ring = share(g);
  if (!ring) return null;
  // a monitor or a drawn area is this PC's own: left behind, and a rule it alone kept from matching everywhere with it
  const opens = rulesFor(g.id).filter(canMatch).flatMap(r => {
    const { id, ring, model, ...o } = saveRule(r);
    if (!o.at || ['corner', 'edge'].includes(o.at.area)) return [o];
    delete o.at;
    return takesOver(o) ? [] : [o];
  }), models = shareModels(shared);
  return JSON.stringify({ rondellRing: 1, ...shareNote(pics, icons, keys || keyInName(models), left), ring, ...(subRings.length ? { subRings } : {}), ...(opens.length ? { opens } : {}), ...(models.length ? { models } : {}) }, null, 2);
}
async function copyText(text) {
  try { await navigator.clipboard.writeText(text); } catch (e) { host.post({ op: 'clipboard', text }); }
}
const copyShared = (text, note) => {
  copyText(text);
  toast(note ? { text: `Copied. ${note}`, ms: 4000 } : { text: 'Copied', ms: 2000 });
};
function copyPillText(p) {
  if (tooLong([p])) { toast({ text: `This pill has too many actions to copy as text: the limit is ${SHARE_STEPS_MAX}`, ms: 4000 }); return; }
  const text = pillShareText(p), size = utf8Size(text);
  if (size > RING_SHARE_MAX) { toast({ text: `This pill is too big to copy as text: ${Math.ceil(size / 1024)} KB, the limit is 128 KB`, ms: 4000 }); return; }
  copyShared(text, JSON.parse(text).note);
}
function copyRingText(g) {
  const text = ringShareText(g);
  if (text == null) { toast({ text: 'This ring’s sub rings open each other, so it can’t be copied as text', ms: 4000 }); return; }
  const size = utf8Size(text);
  if (size > RING_SHARE_MAX) { toast({ text: `This ring is too big to copy as text: ${Math.ceil(size / 1024)} KB, the limit is 128 KB`, ms: 4000 }); return; }
  const { note, ring, subRings = [] } = JSON.parse(text);
  if (subRings.length > SUB_RINGS_MAX) { toast({ text: `This ring has too many sub rings to copy as text: the limit is ${SUB_RINGS_MAX}`, ms: 4000 }); return; }
  if (tooLong([ring, ...subRings].flatMap(x => x.pills))) { toast({ text: `This ring has a pill with too many actions to copy as text: the limit is ${SHARE_STEPS_MAX}`, ms: 4000 }); return; }
  copyShared(text, note);
}
const launchKey = name => abbrevTrim(String(name || '')).toLowerCase();   // (White_Space, as Rust's trim: JS's keeps U+0085)
/* How many rings ('ring' | 'link': by name) or pills ('pill': by label) of rings that are on a launch name matches:
   Rust's launch lookup (pure::one_named) matches the same way (trimmed, any case), and a name two share opens nothing */
function launchMatches(kind, name) {
  const k = launchKey(name), rings = S.settings.rings.filter(g => g.off !== true);
  const names = kind === 'pill' ? rings.flatMap(g => g.pills.map(p => p.label)) : rings.map(g => g.name);
  return names.filter(x => launchKey(x) === k).length;
}
/* Copy command / Copy link (ring and pill menus): the host builds `rondell.exe --ring|--pill "<name>"` or rondell://ring/<name>
   and copies it; a name another shares is still copied, with a warning */
function copyLaunch(kind, name) {
  host.post({ op: 'copyLaunch', kind, name });
  toast({ text: launchMatches(kind, name) > 1 ? (kind === 'pill' ? 'Another pill has this name' : 'Another ring has this name') : 'Copied', ms: 2000 });
}
/* Each step of a normalized pill, in its order, with what it risks, as the agent preview flags it (Agent.riskOf). The lanes
   an Ask AI keeps hidden count: removing a question makes them live, and nothing reviews that edit. So every step is judged
   as if they may run (their steps and what they write), and a live one by what runs now too: an entry for each line that
   says something else. led: it reads a value the pill writes. kept: reviewKept, what the pills under review keep */
// each step's lanes, as [the step that holds it, which lane]
const lanePaths = (list, path = [], out = new Map()) => {
  for (const s of list || []) { out.set(s, path); LANES.forEach(([, k], side) => lanePaths(s[k], [...path, [s, side]], out)); }
  return out;
};
const oppositeLanes = (a, b) => a.some(([s, side]) => b.some(([t, other]) => s === t && side !== other));
function stepRisks(p, kept) {
  const cat = { makes: S.makes }, sets = Agent.setsOf(p.steps, setId, laneStep, false, cat, kept), woken = Agent.setsOf(p.steps, setId, laneStep, true, cat, kept), live = new Set(pillSteps(p));
  const judge = (st, before, lead) => ({ st, sets: lead, r: Agent.riskOf(st, before.some(s => s.type === 'screenshot'), undefined, lead, cat, before) || Agent.shareRisk(st, lead), led: Agent.isLed(st, lead) });
  const said = keptSteps(p.steps).flatMap((st, i, all) => {
    const before = all.slice(0, i), awake = judge(st, before, woken), cost = Agent.costOf(st, cat);
    if (!live.has(st)) return [{ ...awake, cost }];
    const now = judge(st, before.filter(s => live.has(s)), sets);   // (a hidden step doesn't run before it)
    return [{ ...now, cost, led: now.led || awake.led }, ...(awake.r && awake.r !== now.r ? [awake] : [])];
  });
  // keys in several steps add up to one chain, whichever lane they're in: one line, on the first (shown; led: it's vouched for only with its whole pill).
  // Only if two of them can run together: an If's yes and its no never both do
  const pressed = keptSteps(p.steps).filter(st => st.type === 'keys' && st.keys), paths = lanePaths(p.steps);
  if (pressed.every((a, i) => pressed.every((b, j) => j <= i || oppositeLanes(paths.get(a), paths.get(b))))) return said;
  const shown = { type: 'keys', keys: pressed.map(st => String(st.keys)) };
  return said.filter(e => e.st === pressed[0] || !pressed.includes(e.st)).map(e => (e.st === pressed[0] ? { ...e, r: 'Presses keys', shown, led: true } : e));
}
// (a pill here keeps its values too: one share can keep what a later one opens)
const reviewKept = pills => Agent.keptOf([...new Set([...pills, ...herePills()])].map(p => p.steps), setId, laneStep, { makes: S.makes });
/* Each step of these pills by its JSON, with the lines it has in them; .pills: each pill's steps by their JSON */
function knownRisks(pills) {
  const known = new Map(), kept = reviewKept(pills);
  known.pills = new Set(pills.map(p => canonSteps(p.steps)));
  for (const p of pills) for (const { st, r } of stepRisks(p, kept)) {
    const k = canonSteps(st);
    (known.get(k) || known.set(k, new Set()).get(k)).add(r);
  }
  return known;
}
/* Steps that act on the computer, one line per pill and kind. pills are normalized; known: the steps already here
   (knownRisks), which an import doesn't flag again for what they say here; high (a Set) gets the lines a review must never
   fold (lowRisk) */
function riskNotes(pills, known, high = new Set()) {
  const out = [], kept = reviewKept(pills);
  // (a new Set that keeps a value changes what a pill reads, however much of that pill is here)
  const keepsNew = pills.some(p => keptSteps(p.steps).some(st => st.type === 'set' && st.keep && !(known && known.has(canon(st)))));
  for (const p of pills) {
    const whole = !keepsNew && !!known?.pills?.has(canonSteps(p.steps));
    const say = (r, st, sets) => {
      const line = `${trunc(pillName(p), 24)}: ${namedRisk(r, st, sets)}`;
      out.push([riskRank(r), line]);
      if (!lowRisk(r)) high.add(line);
    };
    for (const { st, r, cost, led, sets, shown } of stepRisks(p, kept)) {
      const here = known && known.get(canonSteps(st));
      if (cost && !here) say(cost, st);
      // a step already here is new to review when this pill may change what it does: a value a step gives (its line may read
      // as it says here), so it's vouched for only with its whole pill; a Screenshot, what a Convert's {result} is
      if (!r || (here && here.has(r) && (whole || (!led && !Agent.readsSteps(st))))) continue;
      say(r, shown || st, sets);
    }
  }
  return [...new Set(out.sort((a, b) => a[0] - b[0]).map(x => x[1]))];
}
/* A risk as a ring's review says it: the program by what the step says, without its options, a whole path so a name can't
   hide its folder (Runs C:\Tools\x.exe, Opens D:\a.pdf) */
const namedRisk = (r, st, sets) => {
  if (r === 'Runs a program' && st.type === 'run') return Agent.runLine(st, sets);
  if (st.type === 'open' && /^Opens \S+:$/.test(r)) return Agent.schemeLine(st, sets);
  if (r === 'Presses keys') return Agent.keysLine(st);
  if (st.type === 'actions') return Agent.actionsLine(st);
  if (['readfile', 'append', 'savefile'].includes(st.type)) return Agent.fileLine(r, st);
  const v = r === 'Runs a program' ? st.app : r === 'Opens a file or program' ? st.url : '';
  const what = String(v || '').trim().replace(/^(["'])(.*)\1$/s, '$2').replace(/\s+/g, ' ').trim();
  return what ? `${r.split(' ')[0]} ${what}` : r;
};
/* A ring's risks, across the pills of it and its sub rings: one line per distinct risk with how many pills have it (a ring
   of 30 pills would bury the rest under one line each); named programs stay apart. high as riskNotes' */
function ringRiskNotes(pills, high = new Set()) {
  const seen = new Map(), kept = reviewKept(pills);   // a line → { who: the pills with it, hi: it may never fold }
  for (const p of pills) {
    const say = (r, st, sets) => {
      const line = namedRisk(r, st, sets);
      if (!seen.has(line)) seen.set(line, { who: new Set(), hi: !lowRisk(r), rank: riskRank(r) });
      seen.get(line).who.add(p);
    };
    for (const { st, r, cost, sets, shown } of stepRisks(p, kept)) {
      if (cost) say(cost, st);
      if (r) say(r, shown || st, sets);
    }
  }
  return [...seen].sort((a, b) => a[1].rank - b[1].rank).map(([line, { who, hi }]) => {
    const out = who.size > 1 ? `${line}: ${who.size} pills` : line;
    if (hi) high.add(out);
    return out;
  });
}
/* A value a Set keeps is by id and shared by every pill (kept.rs), so a share that keeps one changes what a pill staying
   here reads: where it goes, what it sends. stays: those pills; known: as riskNotes', a Set already here brings nothing new
   unless it reads what a step gives */
function keptNotes(pills, stays, known) {
  const names = new Map(), vals = new Map(), who = new Map();
  for (const st of pills.flatMap(p => keptSteps(p.steps))) if (st.type === 'set' && st.keep && setId(st.name) && !(known && known.has(canon(st)) && !Agent.readsSteps(st))) {
    names.set(setId(st.name), st.name);
    (vals.get(setId(st.name)) || vals.set(setId(st.name), new Set()).get(setId(st.name))).add(String(st.value ?? ''));
  }
  for (const q of stays) for (const st of keptSteps(q.steps)) for (const v of Agent.varsOf(st)) if (names.has(v)) (who.get(v) || who.set(v, new Set()).get(v)).add(q);
  // what it changes it to, a link by its host: the line stays short and that's where it goes. In run order
  const said = v => (/^\s*(https?:|www\.)/i.test(v) ? Agent.hostOf(v) : `“${trunc(v.replace(/\s+/g, ' ').trim(), 40)}”`);
  return [...who].map(([id, readers]) => {
    const list = [...new Set([...vals.get(id)].map(said))], what = `“${trunc(names.get(id), 24)}” to ${list.slice(0, 4).join(' or ')}${list.length > 4 ? ' or more' : ''}`;
    return readers.size > 1 ? `Changes ${what}, which ${readers.size} of your pills read` : `Changes ${what}, which your pill “${trunc(pillName([...readers][0]), 24)}” reads`;
  });
}
/* A risk a review may fold into "+N more": reading a file, a GET that sends nothing of the user's, a fixed link, a key the
   engine refuses; every other one acts on the PC or sends something out. Judged before the pill's name is put in front */
const lowRisk = r => /^(Reads a file|Sends a request to |Opens the website |Puts a model's key in its body)/.test(r);
// a review's order: what runs, what can't be read, words on screen (a flood of them can't bury the rest), what may fold. Judged
// before the pill's name goes in front, so a name can't move a line
const riskRank = r => (/^(Runs |Opens a file|Writes to Startup|Writes a script|Presses keys)/.test(r) ? 0 : lowRisk(r) ? 3 : /^(Pastes|Copies) “/.test(r) ? 2 : 1);
/* The saved keys a pasted or imported pill's API calls name ({key.github}): one this PC has (named or a provider's) is
   "Uses your key github (sent to api.github.com)", its host (a pill that sends a reply on can echo it); one it lacks
   "Needs a key named github for api.github.com", the host the step's address sends to. A key in a sent body only when
   the engine takes it there (agent.js bodyKeyRefused; a refused one riskNotes names). high as riskNotes': a key this PC has
   never folds */
function needKeyNotes(pills, high = new Set()) {
  const out = [];
  for (const p of pills) for (const st of keptSteps(p.steps)) {
    if (st.type !== 'api') continue;
    const host = Agent.hostOf(st.url).replace(/:\d+$/, '');
    const sends = /^(POST|PUT|PATCH|DELETE)$/i.test(String(st.method || '').trim());
    for (const k of sends ? ['url', 'headers', 'body'] : ['url', 'headers']) for (const m of String(st[k] || '').matchAll(/\{key\.([a-z][a-z0-9_]*)\}/g)) {
      if (k === 'body' && Agent.bodyKeyRefused(m[1], st.url)) continue;
      const have = keyOf(m[1]);
      if (have && have.has) {
        const line = `Uses your key ${m[1]}${have.host ? ` (sent to ${have.host})` : ''}`;
        out.push(line);
        high.add(line);
      } else out.push(`Needs a key named ${m[1]}${host !== 'a website' ? ` for ${host}` : ''}`);
    }
  }
  return [...new Set(out)];
}
const sharedModelMap = models => {
  const theirs = Array.isArray(models) ? models : [];
  const mine = S.settings.models;
  return id => {
    if (id === 'jev' || mine.some(m => m.id === id)) return id;   // (Jev is no preset, and the engine lets no other model answer questions)
    const t = theirs.find(m => m && m.id === id) || {};
    const same = mine.find(m => m.provider === t.provider && m.model === t.model) || mine.find(m => m.provider === t.provider) || mine[0];
    return same ? same.id : id;
  };
};
/* A shared pill as one of ours, in no place yet. v holds the marker that says how old it is (a pill in a ring: its own) */
function sharedPill(src, v, map) {
  const p = normPill({ ...src, id: undefined, slot: '' });
  delete p.hotkey;
  delete p.gesture;
  delete p.abbrev;
  delete p.dontAskFiles;   // someone else's pill asks before it sends your files
  migratePercents(p.steps);   // shared before how sure a step was became a percent
  if (v.rondellPill <= 2) migratePillKeys(p);   // shared while symbol keys went by US symbol
  for (const st of keptSteps(p.steps)) if (st.model) st.model = map(st.model);
  if (p.icon.startsWith('file:') && !userIconUrl(p.icon)) p.icon = 'auto';
  return p;
}
/* How deep a text's JSON nests. A pasted step keeps fields it doesn't know, and a settings file past serde_json's 128 levels
   fails every later save with no error; what Rondell writes stays far under SHARE_DEPTH */
const SHARE_DEPTH = 40;
function shareDepth(text) {
  let depth = 0, most = 0, inString = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (inString) { if (c === '\\') i++; else if (c === '"') inString = false; }
    else if (c === '"') inString = true;
    else if (c === '{' || c === '[') most = Math.max(most, ++depth);
    else if (c === '}' || c === ']') depth--;
  }
  return most;
}
/* A share's JSON; throws on what isn't. An object with its own toString is the one shape String() throws on, so it counts as
   unreadable; a reviver sees a key unescaped, however it's spelled, which a search of the text wouldn't. Check shareDepth first */
// half a character (a lone surrogate): the host can't read a save that holds one, nor any save after it (settings.rs page_message)
const parseShare = text => JSON.parse(text, (k, v) => { if (k === 'toString' || !k.isWellFormed() || (typeof v === 'string' && !v.isWellFormed())) throw new SyntaxError('odd text'); return v; });
// a ring step to a ring that isn't here goes, so a pasted one can't open a ring of yours. ids: the rings that came with it
const relinkRings = (list, ids) => list.filter(st => st.type !== 'ring' || ids.has(st.ring)).map(st => {
  if (st.type === 'ring') st.ring = ids.get(st.ring);
  for (const [, k] of LANES) if (st[k]) st[k] = relinkRings(st[k], ids);
  return st;
});
function readSharedPill(text) {
  const t = String(text).trim();
  if (shareDepth(t) > SHARE_DEPTH) return { error: 'That text nests too deep.' };
  if (utf8Size(t) > RING_SHARE_MAX) return { error: 'That pill is over the 128 KB limit.' };
  let v;
  try { v = parseShare(t); } catch (e) { return { error: 'That isn’t a shared pill or ring. Copy it again with “Copy as text”.' }; }
  const src = v && v.rondellPill ? v.pill : v;
  if (!src || typeof src !== 'object' || Array.isArray(src) || !Array.isArray(src.steps)) return { error: 'That text has no pill or ring in it.' };
  const pill = sharedPill(src, v, sharedModelMap(v.models));
  if (oddSteps([pill])) return { error: 'That pill has an action this Rondell doesn’t know.' };
  pill.steps = relinkRings(pill.steps, new Map());
  return tooLong([pill]) ? { error: 'That pill has too many actions.' } : { pill };
}
const plainObj = v => !!v && typeof v === 'object' && !Array.isArray(v);
// the pill editor throws on a step whose type isn't text; a type it doesn't know opens fine, as a card with no fields.
// Walked on the pills as made, so what's judged is what lands: normSteps drops lanes it doesn't keep
const oddSteps = pills => pills.flatMap(p => keptSteps(p.steps)).some(st => !plainObj(st) || typeof st.type !== 'string');
const EXE_NAME = /^[^\\/:*?"<>|\x00-\x1f]+\.exe$/i;   // a Windows file name, no path, in any language's letters
const SUB_RINGS_MAX = 64, OPENS_MAX = 32;
/* A shared rule (ringShareText's opens) as normRule takes it: each field its own type, or left out */
function sharedRule(o) {
  const str = x => (typeof x === 'string' ? x : ''), list = x => [].concat(x ?? []);
  const crit = plainObj(o.criteria) ? Object.fromEntries(['true', 'false'].filter(k => str(o.criteria[k])).map(k => [k, o.criteria[k]])) : {};
  return normRule({ when: o.when, values: list(o.values).filter(x => typeof x === 'string'), pattern: str(o.pattern), kind: o.kind, types: o.types,
    question: str(o.question), sure: typeof o.sure === 'number' && o.sure > 0 && o.sure <= 1 ? o.sure : 0.8, ...(Object.keys(crit).length ? { criteria: crit } : {}),
    apps: list(o.apps), sites: list(o.sites), at: o.at, under: o.under });
}
/* A shared ring (ringShareText) ready for addSharedRing, or {error}; null: the text isn't one, for readSharedPill to answer.
   Only the ring and the sub rings it can reach are checked and made. Changes no settings: the user may still cancel */
function readSharedRing(text) {
  const t = String(text).trim();
  if (shareDepth(t) > SHARE_DEPTH) return { error: 'That text nests too deep.' };
  let v;
  try { v = parseShare(t); } catch (e) { return null; }
  if (!plainObj(v) || !('rondellRing' in v)) return null;
  if (utf8Size(t) > RING_SHARE_MAX) return { error: 'That ring is over the 128 KB limit.' };
  if (v.rondellRing !== 1) return { error: 'That ring needs a newer Rondell.' };
  const subs = v.subRings == null ? [] : v.subRings;
  const shaped = g => plainObj(g) && Array.isArray(g.pills) && g.pills.every(p => plainObj(p) && Array.isArray(p.steps));
  if (!shaped(v.ring) || !Array.isArray(subs) || !subs.every(g => shaped(g) && g.ref && typeof g.ref === 'string') || new Set(subs.map(g => g.ref)).size < subs.length) return { error: 'That text has no ring in it.' };
  // walked on the pills as made, so what's judged is what lands: normSteps drops lanes it doesn't keep
  const map = sharedModelMap(v.models), byRef = new Map(subs.map(g => [g.ref, g])), made = new Map(), path = new Set();
  const reach = g => {
    const pills = g.pills.map(p => sharedPill(p, p, map));
    made.set(g, pills);
    path.add(g);
    for (const st of pills.flatMap(p => keptSteps(p.steps))) {
      const to = st.type === 'ring' && byRef.get(st.ring);
      if (to && (path.has(to) || (!made.has(to) && !reach(to)))) return false;
    }
    path.delete(g);
    return true;
  };
  if (!reach(v.ring)) return { error: 'That ring’s sub rings open each other.' };
  if (made.size - 1 > SUB_RINGS_MAX) return { error: 'That ring has too many sub rings.' };
  if (oddSteps([...made.values()].flat())) return { error: 'That ring has an action this Rondell doesn’t know.' };
  if (tooLong([...made.values()].flat())) return { error: 'That ring has a pill with too many actions.' };
  // where it opens: its rules (opens); text from before them has only its apps (opensIn), one any rule there
  const apps = v.opensIn == null ? [] : [].concat(v.opensIn);
  const opens = v.opens != null ? v.opens : apps.length ? [{ when: 'any', apps }] : [];
  if (!Array.isArray(opens) || !opens.every(plainObj)) return { error: 'That ring’s rules can’t be read.' };
  if (opens.length > OPENS_MAX) return { error: 'That ring has too many rules.' };
  if (opens.some(o => !knownRule(o.when) || (o.when === 'kind' && !Object.hasOwn(KINDS, o.kind)))) return { error: 'That ring opens on something this Rondell doesn’t know.' };
  const exes = opens.flatMap(o => [...[].concat(o.apps ?? []), ...(plainObj(o.under) && o.under.what === 'app' ? [].concat(o.under.apps ?? []) : [])]);
  const odd = exes.find(x => typeof x !== 'string' || !EXE_NAME.test(x.trim()));
  if (odd !== undefined) return { error: `“${trunc(String(odd), 28)}” isn’t a program name.` };
  const site = opens.flatMap(o => [].concat(o.sites ?? [])).find(x => typeof x !== 'string' || normSites([x]).length !== 1);
  if (site !== undefined) return { error: `“${trunc(String(site), 28)}” isn’t a site.` };
  const ownLook = g => { const { position, spot, ...look } = plainObj(g.look) ? g.look : {}; return look; };   // a new ring starts at the cursor (newRingStyle)
  const ownName = g => trunc(typeof g.name === 'string' ? g.name : '', 28) || 'Ring';
  const ids = new Map([...made.keys()].filter(g => g !== v.ring).map(g => [g.ref, uid('ring')]));
  const rings = [];
  for (const [g, pills] of made) {
    const cap = formCap(normRingLook({ ...S.settings.ringLook, ...ownLook(g) }).formation);
    const tap = Number.isInteger(g.tap) ? pills[g.tap] : null;
    // the text has no slots: every pill is in the ring, but one too many fits when the tap goes out of it. The ring's quick
    // tap still opens the ring: a pasted pill never runs on a tap (N120)
    const out = tap && pills.length === cap + 1 ? tap : null;
    if (pills.length - (out ? 1 : 0) > cap) return { error: `“${ownName(g)}” has ${pills.length} pills, but its layout holds ${cap}.` };
    for (const p of pills) { p.steps = relinkRings(p.steps, ids); p.slot = p === out ? '' : undefined; }
    rings.push(normRing({ off: true, ...(g === v.ring ? {} : { id: ids.get(g.ref) }), name: ownName(g), pills, tap: 'ring', iconsOnly: g.iconsOnly,
      look: ownLook(g), sound: g.sound, hideCursor: g.hideCursor, pick: g.pick, notApps: g.notApps }, S.settings));
  }
  return { ring: rings[0], subRings: rings.slice(1), opens: opens.map(sharedRule) };
}
/* A shared ring as a ring of its own, off until it's turned on, and its sub rings, off too: rondell://ring/<name>, --ring and
   --pill reach any ring that's on. The ring's Active wakes them (wakeSubs). Saved as it's made, as a new ring is */
function addSharedRing(r, shown = g => showRing(g.id)) {
  const rings = [r.ring, ...r.subRings], pills = rings.flatMap(g => g.pills);
  undoBreak();
  for (const g of rings) {
    const was = g.name;
    if (S.settings.rings.some(x => launchKey(x.name) === launchKey(was))) g.name = copyName({ name: was });
    for (const p of pills) if (p.label === was && p.steps.length === 1 && p.steps[0].type === 'ring' && p.steps[0].ring === g.id) p.label = g.name;
    S.settings.rings.push(g);
  }
  // its rules in order before the first catch-all; none: an empty Text with words, to fill in
  const rules = r.opens.length ? r.opens : [normRule({ when: 'contains' })];
  S.settings.rules.splice(catchAllAt(S.settings.rules, rules.some(x => x.when === 'files'), rules.some(x => x.at)), 0, ...rules.map(x => ({ ...x, ring: r.ring.id })));
  orderRings();
  touch(); keepPlaces();
  shown(r.ring);
  toast({ text: `“${trunc(r.ring.name, 22)}” is off until you turn on Active`, ms: 5000 });
}
/* The paste field (Text, the textarea, its error line), Add pill's and New ring's. say(text) shows an error */
function pasteField(tip) {
  const id = nid('f');
  const ta = h('textarea.input.paste-in', { id, rows: 8, placeholder: 'Paste the copied text', spellcheck: 'false' });
  const err = h('p.pat-hint.bad', { role: 'alert' });
  const lab = h('label', { for: id, title: tip }, 'Text');
  return { ta, err, field: h('div.field', lab, ta), say: t => setKids(err, ico('alert', 14), t) };
}
/* Pasted text as want ('ring' | 'pill') with its review (said, keep, notes), or {error}. The other kind is refused, by
   where it goes: a ring comes in by New ring, a pill by Add pill. Changes nothing */
function readPaste(text, want) {
  let r;
  try {
    r = readSharedRing(text);
    // a ring, whole or broken (its error would read as this ring's), isn't Add pill's; too deep to tell: that error
    if (r && want === 'pill' && shareDepth(String(text).trim()) <= SHARE_DEPTH) return { error: 'That’s a ring. Paste it with New ring.' };
    if (!r) {
      r = readSharedPill(text);
      if (!r.error && want === 'ring') return { error: 'That’s a pill. Paste it in Add pill.' };
    }
    if (r.error) return r;
    // a pill from someone else gets the same risk review as the agent's: it can run programs
    const pills = r.ring ? [r.ring, ...r.subRings].flatMap(g => g.pills) : [r.pill], high = new Set();
    const risky = r.ring ? ringRiskNotes(pills, high) : riskNotes(pills, undefined, high);
    // (what's here that it changes: there's only so much of that, so it can go first)
    const kept = keptNotes(pills, herePills());
    kept.forEach(l => high.add(l));
    const lines = [...kept, ...needKeyNotes(pills, high), ...risky];
    r.said = kept.length + risky.length > 0;
    r.keep = lines.filter(l => high.has(l));
    r.notes = lines.filter(l => !high.has(l));
    return r;
  } catch (e) { return { error: 'That text has no pill or ring in it.' }; }   // a field nothing can read
}
/* A rule on any selection, text or none, in any app, site and cursor spot: before the catch-alls it opens instead of every
   other ring there */
const takesOver = r => ['any', 'text', 'nothing'].includes(r.when) && !(r.apps && r.apps.length) && !(r.sites && r.sites.length) && !r.at && !r.under;
/* What a pasted ring opens on: keep, a line with the warning sign for each rule that takes over everywhere and each that asks
   Jev (TypeSafe gets the selection on every press it checks, as riskOf names it); plain, the rest as one line, three at
   most, in the Opens when pane's words ("Opens on links over a title bar", "Opens in excel.exe") */
const KINDS_MANY = { url: 'links', email: 'email addresses', phone: 'phone numbers', address: 'street addresses', date: 'dates and times',
  math: 'math', code: 'code', foreign: 'text in another language', prose: 'ordinary text' };
function opensLines(rules) {
  const can = rules.filter(canMatch), keep = [];
  for (const r of can) {
    if (takesOver(r)) keep.push(`Opens instead of your other rings everywhere${r.when === 'text' ? ' on any text' : r.when === 'nothing' ? ' with nothing selected' : ''}`);
    if (r.when === 'jev') keep.push(`Sends what you select to TypeSafe to decide ${quoted(r.question, 40)}`);
  }
  return { keep: [...new Set(keep)], plain: opensLine(can.filter(r => !takesOver(r) && r.when !== 'jev')) };
}
function opensLine(rules) {
  const on = r => {
    const vs = r.values || [], types = r.types || [];
    const what = r.when === 'kind' ? `on ${KINDS_MANY[r.kind]}` : r.when === 'text' ? 'on any text' : r.when === 'nothing' ? 'with nothing selected'
      : r.when === 'files' ? (types.length ? `on ${trunc(types.join(', '), 30)} files` : 'on files')
      : r.when === 'contains' ? `on text with ${vs.slice(0, 2).map(v => quoted(v, 24)).join(' or ')}${vs.length > 2 ? ' or more' : ''}`
      : r.when === 'regex' ? 'on text that fits a pattern' : '';
    return [what, r.apps ? `in ${r.apps.join(', ')}` : '', r.sites ? `at ${r.sites.join(', ')}` : '', cursorBits(r).join('').trim()].filter(Boolean).join(' ') || 'on anything';
  };
  const all = [...new Set(rules.filter(canMatch).map(on))], shown = all.slice(0, 3), more = all.length - shown.length;
  if (!all.length) return [];
  return [`Opens ${more ? `${shown.join(', ')} or ${more} more` : shown.length > 1 ? `${shown.slice(0, -1).join(', ')} or ${shown.at(-1)}` : shown[0]}`];
}
/* What readPaste found, asked about when there's something to check, then add() */
function reviewPaste(r, add) {
  // (once it's on its rules go before Text and Nothing there: addSharedRing)
  const { keep: opensKeep, plain } = r.ring ? opensLines(r.opens) : { keep: [], plain: [] }, keep = [...opensKeep, ...r.keep];
  if (keep.length || r.notes.length || plain.length) confirmDialog({ title: r.ring ? 'Add this ring?' : 'Add this pill?', review: true, at: document.activeElement, okLabel: 'Add anyway', text: r.said ? 'It can run programs or act on your computer.' : '', keep, plain, warn: r.notes, onOk: add });
  else add();
}
/* A shared pill into rg. A ring is New ring's (newRingDialog) */
function pasteDialog(rg) {
  const f = pasteField('A pill someone shared with “Copy as text”');
  let dlg;
  dlg = openModal({ title: 'Paste a pill', at: document.activeElement, body: [f.field, f.err],
    actions: [{ label: 'Cancel', kind: 'ghost' }, { label: 'Add it', kind: 'primary', keep: true, onClick: () => {
      const r = readPaste(f.ta.value, 'pill');
      if (r.error) { f.say(r.error); return false; }
      dlg.close();
      const add = () => {
        // at the ring's end (or the quick tap); a full ring: the library instead
        if (S.addTap && tapStuck(rg)) { tapFull(rg); return; }
        if (!S.addTap && !ringRoom(rg)) { offerLibrary(rg, r.pill, () => libraryAdd(r.pill, ': the ring is full')); return; }
        undoBreak();
        rg.pills.push(r.pill);
        let moved = '';
        if (S.addTap) { moved = retireTap(rg); rg.tap = r.pill.id; } else insertPill(rg, r.pill);
        S.shelf = false; S.addTap = false;
        touch();
        openPill(r.pill.id);
        toast({ text: `Added “${trunc(pillName(r.pill), 22)}”${moved ? `; ${moved}` : ''}`, ms: 3000 });
      };
      reviewPaste(r, add);
    } }] });
  setTimeout(() => f.ta.focus(), 30);
}
