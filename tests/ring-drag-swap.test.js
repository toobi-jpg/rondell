// Dragging a ring pill onto another swaps the two (docs/ring-editor.md "Dragging a pill"), for every pair, in rings of
// several sizes and every formation: the circle (an even and an odd count, the flat ovals of 4 and 7 whose close neighbours a
// pointer once couldn't reach, mixed widths), the sphere, a row and a column. A swap is saved and is one Undo.
// node tests/ring-drag-swap.test.js
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { CLOCKWISE, defaults, opener, saved, mustSave, ring, order, down, settle, pastEater } = require("./lib/ring-drag");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// The Text ring as k pills A, B, …; look: the ring's own look; only: the labels drawn as round icon pills
const ringOf = (k, { look = {}, iconsOnly = false, only = "" } = {}) => {
  const m = JSON.parse(JSON.stringify(defaults)), r = m.rings.find((x) => x.id === "text");
  r.pills = "ABCDEFGHIJ".slice(0, k).split("").map((l, i) => ({ id: "g" + l, label: l, slot: CLOCKWISE[i], icon: "auto", input: "none", hint: "", steps: [{ type: "copy" }], ...(only.includes(l) ? { iconOnly: true } : {}) }));
  r.look = { ...(r.look || {}), ...look };
  if (iconsOnly) r.iconsOnly = true;
  return { settings: m };
};
const labels = (p) => p.evaluate(() => ringOrder(curRing()).map((q) => q.label));
// Puts the ring back in this order (data and picture), as the file would load it
const reset = (p, ls) => p.evaluate((ls) => { const rg = curRing(); ls.forEach((l, k) => { rg.pills.find((q) => q.label === l).slot = CLOCKWISE[k]; }); paintRing(); }, ls);

(async () => {
  const browser = await launch(chromium);
  const errors = [];
  const open = opener(browser, errors);
  const cases = [
    ["circle 4", ringOf(4)], ["circle 7", ringOf(7)], ["circle 8", ringOf(8)], ["circle 10", ringOf(10)],
    ["circle 6, two round", ringOf(6, { only: "BE" })],
    ["sphere 8", ringOf(8, { look: { formation: "sphere" } })],
    ["row 6", ringOf(6, { look: { formation: "row" }, iconsOnly: true })], ["column 5", ringOf(5, { look: { formation: "column" } })],
  ];
  for (const [name, mock] of cases) {
    const p = await open({ mock });
    const start = await labels(p), k = start.length;
    ok(k === mock.settings.rings.find((x) => x.id === "text").pills.length, `${name}: the ring shows its ${k} pills`);
    const missed = [];
    for (let i = 0; i < k; i++) for (let j = 0; j < k; j++) {
      if (i === j) continue;
      // pressed and dropped on the pill's middle (a sphere's disc is hit on its glass, round its middle)
      const a = await p.locator(".ring-stage .rpill").nth(i).boundingBox(), b = await p.locator(".ring-stage .rpill").nth(j).boundingBox();
      await down(p, ".ring-stage .rpill >> nth=" + i, { x: a.width / 2 + 3, y: a.height / 2 });
      await p.mouse.move(b.x + b.width / 2, b.y + b.height / 2, { steps: 8 });
      await p.mouse.up();
      const want = start.slice(); [want[i], want[j]] = [want[j], want[i]];
      const got = await labels(p);
      if (got.join() !== want.join()) missed.push(`${start[i]} onto ${start[j]}: ${got.join("")}`);
      await reset(p, start);
    }
    ok(!missed.length, `${name}: every pill dropped on every other swaps the two: ${missed.join("; ")}`);
    await p.close();
  }

  // A swap is saved, the two pills only trade slots, and Undo puts them back in one step
  const p = await open({ mock: ringOf(6) });
  const b = await p.locator(".ring-stage .rpill").nth(4).boundingBox();
  p.__saves.length = 0;
  await down(p, ".ring-stage .rpill >> nth=1", { x: 40, y: 20 });
  await p.mouse.move(b.x + b.width / 2, b.y + b.height / 2, { steps: 8 });
  await p.mouse.up();
  const s = await saved(p, (x) => order(x)[1] === "E");
  ok(!!s && order(s).join("") === "AECDBF", "B dropped on E: they swap, the rest keep their places, saved: " + (s && order(s)));
  await settle(p);
  await pastEater(p);
  await p.click(".undo-b");
  ok(!!(await mustSave(p, (x) => order(x).join("") === "ABCDEF")), "one Undo puts both back");
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
