// A pen's buttons (PenButton, PenButton2, PenEraser) and a finger held (TouchHold) as a hotkey (controls.js keyChips):
// the pen's from Rondell's key catch ({op:'keyCatch', pen}) or the page's pen pointerdown with button 2 (the mock
// host's fallback), the finger's from pointer events, while the key recorder is open, on a ring's keys and on a pill
// (requireMod: a lone one is fine), with the modifiers the key catch last reported; labelled "Pen button 1" / "Pen
// button 2" / "Eraser" / "Touch hold"; never probed (op keyProbe). A pen's tip or its press-and-hold menu, or a mouse
// right-click on the recorder, records nothing and doesn't end it. A mouse's side buttons (XButton1, XButton2: "Mouse
// back", "Mouse forward") come the same two ways; the middle one is no hotkey. Then the ring's Keys list and the
// one-surface key chip everywhere else. node tests/pen-touch-keys.test.js [out dir]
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
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const clone = (o) => JSON.parse(JSON.stringify(o));
const J = JSON.stringify;

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const mockOf = (edit) => {
    const s = clone(DEFAULTS);
    s.gesture = { points: [], ms: 0, margin: 20, timeMargin: 60, size: 0, useSize: false, sizeMargin: 50 };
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
    await p.waitForSelector(hash.includes("welcome") ? ".wl-step" : "#view > .page, .rb");
    await p.evaluate(() => { window.__posts = []; const post = host.post; host.post = (m) => { window.__posts.push(m); post(m); }; });
    return p;
  };
  const lastSave = async (p, test) => { await flushSave(p); return poll(async () => (await p.evaluate(() => window.__saves)).filter(test).at(-1), { what: "a save where " + test }); };
  const ringOf = (s, id) => s.rings.find((r) => r.id === id);
  const pillOf = (s, id) => s.rings.flatMap((r) => r.pills).find((x) => x.id === id);
  const probed = (p) => p.evaluate(() => window.__posts.filter((m) => m.op === "keyProbe").flatMap((m) => m.keys).filter((k) => /penbutton|peneraser|touchhold/.test(k)));
  // a screenshot with its label in the image
  const shot = (p, text, file) => p.evaluate((text) => { const d = document.createElement("div"); d.id = "shotLabel"; d.textContent = text;
    d.style.cssText = "position:fixed;left:12px;bottom:12px;z-index:99999;padding:4px 10px;border-radius:6px;background:#000c;color:#fff;font:600 13px sans-serif"; document.body.append(d); }, text)
    .then(() => p.screenshot({ path: path.join(out, file) })).then(() => p.evaluate(() => document.getElementById("shotLabel").remove()));
  // a pointer event over the page (outside the recorder); returns whether the page prevented its default
  const ptr = (p, type, init) => p.evaluate(([type, init]) => {
    const E = type === "contextmenu" ? MouseEvent : PointerEvent;
    return !document.body.dispatchEvent(new E(type, { bubbles: true, cancelable: true, isPrimary: true, ...init }));
  }, [type, init]);
  const caught = (p, m) => p.evaluate((x) => window.settingsHost(Object.assign({ op: "keyCatch" }, x)), m);
  const recording = (p, sel) => p.$(`${sel} .keychip.rec`);
  const chips = (p, sel) => p.$$eval(`${sel} .keychip[data-combo]`, (e) => e.map((x) => `${x.dataset.combo}=${[...x.querySelector(".kc-t").childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent).join(" + ")}`));

  // 1. A ring's keys: the pen's side button as the page sees it, then Ctrl (as Rondell's catch reports it) + the side button
  const RING = ".when-pane .when-keys";
  let p = await open("&page=rings&ring=files", mockOf(() => {}));
  await p.click(".when-edit");
  await p.waitForSelector(RING);
  await p.click(`${RING} button[aria-label='Add a key']`);
  await p.waitForSelector(`${RING} .keychip.rec`);
  await shot(p, "Pen keys: the recorder, recording", "pen-keys-recording.png");
  ok(await ptr(p, "pointerdown", { pointerType: "pen", button: 2, buttons: 3 }), "the pen's side button: the page keeps it");
  await p.waitForSelector(`${RING} .keychip[data-combo='PenButton']`);
  ok((await chips(p, RING)).join() === "PenButton=Pen button 1" && !(await recording(p, RING)), "it records PenButton, shown as Pen button 1: " + (await chips(p, RING)));
  ok(await ptr(p, "contextmenu", { button: 2 }), "the side button's context menu after it doesn't open");
  let s = await lastSave(p, (x) => (ringOf(x, "files").hotkeys || []).length);
  ok(J(ringOf(s, "files").hotkeys) === '["PenButton"]', "and saves it: " + J(ringOf(s, "files").hotkeys));
  await p.click(`${RING} button[aria-label='Add another key']`);
  await caught(p, { mods: ["Ctrl"] });
  await ptr(p, "pointerdown", { pointerType: "pen", button: 2, buttons: 2 });
  await p.waitForSelector(`${RING} .keychip[data-combo='^PenButton']`);
  ok((await chips(p, RING)).join() === "PenButton=Pen button 1,^PenButton=Ctrl + Pen button 1", "Ctrl held: ^PenButton, Ctrl + Pen button 1: " + (await chips(p, RING)));
  // Rondell reports a pen's button: the second one alone; the eraser with the Ctrl it reported before (the pen line has no mods)
  await p.click(`${RING} button[aria-label='Add another key']`);
  await caught(p, { pen: "PenButton2" });
  await p.waitForSelector(`${RING} .keychip[data-combo='PenButton2']`);
  ok((await chips(p, RING)).at(-1) === "PenButton2=Pen button 2" && !(await recording(p, RING)), "Rondell's PenButton2: shown as Pen button 2: " + (await chips(p, RING)));
  await p.click(`${RING} button[aria-label='Add another key']`);
  await caught(p, { mods: ["Ctrl"] });
  await caught(p, { pen: "PenEraser" });
  await p.waitForSelector(`${RING} .keychip[data-combo='^PenEraser']`);
  ok((await chips(p, RING)).at(-1) === "^PenEraser=Ctrl + Eraser", "Ctrl, then Rondell's PenEraser: ^PenEraser, Ctrl + Eraser: " + (await chips(p, RING)));
  s = await lastSave(p, (x) => (ringOf(x, "files").hotkeys || []).length === 4);
  ok(J(ringOf(s, "files").hotkeys) === '["PenButton","^PenButton","PenButton2","^PenEraser"]', "both saved: " + J(ringOf(s, "files").hotkeys));
  // a pen's tip over the page, or its press-and-hold menu, records nothing and doesn't end it; Esc does
  await p.click(`${RING} button[aria-label='Add another key']`);
  await caught(p, { mods: [] });
  ok(!(await ptr(p, "pointerdown", { pointerType: "pen", button: 0, buttons: 1 })), "the pen's tip over the page: not prevented");
  ok(await recording(p, RING) && (await chips(p, RING)).length === 4, "and still recording");
  ok(await ptr(p, "contextmenu", { button: 2 }), "the pen's press-and-hold menu: kept from opening");
  ok(await recording(p, RING) && (await chips(p, RING)).length === 4, "it records nothing, still recording");
  await p.keyboard.press("Escape");
  ok(!(await recording(p, RING)) && (await chips(p, RING)).length === 4, "Esc ends it");
  await p.click(`${RING} button[aria-label='Add another key']`);
  await ptr(p, "pointerdown", { pointerType: "pen", button: 0, buttons: 1 });
  await p.click(`${RING} .rec-cancel`);
  ok(!(await recording(p, RING)) && (await chips(p, RING)).length === 4, "after a pen's tip, Cancel still ends it");
  // a mouse right-click: on the recorder nothing happens; over the page it ends the recording, like a click
  await p.click(`${RING} button[aria-label='Add another key']`);
  await p.click(`${RING} .keychip.rec .live`, { button: "right" });
  ok(await recording(p, RING) && (await chips(p, RING)).length === 4, "a right-click on the recorder records nothing");
  await p.mouse.click(600, 30, { button: "right" });
  ok(!(await recording(p, RING)) && (await chips(p, RING)).length === 4, "a right-click over the page ends it and records nothing");
  // a finger's tap over the page ends it on the lift; held 500 ms it's TouchHold even without a context menu
  await p.click(`${RING} button[aria-label='Add another key']`);
  await caught(p, { mods: [] });
  await ptr(p, "pointerdown", { pointerType: "touch", button: 0, buttons: 1 });
  ok(await recording(p, RING), "a finger down: still recording");
  await ptr(p, "pointerup", { pointerType: "touch", button: 0 });
  ok(!(await recording(p, RING)) && (await chips(p, RING)).length === 4, "a tap ends it, nothing recorded");
  // a slow touch on Cancel (its long press's context menu included) cancels and records nothing
  await p.click(`${RING} button[aria-label='Add another key']`);
  const onCancel = (p, steps) => p.evaluate(([sel, steps]) => { const c = document.querySelector(sel + " .rec-cancel"), o = { bubbles: true, cancelable: true, isPrimary: true, pointerType: "touch", button: 0 };
    for (const t of steps) t === "click" ? c.click() : c.dispatchEvent(t === "contextmenu" ? new MouseEvent(t, { bubbles: true, cancelable: true, button: 2 }) : new PointerEvent(t, { ...o, buttons: t === "pointerdown" ? 1 : 0 })); }, [RING, steps]);
  await onCancel(p, ["pointerdown"]);
  await p.waitForTimeout(550);
  await onCancel(p, ["contextmenu", "pointerup", "click"]);
  ok(!(await recording(p, RING)) && (await chips(p, RING)).length === 4, "a slow touch on Cancel cancels, nothing recorded: " + (await chips(p, RING)));
  await p.click(`${RING} button[aria-label='Add another key']`);
  await ptr(p, "pointerdown", { pointerType: "touch", button: 0, buttons: 1 });
  await p.waitForTimeout(550);
  await ptr(p, "pointerup", { pointerType: "touch", button: 0 });
  await p.waitForSelector(`${RING} .keychip[data-combo='TouchHold']`);
  ok(await ptr(p, "contextmenu", { button: 2 }), "the long press's context menu after the lift doesn't open");
  s = await lastSave(p, (x) => (ringOf(x, "files").hotkeys || []).length === 5);
  ok(J(ringOf(s, "files").hotkeys) === '["PenButton","^PenButton","PenButton2","^PenEraser","TouchHold"]', "a held finger: TouchHold saved: " + J(ringOf(s, "files").hotkeys));
  ok((await chips(p, RING)).join() === "PenButton=Pen button 1,^PenButton=Ctrl + Pen button 1,PenButton2=Pen button 2,^PenEraser=Ctrl + Eraser,TouchHold=Touch hold",
    "the chips' labels: " + (await chips(p, RING)));
  await shot(p, "Pen keys: saved chips (Pen button 1, Pen button 2, Eraser, with Ctrl)", "pen-keys-chips.png");
  ok(!(await probed(p)).length && !(await p.evaluate(() => [...keysHeld.keys()].some((k) => /penbutton|touchhold/.test(k)))), "none is probed: " + (await probed(p)));
  await p.close();

  // 2. A pill (requireMod): a long press (pointerdown touch, then contextmenu) alone is fine
  p = await open("&page=rings&ring=text", mockOf(() => {}));
  await p.click(".rpill:has-text('Improve')");
  await p.waitForSelector(".pp-hk");
  await p.click(".pp-hk button[aria-label='Add a key']");
  await ptr(p, "pointerdown", { pointerType: "touch", button: 0, buttons: 1 });
  ok(await ptr(p, "contextmenu", { button: 2 }), "a long press while recording: no context menu");
  await p.waitForSelector(".pp-hk .keychip[data-combo='TouchHold']");
  ok((await chips(p, ".pp-hk")).join() === "TouchHold=Touch hold" && !(await p.$(".pp-hk .keychip.rec")), "the pill records TouchHold alone, shown as Touch hold, nothing said");
  s = await lastSave(p, (x) => pillOf(x, "sel_improve").hotkey);
  ok(pillOf(s, "sel_improve").hotkey === "TouchHold", "and saves it");
  await p.click(".pp-hk .keychip [aria-label='Remove Touch hold']");
  await p.click(".pp-hk button[aria-label='Add a key']");
  await ptr(p, "pointerdown", { pointerType: "pen", button: 2, buttons: 2 });
  await p.waitForSelector(".pp-hk .keychip[data-combo='PenButton']");
  ok((await chips(p, ".pp-hk")).join() === "PenButton=Pen button 1", "a lone pen button too");
  ok(!(await probed(p)).length, "never probed");
  await p.close();

  // 2b. A mouse's side buttons, on a ring's keys: as Rondell reports them, alone and with the Ctrl it reported before
  p = await open("&page=rings&ring=files", mockOf(() => {}));
  await p.click(".when-edit");
  await p.waitForSelector(RING);
  await p.click(`${RING} button[aria-label='Add a key']`);
  await shot(p, "A ring's key: recording", "side-keys-ring-recording.png");
  await caught(p, { pen: "XButton1" });
  await p.waitForSelector(`${RING} .keychip[data-combo='XButton1']`);
  await p.click(`${RING} button[aria-label='Add another key']`);
  await caught(p, { mods: ["Ctrl"] });
  await caught(p, { pen: "XButton2" });
  await p.waitForSelector(`${RING} .keychip[data-combo='^XButton2']`);
  ok((await chips(p, RING)).join() === "XButton1=Mouse back,^XButton2=Ctrl + Mouse forward" && !(await recording(p, RING)), "Mouse back, Ctrl + Mouse forward: " + (await chips(p, RING)));
  s = await lastSave(p, (x) => (ringOf(x, "files").hotkeys || []).length === 2);
  ok(J(ringOf(s, "files").hotkeys) === '["XButton1","^XButton2"]', "both saved: " + J(ringOf(s, "files").hotkeys));
  await p.evaluate(() => document.activeElement.blur());
  await shot(p, "A ring's keys: Mouse back, Ctrl + Mouse forward", "side-keys-ring.png");
  await p.close();
  // … and on a pill as the page sees a real press (no Rondell to report it): alone, or with Shift; the page doesn't go back.
  // The middle button isn't offered: it ends the recording, as any click over the page does
  p = await open("&page=rings&ring=text", mockOf(() => {}));
  await p.click(".rpill:has-text('Improve')");
  await p.waitForSelector(".pp-hk");
  const cdp = await p.context().newCDPSession(p);
  const press = async (button, buttons, modifiers = 0) => { for (const type of ["mousePressed", "mouseReleased"]) await cdp.send("Input.dispatchMouseEvent", { type, x: 600, y: 30, button, buttons: type === "mousePressed" ? buttons : 0, modifiers, clickCount: 1 }); };
  const at = p.url();
  await p.click(".pp-hk button[aria-label='Add a key']");
  await shot(p, "A pill's key: recording", "side-keys-pill-recording.png");
  await press("middle", 4);
  ok(!(await recording(p, ".pp-hk")) && !(await chips(p, ".pp-hk")).length, "the middle button records nothing");
  await p.click(".pp-hk button[aria-label='Add a key']");
  await press("back", 8);
  await p.waitForSelector(".pp-hk .keychip[data-combo='XButton1']");
  await p.waitForTimeout(200);
  ok(p.url() === at, "the page didn't go back: " + p.url());
  ok((await chips(p, ".pp-hk")).join() === "XButton1=Mouse back", "a pill takes it alone (requireMod)");
  await p.evaluate(() => document.activeElement.blur());
  await shot(p, "A pill's key: Mouse back", "side-keys-pill.png");
  await p.click(".pp-hk .keychip [aria-label='Remove Mouse back']");
  await p.click(".pp-hk button[aria-label='Add a key']");
  await press("forward", 16, 8);
  await p.waitForSelector(".pp-hk .keychip[data-combo='+XButton2']");
  ok((await chips(p, ".pp-hk")).join() === "+XButton2=Shift + Mouse forward", "Shift with it too: " + (await chips(p, ".pp-hk")));
  await p.close();
  // … and one that is a hotkey already: added with the usual mark, on both owners; never probed
  p = await open("&page=shortcuts", mockOf((m) => { m.rings.find((r) => r.id === "text").hotkeys = ["XButton1"]; m.rings.find((r) => r.id === "files").hotkeys = ["!7"]; }));
  const rowOf = (id) => `#view .sc-row[data-ref='${id}']`;
  ok(!(await p.$(`${rowOf("text")} .keychip.bad`)), "Mouse back on one ring: no mark");
  await p.click(`${rowOf("files")} button[aria-label='Add another key']`);
  await caught(p, { pen: "XButton1" });
  await p.waitForSelector(`${rowOf("files")} .keychip.bad[data-combo='XButton1']`);
  const mark = await p.$eval(`${rowOf("files")} .keychip.bad`, (c) => { const m = c.nextElementSibling; return m && m.matches(".help.warn") ? m.getAttribute("aria-label") : ""; });
  ok(mark === "Key clash" && await p.$(`${rowOf("text")} .keychip.bad[data-combo='XButton1']`), "the usual clash mark after it, the other ring's chip marked too: " + mark);
  await p.hover(`${rowOf("files")} .help.warn`);
  await p.waitForSelector(".tip.on");
  ok(/Text selected ring uses this/.test(await p.textContent(".tip.on")), "its text on hover names the other ring: " + (await p.textContent(".tip.on")));
  await shot(p, "Mouse back on two rings: the clash mark, its text on hover", "side-keys-clash.png");
  ok(!(await p.evaluate(() => window.__posts.some((m) => m.op === "keyProbe" && m.keys.some((k) => /xbutton/i.test(k))))) && !(await p.evaluate(() => [...keysHeld.keys()].some((k) => /xbutton/.test(k)))), "none is probed");
  await p.close();

  // 3. The Shortcuts page with both
  p = await open("&page=shortcuts", mockOf((m) => {
    const t = m.rings.find((r) => r.id === "text");
    t.hotkeys = ["PenButton"];
    t.pills.find((x) => x.id === "sel_improve").hotkey = "^TouchHold";
  }));
  const rows = "#view .sc-card";
  ok((await chips(p, `${rows}:has(h3:text-is('Rings')) .sc-row:has(.sc-name:text-is('Text selected'))`)).join() === "PenButton=Pen button 1"
    && (await chips(p, `${rows}:has(h3:text-is('Pills')) .sc-row:has(.sc-name:text-is('Improve'))`)).join() === "^TouchHold=Ctrl + Touch hold", "the Shortcuts page shows Pen button 1 and Ctrl + Touch hold");
  await p.evaluate(() => { const d = document.createElement("div"); d.id = "shotLabel"; d.textContent = "Shortcuts: Pen button 1 and Touch hold";
    d.style.cssText = "position:fixed;left:12px;bottom:12px;z-index:99999;padding:4px 10px;border-radius:6px;background:#000c;color:#fff;font:600 13px sans-serif"; document.body.append(d); });
  await p.locator(`${rows}:has(h3:text-is('Pills'))`).scrollIntoViewIfNeeded();
  await p.screenshot({ path: path.join(out, "pen-touch-keys.png") });
  ok(!(await probed(p)).length, "painting them probes neither");
  // a name with a digit is one key, never "PenButton" + "2"
  const one = await p.evaluate(() => ["^PenButton2", "~PenEraser", "PenButton2"].map((k) => { const c = parseCombos(k.replace(/^~/, ""), false);
    return `${c.length}:${comboLabelParts(c[0]).join(" + ")}:${hkCanon(k)}:${keyHeld(k)}`; }).join());
  ok(one === "1:Ctrl + Pen button 2:^penbutton2:false,1:Eraser:peneraser:false,1:Pen button 2:penbutton2:false", "names with a digit stay one key: " + one);
  ok(!(await probed(p)).length, "and asking about them probes neither");
  await p.close();

  // 4. The ring's Keys list (shortcutControl list): the shared key first (Shared, its ? and switch on
  // that row only), a row per own key (one chip each, the whole combo on one surface), every × in one end column under
  // the switch, + Key and + Gesture on the last row, where the recorder records. The canvas card: one line, then "+N"
  // (keys-chips-*.png)
  const PEN5 = ["PenButton", "^PenButton", "PenButton2", "^PenEraser", "TouchHold"];
  const six = mockOf((m) => { m.hotkeys = ["^Space"]; m.rings.find((r) => r.id === "files").hotkeys = PEN5; });
  const LIST = `${RING} .kt`;
  const listOf = (p) => p.$$eval(`${LIST} > .lrow`, (rs) => rs.map((r) => {
    const box = (e) => { if (!e) return null; const b = e.getBoundingClientRect(); return { l: Math.round(b.left * 2) / 2, c: Math.round((b.left + b.width / 2) * 2) / 2, w: b.width, h: b.height, mid: Math.round(b.top + b.height / 2) }; };
    const chip = r.querySelector(":scope > .keychip"), end = r.querySelector(".kt-end > *");
    return { kind: r.matches(".when-shared") ? "shared" : r.matches(".kt-add") ? "add" : r.querySelector(".gch") ? "gesture" : "key", combo: chip && chip.dataset.combo, words: chip ? chip.textContent : "",
      chips: r.querySelectorAll(".keychip").length, end: end ? (end.matches(".switch") ? "switch" : end.getAttribute("aria-label")) : "", chip: box(chip), endBox: box(end), row: box(r),
      help: !!r.querySelector(".help"), add: [...r.querySelectorAll(":scope > *")].filter((e) => e.offsetParent && !e.matches(".sr-only")).map((e) => e.getAttribute("aria-label") || e.className.split(" ")[0]), plus: box(r.querySelector(":scope > .btn .ico, :scope > .btn svg")) };
  }));
  p = await open("&page=rings&ring=files", six);
  await p.click(".when-edit");
  await p.waitForSelector(RING);
  let L = await listOf(p);
  ok(L.map((r) => r.kind).join() === "shared,key,key,key,key,key,add", "the list: the shared key, a row per own key, the add row last: " + L.map((r) => r.kind));
  ok(L.slice(1, 6).map((r) => r.combo).join() === PEN5.join() && L.slice(0, 6).every((r) => r.chips === 1), "one row per key, one chip each, in order: " + L.map((r) => r.combo));
  ok(L.slice(1, 6).map((r) => r.words).join("|") === "Pen button 1|Ctrl+Pen button 1|Pen button 2|Ctrl+Eraser|Touch hold" && !(await p.$(`${LIST} kbd`)), "each chip holds its whole combo on one surface, no caps inside: " + L.map((r) => r.words).join("|"));
  ok(L[0].end === "switch" && L[0].help && (await p.textContent(`${LIST} > .when-shared .sw-text`)) === "Shared" && L.slice(1, 6).every((r) => r.end === "Remove " + (r.words.replace(/\+/g, " + "))), "the shared row ends with Shared, its ? and the switch; each own row with its ×: " + L.map((r) => r.end));
  const xs = L.slice(0, 6).map((r) => r.endBox.c);
  ok(xs.every((x) => Math.abs(x - xs[0]) <= 0.5), "every × is centred in one column, under the switch's middle: " + xs);
  const ls = L.slice(0, 6).map((r) => r.chip.l).concat(L[6].plus.l);
  ok(ls.every((x) => Math.abs(x - ls[0]) <= 1), "the chips are left-aligned, + Key's plus on their edge: " + ls);
  ok(L.slice(0, 6).every((r) => r.chip.h === 24 && Math.abs(r.chip.mid - r.row.mid) <= 1 && Math.abs(r.endBox.mid - r.row.mid) <= 1), "each chip 24 high, chip and × in the row's middle");
  ok(L.every((r) => r.row.h === L[0].row.h) && L[6].add.length === 2, "the add row is as high as the key rows: " + L.map((r) => r.row.h));
  // the pane scrolled to its end: the list's bottom edge in view, Order the next row of the pane's one run, a hairline above it
  const toEnd = () => p.$eval(".when-pane .wp", (w) => { w.scrollTop = w.scrollHeight; });
  await toEnd();
  const edge = await p.$eval(".when-pane .wp", (w) => { const c = w.querySelector(".kt").getBoundingClientRect(), o = w.querySelector(".when-order"), v = w.getBoundingClientRect();
    return { inView: c.bottom + 1 <= v.bottom, gap: Math.round(o.getBoundingClientRect().top - c.bottom), line: getComputedStyle(o).borderTopWidth }; });
  ok(edge.inView && edge.gap === 0 && edge.line === "1px", "scrolled down, the list's bottom edge shows, Order right under it with a hairline: " + J(edge));
  ok(L[6].add.join() === "Add another key,Record gesture" && (await p.textContent(`${LIST} > .kt-add > .btn:first-child`)).trim() === "Key", "the last row: + Key, + Gesture: " + L[6].add);
  // the keyboard: Tab reaches each ×, + Key and + Gesture in order, each with the focus ring
  await p.focus(`${LIST} > .when-shared .switch`);
  const tabbed = [];
  for (let i = 0; i < 7; i++) {
    await p.keyboard.press("Tab");
    tabbed.push(await p.evaluate(() => { const a = document.activeElement, s = getComputedStyle(a); return a.getAttribute("aria-label") + (s.outlineStyle === "solid" && s.outlineWidth === "2px" ? "" : " (no ring)"); }));
  }
  ok(tabbed.join() === "Remove Pen button 1,Remove Ctrl + Pen button 1,Remove Pen button 2,Remove Ctrl + Eraser,Remove Touch hold,Add another key,Record gesture", "Tab: every ×, then + Key and + Gesture, each with a 2 px focus ring: " + tabbed);
  // N66: no focus ring (2 px, 2 px off) is cut by a clip: every × and + Key, + Gesture keep 4 px inside the nearest box that clips
  const clipped = await p.$$eval(`${LIST} :is(.kt-end > *, .kt-add > :not([hidden], .sr-only))`, (e) => { let box = e[0].parentElement; while (getComputedStyle(box).overflowX === "visible" && getComputedStyle(box).overflowY === "visible") box = box.parentElement;
    const c = box.getBoundingClientRect();
    return e.filter((x) => { const r = x.getBoundingClientRect(); return r.left - 4 < c.left || r.right + 4 > c.right || r.top - 4 < c.top || r.bottom + 4 > c.bottom; }).map((x) => x.getAttribute("aria-label") || x.className); });
  ok(!clipped.length, "every control's focus ring fits inside the list: " + clipped);
  await p.evaluate(() => document.activeElement.blur());
  await shot(p, "Keys list: the shared Ctrl + Space and 5 own keys", "keys-list-6.png");
  // recording happens in the add row, in + Key's place, its left edge on the chips'; Esc gives + Key back
  await p.click(`${LIST} button[aria-label='Add another key']`);
  L = await listOf(p);
  ok(L.at(-1).kind === "add" && (await p.$$(`${LIST} > .kt-add > .keychip.rec`)).length === 1 && !(await p.isVisible(`${LIST} > .kt-add .gest-b`)), "recording: the live chip sits in the add row (+ Gesture hidden meanwhile)");
  const recL = await p.$eval(`${LIST} > .kt-add > .keychip.rec`, (e) => Math.round(e.getBoundingClientRect().left * 2) / 2);
  ok(Math.abs(recL - L[0].chip.l) <= 1 && await p.isVisible(`${LIST} .rec-dot`) && await p.isVisible(`${LIST} .rec-cancel`), "its left edge on the chips', the dot and Cancel shown: " + recL);
  const recBox = await p.$eval(`${LIST} > .kt-add`, (r) => { const a = r.getBoundingClientRect(), c = r.querySelector(".keychip.rec").getBoundingClientRect(), x = r.querySelector(".rec-cancel").getBoundingClientRect();
    return { row: Math.round(a.height), h: Math.round(c.height), off: Math.round(Math.abs((c.top + c.bottom) / 2 - (a.top + a.bottom) / 2)), cancelIn: x.top >= c.top && x.bottom <= c.bottom }; });
  ok(recBox.row === L[0].row.h && recBox.h === 24 && recBox.off <= 1 && recBox.cancelIn, "the recorder is a 24 px chip in the row's middle, Cancel on it, the row its usual height: " + J(recBox));
  await toEnd();
  await shot(p, "Keys list: recording in the add row", "keys-list-recording.png");
  await p.keyboard.press("Escape");
  ok(!(await recording(p, RING)) && (await listOf(p)).at(-1).add.join() === "Add another key,Record gesture", "Esc ends it: + Key and + Gesture are back");
  // the canvas card: one line in the canvas, the keys that fit, then +N for the rest
  const bar = () => p.$eval(".when", (e) => { const b = e.querySelector(".when-s"), r = b.getBoundingClientRect(), ks = [...b.querySelectorAll(".when-k")], m = b.querySelector(".when-more");
    const shown = ks.filter((k) => !k.hidden), last = (m && !m.hidden ? m : shown.at(-1)).getBoundingClientRect(), mids = [b.querySelector(".when-t"), ...shown, m].filter((x) => x && !x.hidden).map((x) => { const q = x.getBoundingClientRect(); return Math.round(q.top + q.height / 2); });
    return { h: Math.round(e.getBoundingClientRect().height), inCanvas: r.right <= document.querySelector(".rb-main").getBoundingClientRect().right, shown: shown.length, all: ks.length, more: m && !m.hidden ? m.textContent : "", fits: last.right <= r.right, oneLine: new Set(mids).size === 1, chipH: shown.every((k) => k.getBoundingClientRect().height === 24) }; });
  let B = await bar();
  ok(B.h === 58 && B.oneLine && B.inCanvas && B.fits && B.all === 6 && B.shown >= 1 && B.shown < 6 && B.more === "+" + (6 - B.shown) && B.chipH, "the row: one line in its 58 px, " + B.shown + " keys, then " + B.more + ": " + JSON.stringify(B));
  const also = await p.$eval(".when-more", (m) => [m.getAttribute("aria-label"), m.title].join("|"));
  ok(also === "Also: Pen button 2, Ctrl + Eraser, Touch hold|Also: Pen button 2, Ctrl + Eraser, Touch hold", "+N names the hidden keys (aria-label, title): " + also);
  await p.setViewportSize({ width: 960, height: 900 });
  await p.waitForTimeout(100);
  const B2 = await bar();
  ok(B2.h === 58 && B2.oneLine && B2.inCanvas && B2.fits && B2.shown < B.shown && B2.more === "+" + (6 - B2.shown), "narrower, fewer keys and a bigger +N, still one line: " + JSON.stringify(B2));
  await p.setViewportSize({ width: 1200, height: 900 });
  await p.waitForTimeout(100);
  await p.evaluate(() => document.activeElement.blur());
  await toEnd();
  await shot(p, `Header bar: one line, ${B.shown} keys, then ${B.more}`, "keys-list-header.png");
  await p.close();
  // one key; two shared keys: the switch on the first shared row only; a gesture's row before the add row, its × in the column
  p = await open("&page=rings&ring=files", mockOf((m) => { m.hotkeys = ["^Space"]; m.rings.find((r) => r.id === "files").hotkeys = ["PenButton"]; }));
  await p.click(".when-edit");
  await p.waitForSelector(RING);
  L = await listOf(p);
  ok(L.map((r) => r.kind).join() === "shared,key,add" && L[1].words === "Pen button 1" && Math.abs(L[0].endBox.c - L[1].endBox.c) <= 0.5, "one key: shared, its row, the add row; × under the switch");
  const one1 = await bar();
  ok(one1.shown === 2 && !one1.more, "two keys fit the card: no +N");
  await shot(p, "Keys list: one key", "keys-list-1.png");
  await p.close();
  p = await open("&page=rings&ring=files", mockOf((m) => {
    m.hotkeys = ["^Space", "^!q"]; m.gesture = { points: [[0, 0], [400, 900], [1000, 200]], ms: 400, margin: 20, timeMargin: 60, size: 0, useSize: false, sizeMargin: 50 };
    const f = m.rings.find((r) => r.id === "files"); f.hotkeys = ["PenButton"]; f.gesture = { points: [[0, 500], [500, 0], [1000, 500], [500, 1000]], ms: 400, margin: 20, timeMargin: 60, size: 0, useSize: false, sizeMargin: 50 };
  }));
  await p.click(".when-edit");
  await p.waitForSelector(RING);
  L = await listOf(p);
  ok(L.map((r) => r.kind).join() === "shared,shared,shared,key,gesture,add" && L.map((r) => r.end).join() === "switch,,,Remove Pen button 1,Remove gesture," && (await p.$$(`${RING} .switch, ${RING} .help:not(.warn)`)).length === 2,
    "two shared keys and the shared gesture: the switch and ? on the first row only; the ring's gesture its own row: " + L.map((r) => r.kind + ":" + r.end));
  ok(Math.abs(L[3].endBox.c - L[4].endBox.c) <= 0.5 && Math.abs(L[4].endBox.c - L[0].endBox.c) <= 0.5 && L.slice(0, 5).every((r) => r.chip.h === 24 && Math.abs(r.chip.l - L[0].chip.l) <= 1), "the gesture's × in the same column, its chip 24 high on the same edge");
  ok(L.at(-1).add.join() === "Add another key", "with a gesture, the add row holds + Key alone");
  await p.close();

  // shared off, no global key or gesture, nothing of its own: the Shared row keeps its switch (no chip), Never opens under
  // the list with no hairline, the cards' gap to it, Order under that with none either
  p = await open("&page=rings&ring=files", mockOf((m) => { m.hotkeys = []; m.rings.find((r) => r.id === "files").shared = false; }));
  await p.click(".when-edit");
  await p.waitForSelector(RING);
  L = await listOf(p);
  ok(L.map((r) => r.kind + ":" + r.chips + ":" + r.end).join() === "shared:0:switch,add:0:" && (await p.getAttribute(`${LIST} .switch`, "aria-checked")) === "false", "no global keys: the Shared row is its switch alone, off: " + L.map((r) => r.kind + ":" + r.chips + ":" + r.end));
  await p.$eval(".when-pane .wp", (w) => { w.scrollTop = w.scrollHeight; });
  const nv = await p.$eval(".when-pane .wp", (w) => { const k = w.querySelector(".when-keys").getBoundingClientRect(), m = w.querySelector(".kt-gh .help.warn"), o = w.querySelector(".when-order"), l = m.previousElementSibling, mid = (e) => { const r = e.getBoundingClientRect(); return r.top + r.height / 2; };
    return { shown: !m.hidden && m.getAttribute("aria-label") === "Never opens", after: l.textContent === "Keys", off: Math.abs(mid(m) - mid(l)), gap: Math.round(o.getBoundingClientRect().top - k.bottom), line: getComputedStyle(o).borderTopWidth, rows: w.querySelectorAll(".when-foot").length }; });
  ok(nv.shown && nv.after && nv.off < 1.5 && nv.gap === 0 && nv.line === "1px" && !nv.rows, "Never opens: a mark after the Keys heading, centred; Order right under the list with its hairline (the pane's one run), no row of its own: " + J(nv));
  await p.click(`${LIST} .switch`);
  ok(!(await p.isVisible(".when-pane .kt-gh .help.warn")) && (await p.getAttribute(`${LIST} .switch`, "aria-checked")) === "true", "the switch turns sharing back on");
  await p.click(`${LIST} .switch`);
  await p.evaluate(() => document.activeElement.blur());
  await shot(p, "Keys list: never opens (shared off, no keys)", "keys-list-never.png");
  await p.close();

  // the same chip everywhere else: the Shortcuts page (a clash in warn), the pill's start card, a Press keys step, Media's
  // Hold chip, the welcome's hotkey (each 24 high, its words on one surface)
  const chipLook = (p, sel) => p.$$eval(sel, (e) => e.filter((x) => x.offsetParent).map((x) => [Math.round(x.getBoundingClientRect().height), !x.querySelector("kbd")].join(":")));
  p = await open("&page=shortcuts", mockOf((m) => {
    m.hotkeys = ["^Space"];
    const t = m.rings.find((r) => r.id === "text"); t.hotkeys = ["PenButton", "^!PenButton2"];
    m.rings.find((r) => r.id === "files").hotkeys = ["^Space"];   // a clash with the global key
    const q = t.pills.find((x) => x.id === "sel_improve"); q.hotkey = "^!i"; q.abbrev = ";imp"; q.gesture = { points: [[0, 500], [300, 100], [700, 900], [1000, 500]], ms: 400, margin: 20, timeMargin: 60, size: 0, useSize: false, sizeMargin: 50 };
  }));
  const look = await chipLook(p, "#view .keychip");
  ok(look.length >= 6 && look.every((x) => x === "24:true") && await p.$("#view .keychip.bad"), "Shortcuts: every chip (keys, abbreviation, gesture) 24 high, one surface; the clash's in warn: " + look);
  await shot(p, "Shortcuts: key chips, a clash, abbreviation and gesture", "keys-chips-shortcuts.png");
  // the recorder in a Shortcuts row: a 24 px chip on the chips' line
  const textRow = "#view .sc-row[data-ref='text']";
  await p.click(`${textRow} button[aria-label='Add another key']`);
  const recRow = await p.$eval(`${textRow} .sc-k .keys`, (k) => { const c = k.querySelector(".keychip.rec").getBoundingClientRect(), f = k.querySelector(".keychip[data-combo]").getBoundingClientRect();
    return [Math.round(c.height), Math.round(Math.abs((c.top + c.bottom) / 2 - (f.top + f.bottom) / 2))].join(); });
  ok(["24,0", "24,32"].includes(recRow), "Shortcuts: the recorder is a 24 px chip on the chips' line grid (or the next line, 8 px under): " + recRow);
  await shot(p, "Shortcuts: recording in a ring's row", "keys-chips-shortcuts-recording.png");
  await p.keyboard.press("Escape");
  await p.close();
  p = await open("&page=rings&ring=text", mockOf((m) => { const q = m.rings.find((r) => r.id === "text").pills.find((x) => x.id === "sel_improve"); q.hotkey = "^!i"; q.abbrev = ";imp";
    q.gesture = { points: [[0, 500], [300, 100], [700, 900], [1000, 500]], ms: 400, margin: 20, timeMargin: 60, size: 0, useSize: false, sizeMargin: 50 }; }));
  await p.click(".rpill:has-text('Improve')");
  await p.waitForSelector(".pp-hk");
  const mids = await p.$$eval(".pp-hk .keys > :not(.help.warn, .sr-only)", (e) => e.map((x) => (x.querySelector(".keychip") || x)).map((x) => { const r = x.getBoundingClientRect(); return [Math.round(r.height), Math.round(r.top + r.height / 2)]; }));
  ok(mids.length === 3 && mids.every(([hh, m]) => hh === 24 && m === mids[0][1]), "the start card: key, abbreviation and gesture chips, 24 high on one line: " + J(mids));
  await shot(p, "Pill start card: key, abbreviation and gesture chips", "keys-chips-pill.png");
  // its key removed, + Key records in its place: a 24 px chip on the line of the abbreviation and gesture
  await p.click(".pp-hk .keychip [aria-label='Remove Ctrl + Alt + I']");
  await p.click(".pp-hk button[aria-label='Add a key']");
  const pmid = await p.$$eval(".pp-hk .keys > :not(.help.warn, .sr-only)", (e) => e.map((x) => (x.matches(".keychip") ? x : x.querySelector(".keychip") || x)).map((x) => { const r = x.getBoundingClientRect(); return [Math.round(r.height), Math.round(r.top + r.height / 2)]; }));
  ok(pmid[0][0] === 24 && pmid.every(([, m]) => m === pmid[0][1]), "the pill's recorder: 24 high, on the chips' line: " + J(pmid));
  await shot(p, "Pill start card: recording a key", "keys-chips-pill-recording.png");
  await p.keyboard.press("Escape");
  await p.click(".pill-panel .add-step");
  await p.click(".step-pick .sc-main:has-text('Press keys')");
  await p.click(".insp button:has-text('Record keys')");
  await p.keyboard.press("Control+Shift+KeyV");
  await p.click(".insp .keys > button:not(.help) >> nth=-1");
  await p.keyboard.press("Enter");
  ok((await chipLook(p, ".insp .keychip")).join() === "24:true,24:true", "Press keys: its chips the same");
  await p.click(".insp .keys > button:not(.help) >> nth=-1");
  await shot(p, "Press keys step: chips and the recorder", "keys-chips-presskeys.png");
  await p.click(".insp .rec-cancel");
  await p.close();
  p = await open("&page=settings", mockOf(() => {}));
  await p.click("#nav .nav-ring:has-text('Media')");
  await p.waitForSelector(".md-hold .keychip");
  ok((await chipLook(p, ".md-hold .keychip")).every((x) => x === "24:true"), "Media's Hold chip: the same");
  await p.locator(".md-hold").first().scrollIntoViewIfNeeded();
  await shot(p, "Media: the Hold chip", "keys-chips-media.png");
  await p.close();
  p = await open("&welcome=1", mockOf(() => {}));
  for (let i = 0; i < 3; i++) await p.click(".wl-foot .btn.ghost");   // (the practice's three beats)
  await p.waitForSelector(".wl-body .keychip");
  ok((await chipLook(p, ".wl-body .keychip")).every((x) => x === "24:true"), "the welcome's hotkey chip: the same");
  await shot(p, "Welcome: the hotkey's chip", "keys-chips-welcome.png");
  await p.click(".wl-body button[aria-label='Add another key']");
  await caught(p, { pen: "XButton2" });
  await p.waitForSelector(".wl-body .keychip[data-combo='XButton2']");
  ok((await chips(p, ".wl-body")).at(-1) === "XButton2=Mouse forward", "the welcome records a side button too: " + (await chips(p, ".wl-body")));
  const off = await p.$eval(".wl-body .lrow:has(.keys)", (r) => { const b = r.getBoundingClientRect(), c = [...r.querySelectorAll(".keychip")].map((e) => e.getBoundingClientRect()); return Math.min(...c.map((x) => Math.min(x.top - b.top, b.bottom - x.bottom))); });
  ok(off >= 8, `the welcome's two hotkeys keep off their row's edge: ${off}px`);
  await shot(p, "Welcome: Mouse forward added", "side-keys-welcome.png");
  await p.close();

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`pen-touch-keys: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
