// Branches: yesSteps / noSteps lanes on "If text…" and Ask AI steps. agent.js in Node, then the Settings page in
// Chromium (normalization through a fake host, the lanes in the pill panel and the agent's branching pill on the mock
// host). node tests/branching.test.js [screenshot dir]
const fs = require("fs");
const path = require("path");
const A = require(path.join(__dirname, "..", "settings", "agent.js"));
const { withPresets } = require("./lib/presets");
const shots = process.argv[2] || path.join(__dirname, "out");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const openStep = async (p, sel) => { const m = p.locator(sel).first(); if ((await m.getAttribute("aria-expanded")) !== "true") await m.click(); };   // the first step opens with the pill

const ex = (type, o) => Object.assign({ type }, o);
const CAT = {
  steps: [
    { type: "ai", title: "Ask AI", desc: "", example: ex("ai", { panel: true, model: "haiku", web: true, instruction: "", message: "{selection}" }) },
    { type: "if", title: "If text…", desc: "", example: ex("if", { source: "selection", test: "contains", values: [] }) },
    { type: "notify", title: "Show a message", desc: "", example: ex("notify", { text: "Done" }) },
    { type: "open", title: "Open a website", desc: "", example: ex("open", { url: "https://" }) },
  ],
  enums: {
    ifSource: ["selection", "prompt", "clipboard", "result"], ifTest: ["contains", "not-contains", "regex", "link", "empty", "longer"] },
  vars: ["selection", "prompt", "result"].map((name) => ({ name, label: name })),
  recipes: [], rules: [], slots: ["left", "right"], kind: "selection",
  models: [{ id: "haiku", name: "Haiku", provider: "anthropic", model: "claude-haiku-5-5" }, { id: "flash", name: "Gemini Flash", provider: "google", model: "gemini-3-flash" }],
  defaultModel: "haiku", rings: [], pill: null,
};

// The agent: specs, prompt, lanes in replies, the depth cap
ok(A.SPECS.if.fields.yesSteps.kind === "steps" && A.SPECS.ai.fields.noSteps.kind === "steps", "if and Ask AI take lanes");
ok(!/No branches/.test(A.SPECS.if.doc), "the if doc no longer says it can't branch");
const sys = A.systemPrompt(CAT);
ok(/- if: .*yesSteps: array of steps/.test(sys) && /- ai: .*noSteps: array of steps/.test(sys), "lanes are listed as fields");
ok(sys.includes('Link or summary: {"label":"Grab","steps":[{"type":"if"') && sys.includes('"yesSteps":[{"type":"open"'), "a branching example");
ok(sys.includes("otherwise Y") && sys.includes("3 levels"), "the rule for branches");
let r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "Check", steps: [{ type: "ai", questions: [{ kind: "yesno", text: "Scam?" }],
  yesSteps: [{ type: "notify", text: "Careful" }], noSteps: [{ type: "ai", model: "Gemini Flash", instruction: "Summarize." }, { type: "teleport" }] }] } }), { ...CAT, asked: "summarize it with Gemini Flash" });
ok(r.ok && r.pill.steps[0].yesSteps[0].text === "Careful" && r.pill.steps[0].noSteps.length === 1 && r.pill.steps[0].noSteps[0].model === "flash", "lanes are normalized like steps");
ok(r.warnings.some((w) => /teleport/.test(w)), "a bad step in a lane is reported");
const deep = (lvl) => ({ type: "if", test: "empty", yesSteps: lvl > 1 ? [deep(lvl - 1)] : [{ type: "notify", text: "deep" }] });
r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "Deep", steps: [deep(4)] } }), CAT);
const l3 = r.pill.steps[0].yesSteps[0].yesSteps[0];
ok(r.ok && l3.type === "if" && !("yesSteps" in l3), "lanes below the 3rd level are dropped");
ok(r.warnings.some((w) => /deeper than 3 levels/.test(w)), "with a warning");
r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "Q", steps: [{ type: "if", test: "empty", noSteps: [{ type: "ai", panel: true, model: "haiku" }] }] } }), CAT);
ok(r.pill.input === "prompt", "an answer step in a lane asks to type first");
r = A.parseReply(A.mockReply({ message: "if it's a link open it, otherwise summarize it", system: sys, modelId: "haiku" }, CAT.models), CAT);
ok(r.ok && r.pill.steps.length === 1 && r.pill.steps[0].test === "link" && r.pill.steps[0].yesSteps[0].type === "open" && r.pill.steps[0].noSteps[0].type === "ai" && r.pill.steps[0].noSteps[0].panel === true, "mock: link or summary");
console.log(n + " unit checks passed");

if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, flushSave } = require("./lib/wait");
const page = "file://" + path.join(__dirname, "..", "settings", "index.html") + "#still=1";
const top = ".ed-steps > .steps > .step";
const lane = (side, base = top) => `${base} > .lanes > .lane[data-side="${side}"]`;

(async () => {
  fs.mkdirSync(shots, { recursive: true });
  const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
  const errors = [];

  // Normalization through a fake Rondell host: lanes are kept to the 3rd level
  const q = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  q.on("pageerror", (e) => errors.push(e.message));
  await q.addInitScript(() => {
    window.__posts = [];
    const deep = (lvl) => ({ type: "if", source: "selection", test: "empty", yesSteps: lvl > 1 ? [deep(lvl - 1)] : [{ type: "notify", text: "deep" }] });
    const settings = { version: 3, providers: {}, models: [{ id: "haiku", name: "Haiku", provider: "anthropic", model: "claude-haiku-5-5" }],
      rings: [{ id: "t", name: "Text", tap: "ring", pills: [
        { id: "pb", label: "Branchy", slot: "left", steps: [
          // (an If: Ask Jev's check is an Ask AI asking Jev now, an AI step whose colour is Jev's)
          { type: "if", source: "selection", test: "link", yesSteps: [], noSteps: [{ type: "answer", model: "haiku", message: "Explain {selection}", web: false }] },   // (Show an answer from before: Ask AI in the chat panel)
          { type: "notify", text: "x", yesSteps: [{ type: "notify", text: "never" }] }] },
        { id: "pd", label: "Deep", slot: "right", steps: [deep(4)] }] }],
      rules: [{ id: "r", when: "text", ring: "t" }] };
    window.ipc = { postMessage: (t) => {
      const m = JSON.parse(t);
      window.__posts.push(m);
      const reply = (r) => setTimeout(() => window.settingsHost(r), 10);
      if (m.op === "load") reply({ op: "loaded", settings, defaults: null, env: [], monitors: [], icons: {} });
      if (m.op === "save") reply({ op: "saved", ok: true });
    } };
  });
  await q.goto(page);
  await q.waitForSelector(".rpill");
  const claude = await q.$eval(".rpill[data-id='pb']", (e) => e.style.getPropertyValue("--pc"));
  ok(claude === "#d97757", "a pill whose only AI step is in a lane takes that model's color: " + claude);
  await q.click(".rpill[data-id='pd']");
  ok((await q.$$(`${top} .lanes`)).length === 2 && (await q.$$(`${top} .step[data-depth='3']`)).length === 1, "the UI shows lanes down to the 3rd level only");
  await q.fill("#pillName", "Deeper");
  // the page saves an edit 400 ms after the change: flushSave saves it now
  await poll(async () => { await flushSave(q); return q.evaluate(() => window.__posts.some((m) => m.op === "save")); }, { what: "the pill's save" });
  const saved = (await q.evaluate(() => window.__posts)).filter((m) => m.op === "save").at(-1).settings;
  const [pb, pd] = saved.rings[0].pills;
  ok(pb.steps[0].noSteps[0].type === "ai" && pb.steps[0].noSteps[0].panel === true && !("yesSteps" in pb.steps[0]), "lanes are kept, empty ones dropped");
  ok(!("yesSteps" in pb.steps[1]), "a step that can't branch loses its lanes");
  const d3 = pd.steps[0].yesSteps[0].yesSteps[0];
  ok(d3.type === "if" && !("yesSteps" in d3), "lanes below the 3rd level are dropped on save");
  await q.close();

  // The pill panel on the mock host
  const p = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  await p.clock.install();   // time flows as usual; the builder's reply (600 ms) is stepped at once
  p.on("pageerror", (e) => errors.push(e.message));
  const saves = [];
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] save")) saves.push(await m.args()[1].jsonValue()); });
  // Armed before an action; `await wait()` after it gives the newest save since then that test accepts (the check that follows
  // is about it). The page saves an edit 400 ms after the change: flushSave saves it now.
  const nextSave = (test) => {
    const from = saves.length;
    return () => poll(async () => { await flushSave(p); return saves.slice(from).filter(test).at(-1); }, { what: "the save the check is about" });
  };
  const grab = (x) => x.rings.find((r) => r.id === "text").pills.find((q) => q.label === "Grab");
  const types = (list) => (list || []).map((x) => x.type).join();
  // the defaults with their presets (as a key makes them), and the Google key the builder needs
  const mockSettings = withPresets(JSON.parse(fs.readFileSync(path.join(__dirname, "..", "Rondell.defaults.json"), "utf8")));
  mockSettings.providers.google = { keySource: "env", env: "GEMINI_API_KEY", key: "" };
  await p.addInitScript((settings) => { window.rondellMock = { settings }; }, mockSettings);
  await p.goto(page);
  await p.waitForSelector(".nav-rings");
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  let wait = nextSave((x) => !!grab(x));
  await p.click(".sc-main:has-text('Link or summary')");
  await p.click(".toast:last-child .btn:has-text('Edit')");
  await p.waitForSelector(`${top} .lanes`);
  let s = await wait();
  const pill = () => grab(s);
  ok(pill().steps[0].yesSteps[0].type === "open" && pill().steps[0].noSteps[0].type === "ai" && pill().steps[0].noSteps[0].panel === true, "the recipe saves both lanes");
  ok((await p.textContent(`${top} > .step-head .step-sum`)) === "If · text is a link", "an If card reads its condition");
  ok((await p.$$eval(`${top} > .lanes > .lane > .lane-h .lane-l`, (e) => e.map((x) => x.textContent))).join() === "Yes,No", "two lanes, each named on its wire");
  ok((await p.$$(`${top} > .lanes > .lane > .lane-tail`)).length === 2 && !!(await p.$(`${top} > .lane-join`)) && !(await p.$(".lane-then, .lane-end")), "no Stop, Find files or Open a ring step ends a lane (the canvas reads no outcome): both flow back into the line at a dot");
  ok(pill().icon === "link" && await p.isVisible(".ed-pill svg.lic"), "a recipe's pill wears the recipe's icon, not a model logo");
  await p.click(".ic-pick");
  await p.click(".ic-tile[aria-label^='Auto']");
  ok(await p.isVisible(".ed-pill svg.logo"), "Auto: the pill's own settings show the lane's model logo");

  // Add an action to the no lane
  await p.click(`${lane("no")} .lane-add`);
  wait = nextSave((x) => types(grab(x).steps[0].noSteps) === "ai,notify");
  await p.click(".step-pick .sc-main:has-text('Show a message')");
  s = await wait();
  ok(pill().steps[0].noSteps.map((x) => x.type).join() === "ai,notify", "a step added to a lane is saved in it");
  ok(await p.isVisible(`${lane("no")} .step[data-depth='2'][data-open='true']`) && await p.isVisible(".insp .step-body .tpl-edit"), "and picks it: its fields in the inspector");
  await p.click(`${lane("no")} .step:last-child .step-main`);

  // Keyboard move within the lane, then drag into the other lane
  wait = nextSave((x) => types(grab(x).steps[0].noSteps) === "notify,ai");
  await p.focus(`${lane("no")} .step:last-child .grip`);
  await p.keyboard.press("ArrowUp");
  s = await wait();
  ok(pill().steps[0].noSteps.map((x) => x.type).join() === "notify,ai", "arrow keys move a step within its lane");
  wait = nextSave((x) => types(grab(x).steps[0].yesSteps) === "open,notify");
  await p.locator(`${lane("yes")} .lane-h .lane-l`).scrollIntoViewIfNeeded();
  await p.locator(`${lane("no")} .step:first-child .grip`).dragTo(p.locator(`${lane("yes")} .lane-h .lane-l`));
  s = await wait();
  ok(s && pill().steps[0].yesSteps.map((x) => x.type).join() === "open,notify" && pill().steps[0].noSteps.length === 1, "dragging onto a lane's label moves the step there");

  // Lanes nest to the 3rd level
  await p.click(`${lane("yes")} .lane-add`);
  await p.click(".step-pick .sc-main:has-text('If…')");
  const l2 = `${lane("yes")} > .steps > .step[data-depth='2']:last-child`;
  ok(await p.isVisible(`${l2} > .lanes`), "an If in a lane has lanes of its own");
  await p.click(`${l2} > .step-head .step-main`);
  await p.click(`${lane("no", l2)} .lane-add`);
  wait = nextSave((x) => (((grab(x).steps[0].yesSteps[2] || {}).noSteps || [])[0] || {}).type === "if");
  await p.click(".step-pick .sc-main:has-text('If…')");
  s = await wait();
  ok(await p.isVisible(`${l2} .step[data-depth='3']`) && !(await p.isVisible(`${l2} .step[data-depth='3'] .lanes`)), "an If on the 3rd level has none");
  ok(pill().steps[0].yesSteps[2].noSteps[0].type === "if", "the nested If is saved");
  // Lanes sit side by side under their step (yes left, no right), nested ones too; once wider than the canvas, it scrolls sideways
  const box = (sel) => p.$eval(sel, (e) => { const r = e.getBoundingClientRect(); return { l: r.left, r: r.right, t: r.top }; });
  const [y1, n1, y2, n2] = [await box(lane("yes")), await box(lane("no")), await box(lane("yes", l2)), await box(lane("no", l2))];
  ok(y1.r <= n1.l + 1 && Math.abs(y1.t - n1.t) < 1 && y2.r <= n2.l + 1 && Math.abs(y2.t - n2.t) < 1, "lanes side by side, nested ones too");
  ok(await p.$eval(".ed-canvas", (e) => e.scrollWidth > e.clientWidth), "the nested flow is wider than the canvas, which scrolls sideways");
  await p.setViewportSize({ width: 1360, height: 880 });
  await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
  await p.$eval(".ed-canvas", (e) => { const c = e.querySelector(".ed-pill"); e.scrollLeft = c.offsetLeft + c.offsetWidth / 2 - e.clientWidth / 2; });
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(shots, "settings-flow-nested.png") });
  await p.setViewportSize({ width: 1200, height: 900 });
  wait = nextSave((x) => grab(x).steps[0].yesSteps.length === 2);
  await p.click(`${l2} > .step-head button[aria-label^='Remove']`);
  s = await wait();
  ok(pill().steps[0].yesSteps.length === 2, "removing a step in a lane");

  // The If editor: no outcomes (a Stop step in a lane ends the pill)
  await openStep(p, `${top} > .step-head .step-main`);
  const outLabels = await p.$$eval(".insp .step-body label", (l) => l.map((x) => x.textContent).filter((t) => /^If /.test(t)));
  ok(!outLabels.length && !(await p.$(".insp label:has-text('Message if')")), "no If yes, If no or Message if yes: " + outLabels.join("|"));
  await p.click(`${top} > .step-head .step-main`);
  await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
  await p.locator(".pill-panel").scrollIntoViewIfNeeded();
  await p.$eval(".ed-canvas", (e) => { const c = e.querySelector(".ed-pill"); e.scrollLeft = c.offsetLeft + c.offsetWidth / 2 - e.clientWidth / 2; });
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(shots, "branch.png") });

  // Build with agent: a branching pill
  await p.click(".ed-back");
  await p.fill(".ag-in", "if it's a link open it, otherwise summarize it");
  await p.press(".ag-in", "Enter");
  await p.clock.runFor(1000);   // the mock builder answers after 600 ms
  await p.waitForSelector(".ag-draft");
  // the built pill opens in the editor as a draft, its lanes on the canvas
  ok((await p.$$(`${top} .lanes`)).length === 1 && (await p.$$(`${top} .lanes > .lane`)).length === 2, "the draft shows both lanes");
  ok((await p.textContent(`${top} .lane[data-side='no'] .step-sum`)).startsWith("Ask AI · "), "with their steps: " + await p.textContent(`${top} .lane[data-side='no'] .step-sum`));
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(shots, "agent-branch.png") });
  wait = nextSave((x) => x.rings.find((r) => r.id === "text").pills.filter((q) => q.label === "Grab").length === 2);
  await p.click(".ag-apply");
  s = await wait();
  const built = s.rings.find((r) => r.id === "text").pills.filter((x) => x.label === "Grab").at(-1);
  ok(built.steps[0].yesSteps[0].type === "open" && built.steps[0].noSteps[0].model === "fast" && !(await p.$(".ag-draft")) && (await p.$$(`${top} .lanes`)).length === 1, "Apply makes the branching pill, with its lanes, the editor still on it");
  await p.screenshot({ path: path.join(shots, "settings-branch-list.png") });

  // An If with only its Yes lane filled: at 1160 px the canvas can't hold two lanes of full cards, so every card narrows;
  // the lanes stay equal, the fork centred under the If, the Yes card and the No lane's + in view. At 1360 (the window's
  // size) the cards are full width.
  const yesOnly = JSON.parse(JSON.stringify(mockSettings));
  yesOnly.rings.find((r) => r.id === "text").pills.push({ id: "p_yes", label: "Yes only", slot: "", input: "none", hint: "",
    steps: [{ type: "if", id: "s1", source: "{selection}", test: "empty", yesSteps: [{ type: "notify", id: "s2", text: "Nothing selected" }] }] });
  const w = await browser.newPage({ viewport: { width: 1160, height: 760 } });
  w.on("pageerror", (e) => errors.push(e.message));
  await w.addInitScript((settings) => { window.rondellMock = { settings }; }, yesOnly);
  const fits = async () => {
    await w.goto("about:blank");
    await w.goto(page + "&page=rings&ring=text&edit=p_yes");
    await w.waitForSelector(`${top} > .lanes`);
    return w.evaluate((top) => {
      const r = (s) => document.querySelector(s).getBoundingClientRect(), cv = r(".ed-canvas"), mid = (b) => (b.left + b.right) / 2;
      const ifCard = r(`${top} > .step-head`), card = r(`${top} > .lanes > .lane[data-side="yes"] .step-head`), add = r(`${top} > .lanes > .lane[data-side="no"] .lane-add`);
      const [yes, no] = [...document.querySelectorAll(`${top} > .lanes > .lane`)].map((l) => Math.round(l.getBoundingClientRect().width));
      return { main: Math.round(ifCard.width), lane: Math.round(card.width), yes, no, fork: Math.abs(mid(ifCard) - mid(r(`${top} > .lanes`))) < 1,
        whole: [card, add].every((b) => b.left >= cv.left && b.right <= cv.right) };
    }, top);
  };
  let f = await fits();
  ok(f.main < 380 && f.lane < 330 && f.yes === f.no && f.fork && f.whole,
    "1160 px: narrower cards, equal lanes, the fork under the If, the Yes card and the No lane's + in the canvas: " + JSON.stringify(f));
  await w.setViewportSize({ width: 1360, height: 900 });
  f = await fits();
  ok(f.main === 380 && f.lane === 330 && f.yes === f.no && f.fork && f.whole, "1360 px: full-width cards: " + JSON.stringify(f));
  await w.close();
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
