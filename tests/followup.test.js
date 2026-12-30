// Follow-ups in the answer page: the composer's look (the prompt bar's layout, white 8 / 10 / 12 % fills), files picked
// with its paperclip, pasted or dropped on it (sent with the question, shown in its bubble, back in the composer when
// Rondell refuses it), long questions folded, the composer's keys and focus, a turn that thinks for long, notes under
// an answer (and the quiet one), right-to-left text, diagrams that can't load anything, the history's delete buttons.
// Rust's side (the files' numbering, the Files API) is in src/core/answers/tests.rs. node tests/followup.test.js [out
// dir]
const fs = require("fs"), path = require("path");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const ROOT = path.join(__dirname, "..");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { until, settled, pause } = require("./lib/wait");
const { BARRIER_HOST, routed } = require("./lib/answer");
const out = process.argv[2];
const LIBDIR = path.join(ROOT, "QuickSearch", "lib");
const MIME = { js: "text/javascript", woff2: "font/woff2", css: "text/css" };
const template = fs.readFileSync(path.join(ROOT, "QuickSearch", "template.html"), "utf8");
const pageHtml = (d, theme = "dark") => template.replace("__QS_DATA__", () => JSON.stringify(d).replace(/</g, "\\u003c"))
  .replace("__QS_VIEW__", "advanced").replace("__QS_THEME__", theme).replace("__QS_SIZE__", "m");

const ANSWER = {
  kind: "answer", provider: "Claude", question: "What does this chart say about Q3?", context: "", files: ["sales.png"],
  label: "Quick Search · Sonnet", created: "2026-10-16T09:41:00", requestedModel: "claude-sonnet-5-5", effort: "medium", followup: true, nonce: "n0",
  elapsedMs: 3100, error: "", model: "claude-sonnet-5-5", stop: "end_turn", queries: [], sources: [],
  parts: [{ t: "Q3 sales rose **12 %** over Q2, mostly from the new region.", c: [] }],
  usage: { input: 2400, cached: 0, output: 120, searches: 0, usd: 0.004 }, followups: [],
};
const LONG = Array.from({ length: 14 }, (_, i) => `Line ${i + 1}: here is more of the log I copied, with the stack trace and the settings that were active when it failed.`).join("\n");

// The panel's glass and its header, drawn behind the page for the screenshots
const BACKDROP = `html.panel body { background: #1c1b1a; } html.panel main { padding-top: 66px !important; }
  html.panel body::before { content: "Quick Search"; position: absolute; z-index: 4; inset: 0 0 auto 0; height: 56px; display: flex; align-items: center;
    padding: 0 22px; font: 600 13.5px "Segoe UI", system-ui, sans-serif; color: #faf9f5; background: inherit; }`;

(async () => {
  const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
  const ctx = await browser.newContext({ viewport: { width: 640, height: 900 } });
  let served = {};
  const external = [], errors = [], barriers = [];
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
    external.push(u.href);
    return route.abort();
  });
  const open = async (d, { file = "a.html", clock = false, ipc = true, theme = "dark" } = {}) => {
    served[file] = pageHtml(d, theme);
    const p = await ctx.newPage();
    p.on("pageerror", (e) => errors.push(e.message));
    if (clock) await p.clock.install();
    if (ipc) await p.addInitScript(() => { window.__msgs = []; window.ipc = { postMessage: (m) => window.__msgs.push(m) }; });
    await p.goto("http://qs.localhost/" + encodeURIComponent(file) + "?panel&shown");
    await p.waitForSelector("main > *", { state: "attached" });
    return p;
  };
  const msgs = (p) => p.evaluate(() => window.__msgs);
  const asked = async (p) => JSON.parse((await msgs(p)).filter((m) => m.startsWith("followup:")).pop().slice(9));
  const push = (p, m) => p.evaluate((m) => window.qsStream(m), Object.assign({ cmd: "qs-stream", file: "a.html" }, m));
  const chips = (p) => p.$$eval(".composer .attached .chip", (l) => l.map((c) => c.querySelector(".nm").textContent + " " + c.querySelector(".sz").textContent));
  // Files as a paste (a screenshot) and a drop would bring them
  const paste = (p, files) => p.evaluate((files) => {
    const dt = new DataTransfer();
    files.forEach(([name, type, bytes]) => dt.items.add(new File([new Uint8Array(bytes)], name, { type })));
    const ta = document.querySelector(".composer textarea");
    ta.focus();
    return ta.dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true }));
  }, files);
  const drop = (p, sel, files) => p.evaluate(([sel, files]) => {
    const dt = new DataTransfer();
    files.forEach(([name, type, text]) => dt.items.add(new File([text], name, { type })));
    const target = document.querySelector(sel);
    target.dispatchEvent(new DragEvent("dragenter", { dataTransfer: dt, bubbles: true }));
    const e = new DragEvent("drop", { dataTransfer: dt, bubbles: true, cancelable: true });
    target.dispatchEvent(e);
    return e.defaultPrevented;
  }, [sel, files]);

  // --- The composer: laid out as the prompt bar (overlay.slint, app.rs BAR_H), filled white 8 % (10 % hovered, 12 % focused; the agent bar in Settings has its own look) ---
  // (640 px wide at text size M: 1rem = 16 px, as the panel opens)
  const barAlpha = (p) => p.$eval(".composer", (e) => +/rgba\(255, 255, 255, ([\d.]+)\)/.exec(getComputedStyle(e).backgroundImage)[1]);
  let p = await open(ANSWER);
  // A sent follow-up never goes into WebView2's autofill (Rust turns autofill off too)
  ok(await p.$eval(".composer", (f) => f.getAttribute("autocomplete") === "off" && f.querySelector("textarea").getAttribute("autocomplete") === "off"), "the composer asks for no autofill");
  await p.mouse.move(0, 0);
  await p.evaluate(() => document.activeElement.blur());
  const geo = await p.evaluate(() => {
    const q = (s) => document.querySelector(s), r = (s) => q(s).getBoundingClientRect(), c = getComputedStyle(q(".composer"));
    const bar = r(".composer"), at = r(".composer .attach"), send = r(".composer .send"), ta = r(".composer textarea");
    return { h: bar.height, radius: c.borderRadius, border: c.borderTopWidth, base: c.backgroundColor, text: ta.left - bar.left, font: getComputedStyle(q(".composer textarea")).fontSize,
      at: [at.width, at.height], send: [send.width, send.height], right: bar.right - send.right, apart: send.left - at.right, top: send.top - bar.top,
      sendGlyph: q(".composer .send svg").getBoundingClientRect().width, glyphMid: (() => { const g = q(".composer .send svg").getBoundingClientRect(); return [g.left + g.width / 2 - (send.left + send.width / 2), g.top + g.height / 2 - (send.top + send.height / 2)]; })(),
      glyph: q(".composer .attach svg").getBoundingClientRect().width, clip: q(".composer .attach path").getAttribute("d"), atBg: getComputedStyle(q(".composer .attach")).backgroundColor };
  });
  ok(geo.h === 40 && geo.radius === "20px" && geo.border === "0px", "the composer is the prompt bar's 40 px, corners at 20 px, no border: " + JSON.stringify(geo));
  ok(geo.text === 18 && geo.font === "14px", "its text is 14 px, 18 px in: " + JSON.stringify(geo));
  ok(geo.at.join() === "32,32" && geo.apart === 4, "the paperclip is 32 px, 4 px from send: " + JSON.stringify(geo));
  ok(geo.send.join() === "24,24" && geo.right === 8 && geo.top === 8 && geo.sendGlyph === 12, "send is 24 px with a 12 px arrow, centred on the bar's round end (8 px in, 8 px down): " + JSON.stringify(geo));
  ok(geo.glyphMid.every((d) => Math.abs(d) < 0.5), "its arrow sits in its middle: " + JSON.stringify(geo.glyphMid));
  ok(geo.glyph === 16 && geo.clip.startsWith("M 21.438 11.662 L 12.248 20.852") && geo.atBg === "rgba(0, 0, 0, 0)", "the paperclip is the prompt bar's (Iconoir attachment, 16 px, no fill): " + JSON.stringify(geo));
  ok(geo.base === "rgb(18, 18, 18)", "over the glass's tint, so it stays opaque: " + geo.base);
  const fills = [await barAlpha(p)];
  await p.hover(".composer textarea");
  fills.push(await barAlpha(p));
  await p.focus(".composer textarea");
  fills.push(await barAlpha(p));
  const want = [0.08, 0.1, 0.12];
  ok(fills.every((a, i) => Math.abs(a - want[i]) < 0.005), "its fill is white 8 % at rest, 10 % hovered, 12 % focused: " + fills + " vs " + want);
  // The paperclip opens the Open dialog; what's picked becomes chips and goes with the question
  const [chooser] = await Promise.all([p.waitForEvent("filechooser"), p.click(".composer .attach")]);
  ok(chooser.isMultiple(), "the paperclip picks several files at once");
  await chooser.setFiles([{ name: "q3.csv", mimeType: "text/csv", buffer: Buffer.from("a,b\n1,2\n") }]);
  await p.waitForSelector(".composer .attached .chip");
  ok(JSON.stringify(await chips(p)) === JSON.stringify(["q3.csv 8 B"]), "a picked file is a chip: " + await chips(p));
  ok(await p.evaluate(() => document.activeElement.matches(".composer textarea")), "after picking, the focus is in the field");
  ok(await p.$eval(".composer", (e) => e.getBoundingClientRect().height > 40), "the bar grows over its chips");
  await p.fill(".composer textarea", "Sum column b");
  await p.press(".composer textarea", "Enter");
  const picked = await asked(p);
  ok(JSON.stringify(picked.files) === JSON.stringify([{ name: "q3.csv", data: "YSxiCjEsMgo=" }]), "the picked file goes with the follow-up as base64: " + JSON.stringify(picked.files));
  ok(await p.$eval(".composer .attach", (b) => b.disabled), "while the turn runs the paperclip waits too");
  await p.close();
  if (out) {
    fs.mkdirSync(out, { recursive: true });
    for (const theme of ["dark", "light"]) {
      p = await open(ANSWER, { theme });
      await p.addStyleTag({ content: theme === "light" ? BACKDROP.replace("#1c1b1a", "#f3f1ec").replace("#faf9f5", "#141413") : BACKDROP });
      await p.setViewportSize({ width: 640, height: Math.max(400, await p.evaluate(() => document.documentElement.scrollHeight)) });
      await p.mouse.move(0, 0);
      await p.evaluate(() => document.activeElement.blur());
      await settled(p);
      await p.screenshot({ path: path.join(out, theme === "light" ? "answer-composer-light.png" : "answer-composer.png") });
      await p.close();
    }
  }

  // --- Files on a follow-up: pasted and dropped, chips with ×, sent with the question, shown in its bubble ---
  p = await open(ANSWER);
  const PNG = [137, 80, 78, 71, 13, 10, 26, 10];
  ok(!(await paste(p, [["image.png", "image/png", PNG]])), "a pasted screenshot is taken by the composer (no default paste)");
  await p.waitForSelector(".composer .attached .chip");
  ok(JSON.stringify(await chips(p)) === JSON.stringify(["image.png 8 B"]), "the pasted image is a chip with its size: " + await chips(p));
  ok(await drop(p, ".composer", [["notes.txt", "text/plain", "hello"]]), "a drop on the composer is the page's");
  await p.waitForFunction(() => document.querySelectorAll(".composer .attached .chip").length === 2);
  ok(await drop(p, ".first .answer", [["stray.txt", "text/plain", "x"]]) && (await chips(p)).length === 2, "a drop anywhere else is stopped (no navigation) and attaches nothing");
  ok(!(await p.$eval(".composer .send", (b) => b.disabled)), "files alone can be sent");
  ok(await p.$eval(".composer .attached .x", (x) => x.getAttribute("aria-label") === "Remove image.png"), "each chip's × names its file");
  await p.click(".composer .attached .x >> nth=1");
  ok(JSON.stringify(await chips(p)) === JSON.stringify(["image.png 8 B"]), "× removes that file");
  await drop(p, ".composer textarea", [["notes.txt", "text/plain", "hello"]]);
  await p.waitForFunction(() => document.querySelectorAll(".composer .attached .chip").length === 2);
  // Pasted text that also has a picture of itself (Office) stays text
  ok(await p.evaluate(() => {
    const dt = new DataTransfer();
    dt.setData("text/plain", "words");
    dt.items.add(new File([new Uint8Array([1])], "image.png", { type: "image/png" }));
    return document.querySelector(".composer textarea").dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true }));
  }), "a text paste that carries an image too isn't taken as a file");
  ok((await chips(p)).length === 2, "still two files");
  // Escape doesn't close the panel over a draft (text or files), nor while an IME composes
  await p.focus(".composer textarea");
  await p.keyboard.press("Escape");
  ok(!(await msgs(p)).includes("close"), "Escape with files in the composer keeps the panel");
  await p.fill(".composer textarea", "What's in these?");
  await p.press(".composer textarea", "Enter");
  const ask = await asked(p);
  ok(ask.text === "What's in these?" && JSON.stringify(ask.files) === JSON.stringify([{ name: "image.png", data: "iVBORw0KGgo=" }, { name: "notes.txt", data: "aGVsbG8=" }]),
    "followup carries the files as base64: " + JSON.stringify(ask.files));
  ok(await p.$$eval(`[data-nonce="${ask.nonce}"] .prompt-row .files span`, (l) => l.map((s) => s.textContent).join() === "image.png,notes.txt"), "the question's bubble lists its files");
  ok((await chips(p)).length === 0 && await p.$eval(".composer .attached", (a) => a.hidden), "the composer is empty again");
  ok(await p.evaluate(() => document.activeElement.matches(".composer .send") && document.activeElement.getAttribute("aria-label") === "Stop"),
    "while it runs the keyboard waits on Stop (the disabled field can't keep the focus)");
  // Rondell refuses it (another turn runs, or the model can't take a file): question and files come back
  await push(p, { op: "error", nonce: ask.nonce, busy: true, error: "A follow-up is still running on this answer." });
  ok((await p.inputValue(".composer textarea")) === "What's in these?" && (await chips(p)).length === 2, "refused: the question and its files are back in the composer");
  ok(await p.evaluate(() => document.activeElement.matches(".composer textarea")), "the composer has the focus again once it's enabled");
  // Files alone: the question says what's wanted
  await p.fill(".composer textarea", "");
  await p.click(".composer .send");
  const alone = await asked(p);
  ok(alone.text === "Explain the attached files" && alone.files.length === 2, "files alone ask to explain them");
  await push(p, { op: "done", nonce: alone.nonce, data: Object.assign({}, ANSWER, { followups: [{ nonce: alone.nonce, question: "Explain the attached files", created: ANSWER.created,
    files: ["image.png", "notes.txt"], fileNums: [2, 3], elapsedMs: 1800, error: "", model: "claude-sonnet-5-5", stop: "end_turn", queries: [], sources: [],
    parts: [{ t: "The image is a PNG header; the note says hello.", c: [] }], usage: { input: 3000, cached: 2400, output: 40, usd: 0.001 } }] }) });
  await p.waitForFunction(() => !document.querySelector(".composer textarea").disabled);
  ok(await p.evaluate(() => document.activeElement.matches(".composer textarea")), "done: the focus is back in the composer");
  if (out) {
    fs.mkdirSync(out, { recursive: true });
    await drop(p, ".composer", [["sales-q2.png", "image/png", "x".repeat(41000)], ["region.csv", "text/csv", "a,b\n1,2\n"]]);
    await p.waitForFunction(() => document.querySelectorAll(".composer .attached .chip").length === 2);
    await p.fill(".composer textarea", "Compare with Q2");
    await p.addStyleTag({ content: BACKDROP });
    await p.setViewportSize({ width: 640, height: Math.max(600, await p.evaluate(() => document.documentElement.scrollHeight)) });
    await p.mouse.move(0, 0);
    await settled(p);
    await p.screenshot({ path: path.join(out, "answer-followup-files.png") });
  }
  await p.close();

  // A follow-up that failed with files: its Retry keeps them in its bubble
  p = await open(Object.assign({}, ANSWER, { followups: [{ nonce: "f1", question: "Read this", created: ANSWER.created, files: ["log.txt"], fileNums: [2], elapsedMs: 0,
    error: "HTTP 529 Overloaded", retry: true, model: "", stop: "", queries: [], sources: [], parts: [], usage: { usd: 0 } }] }));
  await p.click("[data-nonce=f1] .retry");
  const retry = await asked(p);
  ok(retry.retry === "f1" && retry.files.length === 0, "Retry sends no files (Rondell asks with the replaced turn's)");
  ok(await p.$$eval(`[data-nonce="${retry.nonce}"] .prompt-row .files span`, (l) => l.length === 1 && l[0].textContent === "log.txt"), "the retried question still shows its file");
  await p.close();

  // --- Escape: closes over an empty composer; not while a draft or an IME composition is in it ---
  p = await open(ANSWER);
  await p.focus(".composer textarea");
  await p.evaluate(() => document.querySelector(".composer textarea").dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", isComposing: true, bubbles: true })));
  ok(!(await msgs(p)).includes("close"), "Escape that ends an IME composition doesn't close");
  await p.fill(".composer textarea", "half a thought");
  await p.keyboard.press("Escape");
  ok(!(await msgs(p)).includes("close") && (await p.inputValue(".composer textarea")) === "half a thought", "Escape keeps a typed draft (and the panel)");
  await p.fill(".composer textarea", "");
  await p.keyboard.press("Escape");
  ok((await msgs(p)).includes("close"), "Escape over an empty composer closes the panel");
  await p.close();

  // --- Long questions fold past 8 lines; Show more / Show less ---
  p = await open(Object.assign({}, ANSWER, { question: LONG, files: [], followups: [{ nonce: "f1", question: "Short one?", created: ANSWER.created, elapsedMs: 900, error: "",
    model: "claude-sonnet-5-5", stop: "end_turn", queries: [], sources: [], parts: [{ t: "Yes.", c: [] }], usage: ANSWER.usage }] }));
  const fold = () => p.$eval(".prompt", (e) => ({ folded: e.classList.contains("folded"), h: e.getBoundingClientRect().height, lh: parseFloat(getComputedStyle(e).lineHeight) }));
  let f = await fold();
  ok(f.folded && f.h < f.lh * 8 + 24, "a long question shows its first 8 lines: " + JSON.stringify(f));
  ok(await p.$eval(".prompt-row .more-q", (b) => b.textContent === "Show more" && b.getAttribute("aria-expanded") === "false"), "Show more under it");
  ok(!(await p.$("[data-nonce=f1] .more-q")), "a short question has none");
  ok(await p.$eval(".prompt", (e) => e.getAttribute("dir") === "auto"), "the bubble takes its text's direction");
  if (out) {
    await p.addStyleTag({ content: BACKDROP });
    await p.setViewportSize({ width: 640, height: Math.max(600, await p.evaluate(() => document.documentElement.scrollHeight)) });
    await p.mouse.move(0, 0);
    await settled(p);
    await p.screenshot({ path: path.join(out, "answer-long-prompt.png") });
    await p.setViewportSize({ width: 640, height: 900 });
  }
  await p.click(".more-q");
  f = await fold();
  ok(!f.folded && f.h > f.lh * 12 && await p.$eval(".more-q", (b) => b.textContent === "Show less" && b.getAttribute("aria-expanded") === "true"), "Show more opens it all, Show less is there");
  await p.click(".more-q");
  ok((await fold()).folded, "Show less folds it again");
  // A long follow-up asked here folds the same
  await p.fill(".composer textarea", LONG);
  await p.press(".composer textarea", "Enter");
  const longAsk = await asked(p);
  ok(await p.$eval(`[data-nonce="${longAsk.nonce}"] .prompt`, (e) => e.classList.contains("folded")) && await p.$(`[data-nonce="${longAsk.nonce}"] .more-q`), "a long follow-up folds too");
  await p.close();

  // --- Notes under an answer; files the model made, with their names; right-to-left text ---
  const PX = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
  p = await open(Object.assign({}, ANSWER, { notes: ["report.xlsx couldn't be shown: it's too large to show here (24.0 MB)."],
    parts: [{ t: "Here is the chart:", c: [] }, { t: "", c: [], m: { mime: "image/png", data: PX, name: "chart.png" } }, { t: "And the data:", c: [] },
      { t: "", c: [], m: { mime: "text/csv", data: "YSxiCjEsMgo=", name: "data.csv" } }, { t: "\n\nمرحبا بالعالم، هذا نص عربي.", c: [] }] }));
  ok((await p.textContent(".first .note")).startsWith("report.xlsx couldn't be shown"), "a note under the answer says what couldn't be shown");
  ok(await p.$eval(".first .answer img.data-img", (i) => i.alt === "chart.png") && (await p.textContent(".first .answer .file-chip .fc-name")) === "data.csv", "a made file keeps its name (image alt, Save chip)");
  ok(await p.$$eval(".first .answer p", (l) => l.every((e) => e.getAttribute("dir") === "auto") && getComputedStyle(l[l.length - 1]).direction === "rtl" && getComputedStyle(l[0]).direction === "ltr"),
    "each paragraph takes its own direction: Arabic right to left, English left to right");
  await p.close();
  // A quiet note (answered without web search): one small muted line, no bordered block
  p = await open(Object.assign({}, ANSWER, { quiet: ["Answered without web search"] }));
  const quiet = await p.$eval(".first .note.quiet", (e) => {
    const c = getComputedStyle(e), lh = parseFloat(c.lineHeight) || parseFloat(c.fontSize) * 1.6;
    return { text: e.textContent, border: c.borderLeftWidth, pad: c.paddingLeft, size: c.fontSize, color: c.color, lines: Math.round(e.getBoundingClientRect().height / lh),
      text3: getComputedStyle(document.documentElement).getPropertyValue("--text-3").trim(), others: document.querySelectorAll(".first .note:not(.quiet)").length };
  });
  const rgb = (h) => `rgb(${[1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)).join(", ")})`;
  ok(quiet.text === "Answered without web search" && quiet.border === "0px" && quiet.pad === "0px" && quiet.size === "12px" && quiet.lines === 1 && quiet.others === 0 &&
    quiet.color === rgb(quiet.text3), "a quiet note is one small line in --text-3, no border block: " + JSON.stringify(quiet));
  if (out) {
    await p.addStyleTag({ content: BACKDROP });
    await p.setViewportSize({ width: 640, height: Math.max(400, await p.evaluate(() => document.documentElement.scrollHeight)) });
    await p.mouse.move(0, 0);
    await p.evaluate(() => document.activeElement.blur());
    await settled(p);
    await p.screenshot({ path: path.join(out, "chat-no-web-note.png") });
    await p.setViewportSize({ width: 640, height: 900 });
  }
  await p.close();

  // --- A turn that thinks for long: "alive" pushes keep the page waiting; when it gives up it stops the worker too ---
  const pend = { kind: "pending", question: "Prove it", context: "", files: [], label: "Quick Search · Opus", created: new Date().toISOString(), nonce: "n9",
    provider: "Claude", deadline: Date.now() + 600000 };
  p = await open(pend, { clock: true });
  await push(p, { op: "status", nonce: "n9", phase: "thinking", deadline: Date.now() + 600000 });
  // (fastForward jumps the minutes: the page's 250 ms check runs once at the end of each jump, with the time it has then,
  // which is what its give-up rules look at; runFor would run it, and every frame, 240 times a minute)
  for (let i = 0; i < 5; i++) {
    await p.clock.fastForward(60000);
    await push(p, { op: "alive", nonce: "n9", turn: 0 });
  }
  await p.clock.fastForward(1000);
  ok(await p.$(".first .pending") && (await p.textContent(".first .phase")) === "Thinking…", "5 minutes of thinking with an alive push a minute: still waiting, still Thinking…");
  ok(!(await msgs(p)).some((m) => m.startsWith("stop:")), "no stop while it's alive");
  await p.clock.fastForward(245000);
  ok((await p.textContent(".first .note")).includes("No answer arrived"), "4 minutes without a push: it gives up");
  ok((await msgs(p)).includes("stop:" + JSON.stringify({ file: "a.html", nonce: "n9" })), "and tells Rondell to stop that turn");
  await p.close();

  // --- Retry of a first answer that failed long ago: it waits again from now ---
  const old = new Date(Date.now() - 3600000).toISOString();
  p = await open(Object.assign({}, ANSWER, { created: old, deadline: Date.now() - 3000000, error: "No answer arrived.", retry: true, followup: false, parts: [] }), { clock: true });
  await pause(p);   // the Retry is timed by the page's clock, which stands still until it is stepped
  await p.click(".first .retry");
  await p.clock.runFor(400);   // its 250 ms check runs (once or twice), and no half second has gone by since the Retry
  ok(await p.$(".first .pending") && !(await p.$(".first .note")), "Retry of an old first answer isn't given up at once (old deadline, old created)");
  ok((await p.textContent(".first .phase")) === "Waiting for the model…" && !(await p.$(".first .elapsed")), "it waits again, with a status and no seconds: " + await p.textContent(".first .pending"));
  await p.clock.resume();   // (the clock is the context's: the pages after this one run on it)
  await p.close();

  // --- A diagram's own CSS can't load anything (an init directive's themeCSS) ---
  const evilCss = ".node rect { fill: url(https://evil.example/fill.png) } .label { background: image-set(\"https://evil.example/set.png\" 1x) } " +
    "@import url(https://evil.example/x.css); .edgePath { background: u\\72l(https://evil.example/esc.png) } .marker { fill: url(#arrowhead) }";
  const diagrams = [
    "%%{init: {\"themeCSS\": " + JSON.stringify(evilCss) + ", \"themeVariables\": {\"primaryColor\": \"url(https://evil.example/var.png)\"}}}%%\nflowchart LR\n" +
      "  A[Start] --> B[End]\n  style A fill:url(https://evil.example/style.png),stroke:#333\n  classDef hot fill:url(https://evil.example/class.png)\n  class B hot\n" +
      "  linkStyle 0 stroke:url(https://evil.example/link.png)",
    "---\nconfig:\n  themeCSS: \".node rect { fill: url(https://evil.example/front.png) }\"\n---\nflowchart TD\n  C[Front] --> D[Matter]",
  ];
  p = await open(Object.assign({}, ANSWER, { parts: [{ t: diagrams.map((d) => "```mermaid\n" + d + "\n```").join("\n\n"), c: [] }] }));
  await p.waitForFunction(() => document.querySelectorAll(".first .diagram svg").length === 2, null, { timeout: 15000 });
  await routed(p, barriers);   // (what the diagrams' CSS would have asked for has been seen by now)
  const css = await p.$$eval(".first .diagram", (l) => l.map((d) => [...d.querySelectorAll("style")].map((s) => s.textContent).join("") + d.innerHTML).join("\n"));
  ok(!/evil\.example/.test(css), "the diagrams keep no outside address: " + (css.match(/.{0,60}evil.{0,40}/) || [""])[0]);
  ok(!external.some((u) => u.includes("evil.example")), "nothing was requested while they were drawn: " + external.join(" "));
  ok(await p.$$eval(".first .diagram svg .node", (l) => l.length === 4), "both diagrams still draw");
  // Their colours are the page's tokens (the node's own style was refused with its address)
  ok(await p.$eval(".first .diagram:nth-of-type(2) svg .node rect", (r) => { const s = getComputedStyle(r), t = (n) => getComputedStyle(document.documentElement).getPropertyValue(n).trim();
    const c = document.createElement("i"); document.body.append(c); const rgb = (v) => { c.style.color = v; return getComputedStyle(c).color; };
    const ok = rgb(s.fill) === rgb(t("--surface-2")) && rgb(s.stroke) === rgb(t("--text-3")); c.remove(); return ok; }), "diagram nodes: --surface-2 fill, --text-3 rim");
  if (out) await p.locator(".first .diagram >> nth=1").screenshot({ path: path.join(out, "answer-diagram.png") });
  external.length = 0;
  await p.close();

  // --- History: each delete button names its answer; the focus stays in the list ---
  const INDEX = { kind: "index", entries: ["Why is the sky blue?", "How do tides work?", "سؤال بالعربية"].map((q, i) => ({ file: `p${i}.html`, question: q, label: "Quick Search · Haiku",
    created: "2026-10-12T09:41:00", sources: 1, usd: 0 })) };
  p = await open(INDEX, { file: "index.html" });
  ok(await p.$eval(".filter", (i) => i.getAttribute("autocomplete") === "off"), "the history's search asks for no autofill");
  ok(await p.$eval(".entries .del", (b) => b.getAttribute("aria-label") === "Delete “Why is the sky blue?”"), "a delete button says which answer");
  ok(await p.$$eval(".entries a", (l) => l.every((a) => a.getAttribute("dir") === "auto")), "entries take their own text direction");
  await p.focus(".entries li >> nth=0 >> .del");
  await p.keyboard.press("Enter");
  await until(p, () => document.activeElement.matches(".del") && document.activeElement.getAttribute("aria-label") === "Delete “How do tides work?”", null, { what: "the focus to reach the next answer's delete (its row fades for 180 ms first)" }).catch(() => {});   // (the check says what has the focus)
  ok(await p.evaluate(() => document.activeElement.matches(".del") && document.activeElement.getAttribute("aria-label") === "Delete “How do tides work?”"), "after a delete the focus is on the next answer's delete");
  await p.close();

  ok(!errors.length, "no page errors: " + errors.join("; "));
  ok(!external.length, "no external requests: " + external.join(" "));
  await browser.close();
  console.log(n + " checks passed");
})().catch((e) => { console.error(e); process.exit(1); });
