// Convert images on one picture, and Same as a picture, in the editor: what it gives (N33, tests/fixtures/generate/gives.json), the
// builder's checks and risk tag, the Size dropdown and its auto-filled source, the card, the problems, the fields it hides, Try it's
// lines (N31). agent.js in Node, then the Settings page on its mock host.
// node tests/convert-picture.test.js [out dir]  (convert-gen-edit-chain.png)
const path = require("path");
const fs = require("fs");
const A = require(path.join(__dirname, "..", "settings", "agent.js"));
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const CAT = require(path.join(__dirname, "agent-eval.catalog.json"));
const GIVES = JSON.parse(fs.readFileSync(path.join(__dirname, "fixtures", "generate", "gives.json"), "utf8"));
const CHAIN = JSON.parse(fs.readFileSync(path.join(__dirname, "fixtures", "generate", "gen-edit-convert.json"), "utf8"));
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// 1. The builder: its spec and catalog, what it checks, what it warns of
const def = CAT.steps.find((s) => s.type === "convert");
ok(def && A.SPECS.convert.fields.like && A.SPECS.convert.fields.resize.values.includes("same"), "the spec has like and same");
const cat = { ...CAT, makes: { sun: { outs: ["picture"], takes: true }, omni: { outs: ["video"], takes: true } } };
const made = { type: "ai", id: "s1", model: "sun", message: "A fox" }, video = { type: "ai", id: "s1", model: "omni", message: "A fox" }, wrote = { type: "ai", id: "s1", model: CAT.defaultModel, instruction: "x", message: "A fox" };
const shot = { type: "screenshot", id: "s1" };
const refs = (steps) => { const w = []; A.checkRefs(steps, cat, (x) => w.push(x)); return w; };
const conv = (more) => ({ type: "convert", id: "s2", ...more });
// a lone picture in files or like; the Convert's own picture for what comes after
for (const steps of [[shot, conv({ files: "{s1.picture}" })], [made, conv({ files: "{s1.picture}" })], [made, conv({ files: "{s1.answer}" })], [made, conv({ files: "{result}" })],
  [shot, conv({ files: "{files}", resize: "same", like: "{s1.picture}" })], [made, conv({ files: "{files}", resize: "same", like: "{s1.answer}" })], [shot, conv({ files: "{files}", resize: "same" })]]) {
  ok(!refs(steps).length, "no warning: " + JSON.stringify(steps[1]) + ": " + refs(steps).join());
}
for (const steps of [[shot, conv({ files: "{s1.picture}" })], [made, conv({ files: "{s1.answer}" })], [made, conv({ files: "{result}" })]]) {
  const paste = { type: "paste", text: "{s2.picture}" };
  ok(!refs([...steps, paste]).length, "a picture input gives a picture: " + JSON.stringify(steps[1]) + ": " + refs([...steps, paste]).join());
  ok(refs([...steps, { type: "paste", text: "{s2.paths}" }]).some((w) => /gives no paths/.test(w)), "and no paths: " + JSON.stringify(steps[1]));
}
ok(!refs([conv({ files: "{files}" }), { type: "paste", text: "{s2.paths}" }]).length, "files give paths");
ok(refs([conv({ files: "{files}" }), { type: "paste", text: "{s2.picture}" }]).some((w) => /gives no picture/.test(w)), "and no picture");
ok(refs([wrote, conv({ files: "{s1.answer}" }), { type: "paste", text: "{s2.picture}" }]).some((w) => /gives no picture/.test(w)), "a writing model's answer is paths");
ok(refs([shot, conv({ files: "Look: {s1.picture}" })]).length === 1, "beside text in files: warned");
ok(refs([video, conv({ files: "{s1.file}" })]).length === 1, "a made video in files: warned");
ok(refs([shot, conv({ resize: "same", like: "{s1.picture} now" })]).some((w) => /like in/.test(w)), "like beside text: warned");
ok(refs([wrote, conv({ resize: "same", like: "{s1.answer}" })]).some((w) => /like in/.test(w)), "like on a writing model's answer: warned");
ok(refs([conv({ resize: "same", like: "{s1.picture}" }), shot]).some((w) => /isn't a step before it/.test(w)), "like on a later step: warned");
// riskOf both ways: a file input writes, a picture input doesn't
ok(A.riskOf({ type: "convert" }) === "Writes files" && A.riskOf({ type: "convert", files: "{files}" }) === "Writes files", "files: Writes files");
ok(A.riskOf({ type: "convert", files: "{s1.answer}" }) === "Writes files", "an answer that may be paths: Writes files");
ok(A.riskOf({ type: "convert", files: "Look {s1.picture}" }) === "Writes files", "a picture beside text is no picture");
ok(A.riskOf({ type: "convert", files: "{s1.picture}" }) === null && A.riskOf({ type: "convert", files: " {picture} " }) === null, "a picture alone writes nothing");
ok(A.risks([made, { type: "convert", id: "s2", files: "{s1.answer}" }], cat).join() === "Costs money each run", "a model's picture by its answer: no write: " + A.risks([made, { type: "convert", id: "s2", files: "{s1.answer}" }], cat).join());
ok(A.risks([wrote, { type: "convert", id: "s2", files: "{s1.answer}" }], cat).join() === "Writes files", "a writing model's answer: " + A.risks([wrote, { type: "convert", id: "s2", files: "{s1.answer}" }], cat).join());
ok(A.risks([made, { type: "convert", id: "s2", files: "{result}" }], cat).join() === "Costs money each run", "{result} after one");
// {result} alone after a picture Convert is that picture (the engine's last_made), until a text comes after it
const said = { type: "ai", id: "s1", model: CAT.defaultModel, instruction: "x", message: "A fox" }, shot2 = { type: "screenshot", id: "s2" }, conv3 = { type: "convert", id: "s3", files: "{s2.picture}" };
const conv4 = { type: "convert", id: "s4", files: "{result}" };
ok(A.risks([said, shot2, conv3, conv4], cat).join() === "", "a Convert of {result} after a picture Convert writes nothing: " + A.risks([said, shot2, conv3, conv4], cat).join());
ok(!refs([said, shot2, conv3, conv4, { type: "paste", text: "{s4.picture}" }]).length, "and gives a picture: " + refs([said, shot2, conv3, conv4, { type: "paste", text: "{s4.picture}" }]).join());
ok(A.risks([said, shot2, conv3, { ...said, id: "s5" }, conv4], cat).includes("Writes files"), "a text after it is the result again");
ok(A.risks([shot, conv({ files: "{files}" }), { ...conv4, id: "s3" }], cat).join() === "Writes files,Writes files", "a Convert of files sets no {result}");
// Same as a picture with nothing to match stops the run, so it is a repair, as the editor warns
for (const more of [{}, { like: "" }, { like: "{picture}" }]) ok(refs([conv({ files: "{files}", resize: "same", ...more })]).some((w) => /like in/.test(w)), "same with no Screenshot and no like: warned " + JSON.stringify(more));
ok(refs([made, conv({ files: "{s1.picture}", resize: "same" })]).some((w) => /like in/.test(w)), "a made picture is no Screenshot: warned");
ok(!refs([shot, conv({ files: "{files}", resize: "same", like: "{picture}" })]).length, "with a Screenshot: fine");
console.log(n + " unit checks passed");

// 2. The page
if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, flushSave } = require("./lib/wait");
const pill = (id, steps) => ({ id, label: id, slot: "", input: "none", hint: "", steps });
const MODELS = [{ id: "sun", name: "Sunburst", provider: "openai", model: "gpt-image-2.5-sunburst", effort: "medium" }, { id: "omni", name: "Omni", provider: "google", model: "gemini-omni-1.1-flash", effort: "medium" },
  { id: "chat", name: "Sonnet", provider: "anthropic", model: "claude-sonnet-5.5", effort: "medium" }];
const AI = (model = "sun", id = "s4", more = {}) => ({ type: "ai", id, panel: false, model, instruction: "", message: "Make it blue", ...more });
const REGION = [{ type: "screenshot", id: "s1", capture: "screen" }, { type: "screenshot", id: "s2", capture: "region" }];

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const settings = clone(DEFAULTS);
  settings.models = clone(MODELS);
  for (const k of ["openai", "google"]) settings.providers[k] = { keySource: "paste", env: "", key: "mock-encrypted:x" };
  const chain = clone(CHAIN.pill.steps);
  chain[3].model = "sun";
  settings.rings.find((r) => r.id === "text").pills.push(
    { ...pill("p_chain", chain), label: "Gen Edit" },
    { ...pill("p_pick", [...clone(REGION), AI(), { type: "convert", id: "s5", files: "{s4.picture}" }, { type: "paste", id: "s6", text: "{s5.picture}" }]), label: "Gen Edit" },
    pill("p_files", [...clone(REGION), { type: "convert", id: "s5", files: "{files}", format: "jpg", quality: 80 }]),
    pill("p_none", [{ type: "convert", id: "s5", files: "{files}", resize: "same" }]),
    pill("p_ai_only", [AI(), { type: "convert", id: "s5", files: "{files}", resize: "same" }]),
    pill("p_empty", [{ type: "screenshot", id: "s1" }, AI("sun", "s2"), { type: "convert", id: "s5", files: "{s2.answer}", resize: "same" }, { type: "paste", text: "{result}" }]),
    pill("p_late", [{ type: "convert", id: "s5", files: "{files}", resize: "same", like: "{s6.picture}" }, { type: "screenshot", id: "s6" }]),
    pill("p_vid", [AI("omni", "s1"), { type: "convert", id: "s5", files: "{s1.answer}" }, { type: "paste", text: "{s5.picture}" }]),
    pill("p_vidfile", [AI("omni", "s1"), { type: "convert", id: "s5", files: "{s1.file}" }]),
    pill("p_gives", [AI("sun", "s1"), { type: "convert", id: "s5", files: "{s1.answer}" }, AI("chat", "s2", { instruction: "Say", message: "x" }), { type: "convert", id: "s6", files: "{s2.answer}" }, { type: "convert", id: "s7", files: "{result}" }]),
    pill("p_mix", [{ type: "screenshot", id: "s1" }, { type: "convert", id: "s5", files: "Look {s1.picture}" }]),
    pill("p_files_same", [{ type: "screenshot", id: "s1" }, { type: "convert", id: "s5", files: "{files}", format: "jpg", resize: "same", like: "{s1.picture}" }]),
    pill("p_result", [AI("chat", "s1", { instruction: "Say", message: "x" }), { type: "screenshot", id: "s2" }, { type: "convert", id: "s3", files: "{s2.picture}" }, { type: "paste", id: "s4", text: "{result}" }, { type: "paste", id: "s6" }, { type: "paste", id: "s7", text: "Look {result}" }, { type: "convert", id: "s5", files: "{result}" }]),
    pill("p_type", [{ type: "screenshot", id: "s1" }, { type: "convert", id: "s2", files: "{s1.picture}", format: "jpg", quality: 80 }]),
    pill("p_two", [{ type: "screenshot", id: "s1" }, { type: "screenshot", id: "s2" }, { type: "convert", id: "s5", files: "{files}", resize: "same" }]));
  const browser = await require("./lib/browser").launch(chromium, {});
  const errors = [];
  const p = await browser.newPage({ viewport: { width: 1360, height: 900 } });
  await p.clock.install();
  p.on("pageerror", (e) => errors.push(e.message));
  p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
  await p.addInitScript((o) => { window.rondellMock = o; }, { settings, defaults: clone(DEFAULTS) });
  const saves = [];
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] save")) { const v = await m.args()[1].jsonValue().catch(() => undefined); if (v !== undefined) saves.push(v); } });
  const pillIn = (s, id) => s.rings.flatMap((x) => x.pills).find((x) => x.id === id);
  const saved = async (id, test) => pillIn(await poll(async () => { await flushSave(p); return saves.filter((x) => pillIn(x, id) && test(pillIn(x, id))).at(-1); }, { what: `a save of ${id}` }), id);
  const open = async (id, at = -1) => {
    await p.goto("about:blank");
    await p.goto("file://" + path.join(root, "settings", "index.html") + "#still=1&page=rings&ring=text&edit=" + id);
    await p.waitForSelector(".pill-panel .step-sum");
    await p.waitForFunction(() => Object.keys(S.makes).length > 0);
    await card(at).locator(".step-main").first().click();
    await p.waitForSelector(".insp .ins-head");
  };
  const card = (i) => p.locator(".ed-steps > .steps > .step").nth(i);
  const texts = (s) => p.$$eval(s, (e) => e.map((x) => x.textContent.trim()));
  // what a step lacks: its warn marks' messages (one per field, several joined with ". ")
  const needs = () => p.$$eval(".insp .df-need:not([hidden])", (l) => l.flatMap((m) => document.getElementById(m.getAttribute("aria-describedby")).textContent.split(". ")));
  const labels = () => texts(".insp .field:not([hidden]) > label");
  const sums = () => p.$$eval(".ed-steps .step-sum", (e) => e.map((x) => x.textContent));
  const warned = () => p.$$eval(".ed-steps .step-sum", (e) => e.map((x) => !!x.querySelector(".step-warn")));
  const fieldDD = (label) => p.locator(`.insp .field:has(> label:text-is("${label}")) .dd`).first();
  const opts = () => p.$$eval(".popup .opt", (o) => o.map((x) => x.querySelector(".grow").textContent));
  const choose = async (label, opt) => { await fieldDD(label).click(); await p.click(`.popup .opt:has(.grow:text-is("${opt}"))`); };
  const gives = () => texts(".insp .df-gives .gv-l");
  const tryAll = async (at = -1) => {
    await card(at).locator(":scope > .step-head > .st-go").evaluate((b) => b.click());
    for (let k = 0; k < 4; k++) await p.clock.runFor(1000);
    await p.waitForFunction(() => !TRY.busy && !!TRY.res);
    return p.evaluate(() => TRY.res.trace.map((t) => t.text));
  };
  // what's on screen with its label burned in
  const labelled = async (file, text, clip) => {
    await p.mouse.move(0, 0);
    const shot = (await p.screenshot(clip ? { clip } : {})).toString("base64");
    const w = clip ? clip.width : 1360, h = clip ? clip.height : 900;
    const l = await browser.newPage({ viewport: { width: Math.ceil(w) + 32, height: Math.ceil(h) + 72 } });
    await l.setContent(`<body style="margin:0;padding:16px;background:#1b1b1b;font:600 15px system-ui;color:#eee"><div style="margin-bottom:12px">${text}</div><img style="display:block" src="data:image/png;base64,${shot}"></body>`);
    await l.screenshot({ path: path.join(out, file), fullPage: true });
    await l.close();
  };

  // N33: the fixture's cases, by the page's STEPS.convert.gives and the agent's twin
  await open("p_gives", 1);
  const page = await p.evaluate((cases) => cases.map((c) => {
    S.makes.m = mockMakes(c.provider, c.model);
    const ai = { type: "ai", id: "s1", model: "m" }, st = { type: "convert", id: "s2", files: c.convert.files }, was = REF_PILL;
    REF_PILL = { steps: [ai, st] };
    const gives = STEPS.convert.gives(st).map((f) => f.key);
    REF_PILL = was;
    delete S.makes.m;
    return gives;
  }), GIVES.filter((c) => c.convert));
  GIVES.filter((c) => c.convert).forEach((c, i) => {
    ok(page[i].join() === c.convert.gives.join(), `${c.model}: Convert of ${c.convert.files} gives ${c.convert.gives}: ${page[i]}`);
    const ai = { type: "ai", id: "s1", model: "m" }, w = [];
    A.checkRefs([ai, { type: "convert", id: "s2", files: c.convert.files }, { type: "paste", text: `{s2.${c.convert.gives[0]}}` }], { ...CAT, makes: { m: { outs: c.outs } } }, (x) => w.push(x));
    ok(!w.length, `agent.js agrees on ${c.model}: ${w.join()}`);
  });
  ok((await gives()).join() === "Converted picture", "an image model's answer: a picture: " + (await gives()).join());
  ok(!(await p.locator(".insp .df-gives .dpvw, .insp .df-gives .df-pic").count()), "Try it never makes it: no picture placeholder");
  await card(3).locator(".step-main").first().click();
  ok((await gives()).join() === "Converted files", "a writing model's answer: files: " + (await gives()).join());
  await card(4).locator(".step-main").first().click();
  ok((await gives()).join() === "Converted files", "{result} after a writing model: files: " + (await gives()).join());

  // N33: {result} alone after a picture Convert is the picture, as the engine's last_made; beside text it stays the text
  await open("p_result", 3);
  ok((await sums())[3] === "Paste text · Converted picture 1", "Paste {result}: " + (await sums())[3]);
  ok((await texts(".insp .tpl-edit .token")).join() === "Converted picture 1", "its chip: " + (await texts(".insp .tpl-edit .token")).join());
  ok((await sums())[4] === "Paste text · Converted picture 1", "an empty Paste: " + (await sums())[4]);
  await card(5).locator(".step-main").first().click();
  ok((await texts(".insp .tpl-edit .token")).join() === "AI answer", "beside text: " + (await texts(".insp .tpl-edit .token")).join());
  await card(6).locator(".step-main").first().click();
  ok((await gives()).join() === "Converted picture" && !(await labels()).includes("Format"), "Convert {result}: " + (await gives()).join() + " " + (await labels()).join());
  ok(await p.evaluate(() => Agent.riskOf(REF_PILL.steps[6], true, undefined, undefined, { makes: S.makes }, REF_PILL.steps.slice(0, 6)) === null), "it writes nothing");

  // T18: typing beside a picture chip keeps the field, Format and Quality come and go around it
  await open("p_type");
  ok((await labels()).join("|") === "Files|Size", "a picture: " + (await labels()).join("|"));
  await p.click(".insp .tpl-edit");
  await p.keyboard.press("End");
  await p.evaluate(() => { window.typedIn = document.activeElement; });
  await p.keyboard.type("a");
  ok((await labels()).join("|") === "Files|Format|Size|Quality", "beside text it is files: " + (await labels()).join("|"));
  ok(await p.evaluate(() => window.typedIn.isConnected && document.activeElement === window.typedIn), "the field being typed in stays, with its focus");
  ok((await p.textContent(".insp .ins-desc")) === "Saves pictures in another format or size.", "and what it does: " + (await p.textContent(".insp .ins-desc")));
  await p.keyboard.type("b");
  ok(/ab/.test((await saved("p_type", (x) => /ab/.test(x.steps[1].files))).steps[1].files), "both letters went in");
  await p.keyboard.press("Backspace");
  await p.keyboard.press("Backspace");
  ok((await labels()).join("|") === "Files|Size" && await p.evaluate(() => document.activeElement === window.typedIn), "a picture again, still typing: " + (await labels()).join("|"));

  // What the models make comes with the pane open: Format and Quality follow, and the field stays
  await open("p_gives", 1);
  const makes = await p.evaluate(() => { const m = S.makes; S.makes = {}; return m; });
  await card(0).locator(".step-main").first().click();
  await card(1).locator(".step-main").first().click();
  ok((await labels()).includes("Format"), "not known yet: files: " + (await labels()).join("|"));
  await p.evaluate((m) => { window.typedIn = document.querySelector(".insp .tpl-edit"); S.makes = m; editorHooks.makes(); }, makes);
  ok((await labels()).join("|") === "Files|Size", "known: a picture: " + (await labels()).join("|"));
  ok(await p.evaluate(() => window.typedIn.isConnected), "its field stays");

  // Files takes a picture alone: the picker offers it and Selected files, no video; beside text it warns; a video warns
  await open("p_pick", 3);
  ok((await sums())[3] === "Convert images", "a picture, its size kept: no format on its card: " + (await sums())[3]);
  ok((await labels()).join("|") === "Files|Size", "a picture: no Format or Quality: " + (await labels()).join("|"));
  ok(!(await warned()).some(Boolean), "a lone picture: no warnings: " + (await needs()).join());
  ok(await p.$eval(".insp .tpl-edit .token", (t) => !t.classList.contains("warn")), "its chip is good");
  await p.locator(".insp .step-body button", { hasText: "Add data" }).first().click();
  await p.waitForSelector(".popup .opt");
  const rows = await texts(".popup .opt");
  await p.keyboard.press("Escape");
  ok(["Generated picture", "Screenshot 1", "Screenshot 2", "Selected files"].every((r) => rows.some((x) => x.startsWith(r))), "the picker: " + rows.join());
  await open("p_vidfile");
  ok((await warned()).at(-1) && (await p.$eval(".insp .tpl-edit .token", (t) => t.classList.contains("warn"))), "a made video in Files warns");
  await open("p_mix");
  ok((await warned()).at(-1) && (await labels()).includes("Format"), "a picture beside text is no picture, and warns: " + (await sums()).at(-1));

  // Same as a picture: the dropdown lists only the pictures before it; picking the mode fills the latest Screenshot (through
  // changed(): saved, Undo sees it); the card names it
  await open("p_pick", 3);
  await fieldDD("Size").click();
  ok((await opts()).join("|") === "Keep the size|Longest side|Percent|Same as a picture", "Size: " + (await opts()).join("|"));
  await p.keyboard.press("Escape");
  await choose("Size", "Same as a picture");
  ok((await labels()).join("|") === "Files|Size|Picture", "its fields: " + (await labels()).join("|"));
  const st = (await saved("p_pick", (x) => x.steps[3].resize === "same")).steps[3];
  ok(st.like === "{s2.picture}", "filled with the latest Screenshot: " + JSON.stringify(st));
  ok((await sums())[3] === "Convert images · Same size as Screenshot 2", "its card: " + (await sums())[3]);
  ok((await p.textContent(".insp .field:has(> label:text-is('Picture')) .dd-label")).trim() === "Screenshot 2", "the dropdown shows it");
  ok(await p.evaluate(() => { const b = document.querySelector(".insp .field:has(> label) .dd"); return b && b.tagName === "BUTTON"; }), "a shared dropdown");
  await fieldDD("Picture").click();
  await p.waitForSelector(".popup .opt");
  ok((await opts()).join("|") === "Generated picture|Screenshot 2|Screenshot 1", "only the pictures before it, nearest first: " + (await opts()).join("|"));
  await labelled("convert-size-dropdown.png", "Same as a picture, dropdown open");
  await p.click('.popup .opt:has(.grow:text-is("Generated picture"))');
  const st2 = (await saved("p_pick", (x) => x.steps[3].like === "{s4.picture}")).steps[3];
  ok(st2.like === "{s4.picture}" && (await sums())[3] === "Convert images · Same size as Generated picture", "another pick: " + (await sums())[3]);
  await choose("Size", "Same as a picture");
  ok((await saved("p_pick", (x) => x.steps[3].like === "{s4.picture}")).steps[3].like === "{s4.picture}", "the mode again keeps the pick");
  await choose("Size", "Keep the size");
  const kept = (await saved("p_pick", (x) => !("resize" in x.steps[3]))).steps[3];
  ok(!("like" in kept), "another size: like goes: " + JSON.stringify(kept));
  ok(!(await labels()).includes("Picture"), "and its field");

  // A file input keeps Format and writes; same on files
  await open("p_files");
  ok((await labels()).join("|") === "Files|Format|Size|Quality", "files: " + (await labels()).join("|"));
  ok((await sums()).at(-1) === "Convert images · JPG", "files' card");
  await choose("Size", "Same as a picture");
  ok((await saved("p_files", (x) => x.steps[2].resize === "same")).steps[2].like === "{s2.picture}", "files fill it too");
  ok((await sums()).at(-1) === "Convert images · JPG, same size as Screenshot 2", "files' card: " + (await sums()).at(-1));
  await open("p_files_same");
  let t = await tryAll();
  ok(t.at(-1) === "Would resize 3 pictures to the size of Screenshot", "Try it, files: " + t.join("|"));

  // Problems: none on its path; only a made picture and like empty; a like that doesn't run before it
  await open("p_none");
  ok((await needs()).join() === "Needs a Screenshot first" && (await warned()).at(-1), "no picture: " + (await needs()).join());
  await p.click(".insp .df-add");
  await p.waitForFunction(() => document.querySelectorAll(".ed-steps > .steps > .step").length === 2);
  ok(!(await needs()).length && !(await warned()).some(Boolean), "with the Screenshot it adds, an empty like is fine: " + (await needs()).join());
  ok((await sums()).at(-1) === "Convert images · PNG, same size as Screenshot", "its card reads the latest: " + (await sums()).at(-1));
  ok((await p.textContent(".insp .field:has(> label:text-is('Picture')) .dd-label")).trim() === "Screenshot", "and the dropdown");
  await open("p_ai_only");
  ok((await needs()).join() === "Pick the picture to match", "a made picture to pick: " + (await needs()).join());
  await open("p_late", 0);
  ok((await needs()).some((x) => /doesn.t run before this/.test(x)), "a later step: " + (await needs()).join());
  await open("p_two");
  ok((await sums()).at(-1) === "Convert images · PNG, same size as Screenshot 2" && !(await warned()).some(Boolean), "an empty like with two: " + (await sums()).at(-1));

  // Try it (N31): what it would do, what's after says so; an empty like; a video is a readable error; nothing to match
  await open("p_chain");
  t = await tryAll();
  ok(t.slice(-2).join("|") === "Would resize the picture to the size of Screenshot 2|Would paste a picture", "Try it, the chain: " + t.join("|"));
  await open("p_empty");
  t = await tryAll();
  ok(t.slice(-2).join("|") === "Would resize the picture to the size of Screenshot|Would paste a picture", "an empty like and {result}: " + t.join("|"));
  await open("p_vid");
  t = await tryAll();
  ok(t.at(-1) === "Convert images: a video isn't a picture" && t.length === 2, "a video: " + t.join("|"));
  await open("p_ai_only");
  t = await tryAll();
  ok(t.at(-1) === "Convert images: the picture it should match didn't run", "nothing to match: " + t.join("|"));

  // The chain as the editor shows it
  await open("p_chain", 4);
  ok((await sums())[4] === "Convert images · Same size as Screenshot 2", "the chain's card: " + (await sums()).join("|"));
  ok(!(await warned()).some(Boolean), "no warnings in the chain: " + (await sums()).join("|"));
  ok((await gives()).join() === "Converted picture" && (await labels()).join("|") === "Files|Size|Picture", "the filled step: " + (await labels()).join("|"));
  await card(5).scrollIntoViewIfNeeded();
  await labelled("convert-gen-edit-chain.png", "Filled Convert images step in the Gen Edit chain");

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})().catch((e) => { console.error("FAIL: " + (e.stack || e)); process.exit(1); });
