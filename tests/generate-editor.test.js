// An Ask AI on a model that makes something, in the editor: what it gives by its model (N33, tests/fixtures/generate/gives.json,
// read by Rust too), the data picker, what Paste, Copy, Save and Note take, Save's Open switch, the pane's rules, Try it's
// "Would ..." (N31), the repaint that keeps a field being typed in (T18), the model dialog's list and the recipe.
// node tests/generate-editor.test.js [out dir]  (generate-editor-save.png, generate-model-dialog.png, generate-make-no-model.png)
const path = require("path");
const fs = require("fs");
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const GIVES = JSON.parse(fs.readFileSync(path.join(__dirname, "fixtures", "generate", "gives.json"), "utf8"));
const ROUTES = JSON.parse(fs.readFileSync(path.join(__dirname, "fixtures", "generate", "id-routes.json"), "utf8"));
const CAT = require(path.join(__dirname, "agent-eval.catalog.json"));
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

ok((CAT.steps.find((s) => s.type === "paste") || {}).desc === "Pastes text or a picture where you were.", "the builder's catalog has Paste's description (node tests/agent-eval.js --refresh)");
console.log(n + " unit checks passed");

if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const pill = (id, steps) => ({ id, label: id, slot: "", input: "none", hint: "", steps });
const ai = (model, id = "s1", more = {}) => ({ type: "ai", id, panel: false, model, instruction: "", message: "A red fox", ...more });
const MODELS = [
  { id: "sun", name: "Sunburst", provider: "openai", model: "gpt-image-2.5-sunburst", effort: "medium" },
  { id: "say", name: "Speech", provider: "google", model: "gemini-3.8-flash-tts", effort: "medium" },
  { id: "omni", name: "Omni", provider: "google", model: "gemini-omni-1.1-flash", effort: "medium" },
  { id: "sora", name: "Sora", provider: "openai", model: "sora-2-pro", effort: "medium" },
  { id: "chat", name: "Sonnet", provider: "anthropic", model: "claude-sonnet-5.5", effort: "medium" },
];

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium);
  const errors = [];
  const settings = clone(DEFAULTS);
  settings.models = clone(MODELS);
  for (const k of ["openai", "google"]) settings.providers[k] = { keySource: "paste", env: "", key: "mock-encrypted:x" };
  settings.rings.find((x) => x.id === "text").pills.push(
    pill("p_gen", [{ type: "ask", id: "s1", mode: "type", question: "What?" }, ai("sun", "s2", { message: "{s1.text}" }), { type: "paste", text: "{s2.answer}" }]),
    pill("p_pic", [ai("sun"), { type: "paste", text: "{s1.picture}" }, { type: "copy", text: "{s1.picture}" }, { type: "savefile", text: "{s1.picture}", name: "Fox" }, { type: "note", what: "{s1.picture}" }]),
    pill("p_file", [ai("say"), { type: "paste", text: "{s1.file}" }, { type: "copy", text: "{s1.answer}" }, { type: "savefile", text: "{s1.file}", name: "Fox.txt" }, { type: "note", what: "{s1.file}" }]),
    pill("p_vid", [ai("omni", "s1", { panel: true, web: true, continue: true })]),
    pill("p_chat", [ai("chat", "s1", { panel: true, web: true }), { type: "paste", text: "{s1.answer}" }]),
    pill("p_mix", [ai("sun"), { type: "paste", text: "Look: {s1.picture}" }]),
    pill("p_old", [ai("chat", "s1", { instruction: "Say it." }), { type: "paste", text: "{s1.picture}" }]),
    pill("p_sora", [ai("sora"), { type: "paste", text: "{s1.answer}" }]),
    pill("p_make", [{ type: "ask", id: "s1", mode: "type", question: "What should it make?" }, ai("", "s2", { message: "{s1.text}" }), { type: "paste", text: "{s2.answer}" }]),
    pill("p_shot", [{ type: "screenshot", id: "s1" }, { type: "paste", text: "{s1.picture}" }]));
  const p = await browser.newPage({ viewport: { width: 1360, height: 900 } });
  await p.clock.install();
  p.on("pageerror", (e) => errors.push(e.message));
  p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
  await p.addInitScript((o) => { window.rondellMock = o; }, { settings, defaults: clone(DEFAULTS) });
  const go = async (id, at = -1) => {
    await p.goto("about:blank");
    await p.goto("file://" + path.join(root, "settings", "index.html") + "#still=1&page=rings&ring=text&edit=" + id);
    await p.waitForSelector(".pill-panel .step-sum");
    await p.waitForFunction(() => Object.keys(S.makes).length > 0);
    await p.locator(".ed-steps > .steps > .step").nth(at).locator(".step-main").first().click();
    await p.waitForSelector(".insp .ins-head");
  };
  const texts = (s) => p.$$eval(s, (e) => e.map((x) => x.textContent.trim()));
  // what a step lacks: its warn marks' messages (one per field, several joined with ". ")
  const needs = () => p.$$eval(".insp .df-need:not([hidden])", (l) => l.flatMap((m) => document.getElementById(m.getAttribute("aria-describedby")).textContent.split(". ")));
  const visible = (s) => p.$$eval(s, (e) => e.filter((x) => x.getClientRects().length).map((x) => x.textContent.trim()));
  const sums = () => p.$$eval(".ed-steps .step-sum", (e) => e.map((x) => x.textContent));
  const warned = () => p.$$eval(".ed-steps .step-sum", (e) => e.map((x) => !!x.querySelector(".step-warn")));
  const openPicker = async () => {
    await p.locator(".insp .step-body button", { hasText: "Add data" }).first().click();
    await p.waitForSelector(".popup .opt");
  };
  const picker = async () => {
    await openPicker();
    const r = await texts(".popup .opt");
    await p.keyboard.press("Escape");
    return r;
  };
  const tryAll = async (at = -1) => {
    await p.locator(".ed-steps > .steps > .step").nth(at).locator(":scope > .step-head > .st-go").evaluate((b) => b.click());
    for (let k = 0; k < 4; k++) await p.clock.runFor(1000);
    await p.waitForFunction(() => !TRY.busy && !!TRY.res);
    return p.evaluate(() => TRY.res.trace.map((t) => t.text));
  };
  // what was on screen, labelled in the image
  const labelled = async (file, text, clip) => {
    await p.mouse.move(0, 0);
    const shot = (await p.screenshot(clip ? { clip } : {})).toString("base64");
    const w = clip ? clip.width : 1360, h = clip ? clip.height : 900;
    const l = await browser.newPage({ viewport: { width: Math.ceil(w) + 32, height: Math.ceil(h) + 72 } });
    await l.setContent(`<body style="margin:0;padding:16px;background:#1b1b1b;font:600 15px system-ui;color:#eee">
      <div style="margin-bottom:12px">${text}</div><img style="display:block" src="data:image/png;base64,${shot}"></body>`);
    await l.screenshot({ path: path.join(out, file), fullPage: true });
    await l.close();
  };

  await go("p_gen", 1);

  // N33: the fixture, by the mock's copy of the rule and STEPS.ai.gives, and the agent's twin
  const byModel = await p.evaluate((cases) => cases.map((c) => {
    const f = mockMakes(c.provider, c.model), was = S.makes.x;
    S.makes.x = f;
    const gives = STEPS.ai.gives({ type: "ai", model: "x" }).map((g) => g.key), twin = Agent.aiMade({ type: "ai", model: "x" }, { makes: S.makes }).map((g) => g.key);
    S.makes.x = was;
    return { model: c.model, outs: f.outs, problem: f.problem, gives, twin };
  }), GIVES);
  byModel.forEach((r, i) => {
    const c = GIVES[i];
    ok(JSON.stringify(r.outs) === JSON.stringify(c.outs), `${c.model} makes ${c.outs}: ${r.outs}`);
    ok(r.problem === c.problem, `${c.model}'s problem: ${r.problem}`);
    ok(JSON.stringify(r.gives) === JSON.stringify(c.gives), `${c.model} gives ${c.gives}: ${r.gives}`);
    ok(JSON.stringify([...r.twin, "answer"]) === JSON.stringify(c.gives), `agent.js aiMade agrees on ${c.model}: ${r.twin}`);
  });

  // generate::id_route: the page's hand copies against its fixture
  const OUTS = { OaiImages: "picture", GemImage: "picture", OaiSpeech: "audio", GemSpeech: "audio", GemOmni: "video" };
  for (const c of ROUTES) {
    const [outs, problem, listed] = await p.evaluate(({ provider, model }) => { const f = mockMakes(provider, model); return [f.outs, f.problem || "", OPENAI_MAKES.test(model)]; }, c);
    ok(outs.join() === (OUTS[c.route] || ""), `mockMakes(${c.provider}, ${c.model}) as ${c.route}: ${outs}`);
    ok(!!problem === (c.route === "Refused"), `${c.model} is refused only by its route: ${problem}`);
    if (c.provider === "openai") ok(listed === (c.route === "OaiImages" || c.route === "OaiSpeech"), `OPENAI_MAKES on ${c.model} as ${c.route}: ${listed}`);
  }
  ok((await p.evaluate(() => API.openai.parse({ data: ["gpt-5", "gpt-image-2", "tts-1", "gpt-4o-mini-tts", "text-embedding-3-small", "whisper-1", "dall-e-3", "sora-2"].map((id) => ({ id })) }).map((m) => m.id))).join() === "gpt-4o-mini-tts,gpt-5,gpt-image-2,sora-2,tts-1",
    "OpenAI's list keeps the models that make something and still leaves out what can't");

  // fits: a picture and a file only where it says so
  const fitsAll = await p.evaluate(() => ["text", "look", "any", "made", "picture", "file"].map((w) => ["text", "picture", "file", "spot"].filter((k) => fits(k, w)).join()));
  ok(fitsAll.join("|") === "text,spot|text,picture|text,picture,file,spot|text,picture,file|picture|file", "fits by want: " + fitsAll.join("|"));
  ok(await p.evaluate(() => DKIND.file[0] === "file" && KIND_A.file === "a file" && !!dIco(DKIND.file[1]).querySelector("svg")), "a file is a kind with its glyph");

  // what the step gives, before and after the makes come; a field being typed in stays (T18)
  ok((await texts(".insp .df-gives .gv-l")).join() === "Generated picture,AI answer", "a picture model gives its picture and its answer: " + (await texts(".insp .df-gives .gv-l")).join());
  ok(!(await p.locator(".insp .df-gives .dpvw, .insp .df-gives .df-pic").count()), "Try it never generates: no picture placeholder under it");
  ok(!(await needs()).length, "a model that makes something needs no instruction");
  await p.locator(".insp .tpl-edit").nth(1).click();
  const held = await p.evaluate(() => { window.heldEl = document.activeElement; const m = clone(S.makes); m.sun = { outs: [], takes: true }; gotMakes({ id: makesSeq, makes: m }); return window.heldEl === document.activeElement && document.activeElement.closest(".tpl-edit") !== null; });
  ok(held, "the reply repaints without touching the field being typed in");
  ok((await texts(".insp .df-gives .gv-l")).join() === "AI answer", "and what it gives follows: " + (await texts(".insp .df-gives .gv-l")).join());
  ok(await p.evaluate(() => window.heldEl === document.activeElement), "still in the same field");
  await p.evaluate(() => { const m = clone(S.makes); m.sun = mockMakes("openai", "gpt-image-2.5-sunburst"); gotMakes({ id: makesSeq, makes: m }); });
  ok((await texts(".insp .df-gives .gv-l")).join() === "Generated picture,AI answer", "and back, on a model that makes it");
  ok(await p.evaluate(() => { const was = S.makes; gotMakes({ id: makesSeq - 1, makes: {} }); return S.makes === was; }), "an older reply is ignored");
  const asks = await p.evaluate(() => { const was = host.post; let c = 0; host.post = (m) => { if (m.op === "modelMakes") c++; return was(m); }; S.settings.models.push({ id: "new1", name: "N", provider: "openai", model: "gpt-image-2" }); askMakesNew(); askMakesNew(); host.post = was; S.settings.models.pop(); return c; });
  ok(asks === 1, "a preset it doesn't know is asked once: " + asks);
  await p.waitForFunction(() => makesGot === makesSeq);

  // the data picker offers them to what takes them, for a generating model only
  await go("p_pic", 1);
  ok((await picker()).includes("Generated picture"), "Paste offers the generated picture: " + (await picker()).join());
  await go("p_chat", 1);
  ok(!(await picker()).some((r) => r.startsWith("Generated")), "a writing model offers none");
  await go("p_file", 1);
  ok((await picker()).includes("Generated sound"), "Paste offers the generated sound: " + (await picker()).join());
  // a look at it
  await go("p_pic", 1);
  await openPicker();
  await labelled("generate-editor-picker.png", "data picker on an image model");
  await p.keyboard.press("Escape");

  // Paste, Copy, Save and Note take them alone; their cards say what; no problem. Beside text it warns
  await go("p_pic", 1);
  let s = await sums();
  ok(s.join("|") === "Ask AI · Sunburst|Paste text · the generated picture|Copy to clipboard · the generated picture|Save as a file · Fox in Explorer|Note · Adds the generated picture", "cards: " + s.join("|"));
  ok(!(await warned()).some(Boolean), "no warnings on a lone picture: " + s.join("|"));
  ok(await p.$eval(".insp .tpl-edit .token", (t) => !t.classList.contains("warn")), "Paste's chip is good");
  await go("p_file", 1);
  ok(!(await warned()).some(Boolean), "no warnings on a lone file: " + (await sums()).join("|"));
  await go("p_gen", -1);
  ok((await sums()).at(-1) === "Paste text", "a Paste of its answer has no card line: " + (await sums()).at(-1));
  await go("p_mix", -1);
  ok((await warned()).at(-1) && await p.$eval(".insp .tpl-edit .token", (t) => t.classList.contains("warn")), "beside text it warns");
  await go("p_old", -1);
  ok((await warned()).at(-1) && (await needs()).length > 0, "a saved picture reference on a writing model is a problem: " + (await sums()).at(-1));

  // Save: its Open switch, with its help; what's saved keeps only true
  await go("p_pic", 3);
  const row = p.locator(".insp .switch-row", { hasText: "Open it when saved" });
  ok(await row.isVisible() && await row.locator(".help").count() === 1, "Open it when saved, with its ?");
  ok((await row.locator(".switch").getAttribute("aria-checked")) === "false", "off by default");
  await row.locator(".switch").click();
  ok(await p.evaluate(() => pillById("p_pic").steps[3].open === true), "on: open is true");
  const pane = await p.evaluate(() => {
    const r = document.querySelector(".insp").getBoundingClientRect(), kids = [...document.querySelector(".insp").children].filter((e) => !e.hidden && e.getClientRects().length);
    return { x: r.left, y: r.top, width: r.width, height: Math.min((kids.length ? kids.at(-1).getBoundingClientRect().bottom : r.bottom) + 20, innerHeight) - r.top };
  });
  await labelled("generate-editor-save.png", "Save as a file with its Open switch", pane);
  await row.locator(".switch").click();
  ok(await p.evaluate(() => !("open" in pillById("p_pic").steps[3])), "off: not saved");

  // the pane: a model that makes something neither searches nor follows up; a writing one does, in the same pane
  await go("p_vid", 0);
  let flags = await visible(".insp .flags .sw-text");
  ok(flags.includes("Show in the chat panel") && !flags.includes("Search the web") && !flags.some((t) => /Follow up/.test(t)), "a video model hides them: " + flags.join());
  ok((await texts(".insp .df-gives .gv-l")).join() === "Generated video,AI answer", "a video model gives its video: " + (await texts(".insp .df-gives .gv-l")).join());
  await go("p_chat", 0);
  flags = await visible(".insp .flags .sw-text");
  ok(flags.includes("Search the web") && flags.some((t) => /Follow up/.test(t)), "a writing model shows them: " + flags.join());
  // a model that can't be used says why
  await go("p_sora", 0);
  ok((await needs()).includes("OpenAI removed Sora from its API"), "Sora's problem: " + (await needs()).join());
  ok((await warned())[0], "and on its card");

  // Try it never generates (N31): what would happen, by what the model makes
  await go("p_pic", 1);
  let t = await tryAll();
  ok(t.join("|") === "Would generate a picture with Sunburst|Would paste a picture|Would copy a picture|Would save Fox.png in the folder open in Explorer|Would add the picture to the current note", "Try it, a picture: " + t.join("|"));
  await go("p_file", 1);
  t = await tryAll();
  ok(t.join("|").startsWith("Would generate a sound with Speech|Would paste a sound|Would copy a sound|Would save Fox.mp3 in the folder open in Explorer|Would add the sound to the current note"), "Try it, a sound: " + t.join("|"));
  await go("p_gen", -1);
  t = await tryAll();
  ok(t.at(-1) === "Would paste a picture" && t.at(-2) === "Would generate a picture with Sunburst", "a lone answer stands for it: " + t.join("|"));
  await go("p_sora", 0);
  t = await tryAll();
  ok(t.join("|") === "OpenAI removed Sora from its API", "Sora stops the run: " + t.join("|"));
  // a Screenshot's picture, as the engine's lone: not the selection replaced by a text
  await go("p_shot", -1);
  t = await tryAll();
  ok(t.at(-1) === "Would paste a picture", "Paste of a Screenshot's picture: " + t.join("|"));

  // a pasted or imported pill's review says it costs money, and keeps saying it (not a low risk)
  const cost = await p.evaluate(() => { const high = new Set(), l = riskNotes([pillById("p_vid"), pillById("p_chat")], undefined, high); return { l, high: l.filter((x) => high.has(x)) }; });
  ok(cost.high.includes("p_vid: Costs money each run") && !cost.l.some((x) => x.startsWith("p_chat: Costs")), "the review: " + JSON.stringify(cost));

  // The recipe: Input, Ask AI with no model, Paste of its answer; a writing default would only paste words
  const made = await p.evaluate(() => { const r = RECIPES.find((x) => x.id === "make_ai"), b = r.build("selection", "chat"); return { open: r.open, ready: READY.some((x) => x.r === r), steps: b.steps, card: r.short, lib: r.lib }; });
  ok(made.open && made.ready && made.lib && made.steps.map((x) => x.type).join() === "ask,ai,paste" && made.steps[1].model === "" && made.steps[2].text === "{s2.answer}", "the recipe: " + JSON.stringify(made));
  await go("p_make", 1);
  ok((await needs()).join() === "No model chosen", "the pane asks for a model, not an instruction: " + (await needs()).join());
  ok((await p.locator(".ed-steps .step-sum").nth(1).locator(".step-warn").getAttribute("aria-label")) === "No model chosen", "and its card's warning: " + (await sums())[1]);
  ok((await p.textContent(".insp .step-body > .field:first-child .dd-label")).trim() === "Choose a model…", "its Model is empty");
  await labelled("generate-make-no-model.png", "Make with AI starts with no model");
  t = await tryAll(1);
  ok(t.join("|") === "Would ask “What should it make?” (Try it doesn't ask)|No model chosen", "Try it stops there, as the engine's step_model: " + t.join("|"));
  await p.click(".insp .step-body > .field:first-child .dd");
  await p.click(".popup .dd-list .opt:has-text('Sunburst')");
  await p.waitForFunction(() => !document.querySelector(".insp .df-need:not([hidden])"));
  ok(!(await warned())[1], "a model that makes something leaves nothing to fill in: " + (await sums())[1]);

  // A recipe's text goes to the first model that writes: what it makes by S.makes, else by its id; all of them make something: none
  const first = await p.evaluate(() => {
    const kept = [S.settings.models, S.makes], pick = (models, makes) => { S.settings.models = models; S.makes = makes; return firstModelId(); };
    const sun = kept[0].find((m) => m.id === "sun"), chat = kept[0].find((m) => m.id === "chat"), picture = { outs: ["picture"], takes: true };
    const r = {
      known: pick([sun, chat], { sun: picture, chat: { outs: [], takes: false } }),
      improve: RECIPES.find((x) => x.id === "improve").build("selection", firstModelId()).steps[0].model,
      byId: pick([{ id: "a", provider: "openai", model: "gpt-image-2" }, { id: "b", provider: "openai", model: "tts-1" }, { id: "c", provider: "google", model: "gemini-3-pro-image" }, { id: "d", provider: "google", model: "gemini-omni-1.1-flash" }, chat], {}),
      listed: pick([{ id: "a", provider: "openai", model: "no-sign-of-it" }, chat], { a: picture }),
      writes: pick([{ id: "a", provider: "google", model: "has-image-in-its-name" }, chat], { a: { outs: [], takes: true } }),
      all: pick([sun], { sun: picture }),
      none: pick([], {}),
    };
    [S.settings.models, S.makes] = kept;
    return r;
  });
  ok(JSON.stringify(first) === JSON.stringify({ known: "chat", improve: "chat", byId: "chat", listed: "chat", writes: "a", all: "", none: "fast" }), "firstModelId: " + JSON.stringify(first));

  // The model dialog lists OpenAI's models that make something, and a preset can be picked
  await go("p_chat", 0);
  await p.evaluate(() => {
    S.modelLists.openai = API.openai.parse({ data: ["gpt-5", "gpt-image-2.5-sunburst", "tts-1", "text-embedding-3-small"].map((id) => ({ id })) });
    openModelDialog({ provider: "openai" });
  });
  await p.waitForSelector(".modal .pick-list .opt:has-text('gpt-image-2.5-sunburst')");
  const ids = await p.$$eval(".modal .pick-list .opt", (e) => e.map((x) => x.textContent));
  ok(ids.some((x) => x.includes("tts-1")) && ids.some((x) => x.includes("gpt-5")) && !ids.some((x) => x.includes("embedding")), "image and sound models listed with the writing ones, an embedding still left out: " + ids.join());
  await p.mouse.move(0, 0);
  const box = await p.$eval(".modal", (m) => { const r = m.getBoundingClientRect(); return { x: r.left, y: r.top, width: r.width, height: r.height }; });
  await labelled("generate-model-dialog.png", "model dialog lists image models", box);
  await p.click(".modal .pick-list .opt:has-text('gpt-image-2.5-sunburst')");
  await p.click(".modal button:has-text('Add model')");
  const added = await p.evaluate(() => S.settings.models.find((m) => m.provider === "openai" && m.model === "gpt-image-2.5-sunburst" && m.id !== "sun"));
  ok(added, "a preset is pickable");
  await p.waitForFunction((id) => (S.makes[id] || {}).outs?.[0] === "picture", added.id);
  ok(true, "and once saved it is known to make a picture");

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})().catch((e) => { console.error(e); process.exit(1); });
