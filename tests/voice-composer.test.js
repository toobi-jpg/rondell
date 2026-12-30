// Voice input in the chat panel's composer: the mic in Send's place and beside
// the paperclip, listening (Stop, the waveform, words still being heard dimmer after the caret, loading and catching-up
// marks), finals, typing and Enter while listening, Escape, errors, Hold to record, Listen when chat opens and the
// microphone menu. Rondell's side is driven through window.qsVoice as answer.rs would.
// node tests/voice-composer.test.js [out dir]  
const fs = require("fs"), path = require("path");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const ROOT = path.join(__dirname, "..");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { until } = require("./lib/wait");
const out = process.argv[2];
const LIBDIR = path.join(ROOT, "QuickSearch", "lib");
const MIME = { js: "text/javascript", woff2: "font/woff2", css: "text/css" };
const template = fs.readFileSync(path.join(ROOT, "QuickSearch", "template.html"), "utf8");
const pageHtml = (d, theme) => template.replace("__QS_DATA__", () => JSON.stringify(d).replace(/</g, "\\u003c"))
  .replace("__QS_VIEW__", "advanced").replace("__QS_THEME__", theme).replace("__QS_SIZE__", "m");
const ANSWER = {
  kind: "answer", provider: "Claude", question: "Какая погода будет в Казани в субботу?", context: "", files: [],
  label: "Quick Search · Sonnet", created: "2026-10-23T09:41:00", requestedModel: "claude-sonnet-5-5", effort: "medium", followup: true, nonce: "n0",
  elapsedMs: 3100, error: "", model: "claude-sonnet-5-5", stop: "end_turn", queries: [], sources: [],
  parts: [{ t: "Sunny, 14 °C by noon; light wind from the west.", c: [] }],
  usage: { input: 2400, cached: 0, output: 120, searches: 0, usd: 0.004 }, followups: [],
};
const DEVICES = [{ id: "{0.0.1.00000000}.{a1}", name: "Microphone (Realtek(R) Audio)" }, { id: "{0.0.1.00000000}.{b2}", name: "Headset (USB Audio)" },
  { id: "{0.0.1.00000000}.{c3}", name: "マイク (USB Webcam)" }];
const VOICE = { op: "voice", on: true, hold: false, listen: false, device: "default", devices: DEVICES };
// The panel's glass and header behind the page, for the screenshots
const BACKDROP = `html.panel body { background: var(--ring); } html.panel main { padding-top: 66px !important; }
  html.panel body::before { content: "Погода в Казани"; position: absolute; z-index: 4; inset: 0 0 auto 0; height: 56px; display: flex; align-items: center;
    padding: 0 22px; font: 600 13.5px "Segoe UI", system-ui, sans-serif; color: var(--text); background: inherit; }`;

(async () => {
  const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
  const ctx = await browser.newContext({ viewport: { width: 640, height: 520 } });
  const served = {}, errors = [];
  await ctx.route("**/*", (route) => {
    const u = new URL(route.request().url());
    if (u.hostname === "qs.localhost") {
      const rel = decodeURIComponent(u.pathname.slice(1));
      if (rel.startsWith("lib/")) {
        // the shared menu's one copy is Settings' (qsguard Served::Shared)
        const f = ["menu.js", "menu.css"].includes(rel.slice(4)) ? path.join(ROOT, "settings", rel.slice(4)) : path.join(LIBDIR, rel.slice(4));
        return fs.existsSync(f) ? route.fulfill({ path: f, contentType: MIME[f.split(".").pop()] }) : route.fulfill({ status: 404, body: "" });
      }
      return served[rel] ? route.fulfill({ contentType: "text/html", body: served[rel] }) : route.fulfill({ status: 404, body: "" });
    }
    return route.abort();
  });
  let pages = 0;
  const open = async ({ theme = "dark", d = ANSWER } = {}) => {
    const file = `v${++pages}.html`;
    served[file] = pageHtml(d, theme);
    const p = await ctx.newPage();
    p.on("pageerror", (e) => errors.push(e.message));
    await p.addInitScript(() => { window.__msgs = []; window.ipc = { postMessage: (m) => window.__msgs.push(m) }; });
    await p.goto("http://qs.localhost/" + file + "?panel&shown");
    await p.waitForSelector(".composer textarea");
    return p;
  };
  // (every press says engaged; the panel's height follows the page's, a ResizeObserver frame later)
  const msgs = (p) => p.evaluate(() => window.__msgs.filter((m) => m !== "engaged" && !m.startsWith("height:")));
  const clear = (p) => p.evaluate(() => { window.__msgs.length = 0; });
  const voice = (p, op) => p.evaluate((op) => window.qsVoice(op), op);
  const state = (p) => p.evaluate(() => {
    const q = (s) => document.querySelector(s), send = q(".composer .send"), mic = q(".composer .mic"), ta = q(".composer textarea");
    const pt = q(".composer .vmirror .pt");
    return { mode: send.dataset.mode, label: send.getAttribute("aria-label"), sendBg: getComputedStyle(send).backgroundColor, sendCls: send.className,
      mic: getComputedStyle(mic).display !== "none", micCls: mic.className, listening: q(".composer").classList.contains("listening"), wave: getComputedStyle(q(".composer .vwave")).display,
      value: ta.value, caret: [ta.selectionStart, ta.selectionEnd], mirror: !q(".composer .vmirror").hidden, pt: pt ? pt.textContent : null,
      ptColor: pt ? getComputedStyle(pt).color : "", taColor: getComputedStyle(ta).color, dots: !!q(".vmirror .vind.dots"), behind: !!q(".vmirror .vind.behind"),
      note: q(".composer .fail:not([hidden])") ? q(".composer .fail").title : "", line: !!q(".note.fail") };
  });

  // --- No voice (not installed, off): the composer is as before, no mic ---
  let p = await open();
  let s = await state(p);
  ok(s.mode === "send" && s.label === "Send" && !s.mic && s.wave === "none", "without voice there's no mic: " + JSON.stringify(s));

  // --- Voice on, empty: Send's place is the mic (the accent fill), no quiet mic ---
  await voice(p, VOICE);
  s = await state(p);
  ok(s.mode === "mic" && s.label === "Talk" && !s.mic && s.sendBg === "rgb(238, 234, 227)", "empty: Send's place is the mic, on the accent: " + JSON.stringify(s));
  const glyph = await p.$eval(".composer .send svg path", (e) => e.getAttribute("d"));
  ok(glyph.startsWith("M 12 2 L 12 2 A 3 3"), "its glyph is Iconoir's microphone");
  // With text: Send is back, the quiet mic beside the paperclip, 4 px apart
  await p.fill(".composer textarea", "Hello");
  s = await state(p);
  const gap = await p.evaluate(() => { const r = (s) => document.querySelector(s).getBoundingClientRect(); return [r(".composer .mic").left - r(".composer .attach").right, r(".composer .send").left - r(".composer .mic").right, r(".composer .mic").width]; });
  ok(s.mode === "send" && s.mic && gap.join() === "4,4,32", "with text: Send, and a quiet 32 px mic between the paperclip and it: " + JSON.stringify([s, gap]));
  ok((await p.$eval(".composer .mic", (e) => getComputedStyle(e).backgroundColor)) === "rgba(0, 0, 0, 0)", "the quiet mic has no fill");

  // --- Listening: from the quiet mic, the caret at the end ---
  await clear(p);
  await p.click(".composer .mic");
  s = await state(p);
  ok((await msgs(p)).includes("voiceStart"), "a click posts voiceStart");
  ok(s.mode === "listen" && s.label === "Stop listening" && !s.mic && s.listening && s.wave === "flex", "listening: Stop in Send's place, the waveform shown: " + JSON.stringify(s));
  ok(s.dots && s.mirror, "until the model is ready, three dots wait after the caret (the mic records)");
  const flat = await p.$$eval(".composer .vwave i", (l) => l.map((i) => i.getBoundingClientRect().height));
  ok(flat.length === 10 && flat.every((h) => h <= 2.5), "silent, the waveform is a flat row of dots: " + flat);
  for (const v of [0.2, 0.6, 0.9, 0.4]) await voice(p, { op: "voiceLevel", v });
  await p.waitForTimeout(150);   // (each bar eases over 90 ms)
  const wave = await p.$$eval(".composer .vwave i", (l) => l.map((i) => Math.round(i.getBoundingClientRect().height)));
  ok(wave.slice(-4).every((h) => h > 3) && wave[0] <= 2, "speaking, the newest levels rise at the right: " + wave);
  await voice(p, { op: "voiceReady" });
  ok(!(await state(p)).dots, "voiceReady: the dots go");

  // Partial words: dimmer after the caret, in the field already; then final, committed, the caret after it
  await voice(p, { op: "voicePartial", text: "how are" });
  s = await state(p);
  ok(s.value === "Hello how are" && s.pt === " how are" && s.caret.join() === "5,5", "a partial goes after the caret with its space: " + JSON.stringify(s));
  ok(s.taColor === "rgba(0, 0, 0, 0)" && s.ptColor !== "rgb(237, 235, 231)", "the field's own text is transparent; the mirror draws the partial dimmer: " + JSON.stringify(s));
  await voice(p, { op: "voicePartial", text: "how are you" });
  await voice(p, { op: "voiceFinal", text: "How are you?" });
  s = await state(p);
  ok(s.value === "Hello How are you?" && s.caret.join() === "18,18" && s.pt === "", "the final replaces it, the caret after it: " + JSON.stringify(s));
  // CJK: no space between characters; Cyrillic after it gets one
  await voice(p, { op: "voiceFinal", text: "来週の会議" });
  await voice(p, { op: "voiceFinal", text: "資料" });
  s = await state(p);
  ok(s.value === "Hello How are you? 来週の会議資料", "no space between CJK words: " + s.value);
  // Catching up: one dot after the frozen partial
  await voice(p, { op: "voicePartial", text: "金曜日までに" });
  await voice(p, { op: "voiceBehind", v: true });
  s = await state(p);
  ok(s.behind && !s.dots && s.pt === "金曜日までに", "behind: one dot after the partial: " + JSON.stringify(s));
  await voice(p, { op: "voiceBehind", v: false });
  ok(!(await state(p)).behind, "caught up: the dot goes");

  // Typing stops listening; the words still being heard keep their place and the final lands there
  await clear(p);
  await p.evaluate(() => { const t = document.querySelector(".composer textarea"); t.setSelectionRange(0, 0); });
  await p.keyboard.type("Hi. ");
  s = await state(p);
  ok((await msgs(p)).includes("voiceStop") && s.mode !== "listen" && s.pt === "金曜日までに", "typing stops listening; the partial stays: " + JSON.stringify(s));
  await voice(p, { op: "voiceFinal", text: "金曜日までに。" });
  await voice(p, { op: "voiceDone" });
  s = await state(p);
  ok(s.value === "Hi. Hello How are you? 来週の会議資料金曜日までに。" && s.caret.join() === "4,4" && !s.mirror, "the final lands after the moved text, the caret stays the reader's: " + JSON.stringify(s));
  ok(s.mode === "send" && s.mic && s.taColor !== "rgba(0, 0, 0, 0)", "done: Send and the quiet mic again, the field draws its own text");

  // Enter while listening sends what's there, the partial too, and cancels the rest
  await p.fill(".composer textarea", "");
  await p.click(".composer .send");
  await voice(p, { op: "voiceReady" });
  await voice(p, { op: "voicePartial", text: "Сколько стоит билет" });
  await clear(p);
  await p.keyboard.press("Enter");
  const posted = await msgs(p);
  const fu = posted.find((m) => m.startsWith("followup:"));
  ok(posted.includes("voiceCancel") && fu && JSON.parse(fu.slice(9)).text === "Сколько стоит билет", "Enter sends the partial too and cancels: " + posted.join(" | "));
  await voice(p, { op: "voiceFinal", text: "Сколько стоит билет?" });
  ok((await state(p)).value === "", "what comes after a cancel is dropped");
  await p.evaluate(() => window.qsStream({ cmd: "qs-stream", file: "v1.html", op: "error", nonce: JSON.parse(window.__msgs.find((m) => m.startsWith("followup:")).slice(9)).nonce, error: "x", retry: false }));
  await p.close();

  // Escape stops listening first, then (empty) closes the panel
  p = await open();
  await voice(p, VOICE);
  await p.click(".composer .send");
  await clear(p);
  await p.keyboard.press("Escape");
  ok((await msgs(p)).join() === "voiceStop", "Escape while listening only stops it: " + (await msgs(p)));
  await voice(p, { op: "voiceDone" });
  await p.keyboard.press("Escape");
  ok((await msgs(p)).includes("close"), "then Escape closes the empty panel");

  // Errors: not enough memory (warn mic, a line), blocked (red mic; a click opens Windows' page, the next one listens)
  await voice(p, VOICE);
  await p.click(".composer .send");
  const top0 = await p.$eval(".composer", (c) => c.getBoundingClientRect().top);
  await voice(p, { op: "voiceError", code: "no-memory" });
  await p.mouse.move(0, 0);
  await p.waitForTimeout(250);   // (the fill fades over 160 ms)
  s = await state(p);
  ok(s.mode === "mic" && /warn/.test(s.sendCls) && s.note === "Not enough memory to listen" && s.sendBg === "rgba(0, 0, 0, 0)", "no memory: a warn mic without the fill and a warning mark: " + JSON.stringify(s));
  // the warning: a triangle in the composer's own row beside the paperclip, named, described by its words, focusable,
  // said by the page's live region; the composer stays where it was (no line above it)
  const fm = await p.$eval(".composer .fail", (b) => ({ row: b.parentElement.matches(".composer") && b.nextElementSibling.matches(".attach"), label: b.getAttribute("aria-label"),
    desc: document.getElementById(b.getAttribute("aria-describedby")).textContent, live: document.getElementById("sr-live").textContent, top: b.closest(".composer").getBoundingClientRect().top }));
  await p.focus(".composer .fail");
  if (out) await p.screenshot({ path: path.join(out, "voice-composer-warning.png") });
  const focused = await p.evaluate(() => document.activeElement.matches(".composer .fail"));
  ok(fm.row && fm.label === "Problem" && fm.desc === s.note && fm.live === s.note && fm.top === top0 && focused && !s.line, "the warning: a focusable mark beside the paperclip, its words described and announced, the composer not moved: " + JSON.stringify({ ...fm, top0, focused }));
  ok((await p.$eval(".composer .send path", (e) => e.getAttribute("d"))).startsWith("M 21 14 L 21 18"), "its glyph is microphone-warning");
  await p.click(".composer .send");
  await voice(p, { op: "voiceError", code: "mic-blocked" });
  s = await state(p);
  ok(/bad/.test(s.sendCls) && s.note === "Microphone blocked in Windows", "blocked: a red mic and a line: " + JSON.stringify(s));
  await clear(p);
  await p.click(".composer .send");
  ok((await msgs(p)).join() === "voicePrivacy" && (await state(p)).mode === "mic", "a click on it opens Windows' microphone page, not listening yet");
  await p.click(".composer .send");
  s = await state(p);
  ok((await msgs(p)).includes("voiceStart") && s.note === "" && s.mode === "listen", "the next click listens, the line gone: " + JSON.stringify(s));
  await voice(p, { op: "voiceError", code: "load-failed" });
  ok((await state(p)).note === "Voice input couldn't start", "another error: a plain line");
  // A microphone lost after voiceListening (Rust: the error, then the take's last words and voiceDone): they still land
  await p.click(".composer .send");
  await voice(p, { op: "voiceReady" });
  await voice(p, { op: "voiceListening" });
  await voice(p, { op: "voicePartial", text: "last words" });
  await voice(p, { op: "voiceError", code: "no-mic" });
  s = await state(p);
  ok(s.note === "No microphone found" && s.pt === "last words" && s.mode !== "listen", "mic lost: the line, the words still being heard stay: " + JSON.stringify(s));
  await voice(p, { op: "voiceFinal", text: "last words." });
  await voice(p, { op: "voiceDone" });
  s = await state(p);
  ok(s.value === "last words." && !s.mirror && s.note === "No microphone found", "its final lands, done: " + JSON.stringify(s));
  // A microphone that didn't open (no voiceListening; Rust sends voiceDone after the error): the next click listens
  await p.fill(".composer textarea", "");
  await p.click(".composer .send");
  await voice(p, { op: "voiceLevel", v: 0.4 });   // (levels alone don't say the mic opened)
  await voice(p, { op: "voiceError", code: "no-mic" });
  await voice(p, { op: "voiceDone" });
  await clear(p);
  await p.click(".composer .send");
  ok((await msgs(p)).join() === "voiceStart", "mic didn't open: the next click listens: " + (await msgs(p)));
  await p.close();

  // Hold to record: the press listens until the release
  p = await open();
  await voice(p, { ...VOICE, hold: true });
  await clear(p);
  const b = await p.$eval(".composer .send", (e) => { const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; });
  await p.mouse.move(b[0], b[1]);
  await p.mouse.down();
  ok((await state(p)).mode === "listen", "held: listening");
  await p.mouse.up();
  ok((await msgs(p)).join() === "voiceStart,voiceStop", "released: stopped, a click doesn't start it again: " + (await msgs(p)));
  await p.close();

  // Hold to record, listening it didn't start (Listen when chat opens): a click on Stop stops it
  p = await open();
  await voice(p, { ...VOICE, hold: true, listen: true });
  await clear(p);
  await p.click(".composer .send");
  ok((await msgs(p)).join() === "voiceStop", "held mode, listening already: Stop stops it: " + (await msgs(p)));
  await p.close();

  // An edit into the words still being heard cancels: they stay as typed, the final is dropped (no doubled words)
  p = await open();
  await voice(p, VOICE);
  await p.click(".composer .send");
  await voice(p, { op: "voicePartial", text: "hello world" });
  await p.evaluate(() => document.querySelector(".composer textarea").setSelectionRange(5, 5));
  await clear(p);
  await p.keyboard.type("X");
  await voice(p, { op: "voiceFinal", text: "hello world" });
  s = await state(p);
  ok((await msgs(p)).join() === "voiceCancel" && s.value === "helloX world" && !s.mirror, "typed into the pending words: cancelled, no doubling: " + JSON.stringify(s));
  // Enter in an empty field while listening: cancelled, the mic back in Send's place
  await p.fill(".composer textarea", "");
  await p.click(".composer .send");
  await p.keyboard.press("Enter");
  s = await state(p);
  ok(s.mode === "mic" && !s.listening, "Enter with nothing heard: back to the mic: " + JSON.stringify(s));
  // Voice switched off with words pending: they go
  await p.click(".composer .send");
  await voice(p, { op: "voicePartial", text: "still hearing" });
  await voice(p, { ...VOICE, on: false });
  s = await state(p);
  ok(s.value === "" && s.mode === "send" && !s.mic, "voice off: the pending words go with it: " + JSON.stringify(s));
  await p.close();

  // Listen when chat opens: once, as the composer is there
  p = await open();
  await clear(p);
  await voice(p, { ...VOICE, listen: true });
  await voice(p, { ...VOICE, listen: true });
  ok((await msgs(p)).filter((m) => m === "voiceStart").length === 1 && (await state(p)).mode === "listen", "listen on open: listening once: " + (await msgs(p)));
  ok(await p.evaluate(() => document.activeElement === document.querySelector(".composer textarea")), "the composer has the keyboard");
  await voice(p, { ...VOICE, on: false });
  s = await state(p);
  ok((await msgs(p)).includes("voiceCancel") && s.mode === "send" && !s.mic, "voice switched off: cancelled, no mic");
  await p.close();

  // The microphone menu: right-click the mic
  p = await open();
  await voice(p, VOICE);
  await p.click(".composer .send", { button: "right" });
  const menu = await p.evaluate(() => [...document.querySelectorAll(".vmenu .opt")].map((b) => [b.querySelector(".grow").textContent, b.getAttribute("aria-checked"), b.getAttribute("role")]));
  ok(JSON.stringify(menu.map((m) => m[0])) === JSON.stringify(["Default", "Communications", ...DEVICES.map((d) => d.name), "Hold to record"]), "rows: Default, Communications, each mic, Hold to record: " + JSON.stringify(menu));
  ok(menu[0][1] === "true" && menu.slice(1, 5).every((m) => m[1] === "false") && menu[5][2] === "menuitemcheckbox", "a check on the one in use; Hold to record a switch");
  ok(await p.evaluate(() => !!document.querySelector(".menu-layer > .vmenu.popup.olist .dd-list .dd-sec:empty") && !!document.querySelector(".vmenu .opt-sw .switch") && !document.querySelector(".vmenu .dd-sec:not(:empty)")),
    "the shared list (menu.js): a hairline before Hold to record, the shared switch, no headings");
  ok(await p.evaluate(() => document.activeElement.closest(".vmenu") !== null && getComputedStyle(document.querySelector(".vmenu .opt")).height === "34px"), "the keyboard in the menu; 34 px rows (menu.css)");
  await p.waitForTimeout(250);   // (the popup grows in over 160 ms)
  const place = await p.evaluate(() => { const m = document.querySelector(".vmenu").getBoundingClientRect(), a = document.querySelector(".composer .send").getBoundingClientRect(); return [Math.round(a.right - m.right), Math.round(a.top - m.bottom), Math.round(m.top - a.bottom)]; });
  ok(place[0] === 0 && (place[1] === 6 || place[2] === 6), "over the mic or under it, right edges lined up: " + place);
  if (out) await p.screenshot({ path: path.join(out, "voice-composer-menu.png") });
  await clear(p);
  await p.click(".vmenu .opt-sw");
  await p.click(`.vmenu .opt >> text=${DEVICES[1].name}`);
  ok((await msgs(p)).join() === `voiceHold:1,voiceDevice:${DEVICES[1].id}` && !(await p.$(".vmenu:not(.out)")), "Hold to record and a pick post; a pick closes the menu: " + (await msgs(p)));
  await p.click(".composer .send", { button: "right" });
  ok((await p.$eval(".vmenu:not(.out) .opt-sw", (e) => e.getAttribute("aria-checked"))) === "true" && (await p.$eval(`.vmenu:not(.out) .opt:has-text("${DEVICES[1].name}")`, (e) => e.getAttribute("aria-checked"))) === "true", "reopened: the new pick and the switch on");
  await p.keyboard.press("Escape");
  ok(!(await p.$(".vmenu:not(.out)")) && (await p.evaluate(() => document.activeElement.classList.contains("send"))) && !(await msgs(p)).includes("close"), "Escape closes the menu, back to the mic, the panel stays");
  await p.close();

  // --- Renders: dark and light, at rest and listening ---
  if (out) {
    for (const theme of ["dark", "light"]) {
      p = await open({ theme });
      await p.addStyleTag({ content: BACKDROP });
      await voice(p, VOICE);
      await p.evaluate(() => document.activeElement.blur());
      await p.screenshot({ path: path.join(out, `voice-composer-${theme}-rest.png`) });
      await p.fill(".composer textarea", "А если поехать");
      await p.click(".composer .mic");
      await voice(p, { op: "voiceReady" });
      for (const v of [0.1, 0.5, 0.8, 0.3, 0.9, 0.6, 0.2, 0.7, 0.4, 0.8]) await voice(p, { op: "voiceLevel", v });
      await voice(p, { op: "voicePartial", text: "в воскресенье утром" });
      await p.mouse.move(0, 0);
      await p.waitForTimeout(250);
      await p.screenshot({ path: path.join(out, `voice-composer-${theme}-listening.png`) });
      await p.close();
    }
  }

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`voice-composer: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
