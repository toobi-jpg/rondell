// The Clipboard panel (settings/clip.html at http://clip.localhost/), driven through window.clipHost like Rust does;
// window.ipc is a stand-in that keeps what the page posts.
// node tests/clip-panel.test.js [screenshot dir]
const fs = require("fs"), path = require("path");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

const DIR = path.join(__dirname, "..", "settings");
const html = fs.readFileSync(path.join(DIR, "clip.html"), "utf8"), js = fs.readFileSync(path.join(DIR, "clip.js"), "utf8");
const CSP = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; img-src data:; connect-src 'none'; base-uri 'none'; form-action 'none'; object-src 'none'";
const meta = html.match(/<meta http-equiv="Content-Security-Policy" content="([^"]*)">/);
ok(meta && meta[1] === CSP, "the CSP meta tag is the one Rust checks the page for");
ok(!/\sstyle=/.test(html) && !/<script>|<script [^>]*>[^<]/.test(html.replace(/<script src="[^"]+"><\/script>/g, "")), "no inline style or script");
ok(!/\.style\s*=|setAttribute\(\s*["']style/.test(js), "no style attributes from script");

if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { until, settled } = require("./lib/wait");
const OUT = process.argv[2];   // a folder for its screenshots
const MIME = { html: "text/html", js: "text/javascript", css: "text/css", woff2: "font/woff2" };
const SERVED = ["clip.html", "clip.js", "clip.css", "settings.css", "look.css", "menu.css", "geist-latin-wght.woff2", "geist-cyrillic-wght.woff2"];
// Everything the page may post: ids only, never a path or text
const ALLOWED = /^(ready|keys|clear|close|paste:\d+|pin:\d+:[01]|delete:\d+|height:\d+|move:(start|end)|move:-?\d+:-?\d+)$/;

// Copies as Rust sends them (a sample): pinned first in any order Rust gives
const ITEMS = [
  { id: "11", kind: "text", pinned: true, text: "DE89 3704 0044 0532 0130 00" },
  { id: "12", kind: "text", pinned: true, text: "Встреча: Тверская площадь, Москва, вход 48" },
  { id: "21", kind: "text", pinned: false, text: "const total = items.reduce((s, x) => s + x.price, 0);" },
  { id: "22", kind: "image", pinned: false, w: 4032, h: 3024 },
  { id: "23", kind: "text", pinned: false, text: "明日の会議は午後3時からに変更になりました。資料は共有フォルダにあります。" },
  { id: "24", kind: "files", pinned: false, names: ["Quote_2026-11.pdf", "Budget Q4.xlsx", "Contract.docx"], more: 0 },
  { id: "25", kind: "text", pinned: false, text: "https://rondell.app/docs/clipboard?tab=history#pinned" },
  { id: "26", kind: "image", pinned: false, w: 1920, h: 1080 },
  { id: "27", kind: "text", pinned: false, text: "Thanks, see you Thursday at 10. I'll bring the signed copies." },
  { id: "28", kind: "text", pinned: false, text: "下周二上午十点在三楼会议室开会。" },
];
const MORE = [
  { id: "31", kind: "files", pinned: false, names: ["Фото_001.jpg", "Фото_002.jpg", "Фото_003.jpg", "Фото_004.jpg", "Фото_005.jpg"], more: 7 },
  { id: "32", kind: "text", pinned: false, text: "Café crème brûlée, smørrebrød" },
  { id: "33", kind: "text", pinned: false, text: "<img src=x onerror=\"window.__pwned=1\"><b>bold</b> & more" },
];
// Faked pictures, drawn here and turned into PNGs as Rust sends them
const ART = {
  photo: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300" preserveAspectRatio="xMidYMid slice"><defs>
    <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2c2a5a"/><stop offset=".45" stop-color="#b8577a"/><stop offset=".72" stop-color="#f29a5e"/><stop offset="1" stop-color="#ffd18a"/></linearGradient>
    <linearGradient id="sea" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#e58a62"/><stop offset=".3" stop-color="#6d4a72"/><stop offset="1" stop-color="#1e2140"/></linearGradient></defs>
    <rect width="400" height="300" fill="url(#sky)"/><circle cx="250" cy="182" r="34" fill="#ffe2a8"/>
    <path d="M0 196 L60 150 L105 178 L160 128 L215 190 L400 190 L400 300 L0 300Z" fill="#3a2b4c"/><path d="M0 200 L400 196 L400 300 L0 300Z" fill="url(#sea)"/>
    <path d="M0 262 Q90 236 170 270 T 400 258 V300 H0Z" fill="#16152a"/></svg>`,
  shot: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 200" preserveAspectRatio="xMidYMid slice">
    <rect width="320" height="200" fill="#f3f2ef"/><rect width="320" height="22" fill="#e4e2dd"/>
    <rect x="16" y="36" width="92" height="9" rx="3" fill="#2a2926"/><rect x="16" y="52" width="60" height="6" rx="3" fill="#a9a6a0"/>
    <g fill="#5b9ea6"><rect x="24" y="128" width="18" height="52" rx="3"/><rect x="52" y="108" width="18" height="72" rx="3"/><rect x="80" y="118" width="18" height="62" rx="3"/>
    <rect x="108" y="92" width="18" height="88" rx="3"/><rect x="136" y="100" width="18" height="80" rx="3"/></g>
    <g fill="#e2905a"><rect x="164" y="84" width="18" height="96" rx="3"/><rect x="192" y="96" width="18" height="84" rx="3"/></g>
    <rect x="224" y="90" width="80" height="90" rx="6" fill="#fff"/><circle cx="264" cy="132" r="24" fill="none" stroke="#5b9ea6" stroke-width="10"/></svg>`,
  // a file type's icon: a white page with a PDF's red band
  pdf: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path d="M14 6 H40 L52 18 V58 H14Z" fill="#fbfbfa" stroke="#c9c7c2" stroke-width="2"/><path d="M40 6 V18 H52" fill="#e6e4df" stroke="#c9c7c2" stroke-width="2"/>
    <rect x="8" y="32" width="36" height="16" rx="3" fill="#d33b2f"/><path d="M14 40 H38" stroke="#fff" stroke-width="3" stroke-linecap="round"/></svg>`,
};

(async () => {
  const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
  // The PNGs: each picture drawn at 64 px and screenshotted
  const png = {};
  {
    const pg = await browser.newPage({ viewport: { width: 64, height: 64 } });
    for (const [k, svg] of Object.entries(ART)) {
      await pg.setContent(`<style>html,body{margin:0;background:transparent}img{display:block;width:64px;height:64px}</style><img src="data:image/svg+xml;base64,${Buffer.from(svg).toString("base64")}">`);
      await pg.waitForFunction(() => document.querySelector("img").complete);
      png[k] = "data:image/png;base64," + (await pg.screenshot({ omitBackground: true })).toString("base64");
    }
    await pg.close();
  }
  const ctx = await browser.newContext({ viewport: { width: 420, height: 716 } });
  const errors = [], external = [];
  let desk = "";
  const serve = (route) => {
    const u = new URL(route.request().url());
    if (u.hostname === "clip.localhost") {
      const rel = u.pathname === "/" ? "clip.html" : decodeURIComponent(u.pathname.slice(1));
      if (rel === "desk.html" && desk) return route.fulfill({ contentType: "text/html", body: desk });
      if (SERVED.includes(rel)) return route.fulfill({ path: path.join(DIR, rel), contentType: MIME[rel.split(".").pop()] });
    }
    external.push(u.href);
    return route.fulfill({ status: 404, body: "" });
  };
  await ctx.route("**/*", serve);
  const open = async ({ w = 420, h = 716 } = {}) => {
    const p = await ctx.newPage();
    await p.setViewportSize({ width: w, height: h });
    p.on("pageerror", (e) => errors.push(e.message));
    p.on("console", (m) => { if (/Content Security Policy|Refused/.test(m.text())) errors.push(m.text()); });
    await p.addInitScript(() => { window.__msgs = []; window.ipc = { postMessage: (m) => window.__msgs.push(m) }; });
    await p.goto("http://clip.localhost/");
    await until(p, () => window.__msgs.includes("ready"), null, { what: "ready" });
    return p;
  };
  const msgs = (p) => p.evaluate(() => window.__msgs);
  const clear = (p) => p.evaluate(() => { window.__msgs.length = 0; });
  const host = (p, op) => p.evaluate((op) => window.clipHost(op), op);
  const posted = async (p) => { const m = await msgs(p); await clear(p); return m.filter((x) => !x.startsWith("height:") && x !== "keys"); };
  const view = (p) => p.$$eval("#rows > *", (e) => e.map((r) => r.classList.contains("hl") ? "|" : r.classList.contains("none") ? "none:" + r.textContent : r.dataset.id));
  const sel = (p) => p.$eval("#rows", (r) => { const s = r.querySelectorAll(".it.sel"); return s.length === 1 && s[0].getAttribute("aria-selected") === "true" ? s[0].dataset.id : null; });
  const type = async (p, text) => { await p.fill("#q", text); await p.evaluate(() => 0); };
  const shuffled = [ITEMS[2], ITEMS[0], ...ITEMS.slice(3, 6), ITEMS[1], ...ITEMS.slice(6)];   // pinned come first whatever the order

  // --- Show: pinned first and a hairline, the first row selected, the search focused and empty ---
  const p = await open();
  ok((await msgs(p))[0] === "ready", "ready posted on load");
  await p.evaluate(() => document.fonts.ready);
  await settled(p);
  ok(!(await msgs(p)).some((m) => m.startsWith("height:")), "no height posted before the first show: " + (await msgs(p)).join());
  await clear(p);
  await host(p, { op: "show", items: shuffled, focus: true });
  ok((await view(p)).join() === "11,12,|,21,22,23,24,25,26,27,28", "pinned first, a hairline, then the rest as sent: " + (await view(p)).join());
  ok(await sel(p) === "11" && await p.evaluate(() => document.activeElement.id === "q" && document.getElementById("q").getAttribute("aria-activedescendant") === "c11"),
    "the first row selected, the search focused and pointing at it");
  ok(!/pre|out/.test(await p.evaluate(() => document.documentElement.className)), "shown");
  ok((await msgs(p)).some((m) => /^height:\d+$/.test(m)), "the wanted height is posted");
  const h1 = +(await msgs(p)).filter((m) => m.startsWith("height:")).at(-1).slice(7);
  ok(h1 > 600 && h1 < 760, "the height holds the bar, ten rows and Clear all: " + h1);

  // Row looks: a glyph per kind (T, </>, link), a picture's size, the files' names, the pin mark on pinned rows
  const looks = await p.$$eval("#rows .it", (e) => e.map((r) => [r.dataset.id, r.querySelector(".tile").className.replace("tile ", ""), (r.querySelector(".tx, .mt") || {}).textContent, !!r.querySelector(".pmark")]));
  const L = Object.fromEntries(looks.map(([id, ...x]) => [id, x]));
  ok(L[11][0] === "text" && L[12][0] === "text" && L[12][2] && L[11][2], "pinned text rows: T glyph and the pin mark");
  ok(L[21][0] === "code" && L[25][0] === "link" && L[23][0] === "text" && L[28][0] === "text" && L[27][0] === "text", "code, link and plain text tell apart: " + JSON.stringify(L));
  ok(L[22][0] === "image" && L[22][1] === "4032 × 3024" && L[26][1] === "1920 × 1080", "a picture shows its size");
  ok(L[24][0] === "files" && L[24][1] === "Quote_2026-11.pdf, Budget Q4.xlsx, Contract.docx", "files show their names");
  ok(L[12][1] === ITEMS[1].text && L[23][1] === ITEMS[4].text && L[28][1] === ITEMS[9].text, "Cyrillic and CJK text as sent");
  ok(await p.$eval("#c25 .tx", (e) => e.classList.contains("one")) && await p.$eval("#c21 .tx", (e) => e.classList.contains("mono")), "a link is one line, code is mono");
  // Pin and Delete: on the selected row (visible, tabbable), hidden on the others
  const acts = await p.$$eval("#rows .it", (e) => e.map((r) => [r.dataset.id, getComputedStyle(r.querySelector(".acts")).opacity, [...r.querySelectorAll(".acts button")].map((b) => b.getAttribute("aria-label") + b.tabIndex).join()]));
  ok(acts.every(([id, o, b]) => (id === "11" ? o === "1" && b === "Pin0,Delete0" : o === "0" && b === "Pin-1,Delete-1")), "Pin and Delete only on the selected row: " + JSON.stringify(acts));
  ok(await p.$eval("#c11 .pin", (b) => b.getAttribute("aria-pressed")) === "true" && await p.$eval("#c21 .pin", (b) => b.getAttribute("aria-pressed")) === "false", "Pin is pressed on a pinned copy");

  // --- Thumbnails: only data: PNGs; on the rows with that id ---
  await host(p, { op: "thumb", id: "22", url: png.photo });
  await host(p, { op: "thumb", id: "24", url: png.pdf });
  await host(p, { op: "thumb", id: "26", url: "https://example.com/x.png" });
  await host(p, { op: "thumb", id: "26", url: "data:image/svg+xml;base64,PHN2Zy8+" });
  await host(p, { op: "thumb", id: "26", url: "data:image/png;base64,AAAA\" onerror=\"x" });
  const imgs = await p.$$eval("#rows .tile img", (e) => e.map((i) => i.closest(".it").dataset.id + ":" + i.src.slice(0, 22)));
  ok(imgs.join() === "22:data:image/png;base64,,24:data:image/png;base64,", "PNG thumbs land on their rows; a web URL, an SVG and a broken one are ignored: " + imgs.join());
  ok(await p.$eval("#c22 .tile", (t) => t.classList.contains("pic")) && !(await p.$("#c26 .tile img")), "the picture shows its thumbnail, the other its glyph");

  // --- Search: every word, case- and accent-folded, text and file names; pictures only with an empty search ---
  const search = async (text) => { await type(p, text); return (await view(p)).join(); };
  ok((await search("москва")) === "12", "Cyrillic, any case: " + (await view(p)).join());
  ok((await search("ТВЕРСКАЯ 48")) === "12", "every word must match");
  ok((await search("会議")) === "23", "Japanese");
  ok((await search("会议室")) === "28", "Chinese");
  ok((await search("budget")) === "24", "files by name");
  ok((await search("reduce price")) === "21", "two words in code");
  ok((await search("3024")) === "none:No match", "pictures never match a search; nothing found says No match");
  ok(await p.$eval("#clear", (b) => !b.disabled), "Clear all stays while unpinned copies exist");
  await host(p, { op: "items", items: [...ITEMS, ...MORE] });
  ok((await search("creme brulee smorrebrod")) === "none:No match", "Ø is a letter of its own");
  ok((await search("CREME brulee")) === "32", "accents fold: " + (await view(p)).join());
  ok((await search("фото_004")) === "31", "a file name past the first");
  ok(await p.$eval("#c31 .tx", (e) => e.textContent) === "Фото_001.jpg, Фото_002.jpg, Фото_003.jpg, Фото_004.jpg, Фото_005.jpg +7", "files beyond five: +N");
  ok(await sel(p) === "31", "the search selects the first match");

  // Item text is shown as text, never as markup
  await search("bold");
  ok(await p.$eval("#c33 .tx", (e) => e.textContent) === MORE[2].text && !(await p.$("#rows img, #rows b")) && !(await p.evaluate(() => window.__pwned)), "HTML in a copy is shown as text");
  // A long copy: the search reads find (the whole text), past the 400-char preview
  const long = "Lorem ipsum ".repeat(40);
  await host(p, { op: "items", items: [...ITEMS, { id: "34", kind: "text", pinned: false, text: long.slice(0, 400), find: (long + " zanzibar").toLowerCase() }] });
  ok((await search("Zanzibar")) === "34" && (await search("lorem ipsum")) === "34", "a word past the preview matches through find: " + (await view(p)).join());
  // Keys typed while a cold page loaded arrive in the search, filtered, caret at the end
  await type(p, "");
  await host(p, { op: "show", items: ITEMS, focus: true, typed: "тверская" });
  ok((await p.inputValue("#q")) === "тверская" && (await view(p)).join() === "12" && await p.$eval("#q", (q) => q.selectionStart === q.value.length && q.selectionEnd === q.value.length),
    "typed text lands in the search and filters, caret at the end");
  await host(p, { op: "show", items: [...ITEMS, ...MORE], focus: true });
  ok((await p.inputValue("#q")) === "тверская", "a show without typed keeps what was typed since the focus");

  // --- Keys: arrows move (and scroll into view), Enter pastes ---
  await search("");
  await clear(p);
  ok(await sel(p) === "11", "an emptied search selects the first row again");
  await p.keyboard.press("ArrowDown");
  await p.keyboard.press("ArrowDown");
  ok(await sel(p) === "21", "↓ twice: the third row (the hairline skipped)");
  await p.keyboard.press("ArrowUp");
  ok(await sel(p) === "12", "↑ goes back");
  await p.keyboard.press("ArrowUp");
  await p.keyboard.press("ArrowUp");
  ok(await sel(p) === "11", "↑ stops at the top");
  for (let k = 0; k < 20; k++) await p.keyboard.press("ArrowDown");
  ok(await sel(p) === "33", "↓ stops at the end");
  ok(await p.evaluate(() => { const r = document.querySelector(".it.sel").getBoundingClientRect(), b = document.getElementById("rows").getBoundingClientRect(); return r.top >= b.top - 1 && r.bottom <= b.bottom + 1; }), "the selected row scrolls into view");
  await p.keyboard.press("Enter");
  ok((await posted(p)).join() === "paste:33", "Enter pastes the selected copy");
  await p.click("#c25 .tx");
  ok((await posted(p)).join() === "paste:25", "a click on a row pastes it");

  // --- Pin, Delete (buttons and key), Clear all ---
  await host(p, { op: "show", items: ITEMS, focus: true });
  await clear(p);
  await p.keyboard.press("ArrowDown");
  await p.keyboard.press("ArrowDown");   // code
  await p.click("#c21 .pin");
  ok((await posted(p)).join() === "pin:21:1", "Pin on an unpinned copy pins it");
  await p.hover("#c12");
  ok(await until(p, () => getComputedStyle(document.querySelector("#c12 .acts")).opacity === "1", null, { what: "the hovered row's buttons" }), "Pin and Delete show on the hovered row too");
  await p.click("#c12 .pin");
  ok((await posted(p)).join() === "pin:12:0", "Pin on a pinned copy unpins it");
  await p.click("#c21 .del");
  ok((await posted(p)).join() === "delete:21", "Delete deletes that copy");
  ok(await p.evaluate(() => document.activeElement.id === "q"), "the buttons leave the focus in the search");
  await p.keyboard.press("Delete");
  ok((await posted(p)).join() === "delete:21", "the Delete key deletes the selected copy");
  await p.evaluate(() => { for (const repeat of [false, true, true]) document.getElementById("q").dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", repeat, bubbles: true, cancelable: true })); });
  ok((await posted(p)).join() === "delete:21", "a held Delete deletes one copy per press");
  await type(p, "资料");
  await type(p, "");
  await p.keyboard.type("Thanks");
  await p.keyboard.press("Home");
  await p.keyboard.press("Delete");
  ok((await posted(p)).length === 0 && (await p.inputValue("#q")) === "hanks", "Delete inside the search's text edits the search");
  await p.keyboard.press("End");
  await p.keyboard.press("Delete");
  ok((await posted(p)).join() === "delete:27", "at the search's end Delete deletes the selected copy");
  await type(p, "");
  await p.click("#clear");
  ok((await posted(p)).join() === "clear", "Clear all");
  // Tab reaches ×, the selected row's Pin, then Delete, then Clear all; Enter on Pin pins, not pastes
  await p.focus("#q");
  await p.keyboard.press("Tab");
  ok(await p.evaluate(() => document.activeElement.id === "x"), "Tab: ×");
  await p.keyboard.press("Tab");
  ok(await p.evaluate(() => document.activeElement.matches(".it.sel .pin")), "then the selected row's Pin");
  await p.keyboard.press("Tab");
  ok(await p.evaluate(() => document.activeElement.matches(".it.sel .del")), "then its Delete");
  await p.keyboard.press("Tab");
  ok(await p.evaluate(() => document.activeElement.id === "clear"), "then Clear all");
  await p.keyboard.press("Shift+Tab");
  await p.keyboard.press("Shift+Tab");
  await p.keyboard.press("Enter");
  ok((await posted(p)).join() === "pin:11:0", "Enter on Pin pins (unpins), nothing pasted");
  await p.keyboard.press(" ");
  ok((await posted(p)).join() === "pin:11:0" && (await p.inputValue("#q")) === "" && await p.evaluate(() => document.activeElement.matches(".it.sel .pin")), "Space on Pin presses it, not the search");
  await p.keyboard.type("x");
  ok(await p.evaluate(() => document.activeElement.id === "q") && (await p.inputValue("#q")) === "x", "typing goes to the search from anywhere");
  await type(p, "");

  // --- Esc closes, but never ends an IME composition; × closes ---
  await p.focus("#q");
  await p.evaluate(() => {
    const q = document.getElementById("q");
    q.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
    q.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    q.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true, cancelable: true }));
    q.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true }));
    q.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", isComposing: true, bubbles: true, cancelable: true }));
  });
  ok((await posted(p)).length === 0 && await sel(p) === "11", "Esc and arrows during a composition do nothing");
  await p.keyboard.press("Escape");
  ok((await posted(p)).join() === "close", "Esc closes");
  await p.click("#x");
  ok((await posted(p)).join() === "close", "× closes");

  // --- "keys": the page tells Rust once a key reached it after its show (till then the app's hook takes an Esc and
  // closes the panel). Having the focus isn't enough: a cold page had it ~400 ms before its keys came ---
  await clear(p);
  await host(p, { op: "show", items: ITEMS, focus: true });
  await p.evaluate(() => window.dispatchEvent(new Event("focus")));
  ok(await p.evaluate(() => document.hasFocus()) && !(await msgs(p)).includes("keys"), "shown and focused, no key yet: no keys");
  await p.keyboard.press("ArrowDown");
  await p.keyboard.press("ArrowUp");
  ok((await msgs(p)).filter((m) => m === "keys").length === 1, "the first key after the show: keys, once");
  await clear(p);
  await host(p, { op: "show", items: ITEMS, focus: true });
  ok(!(await msgs(p)).includes("keys"), "a new show: none till its first key");
  await p.keyboard.press("Escape");
  const firstEsc = (await msgs(p)).filter((m) => !m.startsWith("height:")).join();
  ok(firstEsc === "keys,close", "Esc as the first key: keys, then close: " + firstEsc);
  await clear(p);
  // An empty history opens the panel too: its show says so in one line
  await host(p, { op: "show", items: [], focus: true });
  ok((await view(p)).join() === "none:Nothing copied yet" && await sel(p) === null, "an empty show: one line, nothing selected");
  await clear(p);

  // --- Live items keep the selection by id; a deleted one passes it to its place ---
  await host(p, { op: "show", items: ITEMS, focus: true });
  for (let k = 0; k < 4; k++) await p.keyboard.press("ArrowDown");
  ok(await sel(p) === "23", "the Japanese row selected");
  await host(p, { op: "thumb", id: "22", url: png.photo });
  await host(p, { op: "items", items: [ITEMS[0], ITEMS[1], { id: "40", kind: "text", pinned: false, text: "Новая копия" }, ...ITEMS.slice(2)] });
  ok(await sel(p) === "23" && (await view(p))[3] === "40", "a new copy arrives at the top; the selection stays on its copy");
  ok(!!(await p.$("#c22 .tile img")), "a thumbnail stays over an items update");
  await host(p, { op: "items", items: [ITEMS[0], ITEMS[1], { id: "40", kind: "text", pinned: false, text: "Новая копия" }, ...ITEMS.slice(2).filter((x) => x.id !== "23")] });
  ok(await sel(p) === "24", "the selected copy deleted: the next one at its place is selected");
  ok((await view(p)).join() === "11,12,|,40,21,22,24,25,26,27,28", "the list without it");

  // --- Empty: one short line, Clear all off; only pinned: Clear all off ---
  await host(p, { op: "items", items: [] });
  ok((await view(p)).join() === "none:Nothing copied yet" && await p.$eval("#clear", (b) => b.disabled) && await sel(p) === null, "nothing copied: one line, Clear all off");
  await clear(p);
  await p.keyboard.press("Enter");
  await p.keyboard.press("Delete");
  ok((await posted(p)).length === 0, "Enter and Delete with nothing there post nothing");
  await host(p, { op: "items", items: ITEMS.slice(0, 2) });
  ok((await view(p)).join() === "11,12" && await p.$eval("#clear", (b) => b.disabled), "only pinned copies: no hairline, nothing to clear");

  // --- Move by the top band; hide fades out ---
  await clear(p);
  await p.mouse.move(200, 5);
  await p.mouse.down();
  await p.mouse.move(230, 45, { steps: 3 });
  await p.mouse.up();
  await until(p, () => window.__msgs.includes("move:end"), null, { what: "move:end" });
  const mv = await posted(p);
  ok(mv[0] === "move:start" && mv.at(-1) === "move:end" && mv.at(-2) === "move:30:40", "the top band moves the panel: " + mv.join());
  await host(p, { op: "hide" });
  ok(/\bout\b/.test(await p.evaluate(() => document.documentElement.className)), "hide fades it out");
  ok((await view(p)).length === 0 && (await p.inputValue("#q")) === "" && !(await p.$("#q[aria-activedescendant]")), "hide empties the rows and the search");
  await clear(p);
  await p.setViewportSize({ width: 400, height: 700 });
  await settled(p);
  ok(!(await msgs(p)).some((m) => m.startsWith("height:")), "a hidden page posts no height");

  ok((await msgs(p)).every((m) => ALLOWED.test(m)), "only ids and ops posted");
  ok(!errors.length, "no page or CSP errors: " + errors.join(" | "));
  ok(!external.length, "nothing else requested: " + external.join(" "));
  await p.close();

  if (OUT) await shot(browser, serve, (d) => { desk = d; }, png);
  await browser.close();
  console.log(`clip-panel: ${n} checks passed`);
})().catch((e) => { console.error("FAIL: " + (e.stack || e)); process.exit(1); });

// The panel over a mock desktop: Acrylic's note glass (blur 30, radius 28) behind the page, its height
// what the page asks for, the Japanese row selected
async function shot(browser, serve, setDesk, png) {
  const ctx = await browser.newContext({ viewport: { width: 560, height: 800 } });
  await ctx.route("**/*", serve);
  setDesk(`<!doctype html><meta charset="utf-8"><style>
    :root { color-scheme: dark; }
    html, body { margin: 0; width: 560px; height: 800px; overflow: hidden; background: radial-gradient(500px 400px at 85% 75%, #e9e6df 0%, #b9b6af 35%, transparent 70%), radial-gradient(700px 500px at 10% 10%, #2f5b60 0%, transparent 70%), #1f3c40; }
    .glass { position: absolute; left: 70px; top: 40px; width: 420px; height: 716px; border-radius: 28px; overflow: hidden;
      background: rgba(30, 29, 28, .7); backdrop-filter: blur(30px) saturate(110%); box-shadow: 0 16px 40px rgba(0,0,0,.3); }
    iframe { display: block; width: 100%; height: 100%; border: 0; background: transparent; }
    </style><div class="glass"><iframe src="/" title="Clipboard"></iframe></div>`);
  const p = await ctx.newPage();
  await p.addInitScript(() => { window.__msgs = []; window.ipc = { postMessage: (m) => window.__msgs.push(m) }; });
  await p.goto("http://clip.localhost/desk.html");
  const f = p.frames().find((x) => x !== p.mainFrame());
  await until(f, () => window.__msgs.includes("ready"), null, { what: "frame ready" });
  await f.evaluate((items) => window.clipHost({ op: "show", items, focus: true }), ITEMS);
  await f.evaluate(([a, b, c]) => { window.clipHost({ op: "thumb", id: "22", url: a }); window.clipHost({ op: "thumb", id: "26", url: b }); window.clipHost({ op: "thumb", id: "24", url: c }); }, [png.photo, png.shot, png.pdf]);
  const h = Math.min(716, +(await f.evaluate(() => window.__msgs)).filter((m) => m.startsWith("height:")).at(-1).slice(7));
  await p.evaluate((h) => { document.querySelector(".glass").style.height = h + "px"; }, h);
  await f.evaluate(() => document.fonts.ready);
  for (let k = 0; k < 4; k++) await f.press("#q", "ArrowDown");
  await settled(f);
  await settled(p);
  await p.screenshot({ path: path.join(OUT, "clip-panel.png"), caret: "initial" });
  await ctx.close();
}
