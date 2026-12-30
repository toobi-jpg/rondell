// Dragging a pill in the Settings ring editor (docs/ring-editor.md "Dragging a pill"), the quick tap: the slot under the ring lights up
// and a ring pill or a card dropped there is the quick tap, the tap drags back into the ring like a card or flies home; a plain
// click still clicks. And the picture of a drag: a card picked up, the others apart for it, over the tap slot, dropped.
// node tests/ring-drag-tap.test.js [out dir] 
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { until } = require("./lib/wait");
const { LOOK, opener, saved, mustSave, pastEater, flushed, ring, order, centre, geom, polar, spots, near, down, dragTo, CARD, settle } = require("./lib/ring-drag");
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

  let p = await open({ live: true });
  const g0 = await geom(p);
  const base = await spots(p), baseOrder = (await p.$$eval(".ring-stage .rpill", (e) => e.map((x) => x.getAttribute("aria-label").split(",")[0])));
  const pillSel = ".ring-stage .rpill[aria-label^='" + baseOrder[1] + ",']";
  let s;

  // 6. The tap slot under the ring (the centre is just the ring's): it lights up, a ring pill dropped there is the quick
  // tap and the ring closes the gap
  const slot = async () => centre(await p.locator(".tap-p").boundingBox());
  ok(!(await p.$(".ring-stage .tap-p, .tap-c")) && (await p.$eval(".tap-slot", (e) => !e.closest(".ring-stage"))), "no quick tap in the ring's centre: it has a slot of its own");
  await down(p, pillSel, { x: 100, y: 12 });
  await dragTo(p, { x: g0.cx, y: g0.cy });
  await settle(p);
  const overMid = await spots(p);
  ok(!(await p.$(".tap-p.over")) && [0, 1, 2, 3].some((j) => near(overMid, gapAt(3, j), 1.5)), "over the ring's centre it is just over the ring (a gap at some spot, no tap): " + JSON.stringify(overMid));
  await dragTo(p, centre(await p.locator(".tap-l").boundingBox()));   // (an empty slot takes it on its label too)
  await settle(p);   // (the slot lights up, the others glide back)
  const target = await p.$eval(".tap-p", (e) => { const c = getComputedStyle(e); return { over: e.classList.contains("over"), line: c.borderTopColor, fill: c.backgroundColor }; });
  ok(target.over && target.line === "rgba(255, 255, 255, 0.3)" && target.fill === "rgba(255, 255, 255, 0.1)" && near(await spots(p), base.filter((_, i) => i !== 1), 1.5),
    "over the tap slot the slot is a drop target (--sel with a --line-hi rim, never the accent) and the pills are as before: " + JSON.stringify(target));
  await p.screenshot({ path: path.join(out, "ring-drag-tap.png") });
  await p.mouse.up();
  s = await saved(p, (x) => ring(x).tap !== "ring");
  await settle(p);   // (it flies into the slot, the ring closes the gap)
  ok(!!s && ring(s).pills.find((q) => q.id === ring(s).tap).label === baseOrder[1] && ring(s).pills.find((q) => q.id === ring(s).tap).slot === "" && order(s).length === 3, "dropped on the tap slot: it is the quick tap and out of the ring");
  ok(near(await spots(p), ringLayout(Array(3).fill(150), LOOK), 1.5) && !(await p.$(".rpill.float")), "the ring closed the gap: the 3-pill layout");
  const tapPill = await p.$eval(".tap-p", (e) => ({ set: e.classList.contains("set"), text: e.textContent, w: e.offsetWidth, h: e.offsetHeight, only: e.classList.contains("only"), label: e.getAttribute("aria-label") }));
  ok(tapPill.set && tapPill.text === baseOrder[1] && tapPill.w === 150 && tapPill.h === 40 && !tapPill.only && tapPill.label.startsWith(`Quick tap: ${baseOrder[1]}`), "the slot shows it as a full pill, its label and icon: " + JSON.stringify(tapPill));
  // 6b. The tap pill drags back into the ring like a card: the others make room, the drop puts it there and the ring has no tap
  p.__saves.length = 0;
  await down(p, ".tap-p", { x: 100, y: 12 });
  await dragTo(p, { x: g0.cx + 330, y: g0.cy - 60 });   // (into the ring from its right, as a card comes)
  await dragTo(p, polar(g0, 10));
  await settle(p);
  ok(near(await spots(p), gapAt(3, 0), 1.5) && (await p.$eval(".tap-p", (e) => e.classList.contains("lifted") && getComputedStyle(e).opacity < 0.6)), "the tap over the ring: the 3 others make room at spot 0, the slot dims");
  await p.mouse.up();
  s = await saved(p, (x) => ring(x).tap === "ring");
  await settle(p);   // (it lands in the gap)
  ok(!!s && order(s)[0] === baseOrder[1] && order(s).length === 4 && (await p.isVisible(".tap-p.empty")), "dropped on the ring: it is first in the ring, the ring has no tap pill (the slot is empty)");
  ok(near(await spots(p), ringLayout(Array(4).fill(150), LOOK), 1.5) && !(await p.$(".rpill.float")), "the 4-pill layout again");
  await p.click(".undo-b");
  await mustSave(p, (x) => ring(x).tap !== "ring" && order(x).length === 3);
  await settle(p);
  // dropped back on its own slot or anywhere off the ring: it flies home and nothing changes
  p.__saves.length = 0;
  await down(p, ".tap-p", { x: 100, y: 12 });
  await dragTo(p, { x: g0.cx + 330, y: g0.cy - 60 });
  await p.mouse.up();
  await settle(p);   // (it flies home)
  await flushed(p);
  ok(!(await p.$(".rpill.float")) && !p.__saves.length && (await p.isVisible(".tap-p.set")) && !(await p.$(".tap-p.lifted")), "the tap dropped off the ring: home, nothing saved");
  await p.click(".undo-b");
  await mustSave(p, (x) => ring(x).tap === "ring" && order(x).length === 4);
  await settle(p);
  // a card dropped on the tap slot: a new pill that is the tap, not in the ring
  p.__saves.length = 0;
  await down(p, CARD("formal"));
  await dragTo(p, await slot());
  await p.mouse.up();
  s = await saved(p, (x) => ring(x).pills.some((q) => q.label === "Formal"));
  ok(!!s && ring(s).tap === ring(s).pills.find((q) => q.label === "Formal").id && ring(s).pills.find((q) => q.label === "Formal").slot === "" && order(s).length === 4, "a card dropped on the tap slot: a pill that is the quick tap, off the ring");
  await pastEater(p);   // (no click counts right after a drop: the Undo comes once the page has stopped eating them)
  await p.click(".undo-b");
  await mustSave(p, (x) => !ring(x).pills.some((q) => q.label === "Formal"));
  await settle(p);

  // 7. A plain click still clicks (a card adds, a pill opens)
  await p.click(CARD("shorter"), { position: { x: 20, y: 10 } });
  s = await saved(p, (x) => ring(x).pills.some((q) => q.label === "Shorter"));
  ok(!!s && order(s).at(-1) === "Shorter", "a click on a card still adds its pill at the end");
  await p.click(".ring-stage .rpill:has-text('Shorter')");
  await p.waitForSelector("#pillName");
  ok(await p.isVisible(".ed-back") && !(await p.$(".rpill.float")), "a click on a ring pill still opens it");
  await p.click(".ed-back");
  await p.close();

  // 12b. The picture: picking a card up, hovering between two pills (the others apart), over the tap slot, dropped
  const five = ringLayout(Array(5).fill(150), LOOK).map((q) => (Math.atan2(q.x, -q.y) * 180 / Math.PI + 360) % 360);
  p = await open({ live: true });
  await p.setViewportSize({ width: 1360, height: 900 });
  await settle(p);   // (the page lays out at its new size)
  const gs = await geom(p), shots = [];
  const stageBox = await p.locator(".ring-stage").boundingBox(), paneBox = await p.locator(".insp").boundingBox();
  const tapBox = await p.locator(".tap-p").boundingBox();
  const clip = { x: stageBox.x - 24, y: stageBox.y - 28, width: paneBox.x + paneBox.width - stageBox.x + 24, height: tapBox.y + tapBox.height + 16 - (stageBox.y - 28) };
  const snap = async () => { shots.push((await p.screenshot({ clip })).toString("base64")); };
  await down(p, CARD("shorter"));
  await dragTo(p, { x: paneBox.x - 30, y: gs.cy + 10 }, 8);
  await settle(p);
  await snap();
  await dragTo(p, polar(gs, five[1], 133));
  await settle(p);
  await snap();
  await dragTo(p, centre(tapBox));
  await settle(p);
  await until(p, () => parseFloat(document.querySelector(".rpill.float").style.opacity) <= .501, null, { what: "the float to turn glassy over the slot" });
  await snap();
  await dragTo(p, polar(gs, five[1], 133));
  await settle(p);
  await p.mouse.up();
  await settle(p);   // (it lands)
  await p.mouse.move(paneBox.x + 200, paneBox.y + 700);
  await settle(p);
  await snap();
  const strip = await browser.newPage({ viewport: { width: clip.width * 2 + 30, height: clip.height * 2 + 30 } });
  await strip.setContent(`<body style="margin:0;background:#0d0d0c;display:grid;grid-template-columns:1fr 1fr;gap:10px;padding:10px">${shots.map((s) => `<img style="width:100%;display:block;border-radius:14px" src="data:image/png;base64,${s}">`).join("")}</body>`);
  await strip.screenshot({ path: path.join(out, "settings-ring-drag.png") });
  await strip.close();
  ok(shots.length === 4 && !(await p.$(".rpill.float")), "the frame strip is rendered");
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
