// Primary color and pill colors in the Settings page: node tests/colors.test.js [screenshot dir]
// Loads Rondell.defaults.json plus one pill per AI family through a stub host. With a screenshot dir
// it also saves colors-{general,rings,pill}.png there.
const fs = require("fs");
const path = require("path");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, flushSave, settled, answerLeave } = require("./lib/wait");
const { withPresets } = require("./lib/presets");
const shots = process.argv[2] || "";
const dir = path.join(__dirname, "..");
const page = "file://" + path.join(dir, "settings", "index.html") + "#still=1";
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const goSection = async (p, name) => { await p.click("#nav .nav-b:has-text('Settings')"); await answerLeave(p); await p.click(`#nav .nav-ring:has-text('${name}')`); };   // Settings → a section
const openStep = async (p, sel) => { const m = p.locator(sel).first(); if ((await m.getAttribute("aria-expanded")) !== "true") await m.click(); };   // the first step opens with the pill
const shot = async (el, name) => { if (shots) await el.screenshot({ path: path.join(shots, name) }); };

const { withOldRings } = require("./lib/stock-rings");
const defaults = withOldRings(JSON.parse(fs.readFileSync(path.join(dir, "Rondell.defaults.json"), "utf8")));
const js = require("./lib/settings-source")();
const icons = new Function("return " + /const MOCK_ICONS = (\{[\s\S]*?\n\});/.exec(js)[1])();

const settings = withPresets(JSON.parse(JSON.stringify(defaults)));   // the stock AI pills on Claude (fast = Haiku)
delete settings.pillColors;   // older settings: the defaults fill it in
settings.models.push({ id: "flash", name: "Flash", provider: "google", model: "gemini-3-flash", effort: "low" },
  { id: "gpt", name: "GPT", provider: "openai", model: "gpt-5-mini", effort: "low" });
const text = settings.rings.find((r) => r.id === "text");
text.pills = text.pills.filter((x) => x.id !== "sel_translate");   // p_tr below takes its place
text.pills.find((x) => x.slot === "right").steps[0].model = "flash";
text.pills.find((x) => x.slot === "bottom-right").slot = "";   // its spot goes to Translate
text.pills.push(
  { id: "p_gpt", label: "Explain", slot: "top-right", icon: "auto", input: "none", hint: "", steps: [{ type: "ai", model: "gpt", instruction: "", message: "{selection}" }] },
  { id: "p_jev", label: "Scam?", slot: "top-left", icon: "auto", input: "none", hint: "", steps: [{ type: "jev", question: "Is it a scam?", sure: 0.8, yes: "show-stop", no: "continue" }] },
  { id: "p_tr", label: "Translate", slot: "bottom-right", icon: "auto", input: "none", hint: "", color: "red", steps: [{ type: "open", url: "https://translate.google.com/?text={selection}" }] });
const nothing = settings.rings.find((r) => r.id === "nothing");
nothing.pills.find((x) => x.slot === "left").color = "#ABCDEF";

(async () => {
  ok(defaults.pillColors && defaults.pillColors.none === "#eeeae3" && defaults.pillColors.claude === "#d97757", "defaults have pillColors");
  const browser = await require("./lib/browser").launch(chromium);
  const p = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  const errors = [];
  p.on("pageerror", (e) => errors.push(e.message));
  await p.addInitScript(({ settings, defaults, icons }) => {
    window.ipc = { postMessage: (s) => {
      const m = JSON.parse(s);
      if (m.op === "load") setTimeout(() => window.settingsHost({ op: "loaded", settings, defaults, env: [], monitors: [], icons }), 10);
      if (m.op === "save") { window.__saved = m.settings; setTimeout(() => window.settingsHost({ op: "saved", ok: true }), 10); }
    } };
    document.addEventListener("DOMContentLoaded", () => document.body.classList.add("mock"));   // the backdrop, for screenshots
  }, { settings, defaults, icons });
  await p.goto(page);
  await p.waitForSelector(".nav-rings");

  // the page saves an edit 400 ms after the change: flushSave saves it now; then wait until the stub host's last save is what the check needs
  const savedWith = (fn, what) => poll(async () => { await flushSave(p); return p.evaluate(fn); }, { what });
  const root = (v) => p.evaluate((v) => tokenColor(v), v);   // (the tokens are light-dark() pairs: resolved, the dark side)
  ok((await root("--accent")) === "#eeeae3", "primary fill: near-white");
  ok((await root("--accent-text")) === "#eeeae3", "primary text on dark");
  ok((await root("--on-accent")) === "#141311", "dark ink on primary");

  const pcOf = (sel) => p.$eval(sel, (e) => e.style.getPropertyValue("--pc"));
  const pc = (label) => pcOf(`.rpill:has-text('${label}')`);
  const prev = ".rpill[data-id='empty_prev']", next = ".rpill[data-id='empty_next']";   // (icon only, no label)
  await p.click(".nav-rings .nav-ring:has-text('Nothing selected')");
  ok((await pcOf(prev)) === "#abcdef", "a pill's own color");
  ok((await p.$eval(prev, (e) => [e.style.getPropertyValue("--pc-tint"), e.style.getPropertyValue("--pc-line")].join(" "))) === "rgba(171, 205, 239, 0.3) rgba(171, 205, 239, 0.45)",
    "tinted glass: the color at 30 %, a hairline at 45 %");
  ok((await pcOf(next)) === defaults.pillColors.none, "no AI: primary");

  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await p.waitForSelector(".rpill:has-text('Translate')");
  ok((await pc("Spelling")) === "#d97757", "Claude pill: orange");
  ok((await pc("Improve")) === "#4285f4", "Gemini pill: blue");
  ok((await pc("Explain")) === "#ffffff", "OpenAI pill: white");
  ok((await pc("Scam?")) === "#ffffff", "Jev pill: white");
  ok((await pc("Translate")) === defaults.pillColors.none, "a bad color is dropped: family color");

  await p.hover(".rpill:has-text('Improve')");
  await settled(p, ".rb-stage");
  const hot = await p.$eval(".rpill:has-text('Improve')", (e) => { const c = getComputedStyle(e); return { bg: c.backgroundColor, img: c.backgroundImage, line: c.borderTopColor, ink: c.color }; });
  ok(hot.img.includes("rgba(66, 133, 244, 0.3)") && hot.bg === "rgba(0, 0, 0, 0.55)", "hover tints the ring's look's pill glass (Global, stock Clear) with the pill color, not a solid fill: " + JSON.stringify(hot));
  ok(hot.line === "rgba(66, 133, 244, 0.45)", "a same-hue hairline");
  ok(hot.ink === "rgb(255, 255, 255)", "the label stays light");
  ok((await p.$eval(".rpill:has-text('Improve') svg.logo path", (e) => getComputedStyle(e).fill)) === "rgb(255, 255, 255)", "the logo turns light on hover");
  await p.hover(".rpill:has-text('Explain')");
  await settled(p, ".rb-stage");
  ok((await p.$eval(".rpill:has-text('Explain')", (e) => getComputedStyle(e).color)) === "rgb(255, 255, 255)", "a white family is frosted glass with light text");
  await p.hover(".rpill:has-text('Improve')");
  await settled(p, ".rb-stage");
  await shot(await p.$(".rb-stage"), "colors-rings.png");

  // Per pill: Auto by default, a custom color overrides it, Auto takes it back
  await p.click(".rpill:has-text('Translate')");
  await p.waitForSelector(".pill-panel .pc-seg");
  ok((await p.textContent("#colorLbl")) === "Hover colour" && (await p.getAttribute(".pill-panel .pc-seg", "aria-labelledby")) === "colorLbl", "the pill's colour row is named Hover colour");
  ok(await p.isVisible(".pc-seg .seg-b.on[aria-label='Auto colour']"), "Auto is the default");
  await p.$eval(".pc-seg .pc-in", (e) => { e.value = "#2a9d8f"; e.dispatchEvent(new Event("input", { bubbles: true })); });
  ok((await pc("Translate")) === "#2a9d8f", "the ring shows the custom color");
  ok(await p.isVisible(".pc-seg .pc-custom.on"), "Custom is on");
  ok(await savedWith(() => !!window.__saved && window.__saved.rings.some((r) => r.pills.some((x) => x.id === "p_tr" && x.color === "#2a9d8f")), "the pill's color in a save"), "the pill's color is saved");
  // No primary-colored lines anywhere: borders, outlines, rings and glows are neutral (fills may keep the accent)
  const accentLines = () => p.evaluate(() => {
    const accent = /\b(238, 234, 227|194, 178, 140|140, 124, 91|157, 141, 107|122, 108, 79|240, 98, 143|158, 0, 58)\b/, bad = [];
    for (const e of document.querySelectorAll("body *")) {
      const c = getComputedStyle(e), sides = ["Top", "Right", "Bottom", "Left"];
      const lines = sides.filter((d) => parseFloat(c["border" + d + "Width"]) > 0 && c["border" + d + "Style"] !== "none").map((d) => c["border" + d + "Color"]);
      if (c.outlineStyle !== "none" && parseFloat(c.outlineWidth) > 0) lines.push(c.outlineColor);
      lines.push(c.boxShadow);
      if (lines.some((x) => accent.test(x))) bad.push(e.className || e.tagName);
    }
    return bad;
  });
  await p.focus("#pillName");
  await p.keyboard.press("End");
  ok((await accentLines()).length === 0, "no accent lines with a pill selected and its name focused: " + (await accentLines()).join(", "));
  ok(!/238, 234, 227|194, 178, 140/.test(await p.$eval("#pillName", (e) => getComputedStyle(e).borderTopColor)), "the focused name field has a neutral border");
  await p.click(".pill-panel .show-if .dd");
  ok((await accentLines()).length === 0, "no accent lines with a dropdown open: " + (await accentLines()).join(", "));
  await p.keyboard.press("Escape");
  await shot(await p.$(".pill-panel"), "colors-pill.png");
  await p.click(".ed-back");
  await p.hover(".rpill:has-text('Translate')");
  await settled(p, ".rb-stage");
  ok((await accentLines()).length === 0, "no accent lines on a hovered pill: " + (await accentLines()).join(", "));
  await p.click(".rpill:has-text('Translate')");
  await p.click(".pc-seg .seg-b[aria-label='Auto colour']");
  ok((await pc("Translate")) === defaults.pillColors.none, "Auto takes back the family color");
  ok(await savedWith(() => !!window.__saved && window.__saved.rings.some((r) => r.pills.some((x) => x.id === "p_tr" && !("color" in x))), "a save without the pill's color"), "Auto removes the override");

  // The auto color follows the pill's model
  await p.click(".ed-back");
  await p.click(".rpill:has-text('Explain')");
  await p.waitForSelector(".pill-panel .pc-seg");
  await openStep(p, ".pill-panel .step-main");
  await p.click(".pill-panel .step-body .dd");
  ok(await p.isVisible(".pill-panel .step-ico svg.logo"), "an AI step shows its provider's logo");
  await p.click(".popup .opt:has-text('Haiku')");
  await p.click(".ed-pill");
  ok((await pc("Explain")) === "#d97757", "auto color follows the model");
  ok((await p.$eval(".pill-panel .step-ico svg.logo path", (e) => e.getAttribute("fill"))).toLowerCase() === icons.claude.color.toLowerCase(), "the step's logo follows the model");
  await p.click(".pill-panel .add-step");
  ok((await p.$$eval(".step-pick .sc-main .i, .pill-panel .step-ico", (e) => e.map((x) => getComputedStyle(x).color))).every((c) => c === "rgb(170, 168, 164)"), "step icons are neutral grey");
  ok((await p.$$("path[d^='M11 3l1.7 5.3']")).length === 0 && !/["']sparkle["']/.test(js), "no generic sparkle icon");
  await p.keyboard.press("Escape");
  const dot = await p.$eval(".pc-seg .pc-dot", (e) => getComputedStyle(e).backgroundColor).catch((e) => e.message);
  ok(dot === "rgb(217, 119, 87)", "the Auto dot follows too: " + dot);

  // Settings has no Pill colors: each pill picks its own (Auto: its family's, settings pillColors, kept as they are)
  await goSection(p, "Theme");
  await p.waitForSelector(".th-card");
  ok(!(await p.$("#pcTitle, .pc-chip")), "no Pill colors card in Settings");

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
