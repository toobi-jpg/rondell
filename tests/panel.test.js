// The chat panel's page: QuickSearch/template.html in Chromium (text size, Copy, history search and delete). What
// the answer turns write and send is tested in Rust: src/core/answers/tests.rs.
// node tests/panel.test.js [out dir]   (out dir: screenshots). The page's libraries and fonts are QuickSearch/lib,
// served at qs.localhost/lib like Rondell does; any other request fails the test (no external URLs), except
// favicons from Google's favicon service, answered here with stand-ins (or refused, to show the letter fallback).
const fs = require("fs"), path = require("path");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// --- The page in Chromium ---
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { until, settled, pause } = require("./lib/wait");
const out = process.argv[2];
const template = fs.readFileSync(path.join(__dirname, "..", "QuickSearch", "template.html"), "utf8");
const LIBDIR = path.join(__dirname, "..", "QuickSearch", "lib");
const LIB = true;
const MIME = { js: "text/javascript", woff2: "font/woff2", css: "text/css" };
const pageHtml = (data, look) => template.replace("__QS_DATA__", JSON.stringify(data).replace(/</g, "\\u003c"))
  .replace("__QS_VIEW__", look.view || "advanced").replace("__QS_THEME__", look.theme || "dark").replace("__QS_SIZE__", look.size || "m")
  // panel.font, attribute-escaped as answer.rs fills it (no font: the mark stays, as unset)
  .replace("__QS_FONT__", () => (look.font === undefined ? "__QS_FONT__" : look.font.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;")))
  .replace("__QS_FAVICONS__", look.favicons || "on");   // panel.favicons

const ANSWER = {
  kind: "answer", provider: "Claude", question: "How do I debounce a search box in JavaScript?", context: "", files: [],
  label: "Quick Search · Haiku", created: "2026-10-12T09:41:00", requestedModel: "claude-haiku-5-5", effort: "medium", followup: true,
  elapsedMs: 4200, error: "", model: "claude-haiku-5-5", stop: "end_turn",
  queries: [{ query: "javascript debounce input best practice", results: [0, 1, 2], error: "" }],
  sources: [{ url: "https://developer.mozilla.org/en-US/docs/Web/API/setTimeout", title: "setTimeout() global function", host: "developer.mozilla.org", age: "" },
    { url: "https://www.freecodecamp.org/news/javascript-debounce-example/", title: "Debounce – How to Delay a Function in JavaScript", host: "freecodecamp.org", age: "" },
    { url: "https://lodash.com/docs/#debounce", title: "Lodash Documentation", host: "lodash.com", age: "" }],
  parts: [
    { t: "Wrap the handler so it only runs once typing pauses for a moment, usually **200–300 ms**.", c: [1] },
    { t: "\n\n## A small helper\n\n```js\nfunction debounce(fn, ms = 250) {\n  let t;\n  return (...args) => {\n    clearTimeout(t);\n    t = setTimeout(() => fn(...args), ms);\n  };\n}\n```\n\n## Good to know\n\n- Each keystroke resets the timer, so only the last one fires.\n- Cancel stale requests with an `AbortController`.", c: [] },
  ],
  usage: { input: 5400, cached: 0, output: 380, searches: 1, usd: 0.0021 },
  followups: [{ question: "And with React?", created: "2026-10-12T09:42:10", elapsedMs: 2100, error: "", model: "claude-haiku-5-5", stop: "end_turn",
    queries: [], sources: [], parts: [{ t: "Keep the debounced function stable with `useMemo`, and clear its timer in the effect cleanup.", c: [] }],
    usage: { input: 6100, cached: 5300, output: 120, searches: 0, usd: 0.0004 } }],
};
// Titles and summaries come from answers.db (the small model's, else the question's start); an older line has neither
const INDEX = { kind: "index", entries: [
  { file: "2026-10-12 094100 How do I debounce.html", question: "How do I debounce a search box in JavaScript?", label: "Quick Search · Haiku", created: "2026-10-12T09:41:00", files: [], sources: 3, usd: 0.0025, followups: 1,
    title: "Debouncing a search box", summary: "Wrap the handler in a 250 ms timer that each keystroke resets; in React, keep the debounced function stable with useMemo." },
  { file: "2026-10-11 181500 Rust lifetimes.html", question: "Why does Rust need lifetime annotations here?", label: "Quick Search · Sonnet", created: "2026-10-11T18:15:00", files: ["main.rs"], sources: 0, usd: 0.012,
    title: "Rust lifetime annotations", summary: "The compiler can't tell which input a returned reference borrows from, so the signature has to say." },
  { file: "2026-10-10 080200 Euro rate.html", question: "What's the EUR to USD rate today?", label: "Quick Search · Gemini", created: "2026-10-10T08:02:00", files: [], sources: 5, usd: null,
    title: "What's the EUR to USD rate today?", summary: "" },
  { file: "2026-10-09 220000 Bread.html", question: "Sourdough starter smells like acetone, is it ruined?", label: "Quick Search · Haiku", created: "2026-10-09T22:00:00", files: [], sources: 4, usd: 0.0019 },
] };

// Stand-in favicons (the test has no network): a site's colour and letter, as Google's favicon service would send an icon
const FAVICONS = { "developer.mozilla.org": ["#000", "M"], "freecodecamp.org": ["#0a0a23", "f"], "lodash.com": ["#3492ff", "_"], "react.dev": ["#23272f", "R"] };
const favicon = (route, u, list) => {
  const host = u.searchParams.get("domain"), f = FAVICONS[host];
  list.push(host);
  if (!f) return route.abort();
  return route.fulfill({ contentType: "image/svg+xml", body: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" fill="${f[0]}"/>` +
    `<text x="32" y="46" font-family="Arial" font-weight="700" font-size="40" fill="#fff" text-anchor="middle">${f[1]}</text></svg>` });
};

// The panel's acrylic and its Slint header (PanelHeader: title, History, close) aren't part of the page: drawn behind it
// for the screenshots
const BACKDROP = (theme, title) => {
  const ink = theme === "light" ? "#73726c" : "#87867f", x = theme === "light" ? "#3d3d3a" : "#c2c0b6";
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="80" height="30" fill="none" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">` +
    `<g transform="translate(8 8) scale(.583)" stroke="${ink}"><path d="M12 4a8 8 0 100 16 8 8 0 000-16zM12 8v4.5l3 1.5"/></g>` +
    `<g transform="translate(48 8) scale(.583)" stroke="${x}"><path d="M6 6l12 12M18 6L6 18"/></g></svg>`;
  return `
  html.panel body { background: ${theme === "light" ? "#f3f1ec" : "#1c1b1a"}; }
  html.panel main { padding-top: 66px !important; }
  html.panel body::before { content: ${JSON.stringify(title)}; position: absolute; z-index: 4; inset: 0 0 auto 0; height: 56px; display: flex; align-items: center;
    padding: 0 22px; font: 600 13.5px "Segoe UI", system-ui, sans-serif; color: ${theme === "light" ? "#141413" : "#faf9f5"}; background: inherit; }
  html.panel body::after { content: ""; position: absolute; z-index: 4; top: 13px; right: 10px; width: 80px; height: 30px;
    background: url('data:image/svg+xml,${encodeURIComponent(svg)}'); }`;
};

(async () => {
  const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
  const ctx = await browser.newContext({ viewport: { width: 640, height: 900 } });
  await ctx.grantPermissions(["clipboard-read", "clipboard-write"], { origin: "http://qs.localhost" });
  let served = {};
  await ctx.route("**/*", (route) => {
    const u = new URL(route.request().url());
    if (u.hostname === "qs.localhost") {
      const rel = decodeURIComponent(u.pathname.slice(1));
      if (rel.startsWith("lib/")) {
        const f = path.join(LIBDIR, rel.slice(4));
        return fs.existsSync(f) ? route.fulfill({ path: f, contentType: MIME[f.split(".").pop()] }) : route.fulfill({ status: 404, body: "" });
      }
      const body = served[rel];
      return body ? route.fulfill({ contentType: "text/html", body }) : route.fulfill({ status: 404, body: "" });
    }
    if (u.hostname === "www.google.com" && u.pathname === "/s2/favicons") return favicon(route, u, favicons);
    external.push(u.href);
    return route.abort();
  });
  const errors = [], external = [], favicons = [];
  const open = async (data, look = {}, ipc = true, file = "a.html", clock = false) => {
    served = { [file]: pageHtml(data, look) };
    const p = await ctx.newPage();
    p.on("pageerror", (e) => errors.push(e.message));
    if (clock) await p.clock.install();   // (the context's clock, running as usual: the pages opened after this one run on it too)
    if (ipc) await p.addInitScript(() => { window.__msgs = []; window.ipc = { postMessage: (m) => window.__msgs.push(m) }; });
    await p.goto("http://qs.localhost/" + encodeURIComponent(file) + "?panel&shown");
    await p.waitForSelector("main > *");
    return p;
  };
  const msgs = (p) => p.evaluate(() => window.__msgs);
  const shot = async (p, name, look, question, hover, click) => {
    if (!out) return;
    fs.mkdirSync(out, { recursive: true });
    await p.addStyleTag({ content: BACKDROP(look.theme || "dark", question) });
    // As tall as the page, so the sticky composer sits at its end like in the panel
    await p.setViewportSize({ width: 640, height: Math.max(600, await p.evaluate(() => document.documentElement.scrollHeight)) });
    if (hover) await p.hover(hover); else await p.mouse.move(0, 0);
    if (click) { await p.click(click); await p.mouse.move(0, 0); }   // e.g. a Copy button in its "Copied" state
    await settled(p);
    await p.screenshot({ path: path.join(out, name) });
    await p.setViewportSize({ width: 640, height: 900 });
  };

  // Text size: Medium is the default (15-16 px); the panel restyles live
  let p = await open(ANSWER, { theme: "dark", size: "m" }, true, "a.html", true);
  const fontPx = () => p.$eval(".answer", (e) => parseFloat(getComputedStyle(e).fontSize));
  const m = await fontPx();
  ok(m >= 14.5 && m <= 16.5, "medium answer text is 15-16 px: " + m);
  await p.evaluate(() => window.qsLook("advanced", "xl"));
  ok(Math.abs((await fontPx()) - m * 1.25) < 0.6, "XL is 1.25x");
  await p.evaluate(() => window.qsLook("advanced", "s"));
  ok((await fontPx()) < m, "S is smaller");
  await p.evaluate(() => window.qsLook("advanced", "m"));
  ok(await p.$eval("html", (e) => getComputedStyle(e).getPropertyValue("--accent").trim() === "#eeeae3"), "accent is near-white #eeeae3");
  const sendBg = () => p.$eval(".composer .send", (e) => getComputedStyle(e).backgroundColor);
  ok(await p.$eval(".composer .send", (e) => e.disabled) && (await sendBg()) === "rgb(238, 234, 227)", "empty composer: send is still the accent fill");
  await p.fill(".composer textarea", "x");
  await settled(p);   // (the button's colours transition)
  ok((await sendBg()) === "rgb(238, 234, 227)" && (await p.$eval(".composer .send", (e) => getComputedStyle(e).color)) === "rgb(20, 19, 17)", "send button: the accent with dark ink");
  ok(await p.$eval(".composer textarea", (e) => /^"?Geist/.test(getComputedStyle(e).fontFamily)), "the composer in Geist");
  // the composer wears the question bubble's fill over its opaque bar, so it reads as light as the bubble above it
  const fills = await p.evaluate(() => [getComputedStyle(document.querySelector(".composer")), getComputedStyle(document.querySelector(".prompt"))].map((c) => [c.backgroundImage, c.backgroundColor]));
  ok(fills[0][0].startsWith(`linear-gradient(${fills[1][1]}, ${fills[1][1]})`) && fills[0][1] === "rgb(18, 18, 18)", "the composer: the bubble's fill over the bar, opaque: " + JSON.stringify(fills));
  ok(await p.$eval(".copy-answer", (e) => /^"?Geist/.test(getComputedStyle(e).fontFamily) && getComputedStyle(e).fontWeight === "600"), "buttons in Geist 600");
  const face = (s) => p.$eval(s, (e) => { const c = getComputedStyle(e); return /^"?Geist/.test(c.fontFamily) + "," + c.fontWeight; });
  ok((await face(".answer")) === "true,400" && (await face(".answer h2")) === "true,600" && (await face(".answer strong")) === "true,600", "the answer in Geist 400, its headings and bold 600");
  // only the prose is 400: what isn't prose stays 500
  const wq = await open({ ...ANSWER, parts: [{ t: "A paragraph with `inline`.\n\n- An item\n\n> A quote\n\n| A | B |\n| --- | --- |\n| c | d |\n\n```js\nlet a;\n```\n\nhttps://www.youtube.com/watch?v=dQw4w9WgXcQ", c: [] }], followups: [] }, { theme: "dark", size: "m" }, true, "w.html");
  await wq.waitForSelector(".answer .code-head .copy");
  await wq.waitForSelector(".answer .media-card");
  const weights = await wq.evaluate(() => ["p", "li", "blockquote p", "p code", "td", ".code-head span", ".code-head .copy", ".code pre code", ".media-card .mc-host"].map((s) => s + " " + getComputedStyle(document.querySelector(".answer " + s)).fontWeight).join());
  ok(weights === "p 400,li 400,blockquote p 400,p code 500,td 500,.code-head span 500,.code-head .copy 500,.code pre code 500,.media-card .mc-host 500", "only prose is 400: " + weights);
  await wq.close();
  ok(await p.$eval(".answer", (e) => { const c = getComputedStyle(e); return Math.abs(parseFloat(c.lineHeight) - parseFloat(c.fontSize) * 1.6) < 0.1; }), "answer line height 1.6");
  ok(await p.$eval("html", (e) => getComputedStyle(e).getPropertyValue("--ring").trim() === "#121212"), "panel --ring: Ink.panel-ring");
  await p.fill(".composer textarea", "");
  ok(await p.$eval("html", (e) => e.dataset.font === "__QS_FONT__" && !e.style.getPropertyValue("--answer-font")), "an unfilled font mark keeps Geist");

  // Font (panel.font): data-font sets --answer-font as one quoted family, answer text only; qsLook switches it live; a
  // name shaped like CSS stays a string; empty, the mark or Geist keep the template's
  ok(/http-equiv="Content-Security-Policy" content="default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: https:; media-src blob: https:; frame-src https:\/\/player\.vimeo\.com; connect-src 'self'; font-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'">/.test(template), "the template's CSP meta is unchanged");
  const fam = (fp, s) => fp.$eval(s, (e) => getComputedStyle(e).fontFamily);
  const ansVar = (fp) => fp.$eval("html", (e) => e.style.getPropertyValue("--answer-font"));
  let fp = await open(ANSWER, { theme: "dark", font: "Georgia" }, true, "f.html");
  ok((await ansVar(fp)).startsWith('"Georgia"') && /^"?Georgia/.test(await fam(fp, ".answer")) && /^"?Georgia/.test(await fam(fp, ".answer h2")), "data-font Georgia: the answer and its headings in Georgia: " + (await ansVar(fp)));
  ok(/^"?Geist/.test(await fam(fp, ".copy-answer")) && /^"?Geist/.test(await fam(fp, ".prompt")) && /^"?Geist/.test(await fam(fp, ".composer textarea")), "buttons, questions and the composer stay Geist");
  await fp.evaluate(() => window.qsLook("advanced", "m", "Source Serif 4"));
  ok(/^"?Source Serif 4/.test(await fam(fp, ".answer")), "qsLook switches the font live");
  await fp.evaluate(() => window.qsLook("advanced", "l"));
  ok(/^"?Source Serif 4/.test(await fam(fp, ".answer")), "qsLook without a font keeps it");
  for (const bad of ["", "  ", "__QS_FONT__", "Geist", "a\nb", "x".repeat(101), 42, null]) {
    await fp.evaluate((v) => { window.qsLook("advanced", "m", "Source Serif 4"); window.qsLook("advanced", "m", v); }, bad);
    ok(!(await ansVar(fp)) && /^"?Geist/.test(await fam(fp, ".answer")), "qsLook " + JSON.stringify(bad) + ": Geist");
  }
  await fp.evaluate(() => window.qsLook("advanced", "m", "Georgia"));
  await shot(fp, "answer-font-page-georgia.png", { theme: "dark" }, ANSWER.question);
  await fp.close();
  const INJ = 'x"; } body { background: url(http://e/) } .a{';
  const before = external.length;
  fp = await open(ANSWER, { theme: "dark", font: INJ }, true, "i.html");
  const look = () => fp.evaluate(() => [getComputedStyle(document.body).backgroundImage, document.styleSheets.length, document.querySelectorAll("style").length].join());
  const clean = await look();
  ok((await ansVar(fp)) === '"x\\"; } body { background: url(http://e/) } .a{", "Geist", system-ui, sans-serif' && clean.startsWith("none,"), "an injection-shaped name is one quoted string; the body's background untouched: " + (await ansVar(fp)) + " " + clean);
  ok(/Geist/.test(await fam(fp, ".answer")) && !/^"?Geist/.test(await fam(fp, ".answer")), "the answer lists the odd name first and falls to Geist: " + (await fam(fp, ".answer")));
  await fp.evaluate((v) => window.qsLook("advanced", "m", v), INJ);
  ok((await look()) === clean && external.length === before, "through qsLook too: no new style, no request");
  await fp.close();

  // Bubbles: every question in a bubble, the model above each answer, sources and
  // stats by Copy, no timestamps, no eyebrow (the native header has the title, History and close), no footer
  ok(!(await p.$(".eyebrow")), "panel: no eyebrow row");
  ok((await msgs(p)).includes("title:" + ANSWER.question) && !(await msgs(p)).some((m) => /^title:.*(Haiku|Quick Search)/.test(m)), "panel: the header's title is the conversation's (its first question), not the label or model");
  const bubbles = await p.$$eval(".prompt", (l) => l.map((e) => { const s = getComputedStyle(e), r = e.getBoundingClientRect();
    return { bg: s.backgroundColor, radius: s.borderRadius, size: s.fontSize, color: s.color, right: Math.round(r.right), text: e.textContent }; }));
  ok(bubbles.length === 2 && bubbles[0].text === ANSWER.question && bubbles[1].text === "And with React?", "the first question and the follow-up are bubbles");
  ok(bubbles.every((b) => b.bg === "rgba(238, 234, 227, 0.1)" && b.color === "rgb(237, 235, 231)"), "bubbles: accent-soft fill, t1 text: " + bubbles[0].bg);
  ok(bubbles[0].radius === bubbles[1].radius && bubbles[0].size === bubbles[1].size && bubbles[0].right === bubbles[1].right, "first and follow-up bubbles look the same");
  ok(await p.$eval("main", (m, right) => Math.abs(m.getBoundingClientRect().right - parseFloat(getComputedStyle(m).paddingRight) - right) < 2, bubbles[0].right), "bubbles sit on the right");
  ok(!/\b\d{1,2}:\d{2}\b|Oct 2026/.test(await p.textContent("main")), "no timestamps in the turns");
  ok(!(await p.textContent("main")).includes("Searched the web"), "no 'Searched the web'");
  const rows = await p.$$eval(".model-row", (l) => l.map((e) => [e.querySelector(".nm").textContent, e.querySelector(".logo path")?.getAttribute("fill"), !!e.querySelector(".sources-btn")]));
  ok(rows.length === 2 && rows.every((r) => r[0] === "Haiku" && r[1] === "#D97757" && !r[2]), "a model row (Claude logo, Haiku) above each answer, nothing else in it");
  ok(await p.$eval(".first .model-row", (e) => e.nextElementSibling.matches(".answer")), "the model row comes right before the answer");
  ok(await p.$(".first .actions > .sources-btn"), "sources sit in the row under the answer");
  ok((await p.$$(".sources-btn .stack i")).length === 3, "three site icons");
  ok((await p.textContent(".sources-btn")).trim() === "mfl3 sources", "plain '3 sources' after the icons (letters under the favicons)");
  ok(await p.$eval(".sources-btn", (b) => { const s = getComputedStyle(b); return s.borderTopWidth === "0px" && s.backgroundColor === "rgba(0, 0, 0, 0)"; }), "no box around the sources");
  ok(await p.$$eval(".sources-btn .stack i", (l) => l.every((i) => i.offsetWidth === 16 && i.offsetHeight === 16) && parseFloat(getComputedStyle(l[1]).marginLeft) <= -6), "16 px icons, overlapping");
  const favsIn = () => { const l = [...document.querySelectorAll(".sources-btn .stack img")]; return l.length === 3 && l.every((i) => i.naturalWidth > 0 && /^https:\/\/www\.google\.com\/s2\/favicons\?domain=/.test(i.src)); };
  await until(p, favsIn, null, { what: "the three favicons to load" }).catch(() => {});   // (the check says what is there)
  ok(await p.$$eval(".sources-btn .stack img", (l) => l.length === 3 && l.every((i) => i.naturalWidth > 0 && /^https:\/\/www\.google\.com\/s2\/favicons\?domain=/.test(i.src))), "the sites' favicons, from Google's favicon service");
  ok(favicons.includes("lodash.com"), "favicon asked for by host");
  ok(!(await msgs(p)).includes("engaged"), "a panel that wasn't clicked isn't engaged");
  await p.click(".sources-btn");
  ok((await msgs(p)).includes("engaged"), "a click in the page engages the panel (a click outside then closes it)");
  ok(await p.isVisible(".sources-panel .src:has-text('Lodash Documentation')"), "'3 sources' opens the sources");
  ok(await p.$eval(".first .actions", (a) => a.nextElementSibling.matches(".sources-panel:not([hidden])")), "the list opens under the row");
  await p.click(".sources-btn");
  ok(!(await p.$("footer")), "no footer");
  const metas = await p.$$eval(".turn-meta", (l) => l.map((e) => [e.textContent, e.title]));
  ok(metas[0][0] === "4.2 s · 5.4k in / 0.4k out · ≈ <$0.01", "first stats: time, tokens, cost (the model is above): " + metas[0][0]);
  ok(metas[1][0] === "2.1 s · 5.3k cached · ≈ <$0.01", "follow-up stats: cache reads: " + metas[1][0]);
  ok(metas[0][1].includes("effort medium") && metas[0][1].includes("1 search") && metas[1][1].includes("6.1k in (5.3k cached)"), "full stats on hover");
  ok(await p.$$eval(".actions", (l) => l.every((a) => { const mid = (e) => e.getBoundingClientRect().top + e.offsetHeight / 2, [c, ...rest] = a.children;
    return rest.every((e) => Math.abs(mid(c) - mid(e)) < 2); })), "Copy, sources and stats on one row");
  ok(await p.$eval(".first .actions", (a) => [...a.children].map((e) => e.className).join() === "icon-btn copy-answer,sources-btn,turn-meta"), "order: Copy, sources, stats");
  const accentText = await p.$eval("html", (e) => getComputedStyle(e).getPropertyValue("--accent-text").trim());
  ok(accentText === "#eeeae3", "dark accent text");
  ok(await p.$eval(".answer ul > li", (e) => getComputedStyle(e, "::before").backgroundColor) === "rgb(136, 134, 131)", "bullets in t3");
  ok(await p.$eval(".answer a.cite", (e) => { const s = getComputedStyle(e); return s.color === "rgb(237, 235, 231)" && s.textDecorationLine === "underline" && s.backgroundColor === "rgba(0, 0, 0, 0)" && /0\.3\)$|30%|0\.298/.test(s.textDecorationColor); }), "citations: t1, underlined at 30 %, no chip");
  ok(!(await p.$(".answer .num")), "numbers stay upright");
  if (LIB) ok(await p.$eval(".answer .hljs-keyword", (e) => { const s = getComputedStyle(e), c = getComputedStyle(e.closest("code")); return s.color === "rgb(237, 235, 231)" && s.fontWeight === "600" && c.color === "rgb(155, 153, 149)"; }), "code: keywords t1 at 600, plain code t2");

  // Copy answer: one per answer, Markdown with the cited sources
  ok((await p.$$(".copy-answer")).length === 2, "a Copy button under the answer and the follow-up");
  await pause(p);   // Copied goes back to Copy on a 1.6 s timer of the page's: held while it is checked, then stepped
  await p.click(".copy-answer >> nth=0");
  await p.waitForSelector(".copy-answer.done", { timeout: 15000 }).catch(() => {});   // (the clipboard write is async)
  ok((await p.textContent(".copy-answer >> nth=0")).includes("Copied"), "Copied confirmation");
  const clip = await p.evaluate(() => navigator.clipboard.readText());
  ok(clip.startsWith("Wrap the handler") && clip.includes("```js") && clip.includes("- [Debounce – How to Delay a Function in JavaScript](https://www.freecodecamp.org/news/javascript-debounce-example/)"), "copies the Markdown and its sources");
  ok(!clip.includes("⟦"), "no citation markers in the copy");
  await p.click(".copy-answer >> nth=1");
  ok((await p.evaluate(() => navigator.clipboard.readText())).startsWith("Keep the debounced"), "the follow-up's own answer");
  await p.clock.runFor(1700);   // the label's 1.6 s timer, on the page's clock
  ok((await p.textContent(".copy-answer >> nth=0")).trim() === "Copy", "label comes back");
  await p.clock.resume();
  await shot(p, "panel-dark.png", { theme: "dark" }, ANSWER.question, null, ".copy-answer >> nth=0");
  await p.close();
  p = await open(ANSWER, { theme: "light", size: "m" });
  ok(await p.$$eval(".prompt", (l) => l.every((e) => getComputedStyle(e).backgroundColor === "rgba(27, 26, 23, 0.07)" && getComputedStyle(e).color === "rgb(20, 20, 19)")), "light: the light accent-soft bubble, dark text");
  ok(await p.$eval(".composer .send", (e) => getComputedStyle(e).backgroundColor === "rgb(27, 26, 23)" && getComputedStyle(e).color === "rgb(243, 241, 236)"), "light: send is dark ink with light glyph");
  ok(await p.$eval(".composer", (e) => getComputedStyle(e).backgroundImage.startsWith("linear-gradient(rgba(0, 0, 0, 0), rgba(0, 0, 0, 0))")), "light: no lift on the composer, its bar alone matches the bubble");
  if (LIB) ok(await p.$eval(".answer .hljs-keyword", (e) => getComputedStyle(e).color === "rgb(20, 20, 19)" && getComputedStyle(e.closest("code")).color === "rgb(61, 61, 58)"), "light code: the same pair, light t1 and t2");
  await shot(p, "panel-light.png", { theme: "light" }, ANSWER.question, null, ".copy-answer >> nth=1");
  await p.close();

  // Each provider's logo; a pill with its own label titles the header; a site without a favicon keeps its letter
  for (const [prov, label, model, fill] of [["Gemini", "Summarize · Flash", "gemini-3-flash", "#3186FF"], ["OpenAI", "Quick Search · GPT-5 mini", "gpt-5-mini", "currentColor"]]) {
    p = await open(Object.assign({}, ANSWER, { provider: prov, label, requestedModel: model, model, followups: [],
      sources: [{ url: "https://unknown.example/a", title: "A", host: "unknown.example" }], queries: [{ query: "q", results: [0] }] }));
    ok((await p.$eval(".model-row .logo path", (e) => e.getAttribute("fill"))) === fill && (await p.textContent(".model-row .nm")) === label.split(" · ")[1], prov + ": logo and model name");
    ok((await msgs(p)).includes("title:" + ANSWER.question), prov + ": the header's title is the question, not the pill's label");
    await until(p, () => { const i = document.querySelector(".sources-btn .stack i"); return !!i && !i.querySelector("img") && i.textContent === "u"; }, null, { what: "the refused favicon to take itself off" }).catch(() => {});   // (the check says what is there)
    ok(await p.$eval(".sources-btn .stack i", (i) => !i.querySelector("img") && i.textContent === "u"), "no favicon: the site's letter");
    await p.close();
  }
  // The Antigravity CLI's models wear the terminal, whatever their name
  for (const theme of ["dark", "light"]) {
    p = await open(Object.assign({}, ANSWER, { provider: "Antigravity CLI", label: "Ask · Gemini Hydrogen (Low)", requestedModel: "gemini-4-hydrogen-low", model: "gemini-4-hydrogen-low", queries: [], sources: [], usage: { ...ANSWER.usage, searches: 0, usd: null },
      parts: ANSWER.parts.map((x) => ({ ...x, c: [] })), followups: [] }), { theme });
    ok(await p.$eval(".model-row .av svg", (s) => !s.matches(".logo") && s.getAttribute("stroke") === "currentColor") && (await p.textContent(".model-row .nm")) === "Gemini Hydrogen (Low)", "Antigravity CLI: the terminal and the model name, no Gemini logo");
    const full = await p.getAttribute(".turn-meta", "title");
    ok(full.startsWith("gemini-4-hydrogen-low · 4.2 s") && !/effort/.test(full), "no effort on hover, as none is sent: " + full);
    await shot(p, `chat-antigravity-${theme}.png`, { theme }, ANSWER.question);
    await p.close();
  }
  // Its errors begin with its name, which then isn't said twice; another's words get it in front
  for (const [error, note] of [["Antigravity CLI has no model x", "Antigravity CLI has no model x"], ["Your plan is used up", "Antigravity CLI: Your plan is used up"]]) {
    p = await open(Object.assign({}, ANSWER, { provider: "Antigravity CLI", parts: [], error, followups: [] }), { theme: "dark" });
    ok((await p.textContent(".note")) === note, "the error: " + (await p.textContent(".note")));
    await p.close();
  }
  // Source icons off (panel.favicons, data-favicons="off"): every source shows its site's letter and the page asks
  // Google's favicon service for nothing (no image at all, not a hidden one); qsLook turns them off live
  const asked = favicons.length, outside = external.length;
  p = await open(ANSWER, { theme: "dark", favicons: "off" }, true, "o.html");
  await p.click(".sources-btn");
  ok(await p.$$eval(".sources-btn .stack i, .sources-panel .src .av", (l) => l.length === 6 && l.every((e) => !e.querySelector("img") && /^[a-z]$/.test(e.textContent))), "off: the sites' letters in the stack and the list, no image");
  ok((await p.textContent(".sources-btn")).trim() === "mfl3 sources" && !(await p.$("img.fav")), "off: the letters before '3 sources'");
  await settled(p);
  ok(favicons.length === asked && external.length === outside, "off: no request to Google's favicon service: " + favicons.slice(asked));
  await shot(p, "chat-source-icons-off.png", { theme: "dark" }, ANSWER.question);
  await p.close();
  p = await open(ANSWER, { theme: "dark" }, true, "n.html");
  await until(p, () => document.querySelectorAll(".sources-btn .stack img.fav").length === 3, null, { what: "the favicons" }).catch(() => {});
  ok((await p.$$(".sources-btn .stack img.fav")).length === 3, "on: the favicons");
  await p.evaluate(() => window.qsLook("advanced", "m", undefined, false));
  ok(await p.evaluate(() => document.documentElement.dataset.favicons === "off" && !document.querySelector("img.fav") && document.querySelector(".sources-btn").textContent.trim() === "mfl3 sources"), "qsLook off: the favicons shown go, the letters stay");
  await p.close();
  // The title: a long question's first line, cut on a word like pure::short_title; a page's own title wins
  const longQ = "\n  Why does   Rust need lifetime annotations here when the compiler could just work it out?\nSecond line";
  for (const [d, want] of [[{ question: longQ }, "Why does Rust need lifetime annotations here when the…"], [{ question: longQ, title: "Lifetimes" }, "Lifetimes"], [{ question: " " }, "Quick Search"]]) {
    p = await open(Object.assign({}, ANSWER, { followups: [] }, d));
    ok((await msgs(p)).includes("title:" + want), "title " + want + ": " + (await msgs(p)).filter((m) => m.startsWith("title:")));
    await p.close();
  }
  // A model without a known price (usage.usd null): no cost at all, never $0
  p = await open(Object.assign({}, ANSWER, { provider: "Gemini", requestedModel: "gemini-3-flash", model: "gemini-3-flash", followups: [],
    usage: Object.assign({}, ANSWER.usage, { usd: null }) }));
  const unpriced = await p.$eval(".turn-meta", (e) => [e.textContent, e.title]);
  ok(unpriced[0] === "4.2 s · 5.4k in / 0.4k out" && !unpriced[1].includes("$") && !/· $/.test(unpriced[1]), "no price: no cost in the stats: " + unpriced.join(" | "));
  await p.close();
  // Settings → Chat panel (panel.view): Full details shows everything, With the model drops the stats, Just the answer
  // the model row and the sources too. Every match counts (the first answer and the follow-up)
  const shown = (sel) => p.$$eval(sel, (l) => l.map((e) => e.getClientRects().length > 0));
  const allShown = async (sel) => { const l = await shown(sel); return l.length > 0 && l.every(Boolean); };
  const noneShown = async (sel) => { const l = await shown(sel); return l.length > 0 && !l.some(Boolean); };
  p = await open(ANSWER, { view: "advanced" });
  ok(await allShown(".model-row") && await allShown(".sources-btn") && await allShown(".turn-meta"), "Full details: the model, the sources and the stats");
  await p.close();
  p = await open(ANSWER, { view: "simple" });
  ok(await allShown(".model-row") && await allShown(".sources-btn"), "With the model: the model and the sources");
  ok(await noneShown(".turn-meta"), "With the model: no stats");
  await p.click(".sources-btn");
  ok(await p.isVisible(".sources-panel .src:has-text('Lodash Documentation')"), "With the model: the sources open");
  await p.click(".sources-btn");
  await shot(p, "panel-simple.png", { theme: "dark" }, ANSWER.question);
  await p.close();
  p = await open(ANSWER, { view: "minimal" });
  ok(await noneShown(".model-row") && await noneShown(".sources-btn") && await noneShown(".turn-meta"), "Just the answer: no model, no sources, no stats");
  await p.close();
  // A plain browser: a top row with the title and History (the panel's header isn't there), the same bubbles
  p = await open(Object.assign({}, ANSWER, { label: "Summarize · Haiku" }), { theme: "dark" }, false);
  ok((await p.textContent(".eyebrow .badge")) === ANSWER.question && (await p.getAttribute(".eyebrow a", "href")) === "index.html", "browser: the conversation's title (not the pill's label) and History link");
  ok((await p.$$(".prompt")).length === 2 && !/\d{1,2}:\d{2}/.test(await p.textContent(".eyebrow")), "browser: bubbles, no date");
  await p.close();

  // History: search, delete one, clear all (with a confirm)
  p = await open(INDEX, { theme: "dark" }, true, "index.html");
  ok((await p.textContent(".count")) === "4 answers", "count");
  ok(!(await p.$(".eyebrow")) && await p.$(".h-head > h1 + .count"), "history: no eyebrow, the count beside the title (N10)");
  // The title is the link, the summary a second line, the whole question the link's tooltip
  const lines = await p.$$eval(".entries li", (l) => l.map((li) => [li.querySelector("a").textContent, li.querySelector("a").title, li.querySelector(".sum")?.textContent ?? null]));
  ok(lines[0][0] === "Debouncing a search box" && lines[0][1] === INDEX.entries[0].question && lines[0][2] === INDEX.entries[0].summary, "title, question as tooltip, summary: " + lines[0]);
  ok(lines[2][0] === "What's the EUR to USD rate today?" && lines[2][2] === null, "no summary: no second line");
  ok(lines[3][0] === INDEX.entries[3].question && lines[3][1] === INDEX.entries[3].question, "an older line without a title shows its question");
  ok(await p.$eval(".entries li .sum", (e) => { const s = getComputedStyle(e); return s.webkitLineClamp === "2" && parseFloat(s.fontSize) < parseFloat(getComputedStyle(e.previousElementSibling.previousElementSibling).fontSize); }),
    "the summary: smaller, two lines at most");
  ok(await p.$eval(".entries li", (li) => { const [a, , sum, meta] = li.children; return a.getBoundingClientRect().bottom <= sum.getBoundingClientRect().top + 1 && sum.getBoundingClientRect().bottom <= meta.getBoundingClientRect().top + 1; }),
    "title, summary, then the details");
  await p.fill(".filter", "usememo");
  ok((await p.$$eval(".entries li", (l) => l.length)) === 1 && (await p.textContent(".entries a")) === "Debouncing a search box", "search matches the summary");
  await p.fill(".filter", "debouncing");
  ok((await p.$$eval(".entries li", (l) => l.length)) === 1, "search matches the title");
  await p.fill(".filter", "sonnet");
  ok((await p.$$eval(".entries li:not([hidden])", (l) => l.length)) === 1, "search matches the label too");
  await p.fill(".filter", "main.rs");
  ok((await p.$$eval(".entries li:not([hidden])", (l) => l.length)) === 1, "search matches attached files");
  await p.fill(".filter", "zebra");
  ok(await p.isVisible(".empty:has-text('No answers match')"), "no matches");
  await p.fill(".filter", "");
  ok((await p.textContent(".entries li >> nth=2")).includes("5 sources") && !(await p.textContent(".entries li >> nth=2")).includes("$"), "history: no price, no cost");
  ok((await p.textContent(".entries li >> nth=1")).includes("$0.012"), "history: a priced answer's cost");
  ok((await msgs(p)).includes("title:History"), "history: the header's title");
  await shot(p, "history.png", { theme: "dark" }, "History", ".entries li >> nth=1");
  await p.hover(".entries li >> nth=2");
  await p.click(".entries li >> nth=2 >> .del");
  await until(p, () => document.querySelectorAll(".entries li").length === 3, null, { what: "the deleted entry to leave the list (its row fades for 180 ms)" }).catch(() => {});   // (the check says how many are there)
  let sent = await msgs(p);
  ok(sent.includes('delete:{"files":["2026-10-10 080200 Euro rate.html"]}'), "delete sends the page's name");
  ok((await p.$$(".entries li")).length === 3 && (await p.textContent(".count")) === "3 answers", "entry removed");
  await p.click(".clear .ask");
  ok(await p.isVisible(".clear:has-text('Delete all 3 answers?')"), "clear all asks first");
  await p.click(".clear .no");
  ok((await p.$$(".entries li")).length === 3, "cancel keeps them");
  await p.click(".clear .ask");
  await p.click(".clear .yes");
  await until(p, () => !document.querySelectorAll(".entries li").length && !document.querySelector(".clear"), null, { what: "the list to be emptied (the rows fade for 180 ms)" }).catch(() => {});   // (the checks say what is left)
  sent = await msgs(p);
  ok(sent.includes('delete:{"all":true}') && !(await p.$$(".entries li")).length, "clear all");
  ok(await p.isVisible(".empty:has-text('No answers yet')") && !(await p.$(".clear")), "empty history");
  await p.close();

  // A generated picture: its own Copy and Save, no text to copy, no token count; in a browser only Save (nothing there
  // takes a Copy)
  const picture = (data) => ({ kind: "answer", provider: "OpenAI", question: "Draw a fox in ink", context: "", files: [], label: "Draw · GPT Image 2.5 Sunburst", created: "2026-11-04T09:41:00",
    requestedModel: "openai/gpt-image-2.5-sunburst", effort: "", followup: true, elapsedMs: 18400, error: "", model: "openai/gpt-image-2.5-sunburst", stop: "end_turn", queries: [], sources: [],
    parts: [{ t: "", c: [], m: { mime: "image/png", name: "Generated.png", size: 70, data } }], usage: { input: 0, cached: 0, output: 0, searches: 0, usd: null }, followups: [] });
  const PX = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
  p = await open(picture(PX), { theme: "dark" });
  ok(await p.$eval(".first .media-pic img", (i) => i.complete && i.naturalWidth === 1), "the picture shows");
  ok(await p.$(".pic-copy") && await p.$(".pic-save") && !(await p.$(".copy-answer")), "Copy and Save on the picture; none for text");
  ok((await p.textContent(".turn-meta")) === "18.4 s", "no tokens to count: " + await p.textContent(".turn-meta"));
  await p.close();
  p = await open(picture(PX), { theme: "dark" }, false);
  ok(!(await p.$(".pic-copy")) && await p.$(".pic-save"), "a browser: Save only");
  await p.close();
  if (out) {
    p = await open(picture(PX), { theme: "dark" });
    const art = await p.evaluate(() => {
      const c = Object.assign(document.createElement("canvas"), { width: 1024, height: 768 }), g = c.getContext("2d");
      const sky = g.createLinearGradient(0, 0, 0, 768);
      sky.addColorStop(0, "#27425f");
      sky.addColorStop(1, "#ee9b6d");
      g.fillStyle = sky;
      g.fillRect(0, 0, 1024, 768);
      g.fillStyle = "#fbe7bd";
      g.beginPath();
      g.arc(700, 300, 90, 0, 7);
      g.fill();
      [["#3b4a5a", 520, 240], ["#1f2a36", 620, 150]].forEach(([ink, y, rise]) => {
        g.fillStyle = ink;
        g.beginPath();
        g.moveTo(0, 768);
        for (let x = 0; x <= 1024; x += 8) g.lineTo(x, y + rise * Math.sin(x / 190 + y) * 0.35);
        g.lineTo(1024, 768);
        g.fill();
      });
      return c.toDataURL("image/png").split(",")[1];
    });
    await p.close();
    p = await open(picture(art), { theme: "dark" });
    await p.evaluate(() => {
      const d = document.body.appendChild(Object.assign(document.createElement("div"), { textContent: "Generated picture in the chat panel" }));
      d.style.cssText = "position:fixed;left:12px;bottom:12px;z-index:99999;padding:4px 10px;border-radius:6px;background:#000c;color:#fff;font:600 13px sans-serif";
    });
    await shot(p, "generate-panel-picture.png", { theme: "dark" }, "Draw a fox in ink");
    await p.close();
  }

  // Generated sound and video: players from blob: URLs, which the page's CSP lets load (BODY.csp in answer.rs is the same
  // policy); a file with no bytes in the page is a card; Copy, Save and Open name the file, by its plain name, for Rust to act on
  const csp = /content="(default-src[^"]*)"/.exec(template)[1];
  ok(fs.readFileSync(path.join(__dirname, "..", "src", "answer.rs"), "utf8").includes(`csp: "${csp}"`), "the template's CSP equals BODY.csp");
  ok(/media-src blob: https:;/.test(csp), "blob: for the page's own players");
  const samples = 24000, pcm = Buffer.alloc(samples * 2);
  for (let i = 0; i < samples; i++) pcm.writeInt16LE(Math.round(9000 * Math.sin(i / 3) * Math.sin(i / 900)), i * 2);
  const head = Buffer.alloc(44);
  head.write("RIFF", 0); head.writeUInt32LE(36 + pcm.length, 4); head.write("WAVEfmt ", 8); head.writeUInt32LE(16, 16); head.writeUInt16LE(1, 20); head.writeUInt16LE(1, 22);
  head.writeUInt32LE(8000, 24); head.writeUInt32LE(16000, 28); head.writeUInt16LE(2, 32); head.writeUInt16LE(16, 34); head.write("data", 36); head.writeUInt32LE(pcm.length, 40);
  const WAV = Buffer.concat([head, pcm]).toString("base64");
  const made = (question, ...ms) => ({ ...picture(PX), question, label: "Say · TTS", parts: ms.map((m) => ({ t: "", c: [], m })), usage: { input: 0, cached: 0, output: 0, searches: 0, usd: null } });
  const SOUND = { mime: "audio/wav", name: "Generated.wav", size: 48044, made: "made 1.wav", data: WAV };
  p = await open(made("Read it out", SOUND), { theme: "dark" }, true, "sound.html");
  const player = () => p.$eval(".first .media-made audio", (a) => new Promise((done) => {
    if (a.readyState >= 1) return done([a.src, a.controls, a.duration]);
    a.onloadedmetadata = () => done([a.src, a.controls, a.duration]);
    a.onerror = () => done([a.src, a.controls, -1]);
  }));
  const [src, controls, secs] = await player();
  ok(src.startsWith("blob:") && controls && Math.abs(secs - 3) < 0.05, "the sound plays from a blob: URL: " + [src, controls, secs]);
  ok(!(await p.$(".first .media-card")) && !(await p.$(".copy-answer")) && !(await p.$(".first .pic-copy")), "a player, not a card, and no text to copy");
  ok(JSON.stringify(await p.$$eval(".first .made-act", (b) => b.map((x) => x.getAttribute("aria-label")))) === '["Copy sound","Save sound","Open sound"]', "its buttons say what they do");
  for (const act of ["copy", "save", "open"]) await p.click(`.first .made-act[data-act="${act}"]`);
  const made3 = (await msgs(p)).filter((m) => m.startsWith("made:")).map((m) => JSON.parse(m.slice(5)));
  ok(JSON.stringify(made3) === JSON.stringify(["copy", "save", "open"].map((act) => ({ file: "sound.html", name: "made 1.wav", act }))), "the buttons name the file: " + JSON.stringify(made3));
  ok(await p.$(`.first .made-act[data-act="copy"].done`), "Copy shows it took");
  ok(!(await msgs(p)).some((m) => m.startsWith("save:")), "the page's bytes aren't handed over: Rust has the file");
  await p.close();
  // Too big for the page: a card with its name and size; a picture past the cap gets its buttons there too; a type the page
  // doesn't play has a card even with its bytes; a browser, with no Rondell, can only save bytes it has
  const CARD = { mime: "video/mp4", name: "Generated.mp4", size: 52428800, made: "made 1.mp4" };
  p = await open(made("Make a clip", CARD), { theme: "dark" }, true, "clip.html");
  ok((await p.textContent(".first .media-made .mc-title")) === "Generated.mp4" && /50(\.0)? MB/.test(await p.textContent(".first .media-made .mc-host")), "the card names it: " + await p.textContent(".first .media-made .mc-host"));
  ok(!(await p.$(".first .media-made video")) && (await p.$$(".first .made-act")).length === 3, "no player without bytes; its buttons");
  await p.close();
  p = await open(made("Draw it big", { mime: "image/png", name: "Generated.png", size: 40000000, made: "made 1.png" }), { theme: "dark" }, true, "big.html");
  ok(await p.$(".first .media-made .media-card") && (await p.$$(".first .made-act")).length === 3 && await p.$eval(".first .made-act", (b) => b.title === "Copy picture"), "a picture past the page's cap: a card and its buttons");
  await p.close();
  p = await open(made("Odd", { mime: "video/x-msvideo", name: "Generated.bin", size: 3, made: "made 1.bin", data: "AAAA" }), { theme: "dark" }, true, "odd.html");
  ok(await p.$(".first .media-made .media-card") && !(await p.$(".first .media-made video")), "a type that isn't played is a card");
  await p.close();
  p = await open(made("Read it out", SOUND), { theme: "dark" }, false, "web.html");
  ok(await p.$(".first .media-made audio") && JSON.stringify(await p.$$eval(".first .made-act", (b) => b.map((x) => x.dataset.act))) === '["save"]', "a browser: the player and Save");
  await p.close();
  // A page saved before these: no `made`, no data, a chip with its size; bytes it can't decode don't break the page
  p = await open(made("Old", { mime: "application/pdf", name: "report.pdf", size: 2048 }), { theme: "dark" }, true, "old.html");
  ok(await p.$(".first .answer .file-chip") && !(await p.$(".first .media-made")) && (await p.textContent(".first .fc-size")).length > 0, "an old page's file is still its chip");
  await p.close();
  p = await open(made("Bad", { mime: "audio/wav", name: "Generated.wav", size: 3, made: "made 1.wav", data: "@@@" }), { theme: "dark" }, true, "bad.html");
  ok(await p.$(".first .media-made .media-card") && !(await p.$(".first .media-made audio")), "bytes that aren't base64: its card");
  await p.close();
  if (out) {
    // A real clip: Playwright's Chromium records WebM from a canvas (it plays no H.264)
    p = await open(made("Clip", SOUND), { theme: "dark" }, true, "clip-maker.html");
    const webm = await p.evaluate(async () => {
      const c = Object.assign(document.createElement("canvas"), { width: 640, height: 360 }), g = c.getContext("2d");
      const frame = () => {
        const sky = g.createLinearGradient(0, 0, 0, 360);
        sky.addColorStop(0, "#27425f");
        sky.addColorStop(1, "#ee9b6d");
        g.fillStyle = sky;
        g.fillRect(0, 0, 640, 360);
        g.fillStyle = "#fbe7bd";
        g.beginPath();
        g.arc(430, 150, 46, 0, 7);
        g.fill();
        g.fillStyle = "#1f2a36";
        g.beginPath();
        g.moveTo(0, 360);
        for (let x = 0; x <= 640; x += 8) g.lineTo(x, 280 + 30 * Math.sin(x / 90));
        g.lineTo(640, 360);
        g.fill();
      };
      frame();
      const rec = new MediaRecorder(c.captureStream(10), { mimeType: "video/webm" }), bits = [];
      rec.ondataavailable = (e) => bits.push(e.data);
      const done = new Promise((r) => { rec.onstop = r; });
      rec.start();
      const tick = setInterval(frame, 100);
      await new Promise((r) => setTimeout(r, 2500));
      clearInterval(tick);
      rec.stop();
      await done;
      const bytes = new Uint8Array(await new Blob(bits).arrayBuffer());
      let bin = "";
      for (const b of bytes) bin += String.fromCharCode(b);
      return btoa(bin);
    });
    await p.close();
    p = await open(made("Read this out, then make a clip of the sunset", SOUND, { mime: "video/webm", name: "Generated.webm", size: webm.length * 3 / 4, made: "made 1.webm", data: webm }), { theme: "dark" }, true, "both.html");
    await p.waitForFunction(() => { const v = document.querySelector(".media-made video"); return v && v.readyState >= 2 && v.videoWidth > 0; });
    // A recorded WebM says no duration until it's been seen to its end; then back to its first frame, settled
    await p.evaluate(async () => {
      const v = document.querySelector(".media-made video");
      const seek = (t) => new Promise((r) => { v.onseeked = r; v.currentTime = t; });
      await seek(1e6);
      await seek(0);
    });
    await p.waitForFunction(() => document.querySelector(".media-made video").readyState === 4);
    await p.waitForTimeout(1500);   // (Chromium's own loading mark ends its turn; it's in the player's shadow DOM)
    await p.evaluate(() => {
      const d = document.body.appendChild(Object.assign(document.createElement("div"), { textContent: "Generated sound and video in the chat panel" }));
      d.style.cssText = "position:fixed;left:12px;bottom:12px;z-index:99999;padding:4px 10px;border-radius:6px;background:#000c;color:#fff;font:600 13px sans-serif";
    });
    await shot(p, "generate-panel-audio-video.png", { theme: "dark" }, "Read this out, then make a clip of the sunset");
    await p.close();
  }

  // A plain browser (no Rondell) can search but not delete
  p = await open(INDEX, { theme: "dark" }, false, "index.html");
  ok(!(await p.$(".del")) && !(await p.$(".clear")), "no delete without Rondell");
  ok(!(await p.$(".composer")), "no follow-up composer in a browser");
  await p.close();

  // Unfilled marks (a page opened straight from disk) fall back to the defaults
  served = { "raw.html": template.replace("__QS_DATA__", JSON.stringify(ANSWER)) };
  p = await ctx.newPage();
  await p.goto("http://qs.localhost/raw.html");
  await p.waitForSelector(".answer");
  ok(Math.abs((await p.$eval(".answer", (e) => parseFloat(getComputedStyle(e).fontSize))) - 16) < 0.1, "unknown size = medium (16 px in a browser)");
  await p.close();

  ok(!errors.length, "no page errors: " + errors.join("; "));
  ok(!external.length, "no external requests: " + external.join(" "));
  await browser.close();
  console.log(n + " checks passed");
})().catch((e) => { console.error(e); process.exit(1); });
