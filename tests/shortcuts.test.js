// Shortcuts for any ring or pill (docs/hotkeys-and-gestures.md) on the Settings page: the one control (key chips + gesture chip) on a
// ring's page (the trigger's pane: its Keys row; the global keys and gesture read-only in Shared keys, with its switch), in the pill inspector and on the Shortcuts page (the same data), normalize (old files, bad data), copies drop
// shortcuts, clashes for keys and gestures (shown, not blocked), the gesture port against Rust's cases, the recorder's title, Add a pill, keyboard, a narrow window.
// node tests/shortcuts.test.js [out dir] 
const fs = require("fs");
const path = require("path");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { until, poll, flushSave } = require("./lib/wait");
const { withOldRings } = require("./lib/stock-rings");
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const page = "file://" + path.join(root, "settings", "index.html") + "#still=1";
const DEFAULTS = withOldRings(JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8").replace(/^﻿/, "")));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const clone = (o) => JSON.parse(JSON.stringify(o));
const J = JSON.stringify;

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  // pane: open the ring's trigger pane (a click on its sentence), where its keys are
  const open = async ({ hash = "", mock, width = 1200, height = 900, reduced, pane } = {}) => {
    const p = await browser.newPage({ viewport: { width, height }, acceptDownloads: true });
    p.on("pageerror", (e) => errors.push(e.message));
    p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
    await p.addInitScript((mock) => {
      window.__saves = [];
      if (mock) window.rondellMock = mock;
      const log = console.log;
      console.log = (...a) => { if (a[0] === "[mock host] save") window.__saves.push(JSON.parse(JSON.stringify(a[1]))); log(...a); };
    }, mock || mockOf(() => {}));
    await p.goto(page + hash);
    await p.waitForSelector("#view > .page, .rb");
    if (reduced) await p.evaluate(() => { S.settings.reduceMotion = true; paintCalm(); });   // System → Reduce motion
    if (pane) await openPane(p);
    return p;
  };
  // the last save that passes test (among the saves from index `from` on: an nSaves taken before the action, so one from before
  // it can't satisfy the check), the page's pending edit saved at once (flushSave) instead of after its 400 ms debounce
  const lastSave = async (p, test = () => true, from = 0) => {
    await flushSave(p);
    return poll(async () => (await p.evaluate(() => window.__saves)).slice(from).filter(test).at(-1), { what: "a save where " + test });
  };
  const nSaves = (p) => p.evaluate(() => window.__saves.length);
  const ringOf = (s, id) => s.rings.find((r) => r.id === id);
  const pillOf = (s, id) => s.rings.flatMap((r) => r.pills).find((x) => x.id === id);
  // where the tests draw: a square in the middle of the screen-wide canvas, clear of the bar
  const canvas = async (p) => { const b = await p.locator(".gest-cv").boundingBox(), s = Math.min(b.width, b.height) * .6; return { x: b.x + (b.width - s) / 2, y: b.y + (b.height - s) / 2 - 60, w: s, h: s }; };
  // one move per point, no waits: the recorder keeps each move of 1 px or more, and only its ms (clamped) reads the timeStamps
  const draw = async (p, fr) => {
    const c = await canvas(p), at = (q) => [c.x + q[0] * c.w, c.y + q[1] * c.h];
    await p.mouse.move(...at(fr[0]));
    await p.mouse.down();
    for (const q of fr.slice(1)) await p.mouse.move(...at(q));
    await p.mouse.up();
  };
  const circle = (r = 0.3, k = 48, cx = 0.5, cy = 0.5) => Array.from({ length: k + 1 }, (_, i) => [cx + r * Math.sin(i / k * 2 * Math.PI), cy - r * Math.cos(i / k * 2 * Math.PI)]);
  const tick = [[0.2, 0.5], [0.35, 0.7], [0.5, 0.85], [0.65, 0.55], [0.8, 0.25]];
  const btn = (name) => `.modal .modal-foot button:has-text('${name}')`;
  // a saved gesture: 64 points of a drawing (fractions of the 0–1000 box)
  const pts = (fr) => { const out = []; for (let i = 0; i < 64; i++) { const t = i / 63 * (fr.length - 1), a = Math.min(Math.floor(t), fr.length - 2), f = t - a; out.push([Math.round((fr[a][0] + (fr[a + 1][0] - fr[a][0]) * f) * 1000), Math.round((fr[a][1] + (fr[a + 1][1] - fr[a][1]) * f) * 1000)]); } return out; };
  const G = (fr, margin = 20) => ({ points: pts(fr), ms: 900, margin });
  const CIRCLE = G(circle(0.5, 64)), TICK = G(tick);
  // a recorded key is added once the probe has said whether another app holds it
  const rec = async (p, sel, combo) => { await p.click(sel); await p.keyboard.press(combo); await p.waitForFunction(() => !probeWaits.size); };
  const shot = (p, name) => p.screenshot({ path: path.join(out, name) });
  // a warning's mark (helpTip warn) under at: what its tooltip says, '' while none shows; label picks one ('Key clash',
  // 'Gesture clash', 'No hotkey')
  const warnOf = (p, at, label) => p.$$eval(`${at} .help.warn${label ? `[aria-label='${label}']` : ""}`, (m) => m.filter((b) => !b.hidden).map((b) => b.title || b.dataset.tip).join("|"));
  // the defaults with the global gesture removed (the stock one, a circle, would clash with the drawings here)
  const mockOf = (edit) => {
    const s = clone(DEFAULTS);
    s.gesture = { points: [], ms: 0, margin: 20, timeMargin: 60, size: 0, useSize: false, sizeMargin: 50 };
    edit(s);
    return { settings: s, defaults: clone(DEFAULTS) };
  };
  // a ring's keys: the Keys row of its trigger's pane (the sentence on the canvas opens it)
  const RING = ".when-pane .when-keys";
  const openPane = async (p) => { await p.click(".when-edit"); await p.waitForSelector(RING); };
  const capsOf = (p) => p.$$eval(".when .when-k", (e) => e.map((x) => x.tagName + " " + (x.textContent || "gesture")));
  // the Keys list's rows, in order: shared, key, gesture, add
  const rowsOf = (p) => p.$$eval(`${RING} .kt > .lrow`, (e) => e.map((x) => (x.matches(".when-shared") ? "shared" : x.matches(".kt-add") ? "add" : x.querySelector(".gch") ? "gesture" : x.querySelector(".keychip[data-combo]") ? "key" : "other")));
  const xOf = (combo) => `${RING} .lrow:has(> .keychip[data-combo='${combo}']) .kt-end .icon-btn`;

  // 1. A ring's page: the trigger sentence ends with [global keys] [keys] [gesture] as read-only caps; its pane's Keys row
  // edits the ring's own ([keys] [gesture] [+]; the global ones are Shared keys', section 12); Edit ring has no Gesture row
  let p = await open({ hash: "&page=rings&ring=text" });
  ok((await p.textContent(".when .when-t")) === "Opens when any text" && J(await capsOf(p)) === '["SPAN Ctrl+Space"]', "one rule: Opens when, the keys at the end of its sentence: " + J(await capsOf(p)));
  ok(await p.evaluate(() => document.querySelector(".when-s").lastElementChild.matches(".keychip.when-k") && document.querySelector(".when-t").nextElementSibling.matches(".when-k")), "the keys are in the sentence, right after its text");
  ok(await p.$eval(".when .when-k", (k) => k.matches(".keychip") && !k.querySelector("kbd") && k.querySelector(".kc-t").textContent === "Ctrl+Space"), "each key is one key chip: the combo's words on one surface, no caps inside");
  await openPane(p);
  ok((await p.textContent(".when-pane .kt-gh")) === "Keys" && (await p.getAttribute(`${RING} .kt`, "aria-labelledby")) === "ringScLbl" && (await p.$$(`${RING} .kt-add button[aria-label='Add a key']`)).length === 1, "the pane's Keys list holds them, titled Keys; + Key on its last row");
  ok(await p.isVisible(`${RING} button[aria-label='Add a key']`) && await p.isVisible(`${RING} button[aria-label='Record gesture']`), "no shortcut: + Key and + Gesture");
  ok((await p.textContent(`${RING} button[aria-label='Add a key']`)).trim() === "Key" && (await p.textContent(`${RING} .gest-b`)).trim() === "Gesture", "their labels are short");
  await p.keyboard.press("Escape");
  await p.click(".pane-tabs [role=radio]:has-text('Edit ring')");
  ok(!(await p.$(".lk .gest-b")) && !(await p.$$eval(".lk h4", (e) => e.map((x) => x.textContent))).includes("Gesture"), "the Edit ring pane has no Gesture row");
  await openPane(p);
  await rec(p, `${RING} button[aria-label='Add a key']`, "Alt+Digit1");
  let s = await lastSave(p, (x) => ringOf(x, "text").hotkeys);
  ok(J(ringOf(s, "text").hotkeys) === '["!1"]' && !ringOf(s, "files").hotkeys && !ringOf(s, "nothing").hotkeys && J(s.hotkeys) === J(DEFAULTS.hotkeys), "the key is saved on the Text selected ring only: " + J(s.rings.map((r) => r.hotkeys)));
  await rec(p, `${RING} button[aria-label='Add another key']`, "Control+Alt+KeyT");
  s = await lastSave(p, (x) => (ringOf(x, "text").hotkeys || []).length === 2);
  ok(J(ringOf(s, "text").hotkeys) === '["!1","^!t"]', "a ring takes several keys");
  // the gesture: its recorder is titled with the ring's name; it lands on the ring
  await p.click(`${RING} .gest-b`);
  ok((await p.textContent(".modal h2")) === "Text selected", "the recorder's title is the ring's name");
  await draw(p, circle());
  await p.click(btn("Done"));
  s = await lastSave(p, (x) => ringOf(x, "text").gesture);
  ok(ringOf(s, "text").gesture.points.length === 64 && !ringOf(s, "files").gesture && s.gesture.points.length === 0, "the gesture is saved on the Text selected ring only");
  const order = await rowsOf(p);
  ok(order.join() === "shared,key,key,gesture,add" && (await p.$$(`${RING} .kt-add > :not([hidden], .sr-only)`)).length === 1 && await p.isVisible(`${RING} .kt-add button[aria-label='Add another key']`), "the shared key, then a row per own key, the gesture's row, then + Key alone (the gesture is set): " + order);
  ok(J(await capsOf(p)) === '["SPAN Ctrl+Space","SPAN Alt+1","SPAN Ctrl+Alt+T","SPAN gesture"]', "the sentence ends with them too, in that order, read-only: " + J(await capsOf(p)));
  ok(await p.isVisible(`${RING} .gch .gest-b svg .dot`) && (await p.getAttribute(`${RING} .gest-b`, "aria-label")) === "Gesture recorded. Change", "the gesture chip shows the drawing with its start dot");
  await p.locator(".rb-main").evaluate((e) => (e.scrollTop = 0));
  await shot(p, "shortcuts-ring-line.png");
  // remove: a key, then the last one drops the property; the gesture's x
  await p.click(xOf("^!t"));
  await p.click(xOf("!1"));
  s = await lastSave(p, (x) => !ringOf(x, "text").hotkeys);
  ok(s && !("hotkeys" in ringOf(s, "text")) && ringOf(s, "text").gesture, "no keys left: the ring's hotkeys are dropped, its gesture stays");
  ok((await p.evaluate(() => document.activeElement.getAttribute("aria-label"))) === "Add a key", "focus lands on + Key after removing the last key");
  await p.click(`${RING} .kt-end [aria-label="Remove gesture"]`);
  s = await lastSave(p, (x) => !ringOf(x, "text").gesture);
  ok(s && !("gesture" in ringOf(s, "text")), "the gesture's x removes it");
  ok((await p.evaluate(() => document.activeElement.getAttribute("aria-label"))) === "Record gesture", "and focus lands on + Gesture");
  // Undo takes a ring's shortcut back
  await rec(p, `${RING} button[aria-label='Add a key']`, "Alt+Digit1");
  await lastSave(p, (x) => ringOf(x, "text").hotkeys);
  await p.click(".undo-b");
  s = await lastSave(p, (x) => !ringOf(x, "text").hotkeys && x.rings.length);
  const capsAfter = await capsOf(p);
  ok(s && !ringOf(s, "text").hotkeys && (await p.isVisible(`${RING} button[aria-label='Add a key']`)) && capsAfter[0] === "SPAN Ctrl+Space" && !capsAfter.includes("SPAN Alt+1"), "Undo takes it back and the pane and the sentence show it: " + J(capsAfter));
  await p.close();

  // 2. A ring nothing opens (no rules, no pill opens it): "Never opens" until it has a shortcut
  p = await open({ hash: "&page=rings&ring=lone", mock: mockOf((m) => { m.rings.push({ id: "lone", name: "Lone", tap: "ring", pills: [] }); }) });
  const neverTip = (sel) => p.$eval(sel, (m) => m.title || m.dataset.tip);
  ok((await p.textContent(".when .when-t")) === "Opens with no key" && (await neverTip(".when .help.warn[aria-label='Never opens']")) === "Never opens. Give it a key, a gesture or a condition." && !(await p.$(".when .when-k")), "a ring with no rule says it never opens: 'Opens with no key', its Never opens mark");
  await openPane(p);
  ok(await p.isVisible(".when-pane .kt-gh .help.warn[aria-label='Never opens']") && (await p.textContent(".when-pane .pane-head h2")) === "Opens with", "its pane is 'Opens with' and its mark after Keys says it never opens");
  ok(!(await p.$(`${RING} .shared`)) && !(await p.$(".when .when-k")), "no rule can pick it, so the global keys aren't shown there");
  await rec(p, `${RING} button[aria-label='Add a key']`, "Alt+Digit5");
  await lastSave(p, (x) => ringOf(x, "lone").hotkeys);
  ok(!(await p.isVisible(".help.warn[aria-label='Never opens']")) && (await p.textContent(".when .when-t")) === "Opens with" && J(await capsOf(p)) === '["SPAN Alt+5"]', "with a key it opens, so the warning goes; the sentence is 'Opens with' its key");
  await p.click(xOf("!5"));
  ok(await p.isVisible(".when-pane .kt-gh .help.warn[aria-label='Never opens']") && await p.isVisible(".when .help.warn[aria-label='Never opens']"), "and comes back without it, in the pane and the sentence");
  await p.close();

  // 3. The pill inspector: "Shortcut" with a key and a gesture; they land on that pill only; the recorder is titled with the pill
  p = await open({ hash: "&page=rings&ring=text" });
  await p.click(".rpill:has-text('Improve')");
  await p.waitForSelector(".pp-hk");
  ok((await p.textContent(".flow-start .when-w")) === "or with" && !(await p.isVisible(".flow-start:has-text('Hotkey')")), "the start card's sentence is 'Picked from … or with …'");
  await rec(p, ".pp-hk button[aria-label='Add a key']", "Alt+Digit2");
  ok(!(await p.isVisible(".pp-hk .keys button[aria-label*='key']")), "a pill takes one key: no + after it");
  await p.click(".pp-hk .gest-b");
  ok((await p.textContent(".modal h2")) === "Improve", "the recorder's title is the pill's name");
  await draw(p, tick);
  await p.click(btn("Done"));
  s = await lastSave(p, (x) => pillOf(x, "sel_improve").gesture);
  ok(pillOf(s, "sel_improve").hotkey === "!2" && pillOf(s, "sel_improve").gesture.points.length === 64
    && s.rings.flatMap((r) => r.pills).filter((x) => x.gesture || x.hotkey).length === 1, "key and gesture saved on Improve only");
  ok((await p.getAttribute(".flow-start .keychip[data-combo]", "data-combo")) === "!2", "the start card holds the key");
  await shot(p, "shortcuts-pill.png");
  await p.click(".pp-hk .gch [aria-label='Remove gesture']");
  s = await lastSave(p, (x) => !pillOf(x, "sel_improve").gesture);
  ok(s && pillOf(s, "sel_improve").hotkey === "!2" && !("gesture" in pillOf(s, "sel_improve")), "remove the gesture: the key stays");
  // 3b. copies drop them: Duplicate, Copy as text, a pasted pill
  await p.click(".pp-hk .gest-b");
  await draw(p, tick);
  await p.click(btn("Done"));
  await lastSave(p, (x) => pillOf(x, "sel_improve").gesture);
  await p.click(".pill-panel .ed-acts button:has-text('Duplicate')");
  s = await lastSave(p, (x) => x.rings.flatMap((r) => r.pills).some((q) => q.label === "Improve copy"));
  const copy = s.rings.flatMap((r) => r.pills).find((q) => q.label === "Improve copy");
  ok(copy && !("hotkey" in copy) && !("gesture" in copy) && pillOf(s, "sel_improve").hotkey === "!2" && pillOf(s, "sel_improve").gesture, "Duplicate: the copy has no key and no gesture, the source keeps both");
  ok(await p.isVisible(".pp-hk button[aria-label='Add a key']") && await p.isVisible(".pp-hk button[aria-label='Record gesture']"), "the copy's inspector offers + Key and + Gesture");
  // Copy as text carries neither; a pasted pill that has them arrives without
  await p.evaluate(() => { Object.defineProperty(navigator, "clipboard", { value: { writeText: async (t) => { window.__clip = t; } }, configurable: true }); });
  await p.click(".pill-panel .ed-acts button:has-text('Copy as text')");
  const clip = await p.evaluate(() => window.__clip);
  ok(clip && clip.includes("rondellPill") && !clip.includes('"hotkey"') && !clip.includes('"gesture"'), "Copy as text carries neither");
  const theirs = JSON.parse(clip);
  theirs.pill.label = "Pasted"; theirs.pill.hotkey = "!9"; theirs.pill.gesture = { points: [[0, 0], [1000, 1000]], ms: 500, margin: 20 };
  await p.click(".ed-back");
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.click(".lk-ring button:has-text('Paste…')");
  await p.fill(".paste-in", J(theirs));
  await p.click(btn("Add it"));
  s = await lastSave(p, (x) => x.rings.flatMap((r) => r.pills).some((q) => q.label === "Pasted"));
  const pasted = s.rings.flatMap((r) => r.pills).find((q) => q.label === "Pasted");
  ok(pasted && !("hotkey" in pasted) && !("gesture" in pasted), "a pasted pill has neither key nor gesture");
  await p.close();

  // 4. A ring copy gets no keys and no gesture, and neither do its pills
  const withSc = mockOf((m) => {
    const t = m.rings.find((r) => r.id === "text");
    t.hotkeys = ["!1"]; t.gesture = clone(CIRCLE);
    t.pills.find((x) => x.id === "sel_improve").hotkey = "!2";
    t.pills.find((x) => x.id === "sel_improve").gesture = clone(TICK);
  });
  p = await open({ hash: "&page=rings&ring=text", mock: withSc, pane: true });
  ok((await p.$$eval(`${RING} .keychip[data-combo]`, (e) => e.map((x) => x.dataset.combo))).join() === "!1" && await p.isVisible(`${RING} .gch .gest-b svg`), "a ring's saved key and gesture show on its page");
  await p.keyboard.press("Escape");
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.click(".lk-ring button:has-text('Duplicate')");
  s = await lastSave(p, (x) => x.rings.length === DEFAULTS.rings.length + 1);
  const dup = s.rings.find((r) => r.name === "Text selected copy");
  ok(dup && !("hotkeys" in dup) && !("gesture" in dup) && dup.pills.every((q) => !("hotkey" in q) && !("gesture" in q)), "Duplicate ring: no keys and no gesture on the copy or its pills");
  ok(J(ringOf(s, "text").hotkeys) === '["!1"]' && ringOf(s, "text").gesture.points.length === 64 && pillOf(s, "sel_improve").hotkey === "!2" && pillOf(s, "sel_improve").gesture, "the source keeps everything");
  await openPane(p);
  ok((await p.textContent(".rb-title")) === "Text selected copy" && !(await p.isVisible(`${RING} .keychip:not(.shared)`)) && await p.isVisible(`${RING} button[aria-label='Add a key']`), "the copy's page starts with + Key");
  await p.close();

  // 5. Normalize: an old file keeps working; bad data is dropped; good data is kept and clamped
  const saveOf = async (settings) => {
    const q = await open({ hash: "&page=media", mock: { settings, defaults: clone(DEFAULTS) } });
    await q.fill("#view .md-step input[type=range]", "5");   // any edit saves the whole, normalized settings
    const sv = await lastSave(q);
    await q.close();
    return sv;
  };
  let sv = await saveOf(clone(DEFAULTS));
  ok(sv.rings.every((r) => !("hotkeys" in r) && !("gesture" in r) && r.pills.every((x) => !("gesture" in x))), "an old file: no ring hotkeys, no pill gestures appear");
  const bad = mockOf((m) => {
    m.rings[0].hotkeys = ["", 5, null, "!1", "!1", " ^!t "];
    m.rings[1].hotkeys = "!1"; m.rings[2].hotkeys = [];
    m.hotkeys = ["!0", 6, null, " !0 ", ""];
    m.rings[0].pills[2].hotkey = 7; m.rings[0].pills[3].hotkey = " ^!8 "; m.rings[1].pills[0].hotkey = {};
    m.rings[0].pills[0].gesture = { points: [[5, 5]], ms: 900, margin: 20 };
    m.rings[0].pills[1].gesture = { points: [[0, 0], [500, 500], [1000, 0]], ms: 99999, margin: 99 };
    m.rings[1].pills[0].gesture = "x";
    m.rings[2].pills[0].gesture = { points: [], ms: 0, margin: 10 };
  }).settings;
  sv = await saveOf(bad);
  const [T, N, F] = ["text", "nothing", "files"].map((id) => ringOf(sv, id));   // (the file's order: text, nothing, files)
  ok(J(T.hotkeys) === '["5","!1","^!t"]' && !("hotkeys" in N) && !("hotkeys" in F), "ring hotkeys: junk dropped, a number kept as Rust reads it, each key once, a non-list or an empty list dropped: " + J(sv.rings.map((r) => r.hotkeys)));
  ok(J(sv.hotkeys) === '["!0","6"]' && T.pills[2].hotkey === "7" && T.pills[3].hotkey === "^!8" && !("hotkey" in N.pills[0]), "the global hotkeys and a pill's hotkey the same way: " + J([sv.hotkeys, T.pills.map((x) => x.hotkey), N.pills[0].hotkey]));
  ok(!("gesture" in T.pills[0]) && J(T.pills[1].gesture) === J({ points: [[0, 0], [500, 500], [1000, 0]], ms: 4000, margin: 40, timeMargin: 60, size: 0, useSize: false, sizeMargin: 50 })
    && !("gesture" in N.pills[0]) && !("gesture" in F.pills[0]), "pill gestures: one point, a non-object and no points dropped; a good one kept and clamped: " + J(sv.rings.flatMap((r) => r.pills.map((x) => x.gesture))));
  // import and export keep them
  p = await open({ hash: "&page=settings&section=backup" });
  const file = { rings: [{ id: "x", name: "X", tap: "ring", hotkeys: ["^!9"], gesture: G(circle(0.5, 64)), pills: [{ id: "px", label: "P", steps: [{ type: "notify", text: "hi" }], hotkey: "^!8", gesture: G(tick) }] }], rules: [{ id: "rx", when: "text", ring: "x" }] };
  const [fc] = await Promise.all([p.waitForEvent("filechooser"), p.click(".sys-card button:has-text('Import…')")]);
  await fc.setFiles({ name: "s.json", mimeType: "application/json", buffer: Buffer.from(J(file)) });
  await p.waitForSelector(".modal");
  await p.click(btn("Import"));
  s = await lastSave(p, (x) => ringOf(x, "x"));
  ok(J(ringOf(s, "x").hotkeys) === '["^!9"]' && ringOf(s, "x").gesture.points.length === 64 && pillOf(s, "px").hotkey === "^!8" && pillOf(s, "px").gesture.points.length === 64, "import keeps a ring's keys and gesture and a pill's");
  await p.waitForSelector(".modal", { state: "hidden" });   // the import's dialog has closed
  await p.click("#nav .nav-ring:has-text('Backup')").catch(() => {});
  const [dl] = await Promise.all([p.waitForEvent("download"), p.click(".sys-card button:has-text('Export…')")]);
  const ex = JSON.parse(fs.readFileSync(await dl.path(), "utf8"));
  ok(J(ringOf(ex, "x").hotkeys) === '["^!9"]' && ringOf(ex, "x").gesture.points.length === 64 && pillOf(ex, "px").gesture.points.length === 64, "export has them too");
  await p.close();

  // 6. Clashes are shown, not blocked: a key another owner has
  const hasKeys = mockOf((m) => {
    m.rings.find((r) => r.id === "text").hotkeys = ["!1"];
    m.rings.find((r) => r.id === "text").pills.find((x) => x.id === "sel_improve").hotkey = "!2";
  });
  p = await open({ hash: "&page=rings&ring=files", mock: hasKeys, pane: true });
  ok(!(await warnOf(p, `${RING}`)), "no clash, no warning");
  await rec(p, `${RING} button[aria-label='Add a key']`, "Alt+Digit1");
  ok((await warnOf(p, `${RING}`, "Key clash")).trim() === "Text selected ring uses this" && await p.isVisible(`${RING} .keychip.bad`), "another ring's key: 'Text selected ring uses this', the chip is flagged");
  s = await lastSave(p, (x) => ringOf(x, "files").hotkeys);
  ok(J(ringOf(s, "files").hotkeys) === '["!1"]', "and it is saved: a clash isn't blocked");
  // the same key recorded again: nothing added, and the clash's mark and the chip's flag stay
  await rec(p, `${RING} button[aria-label='Add another key']`, "Alt+Digit1");
  await p.evaluate(() => new Promise((r) => setTimeout(r, 30)));
  ok((await warnOf(p, `${RING}`, "Key clash")).trim() === "Text selected ring uses this" && await p.isVisible(`${RING} .keychip.bad[data-combo='!1']`)
    && (await p.$$(`${RING} .keychip[data-combo]`)).length === 1, "the same key again: one chip, still flagged, its mark still there");
  await rec(p, `${RING} button[aria-label='Add another key']`, "Alt+Digit2");
  ok((await warnOf(p, `${RING}`, "Key clash")).includes("Text selected ring, Improve use this"), "a pill's key names the pill; both owners are listed");
  await p.click(xOf("!2"));
  await rec(p, `${RING} button[aria-label='Add another key']`, "Control+Space");
  ok((await warnOf(p, `${RING}`, "Key clash")).includes("Text selected ring, Global use this"), "the global hotkeys: 'Global uses this' (listed with the other owner)");
  await p.click(xOf("^Space"));
  await shot(p, "shortcuts-clash-ring.png");
  await p.click(xOf("!1"));
  ok(!(await warnOf(p, `${RING}`)) && !(await p.isVisible(`${RING} .keychip.bad`)), "remove the clashing keys: the warning goes");
  await p.close();

  // 6a. Windows' own shortcuts and keys another program holds (op keyProbe; the mock's keysHeld): asked in a dialog right
  // after recording (Use anyway saves the key, Cancel drops it), then said on the chip; the ones Windows keeps are refused,
  // with no dialog; Explorer's keys fail the probe too and still say Windows
  p = await open({ hash: "&page=rings&ring=files", mock: { ...mockOf((m) => { m.rings.find((r) => r.id === "files").hotkeys = ["!7"]; }), keysHeld: ["^!k", "#e"] }, pane: true });
  const clash = () => warnOf(p, `${RING}`, "Key clash").then((t) => t.trim());
  const dialog = async () => { await p.waitForSelector(".modal[role=dialog]"); await p.waitForTimeout(60); return { title: (await p.textContent(".modal .modal-head h2")).trim(), warn: await p.$$eval(".modal .warn-list li", (l) => l.map((x) => x.textContent)), focus: await p.evaluate(() => document.activeElement.textContent) }; };
  const noDialog = () => p.$(".modal[role=dialog]").then((d) => !d);
  const keysNow = () => p.$$eval(`${RING} .keychip[data-combo]`, (c) => c.map((x) => x.dataset.combo).join());
  let from = await nSaves(p);
  await rec(p, `${RING} button[aria-label='Add another key']`, "Meta+KeyV");
  let d = await dialog();
  ok(d.title === "Windows uses Win + V" && d.warn.join() === "Windows' shortcut stops working" && d.focus === "Use anyway", "Win + V: a dialog names Windows and the key, Use anyway in focus: " + J(d));
  ok(await keysNow() === "!7", "the key waits for the answer");
  const mhd = await p.$eval(".modal[role=dialog]", (m) => { const s = getComputedStyle(m.querySelector(".modal-head h2")), f = m.querySelector(".modal-foot"), b = [...f.querySelectorAll(".btn")];
    return [s.fontSize, s.fontWeight, /Geist/.test(s.fontFamily), getComputedStyle(f).justifyContent, b.map((x) => x.textContent).join("|"), b.at(-1).matches(".primary")].join(); });
  ok(mhd === "18px,600,true,flex-end,Cancel|Use anyway,true", "the dialog: a Geist 18/600 head, a right-aligned foot with the primary last: " + mhd);
  await shot(p, "shortcuts-windows-modal.png");
  await p.keyboard.press("Enter");
  await p.waitForSelector(`${RING} .keychip.bad[data-combo='#v']`);
  ok(await noDialog() && await p.evaluate(() => document.activeElement.getAttribute("aria-label")) === "Add another key", "Enter is Use anyway; focus back on the keys");
  ok(await clash() === "Windows uses this", "Win + V: 'Windows uses this', the chip is flagged");
  s = await lastSave(p, (x) => ringOf(x, "files").hotkeys, from);
  ok(J(ringOf(s, "files").hotkeys) === '["!7","#v"]', "and it is saved: Windows' key isn't blocked");
  await shot(p, "shortcuts-windows-clash.png");
  await p.click(xOf("#v"));
  for (const [combo, name] of [["Meta+KeyL", "Win + L"], ["Control+Alt+Delete", "Ctrl + Alt + Delete"]]) {
    await rec(p, `${RING} button[aria-label='Add another key']`, combo);
    ok((await p.textContent(`${RING} .keychip.rec .live`)) === "Windows keeps this" && await keysNow() === "!7" && await noDialog(), name + ": refused, the recorder says 'Windows keeps this', no dialog");
    await p.keyboard.press("Escape");
  }
  await flushSave(p);   // the removal above is saved first
  from = await nSaves(p);
  await rec(p, `${RING} button[aria-label='Add another key']`, "Control+Alt+KeyK");
  d = await dialog();
  ok(d.title === "Another app uses Ctrl + Alt + K" && d.warn.join() === "That app's shortcut stops working", "a key another program holds: a dialog once the probe answers: " + J(d));
  await p.keyboard.press("Escape");
  await p.waitForTimeout(450);
  ok(await noDialog() && await keysNow() === "!7" && await nSaves(p) === from && await p.evaluate(() => document.activeElement.getAttribute("aria-label")) === "Add another key",
    "Esc is Cancel: the new key dropped, the old one kept, nothing saved, focus back on the keys: " + J([await noDialog(), await keysNow(), await nSaves(p) - from, await p.evaluate(() => document.activeElement.outerHTML.slice(0, 120))]));
  await rec(p, `${RING} button[aria-label='Add another key']`, "Control+Alt+KeyK");
  await dialog();
  await p.click(btn("Use anyway"));
  await p.waitForSelector(`${RING} .keychip.bad[data-combo='^!k']`);
  ok(await clash() === "Another app uses this", "Use anyway: 'Another app uses this' on the chip");
  s = await lastSave(p, (x) => ringOf(x, "files").hotkeys, from);
  ok(J(ringOf(s, "files").hotkeys) === '["!7","^!k"]', "and it is saved");
  await shot(p, "shortcuts-other-app.png");
  await p.click(xOf("^!k"));
  await rec(p, `${RING} button[aria-label='Add another key']`, "Meta+KeyE");
  ok((await dialog()).title === "Windows uses Win + E", "Win + E, held per the probe (Explorer's), says Windows, not another app");
  await p.click(btn("Use anyway"));
  await p.waitForSelector(`${RING} .keychip.bad[data-combo='#e']`);
  ok(await clash() === "Windows uses this", "and so does its chip");
  await p.click(xOf("#e"));
  await rec(p, `${RING} button[aria-label='Add another key']`, "Meta+KeyJ");
  await p.waitForSelector(`${RING} .keychip[data-combo='#j']`);
  await p.waitForTimeout(150);   // the probe's answer is in
  ok(await noDialog() && !(await warnOf(p, `${RING}`)) && !(await p.$(`${RING} .keychip.bad`)), "Win + J, held by nobody: no dialog, nothing said");
  ok(await p.evaluate(() => keysHeld.has("#j") && keysHeld.has("^!k") && !keysHeld.has("#v")), "keys are probed once and cached; Windows' own aren't probed");
  await p.close();

  // 6c. Rondell catches a hotkey's keys while it records (op keyCatch: Windows acts on Win + V before the page sees it); the
  // mock's catch runs with rondellMock.keyCatch, and the test sends what it would catch
  p = await open({ hash: "&page=rings&ring=files", mock: { ...mockOf(() => {}), keyCatch: true }, pane: true });
  const caught = (m) => p.evaluate((x) => window.settingsHost(Object.assign({ op: "keyCatch" }, x)), m);
  const catching = () => p.evaluate(() => window.__keyCatch === true);
  const live = () => p.textContent(`${RING} .keychip.rec .live`);
  await p.click(`${RING} button[aria-label='Add a key']`);
  ok(await poll(catching, { what: "the catch on" }), "recording a hotkey turns the catch on");
  await caught({ mods: ["Win"] });
  ok((await live()) === "Win + …", "the held modifiers as Rondell reports them: " + (await live()));
  await caught({ mods: [] });
  ok((await live()) === "Press your keys…", "all up: never stuck on Win + …");
  await caught({ mods: ["Win"], key: "v" });
  d = await dialog();
  ok(d.title === "Windows uses Win + V", "Win + V caught by Rondell: the Windows dialog: " + J(d));
  from = await nSaves(p);
  await p.keyboard.press("Enter");
  await p.waitForSelector(`${RING} .keychip.bad[data-combo='#v']`);
  ok(!(await catching()), "the recorder took the key: the catch is off");
  s = await lastSave(p, (x) => ringOf(x, "files").hotkeys, from);
  ok(J(ringOf(s, "files").hotkeys) === '["#v"]', "and Use anyway saved it");
  await p.click(`${RING} button[aria-label='Add another key']`);
  await caught({ mods: ["Alt"], key: "Space" });
  ok((await dialog()).title === "Windows uses Alt + Space", "Alt + Space too");
  await p.keyboard.press("Escape");
  await p.waitForTimeout(450);
  ok(await keysNow() === "#v", "Cancel: Alt + Space dropped");
  await p.click(`${RING} button[aria-label='Add another key']`);
  await caught({ mods: ["Win"], key: "l" });
  ok((await live()) === "Windows keeps this" && await noDialog(), "Win + L as caught: still refused");
  await caught({ mods: [], bad: true });
  ok((await live()) === "Can't use that key", "a key Rondell can't name: said");
  await caught({ end: "focus" });
  ok(!(await p.$(`${RING} .keychip.rec`)) && !(await catching()), "the catch ended (Settings lost the focus): the recorder stops");
  await p.click(`${RING} button[aria-label='Add another key']`);
  await p.keyboard.press("Escape");
  ok(!(await p.$(`${RING} .keychip.rec`)) && !(await catching()), "Esc ends the recorder and the catch");
  await p.close();
  // a saved hotkey is probed when it's painted, and a Windows key matches however it's written ("<#^D" is Win + Ctrl + D)
  p = await open({ hash: "&page=rings&ring=text", mock: { ...mockOf((m) => { m.rings.find((r) => r.id === "text").hotkeys = ["<#^D", "^!k"]; }), keysHeld: ["^!k"] }, pane: true });
  await p.waitForSelector(`${RING} .keychip.bad[data-combo='^!k']`);
  ok(await p.isVisible(`${RING} .keychip.bad[data-combo='<#^D']`) && (await warnOf(p, `${RING}`, "Key clash")).trim() === "Windows, Another app use this", "saved keys: Windows and another app named: " + (await warnOf(p, `${RING}`, "Key clash")));
  await p.close();

  // 6b. a gesture a stroke could match for two owners: said while recording, and on the chip
  const hasG = mockOf((m) => { m.rings.find((r) => r.id === "text").gesture = clone(CIRCLE); });
  p = await open({ hash: "&page=rings&ring=text", mock: hasG });
  await p.click(".rpill:has-text('Improve')");
  await p.waitForSelector(".pp-hk");
  await p.click(".pp-hk .gest-b");
  await draw(p, tick);
  ok((await p.textContent(".modal .rec-msg")) === "" , "a different drawing: no warning in the recorder");
  await draw(p, circle(0.28, 40));
  ok((await p.textContent(".modal .rec-msg")) === "Text selected ring uses this", "a similar circle: the recorder says 'Text selected ring uses this': " + (await p.textContent(".modal .rec-msg")));
  await shot(p, "shortcuts-clash-recorder.png");
  await p.fill(".modal input[type=range]", "5");
  ok((await p.textContent(".modal .rec-msg")) === "Text selected ring uses this", "the larger of the two margins counts: the ring's 20 % still reaches it");
  // the port of pure::gesture_match: a closed drawing may start anywhere, direction counts, a smaller one is within the margin
  await draw(p, circle(0.3, 48).slice(24).concat(circle(0.3, 48).slice(1, 25)));
  ok((await p.textContent(".modal .rec-msg")) === "Text selected ring uses this", "a circle drawn from the bottom is the same circle");
  await draw(p, circle(0.3, 48).map(([x, y]) => [1 - x, y]));
  ok((await p.textContent(".modal .rec-msg")) === "", "a circle the other way round is not");
  await draw(p, [[0.1, 0.5], [0.9, 0.5]]);
  ok((await p.textContent(".modal .rec-msg")) === "", "a straight line is not");
  await draw(p, circle(0.28, 40));
  await p.click(btn("Done"));
  s = await lastSave(p, (x) => pillOf(x, "sel_improve").gesture);
  ok(s && pillOf(s, "sel_improve").gesture.points.length === 64, "and it is saved");
  ok((await warnOf(p, ".pp-hk", "Gesture clash")).trim() === "Text selected ring uses this" && await p.isVisible(".pp-hk .gch.bad"), "the chip is flagged, with the owner named under it");
  await shot(p, "shortcuts-clash-pill.png");
  await p.click(".pp-hk .gch [aria-label='Remove gesture']");
  await p.click(".pp-hk .gest-b");
  await draw(p, tick);
  await p.click(btn("Done"));
  await lastSave(p, (x) => pillOf(x, "sel_improve").gesture && pillOf(x, "sel_improve").gesture.points[0][0] < 400);
  ok(!(await p.isVisible(".pp-hk .gch.bad")) && !(await warnOf(p, ".pp-hk")), "a check mark doesn't clash with a circle");
  await p.close();

  // 6c. The port judges the cases Rust's tests do (tests/fixtures/gesture-cases.json; core/gesture.rs shared_gesture_cases);
  // its functions are cut from the page's source (shortcuts.js), as settings-ring.test.js does
  const js = require("./lib/settings-source")();
  const port = new Function(js.slice(js.indexOf("const GESTURE_N ="), js.indexOf("function gestureShape(")) + js.slice(js.indexOf("const gestureShapes ="), js.indexOf("/* Two gestures"))
    + "; return { gestureNorm, gestureClosed, gestureMatch, gestureTimeWindow, gestureSizeOk };")();
  const fixture = JSON.parse(fs.readFileSync(path.join(root, "tests", "fixtures", "gesture-cases.json"), "utf8")), cases = fixture.cases;
  ok(cases.length >= 8, "the shared gesture cases are there");
  for (const c of cases) {
    const D = port.gestureNorm(c.drawing), S = port.gestureNorm({ points: c.stroke });
    const got = port.gestureMatch(D, S, c.drawing.margin / 100, port.gestureClosed(D));
    ok(got === c.match, `gesture case "${c.name}": the page says ${got}, Rust's test ${c.match}`);
  }
  for (const c of fixture.times) {
    const [lo, hi] = port.gestureTimeWindow(c.ms, c.timeMargin), got = c.took >= lo && c.took <= hi;
    ok(got === c.match, `time case ${J(c)}: the page says ${got}`);
  }
  for (const c of fixture.sizes) ok(port.gestureSizeOk(c.size, c.got, c.sizeMargin) === c.match, `size case ${J(c)}`);
  // one shape clashes whatever its time or size: a slower or bigger stroke passes through the other on its way
  const clashOf = (a, b) => p.evaluate(([a, b]) => gesturesClash(a, b), [a, b]);
  p = await open({ hash: "&page=shortcuts" });
  ok(await clashOf(CIRCLE, { ...CIRCLE, ms: 3000, timeMargin: 10 }) && await clashOf({ ...CIRCLE, useSize: true, size: 0.5 }, { ...CIRCLE, useSize: true, size: 0.1, sizeMargin: 10 }), "the same circle clashes at other times and sizes");
  await p.close();

  // 7. The Shortcuts page: lists and edits the same data
  const all = mockOf((mm) => {
    const t = mm.rings.find((r) => r.id === "text");
    t.hotkeys = ["!1"]; t.gesture = clone(CIRCLE);
    t.pills.find((x) => x.id === "sel_improve").hotkey = "!2";
    t.pills.find((x) => x.id === "sel_ask").gesture = clone(TICK);
    mm.gesture = G([[0.1, 0.9], [0.1, 0.1], [0.9, 0.9], [0.9, 0.1]]);   // an N
  });
  p = await open({ hash: "&page=shortcuts", mock: all });
  ok((await p.textContent(".page-head h2")) === "Shortcuts" && (await p.$$eval("#nav .nav-b", (b) => b.map((x) => x.textContent.trim()))).join() === "Rings,Models,Shortcuts,Settings", "the page and its nav item are 'Shortcuts'");
  ok((await p.$$eval("#view .sc-card h3, #view .insp h3", (c) => c.map((e) => e.textContent))).join() === "Global,Rings,Pills", "lists: Global, Rings, Pills; no inspector");
  const any = "#view .sc-card:has(h3:text-is('Global'))", rings = "#view .sc-card:has(h3:text-is('Rings'))", pills = "#view .sc-card:has(h3:text-is('Pills'))";
  ok((await p.$$eval(`${any} .keychip[data-combo]`, (e) => e.map((x) => x.dataset.combo))).join() === DEFAULTS.hotkeys.join() && await p.isVisible(`${any} .gch .gest-b svg`)
    && (await p.$$eval(`${any} .sc-l`, (e) => e.map((x) => x.textContent))).join() === "Hotkeys,Gesture,Hold time,Copy wait", "Global: Hotkeys, Gesture, Hold time and Copy wait rows with the global data");
  // Hold time (holdMs): the shared slider from the keys' column across the gesture's, its label's ? says what a tap
  // is; a move saves it; normalize keeps it 250–1000 ms in steps of 50 (store.rs hold_ms)
  const holdRow = `${any} .sc-row:has(.sc-l:text-is('Hold time'))`;
  ok((await p.textContent(`${holdRow} output`)) === "300 ms" && (await p.getAttribute(`${holdRow} input[type=range]`, "aria-valuetext")) === "300 milliseconds", "Hold time shows the default, 300 ms");
  ok(await p.$eval(`${holdRow} label`, (l) => l.control && l.control.type === "range" && !l.title && l.nextElementSibling.matches(".help.at-label") && /tap.*hold/.test(l.nextElementSibling.title)), "its label names the slider and its ? says a shorter press is a tap");
  ok(await p.evaluate(() => { const k = document.querySelector("#view .sc-row > .sc-k"), sl = document.querySelector("#view .sc-row > .slider-row"); return Math.round(k.getBoundingClientRect().left) === Math.round(sl.getBoundingClientRect().left); }), "the slider starts in the keys' column");
  const holdFrom = await nSaves(p);
  await p.$eval(`${holdRow} input`, (i) => { i.value = "650"; i.dispatchEvent(new Event("input", { bubbles: true })); });
  ok((await lastSave(p, (x) => x.holdMs === 650, holdFrom)).holdMs === 650 && (await p.textContent(`${holdRow} output`)) === "650 ms", "moving it saves holdMs");
  ok(await p.evaluate(() => [120, 251, 437, 425, 999, 5000, "600", null].map((v) => normalize({ ...clone(S.defaults), holdMs: v }).holdMs).join()) === "250,250,450,450,1000,1000,300,300", "normalize rounds holdMs to 50 within 250–1000, else 300");
  // Copy wait (copyWaitMs): the same slider under Hold time, 0 ms by default, its label's ? says what it's for; a
  // move saves it; normalize keeps it 0–1000 ms in steps of 100 (store.rs copy_wait_ms)
  const waitRow = `${any} .sc-row:has(.sc-l:text-is('Copy wait'))`;
  ok((await p.textContent(`${waitRow} output`)) === "0 ms" && (await p.getAttribute(`${waitRow} input[type=range]`, "aria-valuetext")) === "0 milliseconds"
    && await p.$eval(`${waitRow} label`, (l) => l.control && l.control.type === "range" && !l.title && l.nextElementSibling.matches(".help.at-label") && /slow apps/.test(l.nextElementSibling.title)), "Copy wait shows 0 ms, its label names the slider and its ? says it's for slow apps");
  const [wb, hb] = [await p.locator(`${waitRow} input[type=range]`).boundingBox(), await p.locator(`${holdRow} input[type=range]`).boundingBox()];
  ok(Math.round(wb.x) === Math.round(hb.x) && Math.round(wb.width) === Math.round(hb.width), "its slider lines up with Hold time's");
  const waitFrom = await nSaves(p);
  await p.$eval(`${waitRow} input`, (i) => { i.value = "400"; i.dispatchEvent(new Event("input", { bubbles: true })); });
  ok((await lastSave(p, (x) => x.copyWaitMs === 400, waitFrom)).copyWaitMs === 400 && (await p.textContent(`${waitRow} output`)) === "400 ms", "moving it saves copyWaitMs");
  ok(await p.evaluate(() => [0, 340, 350, -50, 5000, "500", null].map((v) => normalize({ ...clone(S.defaults), copyWaitMs: v }).copyWaitMs).join()) === "0,300,400,0,1000,0,0", "normalize rounds copyWaitMs to 100 within 0–1000, else 0");
  ok((await p.$$eval(`${rings} .sc-row .sc-name`, (e) => e.map((x) => x.textContent))).join() === "Text selected", "Rings lists only the rings with a key or gesture");
  const textRow = `${rings} .sc-row:has(.sc-name:text-is('Text selected'))`;
  ok(!(await p.$(`${textRow} small`)) && (await p.$$eval(`${textRow} .keychip[data-combo]`, (e) => e.map((x) => x.dataset.combo))).join() === "!1" && await p.isVisible(`${textRow} .gch .gest-b svg`), "a ring's row: its name, its rule underneath, its key and gesture");
  ok((await p.$$eval(`${pills} .sc-row .sc-name`, (e) => e.map((x) => x.textContent))).join() === "Improve,Ask", "Pills lists only the pills with a shortcut: " + (await p.$$eval(`${pills} .sc-row .sc-name`, (e) => e.map((x) => x.textContent))));
  ok((await p.textContent(`${pills} .sc-row:has(.sc-name:text-is('Improve')) small`)) === "Text selected", "a pill's row names its ring beside it");
  // List groups of 44 px rows, the keys and the gesture in the same two columns in every list,
  // a key chip: the whole combo on one surface (no caps inside), 24 high, padding 0 8 (2 right of its ×), radius 6, white
  // 10 % with a dark bottom edge, 12 / 600 t1, the plus t3; the gesture chip as high, centred on the same line
  const lg = await p.$$eval("#view .sc-card .lg", (gs) => gs.map((g) => { const s = getComputedStyle(g); return [s.backgroundColor, s.borderRadius, [...g.children].every((r) => r.matches(".lrow.sc-row") && r.getBoundingClientRect().height >= 44)].join(); }));
  ok(lg.length === 3 && lg.every((x) => x === "rgba(255, 255, 255, 0.04),12px,true"), "every list is a --s0 group, radius 12, of 44 px rows: " + lg.join(" | "));
  ok(await p.evaluate(() => ["sc-k", "sc-g"].every((c) => new Set([...document.querySelectorAll(`#view .sc-card:not(:has(#anyKeysLbl)) .sc-row > .${c}`)].map((e) => Math.round(e.getBoundingClientRect().left))).size === 1)),
    "the Rings and Pills lists' keys and gestures each share a column");
  // Global's rows each have one control: its gesture, drawn (the N here) or + Gesture (no global gesture), starts where
  // the first key chip and the sliders do
  const anyX = (q) => q.$$eval(`${any} :is(.sc-k .keychip:first-child, .sc-g .gch, .sc-row > .slider-row)`, (e) => e.map((x) => Math.round(x.getBoundingClientRect().left * 10) / 10));
  const oneX = (xs) => xs.length === 4 && Math.max(...xs) - Math.min(...xs) <= 1;
  const drawnX = await anyX(p);
  ok(oneX(drawnX) && await p.isVisible(`${any} .gch.keychip button[aria-label='Remove gesture']`), "Global's drawn gesture starts at the key chips' and the sliders' x: " + drawnX);
  const bare = await open({ hash: "&page=shortcuts" }), emptyX = await anyX(bare);
  await bare.locator(any).screenshot({ path: path.join(out, "gesture-align.png") });
  ok(oneX(emptyX) && (await bare.textContent(`${any} .sc-g .gest-b`)) === "Gesture", "+ Gesture starts there too: " + emptyX);
  await bare.close();
  const cap = await p.$eval(`${any} .keychip[data-combo]`, (k) => { const s = getComputedStyle(k), r = k.getBoundingClientRect(); return [r.height, !k.querySelector("kbd"), s.paddingLeft, s.paddingRight, s.borderRadius, s.backgroundColor, s.boxShadow, s.fontSize, s.fontWeight, s.color].join(); });
  ok(cap === "24,true,8px,2px,6px,rgba(255, 255, 255, 0.1),rgba(0, 0, 0, 0.3) 0px -1px 0px 0px inset,12px,600,rgb(237, 235, 231)", "a key chip: " + cap);
  const mid = (r) => Math.round(r.top + r.height / 2);
  const gk = await p.$eval(textRow, (r) => [r.querySelector(".keychip[data-combo]"), r.querySelector(".gch.keychip")].map((e) => e.getBoundingClientRect()).map((b) => ({ top: b.top, height: b.height })));
  ok(gk[0].height === 24 && gk[1].height === 24 && mid(gk[0]) === mid(gk[1]), "a ring row's key chip and gesture chip: both 24 high, on one line: " + JSON.stringify(gk));
  ok(await p.$eval(`${any} .keychip .plus`, (e) => getComputedStyle(e).color) === "rgb(143, 141, 137)", "the plus between caps is t3");
  ok(await p.$eval(`${pills} > .lg + .btn.ghost.sc-add`, (b) => !!b.querySelector("svg")) && !(await p.$(".sc-addrow")), "Add a pill is a ghost + button under the Pills list");
  await p.locator("#view").evaluate((e) => (e.scrollTop = 0));
  await shot(p, "shortcuts-page.png");
  // edit from the page, see it in place
  const nothingRow = `${rings} .sc-row:has(.sc-name:text-is('Nothing selected'))`;
  const listRing = async (q, name) => { await q.click(`${rings} .sc-add`); await q.click(`.popup .opt:has-text('${name}')`); await q.waitForSelector(`${rings} .sc-row:has(.sc-name:text-is('${name}'))`); };
  await listRing(p, "Nothing selected");
  await rec(p, `${nothingRow} button[aria-label='Add a key']`, "Alt+Digit7");
  s = await lastSave(p, (x) => ringOf(x, "nothing").hotkeys);
  ok(J(ringOf(s, "nothing").hotkeys) === '["!7"]', "a key set on the page lands on that ring");
  await p.click(`${nothingRow} .sc-name`);
  await p.waitForSelector(".when-s");
  ok(J(await capsOf(p)) === '["SPAN Ctrl+Space","SPAN Alt+7","SPAN gesture"]', "its sentence ends with that key: " + J(await capsOf(p)));
  await openPane(p);
  ok((await p.textContent(".rb-title")) === "Nothing selected" && (await p.$$eval(`${RING} .keychip[data-combo]`, (e) => e.map((x) => x.dataset.combo))).join() === "!7", "the name opens the ring, and its page shows that key");
  await p.click("#nav .nav-b:has-text('Shortcuts')");
  await p.click(`${pills} .sc-row:has(.sc-name:text-is('Improve')) .keychip .icon-btn`);
  await rec(p, `${pills} .sc-row:has(.sc-name:text-is('Improve')) button[aria-label='Add a key']`, "Control+Alt+KeyY");
  s = await lastSave(p, (x) => pillOf(x, "sel_improve").hotkey === "^!y");
  ok(s && pillOf(s, "sel_improve").hotkey === "^!y", "a pill's key changed on the page");
  await p.click(`${pills} .sc-row:has(.sc-name:text-is('Improve')) .sc-name`);
  await p.waitForSelector(".pp-hk");
  ok((await p.textContent(".pp-hk .keychip")).replace(/\s/g, "") === "Ctrl+Alt+Y", "the name opens the pill, and its inspector shows the key");
  await p.click(".ed-back");
  await p.click("#nav .nav-b:has-text('Shortcuts')");
  // the gesture of a pill, from the page: titled with the pill's name
  await p.click(`${pills} .sc-row:has(.sc-name:text-is('Ask')) .gest-b`);
  ok((await p.textContent(".modal h2")) === "Ask", "a pill's recorder on the page is titled with its name");
  await p.click(btn("Remove"));
  s = await lastSave(p, (x) => !pillOf(x, "sel_ask").gesture);
  ok(s && !("gesture" in pillOf(s, "sel_ask")), "Remove in the recorder drops the pill's gesture");
  // Global: its recorder is plain "Gesture"; a global edit saves
  await p.click(`${any} .gest-b`);
  ok((await p.textContent(".modal h2")) === "Gesture", "Global's recorder is titled Gesture");
  // the recorder (a full modal): the canvas is an --s1 field; its bar holds the title first and ends Remove, Cancel, Done (the primary last)
  const bar = await p.$eval(".modal.full", (m) => { const t = m.querySelector(".modal-foot h2"), s = getComputedStyle(t), btns = [...m.querySelectorAll(".modal-foot .btn")];
    return [getComputedStyle(m.querySelector(".gest-cv")).backgroundColor, m.querySelector(".modal-foot").firstElementChild.contains(t), /Geist/.test(s.fontFamily), s.fontWeight, btns.map((b) => b.textContent).join("|"), btns.at(-1).matches(".primary")].join(); });
  ok(bar === "rgba(255, 255, 255, 0.05),true,true,600,Remove|Cancel|Done,true", "the recorder: --s1 canvas, title first in Geist 600, Remove, Cancel, Done last: " + bar);
  await p.keyboard.press("Escape");
  // a clash shown on the page
  await rec(p, `${nothingRow} button[aria-label='Add another key']`, "Alt+Digit1");
  ok((await warnOf(p, `${nothingRow}`, "Key clash")).trim() === "Text selected ring uses this" && await p.isVisible(`${nothingRow} .keychip.bad`), "a clash shows in the row");
  ok(await p.$eval(`${nothingRow} .help.warn[aria-label='Key clash']`, (e) => getComputedStyle(e).color) === "rgb(240, 201, 135)", "a clash is said in warn ink");
  ok((await p.$$(`${textRow} .keychip.bad`)).length === 1 && (await warnOf(p, `${textRow}`, "Key clash")).trim() === "Nothing selected ring uses this", "and in the other owner's row, which updates at once");
  // the mark: right after the key chips, named, described by its message, centred on the chips; the row as tall without it
  const mk = `${nothingRow} .help.warn[aria-label='Key clash']`;
  const mark = await p.$eval(mk, (b) => { const d = document.getElementById(b.getAttribute("aria-describedby")), row = b.closest(".sc-row"), c = b.previousElementSibling;
    const mid = (e) => { const r = e.getBoundingClientRect(); return r.top + r.height / 2; }, tall = row.getBoundingClientRect().height;
    b.hidden = true; const bare = row.getBoundingClientRect().height; b.hidden = false;
    return { after: c.matches(".keychip[data-combo]"), desc: d.textContent === (b.title || b.dataset.tip), live: d.getAttribute("role"), size: b.offsetWidth + "x" + b.offsetHeight, off: Math.abs(mid(b) - mid(c)), tall, bare }; });
  ok(mark.after && mark.desc && mark.live === "status" && mark.size === "18x18" && mark.off < 1 && mark.tall === mark.bare, "the clash mark: after the chips, its message its description (a live region), 18 px, centred, the row's height the same: " + J(mark));
  await p.focus(`${nothingRow} .keychip[data-combo='!1'] .icon-btn`);
  await p.keyboard.press("Tab");
  await p.waitForSelector(".tip.on");
  ok(await p.evaluate(() => document.activeElement.getAttribute("aria-label")) === "Key clash" && (await p.textContent(".tip.on")) === "Text selected ring uses this", "Tab reaches the mark and its tip shows at once");
  await shot(p, "shortcuts-clash-page.png");
  await p.close();
  // no global hotkey and no gesture: Hotkeys' mark after + Key says so; the row stays a row's height
  p = await open({ hash: "&page=shortcuts", mock: mockOf((m) => { m.hotkeys = []; }) });
  const hotRow = `${any} .sc-row:has(#anyKeysLbl)`;
  const none = await p.$eval(hotRow, (r) => { const m = r.querySelector(".sc-k > .help.warn[aria-label='No hotkey']");
    return { says: m.hidden ? "" : m.title, after: !!m.closest(".sc-k") && !!r.querySelector(".sc-k button[aria-label='Add a key']"), h: Math.round(r.getBoundingClientRect().height), mh: m.offsetHeight }; });
  ok(none.says.startsWith("No hotkey is set") && none.after && none.h === 44 && none.mh === 18 && !(await p.$(`${hotRow} .rec-msg`)), "no hotkey: a mark after + Key, no line, the row 44 high: " + J(none));
  await rec(p, `${hotRow} button[aria-label='Add a key']`, "Control+Alt+KeyH");
  ok(!(await warnOf(p, hotRow, "No hotkey")), "a key set: the mark goes");
  await p.close();

  // 8. Add a pill: a searchable picker of the pills not listed, compact rows with a badge; the pick is listed, ready for + Key
  p = await open({ hash: "&page=shortcuts", mock: all });
  const add = `${pills} .sc-add`;
  await p.click(add);
  ok(await p.isVisible(".popup .search input[aria-label='Search pills']") && (await p.evaluate(() => document.activeElement.getAttribute("aria-label"))) === "Search pills", "the picker opens with its search focused");
  const heads = await p.$$eval(".popup .opt .badge", (e) => e.map((x) => x.textContent));
  ok(!(await p.$(".popup .dd-sec")) && heads.includes("Text selected") && heads.includes("File selected") && heads.includes("Nothing selected") && heads.includes("Ready-made"), "rows only, each with its ring's or Ready-made's badge: " + heads);
  const listed = await p.$$eval(".popup .opt .grow", (e) => e.map((x) => x.textContent));
  ok(listed.includes("Summarize") && listed.includes("Spelling") && !listed.includes("Improve"), "pills that have a shortcut aren't offered: " + listed);
  await shot(p, "shortcuts-picker.png");
  await p.fill(".popup .search input", "summ");
  const narrowed = await p.$$eval(".popup .opt:not(.foot)", (e) => e.map((x) => [x.querySelector(".grow").textContent, x.querySelector(".badge").textContent]));
  ok(J(narrowed[0]) === '["Summarize","File selected"]' && narrowed.every((x) => /summ/i.test(x[0])), "search narrows the list: " + J(narrowed));
  await p.fill(".popup .search input", "zzz");
  ok(await p.isVisible(".popup .dd-empty:has-text('No pill matches.')"), "nothing found says so");
  await p.keyboard.press("Escape");
  ok(!(await p.isVisible(".popup")) && (await p.evaluate(() => document.activeElement.className)).includes("sc-add"), "Escape closes it and focus returns to Add a pill");
  await p.click(add);
  await p.fill(".popup .search input", "summ");
  const activeRow = () => p.evaluate(() => document.getElementById(document.activeElement.getAttribute("aria-activedescendant")).querySelector(".grow").textContent);
  await p.keyboard.press("ArrowDown");
  ok(narrowed.length < 2 || (await activeRow()) === narrowed[1][0], "the arrow keys move in the list, focus stays in the search");
  await p.keyboard.press("ArrowUp");
  ok((await activeRow()) === "Summarize", "and back");
  await p.keyboard.press("Enter");
  const row = `${pills} .sc-row:has(.sc-name:text-is('Summarize'))`;
  ok(await p.isVisible(`${row} button[aria-label='Add a key']`) && await p.isVisible(`${row} button[aria-label='Record gesture']`) && (await p.textContent(`${row} small`)) === "File selected", "the pick is listed with + Key and + Gesture, its ring underneath");
  ok((await p.evaluate(() => document.activeElement.getAttribute("aria-label"))) === "Add a key", "focus is on its + Key");
  await p.keyboard.press("Enter");
  await p.keyboard.press("Control+Alt+KeyS");
  s = await lastSave(p, (x) => pillOf(x, "file_summarize").hotkey);
  ok(pillOf(s, "file_summarize").hotkey === "^!s", "a key recorded from the keyboard lands on the picked pill");
  await p.close();

  // N66: a hovered Pills row's × has its own track: it never meets the gesture column or a clash line under it
  p = await open({ hash: "&page=shortcuts", mock: mockOf((mm) => { const t = mm.rings.find((r) => r.id === "text"); t.gesture = clone(CIRCLE); t.pills.find((x) => x.id === "sel_ask").gesture = clone(CIRCLE); }) });
  const hrow = `${pills} .sc-row:has(.sc-name:text-is('Ask'))`;
  await p.hover(hrow);
  const hit = await p.$eval(hrow, (r) => {
    const x = r.querySelector(".sc-rm").getBoundingClientRect(), meet = (a) => a.width && a.left < x.right && a.right > x.left && a.top < x.bottom && a.bottom > x.top;
    return [!!r.querySelector(".sc-g .help.warn:not([hidden])"), [...r.querySelectorAll(".sc-k *, .sc-g *")].some((e) => meet(e.getBoundingClientRect()))].join();
  });
  ok(hit === "true,false", "a gesture clash shows in the Pills row and the hovered × meets nothing: " + hit);
  await p.close();

  // 8b. A Pills row's ×: shown on hover or focus; it takes the pill's key and gesture away and the row goes; Rings rows
  // have one too (section 13); a picked pill with no shortcut yet goes the same way; no Undo on this page
  p = await open({ hash: "&page=shortcuts", mock: all });
  const rm = (name) => `${pills} .sc-row:has(.sc-name:text-is('${name}')) .sc-rm`;
  ok((await p.$$(`${rings} .sc-rm`)).length === 1 && (await p.$$(`${pills} .sc-rm`)).length === 2, "every Pills row and Rings row has a ×");
  ok((await p.getAttribute(rm("Ask"), "aria-label")) === "Remove Ask" && (await p.$eval(rm("Ask"), (b) => getComputedStyle(b).opacity)) === "0", "named for its pill, hidden until the row is hovered");
  await p.hover(`${pills} .sc-row:has(.sc-name:text-is('Ask'))`);
  await until(p, (b) => getComputedStyle(b).opacity === "1", await p.$(rm("Ask")), { what: "the hovered row's × to show" });
  ok((await p.$eval(rm("Ask"), (b) => getComputedStyle(b).opacity)) === "1", "hovering the row shows it");
  ok(await p.evaluate(() => ["sc-k", "sc-g"].every((c) => new Set([...document.querySelectorAll(`.sc-card:not(:has(#anyKeysLbl)) .sc-row .${c}`)].map((e) => Math.round(e.getBoundingClientRect().left))).size === 1)), "the × leaves the columns lined up with the Rings list's");
  await shot(p, "shortcuts-pills-remove.png");
  let before = await nSaves(p);
  await p.click(rm("Improve"));
  s = await lastSave(p, (x) => !pillOf(x, "sel_improve").hotkey);
  ok(s && !("hotkey" in pillOf(s, "sel_improve")) && !("gesture" in pillOf(s, "sel_improve")) && (await nSaves(p)) > before, "the × drops the pill's key (and gesture) from the saved settings");
  ok(pillOf(s, "sel_ask").gesture && ringOf(s, "text").hotkeys.join() === "!1", "the other owners keep theirs");
  ok((await p.$$eval(`${pills} .sc-row .sc-name`, (e) => e.map((x) => x.textContent))).join() === "Ask", "its row goes");
  ok((await p.evaluate(() => document.activeElement.getAttribute("aria-label"))) === "Remove Ask", "focus moves to the next row's ×");
  await p.keyboard.press("Enter");
  s = await lastSave(p, (x) => !pillOf(x, "sel_ask").gesture);
  ok(s && !("gesture" in pillOf(s, "sel_ask")) && (await p.$$(`${pills} .sc-row`)).length === 0, "a gesture-only pill goes the same way, from the keyboard");
  ok((await p.evaluate(() => document.activeElement.className)).includes("sc-add"), "the last one gone: focus on Add a pill");
  await p.click(`${pills} .sc-add`);
  await p.fill(".popup .search input", "summ");
  await p.keyboard.press("Enter");
  ok((await p.$$(`${pills} .sc-row`)).length === 1, "a picked pill is listed");
  before = await nSaves(p);
  await p.click(rm("Summarize"));
  ok((await p.$$(`${pills} .sc-row`)).length === 0 && (await p.evaluate(() => document.activeElement.className)).includes("sc-add"), "a picked pill without a shortcut leaves the list too");
  ok(!(await p.$(".undo-b")), "no Undo on the Shortcuts page: Undo lives in a ring's or a pill's editor");
  await p.close();

  // 8c. Any pill can have a key: a library pill, a ready-made. The picker lists each once, a badge saying where it is
  const LIB = { id: "lib_note", label: "Lib note", icon: "auto", slot: "", input: "none", hint: "", steps: [{ type: "notify", id: "s1", text: "hi" }] };
  const libMock = (edit = () => {}) => mockOf((mm) => { mm.library.pills.push(clone(LIB)); edit(mm); });
  const libOf = (x, id) => x.library.pills.find((q) => q.id === id);
  const rowsNow = () => p.$$eval(".popup .opt:not(.foot)", (e) => e.map((o) => [o.querySelector(".grow").textContent, (o.querySelector(".badge") || {}).textContent]));
  const pickFirst = async (text) => { await p.click(add); await p.fill(".popup .search input", text); await p.keyboard.press("Enter"); };
  p = await open({ hash: "&page=shortcuts", mock: libMock() });
  await p.click(add);
  let picks = await rowsNow();
  ok(!(await p.$(".popup .dd-sec")) && ["Text selected", "Library", "Ready-made"].every((b) => picks.some((x) => x[1] === b)), "ring, library and ready-made rows, no headers: " + J(picks.slice(0, 3)));
  ok(J(picks.filter((x) => x[0] === "Lib note")) === '[["Lib note","Library"]]', "the library pill is one row");
  const ringNames = picks.filter((x) => x[1] !== "Ready-made" && x[1] !== "New").map((x) => x[0].toLowerCase());
  ok(!picks.some((x) => x[1] === "Ready-made" && ringNames.includes(x[0].toLowerCase())), "a ready-made a ring or the library has by name is no second row");
  ok(!picks.some((x) => /dial/i.test(x[0]) || x[0] === "Snippet") && picks.some((x) => x[0] === "Open app or focus it"), "no dial (no key runs one), no Snippet; a ready-made that needs filling in is listed (its editor opens here)");
  await p.keyboard.press("Escape");
  await p.close();

  // a library pill's copy in a ring is that one row; so is a ready-made in a ring, renamed or not
  p = await open({ hash: "&page=shortcuts", mock: libMock() });
  await p.evaluate(() => {
    const t = S.settings.rings.find((r) => r.id === "text");
    t.pills.push(recipePill(libRecipe(S.settings.library.pills[0]), "selection"));
    t.pills.push({ ...recipePill(READY.find((c) => c.r.id === "copy_plain").r, "selection"), label: "Renamed" });
  });
  await p.click(add);
  picks = await rowsNow();
  ok(J(picks.filter((x) => x[0] === "Lib note")) === '[["Lib note","Text selected"]]', "a library pill's copy in a ring: one row, the ring's: " + J(picks.filter((x) => x[0] === "Lib note")));
  ok(picks.some((x) => x[0] === "Renamed") && !picks.some((x) => x[0] === "Copy as plain text"), "a ready-made in a ring under another name: one row");
  await p.keyboard.press("Escape");
  // the same copies in an off ring take no key, so they hide nothing
  await p.evaluate(() => { S.settings.rings.find((r) => r.id === "text").off = true; });
  await p.click(add);
  picks = await rowsNow();
  ok(picks.some((x) => x[0] === "Lib note" && x[1] === "Library"), "a library pill whose copy is in an off ring keeps its row: " + J(picks.filter((x) => x[0] === "Lib note")));
  ok(picks.some((x) => x[0] === "Copy as plain text" && x[1] === "Ready-made"), "and so does a ready-made");
  await p.keyboard.press("Escape");
  await p.close();

  // a library pill's row: a key alone, saved on the pill (normLibrary keeps it), Library under its name
  p = await open({ hash: "&page=shortcuts", mock: libMock() });
  await pickFirst("lib note");
  const libRow = `${pills} .sc-row[data-ref='lib_note']`;
  ok((await p.textContent(`${libRow} small`)) === "Library" && (await p.evaluate(() => document.activeElement.getAttribute("aria-label"))) === "Add a key", "the pick is listed, focus on its + Key");
  ok(!(await p.$(`${libRow} button[aria-label='Record gesture']`)) && !(await p.$(`${libRow} .ab-add`)) && (await p.textContent(`${libRow} button.sc-name`)) === "Lib note","no gesture, no abbreviation; its name opens its editor (tests/shortcuts-editor.test.js)");
  await p.keyboard.press("Enter");
  await p.keyboard.press("Control+Alt+KeyL");
  s = await lastSave(p, (x) => libOf(x, "lib_note").hotkey);
  ok(libOf(s, "lib_note").hotkey === "^!l" && libOf(s, "lib_note").slot === "", "the key is on the library pill, which has no slot");
  ok(await p.evaluate(() => normalize(clone(S.settings)).library.pills[0].hotkey === "^!l"), "normalize keeps it");
  await p.close();

  // a clash across the library and a ring, both ways, as ring pills' keys clash; each listed once
  p = await open({ hash: "&page=shortcuts", mock: libMock((mm) => { mm.library.pills[0].hotkey = "!5"; mm.rings.find((r) => r.id === "text").pills.find((x) => x.id === "sel_improve").hotkey = "!5"; }) });
  ok((await warnOf(p, `${libRow}`, "Key clash")).includes("Improve uses this") && await p.$(`${libRow} .keychip.bad`), "the library pill's row names the ring pill");
  ok((await warnOf(p, `${pills} .sc-row[data-ref='sel_improve']`, "Key clash")).includes("Lib note uses this"), "and the ring pill's names the library pill");
  ok((await p.$$(libRow)).length === 1, "listed once");
  await p.click(`${libRow} .sc-rm`);
  s = await lastSave(p, (x) => !libOf(x, "lib_note").hotkey);
  ok(libOf(s, "lib_note") && !(await p.$(libRow)), "its × drops the key, the pill stays in the library");
  ok(!(await warnOf(p, `${pills} .sc-row[data-ref='sel_improve']`)), "the clash ends with it");
  await p.close();

  // a ready-made: a new library pill, its editor open here (tests/shortcuts-editor.test.js); saved with its key, it's an
  // ordinary library pill, no second row
  p = await open({ hash: "&page=shortcuts", mock: libMock() });
  await pickFirst("paste plain");
  await p.waitForSelector(".pill-panel.editor .flow-start button[aria-label='Add a key']");
  ok((await p.evaluate(() => S.page)) === "shortcuts" && (await p.getAttribute(".ed-back", "aria-label")) === "Back to Shortcuts", "picked, its editor opens on Shortcuts");
  await rec(p, ".flow-start button[aria-label='Add a key']", "Control+Alt+KeyP");
  await p.click(".ed-back");
  await p.click(".modal-foot .btn:text-is('Save')");
  s = await lastSave(p, (x) => x.library.pills.length === 2);
  ok(s.library.pills[1].hotkey === "^!p" && s.library.pills[1].slot === "" && s.library.pills[1].steps.length, "Save puts it in the library with its key: " + J(s.library.pills[1].hotkey));
  await p.click(add);
  ok(!(await rowsNow()).some((x) => x[0] === "Paste plain text"), "it's no second row now");
  await p.keyboard.press("Escape");
  await p.close();
  p = await open({ hash: "&page=shortcuts", mock: libMock() });
  await pickFirst("paste plain");
  await p.waitForSelector(".pill-panel.editor");
  await p.click(".ed-back");
  ok((await p.evaluate(() => S.settings.library.pills.length)) === 1 && !(await p.$(`${pills} .sc-row`)) && !(await p.$(".modal")), "left as it was made, it goes: the library as it was");
  await p.close();

  // a library pill's editor: the card's menu opens the shared key control; a copy placed in a ring has no key
  p = await open({ hash: "&page=rings&ring=text", mock: libMock() });
  const libCardSel = ".sh-list ul[aria-labelledby='shLib'] .sc-main";
  await p.click(libCardSel, { button: "right" });
  ok((await p.$$eval(".popup .opt", (e) => e.map((x) => x.textContent.trim()))).join() === "Key…,Remove from library", "the card's menu has Key…");
  await p.click(".popup .opt:has-text('Key…')");
  await p.waitForSelector(".modal button[aria-label='Add a key']");
  ok((await p.textContent(".modal-head h2")) === "Lib note" && !(await p.$(".modal button[aria-label='Record gesture']")) && !(await p.$(".modal .ab-add")), "named for the pill, the key control alone");
  await rec(p, ".modal button[aria-label='Add a key']", "Control+Alt+KeyK");
  s = await lastSave(p, (x) => libOf(x, "lib_note").hotkey);
  ok(libOf(s, "lib_note").hotkey === "^!k" && (await p.$$eval(".modal .keychip[data-combo]", (e) => e.map((x) => x.dataset.combo))).join() === "^!k", "the key saves at once, as the library does, and shows as a chip");
  await p.click(".modal-foot .btn:has-text('Done')");
  await p.waitForSelector(".modal", { state: "detached" });
  await p.click(libCardSel);
  const placed = await p.evaluate(() => S.settings.rings.find((r) => r.id === "text").pills.at(-1));
  ok(placed.label === "Lib note" && placed.id !== "lib_note" && !placed.hotkey && placed.slot, "a copy placed in a ring has no key, so it can't clash with itself");
  ok(await p.evaluate(() => S.settings.library.pills[0].hotkey === "^!k" && !hotkeyUser("^!k", S.settings.library.pills[0])), "the library pill keeps its own");
  await p.evaluate(() => libraryAdd(S.settings.rings.find((r) => r.id === "text").pills.at(-1)));
  ok((await p.evaluate(() => S.settings.library.pills.length)) === 1, "saving that copy to the library is the one card it was");
  await p.evaluate(() => libraryRemove(libCards()[0]));
  ok(await p.evaluate(() => !S.settings.library.pills.length && !hotkeyUser("^!k", {})), "a pill removed from the library takes its key along");
  await p.close();

  // 9. Empty states: no rings, and a pill list that is empty offers only Add a pill
  p = await open({ hash: "&page=shortcuts", mock: mockOf((mm) => { mm.rings = []; mm.rules = []; }) });
  ok(await p.isVisible(`${rings} .hint:has-text('No rings yet')`) && (await p.$$(`${pills} .sc-row`)).length === 0 && await p.isVisible(`${pills} .sc-add`), "no rings: a short line, and Pills offers Add a pill");
  ok(await p.isHidden(`${pills} > .lg`) && await p.$eval(`${pills} .sc-add`, (b) => { b.focus(); return document.activeElement === b && b.getBoundingClientRect().height > 0; }), "an empty Pills list is hidden; Add a pill stays reachable");
  await p.click(`${pills} .sc-add`);
  ok((await p.$$eval(".popup .opt .badge", (e) => [...new Set(e.map((x) => x.textContent))])).join() === "New,Ready-made", "and the picker still has the Basics and ready-mades");
  await p.close();

  // 10. Old deep links open the page; keyboard: every control has a name; a narrow window doesn't scroll sideways
  p = await open({ hash: "&page=hotkeys" });
  ok((await p.textContent(".page-head h2")) === "Shortcuts", "&page=hotkeys opens the Shortcuts page");
  await p.close();
  p = await open({ hash: "&page=media" });
  ok((await p.textContent(".page-head h2")) === "Media" && (await p.getAttribute("#nav .nav-b[aria-current='page']", "data-key")) === "page:settings", "&page=media opens Settings → Media");
  await p.close();
  p = await open({ hash: "&page=shortcuts", mock: all });
  const unnamed = await p.$$eval("#view .sc-card button", (b) => b.filter((x) => !(x.getAttribute("aria-label") || x.textContent.trim() || x.title)).length);
  ok(unnamed === 0, "every button on the page has a name");
  await p.focus(`${any} button[aria-label='Add another key']`);
  await p.keyboard.press("Enter");
  ok(await p.isVisible(`${any} .keychip.rec`), "Enter on + starts a recording");
  await p.keyboard.press("Escape");
  ok(!(await p.isVisible(`${any} .keychip.rec`)), "Escape ends it");
  await p.close();
  p = await open({ hash: "&page=shortcuts", mock: all, width: 600, height: 800, reduced: true });
  ok(await p.evaluate(() => document.documentElement.scrollWidth <= innerWidth && document.querySelector("#view").scrollWidth <= document.querySelector("#view").clientWidth), "at 600 px wide the page doesn't scroll sideways");
  ok(await p.$$eval(".sc-row", (r) => r.every((x) => getComputedStyle(x).display === "flex")), "narrow, a row is one line, not the columns");
  // a row whose controls fit keeps them on its name's line, on the list's right edge (they wrap under it only where they don't);
  // a listed ring with no shortcut yet: its + Key, + Gesture and × on one line
  await listRing(p, "Nothing selected");
  const line = await p.$$eval(`${rings} .sc-row`, (rs) => rs.map((r) => {
    const b = (e) => e.getBoundingClientRect(), mid = (e) => Math.round(b(e).top + b(e).height / 2), g = r.querySelector(".sc-g"), who = mid(r.querySelector(".sc-who"));
    const adds = [...r.querySelectorAll("button[aria-label='Add a key'], button[aria-label='Record gesture']")];
    return { ref: r.dataset.ref, adds: adds.length, h: Math.round(b(r).height), same: [g, ...adds].every((e) => Math.abs(who - mid(e)) <= 1), right: Math.round(b(r).right - b(g).right) };
  }));
  ok(line.find((x) => x.ref === "nothing")?.adds === 2 && line.every((x) => x.h === 44 && x.same && x.right === line[0].right && x.right <= 44),
    "at 600 px a ring's + Key and + Gesture (and a keyed ring's chips) sit on its name's line, 44 px rows, one right edge (its × room after it): " + J(line));
  // the narrowest width that keeps the columns: a ring's name still fits whole
  await p.setViewportSize({ width: 1009, height: 800 });
  const fit = await p.$eval(`${rings} .sc-row:has(.sc-name:text-is('Nothing selected'))`, (r) => { const n = r.querySelector(".sc-name"); return [getComputedStyle(r).gridTemplateColumns.split(" ").length, n.scrollWidth <= n.clientWidth].join(); });
  ok(fit === "4,true", "at 1009 px the rows keep their columns and 'Nothing selected' fits: " + fit);
  // Global's rows have one control each, across both columns: the hotkeys wrap only past the gesture's column too
  const span = await p.$$eval(`${any} .sc-row > :is(.sc-k, .sc-g, .slider-row)`, (e) => [...new Set(e.map((x) => getComputedStyle(x).gridColumn))]);
  ok(span.join() === "2 / 4", "Global's hotkeys, gesture and sliders each span the keys' and gesture's columns: " + span);
  await p.setViewportSize({ width: 600, height: 800 });
  await shot(p, "shortcuts-narrow.png");
  await p.close();
  p = await open({ hash: "&page=rings&ring=text", mock: all, width: 600, height: 800, pane: true });
  ok(await p.evaluate(() => document.documentElement.scrollWidth <= innerWidth) && await p.isVisible(`${RING} .gest-b`), "a narrow ring page keeps the shortcut line in view");
  await p.close();

  // 11. Opens when's Shared keys row shows the global keys and gesture (Global) read-only on a ring a rule can open, and not
  // on one no rule points to; its Keys row holds only the ring's own
  const globalG = mockOf((m) => {
    m.gesture = clone(CIRCLE);
    m.rings.push({ id: "sub", name: "Sub", tap: "ring", pills: [] }, { id: "lone", name: "Lone", tap: "ring", pills: [] });
    m.rings.find((r) => r.id === "text").pills.push({ id: "p_sub", label: "More", steps: [{ type: "ring", ring: "sub" }] });
  });
  p = await open({ hash: "&page=rings&ring=text", mock: globalG, pane: true });
  const SHARED = ".when-pane .when-shared", shared = `${SHARED} .keychip.shared`;
  ok((await rowsOf(p)).join() === "shared,shared,add", "the Keys list: the global key and gesture first, a row each, then + Key and + Gesture: " + (await rowsOf(p)));
  const names = await p.$$eval(shared, (e) => e.map((x) => x.getAttribute("aria-label")));
  ok(names.length === DEFAULTS.hotkeys.length + 1 && names[0] === "Ctrl + Space · global" && names.at(-1) === "Gesture · global", "a rule-opened ring shows every global key and the global gesture: " + names);
  ok((await p.getAttribute(shared + " >> nth=0", "title")) === "Ctrl + Space · global", "a global chip's title is its accessible name");
  ok((await p.$$(`${shared} .icon-btn`)).length === 0 && await p.isVisible(`${shared} svg`), "global chips have no x, and the gesture shows its drawing");
  ok((await p.$$(`${RING} .keychip[data-combo]`)).length === 0 && !(await p.$(`${RING} .gch.keychip:not(.shared)`)) && await p.isVisible(`${RING} button[aria-label='Add a key']`) && await p.isVisible(`${RING} button[aria-label='Record gesture']`), "none of them is this ring's: + Key and + Gesture stay");
  ok(!(await warnOf(p, `${RING}`)) && !(await p.isVisible(".help.warn[aria-label='Never opens']")), "a global chip is no clash, and the ring doesn't 'never open'");
  // a key added here is this ring's only
  await rec(p, `${RING} button[aria-label='Add a key']`, "Alt+Digit4");
  s = await lastSave(p, (x) => ringOf(x, "text").hotkeys);
  ok(J(ringOf(s, "text").hotkeys) === '["!4"]' && J(s.hotkeys) === J(DEFAULTS.hotkeys) && J(s.gesture) === J({ ...CIRCLE, timeMargin: 60, size: 0, useSize: false, sizeMargin: 50 }) && !ringOf(s, "files").hotkeys, "a key added here lands on rings[].hotkeys only; the global ones stay");
  const order2 = await rowsOf(p);
  ok(order2.join() === "shared,shared,key,add" && (await p.$$eval(`${RING} .kt-add > :not(.help.warn, .sr-only)`, (e) => e.map((x) => x.getAttribute("aria-label")))).join() === "Add another key,Record gesture", "the shared ones, the ring's own, then + Key and + Gesture: " + order2);
  await p.locator(".rb-main").evaluate((e) => (e.scrollTop = 0));
  await shot(p, "shortcuts-ring-line-global.png");
  // a click on a global chip goes to the Global card, focus on its title
  await p.click(shared + " >> nth=1");
  await p.waitForSelector("#view .sc-card");
  ok((await p.textContent(".page-head h2")) === "Shortcuts" && (await p.evaluate(() => document.activeElement.textContent)) === "Global", "a global chip opens the Shortcuts page, focus on the Global card");
  ok(await p.evaluate(() => !("shared" in S.settings.rings.find((r) => r.id === "text"))), "the chip's click doesn't flip the row's switch");
  await p.close();
  p = await open({ hash: "&page=rings&ring=text", mock: globalG, pane: true });
  await p.focus(shared + " >> nth=0");
  await p.keyboard.press("Enter");
  await p.waitForSelector("#view .sc-card");
  ok((await p.textContent(".page-head h2")) === "Shortcuts", "Enter on a global chip opens the Shortcuts page");
  await p.close();
  // a sub ring and a ring nothing opens show only their own
  for (const id of ["sub", "lone"]) {
    p = await open({ hash: "&page=rings&ring=" + id, mock: globalG, pane: true });
    ok(!(await p.$(".when-pane .shared")) && !(await p.$(SHARED)) && !(await p.$(".when .when-k")) && (await p.textContent(".when-pane .pane-head h2")) === "Opens with", id + ": no Shared keys row or global chips, in the pane or the sentence; the pane is 'Opens with'");
    if (id === "sub") {
      await rec(p, `${RING} button[aria-label='Add a key']`, "Alt+Digit3");
      s = await lastSave(p, (x) => ringOf(x, "sub").hotkeys);
      ok(J(ringOf(s, "sub").hotkeys) === '["!3"]', "a sub ring takes its own key");
      await shot(p, "shortcuts-ring-line-sub.png");
    }
    await p.close();
  }
  // no global shortcut at all: nothing extra
  p = await open({ hash: "&page=rings&ring=text", mock: mockOf((m) => { m.hotkeys = []; }), pane: true });
  ok(!(await p.$(".when-pane .shared")) && !(await p.$(".when .when-k")), "no global shortcut: no global chips");
  await p.close();
  // wrapping: a narrow window keeps every chip in view
  p = await open({ hash: "&page=rings&ring=text", mock: globalG, width: 600, height: 800, pane: true });
  ok(await p.evaluate(() => { const c = [...document.querySelectorAll(".when-pane .when-shared .keychip.shared, .when .when-k")]; return c.length === 4 && document.documentElement.scrollWidth <= innerWidth && c.every((e) => e.getBoundingClientRect().right <= innerWidth); }), "at 600 px the global chips stay in view, in the pane and the sentence");
  await shot(p, "shortcuts-ring-line-narrow.png");
  await p.close();

  // 12. Shared keys' switch (rings[].shared: false only when off; rings.rs shares): between Not in and Keys, on by default,
  // with a ?; off, the global chips wear the 40 % off look and the sentence drops them; the Shortcuts page's ring row lists
  // only the ring's own keys
  const ownG = mockOf((m) => { m.gesture = clone(CIRCLE); m.rings.find((r) => r.id === "text").hotkeys = ["!1"]; });
  p = await open({ hash: "&page=rings&ring=text", mock: ownG, pane: true });
  const sw = `${SHARED} .switch`;
  ok(await p.$eval(SHARED, (r) => { const k = r.closest(".when-keys"), t = k.previousElementSibling;
    return !r.previousElementSibling && r.parentElement.matches(".lg.kt") && t.matches("h3.kt-gh") && t.previousElementSibling.querySelector(".when-not > .nm").textContent === "Not in"; }), "the shared rows lead the Keys list, under Not in's card");
  ok((await p.textContent(`${SHARED} .sw-text`)) === "Shared" && (await p.getAttribute(sw, "aria-checked")) === "true" && (await p.$$(`${RING} .switch`)).length === 1, "the first reads Shared, its switch on; later shared rows have none");
  ok(await p.$eval(`${SHARED} .help`, (b) => b.title === "When on, the shared keys open this ring too, when its rules match."), "its ? says what the switch does");
  ok(await p.$$eval(shared, (e) => e.every((k) => !k.classList.contains("off") && getComputedStyle(k).opacity === "1")) && await p.$eval(SHARED, (r) => r.querySelector(".kt-end > .switch") && r.firstElementChild.matches(".keychip.shared")), "on: the chips in full, the switch in the end column");
  ok(J(await capsOf(p)) === '["SPAN Ctrl+Space","SPAN Alt+1","SPAN gesture"]', "on: the sentence ends with the global keys, the ring's own, then the global gesture: " + J(await capsOf(p)));
  from = await nSaves(p);
  await p.click(sw);
  s = await lastSave(p, (x) => ringOf(x, "text").shared === false, from);
  ok(s && !("shared" in ringOf(s, "files")) && J(ringOf(s, "text").hotkeys) === '["!1"]' && J(s.hotkeys) === J(DEFAULTS.hotkeys), "off saves shared: false on this ring only; the keys stay");
  ok(await p.$$eval(shared, (e) => e.every((k) => k.classList.contains("off") && getComputedStyle(k).opacity === "0.4")) && (await p.getAttribute(sw, "aria-checked")) === "false", "off: the chips at 40 %");
  ok(J(await capsOf(p)) === '["SPAN Alt+1"]', "off: the sentence keeps only the ring's own: " + J(await capsOf(p)));
  await p.locator(".rb-main").evaluate((e) => (e.scrollTop = 0));
  await shot(p, "shortcuts-shared-off.png");
  from = await nSaves(p);
  await p.click(`${SHARED} .sw-text`);
  s = await lastSave(p, (x) => !("shared" in ringOf(x, "text")), from);
  ok(s && (await p.getAttribute(sw, "aria-checked")) === "true" && (await capsOf(p))[0] === "SPAN Ctrl+Space", "a click on its label turns it back on: shared is dropped, the sentence has the global keys again");
  await p.close();
  // off with no key, gesture or opener pill of its own: Never opens, in the sentence and the pane, until it has one
  p = await open({ hash: "&page=rings&ring=text", pane: true });
  const never = async () => [await p.isVisible(".when .help.warn[aria-label='Never opens']"), await p.isVisible(".when-pane .kt-gh .help.warn[aria-label='Never opens']")].join();
  ok((await never()) === "false,false", "on: no Never opens");
  await p.click(sw);
  ok((await never()) === "true,true", "off with nothing of its own: Never opens in the sentence and the pane");
  ok((await p.$eval(".when-pane .kt-gh .help.warn", (m) => [m.title || m.dataset.tip, document.getElementById(m.getAttribute("aria-describedby")).textContent].join("|"))) === "Never opens. Turn Shared on, or give it a key or gesture.|Never opens. Turn Shared on, or give it a key or gesture.", "its message says how to fix it");
  await rec(p, `${RING} button[aria-label='Add a key']`, "Alt+Digit6");
  ok((await never()) === "false,false", "its own key opens it: the warning goes");
  await p.click(xOf("!6"));
  ok((await never()) === "true,true", "and comes back without it");
  await p.click(sw);
  ok((await never()) === "false,false", "on again: gone");
  await p.close();
  // two rings' own key: no clash while their rules' apps are apart (rings.rs apps_apart: the app in front picks), a clash
  // once an app is in both
  const twoRings = (filesApp, textWhen = "text") => mockOf((m) => {
    m.rules = [{ id: "r_t", when: textWhen, apps: ["krita.exe"], ring: "text" }, { id: "r_f", when: "files", apps: [filesApp], ring: "files" }];
    m.rings.find((r) => r.id === "text").hotkeys = ["!7"];
    m.rings.find((r) => r.id === "files").hotkeys = ["!7"];
  });
  const filesRow = "#view .sc-row[data-ref='files']";
  p = await open({ hash: "&page=shortcuts", mock: twoRings("photoshop.exe") });
  ok(!(await warnOf(p, `${filesRow}`)) && !(await p.$(`${filesRow} .keychip.bad`)), "apps apart: one key, no clash");
  await p.close();
  p = await open({ hash: "&page=shortcuts", mock: twoRings("krita.exe") });
  ok((await warnOf(p, `${filesRow}`, "Key clash")).includes("Text selected ring uses this") && await p.$(`${filesRow} .keychip.bad`), "krita in both: a clash");
  await p.close();
  // an Anything rule (when: any) with apps counts like any other rule that can match
  p = await open({ hash: "&page=shortcuts", mock: twoRings("photoshop.exe", "any") });
  ok(!(await warnOf(p, `${filesRow}`)) && !(await p.$(`${filesRow} .keychip.bad`)), "an Anything rule in krita, files in photoshop: apps apart, no clash");
  await p.close();
  p = await open({ hash: "&page=shortcuts", mock: twoRings("krita.exe", "any") });
  ok((await warnOf(p, `${filesRow}`, "Key clash")).includes("Text selected ring uses this") && await p.$(`${filesRow} .keychip.bad`), "an Anything rule and files both in krita: a clash");
  await p.close();
  // a saved shared: false loads off; the Shortcuts page: Global, and the ring's row with only its own keys
  p = await open({ hash: "&page=rings&ring=text", mock: mockOf((m) => { const t = m.rings.find((r) => r.id === "text"); t.shared = false; t.hotkeys = ["!1"]; }), pane: true });
  ok((await p.getAttribute(sw, "aria-checked")) === "false" && await p.$eval(shared, (k) => k.classList.contains("off")) && await p.evaluate(() => S.settings.rings.find((r) => r.id === "text").shared === false), "a saved shared: false loads off");
  await p.click("#nav >> text=Shortcuts");
  await p.waitForSelector("#view .sc-card");
  const ringRow = "#view .sc-card:has(h3:text-is('Rings')) .sc-row[data-ref='text']";
  ok((await p.$$eval(`${ringRow} .keychip[data-combo]`, (e) => e.map((x) => x.dataset.combo))).join() === "!1" && !(await p.$(`${ringRow} .shared`)), "the ring's Shortcuts row lists only its own keys");
  ok((await p.$$eval("#view .sc-card h3", (c) => c.map((e) => e.textContent))).join() === "Global,Rings,Pills" && (await p.textContent("#anyKeysLbl")) === "Hotkeys", "the global card is Global, its row Hotkeys");
  await p.close();

  // 13. Rings and off rings: Rings lists only rings with a key or gesture and those
  // Add a ring picked or made on this visit; Add a ring lists the others and New ring; an off ring's rows say their shortcuts do nothing
  const PILL = (id, label, more = {}) => ({ id, label, icon: "auto", slot: "", input: "none", hint: "", steps: [{ type: "notify", id: "s1", text: "hi" }], ...more });
  const offMock = mockOf((m) => {
    const t = m.rings.find((r) => r.id === "text"); t.hotkeys = ["!1"]; t.gesture = clone(CIRCLE);
    t.pills.find((x) => x.id === "sel_improve").hotkey = "!g";   // (an on owner of Gemini's key: no clash while Web is off)
    m.rings.push({ id: "web", name: "Web", tap: "ring", off: true, hotkeys: ["!w", "!q"], pills: [PILL("web_g", "Gemini", { hotkey: "!g" }), PILL("web_c", "ChatGPT"), PILL("web_a", "Claude", { abbrev: ";cl" }), PILL("web_k", "Kimi", { hotkey: "!k", abbrev: ";ki" })] },
      { id: "old", name: "Old", tap: "ring", off: true, pills: [] }, ...[1, 2, 3, 4].map((i) => ({ id: "spare" + i, name: "Spare " + i, tap: "ring", pills: [] })));
  });
  p = await open({ hash: "&page=shortcuts", mock: offMock });
  const listedRings = () => p.$$eval(`${rings} .sc-row .sc-name`, (e) => e.map((x) => x.textContent));
  ok((await listedRings()).join() === "Text selected,Web", "Rings lists the rings with a key or gesture, in file order: " + (await listedRings()));
  const addRingB = `${rings} > .btn.ghost.sc-add`;
  ok((await p.getAttribute(addRingB, "aria-haspopup")) === "listbox" && (await p.textContent(addRingB)) === "Add a ring" && await p.$eval(addRingB, (b) => b.previousElementSibling.matches(".hint[hidden]")), "Add a ring is a ghost button under the list; no 'No rings yet.' while there are rings");
  await p.click(addRingB);
  const ringPicks = () => p.$$eval(".popup .opt:not(.foot)", (e) => e.map((o) => [o.querySelector(".grow").textContent, o.querySelector(".badge") ? o.querySelector(".badge").className + ":" + o.querySelector(".badge").textContent : ""]));
  let rp = await ringPicks();
  ok(J(rp.map((x) => x[0])) === J(["File selected", "Nothing selected", "Programs", "Old", "Spare 1", "Spare 2", "Spare 3", "Spare 4"]) && !(await p.$(".popup .dd-sec")), "Add a ring lists the rings not listed, rows only: " + J(rp));
  ok(J(rp.find((x) => x[0] === "Old")) === '["Old","badge:Off"]' && rp.filter((x) => x[1]).length === 1, "a turned-off ring has a neutral Off badge");
  ok((await p.textContent(".popup .opt.foot")).trim() === "New ring" && await p.isVisible(".popup .opt.foot svg") && (await p.$$(".popup .opt svg")).length === rp.length + 1, "the footer row is New ring; every row has its icon");
  await p.fill(".popup .search input", "spa");
  ok(J((await ringPicks()).map((x) => x[0])) === J(["Spare 1", "Spare 2", "Spare 3", "Spare 4"]), "the search filters");
  await p.click(addRingB);
  ok(!(await p.isVisible(".popup")), "a second click on Add a ring closes it");
  await p.click(addRingB);
  await p.fill(".popup .search input", "nothing");
  await p.keyboard.press("Enter");
  ok((await listedRings()).join() === "Text selected,Nothing selected,Web" && (await p.evaluate(() => document.activeElement.getAttribute("aria-label"))) === "Add a key"
    && await p.evaluate(() => !!document.activeElement.closest(".sc-row[data-ref='nothing']")), "a picked ring is listed in file order, focus on its + Key");
  await p.evaluate(() => renderPage());
  ok((await listedRings()).includes("Nothing selected"), "it stays listed across a repaint");
  await p.click("#nav .nav-b:has-text('Models')");
  await p.click("#nav .nav-b:has-text('Shortcuts')");
  await p.waitForSelector(`${rings} .sc-row`);
  ok((await listedRings()).join() === "Text selected,Web", "but not across leaving the page and coming back");
  // New ring: the usual dialog; the new ring stays on Shortcuts, listed, + Key focused
  await p.click(addRingB);
  await p.click(".popup .opt.foot");
  await p.waitForSelector(".modal");
  ok((await p.textContent(".modal h2")) === "New ring" && await p.isVisible(".modal .nr-tabs"), "New ring opens the New ring dialog (New | Paste)");
  await p.fill(".modal input.input", "Photo edits");
  await p.click(".modal .modal-foot .btn.primary");
  await p.waitForSelector(".modal", { state: "detached" });
  await p.waitForFunction(() => document.activeElement && document.activeElement.closest(".sc-row") && document.activeElement.getAttribute("aria-label") === "Add a key");
  const made = await p.evaluate(() => { const g = S.settings.rings.find((r) => r.name === "Photo edits"); return { page: S.page, head: document.querySelector(".page-head h2").textContent, nav: document.querySelector("#nav .nav-b[aria-current='page']").textContent.trim(), row: document.activeElement.closest(".sc-row").dataset.ref === (g && g.id) }; });
  ok(J(made) === J({ page: "shortcuts", head: "Shortcuts", nav: "Shortcuts", row: true }) && (await listedRings()).includes("Photo edits"), "the new ring: the page and nav stay on Shortcuts, it's listed, its + Key focused: " + J(made));
  s = await lastSave(p, (x) => x.rings.some((r) => r.name === "Photo edits"));
  ok(s, "the new ring is saved");
  // the page re-rendered while the dialog is open (a settings refresh): the new ring still lands in the list on screen
  await p.click(addRingB);
  await p.click(".popup .opt.foot");
  await p.waitForSelector(".modal input.input");
  await p.evaluate(() => renderPage());
  await p.fill(".modal input.input", "Late list");
  await p.click(".modal .modal-foot .btn.primary");
  await p.waitForSelector(".modal", { state: "detached" });
  await p.waitForFunction(() => document.activeElement && document.activeElement.getAttribute("aria-label") === "Add a key" && document.activeElement.isConnected);
  const late = await p.evaluate(() => { const g = S.settings.rings.find((r) => r.name === "Late list"), row = document.activeElement.closest(".sc-row"); return !!g && !!row && row.dataset.ref === g.id && document.querySelector("#view").contains(row); });
  ok(late && (await listedRings()).includes("Late list"), "a re-render while New ring is open: the new ring is listed on the page, its + Key focused");
  // New ring's Paste: the pasted ring lands off (N120) and is listed here too; the page stays on Shortcuts
  const pastedText = await p.evaluate(() => ringShareText(S.settings.rings.find((r) => r.name === "Photo edits")));
  await p.click(addRingB);
  await p.click(".popup .opt.foot");
  await p.waitForSelector(".modal .nr-tabs");
  await p.click(".modal .nr-tabs .seg-b:text-is('Paste')");
  await p.waitForSelector(".modal .paste-in");
  await p.fill(".modal .paste-in", pastedText);
  await p.click(".backdrop:not(.out) .modal-foot .btn.primary");
  await p.waitForFunction(() => !document.querySelector(".backdrop:not(.out) .modal-head h2") || document.querySelector(".backdrop:not(.out) .modal-head h2").textContent !== "New ring");
  if (await p.$(".backdrop:not(.out) .modal")) await p.click(".backdrop:not(.out) .modal-foot .btn:not(.primary):last-child");   // (a review: Add anyway)
  await p.waitForFunction(() => S.settings.rings.filter((r) => r.name.startsWith("Photo edits")).length === 2);
  await p.waitForFunction(() => document.activeElement && document.activeElement.getAttribute("aria-label") === "Add a key" && !!document.activeElement.closest(".sc-row"));
  const viaPaste = await p.evaluate(() => { const g = S.settings.rings.filter((r) => r.name.startsWith("Photo edits")).find((r) => r.off); return { page: S.page, off: !!g, row: !!g && document.activeElement.closest(".sc-row").dataset.ref === g.id, badge: !!g && document.querySelector(`.sc-row[data-ref="${g.id}"] .sc-nm .badge`)?.textContent }; });
  ok(J(viaPaste) === J({ page: "shortcuts", off: true, row: true, badge: "Off" }), "a pasted ring stays on Shortcuts, off, listed with Off, its + Key focused: " + J(viaPaste));
  // a ring row's ×: its keys and gesture go, and the row; focus on the next row's ×
  const tRow = `${rings} .sc-row[data-ref='text']`;
  ok((await p.getAttribute(`${tRow} .sc-rm`, "aria-label")) === "Remove Text selected", "a ring row's × is named for its ring");
  await p.click(`${tRow} .sc-rm`);
  s = await lastSave(p, (x) => !ringOf(x, "text").hotkeys && !ringOf(x, "text").gesture);
  ok(s && !("hotkeys" in ringOf(s, "text")) && !("gesture" in ringOf(s, "text")), "the × drops the ring's keys and gesture");
  ok(!(await p.$(tRow)) && (await p.evaluate(() => document.activeElement.getAttribute("aria-label"))) === "Remove Web", "its row goes, focus on the next row's ×");
  // the off ring: its row and its pills' rows say so with the key mark; the chips in warn ink; the rows stay 44 px
  const offOf = (sel) => p.$eval(sel, (r) => { const m = r.querySelector(".help.warn[aria-label='Ring off']"), d = m && document.getElementById(m.getAttribute("aria-describedby"));
    return { says: m && !m.hidden ? m.title || m.dataset.tip : "", desc: d && d.textContent, after: !!m && m.previousElementSibling.matches(".keychip, .gch, .ab"), bad: [...r.querySelectorAll(".keychip[data-combo]")].every((c) => c.classList.contains("bad")),
      badge: [...r.querySelectorAll(".sc-nm .badge")].map((b) => b.className + ":" + b.textContent).join(), h: Math.round(r.getBoundingClientRect().height),
      clash: [...r.querySelectorAll(".help.warn:not([hidden])")].some((w) => / uses? this$/.test(w.title || w.dataset.tip)) }; });
  const gem = await offOf(`${pills} .sc-row[data-ref='web_g']`);
  ok(J(gem) === J({ says: "Web is off, so this key does nothing", desc: "Web is off, so this key does nothing", after: true, bad: true, badge: "badge:Off", h: 44, clash: false }), "a pill on an off ring whose key an on pill has too: the off message, not a clash; its chip warn ink, Off after its ring's name, 44 px: " + J(gem));
  ok(!(await warnOf(p, `${pills} .sc-row[data-ref='sel_improve']`)) && !(await p.$(`${pills} .sc-row[data-ref='sel_improve'] .keychip.bad`)), "and the on pill with that key shows no clash: an off owner's key is no one's");
  ok((await p.textContent(`${pills} .sc-row[data-ref='web_g'] small`)) === "Web", "its ring's name before the Off badge");
  const cl = await offOf(`${pills} .sc-row[data-ref='web_a']`);
  ok(cl.says === "Web is off, so its shortcuts do nothing" && cl.h === 44, "an abbreviation only: its shortcuts do nothing: " + J(cl));
  const kimi = `${pills} .sc-row[data-ref='web_k']`, ki = await offOf(kimi);
  ok(ki.says === "Web is off, so its shortcuts do nothing" && ki.bad && await p.$eval(`${kimi} .ab-chip`, (c) => c.classList.contains("bad")) && !(await warnOf(p, kimi, "Abbreviation clash")) && ki.h === 44,
    "a key and an abbreviation on an off ring: both chips warn ink, one message covering both: " + J(ki));
  const web = await offOf(`${rings} .sc-row[data-ref='web']`);
  ok(web.says === "Web is off, so its keys do nothing" && web.bad && web.badge === "badge:Off" && web.h === 44, "the off ring's own row, several keys: its keys do nothing: " + J(web));
  await p.evaluate(() => { S.settings.rings.find((r) => r.id === "web").off = false; renderPage(); });
  // (the key mark is in the row only while it has something to say)
  const onMark = (sel) => p.$eval(sel, (r) => { const m = r.querySelector(".help.warn:is([aria-label='Key clash'], [aria-label='Ring off'])"), shown = !!m && !m.hidden;
    return { label: m ? m.getAttribute("aria-label") : "", shown, says: shown ? m.title || m.dataset.tip : "", bad: [...r.querySelectorAll(".keychip[data-combo], .ab-chip")].filter((c) => c.classList.contains("bad")).length, badge: !!r.querySelector(".sc-nm .badge") }; });
  ok(J(await onMark(kimi)) === J({ label: "", shown: false, says: "", bad: 0, badge: false }), "the ring turned on: Kimi's chips lose the warn ink, no mark, no Off: " + J(await onMark(kimi)));
  ok(J(await onMark(`${pills} .sc-row[data-ref='web_g']`)) === J({ label: "Key clash", shown: true, says: "Improve uses this", bad: 1, badge: false }), "and Gemini's shared key is a clash again, naming the on pill: " + J(await onMark(`${pills} .sc-row[data-ref='web_g']`)));
  await p.evaluate(() => { S.settings.rings.find((r) => r.id === "web").off = true; renderPage(); });
  // Add a pill: a pill on an off ring has a warn badge "<ring> · Off"
  await p.click(`${pills} .sc-add`);
  await p.fill(".popup .search input", "chatg");
  ok(J(await rowsNow()) === J([["ChatGPT", "Web · Off"]]) && await p.$eval(".popup .opt .badge", (b) => b.matches(".badge.warn")), "Add a pill: a pill on an off ring wears a warn badge, ring · Off: " + J(await rowsNow()));
  await p.keyboard.press("Escape");
  await p.close();

  // 14. A second visit: the gesture marks are placed with the page (the key probe's answers are cached, so no repaint
  // comes later): a gesture clash, and an off ring with only a gesture
  p = await open({ hash: "&page=shortcuts", mock: mockOf((m) => {
    const t = m.rings.find((r) => r.id === "text"); t.gesture = clone(CIRCLE); t.pills.find((x) => x.id === "sel_ask").gesture = clone(CIRCLE);
    m.rings.push({ id: "gonly", name: "Gesture only", tap: "ring", off: true, gesture: clone(TICK), pills: [] });
  }) });
  const gMarks = () => p.evaluate(() => ["text", "sel_ask", "gonly"].map((id) => {
    const r = document.querySelector(`#view .sc-row[data-ref='${id}']`), g = r && r.querySelector(".sc-g .gch"), m = g && g.nextElementSibling;
    return [id, !!m && m.matches(".help.warn:not([hidden])") ? m.getAttribute("aria-label") + ": " + (m.title || m.dataset.tip) : "none", !!g && g.classList.contains("bad")].join(" ");
  }).join(" | "));
  const wantG = "text Gesture clash: Ask uses this true | sel_ask Gesture clash: Text selected ring uses this true | gonly Ring off: Gesture only is off, so its shortcuts do nothing true";
  await p.waitForSelector("#view .sc-row[data-ref='gonly']");
  const firstG = await gMarks();
  await p.click("#nav .nav-b:has-text('Rings')");
  await p.click("#nav .nav-b:has-text('Shortcuts')");
  await p.waitForSelector("#view .sc-row[data-ref='gonly']");
  ok(await gMarks() === wantG, "a second visit: each gesture chip has its mark after it: " + await gMarks() + " (first visit: " + firstG + ")");
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
