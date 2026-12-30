// The Notes page (settings/notes.html at http://notes.localhost/): the sticky note and the notes panel, driven
// through window.notesHost like Rust does; window.ipc is a stand-in that keeps what the page posts.
// node tests/notes.test.js [screenshot dir]
const fs = require("fs"), path = require("path");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

const DIR = path.join(__dirname, "..", "settings");
const html = fs.readFileSync(path.join(DIR, "notes.html"), "utf8");
const CSP = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; img-src 'self' data:; connect-src 'none'; base-uri 'none'; form-action 'none'; object-src 'none'";
const meta = html.match(/<meta http-equiv="Content-Security-Policy" content="([^"]*)">/);
ok(meta && meta[1] === CSP, "the CSP meta tag is the one Rust checks the page for");
ok(!/\sstyle=/.test(html) && !/<script>|<script [^>]*>[^<]/.test(html.replace(/<script src="[^"]+"><\/script>/g, "")), "no inline style or script");
ok(!/\.style\s*=|setAttribute\(\s*["']style/.test(fs.readFileSync(path.join(DIR, "notes.js"), "utf8")), "no style attributes from script");

const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { until, settled, pause, seek } = require("./lib/wait");
const OUT = process.argv[2];   // a folder for its screenshots
const MIME = { html: "text/html", js: "text/javascript", css: "text/css", woff2: "font/woff2" };
const SERVED = ["notes.html", "notes.js", "notes.css", "settings.css", "look.css", "menu.css", "menu.js", "geist-latin-wght.woff2", "geist-cyrillic-wght.woff2"];

const LIST = [
  { id: "a1", title: "Купить гречку и молоко" }, { id: "b2", title: "Dentist Fri 14:30, bring the X-rays" },
  { id: "c3", title: "見積もりを金曜日までに送る" }, { id: "d4", title: "Ideen fürs Wochenende am See" },
  { id: "e5", title: "Lista de regalos para Ana" }, { id: "f6", title: "Tickets for 12 Nov, row 7" },
];
const STICKY = [{ t: "text", text: "Ideen fürs Wochenende: Radtour um den See\n회의 자료 금요일까지 준비\nTickets for 12 Nov, row 7\nDentist Fri 14:30, bring the X-rays\nКупить гречку, молоко и бородинский хлеб\n来週の金曜日までに見積もりを送る\nLista de regalos para Ana: libro de cocina, bufanda" }];
const QUOTE = { text: "a verse form originating in French lyric poetry of the 14th century", src: "en.wikipedia.org" };

// File views as Rust sends them (never a path) and drawn thumbnails (SVG data URLs; Rust sends PNGs)
const vw = (n, name, kind, meta, extra) => ({ id: "f00000000000000" + n.toString(16), name, kind, state: "ok", meta, copy: false, ...extra });
const svgUrl = (s) => "data:image/svg+xml;base64," + Buffer.from(s).toString("base64");
const ART = {
  shot: svgUrl(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 180"><rect width="320" height="180" fill="#f4f3ef"/><rect width="320" height="20" fill="#e4e2dc"/>
    <circle cx="12" cy="10" r="3.5" fill="#cfcac0"/><circle cx="24" cy="10" r="3.5" fill="#cfcac0"/><rect y="20" width="68" height="160" fill="#ebe9e3"/>
    <rect x="12" y="36" width="42" height="6" rx="3" fill="#cfcac0"/><rect x="12" y="50" width="34" height="6" rx="3" fill="#cfcac0"/><rect x="12" y="64" width="38" height="6" rx="3" fill="#8c7c5b"/>
    <rect x="84" y="34" width="110" height="10" rx="5" fill="#2b2a28"/><rect x="84" y="52" width="70" height="6" rx="3" fill="#b9b5ab"/>
    <g fill="#0078d4"><rect x="90" y="110" width="16" height="50" rx="2"/><rect x="118" y="90" width="16" height="70" rx="2"/><rect x="146" y="120" width="16" height="40" rx="2"/><rect x="174" y="76" width="16" height="84" rx="2"/></g>
    <rect x="202" y="100" width="16" height="60" rx="2" fill="#c2b28c"/><rect x="84" y="160" width="146" height="1.5" fill="#cfcac0"/>
    <rect x="240" y="34" width="68" height="56" rx="6" fill="#fff"/><rect x="250" y="46" width="34" height="6" rx="3" fill="#b9b5ab"/><rect x="250" y="60" width="46" height="12" rx="3" fill="#2b2a28"/>
    <rect x="240" y="100" width="68" height="60" rx="6" fill="#fff"/><circle cx="274" cy="130" r="18" fill="none" stroke="#0078d4" stroke-width="8" stroke-dasharray="70 120"/></svg>`),
  trip: svgUrl(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 180" preserveAspectRatio="xMidYMid slice">
    <defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#4e5f8c"/><stop offset=".55" stop-color="#d9907a"/><stop offset="1" stop-color="#f2c48c"/></linearGradient>
    <linearGradient id="l" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#c98a72"/><stop offset="1" stop-color="#3c4560"/></linearGradient></defs>
    <rect width="320" height="180" fill="url(#s)"/><circle cx="210" cy="104" r="22" fill="#fbe3b0"/>
    <path d="M0 112 L52 74 L92 100 L140 62 L196 108 L240 84 L320 116 V180 H0Z" fill="#3e3a4f"/><path d="M0 122 L70 98 L130 120 L190 104 L260 122 L320 110 V180 H0Z" fill="#2b2a38"/>
    <rect y="128" width="320" height="52" fill="url(#l)"/></svg>`),
};
const SHOT = vw(1, "Screenshot 22 Oct 14.05", "image", "1280 × 720", { copy: true });
const TRIP = vw(2, "Велопрогулка у озера.mp4", "video", "Videos › Trips · 0:42");
const PDF = vw(3, "Invoice October.pdf", "pdf", "Documents › Taxes · 2.4 MB");
const DIRV = vw(4, "Fotos Mallorca 2026", "folder", "Pictures · 214 items");
const DOCX = vw(5, "Договор аренды.docx", "file", "Documents › Дом · 86 KB");
const XLSX = vw(6, "2026年度_第3四半期_営業報告書_最終版_修正済み.xlsx", "file", "Documents › Taxes · 1.1 MB");
const fileBlock = (v) => ({ t: "file", id: v.id });

// The note's glass (pure.rs Theme::glass, Surface::Note) as the contrast check reads it and the renders draw it.
// NOTE_GLASS mirrors pure.rs NOTE_LEVEL and NOTE_SHEEN: over white, its sheen included, the glass is never lighter than
// `level`, so the tint (#1E1D1C, Clear's black, at the theme's stock %) is raised to reach it and Liquid's sheen is held to `sheen`.
const NOTE_GLASS = { level: 0.25, sheen: 0.06 };
const THEME_GLASS = { clear: { tint: 0.2, sheen: 0, sat: 1, rgb: [0, 0, 0] }, acrylic: { tint: 0.7, sheen: 0, sat: 1.1 }, liquid: { tint: 0.35, sheen: 0.18, sat: 1.71 }, flat: { opaque: [26, 26, 25] } };
const noteGlass = (theme) => {
  const t = { rgb: [30, 29, 28], ...THEME_GLASS[theme] };
  if (t.opaque) return t;
  const sheen = Math.min(t.sheen, NOTE_GLASS.sheen);
  return { ...t, sheen, tint: Math.max(t.tint, Math.ceil(Math.min(1, (1 - NOTE_GLASS.level) / ((1 - sheen) * (1 - t.rgb[0] / 255))) * 255) / 255) };
};
// The desktops it's checked and rendered over, each with its lightest spot (the text is light: the lightest is the worst)
const DESKS = {
  dark: { light: [0x6b, 0x4a, 0x22], css: "radial-gradient(900px 600px at 12% 18%, #6b3b52 0%, transparent 60%), radial-gradient(800px 600px at 88% 12%, #25506b 0%, transparent 60%), radial-gradient(900px 700px at 70% 100%, #6b4a22 0%, transparent 60%), #17161a" },
  white: { light: [255, 255, 255], css: "linear-gradient(160deg, #ffffff 0%, #f3f4f6 60%, #e9ecef 100%)" },
  // A bright beach photo: sky, clouds, a sun's glare, sea and sand
  photo: { light: [255, 253, 247], css: "radial-gradient(180px 140px at 78% 18%, #fffdf7 0%, #fff4d6 30%, transparent 70%), radial-gradient(140px 36px at 22% 16%, rgba(255, 255, 255, .85), transparent 70%), radial-gradient(110px 28px at 46% 26%, rgba(255, 255, 255, .7), transparent 70%), linear-gradient(180deg, #a9d2f3 0%, #d7ebfa 40%, #f4efe2 54%, #6fb3d9 55%, #3f8fc0 68%, #e9d3a6 69%, #f6e6c2 100%)" },
};
// Everything the page may post: never a path (no drive, slash or backslash outside a save's JSON), file ids only
const ALLOWED = /^(ready|new|panel|close|height:\d+|select:[0-9a-z]+|(drop|paste):\d+|(open|reveal):[0-9a-f]{16}|pin:[01]|voice(Start|Stop|Cancel|Privacy)|voiceHold:[01]|voiceDevice:[\w.{}-]+|(move|resize):(start|end)|move:-?\d+:-?\d+|resize:(l|r|b|bl|br):-?\d+:-?\d+|save:\{.*\})$/s;

(async () => {
  const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
  const ctx = await browser.newContext({ viewport: { width: 300, height: 276 } });
  const errors = [], external = [];
  let desk = "";
  const serve = (route) => {
    const u = new URL(route.request().url());
    if (u.hostname === "notes.localhost") {
      const rel = u.pathname === "/" ? "notes.html" : decodeURIComponent(u.pathname.slice(1));
      if (rel === "desk.html" && desk) return route.fulfill({ contentType: "text/html", body: desk });
      if (SERVED.includes(rel)) return route.fulfill({ path: path.join(DIR, rel), contentType: MIME[rel.split(".").pop()] });
    }
    external.push(u.href);
    return route.fulfill({ status: 404, body: "" });
  };
  await ctx.route("**/*", serve);
  const open = async ({ w = 300, h = 276, clock = false, reduced = false } = {}) => {
    const p = await ctx.newPage();
    await p.setViewportSize({ width: w, height: h });
    p.__calm = reduced;   // (Settings' Reduce motion: every show carries calm, as notes.rs sends it)
    p.on("pageerror", (e) => errors.push(e.message));
    p.on("console", (m) => { if (/Content Security Policy|Refused/.test(m.text())) errors.push(m.text()); });
    if (clock) await p.clock.install();
    await p.addInitScript(() => {
      window.__msgs = []; window.__objs = []; window.ipc = { postMessage: (m) => window.__msgs.push(m) };
      // WebView2's channel for a drop: the message plus the dropped File objects (Rust reads their paths, the page never does)
      window.chrome = window.chrome || {};
      window.chrome.webview = { postMessageWithAdditionalObjects: (m, o) => { window.__msgs.push(m); window.__objs.push(o.length); } };
    });
    await p.goto("http://notes.localhost/");
    await until(p, () => window.__msgs.includes("ready"), null, { what: "ready" });
    return p;
  };
  const msgs = (p) => p.evaluate(() => window.__msgs);
  const clear = (p) => p.evaluate(() => { window.__msgs.length = 0; });
  const host = (p, op) => p.evaluate((op) => window.notesHost(op), p.__calm && op.op === "show" ? { calm: true, ...op } : op);
  const blocks = (p) => p.evaluate(() => window.__notes.serialize());
  const saves = async (p) => (await msgs(p)).filter((m) => m.startsWith("save:")).map((m) => JSON.parse(m.slice(5)));
  // The page's own save (400 ms after an edit) no longer comes, so one seen next is what the check did, however late it does it
  const holdSave = (p) => p.evaluate(() => { const set = window.setTimeout; window.setTimeout = (f, ms, ...a) => (ms === 400 ? 0 : set(f, ms, ...a)); });
  const heights = async (p) => (await msgs(p)).filter((m) => m.startsWith("height:")).map((m) => +m.slice(7));

  // --- Sticky note: show, round trip, height ---
  let p = await open();
  ok((await msgs(p))[0] === "ready", "ready posted on load");
  const ROUND = [
    { t: "text", text: "Tickets for 12 Nov, row 7\nКупить гречку и молоко\n来週の金曜日までに見積もりを送る\n下周五前发报价\n\n  two spaces  in" },
    { t: "quote", text: "a verse form\noriginating in French", src: "en.wikipedia.org" },
    { t: "text", text: "после цитаты · 引用の後" },
  ];
  await host(p, { op: "show", mode: "note", note: { id: "n1", blocks: ROUND , files: []}, list: LIST });
  ok(JSON.stringify(await blocks(p)) === JSON.stringify(ROUND), "Latin/Cyrillic/CJK blocks round-trip: " + JSON.stringify(await blocks(p)));
  const dom = await p.evaluate(() => ({ cls: document.documentElement.className, kids: [...document.getElementById("ed").children].map((c) => c.nodeName),
    q: document.querySelector("#ed blockquote").getAttribute("contenteditable"), src: document.querySelector("#ed blockquote .src").textContent,
    focus: document.activeElement.id, all: getComputedStyle(document.getElementById("all")).display, list: getComputedStyle(document.getElementById("list")).display }));
  ok(/mode-note/.test(dom.cls) && !/pre|out/.test(dom.cls), "note mode, shown: " + dom.cls);
  ok(dom.kids.join() === "DIV,DIV,DIV,DIV,DIV,DIV,BLOCKQUOTE,DIV", "lines are divs and the quote a blockquote: " + dom.kids);
  ok(dom.q === "false" && dom.src === "en.wikipedia.org", "the quote is not editable and carries its source");
  ok(dom.focus === "ed" && dom.all !== "none" && dom.list === "none", "editor focused, All notes shown, no list");
  const hs = await heights(p);
  ok(hs.length && hs.at(-1) > 276, "a long note asks for more than 276 px: " + hs);
  ok(await p.evaluate(() => { const e = document.getElementById("ed"); return e.scrollHeight > e.clientHeight && e.classList.contains("scrolled"); }), "it scrolls at the end, faded");
  ok(await p.evaluate(() => getComputedStyle(document.getElementById("ed")).maskImage !== "none"), "older lines fade when scrolled");
  await p.evaluate(() => { const e = document.getElementById("ed"); e.scrollTop = 0; e.dispatchEvent(new Event("scroll")); });
  ok(await p.evaluate(() => getComputedStyle(document.getElementById("ed")).maskImage === "none"), "no fade at the top");

  // Empty: one line, caret only, the smallest height
  await clear(p);
  await host(p, { op: "show", mode: "note", note: { id: "n2", blocks: [] , files: []}, list: LIST });
  const empty = await p.evaluate(() => ({ text: document.getElementById("ed").textContent, kids: document.getElementById("ed").children.length,
    ph: getComputedStyle(document.getElementById("ed"), "::after").content }));
  ok(empty.text === "" && empty.kids === 1 && (empty.ph === "none" || empty.ph === "normal"), "empty note: one empty line, no placeholder");
  const eh = (await heights(p)).at(-1);
  ok(eh > 40 && eh <= 64, "empty note asks for at most 64 px: " + eh);
  await p.keyboard.type("Hallo Привет 你好");
  ok((await blocks(p))[0].text === "Hallo Привет 你好", "typing writes into the note");
  await p.keyboard.press("Enter");
  await p.keyboard.type("two");
  ok(JSON.stringify(await blocks(p)) === JSON.stringify([{ t: "text", text: "Hallo Привет 你好\ntwo" }]), "Enter makes a new line: " + JSON.stringify(await blocks(p)));
  ok((await heights(p)).at(-1) > eh, "height grows with a line");

  // Paste is plain text; drops stop; formatting keys do nothing
  await p.evaluate(() => {
    const dt = new DataTransfer();
    dt.setData("text/html", "<b>bold</b><img src=x>");
    dt.setData("text/plain", "bold");
    document.getElementById("ed").dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true }));
  });
  ok(await p.evaluate(() => !document.querySelector("#ed b, #ed img") && document.getElementById("ed").textContent.endsWith("twobold")), "paste inserts plain text only");
  await p.keyboard.press("Control+b");
  await p.keyboard.type("x");
  ok(await p.evaluate(() => !document.querySelector("#ed b, #ed strong")), "no bold");
  ok(await p.evaluate(() => { const e = new Event("drop", { bubbles: true, cancelable: true }); document.getElementById("ed").dispatchEvent(e); return e.defaultPrevented; }), "drops are stopped");
  // Undo works on typed text
  await p.keyboard.press("Control+z");
  ok(!(await blocks(p))[0].text.endsWith("x"), "Ctrl+Z undoes typing");

  // Hide flushes the pending save at once and fades to .96
  await clear(p);
  await p.keyboard.type("!");
  await host(p, { op: "hide" });
  const hsv = await saves(p);
  ok(hsv.length === 1 && hsv[0].id === "n2" && hsv[0].blocks[0].text.endsWith("!"), "hide flushes the pending save");
  ok(await p.evaluate(() => document.documentElement.classList.contains("out")), "hide plays the out fade");
  await until(p, () => getComputedStyle(document.getElementById("app")).opacity === "0", null, { what: "faded out" });
  ok(await p.evaluate(() => getComputedStyle(document.getElementById("app")).transform.startsWith("matrix(0.96")), "out ends at scale .96");
  await p.waitForTimeout(450);
  ok((await saves(p)).length === 1, "no second save after the flush");
  await p.close();

  // --- Quote on show: at the end, caret on the empty line after it, saved at once, one Undo step ---
  p = await open();
  await host(p, { op: "show", mode: "note", note: { id: "q1", blocks: [{ t: "text", text: "来週の金曜日までに見積もりを送る\nLista de regalos" }] , files: []}, list: LIST, quote: QUOTE });
  const want = [{ t: "text", text: "来週の金曜日までに見積もりを送る\nLista de regalos" }, { t: "quote", ...QUOTE }, { t: "text", text: "" }];
  ok(JSON.stringify(await blocks(p)) === JSON.stringify(want), "quote appended with a line after it: " + JSON.stringify(await blocks(p)));
  const qs = await saves(p);
  ok(qs.length === 1 && JSON.stringify(qs[0]) === JSON.stringify({ id: "q1", blocks: want }), "the quote is saved at once");
  ok(await p.evaluate(() => { const s = getSelection(), ed = document.getElementById("ed"); const line = s.anchorNode.nodeType === 1 ? s.anchorNode : s.anchorNode.parentNode;
    return s.isCollapsed && line.parentNode === ed && line === ed.lastElementChild && line.previousElementSibling.nodeName === "BLOCKQUOTE"; }), "the caret is on the line after the quote");
  await p.keyboard.type("my note");
  ok((await blocks(p)).at(-1).text === "my note", "typing goes under the quote");
  await p.keyboard.press("Control+z");
  ok((await blocks(p)).at(-1).text === "", "Undo takes the typing back");
  await p.keyboard.press("Control+z");
  ok(!(await blocks(p)).some((b) => b.t === "quote"), "Undo takes the inserted quote back: " + JSON.stringify(await blocks(p)));
  // A quote on an empty note fills its first line
  await host(p, { op: "show", mode: "note", note: { id: "q2", blocks: [] , files: []}, list: LIST, quote: QUOTE });
  ok(JSON.stringify(await blocks(p)) === JSON.stringify([{ t: "quote", ...QUOTE }, { t: "text", text: "" }]), "quote on an empty note: " + JSON.stringify(await blocks(p)));
  // The quote slides up 8 px and fades in over 200 ms
  await host(p, { op: "show", mode: "note", note: { id: "q3", blocks: [{ t: "text", text: "a" }], files: [] }, list: LIST, quote: QUOTE });
  const qa = await p.evaluate(() => document.querySelector("#ed blockquote").getAnimations().map((a) => ({ d: a.effect.getTiming().duration, k: a.effect.getKeyframes().map((f) => f.transform + "/" + f.opacity) })));
  ok(qa.length === 1 && qa[0].d === 200 && qa[0].k.join() === "translateY(8px)/0,none/1", "a dropped quote slides up 8 px and fades in over 200 ms: " + JSON.stringify(qa));
  // quote op: the note is open, typed text not saved yet; the quote goes at its end as an edit, nothing re-rendered
  await host(p, { op: "show", mode: "note", note: { id: "q4", blocks: [{ t: "text", text: "Einkauf" }], files: [] }, list: LIST });
  await settled(p);
  await clear(p);
  await p.keyboard.type(" и молоко");
  const edNode = await p.evaluateHandle(() => document.getElementById("ed"));
  const Q2 = { text: "見積もりは金曜日まで", src: "mail.example.com" };
  await host(p, { op: "quote", quote: Q2 });
  const live = [{ t: "text", text: "Einkauf и молоко" }, { t: "quote", ...Q2 }, { t: "text", text: "" }];
  ok(JSON.stringify(await blocks(p)) === JSON.stringify(live), "a quote op appends to the open note, the typing kept: " + JSON.stringify(await blocks(p)));
  ok(await p.evaluate((n) => n === document.getElementById("ed"), edNode), "no re-render");
  ok(JSON.stringify((await saves(p)).at(-1)) === JSON.stringify({ id: "q4", blocks: live }), "saved at once with the typing: " + JSON.stringify(await saves(p)));
  ok(!(await p.evaluate(() => document.documentElement.className)).match(/pre|out/), "no in animation");
  await p.keyboard.type("danach");
  ok((await blocks(p)).at(-1).text === "danach", "the caret is after the quote");
  await p.keyboard.press("Control+z");
  await p.keyboard.press("Control+z");
  ok(JSON.stringify(await blocks(p)) === JSON.stringify([{ t: "text", text: "Einkauf и молоко" }]), "one Undo step takes the quote back, the typing stays: " + JSON.stringify(await blocks(p)));
  // Into a note whose last line is empty
  await host(p, { op: "show", mode: "note", note: { id: "q5", blocks: [{ t: "text", text: "Liste\n" }], files: [] }, list: LIST });
  await host(p, { op: "quote", quote: Q2 });
  ok(JSON.stringify(await blocks(p)) === JSON.stringify([{ t: "text", text: "Liste" }, { t: "quote", ...Q2 }, { t: "text", text: "" }]), "a quote op after an empty last line: " + JSON.stringify(await blocks(p)));

  // add op (a pill's Note step into the open note): text as new lines, a quote, or rows, at the end as one Undo step, saved
  // at once, nothing re-rendered, the unsaved typing kept
  const addCase = async (id, start, add, want, what, then) => {
    await host(p, { op: "show", mode: "note", note: { id, blocks: start, files: [] }, list: LIST });
    await settled(p);
    await clear(p);
    await p.keyboard.type(" и молоко");
    const before = await blocks(p), node = await p.evaluateHandle(() => document.getElementById("ed"));
    await host(p, { op: "add", ...add });
    ok(JSON.stringify(await blocks(p)) === JSON.stringify(want), `add ${what}: ` + JSON.stringify(await blocks(p)));
    ok(await p.evaluate((x) => x === document.getElementById("ed"), node), `add ${what}: no re-render`);
    ok(JSON.stringify((await saves(p)).at(-1)) === JSON.stringify({ id, blocks: want }), `add ${what}: saved at once with the typing`);
    if (then) await then();
    await p.keyboard.press("Control+z");
    ok(JSON.stringify(await blocks(p)) === JSON.stringify(before), `add ${what}: one Undo step takes it back: ` + JSON.stringify(await blocks(p)));
  };
  await addCase("a1", [{ t: "text", text: "Einkauf" }], { text: "Résumé: 見積もり\nLista de regalos\n" },
    [{ t: "text", text: "Einkauf и молоко\nRésumé: 見積もり\nLista de regalos" }], "text after a line with text");
  await addCase("a2", [{ t: "text", text: "Einkauf" }, { t: "quote", ...Q2 }], { text: "Итог" },
    [{ t: "text", text: "Einkauf" }, { t: "quote", ...Q2 }, { t: "text", text: " и молоко\nИтог" }], "text after a quote's line");
  await addCase("a3", [{ t: "text", text: "Einkauf" }], { quote: QUOTE },
    [{ t: "text", text: "Einkauf и молоко" }, { t: "quote", ...QUOTE }, { t: "text", text: "" }], "a quote");
  await addCase("a4", [{ t: "text", text: "Einkauf" }], { files: [PDF, DIRV] },
    [{ t: "text", text: "Einkauf и молоко" }, fileBlock(PDF), fileBlock(DIRV), { t: "text", text: "" }], "rows", async () => {
      ok(await p.evaluate(() => document.querySelector("#ed .att .nm").textContent === "Invoice October.pdf"), "an added row shows its view");
      await p.keyboard.type("weiter");
      ok((await blocks(p)).at(-1).text === "weiter", "after added rows the caret is on the line under them: " + JSON.stringify(await blocks(p)));
      await p.keyboard.press("Control+z");
    });
  // an empty text line takes the addition: no blank line before it; nothing to add changes nothing
  await host(p, { op: "show", mode: "note", note: { id: "a5", blocks: [{ t: "text", text: "Liste\n" }], files: [] }, list: LIST });
  await host(p, { op: "add", text: "Brot" });
  ok(JSON.stringify(await blocks(p)) === JSON.stringify([{ t: "text", text: "Liste\nBrot" }]), "add into an empty last line: " + JSON.stringify(await blocks(p)));
  await clear(p);
  await host(p, { op: "add", text: "  \n", files: [] });
  ok((await saves(p)).length === 0 && JSON.stringify(await blocks(p)) === JSON.stringify([{ t: "text", text: "Liste\nBrot" }]), "an empty add changes nothing");
  // mode op (a Note step showing the panel over the open sticky note): as All notes, but nothing posted; no animation
  await host(p, { op: "show", mode: "note", note: { id: "m1", blocks: [{ t: "text", text: "Einkauf\nBrot" }], files: [] }, list: LIST });
  await p.keyboard.press("ArrowUp");
  await p.keyboard.press("End");
  await holdSave(p);
  await p.keyboard.type(" и мёд");
  const mCaret = () => p.evaluate(() => { const s = getSelection(); return s.anchorNode.textContent + "@" + s.anchorOffset; });
  const mBefore = await mCaret();
  await clear(p);
  await p.evaluate(() => { window.__cls = []; new MutationObserver((rs) => rs.forEach(() => window.__cls.push(document.documentElement.className))).observe(document.documentElement, { attributes: true }); });
  await host(p, { op: "mode", mode: "panel" });
  const mv = await p.evaluate(() => ({ cls: document.documentElement.className, seen: window.__cls, rows: document.querySelectorAll(".nrow").length, focus: document.activeElement.id }));
  const mm = await msgs(p);
  ok(/mode-panel/.test(mv.cls) && !/mode-note/.test(mv.cls) && !mv.seen.some((c) => /pre|out/.test(c)), "mode panel: the panel layout, no animation: " + mv.cls);
  ok(!mm.includes("panel") && mm.filter((m) => m.startsWith("save:")).length === 1, "mode panel saves the typing and posts no panel: " + mm);
  ok(mv.rows === LIST.length + 1 && mv.focus === "ed" && (await mCaret()) === mBefore && JSON.stringify(await blocks(p)) === JSON.stringify([{ t: "text", text: "Einkauf и мёд\nBrot" }]), "mode panel keeps the list, text, focus and caret");
  await clear(p);
  await host(p, { op: "mode", mode: "panel" });
  ok(!(await msgs(p)).length, "a second mode panel does nothing");
  await p.close();
  p = await open({ reduced: true });
  await host(p, { op: "show", mode: "note", note: { id: "q6", blocks: [], files: [] }, list: LIST, quote: QUOTE });
  ok(await p.evaluate(() => document.querySelector("#ed blockquote").getAnimations().every((a) => a.effect.getKeyframes().every((f) => !f.transform || f.transform === "none"))), "reduced motion: the quote only fades");
  await p.close();

  // --- Save debounce (400 ms after the last edit), on a held clock ---
  p = await open({ clock: true });
  await host(p, { op: "show", mode: "note", note: { id: "d1", blocks: [] , files: []}, list: LIST });
  await pause(p);
  await clear(p);
  await p.keyboard.type("abc");
  await p.clock.runFor(300);
  await p.keyboard.type("d");
  await p.clock.runFor(399);
  ok((await saves(p)).length === 0, "no save before 400 ms of quiet");
  await p.clock.runFor(2);
  const ds = await saves(p);
  ok(ds.length === 1 && ds[0].id === "d1" && ds[0].blocks[0].text === "abcd", "one save 400 ms after the last key: " + JSON.stringify(ds));
  await p.clock.runFor(1000);
  ok((await saves(p)).length === 1, "nothing more without edits");
  await p.clock.resume();   // the clock is the context's: later pages need running timers
  await p.close();

  // --- Typed while the page loads, before the first show (a cold start): kept, put in the note at its caret, saved ---
  p = await open({ clock: true });
  ok(await p.evaluate(() => document.activeElement.id === "ed"), "the editor has the focus before the first show");
  await p.keyboard.type("Hallo 你好");
  await p.keyboard.press("Enter");
  await p.keyboard.type("Привет");
  await p.clock.runFor(500);
  ok((await saves(p)).length === 0, "nothing saved before the note is known");
  await host(p, { op: "show", mode: "note", note: { id: "e1", blocks: [{ t: "text", text: "Einkauf" }], files: [] }, list: LIST, quote: QUOTE });
  const typedFirst = [{ t: "text", text: "Einkauf" }, { t: "quote", ...QUOTE }, { t: "text", text: "Hallo 你好\nПривет" }];
  ok(JSON.stringify(await blocks(p)) === JSON.stringify(typedFirst), "the early typing goes under the show's quote: " + JSON.stringify(await blocks(p)));
  await p.clock.runFor(401);
  ok(JSON.stringify((await saves(p)).at(-1)) === JSON.stringify({ id: "e1", blocks: typedFirst }), "the early typing is saved 400 ms later: " + JSON.stringify(await saves(p)));
  await p.keyboard.type("!");
  ok((await blocks(p)).at(-1).text === "Hallo 你好\nПривет!", "typing goes on after it");
  await p.clock.resume();
  await p.close();

  // --- Typed before the page loaded at all: the note's window held it (notes.rs), and the show brings it first ---
  p = await open({ clock: true });
  await p.keyboard.type("später");
  await host(p, { op: "show", mode: "note", note: { id: "e1", blocks: [], files: [] }, list: LIST, typed: "Held 你好\nПривет " });
  const heldFirst = [{ t: "text", text: "Held 你好\nПривет später" }];
  ok(JSON.stringify(await blocks(p)) === JSON.stringify(heldFirst), "held text, then the editor's: " + JSON.stringify(await blocks(p)));
  await p.clock.runFor(401);
  ok(JSON.stringify((await saves(p)).at(-1)) === JSON.stringify({ id: "e1", blocks: heldFirst }), "saved 400 ms later: " + JSON.stringify(await saves(p)));
  await p.clock.resume();
  await p.close();

  // --- Esc closes, never while composing ---
  p = await open();
  await host(p, { op: "show", mode: "note", note: { id: "e1", blocks: [] , files: []}, list: LIST });
  await clear(p);
  await p.evaluate(() => document.getElementById("ed").dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", isComposing: true, bubbles: true })));
  await p.evaluate(() => document.getElementById("ed").dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true })));
  await p.keyboard.press("Escape");
  ok(!(await msgs(p)).includes("close"), "Esc while composing doesn't close");
  await p.evaluate(() => document.getElementById("ed").dispatchEvent(new CompositionEvent("compositionend", { bubbles: true })));
  await p.keyboard.press("Escape");
  ok((await msgs(p)).filter((m) => m === "close").length === 1, "Esc posts close");

  // --- The All notes button: named, keyboard ring, never over the text or clipped ---
  await host(p, { op: "show", mode: "note", note: { id: "e2", blocks: [{ t: "text", text: "A first line long enough to wrap under the corner button and on\nsecond" }] , files: []}, list: LIST });
  await settled(p);
  const geo = await p.evaluate(() => {
    const b = document.getElementById("all").getBoundingClientRect(), first = document.querySelector("#ed > div");
    const r = document.createRange();
    r.selectNodeContents(first);
    const hit = [...r.getClientRects()].some((t) => t.right > b.left && t.left < b.right && t.bottom > b.top && t.top < b.bottom);
    // Inside the 28 px rounded corner (the glass's shape), focus ring (4 px out) included
    const cx = b.left + b.width / 2, cy = b.top + b.height / 2, R = 28, ax = innerWidth - R, ay = R;
    const inCorner = Math.hypot(cx - ax, cy - ay) + b.width / 2 + 4 <= R || cx < ax || cy > ay;
    return { label: document.getElementById("all").getAttribute("aria-label"), hit, inCorner, b: [b.left, b.top, b.right, b.bottom], w: innerWidth };
  });
  ok(geo.label === "All notes", "the corner button is named All notes");
  ok(!geo.hit, "the button never overlaps the first line: " + geo.b);
  ok(geo.inCorner && geo.b[0] >= 4 && geo.b[1] >= 4 && geo.b[2] <= geo.w - 4, "the button and its ring fit inside the glass: " + geo.b);
  const restColor = await p.evaluate(() => getComputedStyle(document.getElementById("all")).color);
  await p.hover("#all");
  await until(p, (c) => getComputedStyle(document.getElementById("all")).color !== c, restColor, { what: "hover brightens" });
  await settled(p);
  ok(await p.evaluate(() => { const b = document.getElementById("all"); return b.classList.contains("icon-btn") && getComputedStyle(b, "::before").opacity === "1" && getComputedStyle(b).borderRadius === "999px"; }),
    "the shared round icon button, its hover fill shown");
  await p.mouse.move(0, 0);
  await p.keyboard.press("Tab");
  const ring = await p.evaluate(() => { const b = document.getElementById("all"), s = getComputedStyle(b);
    return { focused: document.activeElement === b && b.matches(":focus-visible"), style: s.outlineStyle, width: s.outlineWidth }; });
  ok(ring.focused && ring.style === "solid" && ring.width === "2px", "Tab reaches the button with a 2 px focus ring: " + JSON.stringify(ring));
  await clear(p);
  await p.keyboard.press("Enter");
  ok((await msgs(p)).includes("panel"), "the button posts panel");
  // Rust only resizes the window for it: the page becomes the panel itself, the same note, the caret where it was, no in
  await host(p, { op: "show", mode: "note", note: { id: "b2", blocks: [{ t: "text", text: "Dentist Fri 14:30\nbring the X-rays" }] , files: []}, list: LIST });
  await settled(p);
  await p.keyboard.press("ArrowUp");
  await p.keyboard.press("End");
  await holdSave(p);
  await p.keyboard.type(" ok");
  const caret = () => p.evaluate(() => { const s = getSelection(); return s.anchorNode && document.getElementById("ed").contains(s.anchorNode) ? s.anchorNode.textContent + "@" + s.anchorOffset : "none"; });
  const before = await caret();
  await clear(p);
  await p.evaluate(() => { window.__cls = []; new MutationObserver((rs) => rs.forEach((r) => window.__cls.push(document.documentElement.className))).observe(document.documentElement, { attributes: true }); });
  await p.click("#all");
  const sw = await p.evaluate(() => ({ cls: document.documentElement.className, seen: window.__cls, rows: [...document.querySelectorAll(".nrow")].map((r) => r.dataset.id),
    cur: [...document.querySelectorAll('.nrow[aria-current="true"]')].map((r) => r.dataset.id), text: document.getElementById("ed").textContent,
    focus: document.activeElement.id, all: getComputedStyle(document.getElementById("all")).display }));
  const sm = await msgs(p);
  ok(sm.at(-1) === "panel" && sm.at(-2).startsWith("save:") && sm.at(-2).includes("Fri 14:30 ok"), "All notes saves, then posts panel: " + sm);
  ok(/mode-panel/.test(sw.cls) && !/mode-note/.test(sw.cls) && sw.all === "none", "the page switches itself to the panel: " + sw.cls);
  ok(!sw.seen.some((c) => /pre|out/.test(c)), "no in or out animation on the switch: " + sw.seen);
  ok(sw.rows.join() === "+," + LIST.map((x) => x.id).join() && sw.cur.join() === "b2", "the list it already had, the open note highlighted: " + sw.rows + " / " + sw.cur);
  ok(sw.text === "Dentist Fri 14:30 okbring the X-rays" && sw.focus === "ed", "the editor keeps its text and focus: " + sw.text);
  ok((await caret()) === before && before === "Dentist Fri 14:30 ok@20", "the caret stays where it was: " + before + " -> " + (await caret()));
  ok((await heights(p)).length === 0, "the panel posts no height");
  await p.close();

  // --- Panel: list, select, new, close ---
  p = await open({ w: 520, h: 352 });
  await host(p, { op: "show", mode: "panel", note: { id: "a1", blocks: [{ t: "text", text: "Купить гречку и молоко\nГречка 2 кг" }] , files: []}, list: LIST });
  await settled(p);
  const pan = await p.evaluate(() => ({ cls: document.documentElement.className, rows: [...document.querySelectorAll(".nrow")].map((r) => r.textContent),
    cur: [...document.querySelectorAll('.nrow[aria-current="true"]')].map((r) => r.dataset.id), all: getComputedStyle(document.getElementById("all")).display,
    x: document.getElementById("x").getAttribute("aria-label"), xr: document.getElementById("x").getBoundingClientRect().toJSON(),
    h: getComputedStyle(document.querySelector("#ed > div")).fontSize + "/" + getComputedStyle(document.querySelector("#ed > div")).fontWeight,
    list: document.getElementById("list").offsetWidth, del: !!document.querySelector("[aria-label*=elete]") }));
  ok(/mode-panel/.test(pan.cls) && pan.all === "none", "panel mode, no All notes button");
  ok(pan.rows[0] === "New note" && pan.rows.length === LIST.length + 1 && pan.rows[1] === LIST[0].title, "New note first, then the notes: " + pan.rows);
  ok(pan.cur.join() === "a1", "the open note is highlighted");
  ok(pan.list === 184, "list 184 px wide: " + pan.list);
  ok(pan.h === "16px/600", "first line 16/600: " + pan.h);
  ok(pan.x === "Close" && pan.xr.right <= 520 - 4 && pan.xr.top >= 4, "× named Close, inside the panel");
  ok(!pan.del, "no delete button");
  ok(await p.evaluate(() => { const s = getComputedStyle(document.querySelector('.nrow[data-id="b2"] span')); return s.textOverflow === "ellipsis" && s.whiteSpace === "nowrap"; }), "titles ellipse");
  ok((await heights(p)).length === 0, "the panel posts no height");
  await clear(p);
  await p.click("#ed");
  await p.keyboard.press("End");
  await p.keyboard.type(" и хлеб");
  await p.click('.nrow[data-id="c3"]');
  const sel = await msgs(p);
  ok(sel.at(-1) === "select:c3" && sel.at(-2).startsWith("save:") && sel.at(-2).includes("и хлеб"), "a row saves the open note, then posts select: " + sel);
  await host(p, { op: "note", note: { id: "c3", blocks: [{ t: "text", text: "見積もりを金曜日までに送る" }] , files: []}, list: LIST });
  ok(await p.evaluate(() => document.getElementById("ed").textContent === "見積もりを金曜日までに送る" && document.querySelector('.nrow[aria-current="true"]').dataset.id === "c3"
    && document.activeElement.id === "ed"), "note op shows that note, highlighted, focused");
  await host(p, { op: "list", list: [{ id: "c3", title: "見積もり (new title)" }, ...LIST.filter((x) => x.id !== "c3")] });
  ok(await p.evaluate(() => document.querySelectorAll(".nrow")[1].textContent === "見積もり (new title)" && document.activeElement.id === "ed"), "list op updates the rows, focus stays");
  await clear(p);
  await p.click(".nrow.add");
  ok((await msgs(p)).join() === "new", "New note posts new");
  await clear(p);
  await p.click("#x");
  ok((await msgs(p)).join() === "close", "× posts close");
  // Empty panel: only New note
  await host(p, { op: "show", mode: "panel", note: { id: "z", blocks: [] , files: []}, list: [] });
  ok(await p.evaluate(() => document.querySelectorAll(".nrow").length === 1 && document.getElementById("ed").textContent === ""), "empty panel: New note and an empty editor");
  // Rust lists the open note while it's empty (title ""): no row for it; New note is the open row, and clicking it stays
  await host(p, { op: "show", mode: "panel", note: { id: "z", blocks: [] , files: []}, list: [{ id: "z", title: "" }, ...LIST] });
  const em = await p.evaluate(() => ({ rows: [...document.querySelectorAll(".nrow")].map((r) => r.dataset.id), cur: [...document.querySelectorAll('.nrow[aria-current="true"]')].map((r) => r.dataset.id) }));
  ok(em.rows.join() === "+," + LIST.map((x) => x.id).join() && em.cur.join() === "+", "an empty open note has no row; New note is highlighted: " + em.rows + " / " + em.cur);
  await clear(p);
  await p.click(".nrow.add");
  ok(!(await msgs(p)).includes("new") && (await p.evaluate(() => document.activeElement.id)) === "ed", "New note on the open empty note just focuses the editor");
  await host(p, { op: "list", list: [{ id: "z", title: "Hallo" }, ...LIST] });
  ok(await p.evaluate(() => [...document.querySelectorAll('.nrow[aria-current="true"]')].map((r) => r.dataset.id).join() === "z"), "once it has a title, its own row is the open one");
  await p.close();
  // A new note at the top: the rows slide down (--spring-flat, 430 ms), it fades in; reduced motion: the fade only
  const slide = async (reduced) => {
    const q = await open({ w: 520, h: 352, reduced });
    await host(q, { op: "show", mode: "panel", note: { id: "a1", blocks: [{ t: "text", text: LIST[0].title }], files: [] }, list: LIST });
    await settled(q);
    await host(q, { op: "list", list: [{ id: "n9", title: "Neue Notiz" }, ...LIST] });
    const an = await q.evaluate(() => [...document.querySelectorAll(".nrow")].map((r) => r.getAnimations().map((a) => ({ id: r.dataset.id, d: a.effect.getTiming().duration,
      k: a.effect.getKeyframes().map((f) => f.transform || "o" + f.opacity).join() }))).flat());
    await q.close();
    return an;
  };
  const sl = await slide(false);
  ok(sl.filter((a) => a.k === "translateY(-38px),none" && a.d === 430).length === LIST.length && sl.some((a) => a.id === "n9" && a.k === "o0,o1" && a.d === 200) && !sl.some((a) => a.id === "+"),
    "a new note: the rows below slide down one row, it fades in: " + JSON.stringify(sl));
  ok((await slide(true)).every((a) => a.k === "o0,o1"), "reduced motion: no slide");

  // --- Panel: moved by the band along its top edge, sized by the edge grips, the pin; none of them in the sticky note ---
  p = await open({ w: 520, h: 352 });
  await host(p, { op: "show", mode: "panel", pinned: false, note: { id: "a1", blocks: [{ t: "text", text: "Купить гречку и молоко\nГречка 2 кг" }], files: [] }, list: LIST });
  await settled(p);
  const frame = (q) => q.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
  const chromeOf = (q) => q.evaluate(() => {
    const box = (el) => el.getBoundingClientRect().toJSON(), d = document.getElementById("drag"), grips = [...document.querySelectorAll(".grip")];
    const parts = [d, ...grips].filter((el) => getComputedStyle(el).display !== "none").map(box);
    // Every row, button and line of text: its centre hits it, and no band or grip box overlaps it
    const kept = [...document.querySelectorAll(".nrow, #x, #pin, #ed > *")].filter((el) => el.offsetWidth).map((el) => {
      const b = box(el), hit = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2);
      return { id: el.id || el.className || el.nodeName, hit: !!hit && (hit === el || el.contains(hit)), over: parts.some((g) => g.left < b.right && g.right > b.left && g.top < b.bottom && g.bottom > b.top) };
    });
    return { band: box(d), shown: [d, ...grips].map((el) => (el.dataset.edge || "drag") + ":" + getComputedStyle(el).display), cursor: getComputedStyle(d).cursor,
      topHit: document.elementFromPoint(300, 4) === d, kept, pin: getComputedStyle(document.getElementById("pin")).display };
  });
  const ch = await chromeOf(p);
  ok(ch.shown.every((s) => !s.endsWith(":none")) && ch.pin !== "none", "panel: the band, the five grips and the pin show: " + ch.shown);
  ok(ch.band.top === 0 && ch.band.left === 0 && ch.band.width === 520 && ch.band.height === 12 && ch.cursor === "move" && ch.topHit, "panel: a 12 px move band along the top edge: " + JSON.stringify(ch.band));
  ok(ch.kept.length > LIST.length + 3 && ch.kept.every((k) => k.hit && !k.over), "panel: no row, button or line is under the band or a grip: " + JSON.stringify(ch.kept.filter((k) => !k.hit || k.over)));
  // Move: start, cumulative screen deltas since the press (one per frame), end; the editor keeps focus
  await p.click("#ed");
  await clear(p);
  await p.mouse.move(300, 6);
  await p.mouse.down();
  for (const [x, y] of [[310, 9], [330, 20], [340, 1]]) { await p.mouse.move(x, y); await frame(p); }
  await p.mouse.up();
  let mvs = await msgs(p);
  ok(mvs[0] === "move:start" && mvs.at(-1) === "move:end" && mvs.at(-2) === "move:40:-5" && mvs.slice(1, -1).every((m) => /^move:-?\d+:-?\d+$/.test(m)) && mvs.includes("move:10:3"),
    "move: start, cumulative deltas, end: " + mvs);
  ok(await p.evaluate(() => document.activeElement.id === "ed"), "a move leaves the editor focused");
  // Many moves in one frame make one post, the last
  await clear(p);
  await p.evaluate(() => document.addEventListener("pointerdown", (e) => { window.__down = [e.screenX, e.screenY]; }, { capture: true, once: true }));
  await p.mouse.move(200, 4);
  await p.mouse.down();
  await p.evaluate(() => { const d = document.getElementById("drag"), [x, y] = window.__down;
    for (let k = 1; k <= 5; k++) d.dispatchEvent(new PointerEvent("pointermove", { screenX: x + k * 3, screenY: y + k, pointerId: 1, bubbles: true })); });
  await frame(p);
  mvs = await msgs(p);
  ok(mvs.join() === "move:start,move:15:5", "moves in one frame post once, the last: " + mvs);
  await p.mouse.up();
  ok((await msgs(p)).at(-1) === "move:end", "release ends the move");
  // Resize by each grip: its edges, cumulative deltas, start and end
  for (const edge of ["l", "r", "b", "bl", "br"]) {
    const g = await p.evaluate((e) => document.querySelector(`.grip[data-edge="${e}"]`).getBoundingClientRect().toJSON(), edge);
    const cx = g.left + g.width / 2, cy = g.top + g.height / 2;
    await clear(p);
    await p.mouse.move(cx, cy);
    await p.mouse.down();
    await p.mouse.move(cx - 2, cy - 1);
    await frame(p);
    await p.mouse.move(cx - 9, cy - 6);
    await frame(p);
    await p.mouse.up();
    const rs = await msgs(p);
    ok(rs[0] === "resize:start" && rs.at(-1) === "resize:end" && rs.at(-2) === `resize:${edge}:-9:-6` && rs.includes(`resize:${edge}:-2:-1`) && rs.slice(1, -1).every((m) => m.startsWith(`resize:${edge}:`)),
      `resize by the ${edge} grip: ` + rs);
  }
  ok(await p.evaluate(() => [...document.querySelectorAll(".grip")].map((g) => getComputedStyle(g).cursor).join()) === "ew-resize,ew-resize,ns-resize,nesw-resize,nwse-resize", "the grips' cursors");
  // Pin: named, pressed state and icon follow show / pin ops; a click toggles and posts; the selected look when on
  const pinState = (q) => q.evaluate(() => { const b = document.getElementById("pin"), s = getComputedStyle(b);
    return { label: b.getAttribute("aria-label"), pressed: b.getAttribute("aria-pressed"), slash: b.querySelector("path").getAttribute("d").includes("M 3 3 L 21 21"),
      bg: s.backgroundColor, rim: s.boxShadow, color: s.color, t3: getComputedStyle(document.documentElement).getPropertyValue("--t3").trim(), w: b.offsetWidth, xw: document.getElementById("x").offsetWidth }; });
  let pst = await pinState(p);
  ok(pst.label === "Pin" && pst.pressed === "false" && pst.slash && pst.w === pst.xw, "pin off: named Pin, not pressed, the pin-slash icon, x's size: " + JSON.stringify(pst));
  ok(pst.bg === "rgba(0, 0, 0, 0)" && pst.color === "rgb(163, 162, 154)", "pin off: muted, no fill: " + pst.bg + " " + pst.color);
  await clear(p);
  await p.click("#pin");
  await settled(p);
  pst = await pinState(p);
  ok((await msgs(p)).join() === "pin:1" && pst.pressed === "true" && !pst.slash, "a click pins: pin:1, pressed, the pin icon");
  ok(pst.bg === "rgba(255, 255, 255, 0.1)" && /inset/.test(pst.rim) && pst.color !== "rgb(163, 162, 154)", "pin on: --sel fill and a rim: " + pst.bg + " / " + pst.rim);
  await p.mouse.move(0, 200);
  await clear(p);
  await p.click("#pin");
  ok((await msgs(p)).join() === "pin:0" && (await pinState(p)).pressed === "false", "a second click unpins: pin:0");
  await clear(p);
  await host(p, { op: "pin", pinned: true });
  ok((await pinState(p)).pressed === "true" && (await msgs(p)).length === 0, "the pin op sets it, nothing posted");
  await host(p, { op: "pin", pinned: false });
  ok((await pinState(p)).pressed === "false", "the pin op clears it");
  await host(p, { op: "show", mode: "panel", pinned: true, note: { id: "a1", blocks: [], files: [] }, list: LIST });
  ok((await pinState(p)).pressed === "true", "show's pinned sets it");
  await host(p, { op: "show", mode: "panel", note: { id: "a1", blocks: [], files: [] }, list: LIST });
  ok((await pinState(p)).pressed === "false", "a show without pinned: off");
  // Keyboard: Tab from the editor reaches the pin with the focus ring; Enter toggles it
  await p.click("#ed");
  await p.keyboard.press("Tab");
  const pr = await p.evaluate(() => { const b = document.getElementById("pin"), s = getComputedStyle(b); return { f: document.activeElement === b && b.matches(":focus-visible"), o: s.outlineStyle + " " + s.outlineWidth }; });
  ok(pr.f && pr.o === "solid 2px", "Tab reaches the pin with a 2 px focus ring: " + JSON.stringify(pr));
  await clear(p);
  await p.keyboard.press("Enter");
  ok((await msgs(p)).join() === "pin:1", "Enter on the pin posts pin:1");
  await p.close();
  // The sticky note: no band, grips or pin; its top edge is the editor's
  p = await open();
  await host(p, { op: "show", mode: "note", pinned: true, note: { id: "s1", blocks: [{ t: "text", text: "Tickets for 12 Nov" }], files: [] }, list: LIST });
  await settled(p);
  const nc = await chromeOf(p);
  ok(nc.shown.every((s) => s.endsWith(":none")) && nc.pin === "none" && !nc.topHit, "sticky note: no band, grips or pin: " + nc.shown);
  await clear(p);
  await p.mouse.move(150, 4);
  await p.mouse.down();
  await p.mouse.move(170, 20);
  await p.mouse.up();
  ok(!(await msgs(p)).some((m) => /^(move|resize|pin):/.test(m)), "sticky note: a drag at the top posts no move");
  await p.close();

  // --- Height follows the width: a page left at the panel's 520 px gets the show, then Rust makes it 300 wide ---
  const WRAP = { op: "show", mode: "note", note: { id: "w1", blocks: [{ t: "text", text: "Ideen fürs Wochenende: Radtour um den See, Picknick und danach Eis\nКупить гречку, молоко и бородинский хлеб" }], files: [] }, list: LIST };
  p = await open();
  await host(p, WRAP);
  await settled(p);
  const at300 = (await heights(p)).at(-1);
  await p.close();
  p = await open({ w: 520 });
  await host(p, WRAP);
  await settled(p);
  const at520 = (await heights(p)).at(-1);
  await p.setViewportSize({ width: 300, height: 276 });
  await until(p, (h) => window.__msgs.filter((m) => m.startsWith("height:")).at(-1) === "height:" + h, at300, { what: "height at 300" });
  ok(at520 < at300, "a width change from 520 to 300 posts the taller height: " + at520 + " -> " + at300);
  await p.close();

  // --- Kept in view: a reader at the bottom stays there when the glass shrinks or rows come in (attach scrolls nothing) ---
  const TALL = [{ t: "text", text: Array.from({ length: 12 }, (_, i) => "Zeile " + (i + 1)).join("\n") }];
  p = await open();
  await host(p, { op: "show", mode: "note", note: { id: "k1", blocks: TALL, files: [] }, list: LIST });
  await settled(p);
  const caretShown = () => p.evaluate(() => { const s = getSelection(); let n = s.anchorNode; const ed = document.getElementById("ed");
    while (n && n.parentNode !== ed) n = n.parentNode; const b = n.getBoundingClientRect(), e = ed.getBoundingClientRect(); return b.bottom <= e.bottom - 19.5 && b.top >= e.top; });
  await p.setViewportSize({ width: 300, height: 200 });
  await settled(p);
  ok(await caretShown(), "the glass shrinking keeps the caret line in view");
  await clear(p);
  await p.evaluate(() => document.getElementById("ed").dispatchEvent(new ClipboardEvent("paste", { clipboardData: new DataTransfer(), bubbles: true, cancelable: true })));
  await host(p, { op: "attach", token: (await msgs(p))[0].slice(6), files: [PDF, DOCX, DIRV] });
  await settled(p);
  ok((await blocks(p)).filter((b) => b.t === "file").length === 3 && await caretShown(), "after an attach at the end the caret line is in view");

  // --- The faded top (N66): a row there can't be clicked or show its button under the corner; a click brings it into view ---
  await host(p, { op: "show", mode: "note", note: { id: "k2", blocks: [...TALL, fileBlock(PDF), fileBlock(DOCX), ...TALL], files: [PDF, DOCX] }, list: LIST });
  await settled(p);
  await p.evaluate((id) => { const e = document.getElementById("ed"), r = document.querySelector(`.att[data-id="${id}"]`); e.scrollTop += r.getBoundingClientRect().top - e.getBoundingClientRect().top - 10; e.dispatchEvent(new Event("scroll")); }, DOCX.id);
  await settled(p);
  const band = await p.evaluate((id) => { const r = document.querySelector(`.att[data-id="${id}"]`), b = r.getBoundingClientRect(), rv = r.querySelector(".rv").getBoundingClientRect();
    const hit = document.elementFromPoint(rv.left + rv.width / 2, rv.top + rv.height / 2), mid = document.elementFromPoint(b.left + 40, b.top + 8);
    return { top: b.top, rv: hit === r.querySelector(".rv") || r.contains(hit), mid: r.contains(mid), all: document.elementFromPoint(innerWidth - 22, 31).closest("#all") !== null }; }, DOCX.id);
  ok(!band.rv && !band.mid && band.all, "in the faded top a row takes no clicks and its Show in folder isn't under the corner; All notes still does: " + JSON.stringify(band));
  await clear(p);
  // (the scroll is smooth unless motion is reduced, so wait for its scrollend; none within 2 s: it didn't scroll)
  await p.evaluate(() => { window.__scrolled = new Promise((ok) => { document.getElementById("ed").addEventListener("scrollend", ok, { once: true }); setTimeout(ok, 2000); }); });
  await p.mouse.click(60, band.top + 8);
  await p.evaluate(() => window.__scrolled);
  await settled(p);
  const brought = await p.evaluate((id) => document.querySelector(`.att[data-id="${id}"]`).getBoundingClientRect().top - document.getElementById("ed").getBoundingClientRect().top, DOCX.id);
  ok(!(await msgs(p)).some((m) => m.startsWith("open:")) && brought >= 59, "a click there opens nothing and brings the row into full view: " + brought + " " + (await msgs(p)));
  const st = await p.evaluate(() => document.getElementById("ed").scrollTop);
  await p.mouse.move(60, 20);
  await p.mouse.wheel(0, 60);
  await until(p, (s) => document.getElementById("ed").scrollTop !== s, st, { what: "wheel scrolls over the faded top" });
  await p.close();

  // --- Motion: in from .96; reduced motion fades without scaling ---
  p = await open();
  await host(p, { op: "show", mode: "note", note: { id: "m", blocks: [] , files: []}, list: [] });
  await host(p, { op: "hide" });
  await until(p, () => getComputedStyle(document.getElementById("app")).opacity === "0", null, { what: "hidden" });
  await p.evaluate(() => { window.__t = []; new MutationObserver((rs) => rs.forEach((r) => window.__t.push(r.oldValue))).observe(document.documentElement, { attributes: true, attributeOldValue: true }); });
  await host(p, { op: "show", mode: "note", note: { id: "m", blocks: [] , files: []}, list: [] });
  ok((await p.evaluate(() => window.__t)).some((c) => /pre/.test(c)), "show starts from the in state");
  ok(await p.evaluate(() => document.getAnimations().some((a) => a.transitionProperty === "transform")), "in scales");
  await p.close();

  // Out never trails the native glass (notes.rs close: OUT_MS 200 on comp.rs Comp::ease, cubic-bezier(.16, 1, .3, 1)),
  // which starts a hop (HOP) before "hide" lands: the panel's New note row, filled while the open note is empty, is at or
  // under the glass's opacity from 40 ms on and gone with nothing animating by OUT_MS. Sampled by seeking the paused fade.
  {
    const OUT_MS = 200, HOP = 16;
    const bezier = (x1, y1, x2, y2) => (x) => {
      let lo = 0, hi = 1;
      for (let i = 0; i < 50; i++) { const t = (lo + hi) / 2, bx = 3 * x1 * t * (1 - t) ** 2 + 3 * x2 * t * t * (1 - t) + t ** 3; if (bx < x) lo = t; else hi = t; }
      return 3 * y1 * lo * (1 - lo) ** 2 + 3 * y2 * lo * lo * (1 - lo) + lo ** 3;
    };
    const glass = (t) => 1 - bezier(.16, 1, .3, 1)(Math.min(1, t / OUT_MS));
    p = await open({ w: 520, h: 352 });
    await host(p, { op: "show", mode: "panel", note: { id: "e", blocks: [], files: [] }, list: [...LIST, { id: "e", title: "" }] });
    await settled(p);
    ok(await p.evaluate(() => document.querySelector(".nrow.add").getAttribute("aria-current") === "true"), "out: New note stands for the empty open note");
    await host(p, { op: "hide" });
    const run = await p.evaluate((ts) => {
      const anims = document.getAnimations();
      anims.forEach((a) => a.pause());
      const seen = (el) => { let o = 1; for (; el; el = el.parentElement) o *= +getComputedStyle(el).opacity; return o; };
      const row = document.querySelector(".nrow.add"), app = document.getElementById("app");
      const at = ts.map((t) => { anims.forEach((a) => { a.currentTime = t; }); return { t, row: seen(row), app: seen(app) }; });
      return { at, ends: anims.map((a) => (a.transitionProperty || "waapi") + "@" + (a.effect.target.id || a.effect.target.className) + ":" + a.effect.getComputedTiming().endTime) };
    }, [0, 10, 20, 40, 60, 80, 100, 120, 140, 160, 184]);
    for (const s of run.at.filter((s) => s.t + HOP >= 40)) ok(s.row <= glass(s.t + HOP) + 0.02 && s.app <= glass(s.t + HOP) + 0.02, "out: the page is at or under the glass " + (s.t + HOP) + " ms in: " + JSON.stringify(s) + " glass " + glass(s.t + HOP).toFixed(3));
    ok(run.at.at(-1).row === 0 && run.at.at(-1).app === 0, "out: New note and the page are gone by OUT_MS: " + JSON.stringify(run.at.at(-1)));
    ok(run.ends.every((e) => +e.split(":").pop() + HOP <= OUT_MS), "out: nothing on the page animates past the glass: " + run.ends.join(" "));
    await p.close();
  }
  p = await open({ reduced: true });
  await host(p, { op: "show", mode: "note", note: { id: "m", blocks: [] , files: []}, list: [] });
  ok(await p.evaluate(() => !document.getAnimations().some((a) => a.transitionProperty === "transform")), "reduced motion: no scale in");
  await host(p, { op: "hide" });
  ok(await p.evaluate(() => getComputedStyle(document.getElementById("app")).transform === "none"), "reduced motion: no scale out");
  await p.close();
  // Settings' Reduce motion (the show's calm: html.calm), and a calm op switches it live
  p = await open();
  await host(p, { op: "show", mode: "note", note: { id: "m", blocks: [], files: [] }, list: [], calm: true });
  ok(await p.evaluate(() => document.documentElement.classList.contains("calm") && !document.getAnimations().some((a) => a.transitionProperty === "transform")), "calm: no scale in");
  await host(p, { op: "hide" });
  ok(await p.evaluate(() => getComputedStyle(document.getElementById("app")).transform === "none"), "calm: no scale out");
  await host(p, { op: "calm", calm: false });
  await host(p, { op: "show", mode: "note", note: { id: "m", blocks: [], files: [] }, list: [] });
  ok(await p.evaluate(() => !document.documentElement.classList.contains("calm") && document.getAnimations().some((a) => a.transitionProperty === "transform")), "calm off (a show without it): in scales again");
  await host(p, { op: "calm", calm: true });
  ok(await p.evaluate(() => document.documentElement.classList.contains("calm")), "the calm op sets it on an open note");
  await p.close();

  // --- Files: non-editable rows, {t:"file",id} blocks, views from Rust (never a path) ---
  const allowed = async (p, what) => {
    const all = await msgs(p), bad = all.filter((m) => !ALLOWED.test(m));
    ok(!bad.length, what + ": every message has an allowed format: " + bad.join(" | "));
    for (const s of all.filter((m) => m.startsWith("save:"))) {
      const fb = JSON.parse(s.slice(5)).blocks.filter((b) => b.t === "file");
      ok(fb.every((b) => Object.keys(b).join() === "t,id" && /^[0-9a-f]{16}$/.test(b.id)), what + ": a saved file block is only {t, id}: " + JSON.stringify(fb));
    }
  };

  const rowsInfo = (p) => p.evaluate(() => [...document.querySelectorAll("#ed .att")].map((r) => ({ id: r.dataset.id, ce: r.getAttribute("contenteditable"),
    name: r.querySelector(".nm").textContent, hd: r.querySelector(".hd").textContent, tl: r.querySelector(".tl").textContent, mt: r.querySelector(".mt").textContent,
    title: r.querySelector(".op").title, label: r.querySelector(".op").getAttribute("aria-label"), rv: !!r.querySelector(".rv"), off: r.classList.contains("off"),
    img: (r.querySelector(".th img") || {}).src || "", play: !!r.querySelector(".play"), glyph: !!r.querySelector(".th svg.ic") })));
  p = await open();
  const FILES = [{ t: "text", text: "Steuer 2025: alles bis Freitag" }, fileBlock(SHOT), fileBlock(DOCX), { t: "text", text: "между · 間に" }, fileBlock(XLSX), fileBlock(DIRV)];
  await host(p, { op: "show", mode: "note", note: { id: "t1", blocks: FILES, files: [SHOT, DOCX, XLSX, DIRV] }, list: LIST });
  ok(JSON.stringify(await blocks(p)) === JSON.stringify([...FILES, { t: "text", text: "" }]), "file blocks round-trip (Latin, Cyrillic, CJK names): " + JSON.stringify(await blocks(p)));
  let ri = await rowsInfo(p);
  ok(ri.length === 4 && ri.every((r) => r.ce === "false") && ri.map((r) => r.id).join() === [SHOT, DOCX, XLSX, DIRV].map((v) => v.id).join(), "one non-editable row per file block");
  ok(ri[1].hd === "Договор " && ri[1].tl === "аренды.docx" && ri[2].tl === "修正済み.xlsx" && ri[3].tl === "" && ri[3].hd === DIRV.name && ri[0].tl === "",
    "the name is split so its end stays (the stem's last word up to 8, else its last 4, and the extension; a folder's whole): " + JSON.stringify(ri.map((r) => [r.hd, r.tl])));
  ok(ri.every((r, i) => r.title === [SHOT, DOCX, XLSX, DIRV][i].name), "the tooltip is the full name");
  ok(ri[2].label === XLSX.name + ", " + XLSX.meta && ri[2].mt === XLSX.meta, "the row is named by its file and quiet line");
  ok(!ri[0].rv && ri.slice(1).every((r) => r.rv), "Show in folder only for shortcuts, not for a copy");
  ok(ri.every((r) => r.glyph && !r.img), "until a thumbnail comes, the kind's glyph");
  await settled(p);
  // The long name: one line, the head ellipsed, the extension in view; the quiet line one line too
  const nm = await p.evaluate((id) => { const r = document.querySelector(`.att[data-id="${id}"]`), hd = r.querySelector(".hd"), tl = r.querySelector(".tl").getBoundingClientRect(),
    nm = r.querySelector(".nm").getBoundingClientRect(), s = getComputedStyle(hd);
    return { cut: hd.textContent.endsWith("…") && hd.scrollWidth <= hd.clientWidth, ell: s.textOverflow, tlIn: tl.right <= nm.right + 0.5 && tl.width > 20, h: Math.round(nm.height), row: Math.round(r.getBoundingClientRect().height) }; }, XLSX.id);
  ok(nm.cut && nm.ell === "ellipsis" && nm.tlIn && nm.h === 18 && nm.row === 48, "a long CJK name ellipses its head on one line, the extension stays: " + JSON.stringify(nm));
  // Sticky note height counts the rows
  const fh = (await heights(p)).at(-1);
  ok(fh > 4 * 48 + 2 * 22, "the sticky note's height includes the rows: " + fh);
  // files: state and meta updated in place; thumb: the picture, video with a play mark
  const node = await p.evaluateHandle((id) => document.querySelector(`.att[data-id="${id}"]`), DOCX.id);
  await host(p, { op: "files", files: [{ ...DOCX, meta: "Documents › Дом · 87 KB" }, { ...XLSX, state: "missing" }, { ...DIRV, state: "offline" }] });
  ri = await rowsInfo(p);
  ok(await p.evaluate(([n, id]) => n === document.querySelector(`.att[data-id="${id}"]`), [node, DOCX.id]) && ri[1].mt === "Documents › Дом · 87 KB", "files updates a row in place");
  ok(ri[2].off && ri[2].mt === "Not found" && !ri[2].rv && ri[2].glyph && ri[2].title === XLSX.name, "missing: Not found, the name stays");
  ok(ri[3].off && ri[3].mt === "Drive not connected" && ri[3].glyph, "offline: Drive not connected");
  // The state in a quiet red from the --danger token (80 %); a changed token changes it; the glyph stays grey
  const red = await p.evaluate((id) => { const r = document.querySelector(`.att[data-id="${id}"]`), mt = r.querySelector(".mt"), c0 = getComputedStyle(mt).color;
    r.style.setProperty("--danger", "#00ff00"); const c1 = getComputedStyle(mt).color; r.style.removeProperty("--danger"); return [c0, c1, getComputedStyle(r.querySelector(".th")).color]; }, XLSX.id);
  ok(/^color\(srgb 0\.949\d* 0\.6 0\.55\d* \/ 0\.8\)$/.test(red[0]) && red[1] === "color(srgb 0 1 0 / 0.8)" && red[2] === "rgb(163, 162, 154)", "broken: the state in --danger at 80 %, the glyph stays grey: " + red);
  const offc = await p.evaluate((id) => { const r = document.querySelector(`.att[data-id="${id}"]`); return [getComputedStyle(r.querySelector(".nm")).color, getComputedStyle(r.querySelector(".th")).color, getComputedStyle(r).backgroundColor]; }, XLSX.id);
  ok(offc[0] === "rgb(194, 192, 182)" && offc[1] === "rgb(163, 162, 154)" && offc[2] === "rgba(255, 255, 255, 0.05)", "broken: name #c2c0b6, glyph the page's --t3 #a3a29a, the fill --s1 like any row: " + offc);
  await host(p, { op: "show", mode: "note", note: { id: "t2", blocks: [fileBlock(SHOT), fileBlock(TRIP), fileBlock(PDF)], files: [SHOT, TRIP, PDF] }, list: LIST });
  await host(p, { op: "thumb", id: SHOT.id, url: ART.shot });
  await host(p, { op: "thumb", id: TRIP.id, url: ART.trip });
  await host(p, { op: "thumb", id: PDF.id, url: "file:///C:/x.png" });
  ri = await rowsInfo(p);
  ok(ri[0].img.startsWith("data:image/svg") && !ri[0].play && ri[1].img && ri[1].play && !ri[2].img, "thumb sets the picture (video with a play mark); only data:image URLs");
  await host(p, { op: "files", files: [{ ...TRIP, meta: "Videos › Trips · 0:43" }] });
  ok((await rowsInfo(p))[1].img && (await rowsInfo(p))[1].mt.endsWith("0:43"), "a files update keeps the thumbnail");
  // A first row keeps clear of the All notes button (N66)
  await settled(p);
  const clear1 = await p.evaluate(() => { const a = document.getElementById("all").getBoundingClientRect(), r = document.querySelector(".att").getBoundingClientRect();
    return { ok: !(r.right > a.left - 4 && r.left < a.right && r.bottom > a.top && r.top < a.bottom + 4), a: [a.left, a.top, a.right, a.bottom], r: [r.left, r.top, r.right, r.bottom] }; });
  ok(clear1.ok, "a first row keeps clear of All notes: " + JSON.stringify(clear1));
  // All notes never overlaps a row, quote or text line, at any scroll position (its gutter, N66); no fade unscrolled
  const LONGTXT = { t: "text", text: Array.from({ length: 14 }, (_, i) => `Zeile ${i + 1}: Купить гречку, молоко · 来週の金曜日までに見積もりを送る`).join("\n") };
  const STARTS = { row: [fileBlock(SHOT), fileBlock(TRIP), fileBlock(PDF), fileBlock(DIRV), { t: "text", text: "Steuer 2025" }],
    quote: [{ t: "quote", text: QUOTE.text + " " + QUOTE.text, src: QUOTE.src }, fileBlock(PDF), LONGTXT], text: [LONGTXT, fileBlock(DOCX)] };
  for (const [kind, bl] of Object.entries(STARTS)) {
    await host(p, { op: "show", mode: "note", note: { id: "g" + kind, blocks: bl, files: [SHOT, TRIP, PDF, DIRV, DOCX] }, list: LIST });
    await settled(p);
    for (const f of [0, 0.15, 0.3, 0.5, 0.75, 1]) {
      const g = await p.evaluate((f) => {
        const e = document.getElementById("ed");
        e.scrollTop = f * (e.scrollHeight - e.clientHeight);
        e.dispatchEvent(new Event("scroll"));
        const a = document.getElementById("all").getBoundingClientRect(), rects = [];
        for (const k of e.children) {
          if (k.nodeName === "DIV" && !k.classList.contains("att")) { const r = document.createRange(); r.selectNodeContents(k); rects.push(...r.getClientRects(), k.getBoundingClientRect()); }
          else rects.push(k.getBoundingClientRect());
        }
        const hit = rects.find((t) => t.width && t.right > a.left && t.left < a.right && t.bottom > a.top && t.top < a.bottom);
        return { top: e.scrollTop, hit: hit ? [hit.left, hit.top, hit.right, hit.bottom] : null, n: rects.length, faded: e.classList.contains("scrolled"), mask: getComputedStyle(e).maskImage };
      }, f);
      ok(!g.hit && g.n > 2, `All notes overlaps nothing (${kind} first, scrolled ${f}): ` + JSON.stringify(g));
      if (f === 0) ok(g.top === 0 && !g.faded && g.mask === "none", `unscrolled, no fade over the button's row (${kind} first)`);
    }
  }
  // A name split on a space keeps it: the shown text is the full name
  const SPLIT = vw(12, "Boarding pass PMI.pdf", "pdf", "Downloads · 312 KB");
  await host(p, { op: "show", mode: "note", note: { id: "t2", blocks: [fileBlock(SPLIT)], files: [SPLIT] }, list: LIST });
  const shown = await p.evaluate(() => { const r = document.querySelector(".att"); return [r.querySelector(".tl").textContent, r.querySelector(".nm").innerText.replace(/\n/g, "")]; });   // flex items read as lines; a collapsed space would be missing
  ok(shown[0] === "PMI.pdf" && shown[1] === SPLIT.name, "a space at the split stays: " + JSON.stringify(shown));
  // Elided names (Latin, Cyrillic, CJK; sticky note and panel): a prefix, "…" and a suffix of the full name, no space next
  // to the ellipsis, the head's box exactly its text (CSS's own ellipsis left the rest of the box as a gap), extension kept
  const LONG = [vw(13, "Quarterly planning notes for the whole team final version.docx", "file", "Documents · 1 MB"), vw(14, "Велопрогулка вокруг большого озера летом.mp4", "video", "Videos · 0:42"),
    XLSX, vw(15, "第三四半期営業報告書最終版修正済み資料.pdf", "pdf", "Documents · 2 MB"), TRIP];
  for (const [mode, w, h] of [["note", 300, 276], ["panel", 520, 352]]) {
    const q = await open({ w, h });
    await host(q, { op: "show", mode, note: { id: "el", blocks: [{ t: "text", text: "x" }, ...LONG.map(fileBlock)], files: LONG }, list: LIST });
    await q.evaluate(() => document.fonts.ready);
    await settled(q);
    const el = await q.evaluate(() => [...document.querySelectorAll(".att")].map((r) => { const hd = r.querySelector(".hd"), tl = r.querySelector(".tl"), rg = document.createRange();
      rg.selectNodeContents(hd);
      const hb = hd.getBoundingClientRect(), tb = tl.getBoundingClientRect(), nb = r.querySelector(".nm").getBoundingClientRect();
      return { shown: r.querySelector(".nm").innerText.replace(/\n/g, ""), gap: tb.left - hb.right, slack: hb.width - rg.getBoundingClientRect().width, tlIn: tb.right <= nb.right + 0.5 }; }));
    LONG.forEach((v, i) => {
      const e = el[i], [pre, post] = e.shown.split("…"), ext = v.name.slice(v.name.lastIndexOf("."));
      const whole = mode === "panel" && v === TRIP;   // fits in the panel: shown whole, its spaces too
      ok(whole ? e.shown === v.name : e.shown.split("…").length === 2 && pre && v.name.startsWith(pre) && v.name.endsWith(post) && post.endsWith(ext) && pre.length + post.length < v.name.length,
        mode + ": " + (whole ? "a name that fits is shown whole: " : "an elided name is a prefix, … and a suffix, extension kept: ") + JSON.stringify(e));
      ok(!/\s…|…\s/.test(e.shown) && Math.abs(e.gap) < 0.5 && Math.abs(e.slack) < 0.5 && e.tlIn, mode + ": no space or gap next to the ellipsis: " + JSON.stringify(e));
    });
    ok(el[1].shown.endsWith("летом.mp4") && el[3].shown.endsWith("済み資料.pdf") && el[4].shown.endsWith("озера.mp4"), mode + ": the tail is the last word up to 8 characters, else the last 4 (CJK): " + el.map((e) => e.shown).join(" | "));
    // The preview's wider box shows more of the head (watched for size)
    if (mode === "panel") {
      const before = el[0].shown;
      await q.evaluate(() => document.querySelector(".att").classList.add("big"));
      await settled(q);
      const after = await q.evaluate(() => document.querySelector(".att .nm").innerText.replace(/\n/g, ""));
      ok(after.length > before.length && !/\s…|…\s/.test(after), "a wider box re-elides the name: " + after);
    }
    await q.close();
  }

  // Click and Enter open; Show in folder reveals only, has a name, a focus ring and room of its own (N66)
  await host(p, { op: "show", mode: "note", note: { id: "t3", blocks: [{ t: "text", text: "Купить гречку" }, fileBlock(DOCX), fileBlock(XLSX), fileBlock(SHOT)], files: [DOCX, XLSX, SHOT] }, list: LIST });
  await settled(p);
  await clear(p);
  await p.click(`.att[data-id="${DOCX.id}"] .th`, { force: true });
  ok((await msgs(p)).join() === "open:" + DOCX.id, "a click on a row posts open: " + (await msgs(p)));
  ok(await p.evaluate(() => document.activeElement.id === "ed"), "the caret stays in the note after a click");
  await clear(p);
  await p.evaluate((id) => document.querySelector(`.att[data-id="${id}"] .op`).focus(), XLSX.id);
  await p.keyboard.press("Enter");
  ok((await msgs(p)).join() === "open:" + XLSX.id, "Enter on a focused row posts open");
  const xr = `.att[data-id="${XLSX.id}"]`;
  await settled(p);
  ok(await p.evaluate((s) => getComputedStyle(document.querySelector(s + " .rv")).opacity === "1", xr), "Show in folder shows while its row has focus");
  await p.mouse.move(0, 0);
  await p.evaluate(() => document.getElementById("ed").focus());
  await settled(p);
  ok(await p.evaluate((s) => getComputedStyle(document.querySelector(s + " .rv")).opacity === "0", xr), "Show in folder hides at rest");
  const restBox = await p.evaluate((s) => document.querySelector(s + " .tx").getBoundingClientRect().toJSON(), xr);
  await p.hover(xr + " .th", { force: true });
  await settled(p);
  const rvg = await p.evaluate((s) => { const r = document.querySelector(s), b = r.querySelector(".rv"), q = b.getBoundingClientRect(), t = r.querySelector(".tx").getBoundingClientRect(),
    w = r.getBoundingClientRect(), e = document.getElementById("ed").getBoundingClientRect();
    return { op: getComputedStyle(b).opacity, label: b.getAttribute("aria-label"), over: q.left < t.right && q.right > t.left && q.top < t.bottom && q.bottom > t.top,
      inRow: q.left >= w.left && q.right <= w.right && q.top >= w.top && q.bottom <= w.bottom, inEd: q.right + 4 <= e.right, tx: t.toJSON(), w: q.width, hov: getComputedStyle(r).boxShadow }; }, xr);
  ok(rvg.op === "1" && rvg.label === "Show in folder" && rvg.w === 24, "hover shows Show in folder, 24 px, named: " + JSON.stringify(rvg));
  ok(!rvg.over && rvg.inRow && rvg.inEd, "Show in folder never overlaps the name and isn't clipped: " + JSON.stringify(rvg));
  ok(JSON.stringify(rvg.tx) === JSON.stringify(restBox), "nothing moves when it shows");
  ok(rvg.hov !== "none", "the hovered row lightens");
  await clear(p);
  await p.click(xr + " .rv");
  ok((await msgs(p)).join() === "reveal:" + XLSX.id, "Show in folder posts reveal only, no open: " + (await msgs(p)));
  await p.evaluate((s) => document.querySelector(s + " .op").focus(), xr);
  await p.keyboard.press("Tab");
  const rvf = await p.evaluate(() => { const b = document.activeElement, s = getComputedStyle(b); return { rv: b.classList.contains("rv"), fv: b.matches(":focus-visible"), o: s.outlineStyle + " " + s.outlineWidth }; });
  ok(rvf.rv && rvf.fv && rvf.o === "solid 2px", "Tab reaches Show in folder with a 2 px focus ring: " + JSON.stringify(rvf));
  ok(await p.evaluate((id) => { const r = document.querySelector(`.att[data-id="${id}"]`); return !r.querySelector(".rv") && !!r.querySelector(".slot"); }, SHOT.id), "a copy keeps the slot, without the button");
  const opRing = await p.evaluate((id) => { const b = document.querySelector(`.att[data-id="${id}"] .op`); b.focus(); return b.matches(":focus-visible") && getComputedStyle(b).outlineWidth === "2px"; }, DOCX.id);
  ok(opRing, "a focused row shows the 2 px ring");

  // Caret around rows: Down from the line above passes the rows to the line below and back
  await host(p, { op: "show", mode: "note", note: { id: "t4", blocks: [{ t: "text", text: "above" }, fileBlock(PDF), { t: "text", text: "below" }], files: [PDF] }, list: LIST });
  const lineAt = () => p.evaluate(() => { const s = getSelection(); let n = s.anchorNode; while (n && n.parentNode !== document.getElementById("ed")) n = n.parentNode; return n ? n.textContent + "@" + s.anchorOffset : "none"; });
  await p.evaluate(() => { const r = document.createRange(), l = document.querySelector("#ed > div").firstChild; r.setStart(l, 5); getSelection().removeAllRanges(); getSelection().addRange(r); });
  await p.keyboard.press("ArrowRight");
  ok((await lineAt()) === "below@0", "Right from the end of the line above goes past the row: " + (await lineAt()));
  await p.keyboard.press("ArrowLeft");
  ok((await lineAt()) === "above@5", "Left comes back before it: " + (await lineAt()));
  await p.keyboard.press("ArrowDown");
  ok((await lineAt()).startsWith("below"), "Down passes the row: " + (await lineAt()));
  const B3 = [{ t: "text", text: "above" }, fileBlock(PDF), { t: "text", text: "below" }];
  // Backspace at the start of the line after a row removes the row, the lines stay apart; Undo brings it back
  await p.evaluate(() => { const r = document.createRange(); r.setStart(document.querySelector("#ed > div:last-child").firstChild, 0); getSelection().removeAllRanges(); getSelection().addRange(r); });
  const cspBefore = errors.length;
  await p.keyboard.press("Backspace");
  ok(JSON.stringify(await blocks(p)) === JSON.stringify([{ t: "text", text: "above\nbelow" }]) && (await lineAt()) === "below@0", "Backspace after a row removes it: " + JSON.stringify(await blocks(p)));
  await p.keyboard.press("Control+z");
  ok(JSON.stringify(await blocks(p)) === JSON.stringify(B3), "Undo brings the row back: " + JSON.stringify(await blocks(p)));
  await p.evaluate(() => { const r = document.createRange(), t = document.querySelector("#ed > div").firstChild; r.setStart(t, 5); getSelection().removeAllRanges(); getSelection().addRange(r); });
  await p.keyboard.press("Delete");
  ok(JSON.stringify(await blocks(p)) === JSON.stringify([{ t: "text", text: "above\nbelow" }]), "Delete before a row removes it: " + JSON.stringify(await blocks(p)));
  await p.keyboard.press("Control+z");
  await p.evaluate((id) => document.querySelector(`.att[data-id="${id}"] .op`).focus(), PDF.id);
  await p.keyboard.press("Backspace");
  ok(JSON.stringify(await blocks(p)) === JSON.stringify([{ t: "text", text: "above\nbelow" }]), "Backspace on a focused row removes it");
  await p.keyboard.press("Control+z");
  ok(JSON.stringify(await blocks(p)) === JSON.stringify(B3), "and Undo restores it");
  // Removing a row between two lines puts a line break in its place: Chrome stages that move in a styled span, which the CSP
  // blocks (harmless, the span is gone after); the same happens when Backspace joins two lines of text
  const staged = errors.splice(cspBefore);
  ok(staged.every((m) => /^Applying inline style violates/.test(m)), "only Chrome's staged style was refused: " + staged.join(" | "));
  await allowed(p, "rows");
  await p.close();

  // Drop: synchronous drop:<token> with the files; attach inserts at the drop point, one Undo step, saved at once
  p = await open();
  const D0 = [{ t: "text", text: "first line\nsecond line" }];
  await host(p, { op: "show", mode: "note", note: { id: "t5", blocks: D0, files: [] }, list: LIST });
  // show scales the note in from .96 for 160 ms: a point read mid-way lands a glyph early once it stands still
  await settled(p);
  await clear(p);
  const drop = (x, y, kind) => p.evaluate(([x, y, kind]) => {
    const dt = new DataTransfer();
    if (kind === "files") { dt.items.add(new File(["x"], "Invoice October.pdf")); dt.items.add(new File(["y"], "Fotos")); } else dt.setData("text/plain", "C:\\Users\\x");
    const e = new DragEvent("drop", { dataTransfer: dt, clientX: x, clientY: y, bubbles: true, cancelable: true });
    document.getElementById("ed").dispatchEvent(e);
    return e.defaultPrevented;
  }, [x, y, kind]);
  // The point: the end of "first line"
  const pt = await p.evaluate(() => { const r = document.createRange(), t = document.querySelector("#ed > div").firstChild; r.setStart(t, 9); r.setEnd(t, 10); const b = r.getBoundingClientRect(); return [b.right - 1, b.top + b.height / 2]; });
  ok(await drop(pt[0], pt[1], "text"), "a text drop is blocked");
  ok((await msgs(p)).length === 0 && JSON.stringify(await blocks(p)) === JSON.stringify(D0), "a text drop posts nothing and changes nothing");
  ok(await drop(pt[0], pt[1], "files"), "a file drop is taken");
  const dm = await msgs(p), objs = await p.evaluate(() => window.__objs);
  ok(dm.length === 1 && /^drop:\d+$/.test(dm[0]) && objs.at(-1) === 2, "a file drop posts drop:<token> with the files: " + dm + " / " + objs);
  // The caret moves somewhere else before Rust answers: the rows still land at the drop point
  await p.evaluate(() => { const r = document.createRange(); r.setStart(document.querySelector("#ed > div:last-child").firstChild, 3); getSelection().removeAllRanges(); getSelection().addRange(r); });
  await host(p, { op: "attach", token: dm[0].slice(5), files: [PDF, DIRV] });   // a string token, as Rust sends it
  const DA = [{ t: "text", text: "first line" }, fileBlock(PDF), fileBlock(DIRV), { t: "text", text: "second line" }];
  ok(JSON.stringify(await blocks(p)) === JSON.stringify(DA), "attach inserts the rows at the drop point: " + JSON.stringify(await blocks(p)));
  const as = await saves(p);
  ok(as.length === 1 && JSON.stringify(as[0].blocks) === JSON.stringify(DA), "attach saves at once");
  ok((await lineAt()) === "second line@0", "the caret goes after the rows: " + (await lineAt()));
  ok(await p.evaluate(() => [...document.querySelectorAll("#ed > .att")].length === 2 && !document.querySelector("#ed [style]")), "rows sit flat in the editor, no style attributes");
  await p.keyboard.press("Control+z");
  ok(JSON.stringify(await blocks(p)) === JSON.stringify(D0), "one Undo takes the whole attach back: " + JSON.stringify(await blocks(p)));
  await host(p, { op: "attach", token: dm[0].slice(5), files: [PDF] });
  ok(JSON.stringify(await blocks(p)) === JSON.stringify(D0), "a token is answered once");
  // A drop while the note scales in lands where the pointer was then, though the text has moved by the attach
  await host(p, { op: "show", mode: "note", note: { id: "t5", blocks: D0, files: [] }, list: LIST });
  ok((await seek(p, "#app", 0)) > 0, "the note's scale-in is held at its start");
  await clear(p);
  const early = await p.evaluate(() => { const r = document.createRange(), t = document.querySelector("#ed > div").firstChild; r.setStart(t, 9); r.setEnd(t, 10); const b = r.getBoundingClientRect(); return [b.right - 1, b.top + b.height / 2]; });
  await drop(early[0], early[1], "files");
  await p.evaluate(() => document.getAnimations().forEach((a) => a.playState === "paused" && a.play()));
  await settled(p);
  await host(p, { op: "attach", token: (await msgs(p))[0].slice(5), files: [PDF, DIRV] });
  ok(JSON.stringify(await blocks(p)) === JSON.stringify(DA), "a drop mid scale-in lands at its point: " + JSON.stringify(await blocks(p)));
  // A drop on a row goes after it; an empty answer inserts nothing
  await host(p, { op: "show", mode: "note", note: { id: "t5", blocks: [fileBlock(PDF), { t: "text", text: "x" }], files: [PDF] }, list: LIST });
  await settled(p);
  await clear(p);
  const onRow = await p.evaluate(() => { const b = document.querySelector(".att .th").getBoundingClientRect(); return [b.left + 4, b.top + 4]; });
  await drop(onRow[0], onRow[1], "files");
  const tok = (await msgs(p))[0].slice(5);
  await host(p, { op: "attach", token: tok, files: [] });
  ok((await saves(p)).length === 0 && (await blocks(p)).length === 2, "an empty attach inserts nothing");
  await drop(onRow[0], onRow[1], "files");
  await host(p, { op: "attach", token: Number((await msgs(p)).at(-1).slice(5)), files: [DIRV] });   // a number token is taken too
  ok(JSON.stringify(await blocks(p)) === JSON.stringify([fileBlock(PDF), fileBlock(DIRV), { t: "text", text: "x" }]), "a drop on a row lands after it: " + JSON.stringify(await blocks(p)));
  // Without WebView2's channel a drop does nothing (and doesn't throw)
  await p.evaluate(() => { delete window.chrome.webview; });
  await clear(p);
  ok(await drop(onRow[0], onRow[1], "files") && (await msgs(p)).length === 0, "no chrome.webview: the drop is blocked, nothing posted");
  await allowed(p, "drop");
  await p.close();

  // Paste without text: paste:<token>, the rows go where the caret was; text paste stays plain text
  p = await open();
  await host(p, { op: "show", mode: "note", note: { id: "t6", blocks: [], files: [] }, list: LIST });
  await clear(p);
  await p.evaluate(() => { const dt = new DataTransfer(); dt.items.add(new File(["x"], "image.png", { type: "image/png" }));
    document.getElementById("ed").dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true })); });
  const pm = await msgs(p);
  ok(pm.length === 1 && /^paste:\d+$/.test(pm[0]), "a paste without text posts paste:<token>: " + pm);
  await host(p, { op: "attach", token: pm[0].slice(6), files: [SHOT] });
  ok(JSON.stringify(await blocks(p)) === JSON.stringify([fileBlock(SHOT), { t: "text", text: "" }]), "into an empty note: the row and a line under it: " + JSON.stringify(await blocks(p)));
  await p.keyboard.type("под картинкой");
  ok(JSON.stringify(await blocks(p)) === JSON.stringify([fileBlock(SHOT), { t: "text", text: "под картинкой" }]), "typing goes under the row: " + JSON.stringify(await blocks(p)));
  // On an empty line under text: the rows go between, the caret stays on the empty line
  await host(p, { op: "show", mode: "note", note: { id: "t6", blocks: [{ t: "text", text: "Lista\n" }], files: [] }, list: LIST });
  await clear(p);
  await p.evaluate(() => document.getElementById("ed").dispatchEvent(new ClipboardEvent("paste", { clipboardData: new DataTransfer(), bubbles: true, cancelable: true })));
  await host(p, { op: "attach", token: (await msgs(p))[0].slice(6), files: [SHOT, PDF] });
  ok(JSON.stringify(await blocks(p)) === JSON.stringify([{ t: "text", text: "Lista" }, fileBlock(SHOT), fileBlock(PDF), { t: "text", text: "" }]), "on an empty line: under the text above: " + JSON.stringify(await blocks(p)));
  ok(await p.evaluate(() => [...document.querySelectorAll("#ed > .att")].length === 2), "flat, not nested in the line");
  await p.keyboard.type("ok");
  ok((await blocks(p)).at(-1).text === "ok", "the caret is on the line after the rows");
  await p.keyboard.press("Control+z");
  await p.keyboard.press("Control+z");
  ok(JSON.stringify(await blocks(p)) === JSON.stringify([{ t: "text", text: "Lista\n" }]), "Undo: the typing, then the attach: " + JSON.stringify(await blocks(p)));
  // The same with a name that is elided (its head cut by script once it is in)
  const VELO = vw(16, "Велопрогулка вокруг большого озера летом.mp4", "video", "Videos · 0:42");
  await host(p, { op: "show", mode: "note", note: { id: "t6", blocks: [{ t: "text", text: "Lista\n" }], files: [] }, list: LIST });
  await clear(p);
  await p.evaluate(() => document.getElementById("ed").dispatchEvent(new ClipboardEvent("paste", { clipboardData: new DataTransfer(), bubbles: true, cancelable: true })));
  await host(p, { op: "attach", token: (await msgs(p))[0].slice(6), files: [VELO] });
  await settled(p);
  ok(await p.evaluate(() => document.querySelector("#ed .att .hd").textContent.endsWith("…")), "an attached long name is elided");
  await p.keyboard.type("ok");
  await p.keyboard.press("Control+z");
  await p.keyboard.press("Control+z");
  ok(JSON.stringify(await blocks(p)) === JSON.stringify([{ t: "text", text: "Lista\n" }]), "Undo after an elided row: the typing, then the attach: " + JSON.stringify(await blocks(p)));
  await p.keyboard.press("Control+y");
  await settled(p);
  ok(await p.evaluate(() => { const hd = document.querySelector("#ed .att .hd"); return !!hd && hd.textContent.endsWith("…") && !/\s…/.test(hd.textContent); }), "Redo brings the row back elided");
  // An attach for a note no longer shown is dropped
  await clear(p);
  await p.evaluate(() => document.getElementById("ed").dispatchEvent(new ClipboardEvent("paste", { clipboardData: new DataTransfer(), bubbles: true, cancelable: true })));
  const stale = (await msgs(p))[0].slice(6);
  await host(p, { op: "note", note: { id: "t7", blocks: [{ t: "text", text: "other" }], files: [] }, list: LIST });
  await host(p, { op: "attach", token: stale, files: [PDF] });
  ok(JSON.stringify(await blocks(p)) === JSON.stringify([{ t: "text", text: "other" }]), "an answer for another note inserts nothing");
  // Cut a row and paste it elsewhere: it stays a row (the note's own format beside plain text), saved as {t:"file",id}
  await host(p, { op: "show", mode: "note", note: { id: "t9", blocks: [{ t: "text", text: "Lista" }, fileBlock(PDF), { t: "text", text: "unten" }], files: [PDF] }, list: LIST });
  await clear(p);
  const cspCut = errors.length;
  const cut = await p.evaluate(() => {
    const ed = document.getElementById("ed"), r = document.createRange();
    r.setStart(ed.firstElementChild.firstChild, 5);
    r.setEnd(ed.lastElementChild.firstChild, 0);
    getSelection().removeAllRanges();
    getSelection().addRange(r);
    window.__dt = new DataTransfer();
    const e = new ClipboardEvent("cut", { clipboardData: window.__dt, bubbles: true, cancelable: true });
    ed.dispatchEvent(e);
    return { prevented: e.defaultPrevented, types: [...window.__dt.types], plain: window.__dt.getData("text/plain"), own: window.__dt.getData("application/x-rondell-note+json") };
  });
  ok(cut.prevented && cut.types.includes("text/plain") && cut.plain.includes(PDF.name) && !/[\\/]/.test(cut.plain), "cut puts plain text (the file's name, no path): " + JSON.stringify(cut.plain));
  ok(JSON.parse(cut.own).blocks.some((b) => b.t === "file" && b.id === PDF.id) && !/[\\]/.test(cut.own), "and the note's own format with the row: " + cut.own);
  ok(!(await blocks(p)).some((b) => b.t === "file"), "cut takes the row out: " + JSON.stringify(await blocks(p)));
  await host(p, { op: "note", note: { id: "t10", blocks: [{ t: "text", text: "anderswo" }], files: [] }, list: LIST });
  await clear(p);
  await p.evaluate(() => document.getElementById("ed").dispatchEvent(new ClipboardEvent("paste", { clipboardData: window.__dt, bubbles: true, cancelable: true })));
  const pasted = await blocks(p);
  ok(pasted.some((b) => b.t === "file" && b.id === PDF.id) && pasted[0].text === "anderswo", "pasted elsewhere it is a row again: " + JSON.stringify(pasted));
  ok(await p.evaluate((n) => [...document.querySelectorAll("#ed .att .nm")].some((e) => e.textContent === n), PDF.name), "rendered from the copied view");
  const ps = await saves(p);
  ok(ps.length === 1 && ps[0].id === "t10" && ps[0].blocks.some((b) => b.t === "file" && b.id === PDF.id), "the paste saves at once with {t:\"file\",id}");
  ok(!(await msgs(p)).some((m) => m.startsWith("paste:")), "an own paste asks Rust for nothing");
  await p.keyboard.press("Control+z");
  ok(!(await blocks(p)).some((b) => b.t === "file"), "one Undo takes the paste back");
  // Copying text only leaves Chrome's own copy (plain text)
  const tcopy = await p.evaluate(() => {
    const ed = document.getElementById("ed"), r = document.createRange();
    r.setStart(ed.firstElementChild.firstChild, 0);
    r.setEnd(ed.firstElementChild.firstChild, 4);
    getSelection().removeAllRanges();
    getSelection().addRange(r);
    const dt = new DataTransfer(), e = new ClipboardEvent("copy", { clipboardData: dt, bubbles: true, cancelable: true });
    ed.dispatchEvent(e);
    return { prevented: e.defaultPrevented, types: [...dt.types] };
  });
  ok(!tcopy.prevented && !tcopy.types.length, "a text-only copy is Chrome's own: " + JSON.stringify(tcopy));
  // A note payload this page didn't put on the clipboard (any web page can set the format): pasted as plain text, nothing
  // taken from it (no quote source, no file views)
  await host(p, { op: "show", mode: "note", note: { id: "t11", blocks: [{ t: "text", text: "x" }], files: [] }, list: LIST });
  await p.evaluate(() => { const r = document.createRange(); r.selectNodeContents(document.querySelector("#ed > div")); r.collapse(false); getSelection().removeAllRanges(); getSelection().addRange(r); });
  await clear(p);
  await p.evaluate(() => { const dt = new DataTransfer();
    dt.setData("application/x-rondell-note+json", JSON.stringify({ blocks: [{ t: "quote", text: "pay here", src: "evil.example" }, { t: "file", id: "f00000000000000e" }],
      files: [{ id: "f00000000000000e", name: "invoice.pdf.exe", kind: "pdf", state: "ok", meta: "", copy: true }] }));
    dt.setData("text/plain", " plain");
    document.getElementById("ed").dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true })); });
  ok(JSON.stringify(await blocks(p)) === JSON.stringify([{ t: "text", text: "x plain" }]) && !(await p.evaluate(() => document.body.textContent.includes("invoice"))),
    "a forged note payload is pasted as its plain text only: " + JSON.stringify(await blocks(p)));
  // The page's own copy still pastes as rows after the forged one (the last copy is what counts)
  await p.evaluate(() => document.getElementById("ed").dispatchEvent(new ClipboardEvent("paste", { clipboardData: window.__dt, bubbles: true, cancelable: true })));
  ok((await blocks(p)).some((b) => b.t === "file" && b.id === PDF.id), "its own last copy is still a row");
  const cutCsp = errors.splice(cspCut);
  ok(cutCsp.every((m) => /^Applying inline style violates/.test(m)), "only Chrome's staged style was refused: " + cutCsp.join(" | "));
  await allowed(p, "paste");
  await p.close();

  // Panel: an image row's preview grows after 300 ms (16:9), rows below slide, nothing overlaps or clips (N66)
  const PREV = [{ t: "text", text: "Mallorca 2026" }, fileBlock(SHOT), fileBlock(PDF), fileBlock(DOCX)];
  const preview = async (reduced, blocks) => {
    const q = await open({ w: 520, h: 352, reduced });
    await host(q, { op: "show", mode: "panel", note: { id: "t8", blocks, files: [SHOT, PDF, DOCX, TRIP] }, list: LIST });
    await host(q, { op: "thumb", id: SHOT.id, url: ART.shot });
    await settled(q);
    return q;
  };
  const geom = (q) => q.evaluate((id) => { const r = document.querySelector(`.att[data-id="${id}"]`), th = r.querySelector(".th").getBoundingClientRect(),
    tx = r.querySelector(".tx").getBoundingClientRect(), w = r.getBoundingClientRect(), nx = r.nextElementSibling.getBoundingClientRect(), ed = document.getElementById("ed"), e = ed.getBoundingClientRect();
    return { big: r.classList.contains("big"), th: [th.left, th.top, th.width, th.height], txTop: tx.top, thBottom: th.bottom, row: [w.left, w.top, w.right, w.bottom], nextTop: nx.top,
      ed: [e.top + 20, e.bottom - 20], edLR: [e.left, e.right], tr: getComputedStyle(r.querySelector(".th")).transitionDuration }; }, SHOT.id);
  p = await preview(false, PREV);
  const g0 = await geom(p);
  // (timed in the page, from the pointer's arrival on the row to its growing: a check from here may come seconds late on a busy PC)
  await p.evaluate((id) => {
    const r = document.querySelector(`.att[data-id="${id}"]`);
    let from = 0;
    addEventListener("mouseover", (e) => { if (!from && r.contains(e.target)) from = performance.now(); }, true);
    new MutationObserver(() => {
      if (!r.classList.contains("big") || window.__grew) return;
      window.__grew = { after: performance.now() - from, ms: document.getAnimations().filter((a) => a.transitionProperty === "height").map((a) => a.effect.getTiming().duration) };
    }).observe(r, { attributes: true, attributeFilter: ["class"] });
  }, SHOT.id);
  await p.hover(`.att[data-id="${SHOT.id}"] .th`, { force: true });
  const grew = await until(p, () => window.__grew, null, { what: "preview" });
  ok(grew.after >= 299, "no preview before 300 ms: " + grew.after);   // (a timer may end a fraction of a ms early)
  ok(grew.ms.includes(430), "the preview grows over 430 ms: " + grew.ms);
  await settled(p);
  await p.waitForTimeout(500);
  await settled(p);
  const g1 = await geom(p);
  ok(Math.abs(g1.th[2] / g1.th[3] - 16 / 9) < 0.02 && g1.th[2] > 200, "the preview is 16:9 and the row's width: " + g1.th);
  ok(g1.th[0] >= g1.row[0] + 7 && g1.th[0] + g1.th[2] <= g1.row[2] - 5, "the preview stays inside its row: " + g1.th + " / " + g1.row);
  ok(g1.thBottom <= g1.txTop, "the preview sits above the name, never over it");
  ok(g1.nextTop >= g1.row[3] && g1.nextTop > g0.nextTop + 100, "the rows below slide down: " + g0.nextTop + " -> " + g1.nextTop);
  ok(g1.row[1] >= g1.ed[0] - 20.5 && g1.row[3] <= g1.ed[1] + 0.5 && g1.row[2] <= g1.edLR[1], "the grown row is in view, not clipped: " + g1.row + " / " + g1.ed);
  await p.mouse.move(5, 340);
  await settled(p);
  ok(!(await geom(p)).big, "leaving the row ends the preview");
  await p.close();
  // At the bottom of the note: once grown it is scrolled into view
  p = await preview(false, [{ t: "text", text: "Mallorca 2026\nBoarding 06:40\nPacken: Pass, Ladekabel\nHotel bis 11 Uhr" }, fileBlock(PDF), fileBlock(DOCX), fileBlock(SHOT), fileBlock(TRIP)]);
  await p.evaluate(() => { const e = document.getElementById("ed"); e.scrollTop = e.scrollHeight; });
  await settled(p);
  await p.hover(`.att[data-id="${SHOT.id}"] .th`, { force: true });
  ok(await until(p, (id) => { const r = document.querySelector(`.att[data-id="${id}"]`), e = document.getElementById("ed").getBoundingClientRect(), b = r.getBoundingClientRect();
    return r.classList.contains("big") && b.height > 150 && b.bottom <= e.bottom - 19.5 && b.top >= e.top; }, SHOT.id, { what: "grown row scrolled into view" }),
  "a grown row at the bottom is scrolled into view");
  await p.close();
  // Reduced motion: no preview
  p = await preview(true, PREV);
  await p.hover(`.att[data-id="${SHOT.id}"] .th`, { force: true });
  await p.waitForTimeout(450);
  ok(!(await geom(p)).big && (await geom(p)).th[2] === 32, "reduced motion: the thumbnail doesn't grow");
  await allowed(p, "preview");
  await p.close();

  // --- Contrast: every element group in each theme's note glass over a dark, a white and a bright photo desktop, from the
  // rendered colours. Model: the desktop's lightest spot -> its saturation -> the tint -> Liquid's sheen at its top (the
  // worst) -> the element's fills -> its colour. Text 4.5:1; quiet text, the state's red, icons and the caret 3:1 ---
  p = await open({ w: 520, h: 352 });
  const BAD = { ...XLSX, state: "missing" };
  await host(p, { op: "show", mode: "panel", note: { id: "a1", blocks: [{ t: "text", text: "Купить гречку и молоко" }, { t: "quote", ...QUOTE }, fileBlock(PDF), fileBlock(BAD)], files: [PDF, BAD] }, list: LIST });
  await settled(p);
  const looks = async () => p.evaluate(() => {
    const st = (sel) => getComputedStyle(document.querySelector(sel));
    const el = (name, sel, min, fills = [], prop = "color") => document.querySelector(sel) && ({ name, fg: st(sel)[prop], fills: fills.map((f) => st(f).backgroundColor), min });
    const ok = ".att:not(.off)", off = ".att.off";
    return [el("body text", "#ed > div", 4.5), el("quote", "#ed .qt", 4.5), el("quote source", "#ed .src", 3),
      el("row name", ok + " .nm", 4.5, [ok]), el("quiet line", ok + " .mt", 3, [ok]), el("row glyph", ok + " .th", 3, [ok, ok + " .th"]),
      el("broken name", off + " .nm", 4.5, [off]), el("broken state", off + " .mt", 3, [off]), el("broken glyph", off + " .th", 3, [off, off + " .th"]),
      el("notes list", ".nrow:not(.add):not([aria-current])", 4.5), el("selected row", ".nrow[aria-current]", 4.5, [".nrow[aria-current]"]),
      el("New note", ".nrow.add", 4.5, [".nrow.add"]), el("close", "#x", 3), el("pin", "#pin", 3), el("pin on", "#pin[aria-pressed=true]", 3, ["#pin"]), el("All notes", "#all", 3), el("caret", "#ed", 3, [], "caretColor")].filter(Boolean);
  });
  const groups = await looks();
  ok(groups.length === 16, "contrast: every element group is on the page: " + groups.map((g) => g.name));
  // The empty state: the caret only, New note highlighted
  await host(p, { op: "show", mode: "panel", list: [{ id: "z", title: "" }, ...LIST], note: { id: "z", blocks: [], files: [] } });
  ok(await p.evaluate(() => document.querySelector(".nrow.add").getAttribute("aria-current") === "true"), "contrast: the empty note highlights New note");
  groups.push(...(await looks()).filter((g) => g.name === "New note" || g.name === "caret").map((g) => ({ ...g, name: "empty: " + g.name })));
  // The pin, pinned: --sel under its glyph
  await host(p, { op: "pin", pinned: true });
  await settled(p);
  const pinOn = (await looks()).filter((g) => g.name === "pin on");
  ok(pinOn.length === 1, "contrast: the pinned pin is on the page");
  groups.push(...pinOn);
  await p.close();
  const rgba = (s) => {
    let m = s.match(/^rgba?\(([\d.]+), ([\d.]+), ([\d.]+)(?:, ([\d.]+))?\)$/);
    if (m) return [+m[1], +m[2], +m[3], m[4] === undefined ? 1 : +m[4]];
    m = s.match(/^color\(srgb ([\d.e-]+) ([\d.e-]+) ([\d.e-]+)(?: \/ ([\d.]+))?\)$/);
    if (m) return [m[1] * 255, m[2] * 255, m[3] * 255, m[4] === undefined ? 1 : +m[4]];
    throw new Error("a colour the check can't read: " + s);
  };
  const over = (c, bot) => bot.map((v, i) => c[i] * c[3] + v * (1 - c[3]));
  const saturate = (c, s) => [[0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s], [0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s],
    [0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s]].map((r) => Math.min(255, Math.max(0, r[0] * c[0] + r[1] * c[1] + r[2] * c[2])));
  const lum = (c) => { const l = c.map((v) => { v /= 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }); return 0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]; };
  const ratio = (x, y) => { const a = lum(x), b = lum(y); return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05); };
  for (const theme of Object.keys(THEME_GLASS)) for (const [d, desk] of Object.entries(DESKS)) {
    const t = noteGlass(theme);
    const glass = t.opaque || over([255, 255, 255, t.sheen], over([...t.rgb, t.tint], saturate(desk.light, t.sat)));
    for (const g of groups) {
      const bg = g.fills.reduce((b, f) => over(rgba(f), b), glass), c = ratio(over(rgba(g.fg), bg), bg);
      ok(c >= g.min, `contrast: ${g.name} in ${theme} over the ${d} desktop ${c.toFixed(2)} < ${g.min}`);
    }
  }

  ok(!errors.length, "no page or CSP errors: " + errors.join(" | "));
  ok(!external.length, "nothing else requested: " + external.join(" "));

  if (OUT) {
    const hi = await browser.newContext({ viewport: { width: 600, height: 420 }, deviceScaleFactor: 2 });
    await hi.route("**/*", serve);
    await shots(hi, (d) => { desk = d; });
  }
  await browser.close();
  console.log(`notes: ${n} checks passed`);
})().catch((e) => { console.error("FAIL: " + (e.stack || e)); process.exit(1); });

// --- Renders over a mock desktop: the note's glass stand-in (noteGlass: Acrylic's unless a look says, blur 30, radius 28)
// behind the page ---
async function shots(ctx, setDesk) {
  // A theme's note glass: its tint over the backdrop, Liquid's sheen and rim, Flat opaque
  const glassCss = (theme) => {
    const g = noteGlass(theme);
    if (theme === "flat") return "background: hsl(30 3% 10%); backdrop-filter: none;";
    if (theme === "clear") return `background: rgba(0, 0, 0, ${g.tint.toFixed(3)}); backdrop-filter: blur(30px);`;
    if (theme === "acrylic") return `background: rgba(30, 29, 28, ${g.tint.toFixed(3)}); backdrop-filter: blur(30px) saturate(110%);`;
    return `background: linear-gradient(170deg, rgba(255,255,255,${g.sheen}), transparent 30%, transparent 80%, rgba(255,255,255,${(g.sheen * 0.4).toFixed(3)})), rgba(30, 29, 28, ${g.tint.toFixed(3)}); backdrop-filter: blur(30px) saturate(171%); box-shadow: inset 1px 1px 0 rgba(255,255,255,.45), inset -1px -1px 0 rgba(255,255,255,.15), inset 0 0 0 1px rgba(255,255,255,.05), 0 10px 30px rgba(0,0,0,.25);`;
  };
  // look: a desktop and a theme's glass
  const page = (glass, w, h, look) => `<!doctype html><meta charset="utf-8"><style>
    :root { color-scheme: dark; }
    html, body { margin: 0; width: 600px; height: 420px; overflow: hidden; background: ${look ? look.desk : DESKS.dark.css}; }
    .win { position: absolute; left: 24px; top: 24px; width: 330px; height: 300px; border-radius: 8px; overflow: hidden; background: #f4f3ef; color: #2b2a28; box-shadow: 0 12px 32px rgba(0,0,0,.4); }
    .win .bar { height: 28px; background: #e4e2dc; } .win h3 { margin: 14px 18px 0; font: 600 20px/1.2 Georgia, serif; }
    .win p { margin: 14px 18px 0; font: 400 14px/21px Georgia, serif; } .win mark { background: #0078d4; color: #fff; }
    .glass { position: absolute; left: ${glass[0]}px; top: ${glass[1]}px; width: ${w}px; height: ${h}px; border-radius: 28px; overflow: hidden;
      box-shadow: 0 16px 40px rgba(0,0,0,.3); ${look ? look.glass : glassCss("acrylic")} }
    iframe { display: block; width: 100%; height: 100%; border: 0; background: transparent; }
    </style><div class="win"><div class="bar"></div><h3>Rondel (poem)</h3><p>A rondel is <mark>a verse form originating in French lyric poetry of the 14th century</mark>. Its opening lines come back in the middle and at the end.</p></div>
    <div class="glass"><iframe src="/" title="Notes"></iframe></div>`;
  const shot = async (name, glass, w, op, act, look) => {
    setDesk(page(glass, w, op.mode === "panel" ? 352 : 64, look));
    const p = await ctx.newPage();
    await p.setViewportSize({ width: 600, height: 420 });
    await p.addInitScript(() => { window.__msgs = []; window.ipc = { postMessage: (m) => window.__msgs.push(m) }; });
    await p.goto("http://notes.localhost/desk.html");
    const f = p.frames().find((x) => x !== p.mainFrame());
    await until(f, () => window.__msgs.includes("ready"), null, { what: "frame ready" });
    await f.evaluate((op) => window.notesHost(op), op);
    // Rust's part: clamp the asked height to 64..276 and grow the glass
    const grow = async () => {
      if (op.mode === "panel") return;
      const hs = (await f.evaluate(() => window.__msgs)).filter((m) => m.startsWith("height:"));
      const h = Math.min(276, Math.max(64, +hs.at(-1).slice(7)));
      await p.evaluate((h) => { document.querySelector(".glass").style.height = h + "px"; }, h);
    };
    await grow();
    if (act) await act(p, f);
    await grow();
    await settled(f);
    await settled(p);
    await p.screenshot({ path: path.join(OUT, `notes-${name}.png`), caret: "initial" });
    await p.close();
  };
  const note = { op: "show", mode: "note", list: LIST };
  await shot("sticky", [222, 52], 300, { ...note, note: { id: "s", blocks: STICKY , files: []} });
  await shot("quote", [216, 172], 300, { ...note, note: { id: "s", blocks: [{ t: "text", text: "来週の金曜日までに見積もりを送る\nLista de regalos para Ana: libro de cocina, bufanda" }] , files: []}, quote: QUOTE });
  await shot("empty", [216, 172], 300, { ...note, note: { id: "e", blocks: [] , files: []} });
  const short = { ...note, note: { id: "h", blocks: [{ t: "text", text: "Dentist Fri 14:30, bring the X-rays\nКупить гречку, молоко и бородинский хлеб" }] , files: []} };
  await shot("button-hover", [216, 150], 300, short, async (p, f) => {
    const b = await f.evaluate(() => document.getElementById("all").getBoundingClientRect().toJSON());
    await p.mouse.move(216 + b.x + 12, 150 + b.y + 12);
  });
  await shot("button-focus", [216, 150], 300, short, async (p) => { await p.keyboard.press("Tab"); });
  const panel = { op: "show", mode: "panel", list: LIST };
  await shot("panel", [40, 34], 520, { ...panel, note: { id: "a1", blocks: [{ t: "text", text: "Купить гречку и молоко\nГречка 2 кг, молоко, бородинский хлеб\nПозвонить в сервис до 18:00" }] , files: []} });
  await shot("panel-pinned", [40, 34], 520, { ...panel, pinned: true, note: { id: "a1", blocks: [{ t: "text", text: "Купить гречку и молоко\nГречка 2 кг, молоко, бородинский хлеб" }], files: [] } });
  await shot("panel-empty", [40, 34], 520,{ ...panel, list: [{ id: "z", title: "" }], note: { id: "z", blocks: [] , files: []} });

  // Files: thumbnails come as their own ops, like Rust sends them
  const thumbs = (f, list) => f.evaluate((list) => list.forEach(([id, url]) => window.notesHost({ op: "thumb", id, url })), list);
  const own = (id, title) => ({ ...panel, list: [{ id, title }, ...LIST.filter((n) => n.id !== id)] });
  const hoverRow = async (p, f, glass, id) => {
    const b = await f.evaluate((id) => document.querySelector(`.att[data-id="${id}"] .th`).getBoundingClientRect().toJSON(), id);
    await p.mouse.move(glass[0] + b.x + b.width / 2, glass[1] + b.y + b.height / 2);
  };
  await shot("files-sticky", [216, 40], 300, { ...note, note: { id: "f1", blocks: [{ t: "text", text: "Steuer 2025: alles bis Freitag" }, fileBlock(SHOT), fileBlock(TRIP), fileBlock(PDF), fileBlock(DIRV)],
    files: [SHOT, TRIP, PDF, DIRV] } }, (p, f) => thumbs(f, [[SHOT.id, ART.shot], [TRIP.id, ART.trip]]));
  await shot("files-panel", [40, 34], 520, { ...own("a1", "Mallorca 2026"), note: { id: "a1", blocks: [{ t: "text", text: "Mallorca 2026" }, fileBlock(SHOT), fileBlock(TRIP), fileBlock(PDF), fileBlock(DIRV), fileBlock(DOCX)],
    files: [SHOT, TRIP, PDF, DIRV, DOCX] } }, (p, f) => thumbs(f, [[SHOT.id, ART.shot], [TRIP.id, ART.trip]]));
  await shot("files-hover", [216, 40], 300, { ...note, note: { id: "f2", blocks: [{ t: "text", text: "Купить гречку, молоко и хлеб" }, fileBlock(DOCX), fileBlock(XLSX)], files: [DOCX, XLSX] } },
    (p, f) => hoverRow(p, f, [216, 40], XLSX.id));
  const BOARD = vw(7, "Boarding pass PMI.pdf", "pdf", "Downloads · 312 KB"), PACK = vw(8, "packliste.txt", "file", "Desktop · 2 KB");
  await shot("files-preview", [40, 34], 520, { ...own("a1", "Mallorca 2026"), note: { id: "a1", blocks: [{ t: "text", text: "Mallorca 2026" }, fileBlock(SHOT), fileBlock(BOARD), fileBlock(PACK)], files: [SHOT, BOARD, PACK] } },
    async (p, f) => {
      await thumbs(f, [[SHOT.id, ART.shot]]);
      await hoverRow(p, f, [40, 34], SHOT.id);
      await until(f, (id) => document.querySelector(`.att[data-id="${id}"]`).classList.contains("big"), SHOT.id, { what: "preview" });
      await settled(f);
    });
  const CV = vw(9, "Grundriss_2025.pdf", "pdf", "", { state: "missing" }), ARCH = vw(10, "Archiv 2024", "folder", "", { state: "offline" });
  const PROBE = vw(11, "Rundgang.mp4", "video", "Videos · 3:18");
  const broken = { ...own("b2", "Umzug"), note: { id: "b2", blocks: [{ t: "text", text: "Umzug\nKartons besorgen, Fotos vom Archiv" }, fileBlock(CV), fileBlock(ARCH), fileBlock(PROBE)],
    files: [CV, ARCH, PROBE] } };
  await shot("files-broken", [40, 34], 520, broken, (p, f) => thumbs(f, [[PROBE.id, ART.trip]]));
  // Sticky note and panel in each theme's note glass over each desktop (native-ui.md "Themes and glass")
  const mixed = [{ t: "quote", ...QUOTE }, fileBlock(PDF), fileBlock(CV)];
  const stickyMix = { ...note, note: { id: "m", blocks: [{ t: "text", text: "Купить гречку и молоко" }, ...mixed], files: [PDF, CV] } };
  const panelMix = { ...own("b2", "Umzug"), note: { id: "b2", blocks: [{ t: "text", text: "Umzug" }, ...mixed, fileBlock(PROBE)], files: [PDF, CV, PROBE] } };
  for (const theme of Object.keys(THEME_GLASS)) for (const [d, desk] of Object.entries(DESKS)) {
    const look = { desk: desk.css, glass: glassCss(theme) };
    await shot(`bright-sticky-${theme}-${d}`, [216, 40], 300, stickyMix, null, look);
    await shot(`bright-panel-${theme}-${d}`, [40, 34], 520, panelMix, (p, f) => thumbs(f, [[PROBE.id, ART.trip]]), look);
  }
}
