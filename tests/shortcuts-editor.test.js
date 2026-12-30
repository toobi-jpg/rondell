// A library pill's editor on the Shortcuts page (docs/hotkeys-and-gestures.md; editor.js openLibPill,
// renderEditor(null, …), the 'lib' place): Add a pill's Basics and ready-mades make a new library pill and open it there, a
// Library row's name opens its pill; Save, Don't save, Discard, Undo and leaving as in a ring pill's editor; a new pill left
// as it was made goes without asking; the page and the nav stay Shortcuts throughout.
// node tests/shortcuts-editor.test.js [out dir]
const fs = require("fs");
const path = require("path");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { poll, settled, flushSave } = require("./lib/wait");
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const page = "file://" + path.join(root, "settings", "index.html") + "#still=1";
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8").replace(/^﻿/, ""));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const clone = (o) => JSON.parse(JSON.stringify(o));
const J = JSON.stringify;

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const LIB = { id: "lib_note", label: "Lib note", icon: "auto", slot: "", input: "none", hint: "", hotkey: "^!n", steps: [{ type: "notify", id: "s1", text: "hi" }] };
  const mock = () => {
    const s = clone(DEFAULTS);
    s.gesture = { points: [], ms: 0, margin: 20, timeMargin: 60, size: 0, useSize: false, sizeMargin: 50 };
    s.library.pills.push(clone(LIB));
    s.providers.google = { keySource: "env", env: "GEMINI_API_KEY", key: "" };   // the builder's
    return { settings: s, defaults: clone(DEFAULTS) };
  };
  const open = async (hash = "&page=shortcuts") => {
    const p = await browser.newPage({ viewport: { width: 1200, height: 900 } });
    p.on("pageerror", (e) => errors.push(e.message));
    p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
    await p.addInitScript((mock) => {
      window.__saves = [];
      window.__savedIn = [];   // the pill whose editor was open at each save ('' after it closed)
      window.rondellMock = mock;
      const log = console.log;
      console.log = (...a) => { if (a[0] === "[mock host] save") { window.__saves.push(JSON.parse(JSON.stringify(a[1]))); window.__savedIn.push(S.pillId); } log(...a); };
    }, mock());
    await p.goto(page + hash);
    await p.waitForSelector("#view > .page");
    return p;
  };
  const pills = ".sc-card:has(h3:text-is('Pills'))", add = `${pills} .sc-add`;
  const saves = (p) => p.evaluate(() => window.__saves);
  // past the 400 ms autosave: what was saved by now (flushSave would keep held edits: pagehide)
  const quiet = async (p) => { await settled(p); await p.waitForTimeout(600); return saves(p); };
  const lastSave = async (p, test) => { await flushSave(p); return poll(async () => (await saves(p)).filter(test).at(-1), { what: "a save where " + test }); };
  // a save since `from` with pill `id` in the library, posted while its editor was open: a Save's own (leaving, the page
  // going away keep held edits too)
  const savedOpen = (p, id, from) => poll(async () => { const [all, at] = await p.evaluate(() => [window.__saves, window.__savedIn]); return all.find((x, i) => i >= from && at[i] === id && libOf(x, (q) => q.id === id)); }, { what: `a save of ${id} with its editor open` });
  const libHas = (s, id) => s.some((x) => libOf(x, (q) => q.id === id));
  const libOf = (s, test) => s.library.pills.find(test);
  const navPage = (p) => p.getAttribute("#nav .nav-b[aria-current='page']", "data-key");
  const onShortcuts = async (p) => (await p.evaluate(() => S.page)) === "shortcuts" && (await navPage(p)) === "page:shortcuts";
  const rowsNow = (p) => p.$$eval(".popup .opt", (e) => e.map((o) => [o.querySelector(".grow").textContent, (o.querySelector(".badge") || {}).textContent]));
  const modal = async (p) => ((await p.$(".modal")) ? { title: await p.textContent(".modal h2"), btns: await p.$$eval(".modal-foot .btn", (b) => b.map((x) => x.textContent)) } : null);
  const answer = (p, label) => p.click(`.modal-foot .btn:text-is("${label}")`);
  const pickNew = async (p, search, title) => {
    await p.click(add);
    await p.fill(".popup .search input", search);
    await p.click(`.popup .opt:has(.grow:text-is('${title}')):has(.badge:text-is('New'), .badge:text-is('Ready-made'))`);
    await p.waitForSelector(".pill-panel.editor");
    return p.evaluate(() => S.pillId);
  };
  const inLib = (p, id) => p.evaluate((id) => S.settings.library.pills.some((x) => x.id === id), id);
  const rec = async (p, sel, combo) => { await p.click(sel); await p.keyboard.press(combo); await p.waitForFunction(() => !probeWaits.size); };
  const warns = (p, at) => p.$$eval(`${at} .help.warn`, (m) => m.filter((b) => !b.hidden).map((b) => b.title || b.dataset.tip));

  // 1. Add a pill lists ring pills, library pills, the Basics (New) and every ready-made, each once; no Ring card, Snippet or dial
  let p = await open();
  await p.click(add);
  let picks = await rowsNow(p);
  const badges = new Set(picks.map((x) => x[1]));
  ok(["Text selected", "New", "Ready-made"].every((b) => badges.has(b)), "ring, Basic and ready-made rows: " + J([...badges]));
  ok(picks.some((x) => x[0] === "Open a website" && x[1] === "New") && picks.some((x) => x[0] === "Rewrite" && x[1] === "New"), "the Basics are New rows, one that needs filling in too");
  ok(picks.some((x) => x[0] === "Make with AI" && x[1] === "Ready-made") && picks.some((x) => x[0] === "Open app or focus it" && x[1] === "Ready-made"), "ready-mades that need filling in are listed");
  ok(!picks.some((x) => x[0] === "Ring" || x[0] === "Snippet" || /dial/i.test(x[0])), "no Ring card (it needs a parent ring), no Snippet, no dial");
  // (two ring pills may share a name: the stock Nothing selected ring has two "Control the music")
  const made = picks.filter((x) => x[1] === "New" || x[1] === "Ready-made");
  ok(new Set(made.map(J)).size === made.length, "each New and Ready-made row once: " + J(made.filter((x, i) => made.findIndex((y) => J(y) === J(x)) !== i)));
  const foot = await p.$$eval(".popup .opt.foot", (e) => e.map((o) => [o.textContent.trim(), !!o.querySelector("svg"), o === [...document.querySelectorAll(".popup .opt")].at(-1)]));
  ok(J(foot) === J([["Build with agent", true, true]]) && picks.filter((x) => x[0] === "Build with agent").length === 1, "Build with agent: one row, the footer, last, with its icon: " + J(foot));
  await p.fill(".popup .search input", "web");
  picks = await rowsNow(p);
  ok(picks.some((x) => x[0] === "Open a website" && x[1] === "New"), "searching finds a Basic: " + J(picks));
  await p.keyboard.press("Escape");

  // 2. A Basic opens its new pill's editor on Shortcuts, on its first step; it isn't in the file yet
  let before = (await saves(p)).length;
  let id = await pickNew(p, "web", "Open a website");
  ok(await onShortcuts(p), "the page and the nav stay Shortcuts");
  ok((await p.getAttribute(".ed-back", "aria-label")) === "Back to Shortcuts", "Back says Back to Shortcuts");
  const fs1 = await p.$eval(".flow-start", (e) => ({ text: e.textContent, ring: !!e.querySelector(".fs-ring"), ab: !!e.querySelector(".ab-add"), gest: !!e.querySelector("button[aria-label='Record gesture']"), key: !!e.querySelector("button[aria-label='Add a key']") }));
  ok(fs1.text.startsWith("Runs with") && !fs1.ring && !fs1.ab && !fs1.gest && fs1.key, "the top card: Runs with + Key, no ring chip, abbreviation or gesture: " + J(fs1));
  ok(J(await p.evaluate(() => S.sel.path)) === "[0]" && (await p.textContent(".insp .ins-head")).includes("Open a website"), "it opens on its first step");
  ok((await warns(p, ".insp")).includes("No web address"), "its inspector marks the missing address");
  ok(await p.isVisible(".pill-panel.editor.lib > .ag-wrap .ag-in") && !(await p.$(".pill-panel.editor .fs-ring")), "the builder's bar under a library pill, no ring chip");
  ok((await quiet(p)).length === before && await inLib(p, id) && await p.isVisible(".save-bar"), "held, not saved: Discard and Save show");

  // 3. Back on a new pill left as it was made: no question, nothing saved, gone from the library
  await p.click(".ed-back");
  ok(!(await modal(p)) && !(await p.$(".pill-panel.editor")) && await p.isVisible(add), "Back: the list again, no question");
  ok(!(await inLib(p, id)) && (await quiet(p)).length === before && await onShortcuts(p), "the untouched pill is gone, nothing saved");

  // 4. A pill's own card: no ring, dial or Show it when rows; Copy as text and Delete pill. A rename is held; Undo; Escape asks
  id = await pickNew(p, "web", "Open a website");
  await p.click(".ed-pill");
  await p.waitForSelector("#pillName");
  ok(!(await p.$(".ed-rows :is(.dial-row, .notch-row, .show-if, .apps-row, .where-row, .under-row)")) && await p.$(".ed-rows .look-row"), "no dial, Show it when, Show it in, Where or Under; Look stays");
  ok((await p.$$eval(".ed-acts button", (b) => b.map((x) => x.textContent.trim()))).join() === "Copy as text,Delete pill", "its actions: Copy as text, Delete pill");
  ok((await p.textContent(".look-row .dd")).includes("Global"), "its look reads Global (no ring's)");
  await p.fill("#pillName", "My site");
  ok((await quiet(p)).length === before && await p.isVisible(".save-bar"), "a rename is held");
  await p.click(".ed-canvas", { position: { x: 8, y: 8 } });
  await p.keyboard.press("Control+z");
  ok((await p.evaluate((id) => pillById(id).label, id)) === "Website" && await onShortcuts(p), "Ctrl+Z undoes it in the editor");
  await p.fill("#pillName", "My site");
  await p.keyboard.press("Escape");
  let m = await modal(p);
  ok(m && m.title === "Save changes to “My site”?" && m.btns.join() === "Cancel,Don't save,Save", "Escape asks: " + J(m));
  await answer(p, "Cancel");
  ok(await p.isVisible(".pill-panel.editor"), "Cancel stays");
  await p.click(".ed-back");
  m = await modal(p);
  ok(m && m.btns.join() === "Cancel,Don't save,Save", "Back on a changed pill asks Save / Don't save / Cancel");
  await answer(p, "Don't save");
  ok(!(await inLib(p, id)) && !(await p.$(".pill-panel.editor")) && !(await quiet(p)).some((s) => libOf(s, (x) => x.label === "My site")), "Don't save takes the new pill out, nothing saved");
  ok(await onShortcuts(p), "still on Shortcuts");

  // 5. Steps added in it get ids; Escape closes the step picker first
  id = await pickNew(p, "web", "Open a website");
  await p.click(".add-step");
  await p.waitForSelector(".insp .step-pick");
  await p.keyboard.press("Escape");
  ok(!(await p.$(".insp .step-pick")) && await p.isVisible(".pill-panel.editor"), "Escape closes the step picker, the editor stays");
  await p.click(".add-step");
  await p.fill(".insp .search input", "message");
  await p.click(".insp .step-pick .sc-main >> nth=0");
  ok(await p.evaluate((id) => { const q = pillById(id); return q.steps.length === 2 && q.steps.every((s) => s.id); }, id), "an added step has its id");

  // 6. Save writes it to the library with its key, no slot; the row is listed with a name that opens it
  await rec(p, ".flow-start button[aria-label='Add a key']", "Control+Alt+KeyW");
  ok((await quiet(p)).length === before, "the key is held too");
  await p.click(".ed-back");
  await answer(p, "Save");
  let s = await savedOpen(p, id, before);
  const saved = libOf(s, (q) => q.id === id);
  ok(saved.hotkey === "^!w" && saved.slot === "" && saved.steps.length === 2 && saved.steps.every((x) => x.id), "Save: the pill in the library with its key: " + J(saved));
  const row = `${pills} .sc-row[data-ref='${id}']`;
  ok((await p.textContent(`${row} small`)) === "Library" && (await p.evaluate(() => document.activeElement.className)).includes("sc-name"), "listed as a Library row, focus on its name");
  ok(await onShortcuts(p), "back on the list, Shortcuts");

  // 7. A Library row's name opens the same editor; the page going away keeps held edits
  await p.click(`${pills} .sc-row[data-ref='lib_note'] .sc-name`);
  await p.waitForSelector(".pill-panel.editor");
  ok(await onShortcuts(p) && (await p.textContent(".ed-name")) === "Lib note" && (await p.$$eval(".flow-start .keychip[data-combo]", (e) => e.map((x) => x.dataset.combo))).join() === "^!n", "a library row's name opens its pill, its key in the top card");
  await p.click(".ed-pill");
  await p.fill("#pillName", "Lib renamed");
  ok(!(await quiet(p)).some((x) => libOf(x, (q) => q.label === "Lib renamed")), "held");
  s = await lastSave(p, (x) => libOf(x, (q) => q.id === "lib_note" && q.label === "Lib renamed"));
  ok(s, "the page going away (pagehide) keeps it");
  await p.close();

  // 8. Save in the save bar keeps a new pill without a key; leaving then asks nothing; it stays listed this visit
  p = await open();
  before = (await saves(p)).length;
  id = await pickNew(p, "press keys", "Press keys");
  await p.click(".save-bar .btn:text-is('Save')");
  s = await savedOpen(p, id, before);
  ok(!libOf(s, (q) => q.id === id).hotkey && !(await p.isVisible(".save-bar")), "Save keeps it, untouched and with no key");
  await p.click(".ed-back");
  ok(!(await modal(p)) && await p.$(`${pills} .sc-row[data-ref='${id}']`), "Back asks nothing; its row is listed");

  // 9. Discard on a changed new pill takes it out
  id = await pickNew(p, "web", "Open a website");
  await p.click(".ed-pill");
  await p.fill("#pillName", "Throwaway");
  await p.click(".save-bar .btn:text-is('Discard')");
  ok(!(await inLib(p, id)) && !(await p.$(".pill-panel.editor")) && await onShortcuts(p), "Discard takes the new pill out, the list again");
  ok(await (await p.$(add)).evaluate((e) => e === document.activeElement), "focus on Add a pill");

  // 9b. Delete pill on a new pill: it goes as Don't save takes it, no toast (no Undo to save it), nothing saved
  id = await pickNew(p, "web", "Open a website");
  await p.click(".ed-pill");
  await p.click(".ed-acts button:has-text('Delete pill')");
  ok(!(await inLib(p, id)) && !(await p.$(".pill-panel.editor")) && !(await p.$(".toast")) && !libHas(await quiet(p), id), "a new pill's Delete: gone, no toast, never saved");
  ok(await (await p.$(add)).evaluate((e) => e === document.activeElement), "focus on Add a pill");

  // 10. A ready-made that needs filling in opens on its first step
  id = await pickNew(p, "make with", "Make with AI");
  ok(J(await p.evaluate(() => S.sel.path)) === "[0]" && await onShortcuts(p), "Make with AI opens on its first step");
  await p.click(".ed-back");
  ok(!(await inLib(p, id)), "left as made, it goes");

  // 11. The nav: Shortcuts again is Back; another page asks about changes
  id = await pickNew(p, "web", "Open a website");
  await p.click(".ed-pill");
  await p.fill("#pillName", "Nav site");
  await p.click("#nav .nav-b[data-key='page:shortcuts']");
  m = await modal(p);
  ok(m && m.title === "Save changes to “Nav site”?", "Shortcuts in the nav is Back: it asks");
  await answer(p, "Cancel");
  await p.click("#nav .nav-b[data-key='page:models']");
  ok(!!(await modal(p)), "another page asks too");
  await answer(p, "Don't save");
  ok((await p.evaluate(() => S.page)) === "models" && !(await inLib(p, id)), "Don't save: on Models, the pill gone");
  await p.close();

  // 12. Every action of the pill's own card works, with no page error; Delete takes it out of the library
  p = await open();
  await p.click(`${pills} .sc-row[data-ref='lib_note'] .sc-name`);
  await p.click(".ed-pill");
  await p.click(".ed-acts button:has-text('Copy as text')");
  await p.click(".ed-acts button:has-text('Delete pill')");
  ok(!(await inLib(p, "lib_note")) && !(await p.$(".pill-panel.editor")) && await onShortcuts(p), "Delete pill: out of the library, the list again");
  s = await lastSave(p, (x) => !libOf(x, (q) => q.id === "lib_note"));
  ok(s && !(await p.$(`${pills} .sc-row[data-ref='lib_note']`)), "saved without it, its row gone");
  await p.click(".toast button:has-text('Undo')");
  ok(await inLib(p, "lib_note") && await p.$(`${pills} .sc-row[data-ref='lib_note']`), "the toast's Undo brings it back to the list");
  await p.close();

  // 12b. An untouched new pill is never written: not by the page going away, the window hiding or Alt+F4 (an untrusted ×)
  const leaves = [["pagehide", () => window.dispatchEvent(new Event("pagehide"))], ["hidden", () => window.settingsHost({ op: "hidden" })],
    ["Alt+F4", () => document.getElementById("closeBtn").click()]];
  for (const [what, leave] of leaves) {
    p = await open();
    id = await pickNew(p, "web", "Open a website");
    await p.evaluate(leave);
    ok(!libHas(await quiet(p), id) && !(await inLib(p, id)), `${what}: the untouched new pill isn't saved`);
    await p.close();
  }

  // 12c. A ring pill's Edit (a toast's) while a library pill holds a rename: it asks before anything changes
  p = await open();
  await p.click(`${pills} .sc-row[data-ref='lib_note'] .sc-name`);
  await p.click(".ed-pill");
  await p.fill("#pillName", "Held A");
  before = (await quiet(p)).length;
  const ringPill = await p.evaluate(() => S.settings.rings[0].pills[0].id);
  await p.evaluate((id) => openPill(id), ringPill);
  m = await modal(p);
  ok(m && m.title === "Save changes to “Held A”?", "a ring pill's Edit asks about the held library pill: " + J(m));
  await answer(p, "Cancel");
  ok(await onShortcuts(p) && (await p.evaluate(() => S.pillId)) === "lib_note" && await p.isVisible(".pill-panel.editor.lib") && (await quiet(p)).length === before, "Cancel: its editor stays, nothing saved");
  await p.evaluate((id) => openPill(id), ringPill);
  await answer(p, "Don't save");
  await p.waitForSelector(".pill-panel.editor:not(.lib)");
  ok(J(await p.evaluate(() => [S.page, S.pillId])) === J(["rings", ringPill]) && (await p.evaluate(() => pillById("lib_note").label)) === "Lib note", "Don't save: the name as it was, the ring pill's editor");
  ok(!(await quiet(p)).some((x) => libOf(x, (q) => q.label === "Held A")), "the rename never saved");
  await p.close();

  // 12d. Deleting an icon takes it off library pills too
  p = await open();
  await p.evaluate(() => { pillById("lib_note").icon = "file:mine.png"; S.userIcons.push({ icon: "file:mine.png", url: "" }); deleteIcon("file:mine.png", () => {}, null); });
  ok((await p.textContent(".modal")).includes("Lib note"), "its question names the library pill");
  await answer(p, "Delete");
  ok(await lastSave(p, (x) => libOf(x, (q) => q.id === "lib_note" && q.icon === "auto")), "the library pill's icon is Auto again, saved");
  await p.close();

  // 14. The builder edits a library pill (the mock host's canned reply): a draft no Undo or save holds (N59); Apply holds it
  // like a hand edit; Undo; Save writes it to the library; no ring changes
  const libSteps = (p) => p.evaluate(() => pillById("lib_note").steps.map((x) => `${x.type}:${x.text}`).join());
  const ringsNow = (p) => p.evaluate(() => JSON.stringify(S.settings.rings));
  const build = async (p, text) => { await p.fill(".ag-in", text); await p.press(".ag-in", "Enter"); await p.waitForSelector(".ag-draft"); };
  p = await open();
  before = (await quiet(p)).length;
  let ringsAt = await ringsNow(p);
  await p.click(`${pills} .sc-row[data-ref='lib_note'] .sc-name`);
  await p.waitForSelector(".pill-panel.editor.lib .ag-in");
  ok((await p.getAttribute(".ag-in", "placeholder")) === "Change “Lib note”…", "the bar works on the open library pill");
  await build(p, "notify me when done");
  ok((await libSteps(p)) === "notify:hi,notify:Done" && (await p.evaluate(() => S.pillId)) === "lib_note" && await onShortcuts(p), "the draft fills the library pill in its editor, on Shortcuts");
  ok(!(await p.evaluate(() => undoState().includes('"Done"') || JSON.stringify(savePayload().library).includes('"Done"'))) && !(await p.isVisible(".save-bar")), "N59: the draft is in no Undo state or save, no save bar");
  await p.click(".ag-apply");
  ok(!(await p.$(".ag-draft")) && (await libSteps(p)) === "notify:hi,notify:Done" && await p.isVisible(".save-bar") && (await quiet(p)).length === before, "Apply: the pill changed, held (Save shows), nothing saved");
  await p.click(".undo-b");
  ok((await libSteps(p)) === "notify:hi" && !(await p.isVisible(".save-bar")), "the editor's Undo reverts it");
  await build(p, "notify me when done");
  await p.click(".ag-apply");
  await p.click(".save-bar .btn:text-is('Save')");
  s = await savedOpen(p, "lib_note", before);
  ok(libOf(s, (q) => q.id === "lib_note").steps.map((x) => x.text).join() === "hi,Done" && (await ringsNow(p)) === ringsAt && !s.rings.some((g) => g.pills.some((q) => q.id === "lib_note")), "Save writes it to the library; the rings as they were");
  await p.close();

  // 15. Add a pill's Build with agent: an empty new library pill, focus in the builder's bar; the build fills that pill (a
  // create: no open pill goes to the model), in no ring, on Shortcuts; leaving asks, Don't save takes it out, Save keeps it
  p = await open();
  const sent = [];
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] agentBuild")) sent.push(await m.args()[1].jsonValue()); });
  before = (await quiet(p)).length;
  ringsAt = await ringsNow(p);
  const agentNewPill = async () => {
    await p.click(add);
    await p.click(".popup .opt.foot:has-text('Build with agent')");
    await p.waitForSelector(".pill-panel.editor.lib .ag-in");
    await p.waitForFunction(() => document.activeElement && document.activeElement.classList.contains("ag-in"));
    return p.evaluate(() => S.pillId);
  };
  id = await agentNewPill();
  ok(await inLib(p, id) && await onShortcuts(p) && (await p.evaluate((id) => pillById(id).steps.length, id)) === 0 && (await p.getAttribute(".ag-in", "placeholder")) === "Describe a new pill…", "an empty new library pill, focus in the bar, which offers a new pill");
  await build(p, "translate the selection to German with Google Translate");
  ok((await poll(() => sent.at(-1))).system[1].includes('No open pill: use "create".'), "the empty pill goes to the model as no open pill: a create");
  ok((await p.evaluate(() => S.pillId)) === id && (await p.evaluate((id) => pillById(id).label, id)) === "Translate" && await onShortcuts(p), "the reply fills that pill, its editor still open on Shortcuts");
  // (leaving the draft asks to discard it; its pill, as made again, then goes without asking)
  await p.click(".ed-back");
  m = await modal(p);
  ok(m && m.title === "Discard this pill?", "Back on the draft: Discard this pill?");
  await answer(p, "Discard");
  ok(!(await inLib(p, id)) && !(await p.$(".pill-panel.editor")) && await onShortcuts(p), "Discard: the new pill gone, no more questions, the list again");
  id = await agentNewPill();
  await build(p, "translate the selection to German with Google Translate");
  await p.click(".ag-apply");
  ok(await inLib(p, id) && (await ringsNow(p)) === ringsAt && await onShortcuts(p) && await p.isVisible(".save-bar") && (await quiet(p)).length === before, "Apply: the pill in the library and no ring, held, on Shortcuts");
  await p.click(".ed-back");
  m = await modal(p);
  ok(m && m.title === "Save changes to “Translate”?" && m.btns.join() === "Cancel,Don't save,Save", "a built pill counts as changed: leaving asks " + J(m));
  await answer(p, "Don't save");
  ok(!(await inLib(p, id)) && !libHas(await quiet(p), id) && await onShortcuts(p), "Don't save takes it out, nothing saved");
  id = await agentNewPill();
  await build(p, "translate the selection to German with Google Translate");
  await p.click(".ag-apply");
  await p.click(".ed-back");
  await answer(p, "Save");
  s = await savedOpen(p, id, before);
  const built = libOf(s, (q) => q.id === id);
  ok(built.label === "Translate" && built.slot === "" && built.steps[0].type === "open" && !s.rings.some((g) => g.pills.some((q) => q.id === id)) && (await ringsNow(p)) === ringsAt, "Save keeps it in the library, in no ring: " + J(built));
  ok(await onShortcuts(p) && await p.$(`${pills} .sc-row[data-ref='${id}']`), "listed on Shortcuts");

  // 15b. Build with agent left untouched: it goes without asking, nothing saved
  before = (await quiet(p)).length;
  id = await agentNewPill();
  await p.click(".ed-back");
  ok(!(await modal(p)) && !(await inLib(p, id)) && (await quiet(p)).length === before && await onShortcuts(p), "untouched: gone without asking, nothing saved");
  await p.close();

  // 16. The window going away with a draft open (N59): a new pill as made goes with its draft, never written; a library
  // pill's held edits are saved without the draft
  const note = (q) => `${q.label}:${q.hotkey}:${q.steps.map((x) => x.text).join()}`;
  for (const [what, leave] of leaves) {
    p = await open();
    id = await agentNewPill();
    await build(p, "translate the selection to German with Google Translate");
    await p.evaluate(leave);
    ok(!libHas(await quiet(p), id) && !(await inLib(p, id)), `${what}: a new pill's draft isn't saved`);
    await p.close();
    p = await open();
    await p.click(`${pills} .sc-row[data-ref='lib_note'] .sc-name`);
    await p.click(".ed-pill");
    await p.fill("#pillName", "Held B");
    await build(p, "notify me when done");
    await p.evaluate(leave);
    const got = (await quiet(p)).map((x) => note(libOf(x, (q) => q.id === "lib_note")));
    ok(got.at(-1) === "Held B:^!n:hi" && got.every((x) => x.endsWith(":hi")), `${what}: the library pill saved as held, not the draft: ${J(got)}`);
    await p.close();
  }

  // 17. A create (the user asks for a new pill) on a library pill the file has fills a new library pill; that one keeps its
  // steps and key. Apply and Save keep the new one apart
  p = await open();
  before = (await quiet(p)).length;
  await p.click(`${pills} .sc-row[data-ref='lib_note'] .sc-name`);
  await p.waitForSelector(".pill-panel.editor.lib .ag-in");
  await build(p, "make a new pill: translate the selection to German with Google Translate");
  id = await p.evaluate(() => S.pillId);
  ok(id !== "lib_note" && (await p.evaluate((id) => pillById(id).label, id)) === "Translate", "the draft is a new pill");
  ok(note(await p.evaluate(() => pillById("lib_note"))) === "Lib note:^!n:hi" && await onShortcuts(p) && await p.isVisible(".ag-draft"), "the open pill unchanged, the new one's draft on Shortcuts");
  await p.click(".ag-apply");
  await p.click(".save-bar .btn:text-is('Save')");
  s = await savedOpen(p, id, before);
  ok(libOf(s, (q) => q.id === id).label === "Translate" && note(libOf(s, (q) => q.id === "lib_note")) === "Lib note:^!n:hi" && !s.rings.some((g) => g.pills.some((q) => q.id === id)), "saved as a separate library pill; the old one as it was");
  await p.close();

  // 17b. With a draft and held edits on that pill: Discard this pill?, then its Save changes question, then the new pill
  p = await open();
  await p.click(`${pills} .sc-row[data-ref='lib_note'] .sc-name`);
  await p.click(".ed-pill");
  await p.fill("#pillName", "Held C");
  await build(p, "notify me when done");
  await p.fill(".ag-in", "make a new pill: translate the selection to German with Google Translate");
  await p.press(".ag-in", "Enter");
  await p.waitForSelector(".modal");
  ok((await modal(p)).title === "Discard this pill?", "the draft on it asks first");
  await answer(p, "Discard");
  await p.waitForFunction(() => document.querySelector(".modal h2") && document.querySelector(".modal h2").textContent.startsWith("Save changes"));
  ok((await modal(p)).title === "Save changes to “Held C”?", "then its held edits");
  await answer(p, "Don't save");
  await p.waitForFunction(() => S.pillId && S.pillId !== "lib_note" && document.querySelector(".ag-draft"));
  ok(note(await p.evaluate(() => pillById("lib_note"))) === "Lib note:^!n:hi" && (await p.evaluate(() => pillById(S.pillId).label)) === "Translate" && await onShortcuts(p), "Don't save: the old pill as saved, the new pill's draft open");
  await p.close();

  // 18. A reply that comes after its library pill's editor is gone changes nothing and paints nothing
  const holdReply = (p) => p.evaluate(() => { const post = host.post; host.post = (m) => (m.op === "agentBuild" ? (window.__held = m) : post.call(host, m)); });
  const sendHeld = (p) => p.evaluate(() => window.settingsHost({ op: "agentBuilt", id: window.__held.id, text: RondellAgent.mockReply(window.__held, S.settings.models), error: "" }));
  const renders = (p) => p.evaluate(() => { window.__renders = 0; const r = renderPage; renderPage = (...a) => { window.__renders++; return r(...a); }; });
  p = await open();
  await holdReply(p);
  await p.click(`${pills} .sc-row[data-ref='lib_note'] .sc-name`);
  await p.fill(".ag-in", "notify me when done");
  await p.press(".ag-in", "Enter");
  await p.click(".ed-back");
  await p.click(add);
  await p.fill(".popup .search input", "summ");
  await renders(p);
  await sendHeld(p);
  ok(note(await p.evaluate(() => pillById("lib_note"))) === "Lib note:^!n:hi" && (await p.evaluate(() => [window.__renders, AG.turns.length, !!AG.busy, !!AG.open].join())) === "0,0,false,false", "after Back: the pill unchanged, no repaint, the builder reset");
  ok(await p.evaluate(() => document.activeElement.matches(".popup .search input")), "Add a pill's search keeps focus");
  await p.keyboard.press("Escape");
  // (b) a new pill Back already dropped
  id = await agentNewPill();
  await p.fill(".ag-in", "translate the selection to German with Google Translate");
  await p.press(".ag-in", "Enter");
  await p.click(".ed-back");
  ok(!(await inLib(p, id)) && !(await modal(p)), "Back while it builds: the new pill as made goes");
  await renders(p);
  await sendHeld(p);
  ok(!(await inLib(p, id)) && (await p.evaluate(() => [window.__renders, AG.turns.length, !!AG.error, !!AG.open, S.pillId].join())) === "0,0,false,false," && !(await p.$(".pill-panel.editor")), "its late reply: no pill, no error, no repaint");
  await p.close();

  // 19. The builder's request from a library pill: the open pill in the system prompt's volatile part, the user's text the
  // message. Build with agent's request says no open pill
  const swallow = (p) => p.evaluate(() => { window.__posts = []; const post = host.post; host.post = (m) => (m.op === "agentBuild" ? window.__posts.push(JSON.parse(JSON.stringify(m))) : post.call(host, m)); });
  const send = async (p, text) => { const k = await p.evaluate(() => window.__posts.length); await p.fill(".ag-in", text); await p.press(".ag-in", "Enter"); return poll(() => p.evaluate((k) => window.__posts[k], k), { what: "an agentBuild post" }); };
  p = await open();
  await swallow(p);
  await p.click(`${pills} .sc-row[data-ref='lib_note'] .sc-name`);
  await p.waitForSelector(".pill-panel.editor.lib .ag-in");
  let req = await send(p, "notify me when done");
  const libWant = await p.evaluate(() => { const cat = agentCatalog(), steps = pillById("lib_note").steps;
    return { system: Agent.systemParts(cat), schema: Agent.schemaFor(cat, "google", { need: Agent.levels(steps, cat), steps: [steps] }).schema }; });
  ok(req.system.length === 2 && J(req.system) === J(libWant.system), "a library pill's request: the system prompt's two parts, Agent.systemParts'");
  const openLine = /^Open pill \(JSON\):\n(.+)$/m.exec(req.system[1]);
  const openPillJ = openLine && JSON.parse(openLine[1]);
  ok(openPillJ && openPillJ.label === "Lib note" && J(openPillJ.steps.map((x) => [x.type, x.text])) === J([["notify", "hi"]]), "the open library pill (label, steps) is in the volatile part: " + J(openPillJ));
  ok(req.message === "notify me when done", "the user's text is the message");
  ok(typeof req.schema === "string" && req.schema === libWant.schema, "its schema is Gemini's for the library's catalog");
  await p.close();
  p = await open();
  await swallow(p);
  await agentNewPill();
  req = await send(p, "translate the selection to German with Google Translate");
  ok(req.system[1].includes('No open pill: use "create".') && !req.system.join("\n").includes("Open pill (JSON)"), "Build with agent's request: no open pill, a create");
  await p.close();

  // 13. On Rings the places' states have no lib key, byte for byte
  p = await open("&page=rings&ring=text");
  const plain = () => p.evaluate(() => undoState() === JSON.stringify({ rings: agentSansDraft(S.settings.rings), rules: S.settings.rules, keys: (S.settings.apiKeys || []).map((e) => [e.name, e.host]) }));
  ok(await plain() && !("lib" in JSON.parse(await p.evaluate(() => undoState()))), "a ring's state has no lib");
  await p.click(".ring-stage .rpill >> nth=0");
  await p.waitForSelector(".pill-panel.editor:not(.lib)");
  ok(await plain() && (await p.evaluate(() => PLACES.map((x) => x.kind).join())) === "ring,pill", "a ring pill's editor: the same, places ring and pill");
  await p.close();

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`shortcuts-editor: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
