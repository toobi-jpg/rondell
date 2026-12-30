// An app picked in a rule or Not in (rings.js appLead) wears its icon in the ring's sentence and the Opens when pane: an
// open one's own, else its program's asked by an installed one's run value (an exe name alone may not be found), else by
// the exe's name. The app lists are asked once, as the sentence first shows an app, and the glyphs swap when they come.
// node tests/app-icons.test.js [out dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const { settled, poll } = require("./lib/wait");
const out = process.argv[2] || path.join(__dirname, "out");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const { open } = settingsPage(browser, errors, out);
  // (Text: its stock rule in VS Code (installed, not open), a words rule in krita (neither), never in Chrome (open);
  // the mock's program icons never come, so a glyph keeps what it asked by)
  const set = settingsPage.stock();
  set.rings.find((g) => g.id === "text").notApps = ["chrome.exe"];
  const i = set.rules.findIndex((r) => r.id === "rule_text");
  set.rules[i].apps = ["code.exe"];
  set.rules.splice(i + 1, 0, { id: "r_krita", when: "contains", values: ["todo"], apps: ["krita.exe"], ring: "text" });
  const p = await open({ settings: set, programIcon: null });
  ok(await p.evaluate(() => progLists === null), "no app lists before a ring shows an app");
  await p.evaluate(() => { const post = host.post; window.__ops = []; host.post = (m) => { window.__ops.push(m); return post.call(host, m); }; });

  await p.click('#nav .nav-ring[data-key="ring:text"]');
  await p.click(".when-edit");
  await settled(p);
  await poll(() => p.evaluate(() => !!progLists && !progLists.pending), { what: "the app lists" });
  await settled(p);
  ok((await p.evaluate(() => __ops.filter((m) => m.op === "programs").length)) === 1, "the app lists asked once for the sentence and the pane");

  const code = "c:\\users\\you\\appdata\\local\\programs\\microsoft vs code\\code.exe";
  const progs = (sel) => p.$$eval(`${sel} [data-prog]`, (gs) => gs.map((g) => g.dataset.prog));
  const said = await progs(".when .when-t");
  ok(said.includes(code), "the sentence's VS Code glyph swapped to its installed program's: " + said.join(", "));
  ok(said.includes("krita.exe"), "an app neither open nor installed asks by its exe's name: " + said.join(", "));
  ok(!said.includes("code.exe"), "no glyph left asking by VS Code's exe name: " + said.join(", "));
  ok(await p.$eval(".when .when-t", (t) => [...t.querySelectorAll(".when-ico img")].some((im) => im.src.includes("%234285f4"))), "Chrome (open) wears its own icon in the sentence");
  ok(await p.$eval(".when-pane .when-not .apps-b", (b) => !!b.querySelector("img") && b.querySelector("img").src.includes("%234285f4")), "the Not in chip wears Chrome's own icon");

  // the rule's App chip, painted after the lists came: its program's at once
  const sum = ".when-rule[data-rule='rule_text'] .when-sum";
  if ((await p.getAttribute(sum, "aria-expanded")) !== "true") { await p.click(sum); await settled(p); }
  const chip = await progs(".when-rule[data-rule='rule_text'] .apps-b");
  ok(chip.length === 1 && chip[0] === code, "the rule's App chip asks by VS Code's run value: " + chip.join(", "));
  ok((await p.evaluate(() => __ops.filter((m) => m.op === "programs").length)) === 1, "opening a rule asks for no lists again");

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`app-icons: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
