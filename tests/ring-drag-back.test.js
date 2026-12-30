// The Settings ring editor around dragging a pill (docs/ring-editor.md "Dragging a pill"): a pill that opens
// at once (Blank, a card that opens, Duplicate, Paste) is on the ring when Back returns to it, Replace… and the quick tap's
// shelf don't follow you into another ring.
// node tests/ring-drag-back.test.js [out dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { until, answerLeave } = require("./lib/wait");
const { opener, CARD } = require("./lib/ring-drag");
const out = process.argv[2] || path.join(__dirname, "out");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium);
  const errors = [];
  const open = opener(browser, errors);
  let p;

  // 13. A pill that opens at once (Blank, a card that opens, Paste, Duplicate) is on the ring when Back
  // returns to it; Replace… doesn't carry into another ring
  p = await open();
  const count = () => p.$$eval(".ring-stage .rpill", (e) => e.length);
  const c0 = await count();
  await p.click(".sh-foot button:has-text('Blank')");
  await p.waitForSelector("#pillName");
  ok(!(await p.$(".ring-stage")), "Blank: the new pill's editor fills the page");
  await p.click(".ed-back");
  await p.waitForSelector(".ring-stage");
  ok((await count()) === c0 + 1, "Blank: the new pill is on the ring");
  await p.click(CARD("rewrite"), { position: { x: 20, y: 10 } });
  await p.waitForSelector("#pillName");
  await p.click(".ed-back");
  await p.waitForSelector(".ring-stage");
  ok((await count()) === c0 + 2, "Rewrite (opens at once): on the ring");
  await p.click(".ring-stage .rpill >> nth=0");
  await p.waitForSelector("#pillName");
  await p.click(".pill-panel .ed-acts button:has-text('Duplicate')");
  await p.waitForFunction(() => /copy$/.test(document.querySelector("#pillName").value));   // (the copy's editor is open)
  await p.click(".ed-back");
  await p.waitForSelector(".ring-stage");
  ok((await count()) === c0 + 3, "Duplicate: the copy is on the ring");
  const shared = JSON.stringify({ rondellPill: 3, pill: { label: "Pasted", icon: "feather", steps: [{ type: "copy" }] }, models: [] });
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.click(".lk-ring button:has-text('Paste…')");
  await p.fill(".modal textarea", shared);
  await p.click(".modal .btn.primary:has-text('Add it')");
  await p.waitForSelector("#pillName");
  await p.click(".ed-back");
  await p.waitForSelector(".ring-stage");
  ok((await count()) === Math.min(10, c0 + 4) && (c0 + 4 > 10 ||await p.isVisible(".ring-stage .rpill:has-text('Pasted')")), "Paste: on the ring");
  await p.close();

  // Replace… on one ring, then another ring: the second shows its tabs, and a card adds a plain pill (not a replace)
  p = await open();
  await p.click(".ring-stage .rpill >> nth=0", { button: "right" });
  await p.click(".popup .opt:has-text('Replace')");
  ok((await p.textContent(".pane-head h2")) === "Replace", "Replace… is open");
  await p.click(".nav-rings .nav-ring:has-text('Nothing selected')");
  ok(await p.isVisible(".pane-tabs") && !(await p.$(".pane-head")), "another ring shows the tabs, not Replace");
  const nBefore = await count();
  await p.click(CARD("ask_noweb"), { position: { x: 20, y: 10 } });
  await until(p, (k) => document.querySelectorAll(".ring-stage .rpill").length === k, nBefore + 1, { what: "the card's pill on the ring" });
  ok((await count()) === nBefore + 1, "and a card adds a pill there");
  await p.click(".nav-rings .nav-ring:has-text('Text')"); await answerLeave(p);
  await p.click(".tap-p");
  await p.click(".popup .opt:has-text('New tap pill')");
  ok((await p.textContent(".pane-head h2")) === "Quick tap", "the quick tap's shelf is open");
  await p.click(".nav-rings .nav-ring:has-text('Nothing selected')");
  ok(await p.isVisible(".pane-tabs") && !(await p.$(".pane-head")), "and it doesn't follow you to another ring either");
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
