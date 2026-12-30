// Right-click a pill (pills.js pillMenu): Copy command posts copyLaunch {kind: 'pill', name: label}, only for a pill with a
// label (rondell.exe --pill matches labels); a label another ring's pill shares warns.
// node tests/pill-menu-launch.test.js [out dir] 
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
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const { open } = settingsPage(browser, errors, out);
  const p = await open({ settings: settingsPage.stock() });
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await settled(p);
  await p.evaluate(() => { window.__posts = []; const post = host.post; host.post = (m) => { window.__posts.push(m); post(m); }; });
  const items = () => p.$$eval(".popup [role=menuitem]", (e) => e.map((x) => x.textContent.trim()));
  const launches = () => p.evaluate(() => window.__posts.filter((m) => m.op === "copyLaunch").map((m) => `${m.kind}:${m.name}`));
  const toastSays = (t) => p.isVisible(`.toast:has-text('${t}')`);
  const noToasts = () => p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
  const label = await p.evaluate(() => curRing().pills.find((q) => q.slot && q.label.trim()).label);
  const pill = await p.evaluate((l) => `.ring-stage .rpill[data-id="${curRing().pills.find((q) => q.label === l).id}"]`, label);

  // 1. A pill with a label: Copy command, before the separator (Remove's group)
  await p.click(pill, { button: "right" });
  ok((await items()).join() === "Edit,Replace…,Move to library,Copy command,Remove", "the pill menu lists Copy command before Remove: " + (await items()).join());
  await p.mouse.move(0, 0);
  await p.evaluate(() => { const d = document.createElement("div"); d.id = "shotLabel"; d.textContent = "Pill menu: Copy command";
    d.style.cssText = "position:fixed;left:12px;bottom:12px;z-index:99999;padding:4px 10px;border-radius:6px;background:#000c;color:#fff;font:600 13px sans-serif"; document.body.append(d); });
  await p.screenshot({ path: path.join(out, "launch-pill-menu.png") });
  await p.evaluate(() => document.getElementById("shotLabel").remove());
  await noToasts();
  await p.click(".popup [role=menuitem]:has-text('Copy command')");
  await settled(p);
  ok((await launches()).join() === `pill:${label}` && (await toastSays("Copied")), "Copy command posts copyLaunch {kind: pill, name: label} and says Copied: " + (await launches()).join());

  // 2. A label another ring's pill shares (trimmed, any case, as Rust's launch lookup): still copied, with a warning
  await p.evaluate((l) => { S.settings.rings.find((g) => g !== curRing()).pills[0].label = ` ${l.toUpperCase()} `; }, label);
  await noToasts();
  await p.click(pill, { button: "right" });
  await p.click(".popup [role=menuitem]:has-text('Copy command')");
  await settled(p);
  ok((await launches()).pop() === `pill:${label}` && (await toastSays("Another pill has this name")) && !(await toastSays("Copied")), "a shared label still copies, and warns");

  // 3. No label: no Copy command (--pill matches labels only)
  const id = await p.evaluate((l) => { const q = curRing().pills.find((x) => x.label === l); q.label = "  "; return q.id; }, label);
  await p.click(`.ring-stage .rpill[data-id="${id}"]`, { button: "right" });
  ok((await items()).join() === "Edit,Replace…,Move to library,Remove", "a pill with no label has no Copy command: " + (await items()).join());

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`pill-menu-launch: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
