// Sub rings from rings there are (pills.js subRecipe, subRingList, navDrag, dragAsk; shell.js ringNavMenu): the Ring card's
// list (an empty ring, a copy of any ring, a link to any other, a library ring's copy), a library ring's card dragged in, a
// ring dragged from the nav (the drop asks Copy here or Link here) and the nav menu's Copy / Link as sub ring. All add the
// folder pill through addFromRecipe: held with the ring's changes, one Undo takes the pill and its copied ring back.
// node tests/subring-add.test.js [out dir]  (subring-card-list.png, subring-nav-drop.png, subring-nav-menu.png)
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const { settled } = require("./lib/wait");
const out = process.argv[2] || path.join(__dirname, "out");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium);
  const errors = [];
  const { open, dropAt } = settingsPage(browser, errors, out);
  // File selected (2 pills) takes the sub rings; Programs (a sub ring of Nothing selected) and Text selected are the sources
  // (Programs icons only and skipping an app: its copies keep all of its look)
  const set = settingsPage.stock();
  Object.assign(set.rings.find((g) => g.name === "Programs"), { iconsOnly: true, notApps: ["x.exe"] });
  const p = await open({ settings: set }, false, { clock: true });
  const row = (name) => `#nav .nav-ring:has(.nl:text-is('${name}'))`;
  const items = () => p.$$eval(".popup [role=menuitem]", (e) => e.map((x) => x.textContent.trim()));
  const state = () => p.evaluate(() => {
    const rg = curRing(), last = ringOrder(rg).find((q) => (pillSteps(q)[0] || {}).type === "ring"), st = last && pillSteps(last)[0], to = st && st.type === "ring" ? ringById(st.ring) : null;
    return { rings: S.settings.rings.length, pills: ringOrder(rg).length, label: last && last.label, to: to && { id: to.id, name: to.name, n: to.pills.length, rules: rulesFor(to.id).length, parent: (parentRing(to) || {}).id, look: JSON.stringify([to.iconsOnly, to.look, to.notApps]) },
      ids: to ? to.pills.map((q) => q.id) : [] };
  });
    const src = await p.evaluate(() => { const g = S.settings.rings.find((r) => r.name === "Programs"); return { id: g.id, n: g.pills.length, ids: g.pills.map((q) => q.id), look: JSON.stringify([g.iconsOnly, g.look, g.notApps]) }; });
  const back = async () => { await p.click(".undo-b"); await settled(p); };
  await p.click(row("File selected"));
  await settled(p);
  const fileId = await p.evaluate(() => curRing().id);
  const s0 = await state();

  // 1. The Ring card's list (click): Empty, a copy of each ring, a link to each other ring
  await p.click(".pane-tabs .seg-b:has-text('Add pill')");
  await p.click(".scard[data-k='folder'] .sc-main");
  const names = await p.evaluate(() => S.settings.rings.map((g) => g.name));
  const want = ["Empty", ...names.map((x) => `Copy of ${x}`), ...names.filter((x) => x !== "File selected").map((x) => `Link to ${x}`)];
  ok((await items()).join() === want.join(), "the Ring card lists Empty, copies and links: " + (await items()).join());
  ok(await p.$(".popup .search input"), "with more than 7 rows it has a search");
  await p.mouse.move(0, 0);
  await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
  await p.screenshot({ path: path.join(out, "subring-card-list.png") });
  // a copy: a new sub ring of its own, with copies of the pills
  await p.click(".popup [role=menuitem]:has-text('Copy of Programs')");
  await settled(p);
  let s = await state();
  ok(s.pills === s0.pills + 1 && s.rings === s0.rings + 1 && s.to && s.to.name === "Programs copy" && s.label === "Programs copy", "Copy of adds a folder pill and a new ring: " + JSON.stringify(s));
  ok(s.to.id !== src.id && s.to.n === src.n && s.ids.every((id) => !src.ids.includes(id)) && s.to.rules === 0 && s.to.parent === fileId, "the copy is a sub ring of File selected, its pills new copies");
  ok(s.to.look === src.look, "with the whole look of its source: " + s.to.look);
  ok((await p.$$eval("#nav .nav-ring.sub .nl", (e) => e.map((x) => x.textContent))).includes("Programs copy"), "the nav nests it under File selected");
  await back();
  s = await state();
  ok(s.pills === s0.pills && s.rings === s0.rings, "one Undo takes the pill and its copied ring back");
  // a link: the pill opens Programs itself, no new ring
  await p.click(".scard[data-k='folder'] .sc-main", { button: "right" });
  ok((await items()).includes("Link to Programs"), "a right-click opens the same list");
  await p.click(".popup [role=menuitem]:has-text('Link to Programs')");
  await settled(p);
  s = await state();
  ok(s.pills === s0.pills + 1 && s.rings === s0.rings && s.to && s.to.id === src.id, "Link to adds a pill that opens that ring: " + JSON.stringify(s));
  await back();
  // the keyboard: Enter on the card opens the list, Enter on a row picks it (Empty: the Ring card's own empty ring)
  await p.focus(".scard[data-k='folder'] .sc-main");
  await p.keyboard.press("Enter");
  await p.waitForSelector(".popup [role=menu]");
  await p.keyboard.press("Escape");
  ok(!(await p.$(".popup")) && (await p.evaluate(() => document.activeElement.matches(".scard[data-k='folder'] .sc-main"))), "Escape closes it, back on the card");
  await p.keyboard.press("Enter");
  await p.waitForSelector(".popup [role=menu]");
  await p.click(".popup [role=menuitem]:has-text('Empty')");
  await settled(p);
  s = await state();
  ok(s.to && s.to.name === "Ring" && s.to.n === 0 && s.rings === s0.rings + 1, "Empty adds an empty sub ring");
  await back();
  // a drag of the card still drops an empty one
  await dropAt(p, ".scard[data-k='folder'] .sc-main", 0, -1);
  await settled(p);
  s = await state();
  ok(s.rings === s0.rings + 1 && s.pills === s0.pills + 1 && s.to && s.to.name === "Ring", "a dragged Ring card still drops an empty ring");
  await back();

  // 2. A library ring's card dragged in: a copy of it as a sub ring (a click still brings it back as a ring of its own)
  await p.evaluate(() => { ringToLibrary(S.settings.rings.find((g) => g.name === "Text selected")); S.settings.library.rings.at(-1).name = "Writing"; paintShelf(); });
  await settled(p);
  const lib = await p.evaluate(() => S.settings.library.rings.at(-1).pills.length);
  await dropAt(p, ".scard[data-k='lib-ring'] .sc-main", 0, -1);
  await settled(p);
  s = await state();
  ok(s.rings === s0.rings + 1 && s.to && s.to.name === "Writing" && s.to.n === lib && s.to.rules === 0 && s.to.parent === fileId, "a library ring dragged in lands as a sub ring copy: " + JSON.stringify(s));
  ok(!(await p.$(".float")), "the float has landed");
  await back();

  // 3. A ring dragged from the nav onto the ring: the drop asks; a pick makes it, Escape sends it home
  await dropAt(p, row("Programs"), 0, -1);
  await p.waitForSelector(".popup [role=menu]");
  ok((await items()).join() === "Copy here,Link here", "the drop asks Copy here or Link here: " + (await items()).join());
  ok((await state()).pills === s0.pills && await p.$(".float"), "nothing changes while it asks; the float waits");
  await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
  await p.screenshot({ path: path.join(out, "subring-nav-drop.png") });
  await p.click(".popup [role=menuitem]:has-text('Link here')");
  await settled(p);
  s = await state();
  ok(s.pills === s0.pills + 1 && s.to && s.to.id === src.id && !(await p.$(".float")), "Link here adds a pill opening Programs, and the float lands");
  await back();
  await dropAt(p, row("Programs"), 0, -1);
  await p.waitForSelector(".popup [role=menu]");
  await p.click(".popup [role=menuitem]:has-text('Copy here')");
  await settled(p);
  s = await state();
  ok(s.rings === s0.rings + 1 && s.to && s.to.name === "Programs copy" && s.to.parent === fileId && s.to.look === src.look, "Copy here adds a sub ring copy, its look kept");
  await back();
  const rects = () => p.$$eval(".ring-stage .rpill", (e) => e.map((x) => { const r = x.getBoundingClientRect(); return [Math.round(r.left), Math.round(r.top)]; }).join());
  const before = await rects();
  await dropAt(p, row("Programs"), 0, -1);
  await p.waitForSelector(".popup [role=menu]");
  ok((await rects()) !== before, "while it asks, the others keep its gap");
  await p.keyboard.press("Escape");
  await settled(p);
  ok((await state()).pills === s0.pills && !(await p.$(".float")) && !(await p.$(".popup")), "Escape adds nothing and the float goes home");
  ok((await rects()) === before, "and the gap closes: the pills are back in their places");
  ok(await p.$eval(row("Programs"), (e) => e === document.activeElement), "focus goes back to the nav row");
  // the shown ring dragged onto itself: only a copy (a ring can't open itself)
  await dropAt(p, row("File selected"), 0, -1);
  await p.waitForSelector(".popup [role=menu]");
  ok((await items()).join() === "Copy here", "the shown ring offers only Copy here");
  await p.keyboard.press("Escape");
  await settled(p);
  // dropped off the ring: nothing asked
  await dropAt(p, row("Programs"), 0, 3.5);
  await settled(p);
  ok(!(await p.$(".popup")) && (await state()).pills === s0.pills, "dropped off the ring, it just goes home");

  // 3b. No loops: a sub ring can't link to a ring it sits in; Replace can't link to the ring it is taking away
  await p.click(row("Programs"));
  await settled(p);
  await p.click(".scard[data-k='folder'] .sc-main");
  let list = await items();
  ok(list.includes("Copy of Nothing selected") && !list.includes("Link to Nothing selected") && !list.includes("Link to Programs"), "in Programs: no link to itself or to Nothing selected, which it sits in: " + list.join());
  ok(list.includes("Link to Text selected"), "a link to another ring is there");
  await p.keyboard.press("Escape");
  await p.click(row("File selected"));
  await settled(p);
  await p.click(".scard[data-k='folder'] .sc-main");
  await p.click(".popup [role=menuitem]:has-text('Empty')");
  await settled(p);
  await p.click(".ring-stage .rpill:has(.rl:text-is('Ring'))", { button: "right" });
  await p.click(".popup [role=menuitem]:has-text('Replace')");
  await settled(p);
  await p.click(".scard[data-k='folder'] .sc-main");
  list = await items();
  ok(list.includes("Link to Programs") && !list.includes("Link to Ring"), "replacing a folder pill: no link to the ring it takes away: " + list.join());
  await p.keyboard.press("Escape");
  await p.click(".insp .pane-back");
  await settled(p);
  await back();
  ok((await state()).rings === s0.rings && (await state()).pills === s0.pills, "(back as it was)");

  // 4. The nav menu: Copy / Link as sub ring, into the shown ring
  await p.click(row("Programs"), { button: "right" });
  ok((await items()).join() === "Edit,Rename,Duplicate,Copy as sub ring,Link as sub ring,Copy command,Copy link,Copy as text,Delete", "the nav menu offers Copy and Link as sub ring: " + (await items()).join());
  ok((await p.getAttribute(".popup [role=menuitem]:has-text('Link as sub ring')", "title")) === "Into File selected", "its tooltip names the ring it goes into");
  await p.mouse.move(0, 0);
  await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
  await p.screenshot({ path: path.join(out, "subring-nav-menu.png") });
  await p.click(".popup [role=menuitem]:has-text('Link as sub ring')");
  await settled(p);
  s = await state();
  ok(s.pills === s0.pills + 1 && s.to && s.to.id === src.id && (await p.textContent(".rb-title")) === "File selected", "Link as sub ring adds it to the shown ring, which stays");
  await back();
  await p.click(row("File selected"), { button: "right" });
  ok((await items()).join() === "Edit,Rename,Duplicate,Copy as sub ring,Copy command,Copy link,Copy as text,Delete", "the shown ring's own menu has no Link");
  await p.keyboard.press("Escape");

  // 5. A full ring takes none, and no ring is made for it
  await p.evaluate(() => { const rg = curRing(); while (ringOrder(rg).length < ringMax(rg)) insertPill(rg, normPill({ label: "x", steps: [] })); touch(); paintRings(); });
  await settled(p);
  const full = await state();
  await p.click(".scard[data-k='folder'] .sc-main");
  await p.click(".popup [role=menuitem]:has-text('Copy of Programs')");
  await settled(p);
  s = await state();
  ok(s.rings === full.rings && s.pills === full.pills, "a full ring refuses the copy and makes no ring");

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`subring-add: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
