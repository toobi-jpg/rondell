// A shared ring comes in by New ring's Paste tab (rings.js newRingDialog; pills.js readPaste, reviewPaste,
// addSharedRing), a shared pill by Add pill's Paste (pasteDialog): each dialog refuses the other kind with a line that says
// where it goes, and changes nothing. node tests/new-ring-paste.test.js [screenshot dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const { settled } = require("./lib/wait");
const out = process.argv[2];
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const J = JSON.stringify;

const hi = (label) => ({ label, steps: [{ type: "notify", text: "Hi" }] });
const RING = J({ rondellRing: 1, ring: { name: "Shared", pills: [hi("One"), { label: "Inner", steps: [{ type: "ring", ring: "s1" }] }] },
  subRings: [{ ref: "s1", name: "Inner", pills: [hi("Deep")] }] });
const RISKY = J({ rondellRing: 1, ring: { name: "Risky", pills: [{ label: "Run", steps: [{ type: "run", command: "blender.exe" }] }] } });
const PILL = J({ rondellPill: 3, pill: hi("Hey") });
const PILL_REFUSED = "That’s a pill. Paste it in Add pill.", RING_REFUSED = "That’s a ring. Paste it with New ring.";

(async () => {
  if (out) fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const { open, allSaved } = settingsPage(browser, errors, out || path.join(__dirname, "out"));
  const label = async (p, t) => p.evaluate((t) => { const d = document.createElement("div"); d.id = "shotLabel"; d.textContent = t; d.style.cssText = "position:fixed;left:12px;bottom:12px;z-index:99999;padding:4px 10px;border-radius:6px;background:#000c;color:#fff;font:600 13px sans-serif"; document.body.append(d); }, t);
  const shot = async (p, name, text) => { if (!out) return; await settled(p); await label(p, text); await p.screenshot({ path: path.join(out, name) }); await p.evaluate(() => document.getElementById("shotLabel").remove()); };

  const state = (p) => p.evaluate(() => JSON.stringify({ rings: S.settings.rings, rules: S.settings.rules }));
  const ringCount = (p) => p.evaluate(() => S.settings.rings.length);
  const modal = (p) => p.$(".backdrop:not(.out) .modal");
  const err = (p) => p.textContent(".backdrop:not(.out) .modal .pat-hint.bad");
  const create = (p) => p.$(".backdrop:not(.out) .modal-foot .btn:has-text('Create ring')");
  const addRing = (p) => p.$(".backdrop:not(.out) .modal-foot .btn:has-text('Add ring')");
  const primary = (p) => p.textContent(".backdrop:not(.out) .modal-foot .btn.primary");
  const openNewRing = async (p) => { await p.click("#nav button.nav-new"); await p.waitForSelector(".backdrop:not(.out) .modal .dd"); };
  const TABS = ".backdrop:not(.out) .modal .seg.fill.nr-tabs[role=radiogroup][aria-label='New ring from']";
  const tab = (p, t) => p.click(`${TABS} .seg-b:text-is('${t}')`);
  const pasteTab = async (p) => { await tab(p, "Paste"); await p.waitForSelector(".backdrop:not(.out) .modal .paste-in"); };
  const newTab = async (p) => { await tab(p, "New"); await p.waitForSelector(".backdrop:not(.out) .modal .dd"); };
  const focusOn = (p, sel) => p.waitForFunction((s) => !!document.activeElement && document.activeElement.matches(s), sel, { timeout: 2000 }).then(() => true, () => false);
  // a turn after what a key or click queued (the tab's focus hand-off is a 0 ms timer)
  const tick = (p) => p.evaluate(() => new Promise((r) => setTimeout(r, 0)));
  const openRing = async (p, name = "Text selected") => { await p.click(`#nav .nav-ring:has(.nl:text-is('${name}'))`); await settled(p); };
  const openAddPillPaste = async (p) => {
    if (!(await p.$(".sh-foot"))) await p.click(".pane-tabs .seg-b:has-text('Add pill')");
    await p.click(".sh-foot .btn:has-text('Paste')");
    await p.waitForSelector(".backdrop:not(.out) .modal .paste-in");
  };

  // 1. New ring from the nav: tabs New (on) and Paste first; New holds Name and Start from (Empty, then the copies), Paste
  // only the Text field; the primary follows the tab; each tab keeps what was typed
  const fieldLabels = (p) => p.$$eval(".backdrop:not(.out) .modal .field", (l) => l.map((f) => f.querySelector("label").textContent));
  let p = await open({ settings: settingsPage.stock() });
  await openNewRing(p);
  const tabs = await p.$$eval(`${TABS} [role=radio]`, (l) => l.map((x) => x.textContent + ":" + x.getAttribute("aria-checked")));
  ok(J(tabs) === J(["New:true", "Paste:false"]), "the tabs are New (on), then Paste: " + J(tabs));
  ok(await p.$eval(TABS, (e) => e === e.parentElement.firstElementChild && !!e.closest(".modal-body")), "the tabs come first in the sheet's body");
  ok(J(await fieldLabels(p)) === J(["Name", "Start from"]), "New holds Name, then Start from: " + J(await fieldLabels(p)));
  ok(await focusOn(p, ".modal input.input"), "focus starts in Name");
  ok((await primary(p)) === "Create ring" && await (await create(p)).isDisabled(), "the primary is Create ring, off while Name is blank");
  await p.click(".backdrop:not(.out) .modal .dd");
  const items = await p.$$eval(".popup [role=option]", (l) => l.map((x) => x.textContent.trim()));
  const names = await p.evaluate(() => S.settings.rings.map((g) => "Copy of " + (g.name || "Untitled ring")));
  ok(J(items) === J(["Empty", ...names]), "Start from: Empty, then a copy of each ring, and no Paste: " + J(items));
  await p.keyboard.press("Escape");
  await p.waitForSelector(".popup [role=option]", { state: "detached" });
  await p.fill(".backdrop:not(.out) .modal input.input", "Work");
  await pasteTab(p);
  ok(J(await p.$$eval(`${TABS} [role=radio]`, (l) => l.map((x) => x.getAttribute("aria-checked")))) === J(["false", "true"]), "a click turns Paste on");
  ok(await focusOn(p, ".modal .paste-in"), "and moves focus into the Text field");
  ok(!(await p.$(".backdrop:not(.out) .modal input.input")) && !(await p.$(".backdrop:not(.out) .modal .dd")), "Name and Start from are gone");
  ok(J(await fieldLabels(p)) === J(["Text"]), "the Text field is Paste's only field: " + J(await fieldLabels(p)));
  ok(await p.$eval(".backdrop:not(.out) .modal .paste-in", (e) => e.closest(".field").previousElementSibling?.matches(".nr-tabs")), "the tabs come right before it");
  ok((await primary(p)) === "Add ring" && !(await create(p)), "the primary reads Add ring: " + (await primary(p)));
  ok(await (await addRing(p)).isDisabled(), "Add ring is off while the text is blank");
  await p.fill(".modal .paste-in", "   ");
  ok(await (await addRing(p)).isDisabled(), "and while it is only spaces");
  ok(!(await p.$(".backdrop:not(.out) .modal a")), "the sheet has no link");
  // tabs keep what was typed; the primary relabels back
  await p.fill(".modal .paste-in", RING);
  await newTab(p);
  ok(await focusOn(p, ".modal input.input"), "a click on New moves focus into Name");
  ok((await p.inputValue(".backdrop:not(.out) .modal input.input")) === "Work", "New keeps the typed Name");
  ok((await primary(p)) === "Create ring" && !(await (await create(p)).isDisabled()), "the primary is Create ring again, on with the name");
  await pasteTab(p);
  // (the click's focus hand-off lands first, or it takes focus off the tabs after the arrow key)
  ok(await focusOn(p, ".modal .paste-in"), "a click on Paste moves focus into Text");
  ok((await p.inputValue(".backdrop:not(.out) .modal .paste-in")) === RING, "Paste keeps the pasted text");
  // arrow keys switch tabs and keep focus on them
  await p.focus(`${TABS} .seg-b:text-is('Paste')`);
  await p.keyboard.press("ArrowLeft");
  await tick(p);
  ok(await p.evaluate(() => document.activeElement.matches(".nr-tabs .seg-b.on") && document.activeElement.textContent === "New"), "ArrowLeft picks New, focus stays on the tab");
  ok(!!(await p.$(".backdrop:not(.out) .modal .dd")), "and shows New's fields");
  await p.close();

  // 2. A ring with a sub ring pasted there: it lands off, its sub ring too, the folder pill opens it, and it shows
  p = await open({ settings: settingsPage.stock() });
  let was = await p.evaluate(() => ({ n: S.settings.rings.length, ids: S.settings.rings.map((g) => g.id) }));
  await openNewRing(p);
  await pasteTab(p);
  await p.fill(".modal .paste-in", RING);
  ok(!(await (await addRing(p)).isDisabled()), "Add ring is on with text in");
  await p.click(".modal-foot .btn:has-text('Add ring')");
  await p.waitForSelector(".backdrop:not(.out) .modal", { state: "detached" });
  await settled(p);
  let got = await p.evaluate((ids) => {
    const added = S.settings.rings.filter((g) => !ids.includes(g.id));
    const top = added.find((g) => g.name === "Shared"), sub = added.find((g) => g.name === "Inner");
    return { n: S.settings.rings.length, added: added.map((g) => g.name), top, sub, shown: S.ringId, title: (document.querySelector(".rb-title") || {}).textContent };
  }, was.ids);
  ok(got.n === was.n + 2 && J(got.added.sort()) === J(["Inner", "Shared"]), "the ring and its sub ring are added, nothing else: " + J(got.added));
  ok(got.top.off === true, "the pasted ring is off: " + J(got.top.off));
  ok(got.sub.off === true, "its sub ring is off: " + J(got.sub.off));
  const folder = got.top.pills.find((x) => x.label === "Inner");
  ok(folder && folder.steps[0].type === "ring" && folder.steps[0].ring === got.sub.id, "the folder pill opens the new sub ring: " + J(folder));
  ok(got.shown === got.top.id && got.title === "Shared", "the new ring is the one shown: " + J([got.shown, got.title]));
  ok(await p.isVisible("#nav .nav-ring.sub:has(.nl:text-is('Inner'))"), "the sub ring is nested under it in the nav");
  await p.close();

  // 3. A ring with something to check: the same review as Add pill's had; Cancel adds nothing, Add anyway adds it off
  p = await open({ settings: settingsPage.stock() });
  let before = await state(p);
  await openNewRing(p);
  await pasteTab(p);
  await p.fill(".modal .paste-in", RISKY);
  await p.click(".modal-foot .btn:has-text('Add ring')");
  await p.waitForSelector(".modal-foot .btn:has-text('Add anyway')");
  ok((await p.textContent(".backdrop:not(.out) .modal-head h2")) === "Add this ring?", "the review asks about the ring");
  ok((await p.$$eval(".backdrop:not(.out) .warn-list li.hi", (l) => l.map((x) => x.textContent))).includes("Runs blender.exe"), "with its Run line");
  await p.click(".modal-foot .btn:has-text('Cancel')");
  await p.waitForSelector(".modal-foot .btn:has-text('Add anyway')", { state: "detached" });
  ok((await state(p)) === before, "Cancel on the review adds nothing");
  await openNewRing(p);
  await pasteTab(p);
  await p.fill(".modal .paste-in", RISKY);
  await p.click(".modal-foot .btn:has-text('Add ring')");
  await p.click(".modal-foot .btn:has-text('Add anyway')");
  await p.waitForFunction(() => S.settings.rings.some((g) => g.name === "Risky"));
  ok(await p.evaluate(() => S.settings.rings.find((g) => g.name === "Risky").off === true), "Add anyway adds it, off");
  await p.close();

  // 4. A pill in New ring's Paste: refused with where it goes, the dialog stays, nothing changes
  p = await open({ settings: settingsPage.stock() });
  before = await state(p);
  await openNewRing(p);
  await pasteTab(p);
  ok(await p.$eval(".modal .pat-hint.bad", (e) => e.hidden), "no error line before a try");
  await p.fill(".modal .paste-in", PILL);
  await p.click(".modal-foot .btn:has-text('Add ring')");
  await p.waitForSelector(".backdrop:not(.out) .modal .pat-hint.bad:not([hidden])");
  ok((await err(p)).trim() === PILL_REFUSED, "a pill is refused, saying where it goes: " + J(await err(p)));
  ok(await p.$eval(".backdrop:not(.out) .modal .pat-hint.bad", (e) => !!e.closest(".field") && !!e.closest(".field").querySelector(".paste-in")), "the error line sits in the Text field");
  ok(!!(await modal(p)) && (await p.textContent(".backdrop:not(.out) .modal-head h2")) === "New ring", "New ring stays open");
  ok((await state(p)) === before, "no ring is added and nothing changes");
  await p.close();

  // 5. Back to New: Name returns, and Create ring with a name still makes an empty ring
  p = await open({ settings: settingsPage.stock() });
  const n0 = await ringCount(p);
  await openNewRing(p);
  await pasteTab(p);
  await p.fill(".modal .paste-in", RING);
  await newTab(p);
  ok(!!(await p.$(".backdrop:not(.out) .modal input.input")) && !(await p.$(".backdrop:not(.out) .modal .paste-in")), "New puts Name back in the Text field's place");
  ok(await (await create(p)).isDisabled(), "Create ring is off with a blank name, whatever was pasted");
  await p.fill(".backdrop:not(.out) .modal input.input", "Work");
  ok(!(await (await create(p)).isDisabled()), "a name turns it on");
  await p.click(".modal-foot .btn:has-text('Create ring')");
  await p.waitForSelector(".backdrop:not(.out) .modal", { state: "detached" });
  got = await p.evaluate(() => ({ n: S.settings.rings.length, g: S.settings.rings.find((g) => g.name === "Work"), shared: S.settings.rings.some((g) => g.name === "Shared") }));
  ok(got.n === n0 + 1 && got.g && got.g.pills.length === 0 && !got.shared, "one empty ring named Work, nothing from the pasted text: " + J(got));
  await p.close();

  // 6. A ring in Add pill's Paste (and Edit ring's Paste…): refused, the dialog stays; no ring, pill or rule changes
  p = await open({ settings: settingsPage.stock() });
  await openRing(p);
  before = await state(p);
  await openAddPillPaste(p);
  ok((await p.textContent(".backdrop:not(.out) .modal-head h2")) === "Paste a pill", "Add pill's dialog is for a pill");
  await p.fill(".modal .paste-in", RING);
  await p.click(".modal-foot .btn:has-text('Add it')");
  await p.waitForSelector(".backdrop:not(.out) .modal .pat-hint.bad svg");
  ok((await err(p)).trim() === RING_REFUSED, "a ring is refused, saying where it goes: " + J(await err(p)));
  ok(!!(await modal(p)) && (await p.textContent(".backdrop:not(.out) .modal-head h2")) === "Paste a pill", "Paste a pill stays open");
  ok((await state(p)) === before, "the rings, every ring's pills and the rules are unchanged");
  await p.click(".modal-foot .btn:has-text('Cancel')");
  await p.waitForSelector(".paste-in", { state: "detached" });
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.click(".lk-ring button:has-text('Paste…')");
  await p.waitForSelector(".backdrop:not(.out) .modal .paste-in");
  await p.fill(".modal .paste-in", RING);
  await p.click(".modal-foot .btn:has-text('Add it')");
  await p.waitForSelector(".backdrop:not(.out) .modal .pat-hint.bad svg");
  ok((await err(p)).trim() === RING_REFUSED && (await state(p)) === before, "Edit ring's Paste… refuses it the same way: " + J(await err(p)));
  // a broken ring (11 pills where its layout holds 10) gets the same line, not the ring reader's own error
  await p.$eval(".backdrop:not(.out) .modal .pat-hint.bad", (e) => { e.textContent = ""; });
  await p.fill(".modal .paste-in", J({ rondellRing: 1, ring: { name: "Big", pills: Array.from({ length: 11 }, (_, i) => hi("P" + i)) } }));
  await p.click(".modal-foot .btn:has-text('Add it')");
  await p.waitForSelector(".backdrop:not(.out) .modal .pat-hint.bad svg");
  ok((await err(p)).trim() === RING_REFUSED && (await state(p)) === before, "a broken ring is refused the same way: " + J(await err(p)));
  await p.close();

  // 7. A pill in Add pill's Paste still lands in the ring shown
  p = await open({ settings: settingsPage.stock() });
  await openRing(p);
  was = await p.evaluate(() => ({ n: S.settings.rings.length, pills: curRing().pills.length, id: curRing().id }));
  await openAddPillPaste(p);
  await p.fill(".modal .paste-in", PILL);
  await p.click(".modal-foot .btn:has-text('Add it')");
  await p.waitForSelector("#pillName");
  got = await p.evaluate((id) => ({ n: S.settings.rings.length, pills: ringById(id).pills.length, last: ringById(id).pills.at(-1).label }), was.id);
  ok(got.n === was.n && got.pills === was.pills + 1 && got.last === "Hey", "the pill joins the ring shown, no ring is made: " + J([was, got]));
  await p.close();

  // 8. With no rings, the page's New ring button pastes one too
  p = await open({ settings: Object.assign(settingsPage.stock(), { rings: [], rules: [] }) });
  await p.click(".rings-empty .btn");
  await p.waitForSelector(".backdrop:not(.out) .modal .dd");
  await pasteTab(p);
  await p.fill(".modal .paste-in", RING);
  await p.click(".modal-foot .btn:has-text('Add ring')");
  await p.waitForFunction(() => S.settings.rings.length === 2);
  await settled(p);
  ok((await p.textContent(".rb-title")) === "Shared", "the pasted ring shows: " + (await p.textContent(".rb-title")));
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await p.close();

  // Renders
  if (out) {
    p = await open({ settings: settingsPage.stock() });
    await p.setViewportSize({ width: 1360, height: 900 });
    await openRing(p);
    await openNewRing(p);
    await focusOn(p, ".modal input.input");
    await shot(p, "new-ring-paste-list.png", "New ring, New tab");
    await pasteTab(p);
    await p.fill(".modal .paste-in", RING);
    await p.$eval(".modal .paste-in", (e) => { e.scrollTop = 0; });
    await shot(p, "new-ring-paste-paste.png", "New ring, Paste tab with ring text");
    await p.fill(".modal .paste-in", PILL);
    await p.click(".modal-foot .btn:has-text('Add ring')");
    await p.waitForSelector(".backdrop:not(.out) .modal .pat-hint.bad:not([hidden])");
    await shot(p, "new-ring-paste-pill-refused.png", "New ring refuses a pill");
    await p.fill(".modal .paste-in", RING);
    await p.click(".modal-foot .btn:has-text('Add ring')");
    await p.waitForSelector(".backdrop:not(.out) .modal", { state: "detached" });
    await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
    await shot(p, "new-ring-paste-landed.png", "Pasted ring, off, sub ring");
    await openRing(p);
    await openAddPillPaste(p);
    await p.fill(".modal .paste-in", RING);
    await p.click(".modal-foot .btn:has-text('Add it')");
    await p.waitForSelector(".backdrop:not(.out) .modal .pat-hint.bad svg");
    await shot(p, "new-ring-paste-ring-refused.png", "Add pill refuses a ring");
    ok(errors.length === 0, "no page errors in the renders: " + errors.join(" | "));
    await p.close();
  }

  await browser.close();
  console.log(`new-ring-paste: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
