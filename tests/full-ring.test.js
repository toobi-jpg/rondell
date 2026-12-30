// A full ring never loses a pill: every way a new pill comes (Build with agent's Apply, Paste, Duplicate, a shelf card)
// offers the library instead (pills.js offerLibrary), Undo of a delete or a move keeps it in the library, the quick tap
// it replaces goes into the ring (retireTap), and a file with a pill left out of reach loads it into the library
// (state.js normalize). node tests/full-ring.test.js [screenshot dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const { withOldRings } = require("./lib/stock-rings");
const { settled } = require("./lib/wait");
const out = process.argv[2] || path.join(__dirname, "out");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const DEF = withOldRings(JSON.parse(fs.readFileSync(path.join(__dirname, "..", "Rondell.defaults.json"), "utf8").replace(/^﻿/, "")));
const SLOTS = JSON.parse(fs.readFileSync(path.join(__dirname, "fixtures", "ring-caps.json"), "utf8")).slots;   // (base.js CLOCKWISE)

// the defaults with the Text ring full (10 pills: a circle's cap) and a Google key for the builder; extra: pills to add to Text after
function fullSettings(extra = []) {
  const s = JSON.parse(JSON.stringify(DEF)), text = s.rings.find((r) => r.id === "text");
  while (text.pills.length < 10) text.pills.push(Object.assign(JSON.parse(JSON.stringify(text.pills[0])), { id: "pad" + text.pills.length, label: "Pad " + text.pills.length }));
  text.pills.forEach((x, i) => { x.slot = SLOTS[i]; });
  text.pills.push(...extra);
  s.providers.google = { keySource: "env", env: "GEMINI_API_KEY", key: "" };
  return s;
}

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const { open, saved } = settingsPage(browser, errors, out);
  const st = (p) => p.evaluate(() => { const t = S.settings.rings.find((r) => r.id === "text"); return { n: ringOrder(t).length, all: t.pills.length, labels: t.pills.map((x) => x.label), tap: t.tap, lib: S.settings.library.pills.map((x) => x.label) }; });
  const toasts = (p) => p.$$eval(".toast", (l) => l.map((x) => x.textContent));
  const clearToasts = (p) => p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
  const modalTitle = (p) => p.textContent(".modal-head h2");
  const label = async (p, t) => p.evaluate((t) => { const d = document.createElement("div"); d.id = "shotLabel"; d.textContent = t; d.style.cssText = "position:fixed;left:12px;bottom:12px;z-index:99999;padding:4px 10px;border-radius:6px;background:#000c;color:#fff;font:600 13px sans-serif"; document.body.append(d); }, t);

  // 1. Build with agent on a full ring: Apply asks to save it to the library; Cancel keeps the draft; Save to library
  // leaves the ring as it was, the pill in the library, and the toast says so
  let p = await open({ settings: fullSettings() }, false, { clock: true });
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await p.fill(".ag-in", "translate to German");
  await p.press(".ag-in", "Enter");
  await p.clock.runFor(600);
  await p.waitForSelector(".ag-draft");
  await p.click(".ag-apply");
  await p.clock.runFor(100);
  ok((await modalTitle(p)) === "The ring is full" && (await p.$$eval(".modal-foot .btn", (b) => b.map((x) => x.textContent))).join() === "Cancel,Save to library",
    "Apply on a full ring asks: Cancel, Save to library");
  ok((await p.textContent(".modal-body")).includes("“To German” doesn’t fit"), "the dialog names the pill");
  await p.setViewportSize({ width: 1360, height: 900 });
  await p.clock.runFor(400);
  await label(p, "Build with agent → Apply on a full ring");
  await p.screenshot({ path: path.join(out, "full-ring-apply.png") });
  await p.evaluate(() => document.getElementById("shotLabel").remove());
  await p.click(".modal-foot .btn:has-text('Cancel')");
  await p.clock.runFor(300);
  ok(await p.isVisible(".ag-draft") && (await p.inputValue("#pillName")) === "To German" && (await st(p)).n === 10, "Cancel keeps the draft open, the ring unchanged");
  await p.click(".ag-apply");
  await p.clock.runFor(100);
  await clearToasts(p);
  await p.click(".modal-foot .btn:has-text('Save to library')");
  await p.clock.runFor(300);
  let s = await st(p);
  ok(s.n === 10 && s.all === 10 && !s.labels.includes("To German") && s.lib.join() === "To German", "saved to the library; the ring is as it was: " + JSON.stringify(s));
  ok(await p.isVisible(".ring-stage") && !(await p.$(".ag-draft")), "back on the ring, no draft");
  let t = await toasts(p);
  ok(t.length === 1 && t[0].startsWith("Saved “To German” to the library: the ring is full"), "one truthful toast: " + JSON.stringify(t));
  let sv = await saved(p, (x) => x.library.pills.some((q) => q.label === "To German"));
  ok(sv && !sv.rings.find((r) => r.id === "text").pills.some((q) => q.label === "To German"), "the file has it in the library, not in the ring");

  // 2. A shelf card's click: the same offer; the Ring card and a library card are refused (no orphan ring)
  await clearToasts(p);
  await p.click(".sc-main:has-text('Formal')");
  await p.clock.runFor(100);
  ok((await modalTitle(p)) === "The ring is full", "a card's click on a full ring offers the library");
  await p.click(".modal-foot .btn:has-text('Save to library')");
  await p.clock.runFor(300);
  s = await st(p);
  ok(s.n === 10 && s.lib.join() === "To German,Formal", "the card's pill is in the library: " + s.lib);
  const rings = await p.evaluate(() => S.settings.rings.length);
  await clearToasts(p);
  await p.click(".scard[data-k='folder'] .sc-main");
  await p.click(".popup [role=menuitem]:has-text('Empty')");
  await p.clock.runFor(100);
  ok(!(await p.$(".modal")) && (await p.evaluate(() => S.settings.rings.length)) === rings && (await toasts(p))[0].startsWith("The ring is full"), "the Ring card on a full ring: refused, no ring made");
  await clearToasts(p);
  await p.click(".sh-list ul[aria-labelledby='shLib'] .sc-main >> nth=0");
  await p.clock.runFor(100);
  ok(!(await p.$(".modal")) && (await st(p)).lib.length === 2 && (await toasts(p))[0].startsWith("The ring is full"), "a library card on a full ring: refused, the library as it was");

  // 3. Paste on a full ring: the same offer
  await clearToasts(p);
  const share = await p.evaluate(() => pillShareText(S.settings.rings.find((r) => r.id === "text").pills[0]));
  await p.click(".sh-foot .btn:has-text('Paste')");
  await p.fill(".paste-in", share.replace(/"label": "[^"]*"/, '"label": "Pasted"'));
  await p.click(".modal-foot .btn:has-text('Add it')");
  await p.clock.runFor(200);
  ok((await modalTitle(p)) === "The ring is full", "Paste on a full ring offers the library");
  await p.click(".modal-foot .btn:has-text('Save to library')");
  await p.clock.runFor(300);
  s = await st(p);
  ok(s.n === 10 && s.all === 10 && s.lib.at(-1) === "Pasted" && (await toasts(p)).some((x) => x.startsWith("Saved “Pasted” to the library")), "the pasted pill went to the library: " + JSON.stringify(s));

  // 4. Duplicate on a full ring: the copy goes to the library
  await p.click(".ring-stage .rpill >> nth=0");
  await p.waitForSelector("#pillName");
  const first = await p.inputValue("#pillName");
  await p.click(".ed-acts button:has-text('Duplicate')");
  await p.clock.runFor(100);
  ok((await modalTitle(p)) === "The ring is full", "Duplicate on a full ring offers the library");
  await p.click(".modal-foot .btn:has-text('Save to library')");
  await p.clock.runFor(300);
  s = await st(p);
  ok(s.all === 10 && s.lib.at(-1) === first + " copy", "the copy is in the library: " + s.lib);
  // Take out of the ring: only for a pill a shortcut or the quick tap still reaches
  ok(!(await p.isVisible(".ed-acts button:has-text('Take out of the ring')")), "no Take out of the ring for a pill with no shortcut");
  await p.evaluate(() => { pillById(S.pillId).hotkey = "^!F9"; renderPage(); });
  ok(await p.isVisible(".ed-acts button:has-text('Take out of the ring')"), "with a shortcut it can leave the ring");
  await p.evaluate(() => { delete pillById(S.pillId).hotkey; renderPage(); });
  await p.click(".ed-back");

  // 5. Undo of a delete once the ring is full again: nothing changes (no library copy Ctrl+Z or Discard couldn't take
  // back); the Undo waits in a toast of its own until there is room
  await clearToasts(p);
  await p.evaluate(() => deletePill(ringOrder(S.settings.rings.find((r) => r.id === "text"))[0].id));
  const gone = (await p.evaluate(() => document.querySelector(".toast").textContent)).replace(/^Deleted “|”.*$/g, "");
  await p.evaluate(() => { const t = S.settings.rings.find((r) => r.id === "text"); insertPill(t, normPill({ label: "Filler", steps: [{ type: "copy", text: "" }] })); touch(); });
  const libBefore = (await st(p)).lib.length;
  await p.click(".toast:has-text('Deleted') button:has-text('Undo')");
  s = await st(p);
  ok(s.n === 10 && s.all === 10 && !s.labels.includes(gone) && s.lib.length === libBefore && (await toasts(p)).some((x) => x.startsWith(`The ring is full: make room, then bring back “${gone}”`)),
    `Undo on a full ring changes nothing and says so: ` + JSON.stringify(s) + JSON.stringify(await toasts(p)));
  await p.evaluate(() => { const t = S.settings.rings.find((r) => r.id === "text"); t.pills = t.pills.filter((x) => x.label !== "Filler"); touch(); });
  await p.click(".toast:has-text('make room') button:has-text('Undo')");
  s = await st(p);
  ok(s.n === 10 && s.labels.includes(gone), `with room the toast's Undo brings “${gone}” back`);
  // Move to library's Undo on a full ring: it stays in the library
  await clearToasts(p);
  await p.evaluate(() => moveToLibrary(ringOrder(S.settings.rings.find((r) => r.id === "text"))[0]));
  const libN = (await st(p)).lib.length;
  await p.evaluate(() => { const t = S.settings.rings.find((r) => r.id === "text"); insertPill(t, normPill({ label: "Filler 2", steps: [{ type: "copy", text: "" }] })); touch(); });
  await p.click(".toast:has-text('Moved') button:has-text('Undo')");
  s = await st(p);
  ok(s.n === 10 && s.all === 10 && s.lib.length === libN, "Move to library's Undo on a full ring keeps it in the library: " + JSON.stringify(s));
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await p.close();

  // 6. The quick tap: a ring pill made the tap trades places with the tap-only one; a new tap pill puts the old one in the
  // ring; a full ring refuses a new tap pill that would leave the old one out of reach
  p = await open({ settings: DEF });
  const nothing = () => p.evaluate(() => { const g = S.settings.rings.find((r) => r.id === "nothing"); return { order: ringOrder(g).map((x) => x.label), tap: (g.pills.find((x) => x.id === g.tap) || {}).label || g.tap, all: g.pills.map((x) => x.label) }; });
  await p.click(".nav-rings .nav-ring:has-text('Nothing selected')");
  let g = await nothing();
  ok(g.tap === "Play / Pause" && !g.order.includes("Play / Pause"), "the ring's quick tap is Play / Pause, not in the ring");
  await p.click(".tap-p");
  await p.waitForSelector("#pillName");
  ok((await p.textContent(".fs-ring")) === "Nothing selected · quick tap", "its editor says it is the quick tap: " + (await p.textContent(".fs-ring")));
  await p.click(".ed-back");
  const top = g.order[0], count = g.order.length;
  await p.evaluate(() => { const r = S.settings.rings.find((x) => x.id === "nothing"); makeTapPill(r, ringOrder(r)[0].id); });
  g = await nothing();
  ok(g.tap === top && g.order[0] === "Play / Pause" && g.order.length === count, top + " made the tap: Play / Pause takes its place: " + JSON.stringify(g));
  ok((await toasts(p)).some((x) => x.startsWith("“Play / Pause” went into the ring")), "and a toast says where it went");
  await p.click(".undo-b");
  g = await nothing();
  ok(g.tap === "Play / Pause" && g.order[0] === top, "Undo trades them back: " + JSON.stringify(g));
  await clearToasts(p);
  await p.evaluate(() => { const r = S.settings.rings.find((x) => x.id === "nothing"); S.addTap = true; addFromRecipe(RECIPES.find((x) => x.id === "formal"), r, null); });
  g = await nothing();
  ok(g.tap === "Formal" && g.order.at(-1) === "Play / Pause" && (await toasts(p)).some((x) => x.includes("“Play / Pause” went into the ring")), "a new tap pill: the old one goes into the ring: " + JSON.stringify(g));
  await p.click(".undo-b");
  // a full ring whose tap pill would have nowhere to go: a new tap pill is refused, nothing changes (nor the library)
  await clearToasts(p);
  const stuck = await p.evaluate(() => { const r = S.settings.rings.find((x) => x.id === "nothing");
    while (ringOrder(r).length < 10) insertPill(r, normPill({ label: "Fill " + r.pills.length, steps: [{ type: "copy", text: "" }] }));
    touch(); const was = JSON.stringify(r), lib = S.settings.library.pills.length;
    S.addTap = true; const made = addFromRecipe(RECIPES.find((x) => x.id === "formal"), r, null);
    return { made: !!made, same: JSON.stringify(r) === was, lib: S.settings.library.pills.length === lib, addTap: S.addTap }; });
  ok(!stuck.made && stuck.same && stuck.lib && !stuck.addTap && (await toasts(p)).some((x) => x.startsWith("The ring is full: make room for")), "a new tap pill on a full ring with a tap-only tap: refused, nothing changed: " + JSON.stringify(stuck));
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await p.close();

  // 7. A file from an older build: a full ring's pill out of reach loads into the library; one with a shortcut, the
  // quick tap and one in a ring with room stay where they are
  const lost = { id: "lost1", label: "Lost one", slot: "", icon: "auto", input: "none", hint: "", steps: [{ type: "copy", text: "" }] };
  const keyed = { ...lost, id: "keyed1", label: "Keyed", hotkey: "^!F8" };
  const folder = { ...lost, id: "fold1", label: "Folder", steps: [{ type: "ring", ring: "files" }] };   // (a folder pill stays: its ring would lose its way in)
  const set = fullSettings([lost, keyed, folder]);
  set.rings.find((r) => r.id === "files").pills.push({ ...lost, id: "roomy1", label: "Roomy" });
  p = await open({ settings: set });
  s = await p.evaluate(() => ({ text: S.settings.rings.find((r) => r.id === "text").pills.map((x) => x.label), files: S.settings.rings.find((r) => r.id === "files").pills.map((x) => x.label), lib: S.settings.library.pills.map((x) => x.label + ":" + x.slot) }));
  ok(s.lib.join() === "Lost one:" && !s.text.includes("Lost one") && s.text.includes("Keyed") && s.text.includes("Folder") && s.files.includes("Roomy"), "the lost pill loads into the library, the others stay: " + JSON.stringify(s));
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await settled(p);
  await p.setViewportSize({ width: 1360, height: 900 });
  await settled(p);
  await label(p, "A full ring's lost pill, in the library");
  await p.screenshot({ path: path.join(out, "full-ring-library.png") });
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await p.close();

  await browser.close();
  console.log(`full-ring: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
