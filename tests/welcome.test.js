// The welcome window (settings/welcome.js, docs/settings-window.md → Welcome) on the Settings page's mock host: the
// practice (three beats on the real rings, Rondell's events faked by mockPracticeBeat), each step's controls, preview
// and what Continue saves (the hotkey, file search, languages, Start with Windows, a key moving the premade AI
// actions), Finish and its ring, Skip all the way, ×, a save that fails, the keyboard, the smallest window and System →
// Welcome. node tests/welcome.test.js [out dir]
const path = require("path");
const fs = require("fs");
const root = path.join(__dirname, "..");
const out = process.argv[2] || path.join(__dirname, "out");
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, flushSave } = require("./lib/wait");
const PAGE = "file://" + path.join(root, "settings", "index.html") + "#still=1&";

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await require("./lib/browser").launch(chromium, { fast: true });
  const errors = [];
  // A page on the mock host; p.saves: what it saved, newest last
  async function open(mock, hash = "welcome=1", page = {}) {
    const p = await browser.newPage({ viewport: { width: 1080, height: 680 }, ...page });
    p.on("pageerror", (e) => errors.push(e.message));
    p.saves = []; p.closes = 0;   // (the mock host logs the window's close)
    p.on("console", async (m) => {
      if (m.text().startsWith("[mock host] save")) try { p.saves.push(await m.args()[1].jsonValue()); } catch (e) {}   // (a save logged as the page closes)
      if (m.text() === "[mock host] close") p.closes++;
    });
    await p.addInitScript((o) => { window.rondellMock = o; }, mock);
    // every op the page posts to Rondell, from its first (the welcome window never asks for a model download)
    await p.addInitScript(() => {
      window.posted = []; window.sentMsgs = [];
      document.addEventListener("DOMContentLoaded", () => { const post = host.post; host.post = (m) => { window.posted.push(m.op); window.sentMsgs.push(m); return post.call(host, m); }; });
    });
    await p.goto(PAGE + hash);
    await p.waitForSelector(hash.includes("welcome") ? ".wl-step" : "#nav .nav-b");
    return p;
  }
  const saved = async (p, test, what) => poll(async () => { await flushSave(p); return p.saves.filter(test).at(-1); }, { what });
  const title = (p) => p.textContent(".wl-title");
  const next = (p) => p.click(".wl-foot .btn.primary");
  const skip = (p) => p.click(".wl-foot .btn.ghost");
  // each render carries its label in the image (a tag in the corner, gone after the shot)
  const shot = async (p, name) => {
    await p.evaluate((t) => { const e = document.createElement("div"); e.id = "shotTag"; e.textContent = t; e.style.cssText = "position:fixed;left:428px;top:24px;z-index:99;padding:6px 10px;border-radius:8px;background:var(--pop);box-shadow:var(--pop-shadow);font:600 13px var(--font);color:var(--t1)"; document.body.append(e); }, `${name}`);
    await p.screenshot({ path: path.join(out, `onboarding-${name}.png`) });
    await p.evaluate(() => document.getElementById("shotTag").remove());
  };
  const noDownload = async (p) => p.evaluate(() => !window.posted.includes("builtinDownload"));
  const practice = (p) => p.evaluate(() => window.mockPractice.at(-1));
  const closeMsg = (p) => p.evaluate(() => window.sentMsgs.filter((m) => m.op === "close").at(-1));
  // no step shows a built-in model: no download row, no Install / Not now models choice
  const noModels = async (p) => !(await p.$(".wl-dl")) && !(await p.$(".wl-body .lrow:has-text('Install')")) && !(await p.$(".wl-uses")) && (await title(p)) !== "Models on this PC";
  const texts = (p, sel) => p.$$eval(sel, (e) => e.map((x) => x.textContent.trim()));
  const size = async (p) => (await texts(p, ".wl-body .wl-note")).join("|"), SIZE = "Downloads about 600 MB in the background.";
  const MESSY = "The   meeting  is at\nten    tomorrow.", CLEAN = "The meeting is at ten tomorrow.";
  const beat = (p) => p.evaluate(() => WL.beat), doneN = async (p) => (await p.$$(".wl-beats .lrow.done")).length;
  const play = (p, n) => p.evaluate((n) => window.mockPracticeBeat(n), n);
  const skipTry = async (p) => { for (let i = 0; i < 3; i++) await skip(p); };
  const notes = (p) => p.$$eval(".wl-left > .wl-note", (e) => e.filter((x) => !x.hidden).map((x) => x.textContent));

  // 1. A fresh install (the defaults' onboarded false) through every step. The practice comes first
  let p = await open({});
  ok(await p.$eval(".app", (a) => a.classList.contains("welcome")) && !(await p.isVisible("#nav")) && !(await p.isVisible("#closeBtn")), "the welcome window fills the window: no nav, no Settings close");
  ok((await title(p)) === "Try it" && (await p.textContent(".wl-count")) === "1 of 6" && (await p.isVisible(".wl-top .lockup")), "step 1 of 6, the practice, the lockup above it");
  ok((await p.evaluate(() => window.mockWelcome.join())) === "true", "opening tells Rondell the welcome is on (no ring or pill runs meanwhile)");
  ok(await noModels(p), "no models step, no download line");
  const LATER = "Anything you choose here can be changed in Settings.";
  ok((await notes(p)).join("|") === "", "nothing is chosen here, so nothing says it can be changed");
  // The practice on the real stock rings: Rondell mimics what a pill does outside it and says which ring opened. Three
  // beats, one line each, each done by its own event (another beat's is ignored), the next starting by itself
  const practiceOn = await p.evaluate(() => window.sentMsgs.filter((x) => x.op === "practice")), canned = await p.evaluate(() => window.mockPracticeCanned);
  ok(practiceOn.length === 1 && practiceOn[0].on && !("rings" in practiceOn[0]) && (await p.evaluate(() => window.posted.indexOf("welcome") < window.posted.indexOf("practice"))), "the practice is on once the welcome is, without rings");
  ok(["sel_spelling", "sel_improve", "sel_translate", "sel_reply", "sel_ask", "empty_ask", "*"].every((k) => typeof canned[k] === "string" && canned[k]) && canned.sel_spelling === CLEAN
    && !/librar|bibliotec/i.test(JSON.stringify(canned)), "a canned answer for each AI action, about this text: " + JSON.stringify(canned));
  const caps = { "!0": "Alt,0", "^Space": "Ctrl,Space" }[DEFAULTS.hotkeys[0]];
  const hk = caps.replace(",", "+"), LINES = [`Select the text, hold ${hk}, pick Clean up`, `Tap ${hk} with nothing selected`, "Draw a circle clockwise with the mouse"];
  ok((await texts(p, ".wl-beats .nm")).join("|") === LINES.join("|"), "three beats, one line each: " + (await texts(p, ".wl-beats .nm")).join("|"));
  ok((await p.$$(".wl-beats .nm kbd")).length === 2 * caps.split(",").length, "the hotkey as key chips");
  ok(!(await p.$(".wl-canvas .wl-ring")) && (await texts(p, ".wl-foot .btn")).join() === "Skip", "no ring drawn (the real one shows); only Skip");
  const picked = () => p.evaluate(() => [getSelection().toString(), document.activeElement === document.querySelector(".wl-try")]);
  ok((await picked()).join() === `${MESSY},true`, "the practice text is selected and focused: Rondell's copy reads it, its paste lands in it: " + JSON.stringify(await picked()));
  ok((await p.$eval(".wl-try", (e) => { const r = document.createRange(); r.selectNodeContents(e); return new Set([...r.getClientRects()].map((x) => Math.round(x.top))).size; })) === 2 && (await p.$eval(".wl-try", (e) => getComputedStyle(e).whiteSpace)) === "pre-wrap", "its line break and stray spaces show");
  ok((await p.getAttribute(".wl-try", "role")) === "textbox" && (await p.getAttribute(".wl-try", "aria-label")) === "Practice text" && (await p.getAttribute(".wl-canvas", "aria-hidden")) === null, "the editable is a labelled text box the canvas doesn't hide");
  const EV = [{ op: "practiceRing", ring: "text", gesture: false }, { op: "practiceRing", ring: "nothing", gesture: false }, { op: "practiceRing", ring: "nothing", gesture: true }];
  const NAMES = ["clean-up", "tap", "circle"];
  const paste = (text, type = "insertFromPaste") => p.evaluate(([text, type]) => { const t = document.querySelector(".wl-try"); t.textContent = text; t.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: type })); }, [text, type]);
  const at = (i) => p.waitForFunction((i) => WL.beat === i, i);
  const heard = (t) => poll(async () => (await p.evaluate(() => (document.querySelector("#live") || {}).textContent)) === t, { what: `the live region to say "${t}"` });
  for (let i = 0; i < 3; i++) {
    await heard(LINES[i].replace(hk, caps.replace(",", " + ")));   // the task, for a screen reader: the focus doesn't move to it
    ok((await beat(p)) === i && (await p.textContent(".wl-beats .lrow.sel .nm")) === LINES[i] && (await p.getAttribute(".wl-beats .lrow.sel", "aria-current")) === "step", `beat ${i + 1} now: ${LINES[i]}`);
    ok((await p.evaluate(() => window.mockPractice.join())) === Array(i + 1).fill("true").join(), `beat ${i + 1} turns the practice on again and never off: the ring the last one left open closes (Core, UiEvent::Practice), so the circle is seen`);
    await shot(p, `1-try-${i + 1}-${NAMES[i]}`);
    await p.evaluate((evs) => evs.forEach((m) => window.settingsHost(m)), [...EV.filter((_, j) => j !== i), { op: "practiced", id: "sel_ask", label: "Ask", prompt: false }, { op: "practiceNav", ring: "ai", back: false }, { op: "practiceTap", id: "x" }]);
    ok((await doneN(p)) === i && (await beat(p)) === i, `beat ${i + 1}: another beat's events don't count`);
    if (i === 0) {
      // Only what Clean up gives counts: the messy text differs from it in its spaces only
      for (const t of [MESSY, "The meeting is at  ten tomorrow.", "The meeting is at\nten tomorrow."]) { await paste(t, "insertText"); ok((await doneN(p)) === 0, `not done by ${JSON.stringify(t)}`); }
      // Another pill's paste, or the text emptied: Clean up can't make the expected text of it, so the practice text is back
      for (const [t, type] of [[canned.sel_improve, "insertFromPaste"], [MESSY.toUpperCase(), "insertFromPaste"], ["", "deleteContentBackward"]]) {
        await paste(t, type);
        ok((await p.textContent(".wl-try")) === t && (await doneN(p)) === 0, `${JSON.stringify(t)} is seen a moment, not done`);
        await p.waitForFunction((t) => document.querySelector(".wl-try").textContent === t, MESSY);
        ok((await picked()).join() === `${MESSY},true`, "then the practice text is back, selected and focused");
      }
      await paste("The meeting", "insertText");
      await p.waitForTimeout(1100);
      ok((await p.textContent(".wl-try")) === "The meeting", "typed text stays the user's");
    }
    await play(p, i + 1);
    await poll(async () => (await doneN(p)) === i + 1, { what: `beat ${i + 1} checked` });
    ok((await beat(p)) === i && (await p.getAttribute(`.wl-beats .lrow:nth-child(${i + 1})`, "aria-label")) === `${LINES[i].replace(hk, caps.replace(",", " + "))}, done`, `beat ${i + 1} checked, saying so in words; the next waits a moment`);
    if (i === 0) {
      ok((await p.textContent(".wl-try")) === CLEAN, "Clean up's paste is the text");
      await p.evaluate(() => { window.tryNode = document.querySelector(".wl-try"); paintWelcome(); paintWlPreview(); });
      ok(await p.evaluate((f) => document.querySelector(".wl-try") === window.tryNode && window.tryNode.textContent === f, CLEAN), "a repaint keeps the edited text (the editable isn't rebuilt)");
    }
    await p.evaluate(() => clearTimeout(WL.timer));   // (held for its render)
    await heard("Done");
    await shot(p, `1-try-${i + 1}-${NAMES[i]}-done`);
    await p.evaluate((i) => { WL.done[i] = false; wlBeatDone(i); }, i);
    await at(i + 1);
    if (!i) ok(await p.evaluate(() => getSelection().isCollapsed), "after the first beat nothing is selected in the text (the next want nothing selected)");
  }
  ok((await title(p)) === "Try it" && (await texts(p, ".wl-foot .btn")).join() === "Continue" && (await p.evaluate(() => document.activeElement === document.querySelector(".wl-foot .btn.primary"))) && (await practice(p)) === true, "all three: only Continue, focused");
  await shot(p, "1-try-4-continue");
  await next(p);
  ok((await practice(p)) === false && !(await p.evaluate(() => S.settings.onboarded)), "Continue leaves the practice: it's off, and the welcome goes on");
  // 2. The hotkey the practice used: the Shortcuts page's key chips
  ok((await title(p)) === "Hold to open the ring" && (await p.textContent(".wl-count")) === "2 of 6" && (await p.textContent(".wl-body .keychip")).includes(caps.split(",")[0]) && (await texts(p, ".wl-keys kbd")).join() === caps, "the default hotkey as a chip; the preview shows its keys (" + caps + ") over the ring");
  ok((await notes(p)).join("|") === LATER, "from here the quiet line says it can all be changed later");
  const mid = (sel) => p.$eval(sel, (e) => { const r = e.getBoundingClientRect(); return r.top + r.height / 2; });
  ok(Math.abs((await mid(".wl-body .keychip")) - (await mid(".wl-body .lrow"))) <= 1, "its keys sit in the middle of the row");
  ok((await p.$$(".wl-ring .rpill.only")).length === (await p.$$(".wl-ring .rpill")).length && !(await p.$(".wl-ring .rpill .rl")), "the hotkey's ring: icons only");
  ok(new Set(await p.$$eval(".wl-ring .rpill svg", (e) => e.map((x) => x.outerHTML))).size === (await p.$$(".wl-ring .rpill")).length, "each with an icon of its own");
  await shot(p, "2-hotkey");
  await next(p);
  // 3. File search: Recommended, Choose folders or Not now (no Index images: it would download a model)
  ok((await title(p)) === "Search your files" && (await p.textContent(".wl-body .lrow.sel .nm")) === "Recommended", "Recommended picked");
  ok((await texts(p, ".wl-body .lrow .nm")).join() === "Recommended,Choose folders,Not now" && !(await p.$("#wlImg")) && !(await p.$(".wl-body button.switch")) && await noModels(p), "three choices, no Index images row");
  ok((await size(p)) === SIZE, "file search's own download, said before Continue starts it: " + (await size(p)));
  await p.click(".wl-body .lrow:has-text('Not now')");
  ok((await p.textContent(".wl-none")) === "File search is off" && !(await p.$("#wlImg")) && (await size(p)) === "", "Not now: the bar says it's off, nothing downloads");
  await p.click(".wl-body .lrow:has-text('Choose folders')");
  await p.waitForSelector(".wl-body .lrow[title='D:\\\\Work']");
  ok(!(await p.$("#wlImg")) && (await size(p)) === SIZE, "Choose folders opens the folder picker and lists the folder, the same download; no Index images");
  ok(JSON.stringify(await p.evaluate(() => S.settings.files.roots)) === JSON.stringify(["D:\\Work"]) && !(await p.$(".wl-body .lrow[title='C:\\\\Users\\\\me']")),
    "Choose folders searches the picked folder only, not the home folder too: " + JSON.stringify(await p.evaluate(() => S.settings.files.roots)));
  await p.click(".wl-body .lrow:has-text('Recommended')");
  ok((await texts(p, ".wl-bar .wl-row .nm")).join("|") === "Budget 2027.xlsx|Отчёт о бюджете.pdf|予算メモ.docx|Budget", "the preview finds Latin, Cyrillic and Japanese names");
  await shot(p, "3-files");
  await next(p);
  let s = await saved(p, (x) => x.files.on === true, "file search on");
  ok(s.files.roots.length === 0, "Recommended: the home folder (no roots)");
  // 4. Languages: the shared list
  ok((await title(p)) === "Your languages" && (await p.$$(".wl-langs .opt")).length >= 21, "Your languages: the System page's list");
  await p.click(".wl-langs .opt:has-text('French')");
  ok((await saved(p, (x) => x.languages.includes("fr"), "French")) !== null, "a language checked is saved");
  await shot(p, "4-languages");
  await next(p);
  // 5. Start with Windows: on, on a first run
  ok((await title(p)) === "Start with Windows" && (await p.getAttribute("#wlStart ~ button.switch, .wl-body button.switch", "aria-checked")) === "true" && await p.isVisible(".wl-body .help"), "on (a first run), with its ?");
  ok((await saved(p, (x) => x.startup === true, "startup")) !== null && await p.isVisible(".wl-tray.on"), "saved on; the tray shows Rondell");
  await p.click(".wl-body button.switch");
  ok(await p.isVisible(".wl-tray.off"), "off: the tray icon goes");
  await p.click(".wl-body button.switch");
  ok((await p.textContent(".wl-count")) === "5 of 6" && (await texts(p, ".wl-foot .btn")).join("|") === "Skip|Continue", "Start with Windows: 5 of 6, Skip and Continue");
  await shot(p, "5-startup");
  await next(p);
  // 6. The last: a key for the premade actions: the preview is the ring they are in (the text ring's AI pill opens it); its pills on
  // the fast and strong presets change to the provider's colour, and to its logo where their icon is Auto
  ok((await title(p)) === "Add AI" && (await p.textContent(".wl-count")) === "6 of 6" && (await texts(p, ".wl-foot .btn")).join("|") === "Skip|Finish", "the last step, 6 of 6: Add AI, Skip and Finish");
  const STOCK = DEFAULTS.rings.find((r) => r.id === "ai").pills.slice(0, 8).map((x) => x.label).sort().join();   // (the ring lists them by slot)
  ok((await texts(p, ".wl-ring .rpill .rl")).sort().join() === STOCK && (await p.textContent(".wl-body .dd")).includes("Anthropic") && (await texts(p, ".wl-body .lrow .nm")).includes("Provider"), "Provider: Anthropic first; the ring as it is: " + (await texts(p, ".wl-ring .rpill .rl")) + " | " + (await texts(p, ".wl-body .lrow .nm")));
  ok((await p.textContent(".wl-body .wl-note")) === "You can add more providers later in Settings." && (await p.$$(".wl-ring .rpill svg")).length > 0, "more providers later; the ring's pills wear their icons");
  ok((await p.textContent(".wl-mail mark")) === CLEAN && (await texts(p, ".wl-mail-f")).join("|").includes("Subject"), "the ring over a mail being written, the practice sentence selected, tidy");
  const looks = () => p.$$eval(".wl-ring .rpill", (e) => e.map((x) => x.getAttribute("style").split("height:")[1]));
  const before = await looks();
  ok((await p.$$(".wl-ring .rpill.hot")).length === 1, "one pill a key works for is lit");
  await p.click(".wl-body .dd");
  await p.click(".popup .opt:has-text('OpenAI')");
  await p.fill("#wlKey", "sk-test-not-a-key");
  const ring = await texts(p, ".wl-ring .rpill .rl");
  ok(ring.sort().join() === STOCK, "a typed key keeps the actions' names: " + ring);
  const faces = Object.fromEntries(await p.$$eval(".wl-ring .rpill", (e) => e.map((x) => [x.textContent, x.querySelector("svg").outerHTML])));
  const oa = await p.evaluate(() => logo(PROVIDERS.openai.logo, 16).outerHTML);
  ok(faces.Ask === oa && new Set(Object.values(faces)).size === 4, "Ask wears the service's logo; Spelling, Improve and Reply their own icons");
  const after = await looks();
  ok(after.length === 4 && after.every((c, i) => c !== before[i]), "a typed key recolours every pill of the ring: " + after);
  await shot(p, "6-key");
  await next(p);
  s = await saved(p, (x) => x.providers.openai.keySource === "paste" && x.onboarded, "the key's save, with Finish's");
  const m = (id) => s.models.find((x) => x.id === id), pill = (id) => s.rings.flatMap((r) => r.pills).find((x) => x.id === id);
  ok(s.providers.openai.key === "mock-encrypted:" + Buffer.from("sk-test-not-a-key").toString("base64") && !("plainKey" in s.providers.openai), "the key went to the host, which keeps it encrypted (plainKey)");
  ok(m("fast").provider === "openai" && m("fast").model === "gpt-6-luna" && m("fast").name === "GPT-6 Luna" && m("strong").provider === "openai" && m("strong").model === "gpt-6.1-sol" && m("strong").name === "GPT-6.1 Sol",
    "the stock presets are made on OpenAI's models: " + JSON.stringify(s.models));
  ok(pill("sel_ask").label === "Ask" && pill("file_ask").label === "Ask" && pill("sel_spelling").label === "Spelling" && pill("sel_ask").steps[0].model === "fast", "no action is renamed; they keep their presets");
  ok(s.startup === true && s.languages.includes("de") && !(await p.$(".wl")), "Finish keeps what was chosen, saves onboarded and the welcome goes");
  ok(await poll(() => p.closes === 1, { what: "Finish's close" }), "a first run's Finish closes the window");
  // The save goes out before the close, which waits for it (a failed one keeps the window, settings.rs) and carries the ring:
  // once the window is gone Rondell opens the user's own at the mouse, with the welcome and the practice off by then
  const end = await p.evaluate(() => window.sentMsgs.map((m) => m.op + (m.op === "close" ? `:${m.saving}:${m.ring}` : m.op === "welcome" || m.op === "practice" ? `:${m.on}` : "")));
  ok(end.at(-1) === "close:true:true" && end.lastIndexOf("save") > end.lastIndexOf("welcome:false") && !end.includes("practice:true", end.lastIndexOf("practice:false")), "Finish: the welcome off, the save, then the close that opens the ring: " + end.slice(-4));
  ok((await p.evaluate(() => window.mockWelcome.join())) === "true,false", "Finish tells Rondell the welcome is off");
  await p.evaluate(() => endWelcome());
  ok((await p.evaluate(() => window.mockWelcome.join())) === "true,false", "a second end, with none open, posts no second off");
  ok(await noDownload(p) && !(await p.evaluate(() => window.posted.includes("welcomeEnded"))), "the walkthrough posts no builtinDownload; a closing window no welcomeEnded");
  await p.close();

  // 7. Skip every step: nothing chosen is kept, it's done (no key in a variable: one would make the presets)
  p = await open({ env: [] });
  await skip(p);
  ok((await beat(p)) === 1 && (await p.evaluate(() => getSelection().isCollapsed)) && (await doneN(p)) === 0 && (await p.evaluate(() => window.mockPractice.join())) === "true,true", "Skip: the next beat, unchecked; the text no longer selected (it wants nothing selected), an open ring closed");
  ok(await p.evaluate(() => document.activeElement.textContent === "Skip"), "Skip keeps the focus: the keyboard goes on with it");
  await skip(p);
  ok((await p.textContent(".wl-beats .lrow.sel .nm")) === LINES[2] && (await practice(p)) === true, "beat by beat to the last");
  await skip(p);
  ok((await title(p)) === "Hold to open the ring" && (await practice(p)) === false, "the last beat's Skip goes on to the next step, the practice off");
  for (let i = 2; i < 6; i++) { ok(await noModels(p) && (await p.textContent(".wl-count")) === `${i} of 6`, `step ${i}: no model shown`); await skip(p); }
  ok((await title(p)) === "Add AI" && await noModels(p), "Skip goes on to the last step; no model shown");
  await p.fill("#wlKey", "sk-typed-then-skipped");
  await skip(p);
  s = await saved(p, (x) => x.onboarded === true, "onboarded after the last Skip");
  ok(!(await p.$(".wl")) && await poll(() => p.closes === 1, { what: "the last Skip's close" }) && (await closeMsg(p)).ring === true, "the last step's Skip ends it as Finish does: the window goes and the ring opens");
  ok(s.files.on === false && !s.models.some((x) => x.id === "fast" || x.id === "strong") && s.providers.openai.keySource !== "paste" && s.providers.anthropic.keySource !== "paste" && !JSON.stringify(s).includes("sk-typed"), "skipped: no file search, no key (not the typed one either), no presets made");
  ok(s.startup === true, "Start with Windows is on for a fresh install whatever Skip does (it saves as it shows)");
  ok(await noDownload(p) && !(await p.evaluate(() => S.builtin && S.builtin.models.some((x) => x.state === "downloading"))), "skipped: nothing downloads");
  await p.close();

  // 8. × is done too, and on a first run the window goes; so does Alt+F4 (Rondell clicks #closeBtn, untrusted). In the middle
  // of a beat the practice goes with it, and no ring opens
  for (const [name, leave] of [["×", () => p.click(".wl-close")], ["Alt+F4", () => p.evaluate(() => document.getElementById("closeBtn").click())]]) {
    p = await open({});
    await leave();
    ok((await saved(p, (x) => x.onboarded === true, `onboarded after ${name}`)) !== null && !(await p.$(".wl")), `${name} saves onboarded`);
    ok(await poll(() => p.closes === 1, { what: "the window's close" }) && !("ring" in (await closeMsg(p))), `a first run's ${name} closes the window and opens no ring`);
    ok((await p.evaluate(() => window.mockWelcome.join())) === "true,false" && (await p.evaluate(() => window.mockPractice.join())) === "true,false", `${name} tells Rondell the welcome and its practice are off`);
    // a late event or timer of the practice finds it gone
    await p.evaluate(() => { window.settingsHost({ op: "practiceRing", ring: "nothing", gesture: false }); });
    await p.close();
  }
  // the window shown again on its kept page (op shown) ends it too
  p = await open({});
  await p.evaluate(() => window.settingsHost({ op: "shown", mode: "dark" }));
  ok((await practice(p)) === false && !(await p.$(".wl")), "a reopened window starts without the welcome, the practice off");
  await p.close();

  // 9. A save that can't go out at Finish: the window stays, as Settings, says so and opens no ring
  p = await open({});
  await skipTry(p);
  for (let i = 0; i < 4; i++) await skip(p);
  await p.fill("#wlKey", "sk-test-not-a-key");
  await p.evaluate(() => { const post = host.post; host.post = (m) => { if (m.op === "save") throw new Error("the host is gone"); return post(m); }; });
  await next(p);
  ok(!(await p.$(".wl")) && (await p.textContent("#saved")) === "Couldn't save" && await p.isVisible("#nav") && await p.isVisible("#closeBtn"), "Finish that can't save: Settings, saying Couldn't save");
  ok((await p.evaluate(() => window.posted.filter((o) => o === "close" || o === "welcomeEnded").join())) === "welcomeEnded" && p.closes === 0, "no close, so no ring; the window grows to Settings' size");
  ok((await p.evaluate(() => S.keyPending[WL.prov])) === "sk-test-not-a-key", "the key isn't lost: it goes with the next save");
  await p.close();

  // 10. The keyboard alone, first step to last: Tab reaches each step's way on, whatever has the focus shows it (a field by its
  // brighter edge), and no step loses it
  const RING = () => { const e = document.activeElement; if (!e || e === document.body) return "none"; if (e.classList.contains("wl")) return "step"; const o = e.closest(".wl-mail") || e, c = getComputedStyle(o); if (e.matches("input.input")) return c.getPropertyValue("--rim-sh").includes("1px") ? "ring" : "no brighter edge on the field"; return e.matches(":focus-visible") && c.outlineStyle !== "none" && parseFloat(c.outlineWidth) >= 2 ? "ring" : `no ring on ${e.outerHTML.slice(0, 90)}`; };
  p = await open({});
  ok((await p.evaluate(RING)) === "ring", "the first step starts in the practice text, its mail ringed: " + (await p.evaluate(RING)));
  const press = async (label) => {
    for (let i = 0; i < 40; i++) {
      if (await p.evaluate((l) => document.activeElement.textContent.trim() === l && document.activeElement.matches(".wl-foot .btn"), label)) { await p.keyboard.press("Enter"); return; }
      await p.keyboard.press("Tab");
      const r = await p.evaluate(RING);
      ok(r === "ring" || r === "none", `${await title(p)}: Tab shows where it is: ${r}`);
    }
    ok(false, `${await title(p)}: Tab never reaches ${label}`);
  };
  for (let i = 0; i < 3; i++) await press("Skip");
  for (const t of ["Hold to open the ring", "Search your files", "Your languages", "Start with Windows"]) { ok((await title(p)) === t && (await p.evaluate(RING)) === "step", `${t}: the focus is at the step's start`); await press("Continue"); }
  await press("Finish");
  ok(!(await p.$(".wl")) && (await closeMsg(p)).ring === true, "Finish by keyboard");
  await p.close();

  // 11. Light, and the smallest window (a 1280 x 720 screen at 150 %: 853 x 432): each step whole, its way on in sight
  for (const [name, page] of [["light", { colorScheme: "light" }], ["small", { viewport: { width: 853, height: 432 } }]]) {
    p = await open({}, "welcome=1", page);
    const fits = async (what) => {
      const bad = await p.evaluate(() => {
        const out = [], W = innerWidth, H = innerHeight, box = (s) => document.querySelector(s)?.getBoundingClientRect();
        for (const s of [".wl-title", ".wl-foot", ".wl-count", ".wl-close"]) { const r = box(s); if (r && (r.left < 0 || r.top < 0 || r.right > W + 0.5 || r.bottom > H + 0.5)) out.push(s + " leaves the window"); }
        const b = document.querySelector(".wl-body"), f = box(".wl-foot"), r = b.getBoundingClientRect();
        if (r.bottom > f.top + 0.5) out.push("the step's body covers its buttons");
        if (r.height < 44) out.push(`only ${r.height} px for the step's body`);
        if (b.scrollWidth > b.clientWidth + 1) out.push("the step's body scrolls sideways");
        // the preview: the ring's pills whole, off the keys and the mail's text
        const c = document.querySelector(".wl-canvas").getBoundingClientRect(), pills = [...document.querySelectorAll(".wl-ring .rpill")].map((e) => e.getBoundingClientRect()), hit = (a, e) => { const r = e && e.getBoundingClientRect(); return !!r && a.left < r.right && a.right > r.left && a.top < r.bottom && a.bottom > r.top; };
        if (pills.some((r) => r.left < c.left || r.right > c.right || r.top < c.top || r.bottom > c.bottom)) out.push("a pill leaves the desktop");
        if (pills.some((r) => hit(r, document.querySelector(".wl-keys")) || hit(r, document.querySelector(".wl-mail mark")))) out.push("a pill covers the keys or the text");
        return out;
      });
      ok(!bad.length, `${name}, ${what}: ${bad.join(", ")}`);
    };
    for (let i = 0; i < 3; i++) {
      await fits(`beat ${i + 1}`);
      const row = await p.$eval(".wl-beats .lrow.sel", (e) => { const r = e.getBoundingClientRect(), b = e.closest(".wl-body").getBoundingClientRect(); return r.top >= b.top - 0.5 && r.bottom <= b.bottom + 0.5; });
      ok(row, `${name}: beat ${i + 1}'s line is in sight`);
      await shot(p, `${name}-1-try-${i + 1}-${NAMES[i]}`);
      await play(p, i + 1);
      await poll(async () => (await doneN(p)) === i + 1, { what: `${name}: beat ${i + 1} checked` });
      await p.evaluate(() => clearTimeout(WL.timer));
      await shot(p, `${name}-1-try-${i + 1}-${NAMES[i]}-done`);
      await p.evaluate((i) => wlBeat(i + 1), i);
    }
    await fits("the practice done");
    await shot(p, `${name}-1-try-4-continue`);
    for (const t of ["2-hotkey", "3-files", "4-languages", "5-startup", "6-key"]) { await next(p); await fits(t); await shot(p, `${name}-${t}`); }
    await p.close();
  }

  // Choose folders: the arrows only pick it (no folder picker); a picker cancelled leaves file search as it was
  p = await open({ folderPick: "" });
  await skipTry(p);
  await skip(p);
  await p.focus(".wl-body .lrow.sel");
  await p.keyboard.press("ArrowDown");
  ok((await p.textContent(".wl-body .lrow.sel .nm")) === "Choose folders" && !(await p.evaluate(() => S.settings.files.roots.length)), "ArrowDown picks Choose folders and opens no picker");
  await p.click(".wl-body .lrow:has-text('Choose folders')");
  await next(p);
  ok((await title(p)) === "Your languages" && (await p.evaluate(() => S.settings.files.on)) === false, "no folder picked: file search isn't turned on for the whole home folder");
  await p.close();

  // 12. System → Welcome opens it again in the window as it is; done, Settings is back where it was
  const set = JSON.parse(JSON.stringify(DEFAULTS));
  set.onboarded = true;
  p = await open({ settings: set, defaults: DEFAULTS }, "page=settings&section=system");
  ok(!(await p.$(".wl")), "set up: it doesn't open by itself");
  await p.click(".wl-again");
  ok((await title(p)) === "Try it" && (await p.textContent(".wl-count")) === "1 of 6" && (await practice(p)) === true && (await picked()).join() === `${MESSY},true`, "System → Welcome opens it, at the practice");
  await p.click(".wl-close");
  ok((await practice(p)) === false, "closed in the middle of a beat: the practice is off");
  ok(!(await p.$(".wl")) && await p.isVisible("#nav") && await p.isVisible(".wl-again") && p.closes === 0, "closed: back on the System page, the window stays");
  ok(await p.evaluate(() => window.posted.filter((o) => o === "welcomeEnded").length === 1), "going on as Settings tells Rondell once (welcomeEnded: a window opened small grows)");
  // Rondell's focus (a fresh install's start) opens it on a loaded page too
  await p.evaluate(() => window.settingsHost({ op: "focus", pill: ":welcome" }));
  ok((await title(p)) === "Try it", "focus :welcome opens it");
  // opened again over itself: the last practice ends before the new one starts, and starts over
  await skip(p);
  await p.evaluate(() => { window.mockPractice = []; window.settingsHost({ op: "focus", pill: ":welcome" }); });
  ok((await p.evaluate(() => window.mockPractice.join())) === "false,true" && (await beat(p)) === 0 && (await p.textContent(".wl-try")) === MESSY, "opened over itself: the practice starts over");
  await skipTry(p);
  for (let i = 0; i < 4; i++) await skip(p);
  await next(p);
  ok(!(await p.$(".wl")) && await p.isVisible("#nav") && p.closes === 0 && !(await p.evaluate(() => window.posted.includes("close"))) && (await p.evaluate(() => window.posted.filter((o) => o === "welcomeEnded").length)) === 2, "its Finish goes back to Settings: no close, no ring");
  await p.close();

  // the file step names a download only when there is one: the models are here, or only the reranker is missing
  for (const [mock, line] of [[{}, ""], [{ rerankMissing: true }, "Downloads about 400 MB in the background."]]) {
    p = await open({ builtin: { installed: ["multilingual-e5-small"] }, ...mock });
    await p.waitForFunction(() => S.files);
    await skipTry(p);
    await skip(p);
    ok((await title(p)) === "Search your files" && (await size(p)) === line, `the search model is here${line ? ", the reranker isn't" : ""}: "${await size(p)}"`);
    await p.close();
  }

  // 13. The practice text is the English sentence whatever Your languages are (Latin, Cyrillic, Japanese)
  for (const langs of [["de", "en"], ["ru"], ["ja"]]) {
    const st = JSON.parse(JSON.stringify(DEFAULTS));
    st.languages = langs;
    p = await open({ settings: st, defaults: DEFAULTS });
    ok((await picked()).join() === `${MESSY},true`, `${langs[0]}: the practice text, selected`);
    await play(p, 1);
    await poll(async () => (await doneN(p)) === 1, { what: `${langs[0]}: the first beat checked` });
    await p.close();
  }
  // a paste with non-breaking spaces and space round it counts too
  p = await open({});
  await paste(" The\u00a0meeting is at\u00a0ten tomorrow. ");
  ok((await doneN(p)) === 1, "non-breaking spaces, space round it: the first beat done");
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
