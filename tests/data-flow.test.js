// Data flow in the pill editor (docs/data-flow.md), on the mock host: step ids and the Render element migration,
// one pane for every step (Takes, Gives, More options), input rows with the grouped data picker (kinds, path, groups), Try it's
// values, the hover that lights a source and its users, warnings with a button that adds the step it needs, Suggested next,
// "+ Add data" in a text field, and the builder's "find the X button and mark it".
// node tests/data-flow.test.js [out dir] 
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, flushSave } = require("./lib/wait");
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// a pill from before v2: Render element reads {box} as fractions; on load it takes Find on screen's place
const FIND = { id: "p_find", label: "Find on screen", slot: "", input: "prompt", hint: "Where is…", steps: [
  { type: "screenshot" }, { type: "jev", mode: "box" }, { type: "box", value: "{box}", color: "#22aaff" }] };
// an older file: Render element reads the AI's text (a text is not a box)
const WRONG = { id: "p_wrong", label: "Wrong", slot: "", input: "selection", hint: "", steps: [
  { type: "screenshot" }, { type: "ai", model: "", instruction: "Who is on screen? Two paragraphs.", message: "{selection}" }, { type: "box", value: "{result}" }] };
// nothing gives what these take
const MISSING = { id: "p_missing", label: "Missing", slot: "", input: "selection", hint: "", steps: [
  { type: "box", value: "{box}" }, { type: "paste", text: "{result}" }, { type: "jev", mode: "box" }] };
// the migration's path rule: a Find on screen in an earlier step's lane isn't on the box's path; one before its If is
const LANE1 = { id: "p_lane1", label: "Lane 1", slot: "", input: "prompt", hint: "", steps: [
  { type: "if", source: "selection", test: "contains", values: ["x"], yes: "continue", no: "continue", yesSteps: [{ type: "screenshot" }, { type: "jev", mode: "box" }] },
  { type: "box", value: "{box}" }] };
const LANE2 = { id: "p_lane2", label: "Lane 2", slot: "", input: "prompt", hint: "", steps: [
  { type: "screenshot" }, { type: "jev", mode: "box" },
  { type: "if", source: "selection", test: "contains", values: ["x"], yes: "continue", no: "continue", noSteps: [{ type: "box", value: "{box}" }] }] };
// ids kept, the lowest free one given; a reference to a step that's gone; an old fixed spot
const REFS = { id: "p_refs", label: "Refs", slot: "", input: "none", hint: "", steps: [
  { type: "ai", id: "s5", model: "", instruction: "Shorten it.", message: "{selection}" }, { type: "paste", text: "{s5.answer}" },
  { type: "notify", text: "At {s9.x}", id: "s5" }, { type: "box", value: "120, 340, 260, 380", units: "px" }] };
// two steps whose data share a name are numbered in canvas order; two Set a values with their own names aren't
const TWO = { id: "p_two", label: "Two", slot: "", input: "selection", hint: "", steps: [
  { type: "ai", id: "s1", model: "", instruction: "Shorten it.", message: "{selection}" }, { type: "ai", id: "s2", model: "", instruction: "Translate it.", message: "{selection}" },
  { type: "set", id: "s3", name: "lang", value: "en" }, { type: "set", id: "s4", name: "tone", value: "warm" },
  { type: "paste", text: "{s1.answer} {s2.answer} {s3.value} {s4.value}" }] };
// the data picker's shot: an AI step, a Set a value, a Screenshot and Find on screen, then a Paste
const MIX = { id: "p_mix", label: "Mix", slot: "", input: "selection", hint: "", steps: [
  { type: "ai", id: "s1", model: "", instruction: "Shorten it.", message: "{selection}" }, { type: "set", id: "s2", name: "tone", value: "warm" },
  { type: "screenshot", id: "s3" }, { type: "jev", id: "s4", mode: "box" }, { type: "paste", text: "{s1.answer}" }] };
// {result} is the newest text an earlier step gave (RESULT_FIELD): a file's text, a choice, a changed text; nothing after Find files
const RFILE = { id: "p_rfile", label: "R file", slot: "", input: "none", hint: "", steps: [
  { type: "readfile", id: "s1", file: "todo.md" }, { type: "copy", text: "" }, { type: "copy", text: "{result}" }] };
const RASK = { id: "p_rask", label: "R ask", slot: "", input: "none", hint: "", steps: [{ type: "ask", id: "s1", options: ["Yes", "No"] }, { type: "copy", text: "" }] };
const RFILES = { id: "p_rfiles", label: "R files", slot: "", input: "prompt", hint: "", steps: [{ type: "files", query: "" }, { type: "copy", text: "" }] };
const RAI = { id: "p_rai", label: "R ai", slot: "", input: "selection", hint: "", steps: [
  { type: "ai", id: "s1", model: "", instruction: "Shorten it.", message: "{selection}" }, { type: "copy", text: "{result}" },
  { type: "transform", id: "s3", op: "upper", text: "{s1.answer}" }, { type: "copy", text: "{result}" }] };

// the editor's RESULT_FIELD (base.js) is the engine's (core/engine/mod.rs), N33
{
  const rs = fs.readFileSync(path.join(root, "src", "core", "engine", "mod.rs"), "utf8").match(/const RESULT_FIELD[^=]*=\s*&\[([^\]]*)\];/);
  const js = fs.readFileSync(path.join(root, "settings", "base.js"), "utf8").match(/const RESULT_FIELD = \{(.*)\};/);
  const a = rs && [...rs[1].matchAll(/\("(\w+)", "(\w+)"\)/g)].map((m) => m[1] + ":" + m[2]).join();
  const b = js && [...js[1].matchAll(/(\w+): '([\w|]+)'/g)].flatMap((m) => m[2].split("|").map((f) => m[1] + ":" + f)).join();
  ok(a && a === b && a.includes("ai:answer"), `RESULT_FIELD: engine ${a} = editor ${b}`);
}
// a Set a value's id for its name: the page's setId (steps.js, cut from its source) judges the cases Rust's text::set_name
// does (tests/fixtures/set-names.json; text.rs shared_set_names), with the same taken words
{
  const js = fs.readFileSync(path.join(root, "settings", "steps.js"), "utf8");
  const port = new Function("const STEP_ID = /^s([1-9]\\d*)$/;" + js.slice(js.indexOf("const SET_TAKEN ="), js.indexOf("// what's wrong with a name")) + "; return { setId, SET_TAKEN };")();
  const rs = fs.readFileSync(path.join(root, "src", "core", "engine", "text.rs"), "utf8").match(/const RESERVED: \[&str; \d+\] = \[([^\]]*)\]/);
  ok(rs && [...rs[1].matchAll(/"(\w+)"/g)].map((m) => m[1]).join() === port.SET_TAKEN.join(), "SET_TAKEN is text.rs RESERVED");
  const cases = JSON.parse(fs.readFileSync(path.join(root, "tests", "fixtures", "set-names.json"), "utf8")).cases;
  ok(cases.length >= 20, "the shared Set a value names are there");
  for (const c of cases) ok(port.setId(c.name) === (c.id || ""), `set name "${c.name}": the page says "${port.setId(c.name)}", Rust's test ${c.id || c.error}`);
}

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await require("./lib/browser").launch(chromium);
  const errors = [];
  const settings = clone(DEFAULTS);
  const ring = settings.rings.find((r) => r.id === "text");
  ring.pills.push(FIND, WRONG, MISSING, LANE1, LANE2, REFS, TWO, MIX, RFILE, RASK, RFILES, RAI);
  settings.models = settings.models || [];
  if (!settings.models.length) settings.models.push({ id: "m1", name: "Claude", provider: "anthropic", model: "claude-sonnet-4" });
  for (const pl of [WRONG, REFS, TWO, MIX, RAI]) for (const s of pl.steps.filter((s) => s.type === "ai")) s.model = settings.models[0].id;
  settings.providers.google = { keySource: "env", env: "GEMINI_API_KEY", key: "" };   // the builder's Gemini (the mock has its variable)
  const p = await browser.newPage({ viewport: { width: 1360, height: 900 } });
  await p.clock.install();   // time flows as usual; skip() steps the mock host's replies at once
  p.on("pageerror", (e) => errors.push(e.message));
  p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
  await p.addInitScript((o) => { window.rondellMock = o; }, { settings, defaults: clone(DEFAULTS) });
  const open = async (id, w = 1360) => {
    await p.setViewportSize({ width: w, height: 900 });
    await p.goto("about:blank");
    await p.goto("file://" + path.join(root, "settings", "index.html") + `#still=1&page=rings&ring=text&edit=${id}`);
    await p.waitForSelector(".pill-panel .step-sum");
  };
  // a pill's steps as saved after a change (the newest save where test holds), and the open pill's as they are (what Try it sends)
  const saves = [];
  let reading = 0;   // save lines still on their way into saves
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] save")) { reading++; const v = await m.args()[1].jsonValue().catch(() => undefined); if (v !== undefined) saves.push(v); reading--; } });
  const pillIn = (s, id) => s.rings.flatMap((r) => r.pills).find((x) => x.id === id);
  // the page saves an edit 400 ms after the change: flushSave saves it now, and the poll waits for the save's console line.
  // from: a mark() taken before the action: only the saves from then on count (one from before it can't be taken for its own)
  const steps = async (id, test = () => true, from = 0) => {
    const s = await poll(async () => { await flushSave(p); return saves.slice(from).filter((x) => pillIn(x, id) && test(pillIn(x, id).steps)).at(-1); }, { what: `a save of ${id} with the change the check is about` });
    return pillIn(s, id).steps;
  };
  // where the saves stand now: a pending edit is saved first (a flush after the action would carry the action's change in it) and
  // every save line read
  const mark = async () => {
    await flushSave(p);
    await poll(() => !reading, { what: "the mock host's save lines" });
    return saves.length;
  };
  // the mock host answers Try it after 500 ms (the "slow" sample after 4000) and the builder after 600: the page's clock steps them at once
  const skip = (ms = 1000) => p.clock.runFor(ms);
  // Run on the last step: the whole pill (one that asks what you type gets `prompt` from Rondell's prompt bar)
  const lastGo = ".ed-steps > .steps > .step:last-child > .step-head > .st-go";
  const runOff = () => p.$$eval(".ed-steps .st-go", (b) => b.length > 0 && b.every((x) => x.disabled));
  const tryIt = async (ms, prompt = "") => {
    await p.evaluate((t) => { (window.rondellMock = window.rondellMock || {}).barText = t; }, prompt);
    await p.click(lastGo);
    if (await p.evaluate(() => !!TRY.ask)) await skip(400);   // Rondell's prompt bar (the mock's) sends rondellMock.barText
    await skip(ms);
  };
  const tried = async () => {
    await p.evaluate(() => { window.__pill = null; window.rondellMock.onTry = (m) => { window.__pill = m.pill; }; });
    await tryIt();
    await p.waitForFunction(() => window.__pill);
    const r = await p.evaluate(() => window.__pill.steps);
    await p.waitForFunction(() => [...document.querySelectorAll(".ed-steps .st-go")].every((b) => !b.disabled));
    return r;
  };
  const card = (i) => p.locator(".ed-steps > .steps > .step").nth(i);
  const pickStep = (i) => card(i).locator(".step-main").click();
  const kinds = (sel) => p.$$eval(sel, (e) => e.map((x) => x.querySelector(".step-name").textContent));
  const texts = (sel) => p.$$eval(sel, (e) => e.map((x) => x.textContent.trim()));
  // what a step lacks: its warn marks' messages (one per field, several joined with ". ")
  const needs = () => p.$$eval(".insp .df-need:not([hidden])", (l) => l.flatMap((m) => document.getElementById(m.getAttribute("aria-describedby")).textContent.split(". ")));
  const opts = () => p.$$eval(".popup .opt", (o) => o.map((x) => x.querySelector(".grow").textContent));
  const secs = () => p.$$eval(".popup .dd-sec", (o) => o.map((x) => x.textContent).filter(Boolean));
  const row = (label) => p.locator(`.insp .in-row:has(> .in-l:text-is("${label}px")), .insp .in-row:has(> .in-l:text-is("${label}"))`).first();
  const shot = async (name) => { await p.mouse.move(0, 0); await p.screenshot({ path: path.join(out, name) }); };

  // 1. Ids and the migration: ids in step order; the old {box} takes the Find on screen's spot
  await open("p_find");
  let st = await tried();
  ok(st.map((s) => s.id).join() === "s1,s2,s3", "ids in step order: " + st.map((s) => s.id));
  ok(JSON.stringify(st[2]) === JSON.stringify({ type: "box", color: "#22aaff", id: "s3", where: "{s2.spot}" }),
    "Render element: {box} becomes the Find on screen's spot, its look kept: " + JSON.stringify(st[2]));
  await open("p_lane1");
  st = await tried();
  ok(st[1].value === "{box}" && !("where" in st[1]) && st[0].yesSteps.map((s) => s.id).join() === "s2,s3", "a Find on screen in an earlier step's lane isn't on the path: left alone");
  await open("p_lane2");
  st = await tried();
  ok(st[2].noSteps[0].where === "{s2.spot}" && !("value" in st[2].noSteps[0]), "one before its If is: migrated");
  await open("p_refs");
  st = await tried();
  ok(st.map((s) => s.id).join() === "s5,s1,s2,s3", "a valid id is kept, a repeated one replaced, the rest take the lowest free numbers: " + st.map((s) => s.id));
  ok(st[3].value === "120, 340, 260, 380" && !("where" in st[3]), "an old fixed spot (left, top, right, bottom) stays as it was until changed");

  // 2. The Find on screen pill on the canvas: one name per kind of data (chips, tokens, cards)
  await open("p_find");
  ok((await texts(".ed-steps .o-chip")).join("|") === "Screenshot|Found spot", "a chip under each step that gives: " + (await texts(".ed-steps .o-chip")).join("|"));
  ok((await texts(".ed-steps > .steps > .step .step-sum")).join("|") === "Screenshot · Screen under the cursor|Ask AI · Found spot|Render element" && !(await p.$(".ed-steps .step-sum .step-warn")),
    "cards are one line each, no data tokens: " + (await texts(".ed-steps > .steps > .step .step-sum")).join("|"));
  // (Find on screen is an Ask AI with one find question, named Found spot)
  ok((await kinds(".ed-steps > .steps > .step .step-main")).join("|") === "Screenshot|Ask AI|Render element", "cards name Ask AI");
  ok(!(await p.$(".ed-steps .step-warn")) && !(await p.$("text=Jev’s box")), "nothing missing, and no “Jev’s box” anywhere");

  // 3. One pane layout: name and what it does, Takes, Gives, its own fields, More options
  await pickStep(0);
  ok((await p.textContent(".insp .ins-head b")) === "Screenshot" && (await p.textContent(".insp .ins-desc")).length > 10, "Screenshot: its name and what it does");
  ok(await p.isHidden(".insp .df:not(.df-gives)") && (await texts(".insp .df-gives .gv-l")).join() === "Screenshot,Screenshot · Area,Screen", "it takes nothing and gives Screenshot, its Area, Screen (the area's parts aren't listed)");
  ok(!(await p.$(".insp .df-gives .gv-k")) && await p.isVisible(".insp .df-gives .dpvw.empty"), "before a run: no kind words (no units here); a placeholder picture");
  await pickStep(1);
  ok((await texts(".insp .in-row .in-l")).join("|") === "Looks at" && (await texts(".insp .in-row .dd-label .nm")).join("|") === "Screenshot", "Find on screen looks at the Screenshot");
  ok((await texts(".insp .df-gives .gv-l")).join() === "Found spot,Found spot · Found,Found spot · Confidence", "and gives Found spot, its Found and Confidence (no parts, no old fields)");
  ok(!(await p.$(".insp .df-gives .gv-k")), "no kind words; a percent says its % with its value");
  const order = await p.evaluate(() => [...document.querySelector(".insp .step-body").children].map((c) => c.className.replace(/ g-row$/, "")).join("|"));   // (g-row: a group's row)
  ok(order === "field|df|field ed-bar|df df-gives", "the model leads, then Takes, The bar says, and Gives last: " + order);
  ok((await p.textContent(".insp .ins-desc")).startsWith("Answers your questions"), "its pane says what it does");
  await shot("data-flow-find-before.png");
  await pickStep(2);
  ok((await texts(".insp .df-rows .df-l")).join("|") === "Where" && (await texts(".insp .df-rows .dtok .nm")).join("|") === "Found spot" && !(await p.$(".insp .in-row")),
    "Render element takes Where: Find on screen's spot, a read-only row: " + (await texts(".insp .df-rows .df-l")).join("|"));
  ok(await p.isHidden(".insp .df-gives") && !(await p.$(".insp .tpl-edit")), "it gives nothing, and has no template field");
  ok(await p.isVisible(".insp .more-b") && await p.isHidden(".insp .bx-anim") && !(await p.$(".insp .bx-units")), "its look is under More options, closed; no units");
  await p.click(".insp .more-b");
  ok(await p.isVisible(".insp .bx-anim") && await p.isVisible(".insp .bx-color"), "opened: Colour, Animation");
  await p.click(".insp .more-b");
  await pickStep(0);
  await p.click(".insp .sh-area");
  const menuRow = await p.$eval(".popup .opt", (e) => e.getBoundingClientRect().height);   // a shared dropdown's row
  await p.keyboard.press("Escape");
  // (4. The Where picker, Type my own and a fixed spot: tests/data-flow-spot.test.js)

  // 5. Try it: every field's value, the chips and the rows show them, the box over the picture where its fractions say
  await tryIt(undefined, "sign in button");
  await p.waitForSelector(".ed-steps .o-chip img");
  ok((await texts(".ed-steps .o-chip")).join("|") === "Screenshot1920×1080|Found spot160×48 at 812, 340", "the chips carry their values: " + (await texts(".ed-steps .o-chip")).join("|"));
  ok((await texts(".insp .df-rows .dtok .val")).join() === "160×48 at 812, 340", "Render element's Where shows the spot it got");
  ok((await texts(".insp .try-trace .tt-t")).join() === "Drew a box at 812, 340 (160×48)", "Last run keeps the engine's sentence");
  await pickStep(1);
  const gv = await p.$$eval(".insp .df-gives .gv-row", (r) => r.map((x) => x.querySelector(".gv-l").textContent + "=" + x.querySelector(".gv-v").textContent));
  ok(gv.join("|") === "Found spot=160×48 at 812, 340|Found spot · Found=Yes|Found spot · Confidence=85%",
    "Gives: each field's last value: " + gv.join("|"));
  // what you typed in Run's popover isn't shown as a value (the pill's own data has none before a real run)
  ok((await texts(".insp .in-row .dd.in-ref")).join("|") === "Screenshot1920×1080", "Takes: the value it got: " + (await texts(".insp .in-row .dd.in-ref")).join("|"));
  const rect = await p.$eval(".insp .df-gives .dthumb.big", (t) => { const b = t.getBoundingClientRect(), r = t.querySelector(".dbox").getBoundingClientRect(); return [(r.left - b.left) / b.width, (r.top - b.top) / b.height]; });
  ok(Math.abs(rect[0] - 0.4229) < 0.01 && Math.abs(rect[1] - 0.3148) < 0.01, "the box sits where its fractions say: " + rect.map((x) => x.toFixed(3)).join(", "));
  await shot("data-flow-find-after.png");
  await pickStep(0);
  ok(await p.isVisible(".insp .df-gives .dthumb.big img") && (await texts(".insp .df-gives .gv-v")).join() === "1920×1080,1920×1080 at 0, 0,2", "Screenshot gives its picture and where it was taken");

  // 6. Hovering lights where data comes from and who reads it
  await p.hover(".ed-steps .o-chip >> nth=0");
  ok((await kinds(".ed-steps .step.src > .step-head .step-main")).join() === "Screenshot" && (await kinds(".ed-steps .step.use > .step-head .step-main")).join() === "Ask AI",
    "the Screenshot's chip: it is the source, Find on screen reads its picture");
  await p.hover(".ed-steps .o-chip >> nth=1");
  ok((await kinds(".ed-steps .step.src > .step-head .step-main")).join() === "Ask AI" && (await kinds(".ed-steps .step.use > .step-head .step-main")).join() === "Render element",
    "Find on screen's chip: it is the source, Render element the reader");
  await pickStep(1);
  await p.hover(".insp .df-gives .gv-row >> nth=0");
  ok((await kinds(".ed-steps .step.use > .step-head .step-main")).join() === "Render element" && (await p.$$(".insp .gv-row.hi")).length === 1, "a Gives row lights the step that reads that field");
  ok((await p.$eval(".insp .gv-row.hi", (e) => getComputedStyle(e).backgroundColor)) === "rgba(255, 255, 255, 0.1)", "and it is --sel itself, over its group's fill: " + await p.$eval(".insp .gv-row.hi", (e) => getComputedStyle(e).backgroundColor));
  await p.mouse.move(0, 0);
  ok(!(await p.$(".pill-panel.editor.hl, .step.src, .step.use")), "moving off lets go");

  // 7. An old text as a box: it still draws as it did (no warning before a run); Where to choose, a warning once Try it said it
  // isn't a box; a pick makes it a where
  await open("p_wrong");
  await pickStep(2);
  ok((await texts(".insp .in-row .in-l")).join() === "Where" && (await p.textContent(".insp .in-row .dd-label")) === "Choose…" && !(await p.$(".insp .df-need:not([hidden])")), "Where to choose, no warning before a run");
  await tryIt();
  await p.waitForSelector(".try-trace li.bad");
  ok((await needs()).join() === "AI answer isn’t a box", "after the run: AI answer isn't a box");
  await p.click(".insp .in-row .dd.in-ref");
  ok((await opts()).join("|") === "Screenshot · Area|Type my own", "its picker: the spots on its path, Type my own: " + (await opts()).join("|"));
  await p.click(".popup .opt:has(.grow:text-is('Screenshot · Area'))");
  st = await steps("p_wrong", (x) => x[2].where === "{s1.area}");
  ok(!("value" in st[2]) && (await texts(".insp .df-rows .dtok .nm")).join() === "Screenshot · Area" && !(await p.$(".insp .in-row")), "a pick: where {s1.area}, the old value gone, a read-only row");
  ok((await texts(".ed-steps > .steps > .step .step-sum"))[2] === "Render element · Screenshot · Area", "its card names the spot that isn't the found one");

  // 8. Missing inputs: a warning on the card, and in the pane with a button for the step it needs
  await open("p_missing");
  // (a Find on screen with no Screenshot on its path looks at the run's latest picture, {picture}: it lacks nothing)
  ok((await p.$$eval(".ed-steps > .steps > .step .step-sum", (e) => e.map((x) => x.textContent + (x.querySelector(".step-warn") ? " " + x.querySelector(".step-warn").getAttribute("aria-label") : "")))).join("|") === "Render element Needs Find on screen first|Paste text Needs text from an earlier action|Ask AI · Found spot",
    "the cards warn: " + (await texts(".ed-steps > .steps > .step .step-sum")).join("|"));
  ok((await p.$$(".ed-steps .step-sum .step-warn")).length === 2, "a warning glyph on each card that lacks something");
  await pickStep(1);
  ok((await needs()).join() === "Needs text from an earlier action", "Paste: Needs text from an earlier action");
  await p.click(".insp .df-add");
  ok((await kinds(".ed-steps > .steps > .step > .step-head .step-main")).slice(1, 3).join("|") === "Ask AI|Paste text" && !(await p.$(".insp .df-need:not([hidden])")), "Add Ask AI puts it before the Paste");
  await pickStep(0);
  ok((await needs()).join() === "Needs Find on screen first", "Render element: Needs Find on screen first");
  await p.click(".insp .df-add");
  st = await steps("p_missing", (x) => x.length === 6 && x[0].type === "screenshot");
  ok(st.slice(0, 3).map((s) => s.type).join() === "screenshot,ai,box" && st[1].questions[0].kind === "find" && st[1].input === `{${st[0].id}.picture}` && st[2].where === `{${st[1].id}.q1}` && !("value" in st[2]),
    "a Screenshot comes with Find on screen, which looks at it, and the old {box} takes its spot: " + JSON.stringify(st.slice(0, 3)));

  // 9. References by id: a kept id, the lowest free ones, a step that's gone; an old fixed spot as a typed spot
  await open("p_refs");
  await pickStep(1);
  ok((await texts(".insp .tpl-edit .token")).join() === "AI answer", "Paste's {s5.answer}: AI answer, no number when one step gives it");
  await pickStep(2);
  ok((await p.$$(".insp .tpl-edit .token.warn")).length === 1 && (await needs()).join() === "Its action is gone", "a reference to a step that's gone warns");
  await pickStep(3);
  ok((await p.$eval(".insp .in-row input", (i) => i.value)) === "120, 340, 140, 40", "the old fixed spot: 120, 340, 140 × 40");
  await p.locator(".insp .in-row input").fill("120, 340, 200, 40");
  st = await steps("p_refs", (x) => x[3].where === "120, 340, 200, 40");
  ok(!("value" in st[3]) && !("units" in st[3]) && (await texts(".ed-steps > .steps > .step .step-sum"))[3] === "Render element · Fixed spot", "changed: saved as a where, Fixed spot on its card");

  // 9b. Names, no step numbers: a number only where two steps' data share a name (canvas order)
  await open("p_two");
  ok((await texts(".ed-steps .o-chip")).join("|") === "AI answer 1|AI answer 2|lang|tone", "chips: AI answer 1, AI answer 2, lang, tone: " + (await texts(".ed-steps .o-chip")).join("|"));
  ok((await p.getAttribute(".ed-steps .o-chip >> nth=1", "aria-label")) === "AI answer 2, from Ask AI. Show that action", "a chip's label names its step, no number");
  ok((await p.textContent(".ed-steps > .steps > .step:nth-child(5) .step-sum")).startsWith("Paste text · “AI answer 1 AI answer 2"), "Paste's card says which answers: " + await p.textContent(".ed-steps > .steps > .step:nth-child(5) .step-sum"));
  await pickStep(4);
  ok((await texts(".insp .tpl-edit .token")).join("|") === "AI answer 1|AI answer 2|lang|tone", "Paste's tokens: AI answer 1, AI answer 2, lang, tone: " + (await texts(".insp .tpl-edit .token")).join("|"));
  await p.click(".insp .add-data");
  ok(!(await p.$(".popup .dd-sec")), "the picker has no section headers");
  ok((await opts()).slice(0, 5).join("|") === "tone|lang|AI answer 2|AI answer 1|Selected text", "one row per datum, nearest first, the two answers numbered, then From you's rows with no header: " + (await opts()).join("|"));
  const pickRows = await p.$$eval(".popup .opt", (o) => o.map((x) => x.getBoundingClientRect().height));
  ok(pickRows.every((x) => x === menuRow), "its rows are a shared dropdown's rows: " + menuRow + " px, " + pickRows.join());
  await shot("data-flow-numbers.png");
  await p.fill(".popup .search input", "answer");
  ok((await opts()).join("|") === "AI answer 2|AI answer 1", "search reads both parts: answer leaves the answers: " + (await opts()).join("|"));
  await p.keyboard.press("Escape");
  await open("p_mix");
  await pickStep(4);
  await p.click(".insp .add-data");
  const mix = await opts();
  ok(!(await p.$(".popup .dd-sec")) && mix.slice(0, 2).join("|") === "Found spot · Centre X|Found spot · Centre Y" && mix.slice(8, 12).join("|") === "Found spot · Found|Found spot · Confidence|Screenshot|Screenshot · Screen"
    && mix.slice(19, 23).join("|") === "Screenshot · Height|tone|AI answer|Selected text" && !mix.includes("Found spot") && !mix.includes("Screenshot · Area"),
    "nearest first: Find on screen, Screenshot (Paste takes its picture alone), tone, AI answer, then From you's rows: " + mix.join("|"));
  const gapTop = await p.$eval(".popup .dd-list", (l) => l.querySelector(".opt").getBoundingClientRect().top - l.getBoundingClientRect().top);
  ok(gapTop === 6, "the first row sits 6 px under the search, as in every list: " + gapTop);
  await shot("prompts-editor-picker.png");
  await p.$$eval(".popup .opt .grow", (o) => o.find((x) => x.textContent === "Selected text").parentElement.scrollIntoView({ block: "center" }));
  await shot("prompts-editor-picker-end.png");   // scrolled: the step rows run into From you's
  await p.keyboard.press("Escape");

  // 9c. {result} is the newest text an earlier step gave: no warning after Read a file or Ask me, named by that step's field
  const noWarn = async () => !(await p.$(".ed-steps .step-sum .step-warn")) && !(await p.$(".insp .df-need:not([hidden])"));
  await open("p_rfile");
  await pickStep(1);
  ok(await noWarn(), "Read a file → Copy (empty): no warning");
  await pickStep(2);
  ok((await texts(".insp .tpl-edit .token")).join() === "File text" && await noWarn(), "Read a file → Copy {result}: its Takes reads File text: " + (await texts(".insp .tpl-edit .token")).join());
  await shot("data-flow-result.png");
  await open("p_rask");
  await pickStep(1);
  ok(await noWarn(), "Ask me → Copy (empty): no warning");
  await open("p_rfiles");
  await pickStep(1);
  ok((await needs()).join() === "Needs text from an earlier action", "Find files → Copy: still Needs text from an earlier action: " + (await needs()).join());
  await open("p_rai");
  await pickStep(1);
  ok((await texts(".insp .tpl-edit .token")).join() === "AI answer", "AI → Copy {result}: AI answer: " + (await texts(".insp .tpl-edit .token")).join());
  await pickStep(3);
  ok((await texts(".insp .tpl-edit .token")).join() === "Changed text" && await noWarn(), "AI, Text → Copy {result}: Changed text: " + (await texts(".insp .tpl-edit .token")).join());

  // 10. Suggested next, by the step above the +
  await open("p_find");
  await p.click(".ed-steps > .steps > .step:nth-child(1) > .flow-gap .gap-add");
  ok((await p.textContent(".insp .step-pick .gh h3")) === "Suggested next" && (await texts(".insp .step-pick .sh-grid >> nth=0 >> .sc-l")).join() === "Ask AI", "at the top: Ask AI");
  await p.keyboard.press("Escape");
  await p.click(".ed-steps > .steps > .step:nth-child(2) > .flow-gap .gap-add");
  ok((await texts(".insp .step-pick .sh-grid:first-of-type .sc-l")).join() === "Read text,Find on screen,Ask AI", "after a Screenshot: Read text, Find on screen, Ask AI: " + (await texts(".insp .step-pick .sh-grid:first-of-type .sc-l")));
  await p.keyboard.press("Escape");
  await p.click(".ed-steps > .steps > .step:nth-child(3) > .flow-gap .gap-add");
  ok((await texts(".insp .step-pick .sh-grid:first-of-type .sc-l")).join() === "Render element,Click", "after Find on screen: Render element, Click");
  await p.click(".insp .step-pick .sh-grid:first-of-type .sc-main");
  st = await steps("p_find", (x) => x.length === 4);
  ok(st[2].type === "box" && st[2].where === "{s2.spot}" && st[2].id === "s4", "a new Render element under a Find on screen takes its spot, with a new id: " + JSON.stringify(st[2]));
  await open("sel_improve");
  await p.click(".ed-steps > .steps > .step:nth-child(2) > .flow-gap .gap-add");
  ok((await texts(".insp .step-pick .sh-grid:first-of-type .sc-l")).join() === "Paste text,Copy to clipboard,Show an answer", "after an AI step: Paste, Copy, Show an answer");
  await p.keyboard.press("Escape");

  // 11. A rewrite pill: its text fields keep inline data and get one "+ Add data" (the same picker); Try it's values
  await pickStep(0);
  ok((await texts(".insp .df-in .field > label")).join("|") === "System prompt|Prompt" && (await p.$$(".insp .df-in .add-data")).length === 2 && !(await p.$(".insp .ins-row")),
    "Ask AI (writing) takes its two text fields, each with + Add data, no Insert row");
  ok((await texts(".insp .df-gives .gv-l")).join() === "AI answer" && (await p.textContent(".insp .step-body > .field:first-child > label")) === "Model", "it gives AI answer; the model leads the pane");
  await tryIt();
  await p.waitForSelector(".ed-steps > .steps > .step:last-child[data-run='ok']");
  await pickStep(0);   // (Run opened the step it ran up to)
  ok((await p.textContent(".insp .df-gives .gv-v")).startsWith("They’re going"), "Gives: the answer it gave");
  await shot("data-flow-rewrite.png");
  await pickStep(1);
  // N33: what an Ask AI gives by its model, as data with kinds (tests/fixtures/generate/gives.json, read by Rust too)
  const madeGives = JSON.parse(fs.readFileSync(path.join(root, "tests", "fixtures", "generate", "gives.json"), "utf8"));
  const madeRows = await p.evaluate((cases) => cases.map((c) => { S.makes.m_x = { outs: c.outs }; const g = STEPS.ai.gives({ type: "ai", model: "m_x" }); delete S.makes.m_x; return g.map((f) => `${f.key}:${f.kind}`).join(); }), madeGives);
  madeGives.forEach((c, i) => ok(madeRows[i] === c.gives.map((k) => `${k}:${k === "answer" ? "text" : k}`).join(), `${c.model} gives ${c.gives}: ${madeRows[i]}`));
  ok((await texts(".insp .tpl-edit .token")).join().startsWith("AI answerThey’re going"),"Paste's text: AI answer with its last value");
  await p.click(".insp .tpl-edit");
  await p.evaluate(() => { const ed = document.querySelector(".insp .tpl-edit"), r = document.createRange(); r.selectNodeContents(ed); r.collapse(false); getSelection().removeAllRanges(); getSelection().addRange(r); });   // the caret after the answer
  await p.click(".insp .add-data");
  ok(!(await p.$(".popup .dd-sec")), "the picker: rows only, no headers");
  ok((await opts()).join("|") === "AI answer|Selected text|What I type|Clipboard|Today's date|Time|Unique ID|Selected files|App in front", "texts: the answer, then the built-ins (time, ID, files, app): " + (await opts()).join("|"));
  await shot("data-flow-rewrite-picker.png");
  await p.click(".popup .opt:has-text('Time')");
  const paste = (await steps("sel_improve", (x) => x[1].text.includes("{time}")))[1];
  ok(paste.text === "{result}{time}" && (await texts(".insp .tpl-edit .token")).length === 2, "it goes in at the caret: " + paste.text);

  // 12. Narrow: the inspector is 320 px and nothing in it scrolls sideways
  await open("p_find", 1040);
  await tryIt();
  await p.waitForSelector(".ed-steps .o-chip img");
  for (const i of [1, 2]) {
    await pickStep(i);
    ok((await p.$eval(".insp", (e) => e.getBoundingClientRect().width)) === 320, "the inspector is 320 px at 1040");
    ok(await p.evaluate(() => { const i = document.querySelector(".insp"); return i.scrollWidth <= i.clientWidth; }), "nothing in it scrolls sideways");
    ok(await p.evaluate(() => [...document.querySelectorAll(".insp .in-row, .insp .df-row, .insp .gv-row")].every((e) => e.getBoundingClientRect().right <= document.querySelector(".insp").getBoundingClientRect().right + 1)), "every row fits");
  }
  await shot("data-flow-narrow.png");

  // 13. A picture of another shape keeps the box where its fractions say (a window 3:2, three screens 16:3, a tall one)
  for (const [w, hh] of [[1200, 800], [5760, 1080], [600, 1200]]) {
    await open("p_find");
    await p.evaluate((z) => { window.rondellMock.shot = z; }, { w, h: hh });
    await tryIt();
    await p.waitForSelector(".ed-steps .o-chip .dbox");
    await pickStep(1);
    for (const sel of [".insp .df-gives .dthumb.big", ".ed-steps .o-chip .dthumb:has(.dbox)"]) {
      const r = await p.$eval(sel, (t) => {
        const b = t.querySelector(".dbox").getBoundingClientRect(), i = t.querySelector("img").getBoundingClientRect(), f = t.getBoundingClientRect();
        return { ar: i.width / i.height, x: (b.left - f.left) / f.width, y: (b.top - f.top) / f.height, fh: f.height, fw: f.width };
      });
      ok(Math.abs(r.ar - w / hh) < 0.03 && Math.abs(r.x - 0.4229) < 0.02 && Math.abs(r.y - 0.3148) < 0.02 && r.fh <= (sel.includes("big") ? 262 : 22) && r.fw <= 333, `the frame is the picture's shape, the box where it should be (${w}×${hh}): ` + JSON.stringify(r));
    }
  }
  await p.evaluate(() => { delete window.rondellMock.shot; });

  // 14. One Try it at a time: a reply for a pill that isn't open is dropped
  await open("p_find");
  await p.evaluate(() => { window.__tries = 0; window.rondellMock.onTry = () => window.__tries++; });
  await tryIt(0, "slow");   // the mock answers a prompt with "slow" in 4 s
  ok(await runOff(), "running: every Run is off");
  await p.click(".ed-steps > .steps > .step:first-child > .step-head > .st-go", { force: true });
  ok((await p.evaluate(() => window.__tries)) === 1 && !(await p.evaluate(() => !!TRY.ask)), "Run while it runs sends nothing and asks nothing");
  await p.click(".ed-back");
  await p.click(".rpill >> nth=0");
  await p.waitForSelector(".pill-panel .st-go");
  ok(await runOff(), "another pill opened while it runs: its Runs are off too (one at a time)");
  await skip(4100);
  await p.waitForFunction(() => [...document.querySelectorAll(".ed-steps .st-go")].every((b) => !b.disabled));
  ok((await p.$$(".ed-steps .step[data-run]")).length === 0, "the reply was for another pill: nothing shows here");

  // 15. The builder: "find the X button and mark it" makes three steps with ids and references; Apply, and the editor shows them
  await p.click(".ed-back");
  await p.fill(".ag-in", "find the X button and mark it");
  await p.press(".ag-in", "Enter");
  await skip();
  await p.waitForSelector(".ag-draft");
  // (the draft opens in the editor: its cards' lines, without what each lacks)
  ok((await texts(".pill-panel .step-sum .step-line")).join("|") === "Screenshot · Screen under the cursor|Ask AI · Found spot|Render element" && !(await p.$(".ag-warn")),
    "the draft names its data: " + (await texts(".pill-panel .step-sum .step-line")).join("|") + " " + (await texts(".ag-warn")).join());
  await p.click(".ag-apply");
  await p.waitForSelector(".pill-panel .step-sum");
  await pickStep(2);
  ok((await texts(".insp .df-rows .dtok .nm")).join("|") === "Found spot", "and the editor shows its Where: " + (await texts(".insp .df-rows .dtok .nm")).join("|"));

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  console.log(`data-flow: ${n} checks passed`);
  await browser.close();
})().catch((e) => { console.error(e); process.exit(1); });
