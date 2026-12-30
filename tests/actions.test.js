// Record and replay (docs/actions-step.md): the agent's spec and risk tag in Node, then the Settings page in Chromium:
// normalization through a fake Rondell host (with the step's path in a lane), the Record round trip and its errors, and
// the editor on the mock host (recording, Which one, remove, the summary). node tests/actions.test.js [screenshot dir]
const fs = require("fs");
const path = require("path");
const A = require(path.join(__dirname, "..", "settings", "agent.js"));
const shots = process.argv[2] || path.join(__dirname, "out");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// The agent can't record: it adds the step empty, and the preview tags it as acting on apps
const CAT = { steps: [{ type: "open", title: "Open a website", desc: "", example: { type: "open", url: "https://" } },
  { type: "actions", title: "Replay", desc: "", example: { type: "actions", moves: false, speed: 1, actions: [] } }],
  enums: {}, vars: [], recipes: [], rules: [], slots: ["left"], kind: "selection", models: [], defaultModel: "", rings: [], pill: null };
ok(A.SPECS.actions && Object.keys(A.SPECS.actions.fields).join() === "recording", "the agent fills in nothing for Replay, it only names an open pill's recording");
ok(A.systemPrompt(CAT).includes("- actions: Replay."), "the prompt lists the step");
const r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "Pick", steps: [{ type: "open", url: "https://www.google.com/search?q=x" }, { type: "actions" }] }, note: "Record it." }), CAT);
ok(r.ok && r.pill.steps[1].type === "actions" && r.pill.steps[1].actions.length === 0 && r.pill.steps[1].speed === 1, "the reply gives an empty actions step: " + JSON.stringify(r.pill));
ok(A.riskOf({ type: "actions", actions: [] }) === "Clicks and types in apps", "the step is flagged as acting on the computer");
console.log(n + " unit checks passed");

if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, flushSave, settled, pause } = require("./lib/wait");
const page = "file://" + path.join(__dirname, "..", "settings", "index.html") + "#still=1";
const top = ".ed-steps > .steps > .step";
// the page saves an edit 400 ms after the change: flushSave saves it now; then wait until the fake host's log has what the check needs
const flushed = (pg, fn, what) => poll(async () => { await flushSave(pg); return pg.evaluate(fn); }, { what });

(async () => {
  fs.mkdirSync(shots, { recursive: true });
  const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
  const errors = [];

  // A fake host: the file as a page loads it, the posts it gets, and the replies the test sends
  const q = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  q.on("pageerror", (e) => errors.push(e.message));
  await q.addInitScript(() => {
    window.__posts = [];
    const click = (o) => Object.assign({ do: "click", button: "left", count: 1, app: "Chrome.exe", at: [10, 20], gap: 50 }, o);
    const settings = { version: 2, providers: {}, models: [{ id: "haiku", name: "Haiku", provider: "anthropic", model: "claude-haiku-5-5" }],
      rings: [{ id: "t", name: "Text", tap: "ring", pills: [
        { id: "pa", label: "Lane", slot: "left", steps: [{ type: "open", url: "https://example.com" },
          { type: "if", source: "selection", test: "link", yes: "continue", no: "stop", yesSteps: [{ type: "actions", moves: false, speed: 1, actions: [] }] }] },
        { id: "pb", label: "Messy", slot: "right", steps: [{ type: "actions", moves: "yes", speed: 3, actions: [
          click({ el: { role: "Hyperlink", name: "Inception", path: [] }, match: "exact", mods: ["shift", "nope", "ctrl"] }),
          click({ el: { role: "Button", name: "Go" }, match: "contains", text: "Go", count: 5, button: "back" }),
          click({ el: { role: "Button", name: "Stale" }, match: "bogus" }),
          click({ at: "nowhere" }), click({ app: "" }), { do: "type", text: "", app: "a.exe" }, { do: "type", text: "hi", app: "a.exe", gap: 99999 },
          { do: "scroll", delta: 0, at: [1, 2], app: "a.exe" }, { do: "scroll", delta: -2, at: [1, 2], app: "a.exe" },
          { do: "move", path: [] }, { do: "move", path: [[1, 2, 0], [3, "x", 4], [5, 6, 90]] }, { do: "fly" }, "junk", null] }] },
        { id: "pc", label: "Old", slot: "top", steps: [{ type: "keys", keys: "^c" }] }] }],
      rules: [{ id: "r", when: "text", ring: "t" }] };
    window.ipc = { postMessage: (t) => {
      const m = JSON.parse(t);
      window.__posts.push(m);
      const reply = (r) => setTimeout(() => window.settingsHost(r), 10);
      if (m.op === "load") reply({ op: "loaded", settings, defaults: null, env: [], monitors: [], icons: {} });
      if (m.op === "save") reply({ op: "saved", ok: true });
    } };
    window.__reply = (r) => window.settingsHost(r);
  });
  await q.goto(page);
  await q.waitForSelector(".rpill");

  // Normalization on save: speed, moves, match and the malformed actions
  await q.click(".rpill[data-id='pb']");
  await q.fill("#pillName", "Messier");
  await flushed(q, () => window.__posts.some((m) => m.op === "save"), "the pill's save");
  const saved = (await q.evaluate(() => window.__posts)).filter((m) => m.op === "save").at(-1).settings;
  const st = saved.rings[0].pills.find((p) => p.id === "pb").steps[0];
  ok(st.moves === false && st.speed === 1, "moves is a bool and a speed outside 0.5 / 1 / 2 / 4 becomes 1: " + JSON.stringify([st.moves, st.speed]));
  ok(st.actions.map((a) => a.do).join() === "click,click,click,type,scroll,move", "malformed actions are dropped: " + st.actions.map((a) => a.do).join());
  ok(st.actions[0].app === "chrome.exe" && !("match" in st.actions[0]), "apps are lowercase and exact is the default");
  ok(JSON.stringify(st.actions[0].mods) === '["ctrl","shift"]' && !("mods" in st.actions[1]), "a click's held keys are kept in order, unknown ones dropped: " + JSON.stringify(st.actions[0].mods));
  ok(st.actions[1].match === "contains" && st.actions[1].text === "Go" && st.actions[1].count === 1 && st.actions[1].button === "left", "a click's button, count and text are checked");
  ok(!("match" in st.actions[2]) && st.actions[2].el.name === "Stale", "an unknown match is dropped");
  ok(st.actions[3].gap === 10000 && st.actions[4].delta === -2 && st.actions[5].path.length === 2, "gap is capped, a move keeps its valid points");
  const old = saved.rings[0].pills.find((p) => p.id === "pc").steps;
  ok(old.length === 1 && old[0].type === "keys", "a pill without the step is unchanged");

  // Record inside an If's lane: the step is addressed by its path
  await q.click(".ed-back");
  await q.click(".rpill[data-id='pa']");
  await q.fill("#pillName", "Lane 2");
  await q.click(`${top}:nth-child(2) .lane[data-side='yes'] .step-main`);
  const rec = ".insp .act-rec";
  ok((await q.textContent(`${top}:nth-child(2) .lane[data-side='yes'] .step-sum`)) === "Record and replay" && (await q.getAttribute(`${top}:nth-child(2) .lane[data-side='yes'] .step-sum .step-warn`, "aria-label")) === "Nothing recorded yet", "an empty step says to record");
  ok(await q.isVisible(`${rec} button:has-text('Record')`) && !(await q.isVisible(".act-list")), "Record, and no list yet");
  await q.click(`${rec} button:has-text('Record')`);
  const post = (await q.evaluate(() => window.__posts)).filter((m) => m.op === "actionsRecord").at(-1);
  ok(post && JSON.stringify(post.step) === '[1,"yesSteps",0]' && post.pill.id === "pa" && post.moves === false && !("sample" in post), "actionsRecord carries the pill and the step's path, no sample: " + JSON.stringify(post && post.step));
  ok(post.pill.steps[1].yesSteps[0].type === "actions", "the pill is the editor's, with its steps");
  ok(await q.isVisible(`${rec} [role=status]:has-text('Recording')`) && await q.isDisabled(`${rec} .act-live button`) === false, "the page shows the recording state");
  await q.evaluate(() => window.__reply({ op: "actionsRecorded", step: [0], error: "other step" }));
  ok(await q.isVisible(`${rec} [role=status]`), "a reply for another step is ignored");
  await q.evaluate(() => window.__reply({ op: "actionsRecorded", step: [1, "yesSteps", 0], error: "Replay: couldn't read the page" }));
  ok(await q.$eval(`${rec} .help.warn`, (m) => !m.hidden && m.title.includes("couldn't read the page") && m.getAttribute("aria-label") === "Recording problem") && await q.isVisible(`${rec} button:has-text('Record')`), "an error shows inline and Record is back");
  await q.click(`${rec} button:has-text('Record')`);
  await q.evaluate(() => window.__reply({ op: "actionsRecorded", step: [1, "yesSteps", 0], actions: [{ do: "type", text: "hello", app: "notepad.exe", gap: 10 }] }));
  ok((await q.textContent(`${top}:nth-child(2) .lane[data-side='yes'] .step-sum`)) === "Record and replay · 1 in notepad.exe" && await q.isVisible(`${rec} button:has-text('Record again')`), "the actions are put into the step");
  ok(await q.evaluate(() => document.activeElement.textContent === "Record again"), "focus is back on Record");
  await flushed(q, () => { const s = window.__posts.filter((m) => m.op === "save").at(-1); return !!s && s.settings.rings[0].pills[0].steps[1].yesSteps[0].actions.length === 1; }, "the save with the recorded action");
  // Cancel tells Rondell to stop (the hotkeys come back), and its late reply is dropped
  await q.click(`${rec} button:has-text('Record again')`);
  await q.click(`${rec} .act-live button:has-text('Cancel')`);
  ok((await q.evaluate(() => window.__posts)).at(-1).op === "actionsStop", "Cancel sends actionsStop");
  await q.evaluate(() => window.__reply({ op: "actionsRecorded", step: [1, "yesSteps", 0], error: "Stopped before recording" }));
  ok(!(await q.isVisible(`${rec} .help.warn`)) && (await q.$$(".insp .act-row")).length === 1, "the reply after Cancel changes nothing");
  // Typing Rondell left out is said, with what was recorded
  await q.click(`${rec} button:has-text('Record again')`);
  await q.evaluate(() => window.__reply({ op: "actionsRecorded", step: [1, "yesSteps", 0], note: "Some typing wasn't recorded.",
    actions: [{ do: "click", button: "left", count: 1, app: "chrome.exe", at: [1, 2], mods: ["ctrl", "shift"], el: { role: "Hyperlink", name: "Docs" } }] }));
  ok(await q.$eval(`${rec} .help.warn`, (m) => !m.hidden && m.title === "Some typing wasn't recorded."), "the note is a warn mark after Record");
  ok((await q.textContent(".insp .act-row .act-t")) === "Ctrl+Shift+click “Docs” in chrome.exe", "a click with keys held says so");
  await q.close();

  // The editor on the mock host
  const p = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  await p.clock.install();   // time flows as usual; skip() steps the mock host's replies (the recording's 600 ms, Cancel's 50, Try it's 500) at once
  p.on("pageerror", (e) => errors.push(e.message));
  const saves = [];
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] save")) saves.push(await m.args()[1].jsonValue()); });
  // Armed before an action; `await wait()` after it gives the newest save since then that test accepts (the check that follows
  // is about it). The page saves an edit 400 ms after the change: flushSave saves it now.
  const nextSave = (test) => {
    const from = saves.length;
    return () => poll(async () => { await flushSave(p); return saves.slice(from).filter(test).at(-1); }, { what: "the save the check is about" });
  };
  const skip = (ms = 700) => p.clock.runFor(ms);
  const stepIn = (x) => x.rings.find((r) => r.id === "text").pills.find((q) => q.label === "Replay").steps[0];
  await p.goto(page);
  await p.waitForSelector(".nav-rings");
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  let wait = nextSave((x) => x.rings.find((r) => r.id === "text").pills.some((q) => q.label === "Replay"));
  await p.click(".sc-main:has-text('Replay')");
  await p.click(".toast:last-child .btn:has-text('Edit')");
  await p.click(`${top} > .step-head .step-main`);
  await p.waitForSelector(".insp .act-rec");
  let s = await wait();
  const step = () => stepIn(s);
  ok(step().type === "actions" && step().speed === 1 && step().moves === false && step().actions.length === 0, "the recipe adds an empty step");
  await p.click(".ed-pill");
  ok(await p.isVisible(".ed-pill svg"), "the pill has an icon");
  await p.click(`${top} > .step-head .step-main`);

  wait = nextSave((x) => stepIn(x).actions.length === 4);
  await pause(p);   // the mock host answers 600 ms after Record, on the page's clock: held before the click, the reply can't beat the check of the recording state
  await p.click(".act-rec button:has-text('Record')");
  ok(await p.isVisible(".act-live:has-text('Recording')"), "recording state while the mock host answers");
  await skip();
  await p.clock.resume();
  await p.waitForSelector(".act-row");
  s = await wait();
  ok((await p.$$(".act-row")).length === 4 && step().actions.length === 4, "the mock recording fills the list and is saved");
  ok((await p.textContent(`${top} > .step-head .step-sum`)) === "Record and replay · 4 in chrome.exe and game.exe", "the card counts the actions and names the apps");
  const rows = await p.$$eval(".act-row .act-t", (l) => l.map((x) => x.textContent));
  ok(rows[0] === "Click “Inception” in chrome.exe" && rows[1] === "Type christopher nolan{Enter}" && rows[2] === "Scroll down" && rows[3] === "Click at 120, 340 in game.exe", "action rows read as sentences: " + rows.join(" | "));
  ok((await p.$$(".act-row .badge:has-text('position only')")).length === 1 && (await p.$$(".act-which")).length === 1, "one position-only badge, one Which one");

  // Which one
  const whichLabel = await p.$eval(".act-which", (e) => e.getAttribute("aria-label") || (e.querySelector("[aria-label]") || {}).ariaLabel || "");
  ok(/^Which one, action \d+$/.test(whichLabel), "Which one names a recorded action, not a step: " + whichLabel);
  await p.click(".act-which");
  ok((await p.$$eval(".popup .opt", (l) => l.map((x) => x.textContent))).join() === "This item,First in its list,Item with text…", "Which one offers three rules");
  wait = nextSave((x) => stepIn(x).actions[0].match === "first");
  await p.click(".popup .opt:has-text('First in its list')");
  s = await wait();
  ok(step().actions[0].match === "first" && (await p.textContent(".act-row .act-t")) === "Click the first link in chrome.exe", "First in its list sets match");
  wait = nextSave((x) => stepIn(x).actions[0].match === "contains");
  await p.click(".act-which");
  await p.click(".popup .opt:has-text('Item with text…')");
  s = await wait();
  ok(step().actions[0].match === "contains" && step().actions[0].text === "Inception", "Item with text… starts from the element's name");
  ok(await p.isVisible(".act-more .tpl-edit"), "and shows a template field");
  await p.click(".act-more .tpl-edit");
  wait = nextSave((x) => stepIn(x).actions[0].text === "Inception 2010");
  await p.keyboard.type(" 2010");
  s = await wait();
  ok(step().actions[0].text === "Inception 2010", "the text is saved: " + step().actions[0].text);
  wait = nextSave((x) => !("match" in stepIn(x).actions[0]));
  await p.click(".act-which");
  await p.click(".popup .opt:has-text('This item')");
  s = await wait();
  ok(!("match" in step().actions[0]) && !("text" in step().actions[0]) && !(await p.isVisible(".act-more")), "This item is the default again");

  // Speed, movement, remove
  wait = nextSave((x) => stepIn(x).speed === 2);
  await p.click(".act-speed");
  await p.click(".popup .opt:has-text('2×')");
  s = await wait();
  ok(step().speed === 2 && (await p.textContent(`${top} > .step-head .step-sum`)) === "Record and replay · 4 in chrome.exe and game.exe", "speed is saved; the card's short setting leaves it out");
  wait = nextSave((x) => stepIn(x).moves === true);
  await p.click(".switch-row:has-text('Record mouse movement') .switch");
  s = await wait();
  ok(step().moves === true, "movement is saved");
  wait = nextSave((x) => stepIn(x).actions.length === 5);
  await p.click(".act-rec button:has-text('Record again')");
  await skip();
  await p.waitForSelector(".act-row:nth-child(5)");
  s = await wait();
  ok(step().actions.length === 5 && step().actions[0].do === "move" && (await p.textContent(".act-row .act-t")) === "Move the mouse (0.6 s)", "with movement on, the recording has a move first");
  wait = nextSave((x) => stepIn(x).actions.length === 4);
  await p.click(".act-row:nth-child(2) button[aria-label='Remove action 2']");
  s = await wait();
  ok(step().actions.length === 4 && step().actions[1].do === "type" && (await p.$$(".act-row")).length === 4, "remove takes one action out");
  ok(await p.evaluate(() => document.activeElement.getAttribute("aria-label") === "Remove action 2"), "focus moves to the row that took its place");
  for (let i = 0; i < 4; i++) await p.click(".act-row:first-child button[aria-label^='Remove']");
  ok((await p.$$(".act-row")).length === 0 && !(await p.isVisible(".act-list")) && await p.evaluate(() => document.activeElement.textContent === "Record"), "an empty list hides and focus goes to Record");
  ok((await p.textContent(`${top} > .step-head .step-sum`)) === "Record and replay" && (await p.getAttribute(`${top} > .step-head .step-sum .step-warn`, "aria-label")) === "Nothing recorded yet", "the card asks to record again");

  // Keyboard: Record is reachable and activates with Enter
  await p.focus(".act-rec button");
  await p.keyboard.press("Enter");
  await skip();
  await p.waitForSelector(".act-row");
  ok(await p.evaluate(() => document.activeElement.textContent === "Record again"), "keyboard: Enter records and focus returns to Record again");

  // A failure from the recorder shows inline
  await p.evaluate(() => { window.rondellMock = { recordError: "Replay: Chrome isn't running" }; });
  await p.click(".act-rec button:has-text('Record again')");
  await skip();
  await p.waitForSelector(".act-rec .help.warn:not([hidden])");
  ok((await p.$eval(".act-rec .help.warn", (m) => m.title)).includes("Chrome isn't running") && (await p.$eval(".act-rec .help.warn", (m) => m.previousElementSibling.textContent)) === "Record again" && (await p.$$(".act-row")).length === 5, "an error keeps the earlier actions");
  await p.evaluate(() => { window.rondellMock = {}; });
  await pause(p);   // (held before Record again, as above: the mock host's reply can't land before the wait for the recording state)
  await p.click(".act-rec button:has-text('Record again')");
  await p.waitForSelector(".act-live");
  await skip();
  await p.clock.resume();
  await p.waitForSelector(".act-live", { state: "detached" });
  ok((await p.$$(".act-row")).length === 5 && !(await p.isVisible(".act-rec .help.warn")), "a new recording replaces the list and clears the error");
  // Cancel on the mock host: it stops and answers, and the page drops the answer
  await pause(p);   // (held before Record again: the recording can't answer before Cancel is clicked)
  await p.click(".act-rec button:has-text('Record again')");
  await p.click(".act-live button:has-text('Cancel')");
  await skip(800);   // the host's answer (50 ms), and the 600 ms recording had it not been stopped
  await p.clock.resume();
  ok((await p.$$(".act-row")).length === 5 && !(await p.isVisible(".act-rec .help.warn")) && !(await p.isVisible(".act-live")), "Cancel leaves the list as it was");

  // Look: the editor with a recording
  await p.click(".act-row:nth-child(2) .act-which");
  await p.click(".popup .opt:has-text('Item with text…')");
  await p.click(".act-more .tpl-edit");
  await p.keyboard.type(" 2010");
  await settled(p);
  await p.screenshot({ path: path.join(shots, "actions-editor.png") });
  // the rows wrap instead of overflowing in a small window (the editor's own columns set the floor)
  await p.setViewportSize({ width: 900, height: 900 });
  await settled(p);
  ok(await p.evaluate(() => { const l = document.querySelector(".act-list").getBoundingClientRect(); return [...document.querySelectorAll(".act-row")].every((r) => r.getBoundingClientRect().right <= l.right + 1 && r.scrollWidth <= r.clientWidth + 1); }), "action rows stay inside their list at 900 px");

  // Run describes each action
  await p.setViewportSize({ width: 1200, height: 900 });
  await p.click(".ed-steps > .steps > .step:last-child > .step-head > .st-go");
  await skip(1000);
  await p.waitForSelector(".try-trace li");
  const lines = await p.$$eval(".try-trace li .tt-t", (l) => l.map((x) => x.textContent));
  ok(lines.length === 5 && lines.some((l) => /position only/.test(l)), "Run has a line per action: " + lines.join(" | "));

  await browser.close();
  ok(errors.length === 0, "no page errors: " + errors.join("; "));
  console.log(n + " checks passed");
})().catch((e) => { console.error(e); process.exit(1); });
