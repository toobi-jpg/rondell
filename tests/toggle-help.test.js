// Every switch on the Settings page has its "?" help (controls.js toggle help): on each page and section, the ring look
// panes, the gesture recorder, the model dialog, the pill pane and every step type's pane (its modes, More options open),
// each visible .switch is described by a non-empty help text, and a .help.at-label beside its label carries that text.
// Then N66: a help "?" tooltip stays inside the window, and named rows with a slider, list or choice have their "?" too.
// node tests/toggle-help.test.js
const path = require("path");
const fs = require("fs");
const root = path.join(__dirname, "..");
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const clone = (o) => JSON.parse(JSON.stringify(o));
// every view is checked, the failures are listed at the end
let n = 0;
const fails = [];
const ok = (c, m) => { if (!c) fails.push(m); n++; };

if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { withPresets } = require("./lib/presets");
const { until, settled } = require("./lib/wait");

const PAGE = "file://" + path.join(root, "settings", "index.html") + "#still=1";
// the pills of a step's mode-only switches: [title, the step]
const AI = { type: "ai", id: "s1", model: "fast", instruction: "Fix the spelling", message: "{selection}", files: true };
const MODES = [
  ["Ask AI · Send the selected files", AI],
  ["Ask AI · chat panel, web, files, follow up", { type: "ai", panel: true, model: "fast", instruction: "", message: "{prompt}", web: true, files: true, continue: true }],
  ["Rename files · Find and replace", { type: "rename", files: "{files}", how: "replace", find: "IMG_", replace: "Trip " }],
  ["If · text contains", { type: "if", source: "selection", test: "contains", values: ["invoice"], yes: "continue", no: "stop" }],
  ["Text · Find and replace", { type: "transform", op: "replace", text: "{selection}", find: "utm_", with: "" }],
  ["Text · Pull out", { type: "transform", op: "extract", what: "link", text: "{selection}" }],
  ["System · Keep awake", { type: "system", action: "awake", awake: "on" }],
  ["Replay", { type: "actions", moves: false, speed: 1, actions: [{ do: "type", text: "hello", app: "notepad.exe", gap: 0 }] }],
  ["Set a value", { type: "set", name: "Email subject", value: "{selection}" }],
  ["Input · Type it", { type: "ask", mode: "type", question: "How many minutes?" }],
  ["Append to file · date and time", { type: "append", file: "Notes.md", text: "{selection}", stamp: true }],
];

// Each visible switch on the page: its label, whether it's described by a help text and whether its label has the "?"
// with that text right after it
const switchesIn = () => [...document.querySelectorAll(".switch")].filter((s) => s.offsetParent !== null).map((s) => {
  const lab = document.getElementById(s.getAttribute("aria-labelledby") || "");
  const desc = document.getElementById(s.getAttribute("aria-describedby") || "");
  const text = desc ? desc.textContent.trim() : "";
  const q = lab && lab.nextElementSibling;
  const qOk = !!q && q.matches(".help.at-label");
  return { label: lab ? lab.textContent.trim() : "", text, qOk, qText: qOk ? (q.getAttribute("title") || q.dataset.tip || "").trim() : "" };
});
const seen = new Set();
async function check(p, view) {
  // the "?" goes beside its label from a MutationObserver: a microtask after the switch is on the page, so a round trip
  // and two frames are past it
  await p.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
  const sws = await p.evaluate(switchesIn);
  for (const s of sws) {
    const who = `${view}: "${s.label || "(no label)"}"`;
    seen.add(s.label);
    ok(!!s.label, `${who} switch has no label (aria-labelledby)`);
    if (!s.text) { ok(false, `${who} has no help (no aria-describedby text)`); continue; }
    ok(s.qOk, `${who} has no ? (.help.at-label) right after its label`);
    if (s.qOk) ok(s.qText === s.text, `${who} ?'s tip "${s.qText}" isn't its help "${s.text}"`);
  }
  return sws.length;
}

(async () => {
  const browser = await launch(chromium, { fast: true });   // (nothing endless moves in these still pages)
  const errors = [];
  const settings = withPresets(clone(DEFAULTS));   // the stock AI steps on presets, as a key makes them
  const ring = settings.rings.find((x) => x.id === "text");
  const newPage = async (mock) => {
    const p = await browser.newPage({ viewport: { width: 1360, height: 900 } });   // the window's size
    p.on("pageerror", (e) => errors.push(e.message));
    await p.addInitScript((o) => { window.rondellMock = o; }, mock);
    return p;
  };
  const go = async (p, hash, wait) => { await p.goto("about:blank"); await p.goto(PAGE + hash); await p.waitForSelector(wait); };

  // every step type as the + makes it (STEP_ORDER, STEPS[t].make), then the modes above
  let p = await newPage({ settings: withPresets(clone(DEFAULTS)), defaults: clone(DEFAULTS) });
  await go(p, "", ".nav-rings");
  const fresh = await p.evaluate(() => STEP_ORDER.map((t) => [STEPS[t].title || t, STEPS[t].make(firstModelId())]));
  await p.close();
  const PILLS = [...fresh, ...MODES];
  PILLS.forEach(([, st], i) => ring.pills.push({ id: "th" + i, label: "H" + i, slot: "", input: "none", hint: "", steps: [clone(st)] }));
  p = await newPage({ settings, defaults: clone(DEFAULTS) });

  // the pages and Settings' sections
  for (const [hash, view, wait] of [["&page=models", "Models", "#view"], ["&page=shortcuts", "Shortcuts", ".gest-b"],
    ...["answer", "theme", "files", "media", "system", "backup"].map((s) => [`&page=settings&section=${s}`, `Settings · ${s}`, "#nav .nav-ring.on"])]) {
    await go(p, hash, wait);
    await check(p, view);
  }
  // Models → Anthropic's key pane, then a model of Anthropic's (Automatic fallback)
  await go(p, "&page=models", ".prow:has-text('Anthropic')");
  await p.click(".prow:has-text('Anthropic')");
  await p.waitForSelector("#modInsp");
  await check(p, "Models · Anthropic");
  await go(p, "&page=models&dialog=model&model=fast", ".modal .switch-row:has-text('Automatic fallback')");
  await check(p, "Models · Haiku's dialog");
  // Shortcuts → the gesture recorder (Size)
  await go(p, "&page=shortcuts", ".gest-b");
  await p.click(".gest-b");
  await p.waitForSelector(".modal .switch");
  await check(p, "Shortcuts · gesture recorder");

  // each ring: its page (Add pill) and its Edit ring look pane
  for (const g of settings.rings) {
    await go(p, `&page=rings&ring=${g.id}`, ".pane-tabs");
    await check(p, `Rings · ${g.name}`);
    await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
    await p.waitForSelector(".insp .lk");
    await check(p, `Rings · ${g.name} · Edit ring`);
  }
  // N66: a "?" in the right-hand pane, the one nearest the window's edge: its tip rises inside the window
  const tipAt = await p.evaluate(() => {
    const qs = [...document.querySelectorAll(".help.at-label")].filter((q) => q.offsetParent !== null);
    if (!qs.length) return null;
    const q = qs.sort((a, b) => b.getBoundingClientRect().right - a.getBoundingClientRect().right)[0];
    q.scrollIntoView({ block: "center" });
    q.dataset.n66 = "1";
    return q.getAttribute("title");
  });
  ok(tipAt !== null, "N66: no visible help ? on the last ring's Edit ring pane to hover");
  if (tipAt !== null) {
    await p.mouse.move(0, 0);
    await p.hover("[data-n66]");
    await until(p, () => !!document.querySelector(".tip.on"), null, { what: "the help ?'s tip" });
    await settled(p, ".tip");
    const t = await p.evaluate(() => { const r = document.querySelector(".tip.on").getBoundingClientRect(); return { l: r.left, t: r.top, r: r.right, b: r.bottom, w: innerWidth, h: innerHeight, text: document.querySelector(".tip.on").textContent }; });
    // (a tip pushed past the edge wraps to the body's width instead: it would end at the edge, so 4 px clear, as initTips keeps)
    ok(t.l >= 4 && t.t >= 4 && t.r <= t.w - 4 && t.b <= t.h - 4, `N66: the help tip isn't inside the window: ${JSON.stringify(t)}`);
    ok(t.text === tipAt, `N66: the tip says "${t.text}", not the help "${tipAt}"`);
  }

  // the pill pane (Only the icon), then each step's pane with More options open
  for (let i = 0; i < PILLS.length; i++) {
    const [title] = PILLS[i];
    await go(p, `&page=rings&ring=text&edit=th${i}`, ".pill-panel .step-sum");
    if (i === 0) {
      await p.waitForSelector(".insp .only-row .switch");
      await check(p, "Pill pane");
    }
    await p.locator(".ed-steps > .steps > .step").last().locator(".step-main").first().click();
    await p.waitForSelector(".insp .ins-head");   // (a Stop's body is empty, hidden)
    const more = p.locator(".insp .step-body > .more-b[aria-expanded='false']");
    if (await more.count()) await more.click();
    await check(p, `Step · ${title}`);
  }

  // Rows with a slider, list or choice (and some switches) by name: the ? right after the label, one sentence of at most
  // 20 words, and no tooltip on the label or the row beside it
  // ([page, shown, a click first (File search on, the Edit ring tab) and what it shows, the rows])
  const ROW_HELP = [
    ["&page=shortcuts", ".gest-b", null, null, ["Hold time", "Copy wait"]],
    ["&page=settings&section=system", "#unloadLbl", null, null, ["Step aside in full screen", "Keep result on clipboard", "Messages stay", "Done sound", "Error sound", "Free memory"]],
    ["&page=settings&section=media", ".md-card", null, null, ["Overlay time"]],
    ["&page=settings&section=answer", "#contLbl", null, null, ["Continue chats"]],
    ["&page=settings&section=files", ".fs-card", ".fs-card .fs-list > .switch-row button.switch", ".fs-battery:not([hidden])", ["On battery"]],
    ["&page=rings&ring=text", ".pane-tabs", ".pane-tabs .seg-b:has-text('Edit ring')", ".insp .lk", ["On open", "On choose"]],
  ];
  for (const [hash, wait, click, then, names] of ROW_HELP) {
    await go(p, hash, wait);
    if (click) { await p.click(click); await p.waitForSelector(then); }
    await p.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
    const rows = await p.evaluate((names) => names.map((name) => {
      const own = (e) => [...e.childNodes].filter((x) => x.nodeType === 3).map((x) => x.textContent).join("").trim();
      const lab = [...document.querySelectorAll(".nm, .sw-text, .sc-l")].find((e) => e.offsetParent !== null && own(e) === name);
      if (!lab) return { name };
      const q = lab.nextElementSibling, row = lab.closest(".lrow, .io-row, .switch-row");
      return { name, found: true, tip: q && q.matches(".help.at-label") ? (q.getAttribute("title") || q.dataset.tip || "").trim() : "", titled: !!(lab.title || (row && row.title)) };
    }), names);
    for (const r of rows) {
      if (!r.found) { ok(false, `"${r.name}" isn't on ${hash}`); continue; }
      ok(!!r.tip, `"${r.name}" has no ? (.help.at-label) right after its label`);
      ok(!r.tip || (r.tip.split(/\s+/).length <= 20 && /^[^.]+\.$/.test(r.tip)), `"${r.name}"'s help isn't one sentence of at most 20 words: "${r.tip}"`);
      ok(!r.titled, `"${r.name}" keeps a tooltip on its label or row beside its ?`);
    }
  }

  await browser.close();
  if (errors.length) { console.error("FAIL: page errors: " + errors.join(" | ")); process.exit(1); }
  seen.delete("");
  ok(seen.size >= 15, `only ${seen.size} distinct switches found (the walk broke?): ${[...seen].join(", ")}`);
  console.log(`${seen.size} distinct switches: ${[...seen].join(", ")}`);
  if (fails.length) { for (const m of fails) console.error("FAIL: " + m); console.error(`${fails.length} of ${n} checks failed`); process.exit(1); }
  console.log(`${n} checks passed`);
})().catch((e) => { console.error("FAIL: " + (e.stack || e)); process.exit(1); });
