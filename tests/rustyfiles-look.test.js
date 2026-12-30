// RustyFiles' look on the pages (src/look.rs): the look.css that Rondell serves in the copy of that file manager's store,
// on Settings, the notes, the clipboard panel and the chat panel: its colours and font, readable text, a change on an open
// page (panel.rs RELOOK), and Settings' switch with the controls it takes over. The sheets are Rust's own
// (tests/fixtures/rustyfiles-look.json, look.rs the_page_tests_have_todays_sheets).
// node tests/rustyfiles-look.test.js [screenshot dir]
const fs = require("fs"), path = require("path");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { until, settled } = require("./lib/wait");
const settingsPage = require("./lib/settings-page");
const root = path.join(__dirname, ".."), OUT = process.argv[2];
const read = (...f) => fs.readFileSync(path.join(root, ...f), "utf8");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

const LOOKS = JSON.parse(read("tests", "fixtures", "rustyfiles-look.json"));
const RELOOK = /const RELOOK: &str = r#"([\s\S]*?)"#;/.exec(read("src", "panel.rs"))[1];
const MIME = { html: "text/html", js: "text/javascript", css: "text/css", woff2: "font/woff2", jpg: "image/jpeg" };
const TPL = read("QuickSearch", "template.html");
const ANSWER = { kind: "answer", followup: true, nonce: "n0", question: "What does idempotent mean?", label: "Quick Search", created: "2026-12-30T12:00:00", files: [],
  model: "claude-haiku-4-5", answer: "Doing it **again** changes nothing.", sources: [] };
const chat = (light) => ["CALM", "VIEW:advanced", "THEME:" + (light ? "light" : "dark"), "SIZE:m", "FONT:Geist", "FAVICONS:off", "OPENUI:off", "DATA:" + JSON.stringify(ANSWER)]
  .reduce((t, m) => t.replace(`__QS_${m.split(":")[0]}__`, () => m.slice(m.indexOf(":") + 1).replace(/^CALM$/, "")), TPL);
const PAGES = {
  settings: { host: "settings", start: "index.html", css: "look.css", inks: ["--t1", "--t2"] },
  notes: { host: "notes", start: "notes.html", css: "look.css", inks: ["--t1", "--t2"] },
  clip: { host: "clip", start: "clip.html", css: "look.css", inks: ["--t1", "--t2"] },
  chat: { host: "qs", start: "a.html", css: "lib/look.css", inks: ["--text", "--text-2"] },
};

// WCAG contrast of a colour (over the window colour) with the window colour
const lum = (c) => c.slice(0, 3).map((v) => (v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4).reduce((s, v, i) => s + v * [0.2126, 0.7152, 0.0722][i], 0.05);
const contrast = ([r, g, b, a = 1], base) => {
  const x = lum([r, g, b].map((v, i) => v * a + base[i] * (1 - a))), y = lum(base);
  return Math.max(x, y) / Math.min(x, y);
};
// Tokens as the page's elements get them
const tokens = (p, names) => p.evaluate((names) => {
  const e = document.body.appendChild(document.createElement("i")), c = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  const out = names.map((n) => {
    e.style.transition = "none"; e.style.color = `var(${n})`;
    const m = getComputedStyle(e).color.match(/[\d.]+/g).map(Number);
    return m;
  });
  e.remove();
  return out;
}, names);

(async () => {
  const browser = await launch(chromium, { fast: true });
  const ctx = await browser.newContext({ viewport: { width: 1160, height: 760 } });
  let sheet = LOOKS.dark;
  const errors = [];
  await ctx.route("**/*", (route) => {
    const u = new URL(route.request().url()), rel = decodeURIComponent(u.pathname.slice(1));
    const page = Object.values(PAGES).find((x) => u.hostname === x.host + ".localhost");
    if (!page) return route.fulfill({ status: 404, body: "" });
    if (rel === page.css) return route.fulfill({ contentType: MIME.css, body: sheet.css });
    if (page === PAGES.chat && rel === page.start) return route.fulfill({ contentType: MIME.html, body: chat(sheet.look.light) });
    const shared = /^lib\/menu\.(css|js)$/.test(rel) ? rel.slice(4) : null;
    const f = page === PAGES.chat && !shared ? path.join(root, "QuickSearch", rel) : path.join(root, "settings", shared || rel);
    return fs.existsSync(f) ? route.fulfill({ path: f, contentType: MIME[f.split(".").pop()] }) : route.fulfill({ status: 404, body: "" });
  });
  const open = async (name, opts = {}) => {
    const p = await ctx.newPage();
    p.on("pageerror", (e) => errors.push(`${name}: ${e.message}`));
    p.on("console", (m) => { if (/Content Security Policy|Refused/.test(m.text())) errors.push(`${name}: ${m.text()}`); });
    if (name === "settings") await p.addInitScript((o) => { window.rondellMock = o; }, { rustyfiles: true, look: sheet.look, ...opts });
    else await p.addInitScript(() => { window.ipc = { postMessage() {} }; });
    await p.goto(`http://${PAGES[name].host}.localhost/${PAGES[name].start}${name === "chat" ? "?panel&shown" : name === "settings" ? "#still=1" : ""}`);
    if (name === "settings") await p.waitForSelector(".nav-rings, .pill-panel");
    return p;
  };
  const check = async (p, name, key, when) => {
    const { look, css } = LOOKS[key], what = `${name}, ${key}${when}`;
    const [t1, t2, accent, on, ink] = await tokens(p, [...PAGES[name].inks, "--accent", "--on-accent", "--accent-text"]);
    ok(contrast(t1, look.base) >= 4.5 && contrast(t2, look.base) >= 4.5, `${what}: t1 and t2 readable on the window: ${t1} ${t2}`);
    ok(contrast(on, accent) >= 4.5, `${what}: text on the accent: ${on} on ${accent}`);
    ok(contrast(ink, look.base) >= 4.5, `${what}: the accent as text: ${ink}`);
    const want = /--accent: #(..)(..)(..);/.exec(css).slice(1).map((h) => parseInt(h, 16));
    ok(accent.slice(0, 3).join() === want.join(), `${what}: the accent is the file's: ${accent}`);
    ok(await p.evaluate(() => getComputedStyle(document.documentElement).colorScheme) === (look.light ? "light" : "dark"), `${what}: the scheme`);
    ok(/^"Segoe UI Variable Text"/.test(await p.evaluate(() => getComputedStyle(document.body).fontFamily)), `${what}: the font`);
  };

  for (const [name, page] of Object.entries(PAGES)) {
    for (const key of Object.keys(LOOKS)) {
      sheet = LOOKS[key];
      const p = await open(name);
      await check(p, name, key, "");
      if (name === "settings") {
        const bg = await p.$eval(".app", (e) => getComputedStyle(e));
        ok(!/url\(/.test(await p.$eval(".app", (e) => getComputedStyle(e).backgroundImage)), `${name}, ${key}: no sky`);
        ok((await p.$eval(".app", (e) => getComputedStyle(e).backgroundColor)) === `rgb(${sheet.look.base.join(", ")})`, `${name}, ${key}: the window colour`);
      }
      // A change while it is open: RELOOK swaps the sheet, no reload
      const to = key === "light" ? "dark" : "light";
      await p.evaluate(() => { window.__same = true; });
      sheet = LOOKS[to];
      if (name === "chat") await p.evaluate((t) => window.qsTheme(t), sheet.look.light ? "light" : "dark");
      if (name === "settings") await p.evaluate((look) => window.settingsHost({ op: "look", look }), sheet.look);
      await p.evaluate(RELOOK);
      await until(p, () => [...document.querySelectorAll('link[href*="look.css"]')].length === 1 && /\?/.test(document.querySelector('link[href*="look.css"]').href), null, { what: "one new sheet" });
      await check(p, name, to, " after " + key);
      ok(await p.evaluate(() => window.__same), `${name}: no reload`);
      await p.close();
    }
    // Rondell's own look: the empty sheet changes nothing
    sheet = { css: "", look: null };
    if (page === PAGES.chat) continue;
    const p = await open(name, { rustyfiles: false });
    const own = (await tokens(p, ["--accent"]))[0].join();
    ok(own === "238,234,227", `${name}: its own accent with no look: ${own}`);
    await p.close();
  }

  // The chat panel's text: Rondell's own size for the panel's width, times RustyFiles' text size, also while it's open; the
  // composer grows with it
  const c = await ctx.newPage();
  await c.setViewportSize({ width: 586, height: 400 });
  await c.addInitScript(() => { window.ipc = { postMessage() {} }; });
  const px = () => c.evaluate(() => parseFloat(getComputedStyle(document.documentElement).fontSize));
  sheet = { css: "", look: LOOKS.dark.look };
  await c.goto("http://qs.localhost/a.html?panel&shown");
  const ownPx = await px();
  for (const [size, k] of [["1", 1], ["1.25", 1.25], ["0.87", 0.87]]) {
    sheet = { css: LOOKS.dark.css.replace("--look-size: 1;", `--look-size: ${size};`), look: LOOKS.dark.look };
    await c.evaluate(RELOOK);
    await until(c, (v) => getComputedStyle(document.documentElement).getPropertyValue("--look-size").trim() === v && document.querySelectorAll('link[href*="look.css"]').length === 1, size, { what: "the sheet for " + size });
    ok(Math.abs(await px() - ownPx * k) < 0.1, `chat: text at ${size}: ${await px()} of ${ownPx}`);
    const box = await c.$eval(".composer textarea", (t) => [t.scrollHeight, t.clientHeight, t.style.height]);
    ok(box[0] <= box[1] && Math.abs(box[1] - parseFloat(box[2])) < 1.5, `chat: the composer fits its text at ${size}: ${box}`);
    const line = await c.$eval(".composer textarea", (t) => { const h = t.style.height; t.style.height = "auto"; const n = t.scrollHeight; t.style.height = h; return n; });
    ok(Math.abs(line - box[1]) <= 1, `chat: the composer is one line high at ${size}: ${box[1]} for ${line}`);
  }
  await c.close();

  // A pill's hover colour in the previews (look.rs hover_color): the accent for one without AI
  sheet = LOOKS.light;
  const q0 = await open("settings");
  ok(await q0.evaluate(() => autoColor({ steps: [{ type: "copy" }] })) === "#0067c0", "no AI: the accent");
  await q0.close();

  // Settings: the switch in the store's copy only, and what the look has decided can't be changed
  const errs = [], { open: openSettings, saved } = settingsPage(browser, errs, OUT);
  const { goSection } = settingsPage;
  const off = (p, sel) => p.$$eval(sel, (es) => es.length > 0 && es.every((e) => e.disabled));
  let p = await openSettings();
  await goSection(p, "Theme");
  ok(!(await p.$(".th-follow")) && !(await p.$(".fixed")), "every other copy: no switch, nothing dimmed");
  await p.close();
  p = await openSettings({ rustyfiles: true, look: LOOKS.dark.look });
  await goSection(p, "Theme");
  ok((await p.$eval(".insp > :first-child", (e) => e.classList.contains("th-follow") && e.textContent)).startsWith("Follow RustyFiles"), "the switch stands first");
  ok(await off(p, ".insp .mode-card") && await off(p, ".insp .rl-field input") && await off(p, ".th-pills button:not(.help), .th-pills input"), "Global's look, sliders and pill colours are taken");
  ok((await p.$eval(".th-prev", (e) => e.style.getPropertyValue("--gl-bg"))) === "rgb(32 32 32 / 0.7)", "the preview wears the look's glass");
  await p.click("#themeLookLbl + .dd");
  await p.click(".popup .opt:has-text('New look')");
  ok(!(await p.$(".fixed")) && !(await off(p, ".insp .mode-card")), "a named look stays the user's own");
  await goSection(p, "System");
  ok(await off(p, ".seg[aria-label=Appearance] .seg-b"), "Appearance is taken");
  await goSection(p, "Chat panel");
  ok(await off(p, "[aria-label='Light or dark'] .mode-card") && !(await off(p, "[aria-label='What the panel shows'] .mode-card")), "the panel's light or dark is taken, nothing else");
  await goSection(p, "Theme");
  await p.click("#themeLookLbl + .dd");
  await p.click(".popup .opt:has-text('Global')");
  await p.click(".th-follow .switch");
  ok(await saved(p, (s) => s.rustyfilesLook === false), "the switch is saved");
  await p.evaluate(() => window.settingsHost({ op: "look", look: null }));
  ok(!(await p.$(".fixed")) && (await p.evaluate(() => !!document.activeElement.closest(".th-follow"))), "off: Rondell's own look can be changed again, and the switch keeps the focus");
  await p.close();
  ok(!errors.concat(errs).length, "no page errors: " + errors.concat(errs).join("\n"));

  if (OUT) {
    fs.mkdirSync(OUT, { recursive: true });
    for (const key of ["own", ...Object.keys(LOOKS)]) {
      sheet = LOOKS[key] || { css: "", look: null };
      const q = await open("settings", { rustyfiles: key !== "own" });
      for (const section of ["Theme", "System"]) {
        await goSection(q, section);
        await settled(q);
        await q.screenshot({ path: path.join(OUT, `settings-${key}-${section.toLowerCase()}.png`) });
      }
      await q.close();
    }
  }
  await browser.close();
  console.log(`rustyfiles-look: ${n} checks passed`);
})().catch((e) => { console.error("FAIL: " + (e.stack || e)); process.exit(1); });
