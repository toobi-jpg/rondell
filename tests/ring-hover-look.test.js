// Settings → Rings → Edit ring, the hover's look keys (rings[].look): Magnetic pills (look.magnet) and Magnetic icons
// (look.magnetIcons), each with its control, default, save, normalizing and the ring preview's twin of the native ring;
// Icons only → Background (look.iconBg), Hover border (look.hoverEdge), Show name on hover (look.hoverName) node
// tests/ring-hover-look.test.js [out dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { until, settled } = require("./lib/wait");
const settingsPage = require("./lib/settings-page");
const { editTab, stock, goSection } = settingsPage;
const out = process.argv[2] || path.join(__dirname, "out");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const PANE = ".rb.has-pane > .insp";
const ACTIONS = `${PANE} .lk h4:text-is('Pills') + .rl-fields`;

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium);
  const errors = [];
  const { open, saved } = settingsPage(browser, errors, out);
  const view = async (p) => { await p.setViewportSize({ width: 1200, height: 900 }); await editTab(p); await p.waitForSelector(`${PANE} .lk`); await settled(p); };
  const sw = (p, label) => p.locator(`${ACTIONS} .switch-row:has(.sw-text:text-is('${label}')) .switch`);
  // The pointer near a pill's right end (its centre would aim the lean nowhere)
  const nearEnd = async (p, sel) => { const b = await p.locator(sel).boundingBox(); await p.mouse.move(b.x + b.width * 0.85, b.y + b.height / 2, { steps: 4 }); };
  const PILL = ".ring-stage .rpill >> nth=0";
  const leaned = (p) => p.locator(PILL).evaluate((e) => e.style.transform);

  // The defaults and both normalizers: Magnetic pills on unless false, Magnetic icons on only when true
  const d = stock();
  ok([d.ringLook, ...d.rings.map((r) => r.look)].every((l) => l.magnet === true && l.magnetIcons === false), "Rondell.defaults.json: every look has Magnetic pills on, Magnetic icons off");
  let p = await open({ settings: stock() });
  await view(p);
  const norm = await p.evaluate(() => [normRingLook().magnet, normRingLook({ magnet: false }).magnet, normRingLook({ magnet: 0 }).magnet, normRingLook({ magnet: "false" }).magnet]);
  ok(norm.join() === "true,false,true,true", "normRingLook: Magnetic pills is on unless false (store.rs ring_hover): " + norm);
  const iconNorm = await p.evaluate(() => [normRingLook().magnetIcons, normRingLook({ magnetIcons: true }).magnetIcons, normRingLook({ magnetIcons: "true" }).magnetIcons, normRingLook({ magnetIcons: 1 }).magnetIcons]);
  ok(iconNorm.join() === "false,true,false,false", "normRingLook: Magnetic icons is on only when true (store.rs ring_hover): " + iconNorm);

  // Magnetic pills and Magnetic icons: switches in Pills with their ? help, on and off by default; each saved on the
  // shown ring only
  const mag = sw(p, "Magnetic pills"), magIcons = sw(p, "Magnetic icons");
  ok((await mag.count()) === 1 && (await mag.getAttribute("aria-checked")) === "true" && !!(await mag.getAttribute("aria-describedby")), "Magnetic pills: a switch in Pills, on, with its ? help (N86)");
  ok((await magIcons.count()) === 1 && (await magIcons.getAttribute("aria-checked")) === "false" && !!(await magIcons.getAttribute("aria-describedby")), "Magnetic icons: a switch in Pills, off, with its ? help (N86)");
  await p.$eval(ACTIONS, (e) => e.scrollIntoView({ block: "center" }));
  await settled(p);
  await p.screenshot({ path: path.join(out, "magnet-split-pane.png") });
  await mag.click();
  let s = await saved(p, (x) => x.rings[0].look.magnet === false);
  ok(!!s && s.ringLook.magnet === true && s.rings.slice(1).every((r) => r.look.magnet === true) && s.rings[0].look.magnetIcons === false, "Magnetic pills off is saved as the shown ring's look.magnet only");
  await magIcons.click();
  s = await saved(p, (x) => x.rings[0].look.magnetIcons === true);
  ok(!!s && s.ringLook.magnetIcons === false && s.rings.slice(1).every((r) => r.look.magnetIcons === false), "Magnetic icons on is saved as the shown ring's look.magnetIcons only");
  await p.click(`${PANE} .lk-foot button:has-text('Reset')`);
  s = await saved(p, (x) => x.rings[0].look.magnet === true && x.rings[0].look.magnetIcons === false);
  ok(!!s && (await mag.getAttribute("aria-checked")) === "true" && (await magIcons.getAttribute("aria-checked")) === "false", "Reset sets both back to their defaults, the switches too");
  await p.click(`${PANE} .lk-forms .mode-card:has-text('Sphere')`);
  ok((await mag.count()) === 1 && !(await mag.isVisible()) && !(await magIcons.isVisible()), "a Sphere hides both (its discs never lean)");
  await p.close();

  // The preview leans as the native ring does only while it's on (pills.js elastic: a live page, no #still=1)
  const off = stock();
  for (const r of off.rings) r.look.magnet = false;
  p = await open({ settings: off }, true);
  await view(p);
  await nearEnd(p, PILL);
  await p.waitForTimeout(250);
  ok((await leaned(p)) === "" && (await p.locator(PILL).evaluate((e) => e.matches(":hover"))), "off: the hovered pill shows its hover but doesn't lean: " + (await leaned(p)));
  await p.mouse.move(0, 0);
  await p.click(`${ACTIONS} .switch-row:has(.sw-text:text-is('Magnetic pills')) .switch`);
  await nearEnd(p, PILL);
  await until(p, () => /matrix/.test(document.querySelector(".ring-stage .rpill").style.transform), null, { what: "the hovered pill to lean" });
  ok(/matrix/.test(await leaned(p)), "on: it leans toward the pointer");
  await p.waitForTimeout(300);
  await p.$eval(ACTIONS, (e) => e.scrollIntoView({ block: "center" }));
  await nearEnd(p, PILL);
  await p.waitForTimeout(300);
  await p.screenshot({ path: path.join(out, "ring-magnet.png") });
  await p.close();

  // An icons-only ring: its round pills lean only with Magnetic icons on; its quick tap pill, a full pill, by Magnetic pills
  p = await open({ settings: stock() }, true);
  await p.click(".nav-rings .nav-ring:has-text('Nothing selected')");
  await view(p);
  const ONLY = ".ring-stage .rpill.only", TAP = ".rpill.tap-p";
  const leanOf = (sel) => p.locator(sel + " >> nth=0").evaluate((e) => e.style.transform);
  const leanUntil = (sel) => until(p, (s) => /matrix/.test(document.querySelector(s).style.transform), sel, { what: sel + " to lean" });
  await nearEnd(p, ONLY + " >> nth=0");
  await p.waitForTimeout(250);
  ok((await leanOf(ONLY)) === "" && (await p.locator(ONLY + " >> nth=0").evaluate((e) => e.matches(":hover"))), "Magnetic icons off: a hovered round pill doesn't lean: " + (await leanOf(ONLY)));
  await p.mouse.move(0, 0);
  await nearEnd(p, TAP);
  await leanUntil(TAP);
  ok(/matrix/.test(await leanOf(TAP)), "and the quick tap pill, a full pill, leans by Magnetic pills");
  await p.mouse.move(0, 0);
  await sw(p, "Magnetic icons").click();
  s = await saved(p, (x) => x.rings.find((r) => r.id === "nothing").look.magnetIcons === true);
  ok(!!s && s.rings.filter((r) => r.id !== "nothing").every((r) => r.look.magnetIcons === false), "on is saved as the shown ring's look.magnetIcons only");
  await nearEnd(p, ONLY + " >> nth=0");
  await leanUntil(ONLY);
  ok(/matrix/.test(await leanOf(ONLY)), "Magnetic icons on: the hovered round pill leans");
  await p.mouse.move(0, 0);
  await p.$eval(ACTIONS, (e) => e.scrollIntoView({ block: "center" }));
  await nearEnd(p, ONLY + " >> nth=0");
  await p.waitForTimeout(300);
  await p.screenshot({ path: path.join(out, "magnet-split-icons.png") });
  await p.close();

  // Magnetic pills off stops the lean and on brings it back; System → Reduce motion on stops it too and off brings it
  // back (elastic reads look.magnet and calm() at each hover)
  p = await open({ settings: stock() }, true);
  await view(p);
  const leansNow = async (want) => {
    await p.mouse.move(0, 0);
    await until(p, () => !document.querySelector(".ring-stage .rpill").style.transform, null, { what: "the pill at rest" });
    await nearEnd(p, PILL);
    if (want) await until(p, () => /matrix/.test(document.querySelector(".ring-stage .rpill").style.transform), null, { what: "the hovered pill to lean" });
    else await p.waitForTimeout(250);
    return /matrix/.test(await leaned(p));
  };
  const reduce = async () => {
    await goSection(p, "System");
    await p.click(".sys-card .lrow:has-text('Reduce motion') button.switch");
    await p.click("#nav >> text=Rings");
    await p.waitForSelector(".ring-stage .rpill");
    return p.evaluate(() => calm());
  };
  ok(!(await p.evaluate(() => calm())) && (await leansNow(true)), "motion on, Magnetic pills on: the hovered pill leans");
  await sw(p, "Magnetic pills").click();
  ok((await sw(p, "Magnetic pills").getAttribute("aria-checked")) === "false" && !(await leansNow(false)), "Magnetic pills off: no lean");
  await sw(p, "Magnetic pills").click();
  ok((await sw(p, "Magnetic pills").getAttribute("aria-checked")) === "true" && (await leansNow(true)), "Magnetic pills on again: it leans");
  ok((await reduce()) && !(await leansNow(false)), "Reduce motion on: no lean, Magnetic pills on");
  ok(!(await reduce()) && (await leansNow(true)), "Reduce motion off again: it leans");
  await p.close();

  // Icons only → Background (look.iconBg): shown only while the ring's pills are round (Icons only, or Row), on by
  // default; off, a round pill is only its icon at rest (.ring-stage.bare) and its glass comes back on hover
  ok(d.ringLook.iconBg === true && d.rings.every((r) => r.look.iconBg === true), "Rondell.defaults.json: every look shows the round pills' background");
  p = await open({ settings: stock() });
  await view(p);
  const bgNorm = await p.evaluate(() => [normRingLook().iconBg, normRingLook({ iconBg: false }).iconBg, normRingLook({ iconBg: null }).iconBg]);
  ok(bgNorm.join() === "true,false,true", "normRingLook: Background is on unless false (store.rs ring_hover): " + bgNorm);
  const bg = sw(p, "Background");
  const IO = `${PANE} .lk-forms + .switch-row .switch`;
  ok((await bg.count()) === 1 && !(await bg.isVisible()), "a ring of text pills has the Background switch hidden");
  await p.click(IO);
  ok((await bg.isVisible()) && (await bg.getAttribute("aria-checked")) === "true" && !!(await bg.getAttribute("aria-describedby")), "Icons only on shows it, on, with its ? help (N86)");
  await p.click(IO);
  ok(!(await bg.isVisible()), "and off hides it again");
  await p.click(`${PANE} .lk-forms .mode-card:has-text('Row')`);
  ok(await bg.isVisible(), "a Row (always round) shows it too");
  await p.close();
  p = await open({ settings: stock() });
  await p.click(".nav-rings .nav-ring:has-text('Nothing selected')");
  await view(p);
  const RPILL = ".ring-stage .rpill.only >> nth=0";
  const glassOf = () => p.locator(RPILL).evaluate((e) => { const c = getComputedStyle(e); return [c.backgroundImage, c.backgroundColor, c.borderTopColor, c.boxShadow].join(" | "); });
  const restGlass = await glassOf();
  ok(!/rgba\(0, 0, 0, 0\) \| rgba\(0, 0, 0, 0\) \| none$/.test(restGlass) && !(await p.$(".ring-stage.bare")), "on: the round pills wear their glass at rest: " + restGlass);
  await sw(p, "Background").click();
  s = await saved(p, (x) => x.rings.find((r) => r.id === "nothing").look.iconBg === false);
  ok(!!s && s.ringLook.iconBg === true && s.rings.filter((r) => r.id !== "nothing").every((r) => r.look.iconBg === true), "off is saved as the shown ring's look.iconBg only");
  await p.mouse.move(0, 0);
  await settled(p);
  ok((await p.$(".ring-stage.bare")) && (await glassOf()) === "none | rgba(0, 0, 0, 0) | rgba(0, 0, 0, 0) | none", "off: a round pill at rest has no fill, border or shadow, only its icon: " + (await glassOf()));
  ok(await p.locator(RPILL).locator("svg, img").first().isVisible(), "and its icon still shows");
  await p.$eval(ACTIONS, (e) => e.scrollIntoView({ block: "center" }));
  await p.mouse.move(0, 0);
  await settled(p);
  await p.screenshot({ path: path.join(out, "ring-iconbg-off.png") });
  await p.hover(RPILL);
  await settled(p);
  const hot = await glassOf();
  ok(/gradient/.test(hot) && !/rgba\(0, 0, 0, 0\) \| none$/.test(hot), "hovered, its glass and hover tint come back: " + hot);
  await p.screenshot({ path: path.join(out, "ring-iconbg-off-hover.png") });
  await p.close();

  // Hover border (look.hoverEdge): a slider in Pills, 1–4 px in halves, 1 (a hairline) by default; the hovered
  // pill's border that wide (an inset ring inside its 1 px border: nothing moves), the rest pills' 1 px
  ok(d.ringLook.hoverEdge === 1 && d.rings.every((r) => r.look.hoverEdge === 1), "Rondell.defaults.json: every look's hover border is 1 px");
  p = await open({ settings: stock() });
  await view(p);
  const edgeNorm = await p.evaluate(() => [normRingLook().hoverEdge, normRingLook({ hoverEdge: 2.3 }).hoverEdge, normRingLook({ hoverEdge: 9 }).hoverEdge, normRingLook({ hoverEdge: 0 }).hoverEdge, normRingLook({ hoverEdge: "3" }).hoverEdge]);
  ok(edgeNorm.join() === "1,2.5,4,1,1", "normRingLook: 1–4 in halves, a number only, else 1 (pure::hover_edge, store.rs ring_hover): " + edgeNorm);
  const EDGE = p.locator(`${ACTIONS} .rl-field:has(label:text-is('Hover border'))`);
  const edgeRow = await EDGE.evaluate((e) => { const i = e.querySelector("input"); return [i.type, i.min, i.max, i.step, i.value, e.querySelector("output").textContent].join(); });
  ok(edgeRow === "range,1,4,0.5,1,1 px", "Hover border: a slider row in Pills, 1–4 px in halves, 1 px: " + edgeRow);
  await EDGE.locator("input").fill("2.5");
  ok((await EDGE.locator("output").textContent()) === "2.5 px", "it shows halves: 2.5 px");
  await EDGE.locator("input").fill("3");
  s = await saved(p, (x) => x.rings[0].look.hoverEdge === 3);
  ok(!!s && s.ringLook.hoverEdge === 1 && s.rings.slice(1).every((r) => r.look.hoverEdge === 1), "3 px is saved as the shown ring's look.hoverEdge only");
  ok((await p.$eval(".ring-stage", (e) => e.style.getPropertyValue("--hover-edge"))) === "3px", "the ring preview's stage takes it");
  const PILL1 = ".ring-stage .rpill >> nth=1";
  const box = (sel) => p.locator(sel).evaluate((e) => [e.offsetLeft, e.offsetTop, e.offsetWidth, e.offsetHeight].join());
  const shadow = (sel) => p.locator(sel).evaluate((e) => getComputedStyle(e).boxShadow);
  await p.mouse.move(0, 0);
  await settled(p);
  const before = await box(PILL);
  ok(!/ 0px 0px 0px 2px inset/.test(await shadow(PILL)), "at rest no wider border: " + (await shadow(PILL)));
  await p.$eval(ACTIONS, (e) => e.scrollIntoView({ block: "center" }));
  await p.hover(PILL);
  await settled(p);
  ok(/ 0px 0px 0px 2px inset/.test(await shadow(PILL)) && (await box(PILL)) === before, "hovered: a 2 px inset ring inside the 1 px border, 3 px in all, the pill not moved or resized: " + (await shadow(PILL)));
  ok(!/ 0px 0px 0px 2px inset/.test(await shadow(PILL1)), "the other pill keeps its 1 px border");
  await p.screenshot({ path: path.join(out, "ring-hover-border.png") });
  await p.close();

  // Show name on hover (look.hoverName): a switch in Pills shown only while the pills are round, on by default; the
  // preview's hovered round pill shows its name in a tag on its outer side (pills.js nameTag; nameTagAt = pure::name_tag)
  ok(d.ringLook.hoverName === true && d.rings.every((r) => r.look.hoverName === true), "Rondell.defaults.json: every look shows the name on hover");
  p = await open({ settings: stock() });
  await view(p);
  const nameNorm = await p.evaluate(() => [normRingLook().hoverName, normRingLook({ hoverName: false }).hoverName, normRingLook({ hoverName: 0 }).hoverName]);
  ok(nameNorm.join() === "true,false,true", "normRingLook: Show name on hover is on unless false (store.rs ring_hover): " + nameNorm);
  const twin = await p.evaluate(() => {
    const pill = (cx, cy) => [cx - 23, cy - 23, 46, 46], big = [0, 0, 2000, 1000], small = [12, 12, 788, 588], narrow = [12, 12, 190, 588];
    const boxed = [pill(600, 420), pill(600, 580), pill(520, 500), pill(660, 530)];
    const cases = [[600, 520, 500, 500, "", big], [510, 400, 500, 500, "", big], [570, 430, 500, 500, "", big], [600, 500, 500, 500, "row", big],
      [500, 400, 500, 500, "column", big], [740, 300, 640, 300, "", small], [400, 40, 400, 40, "row", small], [40, 100, 40, 200, "", small],
      [100, 300, 60, 300, "", narrow], [600, 500, 500, 500, "", big, [pill(660, 500)]], [600, 500, 500, 500, "", big, [pill(660, 500), pill(540, 500)]],
      [600, 510, 500, 500, "", big, [pill(660, 510), pill(540, 510)]], [600, 500, 500, 500, "", big, boxed]];
    return cases.map(([x, y, cx, cy, line, area, others]) => nameTagAt(pill(x, y), [cx, cy], line, [100, 28], 8, area, others).join(",")).join(" ");
  });
  ok(twin === "631,506 460,341 601,416 550,441 531,386 609,286 350,71 12,41 50,241 469,486 550,441 550,541 631,471", "nameTagAt places as pure.rs name_tag's tests do: " + twin);
  // and every pill's tag of a hexagon, square, circle, row and column alike (the rows pure.rs's name_tags_match_settings_js reads)
  const tagRows = fs.readFileSync(path.join(__dirname, "fixtures", "name-tag.txt"), "utf8").split(/\r?\n/).filter((l) => l.trim());
  const tagBad = await p.evaluate((rows) => rows.filter((row) => {
    const [head, want] = row.split(" | "), [formation, count] = head.split(" ");
    const L = { formation, w: 150, h: 40, gap: 12, distance: 0, middle: "roomy" }, ws = Array(+count).fill(iconD(L)), line = ringLine(ws, L);
    const rects = ringLayout(ws, L).map((q) => [q.x - 23, q.y - 23, 46, 46]), pts = want.split(" ").map((xy) => xy.split(",").map(Number));
    return rects.length !== pts.length || rects.some((r, i) => {
      const got = nameTagAt(r, [0, 0], line, [100, 28], 8, [-1000, -1000, 1000, 1000], rects.filter((_, j) => j !== i));
      return Math.abs(got[0] - pts[i][0]) > 0.06 || Math.abs(got[1] - pts[i][1]) > 0.06;
    });
  }), tagRows);
  ok(tagRows.length === 8 && !tagBad.length, "nameTagAt matches pure.rs's rows: hexagon 7 and 10, square 9 and 10, circle, row, column, every pill: " + tagBad.join("; "));
  const names = sw(p, "Show name on hover");
  ok((await names.count()) === 1 && !(await names.isVisible()), "a ring of text pills has Show name on hover hidden");
  await p.click(IO);
  ok((await names.isVisible()) && (await names.getAttribute("aria-checked")) === "true" && !!(await names.getAttribute("aria-describedby")), "Icons only on shows it, on, with its ? help (N86)");
  await p.click(IO);
  ok(!(await names.isVisible()), "and off hides it again");
  await p.close();

  // The tag: the hovered pill's name, 8 px off its outer side; none at rest, none for a pill without a name
  const TAG = ".ring-stage > .name-tag";
  const named = (label) => `.ring-stage .rpill.only[aria-label^='${label},']`;
  // the tag's side of the pill, and the side the pill's angle from the ring's centre gives (a row: above, a column: right)
  const sideOf = (sel) => p.evaluate((s) => {
    const t = document.querySelector(".ring-stage > .name-tag"), e = document.querySelector(s), f = (k) => parseFloat(e.style[k]);
    const [l, tp, w, hh] = [f("left"), f("top"), f("width"), f("height")], [x, y, tw, th] = [t.offsetLeft, t.offsetTop, t.offsetWidth, t.offsetHeight];
    const side = x >= l + w ? "right" : x + tw <= l ? "left" : y + th <= tp ? "above" : y >= tp + hh ? "below" : "over";
    const gap = { right: x - l - w, left: l - x - tw, above: tp - y - th, below: y - tp - hh }[side];
    const dx = l + w / 2 - STAGE_W / 2, dy = tp + hh / 2 - STAGE_CY;
    const want = Math.abs(dx) >= Math.abs(dy) ? (dx >= 0 ? "right" : "left") : dy > 0 ? "below" : "above";
    return { side, gap: Math.round(gap), want, text: t.textContent, shown: t.classList.contains("show") };
  }, sel);
  const hoverTag = async (label) => { await p.mouse.move(0, 0); await p.hover(named(label)); await until(p, () => !!document.querySelector(".ring-stage > .name-tag.show"), null, { what: "the name tag" }); return sideOf(named(label)); };
  p = await open({ settings: stock() });
  await p.click(".nav-rings .nav-ring:has-text('Nothing selected')");
  await view(p);
  await p.mouse.move(0, 0);
  ok((await p.$$(TAG)).length === 1 && !(await p.$eval(TAG, (e) => e.classList.contains("show"))), "an icons-only ring's stage has one tag, hidden at rest");
  ok(await p.$eval(named("Ask"), (e) => !e.title), "a named round pill has no tooltip: the tag names it");
  for (const label of ["Ask", "Chat panel", "Programs"]) {
    const t = await hoverTag(label);
    ok(t.shown && t.text === label && t.side === t.want && t.gap === 8, `circle: hovered, ${label}'s tag is 8 px off its outer side (${t.want}): ` + JSON.stringify(t));
  }
  await p.$eval(ACTIONS, (e) => e.scrollIntoView({ block: "center" }));
  await hoverTag("Ask");
  await p.screenshot({ path: path.join(out, "hover-name-ring.png") });
  await p.mouse.move(0, 0);
  await settled(p);
  ok(!(await p.$eval(TAG, (e) => e.classList.contains("show"))), "it goes when the hover leaves");
  await p.hover(".ring-stage .rpill.only[title] >> nth=0");
  await settled(p);
  ok(!(await p.$eval(TAG, (e) => e.classList.contains("show"))), "a round pill without a name shows no tag (its tooltip names it)");
  await sw(p, "Show name on hover").click();
  s = await saved(p, (x) => x.rings.find((r) => r.id === "nothing").look.hoverName === false);
  ok(!!s && s.ringLook.hoverName === true && s.rings.filter((r) => r.id !== "nothing").every((r) => r.look.hoverName === true), "off is saved as the shown ring's look.hoverName only");
  await p.mouse.move(0, 0);
  ok(!(await p.$(TAG)) && (await p.$eval(named("Ask"), (e) => e.title)) === "Ask", "off: no tag, the round pill's tooltip names it again");
  await p.close();
  // A row's tag is above its pill, a column's to its right
  p = await open({ settings: stock() });
  await p.click(".nav-rings .nav-ring:has-text('Programs')");
  await view(p);
  let t = await hoverTag("Notepad");
  ok(t.text === "Notepad" && t.side === "above" && t.gap === 8, "row: the tag is above the hovered pill: " + JSON.stringify(t));
  await p.$eval(ACTIONS, (e) => e.scrollIntoView({ block: "center" }));
  await hoverTag("Notepad");
  await p.screenshot({ path: path.join(out, "hover-name-row.png") });
  await p.close();
  const col = stock();
  col.rings.find((r) => r.id === "nothing").look.formation = "column";
  p = await open({ settings: col });
  await p.click(".nav-rings .nav-ring:has-text('Nothing selected')");
  await view(p);
  t = await hoverTag("Ask");
  ok(t.text === "Ask" && t.side === "right" && t.gap === 8, "column: the tag is right of the hovered pill: " + JSON.stringify(t));
  await p.$eval(ACTIONS, (e) => e.scrollIntoView({ block: "center" }));
  await hoverTag("Ask");
  await p.screenshot({ path: path.join(out, "hover-name-column.png") });
  await p.close();
  // A hexagon of 7: the top pill's outer side holds the 7th pill, so its tag goes beside it (right, slid up off the pill
  // there), clear of every other pill by 8 px; the 7th's own tag still goes outward (above)
  const hex = stock(), HEX = ["Find files", "Layout", "Window", "Next", "Assistant", "Spark", "Back"];
  const hexIcons = ["page-search", "view-grid", "app-window", "skip-next", "chat-bubble", "sparks", "skip-prev"];
  hex.rings.push({ id: "hex", name: "Hexagon", iconsOnly: true, look: { ...hex.ringLook, formation: "hexagon" },
    pills: HEX.map((label, i) => ({ id: "hex_" + i, label, slot: ["top", "top-right", "right", "bottom-right", "bottom", "bottom-left", "left"][i], icon: hexIcons[i], input: "none", hint: "", steps: [{ type: "copy" }] })) });
  p = await open({ settings: hex });
  await p.click(".nav-rings .nav-ring:has-text('Hexagon')");
  await view(p);
  const clear = (label) => p.evaluate((l) => {
    const t = document.querySelector(".ring-stage > .name-tag"), box = (e) => ["left", "top", "width", "height"].map((k) => parseFloat(e.style[k]));
    const [x, y, w, hh] = [t.offsetLeft, t.offsetTop, t.offsetWidth, t.offsetHeight];
    const near = [...document.querySelectorAll(".ring-stage > .rpill[data-id]")].filter((e) => !e.getAttribute("aria-label").startsWith(l + ",")).map(box)
      .filter(([ox, oy, ow, oh]) => x < ox + ow + 8 && ox - 8 < x + w && y < oy + oh + 8 && oy - 8 < y + hh);
    return near.length;
  }, label);
  t = await hoverTag("Find files");
  ok(t.text === "Find files" && t.want === "above" && t.side === "right" && (await clear("Find files")) === 0, "hexagon: the top pill's tag goes right, its outer side taken: " + JSON.stringify(t));
  t = await hoverTag("Back");
  ok(t.side === "above" && t.gap === 8 && (await clear("Back")) === 0, "the 7th's tag goes outward: " + JSON.stringify(t));
  for (const label of HEX) { await hoverTag(label); ok((await clear(label)) === 0, `hexagon: ${label}'s tag clears every other pill`); }
  await p.$eval(ACTIONS, (e) => e.scrollIntoView({ block: "center" }));
  await hoverTag("Find files");
  await p.screenshot({ path: path.join(out, "hover-name-hexagon.png") });
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
