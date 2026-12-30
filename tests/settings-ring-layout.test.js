// Settings on the mock host, the ring's layout: 3 to 10 pills in every formation where pure.rs puts them (an 11th
// refused), the ring order (gaps closing, a dragged pill's new place, the quick tap), the layout cards, and Icons only
// for a whole ring node tests/settings-ring-layout.test.js [out dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { settled } = require("./lib/wait");
const settingsPage = require("./lib/settings-page");
const { pillIn, CLOCKWISE, order, editTab, stock, plainRing } = settingsPage;
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const rust = fs.readFileSync(path.join(root, "src", "core", "rings.rs"), "utf8");
const slint = fs.readFileSync(path.join(root, "ui", "overlay.slint"), "utf8");
const appRs = fs.readFileSync(path.join(root, "src", "app.rs"), "utf8");
const js = require("./lib/settings-source")();

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const { open, saved, allSaved, addCard, dropAt, shotWin } = settingsPage(browser, errors, out);
  const PANE = ".rb.has-pane > .insp";
  let p, s;

  // 13. The ring collapses: at any count its pills sit evenly in ring order, as the real ring lays them out (the spots of
  // pure.rs, tests/fixtures/ring-layout.txt) and at its size where the window has room; an 11th is refused
  const layoutRows = Object.fromEntries(fs.readFileSync(path.join(root, "tests", "fixtures", "ring-layout.txt"), "utf8").split(/\r?\n/).filter((l) => l.trim())
    .map((l) => l.split(" | ")).map(([look, widths, pos]) => [look + " | " + widths, pos.split(" ").map((xy) => xy.split(",").map(Number))]));
  const three = plainRing(stock(), "nothing", ["empty_prev", "empty_next", "empty_ask"]);   // 3 in the ring, and the tap-only Play / Pause
  p = await open({ settings: three });
  await p.setViewportSize({ width: 1360, height: 900 });
  await p.click(".nav-rings .nav-ring:has-text('Nothing selected')");
  const addK = (p, k) => addCard(p, `.scard[data-k='${k}'] .sc-main`);
  const centres = () => p.evaluate(() => {
    const st = document.querySelector(".ring-stage");
    return [...st.querySelectorAll(".rpill")].map((e) => ({ label: e.getAttribute("aria-label"), l: parseFloat(e.style.left), t: parseFloat(e.style.top), w: e.offsetWidth, h: e.offsetHeight,
      x: parseFloat(e.style.left) + e.offsetWidth / 2 - st.offsetWidth / 2, y: parseFloat(e.style.top) + e.offsetHeight / 2 - st.offsetHeight / 2, sw: st.offsetWidth, sh: st.offsetHeight }));
  });
  // the count's place: its space to the canvas's top and right edges, and whether it covers a pill
  const countAt = () => p.evaluate(() => {
    const e = document.querySelector(".ring-fit .ring-count"), b = e.getBoundingClientRect(), c = document.querySelector(".rb-main").getBoundingClientRect();
    const onPill = [...document.querySelectorAll(".ring-stage .rpill")].map((x) => x.getBoundingClientRect()).some((x) => x.left < b.right && b.left < x.right && x.top < b.bottom && b.top < x.bottom);
    return { text: e.textContent, ink: getComputedStyle(e).color, t1: tokenColor("--t1", e), top: b.top - c.top, right: c.right - b.right, onPill };
  });
  const hex = (c) => "#" + c.match(/\d+/g).slice(0, 3).map((v) => (+v).toString(16).padStart(2, "0")).join("");
  for (const [n, ks] of [[3, []], [5, ["shorter", "formal"]], [6, ["friendly"]], [7, ["explain"]], [8, ["summarize"]], [9, ["note"]], [10, ["reply"]]]) {
    for (const k of ks) await addK(p, k);
    // (a row, a hexagon or a square is only for an icons-only ring: Icons only goes on for it, is locked there, and goes off after)
    for (const [formation, name] of [...([5, 8, 10].includes(n) ? [["column", "Column"], ["row", "Row"], ["hexagon", "Hexagon"], ["square", "Square"]] : []), ["circle", "Circle"]]) {
      await editTab(p);
      const icons = ["row", "hexagon", "square"].includes(formation);
      if (icons) await p.click(".insp .switch-row:has-text('Icons only') .switch");
      await p.click(`.lk-forms .mode-card:has-text('${name}')`);
      await settled(p, ".ring-fit");   // the pills at their spots
      const c = await centres(), want = layoutRows[`${formation} 150 40 12 0 | ${Array(n).fill(icons ? 46 : 150).join(",")}`];
      const off = c.filter((b, i) => !want[i] || Math.abs(b.x - want[i][0]) > 0.06 || Math.abs(b.y - want[i][1]) > 0.06);
      ok(c.length === n && !off.length && c.every((b, i) => b.label.includes(`, ${i + 1} of ${n}.`)), `${name}, ${n} pills: pure.rs's spots, in ring order: ` + JSON.stringify(off));
      const overlap = c.flatMap((a, i) => c.slice(i + 1).filter((b) => a.l < b.l + b.w && b.l < a.l + a.w && a.t < b.t + b.h && b.t < a.t + a.h).map((b) => a.label + "/" + b.label));
      ok(!overlap.length && c.every((b) => b.l >= 0 && b.t >= 0 && b.l + b.w <= b.sw && b.t + b.h <= b.sh), `${name}, ${n}: no two pills overlap and they all fit the stage: ` + overlap.join());
      // the capacity count: n/cap (the formation's: 10, a hexagon 36, a square 48), numbers only, faint (--t3), in the canvas's
      // top right corner, covering no pill
      const cnt = await countAt(), cap = { hexagon: 36, square: 48 }[formation] || 10;
      ok(cnt.text === `${n}/${cap}` && hex(cnt.ink) === cnt.t1 && Math.abs(cnt.top - 14) < 1 && Math.abs(cnt.right - 14) < 1 && !cnt.onPill, `${name}, ${n}: the count reads ${n}/${cap} in the canvas's top right, on no pill: ` + JSON.stringify(cnt));
      await p.mouse.move(0, 0);
      await p.evaluate(() => document.querySelector("#toasts").replaceChildren());
      await p.locator(".ring-fit").screenshot({ path: path.join(out, `settings-ring-${n}-${formation}.png`) });
      if (icons) { await p.click(".lk-forms .mode-card:has-text('Circle')"); await p.click(".insp .switch-row:has-text('Icons only') .switch"); }   // (locked on Row, Hexagon and Square)
    }
  }
  const stageK = await p.$eval(".ring-stage", (e) => e.style.transform);
  ok(+(/scale\(([\d.]+)\)/.exec(stageK) || [])[1] <= 1, "the ring is drawn at the real ring's size, not blown up: " + stageK);
  // a small window scales the ring down; the count stays in its corner, on no pill
  await p.setViewportSize({ width: 960, height: 620 });
  await settled(p, ".ring-fit");
  const small = await countAt(), smallK = +(/scale\(([\d.]+)\)/.exec(await p.$eval(".ring-stage", (e) => e.style.transform)) || [])[1];
  ok(smallK < 1 && Math.abs(small.top - 14) < 1 && Math.abs(small.right - 14) < 1 && !small.onPill, `a small window: the ring scaled (${smallK}), the count still in its corner: ` + JSON.stringify(small));
  await p.setViewportSize({ width: 1360, height: 900 });
  await settled(p, ".ring-fit");
  await p.click(".lk-forms .mode-card:has-text('Circle')");
  await settled(p);
  await p.screenshot({ path: path.join(out, "settings-ring-full.png") });
  // An 11th: the ring shakes and offers the library instead (tests/full-ring.test.js); Cancel adds nothing
  p.__saves.length = 0;
  await addK(p, "copy_plain");
  ok(await p.isVisible(".modal-head h2:text-is('The ring is full')") && (await p.$$(".ring-stage .rpill")).length === 10 && await p.$(".ring-fit.shake"), "an 11th is refused: a shake and the library offered");
  await p.click(".modal-foot .btn:has-text('Cancel')");
  await allSaved(p);   // an edit the refused add left pending would be saved now
  ok(!p.__saves.some((x) => pillIn(x, "Plain copy")), "and it isn't saved");
  await p.close();

  // 13b. The order: an older file with gaps between its spots lays out evenly, in clockwise rank order; a ring pill dragged
  // dropped on another swaps with it (the slots re-ranked), onto the tap slot it's the quick tap and leaves the ring
  const gappy = plainRing(stock(), "text", []);   // (on the global look)
  const gText = gappy.rings.find((r) => r.id === "text");
  gText.pills = [["A", "right"], ["B", "left"], ["C", "bottom-right"], ["D", "bottom-left"], ["E", "top-right"]].map(([label, slot]) => ({ id: "g" + label, label, slot, icon: "auto", input: "none", hint: "", steps: [{ type: "copy" }] }));
  p = await open({ settings: gappy }, false, { clock: true });   // (the clock for dropAt)
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  let ring = await centres(), five = layoutRows["circle 150 40 12 0 | 150,150,150,150,150"];
  ok(ring.map((b) => b.label.split(",")[0]).join() === "E,A,C,D,B" && ring.every((b, i) => Math.abs(b.x - five[i][0]) < 0.06 && Math.abs(b.y - five[i][1]) < 0.06), "gaps close: E (top right) is first, at the top; the rest clockwise: " + JSON.stringify(ring.map((b) => [b.label, b.x, b.y])));
  ok(["ringOrder(rg)", "insertPill(rg, pill, index = Infinity)", "movePillTo(rg, id, index)", "makeTapPill(rg, id)"].every((f) => js.includes(`function ${f} {`)), "the order API (the shelf and the pill drag use it) is there");
  await dropAt(p, ".rpill[data-id='gB']", 0.2, -1);
  s = await saved(p, (x) => order(x, "text")[0] === "B");
  ok(!!s && order(s, "text").join() === "B,A,C,D,E" && CLOCKWISE.slice(0, 5).join() === ["B", "A", "C", "D", "E"].map((l) => pillIn(s, l).slot).join(), "B dropped on E at the top: the two swap, the slots re-ranked: " + (s && order(s, "text")));
  await dropAt(p, ".rpill[data-id='gC']", -1, -0.2);
  s = await saved(p, (x) => order(x, "text").join() === "B,A,E,D,C");
  ok(!!s, "C dropped on E at the upper left: they swap");
  await dropAt(p, ".rpill[data-id='gA']", 0, 0, ".tap-p");
  s = await saved(p, (x) => x.rings.find((r) => r.id === "text").tap === "gA");
  ring = await centres();
  ok(!!s && pillIn(s, "A").slot === "" && order(s, "text").join() === "B,E,D,C" && ring.length === 4 && await p.isVisible(".tap-p.set[aria-label^='Quick tap: A']"), "A on the tap slot: the quick tap, out of the ring, which closes the gap");
  await editTab(p);
  ok((await p.$$eval(".insp .lk-forms .mode-card svg.art", (e) => e.map((x) => x.querySelectorAll("rect").length))).join() === "10,10,10,10,10,10", "the layout cards (Circle, Row, Column, Hexagon, Square, Sphere) draw 10 pills, not the ring's 4");
  // Hexagon and Square fill rows: two or more rows of 2+ pills with no cell missing between them (every gap the grid's in-row step)
  const fullRows = await p.$$eval(".insp .lk-forms .mode-card:is(:has-text('Hexagon'), :has-text('Square')) svg.art", (e) => e.map((x) => {
    const rows = {};
    for (const r of x.querySelectorAll("rect")) (rows[(+r.getAttribute("y") + +r.getAttribute("height") / 2).toFixed(1)] ||= []).push(+r.getAttribute("x") + +r.getAttribute("width") / 2);
    const gaps = Object.values(rows).map((xs) => xs.sort((a, b) => a - b).slice(1).map((v, i) => v - xs[i])), step = Math.min(...gaps.flat());
    return gaps.filter((g) => g.length && g.every((d) => Math.abs(d - step) < 0.1)).length;
  }));
  ok(fullRows.length === 2 && fullRows.every((n) => n >= 2), "the Hexagon and Square cards fill two or more rows: " + fullRows);
  // No card has a tick (the teal marks the picked one); Circle to Square draw their 10 centred and as large as the art holds
  // (144 x 88 of its 160 x 100 viewBox): the narrowest and widest pills and gaps, icons only or not
  const look0 = await p.evaluate(() => JSON.stringify([ringPane(curRing()).look, !!curRing().iconsOnly]));
  const off = [];
  for (const look of [{ w: 100, h: 30, gap: 4 }, { w: 220, h: 56, gap: 40 }, { w: 220, h: 30, gap: 4 }, { w: 100, h: 56, gap: 40 }]) for (const only of [false, true]) {
    off.push(...await p.evaluate(([look, only]) => {
      Object.assign(ringPane(curRing()).look, look); curRing().iconsOnly = only; formsPaint();
      return [...document.querySelectorAll(".insp .lk-forms .mode-card")].slice(0, 5).flatMap((c) => {
        const rs = [...c.querySelectorAll("svg.art rect")].map((x) => ["x", "y", "width", "height"].map((k) => +x.getAttribute(k)));
        const l = Math.min(...rs.map((q) => q[0])), t = Math.min(...rs.map((q) => q[1])), r = Math.max(...rs.map((q) => q[0] + q[2])), b = Math.max(...rs.map((q) => q[1] + q[3]));
        const fits = Math.abs((l + r) / 2 - 80) < 0.01 && Math.abs((t + b) / 2 - 50) < 0.01 && Math.abs(Math.max((r - l) / 144, (b - t) / 88) - 1) < 0.001;
        return fits ? [] : [`${c.querySelector("b").textContent} ${JSON.stringify(look)}${only ? ", icons only" : ""}: ${[l, t, r, b].map((v) => v.toFixed(1))}`];
      });
    }, [look, only]));
  }
  await p.evaluate((s) => { const [look, only] = JSON.parse(s), rg = curRing(); Object.assign(ringPane(rg).look, look); if (only) rg.iconsOnly = true; else delete rg.iconsOnly; formsPaint(); }, look0);
  ok(!(await p.$(".insp .lk-forms .tick")) && !off.length, "no tick; Circle to Square drawn centred, as large as the art holds: " + off.join("; "));
  const ghosts = await p.$$eval(".insp .lk-forms .mode-card svg.art", (e) => e.map((x) => [...x.querySelectorAll("circle")].filter((c) => c.getAttribute("stroke-dasharray")).length + "/" + x.querySelectorAll("circle").length));
  ok((await p.$$eval(".insp .lk-forms .mode-card", (e) => e.map((x) => x.querySelector("b").textContent))).join() === "Circle,Row,Column,Hexagon,Square,Sphere" && ghosts.slice(0, 5).join() === "0/0,0/0,0/0,0/0,0/0",
    "six layouts; no circle drawn in them but the sphere's ghost discs (a grid's ten fill its first ring): " + ghosts);
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "settings-ring-circle.png") });
  await p.close();

  // The layout cards: two rows of three, equal widths, 8 px apart, as wide as the pane's content; Icons only under them as
  // far as the pane's sections are from each other. A ring of 2 and a ring of 6 get the same drawings of 10, centred.
  p = await open();
  await p.setViewportSize({ width: 1360, height: 900 });
  await p.click(".nav-rings .nav-ring:has-text('File selected')");
  await editTab(p);
  const lay = await p.$eval(`${PANE} .lk`, (lk) => {
    const r = (e) => e.getBoundingClientRect(), forms = lk.querySelector(".lk-forms"), sw = lk.querySelector(".lk-forms + .switch-row");
    const cards = [...forms.querySelectorAll(".mode-card")].map(r), kids = [...lk.children].filter((k) => !k.hidden).map(r), h4 = (t) => [...lk.querySelectorAll("h4")].find((x) => x.textContent === t).parentElement;
    const rows = [cards.slice(0, 3), cards.slice(3)];
    return { tops: rows.map((row) => row.map((c) => c.top)), ws: cards.map((c) => c.width), gaps: rows.flatMap((row) => row.slice(1).map((c, i) => c.left - row[i].right)), rowGap: cards[3].top - cards[0].bottom,
      ends: rows.flatMap((row) => [row[0].left - r(lk).left, r(lk).right - row.at(-1).right]),
      under: r(sw).top - r(forms).bottom, section: r(h4("Pills")).top - r(h4("Open/close animation")).bottom, kidGaps: kids.slice(1).map((k, i) => +(k.top - kids[i].bottom).toFixed(2)) };
  });
  ok(lay.tops.every((row) => row.every((t) => Math.abs(t - row[0]) < 0.5)) && lay.ws.length === 6 && lay.ws.every((w) => Math.abs(w - lay.ws[0]) < 0.5) && [...lay.gaps, lay.rowGap].every((g) => Math.abs(g - 8) < 0.5) && lay.ends.every((e) => Math.abs(e) < 0.5),
    "six layout cards in two rows of three, equal widths, 8 px apart, edge to edge: " + JSON.stringify(lay));
  // (the pane's children: the ring's rows, the cards, Icons only, then the groups; every gap but cards → Icons only is a section's)
  ok(Math.abs(lay.under - 8) <= 1 && lay.kidGaps.filter((g, i) => i !== 1).every((g) => Math.abs(g - lay.section) <= 1), "Icons only is a row 8 px under the cards; the groups after it are the sections' 20 px apart: " + JSON.stringify(lay));
  // A Square at a Fixed spot: Position and Pick on screen… are rows right under Icons only (flush, as a group's), then a section's gap
  await p.click(`${PANE} .lk-forms .mode-card:has-text('Square')`);
  await p.click(`${PANE} .lk-row:has(> .sw-text:text-is('Position')) .seg-b:text-is('Fixed')`);
  await settled(p, PANE);
  const pos = await p.$eval(`${PANE} .lk`, (lk) => {
    const only = lk.querySelector(".lk-forms + .switch-row"), pos = only.nextElementSibling, spot = pos.nextElementSibling, next = spot.nextElementSibling;
    const r = (e) => e.getBoundingClientRect(), h4 = (t) => [...lk.querySelectorAll("h4")].find((x) => x.textContent === t).parentElement;
    return { pos: pos.querySelector(".sw-text").textContent, spot: spot.classList.contains("lk-spot") && !spot.hidden, rows: [r(pos).top - r(only).bottom, r(spot).top - r(pos).bottom], hs: [r(only).height, r(pos).height, r(spot).height],
      after: r(next).top - r(spot).bottom, section: r(h4("Pills")).top - r(h4("Open/close animation")).bottom };
  });
  ok(pos.pos === "Position" && pos.spot && pos.rows.every((g) => Math.abs(g) <= 1) && pos.hs.every((x) => Math.abs(x - pos.hs[0]) <= 1) && Math.abs(pos.after - pos.section) <= 1,
    "Position and Pick on screen… are rows flush under Icons only, as tall, then a section's gap: " + JSON.stringify(pos));
  await p.click(`${PANE} .lk-row:has(> .sw-text:text-is('Position')) .seg-b:text-is('Cursor')`);
  await settled(p, PANE);
  const arts = () => p.$$eval(`${PANE} .lk-forms svg.art`, (svgs) => svgs.map((v) => {
    const rs = [...v.querySelectorAll("rect")].map((x) => ["x", "y", "width", "height"].map((k) => +x.getAttribute(k)));
    const l = Math.min(...rs.map((q) => q[0])), t = Math.min(...rs.map((q) => q[1])), rt = Math.max(...rs.map((q) => q[0] + q[2])), b = Math.max(...rs.map((q) => q[1] + q[3]));
    return { n: rs.length, w: rs[0][2], h: rs[0][3], cx: (l + rt) / 2, cy: (t + b) / 2 };
  }));
  await p.click(`${PANE} .lk-forms .mode-card:has-text('Row')`);
  await settled(p, PANE);
  const two = await arts();
  // (the Hexagon and Square cards fill their first ring and part of the next, the Sphere card, last, draws discs on the ball)
  ok(two.every((a) => a.n === 10) && two.slice(0, 5).every((a) => Math.abs(a.cx - 80) < 0.01 && Math.abs(a.cy - 50) < 0.01), "a ring of 2: each card draws 10 pills, Circle to Square centred: " + JSON.stringify(two));
  await shotWin(p, "settings-pane-edit-2pills.png");
  for (const k of ["shorter", "formal", "friendly", "explain"]) await addCard(p, `.scard[data-k='${k}'] .sc-main`);
  await editTab(p);
  const six = await arts();
  ok(JSON.stringify(six) === JSON.stringify(two), "a ring of 6: the same drawings as a ring of 2's: " + JSON.stringify([two, six]));
  await p.close();

  // 17. Icons only for a whole ring (4 pills round it, labels shown, on the global look)
  p = await open({ settings: plainRing(stock(), "nothing", ["empty_prev", "empty_next", "empty_ask", "empty_notes"]) });
  await p.click(".nav-rings .nav-ring:has-text('Nothing selected')");
  // Icons only is a switch in the Ring settings pane right under the layouts, not under the ring
  await editTab(p);
  const IO = ".insp .switch-row:has-text('Icons only') .switch";
  ok(!(await p.$(".tap-row, .tap-sep, .tpill, #iconsOnlyLbl")) && (await p.$$eval(".rb-main > *", (e) => e.map((x) => x.className.split(" ")[0]))).join() === "rb-stage,tap-slot,icon-btn,save-bar" && await p.$(".rb-main > .undo-b"), "under the ring only the tap slot, Undo, Discard and Save: no Tap-only row, no Icons only");
  ok(await p.$eval(".insp .lk", (lk) => { const sw = lk.querySelector(".lk-forms + .switch-row"), pills = [...lk.querySelectorAll("h4")].find((x) => x.textContent === "Pills"); return !!sw && sw.querySelector(".sw-text").textContent === "Icons only" && ![...pills.parentElement.querySelectorAll(".switch-row .sw-text")].some((t) => t.textContent === "Icons only"); }), "Icons only sits right under the layout cards, not in the Pills group");
  // it spans the cards' width: its switch ends where the cards end
  const edges = await p.$eval(".insp .lk", (lk) => [lk.querySelector(".lk-forms").getBoundingClientRect().right, lk.querySelector(".lk-forms + .switch-row .switch").getBoundingClientRect().right]);
  ok(Math.abs(edges[0] - edges[1]) <= 2, "the Icons only switch ends where the layout cards end: " + JSON.stringify(edges));
  ok(!(await p.$(".insp .lk .rl-field:has-text('Gap')")) && (await p.$$eval(".insp .lk h4", (e) => e.map((x) => x.textContent))).includes("Spacing")
    && (await p.$$eval(".insp .lk .rl-field:not([hidden]) label", (e) => e.map((x) => x.textContent).filter((t) => t !== "Hover time" && t !== "Distance"))).join() === "Duration,Width,Height,Hover border,From the centre,Volume", "no Gap slider; Spacing holds From the centre");
  ok((await p.getAttribute(IO, "aria-checked")) === "false", "Icons only is off");
  await p.click(IO);
  s = await saved(p, (x) => x.rings.find((r) => r.id === "nothing" || r.name === "Nothing selected").iconsOnly === true);
  ok(!!s, "Icons only is saved on the ring");
  ok((await p.$$(".ring-stage .rpill")).length === (await p.$$(".ring-stage .rpill.only")).length, "every pill in the ring shows just its icon");
  ok(await p.$eval(".tap-p", (e) => !e.classList.contains("only") && e.offsetWidth === 150 && e.textContent.trim() === "Play / Pause"), "the quick tap stays a full pill, its label and icon");
  // on: every pill is a circle of the icon-only pill's diameter, and nothing in the ring overlaps (the final box, not mid-glide)
  const iconBoxes = () => p.evaluate(() => {
    const ht = [...document.querySelectorAll(".insp .rl-field")].find((f) => (f.querySelector("label") || {}).textContent === "Size").querySelector("input");
    const d = Math.round(parseFloat(ht.value) * 1.15), px = (e) => ({ k: e.className.split(" ")[0] + (e.dataset.id ? ":" + e.dataset.id : ""), l: parseFloat(e.style.left), t: parseFloat(e.style.top), w: parseFloat(e.style.width), h: parseFloat(e.style.height) });
    const all = [...document.querySelectorAll(".ring-stage .rpill")].map(px), bad = [];
    const pills = all.filter((b) => b.k.startsWith("rpill"));
    for (let i = 0; i < all.length; i++) for (let j = i + 1; j < all.length; j++) {
      const a = all[i], b = all[j];
      if (a.l < b.l + b.w - 0.5 && b.l < a.l + a.w - 0.5 && a.t < b.t + b.h - 0.5 && b.t < a.t + a.h - 0.5) bad.push(a.k + "/" + b.k);
    }
    return { d, pills: pills.length, notCircle: pills.filter((b) => b.w !== d || b.h !== d).map((b) => b.k), bad };
  });
  const sweep = async (label) => { const b = await iconBoxes(); ok(b.pills === 4 && !b.notCircle.length && !b.bad.length, `Icons only, ${label}: ${b.pills} pills, circles of ${b.d} px, no overlap: ` + JSON.stringify(b)); };
  await settled(p, ".ring-stage");
  await sweep("Circle");
  // (the circle's spacing is From the centre; a row's and a column's the gap, Between pills)
  for (const [form, wd, ht, dist] of [["Circle", "100", "30", "0"], ["Circle", "220", "56", "120"], ["Circle", "220", "56", "0"], ["Row", "100", "30", "4"],
    ["Column", "100", "30", "4"], ["Column", "220", "56", "40"]]) {
    await p.click(`.insp .lk-forms .mode-card:has-text('${form}')`);
    // round pills: one Size slider (the height; Width is hidden and only sets a pill without an icon)
    await p.evaluate((w) => { curRing().look.w = +w; }, wd);
    for (const [f, v] of [["Size", ht], [form === "Circle" ? "From the centre" : "Between pills", dist]]) await p.fill(`.insp .rl-field:has(> label:text-is('${f}')) input`, v);
    await settled(p, ".ring-stage");
    await sweep(`${form}, ${wd} x ${ht}, ${dist} ${form === "Circle" ? "out" : "apart"}`);
  }
  // gap 0 (the sliders stop at 4, a file can hold less): the layout alone keeps icon-only circles, the centre and each other apart
  const { ringLayout, iconD } = new Function(js.slice(js.indexOf("const iconD"), js.indexOf("/* The stage fits")) + js.slice(js.indexOf("const TAP_R"), js.indexOf("function $$(")) + "; return { ringLayout, iconD };")();
  const tight = [];
  for (const [w, hh] of [[100, 30], [150, 40], [220, 56]]) for (const gap of [0, 4]) for (const distance of [0, 60]) for (let n = 1; n <= 8; n++) {
    // (round: two circles keep the gap between their edges, and each its edge TAP_R + gap from the centre)
    const L = { formation: "circle", w, h: hh, gap, distance }, d = iconD(L), c = ringLayout(Array(n).fill(d), L);
    for (let i = 0; i < c.length; i++) {
      if (Math.hypot(c[i].x, c[i].y) - d / 2 < 34 + gap - 0.01) tight.push(`${w}x${hh} gap ${gap} +${distance}, ${n}: ${i}/centre`);
      for (let j = i + 1; j < c.length; j++) if (Math.hypot(c[i].x - c[j].x, c[i].y - c[j].y) < d + gap - 0.01) tight.push(`${w}x${hh} gap ${gap} +${distance}, ${n}: ${i}/${j}`);
    }
  }
  ok(!tight.length, "icon circles at gap 0 and the look's extremes don't overlap each other or the centre: " + tight.join(" | "));
  // back to the default look for the picture
  await p.click(".insp .lk-forms .mode-card:has-text('Circle')");
  await p.evaluate(() => { curRing().look.w = 150; curRing().look.gap = 12; });
  for (const [f, v] of [["Size", "40"], ["From the centre", "0"]]) await p.fill(`.insp .rl-field:has(> label:text-is('${f}')) input`, v);
  await settled(p);
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "settings-icons-only.png") });
  // ring icons as the live ring draws them (overlay.slint PillContent): stroke 2 on the 24 grid, icons only 0.4075 of the
  // circle (19 px in the 46 px one; app.rs only_icon_px)
  const lic = await p.$eval(".ring-stage .rpill svg.lic", (e) => [getComputedStyle(e).strokeWidth, e.getAttribute("width")]);
  ok(lic[0] === "2px" && lic[1] === "19", "an icon-only ring icon is 19 px, stroke 2: " + lic);
  ok(slint.includes("icon-stroke ? self.width * 2.0 / 24") && slint.includes("p.h * 0.4075") && appRs.includes("icon_d() * 0.4075"), "overlay.slint and app.rs draw ring icons the same");
  await p.click(IO);
  s = await saved(p, (x) => !("iconsOnly" in x.rings.find((r) => r.id === "nothing" || r.name === "Nothing selected")));
  ok(!!s, "switching Icons only off clears it on the ring");
  ok(await p.$$eval(".ring-stage .rpill", (e) => e.length === 4 && e.every((x) => x.style.width === "150px" && x.style.height === "40px")), "and the pills are pill-shaped again");
  await p.click(IO);
  await p.click(".rpill[data-slot='left']");
  ok((await p.getAttribute("button.switch[aria-labelledby='onlyLbl']", "aria-checked")) === "true" && await p.isDisabled("button.switch[aria-labelledby='onlyLbl']"), "the editor's Only the icon follows the ring");
  await p.close();
  const rustRing = rust.slice(rust.indexOf("pub fn ring_items("), rust.indexOf("pub fn ring_command("));
  ok(rustRing.includes('ring["iconsOnly"] == true') && rust.includes('(ring_icons_only || pill["iconOnly"] == true)'), "rings.rs honours the ring's iconsOnly");

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
