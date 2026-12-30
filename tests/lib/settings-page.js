// The Settings page on the mock host for the tests of Settings: open it (collecting the saves and the other lines
// the mock host logs), wait for a save, the shelf's cards, a drag onto the ring and the window-sized screenshot
const path = require("path");
const { poll, settled, flushSave } = require("./wait");
const { withOldRings, oldStock } = require("./stock-rings");

const root = path.join(__dirname, "..", "..");
const page = "file://" + path.join(root, "settings", "index.html") + "#still=1";
const goSection = async (p, name) => { await p.click("#nav .nav-b:has-text('Settings')"); await p.click(`#nav .nav-ring:has-text('${name}')`); };   // Settings → a section
const openStep = async (p, sel) => { const m = p.locator(sel).first(); if ((await m.getAttribute("aria-expanded")) !== "true") await m.click(); };   // the first step opens with the pill
const pillIn = (s, label) => s.rings.flatMap((r) => r.pills).find((x) => x.label === label);
// A ring's pills in ring order, as saved: clockwise by slot
const CLOCKWISE = JSON.parse(require("fs").readFileSync(path.join(root, "tests", "fixtures", "ring-caps.json"), "utf8")).slots;   // (base.js CLOCKWISE)
const order = (s, id) => s.rings.find((r) => r.id === id).pills.filter((x) => x.slot).sort((a, b) => CLOCKWISE.indexOf(a.slot) - CLOCKWISE.indexOf(b.slot)).map((x) => x.label);
// The ring's look and settings are the pane's Edit ring tab (it stays picked until Add pill is)
const editTab = async (p) => { if (!(await p.$(".insp .lk"))) await p.click(".pane-tabs .seg-b:has-text('Edit ring')"); };
// The stock settings (Rondell.defaults.json) with 1.0.1's rings, whose pills these tests move and edit: a fresh copy
const stock = () => withOldRings(JSON.parse(require("fs").readFileSync(path.join(root, "Rondell.defaults.json"), "utf8")));
// Ring `id` of settings s cut to the pills `keep` (ids; its quick tap stays) and made plain: on the global look, with no pick or
// sound of its own, labels shown (a pill with none named after its id: empty_prev "Prev"). For a check that measures a stock ring.
const plainRing = (s, id, keep) => {
  const r = s.rings.find((x) => x.id === id);
  r.pills = r.pills.filter((q) => keep.includes(q.id) || q.id === r.tap);
  for (const q of r.pills) if (!q.label) q.label = q.id.replace(/^[^_]*_(.)/, (_, c) => c.toUpperCase());
  delete r.look; delete r.pick; delete r.sound; delete r.iconsOnly;
  return s;
};

module.exports = (browser, errors, out) => {
  // mock: window.rondellMock (on the 1.0.1 rings unless it has settings)
  const open = async (mock, live, { clock = false } = {}) => {   // live: with animations on (no #still=1); clock: the page's clock installed first
    const p = await browser.newPage({ viewport: { width: 1160, height: 760 } });
    p.on("pageerror", (e) => errors.push(e.message));
    p.__saves = [];
    p.__logs = [];
    p.__reading = 0;   // saves logged and not read yet
    p.on("console", async (m) => {
      // a save logged as the page closes can't be read any more: skip it rather than crash the run
      if (m.text().startsWith("[mock host] save")) { p.__reading++; const v = await m.args()[1].jsonValue().catch(() => undefined); if (v !== undefined) p.__saves.push(v); p.__reading--; }
      else if (m.text().startsWith("[mock host]")) p.__logs.push(m.text());
    });
    if (clock) await p.clock.install();
    p.__clock = clock;
    await p.addInitScript((o) => { window.rondellMock = o; }, { settings: oldStock(), ...mock });
    await p.goto(live ? page.replace("#still=1", "") : page);
    await p.waitForSelector(".nav-rings, .pill-panel");
    return p;
  };
  // The last save that passes test, or null when none comes: a pending edit is saved at once (flushSave) instead of after
  // the page's 400 ms debounce
  const saved = (p, test) => poll(async () => { await flushSave(p); return p.__saves.filter(test).at(-1); }, { what: "a save: " + test }).catch(() => null);
  // Before a check that something wasn't saved: the page settled, an edit still pending saved now, every logged save read
  const allSaved = async (p) => {
    await settled(p);
    await flushSave(p);
    await p.evaluate(() => 0);
    await poll(() => !p.__reading, { what: "the logged saves read" });
  };
  // The Add pill tab is always there (back from an editor or Replace): a card adds its
  // pill at the ring's end, the Ring card a ring pill
  const openAdd = async (p) => {
    if (await p.$(".insp .pane-back, .ed-back")) await p.click(".insp .pane-back, .ed-back");
    if (!(await p.$(".search"))) await p.click(".pane-tabs .seg-b:has-text('Add pill')");
  };
  const addCard = async (p, sel) => {
    await openAdd(p);
    await p.click(sel);
  };
  const addPill = (p, title) => addCard(p, `.sc-main:has-text('${title}')`);
  // (the Ring card lists Empty, copies and links: Empty is the new empty ring)
  const addRing = async (p) => { await addCard(p, ".scard[data-k='folder'] .sc-main"); await p.click(".popup [role=menuitem]:has-text('Empty')"); };
  // A drag from `from` (a shelf card or a ring pill) dropped on the ring at a point (dx, dy) × 120 px from its centre, or
  // on the quick tap's slot under the ring (on = ".tap-p")
  // (real mouse input: press on it, move, let go; the page runs with #still=1, so the drop lands at once). The page takes
  // no click for 80 ms after a drop (pills.js dragBegin: the click that follows a drag isn't one): the page's clock,
  // installed by open(…, { clock: true }), is run past that, so the next click counts however fast it comes
  const dropAt = async (p, from, dx, dy, on = ".ring-stage") => {
    if (!p.__clock) throw new Error("dropAt needs a page opened with { clock: true }");
    const a = await p.locator(from).boundingBox(), st = await p.locator(".ring-stage").boundingBox(), k = st.width / (await p.$eval(".ring-stage", (e) => e.offsetWidth));
    let to = { x: st.x + st.width / 2 + dx * 120 * k, y: st.y + st.height / 2 + dy * 120 * k };
    if (on === ".tap-p") { const t = await p.locator(".tap-p").boundingBox(); to = { x: t.x + t.width / 2, y: t.y + t.height / 2 }; }
    await p.mouse.move(a.x + 20, a.y + 10);
    await p.mouse.down();
    await p.mouse.move(to.x, to.y, { steps: 8 });
    await p.mouse.up();
    await p.clock.runFor(80);
  };
  // The pane's screenshots are the window's size (1360 x 900); the page here runs at 1160 x 760
  const shotWin = async (p, name, w = 1360, h = 900, between) => {
    const v = p.viewportSize();
    await p.setViewportSize({ width: w, height: h });
    await settled(p);   // the ring refits to the window (a ResizeObserver)
    if (between) await between();
    await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
    await p.mouse.move(0, 0);
    await p.screenshot({ path: path.join(out, name) });
    await p.setViewportSize(v);
    await settled(p);
  };
  return { open, saved, allSaved, addCard, addPill, addRing, dropAt, shotWin };
};
Object.assign(module.exports, { page, goSection, openStep, pillIn, CLOCKWISE, order, editTab, stock, plainRing });
