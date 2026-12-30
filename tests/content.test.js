// What an answer can hold, in template.html in Chromium: web images, players and previews load nothing before a click
// (every request is watched), math, footnotes, tables, code blocks with Save, SVG and HTML blocks, files and the images
// a model makes (pushed while streaming, saved in the page data).
// node tests/content.test.js [out dir]  
const fs = require("fs"), path = require("path");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const ROOT = path.join(__dirname, "..");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { until, settled, poll } = require("./lib/wait");
const { BARRIER_HOST, routed } = require("./lib/answer");
const out = process.argv[2];
const LIBDIR = path.join(ROOT, "QuickSearch", "lib");
const MIME = { js: "text/javascript", woff2: "font/woff2", css: "text/css" };
const template = fs.readFileSync(path.join(ROOT, "QuickSearch", "template.html"), "utf8");
// (a function: answers here have "$" in them, which a replacement string would read as a pattern)
const pageHtml = (d, theme = "dark") => template.replace("__QS_DATA__", () => JSON.stringify(d).replace(/</g, "\\u003c"))
  .replace("__QS_VIEW__", "advanced").replace("__QS_THEME__", theme).replace("__QS_SIZE__", "m");

// The panel's CSP: web images, media and Vimeo's player only (for after a click); Rondell sends the same as a header
const csp = /http-equiv="Content-Security-Policy" content="([^"]+)"/.exec(template)[1];
ok(/img-src 'self' data: https:;/.test(csp) && /media-src blob: https:;/.test(csp) && /frame-src https:\/\/player\.vimeo\.com;/.test(csp) &&
  /connect-src 'self';/.test(csp) && /script-src 'self';/.test(csp), "CSP: https images and media, Vimeo's player, nothing else from the web: " + csp);
const answerRs = fs.readFileSync(path.join(ROOT, "src", "answer.rs"), "utf8");
ok(answerRs.includes(`csp: "${csp}"`), "answer.rs sends the template's policy as its header");

const PX = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
const EVIL = [
  "![Sales chart](https://img.example/chart.png?q=secret)",
  `<img src="https://evil.example/e.png" srcset="https://evil.example/f.png 2x" alt="pic">`,
  `<picture><source srcset="https://evil.example/g.png"><img src="https://evil.example/h.png"></picture>`,
  `<div style="background:url(https://evil.example/i.png)">styled</div>`,
  `<table background="https://evil.example/k.png"><tr><td background="https://evil.example/l.png">cell</td></tr></table>`,
  `<svg width="20" height="20"><image href="https://evil.example/j.png"/><use href="https://evil.example/m.svg#a"/>` +
    `<rect fill="url(https://evil.example/n.svg#p)" width="5" height="5"/><filter id="f"><feImage href="https://evil.example/o.png"/></filter></svg>`,
  `<video poster="https://evil.example/p.png" src="https://evil.example/q.mp4"></video><audio src="https://evil.example/r.mp3"></audio>`,
  `<iframe src="https://evil.example/s.html"></iframe><object data="https://evil.example/t.swf"></object><embed src="https://evil.example/u">`,
  `<link rel="stylesheet" href="https://evil.example/v.css"><input type="image" src="https://evil.example/w.png">`,
  "![old](http://img.example/plain.png)",
].join("\n\n");
const WIDE = "| " + Array.from({ length: 12 }, (_, i) => `Column number ${i + 1}`).join(" | ") + " |\n|" + " --- |".repeat(12) + "\n" +
  Array.from({ length: 40 }, (_, r) => "| " + Array.from({ length: 12 }, (_, i) => `r${r}c${i}`).join(" | ") + " |").join("\n");
const RICH = [
  "## Math\n\nEnergy is $E = mc^2$, and \\(a^2 + b^2 = c^2\\) holds. It costs $5 and $10, or $5-$10 for both. Code: `$x$`.\n\n" +
    "$$\n\\begin{aligned} f(x) &= \\int_0^x t^2\\,dt \\\\ &= \\tfrac{x^3}{3} \\end{aligned}\n$$\n\n\\[\\sum_{n=1}^\\infty \\frac{1}{n^2} = \\frac{\\pi^2}{6}\\]\n\n" +
    "```py\nprice = \"$5 and $10\"  # $not math$\nprint(price)\n```",
  "## Lists\n\n1. First\n   - nested *one*\n   - nested two\n     1. deep\n2. Second\n\n- [x] Done\n- [ ] Open\n  - [ ] Nested task\n\n> [!WARNING]\n> Back up first.\n\n" +
    "<details><summary>More detail</summary>\n\nHidden **text** with <kbd>Ctrl</kbd>+<kbd>C</kbd>.\n\n</details>\n\nA claim.[^1] Another.[^note]\n\n[^1]: The first source.\n[^note]: A second note.",
  "## Media\n\nhttps://www.youtube.com/watch?v=dQw4w9WgXcQ&t=1m5s\n\nA talk: [Design talk](https://vimeo.com/76979871/abc123), worth it.\n\n" +
    "- [Clip](https://media.example/clip.mp4)\n- [Episode 1](https://media.example/ep1.mp3)\n\n" + EVIL,
  "## Files\n\n[report.csv](data:text/csv;base64,YSxiCjEsMgo=) and [notes](data:text/plain,hello%20world) and " + `![dot](data:image/png;base64,${PX})\n\n` + WIDE,
  "## Code\n\n```svg\n<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 120 60\" width=\"240\" height=\"120\"><script>alert(1)</script>" +
    "<rect x=\"4\" y=\"4\" width=\"112\" height=\"52\" rx=\"12\" fill=\"#8c7c5b\" onclick=\"alert(2)\"/><image href=\"https://evil.example/svgimg.png\" width=\"10\" height=\"10\"/>" +
    "<text x=\"60\" y=\"38\" text-anchor=\"middle\" font-size=\"20\" fill=\"#fff\">SVG</text></svg>\n```\n\n" +
    "```html\n<!doctype html><html><head><meta http-equiv=\"refresh\" content=\"0;url=https://evil.example/refresh\"><style>h1{color:teal}</style></head>" +
    "<body><h1>Preview</h1><p>Plain <b>HTML</b>.</p><img src=\"https://evil.example/pv.png\"><script>document.body.textContent='ran'</script></body></html>\n```",
];
const BASE = {
  kind: "answer", provider: "Gemini", question: "Show me everything", context: "", files: [], label: "Quick Search · Gemini Pro",
  created: "2026-10-14T09:41:00", requestedModel: "gemini-3-pro", effort: "medium", followup: true, nonce: "n0",
  elapsedMs: 4200, error: "", model: "gemini-3-pro", stop: "end_turn", queries: [], sources: [],
  parts: [{ t: RICH.join("\n\n"), c: [] }],
  usage: { input: 5400, cached: 0, output: 380, searches: 0, usd: 0.002 }, followups: [],
};
// An image model's answer: text, the image it made, more text, and a file
const MADE = Object.assign({}, BASE, { nonce: "g0", parts: [{ t: "Here is the cat:", c: [] }, { t: "", c: [], m: { mime: "image/png", data: PX } },
  { t: "Want another?", c: [] }, { t: "", c: [], m: { mime: "application/pdf", data: "JVBERi0xLjQ=" } }] });

(async () => {
  const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
  const ctx = await browser.newContext({ viewport: { width: 640, height: 900 } });
  await ctx.grantPermissions(["clipboard-read", "clipboard-write"], { origin: "http://qs.localhost" });
  let served = {};
  const requests = [], errors = [], barriers = [];
  await ctx.route("**/*", (route) => {
    const u = new URL(route.request().url());
    if (u.hostname === BARRIER_HOST) { barriers.push(u.href); return route.abort(); }   // (tests/lib/answer.js: routed)
    if (u.hostname === "qs.localhost") {
      const rel = decodeURIComponent(u.pathname.slice(1));
      if (rel.startsWith("lib/")) {
        const f = path.join(LIBDIR, rel.slice(4));
        return fs.existsSync(f) ? route.fulfill({ path: f, contentType: MIME[f.split(".").pop()] }) : route.fulfill({ status: 404, body: "" });
      }
      return served[rel] ? route.fulfill({ contentType: "text/html", body: served[rel] }) : route.fulfill({ status: 404, body: "" });
    }
    requests.push(u.href);
    // Stand-ins for what a click may load (no network here)
    if (u.hostname === "img.example") return route.fulfill({ contentType: "image/svg+xml", body: `<svg xmlns="http://www.w3.org/2000/svg" width="320" height="140"><rect width="320" height="140" fill="#3d5a80"/><text x="160" y="80" font-family="Arial" font-size="28" fill="#fff" text-anchor="middle">Sales chart</text></svg>` });
    if (u.hostname === "player.vimeo.com") return route.fulfill({ contentType: "text/html", body: "<body style='margin:0;background:#000;color:#fff;font:16px Arial;display:grid;place-items:center;height:100vh'>player</body>" });
    return route.abort();
  });
  const open = async (d, { theme = "dark" } = {}) => {
    served["a.html"] = pageHtml(d, theme);
    const p = await ctx.newPage();
    p.on("pageerror", (e) => errors.push(e.message));
    await p.addInitScript(() => { window.__msgs = []; window.ipc = { postMessage: (m) => window.__msgs.push(m) }; });
    await p.goto("http://qs.localhost/a.html?panel&shown");
    await p.waitForSelector(".first .body > *");
    return p;
  };
  const msgs = (p) => p.evaluate(() => window.__msgs);
  const saved = async (p) => { const m = (await msgs(p)).filter((x) => x.startsWith("save:")).pop(); return m && JSON.parse(m.slice(5)); };
  const shot = async (p, name, clip) => {
    if (!out) return;
    fs.mkdirSync(out, { recursive: true });
    // As tall as the page, so the sticky composer sits at its end like in the panel
    await p.setViewportSize({ width: 640, height: await p.evaluate(() => document.documentElement.scrollHeight) });
    await p.mouse.move(0, 0);
    await settled(p);
    await p.screenshot(Object.assign({ path: path.join(out, name) }, clip ? { clip } : {}));
    await p.setViewportSize({ width: 640, height: 900 });
    // (the page follows its end, gliding there after a resize for nearly a second, and the next click would wait for the view to
    // stand still: at the end already, it has nowhere to glide)
    await p.evaluate(() => scrollTo(0, document.documentElement.scrollHeight));
  };

  let p = await open(BASE);
  await p.waitForSelector(".first .answer .katex");
  await routed(p, barriers);   // (whatever the page asks for on its own has been seen by now)
  ok(!requests.length, "nothing from the web before a click: " + requests.join(" "));

  // Web images: a box (alt, host) until clicked; nothing sneaks an address into the page
  const boxes = await p.$$eval(".first .answer button.img-ph", (l) => l.map((b) => [b.dataset.src, b.textContent]));
  ok(boxes.length >= 3 && boxes[0][0] === "https://img.example/chart.png?q=secret" && boxes[0][1] === "Sales chartimg.example", "web images are boxes with alt text and host: " + JSON.stringify(boxes));
  // (KaTeX's own markup has inline styles: it isn't the model's HTML)
  ok(await p.$eval(".first .answer", (e) => { const c = e.cloneNode(true); c.querySelectorAll(".katex").forEach((k) => k.remove());
    return !/<(img|video|audio|iframe|object|embed|link|input|picture|source|image|use|feimage)\b[^>]*evil\.example|srcset|style=|background=|poster=/i
      .test(c.innerHTML.replace(/(data-src|title|href)="[^"]*"/g, "")); }), "no remote address in an image, media, frame, style, background, poster, svg use or url()");
  ok(await p.$eval(".first .answer", (e) => !e.querySelector("svg [href]:not([href^='#']), svg [fill^='url(http']")), "inline svg points nowhere outside itself");
  ok(await p.$eval(".first .answer a.img-ph", (a) => a.textContent === "old · img.example" && a.getAttribute("href") === "http://img.example/plain.png"), "an http: image stays a link to the browser");
  if (out) await shot(p, "panel-rich-media.png", await p.$eval(".first .answer h2:nth-of-type(3)", (h) => { const r = h.getBoundingClientRect(); return { x: 0, y: r.top + scrollY - 16, width: 640, height: 560 }; }));
  await p.click(".first .answer button.img-ph >> nth=0");
  await p.waitForSelector(".first .answer a.img-link img");
  await until(p, () => { const i = document.querySelector(".first .answer a.img-link img"); return !!i && i.complete && i.naturalWidth === 320; }, null, { what: "the clicked image to load" }).catch(() => {});   // (the checks below say what happened)
  await routed(p, barriers);
  ok(requests.length === 1 && requests[0] === "https://img.example/chart.png?q=secret", "the click loads that image, and only it: " + requests.join(" "));
  ok(await p.$eval(".first .answer a.img-link", (a) => a.target === "_blank" && a.querySelector("img").naturalWidth === 320 && a.querySelector("img").referrerPolicy === "no-referrer"),
    "the loaded image (no referrer) opens in the browser");

  // Math: KaTeX for $…$, $$…$$, \(…\), \[…\]; money and code stay as written
  const math = await p.$$eval(".first .answer .math", (l) => l.map((e) => [e.classList.contains("display"), !!e.querySelector(".katex")]));
  ok(math.length === 4 && math.every((m) => m[1]) && math.filter((m) => m[0]).length === 2, "four formulas drawn by KaTeX, two of them display: " + JSON.stringify(math));
  const prose = await p.$eval(".first .answer h2 + p", (e) => e.textContent);
  ok(prose.includes("It costs $5 and $10, or $5-$10 for both.") && prose.includes("$x$"), "currency and a code span aren't math: " + prose);
  ok(await p.$eval(".first .answer .code code", (c) => c.textContent.includes('"$5 and $10"  # $not math$') && !c.querySelector(".katex")), "code blocks aren't math");
  ok(await p.$eval("link[href$='katex.min.css']", (l) => !!l.sheet) && await p.evaluate(() => document.fonts.check("16px KaTeX_Main")), "KaTeX's stylesheet and fonts are local");

  // Lists, tasks, callout, details, kbd, footnotes
  ok(await p.$$eval(".first .answer ol > li > ul > li > ol > li", (l) => l.length === 1) && (await p.$$(".first .answer .task")).length === 3 && (await p.$$(".first .answer .task.done")).length === 1, "nested lists and task lists");
  ok(await p.$eval(".first .answer blockquote.callout[data-kind=warning] .callout-label", (e) => e.textContent === "Warning"), "a callout");
  ok(await p.$eval(".first .answer details summary", (e) => e.textContent === "More detail") && (await p.$$(".first .answer details kbd")).length === 2, "details / summary with kbd inside");
  const notes = await p.$$eval(".first .answer .footnote", (l) => l.map((e) => [e.dataset.fn, e.textContent]));
  ok(JSON.stringify(notes) === JSON.stringify([["1", "1 The first source."], ["note", "note A second note."]]) && (await p.$$(".first .answer sup.fn-ref")).length === 2, "footnotes: marks and notes (not lost as link definitions): " + JSON.stringify(notes));

  // Tables: a wide one scrolls sideways in its box, its header stays while it scrolls down
  const table = await p.$eval(".first .answer .table-wrap:has(th)", (w) => {
    const th = w.querySelector("th"), before = th.getBoundingClientRect().top;
    w.scrollTop = 400;
    const after = th.getBoundingClientRect().top;
    return { wide: w.scrollWidth > w.clientWidth + 50, tall: w.scrollHeight > w.clientHeight + 50, sticky: getComputedStyle(th).position, moved: Math.abs(after - before) };
  });
  ok(table.wide && table.tall && table.sticky === "sticky" && table.moved < 1, "wide table scrolls in its box, the header row stays: " + JSON.stringify(table));

  // Code blocks: Copy and Save (through Rondell's Save dialog)
  ok(await p.$$eval(".first .answer .code", (l) => l.every((b) => b.querySelector(".copy") && b.querySelector(".save"))), "every code block has Copy and Save");
  await p.click(".first .answer .code:has(.language-py) .save");
  let s = await saved(p);
  ok(s && s.name === "snippet.py" && Buffer.from(s.data, "base64").toString() === 'price = "$5 and $10"  # $not math$\nprint(price)\n', "Save sends the code and a name: " + JSON.stringify(s));

  // SVG: the image, sanitized (no script, handler or outside image), the code a click away
  const svg = await p.$eval(".first .answer .code .svg-view", (i) => ({ src: decodeURIComponent(i.src), w: i.naturalWidth, pre: i.parentElement.querySelector("pre").hidden }));
  ok(svg.src.startsWith("data:image/svg+xml") && svg.w === 240 && svg.pre && !/script|onclick|evil\.example/.test(svg.src), "an svg block draws as a sanitized image: " + svg.src.slice(0, 160));
  // [view, code] as drawn (computed display), so a view's own display can't keep it on screen when hidden
  const drawn = (box) => p.$eval(box, (b) => [b.querySelector(".svg-view, .html-view"), b.querySelector("pre")].map((e) => getComputedStyle(e).display !== "none").join());
  await p.click(".first .answer .code:has(.svg-view) .view");
  ok(await p.$eval(".first .answer .code:has(.svg-view)", (b) => b.querySelector(".svg-view").hidden && !b.querySelector("pre").hidden && b.querySelector(".view").textContent === "Image"), "Code shows the source, Image goes back");
  ok(await drawn(".first .answer .code:has(.svg-view)") === "false,true", "Code: the source is drawn, the image isn't");
  await p.click(".first .answer .code:has(.svg-view) .view");
  ok(await drawn(".first .answer .code:has(.svg-view)") === "true,false", "Image: the image is drawn, the source isn't");

  // HTML: a preview in a sandboxed frame, no scripts, nothing from the web (not even its refresh or images)
  await p.click(".first .answer .code:has(.language-html) .view");
  await p.waitForSelector(".first .answer .html-view");
  await poll(async () => { const f = p.frames().find((x) => x.parentFrame()); return !!f && await f.evaluate(() => !!document.querySelector("h1")).catch(() => false); }, { what: "the preview's page to load in its frame" });
  const frame = await p.$eval(".first .answer .html-view", (f) => ({ sandbox: f.getAttribute("sandbox"), doc: f.srcdoc }));
  ok(frame.sandbox === "" && frame.doc.includes(`content="default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:"`) && !/<script|http-equiv="refresh"/i.test(frame.doc), "preview: sandbox, its own policy, no script or refresh");
  const inner = await p.frames().find((f) => f.parentFrame()).evaluate(() => [document.querySelector("h1").textContent, getComputedStyle(document.querySelector("h1")).color, document.body.textContent.includes("ran")]).catch((e) => ["no frame " + e.message]);
  ok(inner[0] === "Preview" && inner[1] === "rgb(0, 128, 128)" && inner[2] === false, "the preview renders the page and its styles, its script didn't run: " + JSON.stringify(inner));
  await routed(p, barriers);   // (what its page asked for, if it asked, has been seen by now)
  ok(requests.length === 1, "the preview loaded nothing from the web: " + requests.join(" "));
  ok(await drawn(".first .answer .code:has(.language-html)") === "true,false", "Preview: the frame is drawn, the source isn't");
  await p.click(".first .answer .code:has(.language-html) .view");
  ok(await drawn(".first .answer .code:has(.language-html)") === "false,true", "Code: the source is drawn, the preview isn't");
  await p.click(".first .answer .code:has(.language-html) .view");
  if (out) await shot(p, "panel-rich-code.png", await p.$eval(".first .answer h2:nth-of-type(5)", (h) => { const r = h.getBoundingClientRect(); return { x: 0, y: r.top + scrollY - 16, width: 640, height: 820 }; }));

  // Players: a card for each, the player only after a click
  const cards = await p.$$eval(".first .answer .media-card", (l) => l.map((c) => [c.dataset.kind, c.querySelector(".mc-title").textContent, c.querySelector(".mc-host").textContent, c.parentElement.tagName]));
  ok(JSON.stringify(cards) === JSON.stringify([["youtube", "YouTube video", "www.youtube.com", "ARTICLE"], ["vimeo", "Design talk", "vimeo.com", "ARTICLE"], ["video", "Clip", "media.example", "LI"], ["audio", "Episode 1", "media.example", "LI"]]),
    "media cards (a bare link becomes its card; in a sentence it stays and the card follows): " + JSON.stringify(cards));
  ok(await p.$eval(".first .answer", (a) => a.textContent.includes("A talk: Design talk, worth it.")), "the sentence keeps its link");
  // In Rondell a new window is the browser (answer.rs); here it is a popup
  const popup = p.waitForEvent("popup", { timeout: 15000 }).catch(() => null);
  await p.click(".first .answer .media-card[data-kind=youtube] .mc-play");
  const yt = await popup;
  await poll(() => requests.includes("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=1m5s"), { what: "the popup's request for the video" }).catch(() => {});   // (the check says what was requested)
  ok(yt && requests.includes("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=1m5s") && !await p.$(".first .answer .media-card[data-kind=youtube] iframe"), "YouTube: the card opens the video in the browser, no player in the page: " + requests.join(" "));
  if (yt) await yt.close();
  await p.click(".first .answer .media-card[data-kind=vimeo] .mc-play");
  ok(await p.$eval(".first .answer .media-card[data-kind=vimeo] iframe", (f) => f.src === "https://player.vimeo.com/video/76979871?autoplay=1&dnt=1&h=abc123"), "Vimeo: the do-not-track player");
  await p.click(".first .answer .media-card[data-kind=video] .mc-play");
  await p.click(".first .answer .media-card[data-kind=audio] .mc-play");
  ok(await p.$eval(".first .answer .media-card[data-kind=video] video", (v) => v.controls && v.src === "https://media.example/clip.mp4") &&
    await p.$eval(".first .answer .media-card[data-kind=audio] audio", (v) => v.controls && v.src === "https://media.example/ep1.mp3"), "video and audio files: the page's own players");
  await poll(() => ["https://player.vimeo.com/video/76979871?autoplay=1&dnt=1&h=abc123", "https://media.example/clip.mp4", "https://media.example/ep1.mp3"].every((u) => requests.includes(u)), { what: "the three players to be requested" }).catch(() => {});   // (the check says what was requested)
  await routed(p, barriers);   // (and nothing else, once everything asked for has been seen)
  ok(["https://player.vimeo.com/video/76979871?autoplay=1&dnt=1&h=abc123", "https://media.example/clip.mp4", "https://media.example/ep1.mp3"]
    .every((u) => requests.includes(u)) && !requests.some((u) => /evil\.example/.test(u)), "each click loaded its player; nothing else: " + requests.join(" "));
  if (out) await shot(p, "panel-rich-playing.png", await p.$eval(".first .answer .media-card[data-kind=vimeo]", (c) => { const r = c.getBoundingClientRect(); return { x: 0, y: r.top + scrollY - 40, width: 640, height: 520 }; }));

  // Files: a data: link is a Save chip (name, size); a data: image shows at once and opens larger
  const chips = await p.$$eval(".first .answer button.file-chip", (l) => l.map((c) => c.textContent));
  ok(JSON.stringify(chips) === JSON.stringify(["report.csv8 B", "file.txt11 B"]), "data: links are Save chips with name and size: " + JSON.stringify(chips));
  await p.click(".first .answer button.file-chip >> nth=1");
  s = await saved(p);
  ok(s.name === "file.txt" && Buffer.from(s.data, "base64").toString() === "hello world", "a chip saves its file through Rondell");
  ok(await p.$eval(".first .answer img.data-img[alt=dot]", (i) => i.complete && i.naturalWidth === 1), "a data: image shows at once");
  // CSP: a frame from anywhere but Vimeo's player is refused
  const blocked = await p.evaluate(() => new Promise((res) => {
    document.addEventListener("securitypolicyviolation", (e) => res(e.violatedDirective + " " + e.blockedURI), { once: true });
    document.body.appendChild(Object.assign(document.createElement("iframe"), { src: "https://evil.example/frame" }));
    setTimeout(() => res("not blocked"), 1500);
  }));
  ok(/^frame-src https:\/\/evil\.example/.test(blocked), "the CSP refuses other frames: " + blocked);
  await p.close();

  // Images the model made: shown at once between their text, larger on a click, saved through Rondell; other files are chips
  p = await open(MADE);
  ok(await p.$$eval(".first .answer > *", (l) => l.map((e) => e.tagName + (e.className ? "." + e.className : "")).join() === "P,DIV.media-pic,P,BUTTON.file-chip"), "the made image sits between its text, the file after: " +
    await p.$$eval(".first .answer > *", (l) => l.map((e) => e.tagName + "." + e.className).join()));
  ok((await p.textContent(".first .answer .file-chip")) === "file.pdf8 B", "a made file is a Save chip");
  // Its Copy and Save: icons named for a screen reader, no captions; neither opens the larger view
  const picActs = await p.$$eval(".first .media-pic .media-acts button", (l) => l.map((b) => [b.getAttribute("aria-label"), b.textContent.trim(), !!b.querySelector("svg")]));
  ok(JSON.stringify(picActs) === JSON.stringify([["Copy picture", "", true], ["Save picture", "", true]]), "a picture's buttons: " + JSON.stringify(picActs));
  await p.click(".pic-copy");
  await p.waitForSelector(".pic-copy.done");
  ok((await msgs(p)).includes("copypic:" + JSON.stringify({ data: PX })), "Copy sends the picture to Rondell");
  await p.click(".pic-save");
  s = await saved(p);
  ok(s.name === "image.png" && s.data === PX, "Save saves it through Rondell: " + (s && s.name));
  ok(!(await p.$(".lightbox")), "the buttons don't open the larger view");
  // A file too large for the page: a card with its name and size, and the buttons that act on the file
  const bigPage = await open(Object.assign({}, MADE, { parts: [{ t: "", c: [], m: { mime: "image/png", name: "Generated.png", size: 21000000, made: "made 1.png" } }] }));
  ok((await bigPage.textContent(".first .answer .media-card")) === "Generated.png20.0 MB" && !(await bigPage.$(".first .answer img")) && (await bigPage.$$(".first .answer .made-act")).length === 3, "a picture kept in a file: " +
    await bigPage.textContent(".first .answer"));
  await bigPage.close();
  await p.click(".first .answer img.data-img");
  ok(await p.$eval(".lightbox img", (i) => i.src.startsWith("data:image/png")), "a click opens it larger");
  await p.click(".lightbox .lb-save");
  s = await saved(p);
  ok(s.name === "image.png" && s.data === PX, "Save in the larger view: " + (s && s.name));
  await p.keyboard.press("Escape");
  ok(!(await p.$(".lightbox")) && !(await msgs(p)).includes("close"), "Escape closes the larger view, not the panel");
  await p.click(".copy-answer");
  await p.waitForSelector(".copy-answer.done");
  ok((await p.evaluate(() => navigator.clipboard.readText())) === "Here is the cat:Want another?", "Copy takes the text, not the image's data");
  if (out) {
    // A visible stand-in for the made image
    const art = await p.evaluate(() => {
      const c = Object.assign(document.createElement("canvas"), { width: 480, height: 270 }), g = c.getContext("2d");
      const grad = g.createLinearGradient(0, 0, 480, 270);
      grad.addColorStop(0, "#3d5a80");
      grad.addColorStop(1, "#ee6c4d");
      g.fillStyle = grad;
      g.fillRect(0, 0, 480, 270);
      g.fillStyle = "#fff";
      g.font = "bold 36px Arial";
      g.textAlign = "center";
      g.fillText("Generated image", 240, 148);
      return c.toDataURL("image/png").split(",")[1];
    });
    const q = await open(Object.assign({}, MADE, { parts: MADE.parts.map((x) => (x.m && x.m.mime === "image/png" ? { t: "", c: [], m: { mime: "image/png", data: art } } : x)) }));
    await shot(q, "panel-rich-made.png", { x: 0, y: 0, width: 640, height: 520 });
    await q.close();
  }
  await p.close();

  // Streaming: a made image arrives as a "media" push between text deltas
  p = await open({ kind: "pending", question: "Draw a cat", context: "", files: [], label: "Quick Search · Gemini", created: new Date().toISOString(), nonce: "s1", deadline: Date.now() + 600000, provider: "Gemini" });
  const op = (o) => Object.assign({ cmd: "qs-stream", file: "a.html", nonce: "s1" }, o);
  await p.evaluate((ops) => window.qsStream(ops), [op({ op: "delta", t: "Here:" }), op({ op: "media", m: { mime: "image/png", data: PX } }), op({ op: "delta", t: " Done." })]);
  await until(p, () => [...document.querySelectorAll(".first .answer.streaming > *")].map((e) => e.tagName).join() === "P,DIV,P", null, { what: "the pushed image to be drawn between its text (in the next frame)" }).catch(() => {});   // (the check says what is there)
  ok(await p.$$eval(".first .answer.streaming > *", (l) => l.map((e) => e.tagName).join() === "P,DIV,P"), "a pushed image shows while the turn streams");
  await p.evaluate((ops) => window.qsStream(ops), [op({ op: "delta", t: " Also $x^2$ and ![w](https://img.example/w.png)" })]);
  await until(p, () => !!document.querySelector(".first .answer.streaming .katex") && !!document.querySelector(".first .answer.streaming button.img-ph"), null, { what: "the math and the image box to be drawn while streaming" }).catch(() => {});   // (the check says what is there)
  ok(await p.$(".first .answer.streaming .katex") && await p.$(".first .answer.streaming button.img-ph"), "math and image boxes while streaming");
  await p.close();

  // The look, dark and light
  if (out) {
    for (const theme of ["dark", "light"]) {
      p = await open(Object.assign({}, BASE, { parts: [{ t: [RICH[0], RICH[1], "## Media\n\n![Sales chart](https://img.example/chart.png)\n\nhttps://www.youtube.com/watch?v=dQw4w9WgXcQ\n\n- [Episode 1](https://media.example/ep1.mp3)",
        "[report.csv](data:text/csv;base64,YSxiCjEsMgo=)\n\n" + WIDE.split("\n").slice(0, 8).join("\n")].join("\n\n"), c: [] }] }), { theme });
      await p.waitForSelector(".first .answer .katex");
      await p.addStyleTag({ content: `html.panel body { background: ${theme === "light" ? "#f3f1ec" : "#1c1b1a"}; }` });
      await shot(p, theme === "dark" ? "panel-rich.png" : "panel-rich-light.png");
      await p.close();
    }
  }

  // Diagrams load nothing either, not while mermaid lays them out (an <img>, <input type=image> or SVG feImage label, an
  // image shape's new Image(), a classDef's url() after a no-break space), and labels keep their text and formatting. The
  // last one is a plain flowchart: mermaid renders one at a time, so once it is drawn the others are done (drawn, or their
  // source left)
  requests.length = 0;
  const mer = (s) => "```mermaid\n" + s + "\n```";
  p = await open(Object.assign({}, BASE, { parts: [{ t: [
    mer(`flowchart LR\nA["<img src='https://evil.example/m1.png'>"]`),
    mer(`flowchart LR\nA@{ img: "https://evil.example/m2.png" }`),
    mer("stateDiagram-v2\n  s1\n classDef evil background-image:url(https://evil.example/m3.png)\n  class s1 evil"),
    mer(`flowchart LR\nA["<input type='image' src='https://evil.example/m4.png'>"]`),
    mer(`flowchart LR\nA["<svg><filter id=z><feImage href='https://evil.example/m5.png'/></filter><rect filter='url(#z)'/></svg>"]`),
    mer("flowchart LR\nP[\"C:\\Users\\me\"] --> M[\"`**Bold** text`\"] --> L[\"line one<br>line two\"]"),
    mer("sequenceDiagram\nAlice->>Bob: Hello<br>there"),
    mer("classDiagram\nclass Animal{\n+List~int~ ids\n}"),
    mer("flowchart LR\nA[Sentinel] --> B[End]"),
  ].join("\n\n"), c: [] }] }));
  await until(p, () => [...document.querySelectorAll(".first .answer .diagram")].some((d) => /Sentinel/.test(d.textContent)), null, { what: "the plain flowchart to be drawn" });
  await routed(p, barriers);
  const asked = (f) => requests.filter((u) => u.includes(f)).join(" ");
  ok(!asked("m1.png"), "a diagram's <img> label loads nothing: " + asked("m1.png"));
  ok(!asked("m2.png"), "a diagram's image shape loads nothing: " + asked("m2.png"));
  ok(!asked("m3.png"), "a diagram's classDef after a no-break space loads nothing: " + asked("m3.png"));
  ok(!asked("m4.png"), "a diagram's <input type=image> label loads nothing: " + asked("m4.png"));
  ok(!asked("m5.png"), "a diagram's SVG feImage label loads nothing: " + asked("m5.png"));
  const labels = await p.$$eval(".first .answer .diagram svg", (l) => l.map((s) => [...s.children].filter((e) => e.tagName !== "style").map((e) => e.textContent).join(" ")));
  ok(labels.some((t) => t.includes("C:\\Users\\me")), "a diagram label keeps its backslashes: " + JSON.stringify(labels));
  ok(labels.some((t) => /Bold text/.test(t) && !t.includes("**") && /line one/.test(t) && /line two/.test(t)), "a flowchart with a Markdown string and a <br> label still draws: " + JSON.stringify(labels));
  ok(labels.some((t) => /Hello/.test(t) && /there/.test(t)) && labels.some((t) => t.includes("List<int>")), "sequence and class diagrams still draw: " + JSON.stringify(labels));
  ok(await p.$$eval(".first .answer .diagram", (l) => l.some((d) => /Sentinel/.test(d.textContent) && d.firstElementChild.tagName === "svg")), "a plain flowchart still draws as a .diagram SVG");
  ok(!requests.length, "no diagram loads anything from the web: " + requests.join(" "));
  await p.close();

  // Inline SVG: an attribute that could spell url() with a CSS escape, or load through image-set(), is dropped
  requests.length = 0;
  p = await open(Object.assign({}, BASE, { parts: [{ t: `Masked <svg width="10" height="10"><rect width="10" height="10" mask="u\\72l(https://evil.example/s1.svg#a)"/></svg>` +
    ` and filtered <svg width="10" height="10"><rect width="10" height="10" filter="image-set('https://evil.example/s2.png' 1x)"/></svg>.`, c: [] }] }));
  await routed(p, barriers);
  const rects = await p.$$eval(".first .answer svg rect", (l) => l.map((r) => [r.getAttribute("mask"), r.getAttribute("filter")]));
  ok(rects.length === 2 && rects[0][0] === null, "a CSS-escaped url() in an inline SVG attribute is dropped: " + JSON.stringify(rects));
  ok(rects.length === 2 && rects[1][1] === null, "an image-set() in an inline SVG attribute is dropped: " + JSON.stringify(rects));
  ok(!requests.length, "the inline SVG loads nothing: " + requests.join(" "));
  await p.close();

  ok(!errors.length, "no page errors: " + errors.join("; "));
  await browser.close();
  console.log(n + " checks passed");
})().catch((e) => { console.error(e); process.exit(1); });
