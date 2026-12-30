// The key recorder (controls.js keyChips): symbol keys by scan code whatever the layout (Alt + ^ on a German keyboard,
// the ISO key next to Shift), chips showing what the key types on the user's layout (keyLabels; the mock's are a German
// keyboard's), the warning line cleared when the recording stops (Cancel, a click away, Esc, Rondell's end) or a chip goes
// and spanning a Shortcuts row, and keys recorded by their US symbol migrated once (tests/fixtures/symbol-keys.json, as
// store.rs migrate_keys).
// node tests/key-recorder.test.js [out dir] 
const fs = require("fs");
const path = require("path");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { poll, flushSave } = require("./lib/wait");
const { withOldRings } = require("./lib/stock-rings");
const root = path.join(__dirname, "..");
const out = process.argv[2] || path.join(__dirname, "out");
const page = "file://" + path.join(root, "settings", "index.html") + "#still=1";
const DEFAULTS = withOldRings(JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8").replace(/^﻿/, "")));
const FIXTURE = JSON.parse(fs.readFileSync(path.join(__dirname, "fixtures", "symbol-keys.json"), "utf8"));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const clone = (o) => JSON.parse(JSON.stringify(o));
const J = JSON.stringify;

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  // the text ring keeps Alt + 1, its Improve pill Alt + 2; its Ask pill has only a gesture, so the Pills card lists it with + Key
  const mockOf = (edit = () => {}) => {
    const s = clone(DEFAULTS);
    s.gesture = { points: [], ms: 0, margin: 20, timeMargin: 60, size: 0, useSize: false, sizeMargin: 50 };
    const t = s.rings.find((r) => r.id === "text");
    t.hotkeys = ["!1"];
    t.pills.find((x) => x.id === "sel_improve").hotkey = "!2";
    t.pills.find((x) => x.id === "sel_ask").gesture = { points: [[100, 100], [900, 900]], ms: 500, margin: 20 };
    edit(s);
    return { settings: s, defaults: clone(DEFAULTS), keyCatch: true };
  };
  const open = async (hash, mock) => {
    const p = await browser.newPage({ viewport: { width: 1200, height: 900 } });
    p.on("pageerror", (e) => errors.push(e.message));
    p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
    await p.addInitScript((mock) => {
      window.__saves = [];
      window.rondellMock = mock;
      const log = console.log;
      console.log = (...a) => { if (a[0] === "[mock host] save") window.__saves.push(JSON.parse(JSON.stringify(a[1]))); log(...a); };
    }, mock);
    await p.goto(page + hash);
    await p.waitForSelector("#view > .page, .rb");
    return p;
  };
  const lastSave = async (p, test) => { await flushSave(p); return poll(async () => (await p.evaluate(() => window.__saves)).filter(test).at(-1), { what: "a save where " + test }); };
  const ringOf = (s, id) => s.rings.find((r) => r.id === id);
  const pillOf = (s, id) => s.rings.flatMap((r) => r.pills).find((x) => x.id === id);
  const chips = (p, sel) => p.$$eval(`${sel} .keychip[data-combo]`, (e) => e.map((x) => `${x.dataset.combo}=${[...x.querySelector(".kc-t").childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent).join(" + ")}`));
  const caught = (p, m) => p.evaluate((x) => window.settingsHost(Object.assign({ op: "keyCatch" }, x)), m);
  // a picture of the Pills card with its label under it, in the image
  const shot = async (p, sel, text, file) => {
    await p.mouse.move(0, 0);
    const b = await p.locator(sel).boundingBox();
    await p.evaluate(([t, top, left]) => { const d = document.getElementById("shotLabel") || document.body.appendChild(document.createElement("div")); d.id = "shotLabel"; d.textContent = t;
      d.style.cssText = `position:fixed;left:${left}px;top:${top}px;z-index:99999;padding:4px 10px;border-radius:6px;background:#000c;color:#fff;font:600 13px sans-serif`; }, [text, b.y + b.height + 6, b.x]);
    await p.screenshot({ path: path.join(out, file), clip: { x: b.x, y: b.y, width: b.width, height: b.height + 36 } });
    await p.evaluate(() => document.getElementById("shotLabel").remove());
  };

  // 1. Names and labels: a symbol key's DOM code is its scan code name; its chip shows the layout's symbol; the page's
  // migration judges Rust's cases
  let p = await open("&page=shortcuts", mockOf());
  ok(J(await p.evaluate(() => ["Backquote", "IntlBackslash", "Semicolon", "BracketLeft", "Slash", "Comma", "KeyA", "Digit1"].map(codeToKey)))
    === J(["sc029", "sc056", "sc027", "sc01A", "sc035", "sc033", "a", "1"]), "symbol keys by scan code, letters and digits as they were");
  ok(J(await p.evaluate(() => [keyCaps("!sc029", false).text, keyCaps("^+sc056", false).text, keyCaps("{sc027}", true).text, STEPS.keys.short({ keys: "^{sc01A}{sc00D}a" })]))
    === J(["Alt + ^", "Ctrl + Shift + <", "Ö", "Ctrl + Ü, ´, A"]), "chips show the user's own symbols: " + J(await p.evaluate(() => keyCaps("!sc029", false).text)));
  ok(await p.evaluate(() => { const was = S.keyLabels; S.keyLabels = {}; const t = [keyLabel("sc027"), keyLabel("sc029")].join(); S.keyLabels = was; return t === ";,`"; }), "no label from Rondell: the US symbol");
  const port = await p.evaluate((f) => ({ hotkeys: f.hotkeys.map(([a]) => scHotkey(a)), send: f.send.map(([a]) => scSend(a)) }), FIXTURE);
  for (const kind of ["hotkeys", "send"]) FIXTURE[kind].forEach(([from, to], i) => ok(port[kind][i] === to, `${kind} ${J(from)}: the page says ${J(port[kind][i])}, Rust ${J(to)}`));

  // 2. The Pills card: a refused key's reason is the recording chip's own words (its live region: heard, though the
  // recorder has every key, Tab too), one line, the row as tall as before; it goes with the next key or Cancel
  const pills = "#view .sc-card:has(h3:text-is('Pills'))", ask = `${pills} .sc-row:has(.sc-name:text-is('Ask'))`;
  const sayAt = (at) => p.$eval(at, (r) => { const l = r.querySelector(".keychip.rec .live"); return l ? l.textContent : ""; });
  const say = () => sayAt(ask);
  const tall = () => p.$eval(ask, (r) => r.getBoundingClientRect().height);
  const h0 = await tall();
  await p.click(`${ask} button[aria-label='Add a key']`);
  await p.keyboard.press("KeyA");
  ok((await say()) === "Add Ctrl, Alt or Win", "a lone letter on a pill: said by the recording chip: " + (await say()));
  const box = await p.$eval(`${ask} .keychip.rec`, (c) => ({ live: c.getAttribute("role"), h: c.getBoundingClientRect().height, marks: c.closest(".sc-row").querySelectorAll(".help.warn[aria-label='Key not added']").length }));
  const h1 = await tall();
  ok(box.live === "status" && box.h === 24 && !box.marks && h1 === h0, "the chip a live region, one line (24 px), no mark, the row as tall: " + J({ ...box, h0, h1 }));
  ok(!(await p.$(`${ask} .rec-msg`)), "no line in the row");
  await p.locator(pills).scrollIntoViewIfNeeded();
  await shot(p, pills, "Pills card, a refused key's reason on the recorder", "keyrec-msg-a.png");
  await p.keyboard.down("Control");
  ok((await say()) === "Ctrl + …", "the next key: the reason goes: " + (await say()));
  await p.keyboard.up("Control");
  await p.click(`${ask} .rec-cancel`);
  ok((await say()) === "" && !(await p.$(`${ask} .keychip.rec`)), "Cancel: the recorder goes");
  await shot(p, pills, "the same card after Cancel", "keyrec-msg-b.png");

  // a click away, Esc and Rondell's end (Settings lost the focus) take it too
  const refused = async () => { await p.click(`${ask} button[aria-label='Add a key']`); await caught(p, { mods: ["Alt"], bad: true }); ok((await say()) === "Can't use that key", "a key Rondell can't name: said"); };
  await refused();
  await p.mouse.click(600, 20);
  ok((await say()) === "" && !(await p.$(`${ask} .keychip.rec`)), "a click away: the recording and its words end");
  await refused();
  await p.keyboard.press("Escape");
  ok((await say()) === "", "Esc: it goes");
  await refused();
  await caught(p, { end: "focus" });
  ok((await say()) === "" && !(await p.$(`${ask} .keychip.rec`)), "Rondell's end: it goes");

  // 3. Alt + ^ recorded from the page's keydown: by scan code, shown as ^, saved so
  await p.click(`${ask} button[aria-label='Add a key']`);
  await p.keyboard.press("Alt+Backquote");
  await p.waitForSelector(`${ask} .keychip[data-combo='!sc029']`);
  ok(J(await chips(p, ask)) === J(["!sc029=Alt + ^"]) && (await say()) === "", "Alt + ^ is !sc029, its chip Alt + ^: " + J(await chips(p, ask)));
  let s = await lastSave(p, (x) => pillOf(x, "sel_ask").hotkey);
  ok(pillOf(s, "sel_ask").hotkey === "!sc029", "saved as !sc029: " + pillOf(s, "sel_ask").hotkey);
  await shot(p, pills, "Alt + ^ recorded", "keyrec-msg-c.png");

  // 4. A ring's row: a key Rondell's catch names (the ISO key next to Shift), then a chip removed while a line shows
  const textRow = "#view .sc-card:has(h3:text-is('Rings')) .sc-row:has(.sc-name:text-is('Text selected'))";
  await p.click(`${textRow} button[aria-label='Add another key']`);
  await caught(p, { mods: ["Ctrl"], key: "sc056" });
  await p.waitForSelector(`${textRow} .keychip[data-combo='^sc056']`);
  ok(J(await chips(p, textRow)) === J(["!1=Alt + 1", "^sc056=Ctrl + <"]), "Ctrl + < from the catch: " + J(await chips(p, textRow)));
  await p.click(`${textRow} button[aria-label='Add another key']`);
  await p.keyboard.press("KeyB");
  ok((await sayAt(textRow)) === "Add Ctrl, Alt or Win", "refused on the ring's row too");
  await p.click(`${textRow} .keychip [aria-label='Remove Alt + 1']`);
  ok((await sayAt(textRow)) === "" && J(await chips(p, textRow)) === J(["^sc056=Ctrl + <"]), "a chip removed: it goes, and so does the recorder");
  s = await lastSave(p, (x) => J(ringOf(x, "text").hotkeys) === '["^sc056"]');
  ok(s, "saved");
  await p.close();

  // 5. A file from before version 4: hotkeys and Press keys steps take their keys' scan codes once, and it saves;
  // typed text stays. A version 4 file stays as it is.
  const old = (version) => mockOf((m) => {
    m.version = version;
    m.hotkeys = ["!;", "^Space"];
    const t = m.rings.find((r) => r.id === "text");
    t.hotkeys = ["^/"];
    t.pills.find((x) => x.id === "sel_improve").steps.push({ type: "keys", keys: "^;{Tab}" }, { type: "copy", text: "a;b" });
  });
  p = await open("&page=shortcuts", old(3));
  const read = () => p.evaluate(() => { const t = S.settings.rings.find((r) => r.id === "text"), st = t.pills.find((x) => x.id === "sel_improve").steps;
    return { hotkeys: S.settings.hotkeys, ring: t.hotkeys, keys: st.find((x) => x.type === "keys").keys, text: st.find((x) => x.type === "copy").text, version: S.settings.version }; });
  ok(J(await read()) === J({ hotkeys: ["!sc027", "^Space"], ring: ["^sc035"], keys: "^{sc027}{Tab}", text: "a;b", version: 5 }), "a version 3 file migrated: " + J(await read()));
  s = await lastSave(p, (x) => x.hotkeys[0] === "!sc027");
  ok(s.version === 5 && J(ringOf(s, "text").hotkeys) === '["^sc035"]', "and saved as version 5");
  await p.close();
  p = await open("&page=shortcuts", old(4));
  ok(J(await read()) === J({ hotkeys: ["!;", "^Space"], ring: ["^/"], keys: "^;{Tab}", text: "a;b", version: 5 }), "a version 4 file stays: " + J(await read()));
  // a pill shared before (rondellPill 2) has its Press keys migrated on paste, lanes too and not
  // after {Text}; one shared now (3) stays; Copy as text writes 3
  const shared = await p.evaluate(() => {
    const pill = { label: "K", steps: [{ type: "keys", keys: "^;{Text};" }, { type: "if", test: "empty", yesSteps: [{ type: "keys", keys: "!/" }] }] };
    const keysOf = (v) => { const r = readSharedPill(JSON.stringify({ ...v, pill, models: [] })).pill; return [r.steps[0].keys, r.steps[1].yesSteps[0].keys]; };
    return { two: keysOf({ rondellPill: 2 }), three: keysOf({ rondellPill: 3 }), now: JSON.parse(pillShareText(pillById("sel_improve"))).rondellPill };
  });
  ok(J(shared) === J({ two: ["^{sc027}{Text};", "!{sc035}"], three: ["^;{Text};", "!/"], now: 3 }), "shared pills: " + J(shared));
  // an imported version 3 file's keys are migrated, only in what it brings (this PC's rings are migrated already)
  await p.evaluate(() => onImported({ ok: true, name: "old.json", settings: { version: 3, hotkeys: ["#'"] } }));
  await p.click(".modal .btn:has-text('Import')");
  await p.waitForSelector(".modal", { state: "detached" });
  ok(J(await read()) === J({ hotkeys: ["#sc028"], ring: ["^/"], keys: "^;{Tab}", text: "a;b", version: 5 }), "an imported version 3 file's hotkeys migrated, the rest kept: " + J(await read()));
  await p.close();

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`key-recorder: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
