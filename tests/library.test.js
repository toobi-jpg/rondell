// The library: a pill or a ring saved to it, a pill moved out of its ring into it (not deleted), the Add pill shelf's
// Library cards bringing them back, removing one; kept in the settings file (state.js normLibrary, pills.js libraryAdd …)
// node tests/library.test.js [out dir]  (-pill-acts.png, -ring-row.png)
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const { editTab } = settingsPage;
const { settled, flushSave } = require("./lib/wait");
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8").replace(/^﻿/, ""));

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const { open, saved } = settingsPage(browser, errors, out);
  ok(JSON.stringify(DEFAULTS.library) === JSON.stringify({ pills: [], rings: [] }), "the defaults start with an empty library");
  const p = await open({ env: [] });   // (no key in a variable: one would save the presets on load, a save the checks would read)
  const ringPills = () => p.$$eval(".ring-stage .rpill", (e) => e.map((x) => x.textContent.trim()));
  const heads = () => p.$$eval(".sh-list h3", (e) => e.map((x) => x.textContent));
  const libCards = () => p.$$eval(".sh-list ul[aria-labelledby='shLib'] .sc-main .sc-l", (e) => e.map((x) => x.textContent));
  const shot = async (name, label) => {
    await p.mouse.move(0, 0);
    await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
    await p.evaluate((t) => { const d = document.createElement("div"); d.id = "shotLabel"; d.textContent = t; d.style.cssText = "position:fixed;left:12px;bottom:12px;z-index:99999;padding:4px 10px;border-radius:6px;background:#000c;color:#fff;font:600 13px sans-serif"; document.body.append(d); }, label);
    await p.screenshot({ path: path.join(out, name) });
    await p.evaluate(() => document.getElementById("shotLabel").remove());
  };

  // 1. No library yet: the shelf has no Library group
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  ok((await heads()).join() === "Basics,Ready-made", "an empty library shows no group: " + (await heads()));

  // 2. Move to library (the pill's menu): out of the ring, not deleted; the shelf's Library group comes first
  const first = (await ringPills())[0];
  await p.click(".ring-stage .rpill >> nth=0", { button: "right" });
  await p.click(".popup .opt:has-text('Move to library')");
  ok(!(await ringPills()).includes(first), `“${first}” left the ring`);
  ok((await heads())[0] === "Library" && (await libCards()).join() === first, "and is the first Library card: " + (await libCards()));
  let s = await saved(p, (x) => x.library.pills.length === 1);
  const item = s && s.library.pills[0];
  ok(item && item.label === first && item.slot === "" && !s.rings.find((r) => r.id === "text").pills.some((x) => x.label === first), "saved in the library, out of the ring");

  // 3. A Library card adds a copy back; the library keeps it
  await p.click(".sh-list ul[aria-labelledby='shLib'] .sc-main");
  ok((await ringPills()).includes(first) && (await libCards()).length === 1, "a click brings a copy back into the ring");
  s = await saved(p, (x) => x.rings.find((r) => r.id === "text").pills.some((q) => q.label === first));
  const back = s.rings.find((r) => r.id === "text").pills.find((q) => q.label === first);
  ok(back.id !== item.id && back.slot && JSON.stringify(back.steps) === JSON.stringify(item.steps) && s.library.pills.length === 1, "a pill of its own, with a place in the ring, the same steps");
  await shot("library-shelf.png", "Library on the Add pill shelf");

  // 4. The pill editor: Save to library (stays in the ring), Move to library
  await p.click(".ring-stage .rpill >> nth=0");
  await p.waitForSelector("#pillName");
  const name = await p.inputValue("#pillName");
  ok(await p.isVisible(".ed-acts button:has-text('Save to library')") && await p.isVisible(".ed-acts button:has-text('Move to library')"), "the pill's actions offer both");
  await shot("library-pill-acts.png", "Save or move a pill to the library");
  await p.click(".ed-acts button:has-text('Save to library')");
  s = await saved(p, (x) => x.library.pills.length === 2);
  ok(s && s.library.pills[1].label === name && s.rings.find((r) => r.id === "text").pills.some((q) => q.label === name), "Save to library keeps the pill in its ring");
  // the same pill again is still one card
  await p.click(".ed-acts button:has-text('Save to library')");
  ok(await p.isVisible(`.toast:has-text('“${name}” is in the library already')`) && (await p.evaluate(() => S.settings.library.pills.length)) === 2, "saving the same pill again adds no second card");
  await p.click(".ed-acts button:has-text('Move to library')");
  await p.waitForSelector(".ring-stage");
  s = await saved(p, (x) => x.library.pills.length === 2 && !x.rings.find((r) => r.id === "text").pills.some((q) => q.label === name));
  ok(s && !(await ringPills()).includes(name), "Move to library from the editor: back on the ring, the pill out of it, its card the one already there");

  // 5. A whole ring: Edit ring's Library row; its card brings it back with its rules
  await editTab(p);
  await p.click(".lk-ring button:has-text('Save to library')");
  await shot("library-ring-row.png", "Save a ring to the library");
  s = await saved(p, (x) => x.library.rings.length === 1);
  const L = s.library.rings[0], textRules = s.rules.filter((r) => r.ring === "text");
  ok(L.name === "Text selected" && L.id !== "text" && L.rules.length === textRules.length && L.rules.every((r) => r.ring === L.id) && L.pills.every((q, i) => q.id !== s.rings.find((r) => r.id === "text").pills[i].id),
    "the ring is saved with its rules, ids of its own: " + JSON.stringify(L.rules));
  await p.click(".pane-tabs .seg-b:has-text('Add pill')");
  ok((await libCards()).includes("Text selected"), "its card is in the Library group");
  // a ring's glyph (IC.ring, Tabler's circle-dashed) on its card and the Rings nav item, the tile's t2 ink like a step's
  const ringD = await p.evaluate(() => IC.ring);
  ok(/^M 8\.56 3\.69 a 9 9/.test(ringD) && await p.$eval(".scard[data-k='lib-ring'] .sc-main > .i", (e, d) => e.querySelector("svg path").getAttribute("d") === d
    && getComputedStyle(e).color === tokenColor("--t2", e).replace(/^#(..)(..)(..)$/, (_, r, g, b) => `rgb(${parseInt(r, 16)}, ${parseInt(g, 16)}, ${parseInt(b, 16)})`), ringD)
    , "a ring's card shows the dashed ring");
  const rings0 = s.rings.length;
  await p.click(".sh-list ul[aria-labelledby='shLib'] .scard[data-k='lib-ring'] .sc-main");
  s = await saved(p, (x) => x.rings.length === rings0 + 1);
  const g = s.rings.at(-1) && s.rings.find((r) => !["text", "files", "nothing"].includes(r.id) && r.name === "Text selected");
  ok(g && s.rules.filter((r) => r.ring === g.id).length === L.rules.length && s.library.rings.length === 1, "it comes back as a ring of its own, its rules with it");

  // 6. Remove from library (a card's menu), and its toast's Undo
  const libs = (await libCards()).length;
  await p.click(".sh-list ul[aria-labelledby='shLib'] .sc-main >> nth=0", { button: "right" });
  await p.click(".popup .opt:has-text('Remove from library')");
  ok((await libCards()).length === libs - 1, "removed from the library");
  await p.click(".toast:last-child .btn:has-text('Undo')");
  ok((await libCards()).length === libs, "Undo puts it back");

  // 7. Replace and the quick tap's list don't offer the library
  await p.click(".ring-stage .rpill >> nth=0", { button: "right" });
  await p.click(".popup .opt:has-text('Replace…')");
  ok(!(await p.$(".sh-list ul[aria-labelledby='shLib']")), "Replace shows no Library group");
  await p.keyboard.press("Escape");

  // 7b. Move to library's Undo puts that pill back, even after leaving the ring with Save
  const nLib = (await libCards()).length, mv = (await ringPills())[0];
  await p.click(".ring-stage .rpill >> nth=0", { button: "right" });
  await p.click(".popup .opt:has-text('Move to library')");
  await p.click("#nav .nav-b:has-text('Models')");
  const ask = p.locator(".modal-foot .btn:text-is('Save')");
  if (await ask.count()) await ask.click();
  await p.click(".toast:has-text('Moved') .btn:has-text('Undo')");
  s = await saved(p, (x) => x.rings.find((r) => r.id === "text").pills.some((q) => q.label === mv) && x.library.pills.length + x.library.rings.length === nLib);
  ok(!!s, "the toast's Undo brings the pill back into its ring and out of the library");
  await p.click("#nav .nav-b:has-text('Rings')");
  await p.click(".nav-rings .nav-ring:has-text('Text')");

  // 8. A file with a library loads it (and normalizes it): a library pill has no place, a ring's rules name it
  await flushSave(p);
  const file = JSON.parse(JSON.stringify(p.__saves.at(-1)));
  file.library.pills.push({ id: "x", label: "Odd", slot: "top", hotkey: "^F1", steps: [{ type: "paste" }] });
  const q = await open({ settings: file });
  await q.click(".nav-rings .nav-ring:has-text('Text')");
  ok((await q.$$eval(".sh-list ul[aria-labelledby='shLib'] .sc-main .sc-l", (e) => e.map((x) => x.textContent))).includes("Odd"), "a saved library loads");
  ok(await q.evaluate(() => S.settings.library.pills.find((x) => x.label === "Odd").slot === ""), "normalized: no place in a ring");
  await settled(q);

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`library: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
