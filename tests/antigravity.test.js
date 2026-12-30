// The Antigravity CLI on the Settings pages (docs/models-and-providers.md): its row in Models in its three states, asked
// when the page opens and on focus and never twice at once, no trace of it without the program, adding a model of its,
// and who builds a described pill: the dropdown beside Build, the saved choice, what is sent, a missing sign-in, the
// keyboard. On the mock host. node tests/antigravity.test.js [out dir]
const path = require("path");
const fs = require("fs");
const A = require(path.join(__dirname, "..", "settings", "agent.js"));
const { withPresets } = require("./lib/presets");
const root = path.join(__dirname, "..");
const out = process.argv[2] || path.join(__dirname, "out");
const DEFAULTS = withPresets(JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8")));
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// Its errors in the builder's bar: its own words, never read as Gemini's
const E = (detail) => { const e = A.errorText({ error: detail.slice(0, 40), status: 0, detail }, "antigravity"); return [e.kind, e.title, e.detail].join("|"); };
ok(E("Antigravity CLI isn't signed in: run agy in a terminal") === "signin|Antigravity CLI isn't signed in: run agy in a terminal|", "not signed in: one line");
ok(E("Antigravity CLI stopped unexpectedly") === "failed|Antigravity CLI stopped unexpectedly|", "its other failures: one line");
ok(E("Timed out") === "timeout|Antigravity CLI took too long|" && E("Refused") === "refused|Antigravity CLI wouldn't build this|", "a timeout, a refusal");
ok(E("API key quota exceeded") === "failed|Couldn't build that|API key quota exceeded", "the program's own error isn't a Gemini key's");

if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, settled, flushSave } = require("./lib/wait");
const PAGE = "file://" + path.join(root, "settings", "index.html") + "#still=1";
const ROW = ".prov-row[data-prov='antigravity']";
const MODEL = { id: "hydrogen", name: "Gemini Hydrogen (Low)", provider: "antigravity", model: "gemini-4-hydrogen-low", effort: "medium", fallback: false };

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await require("./lib/browser").launch(chromium, { fast: true });
  const errors = [];
  // A page on the mock host with the program in `state` (none: not found) and a Google key (hash "&mock=nokey": none); p.ops: what it posts
  const open = async (state, { settings = {}, models = [], hash = "" } = {}) => {
    const p = await browser.newPage({ viewport: { width: 1200, height: 900 } });
    p.on("pageerror", (e) => errors.push(e.message));
    await p.addInitScript(([state, s]) => {
      window.rondellMock = { settings: s, ...(state ? { antigravity: state } : {}) };
      window.__ops = [];
    }, [state, Object.assign(clone(DEFAULTS), hash ? {} : { providers: { ...clone(DEFAULTS.providers), google: { keySource: "env", env: "GEMINI_API_KEY", key: "" } } }, settings, { models: [...clone(DEFAULTS.models), ...models] })]);
    await p.goto(PAGE + hash);
    await p.evaluate(() => { const post = host.post; host.post = (m) => { window.__ops.push(JSON.parse(JSON.stringify(m))); return post.call(host, m); }; });
    await p.waitForSelector(".nav-rings .nav-ring");
    p.ops = (op) => p.evaluate((op) => window.__ops.filter((m) => m.op === op), op);
    return p;
  };
  const models = async (p) => { await p.click("#nav >> text=Models"); await p.waitForSelector(".prov-row"); };
  const bar = async (p) => { await p.click(".nav-rings .nav-ring >> nth=0"); await p.waitForSelector(".ag-in"); };
  const focus = (p, state) => p.evaluate((s) => { window.rondellMock.antigravity = s; window.dispatchEvent(new Event("focus")); }, state);
  const status = (p) => p.$eval(ROW, (e) => e.querySelector(".prow-st").textContent + "|" + e.querySelector(".sdot").className + "|" + e.getAttribute("aria-label"));
  const rows = (p) => p.$$eval(".lg > .prov-row", (l) => l.map((e) => e.dataset.prov));
  const saves = async (p) => { await flushSave(p); return (await p.ops("save")).map((m) => m.settings.buildWith); };

  // Not found: the pages show nothing of it
  let p = await open("");
  await bar(p);
  await poll(async () => (await p.evaluate(() => S.agy)) === "missing", { what: "the state" });
  ok(!(await p.$(".ag-by")) && (await p.textContent(".agent")) === "Build", "not found: the bar has no dropdown");
  await models(p);
  ok(!(await p.$(ROW)) && (await p.textContent(".more-b")) === "More providers12", "not found: no row, More providers as ever");
  await p.click(".prov-row[data-prov='google']");
  await p.click("#modInsp button:has-text('Add model')");
  ok(!(await p.$(".modal .mode-card:has-text('Antigravity')")) && (await p.$$(".modal .mode-card")).length === 5, "and no choice in the add-model dialog");
  await p.keyboard.press("Escape");
  await p.close();

  // A picked Antigravity CLI that is gone: the Google key builds, as before
  p = await open("", { settings: { buildWith: "antigravity" } });
  await bar(p);
  await poll(async () => (await p.evaluate(() => S.agy)) === "missing" && !(await p.$(".ag-by")), { what: "the dropdown to go" });
  await p.fill(".ag-in", "translate to German");
  await p.press(".ag-in", "Enter");
  ok((await p.ops("agentBuild"))[0].preset.provider === "google", "gone: built on the Google key, as the bar shows");
  await p.close();

  // Its row: one short state each, no key, no address
  for (const [state, text, tone] of [["in", "Signed in", "ok"], ["out", "Not signed in", "warn"], ["", "Not found", "off"]]) {
    for (const look of ["dark", "light"]) {
      p = await open(state, { settings: { appearance: look }, models: [MODEL] });
      await models(p);
      await poll(async () => (await status(p)).startsWith(text), { what: "the row's state" });
      ok((await status(p)) === `${text}|sdot ${tone}|Antigravity CLI, ${text}` && await p.isVisible(ROW + " .ico-c svg.lic"), "the row: " + await status(p));
      await p.click(ROW);
      ok((await p.textContent("#modInsp .ins-head")) === "Antigravity CLI" && !(await p.$("#modInsp :is(input, .seg)")), "its pane: no key, no address");
      ok((await p.textContent("#modInsp .prov-models")) === "Gemini Hydrogen (Low)gemini-4-hydrogen-low", "its models");
      await settled(p);
      await p.screenshot({ path: path.join(out, `models-${{ in: "signed-in", out: "not-signed-in" }[state] || "not-found"}-${look}.png`) });
      await p.close();
    }
  }

  // Asked when Models opens and on focus, never twice at once; an answer leaves what is being typed and the focus alone
  p = await open("");
  await bar(p);
  await poll(async () => (await p.evaluate(() => S.agy)) === "missing", { what: "the state" });
  await p.click(".nav-rings .nav-ring >> nth=1");
  ok((await p.ops("antigravity")).length <= 1, "the bar asks once per window, not at every repaint");
  await models(p);
  await p.click(".prov-row[data-prov='mistral'], .prov-row[data-prov='openai']");
  await p.click("#modInsp .seg-b:has-text('Paste')");
  await p.click("#modInsp input[type=password]");
  await p.keyboard.type("sk-one");
  await p.evaluate(() => { window.__in = document.activeElement; const r = document.querySelector(".lg > .prov-row"); window.__first = r; });
  const before = await rows(p);
  await focus(p, "out");
  await p.waitForSelector(ROW);
  await p.keyboard.type("-two");
  ok(await p.evaluate(() => document.activeElement === window.__in && window.__in.value === "sk-one-two" && window.__first.isConnected), "its row comes without a repaint under the typing");
  ok((await rows(p)).filter((k) => k !== "antigravity").join() === before.join() && (await rows(p)).indexOf("antigravity") > 0, "no other row moves: " + await rows(p));
  await p.focus(ROW);
  await focus(p, "in");
  await poll(async () => (await status(p)).startsWith("Signed in"), { what: "the new state" });
  ok(await p.evaluate((r) => document.activeElement === document.querySelector(r), ROW), "a focused row keeps the focus");
  const asked = await p.evaluate(() => {   // (the mock doesn't answer until the end)
    const reply = window.settingsHost, late = [];
    window.settingsHost = (m) => (m.op === "antigravity" ? late.push(m) : reply(m));
    const from = window.__ops.filter((m) => m.op === "antigravity").length, count = () => window.__ops.filter((m) => m.op === "antigravity").length - from;
    for (let i = 0; i < 3; i++) window.dispatchEvent(new Event("focus"));
    const waiting = count();
    window.settingsHost = reply;
    reply({ op: "antigravity", state: "in" });
    window.dispatchEvent(new Event("focus"));
    return [waiting, count()].join();
  });
  ok(asked === "1,2", "not asked again while an answer is on its way: " + asked);

  // The program is gone, with no model of it saved: its row and its pane go too, the first provider is picked
  const pane = () => p.evaluate(() => [document.querySelector("#modInsp .ins-head").textContent, [...document.querySelectorAll(".prov-row.sel")].map((e) => e.dataset.prov).join(), (document.activeElement.dataset || {}).prov].join("|"));
  const answered = () => poll(() => p.evaluate(() => !agyWait), { what: "the last answer" });
  await p.click(ROW);
  ok((await pane()) === "Antigravity CLI|antigravity|antigravity", "picked: " + await pane());
  await answered();
  await focus(p, "");
  await poll(async () => !(await p.$(ROW)), { what: "its row to go" });
  const first = (await rows(p))[0];
  ok((await rows(p)).join() === before.join() && (await pane()).endsWith(`|${first}|${first}`) && !(await pane()).startsWith("Antigravity"), "gone: the first provider is picked, with its pane and the focus: " + await pane());
  await focus(p, "in");
  await p.waitForSelector(ROW);
  await p.click(".prov-row[data-prov='openai']");
  await answered();
  await focus(p, "");
  await poll(async () => !(await p.$(ROW)), { what: "its row to go again" });
  ok((await pane()).startsWith("OpenAI|openai|"), "another picked provider stays picked: " + await pane());
  await focus(p, "in");
  await p.waitForSelector(ROW);

  // A model of its list, by its name there, with no effort to pick
  await p.click(ROW);
  await p.click("#modInsp button:has-text('Add model')");
  await p.waitForSelector(".modal .pick-list .opt");
  ok((await p.getAttribute(".modal .mode-card:has-text('Antigravity CLI')", "aria-checked")) === "true" && !(await p.isVisible(".modal .seg[aria-label='Effort']")), "its Add model: set to it, no Effort");
  await settled(p);
  await p.screenshot({ path: path.join(out, "antigravity-add-model.png") });
  await p.click(".modal .pick-list .opt:has-text('gemini-4-hydrogen-low')");
  ok((await p.inputValue(".modal input[maxlength='28']")) === "Gemini Hydrogen (Low)", "named as its list names it");
  await p.click(".modal button:has-text('Add model')");
  await flushSave(p);
  const added = (await p.ops("save")).at(-1).settings;
  ok(added.models.some((m) => m.provider === "antigravity" && m.model === "gemini-4-hydrogen-low") && !added.providers.antigravity, "saved, and no key entry for it");
  ok(await p.evaluate(() => { const id = S.settings.models.find((m) => m.provider === "antigravity").id; return modelLogo(id) === "terminal" && !onThisPc("antigravity"); }), "its pills wear the terminal; it is a cloud provider");
  await p.close();

  p = await open("out");
  await models(p);
  await p.click(ROW);
  await p.click("#modInsp button:has-text('Add model')");
  await poll(async () => (await p.textContent(".modal p.hint")).startsWith("Antigravity CLI isn't signed in: run agy in a terminal."), { what: "why there's no list" });
  await p.close();

  // Who builds: the dropdown shows it before Build is pressed; a pick is saved and is what builds
  for (const look of ["dark", "light"]) {
    p = await open("in", { settings: { appearance: look } });
    await bar(p);
    await p.waitForSelector(".ag-by");
    ok((await p.textContent(".ag-by")) === "Google key" && await p.$eval(".ag-by", (e) => e.nextElementSibling.matches(".ag-go")), "a Google key: it builds, beside Build");
    await settled(p);
    await p.screenshot({ path: path.join(out, `bar-closed-${look}.png`) });
    await p.focus(".ag-in");
    await p.keyboard.press("Tab");
    ok(await p.evaluate(() => document.activeElement.matches(".ag-by")), "Tab from the text reaches it");
    await p.keyboard.press("ArrowDown");
    await p.waitForSelector(".popup .opt");
    ok((await p.$$eval(".popup .opt", (l) => l.map((e) => e.textContent.trim()))).join() === "Google key,Antigravity CLI", "the two builders");
    await settled(p);
    const [pop, go] = await p.evaluate(() => [".popup", ".ag-go"].map((s) => { const r = document.querySelector(s).getBoundingClientRect(); return { l: r.left, r: r.right, t: r.top, b: r.bottom }; }));
    ok(pop.b <= go.t || pop.t >= go.b || pop.r <= go.l, "its list leaves Build free: " + JSON.stringify([pop, go]));
    await p.screenshot({ path: path.join(out, `bar-open-${look}.png`) });
    await p.keyboard.press("ArrowDown");
    await p.keyboard.press("Enter");
    ok((await p.textContent(".ag-by")) === "Antigravity CLI" && await p.evaluate(() => document.activeElement.matches(".ag-by")), "picked with the keys, the focus back on it");
    ok((await saves(p)).at(-1) === "antigravity", "the pick is saved");
    await settled(p);
    await p.screenshot({ path: path.join(out, `bar-antigravity-${look}.png`) });
    if (look === "light") { await p.close(); break; }
    await p.fill(".ag-in", "translate to German");
    await p.press(".ag-in", "Enter");
    const m = (await p.ops("agentBuild"))[0];
    ok(m.preset.provider === "antigravity" && m.preset.model === "gemini-4-hydrogen-low" && m.schema === "json", "Enter in the text builds with it: " + JSON.stringify(m.preset) + m.schema.slice(0, 20));
    ok(await p.isDisabled(".ag-by") && (await p.textContent(".ag-by")) === "Antigravity CLI", "building: it shows who, and can't change");
    await p.waitForSelector(".ag-apply");
    ok(!(await p.isDisabled(".ag-by")), "a draft like any other");
    await p.close();
  }

  // The saved choice wins; none and no Google key: the Antigravity CLI. A state that comes later leaves the typing alone
  p = await open("in", { settings: { buildWith: "antigravity" } });
  await bar(p);
  ok((await p.textContent(".ag-by")) === "Antigravity CLI", "the saved choice wins over a key");
  await p.close();
  p = await open("", { hash: "&mock=nokey" });
  await bar(p);
  await poll(async () => (await p.evaluate(() => S.agy)) === "missing", { what: "the state" });
  await p.fill(".ag-in", "translate");
  await p.press(".ag-in", "Enter");
  await p.waitForSelector(".ag-err");
  ok((await p.textContent(".ag-err")) === "Add a Gemini keyAdd key", "no key and no program: the bar's line as ever");
  await p.focus(".ag-in");
  await p.evaluate(() => { const i = document.querySelector(".ag-in"); i.setSelectionRange(4, 4); window.__in = i; });
  await focus(p, "in");
  await p.waitForSelector(".ag-by");
  ok((await p.textContent(".ag-by")) === "Antigravity CLI" && !(await p.$(".ag-err")), "no key, the program there: it builds, and the line about a key goes");
  ok(await p.evaluate(() => document.activeElement === window.__in && window.__in.selectionStart === 4 && !document.querySelector(".ag-go").disabled), "the text and the caret stay");
  await p.close();

  // Not signed in: one line with Try again; signed in since, it goes
  p = await open("out", { settings: { buildWith: "antigravity" } });
  await bar(p);
  await p.fill(".ag-in", "translate to German");
  await p.press(".ag-in", "Enter");
  await p.waitForSelector(".ag-err");
  ok((await p.textContent(".ag-err")) === "Antigravity CLI isn't signed in: run agy in a terminalTry again" && (await p.inputValue(".ag-in")) === "translate to German", "not signed in: one line, the text kept: " + await p.textContent(".ag-err"));
  await settled(p);
  await p.screenshot({ path: path.join(out, "bar-not-signed-in.png") });
  await focus(p, "in");
  await poll(async () => !(await p.$(".ag-err")), { what: "the line to go" });
  await p.click(".ag-go");
  await p.waitForSelector(".ag-apply");
  await p.close();
  // signed out since the last look: the line stays though the state said signed in
  p = await open("in", { settings: { buildWith: "antigravity" } });
  await bar(p);
  await poll(async () => (await p.evaluate(() => S.agy)) === "in", { what: "the state" });
  await p.evaluate(() => { window.rondellMock.antigravity = "out"; });
  await p.fill(".ag-in", "translate to German");
  await p.press(".ag-in", "Enter");
  await p.waitForSelector(".ag-err .ag-retry");
  ok((await p.evaluate(() => S.agy)) === "out", "a build that says so is the newer word");
  await p.close();

  ok(!errors.length, "no page errors: " + errors.join("; "));
  await browser.close();
  console.log(n + " checks passed");
})().catch((e) => { console.error("FAIL:", e); process.exit(1); });
