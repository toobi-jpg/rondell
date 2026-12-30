// Dragging a pill in the Settings ring editor (docs/ring-editor.md "Dragging a pill"), other layouts: on a column and a row the gap is
// where the pointer is along the line and the others glide straight along it; Row is only for round pills (Icons only shows
// on and locked there, the ring's own choice kept for Circle); a sphere ring's preview is discs that click and drag, with no glide.
// node tests/ring-drag-layouts.test.js [out dir]  (settings-ring-sphere-preview.png)
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { LOOK, defaults, opener, saved, pastEater, ring, order, geom, spots, near, down, dragTo, CARD, settle, hold, stepTo } = require("./lib/ring-drag");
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
  let p, s;

  // 11b. A column and a row (icons only): the gap is where the pointer is along the line, and the others glide straight
  // along it (every frame on the line, never round a circle). A hexagon and a square (icons only): the gap is the cell
  // nearest the pointer
  for (const [form, icons] of [["Column", false], ["Row", true], ["Hexagon", true], ["Square", true]]) {
    const grid = form === "Hexagon" || form === "Square";
    p = await open({ live: true, clock: true });
    await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
    if (icons) await p.click(".insp .switch-row:has-text('Icons only') .switch");
    await p.click(`.lk-forms .mode-card:has-text('${form}')`);
    await p.click(".pane-tabs .seg-b:has-text('Add pill')");
    await settle(p);   // (the ring glides into its new layout)
    const gl = await geom(p), look = { ...LOOK, formation: form.toLowerCase() }, wd = icons ? 46 : 150;
    const lineGap = (count, j) => ringLayout(Array(count + 1).fill(wd), look).filter((_, i) => i !== j);
    ok(near(await spots(p), ringLayout(Array(4).fill(wd), look), 1), `${form}: the ring is a ${form.toLowerCase()} ${grid ? "round" : "through"} the centre`);
    // the pointer a little off the line (a grid: off the cell), at the last spot's place along it
    const last = ringLayout(Array(5).fill(wd), look)[4], aim = { x: gl.cx + (last.x + (grid ? 6 : icons ? 0 : 60)) * gl.k, y: gl.cy + (last.y + (grid ? 6 : icons ? 30 : 0)) * gl.k };
    // (the page's clock paused while all is still: the pointer's 3 moves are a frame each, and the glide is looked at every 40 ms
    // of it however busy the PC is)
    await hold(p);
    const at = await down(p, CARD("shorter"));
    await stepTo(p, at, aim, 3);
    const seen = [];
    for (let i = 0; i < 12; i++) { seen.push(...(await spots(p))); await p.clock.runFor(40); }
    await p.clock.runFor(600);
    ok(near(await spots(p), lineGap(4, 4), 1.5), `${form}: the others take the 5-pill ${form.toLowerCase()} with the gap at its end: ` + JSON.stringify(await spots(p)));
    if (!grid) ok(seen.every((q) => Math.abs(icons ? q.y : q.x) < 0.6), `${form}: while they glide every pill stays on the line: ` + JSON.stringify(seen.filter((q) => Math.abs(icons ? q.y : q.x) >= 0.6).slice(0, 3)));
    await p.clock.resume();
    await p.mouse.up();
    s = await saved(p, (x) => ring(x).pills.some((q) => q.label === "Shorter"));
    ok(!!s && order(s)[4] === "Shorter" && ring(s).look.formation === form.toLowerCase(), `${form}: dropped there, it is last: ` + (s && order(s)));
    await p.close();
  }
  // Row, Hexagon and Square are only for round pills: on them the pills are round and the Icons only switch shows on, locked,
  // without writing the ring's iconsOnly; back on Circle the ring's own choice is the switch again
  p = await open();
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  const rowCard = ".lk-forms .mode-card:has-text('Row')", onlySw = ".insp .switch-row:has-text('Icons only') .switch";
  const circleCard = ".lk-forms .mode-card:has-text('Circle')", hexCard = ".lk-forms .mode-card:has-text('Hexagon')";
  const allRound = () => p.$$eval(".ring-stage .rpill[data-id]", (e) => e.length === 4 && e.every((x) => x.classList.contains("only")));
  const labelled = () => p.$$eval(".ring-stage .rpill[data-id]", (e) => e.length === 4 && e.every((x) => !x.classList.contains("only") && !!x.querySelector(".rl")));
  ok(await p.$eval(".lk-forms", (f) => f.nextElementSibling && f.nextElementSibling.textContent.includes("Icons only")), "Icons only sits right under the layouts");
  ok((await p.getAttribute(onlySw, "aria-checked")) === "false" && (await labelled()), "Circle with labels: Icons only off");
  await p.click(rowCard);
  s = await saved(p, (x) => ring(x).look.formation === "row");
  ok(!!s && !("iconsOnly" in ring(s)) && (await p.getAttribute(onlySw, "aria-checked")) === "true" && (await allRound()) && near(await spots(p), ringLayout(Array(4).fill(46), { ...LOOK, formation: "row" }), 1),
    "picking Row: a row of 4 circles, the switch on, iconsOnly not written");
  // a row is always icons only (the app draws it only for round pills): the switch is on and locked there; the layouts let it go
  ok(await p.$eval(onlySw, (e) => e.disabled), "on Row the Icons only switch is locked");
  await p.locator(".rb > .insp").screenshot({ path: path.join(out, "settings-ring-row-locked.png") });
  await p.click(circleCard);
  s = await saved(p, (x) => ring(x).look.formation === "circle");
  ok(!!s && !("iconsOnly" in ring(s)) && !(await p.$eval(onlySw, (e) => e.disabled)) && (await p.getAttribute(onlySw, "aria-checked")) === "false" && (await labelled())
    && near(await spots(p), ringLayout(Array(4).fill(150), LOOK), 1), "Circle → Row → Circle: the labels are back, Icons only off and free");
  await p.click(onlySw);
  s = await saved(p, (x) => ring(x).iconsOnly === true);
  ok(!!s && (await allRound()), "Icons only on: the circle of round pills");
  await p.click(hexCard);
  s = await saved(p, (x) => ring(x).look.formation === "hexagon");
  ok(!!s && ring(s).iconsOnly === true && (await p.$eval(onlySw, (e) => e.disabled)) && (await allRound()), "Hexagon: locked on, the ring's own choice kept");
  await p.click(circleCard);
  s = await saved(p, (x) => ring(x).look.formation === "circle");
  ok(!!s && ring(s).iconsOnly === true && (await p.getAttribute(onlySw, "aria-checked")) === "true" && (await allRound()) && near(await spots(p), ringLayout(Array(4).fill(46), LOOK), 1),
    "Circle (Icons only on) → Hexagon → Circle: still icons only");
  await p.click(onlySw);
  s = await saved(p, (x) => !ring(x).iconsOnly);
  ok(!!s && ring(s).look.formation === "circle" && near(await spots(p), ringLayout(Array(4).fill(150), LOOK), 1) && (await p.getAttribute(circleCard, "aria-checked")) === "true",
    "Icons only off: the circle of full pills");
  await p.close();
  // A file saved on Row with iconsOnly (as picking Row once wrote it) still draws a row of round pills
  const oldRow = JSON.parse(JSON.stringify(defaults));
  Object.assign(oldRow.rings.find((r) => r.id === "text"), { iconsOnly: true, look: { ...oldRow.ringLook, formation: "row" } });
  p = await open({ mock: { settings: oldRow } });
  ok((await allRound()) && near(await spots(p), ringLayout(Array(4).fill(46), { ...oldRow.ringLook, formation: "row" }), 1), "an old Row ring with iconsOnly: round, in a row");
  await p.close();

  // A sphere ring's preview (sphereStage): a disc is a pill, clicks and drags work; the others don't glide, a pill dropped on another disc swaps with it
  p = await open();
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.click(".lk-forms .mode-card:has-text('Sphere')");
  await p.waitForSelector(".ring-stage .rpill.disc");
  const discs = () => p.$$eval(".ring-stage .rpill.disc", (e) => e.map((x) => { const b = x.getBoundingClientRect(), r = x.querySelector(".dk").getBoundingClientRect(); return { x: b.x + b.width / 2, y: b.y + b.height / 2, label: x.getAttribute("aria-label").split(",")[0], w: r.width }; }));
  const dd = await discs();
  ok(dd.length === 4 && dd.every((q) => q.w > 20), "the sphere ring's 4 pills are discs: " + JSON.stringify(dd));
  await p.mouse.move(dd[2].x, dd[2].y);
  await p.waitForSelector(".sph-cap.show");
  await settle(p);
  await p.locator(".rb-stage").screenshot({ path: path.join(out, "settings-ring-sphere-preview.png") });   // (one disc hovered: its tint, its size and its name under the ball)
  await p.mouse.move(dd[0].x, dd[0].y);
  await p.mouse.down();
  await dragTo(p, { x: dd[2].x, y: dd[2].y }, 8);
  ok(await p.$eval(".rpill.float", (e) => e.classList.contains("only") && Math.abs(e.offsetWidth - e.offsetHeight) < 0.5) && (await p.$$eval(".ring-stage .rpill.disc", (e) => e.length)) === 4, "a disc picked up is a round float; the others stay where they are");
  await p.mouse.up();
  s = await saved(p, (x) => ring(x).pills.filter((q) => q.slot).length === 4 && order(x)[2] === dd[0].label);
  ok(!!s && order(s).join() === [dd[2].label, dd[1].label, dd[0].label, dd[3].label].join(), "dropped on the third disc it swaps with it: " + (s && order(s)));
  await settle(p);
  const gsp = await geom(p);
  await pastEater(p);   // (#still=1: the drop landed at once, so nothing above outlasted the 80 ms in which the page eats a click)
  await p.click(".pane-tabs .seg-b:has-text('Add pill')");
  await down(p, CARD("shorter"));
  await dragTo(p, { x: gsp.cx + 60 * gsp.k, y: gsp.cy }, 6);
  await p.mouse.up();
  s = await saved(p, (x) => ring(x).pills.some((q) => q.label === "Shorter"));
  await settle(p);
  ok(!!s && (await p.$$eval(".ring-stage .rpill.disc", (e) => e.length)) === 5, "a card dropped on the ball adds a pill, now a fifth disc: " + (s && order(s)));
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
