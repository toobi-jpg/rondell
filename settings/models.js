/* Settings page (its scripts share one scope: see base.js): the shared radios and chipChecks controls, and the Models page: providers (each with its models), API keys, built-in models and the model dialog; System's built-in models group. */
'use strict';

const provRepaint = {};   // provider -> fn that refreshes its key placeholder after the host re-encrypts

function radios({ label, wrapCls, btnCls, options, value, onChange }) {
  let cur = value;
  const wrap = h('div', { class: wrapCls, role: 'radiogroup', 'aria-label': label });
  // an option with disabled: true is dimmed, out of the tab order and skipped by the arrows; title: its tooltip (why)
  const btns = options.map(o => h('button', { type: 'button', role: 'radio', class: btnCls, ...(o.disabled ? { 'aria-disabled': 'true' } : {}), ...(o.title ? { title: o.title } : {}), onclick: () => { if (!o.disabled) pick(o.value, true); } }, o.content));
  const paint = () => {
    const sel = options.findIndex(o => o.value === cur), at = sel >= 0 ? sel : options.findIndex(o => !o.disabled);
    btns.forEach((b, i) => { b.setAttribute('aria-checked', String(i === sel)); b.tabIndex = i === at && !options[i].disabled ? 0 : -1; });
  };
  function pick(v, user) { cur = v; paint(); if (user) onChange(v); }
  wrap.addEventListener('keydown', e => {
    const d = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (!d) return;
    e.preventDefault();
    const i = Math.max(0, options.findIndex(o => o.value === cur));
    let n = i;
    do n = (n + d + options.length) % options.length; while (options[n].disabled && n !== i);
    if (n === i) return;
    pick(options[n].value, true); btns[n].focus();
  });
  append(wrap, btns);
  paint();
  return wrap;
}
/* Choice chips you can pick several of (the If's weekdays): the same chips, each a checkbox; values (an array, kept in the
   options' order) is changed in place */
function chipChecks({ label, wrapCls, options, values, onChange }) {
  const wrap = h('div', { class: wrapCls, role: 'group', 'aria-label': label });
  const paint = () => btns.forEach((b, i) => b.setAttribute('aria-checked', String(values.includes(options[i].value))));
  const btns = options.map(o => h('button.chip', { type: 'button', role: 'checkbox', onclick: () => {
    const on = new Set(values);
    if (on.has(o.value)) on.delete(o.value); else on.add(o.value);
    values.splice(0, values.length, ...options.map(x => x.value).filter(v => on.has(v)));
    paint(); onChange(values);
  } }, o.content));
  append(wrap, btns);
  paint();
  return wrap;
}

function guessEnv(key) {
  // none for Local: a variable that looks like its server's (OLLAMA_API_KEY) is as often a cloud service's key, which
  // must only go to that service
  const re = { anthropic: /anthropic|claude/i, google: /gemini|google/i, openai: /openai/i, typesafe: /typesafe|jev/i }[key]
    || (isCompat(key) && new RegExp(`^${PROVIDERS[key].env}$`, 'i'));
  if (!re) return '';
  const hits = S.env.filter(e => re.test(e.name));
  return (hits.find(e => e.set) || hits[0] || {}).name || '';
}

/* The Antigravity CLI's state (S.agy; Rust's antigravity op): asked when Models opens, once per window for the builder's
   bar, and when the window gets the focus again (people sign in in a terminal). An answer changes only its row and what the
   bar says about who builds, so nothing typed is lost */
let agyWait = false, agyAsked = false;
function askAgy() {
  if (agyWait) return;
  agyWait = agyAsked = true;
  host.post({ op: 'antigravity' });
}
function onAgy(m) {
  agyWait = false;
  if (m.state === S.agy) return;
  S.agy = m.state;
  if (S.paintAgy) S.paintAgy();
  paintAgentBy();
}
const agyHere = () => S.agy === 'in' || S.agy === 'out';
// nothing on the pages shows it while the program isn't there, unless models of it are saved
const agyShown = () => agyHere() || S.settings.models.some(m => m.provider === 'antigravity');

/* In use: its key is there (saved, or its variable set); Local once a model, an address or a key is set up for it,
   Built-in once a model is, the Antigravity CLI also when it's signed in */
function provInUse(k) {
  const has = S.settings.models.some(m => m.provider === k);
  if (noKey(k)) return has || (k === 'antigravity' && S.agy === 'in');
  const p = S.settings.providers[k];
  if (k === 'local') return has || p.keySource !== 'none' || p.baseUrl !== LOCAL_BASE;
  return p.keySource !== 'none' && keyStatus(k).tone === 'ok';
}
/* The rows in their order: Anthropic, Google, OpenAI, Local, Built-in, Antigravity CLI (agyShown), TypeSafe, then the compatible providers that are switched on; the ones in use
   first, then the rest that aren't switched off, then those whose key is Off (Local and those without a key never are), each part in
   that order (sorted as the page paints, so a row never moves while its key is typed) */
function provOrder() {
  const rows = [...PROV_KEYS.filter(k => !isCompat(k) && (k !== 'antigravity' || agyShown())), 'typesafe', ...COMPAT_KEYS.filter(k => S.settings.providers[k].keySource !== 'none')];
  const off = k => !onThisPc(k) && !noKey(k) && S.settings.providers[k].keySource === 'none';
  return [...rows.filter(provInUse), ...rows.filter(k => !provInUse(k) && !off(k)), ...rows.filter(off)];
}
/* The providers (provOrder); the compatible ones that are off fold under More providers, which opens them below it. A row
   picks the provider: its key settings and its models are in the inspector. */
function providersList() {
  const off = COMPAT_KEYS.filter(k => S.settings.providers[k].keySource === 'none');
  const list = h('div.lg', provOrder().map(provRow));
  // the Antigravity CLI's state came: its row alone is painted, or put in its place
  S.paintAgy = () => {
    const at = k => $(`:scope > [data-prov="${k}"]`, list), old = at('antigravity'), had = old && old === document.activeElement, order = provOrder();
    if (!agyShown()) {
      if (!old) return;
      old.remove();   // the program is gone: the first provider takes its place
      if (S.modSel.key === 'antigravity') selectProv(order[0]);
      if (had) at(order[0]).focus({ preventScroll: true });
      return;
    }
    const row = provRow('antigravity');
    if (!old) { list.insertBefore(row, order.slice(order.indexOf('antigravity') + 1).map(at).find(Boolean) || $('.more-b', list)); return; }
    old.replaceWith(row);
    if (had) row.focus({ preventScroll: true });
  };
  if (!off.length) return list;
  let more = null;
  const btn = h('button.lrow.more-b', { type: 'button', 'aria-expanded': 'false', onclick: () => {
    btn.setAttribute('aria-expanded', String(!more));
    if (more) { more.remove(); more = null; return; }
    more = h('div.more-provs', off.map(provRow));
    list.append(more);
    grow(more);
  } }, h('span.ico-c.tile', libIcon('more-horiz', 16)), h('span.nm', 'More providers'), h('span.r', h('span', String(off.length)), h('span.i', libIcon('nav-arrow-right', 14))));
  list.append(btn);
  return list;
}

/* Models: three lists on the canvas (Providers, API keys, Built-in models) and, in the inspector, the picked provider's key
   and its models (Add model under them), a saved key or Voice input's options; Add key sits under its list */
function renderModels(root) {
  const builtinHost = h('div.lg.b-list');
  const keysHost = h('div.lg.keys-list');
  // Under the list it adds to (a page header holds only its title), as File search's Add folder…
  const addKey = h('button.btn.ghost.sm.key-add', { type: 'button', onclick: addApiKey }, ico('plus', 13), 'Add key');
  S.paintBuiltin = () => paintBuiltin(builtinHost);
  S.paintApiKeys = () => { paintApiKeys(keysHost); if (keyInspPaint) keyInspPaint(); };
  const provs = providersList();
  if (!S.modSel || (S.modSel.kind === 'prov' && !provOrder().includes(S.modSel.key) && !S.settings.providers[S.modSel.key]) || (S.modSel.kind === 'key' && !S.settings.apiKeys.includes(S.modSel.entry))) S.modSel = { kind: 'prov', key: provOrder()[0] };
  S.modInsp = h('aside.insp#modInsp', { 'aria-label': 'Selected provider' });
  workbench(root, { title: 'Models', insp: S.modInsp, canvas: h('div.col',
    h('section', h('h3.gh', 'Providers'), provs),
    h('section.keys-sec', h('h3.gh', 'API keys'), keysHost, addKey),
    h('section', h('h3.gh', 'Built-in models'), builtinHost)) });
  paintBuiltin(builtinHost);
  paintApiKeys(keysHost);
  paintModInsp();
  builtinRefresh();
  askAgy();
}
/* What the picked row's inspector shows: a provider's key settings and models, a saved key, or Voice input's options */
function paintModInsp() {
  const sel = S.modSel || {};
  $$('.prov-row, .key-row, .voice-row').forEach(r => r.classList.toggle('sel', sel.kind === 'voice' ? r.classList.contains('voice-row') : sel.kind === 'key' ? r.entry === sel.entry : r.dataset.prov === sel.key));
  if (!S.modInsp || !S.modInsp.isConnected) return;
  keyInspPaint = null;
  if (sel.kind === 'voice') setKids(S.modInsp, voiceInsp());
  else if (sel.kind === 'key') setKids(S.modInsp, keyInsp(sel.entry));
  else setKids(S.modInsp, provInsp(sel.key));
}

/* API keys (settings apiKeys: {name, host, key}): keys an API call names as {key.<name>}, each sent only to its host (N84).
   The value is typed once and saved encrypted (doSave sends it as plainKey; the host answers with the blob); a row picks it,
   its name, host and key are in the inspector */
let keyInspPaint = null;   // repaints the open key's placeholder and title after the host's blob came back
const keyHas = e => !!(e.key || S.apiKeyPending.get(e));
function paintApiKeys(host) {
  const list = S.settings.apiKeys, sel = S.modSel && S.modSel.kind === 'key' ? S.modSel.entry : null;
  setKids(host, list.length ? list.map(e => {
    const st = !keyHas(e) ? 'No key' : !e.host ? 'No host' : '';
    return Object.assign(h('button.lrow.key-row' + (e === sel ? '.sel' : ''), { type: 'button', 'aria-label': `${e.name}${e.host ? ', ' + e.host : ''}${st ? ', ' + st : ''}`,
      onclick: () => { S.modSel = { kind: 'key', entry: e }; paintModInsp(); } },
    h('span.ico-c.tile', ico('key', 16)), h('span.nm.cut', e.name), h('span.m-id', e.host),
    h('span.r', st ? h('span.prow-st', h('i.sdot.warn'), st) : null, h('span.i', libIcon('nav-arrow-right', 14)))), { entry: e });
  }) : h('div.lrow', 'No keys yet'));
}
function addApiKey() {
  let name = 'key';
  for (let n = 2; S.settings.apiKeys.some(e => e.name === name); n++) name = `key_${n}`;
  const e = { name, host: '', key: '' };
  S.settings.apiKeys.push(e);
  S.modSel = { kind: 'key', entry: e };
  touch();
  S.paintApiKeys();
  paintModInsp();
  const inp = $('#keyName');
  if (inp) { inp.focus(); inp.select(); }
}
/* An API call names a key not saved yet (its notice's Add key): Models, with that key added for the call's host and its
   value field focused (leaving a ring or pill with changes asks first) */
function addNamedKey(name, url) {
  askLeave('ring', () => {
    showPage('models');
    let e = S.settings.apiKeys.find(x => x.name === name);
    if (!e) { e = { name, host: keyHost(url).includes('{') ? '' : keyHost(url), key: '' }; S.settings.apiKeys.push(e); touch(); }
    S.modSel = { kind: 'key', entry: e };
    S.paintApiKeys();
    paintModInsp();
    const pw = $('#modInsp input[type="password"]');
    if (pw) pw.focus();
  });
}
function keyInsp(e) {
  const bad = helpTip('', false, 'Name not saved');   // a refused name: a warn mark after the field, its rim
  const say = t => { name.classList.toggle('warn', !!t); sayTip(bad, t); };
  const head = h('b', e.name);
  const changed = () => { head.textContent = e.name; touch(); paintApiKeys($('.keys-list')); };
  const name = h('input.input#keyName', { type: 'text', value: e.name, maxlength: '32', autocomplete: 'off', spellcheck: 'false', title: 'What an API call picks it by',
    onchange: () => {
      const v = keyName(name.value);
      say('');
      if (v === e.name) { name.value = v; return; }
      if (!keyNameOk(v) || S.settings.apiKeys.some(x => x !== e && x.name === v)) { name.value = e.name; say('Pick another name'); shake(name); return; }
      // the pills that name it follow, in the same change (one save)
      renameKeyRefs(e.name, v);
      e.name = v; name.value = v; changed();
    } });
  const hostIn = h('input.input#keyHostIn', { type: 'text', value: e.host, placeholder: 'api.example.com', autocomplete: 'off', spellcheck: 'false', title: 'The only address this key is sent to',
    onchange: () => { const v = keyHost(hostIn.value); hostIn.value = v; if (v !== e.host) { e.host = v; changed(); } } });
  const ph = () => (e.key && !S.apiKeyPending.get(e) ? 'Saved · paste to replace' : 'Paste your key');
  const pw = h('input.input', { type: 'password', autocomplete: 'off', spellcheck: 'false', 'aria-label': 'Key', placeholder: ph(), value: S.apiKeyPending.get(e) || '',
    oninput: () => { const v = pw.value.trim(); if (v) S.apiKeyPending.set(e, v); else S.apiKeyPending.delete(e); changed(); } });
  keyInspPaint = () => { pw.placeholder = ph(); if (document.activeElement !== pw && !S.apiKeyPending.get(e)) pw.value = ''; };
  const remove = h('button.btn.danger.key-remove', { type: 'button', onclick: () => removeApiKey(e) }, ico('trash', 14), 'Remove');
  return [h('div.ins-head', head), h('div.grp-rows',
    h('div.row', h('label', { for: 'keyName' }, 'Name'), h('div.c.grow', h('div.pw-wrap.tip-in', name, bad))),
    h('div.row', h('label', { for: 'keyHostIn' }, 'Host'), h('div.c.grow', h('div.pw-wrap', hostIn))),
    h('div.row', h('label', 'Key'), h('div.c.grow', h('div.pw-wrap', pw)))),
  h('div.insp-foot', remove)];
}
function removeApiKey(e) {
  const done = () => {
    S.settings.apiKeys = S.settings.apiKeys.filter(x => x !== e);
    S.apiKeyPending.delete(e);
    S.modSel = { kind: 'prov', key: provOrder()[0] };
    touch();
    S.paintApiKeys();
    paintModInsp();
    refocus('.key-add');
  };
  // the pills that name it stop working until a key by that name is back: they're listed first
  const users = allPills().filter(p => keyRefsIn(p.steps, e.name));
  if (!users.length) { done(); return; }
  confirmDialog({ at: document.activeElement, title: `Remove ${e.name}?`, text: `${users.length} pill${users.length === 1 ? ' uses' : 's use'} it:`, warn: users.map(p => pillName(p)), okLabel: 'Remove', danger: true, onOk: done });
}
/* Every string anywhere in steps (lanes, an Ask AI's unused ones, nested fields): fn(text) → its new text */
function eachStepText(v, fn) {
  if (Array.isArray(v)) v.forEach((x, i) => { if (typeof x === 'string') v[i] = fn(x); else eachStepText(x, fn); });
  else if (v && typeof v === 'object') for (const k of Object.keys(v)) { if (typeof v[k] === 'string') v[k] = fn(v[k]); else eachStepText(v[k], fn); }
}
const keyRefsIn = (steps, name) => { let has = false; eachStepText(steps, t => { if (t.includes(`{key.${name}}`)) has = true; return t; }); return has; };
const renameKeyRefs = (from, to) => { for (const p of allPills()) eachStepText(p.steps, t => t.split(`{key.${from}}`).join(`{key.${to}}`)); };
function selectProv(key) { S.modSel = { kind: 'prov', key }; paintModInsp(); }

/* Built-in models (core/builtin): the catalog's models with Download / Remove and a progress bar; the models' folder and
   the runtime are System's (paintSysModels). Rondell sends builtinStatus, and builtinProgress while a download runs. */
const BUILTIN_ROLES = ['general', 'general-light', 'minimal'];
/* What else a model does, as badges on its row. "Used for": the job works without it, it only helps: the embedding model
   finds files by meaning (names and words are found without it; the reranker is part of its download) and tells what a
   selection is for rings' rules (rules plus lingua without it); the 2B and 4B translate a search into Your languages
   (builtin TRANSLATE_ROLES); the small model (status' small) names chats and routes follow-ups. Voice input's row names
   its one job. */
const BUILTIN_USES = [
  { roles: ['embed'], text: 'Used for Find files', tip: 'Finds files by what they mean; its download brings the reranker that orders them' },
  { roles: ['embed'], text: 'Used for rules', tip: 'Tells what the selected text is, for “the selection is …” in Rings' },
  { roles: ['general-light', 'general'], text: 'Used for Find files', tip: 'Translates a search into your languages' },
  { small: true, text: 'Used for chat titles', tip: 'Names your chats and tells which one a follow-up continues' },
];
const builtinWait = [];   // callbacks for the next builtinStatus with an id
let bRows = {};           // model id -> its progress bar, updated in place
let builtinSeq = 0;
function builtinRefresh(then) {
  if (then) builtinWait.push(then);
  host.post({ op: 'builtinStatus', id: ++builtinSeq });
}
function onBuiltin(m) {
  S.builtin = m;
  if (m.removeError) toast({ text: `Couldn't remove it: ${m.removeError.error}` });
  if (m.id != null) builtinWait.splice(0).forEach(f => f(m));
  if (S.paintBuiltin) S.paintBuiltin();
  if (S.paintSysModels) S.paintSysModels();
  if (S.paintFiles || S.filesDl) filesRefresh();   // File search's model may be there now
  if ($('.when-pane .wp')) paintWhenNote();
  if (S.paintFollowUp) S.paintFollowUp();
  if (S.paintImages) S.paintImages();
}
function onBuiltinProgress(m) {
  if (S.files && S.files.model && S.files.model.id === m.model) { S.filesDl = m; if (S.paintFiles) S.paintFiles(); paintIdx(); }
  const x = S.builtin && S.builtin.ok && S.builtin.models.find(y => y.id === m.model);
  if (!x) return;
  const was = x.state, state = m.phase === 'checking' || m.phase === 'unpacking' ? m.phase : 'downloading', same = x.state === state && bRows[x.id];
  Object.assign(x, { state, got: m.got, total: m.total, error: '' });
  if (same) setProgress(bRows[x.id], x); else if (S.paintBuiltin) S.paintBuiltin();
  if (was !== state && $('.when-pane .wp')) paintWhenNote();
  if (S.paintFollowUp) S.paintFollowUp();
  if (S.paintImages) S.paintImages();
}
const fmtGb = n => (n < 5e8 ? `${Math.round(n / 1e6)} MB` : `${(n / 1e9).toFixed(1)} GB`);   // the embedding model is ~130 MB
function setProgress(r, m) {
  const p = m.total ? Math.min(100, Math.floor(m.got / m.total * 100)) : 0;
  r.fill.style.transform = `translateX(${p - 100}%)`;
  r.bar.setAttribute('aria-valuenow', String(p));
  r.pct.textContent = m.state === 'checking' ? 'Checking…' : m.state === 'unpacking' ? 'Unpacking…' : `${p}%`;
}
function paintBuiltin(root) {
  const b = S.builtin;
  bRows = {};
  if (!b) { setKids(root, h('p.hint.b-note', 'Checking this PC…')); return; }
  if (!b.ok) { setKids(root, h('p.test-res.bad.b-note', b.error || 'The catalog couldn’t be read.')); return; }
  setKids(root, b.models.filter(m => BUILTIN_ROLES.includes(m.role) || m.role === 'embed' || m.role === 'voice').map(builtinRow));
  // Voice input's pane lists its options only while it's installed and on: repainted when that changes
  if (S.modSel && S.modSel.kind === 'voice' && voiceOn() !== S.voicePane) paintModInsp();
}
function builtinRow(m) {
  const b = S.builtin, hw = b.hw || {}, nmId = nid('bnm');
  // Voice input's row picks it, as a provider's: its options are in the inspector (a click on its controls only acts)
  const voice = m.role === 'voice', pick = () => { S.modSel = { kind: 'voice' }; paintModInsp(); };
  const row = h('div.lrow.brow' + (voice ? '.voice-row' + (S.modSel && S.modSel.kind === 'voice' ? '.sel' : '') : ''), { role: 'group', 'aria-label': m.name, 'data-id': m.id, 'data-state': m.state,
    onclick: voice ? e => { if (!e.target.closest('button, a, .help')) pick(); } : null });
  const pc = [`${hw.ramGb} GB`, hw.gpu ? `${hw.gpu} ${hw.vramGb} GB` : ''].filter(Boolean).join(' · ');
  const tag = b.recommended === m.id ? h('span.badge.b-rec', { title: `For this PC: ${pc}` }, 'Recommended') : m.role === 'minimal' ? h('span.badge', 'Minimal') : null;
  // the badges shrink to an ellipsis on a narrow window (the tooltip has the whole text)
  const uses = BUILTIN_USES.filter(u => (u.small ? b.small === m.id : u.roles.includes(m.role))).map(u => h('span.badge', { title: `${u.text}. ${u.tip}` }, u.text));
  const tags = tag || uses.length ? h('span.b-tags', tag, uses) : null;
  const meta = h('span.b-meta', fmtGb(m.bytes), ' · ', h('a.b-lic', { href: m.licenseUrl, target: '_blank', rel: 'noopener', title: `${m.name}'s license` }, m.license));
  let right;
  if (m.state === 'downloading' || m.state === 'checking' || m.state === 'unpacking') {
    const fill = h('i'), pct = h('span.b-pct');
    const bar = h('span.progress', { role: 'progressbar', 'aria-label': `Downloading ${m.name}`, 'aria-valuemin': '0', 'aria-valuemax': '100' }, fill);
    bRows[m.id] = { bar, fill, pct };
    setProgress(bRows[m.id], m);
    right = [bar, pct, h('button.icon-btn.b-cancel', { type: 'button', 'aria-label': `Cancel ${m.name}`, title: 'Cancel', onclick: () => host.post({ op: 'builtinCancel', model: m.id }) }, ico('close', 16))];
  } else if (m.state === 'installed') {
    // Off keeps its files: Delete (a shared folder's files are for whoever fills it to delete) shows only then
    const ready = h('span.prow-st', h('i.sdot.ok'), m.running ? 'Running' : 'Ready');
    const del = b.shared ? null : h('button.btn.sm.danger.b-del', { type: 'button', onclick: () => deleteBuiltin(m) }, ico('trash', 14), 'Delete');
    const show = on => { ready.hidden = !on; if (del) del.hidden = on; };
    const sw = toggle({ checked: !builtinOff(m.id), labelledby: nmId, help: 'Off, Rondell doesn’t use it. Its files stay on this PC.',
      onChange: v => { builtinOn(m.id, v); show(v); if (voice && S.modSel && S.modSel.kind === 'voice') paintModInsp(); } });
    show(!builtinOff(m.id));
    right = [ready, del, sw];
  } else {
    const part = m.state === 'partial' && m.total ? h('span.prow-st', `${Math.floor(m.got / m.total * 100)}%`) : null;
    right = [part, h('button.btn.sm', { type: 'button', onclick: () => downloadBuiltin(m) }, part ? 'Resume' : 'Download')];
  }
  const open = voice ? h('button.icon-btn.sm.b-open', { type: 'button', 'aria-label': `${m.name} settings`, onclick: pick }, libIcon('nav-arrow-right', 14)) : null;
  // its last error: a warn mark after the name
  append(row, [h('span.ico-c.tile', voice ? libIcon('microphone', 16) : logo('builtin', 16)), h('span.nm', { id: nmId }, m.name),
    m.error ? helpTip(m.error, false, 'Error') : null, tags, h('span.r', meta, right, open)]);
  // a new state: its part fades in where the last one was (Download → the track → Ready); a finished download's dot pops
  const was = bState[m.id], now = m.state === 'checking' || m.state === 'unpacking' ? 'downloading' : m.state;
  bState[m.id] = now;
  if (was && was !== now) {
    right.filter(Boolean).forEach(e => anim(e, [{ opacity: 0, transform: 'scale(.96)' }, { opacity: 1, transform: 'none' }], { duration: 200, delay: 60, easing: easing('--ease-out'), fill: 'backwards' }));
    if (was === 'downloading' && now === 'installed' && !still()) $('.sdot', row).classList.add('pop');
  }
  return row;
}
const bState = {};   // each built-in model's state when its row was last drawn
/* Voice input's pane (settings voice), its options only while it's installed and on: the microphone ('default',
   'communications' or a capture device's id from op voiceDevices, asked as they paint and each time the list opens; a
   saved device that's gone shows as Default, as the helper falls back to it) and three switches */
const voiceOn = () => { const m = S.builtin && S.builtin.ok && S.builtin.models.find(x => x.role === 'voice'); return !!m && m.state === 'installed' && !builtinOff(m.id); };
let voiceDevs = null, voiceWait = [];
function onVoiceDevices(m) {
  voiceDevs = (Array.isArray(m.devices) ? m.devices : []).filter(d => d && typeof d.id === 'string' && d.id && typeof d.name === 'string');
  voiceWait.splice(0).forEach(f => f());
}
function voiceInsp() {
  const head = h('div.ins-head', h('b', 'Voice input'));
  S.voicePane = voiceOn();
  if (!S.voicePane) return head;
  // which of the user's languages it hears (status' languages.covered): none, and it can't run, so no options
  const covered = ((S.builtin.models.find(x => x.role === 'voice').languages || {}).covered || []).map(langName);
  const langs = h('div.row.v-langs', h('span.lab', 'Languages'), h('div.c', voiceLangs(covered.join(', ') || 'None of yours')));
  if (!covered.length) return [head, h('div.grp-rows', langs)];
  const v = S.settings.voice, micId = nid('vmic');
  const shown = () => (v.device === 'communications' || (voiceDevs || []).some(d => d.id === v.device) ? v.device : 'default');
  const ask = then => { voiceWait.push(then); host.post({ op: 'voiceDevices', id: nid('vd') }); };
  const mic = dropdown({ label: 'Microphone', labelledby: micId, cls: 'inline', value: shown(),
    // rows only (a dropdown has no headings): the devices after a hairline, with a line while there are none
    groups: () => [{ items: [{ value: 'default', label: 'Default' }, { value: 'communications', label: 'Communications' }] },
      { empty: voiceDevs ? 'No microphone found.' : 'Looking for microphones…', items: (voiceDevs || []).map(d => ({ value: d.id, label: d.name, sub: d.name })) }],
    onOpen: refill => ask(() => { mic.setValue(shown()); refill(); }),
    onChange: x => { v.device = x; touch(); flushSave(); } });
  ask(() => mic.setValue(shown()));
  const flag = (key, text, help) => switchRow(text, null, v[key], x => { v[key] = x; touch(); flushSave(); }, help);
  return [head, h('div.grp-rows',
    h('div.row', h('label', { id: micId }, 'Microphone'), h('div.c', mic)),
    flag('hold', 'Hold to record', 'Listens only while you hold the mic button down.'),
    flag('chat', 'Listen when chat opens', 'The chat panel starts listening when it opens for a follow-up.'),
    flag('notes', 'Listen when a note opens', 'A note starts listening when it opens.'), langs)];
}
/* Voice input's Languages: a button opening Your languages' check list (langsList, as System's) in a popup; once it
   closes with a change, the status is asked again for what voice hears of them */
function voiceLangs(text) {
  const btn = h('button.dd.inline.v-lang-dd', { type: 'button', 'aria-haspopup': 'true', 'aria-expanded': 'false', 'aria-label': `Languages: ${text}`,
    onclick: () => {
      if (popupOpenFor(btn)) { closePopup(true); return; }
      const was = S.settings.languages.join(), list = langsList(() => {});
      openPopup(btn, h('div.langs-pop', list), { minWidth: 220, onClose: () => {
        if (S.settings.languages.join() === was) return;
        flushSave();
        builtinRefresh(() => { if (S.modSel && S.modSel.kind === 'voice') { paintModInsp(); refocus('.v-lang-dd', S.modInsp); } });
      } });
      ($('.opt[aria-checked="true"]', list) || $('.opt', list)).focus({ preventScroll: true });
    } }, h('span.dd-label', text), h('span.dd-caret', ico('chevdown', 16)));
  return btn;
}
function downloadBuiltin(m) {
  Object.assign(m, { state: 'downloading', got: m.state === 'partial' ? m.got : 0, error: '' });
  builtinOn(m.id, true);   // a download is for using it
  S.paintBuiltin();
  refocus(`.brow[data-id="${CSS.escape(m.id)}"] .b-cancel`);
  host.post({ op: 'builtinDownload', model: m.id });
}
/* A model switched off (builtin.off): Rondell never loads or uses it (core::builtin::is_off), its files stay; on again
   needs no download */
const builtinOff = id => S.settings.builtin.off.includes(id);
/* The premade AI actions' two presets (their steps' models fast and strong; Rondell.defaults.json ships none) on each
   service the welcome window offers a key for: [model, name] fast, then strong. Ids checked against each provider's
   model list; aliases that track the latest where the provider has one (Mistral's -latest, DeepSeek's flash) */
const PRESET_MODELS = {
  anthropic: [['claude-haiku-5-5', 'Haiku'], ['claude-sonnet-5-5', 'Sonnet']],
  google: [['gemini-3.5-flash-lite', 'Gemini Flash Lite'], ['gemini-3.8-flash', 'Gemini Flash']],
  openai: [['gpt-6-luna', 'GPT-6 Luna'], ['gpt-6.1-sol', 'GPT-6.1 Sol']],
  mistral: [['mistral-small-latest', 'Mistral Small'], ['mistral-medium-latest', 'Mistral Medium']],
  deepseek: [['deepseek-flash', 'DeepSeek Flash'], ['deepseek-v4-pro', 'DeepSeek Pro']],
  xai: [['grok-4.3', 'Grok 4.3'], ['grok-4.7', 'Grok 4.7']],
};
/* A key (the welcome window's, or a first one saved) gives the premade AI actions this service's models: a stock preset
   (fast, strong) an AI step uses but that isn't there yet is made on this table's pair, and one still on a pair (a
   service a key moved it to before) takes this service's equivalent, its stock name following (a name the user gave it
   stays). A preset the user changed stays as it is; a built-in model is never an action's provider.
   s: the settings, changed in place; true when anything changed */
function switchPresets(s, provider) {
  const to = PRESET_MODELS[provider];
  if (!to) return false;
  // its own walk of the lanes, so the function stands alone (tests/preset-switch.test.js)
  const used = new Set(), walk = l => (l || []).forEach(st => { if (st.type === 'ai') used.add(st.model); walk(st.yesSteps); walk(st.noSteps); });
  for (const rg of s.rings) for (const p of rg.pills) walk(p.steps);
  let changed = false;
  ['fast', 'strong'].forEach((id, i) => {
    const m = s.models.find(x => x.id === id), from = m && PRESET_MODELS[m.provider];
    if (!m && used.has(id)) {
      s.models.push({ id, name: to[i][1], provider, model: to[i][0], effort: i ? 'high' : 'medium', fallback: i === 1 });
      changed = true;
    }
    if (!from || from[i][0] !== m.model || m.provider === provider) return;
    const was = from[i][1];   // the stock name: a name the user gave the preset stays
    Object.assign(m, { provider, model: to[i][0] });
    if (m.name === was) m.name = to[i][1];
    changed = true;
  });
  return changed;
}
const CHAT_ROLES = ['general', 'general-light', 'minimal'];   // the catalog's chat models' roles
/* The chat model this PC gets, from builtinStatus (b): the recommended one (pure::builtin_role from its GPU, VRAM, RAM and
   AVX2, as Models' Recommended badge; its 4B pick stands), else the largest that fits a PC with less memory than the 2B
   needs (minRamGb; Windows reports ~0.3 GB less), else none */
function chatPick(b) {
  const hw = b.hw || {}, chat = b.models.filter(m => CHAT_ROLES.includes(m.role));
  const fits = m => (hw.vramGb || 0) >= 6 || (hw.ramGb || 0) + 0.5 >= m.minRamGb;
  const rec = chat.find(m => m.id === b.recommended);
  if (rec && (rec.role === 'general' || fits(rec))) return rec;
  return chat.filter(fits).sort((x, y) => y.minRamGb - x.minRamGb)[0] || null;
}
/* The built-in model whose image part Index images needs (files.images). A model and its image part are one download, so
   none while a chat model is all here and on; else one here but off, one on its way, or this PC's (chatPick) */
function imagePart() {
  const b = S.builtin;
  if (!b || !b.ok) return null;
  const chat = b.models.filter(m => CHAT_ROLES.includes(m.role));
  if (chat.some(m => m.state === 'installed' && !builtinOff(m.id))) return null;
  return chat.find(m => m.state === 'installed') || chat.find(m => ['downloading', 'checking', 'partial'].includes(m.state)) || chatPick(b);
}
/* Index images turned on (File search's card): with no chat model here it asks to download this PC's
   (or turn on one that's off); still: whether the switch is still on once the status came; painted: after a download starts */
function askImagePartOf(still, painted) {
  if (!S.builtin) { builtinRefresh(() => { if (still()) askImagePartOf(still, painted); }); return; }
  const m = imagePart();
  if (!m || m.state === 'downloading' || m.state === 'checking') return;
  const here = m.state === 'installed';
  confirmDialog({ at: document.activeElement, title: here ? `Turn on ${m.name}?` : `Download ${m.name}?`, okLabel: here ? 'Turn on' : 'Download', onOk: () => getImagePartOf(m, painted),
    text: here ? 'Index images reads pictures with it.' : `Index images reads pictures with it: a ${fmtGb(m.bytes - (m.state === 'partial' ? m.got : 0))} download.` });
}
function getImagePartOf(m, painted) {
  builtinOn(m.id, true);
  if (m.state !== 'installed') {
    Object.assign(m, { state: 'downloading', got: m.state === 'partial' ? m.got : 0, total: m.total || m.bytes, error: '' });
    host.post({ op: 'builtinDownload', model: m.id });
  }
  painted();
}
function builtinOn(id, on) {
  if (on !== builtinOff(id)) return;
  S.settings.builtin.off = on ? S.settings.builtin.off.filter(x => x !== id) : [...S.settings.builtin.off, id];
  touch(); flushSave();
}
function deleteBuiltin(m) {
  confirmDialog({
    at: document.activeElement, title: `Delete ${m.name}?`, okLabel: 'Delete', danger: true, text: `${fmtGb(m.disk || m.bytes)} is freed.`,
    onOk: () => host.post({ op: 'builtinRemove', id: ++builtinSeq, model: m.id }),
  });
}
/* System → Built-in models: the models' folder and the runtime (Models lists only models), painted again as builtinStatus
   comes (S.paintSysModels); the folder's row picks it (onPick); tail, a row made once, stays last */
function paintSysModels(root, sel, onPick, tail) {
  const b = S.builtin;
  if (!b) { setKids(root, h('p.hint.b-note', 'Checking this PC…'), tail); return; }
  if (!b.ok) { setKids(root, h('p.test-res.bad.b-note', b.error || 'The catalog couldn’t be read.'), tail); return; }
  setKids(root, folderRow(b, sel, onPick), runtimeRow(b), tail);
}
/* The folder the models are in (builtin.modelsDir): this PC's, or one Settings names (a share IT fills). Its row picks it; the
   path is edited in the inspector. */
function folderRow(b, sel, onPick) {
  const st = b.shared ? { tone: 'ok', text: trunc(b.dir, 40) } : { tone: 'off', text: 'This PC' };
  return h('button.lrow.folder-row' + (sel ? '.sel' : ''), { type: 'button', 'aria-label': 'Models folder', onclick: onPick },
    h('span.ico-c', libIcon('folder', 16)), h('span.nm', 'Models folder'), h('span.r', h('span.prow-st', h('i.sdot.' + st.tone), st.text), h('span.i', libIcon('nav-arrow-right', 14))));
}
function folderInsp(b) {
  const bad = helpTip('', false, 'Not a full path');   // a warn mark after the field, its rim
  const say = t => { inp.classList.toggle('warn', !!t); sayTip(bad, t); };
  const inp = h('input.input', {
    type: 'text', value: S.settings.builtin.modelsDir, placeholder: b.defaultDir, autocomplete: 'off', spellcheck: 'false', 'aria-label': 'Models folder',
    title: 'Files there that match the catalog count as downloaded. Empty: this PC.',
    onchange: () => {
      const v = inp.value.trim();
      // a full path (a drive or a network share), or empty for the default
      if (v && !/^([a-z]:\\|\\\\[^\\]+\\)/i.test(v)) { say('A full path, like D:\\Models or \\\\server\\share\\Models.'); return; }
      say('');
      if (v === S.settings.builtin.modelsDir) return;
      S.settings.builtin.modelsDir = v;
      touch(); flushSave();
      builtinRefresh();
    },
  });
  return [h('div.ins-head', h('b', 'Models folder')), h('div.grp-rows', h('div.row.stack', h('label', { for: 'modDir' }, 'Path'), h('div.tip-in', Object.assign(inp, { id: 'modDir' }), bad)))];
}
/* Rondell.notices.txt (builtinStatus' notices): the runtime's Licenses and Settings → About's Third-party licenses */
const openNotices = text => openModal({ title: 'Licenses', wide: true, at: document.activeElement, body: h('pre.b-notices', text || ''), actions: [{ label: 'Close', kind: 'primary' }] });
/* The runtime (llama.cpp's server): what runs, and the licences (Rondell.notices.txt) */
function runtimeRow(b) {
  const rt = b.runtime;
  const running = rt.running && b.models.find(m => m.id === rt.running.model);
  const st = running ? { tone: 'ok', text: `Running ${running.name}` } : rt.installed ? { tone: 'ok', text: `${rt.name} ${rt.tag}` } : { tone: 'off', text: 'Comes with the first model' };
  const lic = h('button.btn.ghost.sm', { type: 'button', onclick: () => openNotices(b.notices) }, 'Licenses');
  return h('div.lrow', { role: 'group', 'aria-label': 'Runtime' },
    h('span.ico-c', ico('run', 16)), h('span.nm', 'Runtime'), h('span.r', h('span.prow-st', h('i.sdot.' + st.tone), st.text), lic));
}

function keyStatus(key) {
  if (key === 'builtin') return { tone: 'ok', text: '' };   // no key: Rondell starts its server
  // no key either: whether the program is there and signed in
  if (key === 'antigravity') return { in: { tone: 'ok', text: 'Signed in' }, out: { tone: 'warn', text: 'Not signed in' }, missing: { tone: 'off', text: 'Not found' } }[S.agy] || { tone: 'off', text: '' };
  const p = S.settings.providers[key];
  // a local server needs no key: it shows where it is
  if (key === 'local' && p.keySource === 'none') return { tone: 'ok', text: p.baseUrl.replace(/^https?:\/\//, '') };
  if (p.keySource === 'none') return { tone: 'off', text: 'Off' };
  if (p.keySource === 'paste') return S.keyPending[key] || p.key ? { tone: 'ok', text: 'Key saved' } : { tone: 'warn', text: 'No key' };
  const e = S.env.find(x => x.name === p.env);
  return !p.env ? { tone: 'warn', text: 'No variable' } : { tone: e && e.set ? 'ok' : 'warn', text: p.env };
}

/* A provider on the canvas: its mark, its name and how its key (the Antigravity CLI's sign-in) stands (Built-in has none); a click picks it */
const provStatus = {};   // provider -> fn that repaints its row's status
function provRow(key) {
  const P = provInfo(key), keyed = key !== 'builtin';
  const status = h('span.prow-st');
  const paintStatus = () => { const st = keyStatus(key); setKids(status, h('i.sdot.' + st.tone), st.text); };
  if (keyed) {
    provStatus[key] = paintStatus;
    provRepaint[key] = paintStatus;
    paintStatus();
  }
  return h('button.lrow.prow.prov-row' + (S.modSel && S.modSel.kind === 'prov' && S.modSel.key === key ? '.sel' : ''), { type: 'button', 'data-prov': key,
    'aria-label': keyed ? `${P.name}, ${keyStatus(key).text}` : P.name, onclick: () => selectProv(key) },
  h('span.ico-c.tile', logo(P.logo, 16)), h('span.nm', P.sub ? { title: P.sub } : {}, P.name), h('span.r', keyed ? status : null, h('span.i', libIcon('nav-arrow-right', 14))));
}
/* The picked provider in the inspector: where its key comes from, the key (or the variable), Test, then its models with
   Add model under them (Built-in, Antigravity CLI: only its models; TypeSafe, Jev's key: none); a saved key can be removed at the foot */
function provInsp(key) {
  const P = provInfo(key), p = S.settings.providers[key];
  const body = h('div.grp-rows');
  const res = h('div.test-res', { role: 'status', 'aria-live': 'polite' });
  const clearRes = () => { res.className = 'test-res'; res.textContent = ''; };
  const changedKey = () => { delete S.modelLists[key]; clearRes(); if (provStatus[key]) provStatus[key](); touch(); };

  async function runTest(btn) {
    const done = busyBtn(btn);
    res.className = 'test-res busy'; res.textContent = '';
    const r = await fetchModels(key);
    done();
    if (r.ok) { res.className = 'test-res ok'; res.textContent = key === 'typesafe' ? 'Works' : `Works · ${r.models.length} models`; }
    else { res.className = 'test-res bad'; res.textContent = r.error; shake($('.pw-wrap, .input, .dd', body)); }
  }

  function paint() {
    // a local server: its address on this PC, and a key only if it wants one
    const local = key === 'local';
    const seg = segmented({
      label: `${P.name} key`, value: p.keySource,
      options: local ? [{ value: 'none', label: 'No key' }, { value: 'env', label: 'Variable' }, { value: 'paste', label: 'Paste' }]
        : [{ value: 'env', label: 'Variable' }, { value: 'paste', label: 'Paste' }, { value: 'none', label: 'Off' }],
      onChange: v => {
        p.keySource = v;
        if (v === 'env' && !p.env) p.env = guessEnv(key);
        // only a pasted key is kept: the host drops it from the file for any other source
        if (v !== 'paste') { delete S.keyPending[key]; delete S.keyRemove[key]; p.key = ''; }
        changedKey(); paint();
        if (v === 'env') envPresets([key]);
      },
    });
    let ctrl = null, remove = null;
    if (p.keySource === 'env') {
      ctrl = h('div.row', h('label', 'Variable'), h('div.c', dropdown({
        id: nid('f'), value: p.env, label: `${P.name} environment variable`, placeholder: S.env.length ? 'Pick a variable…' : 'No variables found', cls: 'inline',
        items: () => {
          const list = S.env.map(e => ({ value: e.name, label: e.name, set: e.set }));
          if (p.env && !list.some(x => x.value === p.env)) list.unshift({ value: p.env, label: p.env, set: false });
          return list.map(e => ({ value: e.value, label: e.label, badge: () => h('span.badge' + (e.set ? '.ok' : ''), e.set ? 'set ✓' : 'not set') }));
        },
        onChange: v => { p.env = v; changedKey(); },
      })));
    } else if (p.keySource === 'paste') {
      const saved = !!p.key && !S.keyPending[key];
      const inp = h('input.input', {
        type: 'password', autocomplete: 'off', spellcheck: 'false', 'aria-label': `${P.name} API key`,
        placeholder: saved ? 'Saved · paste to replace' : 'Paste your key', value: S.keyPending[key] || '',
        oninput: () => { const v = inp.value.trim(); if (v) { S.keyPending[key] = v; delete S.keyRemove[key]; } else delete S.keyPending[key]; changedKey(); },
      });
      provRepaint[key] = () => { if (provStatus[key]) provStatus[key](); if (document.activeElement !== inp) inp.placeholder = p.key && !S.keyPending[key] ? 'Saved · paste to replace' : 'Paste your key'; };
      ctrl = h('div.row', h('label', 'API key'), h('div.c.grow', h('div.pw-wrap', inp)));
      if (saved) remove = h('button.btn.danger.key-remove', { type: 'button', onclick: () => {
        p.key = ''; delete S.keyPending[key]; S.keyRemove[key] = true; changedKey(); paint();
        refocus('#modInsp input[type=password]');
      } }, ico('trash', 14), 'Remove key');
    }
    const test = p.keySource === 'none' && !local ? null : h('div.row', h('label', 'Connection'), h('div.c', res, h('button.btn.sm', { type: 'button', onclick: e => runTest(e.currentTarget) }, 'Test')));
    let addr = null;
    if (local) {
      const bad = helpTip('', false, 'Address not saved');   // a refused address: a warn mark after the field, its rim
      const say = t => { inp.classList.toggle('warn', !!t); sayTip(bad, t); };
      const inp = h('input.input', {
        type: 'text', value: p.baseUrl, placeholder: LOCAL_BASE, autocomplete: 'off', spellcheck: 'false', 'aria-label': 'Local server address',
        title: 'Ollama 127.0.0.1:11434 · LM Studio 127.0.0.1:1234',
        onchange: () => {
          const v = normLocalBase(inp.value);
          if (!v) { inp.value = p.baseUrl; say('Only an address on this PC: 127.0.0.1 or localhost.'); return; }
          say('');
          inp.value = v;
          if (v !== p.baseUrl) { p.baseUrl = v; changedKey(); }
        },
      });
      addr = h('div.row', h('label', 'Address'), h('div.c.grow', h('div.pw-wrap.tip-in', inp, bad)));
    }
    setKids(body, addr, h('div.row', h('label', 'Key'), h('div.c', seg)), ctrl, test);
    setKids(foot, remove);
    foot.hidden = !remove;
  }
  const foot = h('div.insp-foot');
  if (p) paint(); else foot.hidden = true;
  // the pane's title is the provider (its logo is on the picked row: no header icon, N10)
  return [h('div.ins-head', h('b', P.name)), p ? body : null, PROVIDERS[key] ? provModels(key) : null, foot];
}
/* A provider's models: each row opens the model dialog; Add model under them opens it set to this provider. A save or a
   delete paints the pane again (an edit that moved the model to another provider picks that one) */
function provModels(key) {
  const models = S.settings.models.filter(m => m.provider === key);
  const saved = m => {
    if (m && m.provider !== key) S.modSel = { kind: 'prov', key: m.provider };
    paintModInsp();
    if (m) focusModelRow('#modInsp .prov-models', m.id); else setTimeout(() => refocus('#modInsp .models-sec > .btn'));
  };
  return h('section.grp.models-sec', h('h3.gh', 'Models'),
    models.length ? h('div.lg.prov-models', models.map(m => h('button.lrow', { type: 'button', 'data-id': m.id, 'aria-label': `${m.name}. Edit`,
      onclick: () => openModelDialog({ model: m, onSaved: saved }) },
    h('span.nm.cut', m.name), h('span.r', h('span.m-id', m.model || 'No model chosen'), h('span.i', libIcon('nav-arrow-right', 14)))))) : null,
    h('button.btn.ghost.sm', { type: 'button', onclick: () => openModelDialog({ provider: key, onSaved: saved }) }, ico('plus', 13), 'Add model'));
}

/* A save repaints the list, so the opener the dialog would return focus to is gone: the model's new row takes it once
   the dialog closed */
const focusModelRow = (list, id) => setTimeout(() => { const r = $(`${list} [data-id="${CSS.escape(id)}"]`); if (r) r.focus({ preventScroll: true }); });

const cap = s => s.charAt(0).toUpperCase() + s.slice(1);
function suggestName(id, prov) {
  const s = String(id || '').toLowerCase().split('/').pop();   // a router's id names the model last
  let m;
  if (prov === 'anthropic' || s.startsWith('claude')) { m = s.match(/haiku|sonnet|opus/); if (m) return cap(m[0]); }
  if (s.startsWith('gemini')) {
    const f = s.match(/flash[-_ ]lite|flash|pro|ultra|nano/);
    return 'Gemini' + (f ? ' ' + f[0].split(/[-_ ]/).map(cap).join(' ') : '');
  }
  if (s.startsWith('gpt')) return 'GPT-' + s.split('-').slice(1).join(' ');
  return cap(s.replace(/[-_]+/g, ' ').trim());
}
const slugify = s => String(s).toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'model';

function openModelDialog({ model, provider, onSaved } = {}) {
  const editing = !!model;
  const st = {
    provider: model ? model.provider : provider || '', model: model ? model.model : '', name: model ? model.name : '',
    nameEdited: editing, effort: model ? model.effort || 'medium' : 'medium', fallback: model ? !!model.fallback : false,
  };
  let dlg, effortAway = null;
  // Built-in's own pane: only its catalog, no provider choice
  const fixed = st.provider === 'builtin';
  // a new model on this PC starts at Low, as when its provider is picked below
  if (!editing && onThisPc(st.provider)) { effortAway = st.effort; st.effort = 'low'; }
  const idModel = nid('f'), idName = nid('f');
  const provRadios = radios({
    label: 'Provider', wrapCls: 'mode-row five', btnCls: 'mode-card', value: st.provider || undefined,
    // a compatible provider only once it's switched on, the Antigravity CLI only where its row is (or the model's own)
    options: PROV_KEYS.filter(k => k === st.provider || (k === 'antigravity' ? agyShown() : !isCompat(k) || S.settings.providers[k].keySource !== 'none'))
      .map(k => ({ value: k, content: [h('b', PROVIDERS[k].name), h('span', logo(PROVIDERS[k].logo, 22))] })),
    onChange: v => {
      st.provider = v; st.model = ''; modelInput.value = ''; if (!st.nameEdited) { st.name = ''; nameInput.value = ''; }
      // a model on this PC thinking first is slow: Low, and the effort it replaced comes back when another provider is picked
      if (onThisPc(v) && effortAway === null) { effortAway = st.effort; st.effort = 'low'; effortSeg.set('low'); }
      else if (!onThisPc(v) && effortAway !== null) { st.effort = effortAway; effortSeg.set(effortAway); effortAway = null; }
      load(); sync();
    },
  });
  const modelInput = h('input.input', { id: idModel, type: 'text', value: st.model, placeholder: 'Pick one below, or type a model name', autocomplete: 'off', spellcheck: 'false',
    oninput: () => { st.model = modelInput.value.trim(); autoName(); paintList(); sync(); } });
  const nameInput = h('input.input', { id: idName, type: 'text', value: st.name, maxlength: '28', placeholder: 'For example: Gemini Flash', autocomplete: 'off',
    oninput: () => { st.name = nameInput.value; st.nameEdited = true; sync(); } });
  const status = h('p.hint', { role: 'status', 'aria-live': 'polite' });
  const pickList = h('div.pick-list');
  const modelLabel = h('label', { for: idModel }, 'Model');
  const modelSec = h('div.field', { hidden: !st.provider }, modelLabel, modelInput, status, pickList);
  const effortSeg = segmented({ label: 'Effort', cls: 'fill', value: st.effort, options: [['low', 'Low'], ['medium', 'Medium'], ['high', 'High']].map(([value, label]) => ({ value, label })), onChange: v => { st.effort = v; } });
  const fbRow = switchRow('Automatic fallback', null, st.fallback, v => { st.fallback = v; }, 'Lets Anthropic switch to a backup model when this one is busy.');
  // every provider takes an effort (Claude effort, Gemini thinking, OpenAI reasoning) but the Antigravity CLI, whose model
  // ids hold one; only Anthropic has a fallback
  // a local model: Low turns its thinking off (provider.rs local_thinking)
  const effortLabel = h('span.field-label', 'Effort');
  const noEffort = () => !st.provider || st.provider === 'antigravity';
  const effortSec = h('div.field', { hidden: noEffort() }, effortLabel, effortSeg);
  const anthroSec = h('div', { hidden: st.provider !== 'anthropic' }, h('div.field', fbRow));
  const nameSec = h('div.field', { hidden: !st.provider }, h('label', { for: idName, title: 'The name you see when choosing a model for an action' }, 'Name'), nameInput);
  const body = h('div', fixed ? null : h('div.field', h('span.field-label', 'Provider'), provRadios), modelSec, nameSec, effortSec, anthroSec);

  function autoName() {
    if (st.nameEdited) return;
    // a built-in model has its catalog name, one of the Antigravity CLI its list's (it says the effort)
    const list = st.provider === 'builtin' ? S.builtin && S.builtin.ok && S.builtin.models : st.provider === 'antigravity' && S.modelLists.antigravity;
    const known = list && list.find(m => m.id === st.model);
    st.name = known ? known.name.slice(0, 28) : st.model ? suggestName(st.model, st.provider) : '';
    nameInput.value = st.name;
  }
  function paintList() {
    const bi = st.provider === 'builtin';
    const q = st.model.toLowerCase();
    const shown = bi ? [] : (S.modelLists[st.provider] || []).filter(m => !q || m.id.toLowerCase().includes(q) || m.name.toLowerCase().includes(q)).slice(0, 60);
    // the dropdown's rows, without its popup; a model's name is its tooltip. Built-in: every chat model with its state;
    // only one downloaded and on can be picked
    const items = bi ? builtinPicks() : shown.map(m => ({ value: m.id, label: m.id, sub: m.name !== m.id ? m.name : '' }));
    pickList.hidden = !items.length || (!bi && shown.length === 1 && shown[0].id === st.model);
    setKids(pickList, optList({ label: bi ? 'Model' : 'Available models', search: false, selected: v => v === st.model,
      groups: () => [{ items }],
      onPick: it => { st.model = it.value; modelInput.value = it.value; autoName(); paintList(); sync(); nameInput.focus(); } }).el);
  }
  async function load() {
    modelSec.hidden = nameSec.hidden = !st.provider;
    effortSec.hidden = noEffort();
    anthroSec.hidden = st.provider !== 'anthropic';
    effortLabel.title = onThisPc(st.provider) ? 'Low turns thinking off. Much faster replies' : 'Higher effort thinks longer. Better answers, slower replies';
    const prov = st.provider, bi = prov === 'builtin';
    // nothing to type for a built-in model: the list is its catalog
    modelInput.hidden = bi; modelLabel.htmlFor = bi ? '' : idModel; status.hidden = false;
    if (!prov) return;
    if (bi) {
      const say = b => { status.textContent = !b ? 'Checking this PC…' : b.ok ? '' : b.error || 'The catalog couldn’t be read.'; status.hidden = !status.textContent; };
      say(S.builtin); paintList();
      // asked again: a download may have ended since
      builtinRefresh(b => { if (st.provider === 'builtin') { say(b); paintList(); } });
      return;
    }
    if (S.modelLists[prov]) { status.textContent = `${S.modelLists[prov].length} models`; paintList(); return; }
    if (!onThisPc(prov) && !noKey(prov) && S.settings.providers[prov].keySource === 'none') {
      status.textContent = `${PROVIDERS[prov].name} is switched off, so the list can't load. Turn it on under Providers, or type a model name.`;
      paintList(); return;
    }
    status.textContent = `Loading the list from ${PROVIDERS[prov].name}…`;
    pickList.hidden = true;
    const r = await fetchModels(prov);
    if (st.provider !== prov) return;
    status.textContent = r.ok ? `${r.models.length} models` : `${r.error} You can still type a model name.`;
    paintList();
  }
  function sync() { if (dlg) dlg.btns[dlg.btns.length - 1].disabled = !(st.provider && st.model && st.name.trim()); }

  const save = () => {
    const o = model || { id: '' };
    Object.assign(o, { name: st.name.trim(), provider: st.provider, model: st.model, effort: st.effort, fallback: st.provider === 'anthropic' ? st.fallback : false });
    if (!model) {
      let id = slugify(o.name), n = 2;
      while (modelById(id)) id = slugify(o.name) + '-' + n++;
      o.id = id;
      S.settings.models.push(o);
    }
    touch();
    askMakes();
    if (onSaved) onSaved(o);
  };
  dlg = openModal({
    title: editing ? 'Edit model' : 'Add a model', body, wide: true, at: document.activeElement,
    left: editing ? h('button.btn.danger.ghost', { type: 'button', onclick: () => { dlg.close(); deleteModel(model, onSaved); } }, ico('trash', 16), 'Delete') : null,
    actions: [{ label: 'Cancel', kind: 'ghost' }, { label: editing ? 'Save' : 'Add model', kind: 'primary', onClick: () => { save(); } }],
  });
  if (st.provider) load();
  paintList();
  sync();
}

/* The model dialog's Built-in list: the catalog's chat models from builtinStatus, each with its state */
function builtinPicks() {
  const b = S.builtin;
  if (!b || !b.ok) return [];
  return b.models.filter(m => BUILTIN_ROLES.includes(m.role)).map(m => {
    const on = m.state === 'installed' && !builtinOff(m.id), p = m.total ? Math.min(100, Math.floor(m.got / m.total * 100)) : 0;
    const state = m.state === 'installed' ? (on ? 'Downloaded' : 'Off') : m.state === 'checking' ? 'Checking…' : m.state === 'unpacking' ? 'Unpacking…'
      : m.state === 'downloading' ? `Downloading ${p}%` : m.state === 'partial' ? `${p}% downloaded` : `Not downloaded · ${fmtGb(m.bytes)}`;
    return { value: m.id, label: m.name, disabled: !on, badge: () => h('span.badge' + (on ? '.ok' : ''), state) };
  });
}
function modelUsers(id) {
  return allPills().flatMap(p => pillSteps(p).filter(s => s.model === id));
}
function deleteModel(m, onDone) {
  const users = modelUsers(m.id);
  const pills = new Set(allPills().filter(p => pillSteps(p).some(s => s.model === m.id)).map(p => p.id));
  const others = S.settings.models.filter(x => x.id !== m.id);
  let target = others[0] ? others[0].id : '';
  const finish = () => {
    users.forEach(s => { s.model = target; });
    S.settings.models = S.settings.models.filter(x => x.id !== m.id);
    touch();
    if (onDone) onDone();
  };
  if (!pills.size) {
    confirmDialog({ at: document.activeElement, title: `Delete ${m.name}?`, text: 'No pill uses this model, so nothing else changes.', okLabel: 'Delete', danger: true, onOk: finish });
    return;
  }
  const n = pills.size;
  const body = h('div');
  if (others.length) {
    const dd = dropdown({
      id: nid('f'), value: target, label: 'Switch to',
      items: () => others.map(o => ({ value: o.id, label: o.name, sub: PROVIDERS[o.provider] ? PROVIDERS[o.provider].name : '', icon: () => logo(PROVIDERS[o.provider] && PROVIDERS[o.provider].logo, 16) })),
      onChange: v => { target = v; },
    });
    body.append(h('p', { style: 'color:var(--t2);margin-bottom:12px' }, `${n} pill${n === 1 ? ' uses' : 's use'} ${m.name}. Which model should ${n === 1 ? 'it' : 'they'} use instead?`),
      h('div.field', h('label', { for: dd.id }, 'Switch to'), dd));
  } else {
    body.append(h('p', { style: 'color:var(--t2)' }, `${n} pill${n === 1 ? ' uses' : 's use'} ${m.name} and there is no other model. ${n === 1 ? 'It' : 'They'} will need a model chosen later.`));
  }
  openModal({ at: document.activeElement, title: `Delete ${m.name}?`, body, actions: [{ label: 'Cancel', kind: 'ghost' }, { label: others.length ? 'Switch and delete' : 'Delete anyway', kind: 'danger solid', onClick: finish }] });
}
