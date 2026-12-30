// What the ring editor's drag tests (tests/ring-drag-*.test.js) share: the Settings page opened on its Text ring (the mock
// host's saves collected), the pointer and ring helpers, and frames stepped one at a time on a paused page clock
const path = require("path");
const fs = require("fs");
const { poll, settled, pause, flushSave } = require("./wait");

const root = path.join(__dirname, "..", "..");
const page = "file://" + path.join(root, "settings", "index.html") + "#still=1";
const LOOK = { formation: "circle", w: 150, h: 40, gap: 12, distance: 0 };
const CLOCKWISE = JSON.parse(fs.readFileSync(path.join(root, "tests", "fixtures", "ring-caps.json"), "utf8")).slots;   // (base.js CLOCKWISE)
// The stock settings with the Text ring these tests measure: 4 pills (left, right, bottom-left, bottom-right) on the global
// look (no look, pick or sound of its own), the AI steps' presets set and the mock's Google key (as an unmocked page has)
const { withPresets } = require("./presets");
const defaults = withPresets(require("./stock-rings").oldStock());
{
  const t = defaults.rings.find((r) => r.id === "text"), at = { sel_spelling: "left", sel_improve: "right", sel_ask: "bottom-left", sel_reply: "bottom-right" };
  t.pills = t.pills.filter((q) => at[q.id]).map((q) => ({ ...q, slot: at[q.id] }));
  delete t.look; delete t.pick; delete t.sound;
}

// live: with animations on (no #still=1); reduced: and System → Reduce motion on; clock: the page's clock installed, for a
// check that pauses it (time flows as usual till then). mock: window.rondellMock (its settings `defaults` unless it has some)
const opener = (browser, errors) => async ({ mock = {}, live, reduced, init, clock } = {}) => {
  mock = { settings: defaults, ...mock };
  if (reduced) mock.settings = { ...mock.settings, reduceMotion: true };
  const p = await browser.newPage({ viewport: { width: 1160, height: 760 } });
  p.on("pageerror", (e) => errors.push(e.message));
  p.__saves = [];
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] save")) p.__saves.push(await m.args()[1].jsonValue()); });
  if (clock) await p.clock.install();
  await p.addInitScript(() => { window.__dragstarts = 0; document.addEventListener("dragstart", () => window.__dragstarts++, true); });
  // the window's pointer / blur listeners now alive (a press must leave none behind)
  await p.addInitScript(() => {
    window.__wl = new Set();
    const ids = new WeakMap(); let k = 0;
    const id = (f) => { if (!ids.has(f)) ids.set(f, ++k); return ids.get(f); };
    const add = EventTarget.prototype.addEventListener, rem = EventTarget.prototype.removeEventListener, ts = ["pointermove", "pointerup", "pointercancel", "blur"];
    EventTarget.prototype.addEventListener = function (t, f, o) { if (this === window && ts.includes(t) && f) window.__wl.add(t + id(f) + (o === true || (o && o.capture) ? "c" : "")); return add.call(this, t, f, o); };
    EventTarget.prototype.removeEventListener = function (t, f, o) { if (this === window && f) window.__wl.delete(t + id(f) + (o === true || (o && o.capture) ? "c" : "")); return rem.call(this, t, f, o); };
  });
  if (init) await p.addInitScript(init);
  await p.addInitScript((o) => { window.rondellMock = o; }, mock);
  await p.goto(live || reduced ? page.replace("#still=1", "") : page);
  await p.waitForSelector(".nav-rings, .pill-panel");
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await settled(p);   // (the page and the ring settle before anything is measured)
  return p;
};
// The last save that passes test, or null. The page's pending edit is saved at once (flushSave), not after its 400 ms debounce.
const saved = async (p, test) => {
  await flushSave(p);
  try { return await poll(() => p.__saves.filter(test).at(-1), { what: "a save" }); } catch (e) { return null; }
};
// saved(), for a save the test needs but doesn't check (an Undo's, a setup step's): when none comes it throws, saying what it waited
// for, instead of returning a null nothing looks at
const mustSave = async (p, test) => { await flushSave(p); return poll(() => p.__saves.filter(test).at(-1), { what: "a save that passes " + String(test).slice(0, 120) }); };
// The page eats clicks from a drag's release until a timer of its own, set then for 80 ms, has run (pills.js dragBegin's up:
// the click that follows a drag isn't one): a click sooner is lost, however long ago the release was. Waits for that timer with one
// of the page's own, set after it and due later, so it runs after it. (A page whose clock is paused steps it: p.clock.runFor(80).)
const pastEater = (p) => p.evaluate(() => new Promise((r) => setTimeout(r, 90)));
// For a check that nothing was saved: once the page has settled, its pending edit (if any) is saved now and reaches p.__saves
// (its console event comes in before the next round trip's answer)
const flushed = async (p) => { await flushSave(p); await p.evaluate(() => 0); };
const ring = (s) => s.rings.find((r) => r.id === "text");
const order = (s) => ring(s).pills.filter((x) => x.slot).sort((a, b) => CLOCKWISE.indexOf(a.slot) - CLOCKWISE.indexOf(b.slot)).map((x) => x.label);
const centre = (b) => ({ x: b.x + b.width / 2, y: b.y + b.height / 2 });
const geom = async (p) => { const st = await p.locator(".ring-stage").boundingBox(), w = await p.$eval(".ring-stage", (e) => e.offsetWidth); return { cx: st.x + st.width / 2, cy: st.y + st.height / 2, k: st.width / w }; };
// a point at `deg` clockwise from the top, r stage px out
const polar = (g, deg, r = 90) => ({ x: g.cx + r * g.k * Math.sin(deg * Math.PI / 180), y: g.cy - r * g.k * Math.cos(deg * Math.PI / 180) });
// the ring's pills' centres from the stage's centre in stage px, in ring order (the lifted one's empty place left out)
const spots = (p) => p.evaluate(() => {
  const st = document.querySelector(".ring-stage"), r = st.getBoundingClientRect(), k = r.width / st.offsetWidth;
  return [...st.querySelectorAll(".rpill:not(.dragging)")].map((e) => { const b = e.getBoundingClientRect(); return { x: (b.left + b.width / 2 - r.left - r.width / 2) / k, y: (b.top + b.height / 2 - r.top - r.height / 2) / k }; });
});
const near = (a, b, tol = 1.5) => a.length === b.length && a.every((q, i) => Math.abs(q.x - b[i].x) < tol && Math.abs(q.y - b[i].y) < tol);
const frames = (p, k = 2) => p.evaluate((k) => new Promise((res) => { const f = (i) => (i ? requestAnimationFrame(() => f(i - 1)) : res()); f(k); }), k);
// presses at `at` in the first match; returns that point
const down = async (p, sel, at = { x: 20, y: 10 }) => { const b = await p.locator(sel).first().boundingBox(); await p.mouse.move(b.x + at.x, b.y + at.y); await p.mouse.down(); return { x: b.x + at.x, y: b.y + at.y }; };
const dragTo = async (p, to, steps = 6) => { await p.mouse.move(to.x, to.y, { steps }); };
const CARD = (k) => `.scard[data-k='${k}'] .sc-main`;
const toast = (p, t) => p.isVisible(`.toast:has-text('${t}')`);
const gone = (p, sel) => p.waitForSelector(sel, { state: "detached" });
// Until the Rings page (the ring, the tap slot, the shelf) and the float, while one is out, are still: what a fixed wait for a
// glide, a flight or a fade to end used to cover
const settle = (p) => settled(p, ".rb, .rpill.float", { what: "the ring page to settle" });

// Frames stepped by the test: hold(p) pauses the page's clock (installed: open({ clock })) between two frames; then each
// tick(p) runs one frame (16 ms: its requestAnimationFrame callbacks, then the timers they set) and brings the page's style up
// to date as drawing it would (so what the next frame changes isn't seen in the same style pass), however busy the PC is.
// (A running installed clock calls requestAnimationFrame from timers, not from drawing: two frames can come with no style pass
// between them, so a step that relies on one, like the landed pill's transition coming back a frame on, is stepped this way.)
const hold = async (p) => { await pause(p); const t = await p.evaluate(() => performance.now()); await p.clock.runFor((17 - (t % 16)) % 16); };
const tick = async (p, k = 1) => { for (let i = 0; i < k; i++) { await p.clock.runFor(16); await p.evaluate(() => { document.documentElement.getBoundingClientRect(); }); } };
// Frames until a dropped float has landed (it flies 200 ms), at most a second's
const land = async (p) => { for (let i = 0; i < 60 && (await p.$(".rpill.float")); i++) await tick(p); };
// mouse.move's `steps` from `from` to `to`, a frame after each (as a pointer moved a step a frame)
const stepTo = async (p, from, to, steps) => {
  for (let i = 1; i <= steps; i++) { await p.mouse.move(from.x + (to.x - from.x) * i / steps, from.y + (to.y - from.y) * i / steps); await tick(p); }
};

// The others gliding round the ring, every frame (tests/ring-drag-glide*.test.js): each run opens its page with the clock
// installed and pauses it before the press, so every frame is one the test runs (tick) and a busy PC can't stretch, merge or
// skip one; then it measures what each frame drew and what the code wrote. ringLayout: rings.js's, read by the test file.
const glider = ({ open, ringLayout }) => {
  const sample = (pg) => pg.evaluate(() => {
    window.__tr = []; let on = true; window.__trStop = () => { on = false; };
    // (read in a task after the frame's callbacks, so what is read is what that frame showed whatever order they ran in)
    const f = (t) => {
      if (!on) return;
      requestAnimationFrame(f);
      setTimeout(() => {
        const st = document.querySelector(".ring-stage");
        if (!st || (window.__tr.length && window.__tr.at(-1).t === t)) return;
        const r = st.getBoundingClientRect(), k = r.width / st.offsetWidth, o = {};
        for (const e of st.querySelectorAll(".rpill[data-id]:not(.dragging):not(.out)")) { const b = e.getBoundingClientRect(); o[e.dataset.id] = [(b.left + b.width / 2 - r.left - r.width / 2) / k, (b.top + b.height / 2 - r.top - r.height / 2) / k]; }
        window.__tr.push({ t, o, fl: !!document.querySelector(".rpill.float") });
      }, 0);
    };
    requestAnimationFrame(f);
  });
  const unsample = (pg) => pg.evaluate(() => { window.__trStop(); return window.__tr; });
  // the ring's track through the centres of the layouts of those counts (a pill's edge on the round middle puts its centre
  // on a stadium: a run ±(w − h) / 2 grown by the middle + h / 2): a point's distance round it (1 on the track, the mean of
  // those layouts') and its angle
  const oval = (counts) => {
    const run = (LOOK.w - LOOK.h) / 2, out = (x, y) => Math.hypot(Math.max(0, Math.abs(x) - run), y);
    const all = counts.flatMap((k) => ringLayout(Array(k).fill(150), LOOK)), mean = all.reduce((m, q) => m + out(q.x, q.y), 0) / all.length;
    return (q) => ({ rho: out(q[0], q[1]) / mean, ang: Math.atan2(q[1], q[0]) });
  };
  const angGap = (a, b) => Math.abs(a - b - 2 * Math.PI * Math.round((a - b) / (2 * Math.PI)));
  // Every write of a ring pill's `translate` (what the code commands, frame by frame, wherever the browser dropped a frame):
  // its time and where that puts the pill, from the stage's centre
  const watchWrites = () => {
    window.__wr = [];
    // (a style attribute change is delivered right after the callback that made it; the time is that callback's frame's)
    let ft = 0;
    const raf = window.requestAnimationFrame.bind(window);
    window.requestAnimationFrame = (cb) => raf((t) => { ft = t; cb(t); });
    new MutationObserver((recs) => {
      const t = ft;
      for (const el of new Set(recs.map((r) => r.target))) {
        const st = el.closest && el.closest(".ring-stage");
        if (!st || !el.matches(".rpill[data-id]")) continue;
        // (a translate with no y, "12px", is how the browser keeps "12px 0px": a pill gliding along the ring's flat top)
        const [tx, ty = 0] = (el.style.translate || "0 0").split(" ").map(parseFloat), f = (k) => parseFloat(el.style[k]);
        window.__wr.push({ t, id: el.dataset.id, x: f("left") + f("width") / 2 - st.offsetWidth / 2 + tx, y: f("top") + f("height") / 2 - st.offsetHeight / 2 + ty });
      }
    }).observe(document, { subtree: true, attributes: true, attributeFilter: ["style"] });
  };
  const traces = {};
  // What a run showed. tr: the frames as drawn, writes: what the code commanded; ids: the pills to follow; count: the pills the
  // ring's oval is of; upto: the frame the pointer was let go (or the key pressed) at; perf: the page's layout and style counts
  const measure = ({ name, tr, writes, ids, fit, upto, perf }) => {
    const keep = ids.filter((id) => tr[0].o[id]);
    const steps = [], acc = [], dips = [], after = [];
    const look = oval(fit);
    for (const id of keep) {
      const rho = []; for (let i = 0; i < (upto || tr.length); i++) if (tr[i].o[id]) rho.push(look(tr[i].o[id]).rho);
      dips.push(Math.min(rho[0], rho.at(-1)) - Math.min(...rho));   // how far inside both ends of its way it went
      // the commanded motion, in px per 60 Hz frame (so a frame the busy machine stretched doesn't read as a jump); a write
      // long after the last is a new start (its speed is not known)
      let prev = null, pv = null;
      for (const q of writes.filter((x) => x.id === id && Number.isFinite(x.x + x.y))) {
        if (prev && q.t - prev.t < 1) { prev = q; continue; }   // (the same frame)
        if (prev) {
          // a frame the machine stretched past two only averages a curve: it isn't measured and the next speed starts over
          const dt = q.t - prev.t, rest = dt >= 80, long = !rest && dt > 34, v = Math.hypot(q.x - prev.x, q.y - prev.y) * (rest ? 1 : 16.67 / dt);
          if (!long) { steps.push(v); if (!rest && pv !== null) acc.push(Math.abs(v - pv)); }
          pv = long ? null : v;
        }
        prev = q;
      }
      // after the release: how far round the ring from where it ends up, frame by frame (it must only get nearer)
      const fin = tr.at(-1).o[id];
      if (fin) { let last = Infinity, worse = 0; for (let i = upto; i < tr.length; i++) { const q = tr[i].o[id]; if (!q) continue; const dd = angGap(look(q).ang, look(fin).ang); worse = Math.max(worse, dd - last); last = dd; } after.push(worse); }
    }
    traces[name] = tr;
    const res = { name, frames: tr.length, maxDip: Math.max(...dips), maxStep: Math.max(...steps), maxAcc: Math.max(...acc), maxBack: Math.max(...after), ...perf };
    console.log("glide " + JSON.stringify(res, (k, v) => (typeof v === "number" ? +v.toFixed(3) : v)));
    return res;
  };
  const counts = async (pg) => {   // the page's layout and style-recalc counts so far
    const cdp = await pg.context().newCDPSession(pg);
    await cdp.send("Performance.enable");
    return async () => Object.fromEntries((await cdp.send("Performance.getMetrics")).metrics.map((m) => [m.name, m.value]));
  };
  // A pill or a card picked up comes onto the ring in mouse.move's 4 steps, then the pointer sweeps round it a move every `per`
  // frames; after the drop or Escape, 900 ms of frames (57) are recorded
  const glideRun = async ({ name, mock, grab, sweep, per, end, count }) => {
    const pg = await open({ mock, live: true, init: watchWrites, clock: true });
    const g = await geom(pg);
    const ids = await pg.$$eval(".ring-stage .rpill", (e) => e.map((x) => x.dataset.id));
    await hold(pg);
    const at = grab.card ? await down(pg, CARD(grab.card)) : await down(pg, ".ring-stage .rpill[aria-label^='" + grab.pill + ",']", { x: 100, y: 12 });
    await stepTo(pg, at, polar(g, sweep[0], 100), 4);
    await sample(pg);
    const metric = await counts(pg), m0 = await metric();
    for (const deg of sweep) { await pg.mouse.move(polar(g, deg, 100).x, polar(g, deg, 100).y); await tick(pg, per); }
    const upto = await pg.evaluate(() => window.__tr.length), m1 = await metric();
    if (end === "drop") await pg.mouse.up(); else { await pg.keyboard.press("Escape"); await pg.mouse.up(); }
    await tick(pg, 57);
    const tr = await unsample(pg), writes = await pg.evaluate(() => window.__wr);
    await pg.close();
    // (while it is carried the ring is of one pill more than the others)
    return measure({ name, tr, writes, ids, fit: [count + 1], upto, perf: { layouts: (m1.LayoutCount - m0.LayoutCount) / upto, recalcs: (m1.RecalcStyleCount - m0.RecalcStyleCount) / upto } });
  };
  // A repaint's glide (Alt+arrows on the focused pill, a card clicked in): 900 ms of frames (57) from the key or the click
  const actRun = async ({ name, act, nth, count }) => {
    const pg = await open({ live: true, init: watchWrites, clock: true });
    const ids = await pg.$$eval(".ring-stage .rpill", (e) => e.map((x) => x.dataset.id));
    await pg.focus(".ring-stage .rpill >> nth=" + nth);
    await hold(pg);
    await sample(pg);
    await act(pg);
    await tick(pg, 57);
    const tr = await unsample(pg), writes = await pg.evaluate(() => window.__wr);
    await pg.close();
    return measure({ name, tr, writes, ids, fit: [count, count + 1], upto: 0, perf: {} });
  };
  const ringOf = (n) => { const m = JSON.parse(JSON.stringify(defaults)); m.rings.find((r) => r.id === "text").pills = "ABCDEFGH".slice(0, n).split("").map((l, i) => ({ id: "g" + l, label: l, slot: CLOCKWISE[i], icon: "auto", input: "none", hint: "", steps: [{ type: "copy" }] })); return { settings: m }; };
  return { glideRun, actRun, ringOf, traces };
};
// The sweeps round the ring: slow, 3° a move every 2 frames (as a move and a 16 ms wait took); fast, across it every 3 frames
const SLOW = { sweep: Array.from({ length: 111 }, (_, i) => i * 3), per: 2 }, FAST = { sweep: [0, 150, 40, 260, 100, 330, 60, 200, 20, 280, 120], per: 3 };

module.exports = { LOOK, CLOCKWISE, defaults, opener, saved, mustSave, pastEater, flushed, ring, order, centre, geom, polar, spots, near, frames, down, dragTo, CARD, toast, gone, settle, hold, tick, land, stepTo, glider, SLOW, FAST };
