// A row's or column's From the centre becomes an even gap of the same length (settings/state.js distanceToGap): the page's
// normalize judges every case of tests/fixtures/even-gap.json, the shared check with store.rs distance_to_gap; read again,
// nothing changes. Picking Row or Column in Edit ring drops the ring's hidden distance, so no later load turns it into gap.
// On the mock host.
// node tests/even-gap.test.js
const path = require("path");
const fs = require("fs");
const root = path.join(__dirname, "..");
const CASES = JSON.parse(fs.readFileSync(path.join(root, "tests", "fixtures", "even-gap.json"), "utf8")).cases;
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const { editTab, stock } = settingsPage;

(async () => {
  ok(CASES.length >= 10, "the shared cases are there");
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const { open, saved } = settingsPage(browser, errors, path.join(__dirname, "out"));
  const p = await open({ settings: stock() });

  for (const c of CASES) {
    const got = await p.evaluate((c) => {
      const ring = { id: "r", pills: c.slots.map((slot, i) => ({ id: "p" + i, slot, steps: [] })), ...(c.look ? { look: c.look } : {}) };
      const s = normalize({ rings: [ring], ...(c.ringLook ? { ringLook: c.ringLook } : {}) });
      const again = normalize(JSON.parse(JSON.stringify(s)));
      const sp = (l) => ({ gap: l.gap, distance: l.distance });
      return { ring: sp(s.rings[0].look), template: sp(s.ringLook), again: JSON.stringify([sp(again.rings[0].look), sp(again.ringLook)]) === JSON.stringify([sp(s.rings[0].look), sp(s.ringLook)]) };
    }, c);
    ok(JSON.stringify(got.ring) === JSON.stringify(c.want), `${c.name}: the page made ${JSON.stringify(got.ring)}`);
    if (c.wantTemplate) ok(JSON.stringify(got.template) === JSON.stringify(c.wantTemplate), `${c.name}: the template ${JSON.stringify(got.template)}`);
    ok(got.again, `${c.name}: read again, the same`);
  }
  const programs = await p.evaluate(() => S.settings.rings.find((r) => r.id === "programs").look);
  ok(programs.formation === "row" && programs.gap === 24 && programs.distance === 0, "the stock Programs row: gap 24, no distance: " + JSON.stringify(programs));

  // Nothing selected is a circle 15 px from the centre: picking Row saves it with distance 0, its gap as it was
  await p.click(".nav-rings .nav-ring:has-text('Nothing selected')");
  await editTab(p);
  await p.waitForSelector(".insp .lk");
  await p.click(".insp .lk-forms .mode-card:has-text('Row')");
  const s = await saved(p, (x) => x.rings.find((r) => r.id === "nothing").look.formation === "row");
  const look = s && s.rings.find((r) => r.id === "nothing").look;
  ok(!!look && look.distance === 0 && look.gap === 4, "picking Row drops the hidden distance, the gap kept: " + JSON.stringify(look));
  await p.click(".insp .lk-forms .mode-card:has-text('Circle')");
  ok((await p.inputValue(".insp .rl-field:has(label:text-is('From the centre')) input")) === "0", "back on Circle, From the centre reads 0");

  ok(!errors.length, "no page errors: " + errors.join("; "));
  await browser.close();
  console.log(`even-gap: ${n} checks passed`);
})().catch((e) => { console.error("FAIL: " + (e && e.stack || e)); process.exit(1); });
