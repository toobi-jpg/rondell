// The screen picker's steps in the editor (docs/jev-and-find-on-screen.md): Screenshot's "A region I drag", Read text
// (its picture, what it gives, Try it reading the screenshot) and Pick a color (what it gives; Try it never opens the
// picker, N31); their place in the step picker; the builder's specs. agent.js in Node, then the Settings page on its mock host.
// node tests/screen-steps.test.js [out dir] 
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

// 1. The builder: a spec and a catalog entry each, no risk tag (Read text reads a picture Rondell already has; Pick a color
// only reads the screen)
for (const t of ["readtext", "pickcolor"]) ok(A.SPECS[t] && CAT.steps.some((s) => s.type === t), "a spec and a catalog entry for " + t);
ok(!A.riskOf({ type: "readtext" }) && !A.riskOf({ type: "readtext", picture: "copied" }) && !A.riskOf({ type: "pickcolor" }), "Read text and Pick a color: no risk tag");
const sys = A.systemPrompt(CAT);
ok(/- readtext: Read text\..*Gives: text \(text\)/.test(sys) && /- pickcolor: Pick a color\..*Gives: hex, rgb, hsl \(text\)/.test(sys), "the prompt names them and what they give");
console.log(n + " unit checks passed");

// 2. The page
if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, flushSave } = require("./lib/wait");
const pill = (id, steps) => ({ id, label: id, slot: "", input: "none", hint: "", steps });
const REGION = pill("p_region", [{ id: "s1", type: "screenshot", capture: "region" }, { id: "s2", type: "readtext" }, { id: "s3", type: "copy", text: "{result}" }]);
const READ = pill("p_read", [{ id: "s1", type: "screenshot" }, { id: "s2", type: "readtext" }, { id: "s3", type: "copy", text: "{result}" }]);
const COLOR = pill("p_color", [{ id: "s1", type: "pickcolor" }, { id: "s2", type: "copy", text: "{result}" }]);

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const settings = clone(DEFAULTS);
  settings.rings.find((r) => r.id === "text").pills.push(REGION, READ, COLOR);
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
  const fieldDD = (label) => p.locator(`.insp .field:has(> label:text-is("${label}")) .dd`).first();
  const opts = () => p.$$eval(".popup .opt", (o) => o.map((x) => x.querySelector(".grow").textContent));
  const run = async () => {
    await p.click(".ed-steps > .steps > .step:last-child > .step-head > .st-go");
    await skip();
    await p.waitForFunction(() => [...document.querySelectorAll(".ed-steps .st-go")].every((b) => !b.disabled) && !!document.querySelector(".ed-steps .step[data-run]:not([data-run='busy'])"));
  };
  const lines = () => texts(".insp .try-trace .tt-t");
  const shot = async (name) => { await p.mouse.move(0, 0); await p.screenshot({ path: path.join(out, name) }); };

  // 3. The step picker: Screen holds Screenshot, Read text, Pick a color, Render element
  await open("p_color");
  await p.click(".ed-steps .add-step");
  const groups = await texts(".insp .step-pick .gh h3"), screen = groups.indexOf("Screen");
  const inScreen = await p.$$eval(".insp .step-pick .sh-grid", (gs, k) => [...gs[k].querySelectorAll(".sc-l")].map((x) => x.textContent), screen);
  ok(inScreen.join("|").endsWith("Screenshot|Read text|Pick a color|Render element"), "Screen: " + inScreen.join("|"));
  await p.keyboard.press("Escape");

  // 4. Pick a color: no fields, gives the color (hex; rgb and hsl picked where used); Try it never opens the picker
  await open("p_color");
  await pickStep(0);
  ok((await p.textContent(".insp .ins-head b")) === "Pick a color" && (await texts(".insp .df-gives .gv-l")).join("|") === "Color", "Pick a color gives Color: " + (await texts(".insp .df-gives .gv-l")).join("|"));
  ok((await p.$$(".insp .df-in .field")).length === 0, "and asks for nothing");
  await run();
  await pickStep(0);
  ok((await lines()).join("|") === "Would let you pick a color on the screen", "Try it: " + (await lines()).join("|"));
  await shot("screen-steps-pickcolor.png");

  // 5. Screenshot: A region I drag, and Try it only says it would; so does Read text after it
  await open("p_region");
  await pickStep(0);
  await fieldDD("Capture").click();
  ok((await opts()).join("|") === "Screen under the cursor|Active window|All screens|A region I drag", "Capture: " + (await opts()).join("|"));
  await p.keyboard.press("Escape");
  ok((await card(0).locator(":scope > .step-head .step-sum").textContent()).includes("A region I drag"), "its card says A region I drag");
  await run();
  await pickStep(0);
  ok((await lines()).join("|") === "Would let you drag a region", "Try it: " + (await lines()).join("|"));
  await shot("screen-steps-region.png");
  await pickStep(1);
  ok((await lines()).join("|") === "Would read the region you drag", "Read text after it: " + (await lines()).join("|"));

  // 6. Read text: its picture (the latest screenshot, attached, copied), gives Screen text; Try it reads the screenshot
  await open("p_read");
  await pickStep(1);
  ok((await p.textContent(".insp .ins-head b")) === "Read text" && (await texts(".insp .df-gives .gv-l")).join("|") === "Screen text", "Read text gives Screen text");
  await fieldDD("Picture").click();
  ok((await opts()).join("|") === "Latest screenshot|Attached image|Copied image", "Picture: " + (await opts()).join("|"));
  await p.keyboard.press("Escape");
  await run();
  await pickStep(1);
  ok((await lines()).join("|") === "Read 28 characters", "Try it reads the screenshot: " + (await lines()).join("|"));
  await shot("screen-steps-readtext.png");
  await fieldDD("Picture").click();
  await p.click(".popup .opt:has(.grow:text-is('Copied image'))");
  ok((await saved("p_read", (x) => x.steps[1].picture === "copied")).steps[1].picture === "copied", "Copied image is saved as picture: copied");
  ok((await card(1).locator(":scope > .step-head .step-sum").textContent()).includes("Copied image"), "its card says Copied image");

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})().catch((e) => { console.error("FAIL: " + (e.stack || e)); process.exit(1); });
