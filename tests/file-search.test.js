// General → File search against the mock host (core/files' ops played by mock.js) and a fake host's pushes:
// node tests/file-search.test.js [out dir]  
const path = require("path");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, flushSave } = require("./lib/wait");
const { launch } = require("./lib/browser");
const out = process.argv[2] || path.join(__dirname, "out");
const page = "file://" + path.join(__dirname, "..", "settings", "index.html") + "#still=1&page=settings&section=files";
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

(async () => {
  require("fs").mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });   // (nothing endless moves in these still pages: a frame as soon as the last is drawn)
  const errors = [];
  const p = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  await p.clock.install();   // time flows as usual; runFor steps the mock download's ticks at once
  p.on("pageerror", (e) => errors.push(e.message));
  const saves = [];
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] save")) saves.push(await m.args()[1].jsonValue()); });
  // the stock settings less their Find files action, so the card offers one
  const settings = JSON.parse(require("fs").readFileSync(path.join(__dirname, "..", "Rondell.defaults.json"), "utf8").replace(/^﻿/, ""));
  settings.rings.forEach((r) => { r.pills = r.pills.filter((x) => !x.steps.some((st) => st.type === "files")); });
  await p.addInitScript((settings) => { window.rondellMock = { builtinTick: 60, settings }; }, settings);
  // the newest save (after `from`, a saves.length taken before the action) where test holds, or null once the wait runs out. The
  // page saves an edit 400 ms after the change: flushSave saves it now.
  const saved = async (test, from = 0) => {
    try { return await poll(async () => { await flushSave(p); return saves.slice(from).filter(test).at(-1); }, { what: "the save the check is about" }); } catch (e) { if (/^timed out/.test(e.message)) return null; throw e; }
  };
  const card = ".fs-card";
  const line = () => p.textContent(`${card} .fs-line`);
  const waitLine = (t) => p.waitForFunction((t) => (document.querySelector(".fs-card .fs-line") || {}).textContent === t, t);
  await p.goto(page);
  await p.waitForSelector(card);

  // Off by default: only the switch and what it does
  ok((await p.textContent(`${card} h2`)) === "File search", "a File search page in Settings");
  ok((await p.getAttribute(`${card} button.switch`, "aria-checked")) === "false", "off until it's turned on");
  ok(!(await p.$(`${card} .fs-status`)) && !(await p.$(`${card} button:has-text('Delete index')`)), "nothing more while it's off (and there's no index)");
  await (await p.$(card)).screenshot({ path: path.join(out, "settings-files-off.png") });

  // On: saved, the status line, a progress bar, the model it needs, the folders (home), Skip, the index
  await p.click(`${card} button.switch`);
  ok((await saved((s) => s.files && s.files.on === true && s.files.roots.length === 0 && s.files.exclude.length === 0)) !== null, "turning it on is saved");
  // Index images (files.images): nothing reads it yet, so its switch stays hidden while on too
  ok(!!(await p.$(`${card} .fs-images`)) && !(await p.isVisible(`${card} .fs-images`)), "Index images: hidden while nothing reads it");
  // Without the embedding model: how many files are read
  await waitLine("31,000 of 50,000 files");
  ok((await p.getAttribute(`${card} .progress`, "aria-valuenow")) === "62", "the bar shows how far it is");
  ok((await p.textContent(`${card} .fs-pause`)).trim() === "Pause", "its own pause");
  ok((await p.getAttribute(`${card} .io-row:has-text('Search by meaning') .sw-text`, "title")) === "Needs a 0.6 GB download. Names and text work without it.", "one download: the embedding model and the reranker");
  ok((await p.textContent(`${card} .fs-home`)) === "Your home folder" && !(await p.$(`${card} .fs-home button`)), "no folders: the home folder, as a row with no ×");
  ok((await p.textContent(`${card} .io-row:has-text('Index') .r-v`)) === "48 MB", "the index's size");
  // One list group, the On/Off switch row first, rows 44 px at 0 12 with a hairline from x 12;
  // the shared .progress under the status line; Folders a list of rows with Add folder… under it; Skip a section
  const look = await p.$eval(`${card} .fs-list`, (l) => {
    const s = getComputedStyle(l), first = l.firstElementChild, rows = [first, ...l.querySelector(".fs-body").children], idx = rows.at(-1), cs = getComputedStyle(idx);
    return [s.backgroundColor, s.borderRadius, first.matches(".switch-row") && first.querySelector(".sw-text").textContent === "File search", rows.every((r) => r.getBoundingClientRect().height >= 44),
      cs.paddingLeft, cs.backgroundPositionX, cs.borderTopWidth].join();
  });
  ok(look === "rgba(255, 255, 255, 0.04),12px,true,true,12px,12px,0px", "the list: --s0, radius 12, the switch row first, 44 px rows, padding 12, a hairline from x 12: " + look);
  const bar = await p.$eval(`${card} .fs-status .progress`, (b) => [Math.round(b.getBoundingClientRect().height), getComputedStyle(b.firstElementChild).backgroundColor].join());
  ok(bar === "3,rgb(238, 234, 227)", "the status's bar is the shared 3 px .progress with the accent fill: " + bar);
  ok((await p.$$eval(`${card} .fs-sec > .gh`, (e) => e.map((x) => x.textContent))).join() === "Folders,Skip" && await p.$eval(`${card} .fs-roots`, (g) => g.matches(".lg") && [...g.children].every((r) => r.matches(".lrow") && !!r.querySelector(".ico-c svg")))
    && await p.isVisible(`${card} .fs-roots + .btn.ghost:has-text('Add folder…')`), "Folders: list rows with a folder icon, a ghost Add folder… under them; Skip its own section");
  // On battery (files.battery): the list's last row, a dropdown at Light with its ? help; a pick is saved; a status
  // push doesn't rebuild it; normalize keeps pause / light / full
  const batt = `${card} .fs-list > .io-row.fs-battery`;
  ok(await p.$eval(`${card} .fs-list`, (l) => l.lastElementChild.matches(".fs-battery")) && (await p.textContent(`${batt} .dd`)).trim() === "Light"
    && /battery/.test(await p.getAttribute(`${batt} .sw-text + .help.at-label`, "title")) && !(await p.getAttribute(`${batt} .sw-text`, "title")), "On battery: the list's last row, Light, its ? says what it is");
  ok(await p.$eval(batt, (r) => { const s = getComputedStyle(r); return r.getBoundingClientRect().height >= 44 && s.paddingLeft === "12px" && s.backgroundPositionX === "12px"; }), "a 44 px row like the others, a hairline from x 12");
  await p.click(`${batt} .dd`);
  ok((await p.$$eval(".popup .opt", (o) => o.map((x) => x.textContent.trim()))).join() === "Pause,Light,Full speed", "its choices: Pause, Light, Full speed");
  const battFrom = saves.length;
  await p.click(".popup .opt:has-text('Full speed')");
  ok((await saved((s) => s.files.battery === "full", battFrom)) !== null && (await p.textContent(`${batt} .dd`)).trim() === "Full speed", "a pick is saved: files.battery full");
  const keptRow = await p.$(batt);
  await p.evaluate(() => window.settingsHost({ ...S.files, op: "filesStatus" }));
  ok(await keptRow.evaluate((r) => r.isConnected), "a status push keeps the row (its list stays open)");
  ok(await p.evaluate(() => ["pause", "full", "light", "Full", 2, undefined].map((b) => normalize({ ...clone(S.defaults), files: { on: true, battery: b } }).files.battery).join()) === "pause,full,light,light,light,light",
    "normalize: files.battery is pause, light or full, else light");
  // Preview (files.preview): a switch after (hidden) Index images while on, on by default, with its ?; off is saved
  const prev = `${card} .fs-list > .fs-preview`;
  ok(await p.$eval(prev, (r) => r.previousElementSibling.matches(".fs-images") && r.querySelector(".sw-text").textContent === "Preview" && !r.querySelector(".sw-sub:not(:empty)"))
    && (await p.getAttribute(`${prev} button.switch`, "aria-checked")) === "true" && /F1/.test(await p.getAttribute(`${prev} .help`, "title")), "Preview: after Index images, on, no line, its ? names F1");
  ok(await p.$eval(prev, (r) => { const s = getComputedStyle(r); return r.getBoundingClientRect().height >= 44 && s.paddingLeft === "12px" && s.backgroundPositionX === "12px"; }), "Preview: a 44 px row, a hairline from x 12");
  const prevFrom = saves.length;
  await p.click(`${prev} button.switch`);
  ok((await saved((s) => s.files.preview === false, prevFrom)) !== null, "off is saved: files.preview false");
  await p.click(`${prev} button.switch`);
  ok((await saved((s) => s.files.preview === true, prevFrom)) !== null, "on again is saved");
  ok(await p.evaluate(() => [true, false, undefined, 0, "no"].map((v) => normalize({ ...clone(S.defaults), files: { on: true, preview: v } }).files.preview).join()) === "true,false,true,true,true",
    "normalize: files.preview is on unless false");
  await p.mouse.move(0, 0);
  await (await p.$(card)).screenshot({ path: path.join(out, "settings-files.png") });

  // The Find files pill: one click puts it in the ring for nothing selected, where its bar asks what to find
  ok((await p.textContent(`${card} .fs-pill .sw-text`)).startsWith("Find files pill"), "on, with no Find files pill: the card offers one");
  await p.click(`${card} .fs-pill button:has-text('Add pill')`);
  const withPill = await saved((s) => s.rings.some((r) => r.pills.some((x) => x.steps.some((st) => st.type === "files"))));
  const nothingRing = withPill && withPill.rings.find((r) => r.id === withPill.rules.find((x) => x.when === "nothing").ring);
  const added = nothingRing && nothingRing.pills.find((x) => x.label === "Find files");
  ok(added && added.slot && added.input === "prompt" && added.hint === "Find a file…" && JSON.stringify(added.steps) === '[{"type":"files","query":"","id":"s1"}]',
    "added to the nothing-selected ring, in a free spot, as a prompt pill: " + JSON.stringify(added));
  ok(!(await p.$(`${card} .fs-pill`)), "the card stops offering it");
  await p.click(".toast button:has-text('Edit')");
  await p.waitForSelector(".pill-panel.editor");
  ok((await p.textContent(".pill-panel.editor .step .step-sum")) === "Find files", "its step in the editor: no query of its own, the name alone");
  // The Find files bar's Open Settings while file search is off opens Settings at this card (focus ":files")
  await p.evaluate(() => window.settingsHost({ op: "focus", pill: ":files" }));
  await p.waitForSelector(card);
  ok(await p.$eval(card, (c) => { const r = c.getBoundingClientRect(); return r.top < innerHeight && r.bottom > 0; }), "focus :files shows Settings' File search card");
  // A right click on a ring pill while Settings shows another page opens its editor (openPill from another page)
  await p.evaluate((id) => window.settingsHost({ op: "focus", pill: id }), added.id);
  await p.waitForSelector(".pill-panel.editor");
  ok((await p.inputValue("#pillName")) === "Find files", "focus on a pill from Settings opens its editor");
  await p.evaluate(() => window.settingsHost({ op: "focus", pill: ":files" }));
  await p.waitForSelector(card);

  // Pause and Resume (filesPause)
  await p.click(`${card} .fs-pause`);
  await waitLine("31,000 of 50,000 files · paused");
  ok((await p.textContent(`${card} .fs-pause`)).trim() === "Resume", "paused by the user: Resume");
  await p.click(`${card} .fs-pause`);
  await waitLine("31,000 of 50,000 files");
  ok((await p.textContent(`${card} .fs-pause`)).trim() === "Pause", "resumed: it goes on, slowly while you work");

  // Folders: the folder picker adds one (the first comes with the home folder, still searched), × removes it; Skip
  // takes names and patterns
  await p.click(`${card} button:has-text('Add folder…')`);
  await p.waitForSelector(`${card} .fs-roots .lrow:not(.fs-home)`);
  ok((await saved((s) => JSON.stringify(s.files.roots) === '["C:\\\\Users\\\\me","D:\\\\Work"]')) !== null, "a picked folder is saved, with the home folder");
  ok((await p.textContent(`${card} .fs-roots .lrow.fs-home`)) === "Your home folder", "the home folder stays a row");
  await p.fill(`${card} .chip-input input`, "*.iso");
  await p.press(`${card} .chip-input input`, "Enter");
  await p.fill(`${card} .chip-input input`, "C:\\Users\\me\\Old");
  await p.press(`${card} .chip-input input`, "Enter");
  ok((await saved((s) => JSON.stringify(s.files.exclude) === '["*.iso","C:\\\\Users\\\\me\\\\Old"]')) !== null, "excludes are saved");
  await p.mouse.move(0, 0);
  await (await p.$(card)).screenshot({ path: path.join(out, "settings-files-folders.png") });
  const removes = await p.$$eval(`${card} .fs-roots .lrow button`, (b) => b.map((x) => x.getAttribute("aria-label")));
  ok(JSON.stringify(removes) === '["Remove your home folder","Remove D:\\\\Work"]', "each folder can be removed: " + removes);
  await p.click(`${card} .fs-roots .lrow.fs-home button`);
  ok((await saved((s) => JSON.stringify(s.files.roots) === '["D:\\\\Work"]')) !== null && !(await p.$(`${card} .fs-home`)), "the home folder removed: D:\\Work only");
  const from = saves.length;   // (the first save, turning it on, had no folders either)
  await p.click(`${card} .fs-roots .lrow button`);
  ok((await saved((s) => s.files.roots.length === 0, from)) !== null && (await p.isVisible(`${card} .fs-home`)), "none left: the home folder again");

  // Off with an index on this PC: Delete index stays
  await p.click(`${card} button.switch`);
  ok((await saved((s) => s.files.on === false)) !== null, "turned off");
  ok(!(await p.isVisible(`${card} .fs-images`)) && !(await p.isVisible(`${card} .fs-preview`)), "off: no Index images, no Preview");
  await p.waitForSelector(`${card} button:has-text('Delete index'):not([disabled])`);
  ok(!(await p.$(`${card} .fs-status`)) && (await p.textContent(`${card} .io-row:has-text('Index') .r-v`)) === "48 MB", "off: only the index and Delete");
  ok(await p.$$eval(`${card} .fs-sec`, (s) => s.length === 2 && s.every((x) => x.hidden && !x.getClientRects().length)), "off: the Folders and Skip sections are hidden");
  await p.mouse.move(0, 0);
  await (await p.$(card)).screenshot({ path: path.join(out, "settings-files-off-index.png") });
  await p.click(`${card} button:has-text('Delete index')`);
  ok((await p.textContent(".modal")).includes("What file search has read is deleted"), "off: Delete says what goes");
  await p.click(".modal button:has-text('Cancel')");
  await p.click(`${card} button.switch`);
  await waitLine("31,000 of 50,000 files");

  // The model: Download shows its progress here; once it's there, the line counts embeddings and the row goes
  await p.click(`${card} .io-row:has-text('Search by meaning') button:has-text('Download')`);
  await p.clock.runFor(1000);   // the mock host's download ticks every 60 ms, 14 times
  await p.waitForFunction(() => !document.querySelector(".fs-card .io-row .sw-text") || ![...document.querySelectorAll(".fs-card .io-row .sw-text")].some((x) => x.textContent.startsWith("Search by meaning")), null, { timeout: 10000 });
  ok(!(await p.isVisible(`${card} >> text=Search by meaning`)), "downloaded: no model row");
  await waitLine("12,340 of 50,000 files");
  ok((await p.getAttribute(`${card} .progress`, "aria-valuenow")) === "24", "with the model, the embeddings count");

  // Delete index: asks, turns file search off, deletes it
  await p.click(`${card} button:has-text('Delete index')`);
  ok((await p.textContent(".modal")).includes("Your files stay as they are"), "Delete index asks first");
  await p.click(".modal button:has-text('Delete index')");
  ok((await saved((s) => s === saves.at(-1) && s.files.on === false)) !== null, "and turns file search off");
  await p.waitForFunction(() => !document.querySelector(".fs-card .fs-status"));
  ok((await p.getAttribute(`${card} button.switch`, "aria-checked")) === "false", "the switch is off");
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));

  // An embedding model downloaded before the reranker: the card offers the rest, and its download brings it
  const t = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  await t.clock.install();
  t.on("pageerror", (e) => errors.push(e.message));
  await t.addInitScript(() => { window.rondellMock = { builtinTick: 60, builtin: { installed: ["multilingual-e5-small"] }, rerankMissing: true }; });
  await t.goto(page);
  await t.waitForSelector(card);
  await t.click(`${card} button.switch`);
  await t.waitForSelector(`${card} .fs-model`);
  ok((await t.getAttribute(`${card} .fs-model .sw-text`, "title")) === "Needs a 438 MB download for the best order.", "only the reranker is left to fetch");
  await t.click(`${card} .fs-model button:has-text('Download')`);
  await t.waitForSelector(`${card} .fs-model .b-cancel`);
  await t.clock.runFor(1000);   // the rest of the mock download's ticks
  await t.waitForFunction(() => !document.querySelector(".fs-card .fs-model"), null, { timeout: 10000 });
  ok(true, "fetched: the row goes");
  await t.close();

  // A fake host: Rondell's pushes while it walks, works and fails; what the page asks for
  const q = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  q.on("pageerror", (e) => errors.push(e.message));
  await q.addInitScript(() => {
    window.__posts = []; window.__saves = [];
    window.ipc = { postMessage: (t) => {
      const m = JSON.parse(t);
      window.__posts.push(m);
      const reply = (r) => setTimeout(() => window.settingsHost(r), 10);
      // An older file without a files section, and one with odd values
      if (m.op === "load") reply({ op: "loaded", defaults: null, env: [], monitors: [], icons: {}, settings: { version: 2, rings: [], rules: [], files: { on: 1, images: "yes", roots: ["D:\\Work", 3, " "], exclude: "x" } } });
      if (m.op === "save") { window.__saves.push(m.settings); reply({ op: "saved", ok: true }); }
    } };
  });
  await q.goto(page);
  await q.waitForSelector(card);
  ok((await q.getAttribute(`${card} button.switch`, "aria-checked")) === "false", "on only when true (as store.rs reads it)");
  await q.click(`${card} button.switch`);
  await poll(async () => { await flushSave(q); return q.evaluate(() => window.__saves.some((s) => s.files && s.files.on === true)); }, { what: "the save with file search on" });
  const s1 = await q.evaluate(() => window.__saves.find((s) => s.files && s.files.on));
  ok(JSON.stringify(s1.files) === '{"on":true,"images":false,"roots":["D:\\\\Work"],"exclude":[],"battery":"light","preview":true}', "images only when true, battery light and preview on by default; roots and excludes are strings: " + JSON.stringify(s1.files));
  ok((await q.evaluate(() => window.__posts.some((m) => m.op === "filesStatus" && m.id))), "the page asks for the status");
  const push = (r) => q.evaluate((r) => window.settingsHost(Object.assign({ op: "filesStatus", id: null, on: true, files: 0, read: 0, embedded: 0, found: 0, why: null, paused: false, error: "", bytes: 0, model: { id: "multilingual-e5-small", name: "Multilingual E5 small", bytes: 132439008, ready: true } }, r)), r);
  await push({ state: "walking", found: 8200 });
  ok((await q.textContent(`${card} .fs-line`)) === "Listing files… 8,200 found", "while it walks");
  ok((await q.textContent(`${card} .fs-pause`)).trim() === "Pause", "walking: it can be paused");
  await push({ state: "indexing", files: 50000, read: 50000, embedded: 50000, bytes: 52e6 });
  ok((await q.textContent(`${card} .fs-line`)) === "50,000 files · up to date" && !(await q.$(`${card} .progress`)), "done: up to date, no bar");
  await push({ state: "paused", why: "fullscreen", files: 50000, read: 40000, embedded: 30000, bytes: 52e6 });
  ok((await q.textContent(`${card} .fs-line`)) === "30,000 of 50,000 files · paused for a full-screen app", "paused for a game");
  ok((await q.textContent(`${card} .fs-pause`)).trim() === "Pause", "waiting for a game: still Pause (it has work left)");
  await push({ state: "done", files: 50000, read: 50000, embedded: 50000, bytes: 52e6 });
  ok((await q.textContent(`${card} .fs-line`)) === "50,000 files · up to date" && !(await q.$(`${card} .fs-pause`)), "done: nothing to pause");
  await q.mouse.move(0, 0);
  await (await q.$(card)).screenshot({ path: path.join(out, "settings-files-done.png") });
  await push({ state: "paused", why: "paused", paused: true, files: 50000, read: 50000, embedded: 50000, bytes: 52e6 });
  ok((await q.textContent(`${card} .fs-pause`)).trim() === "Resume", "paused by the user, even with nothing left: Resume");
  await push({ state: "done", files: 50000, read: 50000, embedded: 0, model: { id: "e5", name: "Multilingual E5 small", bytes: 132439008, ready: false }, bytes: 20e6 });
  ok((await q.textContent(`${card} .fs-line`)) === "50,000 files · up to date", "without the model: names and text are up to date");
  ok(!(await q.$(`${card} .fs-pause`)), "and nothing to pause");
  await push({ state: "done", files: 50000, read: 50000, embedded: 12000, error: "Multilingual E5 small: the model server didn't start", bytes: 20e6 });
  ok((await q.$eval(`${card} .io-row:has-text('Search by meaning') .help.warn`, (m) => m.title || m.dataset.tip)) === "Waiting to try again: Multilingual E5 small: the model server didn't start", "embedding that fails says why in its mark");
  // File search's one download: the embedding model is there, the reranker isn't. The row asks for the rest; its
  // progress (Rondell's own fetch too) has Cancel; a failed one says why (the reranker's part) and offers Download again
  const e5 = { id: "multilingual-e5-small", name: "Multilingual E5 small", ready: true, complete: false, bytes: 438376864 };
  const row = `${card} .fs-model`;
  await push({ state: "done", files: 50000, read: 50000, embedded: 50000, bytes: 52e6, model: { ...e5, download: { phase: "model", got: 219188432, total: 438376864 }, error: "" } });
  ok((await q.getAttribute(`${row} .sw-text`, "title")) === "Needs a 438 MB download for the best order." && (await q.textContent(`${row} .b-pct`)) === "50%", "the reranker's fetch shows on the card");
  await q.click(`${row} .b-cancel`);
  ok((await q.evaluate(() => window.__posts.some((m) => m.op === "builtinCancel" && m.model === "multilingual-e5-small"))), "Cancel stops it");
  await push({ state: "done", files: 50000, read: 50000, embedded: 50000, bytes: 52e6, model: { ...e5, download: null, error: "File search's reranker: Couldn't reach huggingface.co. Are you online?" } });
  const fm = await q.$eval(row, (r) => { const m = r.querySelector(".help.warn"), mid = (e) => { const b = e.getBoundingClientRect(); return b.top + b.height / 2; };
    return { tip: m.title || m.dataset.tip, after: m.previousElementSibling.matches(".btn"), off: Math.abs(mid(m) - mid(r)), h: r.offsetHeight }; });
  ok(fm.tip === "File search's reranker: Couldn't reach huggingface.co. Are you online?" && fm.after && fm.off < 1 && !(await q.$(`${row} .b-pct`)), "a failed one says why in a mark after Download, centred in its row: " + JSON.stringify(fm));
  // a status push (about once a second) keeps the mark: the same element, still focused
  const failed = { state: "done", files: 50000, read: 50000, embedded: 50000, bytes: 52e6, model: { ...e5, download: null, error: "File search's reranker: Couldn't reach huggingface.co. Are you online?" } };
  await q.$eval(`${row} .help.warn`, (m) => { window.__dlMark = m; m.focus(); });
  await push(failed);
  await push({ ...failed, read: 49999 });
  ok(await q.$eval(`${row} .help.warn`, (m) => m === window.__dlMark && document.activeElement === m && !m.hidden), "two status pushes: the same mark, still focused");
  await q.click(`${row} button:has-text('Download')`);
  ok((await q.evaluate(() => window.__posts.some((m) => m.op === "builtinDownload" && m.model === "multilingual-e5-small"))), "Download tries again");
  await push({ state: "done", files: 50000, read: 50000, embedded: 50000, bytes: 52e6, model: { ...e5, complete: true, bytes: 0, download: null, error: "" } });
  ok(!(await q.$(row)), "all there: no row");
  // Idle, a quiet rescan's done → indexing → done (phase done throughout) never shows a Pause, not even for a moment;
  // the card's Pause and the nav row's follow one rule
  const both = () => q.evaluate(() => ({ fs: !!document.querySelector(".fs-card .fs-pause"), row: document.querySelector(".side-foot .ix").hidden,
    btn: document.querySelector(".side-foot .ix-btn").hidden, el: document.querySelector(".side-foot .ix-btn") === window.__ixBtn }));
  await q.evaluate(() => {
    window.__fsPauseAdded = 0;
    new MutationObserver((ms) => { for (const m of ms) for (const a of m.addedNodes)
      if (a.nodeType === 1 && (a.matches(".fs-pause") || a.querySelector(".fs-pause"))) window.__fsPauseAdded++; })
      .observe(document.body, { childList: true, subtree: true });
  });
  const idle = { op: "filesStatus", on: true, files: 50000, read: 50000, embedded: 50000, found: 0, paused: false, error: "", rate: 0, waitModel: null, phase: "done", done: 50000, total: 50000, model: { ready: true } };
  for (const [i, s] of [{ state: "done", why: null, level: "" }, { state: "indexing", why: null, level: "high" }, { state: "done", why: null, level: "" }].entries()) {
    await q.evaluate((m) => window.settingsHost(m), { ...idle, ...s });
    const v = await both();
    ok(!v.fs && !v.row && v.btn, `idle push ${i + 1} (${s.state}): no Pause on the card or the row ` + JSON.stringify(v));
  }
  ok((await q.evaluate(() => window.__fsPauseAdded)) === 0, "the card's Pause never appeared during the rescan");
  // An embedding waiting for its retry: done, phase done (status_json), embeddings short: nothing to pause either
  await q.evaluate((m) => window.settingsHost(m), { ...idle, state: "done", embedded: 40000 });
  let v = await both();
  ok(!v.fs && !v.row && v.btn, "waiting for the retry: no Pause on either " + JSON.stringify(v));
  // (from up to date, the row holds it 3 s first: sections.js IDX_HOLD)
  await q.waitForFunction(() => document.querySelector(".side-foot .ix-l").textContent === "Indexing on hold", null, { timeout: 6000 }).catch(() => {});
  ok((await q.textContent(".side-foot .ix-l")) === "Indexing on hold" && (await q.textContent(".side-foot .ix-n")) === "40k / 50k", "and the row says it waits, not that the index is up to date");
  // Real work shows Pause on both, steadily across pushes
  const work = { ...idle, state: "indexing", phase: "embedding", embedded: 12340, done: 12340, total: 50000, level: "high" };
  await q.evaluate((m) => { window.settingsHost(m); window.__ixBtn = document.querySelector(".side-foot .ix-btn"); }, work);
  v = await both();
  ok(v.fs && !v.row && !v.btn, "indexing: Pause on the card and the row " + JSON.stringify(v));
  ok((await q.textContent(`${card} .fs-pause`)).trim() === "Pause", "indexing: the card's button says Pause");
  await q.evaluate((m) => window.settingsHost(m), { ...work, embedded: 12500, done: 12500 });
  v = await both();
  ok(v.fs && !v.btn && v.el, "the next push keeps both Pauses (the row's the same element) " + JSON.stringify(v));
  await push({ state: "error", error: "File index: disk I/O error" });
  ok((await q.textContent(`${card} .fs-line.bad`)) === "File index: disk I/O error" && !(await q.$(`${card} .fs-pause`)), "an error says so");
  const err = await q.$eval(`${card} .fs-status`, (s) => { const l = getComputedStyle(s.querySelector(".fs-line")); return [!!s.querySelector(".sdot.bad"), l.color, l.fontSize, l.fontWeight, !s.querySelector(".progress")].join(); });
  ok(err === "true,rgb(242, 153, 141),13.5px,500,true", "the error: a danger dot and danger ink 13.5 / 500, no bar: " + err);
  await q.click(`${card} button:has-text('Add folder…')`);
  ok((await q.evaluate(() => window.__posts.some((m) => m.op === "filesFolder"))), "Add folder… asks Rondell for the picker");
  // a folder's × keeps focus through a status push; a removal moves it to the next ×, then to Add folder…
  await q.evaluate(() => { window.settingsHost({ op: "filesFolder", path: "D:\\Work" }); window.settingsHost({ op: "filesFolder", path: "E:\\Data" }); });
  const focused = () => q.evaluate(() => document.activeElement.getAttribute("aria-label") || document.activeElement.textContent.trim());
  await q.focus(`${card} .fs-roots button[aria-label='Remove D:\\\\Work']`);
  await push({ state: "indexing", files: 900, read: 400 });
  await q.waitForFunction(() => !document.querySelector(".fs-card .fs-line.bad"));   // the push painted
  ok((await focused()) === "Remove D:\\Work", "a status push keeps focus on the folder's ×");
  await q.keyboard.press("Enter");
  ok((await focused()) === "Remove E:\\Data", "removing a folder from the keyboard: focus on the next ×");
  await q.keyboard.press("Enter");
  ok((await focused()) === "Add folder…" && await q.isVisible(`${card} .fs-roots .fs-home`), "the last one removed: focus on Add folder…, the home folder row back");
  // A share, or a mapped drive Rondell says is on the network, isn't added (store::normalize would drop it unsearched): it says so
  const roots = () => q.evaluate(() => S.settings.files.roots.slice());
  await q.evaluate(() => window.settingsHost({ op: "filesFolder", path: "\\\\host\\share" }));
  await q.waitForSelector(".toast");
  ok((await roots()).length === 0 && (await q.textContent(".toast span")) === "Network folders can't be searched.", "a picked share isn't added and a notice says so");
  await q.mouse.move(0, 0);
  await q.evaluate(() => { const d = document.createElement("div"); d.id = "shotLabel"; d.textContent = "File search: a picked network folder is refused"; d.style.cssText = "position:fixed;left:12px;bottom:12px;z-index:99999;padding:4px 10px;border-radius:6px;background:#000c;color:#fff;font:600 13px sans-serif"; document.body.append(d); });
  await q.screenshot({ path: path.join(out, "security-files-share.png") });
  await q.evaluate(() => { document.getElementById("shotLabel").remove(); document.querySelectorAll(".toast").forEach((t) => t.remove()); });
  await q.evaluate(() => window.settingsHost({ op: "filesFolder", path: "Z:\\Work", local: false }));
  await q.waitForSelector(".toast");
  ok((await roots()).length === 0, "a mapped network drive (local: false) isn't added");
  await q.evaluate(() => { document.querySelectorAll(".toast").forEach((t) => t.remove()); window.settingsHost({ op: "filesFolder", path: "D:\\Work" }); });
  ok((await roots()).some((r) => r === "D:\\Work") && !(await q.$(".toast")), "a local folder still is, with no notice");
  // Off, and the index couldn't be deleted: it says so, offers to try again, and Delete index stays
  await q.click(`${card} button.switch`);
  await push({ on: false, state: "off", bytes: 20e6, id: 7, deleteError: "It's still in use. Try again in a moment." });
  ok((await q.textContent(".toast")).includes("Couldn't delete the index") && (await q.isVisible(`${card} button:has-text('Delete index')`)), "a failed delete says so; Delete stays");
  await q.click(".toast button:has-text('Try again')");
  ok((await q.evaluate(() => window.__posts.filter((m) => m.op === "filesDelete").length)) === 1, "Try again deletes again");

  // Add pill when the nothing-selected ring is full: nothing is added, and it says so
  const r = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  r.on("pageerror", (e) => errors.push(e.message));
  await r.addInitScript(() => {
    window.__saves = [];
    const slots = ["top", "top-left", "top-right", "left", "right", "bottom-left", "bottom", "bottom-right", "ninth", "tenth"];
    const pills = slots.map((s) => ({ id: "p_" + s, label: s, slot: s, icon: "auto", input: "none", hint: "", steps: [{ type: "media", action: "next" }] }));
    window.ipc = { postMessage: (t) => {
      const m = JSON.parse(t);
      const reply = (x) => setTimeout(() => window.settingsHost(x), 10);
      if (m.op === "load") reply({ op: "loaded", defaults: null, env: [], monitors: [], icons: {}, settings: { version: 2, rings: [{ id: "nothing", name: "Nothing selected", tap: "ring", pills }], rules: [{ when: "nothing", ring: "nothing" }], files: { on: true } } });
      if (m.op === "save") { window.__saves.push(m.settings); reply({ op: "saved", ok: true }); }
    } };
  });
  await r.goto(page);
  await r.waitForSelector(`${card} .fs-pill`);
  await r.click(`${card} .fs-pill button:has-text('Add pill')`);
  await r.waitForSelector(".toast");
  ok((await r.textContent(".toast span")) === "Nothing selected is full" && await r.isVisible(`${card} .fs-pill`), "a full ring: it says so");
  await flushSave(r);   // the click's handler is synchronous: a pill it had added would be a pending save by now
  ok(!(await r.evaluate(() => window.__saves.some((s) => s.rings[0].pills.length > 10))), "and adds nothing");
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})().catch((e) => { console.error(e); process.exit(1); });
