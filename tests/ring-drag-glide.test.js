// Dragging a pill in the Settings ring editor (docs/ring-editor.md "Dragging a pill"): the others glide AROUND the ring, every frame, as
// a pill is carried round a 5-pill ring (a slow and a fast sweep) and a 6-pill ring (a fast one), and after Alt+arrows and a
// card click. ring-drag-glide-slow.test.js has the 6-pill ring's and a card's slow sweeps. The page's clock is paused and each
// frame stepped by the test, so a busy PC can't change a frame.
// node tests/ring-drag-glide.test.js [out dir] 
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { opener, CARD, glider, SLOW, FAST } = require("./lib/ring-drag");
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const js = require("./lib/settings-source")();
const { ringLayout } = new Function(js.slice(js.indexOf("const iconD"), js.indexOf("/* The stage fits")) + js.slice(js.indexOf("const TAP_R"), js.indexOf("function $$(")) + "; return { ringLayout };")();

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium);
  const errors = [];
  const open = opener(browser, errors);

  // 14. The others glide AROUND the ring (docs/ring-editor.md "Dragging a pill"): every frame's on-screen place of every other pill, in a slow
  // and a fast sweep of the pointer round a 5- and a 6-pill ring (a pill carried), then a drop and a cancel. They stay near the
  // ring's path (a chord across it would cut inside), no frame jumps (the step and its change from the last one stay small), and
  // after the drop they only settle: each keeps coming nearer its final place.
  const { glideRun, actRun, ringOf, traces } = glider({ open, ringLayout });
  const runs = [];
  for (const [n, { sweep, per }, nm] of [[5, SLOW, "5 slow"], [5, FAST, "5 fast"], [6, FAST, "6 fast"]])
    for (const end of ["drop", "cancel"]) runs.push(await glideRun({ name: `${nm} ${end}`, mock: ringOf(n), grab: { pill: "B" }, sweep, per, end, count: n - 1 }));
  // Alt+arrows move a pill one place, and a click on a card adds one at the end: the same glide round the ring, from the repaint
  for (const [name, act, count] of [["Alt+Right", (pg) => pg.keyboard.press("Alt+ArrowRight"), 4], ["Alt+Left", (pg) => pg.keyboard.press("Alt+ArrowLeft"), 4],
    ["card click", (pg) => pg.click(CARD("shorter"), { position: { x: 20, y: 10 } }), 5]]) runs.push(await actRun({ name, act, nth: name === "Alt+Left" ? 1 : 0, count }));
  for (const r of runs) {
    ok(r.maxDip < .06, `${r.name}: the others stay on the ring's path, not across it (cut in by ${r.maxDip.toFixed(2)} of its size at most)`);
    // (26 px a frame: the round middle makes a ring of 150 px pills about 170 px out at the sides, and a glide follows it)
    ok(r.maxStep < 26, `${r.name}: no frame jumps (largest step ${r.maxStep.toFixed(1)} px)`);
    ok(r.maxAcc < 8, `${r.name}: motion stays continuous (largest change of step ${r.maxAcc.toFixed(1)} px)`);
    ok(r.maxBack < (/cancel/.test(r.name) ? .3 : .05), `${r.name}: after the release they only settle, nothing moves twice (worst step away ${r.maxBack.toFixed(3)} rad round the ring; a swap let go of a frame before turns a pill round)`);
    if (r.layouts !== undefined) ok(r.layouts < .1 && r.recalcs < 1.5, `${r.name}: a frame costs no layout and one style pass (${r.layouts.toFixed(2)} layouts, ${r.recalcs.toFixed(2)} recalcs a frame)`);
  }
  // The picture: where each of the other pills was, frame by frame (a dot per frame), in a slow and a fast sweep and an Alt+arrow
  const hue = ["#c2b28c", "#7fb6d9", "#d98f7f", "#9fd99a", "#c59bd9", "#d9cf7f"];
  const panels = ["5 slow drop", "6 fast drop", "Alt+Right"].map((nm) => {
    const tr = traces[nm], first = tr[0].o, ids = Object.keys(first);
    const trail = ids.map((id, i) => tr.filter((f) => f.o[id]).map((f) => `<circle cx="${f.o[id][0].toFixed(1)}" cy="${f.o[id][1].toFixed(1)}" r="2.2" fill="${hue[i % hue.length]}"/>`).join("")).join("");
    const boxes = ids.map((id, i) => `<rect x="${first[id][0] - 75}" y="${first[id][1] - 20}" width="150" height="40" rx="20" fill="none" stroke="${hue[i % hue.length]}" stroke-opacity=".35" stroke-dasharray="4 4"/><text x="${first[id][0]}" y="${first[id][1] + 4}" fill="${hue[i % hue.length]}" fill-opacity=".6" font-size="12" text-anchor="middle">${id.slice(1)}</text>`).join("");
    return `<figure style="margin:0"><svg viewBox="-250 -128 500 256" width="100%" style="background:#171715;border-radius:14px;display:block">${boxes}${trail}</svg><figcaption style="color:#9a968c;font:12px sans-serif;margin-top:6px">${nm}</figcaption></figure>`;
  });
  const trails = await browser.newPage({ viewport: { width: 1100, height: 235 } });
  await trails.setContent(`<body style="margin:0;background:#0d0d0c;display:grid;grid-template-columns:repeat(3,1fr);gap:12px;padding:12px">${panels.join("")}</body>`);
  await trails.screenshot({ path: path.join(out, "settings-ring-glide.png") });
  await trails.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
