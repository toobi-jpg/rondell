// Voice input in a note: the mic in the icon column, listening (Stop, the waveform along the foot, words still being heard dimmer after the caret and never saved, loading and catching-up
// marks), finals through insertText (saved, one Undo step), typing and Escape while listening, errors, Hold to record,
// Listen when a note opens, a note switch and the microphone menu. Driven through window.notesHost as Rust does.
// node tests/voice-notes.test.js [screenshot dir]
const fs = require("fs"), path = require("path");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { until } = require("./lib/wait");
const DIR = path.join(__dirname, "..", "settings");
const OUT = process.argv[2];   // a folder for its screenshots
const MIME = { html: "text/html", js: "text/javascript", css: "text/css", woff2: "font/woff2" };
const SERVED = ["notes.html", "notes.js", "notes.css", "settings.css", "look.css", "menu.css", "menu.js", "geist-latin-wght.woff2", "geist-cyrillic-wght.woff2"];
const LIST = [{ id: "a1", title: "Купить гречку и молоко" }, { id: "b2", title: "Dentist Fri 14:30, bring the X-rays" }, { id: "c3", title: "見積もりを金曜日までに送る" }, { id: "d4", title: "Ideen fürs Wochenende am See" }];
const NOTE = { id: "a1", files: [], blocks: [{ t: "text", text: "Купить гречку и молоко\nГречка 2 кг, молоко, бородинский хлеб\n見積もりを金曜日までに" }] };
const DEVICES = [{ id: "{0.0.1.00000000}.{a1}", name: "Microphone (Realtek(R) Audio)" }, { id: "{0.0.1.00000000}.{b2}", name: "Headset (USB Audio)" }];
const VOICE = { on: true, hold: false, listen: false, device: "default", devices: DEVICES };
// The note's glass over a desktop, for the renders (through the CSSOM: the page's CSP takes no style tag)
const glass = (p) => p.evaluate(() => {
  document.documentElement.style.background = "radial-gradient(900px 600px at 12% 18%, #6b3b52 0%, transparent 60%), radial-gradient(800px 600px at 88% 12%, #25506b 0%, transparent 60%), #17161a";
  document.body.style.background = "rgb(34 33 32 / .86)";
});

(async () => {
  const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
  const ctx = await browser.newContext();
  const errors = [];
  await ctx.route("**/*", (route) => {
    const u = new URL(route.request().url());
    const rel = u.pathname === "/" ? "notes.html" : decodeURIComponent(u.pathname.slice(1));
    if (u.hostname === "notes.localhost" && SERVED.includes(rel)) return route.fulfill({ path: path.join(DIR, rel), contentType: MIME[rel.split(".").pop()] });
    return route.fulfill({ status: 404, body: "" });
  });
  const open = async ({ w = 520, h = 352 } = {}) => {
    const p = await ctx.newPage();
    await p.setViewportSize({ width: w, height: h });
    p.on("pageerror", (e) => errors.push(e.message));
    p.on("console", (m) => { if (/Content Security Policy|Refused/.test(m.text())) errors.push(m.text()); });
    await p.addInitScript(() => { window.__msgs = []; window.ipc = { postMessage: (m) => window.__msgs.push(m) }; });
    await p.goto("http://notes.localhost/");
    await until(p, () => window.__msgs.includes("ready"), null, { what: "ready" });
    return p;
  };
  const msgs = (p) => p.evaluate(() => window.__msgs);
  // Only what voice input posts: the save of what was heard earlier comes when it likes
  const said = async (p) => (await msgs(p)).filter((m) => m.startsWith("voice")).join();
  const clear = (p) => p.evaluate(() => { window.__msgs.length = 0; });
  const host = (p, op) => p.evaluate((op) => window.notesHost(op), op);
  const voice = (p, op) => host(p, op);
  const blocks = (p) => p.evaluate(() => window.__notes.serialize());
  const saves = async (p) => (await msgs(p)).filter((m) => m.startsWith("save:")).map((m) => JSON.parse(m.slice(5)));
  const state = (p) => p.evaluate(() => {
    const q = (s) => document.querySelector(s), mic = q("#mic"), sp = q("#ed .vpart"), r = mic.offsetTop, ref = q(document.documentElement.classList.contains("mode-note") ? "#all" : "#pin");
    const sel = getSelection(), caret = sel.rangeCount && sp ? (() => { const b = document.createRange(); b.setStartBefore(sp); return sel.getRangeAt(0).compareBoundaryPoints(Range.START_TO_START, b) === 0; })() : null;
    return { mic: getComputedStyle(mic).display !== "none", label: mic.getAttribute("aria-label"), cls: mic.className, bg: getComputedStyle(mic).backgroundColor,
      below: mic.offsetTop - ref.offsetTop, lined: mic.offsetLeft === ref.offsetLeft, foot: getComputedStyle(q("#vfoot")).display, wave: getComputedStyle(q("#vfoot .vwave")).display,
      msg: q("#vfoot .vmsg").textContent, part: sp ? sp.textContent : null, dots: !!q("#ed .vpart .vind.dots"), behind: !!q("#ed .vpart .vind.behind"),
      partColor: sp ? getComputedStyle(sp).color : "", partEdit: sp ? sp.contentEditable : "", caretBefore: caret, text: q("#ed").innerText };
  });
  const lastLine = async (p) => (await blocks(p))[0].text.split("\n").pop();

  // --- No voice: no mic ---
  let p = await open();
  await host(p, { op: "show", mode: "panel", note: NOTE, list: LIST });
  ok(!(await state(p)).mic, "without voice there's no mic");

  // --- Voice on: the mic under the pin, quiet ---
  await voice(p, { op: "voice", ...VOICE });
  let s = await state(p);
  ok(s.mic && s.label === "Talk" && s.below === 30 && s.lined && s.bg === "rgba(0, 0, 0, 0)", "the mic under the pin (30 px down, lined up), quiet: " + JSON.stringify(s));
  ok(s.foot === "none", "no foot at rest");

  // Listening: the accent with Stop, the waveform along the foot, the span at the caret with three dots
  await clear(p);
  await p.click("#mic");
  s = await state(p);
  ok((await msgs(p)).includes("voiceStart") && s.label === "Stop listening" && /\bon\b/.test(s.cls) && s.bg === "rgb(238, 234, 227)", "a click listens: the accent, Stop: " + JSON.stringify(s));
  ok(s.foot === "flex" && s.wave === "flex" && s.dots && s.part === "" && s.partEdit === "false" && s.caretBefore, "the wave along the foot; dots at the caret while loading: " + JSON.stringify(s));
  const flat = await p.$$eval("#vfoot .vwave i", (l) => l.map((i) => i.getBoundingClientRect().height));
  ok(flat.length === 40 && flat.every((h) => h <= 2.5), "silent, the waveform is a flat row of dots");
  for (const v of [0.3, 0.8, 0.5]) await voice(p, { op: "voiceLevel", v });
  await p.waitForTimeout(150);
  const wave = await p.$$eval("#vfoot .vwave i", (l) => l.map((i) => Math.round(i.getBoundingClientRect().height)));
  ok(wave.slice(-3).every((h) => h > 3), "the newest levels rise at the right: " + wave.slice(-5));
  await voice(p, { op: "voiceReady" });
  await voice(p, { op: "voicePartial", text: "送る" });
  s = await state(p);
  ok(!s.dots && s.part === "送る" && s.partColor !== "rgb(237, 235, 231)", "a CJK partial after CJK text, no space, dimmer: " + JSON.stringify(s));
  ok((await lastLine(p)) === "見積もりを金曜日までに", "the partial is never saved");
  await voice(p, { op: "voiceBehind", v: true });
  ok((await state(p)).behind, "behind: one dot after the partial");
  await voice(p, { op: "voiceBehind", v: false });
  await clear(p);
  await voice(p, { op: "voiceFinal", text: "送る。" });
  s = await state(p);
  ok((await lastLine(p)) === "見積もりを金曜日までに送る。" && s.part === "" && s.caretBefore, "the final is text, listening goes on after it: " + JSON.stringify(s));
  await p.waitForTimeout(450);
  ok((await saves(p)).some((x) => x.blocks[0].text.endsWith("送る。")), "and it's saved");
  // Latin after it: a new line, then a word with a space
  await p.keyboard.press("Enter");
  ok((await msgs(p)).includes("voiceStop"), "typing stops listening");
  await voice(p, { op: "voiceDone" });
  await p.keyboard.type("Call");
  await p.click("#mic");
  await voice(p, { op: "voiceReady" });
  await voice(p, { op: "voicePartial", text: "the service" });
  ok((await state(p)).part === " the service", "a Latin partial gets its space");
  await voice(p, { op: "voiceFinal", text: "the service at 18:00" });
  ok((await lastLine(p)) === "Call the service at 18:00", "the final with its space: " + (await lastLine(p)));
  // One Undo step takes it back
  await p.evaluate(() => document.execCommand("undo"));
  ok((await lastLine(p)) === "Call", "Undo takes the final back in one step: " + (await lastLine(p)));
  // Typing elsewhere stops it; the final lands where the words were heard, the caret stays the reader's
  await voice(p, { op: "voicePartial", text: "tomorrow" });
  await p.evaluate(() => { const l = document.querySelector("#ed").firstElementChild, r = document.createRange(); r.setStart(l.firstChild, 0); getSelection().removeAllRanges(); getSelection().addRange(r); });
  await clear(p);
  await p.keyboard.type("! ");
  ok((await msgs(p)).includes("voiceStop"), "typing elsewhere stops listening");
  await voice(p, { op: "voiceFinal", text: "tomorrow" });
  await voice(p, { op: "voiceDone" });
  s = await state(p);
  const b = await blocks(p);
  ok(b[0].text.startsWith("! Купить") && b[0].text.endsWith("Call tomorrow") && s.part === null && !/\bon\b/.test(s.cls), "the final where it was heard; done: no span, the mic at rest: " + JSON.stringify(b));
  ok(await p.evaluate(() => getSelection().getRangeAt(0).startOffset === 2), "the caret stays after what the reader typed");

  // Escape stops listening first, then closes
  await p.click("#mic");
  await clear(p);
  await p.keyboard.press("Escape");
  ok(await said(p) === "voiceStop", "Escape while listening only stops it: " + (await msgs(p)));
  await voice(p, { op: "voiceDone" });
  await p.keyboard.press("Escape");
  ok((await msgs(p)).includes("close"), "then Escape closes");

  // A note switch while listening cancels it
  await p.click("#mic");
  await clear(p);
  await host(p, { op: "note", note: { id: "b2", files: [], blocks: [{ t: "text", text: "Dentist Fri 14:30" }] }, list: LIST });
  ok((await msgs(p)).includes("voiceCancel") && (await state(p)).part === null, "another note: cancelled, no span");
  await voice(p, { op: "voiceFinal", text: "lost" });
  ok(!(await state(p)).text.includes("lost"), "what comes after a cancel is dropped");

  // Errors: not enough memory (warn mic, a line in the foot), blocked (red; a click opens Windows' page, the next listens)
  await p.click("#mic");
  await voice(p, { op: "voiceError", code: "no-memory" });
  s = await state(p);
  ok(/warn/.test(s.cls) && s.msg === "Not enough memory to listen" && s.foot === "flex" && s.wave === "none" && s.part === null, "no memory: warn mic and a line: " + JSON.stringify(s));
  ok((await p.$eval("#mic path", (e) => e.getAttribute("d"))).startsWith("M 21 14 L 21 18"), "its glyph is microphone-warning");
  await p.click("#mic");
  await voice(p, { op: "voiceError", code: "mic-blocked" });
  s = await state(p);
  ok(/bad/.test(s.cls) && s.msg === "Microphone blocked in Windows", "blocked: a red mic and a line");
  await clear(p);
  await p.click("#mic");
  s = await state(p);
  ok(await said(p) === "voicePrivacy" && s.msg === "" && s.foot === "none", "a click opens Windows' microphone page, the line goes");
  await p.click("#mic");
  ok((await msgs(p)).includes("voiceStart"), "the next click listens");
  await voice(p, { op: "voiceError", code: "load-failed" });
  ok((await state(p)).msg === "Voice input couldn't start", "another error: a plain line");
  // A microphone lost after voiceListening (Rust: the error, then the take's last words and voiceDone): they still land
  await p.click("#mic");
  await voice(p, { op: "voiceReady" });
  await voice(p, { op: "voiceListening" });
  await voice(p, { op: "voicePartial", text: "last words" });
  await voice(p, { op: "voiceError", code: "no-mic" });
  s = await state(p);
  ok(s.msg === "No microphone found" && s.part.trim() === "last words" && !/\bon\b/.test(s.cls), "mic lost: the line, the words still being heard stay: " + JSON.stringify(s));
  await voice(p, { op: "voiceFinal", text: "last words." });
  await voice(p, { op: "voiceDone" });
  s = await state(p);
  ok(s.text.includes("last words.") && s.part === null && s.msg === "No microphone found", "its final lands, done: " + JSON.stringify(s));
  // A microphone that didn't open (no voiceListening; Rust sends voiceDone after the error): the next click listens
  await p.click("#mic");
  await voice(p, { op: "voiceLevel", v: 0.4 });   // (levels alone don't say the mic opened)
  await voice(p, { op: "voiceError", code: "no-mic" });
  await voice(p, { op: "voiceDone" });
  await clear(p);
  await p.click("#mic");
  ok(await said(p) === "voiceStart", "mic didn't open: the next click listens: " + (await msgs(p)));
  await p.close();

  // Hold to record; Listen when a note opens; voice switched off
  p = await open();
  await host(p, { op: "show", mode: "panel", note: NOTE, list: LIST, voice: { ...VOICE, hold: true } });
  await clear(p);
  const m = await p.$eval("#mic", (e) => { const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; });
  await p.mouse.move(m[0], m[1]);
  await p.mouse.down();
  ok((await state(p)).label === "Stop listening", "held: listening");
  await p.mouse.up();
  ok(await said(p) === "voiceStart,voiceStop", "released: stopped, the click doesn't start it again: " + (await msgs(p)));
  await voice(p, { op: "voiceDone" });
  await host(p, { op: "hide" });
  await clear(p);
  await host(p, { op: "show", mode: "panel", note: NOTE, list: LIST, voice: { ...VOICE, listen: true } });
  ok((await msgs(p)).filter((x) => x === "voiceStart").length === 1 && (await state(p)).caretBefore, "listen when a note opens: listening at the caret");
  // Held mode, listening it didn't start: a click on Stop stops it
  await voice(p, { op: "voice", ...VOICE, hold: true, listen: true });
  await clear(p);
  await p.click("#mic");
  ok(await said(p) === "voiceStop", "Stop stops listening Hold didn't start: " + (await msgs(p)));
  await voice(p, { op: "voiceDone" });
  // Deleting over the words being heard cancels; their final is dropped
  await voice(p, { op: "voice", ...VOICE, listen: true });
  await p.click("#mic");
  await voice(p, { op: "voicePartial", text: "words" });
  await clear(p);
  await p.keyboard.press("Control+a");
  await p.keyboard.press("Delete");
  await voice(p, { op: "voiceFinal", text: "words" });
  ok((await msgs(p)).includes("voiceCancel") && !(await state(p)).text.includes("words"), "select all + Delete: cancelled, the final dropped");
  // Blocked, then the next open with Listen when a note opens: it listens, never opens Windows' page by itself
  await p.click("#mic");
  await voice(p, { op: "voiceError", code: "mic-blocked" });
  await host(p, { op: "hide" });
  await clear(p);
  await host(p, { op: "show", mode: "panel", note: NOTE, list: LIST, voice: { ...VOICE, listen: true } });
  ok((await msgs(p)).includes("voiceStart") && !(await msgs(p)).includes("voicePrivacy"), "listen on open after a blocked mic: no Windows page: " + (await msgs(p)));
  await clear(p);
  await voice(p, { op: "voice", ...VOICE, on: false });
  s = await state(p);
  ok((await msgs(p)).includes("voiceCancel") && !s.mic && s.part === null, "voice switched off: cancelled, no mic");
  await p.close();

  // The sticky note: the mic under All notes, the note tall enough for it; the menu grows the note while open
  p = await open({ w: 300, h: 84 });
  await host(p, { op: "show", mode: "note", note: { id: "s1", files: [], blocks: [{ t: "text", text: "Tickets for 12 Nov, row 7" }] }, list: LIST, voice: VOICE });
  s = await state(p);
  const hs = (await msgs(p)).filter((x) => x.startsWith("height:")).map((x) => +x.slice(7));
  ok(s.below === 30 && s.lined && hs.at(-1) >= 84, "sticky: the mic under All notes, the note at least 84 px: " + JSON.stringify([s.below, s.lined, hs]));
  await clear(p);
  await p.click("#mic", { button: "right" });
  const grow = (await msgs(p)).filter((x) => x.startsWith("height:")).map((x) => +x.slice(7));
  ok(grow.at(-1) === 276 && !(await p.$(".vmenu:not(.out)")), "the sticky note grows to hold the menu first (a resize would close it), at most 276 px: " + grow);
  await p.setViewportSize({ width: 300, height: grow.at(-1) });   // as Rust grows the window
  await p.waitForSelector(".vmenu");
  const rows = await p.evaluate(() => [...document.querySelectorAll(".vmenu .opt")].map((b) => [b.querySelector(".grow").textContent, b.getAttribute("aria-checked")]));
  ok(JSON.stringify(rows.map((r) => r[0])) === JSON.stringify(["Default", "Communications", ...DEVICES.map((d) => d.name), "Hold to record"]) && rows[0][1] === "true" && rows[1][1] === "false",
    "rows: Default (checked), Communications, each mic, Hold to record: " + JSON.stringify(rows));
  ok(await p.evaluate(() => !!document.querySelector(".menu-layer > .vmenu.popup.olist .dd-list .dd-sec:empty") && !!document.querySelector(".vmenu .opt-sw .switch") && !document.querySelector(".vmenu .dd-sec:not(:empty)")),
    "the shared list (menu.js): a hairline before Hold to record, the shared switch, no headings");
  await p.waitForTimeout(250);   // (the popup grows in over 160 ms)
  const mp = await p.evaluate(() => { const m = document.querySelector(".vmenu").getBoundingClientRect(), a = document.querySelector("#mic").getBoundingClientRect(); return [Math.round(a.right - m.right), Math.round(m.top - a.bottom), Math.round(innerHeight - m.bottom), document.activeElement.closest(".vmenu") !== null]; });
  ok(mp[0] === 0 && mp[1] === 6 && mp[2] >= 8 && mp[3], "under the mic, right edges lined up, all of it in the grown note, the keyboard in it: " + mp);
  // A right-click again closes it, the note back to its height; a menu that waits for the note to grow can be closed too
  await clear(p);
  await p.click("#mic", { button: "right" });
  ok(!(await p.$(".vmenu:not(.out)")) && (await msgs(p)).some((x) => x.startsWith("height:") && +x.slice(7) < 200), "a second right-click closes it, the note shrinks back");
  await p.setViewportSize({ width: 300, height: 84 });
  await p.click("#mic", { button: "right" });
  await p.keyboard.press("Escape");
  await p.waitForTimeout(300);
  ok(!(await p.$(".vmenu:not(.out)")), "Escape before the note grew: it never opens");
  // A note already at its tallest (notes.rs MAX_H) can't grow: the menu opens at once
  await p.evaluate(() => document.activeElement.blur());   // (opened by the mouse: no focus ring on its row)
  await p.setViewportSize({ width: 300, height: 276 });
  await clear(p);
  await p.click("#mic", { button: "right" });
  ok(!!(await p.$(".vmenu:not(.out)")) && !(await msgs(p)).some((x) => x.startsWith("height:")), "a note at its tallest: the menu at once: " + (await msgs(p)));
  if (OUT) {
    await glass(p);
    await p.waitForTimeout(300);
    await p.screenshot({ path: path.join(OUT, "voice-notes-menu.png") });
  }
  await clear(p);
  await p.click(".vmenu .opt[role=menuitemcheckbox]");
  await p.click(`.vmenu .opt >> text=${DEVICES[1].name}`);
  ok((await msgs(p)).filter((x) => x.startsWith("voice")).join() === `voiceHold:1,voiceDevice:${DEVICES[1].id}` && !(await p.$(".vmenu:not(.out)")), "Hold and a pick post; the pick closes the menu");
  ok((await msgs(p)).some((x) => x.startsWith("height:") && +x.slice(7) < 200), "closed: back to the note's own height");
  await p.close();

  // --- Renders ---
  if (OUT) {
    p = await open({ w: 520, h: 300 });
    await glass(p);
    await host(p, { op: "show", mode: "panel", note: NOTE, list: LIST, voice: VOICE });
    await p.click("#mic");
    await voice(p, { op: "voiceReady" });
    for (const v of Array.from({ length: 40 }, (_, i) => Math.abs(Math.sin(i / 2.3)) * (0.3 + (i % 5) / 7))) await voice(p, { op: "voiceLevel", v });
    await voice(p, { op: "voicePartial", text: "送る" });
    await p.waitForTimeout(200);
    await p.waitForTimeout(300);
    await p.screenshot({ path: path.join(OUT, "voice-notes-panel-listening.png") });
    await p.close();
    p = await open({ w: 300, h: 140 });
    await glass(p);
    await host(p, { op: "show", mode: "note", note: { id: "s1", files: [], blocks: [{ t: "text", text: "Tickets for 12 Nov, row 7\nDentist Fri 14:30, bring the X-rays\n회의 자료 금요일까지 준비" }] }, list: LIST, voice: VOICE });
    await p.evaluate(() => document.activeElement.blur());
    await p.waitForTimeout(300);
    await p.screenshot({ path: path.join(OUT, "voice-notes-sticky.png") });
    await p.close();
  }

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`voice-notes: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
