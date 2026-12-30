// The file steps in the editor (docs/steps.md): Save as a file (from text or the clipboard, its name and folder),
// Rename files (a pattern, find and replace, names from AI, undo) and Convert images (format, size, quality); their place in
// the step picker; Try it only says what they would do (N31); the builder's specs and risk tags. agent.js in Node, then the
// Settings page on its mock host (three sample pictures stand for the selected files).
// node tests/files-steps.test.js [out dir] 
const path = require("path");
const fs = require("fs");
const A = require(path.join(__dirname, "..", "settings", "agent.js"));
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const CAT = require(path.join(__dirname, "agent-eval.catalog.json"));
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// 1. The builder: a spec and a catalog entry each; each writes, so each has its risk tag
for (const t of ["savefile", "rename", "convert"]) ok(A.SPECS[t] && CAT.steps.some((s) => s.type === t), "a spec and a catalog entry for " + t);
ok(A.riskOf({ type: "savefile" }) === "Writes a file" && A.riskOf({ type: "rename" }) === "Renames files" && A.riskOf({ type: "convert" }) === "Writes files", "risk tags");
console.log(n + " unit checks passed");

// 2. The page
if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, flushSave } = require("./lib/wait");
const pill = (id, steps) => ({ id, label: id, slot: "", input: "none", hint: "", steps });
const SAVE = pill("p_save", [{ id: "s1", type: "savefile", text: "{selection}", name: "Note.txt", folder: "documents" }]);
const RENAME = pill("p_rename", [{ id: "s1", type: "rename", files: "{files}", pattern: "Trip {n}" }]);
const CONVERT = pill("p_convert", [{ id: "s1", type: "convert", files: "{files}" }]);
// one name for every file: a clash takes " (2)"; names from AI: one per file, one without an extension keeps the file's
const CLASH = pill("p_clash", [{ id: "s1", type: "rename", files: "{files}", pattern: "Trip" }]);
const AI_ONE = pill("p_ai_one", [{ id: "s1", type: "rename", files: "{files}", how: "ai", names: "Beach sunset" }]);
const AI_THREE = pill("p_ai_three", [{ id: "s1", type: "rename", files: "{files}", how: "ai", names: "Beach sunset\nDinner.png\nHarbour" }]);

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const settings = clone(DEFAULTS);
  settings.rings.find((r) => r.id === "text").pills.push(SAVE, RENAME, CONVERT, CLASH, AI_ONE, AI_THREE);
  const browser = await require("./lib/browser").launch(chromium, { fast: true });
  const errors = [];
  const p = await browser.newPage({ viewport: { width: 1360, height: 900 } });
  await p.clock.install();   // time flows as usual; skip() steps the mock host's replies at once
  p.on("pageerror", (e) => errors.push(e.message));
  p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
  await p.addInitScript((o) => { window.rondellMock = o; }, { settings, defaults: clone(DEFAULTS) });
  const saves = [];
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] save")) { const v = await m.args()[1].jsonValue().catch(() => undefined); if (v !== undefined) saves.push(v); } });
  const pillIn = (s, id) => s.rings.flatMap((x) => x.pills).find((x) => x.id === id);
  const saved = async (id, test) => pillIn(await poll(async () => { await flushSave(p); return saves.filter((x) => pillIn(x, id) && test(pillIn(x, id))).at(-1); }, { what: `a save of ${id}` }), id);
  const skip = (ms = 1000) => p.clock.runFor(ms);
  const open = async (id) => {
    await p.goto("about:blank");
    await p.goto("file://" + path.join(root, "settings", "index.html") + `#still=1&page=rings&ring=text&edit=${id}`);
    await p.waitForSelector(".pill-panel .step-sum");
  };
  const card = (i) => p.locator(".ed-steps > .steps > .step").nth(i);
  const pickStep = (i) => card(i).locator(".step-main").first().click();
  const texts = (sel) => p.$$eval(sel, (e) => e.map((x) => x.textContent.trim()));
  const labels = () => texts(".insp .field > label");
  const fieldDD = (label) => p.locator(`.insp .field:has(> label:text-is("${label}")) .dd`).first();
  const opts = () => p.$$eval(".popup .opt", (o) => o.map((x) => x.querySelector(".grow").textContent));
  const choose = async (label, opt) => { await fieldDD(label).click(); await p.click(`.popup .opt:has(.grow:text-is("${opt}"))`); };
  const sum = (i) => card(i).locator(":scope > .step-head .step-sum").textContent();
  const run = async () => {
    await p.click(".ed-steps > .steps > .step:last-child > .step-head > .st-go");
    await skip();
    await p.waitForFunction(() => [...document.querySelectorAll(".ed-steps .st-go")].every((b) => !b.disabled) && !!document.querySelector(".ed-steps .step[data-run]:not([data-run='busy'])"));
    await pickStep(0);
  };
  const lines = () => texts(".insp .try-trace .tt-t");
  const shot = async (name) => { await p.mouse.move(0, 0); await p.screenshot({ path: path.join(out, name) }); };

  // 3. The step picker: Files holds Read a file, Append to file and the three
  await open("p_save");
  await p.click(".ed-steps .add-step");
  const groups = await texts(".insp .step-pick .gh h3");
  const inFiles = await p.$$eval(".insp .step-pick .sh-grid", (gs, k) => [...gs[k].querySelectorAll(".sc-l")].map((x) => x.textContent), groups.indexOf("Files"));
  ok(inFiles.join("|") === "Read a file|Append to file|Save as a file|Rename files|Convert images", "Files: " + inFiles.join("|"));
  await p.keyboard.press("Escape");

  // 4. Save as a file: From, Text, Name, Folder; gives Saved file; Try it only says where; the clipboard needs no Text
  await open("p_save");
  await pickStep(0);
  ok((await p.textContent(".insp .ins-head b")) === "Save as a file" && (await texts(".insp .df-gives .gv-l")).join("|") === "Saved file", "Save as a file gives Saved file");
  ok((await labels()).join("|") === "From|Text|Name|Folder", "its fields: " + (await labels()).join("|"));
  ok((await sum(0)).includes("Note.txt") && (await sum(0)).includes("in Documents"), "its card: " + (await sum(0)));
  await fieldDD("Folder").click();
  ok((await opts()).join("|") === "Open in Explorer|Documents", "Folder: " + (await opts()).join("|"));
  await p.keyboard.press("Escape");
  await run();
  ok((await lines()).join("|") === "Would save Note.txt in Documents", "Try it: " + (await lines()).join("|"));
  await shot("files-steps-save.png");
  await choose("From", "Clipboard");
  const st = (await saved("p_save", (x) => x.steps[0].from === "clipboard")).steps[0];
  ok(!("text" in st) && !(await labels()).includes("Text"), "From the clipboard: no Text, and none saved");
  await choose("Folder", "Open in Explorer");
  ok(!("folder" in (await saved("p_save", (x) => !("folder" in x.steps[0]))).steps[0]) && (await sum(0)).includes("in Explorer"), "Explorer, the default, is left out");

  // 5. Rename files: by a pattern (Try it names the first pairs), find and replace, names from AI, undo
  await open("p_rename");
  await pickStep(0);
  ok((await p.textContent(".insp .ins-head b")) === "Rename files" && (await texts(".insp .df-gives .gv-l")).join("|") === "New names", "Rename files gives New names");
  ok((await labels()).join("|") === "What to do|Rename by|Files|Pattern|Start at", "pattern fields (Start at with {n}): " + (await labels()).join("|"));
  ok(await p.isVisible(".insp .field:has(> label:text-is('Start at')) .in-pick") && await p.isVisible(".insp .field:has(> label:text-is('Pattern')) .tpl, .insp .field:has(> label:text-is('Pattern')) [contenteditable]"),
    "Start at is a number field that takes data; Pattern takes references");
  await fieldDD("Rename by").click();
  ok((await opts()).join("|") === "Pattern|Find and replace|Names from AI", "Rename by: " + (await opts()).join("|"));
  await p.keyboard.press("Escape");
  await run();
  ok(/^Would rename 3 files: \S+ → Trip 1\.\w+, \S+ → Trip 2\.\w+, …$/.test((await lines()).join("|")), "Try it: " + (await lines()).join("|"));
  await p.fill(".insp .field:has(> label:text-is('Start at')) input", "10");
  ok((await saved("p_rename", (x) => x.steps[0].start === 10)).steps[0].start === 10, "Start at is saved as a number");
  await run();
  ok(/→ Trip 10\.\w+, \S+ → Trip 11\.\w+/.test((await lines()).join("|")), "{n} counts from Start at: " + (await lines()).join("|"));
  await shot("files-steps-rename.png");
  await choose("Rename by", "Find and replace");
  ok((await labels()).join("|") === "What to do|Rename by|Files|Find|Replace with" && await p.isVisible(".insp .more-b"), "find and replace: " + (await labels()).join("|"));
  const rs = (await saved("p_rename", (x) => x.steps[0].how === "replace")).steps[0];
  ok(!("pattern" in rs), "the pattern goes with its way");
  await choose("Rename by", "Names from AI");
  ok((await labels()).join("|") === "What to do|Rename by|Files|Names", "names from AI: " + (await labels()).join("|"));
  await choose("What to do", "Undo the last rename");
  ok((await labels()).join("|") === "What to do" && (await sum(0)).trim() === "Rename files · Undo", "undo: no other field: " + (await labels()).join("|") + " / " + (await sum(0)));
  const us = (await saved("p_rename", (x) => x.steps[0].action === "undo")).steps[0];
  ok(!["files", "how", "names", "pattern"].some((k) => k in us), "undo saves no rename fields: " + JSON.stringify(us));

  for (const [id, want] of [["p_clash", "Would rename 3 files: IMG_0412.jpg → Trip.jpg, IMG_0413.jpg → Trip (2).jpg, …"], ["p_ai_one", "Rename files: 1 name for 3 files"],
    ["p_ai_three", "Would rename 3 files: IMG_0412.jpg → Beach sunset.jpg, IMG_0413.jpg → Dinner.png, …"]]) {
    await open(id);
    await run();
    ok((await lines()).join("|") === want, id + " Try it: " + (await lines()).join("|"));
  }

  // 6. Convert images: Files, Format, Size; px or % by size, Quality only for JPG
  await open("p_convert");
  await pickStep(0);
  ok((await p.textContent(".insp .ins-head b")) === "Convert images" && (await texts(".insp .df-gives .gv-l")).join("|") === "Converted files", "Convert images gives Converted files");
  ok((await labels()).join("|") === "Files|Format|Size", "its fields: " + (await labels()).join("|"));
  await fieldDD("Size").click();
  ok((await opts()).join("|") === "Keep the size|Longest side|Percent|Same as a picture", "Size: " + (await opts()).join("|"));
  await p.keyboard.press("Escape");
  await choose("Format", "JPG");
  await choose("Size", "Longest side");
  ok((await labels()).join("|") === "Files|Format|Size|Longest side|Quality", "JPG, longest side: " + (await labels()).join("|"));
  await p.fill(".insp .field:has(> label:text-is('Longest side')) input", "1280");
  const cs = (await saved("p_convert", (x) => x.steps[0].px === 1280)).steps[0];
  ok(cs.format === "jpg" && cs.resize === "long" && !("quality" in cs), "saved: " + JSON.stringify(cs));
  ok((await sum(0)).includes("JPG, 1280 px"), "its card: " + (await sum(0)));
  await run();
  ok((await lines()).join("|") === "Would convert 3 pictures to JPG", "Try it: " + (await lines()).join("|"));
  await shot("files-steps-convert.png");
  await choose("Format", "PNG");
  ok(!(await labels()).includes("Quality"), "PNG: no Quality");

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})().catch((e) => { console.error("FAIL: " + (e.stack || e)); process.exit(1); });
