// The stock rings on the Rings page: whole labels, an icon of its own on each pill, none over another. And the frozen 1.0.1
// rings (src/stock_1_0_1.json), which tell an untouched ring of a 1.0.1 settings file from a changed one, are the ones in
// tests/fixtures/settings-1.0.1.json, a settings file 1.0.1 wrote (store.rs reads it).
// node tests/stock-rings.test.js [out dir]
const fs = require("fs");
const path = require("path");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { FROZEN } = require("./lib/stock-rings");
const root = path.join(__dirname, "..");
const out = process.argv[2] || path.join(__dirname, "out");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const byId = (rings) => JSON.stringify(Object.fromEntries(rings.map((r) => [r.id, r]).sort((a, b) => (a[0] < b[0] ? -1 : 1))));

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const left = JSON.parse(fs.readFileSync(path.join(__dirname, "fixtures", "settings-1.0.1.json"), "utf8"));
  ok(byId(FROZEN.saved) === byId(left.file.rings), "the frozen saved rings are what 1.0.1's page wrote");
  ok(byId(FROZEN.saved) !== byId(FROZEN.shipped), "the page wrote them its own way");

  const browser = await require("./lib/browser").launch(chromium, { fast: true });
  try {
    // A fresh install's rings: no model, no key
    const now = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
    const q = await browser.newPage({ viewport: { width: 1200, height: 760 } });
    await q.addInitScript((d) => { window.rondellMock = { settings: d, defaults: d }; }, now);
    for (const id of ["text", "ai", "files", "nothing"]) {
      const { name, pills } = now.rings.find((r) => r.id === id);
      await q.goto("about:blank");
      await q.goto("file://" + path.join(root, "settings", "index.html") + `#still=1&page=rings&ring=${id}`);
      await q.waitForSelector(".ring-stage .rpill");
      const drawn = await q.$$eval(".ring-stage .rpill", (l) => l.map((e) => {
        const b = e.getBoundingClientRect(), t = e.querySelector(".rl"), i = e.querySelector("svg, img");
        return { box: [b.left, b.top, b.right, b.bottom], icon: i ? i.outerHTML : "", label: t ? t.textContent : "", cut: !!t && t.scrollWidth > t.clientWidth };
      }));
      ok(drawn.length === pills.length, `${name}: every pill is in the ring: ${drawn.length} of ${pills.length}`);
      ok(drawn.every((d) => !d.cut), `${name}: no label is cut: ${drawn.filter((d) => d.cut).map((d) => d.label)}`);
      ok(drawn.every((d) => d.icon) && new Set(drawn.map((d) => d.icon)).size === drawn.length, `${name}: each pill has an icon of its own`);
      const over = (a, b) => a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
      ok(drawn.every((a, i) => drawn.every((b, j) => i === j || !over(a.box, b.box))), `${name}: no pill lies over another`);
      await q.evaluate((t) => { const e = document.createElement("div"); e.textContent = t; e.style.cssText = "position:fixed;left:232px;top:146px;z-index:99;padding:4px 10px;border-radius:6px;background:#000c;color:#fff;font:600 13px var(--font)"; document.body.append(e); }, `${name}`);
      await q.screenshot({ path: path.join(out, `stock-rings-${id}.png`) });
    }
  } finally {
    await browser.close();
  }
  console.log(`${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
