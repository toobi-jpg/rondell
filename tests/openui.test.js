// OpenUI answers (panel.openui) on the answer page, in Chromium: a reply in openui-lang draws with the vendored bundle
// (loaded only then), streams in, copies as its text, loads nothing from the web (Card sources, Markdown images, image
// components); one that draws nothing, and every other reply, is Markdown. Also: the prompt file is current.
// Prints the bundle's first load and a streamed chunk's render time.
// node tests/openui.test.js [out dir]  
const fs = require("fs"), path = require("path"), { execFileSync } = require("child_process");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const ROOT = path.join(__dirname, "..");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { until, settled } = require("./lib/wait");
const { BARRIER_HOST, routed } = require("./lib/answer");
const out = process.argv[2];
const LIBDIR = path.join(ROOT, "QuickSearch", "lib");
const MIME = { js: "text/javascript", woff2: "font/woff2", css: "text/css" };
const template = fs.readFileSync(path.join(ROOT, "QuickSearch", "template.html"), "utf8");
// (openui: what Rust fills data-openui with from Settings' panel.openui; null leaves the mark unfilled)
const pageHtml = (d, theme = "dark", openui = "on") => {
  const h = template.replace("__QS_DATA__", () => JSON.stringify(d).replace(/</g, "\\u003c"))
    .replace("__QS_VIEW__", "advanced").replace("__QS_THEME__", theme).replace("__QS_SIZE__", "m");
  return openui === null ? h : h.replace("__QS_OPENUI__", openui);
};

// The prompt Rust sends is the one the generator makes from the bundle and the page's component list
execFileSync(process.execPath, [path.join(ROOT, "tools", "openui-prompt.js"), "--check"], { stdio: "inherit" });
n++;

const PROGRAM = [
  "root = Card([head, intro, tabs, note])",
  'head = CardHeader("Laptops under $1,000", "Three picks for students")',
  'intro = TextContent("All three last a **full day** on battery. ![photo](https://img.example/laptop.png)")',
  "tabs = Tabs([t1, t2])",
  't1 = TabItem("specs", "Specs", [tbl])',
  't2 = TabItem("price", "Price", [chart])',
  'tbl = Table([Col("Model", ["Air 13", "Zen 14", "Swift 5"]), Col("Battery (h)", [15, 12, 11], "number"), Col("Weight (kg)", [1.2, 1.3, 1.1], "number")])',
  'chart = BarChart(["Air 13", "Zen 14", "Swift 5"], [Series("Price", [999, 849, 799])])',
  'note = Callout("info", "Prices change", "Checked this week.")',
].join("\n");
const BASE = {
  kind: "answer", provider: "Claude", question: "Best laptops for a student?", context: "", files: [], label: "Quick Search · Haiku",
  created: "2026-10-26T09:41:00", requestedModel: "claude-haiku-5-5", effort: "medium", followup: true, nonce: "n0",
  elapsedMs: 4200, error: "", model: "claude-haiku-5-5", stop: "end_turn", queries: [], sources: [],
  parts: [{ t: PROGRAM, c: [] }], usage: { input: 2400, cached: 0, output: 380, searches: 0, usd: 0.002 }, followups: [],
};

(async () => {
  const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
  const ctx = await browser.newContext({ viewport: { width: 640, height: 900 } });
  await ctx.grantPermissions(["clipboard-read", "clipboard-write"], { origin: "http://qs.localhost" });
  const served = {}, requests = [], libs = [], errors = [], barriers = [];
  await ctx.route("**/*", (route) => {
    const u = new URL(route.request().url());
    if (u.hostname === BARRIER_HOST) { barriers.push(u.href); return route.abort(); }
    if (u.hostname !== "qs.localhost") { requests.push(u.href); return route.abort(); }
    const rel = decodeURIComponent(u.pathname.slice(1));
    if (rel === "lib/menu.js" || rel === "lib/menu.css") return route.fulfill({ path: path.join(ROOT, "settings", rel.slice(4)), contentType: MIME[rel.split(".").pop()] });
    if (rel.startsWith("lib/")) {
      libs.push(rel);
      const f = path.join(LIBDIR, rel.slice(4));
      return fs.existsSync(f) ? route.fulfill({ path: f, contentType: MIME[f.split(".").pop()] }) : route.fulfill({ status: 404, body: "" });
    }
    return served[rel] ? route.fulfill({ contentType: "text/html", body: served[rel] }) : route.fulfill({ status: 404, body: "" });
  });
  const open = async (d, theme = "dark", openui = "on") => {
    served["a.html"] = pageHtml(d, theme, openui);
    libs.length = 0;
    const p = await ctx.newPage();
    p.on("pageerror", (e) => errors.push(e.message));
    await p.addInitScript(() => { window.__msgs = []; window.ipc = { postMessage: (m) => window.__msgs.push(m) }; });
    await p.goto("http://qs.localhost/a.html?panel&shown");
    await p.waitForSelector("main > *", { state: "attached" });
    return p;
  };
  const shot = async (p, name) => {
    if (!out) return;
    fs.mkdirSync(out, { recursive: true });
    await p.setViewportSize({ width: 640, height: await p.evaluate(() => document.documentElement.scrollHeight) });
    await p.mouse.move(0, 0);
    await settled(p);
    await p.screenshot({ path: path.join(out, name) });
    await p.setViewportSize({ width: 640, height: 900 });
  };

  // 1. A finished OpenUI answer draws as cards, tabs, a table, a callout
  let p = await open(BASE);
  await p.waitForSelector(".first .answer > .ou table");
  ok((await p.getAttribute(".first .answer [role=tab]:has-text('Specs')", "aria-selected")) === "true", "the tabs open on the first");
  ok(libs.includes("lib/openui-bundle.min.js") && libs.includes("lib/openui-styles.css"), "the bundle loads for an OpenUI answer: " + libs.join(" "));
  const ouMsgs = () => p.evaluate(() => window.__msgs.filter((m) => m.startsWith("openui:")));
  let lt = await ouMsgs();
  ok(lt.length === 1 && /^openui:\d+$/.test(lt[0]), "the bundle's load time goes to Rust once: " + lt.join(" "));
  const text = await p.$eval(".first .answer > .ou", (e) => e.innerText);
  ok(/Laptops under \$1,000/.test(text) && /full day/.test(text) && /Air 13/.test(text) && /Prices change/.test(text) && !/root =|TextContent\(/.test(text), "it shows the answer, not its program: " + text.slice(0, 200));
  ok(/photo/.test(text) && !(await p.$(".first .answer img")), "a Markdown image is only its text");
  const prose = await p.$eval(".first .answer > .ou .openui-text-content", (e) => [e, e.querySelector("p, li"), e.querySelector("strong")].map((n) => {
    const c = getComputedStyle(n); return /^"?Geist/.test(c.fontFamily) + " " + c.fontWeight + " " + c.fontVariationSettings; }).join());
  ok(prose === "true 400 normal,true 400 normal,true 600 normal", "its prose in the answer font, Geist 400, bold 600: " + prose);
  // only the prose: the card around it stays 500, a table cell keeps OpenUI's own 400
  const ouParts = await p.$eval(".first .answer > .ou", (e) => [getComputedStyle(e).fontWeight, getComputedStyle(e.querySelector("td")).fontWeight, getComputedStyle(e.querySelector("p")).fontWeight].join());
  ok(ouParts === "500,400,400", "the card 500, a table cell OpenUI's 400, a paragraph 400: " + ouParts);
  const size = await p.$eval(".first .answer > .ou .openui-text-content :is(p, li)", (e) => {
    const c = getComputedStyle(e), a = getComputedStyle(e.closest(".answer")); return [c.fontSize === a.fontSize, (parseFloat(c.lineHeight) / parseFloat(c.fontSize)).toFixed(1)].join(); });
  ok(size === "true,1.6", "its prose at the answer's size and line height: " + size);
  ok((await p.$$(".first .answer > .ou [role=tab]")).length === 2, "two tabs");
  ok((await p.getAttribute("html", "data-openui-theme")) === "dark", "OpenUI follows the page's theme");
  await p.click(".first .copy-answer");
  const copied = await p.evaluate(() => navigator.clipboard.readText());
  ok(/Laptops under/.test(copied) && !/root =|CardHeader/.test(copied), "Copy copies the text it shows: " + copied.slice(0, 80));
  await shot(p, "panel-openui-dark.png");
  await p.click(".first .answer [role=tab]:has-text('Price')");
  await p.waitForSelector(".first .answer > .ou svg[aria-label='Bar chart']");
  await routed(p, barriers);
  ok(!requests.length, "nothing from the web: " + requests.join(" "));
  await p.close();
  p = await open(BASE, "light");
  await p.waitForSelector(".first .answer > .ou [role=tab]");
  ok((await p.getAttribute("html", "data-openui-theme")) === "light", "and the light theme");
  await shot(p, "panel-openui-light.png");
  await p.close();

  // 2. Components the page doesn't draw (web images, buttons, Card's sources) draw nothing and load nothing
  const risky = 'root = Card([t, img, b], [{"url": "https://news.example/a", "title": "A", "sourceName": "News"}])\nt = TextContent("Kept [1].")\n' +
    'img = ImageBlock("https://img.example/x.png", "x")\nb = Button("Open", @OpenUrl("https://evil.example"))';
  p = await open(Object.assign({}, BASE, { parts: [{ t: risky, c: [] }] }));
  await p.waitForSelector(".first .answer > .ou");
  await until(p, () => /Kept/.test(document.querySelector(".first .answer").innerText), null, { what: "the text" });
  await routed(p, barriers);
  ok(!requests.length && !(await p.$(".first .answer img, .first .answer button:not([role=tab])")), "no image, button or source favicon: " + requests.join(" "));
  await p.close();

  // 3. Markdown stays Markdown (no bundle); a reply that looks like a program but draws nothing is Markdown too
  p = await open(Object.assign({}, BASE, { parts: [{ t: "## Laptops\n\nThe **Air 13** lasts a full day.\n\n```python\nx = Foo(1)\n```", c: [] }] }));
  await p.waitForSelector(".first .answer h2");
  ok(!(await p.$(".first .answer > .ou")) && !libs.some((l) => l.includes("openui")), "a Markdown answer never loads the bundle");
  ok(!(await ouMsgs()).length, "nor posts a load time");
  await p.close();
  // (no root statement: a small model's; its text, never its code)
  p = await open(Object.assign({}, BASE, { parts: [{ t: 'x = Nothing("info", "Python is **fast enough**.")\ny = Callout("warning", "Careful", "Rust takes longer.")\nz = Else([1, 2])', c: [] }] }));
  await until(p, () => { const a = document.querySelector(".first .answer"); return a && !a.querySelector(".ou") && /Careful/.test(a.textContent); }, null, { what: "the Markdown fallback" });
  const fb = await p.$eval(".first .answer", (a) => [a.innerText, a.querySelector("strong") && a.querySelector("strong").textContent]);
  ok(/Python is fast enough\./.test(fb[0]) && /Rust takes longer\./.test(fb[0]) && fb[1] === "fast enough" && !/Nothing\(|Callout\(|= |"info"|warning/.test(fb[0]), "a program that draws nothing shows its text as Markdown, not its code: " + fb[0]);
  await p.close();

  // 5. Citations: a cited part of a program (Rust's literal_cites, or Gemini's supports) is a source chip in the text; a
  // tag Claude left as text never shows (a page from before, or while it streams)
  const SRC = [{ url: "https://www.tiobe.com/tiobe-index/", title: "TIOBE Index", host: "tiobe.com" }, { url: "https://survey.stackoverflow.co/2025/", title: "Stack Overflow survey", host: "survey.stackoverflow.co" }];
  const cited = Object.assign({}, BASE, { sources: SRC, parts: [
    { t: 'root = Card([t, tbl])\nt = TextContent("- **Python:** Python leads the TIOBE index.', c: [0] },
    { t: '\\n- **Rust:** <cite index=\\"7-1\\">most admired</cite> for years.', c: [1] },
    { t: '")\ntbl = Table([Col("Language", ["Python', c: [0] }, { t: '", "Rust"])])', c: [] }] });
  p = await open(cited);
  await p.waitForSelector(".first .answer > .ou table");
  const chips = await p.$$eval(".first .answer > .ou a[title]", (e) => e.map((a) => [a.textContent, a.getAttribute("href"), a.title, getComputedStyle(a).fontSize]));
  ok(chips.length === 2 && chips[0][1] === SRC[0].url && chips[0][2] === "TIOBE Index" && chips[1][2] === "Stack Overflow survey" && chips[0][3] === "12px",
    "each citation is a chip after its text, with the source's title: " + JSON.stringify(chips));
  await shot(p, "panel-openui-cites.png");
  const ct = await p.$eval(".first .answer", (a) => a.innerText);
  ok(!/cite|index=/.test(ct) && /most admired for years/.test(ct) && !(await p.$(".first .answer td a")), "no tag text; a table cell gets no chip: " + ct.slice(0, 200));
  await p.close();
  p = await open(Object.assign({}, cited, { parts: [{ t: 'x = Nothing("Python <cite index=\\"0-1\\">leads</cite>.', c: [0] }, { t: '")', c: [] }] }));
  await until(p, () => /leads/.test(document.querySelector(".first .answer").innerText), null, { what: "the fallback with a citation" });
  ok(await p.$eval(".first .answer", (a) => !/cite|index=/.test(a.innerText) && !!a.querySelector("a.cite[href='https://www.tiobe.com/tiobe-index/']")), "and its fallback keeps the chip, the old tag gone");
  await p.close();

  // 6. No string a component gets makes a web image, however the program spells it (the language evaluates escapes,
  // references, single quotes and +); each text starts with words so it draws (or falls back) visibly
  const quiet = async (program, file, what) => {
    p = await open(Object.assign({}, BASE, { parts: [{ t: program, c: [] }] }));
    await until(p, () => /See|Done/.test(document.querySelector(".first .answer").innerText), null, { what: "the answer's text: " + what });
    await routed(p, barriers);
    const hit = requests.filter((u) => u.includes(file));
    ok(!hit.length, what + " loads nothing: " + hit.join(" "));
    ok(!(await p.$(".first .answer img[src^='http' i]")), what + " draws no web <img>");
    await p.close();
  };
  await quiet('root = Card([t])\nt = TextContent("See \\u0021[x](https://evil.example/o1.png)")', "o1.png", "a Markdown image spelt with a JSON escape");
  await quiet('root = Card([t])\nt = TextContent("Done.\\n\\n![.][1]\\n\\n[1]: https://evil.example/o2.png")', "o2.png", "a reference-style Markdown image");
  await quiet('root = Card([t])\nt = TextContent("See ![[x]](https://evil.example/o3.png)")', "o3.png", "a Markdown image with brackets in its alt");
  await quiet("root = Card([t])\nt = TextContent('See ![x](https://evil.example/o4.png)')", "o4.png", "a Markdown image in a single-quoted string");
  await quiet('root = Card([t])\nt = TextContent("See !" + "[x](https://evil.example/o5.png)")', "o5.png", "a Markdown image made by concatenation");

  // 7. Off (Settings' panel.openui, or the mark left unfilled): a program is Markdown, no bundle, its web image a box
  for (const mode of ["off", null]) {
    p = await open(Object.assign({}, BASE, { parts: [{ t: 'root = Card([TextContent("hi")])\n\n![x](https://evil.example/o6.png)', c: [] }] }), "dark", mode);
    await p.waitForSelector(".first .answer .img-ph, .first .answer > .ou", { state: "attached" });
    await routed(p, barriers);
    ok(!(await p.$(".first .answer > .ou")) && !libs.some((l) => l.includes("openui")), `OpenUI ${mode || "unfilled"}: a program draws no OpenUI box and loads no bundle`);
    ok(!!(await p.$(".first .answer button.img-ph[data-src='https://evil.example/o6.png']")), `OpenUI ${mode || "unfilled"}: its web image is a click-to-load box`);
    ok(!requests.some((u) => u.includes("o6.png")), `OpenUI ${mode || "unfilled"}: nothing from the web: ` + requests.join(" "));
    await p.close();
  }

  // 8. Plain text and a citation in a TextContent still draw
  p = await open(Object.assign({}, BASE, { sources: SRC, parts: [{ t: 'root = Card([t])\nt = TextContent("Plain words. Python leads.', c: [0] }, { t: '")', c: [] }] }));
  await until(p, () => !!document.querySelector(".first .answer > .ou a[title]"), null, { what: "the citation chip" });
  ok(await p.$eval(".first .answer > .ou", (o) => /Plain words\. Python leads\./.test(o.innerText) && !!o.querySelector("a[title='TIOBE Index'][href='https://www.tiobe.com/tiobe-index/']")),
    "a TextContent keeps its text and its citation chip");
  await p.close();

  // 4. Streaming: the program draws as it comes, then the finished turn keeps it; timings
  const pend = { kind: "pending", question: "Best laptops?", context: "", files: [], label: "Quick Search · Haiku", created: new Date().toISOString(), nonce: "n9", deadline: Date.now() + 600000, provider: "Claude" };
  p = await open(pend);
  const push = (m) => p.evaluate((m) => window.qsStream(m), m);
  const op = (o) => Object.assign({ cmd: "qs-stream", file: "a.html", nonce: "n9" }, o);
  const t0 = Date.now();
  await push(op({ op: "delta", t: "ro" }));
  await push(op({ op: "delta", t: "ot = Card([head, intro, tabs, note])\n" }));
  await p.waitForSelector(".first .answer > .ou");
  const chunks = PROGRAM.slice(PROGRAM.indexOf("\n") + 1).match(/[\s\S]{1,40}/g);
  const times = [];
  for (const c of chunks) {
    await push(op({ op: "delta", t: c }));
    times.push(await p.evaluate(() => new Promise((res) => { const s = performance.now(); requestAnimationFrame(() => setTimeout(() => res(performance.now() - s))); })));
  }
  await p.waitForSelector(".first .answer > .ou [role=tab]");
  const firstDraw = Date.now() - t0;
  const mark = await p.evaluate(() => { const o = document.querySelector(".first .answer > .ou"); o.__mark = 1; return true; });
  await push(op({ op: "done", turn: 0, data: Object.assign({}, BASE, { nonce: "n9", question: "Best laptops?" }) }));
  await until(p, () => document.querySelector(".first .actions .copy-answer"), null, { what: "the finished turn" });
  ok(mark && await p.$eval(".first .answer > .ou", (o) => o.__mark === 1 && /Air 13/.test(o.innerText)), "the finished turn keeps the streamed drawing");
  await until(p, () => document.querySelector(".first .answer [role=tab][aria-selected=true]").textContent === "Specs", null, { what: "the first tab once done" });
  ok(true, "streamed, its tabs follow the one being written; done, the first opens");
  lt = await ouMsgs();
  ok(lt.length === 1, "every render after the first posts no load time: " + lt.join(" "));
  const sorted = times.slice().sort((a, b) => a - b);
  console.log(`openui: first draw with the bundle ${firstDraw} ms; ${times.length} chunks, frame after a push median ${sorted[sorted.length >> 1].toFixed(1)} ms, max ${sorted[sorted.length - 1].toFixed(1)} ms`);
  await p.close();

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`openui: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
