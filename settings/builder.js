/* Settings page (its scripts share one scope: see base.js): Build with agent (the bar under the ring; agent.js builds). */
'use strict';

/* Build with agent: a bar under the ring turns a description into a new pill, or changes the open one. agent.js
   writes the system prompt from agentCatalog() and checks the reply; Rondell calls the model (agentBuild → agentBuilt).
   Nothing changes until Apply. The conversation lasts until Apply, Discard, or another ring or pill. */
const Agent = window.RondellAgent;
const AG = { turns: [], ring: '', pill: '', busy: null, error: null, question: '', result: null, cat: null, draft: '', seq: 0, timer: 0, tick: 0, open: null };
// Rondell gets AGENT_CALL per call (its own json retry included) and reports its own timeout; the page waits
// AGENT_SLACK longer. A repair is sent only while AGENT_MIN of the request's AGENT_BUDGET is left. Flash Lite answers
// in a few seconds, so a minute of silence is a failure.
const AGENT_CALL = 45000, AGENT_SLACK = 15000, AGENT_BUDGET = 75000, AGENT_MIN = 20000, AGENT_UNDO = 20000;
// The builder's model, whatever models the user has. On the user's Google key: the best in tests/agent-eval.js and free with
// Google's free-tier key. Through the Antigravity CLI: its default one when it doesn't have this (Rust's agent_build)
const AGENT_LLMS = {
  google: { provider: 'google', model: 'gemini-3.5-flash-lite' },
  antigravity: { provider: 'antigravity', model: 'gemini-4-hydrogen-low' },
};
// Beside Build only when the Antigravity CLI is there, or was when it was picked and the host hasn't answered yet
const agentChoice = () => agyHere() || (!S.agy && S.settings.buildWith === 'antigravity');
/* Who builds (an AGENT_LLMS key): the one picked, else the Google key if there is one, else the Antigravity CLI. Without that
   program the Google key, whatever was picked */
const agentBy = () => (!agentChoice() ? 'google' : S.settings.buildWith || (keyStatus('google').tone === 'ok' ? 'google' : 'antigravity'));
const AGENT_GUESS = 'Use your best guess.';   // what Build anyway answers a question with
let agentHost = null;
/* A library pill's editor on Shortcuts has the bar too: it works on that pill in the library's list (AG.ring, AG.open.ring
   AGENT_LIB), never a ring; a new one (Add a pill's Build with agent, still as made) is what a create fills, and a create
   on one the file has fills a new one (agentLibCreate) */
const AGENT_LIB = ':library';
const agentLib = () => S.page === 'shortcuts';
const agentPills = id => (id === AGENT_LIB ? S.settings.library.pills : (ringById(id) || {}).pills);
const agentBlank = () => normPill({ icon: 'auto', label: '', steps: [], slot: '' });
const agentNew = () => {
  const lp = agentLib() && !AG.open && libPlace(), q = lp && lp.fresh && lp.id === S.pillId && pillById(lp.id);
  return !!(q && !q.steps.length && undoState() === lp.entry);
};

// The model the pill's own AI steps get when the request names none (not the builder's)
function agentCatalog() {
  // (the empty pill a create opened isn't one: an answer to the builder's question still creates)
  const lib = agentLib(), none = agentEmpty() ? AG.open.id : agentNew() ? S.pillId : '', rg = lib ? null : curRing();
  const p = (lib ? S.settings.library.pills : rg ? rg.pills : []).find(x => x.id === S.pillId && x.id !== none);
  // the AI steps it writes get the user's default model, as a new step or card does: the builder never picks one
  const kind = rg ? ringKind(rg) : 'selection', m = firstModelId();
  const keys = l => (typeof l === 'undefined' ? undefined : l.map(x => x[0]));
  // what a step type gives (by its mode, '' = the default one), for the references the builder writes ({s2.x})
  const gives = st => givesOf(st).map(f => ({ key: f.key, kind: f.kind, ...(f.unit ? { unit: f.unit } : {}) }));
  // (Input's Type it gives its own: STEPS[t].giveModes)
  const givesBy = t => {
    const g = gives(STEPS[t].make(m)), by = g.length ? { '': g } : {};
    for (const md of STEPS[t].giveModes || []) by[md] = gives({ ...STEPS[t].make(m), mode: md });
    return Object.keys(by).length ? by : undefined;
  };
  return {
    steps: STEP_ORDER.filter(t => STEPS[t]).map(t => ({ type: t, title: STEPS[t].title, desc: STEPS[t].desc, example: STEPS[t].make(m), agent: STEPS[t].agent, gives: givesBy(t) })),
    enums: { media: keys(MEDIA_ACTIONS),
      ifTest: typeof IF_TESTS === 'undefined' ? undefined : keys(IF_TESTS), transformOp: keys(TEXT_OPS),
      ringIds: S.settings.rings.filter(g => g !== rg).map(g => g.id) },
    vars: Object.keys(VARS).filter(k => k !== 'box').map(k => ({ name: k, label: VARS[k].plain })),   // {box} only for old pills: a new one names its fields
    recipes: RECIPES.filter(r => r.id !== 'blank').map(r => ({ title: r.title, pill: r.build(kind, m, r.option && r.option.def) })),
    rules: RULE_KINDS, kind,
    models: S.settings.models.map(x => ({ id: x.id, name: x.name, provider: x.provider, model: x.model })),
    defaultModel: m,
    // the models that make something (Agent.aiMade: what such a step gives)
    makes: Object.fromEntries(Object.entries(S.makes).filter(([, x]) => (x.outs || []).length)),
    rings: S.settings.rings.map(g => ({ id: g.id, name: g.name, when: rulesFor(g.id).map(ruleText), keys: (g.hotkeys || []).map(k => keyCaps(k, false).text),
      ...(g.gesture ? { gesture: true } : {}), pills: g.pills.filter(x => x.id !== none).map(pillName), current: g === rg })),
    pill: p ? clone(p) : null,
    // a reply's old Ask Jev or Find on screen step loads as a saved one does: as Ask AI, without the outcomes that adds
    migrate: steps => { const out = normSteps(clone(steps)); flatSteps(out).forEach(s => ['yes', 'no', 'yesText', 'noText'].forEach(k => delete s[k])); return out; },
  };
}
/* The conversation ends (Apply, Discard, another ring or pill). The typed text (AG.draft) is not part of it. */
function agentReset() {
  clearTimeout(AG.timer); clearInterval(AG.tick); AG.tick = 0;
  Object.assign(AG, { turns: [], busy: null, error: null, question: '', result: null, cat: null });
  AG.seq++;
}

/* The draft: a built pill opens in the pill editor as it would be, before Apply (N59). AG.open = {id, ring, orig}: orig
   the open pill as it was (an edit), null for a new pill. The draft is in the rings only for the page: undoState and
   savePayload see the rings without it (agentSansDraft), so no save, Undo or place keeps it, and leaving it drops it */
const agentSansDraft = rings => {
  const d = AG.open;
  if (!d) return rings;
  return rings.map(g => (g.id !== d.ring ? g : { ...g, pills: d.orig ? g.pills.map(x => (x.id === d.id ? d.orig : x)) : g.pills.filter(x => x.id !== d.id) }));
};
// the draft this pill is, if it is one
const agentDraftOf = p => (AG.open && p && AG.open.id === p.id ? AG.open : null);
// the new pill agentSend opened before any reply built it (still empty)
const agentEmpty = () => !!(AG.open && !AG.open.orig && !AG.result);
// back as it was: an edit's pill restored, a new one gone
function agentDropDraft() {
  const d = AG.open, list = d && agentPills(d.ring);
  AG.open = null;
  const i = list ? list.findIndex(x => x.id === d.id) : -1;
  if (i < 0) return;
  if (d.orig) list[i] = d.orig; else list.splice(i, 1);
}
// the page moved off the draft (Back, the nav, another pill or ring, the window shown again): it goes, with the conversation
function agentDraftLeft() {
  const d = AG.open, on = d && (d.ring === AGENT_LIB ? S.page === 'shortcuts' : S.page === 'rings' && S.ringId === d.ring);
  if (!d || (on && S.pillId === d.id && pillById(d.id))) return;
  agentDropDraft();
  agentReset();
}
/* A reply's pill opens as the draft: a new pill at the ring's end (no slot until Apply), or the open pill (or the draft
   already open) changed as the reply has it; the look the reply leaves out stays */
function agentOpenDraft(r) {
  const lib = AG.ring === AGENT_LIB, rg = lib ? null : ringById(AG.ring) || curRing(), list = lib ? S.settings.library.pills : rg.pills, d = AG.open;
  // (a library pill takes only what its editor shows: no ring shows, places or turns it)
  const set = ['icon', 'iconOnly', ...(lib ? [] : ['showIf', 'apps', 'dial', 'at', 'under'])].filter(k => r.pill[k] !== undefined);
  const fields = { label: r.pill.label, input: r.pill.input, hint: r.pill.hint, steps: clone(r.pill.steps) };
  for (const k of set) fields[k] = clone(r.pill[k]);
  // (in the library the open pill is always the one: a create fills the new one)
  const p = list.find(x => x.id === (d ? d.id : lib || r.action === 'edit' ? AG.pill : ''));
  // the editor already on it: no page fade, so only what changed moves
  const shown = !!p && (lib || S.page === 'rings') && S.pillId === p.id;
  if (p) {
    if (!d) AG.open = { id: p.id, ring: lib ? AGENT_LIB : rg.id, orig: clone(p) };
    const was = { steps: p.steps };
    // through normPill like a new pill: lanes too deep or steps that aren't objects don't get in
    const np = normPill({ ...p, ...fields });
    Object.assign(p, { label: np.label, input: np.input, hint: np.hint, steps: np.steps });
    for (const k of set) { if (np[k] !== undefined) p[k] = np[k]; else delete p[k]; }
    landSteps = { pill: p.id, paths: agentLanding(was, p) };
  } else {
    const np = normPill({ icon: 'auto', ...fields, slot: '' });
    rg.pills.push(np);
    AG.open = { id: np.id, ring: rg.id, orig: null };
    landSteps = { pill: np.id, paths: null };
  }
  S.sel = null;
  if (lib) renderPage(); else openPill(AG.open.id);
  const page = shown && $('#view > .page');
  if (page) page.classList.remove('fade-in');
}
/* A create on a library pill the file has (the user asked for a new one) never overwrites it: it fills a new library pill,
   as Add a pill's Build with agent opens one. The open pill's draft and held changes ask first; the conversation goes along */
function agentLibCreate(r) {
  const keep = { turns: AG.turns, cat: AG.cat };
  paintAgent();   // (not building now: Cancel leaves the bar on that pill)
  askLeave('ring', () => {
    const p = agentBlank();
    // (a draft discarded first reset the conversation; the new pill is its pill, so opening it doesn't)
    Object.assign(AG, keep, { ring: AGENT_LIB, pill: p.id });
    openLibPill(p, true, '.ed-agent .ag-in');
    AG.result = r;
    agentOpenDraft(r);
  });
}
/* The cards an edit's draft lands (landCards), as stepPath keys in the new steps: a new step with its lanes, a changed one
   (Agent.diffPill), and inside a kept one only what changed in its lanes */
function agentLanding(before, after) {
  const out = new Set();
  const walk = (es, pre, all) => {
    let i = 0;
    for (const e of es) {
      if (e.state === 'removed') continue;
      const path = [...pre, i++], on = all || e.state === 'new';
      if (on || e.state === 'changed') out.add(JSON.stringify(path));
      for (const [k, l] of Object.entries(e.lanes)) walk(l, [...path, k], on);
    }
  };
  walk(Agent.diffPill(before, after, AG.cat || agentCatalog()).steps, [], false);   // (a draft opened without a send has no cat)
  return out;
}
// a key the user saved: an API call naming one that isn't is still to set up
const agentHasKey = n => !!(keyOf(n) || {}).has;
/* Discard: the draft goes and the page is where it was (the ring, or the pill before the edit) */
function agentDiscard() {
  const d = AG.open;
  agentDropDraft();
  agentReset();
  if (d && !d.orig) leaveEditor();
  renderPage(pageScroll());
}

/* The error's button, if it has one: Models & keys, a countdown, or Try again */
function agentErrBtn(e) {
  if (['key', 'badkey'].includes(e.kind)) return h('button.btn.sm.ag-fix', { type: 'button', onclick: agentToKey }, e.kind === 'badkey' ? 'Check key' : 'Add key');
  if (!['rate', 'busy', 'offline', 'timeout', 'noreply', 'signin', 'failed'].includes(e.kind)) return null;
  const left = e.kind === 'rate' ? Math.max(0, Math.ceil((e.until - Date.now()) / 1000)) : 0;
  return h('button.btn.sm.ag-retry', { type: 'button', disabled: left > 0, onclick: () => (e.canned ? agentSend(AGENT_GUESS, true) : agentSend(AG.draft || e.text)) }, agentRetryText(left));
}
const agentRetryText = left => (left > 0 ? `Try again in ${left} s` : 'Try again');
/* A rate limit's button counts down in place (a repaint would take focus from the bar) and never sends by itself;
   Build and Enter wait with it */
const agentWaiting = () => !!(AG.error && AG.error.kind === 'rate' && AG.error.until > Date.now());
function agentTick() {
  if (AG.tick || !agentWaiting()) return;
  AG.tick = setInterval(() => {
    const b = AG.error && $('.ag-retry', agentHost), left = AG.error ? Math.max(0, Math.ceil((AG.error.until - Date.now()) / 1000)) : 0;
    if (b) { b.disabled = left > 0; b.textContent = agentRetryText(left); }
    const go = !left && agentHost && $('.ag-go', agentHost), inp = go && $('.ag-in', agentHost);
    if (go && inp) go.disabled = !inp.value.trim();
    if (!b || !left) { clearInterval(AG.tick); AG.tick = 0; }
  }, 1000);
}
/* The key is missing or wrong: Models, at the Google row, picked */
function agentToKey() {
  AG.error = null;
  clearInterval(AG.tick); AG.tick = 0;
  // (leaving a ring or pill with changes asks first: the row is picked once Models shows)
  askLeave('ring', () => {
    showPage('models');
    const row = $('.prov-row[data-prov="google"]');
    if (!row) return;
    selectProv('google');
    row.scrollIntoView({ block: 'center' });
    const f = $('#modInsp input, #modInsp [role="radio"][aria-checked="true"]') || row;
    if (f) f.focus({ preventScroll: true });
  });
}

function paintAgent() {
  if (!agentHost || !agentHost.isConnected) return;
  const lib = agentLib(), rg = lib ? null : curRing();
  // another ring or pill ends the conversation; the typed text stays in the bar
  if ((AG.turns.length || AG.error) && (AG.ring !== (lib ? AGENT_LIB : rg.id) || (AG.open ? AG.open.id : AG.pill) !== S.pillId)) agentReset();
  const p = !agentNew() && (lib ? S.settings.library.pills : rg.pills).find(x => x.id === S.pillId), busy = !!AG.busy;
  const ph = AG.question ? 'Your answer…' : AG.result ? 'Refine it…' : p ? `Change “${trunc(pillName(p), 20)}”…` : 'Describe a new pill…';
  // building: the text stays in the bar, read-only (and Escape cancels); it is cleared only by a build that worked
  const inp = h('input.ag-in', { type: 'text', value: busy ? AG.busy.text : AG.draft, placeholder: ph, maxlength: '2000', autocomplete: 'off', 'aria-label': 'Describe the pill', readonly: busy,
    oninput: () => { AG.draft = inp.value; build.disabled = !inp.value.trim() || agentWaiting(); },
    onkeydown: e => { if (e.key === 'Escape' && AG.busy) { e.preventDefault(); agentCancel(); } } });
  // Build; while building, the shared spinner in its place (no row above or below the bar), the word Cancel on keyboard focus or
  // once the pointer really moves over it: the mouse that clicked Build is still there, and Chromium's move after layout has no movement
  const build = busy ? h('button.btn.ghost.busy.ag-go', { type: 'button', onclick: agentCancel, onpointermove: e => { if (e.movementX || e.movementY) build.classList.add('armed'); } }, 'Cancel')
    : h('button.btn.primary.ag-go', { type: 'submit', disabled: !inp.value.trim() || agentWaiting() }, 'Build');
  const said = busy ? h('span.sr-only', { role: 'status' }, AG.busy.first ? 'Fixing…' : 'Building…') : null;
  const form = h('form.ag-bar' + (busy ? '.busy' : ''), { 'aria-busy': busy ? 'true' : null, onsubmit: e => { e.preventDefault(); agentSend(inp.value); } }, inp, build, said);
  const r = AG.result, e = AG.error;
  const status = busy ? null
    : [e ? h('div.ag-err', { role: 'alert' }, ico('alert', 14),
      h('div.ag-err-m', h('span.ag-err-t', e.title), e.detail ? h('span.ag-err-d', e.detail) : null), agentErrBtn(e)) : null,
      AG.question ? h('div.ag-q', { role: 'status' }, ico('chat', 14), h('span.ag-q-t', AG.question),
        h('span.ag-q-act',
          h('button.btn.ghost.sm.ag-discard', { type: 'button', onclick: () => { if (agentEmpty()) agentDiscard(); else { agentReset(); paintAgent(); } } }, 'Discard'),
          h('button.btn.sm.ag-guess', { type: 'button', onclick: () => agentSend(AGENT_GUESS, true) }, 'Build anyway'))) : null];
  /* The draft open in the editor (agentOpenDraft): only Discard and Apply, a row under the bar on the bar's own surface
     (N59). What a step lacks its card and pane say (Agent.lacks), not the builder */
  let prev = null;
  if (r && AG.open && pillById(AG.open.id)) {
    prev = h('div.ag-draft', { role: 'region', 'aria-label': 'Built pill' },
      h('button.btn.ghost.sm.ag-discard', { type: 'button', onclick: agentDiscard }, 'Discard'),
      h('button.btn.primary.sm.ag-apply', { type: 'button', onclick: agentApply }, 'Apply'));
  }
  const bar = prev ? h('div.ag-join', form, prev) : form;
  const typing = agentHost.contains(document.activeElement) && document.activeElement.classList.contains('ag-in');
  setKids(agentHost, bar, status);
  if (typing) inp.focus({ preventScroll: true });   // Build, Cancel and the repaints around them don't take the bar from you
  paintAgentBy();
  if (!agyAsked) askAgy();
  agentTick();
}
/* Who builds, beside Build (agentChoice). It comes, changes and goes by itself, never with the input the user may be typing
   in; an error about another builder, or a sign-in made since, goes with it */
function paintAgentBy() {
  const go = agentHost && agentHost.isConnected && $('.ag-go', agentHost);
  if (!go) return;
  const old = $('.ag-by', agentHost), by = AG.busy ? AG.busy.by : agentBy();
  if (!agentChoice()) { if (old) old.remove(); }
  else if (old) old.setValue(by);
  else {
    const dd = dropdown({ value: by, label: 'Build with', cls: 'inline ag-by',
      items: () => [{ value: 'google', label: 'Google key', icon: () => logo('gemini', 16) }, { value: 'antigravity', label: PROVIDERS.antigravity.name, icon: () => logo('antigravity', 16) }],
      onChange: v => { S.settings.buildWith = v; touch(); paintAgentBy(); } });
    dd.disabled = !!AG.busy;
    go.before(dd);
  }
  if (AG.error && (AG.error.by !== by || (AG.error.kind === 'signin' && S.agy === 'in'))) {
    AG.error = null;
    const err = $('.ag-err', agentHost);
    if (err) err.remove();
    go.disabled = !$('.ag-in', agentHost).value.trim();
  }
}
/* One call to the model through Rondell: the stable and volatile parts of the system prompt, the schema for the reply (or
   "json") and how long Rondell may take, its own json retry included */
function agentPost(b, message, timeout) {
  clearTimeout(AG.timer);
  AG.timer = setTimeout(() => agentDone({ id: b.id, error: 'noreply' }), timeout + AGENT_SLACK);
  host.post({ op: 'agentBuild', id: b.id, modelId: b.model, preset: AGENT_LLMS[b.by], system: Agent.systemParts(b.cat), schema: b.schema, message, timeout });
}
/* The bar ends in a state the user can act on, with the text back in it (kind: the error's, see Agent.errorText) */
function agentStop(e, text, canned) {
  clearInterval(AG.tick); AG.tick = 0;
  if (e.kind === 'signin') S.agy = 'out';   // signed out since the last look
  AG.error = { ...e, by: agentBy(), text, canned: !!canned, until: Date.now() + (e.retry || 0) * 1000 };
  if (!canned) AG.draft = text;
  paintAgent();
  const i = agentHost && $('.ag-in', agentHost);
  if (i) i.focus({ preventScroll: true });
}
function agentSend(text, canned) {
  text = String(text || '').trim();
  const lib = agentLib(), rg = lib ? null : curRing();
  // (in the library only on an open pill: a resend after Back has none)
  if (!text || AG.busy || !(lib ? S.pillId : rg) || agentWaiting()) return;
  if (!AG.turns.length) { AG.ring = lib ? AGENT_LIB : rg.id; AG.pill = S.pillId; }
  // nothing leaves the PC with a key in it
  if (Agent.findSecret(text)) { agentStop({ kind: 'secret', title: 'Remove the key first', detail: '' }, text, canned); return; }
  flushSave();   // a key pasted a moment ago is saved before Rondell reads it
  clearInterval(AG.tick); AG.tick = 0;
  const cat = agentCatalog(), id = 'ag' + (++AG.seq), by = agentBy();
  // a schema deep enough for the pills in play, and one that holds what is in their lanes, so none of it can be lost
  const play = [cat.pill && cat.pill.steps, AG.result && AG.result.pill.steps].filter(Boolean);
  const need = Math.max(0, ...play.map(s => Agent.levels(s, cat)));
  // snap: the conversation as it was, which a failed or cancelled build goes back to
  const snap = { turns: AG.turns.slice(), question: AG.question, result: AG.result, cat: AG.cat };
  AG.turns.push({ role: 'user', text });
  cat.asked = AG.turns.filter(t => t.role === 'user').map(t => t.text).join('\n');   // the models the user named (Agent.ownModels)
  const b = { id, by, model: cat.defaultModel, text, canned: !!canned, snap, cat, message: Agent.message(AG.turns),
    schema: Agent.schemaFor(cat, by, { need, steps: play }).schema, t0: Date.now(), first: null };
  Object.assign(AG, { error: null, question: '', busy: b });
  agentPost(b, b.message, AGENT_CALL);
  // a new pill opens in the editor now, empty, and builds there (the reply fills it, agentOpenDraft); the bar keeps focus
  if (!AG.open && !S.pillId) {
    const np = agentBlank();
    rg.pills.push(np);
    AG.open = { id: np.id, ring: rg.id, orig: null };
    b.placeholder = true;
    S.sel = null;
    openPill(np.id);
    const i = agentHost && $('.ag-in', agentHost);
    if (i) i.focus({ preventScroll: true });
  }
  paintAgent();
}
/* Back to before the send; the text in the bar again (a canned answer isn't text to retype). The empty pill that send
   opened goes, and the page is the ring again */
function agentBack(b) {
  clearTimeout(AG.timer);
  Object.assign(AG, b.snap, { busy: null });
  if (!b.canned) AG.draft = b.text;
  if (b.placeholder && agentEmpty()) { agentDropDraft(); leaveEditor(); renderPage(pageScroll()); }
}
function agentCancel() {
  if (!AG.busy) return;
  agentBack(AG.busy);
  AG.seq++;
  paintAgent();
  const i = $('.ag-in', agentHost); if (i) i.focus();
}
/* m: {id, text} or {id, error, status, detail, retry, quota}. A reply with problems gets one repair request (the reply
   and its problems), within the same time budget; the one with fewer problems is used. A failed or unreadable reply
   leaves the conversation as it was, the request back in the bar, and shows why (Agent.errorText). */
function agentDone(m) {
  const b = AG.busy;
  if (!b || m.id !== b.id) return;
  clearTimeout(AG.timer);
  // a library pill's reply once its editor is gone (Back, the nav, another pill; a new one dropped): nothing changes or paints
  const at = AG.open ? AG.open.id : AG.pill;
  if (AG.ring === AGENT_LIB && (S.page !== 'shortcuts' || S.pillId !== at || !pillById(at))) { agentReset(); return; }
  try {
    let r = m.error ? null : Agent.parseReply(m.text, b.cat), text = m.text, e = null;
    if (b.first) {   // the repair: keep the first reply unless this one is better
      if (!r || Agent.better(b.first.r, r) === b.first.r) ({ r, text } = b.first);
    } else if (r && Agent.needsRepair(r)) {
      const left = AGENT_BUDGET - (Date.now() - b.t0);
      if (left >= AGENT_MIN) {
        b.first = { r, text };
        b.id = 'ag' + (++AG.seq);
        agentPost(b, Agent.repairMessage(b.message, text, r), Math.min(AGENT_CALL, left));
        paintAgent();
        return;
      }
    }
    if (r && r.ok) {
      AG.busy = null;
      AG.turns.push({ role: 'assistant', text: String(text).trim() });
      AG.cat = b.cat; AG.draft = '';
      const lp = AG.ring === AGENT_LIB && libPlace();
      if (r.action === 'ask') AG.question = r.question;
      else if (r.action === 'create' && lp && !lp.fresh) { agentLibCreate(r); return; }
      else {
        // the model never saw an open pill's Record and replay recordings: the preview already has them back
        const open = (r.action === 'edit' || AG.open) && (agentPills(AG.ring) || curRing().pills).find(x => x.id === (AG.open ? AG.open.id : AG.pill));
        // nor its API calls' keys (shown blanked)
        if (open) { Agent.keepSetups(open.steps, r.pill.steps); Agent.keepApiSecrets(open.steps, r.pill.steps); }
        AG.result = r;
        agentOpenDraft(r);   // (it paints the page)
        return;
      }
    } else e = r ? Agent.errorText({ error: r.error, parse: true }) : Agent.errorText(m, b.by);
    if (e) { agentBack(b); AG.seq++; agentStop(e, b.text, b.canned); return; }
    const refocus = !document.activeElement || document.activeElement === document.body;
    paintAgent();
    const i = agentHost && $('.ag-in', agentHost);
    if (refocus && i) i.focus({ preventScroll: true });
    if (agentHost && agentHost.scrollIntoView) agentHost.scrollIntoView({ block: 'nearest' });
  } catch (x) {   // whatever went wrong, the bar doesn't wait for a spinner
    agentBack(b);
    agentStop({ kind: 'failed', title: "Couldn't build that", detail: String((x && x.message) || x).slice(0, 160) }, b.text, b.canned);
  }
}
/* Apply: the draft becomes the pill (N59: the only way in). A new one goes at the ring's end; a full ring offers the
   library instead (Cancel keeps the draft open). An edit (a library pill's always) gets Undo for a while. The editor stays open on it */
function agentApply() {
  const d = AG.open, list = d && agentPills(d.ring), p = list && list.find(x => x.id === d.id), rg = p && ringById(d.ring);
  if (!p) return;
  if (!d.orig && !ringRoom(rg)) {
    offerLibrary(rg, p, () => {
      if (AG.open !== d) return;
      agentDropDraft(); agentReset(); leaveEditor();
      libraryAdd(p, ': the ring is full');
      renderPage(pageScroll());
    });
    return;
  }
  undoBreak();
  AG.open = null;
  agentReset();
  if (d.orig) {
    touch(); renderPage(pageScroll());
    // Undo replaces the keys outright: fields the edit added (icon, showIf, apps…) go too
    const restore = () => { for (const k of Object.keys(p)) delete p[k]; Object.assign(p, d.orig); touch(); if (S.page === 'rings' || S.page === 'shortcuts') renderPage(pageScroll()); };
    toast({ text: `Changed “${trunc(pillName(p), 22)}”`, ms: AGENT_UNDO, action: { label: 'Undo', onClick: restore } });
    return;
  }
  // at the ring's end: a slot is a rank now
  insertPill(rg, p);
  touch(); renderPage(pageScroll());
  toast({ text: `Added “${trunc(pillName(p), 22)}”`, ms: 5000 });
}
