// How many pills a ring holds, by its formation (base.js RING_CAPS, pure.rs; tests/fixtures/ring-caps.json pins both):
// circle, row, column and sphere 10, a hexagon 36, a square 48. The slot names, the grids' third ring of cells
// (rings.js gridCell), pure.rs's rows past 10 (ring-layout.txt), the count and refusal on the Rings page, the Layout
// cards a ring outgrew (disabled, with why) and loading a file past its cap. node tests/ring-caps.test.js [out dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const { settled, poll } = require("./lib/wait");
const { stock, editTab } = settingsPage;
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// 1. The fixture and base.js agree: 48 slot names (the 10 of old, then "11" … "48") and the caps
const FIX = JSON.parse(fs.readFileSync(path.join(root, "tests", "fixtures", "ring-caps.json"), "utf8"));
const js = require("./lib/settings-source")();
const base = js.slice(js.indexOf("const CLOCKWISE"), js.indexOf("/* The data a pill passes"));
const { CLOCKWISE, RING_CAPS, RING_MAX, formCap } = new Function(base + "; return { CLOCKWISE, RING_CAPS, RING_MAX, formCap };")();
ok(JSON.stringify(CLOCKWISE) === JSON.stringify(FIX.slots) && CLOCKWISE.length === 48 && CLOCKWISE[9] === "tenth" && CLOCKWISE[10] === "11",
  "base.js CLOCKWISE is the fixture's 48 slots: " + CLOCKWISE.join());
ok(JSON.stringify(RING_CAPS) === JSON.stringify(FIX.caps) && RING_MAX === 10 && formCap("hexagon") === 36 && formCap("square") === 48 && formCap("circle") === 10 && formCap("nope") === 10,
  "base.js RING_CAPS is the fixture's caps, 10 for any other: " + JSON.stringify(RING_CAPS));

// 2. The grids: the first 18 / 24 cells are fixed (saved rings keep their places); a third ring of 18 / 24 cells, one step further out
const { ringLayout, gridCell } = new Function(base + js.slice(js.indexOf("const iconD"), js.indexOf("/* The stage fits")) + js.slice(js.indexOf("const TAP_R"), js.indexOf("function $$(")) + "; return { ringLayout, gridCell };")();
const OLD_SQUARE = [[0, -1], [1, -1], [1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0], [-1, -1],
  [0, -2], [1, -2], [2, -2], [2, -1], [2, 0], [2, 1], [2, 2], [1, 2], [0, 2], [-1, 2], [-2, 2], [-2, 1], [-2, 0], [-2, -1], [-2, -2], [-1, -2]];
const oldHex = (i) => { const [k, d, step] = i < 6 ? [i, 1, 60] : [i - 6, i % 2 === 0 ? 2 : Math.sqrt(3), 30], a = (k * step - 90) * Math.PI / 180; return [d * Math.cos(a), d * Math.sin(a)]; };
const same = (a, b) => Math.abs(a[0] - b[0]) < 1e-9 && Math.abs(a[1] - b[1]) < 1e-9;
ok(OLD_SQUARE.every((c, i) => same(gridCell("square", i), c)) && Array.from({ length: 18 }, (_, i) => i).every((i) => same(gridCell("hexagon", i), oldHex(i))),
  "gridCell gives the first 24 square and 18 hexagon cells");
const sq = Array.from({ length: 48 }, (_, i) => gridCell("square", i)), cheb = sq.map(([x, y]) => Math.max(Math.abs(x), Math.abs(y)));
ok(new Set(sq.map(String)).size === 48 && cheb.slice(24).every((r) => r === 3) && sq[24].join() === "0,-3" && sq[25].join() === "1,-3" && sq[47].join() === "-1,-3",
  "a square's third ring: 24 cells 3 out, from the top middle clockwise: " + JSON.stringify(sq.slice(24)));
const hx = Array.from({ length: 36 }, (_, i) => gridCell("hexagon", i));
ok(same(hx[18], [0, -3]) && hx.slice(18).every((c, j) => (j % 3 ? Math.hypot(...c) < 3 - 1e-6 : Math.abs(Math.hypot(...c) - 3) < 1e-9))
  && hx.every((c, i) => hx.every((d, j) => i === j || Math.hypot(c[0] - d[0], c[1] - d[1]) > 1 - 1e-9)),
  "a honeycomb's third ring: corners 3 out from the top, two cells between each, none closer than a step");
// past 10 a grid stays a grid whatever the widths (only a grid holds them); up to 10 a label pill makes it the circle
const L = { formation: "hexagon", w: 150, h: 40, gap: 12, distance: 0 };
const mixed = ringLayout([150, ...Array(11).fill(46)], L);
ok(same([mixed[0].x, mixed[0].y], [0, -162]) && same([mixed[6].x, mixed[6].y], [0, -324]) && Math.abs(ringLayout([150, ...Array(9).fill(46)], L)[0].y) !== 162,
  "12 pills with a label pill: a honeycomb (step = the widest + gap); 10 with one: the circle");
// pure.rs's rows past 10 pills (the Rust twin writes them): ringLayout lays them out the same
const rows = fs.readFileSync(path.join(root, "tests", "fixtures", "ring-layout.txt"), "utf8").split(/\r?\n/).filter((l) => l.trim()).map((l) => l.split(" | "))
  .filter(([, ws]) => ws.split(",").length > 10);
const bad = rows.filter(([look, ws, want]) => {
  const [formation, w, h, gap, distance, middle] = look.split(" "), pts = want.split(" ").map((xy) => xy.split(",").map(Number));
  const got = ringLayout(ws.split(",").map(Number), { formation, w: +w, h: +h, gap: +gap, distance: +distance, middle });
  return got.length !== pts.length || got.some((q, i) => Math.abs(q.x - pts[i][0]) > 0.06 || Math.abs(q.y - pts[i][1]) > 0.06);
});
ok(!bad.length, "pure.rs's rows past 10 pills match ringLayout: " + bad.map((r) => r.slice(0, 2).join(" | ")).join("; "));
ok(rows.length > 0, "ring-layout.txt has rows past 10 pills");

// The Text ring as a formation with k pills (icons spread over the library, so the grid reads), plain otherwise
const lib = {};
new Function("window", fs.readFileSync(path.join(root, "settings", "icons.js"), "utf8"))(lib);
const NAMES = Object.keys(lib.ICONS);
const pill = (i, slot = CLOCKWISE[i]) => ({ id: "c" + i, label: "Pill " + (i + 1), slot, icon: NAMES[(i * 97) % NAMES.length], input: "none", hint: "", steps: [{ type: "copy" }] });
const withRing = (formation, k, slots) => {
  const s = stock(), r = s.rings.find((x) => x.id === "text");
  r.pills = Array.from({ length: k }, (_, i) => pill(i, slots ? slots[i] : undefined));
  r.tap = "ring"; r.look = { ...s.ringLook, formation };
  delete r.pick; delete r.sound; delete r.iconsOnly;
  return { settings: s };
};

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const { open, saved, allSaved, addCard, shotWin } = settingsPage(browser, errors, out);
  const count = (p) => p.textContent(".ring-fit .ring-count");
  const label = (p) => p.getAttribute(".ring-stage", "aria-label");
  const ringN = (s) => s.rings.find((r) => r.id === "text").pills.filter((x) => x.slot).length;
  // every pill inside the canvas (no overflow), at the window's size and a small one
  const fits = (p) => p.evaluate(() => {
    const c = document.querySelector(".canvas").getBoundingClientRect(), f = document.querySelector(".ring-fit").getBoundingClientRect();
    const ps = [...document.querySelectorAll(".ring-stage .rpill")].map((e) => e.getBoundingClientRect());
    const k = +(/scale\(([\d.]+)\)/.exec(document.querySelector(".ring-stage").style.transform) || [])[1];
    return { k, all: ps.length, out: ps.filter((r) => r.left < Math.max(c.left, f.left) - 0.5 || r.right > Math.min(c.right, f.right) + 0.5 || r.top < f.top - 0.5 || r.bottom > f.bottom + 0.5).length };
  });
  const fitBoth = async (p, what) => {
    for (const [w, h] of [[1360, 900], [960, 620]]) {
      await p.setViewportSize({ width: w, height: h });
      await settled(p, ".ring-fit");
      const f = await fits(p);
      ok(!f.out && f.k >= 0.45, `${what} at ${w} x ${h}: every pill inside the ring's area (scale ${f.k}): ` + JSON.stringify(f));
    }
    await p.setViewportSize({ width: 1160, height: 760 });
    await settled(p);
  };

  // 3. A hexagon takes a 36th pill and refuses a 37th; the count reads 36/36
  for (const [formation, cap, png] of [["hexagon", 36, "ring-cap-hexagon-36.png"], ["square", 48, "ring-cap-square-48.png"]]) {
    const p = await open(withRing(formation, cap - 1));
    await p.click(".nav-rings .nav-ring:has-text('Text')");
    await settled(p);
    ok((await count(p)) === `${cap - 1}/${cap}` && (await p.$$(".ring-stage .rpill")).length === cap - 1, `a ${formation} of ${cap - 1}: the count reads ${cap - 1}/${cap}`);
    await addCard(p, ".scard[data-k='shorter'] .sc-main");
    const s = await saved(p, (x) => ringN(x) === cap);
    ok(!!s && s.rings.find((r) => r.id === "text").pills.some((x) => x.slot === String(cap)) && (await count(p)) === `${cap}/${cap}` && (await label(p)) === `Ring with ${cap} of ${cap} pills`,
      `the ${cap}th goes in (slot "${cap}"), the count ${cap}/${cap}, the stage says so`);
    p.__saves.length = 0;
    await addCard(p, ".scard[data-k='formal'] .sc-main");
    ok(await p.isVisible(".modal-head h2:text-is('The ring is full')") && (await p.textContent(".modal-body")).includes(`has ${cap} pills`) && (await p.$$(".ring-stage .rpill")).length === cap,
      `a ${cap + 1}th is refused: the library offered, the text says ${cap}`);
    await p.click(".modal-foot .btn:has-text('Cancel')");
    await allSaved(p);
    ok(!p.__saves.some((x) => ringN(x) > cap), "and nothing is saved");
    await fitBoth(p, `a ${formation} of ${cap}`);
    await shotWin(p, png);
    await p.close();
  }
  // A grid past 10 with a pill without an icon (it keeps its label, so every cell is that wide): the stage holds it
  {
    const r = withRing("hexagon", 12);
    r.settings.rings.find((x) => x.id === "text").pills[2].icon = "";
    const p = await open(r);
    await p.click(".nav-rings .nav-ring:has-text('Text')");
    await settled(p);
    ok((await p.$$(".ring-stage .rpill:not(.only)")).length === 1, "a hexagon of 12 with one label pill");
    await fitBoth(p, "a hexagon of 12 with a label pill");
    await p.close();
  }

  // 4. A circle still holds 10; a file past a formation's cap: the first free places, the rest to the library
  {
    const p = await open(withRing("circle", 12, CLOCKWISE.slice(0, 12)));
    await p.click(".nav-rings .nav-ring:has-text('Text')");
    await settled(p);
    const st = await p.evaluate(() => { const t = S.settings.rings.find((r) => r.id === "text"); return { n: ringOrder(t).length, max: ringMax(t), lib: S.settings.library.pills.map((x) => x.label) }; });
    ok(st.n === 10 && st.max === 10 && st.lib.join() === "Pill 11,Pill 12" && (await count(p)) === "10/10", "a circle file with 12 in the ring: 10 in it, 10/10, the 2 past it in the library: " + JSON.stringify(st));
    await p.close();
  }
  {
    const slots = [...CLOCKWISE.slice(0, 35), "nope"];   // (an unknown one: the first free place, "36")
    const p = await open(withRing("hexagon", 36, slots));
    const st = await p.evaluate(() => { const t = S.settings.rings.find((r) => r.id === "text"); return { n: ringOrder(t).length, last: t.pills[35].slot }; });
    ok(st.n === 36 && st.last === "36", "a hexagon file of 36 loads whole, an unknown slot taking the free 36th: " + JSON.stringify(st));
    await p.close();
  }

  // 4b. Look: Global can't shrink a ring: a look (lookId) is glass only, the formation is the ring's own look.formation
  // (every ring has one: normRing / store.rs normalize fill it from ringLook, a template no page edits)
  ok(!/ringLook\.formation\s*=[^=]/.test(js) && !/settings\.ringLook\s*=[^=]/.test(js.replace("s.ringLook = normRingLook(s.ringLook)", "")), "no Settings code sets the global ringLook's formation");
  {
    const m = withRing("hexagon", 36);
    m.settings.looks = [{ id: "lk1", name: "Glass", theme: m.settings.theme }];
    m.settings.rings.find((r) => r.id === "text").lookId = "lk1";
    m.settings.ringLook.formation = "circle";   // (the template a new ring starts from)
    const p = await open(m);
    await p.click(".nav-rings .nav-ring:has-text('Text')");
    await editTab(p);
    await p.click(".insp .lk-look .dd");
    await p.click(".popup .opt:has-text('Global')");
    await settled(p);
    const s = await saved(p, (x) => !x.rings.find((r) => r.id === "text").lookId);
    const t = s && s.rings.find((r) => r.id === "text");
    ok(!!t && t.look.formation === "hexagon" && ringN(s) === 36 && (await count(p)) === "36/36", "a hexagon of 36 set to Look: Global keeps its 36 and its hexagon (the global template is a circle)");
    await p.close();
  }

  // 5. The Layout cards: with 11 pills Circle, Row, Column and Sphere hold too few: disabled, saying so; the arrows skip
  // them and a click does nothing; every drawing has 10 pills, whatever the ring holds
  {
    const p = await open(withRing("hexagon", 11));
    await p.setViewportSize({ width: 1360, height: 900 });
    await p.click(".nav-rings .nav-ring:has-text('Text')");
    await editTab(p);
    const cards = () => p.$$eval(".insp .lk-forms .mode-card", (l) => l.map((e) => ({ name: e.querySelector("b").textContent, off: e.getAttribute("aria-disabled") === "true", tip: e.title || e.dataset.tip || "", rects: e.querySelectorAll("svg.art rect").length })));
    let c = await cards();
    ok(c.map((x) => `${x.name}:${x.off ? x.tip : "on"}`).join() === "Circle:Holds up to 10 pills,Row:Holds up to 10 pills,Column:Holds up to 10 pills,Hexagon:on,Square:on,Sphere:Holds up to 10 pills",
      "with 11 pills the 10-pill layouts are disabled with why: " + JSON.stringify(c));
    ok(c.map((x) => x.rects).join() === "10,10,10,10,10,10", "every card draws 10 pills, not the ring's 11: " + c.map((x) => x.rects));
    await p.click(".insp .lk-forms .mode-card:has-text('Circle')", { force: true });   // (Playwright won't click aria-disabled otherwise)
    ok((await p.evaluate(() => curRing().look.formation)) === "hexagon", "a click on a disabled card changes nothing");
    await p.focus(".insp .lk-forms .mode-card:has-text('Hexagon')");
    await p.keyboard.press("ArrowRight");
    const a = await p.evaluate(() => curRing().look.formation);
    await p.keyboard.press("ArrowRight");
    const b = await p.evaluate(() => curRing().look.formation);
    ok(a === "square" && b === "hexagon", "the arrows go Hexagon → Square → Hexagon, past the disabled ones: " + a + "," + b);
    // hovered, a disabled card shows its tooltip (the pointer comes from elsewhere: it is still over Circle from the click)
    await p.mouse.move(0, 0);
    await p.hover(".insp .lk-forms .mode-card:has-text('Circle')");
    await p.waitForSelector(".tip.on", { timeout: 3000 });
    ok((await p.textContent(".tip.on")) === "Holds up to 10 pills", "hovered, Circle's tooltip says it holds up to 10");
    await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
    await poll(() => p.evaluate(() => getComputedStyle(document.querySelector(".tip.on")).opacity === "1"), { what: "the tip shown" }).catch(() => {});
    const box = await p.locator(".insp").boundingBox(), forms = await p.locator(".insp .lk-forms").boundingBox();
    await p.screenshot({ path: path.join(out, "ring-cap-layout-picker.png"), clip: { x: box.x, y: box.y, width: box.width, height: forms.y + forms.height + 56 - box.y } });
    await p.mouse.move(0, 0);
    // a square of 37: Hexagon too holds too few
    await p.click(".insp .lk-forms .mode-card:has-text('Square')");
    await p.evaluate(() => { const rg = curRing(); while (ringOrder(rg).length < 37) insertPill(rg, normPill({ label: "x", steps: [{ type: "copy" }] })); touch(); paintRings(); });
    await editTab(p);
    c = await cards();
    ok(c.filter((x) => x.off).map((x) => `${x.name}:${x.tip}`).join() === "Circle:Holds up to 10 pills,Row:Holds up to 10 pills,Column:Holds up to 10 pills,Hexagon:Holds up to 36 pills,Sphere:Holds up to 10 pills" && c.every((x) => x.rects === 10),
      "a square of 37: Hexagon is off too (up to 36); every drawing still 10: " + JSON.stringify(c));
    ok(errors.length === 0, "no page errors: " + errors.join(" | "));
    await p.close();
  }

  await browser.close();
  console.log(`ring-caps: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
