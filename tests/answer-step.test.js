// Ask AI shown in the chat panel (what the answer step was) in Settings (mock host): System prompt (empty = the standard
// one, core/answers STANDARD_SYSTEM) and Prompt, Show in the chat panel with its own switches, the picker's Show an answer,
// an old answer step loading as it (migrateAnswer, store.rs migrate_answer); Settings → Chat panel keeps answers for panel.keepDays.
// node tests/answer-step.test.js [out dir]
const path = require("path");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, until, pause, flushSave } = require("./lib/wait");
const { launch } = require("./lib/browser");
const { withPresets } = require("./lib/presets");
const { withOldRings, oldStock } = require("./lib/stock-rings");
const out = process.argv[2];
const page = "file://" + path.join(__dirname, "..", "settings", "index.html") + "#still=1";
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const goSection = async (p, name) => { await p.click("#nav .nav-b:has-text('Settings')"); await p.click(`#nav .nav-ring:has-text('${name}')`); };   // Settings → a section
const openStep = async (p, sel) => { const m = p.locator(sel).first(); if ((await m.getAttribute("aria-expanded")) !== "true") await m.click(); };   // the first step opens with the pill

(async () => {
  const browser = await launch(chromium, { fast: true });   // (#still=1: nothing endless moves)
  const p = await browser.newPage({ viewport: { width: 1200, height: 1000 } });
  const errors = [];
  p.on("pageerror", (e) => errors.push(e.message));
  // Rondell's host, loading the defaults (their presets as a key makes them) plus a step with an unknown layout and a bad
  // keepDays; the text ring's Ask on the standard answer (an empty System prompt)
  const defaultsText = require("fs").readFileSync(path.join(__dirname, "..", "Rondell.defaults.json"), "utf8");
  const settings = withPresets(withOldRings(JSON.parse(defaultsText)));
  settings.rings.find((r) => r.id === "text").pills.find((x) => x.id === "sel_ask").steps[0].instruction = "";
  settings.panel.keepDays = "x";
  settings.panel.view = "huge";
  const titleStd = settings.panel.titlePrompt;
  delete settings.panel.titlePrompt;   // a file from before answer titles
  // the files ring's Ask as an older file has it: a Show an answer step with the standard prompt spelled out, no message
  // and no web (Rust's STANDARD_SYSTEM: core/answers/tests.rs checks state.js ANSWER_STANDARD agrees)
  const jsStd = require("./lib/settings-source")().match(/const ANSWER_STANDARD = '([^']*)'/)[1];
  settings.rings.find((r) => r.id === "files").pills[0].steps[0] = { type: "answer", id: "s1", model: "strong", files: true, instruction: jsStd + "\n", layout: "huge", continue: "yes" };
  settings.rings.find((r) => r.id === "files").pills[0].dontAskFiles = "yes";   // only true turns the question off
  await p.addInitScript((settings) => {
    window.__posts = [];
    window.ipc = { postMessage: (t) => {
      const m = JSON.parse(t);
      window.__posts.push(m);
      const reply = (r) => setTimeout(() => window.settingsHost(r), 10);
      if (m.op === "load") reply({ op: "loaded", settings, defaults: null, env: [], monitors: [], icons: {} });
      if (m.op === "save") reply({ op: "saved", ok: true });
    } };
  }, settings);
  await p.goto(page);
  await p.waitForSelector(".nav-rings");
  const saved = async () => {
    await flushSave(p);   // an edit is saved at once, not after its 400 ms debounce
    return (await p.evaluate(() => window.__posts)).filter((m) => m.op === "save").at(-1).settings;
  };
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await p.click(".rpill[data-id='sel_ask']");
  await openStep(p, ".pill-panel .step-main");
  const field = (label) => p.locator(`.pill-panel .field:has(> label:text-is("${label}"))`);
  // The pane: System prompt and Prompt in Takes (no More options), then Show in the chat panel with Search the web and
  // Follow up recent answers in its group, the files in a group of their own
  const how = field("System prompt"), ask = field("Prompt"), howEd = how.locator("[contenteditable='true']");
  const labels = await p.$$eval(".pill-panel .insp .step-body .field > label", (l) => l.map((x) => x.textContent));
  ok(await how.isVisible() && await ask.isVisible() && !(await p.$(".pill-panel .insp .more-b")) && !labels.some((l) => ["Instructions", "Text", "Question"].includes(l)), "System prompt and Prompt, no More options: " + labels);
  ok((await howEd.textContent()) === "" && (await howEd.getAttribute("data-ph")) === "Standard answer", "the stock one's System prompt is empty: the standard answer, said by its placeholder");
  const groups = () => p.$$eval(".pill-panel .insp .step-body > .flags", (f) => f.map((g) => [...g.querySelectorAll(".switch-row")].map((r) => r.querySelector(".sw-text").textContent.trim())));
  const g0 = await groups();
  ok(JSON.stringify(g0) === JSON.stringify([["Show in the chat panel", "Search the web", "Follow up recent answers"], ["Send the selected files", "Don’t ask"]]), "the panel's group, then the files': " + JSON.stringify(g0));
  ok(await p.$eval(".pill-panel .insp .step-body > .flags", (f) => !!f.nextElementSibling && !f.nextElementSibling.matches(".g-row")), "two groups: something that isn't a row between them");
  const panelSw = p.locator(".pill-panel .switch-row:has-text('Show in the chat panel') .switch"), webSw = p.locator(".pill-panel .switch-row:has-text('Search the web') .switch");
  ok((await panelSw.getAttribute("aria-checked")) === "true" && (await webSw.getAttribute("aria-checked")) === "true", "the stock Ask: in the chat panel, searching the web");
  ok(!(await p.locator(".pill-panel .switch-row:has-text('Send the selected files') .switch").isDisabled()), "a ring for selected text can send the files");
  ok(!(await field("Answer style").count()) && !(await field("Show").count()), "no Answer style or per-pill Show: Settings decides what the panel shows");
  ok((await p.textContent(".pill-panel .step-sum")) === "Ask AI · Haiku · Chat panel", "its card: the model and Chat panel");
  if (out) {
    await p.evaluate(() => document.querySelector(".pill-panel .insp .ins-head").scrollIntoView({ block: "start" }));
    await p.screenshot({ path: path.join(out, "settings-answer-step.png") });
  }
  const step = async () => (await saved()).rings.find((r) => r.id === "text").pills.find((x) => x.label === "Ask").steps[0];
  await howEd.click();
  await p.keyboard.type("Answer as short bullet points.");
  ok((await step()).instruction === "Answer as short bullet points.", "what you write replaces it");
  await howEd.click();
  await p.keyboard.press("Control+a");
  await p.keyboard.press("Delete");
  ok((await step()).instruction === "", "empty again: the standard one");
  // Off: the answer only goes on, its own switches go (kept for the way back), the card and placeholders a writing step's
  await panelSw.click();
  let st = await step();
  ok(st.panel === false && st.web === true && JSON.stringify(await groups()) === JSON.stringify([["Show in the chat panel"], ["Send the selected files", "Don’t ask"]]), "off: panel false, web kept, only its switch shown: " + JSON.stringify(await groups()));
  ok((await howEd.getAttribute("data-ph")).startsWith("For example") && (await p.textContent(".pill-panel .step-sum")) === "Ask AI · Haiku" && await p.evaluate(() => document.activeElement && document.activeElement.closest(".ai-panel") !== null), "a writing step's placeholder and card; the switch keeps the focus");
  await panelSw.click();
  ok((await step()).panel === true && (await groups())[0].length === 3, "on again: its switches are back");
  await webSw.click();
  ok((await step()).web === false, "Search the web off: web false");
  await webSw.click();

  // The picker: Show an answer adds Ask AI in the chat panel on what you type; a new Ask AI is in the chat panel too
  const steps = async () => (await saved()).rings.find((r) => r.id === "text").pills.find((x) => x.label === "Ask").steps;
  await p.click(".pill-panel .ed-steps .add-step");
  await p.locator(".insp .step-pick .scard[data-k='ai-panel'] .sc-main").first().click();
  let all = await steps();
  ok(all.length === 2 && JSON.stringify({ ...all[1], id: 0 }) === JSON.stringify({ type: "ai", panel: true, model: "fast", web: true, instruction: "", message: "{prompt}", id: 0 }), "Show an answer: " + JSON.stringify(all[1]));
  await p.click(".pill-panel .ed-steps .add-step");
  await p.locator(".insp .step-pick .scard[data-k='ai'] .sc-main").first().click();
  all = await steps();
  ok(all.length === 3 && all[2].type === "ai" && all[2].panel === true && all[2].web === true && !("continue" in all[2]) && !all[2].questions, "a new Ask AI: in the chat panel, searching the web, no follow-ups: " + JSON.stringify(all[2]));
  ok((await p.textContent(".pill-panel .step[data-open='true'] .step-sum")) === "Ask AI · Haiku · Chat panel", "and says so on its card");

  // Normalization: an old answer step is Ask AI in the chat panel; keepDays gets a default
  all = await saved();
  const fa = all.rings.find((r) => r.id === "files").pills[0].steps[0];
  ok(JSON.stringify(fa) === JSON.stringify({ type: "ai", id: "s1", model: "strong", files: true, instruction: "", layout: "huge", continue: true, panel: true, message: "{prompt}", web: true }),
    "an old answer step: Ask AI in the chat panel, the standard prompt empty, what you type, web on, other fields kept: " + JSON.stringify(fa));
  ok(all.panel.keepDays === 90 && all.panel.view === "advanced", "normalize: keepDays defaults to 90, an unknown view is advanced");
  // migrateAnswer's rules one by one, as store.rs migrate_answer (lanes too, two levels down)
  const mig = await p.evaluate((std) => {
    const one = (o) => { const s = normSteps([{ type: "answer", id: "s1", ...o }])[0]; delete s.id; return s; };
    const lanes = normSteps([{ type: "if", id: "s1", noSteps: [{ type: "answer", id: "s2" }], yesSteps: [{ type: "if", id: "s3", yesSteps: [{ type: "answer", id: "s4", web: false }] }] }]);
    return {
      bare: one({}), custom: one({ instruction: "Be brief.", message: "Q {selection}", model: "m" }), std: one({ instruction: "  " + std + "  " }).instruction,
      msgs: [one({ message: "" }), one({ message: 5 }), one({ message: "  " })].map((s) => s.message),
      webs: [one({ web: false }), one({ web: 0 }), one({ web: "x" }), one({ web: null }), one({ web: true })].map((s) => s.web),
      conts: [one({ continue: "yes" }), one({ continue: false }), one({ continue: 0 })].map((s) => ("continue" in s ? s.continue : "-")),
      kept: one({ files: true, dontAskFiles: true, jev: "on" }), lanes: [lanes[0].noSteps[0], lanes[0].yesSteps[0].yesSteps[0]],
    };
  }, jsStd);
  const J = JSON.stringify;
  ok(J(mig.bare) === J({ type: "ai", panel: true, message: "{prompt}", web: true }), "no fields: Ask AI in the chat panel on what you type, searching the web: " + J(mig.bare));
  ok(J(mig.custom) === J({ type: "ai", instruction: "Be brief.", message: "Q {selection}", model: "m", panel: true, web: true }) && mig.std === "", "its own prompts kept; the standard one spelled out (spaces too) is empty");
  ok(J(mig.msgs) === J(["{prompt}", "{prompt}", ""]), "an empty or non-text message is what you type (spaces: cleared, which a panel step reads the same): " + J(mig.msgs));
  ok(J(mig.webs) === J([false, false, true, false, true]), "web as a bool, missing on: " + J(mig.webs));
  ok(J(mig.conts) === J([true, "-", "-"]), "continue as a bool, then only true kept: " + J(mig.conts));
  ok(mig.kept.files === true && mig.kept.dontAskFiles === true && mig.kept.jev === "on", "other fields kept (an old jev for migrateJev)");
  ok(mig.lanes.every((s) => s.type === "ai" && s.panel === true) && mig.lanes[1].web === false, "in lanes, two levels down: " + J(mig.lanes));
  ok(!("dontAskFiles" in all.rings.find((r) => r.id === "files").pills[0]), "normalize: a dontAskFiles that isn't true goes (Rondell asks)");
  ok(titleStd && all.panel.titlePrompt === titleStd, "normalize: an older file gets the answer titles' instructions from the defaults");

  // Don't ask (the pill's dontAskFiles) sits beside Send the selected files; off by default, so Rondell asks first
  const filesPill = async (id) => (await saved()).rings.find((r) => r.id === "files").pills.find((x) => x.id === id);
  await p.click(".ed-back");
  await p.click(".nav-rings .nav-ring:has-text('File selected')");
  await p.click(".rpill:has-text('Summarize')");
  await openStep(p, ".pill-panel .step-main");
  const dontAsk = p.locator(".pill-panel .switch-row:has-text('Don’t ask') .switch");
  const filesSw = p.locator(".pill-panel .switch-row:has-text('Send the selected files') .switch");
  ok(!(await dontAsk.isDisabled()) && (await dontAsk.getAttribute("aria-checked")) === "false", "Summarize sends the files: Don't ask is off and can be turned on");
  await dontAsk.click();
  ok((await filesPill("file_summarize")).dontAskFiles === true, "Don't ask → the pill's dontAskFiles");
  await filesSw.click();
  ok(await dontAsk.isDisabled(), "no files sent: nothing to ask about");
  await filesSw.click();
  await dontAsk.click();
  const summarize = await filesPill("file_summarize");
  ok(summarize.steps[0].files === true && !("dontAskFiles" in summarize), "turned off: the field goes (missing = ask)");
  await p.click(".ed-back");
  await p.click(".rpill:has-text('Ask')");
  await openStep(p, ".pill-panel .step-main");
  ok(await dontAsk.isDisabled(), "a pill that opens the bar never asks: its chips show the files");
  await p.click(".ed-back");

  // Settings → Chat panel: What the panel shows has three cards
  await goSection(p, "Chat panel");
  const views = p.locator("[aria-label='What the panel shows'] .mode-card");
  ok(await views.count() === 3, "What the panel shows: three cards");
  await views.filter({ hasText: "Just the answer" }).click();
  ok((await saved()).panel.view === "minimal", "Just the answer → panel.view minimal");
  if (out) {
    await views.first().scrollIntoViewIfNeeded();
    await p.evaluate(() => document.querySelector("[aria-label='What the panel shows']").scrollIntoView({ block: "center" }));
    await p.screenshot({ path: path.join(out, "settings-panel-view.png") });
  }

  // Settings → Chat panel: Keep answers
  await p.click("[aria-labelledby=keepLbl]");
  await p.click(".popup .opt:has-text('Forever')");
  ok((await saved()).panel.keepDays === 0, "Keep answers → Forever: keepDays 0");
  // Continue chats (panel.continueMin): a dropdown at 1 hour under Keep answers, its label's ? says what it does; a
  // pick is saved; normalize takes the nearest of 15, 60, 240, 1440, else 60
  const cont = "button.dd[aria-labelledby=contLbl]";
  ok((await p.textContent(cont)).trim() === "1 hour" && /continue/.test(await p.getAttribute("#contLbl + .help.at-label", "title")) && !(await p.getAttribute("#contLbl", "title"))
    && (await p.$$eval(".insp .lrow .nm", (e) => e.map((x) => x.textContent))).join().includes("Keep answers,Continue chats,Pinned"), "Continue chats: 1 hour, under Keep answers, its label's ? says what it does");
  await p.click(cont);
  ok((await p.$$eval(".popup .opt", (o) => o.map((x) => x.textContent.trim()))).join() === "15 minutes,1 hour,4 hours,1 day", "its choices: 15 minutes, 1 hour, 4 hours, 1 day");
  await p.click(".popup .opt:has-text('1 day')");
  ok((await saved()).panel.continueMin === 1440 && (await p.textContent(cont)).trim() === "1 day", "1 day is saved: continueMin 1440");
  ok(await p.evaluate(() => [15, 30, 40, 150, 700, 900, 99999, "240", null].map((v) => normalize({ ...clone(FALLBACK_DEFAULTS), panel: { ...FALLBACK_DEFAULTS.panel, continueMin: v } }).panel.continueMin).join()) === "15,15,60,240,240,1440,1440,60,60",
    "normalize: continueMin is the nearest of 15, 60, 240, 1440, else 60");

  // Settings doesn't show the titles' instructions (panel.titlePrompt is kept: the standard unless a file says otherwise)
  ok(!(await p.$("textarea.titles-in, #titlesLbl")) && (await saved()).panel.titlePrompt === titleStd, "no Titles row; the standard instructions are kept");

  // Follow up recent answers (the step's `continue`): off unless set; on, a row downloads the small built-in model and
  // the embedding model while one is missing (the mock host: Rondell's builtinStatus `small` and downloads)
  const m = await browser.newPage({ viewport: { width: 1200, height: 1000 } });
  m.on("pageerror", (e) => errors.push(e.message));
  // The mock host logs each save it gets: kept in the page, where the save an edit causes is there once it is flushed (a
  // console event reaches the test a moment later, and one of an earlier edit can land after a reset of the test's own)
  await m.addInitScript(() => {
    window.__saves = [];
    const log = console.log;
    console.log = (...a) => { if (a[0] === "[mock host] save") window.__saves.push(JSON.parse(JSON.stringify(a[1]))); return log.apply(console, a); };
  });
  // The newest save once an edit is flushed, that `test` accepts (each check names the state its edit makes)
  const saveWhere = (test) => poll(async () => { await flushSave(m); const s = await m.evaluate(() => window.__saves.at(-1)); return s && test(s) ? s : null; }, { what: "the save the check is about" });
  const mSettings = withPresets(withOldRings(JSON.parse(defaultsText)));
  delete mSettings.rings.find((r) => r.id === "nothing").pills.find((x) => x.id === "empty_ask").steps.find((s) => s.panel).continue;
  await m.addInitScript((settings) => { window.rondellMock = { builtinTick: 30, settings }; }, mSettings);
  await m.clock.install();   // time flows as usual until it's paused (the download below)
  await m.goto(page);
  await m.waitForSelector(".nav-rings");
  // In a ring for selected text it works only when nothing is selected (a pill hotkey): a hint says so
  await m.click(".nav-rings .nav-ring:has-text('Text')");
  await m.click(".rpill[data-id='sel_ask']");
  await openStep(m, ".pill-panel .step-main");
  const follow = m.locator(".pill-panel .switch-row:has-text('Follow up recent answers') .switch");
  ok((await follow.getAttribute("aria-checked")) === "false", "Follow up recent answers: off unless set");
  await follow.click();
  // (a tooltip on screen holds its title in data-tip)
  const tipOf = (sel) => m.$eval(sel, (e) => e.getAttribute("title") || e.dataset.tip || "");
  ok((await tipOf(".pill-panel .switch-row:has-text('Follow up recent answers') .help")).includes("Only when nothing is selected") && !(await m.locator(".pill-panel .fu-note").count()), "a ring for selected text: the tooltip says it, no hint line");
  await follow.click();
  await m.click(".ed-back");
  await m.click(".nav-rings .nav-ring:has-text('Nothing selected')");
  await m.click(".rpill[data-id='empty_ask']");
  await openStep(m, ".pill-panel .ed-steps > .steps > .step:has(.step-sum:has-text('Chat panel')) .step-main");
  ok(!(await m.locator(".fu-model").count()), "off: no download row");
  await follow.click();
  const haiku = (s) => s.rings.find((r) => r.id === "nothing").pills.find((x) => x.label === "Ask").steps.find((x) => x.panel);
  let wait = saveWhere((s) => haiku(s).continue === true);
  ok(haiku(await wait).continue === true, "on → the step's continue");
  ok(!(await tipOf(".pill-panel .switch-row:has-text('Follow up recent answers') .help")).includes("Only when nothing is selected"), "the ring for nothing selected: nothing to say in the tooltip");
  ok((await m.textContent(".pill-panel .step[data-open='true'] .step-sum")) === "Ask AI · Haiku · Chat panel", "the card stays one line: its name, model and Chat panel");
  const row = m.locator(".pill-panel .fu-model");
  await row.waitFor();
  ok((await row.textContent()).includes("Needs Qwen3.5 2B and Multilingual E5 small"), "both missing: one row offers them: " + await row.textContent());
  if (out) {
    await m.evaluate(() => document.querySelector(".pill-panel .flags").scrollIntoView({ block: "center" }));
    await m.screenshot({ path: path.join(out, "settings-answer-follow-up.png") });
  }
  await pause(m);   // the mock's download ticks stand still while the percentage is checked: it can't be missed
  await row.locator("button:has-text('Download')").click();
  ok(await row.locator(".b-pct").isVisible(), "downloading: its percentage");
  await m.clock.runFor(1000);   // each model's 14 ticks of 30 ms
  await m.waitForSelector(".pill-panel .fu-model", { state: "detached", timeout: 15000 });
  await m.clock.resume();
  ok(await follow.getAttribute("aria-checked") === "true", "both downloaded: the row goes, the switch stays on");
  await follow.click();
  wait = saveWhere((s) => !("continue" in haiku(s)));
  ok(!("continue" in haiku(await wait)), "off: the field goes (missing = off)");
  await m.close();
  // Only the 0.8B here: it's the small model (its own threshold, Rondell's), so only the embedding model is missing
  const m2 = await browser.newPage({ viewport: { width: 1200, height: 1000 } });
  m2.on("pageerror", (e) => errors.push(e.message));
  await m2.addInitScript((settings) => { window.rondellMock = { settings, builtin: { installed: ["qwen3.5-0.8b"] } }; }, oldStock());
  await m2.goto(page);
  await m2.waitForSelector(".nav-rings");
  await m2.click(".nav-rings .nav-ring:has-text('Text')");
  await m2.click(".rpill[data-id='sel_ask']");
  await openStep(m2, ".pill-panel .step-main");
  await m2.click(".pill-panel .switch-row:has-text('Follow up recent answers') .switch");
  const row2 = m2.locator(".pill-panel .fu-model");
  await row2.waitFor();
  ok((await row2.textContent()).includes("Needs Multilingual E5 small:"), "the 0.8B stands in for the 2B: " + await row2.textContent());
  await m2.close();
  // The 2B's model file without its image part: a model is one download, so the row asks for what's left
  const m3 = await browser.newPage({ viewport: { width: 1200, height: 1000 } });
  m3.on("pageerror", (e) => errors.push(e.message));
  await m3.addInitScript((settings) => { window.rondellMock = { settings, builtin: { installed: ["multilingual-e5-small"], textOnly: ["qwen3.5-2b"] } }; }, oldStock());
  await m3.goto(page);
  await m3.waitForSelector(".nav-rings");
  await m3.click(".nav-rings .nav-ring:has-text('Text')");
  await m3.click(".rpill[data-id='sel_ask']");
  await openStep(m3, ".pill-panel .step-main");
  await m3.click(".pill-panel .switch-row:has-text('Follow up recent answers') .switch");
  const has3 = () => { const r = document.querySelector(".pill-panel .fu-model"); return !!r && r.textContent.includes("Needs Qwen3.5 2B: a 0.7 GB download"); };
  await until(m3, has3, null, { what: "the row to name what is left of the 2B" }).catch(() => {});   // (the check below says what it showed)
  const row3 = await m3.locator(".pill-panel .fu-model").textContent({ timeout: 1000 }).catch(() => "");
  ok(row3.includes("Needs Qwen3.5 2B: a 0.7 GB download"), "the 2B without its image part: the rest of it: " + row3);
  await m3.close();
  // File search is downloading the embedding model: the row offers only the small model, and its Cancel can't stop that one
  const m4 = await browser.newPage({ viewport: { width: 1200, height: 1000 } });
  m4.on("pageerror", (e) => errors.push(e.message));
  const st4 = oldStock();
  st4.files = { ...st4.files, on: true };
  await m4.addInitScript((settings) => { window.rondellMock = { settings, builtinTick: 1e6 }; }, st4);
  await m4.goto(page);
  await m4.waitForSelector(".nav-rings");
  await m4.click(".nav-rings .nav-ring:has-text('Text')");
  await m4.click(".rpill[data-id='sel_ask']");
  await openStep(m4, ".pill-panel .step-main");
  await m4.click(".pill-panel .switch-row:has-text('Follow up recent answers') .switch");
  await m4.evaluate(() => { host.post({ op: "builtinDownload", model: "multilingual-e5-small" }); builtinRefresh(); });
  const row4 = m4.locator(".pill-panel .fu-model"), text4 = () => row4.textContent({ timeout: 1000 }).catch(() => "");
  await until(m4, () => { const r = document.querySelector(".pill-panel .fu-model"); return !!r && r.textContent.includes("Needs Qwen3.5 2B:"); }, null, { what: "the row without file search's model" }).catch(() => {});
  ok((await text4()).includes("Needs Qwen3.5 2B:") && (await row4.locator("button:has-text('Download')").count()) === 1, "file search downloads the embedding model: the row offers the 2B alone: " + await text4());
  await row4.locator("button:has-text('Download')").click();
  await row4.locator(".b-cancel").click();
  ok((await m4.evaluate(() => Object.keys(MOCK_DL).join())) === "multilingual-e5-small", "its Cancel stops only its own download: " + await m4.evaluate(() => Object.keys(MOCK_DL).join()));
  await m4.close();
  // A step whose continue isn't true loses it (the old answer step's "yes" read as true when it loaded)
  const all2 = await saved();
  ok(all2.rings.every((r) => r.pills.every((x) => x.steps.every((s) => !("continue" in s) || s.continue === true))), "normalize: no continue unless true");

  ok(!errors.length, "no page errors: " + errors.join("; "));
  await browser.close();
  console.log(n + " checks passed");
})().catch((e) => { console.error(e); process.exit(1); });
