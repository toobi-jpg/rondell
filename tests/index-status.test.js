// The nav's indexing row (paintIdx in sections.js) against the mock host's file search states (#files=<state>,
// FILES_DEMO) and a fake host's pushes:
// node tests/index-status.test.js [out dir]  
const path = require("path");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll } = require("./lib/wait");
const out = process.argv[2] || path.join(__dirname, "out");
const base = "file://" + path.join(__dirname, "..", "settings", "index.html") + "#still=1";
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// state: label, count, ring look, ring value ('' for a dot), button, dot
const STATES = [
  ["walking", "Finding files", "12k", "spin", "0", "Pause"],
  ["reading", "Indexing files", "31k / 50k", "on", "62", "Pause"],
  ["embedding", "Indexing files", "12k / 50k", "on", "25", "Pause"],
  ["ocr", "Reading image text", "120 / 800", "on", "15", "Pause"],
  ["describing", "Indexing images", "40 / 800", "on", "5", "Pause"],
  ["low", "Indexing files", "12k / 50k", "dim", "25", "Pause"],
  ["waiting", "Indexing on hold", "12k / 50k", "still", "25", "Pause"],
  ["paused", "Indexing paused", "12k / 50k", "off", "25", "Resume"],
  ["download", "Search needs download", "", "dot", "", "", "warn"],
  ["error", "Indexing stopped", "", "dot", "", "", "bad"],
  ["done", "Index up to date", "50k", "dot", "", "", "ok"],
];

(async () => {
  require("fs").mkdirSync(out, { recursive: true });
  const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
  const errors = [], pauses = [];
  const p = await browser.newPage({ viewport: { width: 1200, height: 800 } });
  await p.clock.install();   // time flows as usual; runFor steps the mock host's timers (its replies come after 40 ms)
  p.on("pageerror", (e) => errors.push(e.message));
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] filesPause")) pauses.push(await m.args()[1].jsonValue()); });
  const row = () => p.evaluate(() => {
    const r = document.querySelector(".side-foot .ix"), m = r.querySelector(".ix-mark"), b = r.querySelector(".ix-btn");
    return { hidden: r.hidden, label: r.querySelector(".ix-l").textContent, count: r.querySelector(".ix-n").textContent, look: m.dataset.look,
      value: m.dataset.value, dot: m.querySelector(".sdot").className.replace("sdot", "").trim(), btn: b.hidden ? "" : b.title || b.dataset.tip,
      aria: r.querySelector(".ix-go").getAttribute("aria-label") };
  });
  const until = async (test, what) => {
    try { return await poll(async () => { const r = await row(); return test(r) && r; }, { what }); } catch (e) { if (!/^timed out/.test(e.message)) throw e; }
    ok(false, what + ": " + JSON.stringify(await row()));
  };
  const open = async (hash) => { await p.goto("about:blank"); await p.goto(base + hash); await p.waitForSelector(".nav-b"); };

  // File search off (the defaults): no row
  await open("");
  await p.clock.runFor(300);   // the host's replies (40 ms) and whatever follows them come first: nothing may show the row
  ok((await row()).hidden, "file search off: the row is hidden");

  // Every state the mock host plays
  for (const [demo, label, count, look, value, btn, dot = ""] of STATES) {
    await open("&files=" + demo);
    const r = await until((r) => !r.hidden && r.label === label, demo);
    ok(r.count === count, `${demo}: count "${r.count}"`);
    ok(r.look === look && r.value === value, `${demo}: ring ${r.look} at ${r.value}, not ${look} at ${value}`);
    ok(r.dot === dot, `${demo}: dot "${r.dot}"`);
    ok(r.btn === btn, `${demo}: button "${r.btn}"`);
    ok(await p.evaluate(() => { const l = document.querySelector(".side-foot .ix-l"); return l.scrollWidth <= l.clientWidth; }), `${demo}: the label fits`);
  }

  // At 800×600 the longest labels still fit whole and the count stays inside the row
  await p.setViewportSize({ width: 800, height: 600 });
  const fits = () => p.evaluate(() => {
    const l = document.querySelector(".side-foot .ix-l"), c = document.querySelector(".side-foot .ix-n").getBoundingClientRect(),
      g = document.querySelector(".side-foot .ix-go").getBoundingClientRect();
    return l.scrollWidth <= l.clientWidth && c.left >= g.left && c.right <= g.right && c.top >= g.top && c.bottom <= g.bottom;
  });
  await open("&files=download");
  await until((r) => r.label === "Search needs download", "narrow download");
  ok(await fits(), "800×600: Search needs download fits");
  // Rondell downloads it by itself: its progress, at once and without the File search card, till its last status
  const E5 = "multilingual-e5-small", dlRow = async (what) => { const r = await until((r) => r.label === "Search is downloading", what); return `${r.count} ${r.look} ${r.value} ${r.btn}`; };
  await p.evaluate((model) => window.settingsHost({ op: "builtinProgress", model, phase: "model", got: 0, total: 0 }), E5);
  ok((await dlRow("a download starts")) === "0% on 0 ", "a download starts: " + JSON.stringify(await row()));
  await p.evaluate((model) => window.settingsHost({ op: "builtinProgress", model, phase: "model", got: 206827682, total: 608316713 }), E5);
  ok((await dlRow("a download runs")) === "33% on 33 " && await fits(), "800×600: Search is downloading 33% fits: " + JSON.stringify(await row()));
  await p.setViewportSize({ width: 1200, height: 800 });
  await p.mouse.move(0, 0);
  await (await p.$(".side")).screenshot({ path: path.join(out, "settings-index-downloading.png") });
  await p.setViewportSize({ width: 800, height: 600 });
  await p.evaluate((id) => window.settingsHost({ ...S.files, id: null, model: { ...S.files.model, id, download: null, error: "Couldn't reach dl.example. Are you online?" } }), E5);
  await until((r) => r.label === "Search needs download", "the download failed");
  await open("&files=paused");
  await until((r) => r.label === "Indexing paused", "narrow paused");
  await p.evaluate(() => window.settingsHost({ op: "filesStatus", on: true, state: "paused", paused: true, phase: "reading", files: 53000, read: 53000, done: 53000, total: 53000, level: "", model: { ready: false } }));
  await until((r) => r.label === "Indexing paused" && r.count === "53k / 53k", "narrow paused 53k");
  ok(await fits(), "800×600: Indexing paused 53k / 53k fits");
  await p.setViewportSize({ width: 1200, height: 800 });

  // The page asked filesStatus at load: the row has data without the File search card on screen
  await open("&files=reading");
  let r = await until((r) => r.label === "Indexing files", "reading");
  ok(!(await p.$(".fs-card")), "the row has data without the File search card");
  ok(r.aria === "Indexing files: 31,000 of 50,000 files", "the card's line is the row's name: " + r.aria);
  ok((await p.getAttribute(".ix-go", "title")) === "31,000 of 50,000 files", "and its tooltip");
  const shown = await p.$eval(".ix", (e) => e.innerText);
  ok(!shown.includes("of 50,000"), "the line is never visible text: " + shown);
  await p.mouse.move(0, 0);
  await (await p.$(".side")).screenshot({ path: path.join(out, "settings-index-status.png") });

  // Pause posts filesPause; the row turns to Paused / Resume in place (focus kept), and Resume posts it again
  await p.click(".ix-btn");
  r = await until((r) => r.label === "Indexing paused", "paused");
  ok(pauses.join() === "true", "Pause posts filesPause {paused: true}: " + pauses.join());
  ok(r.btn === "Resume" && await p.evaluate(() => document.activeElement.classList.contains("ix-btn")), "Resume in its place, focus kept");
  await p.keyboard.press("Enter");
  await until((r) => r.label === "Indexing files", "resumed");
  ok(pauses.join() === "true,false", "Resume posts filesPause {paused: false}: " + pauses.join());

  // A push updates the row in place: the same elements, the focus stays
  await p.focus(".ix-go");
  await p.evaluate(() => { window.goEl = document.querySelector(".ix-go"); });
  await p.evaluate(() => window.settingsHost({ op: "filesStatus", on: true, state: "indexing", phase: "reading", done: 40000, total: 50000, files: 50000, read: 40000, level: "high", model: { ready: false } }));
  r = await until((r) => r.count === "40k / 50k", "pushed");
  ok(r.value === "80", "the ring follows the push");
  ok(await p.evaluate(() => document.activeElement === window.goEl && window.goEl.isConnected), "the push keeps the row and its focus");

  // A status without a phase: the read count, "Indexing files"
  await p.evaluate(() => window.settingsHost({ op: "filesStatus", on: true, state: "indexing", files: 200, read: 50, embedded: 0, level: "high", model: { ready: false } }));
  r = await until((r) => r.label === "Indexing files", "no phase");
  ok(r.count === "50 / 200" && r.value === "25", "no phase: the read count " + JSON.stringify(r));

  // From up to date, a little work never shows: a rescan's new file (indexing, one left), the done state with one file
  // still to embed, a pace pause with one left; more work shows only after 3 s; a user's pause shows at once
  const push = (o) => p.evaluate((o) => window.settingsHost({ op: "filesStatus", on: true, level: "high", model: { ready: true }, ...o }), o);
  const DONE = { state: "done", phase: "done", files: 5000, read: 5000, embedded: 5000, done: 5000, total: 5000 };
  await push(DONE);
  r = await row();
  ok(r.label === "Index up to date" && r.count === "5k", "up to date: " + JSON.stringify(r));
  for (const [what, o] of [
    ["a new file", { state: "indexing", phase: "embedding", files: 5001, read: 5001, embedded: 5000, done: 5000, total: 5001 }],
    ["a file left in the done state", { state: "done", phase: "done", files: 5001, read: 5001, embedded: 5000, done: 5001, total: 5001 }],
    ["a pace pause with a file left", { state: "paused", why: "fullscreen", level: "off", phase: "embedding", files: 5001, read: 5001, embedded: 5000, done: 5000, total: 5001 }],
    ["20 new files", { state: "indexing", phase: "reading", files: 5020, read: 5000, embedded: 5000, done: 5000, total: 5020 }],
  ]) {
    await push(o);
    ok((await row()).label === "Index up to date", `${what}: the row stays up to date: ` + JSON.stringify(await row()));
    await p.clock.runFor(5000);
    r = await row();
    ok(r.label === "Index up to date" && r.aria.startsWith("Index up to date: 5,000 files"), `${what}: still up to date 5 s on, the tooltip too: ` + JSON.stringify(r));
    await push(DONE);
  }
  await push({ state: "done", phase: "done", files: 5001, read: 5001, embedded: 5000, done: 5001, total: 5001 });
  await p.clock.runFor(61000);
  r = await row();
  ok(r.label === "Indexing on hold" && r.count === "5k / 5k", "a file still left a minute on shows: " + JSON.stringify(r));
  await push(DONE);
  const MANY = { state: "indexing", phase: "reading", files: 5500, read: 5000, embedded: 5000, done: 5000, total: 5500 };
  await push(MANY);
  ok((await row()).label === "Index up to date", "500 new files: up to date at first");
  await p.clock.runFor(1000);
  await push({ ...MANY, read: 5100, done: 5100 });
  ok((await row()).label === "Index up to date", "500 new files: up to date 1 s on");
  await p.clock.runFor(2100);
  r = await row();
  ok(r.label === "Indexing files" && r.count === "5.1k / 5.5k", "500 new files: Indexing after 3 s: " + JSON.stringify(r));
  await push(DONE);
  await push(MANY);
  await p.clock.runFor(1000);
  await push(DONE);
  await p.clock.runFor(3000);
  ok((await row()).label === "Index up to date", "work that ends within 3 s never shows");
  await push({ ...MANY, paused: true, level: "" });
  ok((await row()).label === "Indexing paused", "a pause shows at once");
  await p.evaluate(() => window.settingsHost({ op: "filesStatus", on: true, state: "indexing", files: 200, read: 50, embedded: 0, level: "high", model: { ready: false } }));

  // Clicking the row (not its button) opens Settings → File search
  await p.waitForSelector(".ring-stage");
  await p.click(".ix-go");
  await p.waitForSelector(".fs-card");
  ok(await p.$eval(".fs-card", (c) => { const b = c.getBoundingClientRect(); return b.top < innerHeight && b.bottom > 0; }), "the row opens File search");
  ok(pauses.length === 2, "the row's click isn't a pause");

  // Turning file search off hides the row
  await p.click(".fs-card button.switch");
  await until((r) => r.hidden, "off again");

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`index-status: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
