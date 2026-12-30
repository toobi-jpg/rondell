// Settings → About (settings/about.js): the version, the third-party licenses and Copy diagnostics, against the Settings
// page's mock host: node tests/about-page.test.js [screenshot dir]
const fs = require("fs");
const path = require("path");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const shots = process.argv[2] || path.join(__dirname, "out");
const page = "file://" + path.join(__dirname, "..", "settings", "index.html") + "#still=1";
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

(async () => {
  fs.mkdirSync(shots, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const p = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  p.on("pageerror", (e) => errors.push(e.message));
  const row = (name) => `.canvas .col > .sys-card .lrow:has(.nm:text-is('${name}'))`;
  await p.goto(page);
  await p.waitForSelector(".nav-rings");
  await p.click("#nav .nav-b:has-text('Settings')");
  await p.click("#nav .nav-ring:has-text('About')");
  await p.waitForSelector(row("Version"));

  ok((await p.textContent(".page-head h2")) === "About" && !(await p.$(".page-head button, .page-head svg")), "the header is the title only");
  ok((await p.textContent(`${row("Version")} .r`)) === "0.1.0", "the version Rondell loaded the page with");
  await p.screenshot({ path: path.join(shots, "about.png") });

  // The third-party licenses (builtinStatus' notices)
  await p.click(`${row("Third-party licenses")} button`);
  await p.waitForSelector(".modal pre.b-notices");
  ok((await p.textContent(".modal pre.b-notices")).includes("llama.cpp"), "Licenses opens the notices");
  await p.keyboard.press("Escape");
  await p.waitForSelector(".modal", { state: "detached" });

  // Copy diagnostics: diag::report's text (the mock's) onto the clipboard, then a toast
  await p.evaluate(() => Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (t) => { window.copied = t; } } }));
  await p.click(`${row("Diagnostics")} button:text-is('Copy diagnostics')`);
  await p.waitForSelector(".toast:has-text('Diagnostics copied')");
  ok((await p.evaluate(() => window.copied)) === (await p.evaluate(() => MOCK_DIAGNOSTICS)), "Copy diagnostics copies the report");

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
