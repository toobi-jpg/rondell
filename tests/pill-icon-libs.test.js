// The pill icon picker's libraries beside Iconoir (Lucide, Tabler, Brands) on the mock host: each file loads only when
// used (a switch to it, a pill wearing one), search within a library, a pick stored as "<prefix>:<name>", brands filled,
// normIcon / a shared pill / the builder keep a prefixed name: node tests/pill-icon-libs.test.js
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const { pillIn, stock } = settingsPage;
const { withPresets } = require("./lib/presets");
const { until } = require("./lib/wait");
const A = require(path.join(__dirname, "..", "settings", "agent.js"));
const out = process.argv[2] || path.join(__dirname, "out");
const dir = path.join(__dirname, "..", "settings");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const read = (file, key) => { const w = {}; new Function("window", fs.readFileSync(path.join(dir, file), "utf8"))(w); return w[key]; };
const LUCIDE = read("icons-lucide.js", "ICONS_LUCIDE"), TABLER = read("icons-tabler.js", "ICONS_TABLER"), BRANDS = read("icons-brands.js", "ICONS_BRANDS");
const preset = () => { const s = withPresets(stock()); s.providers.google = { keySource: "env", env: "GEMINI_API_KEY", key: "" }; return s; };
// which library files the page has asked for, and which have run
const loaded = (p) => p.evaluate(() => ({ scripts: [...document.querySelectorAll("script[src^='icons-']")].map((s) => s.getAttribute("src")).sort().join(),
  lucide: !!window.ICONS_LUCIDE, tabler: !!window.ICONS_TABLER, brand: !!window.ICONS_BRANDS }));
const pathOf = (p, sel) => p.$eval(sel, (e) => (e.querySelector("svg path") || { getAttribute: () => "" }).getAttribute("d"));

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const { open, saved } = settingsPage(browser, errors, out);

  // 1. Start-up with no prefixed icon loads none of them
  let p = await open({ settings: preset() });
  await p.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(r, 50)))));
  let l = await loaded(p);
  ok(!l.scripts && !l.lucide && !l.tabler && !l.brand, "no library file at start when no pill wears one: " + JSON.stringify(l));
  // normIcon: plain names as before, a prefixed name kept while its library isn't loaded, bad shapes to Auto
  const norm = await p.evaluate(() => ["edit-pencil", "tabler:home", "brand:hive_blockchain", "lucide:Bad Name", "fontawesome:x", "lucide:", "nope-not-an-icon", "file:a.png"].map(normIcon));
  ok(norm.join() === "edit-pencil,tabler:home,brand:hive_blockchain,auto,auto,auto,auto,file:a.png", "normIcon keeps plain and prefixed names, falls back for the rest: " + norm);
  ok(!(await loaded(p)).scripts, "normIcon loads nothing");

  // 2. The picker: a library switch in the Library tab, Iconoir first for an Iconoir pill
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await p.click(".rpill:has-text('Improve')");
  await p.waitForSelector(".ed-back");
  await p.click(".ic-pick");
  ok(await p.isVisible(".ic-libs[role='radiogroup'][aria-label='Icon library']") && (await p.$$eval(".ic-libs .seg-b", (b) => b.map((x) => x.textContent))).join() === "Iconoir,Lucide,Tabler,Brands", "the library switch: Iconoir, Lucide, Tabler, Brands");
  ok((await p.getAttribute(".ic-libs .seg-b:has-text('Iconoir')", "aria-checked")) === "true" && (await p.$$(".ic-grid .ic-tile")).length > 100, "an Iconoir pill opens on Iconoir's everyday icons");
  ok(!(await loaded(p)).scripts, "opening the picker loads no other library");
  await p.click(".ic-tabs .seg-b:has-text('Your icons')");
  ok(!(await p.isVisible(".ic-libs")), "Your icons hides the library switch");
  await p.click(".ic-tabs .seg-b:has-text('Library')");

  // Lucide: its file now, its tiles (alphabetical), search within it, a pick stored as lucide:<name>
  await p.click(".ic-libs .seg-b:has-text('Lucide')");
  await p.waitForSelector(".ic-grid .ic-tile[aria-label='a arrow down']");
  l = await loaded(p);
  ok(l.scripts === "icons-lucide.js" && l.lucide && !l.tabler && !l.brand, "switching to Lucide loads only its file: " + JSON.stringify(l));
  ok((await p.$$(".ic-grid .ic-tile")).length === 240 && (await p.textContent(".ic-more")) === "", "Lucide: a first page of 240, no line under it");
  ok(await pathOf(p, ".ic-grid .ic-tile") === LUCIDE[Object.keys(LUCIDE)[0]][0], "a tile draws Lucide's path");
  ok(await p.$eval(".ic-grid .ic-tile svg", (s) => s.getAttribute("fill") === "none" && s.getAttribute("stroke") === "currentColor" && s.getAttribute("stroke-linecap") === "round"), "Lucide is stroked like Iconoir");
  ok((await p.getAttribute(".ic-bar input", "placeholder")) === `Search ${Object.keys(LUCIDE).length} icons`, "the search names the library's count");
  await p.fill(".ic-bar input", "house");
  const found = await p.$$eval(".ic-grid .ic-tile", (t) => t.map((x) => x.getAttribute("aria-label")));
  ok(found.includes("house") && found.length < 100, "search looks within Lucide: " + found.slice(0, 6));
  await p.screenshot({ path: path.join(out, "pill-icon-libs-lucide.png") });
  await p.click(".ic-grid .ic-tile[aria-label='house']");
  let s = await saved(p, (x) => (pillIn(x, "Improve") || {}).icon === "lucide:house");
  ok(!!s && await pathOf(p, ".ed-pill") === LUCIDE.house[0], "a Lucide pick is saved as lucide:house and drawn on the pill");
  ok((await p.textContent(".ic-pick .grow")) === "house", "the picker button names it without its prefix");

  // Reopened on a Lucide pill: Lucide shown, the tile picked
  await p.click(".ic-pick");
  ok((await p.getAttribute(".ic-libs .seg-b:has-text('Lucide')", "aria-checked")) === "true", "the picker opens on the pill's own library");
  // Tabler
  await p.click(".ic-libs .seg-b:has-text('Tabler')");
  await p.fill(".ic-bar input", "home");
  await p.waitForSelector(".ic-grid .ic-tile[aria-label='home']");
  ok((await loaded(p)).tabler && await pathOf(p, ".ic-grid .ic-tile[aria-label='home']") === TABLER.home[0], "Tabler loads on its switch; search finds home");
  await p.fill(".ic-bar input", "");
  await p.screenshot({ path: path.join(out, "pill-icon-libs-tabler.png") });
  await p.fill(".ic-bar input", "home");
  await p.click(".ic-grid .ic-tile[aria-label='home']");
  s = await saved(p, (x) => (pillIn(x, "Improve") || {}).icon === "tabler:home");
  ok(!!s, "a Tabler pick is saved as tabler:home");
  // Brands: the best known first, filled
  await p.click(".ic-pick");
  // while its file loads the grid is empty at the height it had, with no line under it
  const wait = await p.evaluate(() => { const g = document.querySelector(".ic-grid"), was = g.offsetHeight; [...document.querySelectorAll(".ic-libs .seg-b")].find((b) => b.textContent === "Brands").click();
    return { was, now: g.offsetHeight, tiles: g.children.length, more: document.querySelector(".ic-more").textContent }; });
  ok(wait.was > 100 && wait.now === wait.was && !wait.tiles && !wait.more, "loading keeps the grid's height, empty, no line: " + JSON.stringify(wait));
  await p.waitForSelector(".ic-grid .ic-tile[aria-label='github']");
  ok((await p.getAttribute(".ic-grid .ic-tile", "aria-label")) === "github", "Brands start with the best known");
  ok(await p.$eval(".ic-grid .ic-tile svg", (s) => s.getAttribute("fill") === "currentColor" && !s.hasAttribute("stroke")), "a brand is one filled shape in the ink colour");
  await p.screenshot({ path: path.join(out, "pill-icon-libs-brands.png") });
  await p.fill(".ic-bar input", "spotify");
  await p.click(".ic-grid .ic-tile[aria-label='spotify']");
  s = await saved(p, (x) => (pillIn(x, "Improve") || {}).icon === "brand:spotify");
  ok(!!s && await pathOf(p, ".ed-pill") === BRANDS.spotify[0], "a brand pick is saved as brand:spotify and drawn");
  // a miss in a loaded library
  await p.click(".ic-pick");
  await p.fill(".ic-bar input", "zzzz-no-such");
  ok((await p.textContent(".ic-more")) === "No icon like that." && !(await p.$(".ic-grid .ic-tile")), "a search with no match says so");
  await p.keyboard.press("Escape");

  // normIcon with the libraries loaded: known kept, unknown to Auto; a shared pill carries its prefixed icon
  const norm2 = await p.evaluate(() => ["lucide:house", "lucide:no-such-icon", "brand:spotify", "brand:no-such"].map(normIcon));
  ok(norm2.join() === "lucide:house,auto,brand:spotify,auto", "normIcon checks a loaded library: " + norm2);
  const shared = await p.evaluate(() => ["brand:github", "brand:no-such", "tabler:home"].map((icon) => readSharedPill(JSON.stringify({ rondellPill: 3, pill: { label: "X", icon, steps: [{ type: "copy" }] } })).pill.icon));
  ok(shared.join() === "brand:github,auto,tabler:home", "a shared pill keeps its prefixed icon, an unknown one is Auto: " + shared);
  await p.close();

  // 3. A saved tabler: icon loads Tabler after the first paint and draws it in the ring; the other files stay unloaded
  const st = preset();
  const imp = st.rings.flatMap((r) => r.pills).find((x) => x.label === "Improve");
  imp.icon = "tabler:home";
  p = await open({ settings: st });
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await until(p, () => !!window.ICONS_TABLER, null, { what: "Tabler loaded" });
  const sel = ".ring-stage .rpill:has-text('Improve')";
  await p.waitForSelector(sel + " svg path");
  l = await loaded(p);
  ok(l.scripts === "icons-tabler.js" && !l.lucide && !l.brand, "a pill wearing tabler:home loads only Tabler: " + JSON.stringify(l));
  ok(await pathOf(p, sel) === TABLER.home[0] && await p.$eval(sel + " svg", (e) => !e.dataset.icon && e.getAttribute("width") === "16"), "its slot gets Tabler's path, same size");
  ok((await p.evaluate(() => S.settings.rings.flatMap((r) => r.pills).find((x) => x.label === "Improve").icon)) === "tabler:home", "the page keeps tabler:home");

  // 4. The builder proposes Iconoir only, but an edit echoing the open pill's prefixed icon keeps it
  const cat = require(path.join(__dirname, "agent-eval.catalog.json"));
  const ec = Object.assign({}, cat, { pill: { label: "Ask", input: "none", hint: "", icon: "tabler:home", steps: [{ type: "copy" }] } });
  const kept = A.parseReply(JSON.stringify({ action: "edit", pill: { label: "Ask", icon: "tabler:home" } }), ec);
  ok(kept.ok && kept.pill.icon === "tabler:home" && !kept.warnings.length, "an edit keeping the pill's tabler icon keeps it, no warning");
  const other = A.parseReply(JSON.stringify({ action: "edit", pill: { label: "Ask", icon: "lucide:house" } }), ec);
  ok(other.ok && !("icon" in other.pill) && other.warnings.some((w) => /no icon called/.test(w)), "a prefixed icon the pill doesn't wear isn't taken");

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})().catch((e) => { console.error("FAIL: " + (e.stack || e)); process.exit(1); });
