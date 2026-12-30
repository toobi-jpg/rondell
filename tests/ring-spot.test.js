// Settings → Rings → Edit ring → Position: a Row, Column or Square opens at the cursor or at a fixed spot (look.position,
// look.spot; store.rs ring_spot, pure::fixed_spot), picked on screen (ops ringPlace / ringPlaceEnd, answers ringPlaced /
// ringPlaceCancelled); normRingLook against the shared fixture tests/fixtures/ring-spot.json
// node tests/ring-spot.test.js [out dir]  (ring-spot-placing.png)
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { until, settled } = require("./lib/wait");
const settingsPage = require("./lib/settings-page");
const { editTab, stock } = settingsPage;
const out = process.argv[2] || path.join(__dirname, "out");
const CASES = JSON.parse(fs.readFileSync(path.join(__dirname, "fixtures", "ring-spot.json"), "utf8"));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const PANE = ".rb.has-pane > .insp";
const POS = `${PANE} .lk-row:has(> .sw-text:text-is('Position'))`;
const SPOT = `${PANE} .lk-spot`;
const btn = (label) => `${SPOT} button:text-is('${label}')`;

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium);
  const errors = [];
  const { open, saved, allSaved } = settingsPage(browser, errors, out);
  const p = await open({ settings: stock() });
  await p.setViewportSize({ width: 1200, height: 900 });
  await editTab(p);
  await p.waitForSelector(`${PANE} .lk`);
  await settled(p);

  const rid = await p.evaluate(() => curRing().id), mine = (x) => x.rings.find((r) => r.id === rid), others = (x) => x.rings.filter((r) => r.id !== rid);
  // The normalizer, as store.rs ring_spot: every fixture case's position and spot keys
  const got = await p.evaluate((cases) => cases.map((c) => { const o = normRingLook(c.look), w = {}; for (const k of ["position", "spot"]) if (k in o) w[k] = o[k]; return w; }), CASES);
  CASES.forEach((c, i) => ok(JSON.stringify(got[i]) === JSON.stringify(c.want), `normRingLook ${JSON.stringify(c.look)} → ${JSON.stringify(got[i])}, want ${JSON.stringify(c.want)}`));
  const fresh = await p.evaluate(() => newRingStyle({ look: { formation: "row", position: "fixed", spot: { x: 0.1, y: 0.2 } }, sound: {}, hideCursor: false, pick: {} }).look);
  ok(!("position" in fresh) && !("spot" in fresh) && fresh.formation === "row", "a new ring (newRingStyle) starts at the cursor: " + JSON.stringify(fresh));
  // loading fills a ring's missing look keys from the template ringLook, but never position or spot (Cursor is position absent)
  const filled = await p.evaluate(() => normRing({ id: "x", pills: [], look: { formation: "row" } }, { ...S.settings, ringLook: { ...S.settings.ringLook, position: "fixed", spot: { x: 0.1, y: 0.2 }, magnet: false } }).look);
  ok(!("position" in filled) && !("spot" in filled) && filled.formation === "row" && filled.magnet === false, "a ring's look takes no position or spot from the template: " + JSON.stringify(filled));

  // Position shows only for a Row, Column or Square (FIXED_LAYOUTS)
  const form = async (name) => { await p.click(`${PANE} .lk-forms .mode-card:has-text('${name}')`); await settled(p); };
  ok((await p.locator(POS).count()) === 1 && !(await p.isVisible(POS)), "a Circle has no Position");
  for (const f of ["Hexagon", "Sphere"]) { await form(f); ok(!(await p.isVisible(POS)), f + " has no Position"); }
  for (const f of ["Row", "Column", "Square"]) { await form(f); ok(await p.isVisible(POS), f + " shows Position"); }
  const seg = p.locator(`${POS} .seg[aria-label="Position"] .seg-b`);
  ok((await seg.allTextContents()).join() === "Cursor,Fixed" && (await seg.nth(0).getAttribute("aria-checked")) === "true", "Position: Cursor | Fixed, at Cursor");
  ok(!(await p.isVisible(SPOT)), "Cursor: no Pick on screen…");

  await seg.nth(1).click();
  let s = await saved(p, (x) => mine(x).look.position === "fixed");
  ok(!!s && !("spot" in mine(s).look) && others(s).every((r) => !r.look || !("position" in r.look)), "Fixed is saved as the shown ring's look.position only, with no spot yet");
  ok(await p.isVisible(btn("Pick on screen…")), "Fixed shows Pick on screen…");
  await p.$eval(POS, (e) => e.scrollIntoView({ block: "center" }));
  await settled(p);
  await p.screenshot({ path: path.join(out, "ring-spot-pane.png") });

  // Pick on screen… → ringPlace with the ring as edited and its pills in ring order; Done (focused) and Cancel
  // (window.__hold: a ringPlaceEnd reaches the mock only on window.__release(), so its answer can be late)
  await p.evaluate(() => { window.__posts = []; const post = host.post; host.post = (m) => {
    window.__posts.push(JSON.parse(JSON.stringify(m)));
    if (window.__hold && m.op === "ringPlaceEnd") window.__release = () => post.call(host, m); else post.call(host, m);
  }; });
  const posts = (op) => p.evaluate((op) => window.__posts.filter((m) => m.op === op), op);
  await p.click(btn("Pick on screen…"));
  let [pl] = await posts("ringPlace");
  const want = await p.evaluate(() => ringOrder(curRing()).map((q) => q.id));
  ok(!!pl && !!pl.id && pl.ring.id === rid && pl.ring.look.formation === "square" && pl.ring.look.position === "fixed" && pl.pills.map((q) => q.id).join() === want.join(),
    "ringPlace sends the ring as edited and its pills in ring order: " + JSON.stringify(pl && { id: pl.id, ring: pl.ring.id, pills: pl.pills.map((q) => q.id) }));
  ok((await p.isVisible(btn("Done"))) && (await p.isVisible(btn("Cancel"))) && !(await p.isVisible(btn("Pick on screen…"))), "placing: Done and Cancel");
  ok(await p.locator(btn("Done")).evaluate((e) => e === document.activeElement && e.matches(".btn.primary")), "Done is the primary button and has the focus");
  await settled(p);
  await p.screenshot({ path: path.join(out, "ring-spot-placing.png") });

  // Done (Enter) → ringPlaceEnd save → ringPlaced: the spot saved on that ring only, the button back with the focus
  // (a second Enter before the answer, on Pick on screen…, starts nothing: the late ringPlaced still lands)
  await p.evaluate(() => { window.__hold = true; });
  await p.keyboard.press("Enter");
  let [end] = await posts("ringPlaceEnd");
  ok(!!end && end.id === pl.id && end.save === true, "Done posts ringPlaceEnd save: " + JSON.stringify(end));
  await p.keyboard.press("Enter");
  ok((await posts("ringPlace")).length === 1 && (await p.isVisible(btn("Pick on screen…"))), "Enter again while Done waits for its spot starts no new placing");
  await p.evaluate(() => { window.__hold = false; window.__release(); });
  s = await saved(p, (x) => !!mine(x).look.spot);
  ok(!!s && JSON.stringify(mine(s).look.spot) === '{"x":0.5,"y":0.25}' && mine(s).look.position === "fixed" && others(s).every((r) => !r.look || !("spot" in r.look)), "ringPlaced saves look.spot on that ring only: " + JSON.stringify(s && mine(s).look.spot));
  await until(p, (sel) => document.activeElement && document.activeElement.matches(sel), `${SPOT} button`, { what: "the focus back on Pick on screen…" });
  ok((await p.isVisible(btn("Pick on screen…"))) && !(await p.isVisible(btn("Done"))), "back to Pick on screen…, focused");

  // Cancel, Escape, Rondell's own cancel and leaving the pane change nothing
  const unchanged = async (what) => {
    await allSaved(p);
    const look = await p.evaluate(() => curRing().look);
    ok(JSON.stringify(look.spot) === '{"x":0.5,"y":0.25}' && look.position === "fixed" && (await p.isVisible(btn("Pick on screen…"))), what + " changes nothing: " + JSON.stringify(look.spot));
  };
  const ends = async () => (await posts("ringPlaceEnd")).map((m) => m.save).join();
  await p.click(btn("Pick on screen…"));
  await p.click(btn("Cancel"));
  ok((await ends()) === "true,false", "Cancel posts ringPlaceEnd without save: " + (await ends()));
  await unchanged("Cancel");
  await p.click(btn("Pick on screen…"));
  await p.locator(`${PANE} .lk-forms .mode-card`).first().focus();
  await p.keyboard.press("Escape");
  ok((await ends()) === "true,false,false", "Escape posts ringPlaceEnd without save: " + (await ends()));
  await unchanged("Escape");
  await p.evaluate(() => { window.rondellMock.placeCancel = true; });
  await p.click(btn("Pick on screen…"));
  await p.waitForSelector(btn("Pick on screen…"));
  ok((await ends()) === "true,false,false", "ringPlaceCancelled from Rondell: back to the button, nothing more posted");
  await unchanged("Rondell's cancel");
  await p.evaluate(() => { window.rondellMock.placeCancel = false; });
  await p.click(btn("Pick on screen…"));
  await p.click(".pane-tabs .seg-b:has-text('Add pill')");
  await until(p, () => window.__posts.filter((m) => m.op === "ringPlaceEnd").length === 4, null, { what: "ringPlaceEnd on leaving the pane" });
  ok((await ends()) === "true,false,false,false", "leaving the pane while placing posts ringPlaceEnd without save");
  await editTab(p);
  await p.waitForSelector(`${PANE} .lk`);
  await unchanged("Leaving the pane");

  // Reset keeps where it opens; a Circle hides Position and keeps both; Cursor drops position and keeps the spot
  await p.click(`${PANE} .lk-foot button:has-text('Reset')`);
  await unchanged("Reset");
  await form("Circle");
  ok(!(await p.isVisible(POS)) && !(await p.isVisible(SPOT)), "a Circle hides Position");
  s = await saved(p, (x) => mine(x).look.formation === "circle" && !!mine(x).look.spot);
  ok(!!s && mine(s).look.position === "fixed" && JSON.stringify(mine(s).look.spot) === '{"x":0.5,"y":0.25}', "and keeps position and spot saved");
  await form("Row");
  ok((await seg.nth(1).getAttribute("aria-checked")) === "true" && (await p.isVisible(btn("Pick on screen…"))), "back on a Row: Fixed, with its button");
  await seg.nth(0).click();
  s = await saved(p, (x) => mine(x).look.formation === "row" && !("position" in mine(x).look));
  ok(!!s && JSON.stringify(mine(s).look.spot) === '{"x":0.5,"y":0.25}' && !(await p.isVisible(SPOT)), "Cursor drops look.position, keeps look.spot");
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
