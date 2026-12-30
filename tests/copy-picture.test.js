// Copy to clipboard with a picture: its description, a Screenshot's picture offered and taken in Text when it is alone
// there (its chip, card line, no problem, Try it's "Would copy a picture"), beside other text a warning, text as before.
// node tests/copy-picture.test.js [out dir] 
const path = require("path");
const fs = require("fs");
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const CAT = require(path.join(__dirname, "agent-eval.catalog.json"));
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

const DESC = "Copies text or a picture to paste anywhere.";
ok((CAT.steps.find((s) => s.type === "copy") || {}).desc === DESC, "the builder's catalog has the description (node tests/agent-eval.js --refresh)");
console.log(n + " unit checks passed");

if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const pill = (id, steps) => ({ id, label: id, slot: "", input: "none", hint: "", steps });
const SHOT = { type: "screenshot", id: "s1", capture: "region" };

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium);
  const errors = [];
  const settings = clone(DEFAULTS);
  settings.rings.find((x) => x.id === "text").pills.push(
    pill("p_pic", [clone(SHOT), { type: "copy", text: "{s1.picture}" }]),
    pill("p_mix", [clone(SHOT), { type: "copy", text: "Look: {s1.picture}" }]),
    pill("p_text", [clone(SHOT), { type: "copy", text: "{selection}" }]));
  const p = await browser.newPage({ viewport: { width: 1360, height: 900 } });
  await p.clock.install();
  p.on("pageerror", (e) => errors.push(e.message));
  p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
  await p.addInitScript((o) => { window.rondellMock = o; }, { settings, defaults: clone(DEFAULTS) });
  const go = async (id) => {
    await p.goto("about:blank");
    await p.goto("file://" + path.join(root, "settings", "index.html") + "#still=1&page=rings&ring=text&edit=" + id);
    await p.waitForSelector(".pill-panel .step-sum");
    await p.locator(".ed-steps > .steps > .step").last().locator(".step-main").first().click();
    await p.waitForSelector(".insp .tpl-edit");
  };
  const sum = () => p.$$eval(".ed-steps .step-sum", (e) => e.map((x) => x.textContent).at(-1));
  const warned = () => p.$$eval(".ed-steps .step-sum", (e) => !!e.at(-1).querySelector(".step-warn"));
  const chip = () => p.$eval(".insp .tpl-edit .token", (t) => ({ name: t.firstChild.textContent, warn: t.classList.contains("warn"), title: t.title }));
  const picker = async () => {
    await p.locator(".insp .step-body button", { hasText: "Add data" }).first().click();
    await p.waitForSelector(".popup .opt");
    const r = await p.$$eval(".popup .opt", (e) => e.map((x) => x.textContent.trim()));
    await p.keyboard.press("Escape");
    return r;
  };
  const runTo = async () => {
    await p.locator(".ed-steps > .steps > .step").last().locator(":scope > .step-head > .st-go").evaluate((b) => b.click());
    for (let k = 0; k < 3; k++) await p.clock.runFor(1000);
    await p.waitForFunction(() => !TRY.busy && !!TRY.res);
    await p.locator(".ed-steps > .steps > .step").last().locator(".step-main").first().click();
    await p.waitForSelector(".insp .try-trace .tt-t");
    return p.$$eval(".insp .try-trace .tt-t", (e) => e.map((x) => x.textContent));
  };

  // the picture alone: its chip, the card names it plainly, no problem, the picker offers it, Try it says a picture
  await go("p_pic");
  ok((await p.textContent(".insp .ins-desc")) === DESC, "the description: " + (await p.textContent(".insp .ins-desc")));
  ok(JSON.stringify(await chip()) === '{"name":"Screenshot","warn":false,"title":""}', "the picture's chip: " + JSON.stringify(await chip()));
  ok((await sum()) === "Copy to clipboard · the screenshot" && !(await warned()), "its card: " + (await sum()));
  ok((await picker()).some((r) => r.startsWith("Screenshot") && !r.includes("·")), "Text alone offers the Screenshot's picture");
  ok(JSON.stringify(await runTo()) === '["Would copy a picture"]', "Try it: a picture, not the image");
  // the pane, labelled
  await p.mouse.move(0, 0);
  const clip = await p.evaluate(() => {
    const r = document.querySelector(".insp").getBoundingClientRect(), kids = [...document.querySelector(".insp").children].filter((e) => !e.hidden && e.getClientRects().length);
    return { x: r.left, y: r.top, width: r.width, height: Math.min((kids.length ? kids.at(-1).getBoundingClientRect().bottom : r.bottom) + 20, innerHeight) - r.top };
  });
  const pane = (await p.screenshot({ clip })).toString("base64");
  const label = await browser.newPage({ viewport: { width: Math.ceil(clip.width) + 32, height: Math.ceil(clip.height) + 72 } });
  await label.setContent(`<body style="margin:0;padding:16px;background:#1b1b1b;font:600 15px system-ui;color:#eee">
    <div style="margin-bottom:12px">Copy to clipboard: Text is the Screenshot's picture</div><img style="display:block" src="data:image/png;base64,${pane}"></body>`);
  await label.screenshot({ path: path.join(out, "copy-picture.png"), fullPage: true });
  await label.close();

  // beside other text a picture is nothing: a warning on its chip and card; there the picker offers text only
  await go("p_mix");
  ok(JSON.stringify(await chip()) === '{"name":"Screenshot","warn":true,"title":"Screenshot isn’t text"}', "a mixed field's chip warns: " + JSON.stringify(await chip()));
  ok((await sum()) === "Copy to clipboard · “Look: the screenshot”" && (await warned()), "a mixed field's card: " + (await sum()));
  ok(!(await picker()).some((r) => r.startsWith("Screenshot") && !r.includes("·")), "beside text no picture is offered");

  // text as before
  await go("p_text");
  ok((await sum()) === "Copy to clipboard · “the selected text”" && !(await warned()), "text: " + (await sum()));
  const line = await runTo();
  ok(line.length === 1 && line[0].startsWith("Would copy: "), "Try it: text as before: " + JSON.stringify(line));

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})().catch((e) => { console.error(e); process.exit(1); });
