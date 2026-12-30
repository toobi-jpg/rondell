// The seven newer steps in the editor (docs/steps.md): Chat panel, Text, Set a value, the If's new sources
// and number tests, Window, Ask me (its yes / no lanes) and Read a file; Show it when's new sources; the auto icons; the
// recipes; the builder's specs, risk tags and mock replies. agent.js in Node, then the Settings page on its mock host.
// node tests/new-steps.test.js [out dir] 
const path = require("path");
const fs = require("fs");
const A = require(path.join(__dirname, "..", "settings", "agent.js"));
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const { withOldRings } = require("./lib/stock-rings");
const DEFAULTS = withOldRings(JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8")));
const CAT = require(path.join(__dirname, "agent-eval.catalog.json"));   // the page's own catalog
const clone = (o) => JSON.parse(JSON.stringify(o));
// the mock's app lists as the pickers show them: the open apps, then the installed ones that aren't open
// (Window's: the saved spotify.exe first, as no row's value is it; Run's: Store apps too)
const APPS_WIN = "Spotify,Google Chrome,Outlook,Spotify,Visual Studio Code,Type a name…";
const APPS_RUN = "Google Chrome,Outlook,Spotify,Terminal,Calculator,Notepad,Paint,Visual Studio Code,Browse…,Type a path…";
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// N33: what an Ask AI gives by its model (tests/fixtures/generate/gives.json, read by Rust too): agent.js's copy
for (const c of JSON.parse(fs.readFileSync(path.join(__dirname, "fixtures", "generate", "gives.json"), "utf8"))) {
  const got = A.aiMade({ type: "ai", model: "m" }, { makes: { m: { outs: c.outs } } });
  ok([...got.map((f) => f.key), "answer"].join() === c.gives.join() && got.every((f) => f.kind === f.key), `${c.model} gives ${c.gives}: ${JSON.stringify(got)}`);
}
ok(A.SPECS.savefile.fields.open.kind === "bool" && A.SPECS.savefile.fields.open.omitFalse, "Save as a file's open: only when asked for");
// 1. The builder: a spec for every new step, the If's sources and tests, risk tags, the mock's replies
for (const t of ["panel", "transform", "set", "window", "ask", "readfile"]) ok(A.SPECS[t] && CAT.steps.some((s) => s.type === t), "a spec and a catalog entry for " + t);
const sys = A.systemPrompt(CAT);
ok(/- if: .*source \(what it tests.*panel \(open, closed\), app \(is, is-not with apps\).*time \(weekday with days/.test(sys) && /test: contains\|.*\|above\|below\|at-least\|equals\|open\|closed\|is\|is-not\|exists\|missing\|weekday\|between/.test(sys),
  "the prompt names the If's sources and every test");
ok(/- transform: Text\. .*op: upper\|lower\|title\|sentence\|trim\|replace\|extract.*\|random\|.*\|calc; .*Gives: text \(text\)\./.test(sys) && /- ask: Input\..* Not in a lane\..*Gives: other modes: choice \(text\); mode type: text \(text\), number \(number\)\./.test(sys), "Text's ops and Input's gives, by name");
ok(/- window: Window\..*"open X or focus it" is one focus step/.test(sys) && /- set: .*Gives: value \(text\)/.test(sys) && /- readfile: .*Gives: text \(text\)/.test(sys), "Window, Set a value, Read a file");
ok(A.riskOf({ type: "window", action: "close" }) === "Closes windows" && A.riskOf({ type: "window", action: "focus", app: "spotify.exe" }) === "Runs a program" && A.riskOf({ type: "window", app: " spotify.exe " }) === "Runs a program", "a Window that closes: Closes windows; focusing an app may start it: Runs a program");
ok(!A.riskOf({ type: "window" }) && !A.riskOf({ type: "window", target: "front" }) && !A.riskOf({ type: "window", action: "focus", target: "front", app: "x.exe" }) && !A.riskOf({ type: "window", action: "focus", app: "  " }) && !A.riskOf({ type: "window", action: "minimize", app: "spotify.exe" }),
  "the window in front, no app, or minimize: no risk");
ok(A.riskOf({ type: "readfile", file: "todo.md" }) === "Reads a file" && !A.isSend("Reads a file"), "Read a file: Reads a file (it acts, it sends nothing)");
ok(["panel", "transform", "set", "ask", "if"].every((t) => !A.riskOf({ type: t, action: "close", name: "x", mode: "yesno", source: "panel", test: "open" })), "Chat panel, Text, Set a value, Ask me and If: no risk tag");
ok(A.needsFill({ type: "window", action: "focus", target: "app", app: "" }) && !A.needsFill({ type: "window", target: "front" }) && A.needsFill({ type: "ask", options: [" "] }) && !A.needsFill({ type: "ask", mode: "yesno" }),
  "an app's window with no app, Ask me with no choices: Fill in");
const mock = (text) => A.parseReply(A.mockReply({ message: text, system: A.systemParts(CAT), modelId: "haiku" }, CAT.models), CAT);
const kinds = (r) => r.pill.steps.map((s) => s.type + (s.action ? ":" + s.action : s.op ? ":" + s.op : s.mode ? ":" + s.mode : "")).join();
let r = mock("close the chat panel if it's open");
ok(r.ok && !A.needsRepair(r) && kinds(r) === "if,panel:close" && r.pill.steps[0].source === "panel" && r.pill.steps[0].test === "open" && r.pill.steps[0].noSteps[0].type === "stop", "mock: close the panel if it's open: " + kinds(r));
r = mock("last answer, closing it if open");
ok(r.ok && !A.needsRepair(r) && kinds(r) === "panel:toggle", "mock: last answer, closing it if open: the toggle");
r = mock("make the selection uppercase");
ok(r.ok && !A.needsRepair(r) && kinds(r) === "transform:upper,paste" && r.pill.steps[1].text === `{${r.pill.steps[0].id}.text}`, "mock: uppercase, then paste its text: " + JSON.stringify(r.pill.steps));
r = mock("open Spotify or focus it");
ok(r.ok && !A.needsRepair(r) && kinds(r) === "window:focus" && r.pill.steps[0].app === "spotify.exe" && A.risks(r.pill.steps, CAT).join() === "Runs a program", "mock: open Spotify or focus it: Runs a program");
r = mock("ask me which language, then translate");
ok(r.ok && !A.needsRepair(r) && kinds(r) === "ask,ai,paste" && /\{s1\.choice\}/.test(r.pill.steps[1].instruction) && r.pill.steps[0].options.length === 3, "mock: ask me which language, then translate with its choice");
r = mock("read my todo.md and summarize it");
ok(r.ok && !A.needsRepair(r) && kinds(r) === "readfile,ai" && r.pill.steps[1].panel === true && r.pill.steps[0].file === "todo.md" && r.pill.steps[1].message.includes("{s1.text}") && A.risks(r.pill.steps, CAT).join() === "Reads a file",
  "mock: read todo.md and summarize it (Reads a file)");
// references: an If's source names a field without braces; Ask me's lanes are lanes (ids, paths)
const parse = (steps) => A.parseReply(JSON.stringify({ action: "create", pill: { label: "X", steps } }), CAT);
r = parse([{ type: "if", source: "s2.confidence", test: "above", n: 80 }, { type: "screenshot", id: "s1" }, { type: "ai", id: "s2", model: "jev", input: "{s1.picture}", questions: [{ id: "", kind: "find", name: "Found spot", text: "{prompt}" }] }]);
ok(r.warnings.some((w) => /^\{s2\.confidence\} in If…: s2 isn't a step before it$/.test(w)), "an If's source pointing ahead is caught: " + r.warnings.join(" | "));
r = parse([{ type: "screenshot", id: "s1" }, { type: "ai", id: "s2", model: "jev", input: "{s1.picture}", questions: [{ id: "", kind: "find", name: "Found spot", text: "{prompt}" }] }, { type: "if", source: "s2.confidence", test: "above", n: 80 }]);
ok(r.ok && !A.needsRepair(r) && r.pill.steps[2].n === 80, "and one after its step is clean");
r = parse([{ type: "ask", mode: "yesno", id: "s1", yesSteps: [{ type: "transform", op: "upper", id: "s4" }], noSteps: [{ type: "copy", text: "{s4.text}" }] }]);
ok(r.ok && r.pill.steps[0].yesSteps.length === 1 && r.warnings.some((w) => /\{s4\.text\} in Copy to clipboard: s4 isn't a step before it/.test(w)), "Ask me's lanes are lanes: a yes lane isn't before its no lane");
ok(!A.schemaHolds([{ type: "ask", mode: "yesno", yesSteps: [{ type: "copy" }] }], CAT) && !A.schemaHolds([{ type: "if", yesSteps: [{ type: "panel", action: "close" }] }], CAT)
  && !A.schemaHolds([{ type: "if", noSteps: [{ type: "if", source: "app", test: "is", apps: ["excel.exe"] }] }], CAT) && A.schemaHolds([{ type: "if", yesSteps: [{ type: "copy" }, { type: "set", name: "a" }] }], CAT),
  "what the reply schema can't hold: Ask me's lanes, a top-only step or field in a lane");
ok(A.schemaFor(CAT, "google", { need: 2, steps: [[{ type: "ask", mode: "yesno", yesSteps: [{ type: "copy" }] }]] }).schema === "json" && A.schemaFor(CAT, "google", { need: 2, steps: [[{ type: "if", yesSteps: [{ type: "copy" }] }]] }).depth === 2,
  "such a pill in play goes as plain JSON; others keep the schema's two levels");
const g = A.buildSchema(CAT, "google", 2), top = g.properties.pill.properties.steps.items.anyOf, vt = (l, t) => l.find((x) => x.properties.type.enum[0] === t);
ok(!vt(top, "ask").properties.yesSteps && vt(top, "if").properties.yesSteps && vt(top, "if").properties.apps && !vt(vt(top, "if").properties.yesSteps.items.anyOf, "if").properties.apps, "the schema: no Ask me lanes; the If's apps only in the pill's own steps");
ok(JSON.stringify(A.showIfOf({ source: "panel", test: "open" })) === '{"source":"panel","test":"open"}' && A.showIfOf({ source: "app", test: "is", apps: ["Excel"] }).apps.join() === "excel.exe"
  && A.showIfOf({ source: "time", test: "weekday", days: ["Mon", "fri", "x"] }).days.join() === "mon,fri" && !A.showIfOf({ source: "file", test: "exists" }) && !A.showIfOf({ source: "time", test: "between", from: "8", to: "17:00" }),
  "the builder's Show it when: panel, app, time; never a file");
console.log(n + " unit checks passed");

// 2. The page
if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { until, poll, flushSave } = require("./lib/wait");
const PANEL = { id: "p_panel", label: "Panel", slot: "", input: "none", hint: "", steps: [{ type: "panel", action: "open" }] };
const SET = { id: "p_set", label: "Set", slot: "", input: "none", hint: "", steps: [{ type: "transform", op: "trim", text: "{selection}" }, { type: "set", name: "", value: "" }] };
const SYS = { id: "p_sys", label: "Sys", slot: "", input: "none", hint: "", steps: [{ type: "system", action: "awake", awake: "on" }] };
const WIN = { id: "p_win", label: "Win", slot: "", input: "none", hint: "", steps: [{ type: "window", action: "focus", target: "app", app: "spotify.exe" }] };
// a pill saved before the window was one value: a Copy reads {s1.title}
const WINUSE = { id: "p_winuse", label: "Win use", slot: "", input: "none", hint: "", steps: [{ id: "s1", type: "window", action: "focus", target: "front" }, { id: "s2", type: "copy", text: "{s1.title} in " },
  { id: "s3", type: "if", source: "selection", test: "contains", values: ["inbox"] }] };
const RUN = { id: "p_run", label: "Run", slot: "", input: "none", hint: "", steps: [{ type: "run", command: "", args: "" }] };
// on the File selected ring: a Run pill with its icon Auto wears its program's
const RUNRING = { id: "p_runring", label: "Report", slot: "bottom", input: "none", hint: "", steps: [{ type: "run", command: "C:\\Tools\\report.exe", args: "" }] };
const ASK = { id: "p_ask", label: "Ask", slot: "", input: "none", hint: "", steps: [{ type: "ask", options: [] }, { type: "copy", text: "" }] };
const ASKDATA = { id: "p_askdata", label: "Ask data", slot: "", input: "none", hint: "", steps: [{ id: "s1", type: "transform", op: "upper", text: "{selection}" }, { id: "s2", type: "ask", options: ["English", "Spanish"] }] };
const READ = { id: "p_read", label: "Read", slot: "", input: "none", hint: "", steps: [{ type: "readfile", file: "" }] };
const FIND = { id: "p_find", label: "Find", slot: "", input: "prompt", hint: "", steps: [{ type: "screenshot" }, { type: "jev", mode: "box" },
  { type: "if", source: "selection", test: "contains", values: [] }, { type: "box", x: "{s2.x}", y: "{s2.y}", width: "{s2.width}", height: "{s2.height}", units: "px" }] };
const IFS = { id: "p_ifs", label: "Ifs", slot: "", input: "none", hint: "", steps: [{ type: "if", source: "selection", test: "contains", values: ["x"] }] };
// Open last answer / Open History as an older file has them: loaded as Chat panel steps
const OLD_LAST = { id: "p_oldlast", label: "Old last", slot: "", input: "none", hint: "", steps: [{ id: "s1", type: "last" }] };
const OLD_HIST = { id: "p_oldhist", label: "Old history", slot: "", input: "none", hint: "", steps: [{ id: "s1", type: "history" }] };
const EMPTY = { id: "p_empty", label: "Empty", slot: "", input: "none", hint: "", steps: [{ type: "panel", action: "close" }] };
// a Set a value named in plain words, read by an If and a template; an If that already matches a pattern
const SETUSE = { id: "p_setuse", label: "Set use", slot: "", input: "none", hint: "", steps: [{ id: "s1", type: "set", name: "Email subject", value: "Invoice 12" },
  { id: "s2", type: "if", source: "selection", test: "contains", values: ["invoice"] }, { id: "s3", type: "copy", text: "" }] };
const IFPAT = { id: "p_ifpat", label: "If pattern", slot: "", input: "none", hint: "", steps: [{ id: "s1", type: "if", source: "selection", test: "regex", pattern: "i)invoice" }] };
// an If on how sure Jev was, saved when that was 0-1: its 0.8 loads as 80 (percent)
const JEVIF = { id: "p_jevif", label: "Jev if", slot: "", input: "none", hint: "", steps: [{ id: "s1", type: "jev", question: "Is it a scam?", sure: 0.8, yes: "show", no: "continue" },
  { id: "s2", type: "if", source: "s1.confidence", test: "above", n: 0.8 }, { id: "s3", type: "copy", text: "{s1.confidence}" }] };

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
  const errors = [];
  const settings = clone(DEFAULTS);
  settings.rings.find((x) => x.id === "text").pills.push(PANEL, SET, WIN, WINUSE, SYS, RUN, ASK, ASKDATA, READ, FIND, IFS, OLD_LAST, OLD_HIST, SETUSE, IFPAT, JEVIF);
  settings.rings.find((x) => x.id === "nothing").pills.push(EMPTY);
  settings.rings.find((x) => x.id === "files").pills.push(RUNRING);
  settings.providers.google = { keySource: "env", env: "GEMINI_API_KEY", key: "" };
  const p = await browser.newPage({ viewport: { width: 1360, height: 900 } });
  await p.clock.install();   // time flows as usual; skip() steps the mock host's replies at once
  p.on("pageerror", (e) => errors.push(e.message));
  p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
  await p.addInitScript((o) => { window.rondellMock = o; }, { settings, defaults: clone(DEFAULTS) });
  const saves = [];
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] save")) { const v = await m.args()[1].jsonValue().catch(() => undefined); if (v !== undefined) saves.push(v); } });
  const pillIn = (s, id) => s.rings.flatMap((x) => x.pills).find((x) => x.id === id);
  // the page saves an edit 400 ms after the change: flushSave saves it now, and the poll waits for the save's console line
  const saved = async (id, test) => {
    const s = await poll(async () => { await flushSave(p); return saves.filter((x) => pillIn(x, id) && test(pillIn(x, id))).at(-1); }, { what: `a save of ${id} with the change the check is about` });
    return pillIn(s, id);
  };
  // the mock host answers Try it after 500 ms and the builder after 600: the page's clock steps them at once
  const skip = (ms = 1000) => p.clock.runFor(ms);
  const open = async (id, ring = "text", w = 1360) => {
    await p.setViewportSize({ width: w, height: 900 });
    await p.goto("about:blank");
    await p.goto("file://" + path.join(root, "settings", "index.html") + `#still=1&page=rings&ring=${ring}&edit=${id}`);
    await p.waitForSelector(".pill-panel .step-sum");
  };
  const card = (i) => p.locator(".ed-steps > .steps > .step").nth(i);
  const pickStep = (i) => card(i).locator(".step-main").first().click();
  const texts = (sel) => p.$$eval(sel, (e) => e.map((x) => x.textContent.trim()));
  // what a step lacks: its warn marks' messages (one per field, several joined with ". ")
  const needs = () => p.$$eval(".insp .df-need:not([hidden])", (l) => l.flatMap((m) => document.getElementById(m.getAttribute("aria-describedby")).textContent.split(". ")));
  const opts = () => p.$$eval(".popup .opt", (o) => o.map((x) => x.querySelector(".grow").textContent));
  const secs = () => p.$$eval(".popup .dd-sec", (o) => o.map((x) => x.textContent).filter(Boolean));
  const fieldDD = (label) => p.locator(`.insp .field:has(> label:text-is("${label}")) .dd`).first();
  const choose = async (label, opt) => { await fieldDD(label).click(); await p.click(`.popup .opt:has(.grow:text-is("${opt}"))`); };
  // the card's line, then what its warning glyph says (the card shows no warning text)
  const sum = (i) => card(i).locator(":scope > .step-head .step-sum").evaluate((e) => e.textContent + (e.querySelector(".step-warn") ? " " + e.querySelector(".step-warn").getAttribute("aria-label") : ""));
  // Run on the last step (the whole pill; one that asks what you type gets `prompt` from Rondell's prompt bar); the card that was
  // open is opened again (Run opens the step it ran up to)
  const run = async (prompt = "") => {
    const was = await p.$$eval(".ed-steps .step", (c) => c.findIndex((x) => x.dataset.open === "true"));
    await p.evaluate((t) => { (window.rondellMock = window.rondellMock || {}).barText = t; }, prompt);
    await p.click(".ed-steps > .steps > .step:last-child > .step-head > .st-go");
    if (await p.evaluate(() => !!TRY.ask)) await skip(400);   // Rondell's prompt bar (the mock's) sends rondellMock.barText
    await skip();
    await p.waitForFunction(() => [...document.querySelectorAll(".ed-steps .st-go")].every((b) => !b.disabled) && !!document.querySelector(".ed-steps .step[data-run]:not([data-run='busy'])"));
    if (was >= 0 && (await p.locator(".ed-steps .step").nth(was).getAttribute("data-open")) !== "true") await p.locator(".ed-steps .step").nth(was).locator(".step-main").first().click();
  };
  const shot = async (name) => { await p.mouse.move(0, 0); await p.screenshot({ path: path.join(out, name) }); };

  // 3. The step picker: the new steps in their groups (Logic, Files are new)
  await open("p_panel");
  await p.click(".ed-steps .add-step");
  ok((await texts(".insp .step-pick .gh h3")).join("|") === "Ask|Logic|Screen|Text|Files|Open|Do", "groups: " + (await texts(".insp .step-pick .gh h3")).join("|"));
  const grid = async (i) => (await p.$$eval(".insp .step-pick .sh-grid", (gs, k) => [...gs[k].querySelectorAll(".sc-l")].map((x) => x.textContent), i));
  ok((await grid(0)).join() === "Ask AI,Show an answer,Check,Sort into,Rate,Find on screen" && (await grid(1)).join() === "If…,Stop,Set a value,Input" && (await grid(3)).join() === "Text,Paste text,Copy to clipboard,Show a message"
    && (await grid(4)).join() === "Read a file,Append to file,Save as a file,Rename files,Convert images" && (await grid(5)).includes("Chat panel") && (await grid(6)).slice(0, 2).join() === "Click,Window", "each new step in its group");
  ok(await p.$eval(".insp .step-pick .scard[data-k='ask'] .sc-main", (e) => !!e.querySelector("svg path") && e.title.length > 10), "a card has its glyph and says what it does as its tooltip");
  await shot("input-step-picker.png");
  await shot("new-steps-picker.png");
  await p.keyboard.press("Escape");

  // 4. Chat panel: one choice says what it does; Find a conversation takes words; it gives nothing
  await pickStep(0);
  ok((await p.textContent(".insp .ins-head b")) === "Chat panel" && (await p.textContent(".insp .ins-desc")).includes("chat panel") && await p.isHidden(".insp .df-gives"), "Chat panel: what it does, no Gives");
  await fieldDD("What to do").click();
  ok((await opts()).join("|") === "Show the last answer|Show the history|Find a conversation|Open or close|Close|Show text", "its choices: " + (await opts()).join("|"));
  await p.click(".popup .opt:has(.grow:text-is('Find a conversation'))");
  let pl = await saved("p_panel", (x) => x.steps[0].what === "words");
  ok(pl.steps[0].action === "open" && pl.steps[0].words === "" && (await texts(".insp .df-in .field > label")).join() === "Words", "Find a conversation: open, words; a Words field under Takes");
  ok((await sum(0)) === "Chat panel · “the selected text”", "its card: the words it looks for: " + (await sum(0)));
  await run();
  ok((await texts(".insp .try-trace .tt-t")).join() === "No conversation has those words", "Try it looks it up (the mock has none like the sample)");
  await shot("new-steps-panel.png");
  await choose("What to do", "Open or close");
  pl = await saved("p_panel", (x) => x.steps[0].action === "toggle");
  ok(!("what" in pl.steps[0]) && !("words" in pl.steps[0]) && (await sum(0)) === "Chat panel · Open or close", "Open or close: toggle, nothing else kept");
  await choose("What to do", "Show text");
  pl = await saved("p_panel", (x) => x.steps[0].action === "show");
  ok(pl.steps[0].text === "" && (await needs()).join() === "Needs text from an earlier action", "Show text: empty is the AI answer, and nothing gives one yet");

  // 5. Text and Set a value: Change case's steps, what Text gives, a name checked as the engine checks it, Keep between runs
  await open("p_set");
  await pickStep(0);
  ok((await p.textContent(".insp .ins-head b")) === "Text" && (await texts(".insp .df-gives .gv-l")).join() === "Changed text" && (await texts(".insp .df-in .field > label")).join() === "Text", "Text takes a text and gives one");
  await fieldDD("What to do").click();
  ok(!(await secs()).length && !(await p.$(".popup .dd-sec")) && (await opts()).slice(0, 4).join() === "Uppercase,Lowercase,Title case,Sentence case", "its changes: rows only, in their kinds' order: " + (await secs()));
  await p.click(".popup .opt:has(.grow:text-is('Find and replace'))");
  ok((await texts(".insp .df-in .field > label")).join("|") === "Text|Find|Replace with" && await p.isVisible(".insp .more-b"), "Find and replace: Find and Replace with under Takes, Match a pattern under More options");
  await p.click(".insp .more-b");
  await p.click(".insp .switch-row:has-text('Match a pattern') .switch");
  pl = await saved("p_set", (x) => x.steps[0].regex === true);
  ok(await p.isVisible(".insp .df-in .pat input.mono") && !/regex|PCRE|\$1/i.test(await p.getAttribute(".insp .switch-row:has-text('Match a pattern')", "title")), "a pattern finds instead (regex); its tooltip has no jargon");
  await choose("What to do", "Pull out");
  ok((await fieldDD("Pull out").textContent()) === "Links" && (await sum(0)) === "Text · Pull out", "Pull out: links by default");
  await fieldDD("Pull out").click();
  ok((await opts()).join() === "Links,Email addresses,Numbers", "Pull out lists no pattern: " + (await opts()));
  await p.keyboard.press("Escape");
  await p.click(".insp .switch-row:has-text('Match a pattern') .switch");
  pl = await saved("p_set", (x) => x.steps[0].what === "pattern");
  ok(await p.isHidden(".insp .field:has(> label:text-is('Pull out'))") && await p.isVisible(".insp .field:has(> label:text-is('Pattern')) .pat input") && (await sum(0)) === "Text · Pull out No pattern",
    "Pull out + Match a pattern: what matches, its Pattern under More options: " + (await sum(0)));
  await p.fill(".insp .field:has(> label:text-is('Pattern')) .pat input", "\\d+");
  pl = await saved("p_set", (x) => x.steps[0].pattern === "\\d+");
  ok((await sum(0)) === "Text · Pull out", "a pattern typed: Text · Pull out");
  await shot("patterns-text.png");
  await p.click(".insp .switch-row:has-text('Match a pattern') .switch");
  pl = await saved("p_set", (x) => !("what" in x.steps[0]));
  ok((await fieldDD("Pull out").textContent()) === "Links", "off: links again");
  await choose("What to do", "Uppercase");
  await run();
  ok((await p.textContent(".insp .df-gives .gv-v")).startsWith("THEIR GOING") && (await texts(".insp .try-trace .tt-t")).join().startsWith("Changed to: THEIR GOING"), "Try it changes it, and Gives shows it");
  await pickStep(1);
  ok((await p.textContent(".insp .ins-head b")) === "Set a value" && (await sum(1)) === "Set a value No name" && (await card(1).locator(".step-sum .step-warn").count()) === 1, "a Set a value with no name says so");
  await p.fill(".insp .field:has(> label:text-is('Name')) input", "???");
  ok((await p.$eval(".insp .field:has(> label:text-is('Name')) > label + .help.warn", (m) => m.title)) === "Use a letter or a digit in it" && await p.isVisible(".insp input.warn") && (await sum(1)) === "Set a value Not a name", "no letter or digit: no name");
  await p.fill(".insp .field:has(> label:text-is('Name')) input", "Email subject");
  ok(await p.isHidden(".insp .field:has(> label:text-is('Name')) > .help.warn") && (await texts(".insp .df-gives .gv-l")).join() === "Email subject", "plain words: fine; it gives its value by that name");
  await p.click(".insp .add-data");
  await p.click(".popup .opt:has(.grow:text-is('Changed text'))");   // Text (step 1)'s text
  await p.click(".insp .switch-row:has-text('Keep between runs') .switch");
  pl = await saved("p_set", (x) => x.steps[1].keep === true && x.steps[1].value === `{${x.steps[0].id}.text}`);
  ok(pl && pl.steps[1].name === "Email subject", "saved: the name as typed, the Text step's text, keep");
  ok((await sum(1)) === "Set a value · Email subject" && (await texts(".ed-steps .o-chip")).join("|").includes("Email subject"), "its card names it; its chip is named Email subject: " + (await texts(".ed-steps .o-chip")));
  await run();
  ok((await texts(".insp .try-trace .tt-t")).join() === "Set Email subject to: THEIR GOING TO THE MEETING TOMOROW, I THINK ITS AT 3 BUT NOT SURE (Try it doesn't keep it)", "Try it sets it, never keeps it: " + (await texts(".insp .try-trace .tt-t")));
  await shot("new-steps-set.png");
  await pickStep(0);
  await shot("new-steps-text.png");
  // Suggested next after a Text: Paste and Copy, taking its text
  await p.click(".ed-steps > .steps > .step:nth-child(2) > .flow-gap .gap-add");
  ok((await texts(".insp .step-pick .sh-grid:first-of-type .sc-l")).join() === "Paste text,Copy to clipboard", "after a Text: Paste, Copy");
  await p.click(".insp .step-pick .sh-grid:first-of-type .sc-main >> nth=0");
  pl = await saved("p_set", (x) => x.steps.length === 3);
  ok(pl.steps[1].type === "paste" && pl.steps[1].text === `{${pl.steps[0].id}.text}`, "the Paste takes the Text's text, not {result}");

  // 6. Window: what to do to which window; it gives the window (its app and title are parts, picked where used)
  await open("p_win");
  await pickStep(0);
  // the builder's exe name: named as Rondell's list names it (asked once for the card lines)
  await poll(async () => (await sum(0)) === "Window · Spotify", { what: "the card naming Spotify from Rondell's list: " + (await sum(0)) });
  ok((await texts(".insp .df-gives .gv-l")).join() === "Window" && (await fieldDD("App").textContent()) === "Spotify", "Window: its app by name; it gives one Window");
  ok((await p.$$eval(".insp .step-body > .field > label", (l) => l.map((x) => x.textContent)))[0] === "What to do" && (await texts(".insp .df-in .field > label")).join("|") === "Which window|App",
    "what to do leads the pane; which window and the app are under Takes: " + (await texts(".insp .df-in .field > label")).join("|"));
  await run();
  ok((await texts(".insp .try-trace .tt-t")).join() === "Would bring Spotify to the front" && (await p.textContent(".insp .df-gives .gv-v")) === "Spotify", "Try it never acts: Would bring Spotify to the front");
  await shot("new-steps-window.png");
  // App: the apps open now and the installed ones Window can find by exe (no Store apps), with a search; picked by name
  await fieldDD("App").click();
  await p.waitForSelector(".popup .opt:has(.grow:text-is('Visual Studio Code'))");
  ok(!(await p.$(".popup .dd-sec")) && (await opts()).join() === APPS_WIN
    && await p.isVisible(".popup .search input") && (await p.getAttribute(".popup .opt[aria-selected='true']", "title")) === "spotify.exe",
  "App's list, rows only: the open apps, then the installed ones not open (no Store app), Type a name…: " + (await opts()).join());
  ok(await p.$eval(".popup .dd-list .opt .pl-ico", (i) => i.src.startsWith("data:image/")), "an open app shows its icon");
  await shot("apps-pick-window-open.png");
  await p.fill(".popup .search input", "code");
  await p.keyboard.press("Enter");
  pl = await saved("p_win", (x) => /Code\.exe$/.test(x.steps[0].app));
  ok(pl.steps[0].app === "C:\\Users\\you\\AppData\\Local\\Programs\\Microsoft VS Code\\Code.exe" && (await sum(0)) === "Window · Visual Studio Code" && (await fieldDD("App").textContent()) === "Visual Studio Code",
    "an installed app: its exe's path saved, its name shown: " + (await sum(0)));
  await shot("apps-pick-window-picked.png");
  await fieldDD("App").click();
  await p.click(".popup .opt:has(.grow:text-is('Google Chrome')) >> nth=0");
  pl = await saved("p_win", (x) => /chrome\.exe$/.test(x.steps[0].app));
  ok(pl.steps[0].app === "chrome.exe" && (await sum(0)) === "Window · Google Chrome", "an open app: its exe's name where that starts it (no user folders)");
  // Type a name…: the field turns into a text box; leaving it shows the typed name in the picker again
  await fieldDD("App").click();
  await p.click(".popup .opt.foot:has-text('Type a name…')");
  ok((await p.evaluate(() => document.activeElement.matches(".insp .field input.mono"))) && (await p.inputValue(".insp .field:has(> label:text-is('App')) input")) === pl.steps[0].app, "Type a name…: a text box with the value, focused");
  await p.fill(".insp .field:has(> label:text-is('App')) input", "notepad.exe ");
  await p.keyboard.press("Enter");
  pl = await saved("p_win", (x) => x.steps[0].app === "notepad.exe");
  ok((await fieldDD("App").textContent()) === "notepad" && (await p.evaluate(() => document.activeElement.matches(".insp .dd"))) && (await sum(0)) === "Window · notepad", "a typed name: saved trimmed, shown by its exe's name");
  await choose("Which window", "The window in front");
  await choose("What to do", "Close");
  pl = await saved("p_win", (x) => x.steps[0].target === "front" && x.steps[0].action === "close");
  ok(pl && (await sum(0)) === "Window · Close in front" && await p.isHidden(".insp .field:has(> label:text-is('App'))"), "the window in front, closed: no App field");
  // Keep on top: on, off or switched (missing); Try it only says what it would do
  const lead = async () => (await p.$$eval(".insp .step-body > .field > label", (l) => l.map((x) => x.textContent))).join("|");
  await choose("What to do", "Keep on top");
  pl = await saved("p_win", (x) => x.steps[0].action === "top");
  ok(!("onTop" in pl.steps[0]) && (await lead()) === "What to do|On top" && (await fieldDD("On top").textContent()) === "Switch on or off" && (await sum(0)) === "Window · Switch on top",
    "Keep on top: switched unless set, its choice beside What to do: " + (await lead()) + " / " + (await sum(0)));
  await choose("On top", "Turn off");
  pl = await saved("p_win", (x) => x.steps[0].onTop === "off");
  await run();
  ok((await sum(0)) === "Window · Not on top" && (await texts(".insp .try-trace .tt-t")).join() === "Would stop keeping Outlook on top", "Keep on top, off: " + (await texts(".insp .try-trace .tt-t")).join());
  await shot("window-step-top.png");
  // Move to: a screen and a place; Custom adds its four sizes in % of the screen
  await choose("What to do", "Move to");
  pl = await saved("p_win", (x) => x.steps[0].action === "move");
  ok((await lead()) === "What to do|Screen|Place" && (await fieldDD("Screen").textContent()) === "Same screen" && (await fieldDD("Place").textContent()) === "Left half"
    && (await sum(0)) === "Window · Move to the left half", "Move to: same screen, left half unless set: " + (await lead()) + " / " + (await sum(0)));
  await choose("Screen", "2nd screen");
  await choose("Place", "Custom");
  pl = await saved("p_win", (x) => x.steps[0].place === "custom" && x.steps[0].screen === "2");
  ok((await lead()) === "What to do|Screen|Place|From left|From top|Width|Height" && (await p.inputValue(".insp .field:has(> label:text-is('Width')) input")) === "80",
    "Custom: from left, from top, width and height, 10 10 80 80 unless set: " + (await lead()));
  await p.fill(".insp .field:has(> label:text-is('Width')) input", "50");
  pl = await saved("p_win", (x) => x.steps[0].width === 50);
  await run();
  ok(pl && (await sum(0)) === "Window · Move to a custom place, 2nd screen" && (await texts(".insp .try-trace .tt-t")).join() === "Would move Outlook to a custom place on the 2nd screen",
    "Move to, custom, 2nd screen: " + (await sum(0)) + " / " + (await texts(".insp .try-trace .tt-t")).join());
  await shot("window-step-move.png");
  await choose("Place", "Right third");
  await run();
  ok((await texts(".insp .try-trace .tt-t")).join() === "Would move Outlook to the right third of the 2nd screen" && await p.isHidden(".insp .field:has(> label:text-is('Width'))"),
    "Move to, right third: " + (await texts(".insp .try-trace .tt-t")).join());
  // Next window: the app's next one; it gives that window
  await choose("What to do", "Next window");
  pl = await saved("p_win", (x) => x.steps[0].action === "next");
  await run();
  ok((await lead()) === "What to do" && (await sum(0)) === "Window · Next of the same app" && (await texts(".insp .try-trace .tt-t")).join() === "Would bring Outlook's next window to the front: Calendar - Outlook"
    && (await p.textContent(".insp .df-gives .gv-v")) === "Outlook · Calendar - Outlook", "Next window: " + (await sum(0)) + " / " + (await texts(".insp .try-trace .tt-t")).join());
  await shot("window-step-next.png");

  // 6b. System: Keep awake (until turned off, for a while, off; the screen too) and Theme; Try it only says what it would do
  await open("p_sys");
  await pickStep(0);
  ok((await lead()) === "What to do|How long" && (await fieldDD("How long").textContent()) === "Until turned off" && (await sum(0)) === "System · Keep awake"
    && (await texts(".insp .df-gives .gv-l")).join() === "Awake", "Keep awake: until turned off, it gives Awake: " + (await lead()) + " / " + (await sum(0)));
  await choose("How long", "For a while");
  await p.click(".insp .switch-row:has(.sw-text:text-is('Screen stays on')) .switch");
  pl = await saved("p_sys", (x) => x.steps[0].awake === "for" && x.steps[0].display === true);
  ok((await lead()) === "What to do|How long|Minutes" && (await p.inputValue(".insp .field:has(> label:text-is('Minutes')) input")) === "30", "For a while: 30 minutes unless set");
  await p.fill(".insp .field:has(> label:text-is('Minutes')) input", "45");
  pl = await saved("p_sys", (x) => x.steps[0].minutes === 45);
  await run();
  ok((await sum(0)) === "System · Keep awake for 45 min, screen on" && (await texts(".insp .try-trace .tt-t")).join() === "Would keep the PC and screen awake for 45 minutes"
    && (await p.textContent(".insp .df-gives .gv-v")) === "Yes", "for 45 minutes, screen on: " + (await sum(0)) + " / " + (await texts(".insp .try-trace .tt-t")).join());
  await shot("system-step-awake.png");
  await choose("How long", "Turn off");
  pl = await saved("p_sys", (x) => x.steps[0].awake === "off");
  ok((await lead()) === "What to do|How long" && !(await p.$(".insp .flags")) && (await sum(0)) === "System · Stop keeping awake", "Turn off: no minutes, no screen switch");
  await choose("What to do", "Theme");
  pl = await saved("p_sys", (x) => x.steps[0].action === "theme");
  ok((await lead()) === "What to do|Theme|Apply to" && (await fieldDD("Theme").textContent()) === "Switch light or dark" && (await sum(0)) === "System · Switch light or dark"
    && (await texts(".insp .df-gives .gv-l")).join() === "Theme", "Theme: switched unless set, apps and Windows, it gives Theme: " + (await lead()));
  await choose("Theme", "Dark");
  await choose("Apply to", "Apps only");
  pl = await saved("p_sys", (x) => x.steps[0].theme === "dark" && x.steps[0].appsOnly === true);
  await run();
  ok((await sum(0)) === "System · Dark mode, apps only" && (await texts(".insp .try-trace .tt-t")).join() === "Would switch apps to dark mode" && (await p.textContent(".insp .df-gives .gv-v")) === "Dark",
    "Dark, apps only: " + (await sum(0)) + " / " + (await texts(".insp .try-trace .tt-t")).join());
  await shot("system-step-theme.png");
  // Brightness: set to 70 % on all screens unless set; up or down by 10; a screen as Move to's, plus all and the mouse's
  await choose("What to do", "Brightness");
  pl = await saved("p_sys", (x) => x.steps[0].action === "brightness");
  ok((await lead()) === "What to do|Change|Level|Screen" && (await p.inputValue(".insp .field:has(> label:text-is('Level')) input")) === "70" && (await sum(0)) === "System · Brightness 70%"
    && (await texts(".insp .df-gives .gv-l")).join() === "Brightness", "Brightness: set to 70 % on all screens, it gives Brightness: " + (await lead()) + " / " + (await sum(0)));
  await fieldDD("Screen").click();
  ok((await opts()).join() === "All screens,Screen under the mouse,Main screen,2nd screen,3rd screen,4th screen", "its screens: " + (await opts()).join());
  await p.keyboard.press("Escape");
  await choose("Change", "Down by");
  await choose("Screen", "Main screen");
  pl = await saved("p_sys", (x) => x.steps[0].change === "down" && x.steps[0].screen === "main");
  ok((await lead()) === "What to do|Change|Amount|Screen" && (await p.inputValue(".insp .field:has(> label:text-is('Amount')) input")) === "10", "Down by: its own amount, 10");
  await p.fill(".insp .field:has(> label:text-is('Amount')) input", "25");
  pl = await saved("p_sys", (x) => x.steps[0].amount === 25);
  await run();
  ok((await sum(0)) === "System · Brightness down 25, main screen" && (await texts(".insp .try-trace .tt-t")).join() === "Would lower the brightness of the main screen by 25",
    "down by 25 on the main screen: " + (await sum(0)) + " / " + (await texts(".insp .try-trace .tt-t")).join());
  await choose("Change", "Set to");
  await run();
  ok((await texts(".insp .try-trace .tt-t")).join() === "Would set the brightness of the main screen to 70%" && (await p.textContent(".insp .df-gives .gv-v")).trim() === "70%",
    "set to 70 %: it gives the level: " + (await texts(".insp .try-trace .tt-t")).join() + " / " + (await p.textContent(".insp .df-gives .gv-v")));
  await shot("system-step-brightness.png");

  // 6c. Numbers from data: a number field takes a fixed number or a datum (the shared picker, then a chip, never a raw {…});
  // What I type there makes the pill ask for it (N28), and Try it reads its first number within the field's range
  await choose("What to do", "Keep awake");
  await choose("How long", "For a while");
  const minutes = ".insp .field:has(> label:text-is('Minutes'))";
  await p.click(`${minutes} .in-pick`);
  ok((await opts()).includes("What I type") && (await opts()).at(-1) === "Type a number", "the data picker: what you type among the data, Type a number last: " + (await opts()).join());
  await shot("value-from-data-picker.png");
  await p.click(".popup .opt:has(.grow:text-is('What I type'))");
  pl = await saved("p_sys", (x) => x.steps[0].minutes === "{prompt}");
  ok(pl.input === "prompt" && !(await p.$(`${minutes} input`)) && (await p.textContent(`${minutes} .in-ref .nm`)) === "What I type" && !(await p.textContent(".insp")).includes("{prompt}"),
    "Minutes from what you type: a chip, the pill asks for it, no raw reference");
  await run("20 min");
  ok((await texts(".insp .try-trace .tt-t")).join() === "Would keep the PC and screen awake for 20 minutes", "Try it reads 20 from “20 min”: " + (await texts(".insp .try-trace .tt-t")).join());
  await shot("value-from-data-chip.png");
  await run("9000");
  ok((await texts(".insp .try-trace .tt-t")).join() === "Would keep the PC and screen awake for 1440 minutes", "kept within the field's max");
  await run("twenty");
  ok((await texts(".insp .try-trace .tt-t")).join() === "System: no number for Minutes", "no number: the field is named, the pill stops");
  await p.click(`${minutes} .in-ref`);
  await p.click(".popup .opt:has(.grow:text-is('Type a number'))");
  pl = await saved("p_sys", (x) => x.steps[0].minutes === 30);
  ok((await p.inputValue(`${minutes} input`)) === "30", "Type a number: back to a number box with the default");

  // 6a. The window as one value: a saved {s1.title} still reads (a part), the pickers offer the window and its parts, an If tests the title
  await open("p_winuse");
  await pickStep(1);
  ok(!(await p.$(".ed-steps .step-warn, .insp .tpl-edit .token.warn")) && (await p.textContent(".insp .tpl-edit .token")).startsWith("Window · Title"), "an old {s1.title}: a valid token, Window · Title");
  await p.click(".insp .add-data");
  ok((await opts()).slice(0, 3).join() === "Window,Window · App,Window · Title", "+ Add data: the window, then its parts: " + (await opts()));
  await p.screenshot({ path: path.join(out, "window-value-picker.png") });
  await p.click(".popup .opt:has(.grow:text-is('Window · App'))");
  pl = await saved("p_winuse", (x) => x.steps[1].text.includes("{s1.app}"));
  ok(pl.steps[1].text === "{s1.title} in {s1.app}", "a part goes into the Copy as {s1.app}: " + pl.steps[1].text);
  await pickStep(2);
  await p.click(".insp .field:has(> label:text-is('If')) .dd.in-ref");
  ok((await opts()).slice(0, 3).join() === "Window,Window · App,Window · Title", "the If's picker: the window and its parts: " + (await opts()));
  await p.click(".popup .opt:has(.grow:text-is('Window · Title'))");
  pl = await saved("p_winuse", (x) => x.steps[2].source === "s1.title");
  ok(pl.steps[2].test === "contains" && (await sum(2)) === "If · Window · Title contains “inbox”", "the If tests the title as text: " + (await sum(2)));
  await run();
  const wl = await p.evaluate(() => TRY.res.trace.map((t) => t.text));
  ok(wl[1] === "Would copy: Inbox - Outlook in Outlook" && wl[2].startsWith("Yes, "), "Try it: the parts copied, the If on the title: " + wl.join(" | "));
  await pickStep(0);
  const gv = await p.$$eval(".insp .df-gives .gv-row", (r) => r.map((x) => x.querySelector(".gv-l").textContent + "=" + x.querySelector(".gv-v").textContent));
  ok(gv.join("|") === "Window=Outlook · Inbox - Outlook", "Gives: one Window row, its app and title: " + gv.join("|"));
  await shot("window-value-gives.png");
  // a new step's text never takes the window by itself: Window, then Ask an AI, still works on the selection
  await p.click(".ed-steps > .steps > .step:nth-child(2) > .flow-gap .gap-add");
  await p.click(".insp .step-pick .scard[data-k='ai'] .sc-main");
  pl = await saved("p_winuse", (x) => x.steps.length === 4);
  ok(pl.steps[1].type === "ai" && pl.steps[1].message === "{selection}", "an Ask an AI after a Window: the selection, not the window: " + pl.steps[1].message);

  // 6b. Run a program: the same picker, every installed app (a Store app runs as the Start menu's item), or a typed path
  await open("p_run");
  await pickStep(0);
  ok((await sum(0)) === "Run a program No program chosen" && (await fieldDD("Program or file").textContent()) === "Choose an app", "no program yet");
  // Rondell still listing the installed apps: the open ones come at once, the page asks again for the rest
  await p.evaluate(() => { window.rondellMock.programsPending = 1; });
  await fieldDD("Program or file").click();
  await p.waitForSelector(".popup .opt:has(.grow:text-is('Calculator'))");
  ok((await opts()).join() === APPS_RUN, "Run's list: Store apps too: " + (await opts()).join());
  await shot("apps-pick-run-open.png");
  await p.click(".popup .opt:has(.grow:text-is('Calculator'))");
  pl = await saved("p_run", (x) => !!x.steps[0].command);
  ok(pl.steps[0].command === "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App" && pl.steps[0].args === "" && (await sum(0)) === "Run a program · Calculator"
    && (await fieldDD("Program or file").textContent()) === "Calculator", "a Store app: the Start menu's item, shown by name");
  await shot("apps-pick-run-picked.png");
  // an open packaged app: its package's Start menu item, which starts it (its WindowsApps exe wouldn't)
  await fieldDD("Program or file").click();
  await p.click(".popup .opt:has(.grow:text-is('Terminal')) >> nth=0");
  pl = await saved("p_run", (x) => /Terminal/.test(x.steps[0].command));
  ok(pl.steps[0].command === "shell:AppsFolder\\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App" && (await sum(0)) === "Run a program · Terminal", "an open Store app: the Start menu's item");
  // an open program comes to the front unless New copy each time is on (missing = off, on saved as true, off gone)
  ok(!("newCopy" in pl.steps[0]) && (await p.locator(".insp .switch-row:has-text('New copy each time') .switch").getAttribute("aria-checked")) === "false", "New copy each time starts off");
  await p.click(".insp .switch-row:has-text('New copy each time') .switch");
  pl = await saved("p_run", (x) => x.steps[0].newCopy === true);
  await p.click(".insp .switch-row:has-text('New copy each time') .switch");
  pl = await saved("p_run", (x) => !("newCopy" in x.steps[0]));
  ok(await p.evaluate(() => normSteps([{ type: "run", newCopy: true }, { type: "run", newCopy: false }, { type: "run", newCopy: "yes" }, { type: "run" }]).map((s) => s.newCopy).join() === "true,,,"), "normSteps keeps newCopy only when true");
  await p.evaluate(() => { window.__posts = []; const post = host.post; host.post = (m) => { window.__posts.push(m); post(m); }; });
  const iconAsks = () => p.evaluate(() => window.__posts.filter((m) => m.op === "programIcon").map((m) => m.id));
  await p.evaluate(() => { window.rondellMock.programIcon = null; });   // Rondell finds no icon for the typed one
  await fieldDD("Program or file").click();
  await p.click(".popup .opt.foot:has-text('Type a path…')");
  await p.fill(".insp .field:has(> label:text-is('Program or file')) input", "C:\\Tools\\report");
  await p.keyboard.type(" tool.exe");
  ok(!(await iconAsks()).some((k) => k.startsWith("c:\\tools")), "no icon is asked for a path while it's typed: " + (await iconAsks()).join(" | "));
  await p.click(".insp .ins-head");   // leaving the text box shows the picker again
  pl = await saved("p_run", (x) => x.steps[0].command === "C:\\Tools\\report tool.exe");
  ok((await fieldDD("Program or file").textContent()) === "report tool" && (await sum(0)) === "Run a program · report tool", "a typed path: saved as typed, shown by its exe's name");
  await skip(200);
  ok((await iconAsks()).filter((k) => k.startsWith("c:\\tools")).join() === "c:\\tools\\report tool.exe", "committed: its icon is asked once, for the whole path: " + (await iconAsks()).join(" | "));
  // a miss isn't kept for good: asked again after a minute, not before
  await p.evaluate(() => { const g = pillById("p_run"); g.label = "Run "; changed(); });
  await skip(200);
  const missed = (await iconAsks()).filter((k) => k === "c:\\tools\\report tool.exe").length;
  await p.clock.runFor(61000);
  await p.evaluate(() => { const g = pillById("p_run"); g.label = "Run"; changed(); });
  await skip(200);
  ok(missed === 1 && (await iconAsks()).filter((k) => k === "c:\\tools\\report tool.exe").length === 2, "a miss: not asked again at once, again after a minute");
  await p.evaluate(() => { delete window.rondellMock.programIcon; });
  // Browse…: the Open dialog (Rondell's programBrowse) picks a program file, here a shortcut, saved as picked
  await fieldDD("Program or file").click();
  await p.click(".popup .opt.foot:has-text('Browse…')");
  pl = await saved("p_run", (x) => /\.lnk$/.test(x.steps[0].command));
  ok(pl.steps[0].command === "C:\\Users\\you\\Desktop\\Report tool.lnk" && (await fieldDD("Program or file").textContent()) === "Report tool" && (await sum(0)) === "Run a program · Report tool"
    && (await p.evaluate(() => window.__posts.some((m) => m.op === "programBrowse"))), "Browse…: the picked file, saved as it is: " + pl.steps[0].command);
  // its icon Auto: the pill wears its program's own icon (Rondell's programIcon), asked once per program
  await p.waitForSelector(".ed-pill img.uicon");
  const asked = await p.evaluate(() => window.__posts.filter((m) => m.op === "programIcon").map((m) => m.id));
  ok((await p.getAttribute(".ed-pill img.uicon", "src")).startsWith("data:image/svg+xml") && asked.filter((k) => k === "c:\\users\\you\\desktop\\report tool.lnk").length === 1,
    "an Auto-icon Run pill wears its program's icon in the editor's pill, asked once: " + asked.join(" | "));
  await shot("run-browse-pane.png");
  // cancelled: nothing changes; a chosen icon wins over the program's
  await p.evaluate(() => { window.rondellMock.programPick = null; });
  await fieldDD("Program or file").click();
  await p.click(".popup .opt.foot:has-text('Browse…')");
  await skip(200);
  ok((await fieldDD("Program or file").textContent()) === "Report tool", "a cancelled Browse… keeps the program");
  // installed rows wear their program's own icon, asked only for the rows scrolled into view (a list holds hundreds)
  await p.evaluate(() => { window.rondellMock.programsMore = 30; window.__posts = []; });
  await fieldDD("Program or file").click();
  await p.waitForSelector(".popup .opt:has(.grow:text-is('Tool 30'))");
  const rowIco = (name) => p.$eval(`.popup .opt:has(.grow:text-is('${name}')) .opt-ico`, (e) => (e.querySelector("img.pl-ico") ? "img" : e.querySelector("svg") ? "svg" : ""));
  ok((await rowIco("Calculator")) === "img" && (await rowIco("Tool 1")) === "svg", "an installed row seen before wears its icon at once; one below the fold its glyph");
  await p.$eval(".popup .opt:has(.grow:text-is('Tool 1'))", (e) => e.scrollIntoView({ block: "end" }));
  await p.waitForFunction(() => window.__posts.some((m) => m.op === "programIcon" && m.id === "tool1.exe"));
  await skip(200);
  ok((await rowIco("Tool 1")) === "img" && (await rowIco("Tool 30")) === "svg", "a row scrolled into view: its icon is asked and drawn; one never scrolled to keeps the glyph");
  ok(!(await iconAsks()).includes("tool30.exe") && !(await iconAsks()).includes("tool20.exe"), "rows never scrolled into view ask for no icon: " + (await iconAsks()).join(" | "));
  // a fast scroll with Rondell answering late: at most 3 lookups out at once, the rest come as replies free a slot
  await p.evaluate(() => {
    window.rondellMock.programIconDelay = 20000;   // (longer than the scroll takes on a busy PC: no reply comes during it)
    window.__out = 0; window.__outMax = 0;
    const post = host.post, got = window.gotProgramIcon;
    host.post = (m) => { if (m.op === "programIcon") window.__outMax = Math.max(window.__outMax, ++window.__out); post(m); };
    window.gotProgramIcon = (m) => { window.__out--; got(m); };
  });
  // the rows reach the observer only at a real frame, which a busy PC draws late: a stop left before it would skip its rows,
  // and the search below would be the first to show them
  const rowsSeen = () => until(p, () => {
    const l = document.querySelector(".popup .dd-list").getBoundingClientRect();
    return ![...progSeenOn].some((g) => { const b = g.getBoundingClientRect(); return b.height && b.bottom > l.top + 1 && b.top < l.bottom - 1; });
  }, null, { what: "the rows in view to be seen" });
  for (let y = 0; y <= 1200; y += 120) {
    await p.$eval(".popup .dd-list", (e, y) => { e.scrollTop = y; }, y);
    await rowsSeen();
  }
  await p.$eval(".popup .dd-list", (e) => { e.scrollTop = e.scrollHeight; });
  await rowsSeen();
  await p.waitForFunction(() => window.__out === 3);
  ok((await p.evaluate(() => window.__out)) === 3 && !(await iconAsks()).includes("tool30.exe"), "Rondell slow: 3 lookups out, the rest wait their turn");
  // step the replies until the last of the queue has come
  await p.evaluate(() => { window.rondellMock.programIconDelay = 1000; });
  await skip(20000);
  await poll(async () => { await skip(1100); return p.evaluate(() => window.__out === 0); }, { what: "every row's icon" });
  ok((await rowIco("Tool 30")) === "img" && (await iconAsks()).filter((k) => k === "tool30.exe").length === 1 && (await p.evaluate(() => window.__outMax)) === 3,
    "scrolled into view: asked once, then drawn; never more than 3 out: " + (await p.evaluate(() => window.__outMax)));
  await p.evaluate(() => { delete window.rondellMock.programIconDelay; });
  await shot("apps-pick-run-icons.png");
  const before = (await iconAsks()).length;
  await p.keyboard.type("tool 30");
  await p.waitForSelector(".popup .opt:has(.grow:text-is('Tool 30')) img.pl-ico");
  await skip(200);
  ok((await opts()).join() === "Tool 30,Browse…,Type a path…" && (await iconAsks()).length === before, "a search redraws the rows with their cached icons, nothing asked again");
  await p.keyboard.press("Escape");
  await p.evaluate(() => { delete window.rondellMock.programsMore; });
  ok((await p.evaluate(() => autoProgram({ icon: 'star', steps: [{ type: 'run', command: 'x.exe' }] }))) === ""
    && (await p.evaluate(() => autoProgram({ icon: 'app-window', steps: [{ type: 'run', command: 'x.exe' }] }))) === "x.exe"
    && (await p.evaluate(() => autoProgram({ steps: [{ type: 'if', yesSteps: [{ type: 'run', command: ' spotify.exe ' }] }, { type: 'copy' }] }))) === "spotify.exe"
    && (await p.evaluate(() => [[{ type: 'copy' }, { type: 'run', command: 'x.exe' }], [{ type: 'run', command: 'x.exe' }, { type: 'ai', model: 'haiku' }], [{ type: 'window', app: 'x.exe' }]].every((steps) => autoProgram({ steps }) === ""))),
    "autoProgram: Auto only, the Run step's icon first (rings.rs auto_program's cases)");
  // on the ring: the Rings page's pill wears it too
  await p.goto("about:blank");
  await p.goto("file://" + path.join(root, "settings", "index.html") + "#still=1&page=rings&ring=files");
  await p.waitForSelector(".ring-stage .rpill[data-id='p_runring'] img.uicon");
  await shot("run-browse-ring.png");
  // the Add pill shelf's library card: a Run pill on Auto wears its program's icon; with none found, its glyph
  const LIB = { pills: [{ id: "p_lib", label: "Photocraft", icon: "app-window", steps: [{ type: "run", command: "photocraft.exe" }] }], rings: [] };
  for (const [icon, want] of [[undefined, "img"], [null, "svg"]]) {
    const pg = await browser.newPage({ viewport: { width: 1360, height: 900 } });
    pg.on("pageerror", (e) => errors.push(e.message));
    const mock = { settings: { ...clone(settings), library: LIB }, defaults: clone(DEFAULTS) };
    if (icon === null) mock.programIcon = null;
    await pg.clock.install();
    await pg.addInitScript((o) => { window.rondellMock = o; }, mock);
    await pg.goto("file://" + path.join(root, "settings", "index.html") + "#still=1&page=rings&ring=text");
    await pg.waitForSelector(".pane-tabs");
    if (!(await pg.$(".search"))) await pg.click(".pane-tabs .seg-b:has-text('Add pill')");
    const LC = ".scard[data-k='lib-pill'] .sc-main";
    await pg.waitForSelector(LC);
    await pg.clock.runFor(500);   // the mock's programIcon reply (40 ms) has come and been drawn
    const glyph = await pg.$eval(LC, (e) => [!!e.querySelector("img.uicon"), (e.querySelector("img.uicon") || {}).src || "", !!e.querySelector("svg")]);
    ok(want === "img" ? glyph[0] && glyph[1].startsWith("data:image/svg+xml") : !glyph[0] && glyph[2],
      want === "img" ? "a library card's Run pill wears its program's icon: " + glyph : "a library card whose program has no icon keeps its svg glyph: " + glyph);
    await pg.close();
  }

  // 7. Ask me: a list of choices, Try it takes the first; Yes or no has lanes like an If, and Copy takes Your choice
  await open("p_ask");
  await pickStep(0);
  ok((await sum(0)) === "Input No choices" && (await texts(".insp .jv-mode .seg-b")).join() === "Pick one,Yes or no,Type it", "Input: Pick one, Yes or no or Type it; no choices yet");
  // a row per choice: Enter adds the next and focuses it, Backspace in an empty one removes it; empty rows aren't choices
  const choiceEds = ".insp .ask-list .tpl-edit";
  ok((await p.locator(choiceEds).count()) === 1 && (await p.getAttribute(choiceEds, "aria-label")) === "Choice 1", "one empty choice row to type in");
  await p.click(choiceEds);
  await p.keyboard.type("English");
  await p.keyboard.press("Enter");
  ok((await p.locator(choiceEds).count()) === 2 && (await p.evaluate(() => document.activeElement.getAttribute("aria-label"))) === "Choice 2", "Enter adds the next row and focuses it");
  await p.keyboard.type("Spanish");
  await p.keyboard.press("Enter");
  await p.keyboard.press("Backspace");
  ok((await p.locator(choiceEds).count()) === 2 && (await p.evaluate(() => document.activeElement.getAttribute("aria-label"))) === "Choice 2", "Backspace in an empty row removes it, focus on the one before");
  await p.click(".insp .ask-choices > .btn:has-text('Add a choice')");
  ok((await p.locator(choiceEds).count()) === 3 && (await p.evaluate(() => document.activeElement.getAttribute("aria-label"))) === "Choice 3", "Add a choice: a new focused row");
  pl = await saved("p_ask", (x) => (x.steps[0].options || []).length === 2);
  ok(pl.steps[0].options.join() === "English,Spanish" && (await sum(0)) === "Input · “English, Spanish”", "the choices, no empty one: " + (await sum(0)));
  await p.keyboard.type("French");
  pl = await saved("p_ask", (x) => (x.steps[0].options || []).length === 3);
  await p.click(".insp .ask-row:nth-child(3) .icon-btn[aria-label='Remove choice 3']");
  pl = await saved("p_ask", (x) => (x.steps[0].options || []).length === 2);
  ok(pl.steps[0].options.join() === "English,Spanish" && (await p.locator(choiceEds).count()) === 2 && (await p.evaluate(() => document.activeElement.getAttribute("aria-label"))) === "Choice 2",
    "Remove takes the row out, focus on the one before");
  await pickStep(1);
  await p.click(".insp .add-data");
  ok((await opts())[0] === "Your choice", "Copy can take Ask me's choice");
  await p.click(".popup .opt:has(.grow:text-is('Your choice'))");
  await run();
  ok((await card(0).locator(".st-run").textContent()) === "Took English" && (await texts(".ed-steps .o-chip")).join() === "Your choiceEnglish", "Try it took the first: the card says so, its chip has it");
  await pickStep(0);
  await p.click(".insp .jv-mode .seg-b:has-text('Yes or no')");
  pl = await saved("p_ask", (x) => x.steps[0].mode === "yesno");
  ok(!("yes" in pl.steps[0]) && !("no" in pl.steps[0]) && pl.steps[0].options.length === 2 && !(await p.$(".insp .jv-outs")), "Yes or no: no outcomes, only lanes (the choices stay for a way back)");
  ok((await texts(".ed-steps > .steps > .step:nth-child(1) > .lanes .lane-l")).join() === "Yes,No", "two lanes under its card");
  await p.click(".ed-steps > .steps > .step:nth-child(1) > .lanes .lane[data-side='yes'] .lane-add");
  await p.click(".insp .step-pick .sc-main:has-text('Show a message')");
  await p.click(".ed-steps > .steps > .step:nth-child(1) > .lanes .lane[data-side='no'] .lane-add");
  await p.click(".insp .step-pick .sc-main:has-text('Chat panel')");
  pl = await saved("p_ask", (x) => (x.steps[0].yesSteps || []).length === 1 && (x.steps[0].noSteps || []).length === 1);
  ok(pl.steps[0].yesSteps[0].type === "notify" && pl.steps[0].noSteps[0].type === "panel" && pl.steps[0].noSteps[0].id && pl.steps[0].yesSteps[0].id, "a step in each lane, with ids");
  await pickStep(0);
  ok((await sum(0)) === "Input · Yes or no", "its card: Yes or no: " + (await sum(0)));
  ok((await p.$$(".ed-steps > .steps > .step:nth-child(1) > .lanes > .lane > .lane-tail")).length === 2 && !!(await p.$(".ed-steps > .steps > .step:nth-child(1) > .lane-join")), "its lanes flow back into the line at a dot");
  await run();
  ok((await card(0).locator(":scope > .step-head .st-run").textContent()) === "Took Yes" && (await p.getAttribute(".ed-steps .lane[data-side='no'] .step", "data-run")) === "skip", "Try it takes Yes: the yes lane runs, the no lane is skipped");
  await shot("new-steps-ask.png");
  // Type it: the prompt bar opens mid-run with its question; it gives Text and Number. Try it doesn't ask
  await p.click(".insp .jv-mode .seg-b:has-text('Type it')");
  pl = await saved("p_ask", (x) => x.steps[0].mode === "type");
  ok((await lead()) === "Mode|Question" && (await texts(".insp .df-gives .gv-l")).join() === "Your text" && (await sum(0)) === "Input · Type it", "Type it: a question, gives Your text (its Number is a part, picked where used): " + (await lead()) + " / " + (await texts(".insp .df-gives .gv-l")).join());
  await p.click(".insp .field:has(> label:text-is('Question')) .tpl-edit");
  await p.keyboard.type("How many minutes?");
  pl = await saved("p_ask", (x) => x.steps[0].question === "How many minutes?");
  await run();
  ok((await sum(0)) === "Input · “How many minutes?”" && (await texts(".insp .try-trace .tt-t")).join() === "Would ask “How many minutes?” (Try it doesn't ask)",
    "its card and Try it: " + (await sum(0)) + " / " + (await card(0).locator(":scope > .step-head .st-run").textContent()));
  await shot("input-step-type.png");
  // Listen right away (Type it only): saved as listen: true, gone when off
  const listen = ".insp .switch-row:has(.sw-text:text-is('Listen right away')) .switch";
  ok((await p.getAttribute(listen, "aria-checked")) === "false" && !("listen" in pl.steps[0]), "Type it: Listen right away, off");
  await p.click(listen);
  pl = await saved("p_ask", (x) => x.steps[0].listen === true);
  ok(pl.steps[0].listen === true, "Listen right away saves listen: true");
  await p.evaluate(() => { const d = document.createElement("div"); d.id = "shotLabel"; d.textContent = "Input · Type it · Listen right away"; d.style.cssText = "position:fixed;left:12px;bottom:12px;z-index:99999;padding:4px 10px;border-radius:6px;background:#000c;color:#fff;font:600 13px sans-serif"; document.body.append(d); });
  await shot("voice-input-step.png");
  await p.evaluate(() => document.getElementById("shotLabel").remove());
  await p.click(listen);
  pl = await saved("p_ask", (x) => !("listen" in x.steps[0]));
  await p.click(".insp .jv-mode .seg-b:has-text('Yes or no')");
  pl = await saved("p_ask", (x) => x.steps[0].mode === "yesno");
  ok(!(await p.locator(listen).count()), "Yes or no: no Listen right away");
  await p.click(".insp .jv-mode .seg-b:has-text('Pick one')");
  pl = await saved("p_ask", (x) => !("mode" in x.steps[0]));
  ok(!(await p.locator(listen).count()), "Pick one: no Listen right away");

  // a choice takes data: + Add data in its row puts the datum in as {sN.key}
  await open("p_askdata");
  await pickStep(1);
  await p.click(".insp .ask-choices > .btn");
  await p.click(".insp .ask-row:nth-child(3) .add-data");
  await p.click(".popup .opt:has(.grow:text-is('Changed text'))");
  pl = await saved("p_askdata", (x) => (x.steps[1].options || []).length === 3);
  ok(pl.steps[1].options[2] === "{s1.text}" && (await p.locator(".insp .ask-row:nth-child(3) .token").count()) === 1, "a data choice saved as {s1.text}, shown as a token: " + pl.steps[1].options[2]);
  await p.click(".insp .ins-head");
  await shot("ask-choices.png");

  // 8. Read a file: its file, its text for the steps after it; Suggested next reads it
  await open("p_read");
  await pickStep(0);
  ok((await sum(0)) === "Read a file No file chosen" && (await texts(".insp .df-gives .gv-l")).join() === "File text", "Read a file: no file yet; it gives File text");
  await p.fill(".insp .field:has(> label:text-is('File')) .tpl-edit", "todo.md");
  await saved("p_read", (x) => x.steps[0].file === "todo.md");
  await run();
  ok(/^Read todo\.md \(\d+ characters\)$/.test((await texts(".insp .try-trace .tt-t")).join()) && (await p.textContent(".insp .df-gives .gv-v")).startsWith("- Buy milk"), "Try it reads it");
  await shot("new-steps-readfile.png");
  await p.click(".ed-steps .add-step");
  ok((await texts(".insp .step-pick .sh-grid:first-of-type .sc-l")).join() === "Ask AI,Copy to clipboard", "after Read a file: Ask AI, Copy");
  await p.click(".insp .step-pick .sh-grid:first-of-type .sc-main >> nth=0");
  pl = await saved("p_read", (x) => x.steps.length === 2);
  ok(pl.steps[1].type === "ai" && pl.steps[1].message === `{${pl.steps[0].id}.text}`, "the AI step works on the file's text");

  // 9. If on a step's field: Find on screen · Confidence (a whole percent) is above 80; the picker's groups; the badge isn't cut
  await open("p_find");
  await pickStep(2);
  await p.click(".insp .field:has(> label:text-is('If')) .dd.in-ref");
  ok(!(await secs()).length, "the If's picker: rows only, no headers: " + (await secs()).join("|"));
  const all = await opts();
  ok(all.slice(0, 10).join() === "Centre X,Centre Y,Left,Top,Right,Bottom,Width,Height".split(",").map((x) => "Found spot · " + x).concat("Found spot · Found", "Found spot · Confidence").join()
    && !all.includes("Screenshot · Picture") && !all.includes("Found spot"), "Find on screen's fields: the spot's parts, Found, Confidence; no picture, no whole spot: " + all.slice(0, 10));
  ok(all.slice(-11).join() === "Selected text,What I type,Clipboard,Today's date,Selected files,Chat panel,App in front,Site,Window title,A file,Day and time" && !all.includes("Unique ID"), "From you (no time, app or ID: they're on this PC; no link without a link rule), then On this PC: " + all.slice(-11));
  await p.$eval(".popup .dd-list", (e) => { e.scrollTop = e.scrollHeight; });   // the end: From you and On this PC
  await shot("new-steps-if-picker.png");
  await p.click(".popup .opt:has(.grow:text-is('Found spot · Confidence'))");
  await choose("Test", "is above");
  await p.fill(".insp .if-val input[aria-label='Percent']", "80,5");   // a decimal comma reads as a point
  pl = await saved("p_find", (x) => x.steps[2].n === 80.5);
  ok(pl.steps[2].source === "s2.confidence" && pl.steps[2].test === "above", "saved: source s2.confidence, above 80.5");
  ok((await sum(2)) === "If · Found spot · Confidence is above 80.5%" && (await card(2).locator(".step-sum .step-warn").count()) === 0, "nothing to choose: its condition, no data token on the card: " + (await sum(2)));
  ok((await p.textContent(".insp .field:has(> label:text-is('If')) .dd.in-ref .dd-label")) === "Found spot · Confidence", "the If's chip names it");
  await run("sign in button");
  ok((await card(2).locator(".st-run").textContent()) === "Yes" && (await card(3).getAttribute("data-run")) === "ok", "85 is above 80.5: Yes, and the box is drawn");
  const badge = await card(1).locator(".st-run > span:not(.i)").evaluate((e) => ({ t: e.textContent, cut: e.scrollWidth > e.clientWidth }));
  ok(badge.t === "Found · Confidence 85%" && !badge.cut, "Find on screen's badge isn't cut: " + JSON.stringify(badge));
  await pickStep(2);
  await shot("new-steps-if-number.png");

  // 9b. Certainty as a percent: Ask Jev gives Confidence as a whole percent; an If on it reads and saves one; a saved 0-1
  // threshold loads ×100
  await open("p_jevif");
  ok((await p.evaluate(() => pillById("p_jevif").steps[1].n)) === 80, "a saved 0.8 on Jev's confidence loads as 80");
  const mig = await p.evaluate(() => {
    const steps = [{ type: "find", id: "s1" }, { type: "if", source: "s1.confidence", test: "above", n: 0.8 }, { type: "if", source: "{confidence}", test: "below", n: 0.5 }];
    migratePercents(steps);
    const by = [steps[1].n, steps[2].n];
    migratePercents(steps, (s) => !!s && findQ(s));
    return [...by, steps[1].n, steps[2].n].join();
  });
  ok(mig === "0.8,50,80,50", "Find on screen's confidence waits for its own predicate; the old {confidence} is Jev's check's: " + mig);
  await pickStep(0);
  ok((await texts(".insp .df-gives .gv-l")).join() === "Is it a,Is it a · Confidence" && (await p.$$(".insp .df-gives .gv-k")).length === 0, "Ask Jev's check (Ask AI now) gives its answer and Confidence, no kind words: " + (await texts(".insp .df-gives .gv-l")));
  await run();
  ok((await texts(".insp .df-gives .gv-v")).join() === "Yes,91%", "after a run: Confidence 91%: " + (await texts(".insp .df-gives .gv-v")));
  ok((await texts(".insp .try-trace .tt-t")).join() === "Yes, Jev is 91% sure, so the pill went on", "its Last run line");
  await shot("percent-jev-gives.png");
  await pickStep(1);
  const pctIn = ".insp .if-val input[aria-label='Percent']";
  ok((await p.inputValue(pctIn)) === "80" && (await p.textContent(".insp .if-val .if-pct-s")) === "%", "the If's threshold is a percent, % right after it");
  const ifChip = ".insp .field:has(> label:text-is('If')) .dd.in-ref";
  ok((await sum(1)) === "If · Is it a · Confidence is above 80%" && (await p.textContent(ifChip + " .dd-label")) === "Is it a · Confidence" && (await p.textContent(ifChip + " .val")) === "91%", "its card reads Confidence above 80%, its chip Confidence 91%: " + (await sum(1)));
  ok((await card(1).locator(".st-run").textContent()) === "Yes" && (await texts(".insp .try-trace .tt-t")).join() === "Yes, the confidence was above 80%, so the pill went on", "91 is above 80: Yes");
  await p.click(ifChip);
  ok((await opts()).includes("Is it a · Confidence") && !(await opts()).some((o) => /How sure|Jev’s confidence/.test(o)), "the data picker names it Confidence: " + (await opts()));
  await p.keyboard.press("Escape");
  // Last run is from before a change: the If's threshold changed since it ran says so and dims (its card's status too)
  const stale = () => p.evaluate(() => ({ hint: [...document.querySelectorAll(".insp .ins-run > p.hint")].map((e) => e.textContent).join(), dim: getComputedStyle(document.querySelector(".insp .try-trace")).opacity,
    cards: [...document.querySelectorAll(".ed-steps > .steps > .step")].map((c) => (c.classList.contains("stale") ? getComputedStyle(c.querySelector(".st-run")).opacity : "-")).join() }));
  ok(JSON.stringify(await stale()) === JSON.stringify({ hint: "", dim: "1", cards: "-,-,-" }), "just run: nothing from before: " + JSON.stringify(await stale()));
  await p.fill(pctIn, "95");
  pl = await saved("p_jevif", (x) => x.steps[1].n === 95);
  ok(pl.steps[1].source === "s1.confidence" && (await sum(1)) === "If · Is it a · Confidence is above 95%", "saved as typed: 95");
  ok(JSON.stringify(await stale()) === JSON.stringify({ hint: "From before your last change", dim: "0.6", cards: "-,0.6,-" }), "changed since: its Last run says so first, its lines and card status dim: " + JSON.stringify(await stale()));
  ok(await p.$eval(".insp .ins-run", (r) => r.children[1].matches("p.hint")), "the line comes right under the Last run heading");
  await shot("percent-if.png");
  await p.fill(pctIn, "80");
  ok((await stale()).cards === "-,-,-" && !(await stale()).hint, "back as it ran: not from before");
  await p.fill(pctIn, "95");
  await run();
  ok(JSON.stringify(await stale()) === JSON.stringify({ hint: "", dim: "1", cards: "-,-,-" }) && (await texts(".insp .try-trace .tt-t")).join() === "No, the confidence wasn't above 95%, so the pill went on", "running again clears it: " + (await texts(".insp .try-trace .tt-t")));

  // 10. If's other sources: the chat panel, the app in front, the time, a file
  await open("p_ifs");
  const source = async (name) => { await p.click(".insp .field:has(> label:text-is('If')) .dd.in-ref"); await p.click(`.popup .opt:has(.grow:text-is("${name}"))`); };
  await pickStep(0);
  await source("Chat panel");
  pl = await saved("p_ifs", (x) => x.steps[0].source === "panel");
  ok(pl.steps[0].test === "open" && (await sum(0)) === "If · chat panel is open", "Chat panel: is open");
  await fieldDD("Test").click();
  ok((await opts()).join() === "is open,is closed", "its tests");
  await p.keyboard.press("Escape");
  await source("App in front");
  ok(await p.isVisible(".insp .if-val .dd.apps-b") && /No apps chosen$/.test(await sum(0)), "App in front: an apps dropdown, the card asks for apps");
  // the apps dropdown: 30 px, the value row's width (as the words and sites fields), no chip look among the dropdowns
  ok(await p.$eval(".insp .if-val .dd.apps-b", (b) => { const r = b.getBoundingClientRect(), v = b.closest(".if-val").getBoundingClientRect(); return !b.matches(".chip") && Math.round(r.height) === 30 && Math.abs(r.left - v.left) <= 1 && Math.abs(r.right - v.right) <= 1; }),
    "App in front's apps: a 30 px dropdown across the value row");
  // Site: chips of hosts (state.js normSites); a typed link becomes its host, and the apps go with their source
  await source("Site");
  ok(await p.isVisible(".insp .if-val .chip-input") && !(await p.$(".insp .if-val .apps-b")) && /No sites chosen$/.test(await sum(0)), "Site: a sites field, the card asks for sites");
  await p.fill(".insp .if-val .ci-in", "https://www.YouTube.com/watch?v=1");
  await p.press(".insp .if-val .ci-in", "Enter");
  pl = await saved("p_ifs", (x) => x.steps[0].source === "site" && (x.steps[0].sites || []).length);
  ok(JSON.stringify(pl.steps[0].sites) === '["youtube.com"]' && !("apps" in pl.steps[0]) && (await texts(".insp .if-val .token .vt")).join() === "youtube.com"
    && (await sum(0)) === "If · site is youtube.com" && await p.evaluate(() => document.activeElement.matches(".insp .if-val .ci-in")), "a typed link is kept as its host, focus stays in the field: " + JSON.stringify(pl.steps[0]));
  await source("Day and time");
  pl = await saved("p_ifs", (x) => x.steps[0].source === "time");
  ok(pl.steps[0].test === "weekday" && pl.steps[0].days.join() === "mon,tue,wed,thu,fri" && (await sum(0)) === "If · today is a weekday", "Day and time: a weekday by default");
  ok((await texts(".insp .if-days .chip")).join() === "Mon,Tue,Wed,Thu,Fri,Sat,Sun" && (await p.$$(".insp .if-days .chip[aria-checked='true']")).length === 5, "the days as chips, Mon to Fri on");
  await p.click(".insp .if-days .chip:has-text('Sat')");
  pl = await saved("p_ifs", (x) => (x.steps[0].days || []).includes("sat"));
  ok(pl.steps[0].days.join() === "mon,tue,wed,thu,fri,sat" && (await p.$$(".insp .if-days .chip[aria-checked='true']")).length === 6, "Sat added, in the week's order");
  await choose("Test", "is between");
  ok((await p.$$eval(".insp .if-val input", (i) => i.map((x) => x.value))).join() === "08:00,17:00", "is between: 08:00 and 17:00");
  await p.fill(".insp .if-val input[aria-label='To']", "25:00");
  ok(await p.isVisible(".insp .if-val input.warn") && /No times$/.test(await sum(0)), "a time that isn't one warns");
  await source("A file");
  ok((await texts(".insp .if-val .field > label")).join() === "File" && await p.isVisible(".insp .if-val .tpl-edit"), "A file: its path as a template");
  await shot("new-steps-if-sources.png");

  // 11. Show it when: the new sources (no file), in a ring for nothing selected too, without the selected text there
  await p.click(".ed-pill");
  await p.click(".show-if .si-src");
  ok((await opts()).join() === "Always,Selected text,Clipboard,Window title,Chat panel,App in front,Site,Day and time", "its sources: " + (await opts()));
  await p.click(".popup .opt:has(.grow:text-is('Site'))");
  await p.fill(".show-if .ci-in", "Mail.Google.com");
  await p.press(".show-if .ci-in", "Enter");
  pl = await saved("p_ifs", (x) => x.showIf && x.showIf.source === "site" && (x.showIf.sites || []).length);
  ok(JSON.stringify(pl.showIf) === '{"source":"site","test":"is","sites":["mail.google.com"]}' && (await p.textContent(".show-if .si-test .dd-label")) === "is one of", "Site: is one of the sites typed: " + JSON.stringify(pl.showIf));
  await p.click(".show-if .si-src");
  await p.click(".popup .opt:has(.grow:text-is('Chat panel'))");
  pl = await saved("p_ifs", (x) => x.showIf && x.showIf.source === "panel");
  ok(JSON.stringify(pl.showIf) === '{"source":"panel","test":"open"}' && (await p.textContent(".show-if .si-test .dd-label")) === "is open", "Chat panel, is open");
  await p.click(".show-if .si-src");
  await p.click(".popup .opt:has(.grow:text-is('Day and time'))");
  pl = await saved("p_ifs", (x) => x.showIf && x.showIf.source === "time");
  ok(pl.showIf.test === "weekday" && pl.showIf.days.length === 5 && await p.isVisible(".show-if .if-days"), "Day and time: the weekdays");
  await shot("new-steps-show-if.png");
  await open("p_empty", "nothing");
  await p.click(".ed-pill");
  await p.click(".show-if .si-src");
  ok(!(await opts()).includes("Selected text") && (await opts()).includes("Chat panel"), "a ring for nothing selected: no Selected text, the rest are there");
  await p.keyboard.press("Escape");

  // 12. The auto icons (settings-ring.test.js checks rings.rs has the same) and the recipes
  const lib = {};
  new Function("window", fs.readFileSync(path.join(root, "settings", "icons.js"), "utf8"))(lib);
  const js = require("./lib/settings-source")(), block = js.slice(js.indexOf("const AUTO_ICONS"), js.indexOf("function autoIcon"));
  ok(["panel: 'layout-right'", "transform: 'type'", "set: 'code-brackets'", "window: 'app-window'", "ask: 'help-circle'", "readfile: 'page'", "system: 'computer'"].every((x) => block.includes(x)), "the auto icons for the new steps");
  ok((await p.getAttribute(".ed-pill svg path", "d")) === lib.ICONS["layout-right"][0], "a pill whose first step is a Chat panel wears layout-right");
  // a migrated Open last answer / Open History keeps its icon: a Chat panel step's icon is what it opens
  await open("p_oldlast");
  ok((await sum(0)) === "Chat panel · Last answer" && (await p.getAttribute(".ed-pill svg path", "d")) === lib.ICONS.message[0], "an old last step: Chat panel · Last answer, wears message");
  await open("p_oldhist");
  ok((await sum(0)) === "Chat panel · History" && (await p.getAttribute(".ed-pill svg path", "d")) === lib.ICONS.clock[0], "an old history step: Chat panel · History, wears clock");
  await p.click(".ed-back");
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  ok((await Promise.all(["last_toggle", "conversation", "chat_panel", "change_case", "app_focus"].map((k) => p.textContent(`.scard[data-k='${k}'] .sc-l`)))).join("|")
    === "Last answer (toggle)|Open conversation about…|Chat panel|Change case|Open app or focus it", "the new Ready-made cards");
  await p.fill(".search input", "toggle");
  await p.click(".scard[data-k='last_toggle'] .sc-main");
  let s = await poll(async () => { await flushSave(p); const x = saves.at(-1); return x && x.rings.find((g) => g.id === "text").pills.find((y) => y.label === "Last answer" && y.steps[0].type === "panel"); }, { what: "a save with the Last answer pill" });
  ok(s && JSON.stringify(s.steps.map((x) => [x.type, x.action])) === '[["panel","toggle"]]' && s.icon === "layout-right", "Last answer (toggle): one Chat panel step that toggles, its card's icon");
  await p.fill(".search input", "case");
  await p.click(".scard[data-k='change_case'] .sc-main");
  s = await poll(async () => { await flushSave(p); const x = saves.at(-1); return x && x.rings.find((g) => g.id === "text").pills.find((y) => y.label === "Uppercase"); }, { what: "a save with the Uppercase pill" });
  ok(s && s.steps[0].type === "transform" && s.steps[0].op === "upper" && s.steps[1].text === `{${s.steps[0].id}.text}`, "Change case: Text, then Paste its text");
  await p.fill(".search input", "focus");
  await p.click(".scard[data-k='app_focus'] .sc-main");
  await p.waitForSelector(".pill-panel .step-sum");
  ok((await p.inputValue("#pillName")) === "App" && (await sum(0)) === "Window No app chosen","Open app or focus it opens in the editor: its Window step asks for the app");

  // 13. The builder bar builds one of them, with its preview's sentences
  await p.click(".ed-back");
  await p.fill(".ag-in", "open Spotify or focus it");
  await p.press(".ag-in", "Enter");
  await skip();
  await p.waitForSelector(".ag-draft");
  ok(/^Window · spotify/i.test((await texts(".pill-panel .step-sum .step-line")).join()) && !(await p.$(".ag-draft .ag-risk")), "the builder: open Spotify or focus it, no risk tag: " + (await texts(".pill-panel .step-sum .step-line")).join());
  await p.click(".ag-draft .ag-discard");

  // 13b. A Set a value named in plain words: an If tests it and a template takes it by its id, both shown by the name
  await open("p_setuse");
  await pickStep(1);
  await p.click(".insp .field:has(> label:text-is('If')) .dd.in-ref");
  ok((await opts()).filter((o) => o === "Email subject").length === 1, "the If's picker lists the value once, by its name: " + (await opts()));
  await p.click(".popup .opt:has(.grow:text-is('Email subject'))");
  pl = await saved("p_setuse", (x) => x.steps[1].source === "email_subject");
  ok((await sum(1)) === "If · Email subject contains “invoice”" && (await p.textContent(".insp .field:has(> label:text-is('If')) .dd.in-ref .dd-label")) === "Email subject",
    "the If tests email_subject, named Email subject: " + (await sum(1)));
  await pickStep(2);
  await p.click(".insp .add-data");
  await p.click(".popup .opt:has(.grow:text-is('Email subject'))");
  pl = await saved("p_setuse", (x) => x.steps[2].text === "{s1.value}");
  ok((await p.textContent(".insp .tpl-edit .token")).startsWith("Email subject") && (await sum(2)) === "Copy to clipboard · “Email subject”", "the Copy takes {s1.value} (it survives a rename), a token named Email subject: " + (await sum(2)));
  await run();
  const lines = await p.evaluate(() => TRY.res.trace.map((t) => t.text));
  ok(lines[0] === "Set Email subject to: Invoice 12" && lines[1] === "Yes, Email subject contained “invoice”, so the pill went on" && lines[2] === "Would copy: Invoice 12", "Try it: set, tested by its id, copied: " + lines.join(" | "));
  await pickStep(0);
  await shot("set-name.png");

  // 13c. If: a pattern is More options' Match a pattern, not a test; an If saved with one opens with it on
  await open("p_ifpat");
  await pickStep(0);
  ok((await fieldDD("Test").textContent()) === "matches a pattern" && (await sum(0)) === "If · text matches a pattern", "a saved pattern: matches a pattern: " + (await sum(0)));
  ok(await p.isHidden(".insp .if-val .pat"), "its pattern isn't under the test");
  await p.click(".insp .more-b");
  ok(await p.isVisible(".insp .switch-row:has-text('Match a pattern') .switch[aria-checked='true']") && (await p.inputValue(".insp .field:has(> label:text-is('Pattern')) .pat input")) === "i)invoice",
    "More options: Match a pattern on, its Pattern");
  ok(!/regex|PCRE|\$1/i.test((await p.getAttribute(".insp .switch-row:has-text('Match a pattern')", "title")) + (await p.getAttribute(".insp .pat input", "title"))), "no jargon in its tooltips");
  await shot("patterns-if.png");
  await p.click(".insp .switch-row:has-text('Match a pattern') .switch");
  pl = await saved("p_ifpat", (x) => x.steps[0].test === "contains");
  await fieldDD("Test").click();
  ok(!(await opts()).includes("matches a pattern") && (await opts())[0] === "contains", "off: contains; the Test list has no pattern: " + (await opts()));
  await p.keyboard.press("Escape");
  await p.click(".insp .switch-row:has-text('Match a pattern') .switch");
  pl = await saved("p_ifpat", (x) => x.steps[0].test === "regex");
  ok(pl.steps[0].pattern === "i)invoice" && (await sum(0)) === "If · text matches a pattern", "on again: regex, the pattern kept");

  // 14. Narrow (the inspector 320 px): the If's rows, its days and Show it when's fit
  await open("p_ifs", "text", 1040);
  const fits = () => p.evaluate(() => { const i = document.querySelector(".insp"); return i.scrollWidth <= i.clientWidth && [...i.querySelectorAll(".field, .chip, .dd")].every((e) => e.getBoundingClientRect().right <= i.getBoundingClientRect().right + 1); });
  await pickStep(0);
  ok(await fits(), "the If's pane fits at 320 px");
  await p.click(".ed-pill");
  await p.click(".show-if .si-src");
  await p.click(".popup .opt:has(.grow:text-is('Day and time'))");
  ok(await p.isVisible(".show-if .if-days") && await fits(), "Show it when's days fit at 320 px");

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  console.log(`new-steps: ${n} checks passed`);
  await browser.close();
})().catch((e) => { console.error(e); process.exit(1); });
