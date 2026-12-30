// A sub ring and the pill that opens it have one name (rings.js renameRing, the pill editor's Name through ownSub), the
// way in and out of a sub ring doesn't ask about the parent's changes (shell.js openRing, ringKin), and the sub ring's
// Opens with pane leads to the pill that opens it. node tests/subring-name.test.js [out dir]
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
  // (Text with 4 pills: the pills the checks below add leave it room for 13.'s, as a full ring of 10 would not)
  const set = settingsPage.stock(), text = set.rings.find((r) => r.id === "text");
  text.pills = text.pills.filter((x) => x.id !== "sel_translate");
  const p = await open({ settings: set });
  const names = () => p.evaluate(() => {
    const t = S.settings.rings.find((r) => r.id === "text"), f = t.pills.find((x) => folderTarget(x));
    return { pill: f && f.label, shown: f && pillName(f), ring: f && folderTarget(f).name, nav: [...document.querySelectorAll(".nav-rings .nav-ring")].map((e) => e.textContent) };
  });
  const label = async (t) => p.evaluate((t) => { const d = document.createElement("div"); d.id = "shotLabel"; d.textContent = t; d.style.cssText = "position:fixed;left:12px;bottom:12px;z-index:99999;padding:4px 10px;border-radius:6px;background:#000c;color:#fff;font:600 13px sans-serif"; document.body.append(d); }, t);
  const shot = async (name, t) => { await p.mouse.move(0, 0); await p.evaluate(() => document.querySelectorAll(".toast").forEach((x) => x.remove())); await label(t); await p.screenshot({ path: path.join(out, name) }); await p.evaluate(() => document.getElementById("shotLabel").remove()); };

  // 1. The Ring card, then its pill: into the sub ring with no question about the parent's new pill
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await p.click(".scard[data-k='folder'] .sc-main");
  await p.click(".popup [role=menuitem]:has-text('Empty')");
  await p.click(".ring-stage .rpill .rl:text-is('Ring')");
  await settled(p);
  ok(!(await p.$(".modal")) && (await p.textContent(".rb-title")) === "Ring", "the folder pill goes into its ring without asking");
  ok((await p.textContent(".when .when-t")) === "Opens from Ring in Text selected", "its trigger names the pill and the parent");

  // 2. Renaming the sub ring renames its pill
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.fill(".lk-ring input", "Tools");
  await p.press(".lk-ring input", "Enter");
  let s = await names();
  ok(s.pill === "Tools" && s.ring === "Tools" && s.nav.includes("Tools"), "the ring's Name renames the pill too: " + JSON.stringify(s));
  // Undo puts both back in one step
  await p.click(".undo-b");
  s = await names();
  ok(s.pill === "Ring" && s.ring === "Ring", "one Undo puts both names back: " + JSON.stringify(s));
  await p.fill(".lk-ring input", "Tools");
  await p.press(".lk-ring input", "Enter");

  // 3. From (the Opens with pane) opens the pill; its Name renames the ring
  await p.click(".when-edit");
  await p.click(".when-pane .when-from .when-jump");
  await p.waitForSelector("#pillName");
  ok((await p.inputValue("#pillName")) === "Tools" && (await p.evaluate(() => curRing().id)) === "text", "From opens the pill that opens it, in its parent");
  await shot("subring-name-pill.png", "The pill that opens Tools: one name");
  await p.fill("#pillName", "Utilities");
  s = await names();
  ok(s.pill === "Utilities" && s.ring === "Utilities" && s.nav.includes("Utilities"), "the pill's Name renames its sub ring: " + JSON.stringify(s));
  // an empty name keeps the ring's, and the pill is called by it
  await p.fill("#pillName", "");
  s = await names();
  ok(s.pill === "" && s.ring === "Utilities" && s.shown === "Utilities", "an empty pill name: the ring keeps its name, the pill is called by it: " + JSON.stringify(s));
  await p.fill("#pillName", "Utilities");

  // 4. Two pills open it: the ring's name renames only the one named as it was; neither pill renames the ring
  await p.click(".ed-back");
  await p.click(".modal-foot .btn:text-is('Save')");   // (leaving a pill with changes asks, as ever)
  await p.evaluate(() => { const t = S.settings.rings.find((r) => r.id === "text"), sub = folderTarget(t.pills.find((x) => folderTarget(x)));
    insertPill(t, normPill({ label: "More", icon: "auto", steps: [{ type: "ring", ring: sub.id }] })); touch(); paintRings(); });
  await p.click(".nav-rings .nav-ring:has-text('Utilities')");
  await settled(p);
  ok(!(await p.$(".modal")), "the nav into its own sub ring doesn't ask either");
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.fill(".lk-ring input", "Box");
  await p.press(".lk-ring input", "Enter");
  const both = () => p.evaluate(() => S.settings.rings.find((r) => r.id === "text").pills.filter((x) => folderTarget(x)).map((x) => x.label + ":" + folderTarget(x).name));
  ok((await both()).join() === "Box:Box,More:Box", "with two openers only the one named as the ring was follows: " + (await both()));
  await p.evaluate(() => openPill(S.settings.rings.find((r) => r.id === "text").pills.find((x) => x.label === "More").id));
  await p.waitForSelector("#pillName");
  await p.fill("#pillName", "Other");
  ok((await both()).join() === "Box:Box,Other:Box", "a pill that isn't its ring's only opener doesn't rename it: " + (await both()));

  // 5. Back up to the parent from the sub ring: no question
  await p.click(".ed-back");
  await p.click(".modal-foot .btn:text-is('Save')");
  await p.click(".nav-rings .nav-ring:has-text('Box')");
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await settled(p);
  ok(!(await p.$(".modal")) && (await p.textContent(".rb-title")) === "Text selected", "from the sub ring to its parent without asking");

  // 6. A sub ring opened from its pill ignores its quick tap: the slot shows only once it has a key of its own (or a tap pill)
  ok(await p.isVisible(".tap-slot"), "a ring with rules has its quick tap slot");
  await p.click(".nav-rings .nav-ring:has-text('Box')");
  await settled(p);
  ok(!(await p.isVisible(".tap-slot")), "a sub ring without a key of its own: no quick tap slot");
  await p.evaluate(() => { curRing().hotkeys = ["^!k"]; touch(); paintRing(); });
  ok(await p.isVisible(".tap-slot"), "with a key of its own the slot shows");
  await p.evaluate(() => { delete curRing().hotkeys; const g = curRing(); g.pills.push(normPill({ label: "Tapper", steps: [{ type: "copy", text: "" }] })); g.tap = g.pills.at(-1).id; touch(); paintRing(); });
  ok(await p.isVisible(".tap-slot .tap-p.set"), "a tap pill it already has stays shown");

  // 7. Deleting a sub ring says its pill in the parent goes too
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.click(".lk-ring button:has-text('Delete')");
  ok((await p.textContent(".modal-body")).includes("and the pills that open it in Text selected."), "the delete question names the folder pills (two, in Text): " + (await p.textContent(".modal-body")));
  await p.click(".modal-foot .btn:has-text('Cancel')");

  // 8. A sub ring is the kind of ring its parent is: in one for nothing selected, cards build pills that ask what you type
  const kinds = await p.evaluate(() => { const n = S.settings.rings.find((r) => r.id === "nothing"), sub = subRing(n);
    n.pills.push(normPill({ label: sub.name, steps: [{ type: "ring", ring: sub.id }] }));
    const t = S.settings.rings.find((r) => r.id === "text"), box = folderTarget(t.pills.find((x) => folderTarget(x)));
    return [ringKind(n), ringKind(sub), ringKind(box)].join(); });
  ok(kinds === "empty,empty,selection", "a sub ring has its parent's kind: " + kinds);

  // 9. A ring with rules keeps its own name apart: renaming it renames no pill that opens it
  const top = await p.evaluate(() => { const t = S.settings.rings.find((r) => r.id === "text"), f = S.settings.rings.find((r) => r.id === "files");
    const q = normPill({ label: f.name, steps: [{ type: "ring", ring: f.id }] }); insertPill(t, q); renameRing(f, "All files"); const out = q.label; renameRing(f, "File selected"); return out; });
  ok(top === "File selected", "renaming a ring with rules leaves its folder pill's name: " + top);

  // 10. From: a pill in a ring that isn't kin asks about the ring's changes first; the parent's doesn't
  await p.evaluate(() => { const box = S.settings.rings.find((r) => r.name === "Box"), n = S.settings.rings.find((r) => r.id === "nothing");
    insertPill(n, normPill({ label: "Away", steps: [{ type: "ring", ring: box.id }] })); touch(); openRing(box.id); });
  await settled(p);
  await p.evaluate(() => { curRing().hideCursor = !curRing().hideCursor; touch(); });
  const levels = await p.evaluate(() => openersOf(curRing().id).slice(0, 3).map((q) => ringLeave(ringOfPill(q.id))));
  await p.click(".when-edit");
  await p.click(`.when-pane .when-from .when-jump >> nth=${levels.indexOf("ring")}`);
  ok(levels.includes("ring") && (await p.textContent(".modal-head h2")) === "Save changes to “Box”?", "From to a pill in another ring asks first: " + levels);
  await p.click(".modal-foot .btn:has-text('Cancel')");
  await p.click(`.when-pane .when-from .when-jump >> nth=${levels.indexOf("pill")}`);
  await p.waitForSelector("#pillName");
  ok(!(await p.$(".modal")), "From to a pill in its parent goes straight there");

  // 11. A builder draft never renames the real sub ring (N59)
  const draft = await p.evaluate(() => { const q = pillById(S.pillId); AG.open = { id: q.id, ring: ringOfPill(q.id).id, orig: clone(q) }; return q.label; });
  await p.fill("#pillName", "Drafty");
  ok((await p.evaluate(() => S.settings.rings.filter((r) => r.name === "Box").length)) === 1, "typing a draft's name leaves its ring's");
  await p.evaluate((l) => { pillById(S.pillId).label = l; AG.open = null; touch(); closePill(); }, draft);

  // 12. Deleting a sub ring: the question and the removal name the same pills (its folder pills); a pill that only has an
  // Open a ring step among others stays. Its Undo puts back only what went: a change made since is kept
  await p.evaluate(() => { const t = S.settings.rings.find((r) => r.id === "text"), box = S.settings.rings.find((r) => r.name === "Box");
    insertPill(t, normPill({ label: "Multi", steps: [{ type: "copy", text: "" }, { type: "ring", ring: box.id }] })); touch(); openRing(box.id); });
  await settled(p);
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.click(".lk-ring button:has-text('Delete')");
  const ask = await p.textContent(".modal-body");
  ok(ask.includes("and the pills that open it in Text selected and Nothing selected"), "the question names the folder pills' rings: " + ask);
  await p.click(".modal-foot .btn.danger");
  const after = await p.evaluate(() => ({ box: S.settings.rings.some((r) => r.name === "Box"), labels: S.settings.rings.flatMap((r) => r.pills).map((x) => x.label) }));
  ok(!after.box && after.labels.includes("Multi") && !after.labels.includes("Other") && !after.labels.includes("Away"), "the folder pills went, the other pill stayed: " + JSON.stringify(after));
  await p.evaluate(() => { const t = S.settings.rings.find((r) => r.id === "text"); insertPill(t, normPill({ label: "Later", steps: [{ type: "copy", text: "" }] })); touch(); });
  await p.click(".toast:has-text('Deleted “Box”') button:has-text('Undo')");
  const undone = await p.evaluate(() => ({ box: S.settings.rings.some((r) => r.name === "Box"), labels: S.settings.rings.flatMap((r) => r.pills).map((x) => x.label) }));
  ok(undone.box && ["Box", "Other", "Away", "Later"].every((l) => undone.labels.includes(l)), "Undo brings the ring and its folder pills back and keeps the later change: " + JSON.stringify(undone));

  // 13. Replace on a folder pill: an empty ring nothing else opens goes along; one with pills asks (Replace both)
  const rep = await p.evaluate(() => {
    const n = S.settings.rings.find((r) => r.id === "nothing"), q = n.pills.find((x) => folderTarget(x) && folderTarget(x).id !== "programs" && openersOf(folderTarget(x).id).length === 1), sub = folderTarget(q);   // (8.'s, not the stock Programs: that has pills)
    S.replaceId = q.id; addFromRecipe(RECIPES.find((x) => x.id === "formal"), n);
    return { gone: !S.settings.rings.includes(sub), empty: sub.pills.length === 0 };
  });
  ok(rep.empty && rep.gone, "replacing a folder pill takes its empty ring along: " + JSON.stringify(rep));
  await p.evaluate(() => { const t = S.settings.rings.find((r) => r.id === "text"), g = subRing(t); g.pills.push(normPill({ label: "Inside", steps: [{ type: "copy", text: "" }] }));
    const q = normPill({ label: g.name, steps: [{ type: "ring", ring: g.id }] }); insertPill(t, q); window.__sub = g; S.replaceId = q.id; addFromRecipe(RECIPES.find((x) => x.id === "formal"), t); });
  ok((await p.textContent(".modal-head h2")).startsWith("Replace “") && (await p.textContent(".modal-body")) === "Its ring has 1 pill.", "a ring with pills: Replace asks");
  await p.click(".modal-foot .btn:has-text('Replace both')");
  ok(await p.evaluate(() => !S.settings.rings.includes(window.__sub)), "Replace both removes its ring");

  // 14. The same ring saved to the library twice is one card
  const libRings = await p.evaluate(() => { const t = S.settings.rings.find((r) => r.id === "text"); ringToLibrary(t); ringToLibrary(t); return S.settings.library.rings.length; });
  ok(libRings === 1 && (await p.$$eval(".toast", (l) => l.map((x) => x.textContent))).some((x) => x.includes("is in the library already")), "the same ring saved twice is one library card: " + libRings);
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`subring-name: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
