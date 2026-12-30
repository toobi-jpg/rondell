// Dragging a pill in the Settings ring editor (docs/ring-editor.md "Dragging a pill"): the others glide AROUND the ring, every frame, as
// a pill is carried slowly round a 6-pill ring and a card is dragged slowly round the 4-pill Text ring (ring-drag-glide.test.js
// has the other sweeps). The page's clock is paused and each frame stepped by the test, so a busy PC can't change a frame.
// node tests/ring-drag-glide-slow.test.js [out dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { opener, glider, SLOW } = require("./lib/ring-drag");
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
  // sweep of the pointer round a 6-pill ring (a pill carried) and a card dragged into the 4-pill Text ring, then a drop and a
  // cancel. They stay near the ring's path (a chord across it would cut inside), no frame jumps (the step and its change from the
  // last one stay small), and after the drop they only settle: each keeps coming nearer its final place.
  const { glideRun, ringOf } = glider({ open, ringLayout });
  const runs = [];
  for (const end of ["drop", "cancel"]) runs.push(await glideRun({ name: `6 slow ${end}`, mock: ringOf(6), grab: { pill: "B" }, ...SLOW, end, count: 5 }));
  for (const end of ["drop", "cancel"]) runs.push(await glideRun({ name: `card slow ${end}`, grab: { card: "shorter" }, ...SLOW, end, count: 4 }));
  for (const r of runs) {
    ok(r.maxDip < .06, `${r.name}: the others stay on the ring's path, not across it (cut in by ${r.maxDip.toFixed(2)} of its size at most)`);
    // (26 px a frame: the round middle makes a ring of 150 px pills about 170 px out at the sides, and a glide follows it)
    ok(r.maxStep < 26, `${r.name}: no frame jumps (largest step ${r.maxStep.toFixed(1)} px)`);
    ok(r.maxAcc < 8, `${r.name}: motion stays continuous (largest change of step ${r.maxAcc.toFixed(1)} px)`);
    ok(r.maxBack < (/cancel/.test(r.name) ? .3 : .05), `${r.name}: after the release they only settle, nothing moves twice (worst step away ${r.maxBack.toFixed(3)} rad round the ring; a swap let go of a frame before turns a pill round)`);
    if (r.layouts !== undefined) ok(r.layouts < .1 && r.recalcs < 1.5, `${r.name}: a frame costs no layout and one style pass (${r.layouts.toFixed(2)} layouts, ${r.recalcs.toFixed(2)} recalcs a frame)`);
  }

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
