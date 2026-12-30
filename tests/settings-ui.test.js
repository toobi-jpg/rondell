// Drives the Settings page in Chromium against its mock host: node tests/settings-ui.test.js [out dir]
const path = require("path");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { until, poll, pause, flushSave, answerLeave } = require("./lib/wait");
const { launch } = require("./lib/browser");
const { withPresets } = require("./lib/presets");
const { withOldRings } = require("./lib/stock-rings");
const out = process.argv[2] || path.join(__dirname, "out");
const page = "file://" + path.join(__dirname, "..", "settings", "index.html") + "#still=1";
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const openStep = async (p, sel) => { const m = p.locator(sel).first(); if ((await m.getAttribute("aria-expanded")) !== "true") await m.click(); };   // the first step opens with the pill
const goSection = async (p, name) => { await p.click("#nav .nav-b:has-text('Settings')"); await answerLeave(p); await p.click(`#nav .nav-ring:has-text('${name}')`); };   // Settings → a section

// Settings saved before Jev moved into pills and rings
const OLD = {
  version: 2, providers: {}, models: [{ id: "haiku", name: "Haiku", provider: "anthropic", model: "claude-haiku-5-5" }],
  rings: [
    { id: "text", name: "Text", tap: "ring", pills: [{ id: "p_scam", label: "Scam?", slot: "left", steps: [{ type: "jev", check: "chk_scam" }] },
      // instant yes/no (beforeAi) ran before the first answer step of prompt pills, unless the step said "off"
      { id: "p_ask", label: "Ask", slot: "right", input: "prompt", steps: [{ type: "answer", model: "haiku", message: "{prompt}" }] },
      { id: "p_off", label: "Off", slot: "top", input: "prompt", steps: [{ type: "answer", model: "haiku", jev: "off" }] },
      { id: "p_sum", label: "Sum", slot: "bottom", steps: [{ type: "answer", model: "haiku", message: "Summarize {selection}", jev: "on" }] },
      { id: "p_lane", label: "Lane", slot: "top-left", input: "prompt", steps: [{ type: "if", source: "prompt", test: "empty", yes: "stop", no: "stop",
        noSteps: [{ type: "answer", model: "haiku" }] }] }] },
    // step types Rondell no longer has: spelling and download
    { id: "code", name: "Code", tap: "ring", pills: [{ id: "p_spell", label: "Spelling", slot: "left", steps: [{ type: "spelling", model: "haiku" }] },
      { id: "p_dl", label: "Grab", slot: "right", steps: [{ type: "if", test: "link", yesSteps: [{ type: "download", format: "mp3" }], noSteps: [{ type: "download", format: "auto" }] }] },
      // and last / history (Open last answer, Open History), which load as Chat panel steps
      { id: "p_last", label: "Last", slot: "top", steps: [{ id: "s1", type: "last" }, { id: "s2", type: "history" }] },
      { id: "p_lanes", label: "Lanes", slot: "bottom", steps: [{ id: "s1", type: "if", test: "link", yesSteps: [{ id: "s2", type: "last" }], noSteps: [{ id: "s3", type: "history" }] }] }] },
  ],
  rules: [{ id: "r1", when: "text", ring: "text" }],
  jev: { beforeAi: true, checks: [
    { id: "chk_gate", trigger: "beforeAi", flow: [{ type: "gate", sure: 0.95, lanes: {} }] },
    { id: "chk_scam", trigger: "pill", flow: [{ type: "ask", kind: "noul", question: "Is it a scam?", sure: 0.7, lanes: { yes: [{ type: "show" }, { type: "stop" }], no: [] } }] },
    { id: "chk_code", trigger: "hotkey", flow: [{ type: "ask", kind: "noul", question: "Is it code?", lanes: { yes: [{ type: "ring", ring: "code" }], no: [] } }] },
  ] },
};

(async () => {
  require("fs").mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const p = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  const errors = [];
  p.on("pageerror", (e) => errors.push(e.message));
  const saves = [];   // what the mock host was asked to save
  let reading = 0;   // save lines still on their way into saves
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] save")) { reading++; saves.push(await m.args()[1].jsonValue()); reading--; } });
  // the edit's save at once (the page's 400 ms debounce skipped) and every save line before it read, then the last that passes
  // test among the saves from `from` on (a mark() taken before the action: a save from before it can't satisfy the check)
  const saved = async (test, from = 0) => {
    await flushSave(p);
    await poll(() => !reading, { what: "the mock host's save lines" });
    return poll(() => saves.slice(from).filter(test).at(-1), { what: "a save that passes " + String(test).slice(0, 120) });
  };
  // where the saves stand now: a pending edit is saved first and every save line read, so later saves are the action's own
  const mark = async () => {
    await flushSave(p);
    await poll(() => !reading, { what: "the mock host's save lines" });
    return saves.length;
  };
  await p.clock.install();   // time flows as usual; runFor skips the mock host's waits (Jev 450 ms, Try it 500 ms, download ticks)
  // the stock settings with an Anthropic key's presets (fast = Haiku, strong = Sonnet), so its AI steps have a model; the
  // Text ring less Reply, so the cards added below still leave it a free spot (10 at most)
  const stockSettings = withPresets(withOldRings(JSON.parse(require("fs").readFileSync(path.join(__dirname, "..", "Rondell.defaults.json"), "utf8").replace(/^﻿/, ""))));
  const stockText = stockSettings.rings.find((r) => r.id === "text");
  stockText.pills = stockText.pills.filter((x) => x.id !== "sel_reply");
  await p.addInitScript((settings) => { window.rondellMock = { ...(window.rondellMock || {}), settings }; }, stockSettings);
  await p.goto(page);
  await p.waitForSelector(".nav-rings");

  const nav = await p.$$eval("#nav .nav-b", (b) => b.map((x) => x.textContent.trim()));
  ok(nav.join("|") === "Models|Shortcuts|Settings", "on Rings the other three pages at the left's foot, no General and no Jev page: " + nav.join("|"));
  ok(await p.$(".side #nav") && !(await p.$(".nav-reset")), "the pages are on the left; Reset lives in Settings");
  // the two columns come from the page's own rules, not the mock's window frame (Rondell's window has no body.mock)
  ok(await p.evaluate(() => {
    document.body.classList.remove("mock");
    const s = document.querySelector(".side").getBoundingClientRect(), b = document.querySelector(".body").getBoundingClientRect();
    document.body.classList.add("mock");
    return s.right <= b.left + 1 && Math.abs(s.top - b.top) < 1;
  }), "the nav sits left of the page in Rondell's window too");
  // the shelf: a card adds its pill at the end of the ring; the toast's Edit opens it.
  const addCard = async (name) => {
    await p.click(`.sc-main:has-text("${name}")`, { position: { x: 20, y: 10 } });
    await p.click(".toast:last-child .btn:has-text('Edit')");
    await p.waitForSelector(".pill-panel .step-sum");
  };
  const back = async () => { await p.click(".ed-back"); await answerLeave(p); await p.waitForSelector(".ring-stage"); };
  // the click right after a drop isn't one: the page eats clicks for 80 ms after it (pills.js, the drag's up()); a timer
  // the page starts now ends after that one, on the page's own clock
  const afterDrop = () => p.evaluate(() => new Promise((r) => setTimeout(r, 80)));
  const tabs = () => p.$$eval(".nav-rings .nav-ring", (b) => b.map((x) => x.textContent));
  ok((await tabs()).join("|") === "File selected|Text selected|Nothing selected|Programs", "ring tabs in rule order (a ring no rule shows, after them)");
  ok((await p.textContent(".when .when-t")) === "Opens when files", "opens when for the first ring, in its sentence");
  await p.click(".when-edit");
  ok((await p.$eval(".when-pane .when-kind .dd-label", (e) => e.textContent)) === "Files", "the pane: its rule picks Files");
  // a files rule can name file types: saved as plain extensions, none = any file
  const fileTypes = ".when-pane .when-types";
  await p.fill(`${fileTypes} .ci-in`, "*.PDF, docx");
  await p.press(`${fileTypes} .ci-in`, "Enter");
  ok((await p.$$eval(`${fileTypes} .token .vt`, (c) => c.map((x) => x.textContent))).join() === "pdf,docx", "two file types as chips, as saved");
  ok((await p.textContent(".when .when-t")) === "Opens when pdf, docx files", "the sentence names them: " + (await p.textContent(".when .when-t")));
  const typed = await saved((s) => s.rules.some((r) => r.when === "files" && r.types));
  ok(typed && JSON.stringify(typed.rules.find((r) => r.when === "files").types) === '["pdf","docx"]', "types saved as extensions: " + JSON.stringify(typed && typed.rules));
  await p.screenshot({ path: path.join(out, "rings-file-types.png") });
  await p.click(`${fileTypes} .token button >> nth=0`);
  await p.click(`${fileTypes} .token button >> nth=0`);
  ok(await saved((s) => s.rules.some((r) => r.when === "files" && !("types" in r))), "no types: the key is left out");
  await p.screenshot({ path: path.join(out, "rings.png") });

  const order = ".when-pane .row:has(> .lab:text-is('Order'))";
  ok(await p.isDisabled(`${order} button:has-text('Earlier')`), "the first ring can't go earlier");
  await p.click(`${order} button:has-text('Later')`);
  ok((await tabs()).join("|") === "Text selected|File selected|Nothing selected|Programs", "Check later moves the ring");
  ok(await p.isVisible(".nav-rings .nav-ring.on:has-text('File selected')"), "moved ring stays selected");
  ok(await p.isEnabled(`${order} button:has-text('Earlier')`), "the pane stays open on the moved ring, which can now go earlier");
  await p.keyboard.press("Escape");
  ok(!(await p.$(".when-pane")), "Escape closes the pane");
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  ok(!(await p.$(".lk-ring .row:has(> .lab:text-is('Order'))")), "Edit ring has no Order row (it is the trigger's)");
  await p.click(".pane-tabs .seg-b:has-text('Add pill')");

  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await answerLeave(p);
  await p.click(".when-edit");
  await p.click(".when-add");
  await p.click(".when-pane .when-rule >> nth=1 >> .when-kind");
  await p.click(".popup .opt:has-text('Jev says yes to')");
  await p.fill(".when-q", "Is it code?");
  ok(!(await p.isVisible(".when-pane .help.warn[aria-label='Condition problem']")), "a Jev condition with its question has no note mark");

  await p.click(".rpill:has-text('Improve')");
  await p.waitForSelector(".pill-panel #pillName");
  ok((await p.inputValue("#pillName")) === "Improve" && !(await p.$(".ring-stage, .pane-tabs")) && await p.isVisible(".ed-top .ed-back"),
    "clicking a pill opens it in the editor, in place of the ring and its pane, a back button top left");
  await p.fill("#pillName", "Polish");
  ok(await p.isVisible(".ed-pill:has-text('Polish')"), "renaming shows on the preview");
  await p.screenshot({ path: path.join(out, "rings-pill.png") });
  await back();
  ok(await p.isVisible(".rpill:has-text('Polish')") && (await p.evaluate(() => document.activeElement.textContent)).includes("Polish"), "Back: the ring, focus on the pill");

  // The quick tap has its own slot under the ring (no circle in its centre): "Tap" and a full pill, label and icon, never a
  // circle; with no tap pill a small + in one glass pill with the label
  const tapSaved = (f) => saved((x) => f(x.rings.find((r) => r.name === "Text selected").tap));
  const slot = () => p.$eval(".tap-p", (e) => ({ w: e.offsetWidth, h: e.offsetHeight, text: e.textContent.trim(), svg: !!e.querySelector("svg"),
    dashed: getComputedStyle(e).borderStyle, cls: e.className, label: e.getAttribute("aria-label"), inStage: !!e.closest(".ring-stage"), only: e.classList.contains("only"),
    tag: e.closest(".tap-slot").querySelector(".tap-l").textContent, below: e.getBoundingClientRect().top >= document.querySelector(".ring-fit").getBoundingClientRect().bottom - 1 }));
  ok(!(await p.$(".ring-stage .tap-p, .tap-c")), "no quick tap in the ring's centre");
  let c = await slot();
  ok(c.cls.includes("empty") && c.dashed !== "dashed" && c.svg && c.text === "" && c.label.startsWith("Quick tap: opens the ring") && !c.inStage && c.below && c.tag === "Quick tap",
    "tap = ring: a +, under the ring, after the words Quick tap: " + JSON.stringify(c));
  ok(c.w === 44 && c.h === 32, "the + is small, inside the label's pill: " + c.w + " x " + c.h);
  // a folder pill (Open a ring or Bookmarks, alone) is never offered: a quick tap ignores it (rings.rs tap_pill)
  await p.evaluate(() => { const rg = S.settings.rings.find((r) => r.name === "Text selected");
    rg.pills.push({ id: "p_fold", label: "Folder", slot: "", steps: [{ type: "ring", ring: S.settings.rings[1].id }] }, { id: "p_bm", label: "Marks", slot: "", steps: [{ type: "bookmarks" }] },
      { id: "p_two", label: "Two steps", slot: "", steps: [{ type: "ring", ring: S.settings.rings[1].id }, { type: "notify", text: "x" }] }); refreshPills(); });
  await p.click(".tap-p");
  const offered = await p.$$eval(".popup .opt", (e) => e.map((x) => x.textContent));
  ok(!offered.some((t) => /^(Folder|Marks)\b/.test(t)) && offered.some((t) => t.startsWith("Two steps")), "the pick menu leaves out folder pills, not a pill that does more: " + offered.join("|"));
  await p.keyboard.press("Escape");
  await p.evaluate(() => { const rg = S.settings.rings.find((r) => r.name === "Text selected"); rg.pills = rg.pills.filter((q) => !["p_fold", "p_bm", "p_two"].includes(q.id)); refreshPills(); });
  await p.click(".tap-p");
  ok((await p.$$eval(".popup .opt", (e) => e.map((x) => x.textContent))).slice(-1)[0] === "New tap pill…", "the pick menu ends with New tap pill…");
  await p.click(".popup .opt:has-text('Polish')");
  c = await slot();
  ok(c.cls.includes("set") && c.svg && c.text === "Polish" && c.label === "Quick tap: Polish. Edit this pill" && c.w === 140 && c.h === 40 && !c.only,
    "tap = a pill: a full pill, its label and icon: " + JSON.stringify(c));
  await p.screenshot({ path: path.join(out, "rings-tap-pill.png") });
  await p.click(".tap-p");
  await p.waitForSelector(".pill-panel #pillName");
  ok((await p.inputValue("#pillName")) === "Polish", "clicking the tap opens its editor");
  await back();
  await p.click(".tap-p", { button: "right" });
  ok((await p.$$eval(".popup .opt", (e) => e.map((x) => x.textContent))).join("|") === "Edit|Replace…|Move to library|Copy command|Remove", "right-click: the pill menu, Edit, Replace…, Move to library, Copy command, Remove");
  await p.keyboard.press("Escape");
  // dragged into the ring: the ring has no tap pill
  await p.dragAndDrop(".tap-p", ".ring-stage .rpill >> nth=0");
  ok(!!(await tapSaved((t) => t === "ring")) && (await p.isVisible(".tap-p.empty")), "the tap dragged into the ring: no tap pill");
  const dragId = await p.getAttribute(".ring-stage .rpill:has-text('Polish')", "data-id");
  await p.dragAndDrop(".ring-stage .rpill:has-text('Polish')", ".tap-p");
  ok(!!(await tapSaved((t) => t === dragId)) && (await p.isVisible(".tap-p.set")) && !(await p.$(".ring-stage .rpill:has-text('Polish')")), "a ring pill dropped on the slot becomes the tap and leaves the ring");
  await p.dragAndDrop(".tap-p", ".ring-stage .rpill >> nth=0");
  await tapSaved((t) => t === "ring");
  await afterDrop();
  await p.click(".tap-p");
  await p.click(".popup .opt:has-text('New tap pill…')");
  ok((await p.textContent(".pane-head h2")) === "Quick tap" && await p.isVisible(".pane-head .pane-back") && !(await p.$(".pane-tabs")) && (await p.isVisible(".tap-p.picked")),
    "New tap pill… opens the shelf with a back button and its title, no tabs; the slot shows it is being set");
  await p.click(".sc-main:has-text('Is it a scam?')");
  const offRing = await saved((x) => { const r = x.rings.find((g) => g.name === "Text selected"), q = r.pills.find((y) => y.id === r.tap); return !!q && q.label.includes("Scam?") && q.slot === ""; });
  ok(!!offRing && (await p.getAttribute(".tap-p", "aria-label")).includes("Scam?"), "the card's pill is added off the ring and becomes the tap");
  ok(!(await p.$(".tap-row, .tpill")), "no Tap-only row under the ring");
  await p.click(".tap-p");
  await p.waitForSelector(".pill-panel #pillName");
  await p.click(".pill-panel .ed-acts button:has-text('Delete pill')");
  await p.waitForSelector(".ring-stage");
  ok(await p.isVisible(".tap-p.empty"), "deleting the tap pill puts the tap back to the ring");
  const tapArea = async () => {
    await p.evaluate(() => document.querySelector("#toasts").replaceChildren());
    const a = await p.locator(".ring-fit").boundingBox(), b = await p.locator(".tap-slot").boundingBox();
    return { x: a.x, y: a.y, width: a.width, height: b.y + b.height + 12 - a.y };
  };
  const shotEmpty = await p.screenshot({ clip: await tapArea() });
  await p.click(".tap-p");
  await p.click(".popup .opt:has-text('Polish')");
  await p.mouse.move(0, 0);
  const shotSet = await p.screenshot({ clip: await tapArea() });
  // settings-tap-slot.png: the same ring with no tap pill (left) and with one (right), the slot under it
  const both = await browser.newPage({ viewport: { width: 1000, height: 460 } });
  await both.setContent(`<body style="margin:0;background:#161514;display:flex;gap:24px;padding:16px"><img src="data:image/png;base64,${shotEmpty.toString("base64")}" style="width:48%"><img src="data:image/png;base64,${shotSet.toString("base64")}" style="width:48%">`);
  await both.screenshot({ path: path.join(out, "settings-tap-slot.png") });
  await both.close();

  ok(await p.isVisible(".pane-tabs") && !(await p.$(".sh-for, .sh-groups")), "back on the tabs: no 'adding to' bar, no category chips");
  await p.click(".sc-main:has-text('Is it a scam?')");
  const inRing = (await p.$$(".ring-stage .rpill")).length;
  ok(await p.isVisible(`.rpill.new[aria-label*=", ${inRing} of ${inRing}."]:has-text('Scam?')`), "the card's pill lands at the ring's end");
  await p.click(".toast:last-child .btn:has-text('Edit')");
  await p.waitForSelector(".pill-panel .step-sum");
  // (Ask Jev's check is an Ask AI asking Jev one question, named from its wording)
  ok((await p.textContent(".pill-panel .step-sum")) === "Ask AI · Is this message", "scam recipe: Ask AI and its question's name: " + (await p.textContent(".pill-panel .step-sum")));
  await openStep(p, ".pill-panel .step-main");
  ok((await p.textContent(".pill-panel .insp .q-row .nm")) === "Is this message" && (await p.$$(".jv-outs .dd")).length === 1 && !(await p.$(".insp label:text-is('If yes')")), "its question and Sure at; no If yes or If no");
  await p.screenshot({ path: path.join(out, "rings-jev-step.png") });
  require("fs").copyFileSync(path.join(out, "rings-jev-step.png"), path.join(out, "settings-rings-jev-step.png"));

  // Jev's "Answer it": the Quick yes/no recipe is a prompt pill, Ask AI's Answer it (a quick Ask AI asking Jev three
  // questions, one If on all three: store.rs answer_it) then the answer step
  await back();
  await addCard("Quick yes/no");
  const sums = await p.$$eval(".pill-panel .step-sum", (e) => e.map((x) => x.textContent));
  ok(sums[0] === "Ask AI · 3 questions" && sums.at(-1) === "Ask AI · Haiku · Chat panel","Quick yes/no: Jev, then the answer: " + sums.join(" | "));
  let quick = await saved((x) => x.rings.some((r) => r.pills.some((y) => y.label === "Ask" && y.steps[0] && y.steps[0].quick === true)));
  let qp = quick.rings.flatMap((r) => r.pills).find((y) => y.label === "Ask" && y.steps[0].quick === true);
  ok(qp.input === "prompt" && qp.steps[0].model === "jev" && JSON.stringify(qp.steps[0].input) === '["{prompt}","{selection}"]' && qp.steps[0].questions.map((q) => q.name).join() === "Yes or no question,Needs a lookup,Answer"
    && qp.steps[1].match === "all" && JSON.stringify(qp.steps[1].conds.map((c) => c.source + " " + c.test)) === JSON.stringify(["q1 is", "q2 is", "q3_confidence at-least"].map((x) => `${qp.steps[0].id}.${x}`))
    && qp.steps[2].type === "ai" && qp.steps[2].panel === true && !("jev" in qp.steps[2]), "saved: Answer it on Ask AI, one If on all three, then the answer step: " + JSON.stringify(qp.steps));
  const fieldIn = (label) => p.locator(`.pill-panel .field:has(> label:text-is("${label}"))`);
  await p.locator(".pill-panel .step-main").last().click();
  ok(!(await p.isVisible("label:text-is('Instant yes/no from Jev')")), "the answer step has no instant yes/no option");

  // Find on screen: a Ready-made prompt pill, Screenshot → Ask Jev (Find on screen) → Render element, then a Pick one and
  // an If that clicks the spot; no hint lines in their editors (more in tests/pill-editor.test.js)
  await back();
  await addCard("Find on screen");
  const fsSums = await p.$$eval(".pill-panel .step-sum", (e) => e.map((x) => x.textContent));
  ok(fsSums.slice(0, 4).join(" | ") === "Screenshot · Screen under the cursor | Ask AI · Found spot | Render element | Input · “Click it, Cancel”" && fsSums.at(-1) === "Click · Centre", "its steps: " + fsSums.join(" | "));
  const findPill = (s) => s.rings.flatMap((r) => r.pills).find((y) => y.label === "Find on screen");
  let found = findPill(await saved((s) => findPill(s)));
  ok(found.input === "prompt" && found.hint === "Where is…" && found.icon === "area-search"
    && JSON.stringify(found.steps.slice(0, 3)) === JSON.stringify([{ type: "screenshot", id: "s1" },
      { type: "ai", id: "s2", model: "jev", input: "{s1.picture}", questions: [{ id: "", kind: "find", name: "Found spot", text: "{prompt}" }] }, { type: "box", id: "s3", where: "{s2.spot}" }])
    && found.steps.slice(3).map((x) => x.type).join() === "ask,if" && found.steps[4].yesSteps[0].type === "click" && found.steps[4].yesSteps[0].where === "{s2.spot}",
    "saved: a prompt pill with the area-search icon, the three steps, then Click it: " + JSON.stringify(found));
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "settings-find-on-screen.png") });
  await openStep(p, ".pill-panel .step-main >> nth=0");
  ok((await p.textContent(".pill-panel .insp")).trim().startsWith("Screenshot") && await fieldIn("Capture").isVisible() && !(await p.$(".pill-panel .insp .hint")), "Screenshot: what it captures, no hint");
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "settings-step-screenshot.png") });
  await openStep(p, ".pill-panel .step-main >> nth=1");
  ok((await p.textContent(".pill-panel .insp .ins-head b")) === "Ask AI" && !(await p.$(".pill-panel .jv-mode")) && (await p.textContent(".pill-panel .insp .step-body > .field:first-child .dd-label")) === "Jev",
    "Find on screen: an Ask AI with a find question, Model Jev");
  ok((await p.textContent(".pill-panel .insp .q-row .nm")) === "Found spot" && !(await p.$(".pill-panel .jv-outs, .pill-panel .jv-tryrow, .pill-panel .ed-steps > .steps > .step:nth-child(2) .lane-l, .pill-panel .insp .hint")), "its question; no outcomes, Try box, lanes (only the If's) or hint");
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "settings-jev-find-on-screen.png") });
  await openStep(p, ".pill-panel .step-main >> nth=2");
  ok((await p.$$eval(".pill-panel .insp .df-rows .dtok .nm", (e) => e.map((x) => x.textContent))).join("|") === "Found spot" && !(await p.$(".pill-panel .insp .in-row"))
    && !(await fieldIn("Box").count()) && !(await p.$(".pill-panel .insp .tpl-edit, .pill-panel .insp .hint:not(.if-n > .hint)")), "Render element: Where is Find on screen's spot, no template field, no hint (a unit beside an input aside)");
  await p.click(".pill-panel .insp .more-b");   // its look is under More options
  // Its look: Colour (red, or your own), Thickness, Corners, Stays, Animation (Draw); missing = the defaults
  const inVal = (label) => fieldIn(label).locator("input").inputValue();
  const anim = ".pill-panel .bx-anim .chip";
  ok((await p.textContent(".pill-panel .bx-color .seg-b.on")) === "Red" && (await inVal("Thickness")) === "3" && (await inVal("Corners")) === "8" && (await inVal("Stays for")) === "5"
    && (await p.$$eval(anim, (b) => b.map((x) => x.textContent))).join("|") === "Draw|Fade|None" && (await p.textContent(`${anim}[aria-checked='true']`)) === "Draw",
    "the default look: red, 3, 8, 5 s, Draw");
  ok((await fieldIn("Stays for").locator(".hint").textContent()) === "seconds", "Stays for: seconds beside the input");
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "settings-step-show-box.png") });
  await fieldIn("Thickness").locator("input").fill("6");
  await fieldIn("Corners").locator("input").fill("0");
  await fieldIn("Stays for").locator("input").fill("2.5");
  await p.click(`${anim}:has-text('Fade')`);
  await p.$eval(".pill-panel .bx-color input", (e) => { e.value = "#22aaff"; e.dispatchEvent(new Event("input", { bubbles: true })); });
  found = findPill(await saved((s) => s === saves.at(-1) && findPill(s).steps[2].color === "#22aaff"));
  ok(found && JSON.stringify(found.steps[2]) === JSON.stringify({ type: "box", id: "s3", where: "{s2.spot}", thickness: 6, radius: 0, stays: 2.5, animation: "fade", color: "#22aaff" })
    && (await p.textContent(".pill-panel .bx-color .seg-b.on")).trim() === "", "saved as set: " + JSON.stringify(found && found.steps[2]));
  await fieldIn("Thickness").locator("input").fill("500");
  await fieldIn("Stays for").locator("input").fill("");
  await p.click(".pill-panel .bx-color .seg-b:has-text('Red')");
  await p.click(`${anim}:has-text('Draw')`);
  found = findPill(await saved((s) => s === saves.at(-1) && !("color" in findPill(s).steps[2])));
  ok(found && JSON.stringify(found.steps[2]) === JSON.stringify({ type: "box", id: "s3", where: "{s2.spot}", thickness: 20, radius: 0 }),
    "kept in range; cleared, Red and Draw are the defaults again (left out): " + JSON.stringify(found && found.steps[2]));
  await fieldIn("Thickness").locator("input").fill("3");
  await fieldIn("Corners").locator("input").fill("8");
  await p.evaluate(() => { window.rondellMock = { ...(window.rondellMock || {}), barText: "sign in button" }; });   // Find on screen asks what you type: Rondell's prompt bar sends it
  await p.click(".ed-steps > .steps > .step:last-child > .step-head > .st-go");   // Run on the last step: the whole pill
  await p.clock.runFor(400);   // the bar's answer (300 ms) runs it
  await p.clock.runFor(600);   // Run: the mock host answers 500 ms plus the run's own time later
  await p.waitForSelector(".try-trace li");
  await p.click(".ed-pill");   // the pill's card: every step's lines
  await p.waitForFunction(() => document.querySelectorAll(".try-trace li").length >= 3);
  const fsTry = await p.$$eval(".try-trace li .tt-t", (l) => l.map((x) => x.textContent));
  ok(fsTry[0] === "Took a screenshot of the screen under the cursor" && fsTry[1] === "Found · Confidence 85%" && fsTry[2] === "Drew a red box at 812, 340 (160×48)",
    "Try it runs the three steps: " + fsTry.join(" | "));
  await back();
  ok(!(await p.$(".scard:has-text('Google Translate') .dd")), "a card has no language: its pill gets the recipe's");
  await addCard("Google Translate");
  ok((await p.textContent(".pill-panel .step-sum")).startsWith("Open a website · translate.google.com/?sl=auto&tl=en"), "Google Translate opens it in English: " + await p.textContent(".pill-panel .step-sum"));
  await back();
  await addCard("History");
  ok((await p.textContent(".pill-panel .step-sum")) === "Chat panel · History", "History pill: a Chat panel step that shows the history");
  // Last answer (toggle): the recipe right after History (plain Last answer is only in presets); both build Chat panel steps
  // (no step types of their own)
  await back();
  if (await p.$(".tap-p.set")) { await p.dragAndDrop(".tap-p", ".ring-stage .rpill >> nth=0"); await afterDrop(); }   // (an empty slot offers New tap pill…)
  await p.click(".tap-p");
  await p.click(".popup .opt:has-text('New tap pill…')");
  const recipes = await p.$$eval(".sc-main", (b) => b.map((x) => x.textContent));
  const hi = recipes.findIndex((t) => t.startsWith("History"));
  ok(hi >= 0 && recipes[hi + 1].startsWith("Last answer (toggle)") && !recipes.some((t) => /^Last answer(?! \(toggle\))/.test(t)), "Last answer (toggle) next to History, no plain Last answer card: " + recipes.slice(hi, hi + 2).join(" | "));
  await addCard("Last answer (toggle)");
  ok((await p.textContent(".pill-panel .step-sum")).startsWith("Chat panel"), "Last answer (toggle) pill: a Chat panel step: " + (await p.textContent(".pill-panel .step-sum")));
  await p.click(".pill-panel .add-step");
  const types = await p.$$eval(".step-pick .sc-main", (b) => b.map((x) => x.textContent));
  ok(!types.some((t) => t.startsWith("Open History") || t.startsWith("Open last answer")) && types.some((t) => t.startsWith("Chat panel")),
    "the step picker has Chat panel, no Open History or Open last answer: " + types.join(" | "));
  await p.keyboard.press("Escape");
  const lastPill = await saved((s) => s.rings.some((r) => r.pills.some((x) => x.label === "Last answer")));
  ok(lastPill && lastPill.rings.some((r) => r.pills.some((x) => x.label === "Last answer" && x.steps.length === 1 && x.steps[0].type === "panel" && x.steps[0].action === "toggle" && !("what" in x.steps[0]))), "saved as a Chat panel step that opens the newest answer or closes the panel");

  await p.click("#nav >> text=Models");
  ok((await p.$$(".prow")).length === 6, "one row per provider, Local, Built-in and Jev included");
  await p.click(".prow:has-text('TypeSafe')");
  await p.click("#modInsp .seg-b:has-text('Paste')");
  ok((await p.textContent(".prow:has-text('TypeSafe') .prow-st")).includes("No key"), "status follows the key source");
  await p.screenshot({ path: path.join(out, "keys.png") });

  // Local models: an address on this PC only (localhost becomes 127.0.0.1), no key needed, the list asked through Rondell
  const lrow = ".prow:has-text('Local')", addr = "#modInsp input[aria-label='Local server address']";
  ok((await p.textContent(`${lrow} .prow-st`)) === "127.0.0.1:11434/v1", "a local server shows its address and needs no key");
  await p.click(lrow);
  ok((await p.textContent("#modInsp .seg-b.on")) === "No key", "no key by default");
  await p.fill(addr, "localhost:1234");
  await p.press(addr, "Tab");
  ok((await p.inputValue(addr)) === "http://127.0.0.1:1234/v1", "localhost becomes 127.0.0.1, and /v1 is added");
  ok((await saved((s) => s.providers.local.baseUrl === "http://127.0.0.1:1234/v1" && s.providers.local.keySource === "none")) !== null, "the address is saved");
  await p.fill(addr, "http://10.0.0.5:11434/v1");
  await p.press(addr, "Tab");
  ok((await p.inputValue(addr)) === "http://127.0.0.1:1234/v1" && (await p.$eval(`${addr} + .help.warn`, (m) => (m.hidden ? "" : m.title || m.dataset.tip))).includes("this PC") && await p.$eval(addr, (i) => i.classList.contains("warn")), "another host is refused: a mark after the field, its rim");
  await p.click("#modInsp button:has-text('Test')");
  await p.waitForSelector("#modInsp .test-res.ok");
  ok((await p.textContent("#modInsp .test-res")) === "Works · 3 models", "its models, without embedding models");
  await p.screenshot({ path: path.join(out, "settings-local.png") });
  await p.click(".models-sec > .btn:has-text('Add model')");
  ok((await p.getAttribute(".modal .mode-card:has-text('Local')", "aria-checked")) === "true" && (await p.textContent(".modal .seg[aria-label='Effort'] .seg-b.on")) === "Low",
    "Local's Add model opens the dialog set to Local, at Low");
  await p.click(".modal .mode-card:has-text('OpenAI')");   // switched off in the mock: no list to fetch
  await p.click(".modal .seg[aria-label='Effort'] .seg-b:has-text('High')");
  await p.click(".modal .mode-card:has-text('Local')");
  await p.click(".modal .mode-card:has-text('Google Gemini')");
  ok((await p.textContent(".modal .seg[aria-label='Effort'] .seg-b.on")) === "High", "leaving Local brings the effort back");
  await p.click(".modal .mode-card:has-text('Local')");
  await p.waitForSelector(".modal .pick-list .opt");
  ok((await p.textContent(".modal .seg[aria-label='Effort'] .seg-b.on")) === "Low" && ((await p.getAttribute(".modal .field-label:text-is('Effort')", "title")) || "").startsWith("Low turns thinking off"), "a local model starts with thinking off, and the Effort tooltip says so");
  await p.click(".modal .pick-list .opt:has-text('qwen3.5:0.8b')");
  await p.screenshot({ path: path.join(out, "settings-local-model.png") });
  await p.click(".modal button:has-text('Add model')");
  ok((await saved((s) => s.models.some((m) => m.provider === "local" && m.model === "qwen3.5:0.8b" && m.effort === "low"))) !== null, "the local model is saved");
  ok((await p.textContent("#modInsp .ins-head b")) === "Local" && await p.isVisible("#modInsp .prov-models .lrow:has-text('qwen3.5:0.8b')"), "its row is in Local's pane");

  // More providers: the compatible providers that are off fold under one row that opens them; one switched on is a row of
  // its own and a choice in the add-model dialog, its list asked through Rondell (by id, no embedding model)
  ok((await p.textContent(".more-b")) === "More providers12" && !(await p.$(".prow:has-text('Vercel')")), "the 12 that are off are folded");
  await p.$eval(".more-b", (e) => e.scrollIntoView({ block: "center" }));
  await p.screenshot({ path: path.join(out, "settings-providers.png") });
  await p.click(".more-b");
  ok((await p.$$(".more-provs .prow")).length === 12 && (await p.getAttribute(".more-b", "aria-expanded")) === "true", "More providers opens them");
  ok(await p.isVisible(".more-provs .prow:has-text('Vercel') svg.logo") && await p.isVisible(".more-provs .prow:has-text('NVIDIA') svg.logo"), "each with its logo");
  await p.$eval(".more-b", (e) => e.scrollIntoView({ block: "start" }));
  await p.screenshot({ path: path.join(out, "settings-providers-more.png") });
  await p.click(".more-provs .prow:has-text('Vercel')");
  await p.click("#modInsp .seg-b:has-text('Paste')");
  await p.fill("#modInsp input[type=password]", "vck-test");
  await p.click("#modInsp button:has-text('Test')");
  await p.waitForSelector("#modInsp .test-res.ok");
  ok((await p.textContent("#modInsp .test-res")) === "Works · 4 models", "its key checked through Rondell");
  ok((await saved((s) => s.providers.vercel.keySource === "paste" && /^mock-encrypted:/.test(s.providers.vercel.key))) !== null, "the key is saved like any other");
  await p.click("#nav >> text=Rings");
  await p.click("#nav >> text=Models");
  ok(await p.isVisible(".lg > .prow:has-text('Vercel')") && (await p.textContent(".more-b")) === "More providers11", "switched on, it's a row of its own");
  await p.click(".models-sec > .btn:has-text('Add model')");
  const provs = await p.$$eval(".modal .mode-card", (b) => b.map((x) => x.textContent));
  ok(provs.join() === "Anthropic,Google Gemini,OpenAI,Local,Built-in,Vercel AI Gateway", "the dialog offers the providers that are on: " + provs.join());
  await p.click(".modal .mode-card:has-text('Vercel')");
  await p.waitForSelector(".modal .pick-list .opt");
  const ids = await p.$$eval(".modal .pick-list .opt .grow", (b) => b.map((x) => x.textContent));
  ok(ids.join() === "anthropic/claude-sonnet-5.5,deepseek/deepseek-chat,google/gemini-3-pro,openai/gpt-5", "its models fill the picker by id, no embedding model: " + ids.join());
  ok((await p.textContent(".modal p.hint[role=status]")) === "4 models", "it says how many");
  // a provider switched off: the dialog's status line says why (a modal's error keeps its line), no mark
  await p.evaluate(() => { S.settings.providers.openai.keySource = "none"; delete S.modelLists.openai; });
  await p.click(".modal .mode-card:has-text('OpenAI')");
  ok((await p.textContent(".modal p.hint[role=status]")).startsWith("OpenAI is switched off, so the list can't load.") && await p.isVisible(".modal p.hint[role=status]") && !(await p.$(".modal .help.warn")),
    "a switched-off provider: its line says why, no mark");
  await p.click(".modal .mode-card:has-text('Vercel')");
  await p.waitForSelector(".modal .pick-list .opt");
  ok((await p.textContent(".modal p.hint[role=status]")) === "4 models", "another provider: its line");
  // A short window: the dialog stays inside it and its body scrolls
  // (the pointer off the list first: the page moves a hovered row's title to data-tip until the pointer leaves, and the
  // pointer left on Vercel ends up over a row once the list is in)
  await p.mouse.move(0, 0);
  const vp = p.viewportSize();
  await p.setViewportSize({ width: vp.width, height: 480 });
  const fit = await p.$eval(".modal", (m) => { const r = m.getBoundingClientRect(), b = m.querySelector(".modal-body"); return r.top >= 0 && r.bottom <= innerHeight && b.scrollHeight > b.clientHeight; });
  ok(fit, "the add-model dialog fits a short window, its body scrolling");
  await p.screenshot({ path: path.join(out, "settings-model-dialog-short.png") });
  await p.setViewportSize(vp);
  ok(await p.waitForFunction(() => [...document.querySelectorAll(".modal .pick-list .opt")].some((o) => o.textContent.includes("anthropic/") && (o.title || "").startsWith("Claude Sonnet")),
    null, { timeout: 5000 }).then(() => true, () => false), "with its names, in the tooltip");
  await p.click(".modal .pick-list .opt:has-text('anthropic/claude-sonnet-5.5')");
  ok((await p.inputValue(".modal input[maxlength='28']")) === "Sonnet", "a router's id is named by its model");
  await p.click(".modal button:has-text('Add model')");
  ok((await saved((s) => s.models.some((m) => m.provider === "vercel" && m.model === "anthropic/claude-sonnet-5.5"))) !== null, "the model is saved");
  // Variable picks the name the provider's own tools read (Hugging Face: HF_TOKEN)
  const pe = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  await pe.addInitScript(() => { window.rondellMock = { env: [{ name: "GROQ_API_KEY", set: false }, { name: "HF_TOKEN", set: true }] }; });
  await pe.goto(page);
  await pe.click("#nav >> text=Models");
  await pe.click(".more-b");
  const hrow = ".more-provs .prow:has-text('Hugging Face')";
  await pe.click(hrow);
  await pe.click("#modInsp .seg-b:has-text('Variable')");
  ok((await pe.textContent(`${hrow} .prow-st`)) === "HF_TOKEN", "Hugging Face's variable is picked: " + (await pe.textContent(`${hrow} .prow-st`)));
  await pe.close();

  // Built-in models: the catalog's chat models and the embedder (for rules) and Voice input with the one this PC is recommended, a download
  // with its progress, Cancel and Resume, then Ready and its switch; a downloaded chat model is offered in the add-model dialog
  const brow = (name) => `.brow[aria-label='${name}']`, rt = "[aria-label='Runtime']";
  await p.waitForSelector(".brow");
  ok(!(await p.$(".b-list .folder-row, .b-list " + rt)), "Built-in models lists only models: the folder and the runtime are System's");
  // each model once, no group titles; what else it does as badges after its name ("Used for": the job works without it)
  const badges = () => p.$$eval(".b-list > .brow", (rs) => rs.map((r) => r.querySelector(".nm").textContent + ": " + [...r.querySelectorAll(".b-tags .badge")].map((b) => b.textContent).join()).join(" | "));
  ok((await badges()) === "Qwen3.5 4B: Recommended,Used for Find files | Qwen3.5 2B: Used for Find files,Used for chat titles | Qwen3.5 0.8B: Minimal | Multilingual E5 small: Used for Find files,Used for rules | Voice input: ",
    "one row per model, its jobs as badges (the 2B and 4B translate searches; the 2B is this PC's small model): " + (await badges()));
  ok(!(await p.$(".b-list .lg-label, .b-list .badge:has-text('Required')")) && (await p.$$eval(".b-tags .badge", (b) => b.filter((x) => x.textContent.startsWith("Used for")).every((x) => x.title.startsWith(x.textContent + ". ")))),
    "the shared badge, its tooltip saying why; nothing says Required (Find files and rules work without the embedding model)");
  // at the window's own size (1360) every badge shows whole; at its narrowest whole badges that fit, the others hidden,
  // a lone first one cut with an ellipsis; nothing overlaps
  const vp0 = p.viewportSize();
  await p.setViewportSize({ width: 1360, height: vp0.height });
  const whole = await p.$$eval(".b-tags .badge", (b) => b.filter((x) => x.getBoundingClientRect().top !== x.parentElement.getBoundingClientRect().top || x.scrollWidth > x.clientWidth + 1).map((x) => x.textContent).join());
  ok(whole === "", "at the window's size every badge shows whole: " + whole);
  await p.setViewportSize({ width: 900, height: vp0.height });
  const narrow = await p.$$eval(".b-tags", (t) => t.every((x) => {
    const r = x.getBoundingClientRect(), shown = [...x.children].filter((b) => b.getBoundingClientRect().top === r.top), row = x.closest(".brow").getBoundingClientRect();
    return r.right <= row.right && shown.every((b, i) => (i === 0 || b.scrollWidth <= b.clientWidth + 1) && getComputedStyle(b).textOverflow === "ellipsis" && b.getBoundingClientRect().right <= r.right + 0.5);
  }));
  ok(narrow, "a narrow window: the badges stay inside their row, whole or ending in an ellipsis");
  await p.setViewportSize(vp0);
  ok((await p.textContent(`${brow("Multilingual E5 small")} .b-meta`)) === "132 MB · MIT", "the embedder's size in MB");
  ok((await p.textContent(`${brow("Qwen3.5 4B")} .b-rec`)) === "Recommended" && (await p.textContent(`${brow("Qwen3.5 0.8B")} .badge`)) === "Minimal", "the one for this PC is recommended; 0.8B is the minimal one");
  ok((await p.textContent(`${brow("Qwen3.5 2B")} .b-meta`)) === "1.9 GB · Apache-2.0" && (await p.getAttribute(`${brow("Qwen3.5 2B")} .b-lic`, "href")).startsWith("https://huggingface.co/Qwen/"), "its size and a link to its licence");
  // the mock's download ticks on the page's clock (one of 14 every 90 ms): held between ticks, it can't finish before Cancel
  await pause(p);
  await p.click(`${brow("Qwen3.5 2B")} button:has-text('Download')`);
  await p.clock.runFor(3 * 90);
  await until(p, () => +(document.querySelector(".brow[data-id='qwen3.5-2b'] .progress") || { getAttribute: () => 0 }).getAttribute("aria-valuenow") >= 20, null, { polling: 50, what: "the 2B download at 20 %" });
  ok(await p.isVisible(`${brow("Qwen3.5 2B")} .b-cancel`), "a download shows its progress and Cancel");  await p.click(`${brow("Qwen3.5 2B")} .b-cancel`);
  await p.clock.resume();
  await p.waitForSelector(`${brow("Qwen3.5 2B")} button:has-text('Resume')`);
  ok(/^\d+%$/.test(await p.textContent(`${brow("Qwen3.5 2B")} .prow-st`)), "Cancel keeps what came: Resume");
  await p.click(`${brow("Qwen3.5 2B")} button:has-text('Resume')`);
  await p.clock.runFor(14 * 90);   // the rest of its ticks
  await p.waitForSelector(`${brow("Qwen3.5 2B")} .switch`, { timeout: 10000 });
  ok((await p.textContent(`${brow("Qwen3.5 2B")} .prow-st`)) === "Ready", "downloaded: Ready");
  await p.evaluate(() => { window.rondellMock = { ...(window.rondellMock || {}), builtinTick: 400 }; });
  await pause(p);   // held at 5 of 14 ticks for the screenshot
  await p.click(`${brow("Qwen3.5 4B")} button:has-text('Download')`);
  await p.clock.runFor(5 * 400);
  await until(p, () => +(document.querySelector(".brow[data-id='qwen3.5-4b'] .progress") || { getAttribute: () => 0 }).getAttribute("aria-valuenow") >= 35, null, { polling: 50, what: "the 4B download at 35 %" });
  await p.evaluate(() => document.querySelector(".b-list").scrollIntoView({ block: "center" }));
  await p.screenshot({ path: path.join(out, "settings-builtin.png") });
  await p.click(`${brow("Qwen3.5 4B")} .b-cancel`);
  await p.clock.resume();
  await p.waitForSelector(`${brow("Qwen3.5 4B")} button:has-text('Resume')`);
  ok((await p.getAttribute(`${brow("Qwen3.5 4B")} .b-rec`, "title")) === "For this PC: 63.7 GB · NVIDIA GeForce RTX 4070 12 GB", "Recommended says for what");
  // Settings → System → Built-in models: the models folder row (a full path or empty; a shared folder's files aren't
  // removed from here) and the runtime with its licences
  await goSection(p, "System");
  const fd = ".sys-models .folder-row", sysRt = `.sys-models ${rt}`;
  await p.waitForSelector(fd);
  ok((await p.$eval(".sys-models", (l) => l.closest("section").querySelector(".gh").textContent)) === "Built-in models" && (await p.$$eval(".sys-models > .lrow .nm", (e) => e.map((x) => x.textContent))).join() === "Models folder,Runtime,Free memory",
    "System's Built-in models group: the folder, the runtime and Free memory");
  ok((await p.textContent(`${fd} .prow-st`)) === "This PC", "the models are on this PC");
  ok((await p.textContent(`${sysRt} .prow-st`)) === "llama.cpp b12008", "the runtime came with the first download");
  // Free memory (builtin.unload): a dropdown at Normal, its label's ? says what it does; a pick is saved and stays
  // through a builtinStatus repaint; normalize keeps soon / normal / late
  const fm = ".sys-models .lrow:has(.nm:text-is('Free memory'))";
  ok((await p.textContent(`${fm} .dd`)).trim() === "Normal" && /memory/.test(await p.getAttribute(`${fm} .nm + .help.at-label`, "title")) && !(await p.getAttribute(`${fm} .nm`, "title")) && (await p.getAttribute(`${fm} .dd`, "aria-labelledby")) === "unloadLbl",
    "Free memory shows Normal, labelled by its name, whose ? says what it does");
  await p.click(`${fm} .dd`);
  ok((await p.$$eval(".popup .opt", (o) => o.map((x) => x.textContent.trim()))).join() === "Sooner,Normal,Later" && !(await p.$(".popup .dd-sec .dd-h, .popup h3")), "its choices: Sooner, Normal, Later; no heading");
  let fmFrom = await mark();
  await p.click(".popup .opt:has-text('Sooner')");
  ok((await saved((s) => s.builtin && s.builtin.unload === "soon", fmFrom)) !== null && (await p.textContent(`${fm} .dd`)).trim() === "Sooner", "a pick is saved: builtin.unload soon");
  await p.evaluate(() => S.paintSysModels());
  ok((await p.textContent(`${fm} .dd`)).trim() === "Sooner" && (await p.$$(".sys-models > .lrow")).length === 3, "a repaint keeps it, still last");
  ok(await p.evaluate(() => ["soon", "late", "normal", "Soon", 1, undefined].map((u) => normalize({ ...clone(S.defaults), builtin: { modelsDir: "", off: [], unload: u } }).builtin.unload).join()) === "soon,late,normal,normal,normal,normal",
    "normalize: builtin.unload is soon, normal or late, else normal");
  fmFrom = await mark();
  await p.click(`${fm} .dd`);
  await p.click(".popup .opt:has-text('Normal')");
  ok((await saved((s) => s.builtin && s.builtin.unload === "normal", fmFrom)) !== null, "back to Normal");
  await p.click(fd);
  ok((await p.getAttribute(".insp", "aria-label")) === "Models folder" && (await p.getAttribute(fd, "class")).includes("sel") && (await p.$$(".canvas .lrow.sel")).length === 1, "the folder's row picks it: its path in the pane");
  const dirIn = ".insp input[aria-label='Models folder']";
  await p.fill(dirIn, "Models");
  await p.press(dirIn, "Tab");
  ok((await p.$eval(".insp .tip-in .help.warn", (m) => !m.hidden && (m.title || m.dataset.tip))).startsWith("A full path") && await p.$eval(dirIn, (i) => i.classList.contains("warn")), "a folder must be a full path: a mark after the field, its rim");
  await p.fill(dirIn, "\\\\server\\share\\Models");
  await p.press(dirIn, "Tab");
  ok((await saved((s) => s.builtin && s.builtin.modelsDir === "\\\\server\\share\\Models")) !== null, "a shared folder is saved");
  await p.waitForFunction(() => (document.querySelector(".sys-models .folder-row .prow-st") || {}).textContent === "\\\\server\\share\\Models");
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "settings-system-models.png") });
  await p.click(`${sysRt} button:has-text('Licenses')`);
  ok((await p.textContent(".modal .b-notices")).includes("llama.cpp") && (await p.textContent(".modal .b-notices")).includes("MIT License"), "Licenses shows the notices");
  await p.click(".modal button:has-text('Close')");
  await p.click(".canvas .lrow:has-text('Your languages')");
  ok((await p.getAttribute(".insp", "aria-label")) === "Your languages" && await p.isVisible(".insp .langs-list"), "Your languages picks its list again");
  await p.click("#nav >> text=Models");
  await p.waitForSelector(".brow");
  ok(!(await p.locator(`${brow("Qwen3.5 2B")} .b-del`).count()), "a shared folder's models aren't deleted from here");
  await goSection(p, "System");
  await p.click(fd);
  let from = await mark();
  await p.fill(dirIn, "");
  await p.press(dirIn, "Tab");
  ok((await saved((s) => s.builtin && s.builtin.modelsDir === "", from)) !== null, "empty: the default folder again");
  await p.click(".canvas .lrow:has-text('Your languages')");
  await p.click("#nav >> text=Models");
  // The add-model dialog: Built-in lists what's downloaded, named as in the catalog, at Low
  await p.click(".prow[data-prov='builtin']");
  await p.click(".models-sec > .btn:has-text('Add model')");
  await p.waitForSelector(".modal .pick-list .opt");
  ok((await p.$$eval(".modal .pick-list .opt:not(:disabled) .grow", (o) => o.map((x) => x.textContent))).join("|") === "Qwen3.5 2B", "only the downloaded model can be picked");
  ok((await p.textContent(".modal .seg[aria-label='Effort'] .seg-b.on")) === "Low", "a built-in model starts with thinking off");
  await p.click(".modal .pick-list .opt:has-text('Qwen3.5 2B')");
  ok((await p.inputValue(".modal input[maxlength='28']")) === "Qwen3.5 2B", "named as in the catalog");
  await p.screenshot({ path: path.join(out, "settings-builtin-model.png") });
  await p.click(".modal button:has-text('Add model')");
  ok((await saved((s) => s.models.some((m) => m.provider === "builtin" && m.model === "qwen3.5-2b" && m.effort === "low"))) !== null, "the built-in model is saved");
  ok(await p.isVisible("#modInsp .prov-models .lrow:has-text('Qwen3.5 2B')"), "its row is in Built-in's pane");
  // Off keeps its files; Delete asks first
  await p.click(`${brow("Qwen3.5 2B")} .switch`);
  await p.click(`${brow("Qwen3.5 2B")} .b-del`);
  ok((await p.textContent(".modal h2")) === "Delete Qwen3.5 2B?", "Delete asks first");
  await p.click(".modal button:has-text('Delete')");
  await p.waitForSelector(`${brow("Qwen3.5 2B")} button:has-text('Download')`);
  // A download that fails says why under its row, and can go on later
  await p.evaluate(() => { window.rondellMock = { ...(window.rondellMock || {}), builtinFail: true, builtinTick: 30 }; });
  await p.click(`${brow("Qwen3.5 0.8B")} button:has-text('Download')`);
  await p.waitForSelector(`${brow("Qwen3.5 0.8B")} .help.warn`);
  ok((await p.$eval(`${brow("Qwen3.5 0.8B")} .help.warn`, (m) => m.previousElementSibling.matches(".nm") ? m.title || m.dataset.tip : "")).includes("Are you online?") && (await p.isVisible(`${brow("Qwen3.5 0.8B")} button:has-text('Resume')`)), "a failed download says why, and can resume");
  await p.evaluate(() => { delete window.rondellMock.builtinFail; });
  ok(errors.length === 0, "no page errors so far: " + errors.join(" | "));

  // "the selection is …": a condition Rondell checks on this PC; without the embedding model the note says what it adds
  const bi = (await saved((s) => s.models.some((m) => m.provider === "builtin"))).models.find((m) => m.provider === "builtin");
  await p.click("#nav >> text=Rings");
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await p.click(".when-edit");
  await p.click(".when-add");
  const lastRule = ".when-pane .when-rule >> nth=-1";
  await p.click(`${lastRule} >> .when-kind`);
  ok((await p.$$eval(".popup .opt", (o) => o.map((x) => x.textContent))).join("|") === "Anything|Nothing selected|Files|Any text|Text with words|A link|An email address|A phone number|A street address|A date or time|Math|Code|In another language|Ordinary text|Text that fits a pattern|Jev says yes to", "one flat list, the kinds of text picks of their own");
  await p.click(".popup .opt:has-text('A phone number')");
  ok((await saved((s) => s.rules.some((r) => r.when === "kind" && r.kind === "phone" && r.ring === "text"))) !== null, "saved as kind: phone");
  await p.waitForFunction(() => { const m = document.querySelector(".when-pane .help.warn[aria-label='Condition problem']:not([hidden])"); return !!m && !!m.closest(".when-what") && (m.title || m.dataset.tip) === "For addresses and better guesses, download Multilingual E5 small under Models."; });
  await p.mouse.move(0, 0);
  await (await p.$(".when-pane")).screenshot({ path: path.join(out, "settings-rules-kind.png") });
  // Rondell fetches the model for the rule by itself: the mark says so while it comes, and goes once it's here
  const kindNote = () => p.$eval(".when-pane .help.warn[aria-label='Condition problem']", (m) => (m.hidden ? "" : m.title || m.dataset.tip));
  const e5was = await p.evaluate(() => { const x = S.builtin.models.find((m) => m.role === "embed"); window.settingsHost({ op: "builtinProgress", model: x.id, phase: "model", got: 0, total: 0 }); return x.id; });
  ok((await kindNote()) === "Multilingual E5 small is downloading, for addresses and better guesses.", "the model comes: " + (await kindNote()));
  await p.evaluate((id) => window.settingsHost({ ...S.builtin, id: null, models: S.builtin.models.map((m) => (m.id === id ? { ...m, state: "installed" } : m)) }), e5was);
  ok((await kindNote()) === "", "here: nothing to say, was: " + (await kindNote()));
  // Only Jev answers a yes/no condition: no model on this PC is offered
  await p.click(`${lastRule} >> .when-kind`);
  const kinds = await p.$$eval(".popup .opt", (o) => o.map((x) => x.textContent));
  ok(kinds.filter((k) => k.includes("says yes to")).join("|") === "Jev says yes to", "only Jev checks: " + kinds.join("|"));
  await p.click(".popup .opt:has-text('Jev says yes to')");
  await p.fill(`${lastRule} >> .when-q`, "Is it a complaint?");
  ok(!(await p.isVisible(`${lastRule} >> .help.warn[aria-label='Only Jev']`)), "Jev's condition: no problem shown");
  // a saved rule naming a model (the engine refuses it) shows as it is, with the problem in its row, until Jev is picked
  await p.evaluate((id) => { S.settings.rules.find((r) => r.question === "Is it a complaint?").model = id; touch(); paintTrigger(); }, bi.id);
  ok((await p.textContent(`${lastRule} >> .when-kind`)).includes("Qwen3.5 2B says yes to"), "the condition names its model");
  ok((await p.$eval(`${lastRule} >> .help.warn[aria-label='Only Jev']`, (m) => m.title || m.dataset.tip)) === "Only Jev answers yes/no checks: pick Jev", "its row's mark says the engine refuses it");
  await p.mouse.move(0, 0);
  await (await p.$(".when-pane")).screenshot({ path: path.join(out, "settings-rules-only-jev.png") });
  ok((await saved((s) => s.rules.some((r) => r.when === "jev" && r.model === bi.id && r.question === "Is it a complaint?"))) !== null, "kept as saved, not rewritten");
  await p.click(`${lastRule} >> .when-kind`);
  await p.click(".popup .opt:has-text('Jev says yes to')");
  ok((await saved((s) => s.rules.some((r) => r.when === "jev" && !("model" in r) && r.question === "Is it a complaint?"))) !== null && !(await p.isVisible(`${lastRule} >> .help.warn[aria-label='Only Jev']`)), "picking Jev clears it");
  // An Ask AI asking Jev: a model on this PC in its Model writes (only Jev decides), so no If yes, If no or Sure at
  await p.click(".rpill:has-text('Scam?')");
  await p.waitForSelector(".pill-panel .step-sum");
  await openStep(p, ".pill-panel .step-main");
  const checkWith = p.locator(`.pill-panel .field:has(> label:text-is("Model"))`);
  ok((await checkWith.textContent()).includes("Jev"), "Model: Jev by default");
  await checkWith.locator(".dd").click();
  await p.click(".popup .opt:has-text('Qwen3.5 2B')");
  await checkWith.filter({ hasText: "Qwen3.5 2B" }).waitFor();
  ok((await p.$$(".pill-panel .jv-outs .dd")).length === 0 && await p.isVisible(".pill-panel .field:has(> label:text-is('System prompt'))"), "a model on this PC writes: no If yes, If no or Sure at");
  const scam = await saved((s) => s.rings.some((r) => r.pills.some((x) => x.label === "Scam?" && x.steps[0].model === bi.id && !x.steps[0].questions)));
  ok(scam !== null, "the step saves its model, without questions");
  await p.mouse.move(0, 0);
  await p.evaluate(() => document.querySelector(".pill-panel .step").scrollIntoView({ block: "start" }));
  await p.screenshot({ path: path.join(out, "settings-jev-check-with.png") });
  from = await mark();
  await checkWith.locator(".dd").click();
  await p.click(".popup .opt >> nth=0");   // Jev, first
  ok((await p.$$(".pill-panel .jv-outs .dd")).length === 1 && (await saved((s) => s.rings.some((r) => r.pills.some((x) => x.label === "Scam?" && x.steps[0].model === "jev")), from)) !== null, "back to Jev: Sure at again, Jev saved");
  await back();

  await goSection(p, "Chat panel");
  const pin = "button.switch[aria-labelledby='pinLbl']";
  ok((await p.textContent("#pinLbl")) === "Pinned", "Chat panel: pinned");
  ok((await p.getAttribute(pin, "aria-checked")) === "true", "on by default");
  await p.click(pin);
  ok((await saved((s) => s.panel.pinned === false && !("closeOnClickOutside" in s.panel))) !== null, "turning it off is saved");
  from = await mark();
  await p.click(pin);
  ok((await saved((s) => s.panel.pinned === true, from)) !== null, "and on again");
  // Intelligent UI (panel.openui): off by default, its ? says what it does and that it costs tokens
  const rich = "button.switch[aria-labelledby='richLbl']";
  // its preview: off, the Markdown answers; on, live, one answer with OpenUI's line chart (axis labels, line, legend), fitting the panel
  const ouParts = () => p.$$eval(".ap-prev .qs-body .qs-lc", (e) => e.map((c) => [...c.querySelectorAll("svg text")].map((t) => t.textContent).join(" ")
    + " | " + c.querySelectorAll("svg path.ln").length + " | " + c.querySelector(".qs-lg").textContent).join());
  ok((await ouParts()) === "" && (await p.$$(".ap-prev .qs-a ul")).length === 1, "Intelligent UI off: the preview shows the Markdown answers");
  ok((await p.textContent("#richLbl")) === "Intelligent UI" && (await p.getAttribute(rich, "aria-checked")) === "false", "Intelligent UI, off by default");
  ok(/tables, charts.*more tokens/.test(await p.$eval(".lrow:has(#richLbl) .help", (b) => b.title || b.dataset.tip)), "its help sentence");
  from = await mark();
  await p.click(rich);
  ok((await saved((s) => s.panel.openui === true, from)) !== null, "turning it on saves panel.openui");
  ok((await ouParts()) === "0 20K 40K 60K 80K 100K 2015 2017 2019 2021 2023 2025 Year | 1 | Average price (USD)" && (await p.$$(".ap-prev .qs-a ul")).length === 0, "on: the preview draws the Intelligent UI answer at once");
  await p.mouse.move(5, 5);
  if (out) await p.screenshot({ path: path.join(out, "settings-rich-answers.png") });
  await (await p.$(".canvas")).screenshot({ path: path.join(out, "settings-intelligent-ui-preview-dark.png") });
  ok(await p.$eval(".ap-prev .qs-body", (b) => b.lastElementChild.getBoundingClientRect().bottom <= b.getBoundingClientRect().bottom), "the whole answer and its meta line fit the panel");
  await p.click(".mode-card:has-text('Light')");
  await p.waitForSelector(".ap-prev[data-theme='light'] .qs-lc");
  await p.mouse.move(5, 5);
  await (await p.$(".canvas")).screenshot({ path: path.join(out, "settings-intelligent-ui-preview-light.png") });
  await p.click(".mode-card:has-text('System')");
  from = await mark();
  await p.click(rich);
  ok((await saved((s) => s.panel.openui === false, from)) !== null, "and off again");
  ok((await ouParts()) === "" && (await p.$$(".ap-prev .qs-a ul")).length === 1, "off: the Markdown answers are back");
  // Source icons (panel.favicons): on by default, its ? names Google; off saves false and the preview shows the letters
  const favSw = "button.switch[aria-labelledby='favLbl']";
  const favShown = () => p.$$eval(".ap-prev .qs-fav svg", (l) => l.filter((s) => getComputedStyle(s).display !== "none").length);
  ok((await p.textContent("#favLbl")) === "Source icons" && (await p.getAttribute(favSw, "aria-checked")) === "true" && (await favShown()) === 4, "Source icons, on by default: the preview's favicons");
  ok(/Google/.test(await p.$eval(".lrow:has(#favLbl) .help", (b) => b.title || b.dataset.tip)), "its help sentence");
  from = await mark();
  await p.click(favSw);
  ok((await saved((s) => s.panel.favicons === false, from)) !== null, "turning it off saves panel.favicons false");
  ok((await favShown()) === 0 && (await p.$$eval(".ap-prev .qs-fav i", (l) => l.map((i) => i.textContent).join(""))) === "msms", "off: the preview's sources show their letters");
  await p.mouse.move(5, 5);
  await p.screenshot({ path: path.join(out, "settings-source-icons.png") });
  from = await mark();
  await p.click(favSw);
  ok((await saved((s) => s.panel.favicons === true, from)) !== null, "and on again");
  // Keep ready (panel.keepReady): off by default, its ? says it opens faster and its memory; on and off are saved
  const readySw = "button.switch[aria-labelledby='readyLbl']";
  ok((await p.textContent("#readyLbl")) === "Keep ready" && (await p.getAttribute(readySw, "aria-checked")) === "false", "Keep ready, off by default");
  ok(/opens faster.*100 MB/.test(await p.$eval(".lrow:has(#readyLbl) .help", (b) => b.title || b.dataset.tip)), "its help sentence");
  from = await mark();
  await p.click(readySw);
  ok((await saved((s) => s.panel.keepReady === true, from)) !== null, "turning it on saves panel.keepReady");
  await p.mouse.move(5, 5);
  await p.screenshot({ path: path.join(out, "chat-keep-ready.png") });
  from = await mark();
  await p.click(readySw);
  ok((await saved((s) => s.panel.keepReady === false, from)) !== null, "and off again");
  // Your languages: Windows' until you pick; a pick keeps them and adds one, Same as Windows goes back
  await goSection(p, "System");
  ok((await p.textContent(".langs-b")) === "German, English · Windows", "Windows' languages to start with");
  ok((await p.$eval(".langs-b", (b) => b.title)).includes("Find files searches in each."), "its tooltip says Find files uses them too");
  const langOn = () => p.$$eval(".langs-list .opt[aria-checked='true']", (o) => o.map((x) => x.textContent));
  ok((await p.$$(".langs-list .opt")).length === 21 && (await langOn()).join("|") === "German|English", "21 languages, Windows' checked");
  ok((await p.$$eval(".langs-list .opt", (o) => o.slice(0, 2).map((x) => x.textContent))).join("|") === "German|English"
    && (await p.$eval(".langs-list", (e) => e.scrollTop)) === 0, "the ones in use first, at the top");
  await p.screenshot({ path: path.join(out, "settings-languages.png") });
  await p.click(".langs-list .opt:has-text('Finnish')");
  ok((await saved((s) => JSON.stringify(s.languages) === '["de","en","fi"]')) !== null, "a pick is saved with the others");
  ok((await p.textContent(".langs-b")) === "German, English, Finnish", "the row names them");
  from = await mark();
  await p.click(".insp-foot .btn:has-text('Same as Windows')");
  ok((await saved((s) => Array.isArray(s.languages) && s.languages.length === 0, from)) !== null && (await p.textContent(".langs-b")) === "German, English · Windows", "Same as Windows: none saved");
  await goSection(p, "Chat panel");
  await (await p.$(".insp")).screenshot({ path: path.join(out, "settings-answer-panel.png") });
  ok(!(await p.isVisible("text=Instant yes/no")) && !(await p.$(".jv-gate")), "Settings has no instant yes/no: it's a Jev step now");
  await goSection(p, "Theme");
  await p.evaluate(() => document.querySelector(".th-card").scrollIntoView({ block: "center" }));
  await p.screenshot({ path: path.join(out, "settings-settings-theme.png") });

  // Settings: its sections are listed under it as the rings are under Rings, each a page of its own
  const secs = () => p.$$eval("#nav .nav-secs .nav-ring", (b) => b.map((x) => x.textContent.trim()));
  ok((await secs()).join("|") === "Chat panel|Notes|Theme|File search|Media|System|Backup|About", "the sections under Settings: " + (await secs()));
  ok((await p.getAttribute("#nav .nav-b[aria-current='page']", "data-key")) === "page:settings" && (await p.textContent(".page-head h2")) === "Theme", "the page's title is the section's");
  ok(!!(await p.$(".th-card")) && !(await p.$("#pinLbl, .fs-card, .sys-card")), "a section shows only its own page");
  const onRow = async () => p.$eval(".nav-ind", (i) => { const r = i.getBoundingClientRect(), b = document.querySelector("#nav .nav-ring.on").getBoundingClientRect(); return Math.abs(r.top - b.top) < 1 && Math.abs(r.left - b.left) < 1; });
  await until(p, () => { const r = document.querySelector(".nav-ind").getBoundingClientRect(), b = document.querySelector("#nav .nav-ring.on").getBoundingClientRect(); return Math.abs(r.top - b.top) < 1 && Math.abs(r.left - b.left) < 1; },
    null, { what: "the nav's highlight on the section" });
  ok(await onRow() && (await p.textContent("#nav .nav-ring.on")) === "Theme", "the highlight lands on the section");
  ok(await p.$eval("#nav .nav-secs", (e) => e.classList.contains("nav-rings") && getComputedStyle(e.querySelector(".nav-ring")).paddingLeft === "10px"), "built as the rings are, plain rows padded 10");
  await goSection(p, "Backup");
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "settings-settings-backup.png") });
  ok(!!(await p.$(".sys-card .nav-reset")) && !(await p.$(".th-card")) && (await p.textContent(".page-head h2")) === "Backup", "Backup: the settings file and Reset");
  await p.click("#nav .nav-b:has-text('Settings')");
  ok((await p.textContent("#nav .nav-ring.on")) === "Chat panel" && !!(await p.$("#pinLbl")), "Settings itself opens the first section");
  await p.focus("#nav .nav-ring.on");
  await p.keyboard.press("ArrowDown");
  ok((await p.evaluate(() => document.activeElement.textContent)) === "Notes", "the arrow keys move along the sections");
  await p.click("#nav .nav-b:has-text('Models')");
  ok(!(await p.$("#nav .nav-secs")), "the sections close under another page");
  const od = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  await od.goto(page + "&page=general");
  await od.waitForSelector("#nav .nav-secs");
  ok((await od.textContent("#nav .nav-b[aria-current='page']")) === "Settings" && !!(await od.$("#pinLbl")), "an old page=general opens Settings");
  await od.close();
  await goSection(p, "Chat panel");
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "settings-settings-answer.png") });
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));

  // Old Jev checks move into the pill step and a ring rule; instant yes/no becomes a Jev step in mode "answer" before the
  // answer step of prompt pills; all of it is saved
  const q = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  q.on("pageerror", (e) => errors.push(e.message));
  await q.addInitScript((old) => {
    window.ipc = { postMessage: (s) => {
      const m = JSON.parse(s);
      if (m.op === "load") setTimeout(() => window.settingsHost({ op: "loaded", settings: old, defaults: null, env: [], monitors: [], icons: {} }), 10);
      if (m.op === "save") { window.__saved = m.settings; setTimeout(() => window.settingsHost({ op: "saved", ok: true }), 10); }
    } };
  }, OLD);
  await q.goto(page);
  await q.waitForSelector(".nav-rings");   // loaded: the migration's save is pending (400 ms debounce)
  await flushSave(q);
  await q.waitForFunction(() => window.__saved, null, { timeout: 5000 });
  const s = await q.evaluate(() => window.__saved);
  const st = s.rings.find((r) => r.id === "text").pills[0].steps[0];
  // (then Ask AI, as any Check: its question the step's one yes or no question, Sure at a percent)
  ok(st.type === "ai" && st.questions[0].text === "Is it a scam?" && st.sure === 70 && JSON.stringify((st.yesSteps || []).map(({ id, ...x }) => x)) === JSON.stringify([{ type: "notify", text: "{s1.decision}" }, { type: "stop" }]) && !st.noSteps && !("yes" in st) && !st.check, "pill step gets its question: " + JSON.stringify(st));
  ok(s.rules[0].when === "jev" && s.rules[0].question === "Is it code?" && s.rules[0].ring === "code", "hotkey check becomes a ring rule");
  ok(!("jev" in s), "nothing about Jev stays global");
  const code = (id) => s.rings.find((r) => r.id === "code").pills.find((x) => x.id === id);
  const noIds = (steps) => JSON.parse(JSON.stringify(steps, (k, v) => (k === "id" && /^s[1-9]\d*$/.test(v) ? undefined : v)));   // the ids every step gets, checked in data-flow.test.js
  const stock = require(path.join(__dirname, "..", "Rondell.defaults.json")).rings.find((r) => r.id === "ai").pills.find((x) => x.id === "sel_spelling");
  // (the old step keeps its own model; panel false is the same as none; key order aside)
  const canon = (steps) => JSON.stringify(noIds(steps).map((x) => Object.fromEntries(Object.entries(x).filter(([k, v]) => !(k === "panel" && v === false)).sort())));
  const want = stock.steps.map((x) => (x.type === "ai" ? { ...x, model: "haiku" } : x));
  ok(canon(code("p_spell").steps) === canon(want), "a spelling step becomes the stock Spelling pill's ai step and paste: " + JSON.stringify(code("p_spell").steps));
  ok(JSON.stringify(noIds(code("p_dl").steps[0].yesSteps)) === JSON.stringify([{ type: "run" }])
    && JSON.stringify(noIds(code("p_dl").steps[0].noSteps)) === JSON.stringify([{ type: "run" }, { type: "stop" }]), "a download step becomes an unfilled Run a program, in lanes too (an old If's no stops after its lane): " + JSON.stringify(code("p_dl").steps));
  ok(!/yt-dlp/i.test(JSON.stringify(s)), "nothing in the normalized settings runs yt-dlp");
  const NEWEST = { id: "s1", type: "panel", action: "open" }, HIST = { id: "s2", type: "panel", action: "open", what: "history" };
  ok(JSON.stringify(code("p_last").steps) === JSON.stringify([NEWEST, HIST]), "last / history become Chat panel steps that open the newest answer / the history, ids kept: " + JSON.stringify(code("p_last").steps));
  const ln = code("p_lanes").steps[0];
  ok(JSON.stringify(ln.yesSteps) === JSON.stringify([{ ...NEWEST, id: "s2" }]) && JSON.stringify(ln.noSteps) === JSON.stringify([{ ...HIST, id: "s3" }, { type: "stop", id: "s4" }]), "in an If's lanes too: " + JSON.stringify([ln.yesSteps, ln.noSteps]));
  const pillOf = (id) => s.rings.find((r) => r.id === "text").pills.find((x) => x.id === id);
  // (Answer it: Ask AI's, store.rs answer_it)
  const answerItOf = (steps) => steps[0].type === "ai" && steps[0].quick === true && steps[1].type === "if" && steps[1].conds && { ...steps[1].conds[2], yes: (steps[1].yesSteps || []).map((x) => x.type).join() };
  const [, , ans] = pillOf("p_ask").steps, { instruction, ...rest } = ans || {};
  const sureIf = answerItOf(pillOf("p_ask").steps);
  ok(sureIf && sureIf.test === "at-least" && sureIf.n === 95 && sureIf.yes === "notify,stop" && JSON.stringify(noIds(rest)) === JSON.stringify({ type: "ai", model: "haiku", message: "{prompt}", panel: true, web: true }),
    "beforeAi: Answer it right before the answer step, with the old sureness");
  ok(!instruction, "an old answer step (loaded as Ask AI in the chat panel) has no system prompt of its own: the standard one");
  ok(pillOf("p_off").steps.length === 1 && !("jev" in pillOf("p_off").steps[0]), "an answer step that said off: no Jev step, its jev goes");
  ok(pillOf("p_sum").steps.length === 1 && !("jev" in pillOf("p_sum").steps[0]), "a pill without typed input: no Jev step (the gate ran only from the prompt bar)");
  ok(JSON.stringify(pillOf("p_lane").steps[0].noSteps.map((x) => x.type)) === '["ai","if","ai","stop"]' && pillOf("p_lane").steps[0].noSteps[0].quick === true, "an answer step in a lane gets it in that lane");
  ok(s.rings[0].id === "code", "rings follow the rule order");
  ok(s.panel.pinned === true && !("closeOnClickOutside" in s.panel), "an older file starts pinned; closeOnClickOutside goes");
  const ON = { version: 2, providers: {}, models: OLD.models, rules: [{ id: "r1", when: "text", ring: "text" }], jev: { beforeAi: false, sure: 0.8 },
    rings: [{ id: "text", name: "Text", tap: "ring", pills: [{ id: "p_on", label: "On", slot: "left", input: "prompt", hint: "",
      steps: [{ type: "notify", text: "hi" }, { type: "answer", model: "haiku", message: "{prompt}", jev: "on" }] }] }] };
  const q2 = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  q2.on("pageerror", (e) => errors.push(e.message));
  await q2.addInitScript((old) => {
    window.ipc = { postMessage: (s) => {
      const m = JSON.parse(s);
      if (m.op === "load") setTimeout(() => window.settingsHost({ op: "loaded", settings: old, defaults: null, env: [], monitors: [], icons: {} }), 10);
      if (m.op === "save") { window.__saved = m.settings; setTimeout(() => window.settingsHost({ op: "saved", ok: true }), 10); }
    } };
  }, ON);
  await q2.goto(page);
  await q2.waitForSelector(".nav-rings");
  await flushSave(q2);
  await q2.waitForFunction(() => window.__saved, null, { timeout: 5000 });
  const s2 = await q2.evaluate(() => window.__saved);
  const noStd = (steps) => steps.map(({ instruction, ...x }) => x);   // the standard system prompt, checked above
  const on = s2.rings[0].pills[0].steps, onSure = answerItOf(on.slice(1));
  ok(JSON.stringify(noIds(noStd([on[0], on[3]]))) === JSON.stringify([{ type: "notify", text: "hi" }, { type: "ai", model: "haiku", message: "{prompt}", panel: true, web: true }])
    && onSure && onSure.n === 80 && on.length === 4 && !("jev" in s2), "an answer step's jev on: Answer it right before it, General off");
  // Windows in a language Rondell can't tell apart: named, kept first and kept when you add one (as Rondell reads it)
  const jp = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  jp.on("pageerror", (e) => errors.push(e.message));
  const jpSaves = [];
  jp.on("console", async (m) => { if (m.text().startsWith("[mock host] save")) jpSaves.push(await m.args()[1].jsonValue()); });
  await jp.addInitScript(() => { window.rondellMock = { languages: ["ja"] }; });
  await jp.goto(page);
  await goSection(jp, "System");
  ok((await jp.textContent(".langs-b")) === "Japanese · Windows", "an unsupported Windows language is named, not hidden");
  ok((await jp.textContent(".langs-list .opt >> nth=0")) === "Japanese" && (await jp.getAttribute(".langs-list .opt >> nth=0", "aria-checked")) === "true", "and listed first, checked");
  await jp.click(".langs-list .opt:has-text('German')");
  await flushSave(jp);
  await poll(() => jpSaves.some((s) => JSON.stringify(s.languages) === '["ja","de"]'), { what: "the save with ja and de" });
  ok(jpSaves.some((s) => JSON.stringify(s.languages) === '["ja","de"]'), "a pick keeps it");

  // The one dropdown: 34 px rows, the check in its own column at the left, then the icon,
  // then the name; the keyboard path; a search header above 7 rows; an app's exe in its tooltip
  const dd = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  dd.on("pageerror", (e) => errors.push(e.message));
  await dd.goto(page);
  await dd.waitForSelector(".nav-rings");
  await goSection(dd, "Chat panel");
  const keep = "button.dd[aria-labelledby='keepLbl']";
  await dd.click(keep);
  const geo = await dd.$$eval(".popup .opt", (os) => os.map((o) => {
    const r = o.getBoundingClientRect(), c = o.querySelector(".ck").getBoundingClientRect(), n = o.querySelector(".grow").getBoundingClientRect();
    return { h: Math.round(r.height), ck: Math.round(c.left - r.left), w: Math.round(c.width), name: Math.round(n.left - c.right), sel: o.getAttribute("aria-selected"), vis: getComputedStyle(o.querySelector(".ck > *")).visibility };
  }));
  ok(geo.length === 4 && geo.every((g) => g.h === 34), "rows are 34 px: " + JSON.stringify(geo));
  ok(geo.every((g) => g.ck === 10 && g.w === 20 && g.name === 9), "the check has its own 20 px column at the left, the name after it: " + JSON.stringify(geo));
  ok(geo.every((g) => (g.sel === "true") === (g.vis === "visible")) && geo[1].sel === "true", "only the picked row (90 days) shows its check");
  ok(!(await dd.$(".popup .search")) && !(await dd.$(".popup.rich")) && (await dd.$eval(".popup", (e) => e.offsetWidth)) >= 200, "four rows: no search, a plain list at least 200 px wide");
  ok(!(await dd.$(".popup.kbd")), "opened with the pointer: no focus ring");
  await dd.keyboard.press("Escape");
  ok(!(await dd.$(".popup")) && (await dd.evaluate(() => document.activeElement.getAttribute("aria-labelledby"))) === "keepLbl", "Escape closes it, focus back on the trigger");
  await dd.keyboard.press("ArrowDown");
  ok(await dd.$(".popup.kbd .opt.act[aria-selected='true']") && (await dd.evaluate(() => document.activeElement.textContent)) === "90 days", "Down opens it from the keyboard: focus and the ring on the picked row");
  await dd.keyboard.press("ArrowDown");
  ok((await dd.evaluate(() => document.activeElement.textContent)) === "1 year" && (await dd.$$(".popup .opt.act")).length === 1, "Down moves to the next row");
  await dd.keyboard.press("Enter");
  ok(!(await dd.$(".popup")) && (await dd.textContent(keep)) === "1 year" && (await dd.evaluate(() => document.activeElement.getAttribute("aria-labelledby"))) === "keepLbl", "Enter picks it and closes, focus back on the trigger");
  await dd.keyboard.press("Enter");
  await dd.hover(".popup .opt >> nth=0");
  ok(!(await dd.$(".popup.kbd")), "the pointer clears the focus ring");
  await dd.keyboard.press("Escape");
  // more than 7 rows (16 here): a search header that filters, Enter picks the first match
  await dd.click("#nav .nav-b:has-text('Rings')");
  await dd.click(".nav-rings .nav-ring:has-text('Text')");
  await dd.click(".when-edit");
  await dd.click(".when-add");
  const newRule = ".when-pane .when-rule >> nth=-1";
  await dd.click(`${newRule} >> .when-kind`);
  ok((await dd.$$(".popup .opt")).length === 16 && (await dd.evaluate(() => document.activeElement.closest(".search") !== null)), "sixteen conditions (Anything first): a search header, focused");
  ok((await dd.$eval(".popup .search", (e) => Math.round(e.getBoundingClientRect().height))) === 40 && await dd.$(".popup.rich"), "a 40 px header; a list with search is the wide one");
  await dd.keyboard.type("phone");
  ok((await dd.$$eval(".popup .opt", (o) => o.map((x) => x.textContent))).join() === "A phone number", "typing filters the rows");
  await dd.keyboard.type("zz");
  ok((await dd.textContent(".popup .dd-empty")) === "No match.", "nothing left: No match.");
  await dd.keyboard.press("Backspace");
  await dd.keyboard.press("Backspace");
  await dd.keyboard.press("Enter");
  ok((await dd.textContent(`${newRule} >> .when-kind`)) === "A phone number", "Enter picks the first match");
  // the player: an icon column after the check, the exe in the row's tooltip, never a second line
  await goSection(dd, "Media");
  await dd.click(".player-b");
  await dd.waitForSelector(".popup .opt:has-text('Spotify')");
  const sp = await dd.$eval(".popup .opt[title='spotify.exe']", (o) => {
    const r = o.getBoundingClientRect(), i = o.querySelector(".opt-ico").getBoundingClientRect();
    return { name: o.textContent, ico: Math.round(i.left - r.left), h: Math.round(r.height), w: Math.round(o.closest(".popup").getBoundingClientRect().width) };
  });
  ok(sp.name === "Spotify" && sp.ico === 39 && sp.h === 34 && sp.w === 328, "an app's row: its icon in the column after the check, its exe in the tooltip, 328 px wide: " + JSON.stringify(sp));
  await dd.close();
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
