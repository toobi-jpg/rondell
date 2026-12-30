// Mouse gestures on the Settings page (docs/hotkeys-and-gestures.md): the gesture chip (Shortcuts page, a ring's page), the
// full-screen recorder (the window covers its monitor; draw on the screen: 64 points, 0–1000 on the larger side, centred, ms,
// size as a share of the height; Shape margin, Time margin, Size and Size margin with their "?" tips; the duration bar;
// Remove, Cancel, Done, Escape; focus back on the row), normalize (bad data dropped, old files keep working), a ring's copy gets none, the save
// payload and the shortcuts import part. Narrow window and reduced motion. (Shortcut clashes, pill gestures and the page: shortcuts.test.js)
// node tests/gesture.test.js [out dir] 
const fs = require("fs");
const path = require("path");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { until, poll, settled, flushSave } = require("./lib/wait");
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const page = "file://" + path.join(root, "settings", "index.html") + "#still=1";
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8").replace(/^﻿/, ""));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const clone = (o) => JSON.parse(JSON.stringify(o));
const J = JSON.stringify;

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const open = async ({ hash = "", mock, reduced, width = 1200, height = 900 } = {}) => {
    const p = await browser.newPage({ viewport: { width, height } });
    p.on("pageerror", (e) => errors.push(e.message));
    p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
    await p.addInitScript((mock) => {
      window.__saves = []; window.__cover = [];
      if (mock) window.rondellMock = mock;
      const log = console.log;
      console.log = (...a) => {
        if (a[0] === "[mock host] save") window.__saves.push(JSON.parse(JSON.stringify(a[1])));
        if (a[0] === "[mock host] cover") window.__cover.push(a[1]);
        log(...a);
      };
    }, mock || null);
    await p.goto(page + hash);
    await p.waitForSelector("#view > .page");
    if (reduced) await p.evaluate(() => { S.settings.reduceMotion = true; paintCalm(); });   // System → Reduce motion
    return p;
  };
  // the last save that passes test, the page's pending edit saved at once (flushSave) instead of after its 400 ms debounce
  const lastSave = async (p, test = () => true) => {
    await flushSave(p);
    return poll(async () => (await p.evaluate(() => window.__saves)).filter(test).at(-1), { what: "a save where " + test });
  };
  const nSaves = (p) => p.evaluate(() => window.__saves.length);
  // where the tests draw: a square in the middle of the screen-wide canvas, clear of the bar
  const canvas = async (p) => { const b = await p.locator(".gest-cv").boundingBox(), s = Math.min(b.width, b.height) * .6; return { x: b.x + (b.width - s) / 2, y: b.y + (b.height - s) / 2 - 60, w: s, h: s }; };
  // draws through the points (fractions of the canvas), one move each and no waits: the recorder keeps each move of 1 px
  // or more, and only the stroke's ms (clamped to 150–4000) reads the events' timeStamps
  const draw = async (p, fr) => {
    const c = await canvas(p), at = (q) => [c.x + q[0] * c.w, c.y + q[1] * c.h];
    await p.mouse.move(...at(fr[0]));
    await p.mouse.down();
    for (const q of fr.slice(1)) await p.mouse.move(...at(q));
    await p.mouse.up();
  };
  const circle = (r = 0.3, k = 48) => Array.from({ length: k + 1 }, (_, i) => [0.5 + r * Math.sin(i / k * 2 * Math.PI), 0.5 - r * Math.cos(i / k * 2 * Math.PI)]);
  const gestOf = (s) => s.gesture;
  const spread = (pts, i) => { const v = pts.map((q) => q[i]); return [Math.min(...v), Math.max(...v)]; };
  const btn = (name) => `.modal .modal-foot button:has-text('${name}')`;
  const focusedText = (p) => p.evaluate(() => { const a = document.activeElement; return a === document.body ? "body" : a.className + "|" + (a.getAttribute("aria-label") || a.textContent.trim()); });

  // settings whose global gesture was removed (the stock one is a clockwise circle)
  const noGesture = () => { const s = clone(DEFAULTS); s.gesture = { points: [], ms: 0, margin: 20, timeMargin: 60, size: 0, useSize: false, sizeMargin: 50 }; return { settings: s, defaults: clone(DEFAULTS) }; };

  // 1. Shortcuts page: Global has a gesture chip under its hotkeys, + Gesture while there is none; the recorder is a labelled dialog
  let p = await open({ hash: "&page=shortcuts", width: 1920, height: 1080, mock: noGesture() });   // the recorder covers a monitor: shot at its size
  ok(await p.isVisible(".gest-b:has-text('Gesture')") && (await p.getAttribute(".gest-b", "aria-label")) === "Record gesture", "no gesture: a + Gesture button");
  ok((await p.$$eval("#view .sc-card h3, #view .insp h3", (c) => c.map((e) => e.textContent))).join("|") === "Global|Rings|Pills", "Global, Rings, Pills; no inspector (Media is under Settings)");
  await p.click(".gest-b");
  const dlg = await p.$eval(".modal", (e) => ({ role: e.getAttribute("role"), modal: e.getAttribute("aria-modal"), title: document.getElementById(e.getAttribute("aria-labelledby")).textContent }));
  ok(dlg.role === "dialog" && dlg.modal === "true" && dlg.title === "Gesture", "the recorder is a modal dialog titled Gesture: " + JSON.stringify(dlg));
  ok(J(await p.evaluate(() => window.__cover)) === "[true]", "it asks Rondell to cover the monitor");
  const scr = await p.evaluate(() => { const r = document.querySelector(".gest-cv").getBoundingClientRect(); return [r.width, r.height, innerWidth, innerHeight]; });
  ok(scr[0] === scr[2] && scr[1] === scr[3] && await p.evaluate(() => getComputedStyle(document.querySelector("#app")).visibility) === "hidden", "the canvas is the whole window; the page under it is hidden: " + scr);
  const labels = await p.$$eval(".modal .rl-field > label", (e) => e.filter((x) => x.offsetParent).map((x) => x.textContent));
  ok((await p.getAttribute(".gest-cv", "aria-label")) === "Drawing area" && labels.join("|") === "Shape margin|Time margin|Size", "the canvas and the controls have names: " + labels.join("|"));
  ok(await p.isDisabled(btn("Done")) && !(await p.isVisible(btn("Remove"))), "nothing drawn: Done is off and Remove isn't offered");
  ok(await p.isDisabled(".modal .switch"), "nothing drawn: Size waits for a drawing");
  const SL = ".modal input[type=range]", TL = ".modal .rl-field:has(label:text('Time margin')) input";
  ok((await p.getAttribute(SL, "min")) === "5" && (await p.getAttribute(SL, "max")) === "40" && (await p.inputValue(SL)) === "20" && (await p.textContent(".modal output")) === "20%", "Shape margin 5–40, 20% to begin with");
  ok((await p.getAttribute(TL, "min")) === "10" && (await p.getAttribute(TL, "max")) === "100" && (await p.inputValue(TL)) === "60", "Time margin 10–100, 60% to begin with");
  // the bar is one control row: a 32 px control with 6 px around it
  const bar = await p.locator(".modal-foot").boundingBox();
  ok(bar.height <= 46 && bar.y + bar.height <= 1080 - 20, "the bar is one compact row at the bottom: " + J(bar));
  await until(p, () => document.activeElement.type === "range", null, { what: "focus in the dialog" });   // it moves 30 ms after the dialog opens
  ok((await p.evaluate(() => document.activeElement.type)) === "range", "focus moves into the dialog");
  await p.screenshot({ path: path.join(out, "gesture-empty.png") });
  // a click or a twitch records nothing
  const c0 = await canvas(p);
  await p.mouse.click(c0.x + 100, c0.y + 100);
  ok(await p.isDisabled(btn("Done")), "a click on the canvas draws nothing");

  // 2. Drawing a circle: 64 points evenly along it, 0–1000 on the larger side, centred; ms of the stroke; its size as a
  // share of the screen's height
  await draw(p, circle());
  ok(!(await p.isDisabled(btn("Done"))) && (await p.isVisible(btn("Remove"))) && !(await p.isDisabled(".modal .switch")), "drawn: Done, Remove and Size are on");
  ok(await p.isVisible(".gest-tl") && /^\d\.\d s$/.test(await p.textContent(".gest-tl .tl-v.main")), "the duration bar shows the recorded time: " + (await p.textContent(".gest-tl")));
  await p.screenshot({ path: path.join(out, "gesture-recorded.png") });
  const before = await nSaves(p);
  await p.fill(SL, "30");
  ok((await p.textContent(".modal output")) === "30%" && (await p.getAttribute(SL, "aria-valuetext")) === "30 percent", "the slider reads 30%");
  const winW = () => p.$eval(".gest-tl .tl-win", (e) => parseFloat(e.style.width)), winBefore = await winW();
  await p.fill(TL, "100");
  ok((await winW()) > winBefore * 1.2, "Time margin widens the accepted window: " + winBefore + " → " + (await winW()));
  await flushSave(p);   // an edit waiting out the 400 ms debounce would be saved now
  ok((await nSaves(p)) === before, "nothing is saved until Done");
  await p.click(btn("Done"));
  let s = await lastSave(p, (x) => x.gesture.points.length);
  let g = gestOf(s);
  ok(g.points.length === 64 && g.points.every((q) => q.length === 2 && q.every((v) => Number.isInteger(v) && v >= 0 && v <= 1000)), "64 integer points in 0–1000");
  ok(g.ms >= 150 && g.ms <= 4000 && g.ms > 0 && g.margin === 30 && g.timeMargin === 100, "ms " + g.ms + ", margin 30, time margin 100");
  ok(Math.abs(g.size - 0.6 * 648 / 1080) < 0.02 && g.useSize === false && g.sizeMargin === 50, "size: the circle's 389 px over the 1080 px height; Size off: " + J(g));
  ok(J(await p.evaluate(() => window.__cover)) === "[true,false]", "Done gives the monitor back");
  const [x0, x1] = spread(g.points, 0), [y0, y1] = spread(g.points, 1);
  ok(x1 - x0 >= 998 && y1 - y0 >= 995 && Math.abs((x0 + x1) / 2 - 500) <= 2 && Math.abs((y0 + y1) / 2 - 500) <= 4, "the larger side spans 0–1000, centred: " + [x0, x1, y0, y1]);
  const d = g.points.slice(1).map((q, i) => Math.hypot(q[0] - g.points[i][0], q[1] - g.points[i][1]));
  ok(Math.max(...d) < 1.5 * Math.min(...d) + 4, "resampled evenly along the stroke: steps " + Math.min(...d).toFixed(1) + "–" + Math.max(...d).toFixed(1));
  ok(g.points[0][1] < 60 && Math.abs(g.points[0][0] - 500) < 60, "it starts where the stroke did (the top of the circle): " + g.points[0]);
  ok(!(await p.isVisible(".modal")), "Done closes the panel");
  ok((await p.getAttribute(".gest-b", "aria-label")) === "Gesture recorded. Change" && (await p.isVisible(".gest-b svg .dot")) && (await p.$eval(".gest-b svg polyline", (e) => e.getAttribute("points").split(" ").length)) === 64, "the chip shows the drawing with its start dot");
  ok((await focusedText(p)).startsWith("gest-b"), "focus is back on the chip: " + (await focusedText(p)));
  await p.screenshot({ path: path.join(out, "gesture-hotkeys.png") });

  // 3. Reopen: the drawing and margin are there; Cancel and Escape keep the old one however much was changed
  await p.click(".gest-b");
  ok((await p.inputValue(SL)) === "30" && !(await p.isDisabled(btn("Done"))) && (await p.isVisible(btn("Remove"))), "reopened with the saved margin and drawing");
  const keep = await nSaves(p);
  await draw(p, [[0.1, 0.1], [0.9, 0.12], [0.2, 0.5], [0.8, 0.55], [0.15, 0.9], [0.85, 0.9]]);
  await p.fill(SL, "8");
  await p.click(btn("Cancel"));
  await p.waitForSelector(".modal", { state: "hidden" });
  await flushSave(p);   // instead of waiting out the 400 ms debounce for a save that shouldn't come
  ok(!(await p.isVisible(".modal")) && (await nSaves(p)) === keep, "Cancel closes and saves nothing");
  ok((await focusedText(p)).startsWith("gest-b"), "Cancel returns focus to the chip");
  await p.click(".gest-b");
  ok((await p.inputValue(SL)) === "30", "and the old margin is still 30");
  await draw(p, circle(0.2));
  await p.keyboard.press("Escape");
  await p.waitForSelector(".modal", { state: "hidden" });
  await flushSave(p);
  ok(!(await p.isVisible(".modal")) && (await nSaves(p)) === keep, "Escape is Cancel");
  ok((await focusedText(p)).startsWith("gest-b"), "Escape returns focus to the chip");

  // 4. A new drawing replaces the old one; a zigzag, wider than tall, keeps its proportions and is centred
  await p.click(".gest-b");
  await draw(p, [[0.1, 0.3], [0.3, 0.7], [0.5, 0.3], [0.7, 0.7], [0.9, 0.3]]);
  await p.click(btn("Done"));
  s = await lastSave(p, (x) => x.gesture.points.length && x.gesture.points[0][0] === 0);
  g = gestOf(s);
  const [zx0, zx1] = spread(g.points, 0), [zy0, zy1] = spread(g.points, 1);
  ok(zx1 - zx0 >= 998 && Math.abs(zy1 - zy0 - 500) <= 20 && Math.abs((zy0 + zy1) / 2 - 500) <= 4, "a 4:2 zigzag spans 1000 by 500, centred: " + [zx0, zx1, zy0, zy1]);
  ok(g.margin === 30 && g.timeMargin === 100, "the margins stay for the new drawing");

  // 4b. Size: on, the Size margin slider shows and the size counts; each "?" says what its slider does, on hover and when
  // the keyboard reaches it, never clipped
  await p.click(".gest-b");
  const SZ = ".modal .rl-field:has(label:text('Size margin'))";
  ok(!(await p.isVisible(SZ)) && (await p.$$(".modal .help:not(.at-label)")).length === 3 && (await p.$$eval(".modal .help:not(.at-label)", (e) => e.filter((x) => x.offsetParent).length)) === 2, "Size off: no Size margin, two visible '?'");
  await p.click(".modal .switch");
  ok(await p.isVisible(SZ) && (await p.inputValue(`${SZ} input`)) === "50" && (await p.getAttribute(`${SZ} input`, "min")) === "10" && (await p.getAttribute(`${SZ} input`, "max")) === "100", "Size on: Size margin 10–100, 50% to begin with");
  const helps = await p.$$eval(".modal .help", (e) => e.map((x) => [x.getAttribute("aria-label"), document.getElementById(x.getAttribute("aria-describedby")).textContent]));
  ok(helps.every(([l, t]) => l === "Help" && /^[A-Z][^.]*\.$/.test(t) && t.split(" ").length <= 14), "each '?' is a Help button described by one short sentence: " + J(helps));
  await p.mouse.move(10, 10);   // (no pointer over a control: only the keyboard shows a tip here)
  await p.focus(SL);
  await p.keyboard.press("Tab");
  ok(await p.evaluate(() => document.activeElement.classList.contains("help") && document.activeElement.matches(":focus-visible")), "Tab from Shape margin reaches its '?' with a focus ring");
  await until(p, () => document.querySelector(".tip.on"), null, { what: "the tip on keyboard focus" });
  const tip = await p.evaluate(() => { const t = document.querySelector(".tip.on"), r = t.getBoundingClientRect(); return { text: t.textContent, in: r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight }; });
  ok(tip.text === helps[0][1] && tip.in, "its tip shows the sentence, inside the window: " + J(tip));
  await p.screenshot({ path: path.join(out, "gesture-tooltip.png") });
  await p.keyboard.press("Tab");
  ok(!(await p.isVisible(".tip.on")), "and goes when focus moves on");
  await p.fill(`${SZ} input`, "30");
  await p.mouse.click(30, 30);   // (a click draws nothing; the slider lets go of the focus)
  await p.screenshot({ path: path.join(out, "gesture-size.png") });
  await p.click(btn("Done"));
  s = await lastSave(p, (x) => x.gesture.useSize);
  ok(s.gesture.useSize === true && s.gesture.sizeMargin === 30 && s.gesture.size > 0, "Size on is saved with its margin: " + J(s.gesture));
  await p.click(".gest-b");
  await p.click(".modal .switch");
  await p.click(btn("Done"));
  s = await lastSave(p, (x) => !x.gesture.useSize && x.gesture.points.length);
  ok(s.gesture.sizeMargin === 30, "Size off again; its margin is kept");

  // 5. Remove: no gesture (the margins are kept), the row says Record again, focus on it
  await p.click(".gest-b");
  await p.click(btn("Remove"));
  s = await lastSave(p, (x) => !x.gesture.points.length);
  ok(J(s.gesture) === J({ points: [], ms: 0, margin: 30, timeMargin: 100, size: 0, useSize: false, sizeMargin: 30 }), "Remove clears the gesture: " + J(s.gesture));
  ok(!(await p.isVisible(".modal")) && (await p.isVisible(".gest-b:has-text('Gesture')")) && !(await p.isVisible("#view .gch [aria-label='Remove gesture']")), "and the chip offers + Gesture, with no remove button");
  ok((await focusedText(p)).startsWith("gest-b"), "Remove returns focus to the chip");
  await p.close();

  // 6. A ring's page: the gesture chip sits in the Keys row of the trigger's pane (a click on its sentence opens it), Edit ring
  // has no Gesture section; the gesture lands on that ring alone and ends the sentence as a read-only cap
  const RG = ".when-pane .when-keys .gest-b";
  p = await open({ hash: "&page=rings&ring=text", mock: noGesture() });
  await p.click(".pane-tabs [role=radio]:has-text('Edit ring')");
  await p.waitForSelector(".lk");
  ok(!(await p.$$eval(".lk h4", (e) => e.map((x) => x.textContent))).includes("Gesture") && !(await p.$(".lk .gest-b")), "Edit ring has no Gesture section any more");
  ok(!(await p.$(".when .when-k svg")), "no ring gesture: none in the sentence");
  await p.click(".when-edit");
  ok(await p.isVisible(`${RG}:has-text('Gesture')`), "no ring gesture: + Gesture in the ring's Keys row");
  await p.screenshot({ path: path.join(out, "gesture-ring-empty.png") });
  await p.click(RG);
  await draw(p, circle(0.3, 36).slice(0, 28));   // an open C
  await p.fill(SL, "12");
  await p.click(btn("Done"));
  s = await lastSave(p, (x) => x.rings.some((r) => r.gesture));
  const withG = s.rings.filter((r) => r.gesture).map((r) => r.id);
  ok(withG.join() === "text" && s.rings.find((r) => r.id === "text").gesture.points.length === 64 && s.rings.find((r) => r.id === "text").gesture.margin === 12, "saved on the Text ring only, margin 12: " + withG);
  ok(s.gesture.points.length === 0, "the global gesture is untouched");
  ok(await p.isVisible(`${RG} svg`) && await p.isVisible(".when .when-k svg"), "the ring's Keys row and its sentence show the drawing");
  await p.screenshot({ path: path.join(out, "gesture-ring.png") });
  // Undo takes it back
  await p.click(".undo-b");
  s = await lastSave(p, (x) => !x.rings.some((q) => q.gesture));
  ok(s && !(await p.$(".when .when-k svg")) && await p.isVisible(`${RG}:has-text('Gesture')`), "Undo takes the ring's gesture back, from the sentence and the pane");
  await p.close();

  // 7. normalize, seen through what is saved: bad data is dropped, an old file (no gesture at all) keeps working
  const saveOf = async (settings) => {
    const q = await open({ mock: { settings, defaults: clone(DEFAULTS) }, hash: "&page=media" });
    await q.fill("#view .md-step input[type=range]", "5");   // any edit saves the whole, normalized settings
    const sv = await lastSave(q);
    await q.close();
    return sv;
  };
  const fileWith = (g, rings = {}) => { const s = clone(DEFAULTS); if (g === undefined) delete s.gesture; else s.gesture = g; for (const [i, rg] of Object.entries(rings)) s.rings[i].gesture = rg; return s; };
  // an older gesture gets time margin 60 and Size off: it matches as it did
  const N = (g) => ({ ...g, timeMargin: 60, size: 0, useSize: false, sizeMargin: 50 });
  ok(J((await saveOf(fileWith(undefined))).gesture) === J(DEFAULTS.gesture) && DEFAULTS.gesture.points.length === 64, "an old file without one gets the stock circle");
  let r = (await saveOf(fileWith({ points: [[5, 5]], ms: 900, margin: 20 }))).gesture;
  ok(!r.points.length && r.ms === 0 && r.margin === 20, "one point is no gesture, ms 0: " + J(r));
  r = (await saveOf(fileWith({ points: [[-5, 2000.4], [3, "x"], null, [1, 1], "a", [2.6, 2]], ms: "abc", margin: 99 }))).gesture;
  ok(J(r) === J(N({ points: [[0, 1000], [1, 1], [3, 2]], ms: 1000, margin: 40 })), "bad points dropped, the rest rounded and clamped, margin at most 40, a bad ms 1000: " + J(r));
  r = (await saveOf(fileWith({ points: [[0, 0], [10, 10]], ms: 700, margin: 20, timeMargin: 5, size: 1.7, useSize: true, sizeMargin: 400 }))).gesture;
  ok(r.timeMargin === 10 && r.size === 1 && r.useSize === true && r.sizeMargin === 100, "time margin at least 10, size at most 1, size margin at most 100: " + J(r));
  r = (await saveOf(fileWith({ points: [[0, 0], [10, 10]], ms: 700, margin: 20, timeMargin: 500, size: 0.2345, useSize: "yes" }))).gesture;
  ok(r.timeMargin === 100 && r.size === 0.235 && r.useSize === false && r.sizeMargin === 50, "time margin at most 100, size to 3 places, only true turns Size on: " + J(r));
  r = (await saveOf(fileWith({ points: [[0, 0], [10, 10]], ms: 700, margin: 20, useSize: true }))).gesture;
  ok(r.useSize === false && r.size === 0, "Size on without a recorded size is off: " + J(r));
  r = (await saveOf(fileWith({ points: [[0, 0], [10, 10]], ms: 5, margin: 1 }))).gesture;
  ok(r.ms === 150 && r.margin === 5, "ms at least 150, margin at least 5: " + J(r));
  r = (await saveOf(fileWith({ points: [[0, 0], [10, 10]], ms: 99999, margin: 12.4 }))).gesture;
  ok(r.ms === 4000 && r.margin === 12, "ms at most 4000, margin rounded: " + J(r));
  r = (await saveOf(fileWith("nope"))).gesture;
  ok(J(r) === J(N({ points: [], ms: 0, margin: 20 })), "a non-object is the default");
  r = (await saveOf(fileWith({ points: [], ms: 700, margin: 15 }))).gesture;
  ok(J(r) === J(N({ points: [], ms: 0, margin: 15 })), "no points: ms 0, the margin kept: " + J(r));
  r = (await saveOf(fileWith({ points: [[0, 0], [10, 10]], ms: 700 }))).gesture;
  ok(r.margin === 20, "no margin: 20");
  const sv = await saveOf(fileWith(undefined, { 0: { points: [[0, 0]], ms: 900, margin: 20 }, 1: { points: [[0, 0], [500, 500], [1000, 0]], ms: 1200, margin: 25 }, 2: "x" }));
  const gOf = (i) => sv.rings.find((q) => q.id === DEFAULTS.rings[i].id).gesture;
  ok(gOf(0) === undefined && gOf(2) === undefined && J(gOf(1)) === J(N({ points: [[0, 0], [500, 500], [1000, 0]], ms: 1200, margin: 25 })),
    "a ring's gesture without points (or not an object) is dropped, a good one kept: " + J(sv.rings.map((x) => x.gesture)));

  // 8. A ring's saved gesture shows on its page and opens with its margin; a copy of the ring gets none (like a pill's hotkey:
  // two rings can't open on one drawing), the source keeps its own
  const mine = fileWith(undefined, { 0: { points: [[0, 500], [500, 0], [1000, 500]], ms: 800, margin: 10 } });
  const src = mine.rings[0];
  p = await open({ mock: { settings: mine, defaults: clone(DEFAULTS) }, hash: "&page=rings&ring=" + src.id });
  await p.waitForSelector(".when .when-k svg");
  await p.click(".when-edit");
  await p.waitForSelector(RG);
  ok(await p.isVisible(`${RG} svg`) && (await p.getAttribute(RG, "aria-label")) === "Gesture recorded. Change", "the ring's saved gesture shows, in the sentence and the pane");
  await p.click(RG);
  ok((await p.inputValue(SL)) === "10" && !(await p.isDisabled(btn("Done"))), "and opens with its margin");
  ok(await p.isDisabled(".modal .switch") && (await p.inputValue(TL)) === "60", "an older drawing has no size (Size waits for a new one) and time margin 60");
  await p.keyboard.press("Escape");
  await p.click(".nav-new");
  await p.fill(".modal input.input", "Mine");
  await p.click(".modal .dd");
  await p.click(`text="Copy of ${src.name}"`);
  await p.click(btn("Create ring"));
  s = await lastSave(p, (x) => x.rings.some((q) => q.name === "Mine"));
  ok(s.rings.find((q) => q.name === "Mine").gesture === undefined && J(s.rings.find((q) => q.id === src.id).gesture.points) === J(src.gesture.points), "the copy has no gesture and the source keeps its own");
  await p.close();

  // 9. An import: a file with only a gesture replaces the shortcuts part (and the rings it brings keep theirs)
  p = await open({ hash: "&page=settings&section=backup" });
  const file = { gesture: { points: [[0, 0], [1000, 1000]], ms: 600, margin: 15 }, hotkeys: ["^F9"] };
  const [fc] = await Promise.all([p.waitForEvent("filechooser"), p.click("button:has-text('Import…')")]);
  await fc.setFiles({ name: "g.json", mimeType: "application/json", buffer: Buffer.from(J(file)) });
  await p.waitForSelector(".modal");
  ok((await p.textContent(".modal-body")).includes("shortcuts"), "the import names the shortcuts part: " + (await p.textContent(".modal-body")));
  await p.click(btn("Import"));
  s = await lastSave(p, (x) => x.gesture.points.length);
  ok(J(s.gesture) === J(N(file.gesture)) && J(s.hotkeys) === J(file.hotkeys), "the imported gesture is saved: " + J(s.gesture));
  await p.close();

  // 10. Keyboard: Tab stays inside the dialog (sliders and their "?", Size, Remove/Cancel/Done), the buttons work from the keyboard
  p = await open({ hash: "&page=shortcuts" });
  await p.focus(".gest-b");
  await p.keyboard.press("Enter");
  ok(await p.isVisible(".modal"), "Enter on the chip opens the recorder");
  await draw(p, circle());
  const order = [];
  await p.focus(SL);
  for (let i = 0; i < 8; i++) { await p.keyboard.press("Tab"); order.push(await p.evaluate(() => document.activeElement.getAttribute("aria-label") || document.activeElement.textContent.trim() || document.activeElement.type)); }
  ok(order.join("|") === "Help|range|Help|Help|button|Remove|Cancel|Done", "Tab cycles inside the dialog: " + order.join("|"));
  await p.focus(btn("Done"));
  await p.keyboard.press("Enter");
  ok(!(await p.isVisible(".modal")) && (await lastSave(p, (x) => x.gesture.points.length)), "Done from the keyboard saves");
  ok((await focusedText(p)).startsWith("gest-b"), "focus is back on the chip");
  await p.close();

  // 11. Narrow window and reduced motion: the bar wraps inside the window, nothing scrolls sideways, the band is drawn
  p = await open({ hash: "&page=shortcuts", width: 340, height: 640, reduced: true });
  await p.click(".gest-b");
  await settled(p, ".modal");   // laid out before it is measured
  const fb = await p.locator(".modal-foot").boundingBox();
  ok(fb.x >= 0 && fb.x + fb.width <= 340 && fb.y + fb.height <= 640, "at 340 px wide the bar fits the window: " + J(fb));
  ok(await p.evaluate(() => document.documentElement.scrollWidth <= innerWidth && document.querySelector(".modal-body").scrollWidth <= document.querySelector(".modal-body").clientWidth), "no sideways scrolling");
  const nc = await canvas(p);
  await draw(p, circle());
  await p.screenshot({ path: path.join(out, "gesture-narrow.png") });
  // the band: the pixels a margin away from the line are tinted, those beyond are not. The drawing shows at its size (the
  // circle's diameter) above the bar, centred at 45 % of the room there
  const px = await p.evaluate((side) => {
    const cv = document.querySelector(".gest-cv"), c = cv.getContext("2d"), k = cv.width / cv.clientWidth, W = cv.clientWidth;
    const room = document.querySelector(".modal-foot").getBoundingClientRect().top, D = Math.min(side, room * .6, W * .8);
    const at = (x, y) => Array.from(c.getImageData(Math.round(x * k), Math.round(y * k), 1, 1).data);
    // the circle's top is at cy - D / 2; the band reaches margin % of D (20 % to begin with) either side of it
    const top = room * .45 - D / 2, cx = W / 2;
    return { inside: at(cx + D * .2, top - D * .1), outside: at(cx + D * .2, top - D * .35) };
  }, nc.w * .6);
  ok(px.inside[3] > 0 && px.outside[3] === 0, "the margin band is drawn around the line and not beyond: " + JSON.stringify(px));
  await p.keyboard.press("Escape");
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
