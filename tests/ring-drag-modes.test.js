// Dragging a pill in the Settings ring editor (docs/ring-editor.md "Dragging a pill"), other ways round: a full ring refuses a new pill
// (shake, toast, nothing makes room) but still reorders, Alt+arrows move a pill one place and say so, reduced motion glides sooner
// and lands with no overshoot (with motion on the drop settles with a short spring), and an icons-only ring's float is a round icon pill.
// node tests/ring-drag-modes.test.js [out dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { until } = require("./lib/wait");
const { LOOK, CLOCKWISE, defaults, opener, saved, flushed, ring, order, geom, polar, spots, near, frames, down, dragTo, CARD, toast, settle, hold, tick, stepTo } = require("./lib/ring-drag");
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
  let p, s;

  // 8. A full ring refuses a new pill (shake, toast, nothing makes room); a pill within it still swaps
  const full = JSON.parse(JSON.stringify(defaults));
  full.rings.find((r) => r.id === "text").pills = "ABCDEFGHIJ".split("").map((l, i) => ({ id: "g" + l, label: l, slot: CLOCKWISE[i], icon: "auto", input: "none", hint: "", steps: [{ type: "copy" }] }));
  p = await open({ mock: { settings: full }, live: true });
  const g1 = await geom(p), ten = await spots(p);
  ok(ten.length === 10, "a ring of 10");
  await p.evaluate(() => { window.__shook = 0; new MutationObserver(() => { if (document.querySelector(".ring-fit.shake")) window.__shook++; }).observe(document.body, { subtree: true, attributes: true, attributeFilter: ["class"] }); });
  await down(p, CARD("shorter"));
  await dragTo(p, polar(g1, 10));
  await settle(p);   // (the shake ends; pills that made room would glide and fail the check)
  ok((await p.evaluate(() => window.__shook)) === 1 && near(await spots(p), ten, 1), "a card over a full ring: the ring shakes once and nothing makes room");
  p.__saves.length = 0;
  await p.mouse.up();
  await settle(p);   // (the float flies home)
  await flushed(p);
  ok(await toast(p, "The ring is full") && (await p.$$(".ring-stage .rpill")).length === 10 && !(await p.$(".rpill.float")) && !p.__saves.length, "dropped: the toast says a Ring pill holds more, nothing is added");
  await down(p, ".ring-stage .rpill[aria-label^='A,']", { x: 100, y: 12 });
  const tenGap = ringLayout(Array(10).fill(150), LOOK);
  await dragTo(p, { x: g1.cx + tenGap[6].x * g1.k, y: g1.cy + tenGap[6].y * g1.k });   // (onto G, the seventh)
  await settle(p);
  const swapped = tenGap.map((q, i) => (i === 6 ? tenGap[0] : q)).filter((_, i) => i !== 0);
  ok(near(await spots(p), swapped, 1.5), "within a full ring a pill still swaps: over spot 6, that pill glides to its place, the rest stay");
  await p.mouse.up();
  s = await saved(p, (x) => order(x)[0] !== "A");
  ok(!!s && order(s).join("") === "GBCDEFAHIJ" && order(s).length === 10, "and lands there: A and G trade places, still 10: " + (s && order(s)));
  await p.close();

  // 9. Keyboard: Alt+arrows move the focused ring pill one place and say so
  p = await open();
  const lbl = (await p.$$eval(".ring-stage .rpill", (e) => e.map((x) => x.getAttribute("aria-label").split(",")[0])));
  await p.focus(".ring-stage .rpill >> nth=0");
  await p.keyboard.press("Alt+ArrowRight");
  s = await saved(p, (x) => order(x)[1] === lbl[0]);
  ok(!!s && order(s).join() === [lbl[1], lbl[0], lbl[2], lbl[3]].join(), "Alt+Right moves the pill one place on: " + (s && order(s)));
  ok((await p.evaluate(() => document.activeElement.getAttribute("aria-label"))).startsWith(lbl[0] + ", 2 of 4") && await p.getAttribute("#live", "aria-live") === "polite", "focus stays on the pill, in an aria-live region");
  await until(p, (t) => document.querySelector("#live").textContent === t, `${lbl[0]}, 2 of 4`, { what: "the live region's words (written 30 ms on)" });
  ok((await p.textContent("#live")) === `${lbl[0]}, 2 of 4`, "and it says where it is: " + (await p.textContent("#live")));
  await p.keyboard.press("Alt+ArrowDown");
  s = await saved(p, (x) => order(x)[2] === lbl[0]);
  ok(!!s, "Alt+Down moves it on too");
  await p.keyboard.press("Alt+ArrowUp");
  await p.keyboard.press("Alt+ArrowLeft");
  await p.keyboard.press("Alt+ArrowLeft");
  s = await saved(p, (x) => order(x)[0] === lbl[0]);
  ok(!!s && order(s).join() === [lbl[0], lbl[1], lbl[2], lbl[3]].join(), "Alt+Up and Alt+Left move it back, and not past the start: " + (s && order(s)));
  ok(await p.$eval(CARD("shorter"), (e) => !e.draggable), "cards stay Enter = add at the end (their click)");
  await p.close();

  // 10. Reduced motion still glides (where a pill goes is what the move tells), sooner than with motion on, and the drop
  // settles into its spot without overshooting; with motion on it overshoots a touch (the settle spring). The page's clock is
  // paused while all is still, so the pointer's 3 moves and every frame after them are frames of their own however busy the PC is.
  const arrive = async (reduced) => {
    const q = await open({ live: !reduced, reduced, clock: true });
    const g = await geom(q);
    await hold(q);
    const at = await down(q, CARD("shorter"));
    await stepTo(q, at, polar(g, 10), 3);
    let k = 0;
    for (; k < 90 && !near(await spots(q), gapAt(4, 0), 0.6); k++) await tick(q);
    const fl = await q.$eval(".rpill.float", (e, kk) => Math.abs(e.getBoundingClientRect().width - 150 * kk * 1.04) < 1.5, g.k);
    // the drop, nearer the centre (the same spot), so it has a way to fly: the float's centre every frame until it hands
    // over, then where the real pill stands
    await q.mouse.move(polar(g, 10, 30).x, polar(g, 10, 30).y);
    await tick(q, 2);
    q.__saves.length = 0;
    await q.mouse.up();
    const path = [];
    for (let i = 0; i < 70 && (await q.$(".rpill.float")); i++) { path.push(await q.$eval(".rpill.float", (e) => { const b = e.getBoundingClientRect(); return [b.left + b.width / 2, b.top + b.height / 2]; })); await tick(q); }
    await tick(q, 2);
    const end = await q.$eval(".ring-stage .rpill[aria-label^='Shorter']", (e) => { const b = e.getBoundingClientRect(); return [b.left + b.width / 2, b.top + b.height / 2]; });
    // (overshoot: past the spot, the float comes back to it, so its distance from the spot grows again somewhere)
    const dist = path.map((c) => Math.hypot(c[0] - end[0], c[1] - end[1])), back = Math.max(0, ...dist.slice(1).map((v, i) => v - dist[i]));
    await q.clock.resume();
    const sv = await saved(q, (x) => ring(x).pills.some((r) => r.label === "Shorter"));
    await q.close();
    return { k, fl, frames: path.length, back, start: dist[0], last: dist.at(-1), sv };
  };
  const calmR = await arrive(true), liveR = await arrive(false);
  ok(calmR.k >= 3 && liveR.k > calmR.k, "reduced motion glides too, sooner than with motion on (frames till in place): " + [calmR.k, liveR.k]);
  ok(calmR.fl, "the float is on the pointer, a pill already");
  ok(calmR.frames >= 3 && calmR.back < 0.5 && calmR.last < 1, "reduced motion: the drop flies into its spot and never overshoots: " + JSON.stringify(calmR));
  ok(liveR.frames >= 3 && liveR.back > 0.3 && liveR.last < 1, "with motion on it settles with a short spring (a touch past, then back): " + JSON.stringify(liveR));
  ok(!!calmR.sv && order(calmR.sv)[0] === "Shorter" && !!liveR.sv && order(liveR.sv)[0] === "Shorter", "and both are saved there");

  // 11. An icons-only ring: the float is a round icon pill
  p = await open();
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.click(".insp .switch-row:has-text('Icons only') .switch");
  await p.click(".pane-tabs .seg-b:has-text('Add pill')");
  const g5 = await geom(p);
  await down(p, CARD("formal"));
  await dragTo(p, polar(g5, 10, 70));
  await frames(p, 2);
  ok(await p.$eval(".rpill.float", (e, k) => e.classList.contains("only") && e.offsetWidth === 46 && e.offsetHeight === 46 && e.getBoundingClientRect().width > 46 * k * 0.95, g5.k), "an icons-only ring: the float is a round icon pill");
  await p.keyboard.press("Escape");
  await p.mouse.up();
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
