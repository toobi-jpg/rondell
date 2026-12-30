// Dragging a pill in the Settings ring editor (pointer events, docs/ring-editor.md "Dragging a pill"), on the ring: what follows the
// pointer is a real glass pill, the others glide apart for it (by the pointer's angle, no flicker on the line between two
// spots), a drop lands it (saved, Undo works), Escape and a drop elsewhere change nothing, a ring pill carried leaves its place
// empty and over another swaps with it (every pair: ring-drag-swap.test.js). The other ring-drag-*.test.js files test the rest.
// node tests/ring-drag-ring.test.js [out dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { LOOK, opener, saved, flushed, ring, order, geom, polar, spots, near, down, dragTo, CARD, gone, settle, hold, tick, land, stepTo } = require("./lib/ring-drag");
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
  // the ring's N+1 layout with a gap at j: where the N others sit
  const gapAt = (count, j) => { const pos = ringLayout(Array(count + 1).fill(150), LOOK); return pos.filter((_, i) => i !== j); };

  // 1. Picking a card up: after a few px (not on a plain click), a real pill follows; the card dims; the browser's drag never starts
  const p = await open({ live: true, clock: true });
  const g0 = await geom(p);
  const base = await spots(p), baseOrder = (await p.$$eval(".ring-stage .rpill", (e) => e.map((x) => x.getAttribute("aria-label").split(",")[0])));
  ok(base.length === 4, "the Text ring has 4 pills: " + baseOrder);
  await down(p, CARD("shorter"));
  await p.mouse.move((await p.locator(CARD("shorter")).boundingBox()).x + 22, (await p.locator(CARD("shorter")).boundingBox()).y + 12);
  ok(!(await p.$(".rpill.float")), "a movement under the threshold picks nothing up");
  let to = polar(g0, 8);
  await dragTo(p, { x: g0.cx + 200, y: g0.cy }, 4);
  await dragTo(p, to);
  await settle(p);   // (the float settles on the pointer, the others make room)
  const fl = await p.$eval(".rpill.float", (e) => { const c = getComputedStyle(e), b = e.getBoundingClientRect(), pc = getComputedStyle(document.querySelector(".ring-stage .rpill")); return { cls: e.className, inStage: !!e.closest(".ring-stage"), parent: e.parentElement.tagName, text: e.textContent, backdrop: c.backdropFilter, ringBackdrop: pc.backdropFilter,
    radius: c.borderRadius, pos: c.position, tr: c.transform, w: b.width, h: b.height, cx: b.left + b.width / 2, cy: b.top + b.height / 2, hidden: e.getAttribute("aria-hidden"), pc: c.getPropertyValue("--pc"), shadow: c.boxShadow }; });
  ok(/\brpill\b/.test(fl.cls) && !fl.inStage && fl.parent === "BODY" && fl.text === "Shorter" && fl.pos === "fixed" && fl.hidden === "true", "a .rpill-styled pill on the body follows (not a browser drag image): " + JSON.stringify(fl));
  ok(fl.backdrop !== "none" && fl.backdrop === fl.ringBackdrop && fl.radius !== "0px" && fl.pc.trim().startsWith("#"), "it wears the ring's glass and the pill's colour: " + fl.backdrop + " " + fl.pc);
  ok(Math.abs(fl.w - 150 * g0.k * 1.04) < 1.5 && Math.abs(fl.h - 40 * g0.k * 1.04) < 1 && Math.abs(fl.cx - to.x) < 1.5 && Math.abs(fl.cy - to.y) < 1.5, "lifted to 1.04 and centred on the pointer: " + [fl.w, fl.h, fl.cx - to.x, fl.cy - to.y]);
  ok(/rgba?\(0, 0, 0/.test(fl.shadow), "a shadow of its own: " + fl.shadow);
  ok((await p.$eval(CARD("shorter"), (e) => getComputedStyle(e).opacity)) < 0.6 && (await p.evaluate(() => window.__dragstarts)) === 0, "the picked card dims and no browser drag started");
  ok(await p.$eval("html", (e) => e.classList.contains("rdrag")), "the page shows the grabbing cursor while it drags");

  // 2. Over the ring: the others glide apart to the N+1 layout with a gap where it'd land (insert by the pointer's angle)
  let now = await spots(p);
  ok(near(now, gapAt(4, 0)), "hovering the top: the 4 others sit in the 5-pill layout, the gap at the top: " + JSON.stringify(now));
  ok(!near(now, base, 6), "and they did move apart");
  const five = ringLayout(Array(5).fill(150), LOOK).map((q) => (Math.atan2(q.x, -q.y) * 180 / Math.PI + 360) % 360);
  const mid = (five[0] + five[1]) / 2;   // the line between spot 0 and 1
  // (130 px out: on the ring, round its round middle)
  await dragTo(p, polar(g0, mid + 4, 130));
  await settle(p);   // (a gap that moved would glide the others there and settle: they'd fail the check)
  ok(near(await spots(p), gapAt(4, 0)), "just past the line it stays put (hysteresis): no flicker");
  // (the page's clock paused while all is still: the pointer crosses in 3 moves, a frame each, and the others are looked at 30 ms
  // on, however busy the PC is)
  await hold(p);
  await stepTo(p, polar(g0, mid + 4, 130), polar(g0, mid + 24, 130), 3);
  await p.clock.runFor(30);
  const flight = await spots(p), wantNow = gapAt(4, 1);
  const wasAt = gapAt(4, 0), dist = (q, r) => Math.hypot(q.x - r.x, q.y - r.y);
  ok(flight.every((q, i) => dist(q, wasAt[i]) < 0.5 * dist(wasAt[i], wantNow[i]) + 2 && dist(q, wantNow[i]) > 0.5 * dist(wasAt[i], wantNow[i])) && flight.some((q, i) => dist(q, wasAt[i]) > 0.05), "and past it the gap moves to spot 1; the pills ease off their places, they don't jump");
  await p.clock.resume();
  await settle(p);
  ok(near(await spots(p), wantNow), "settled in the new layout: " + JSON.stringify(await spots(p)));
  await p.screenshot({ path: path.join(out, "ring-drag-hover.png") });

  // 3. Dropping on the ring: it glides into the gap and is the real pill (no double, no flash); saved; Undo takes it back
  p.__saves.length = 0;
  await hold(p);   // (paused while still: the flight is looked at 40 ms in, and its landing is stepped a frame at a time)
  await dragTo(p, polar(g0, mid + 14, 130), 1);
  await tick(p);
  await p.mouse.up();
  await p.clock.runFor(40);
  ok(await p.isVisible(".rpill.float"), "after the drop the float flies to its place first");
  let s = await saved(p, (x) => ring(x).pills.some((q) => q.label === "Shorter"));
  ok(!!s && order(s)[1] === "Shorter" && order(s).length === 5, "dropped at spot 1: it is second in the ring, saved: " + (s && order(s)));
  await land(p);   // (it lands 200 ms after the drop)
  await tick(p, 2);
  ok(!(await p.$(".rpill.float")) && (await p.$$(".ring-stage .rpill:has-text('Shorter')")).length === 1 && !(await p.$(".ring-stage .rpill.out")), "the float is gone and the pill is on the ring once");
  ok(await p.$eval(".ring-stage .rpill[aria-label^='Shorter']", (e) => !e.classList.contains("new") && !e.classList.contains("enter") && e.getAnimations().length === 0), "it didn't pop in again: no entrance animation");
  ok(near(await spots(p), ringLayout(Array(5).fill(150), LOOK), 1.5), "the ring is the 5-pill layout, the others didn't move at the hand-over");
  ok((await p.$eval(CARD("shorter"), (e) => getComputedStyle(e).opacity)) === "1" && !(await p.$("html.rdrag")), "the card is back to normal");
  await p.clock.resume();
  await p.click(".undo-b");
  s = await saved(p, (x) => !ring(x).pills.some((q) => q.label === "Shorter"));
  await gone(p, ".ring-stage .rpill.out");   // (the pill Undo took back shrinks out first)
  ok(!!s && (await p.$$(".ring-stage .rpill")).length === 4, "Undo takes the dropped pill back");
  await p.mouse.move(0, 0);
  await settle(p);

  // 4. Escape cancels: the float goes back into its card, the others return, nothing is saved, and letting go after is no click
  p.__saves.length = 0;
  await down(p, CARD("shorter"));
  await dragTo(p, polar(g0, 200));
  await settle(p);
  ok(!near(await spots(p), base, 6), "(over the ring, the others have made room)");
  await p.keyboard.press("Escape");
  await settle(p);   // (the float flies home, the others glide back)
  ok(!(await p.$(".rpill.float")) && near(await spots(p), base, 1) && (await p.$$(".ring-stage .rpill")).length === 4, "Escape: the float is gone, the others are back in the 4-pill layout");
  await p.mouse.up();
  await settle(p);
  await flushed(p);   // (a click on the card would have added a pill: its save is in now)
  ok((await p.$$(".ring-stage .rpill")).length === 4 && !p.__saves.length, "and letting go afterwards adds nothing (it isn't a click on the card)");
  ok(!(await p.$("html.rdrag")), "the cursor is back");

  // 5. A ring pill: it leaves its place empty while it's carried (the ring stays as it is), moves with the others making room
  // for it, and Escape or a drop outside puts it back
  const pillSel = ".ring-stage .rpill[aria-label^='" + baseOrder[1] + ",']";
  await down(p, pillSel, { x: 100, y: 12 });
  await dragTo(p, { x: g0.cx + 330, y: g0.cy - 60 });   // over the pane, not the stage
  await settle(p);   // (the others would glide if they made room: they'd fail the check)
  ok(await p.$eval(".ring-stage .rpill.dragging", (e) => getComputedStyle(e).opacity === "0") && near(await spots(p), base.filter((_, i) => i !== 1), 1.5), "a ring pill carried off leaves its place empty; the rest hold their places");
  const fl2 = await p.$eval(".rpill.float", (e) => { const b = e.getBoundingClientRect(); return { t: e.textContent, w: b.width }; });
  ok(fl2.t === baseOrder[1] && Math.abs(fl2.w - 150 * g0.k * 1.04) < 1.5, "the float is that pill: " + JSON.stringify(fl2));
  await dragTo(p, { x: g0.cx + base[3].x * g0.k, y: g0.cy + base[3].y * g0.k });   // (onto the fourth)
  await settle(p);
  ok(near(await spots(p), [base[0], base[2], base[1]], 1.5), "carried over the pill at spot 3 of 4: that one glides to the carried pill's place, the other 2 stay (a swap)");
  p.__saves.length = 0;
  await dragTo(p, { x: g0.cx + 330, y: g0.cy - 60 });
  await p.mouse.up();
  await settle(p);   // (it flies home and the others glide back)
  await flushed(p);
  ok(!(await p.$(".rpill.float")) && near(await spots(p), base, 1) && !(await p.$(".rpill.dragging")) && !p.__saves.length, "dropped outside the ring: it flies home, nothing changes, nothing is saved");
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
