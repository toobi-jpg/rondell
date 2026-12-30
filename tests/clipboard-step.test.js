// Clipboard history (steps.js STEPS.clipboard, clipboardClear; state.js normSteps; pills.js AUTO_ICONS, folderPill; editor.js
// ends): Add pill's Clipboard card (a click or a drag adds one Clipboard pill), the pane (Show as Panel or Ring, saved as show;
// Clear history: op clipboardClear, then the toast Cleared or Nothing to clear), a pill without show loading as Panel, its Try
// it line and a lane it ends. On the mock host (mock.js clipboardClear, mockTryStep).
// node tests/clipboard-step.test.js [out dir]  (clipboard-pane.png, clipboard-pane-show-as.png)
const path = require("path");
const fs = require("fs");
if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const { settled } = require("./lib/wait");
const out = process.argv[2] || path.join(__dirname, "out");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// the image's label, inside it (the CSP drops style attributes in markup: styles through the CSSOM)
const badge = (p, name) => p.evaluate((name) => {
  const b = document.createElement("div");
  b.className = "shot-badge";
  b.style.cssText = "position:fixed;left:16px;bottom:16px;z-index:999;padding:8px 14px;border-radius:999px;background:var(--pop);box-shadow:var(--pop-shadow);font:600 13.5px/1 var(--font);color:var(--t1)";
  b.textContent = name;
  document.body.appendChild(b);
}, name);
const shot = async (p, name, file) => {
  await p.mouse.move(0, 0);
  await badge(p, name);
  await p.screenshot({ path: path.join(out, file) });
  await p.evaluate(() => document.querySelectorAll(".shot-badge").forEach((b) => b.remove()));
};

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium);
  const errors = [];
  const { open, dropAt, saved } = settingsPage(browser, errors, out);
  // Pills from before Show as (no show) and with one this Rondell doesn't know: both load as Panel; a ring one stays
  const settings = settingsPage.stock();
  settings.rings.find((r) => r.id === "files").pills.push({ id: "p_clip_old", label: "Old clip", steps: [{ type: "clipboard" }] },
    { id: "p_clip_odd", label: "Odd clip", steps: [{ type: "clipboard", show: "grid" }] }, { id: "p_clip_ring", label: "Ring clip", steps: [{ type: "clipboard", show: "ring" }] });
  const p = await open({ settings }, false, { clock: true });
  await p.setViewportSize({ width: 1360, height: 900 });
  const loaded = await p.evaluate(() => ["p_clip_old", "p_clip_odd", "p_clip_ring"].map((id) => pillById(id).steps[0].show + ":" + folderPill(pillById(id))));
  ok(loaded.join() === "panel:false,panel:false,ring:true", "no show or an unknown one loads as Panel (no folder); Ring stays a folder: " + loaded.join());
  ok(await p.evaluate(() => savePayload().rings.flatMap((r) => r.pills).filter((x) => /^p_clip_/.test(x.id)).map((x) => x.steps[0].show).join()) === "panel,panel,ring", "and saves so");
  const last = () => p.evaluate(() => { const q = ringOrder(curRing()).at(-1); return q && { id: q.id, label: q.label, icon: q.icon, steps: q.steps }; });
  const onlyType = (steps) => steps.length === 1 && steps[0].type === "clipboard" && steps[0].show === "panel" && Object.keys(steps[0]).every((k) => ["type", "id", "show"].includes(k));
  const n0 = await p.evaluate(() => ringOrder(curRing()).length);

  // 1. The card: in Basics, after Bookmarks, with its icon
  await p.click(".pane-tabs .seg-b:has-text('Add pill')");
  const card = ".scard[data-k='clipboard'] .sc-main";
  ok(await p.$(card), "Basics has a Clipboard card");
  const basics = await p.$$eval("ul[aria-labelledby=shBasics] .scard", (e) => e.map((x) => x.dataset.k));
  ok(basics.indexOf("clipboard") === basics.indexOf("bookmarks") + 1, "the Clipboard card follows Bookmarks: " + basics.join());
  ok((await p.textContent(card)).trim() === "Clipboard" && (await p.$(`${card} svg.lic`)), "the card says Clipboard and has its icon");
  await shot(p, "Clipboard card", "clipboard-card.png");

  // 2. A click adds one Clipboard pill with the step and the card's icon; a drag adds one more
  await p.click(card);
  await settled(p);
  let q = await last();
  ok(q && q.label === "Clipboard" && q.icon === "paste-clipboard" && onlyType(q.steps), "a click adds a Clipboard pill: " + JSON.stringify(q));
  const ids = await p.evaluate(() => curRing().pills.map((x) => x.id));
  await dropAt(p, card, 0, -1);
  await settled(p);
  const dropped = await p.evaluate((ids) => curRing().pills.find((x) => !ids.includes(x.id)), ids);
  ok(dropped && dropped.label === "Clipboard" && onlyType(dropped.steps), "a drag adds one too: " + JSON.stringify(dropped));
  ok((await p.evaluate(() => ringOrder(curRing()).length)) === n0 + 2, "two pills added");
  ok(await p.evaluate((id) => autoIcon(pillById(id)) === "paste-clipboard" && !folderPill(pillById(id)), q.id), "Auto wears the clipboard icon; in the panel the pill is no folder");

  // 3. The pane: the description, Show as (Panel, Ring; Panel picked), then Clear history
  await p.evaluate((id) => openPill(id), q.id);
  await p.waitForSelector(".pill-panel .step-sum");
  await p.locator(".ed-steps > .steps > .step").first().locator(".step-main").first().click();
  await p.waitForSelector(".insp .step-body .clip-clear");
  ok((await p.textContent(".insp .ins-desc")).trim() === "Shows your recent copies to paste one.", "the pane's description");
  const body = await p.$$eval(".insp .step-body > *", (e) => e.filter((x) => !x.hidden && x.getClientRects().length).map((x) => x.tagName + ":" + x.textContent.trim()));
  ok(body.length === 2 && body[0].endsWith(":Show asPanelRing") && body[1] === "BUTTON:Clear history", "the pane holds Show as, then Clear history: " + JSON.stringify(body));
  ok(await p.$eval(".insp .step-body .clip-clear", (b) => b.matches("button.btn.sm") && b.type === "button"), "Clear history is the shared small button");
  const seg = ".insp .step-body .seg.clip-show";
  const picked = () => p.$$eval(`${seg} [role=radio]`, (e) => e.map((x) => x.textContent + "=" + x.getAttribute("aria-checked")).join());
  ok(await p.$eval(seg, (s) => s.getAttribute("role") === "radiogroup" && s.getAttribute("aria-label") === "Show as") && (await picked()) === "Panel=true,Ring=false",
    "Show as is the shared segmented control, Panel picked: " + (await picked()));
  await p.click(`${seg} [role=radio]:has-text('Ring')`);
  ok((await picked()) === "Panel=false,Ring=true" && await p.evaluate((id) => pillById(id).steps[0].show === "ring" && folderPill(pillById(id)), q.id), "Ring: show ring, the pill is a folder");
  ok((await saved(p, (s) => s.rings.flatMap((r) => r.pills).some((x) => x.id === q.id && x.steps[0].show === "ring"))) !== null, "show: ring is saved");
  await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
  await shot(p, "Show as", "clipboard-pane-show-as.png");
  await p.click(`${seg} [role=radio]:has-text('Panel')`);
  ok(await p.evaluate((id) => pillById(id).steps[0].show === "panel" && !folderPill(pillById(id)), q.id), "back to Panel: no folder");
  ok((await saved(p, (s) => s.rings.flatMap((r) => r.pills).some((x) => x.id === q.id && x.steps[0].show === "panel"))) !== null, "show: panel is saved");

  // 4. Try it: how many copies, never what
  await p.locator(".ed-steps > .steps > .step").last().locator(":scope > .step-head > .st-go").evaluate((b) => b.click());
  for (let k = 0; k < 3; k++) await p.clock.runFor(1000);
  await p.waitForFunction(() => !TRY.busy && !!TRY.res);
  await p.locator(".ed-steps > .steps > .step").first().locator(".step-main").first().click();
  await p.waitForSelector(".insp .try-trace .tt-t");
  const lines = await p.$$eval(".insp .try-trace .tt-t", (e) => e.map((x) => x.textContent));
  ok(lines.join("|") === "Would show 3 copies", "Try it: " + lines.join("|"));

  // 5. Clear history posts the op, then toasts Cleared (some went) or Nothing to clear (none)
  await p.evaluate(() => { window.__ops = []; const post = host.post; host.post = (m) => { window.__ops.push(m); return post.call(host, m); }; });
  const clear = async () => { await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove())); await p.click(".insp .step-body .clip-clear"); await p.waitForSelector(".toast"); return (await p.textContent(".toast")).trim(); };
  ok((await clear()) === "Cleared", "some cleared: the toast says Cleared");
  const ops = await p.evaluate(() => window.__ops.filter((m) => m.op === "clipboardClear"));
  ok(ops.length === 1 && typeof ops[0].id === "string" && Object.keys(ops[0]).join() === "op,id", "one clipboardClear with its id: " + JSON.stringify(ops));
  await p.evaluate(() => { window.rondellMock.clipboardCleared = 0; });
  ok((await clear()) === "Nothing to clear", "none cleared: the toast says Nothing to clear");
  ok(!(await p.$eval(".insp .step-body .clip-clear", (b) => b.disabled)), "the button is back after the reply");
  await shot(p, "Clipboard history pane", "clipboard-pane.png");

  // 6. It ends the pill: a lane ending in it doesn't flow back into the line
  const lanePill = await p.evaluate(() => {
    const g = curRing(), pill = normPill({ label: "Lane", input: "none", steps: [{ type: "if", source: "selection", test: "empty", yesSteps: [{ type: "clipboard" }], noSteps: [] }] });
    insertPill(g, pill);
    changed();
    return pill.id;
  });
  await p.evaluate((id) => openPill(id), lanePill);
  await p.waitForSelector(".ed-steps .lanes");
  const ends = await p.$$eval(".ed-steps .lanes > .lane", (e) => e.map((x) => x.dataset.side + "=" + x.dataset.ends));
  ok(ends.join() === "yes=true,no=false", "the lane ending in Clipboard history ends; the empty one flows on: " + ends.join());

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`clipboard-step: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
