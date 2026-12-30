// Cursor conditions (rings.js cursorConds, regionDialog; state.js normAt / normUnder): a rule's and a pill's Where (a
// corner, an edge, a monitor, a drawn area) and Under (the taskbar, the desktop, a title bar, an app's window), saved as the
// engine reads them, kept on reload, malformed ones dropped; the drawn area on the cover (controls.js coverModal) by a drag,
// Escape cancels; the sentence and whenNote. On the mock host (mock.js cover, monitors).
// node tests/cursor-conds.test.js [out dir]  (-pill.png, -draw.png)
const path = require("path");
const fs = require("fs");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const D1 = "\\\\.\\DISPLAY1", D2 = "\\\\.\\DISPLAY2";

// The builder (agent.js): at (a corner or an edge) and under in its schema, read from a reply, cleared by anywhere / anything
{
  const A = require(path.join(__dirname, "..", "settings", "agent.js"));
  const cat = require(path.join(__dirname, "agent-eval.catalog.json"));
  const reply = (pill, c = cat) => A.parseReply(JSON.stringify({ action: c.pill ? "edit" : "create", pill: { label: "P", steps: [{ type: "notify", text: "x" }], ...pill } }), c);
  let r = reply({ at: { area: "corner", corner: "bottom-right", edge: null }, under: { what: "app", apps: ["Notepad"] } });
  ok(r.ok && same(r.pill.at, { area: "corner", corner: "bottom-right" }) && same(r.pill.under, { what: "app", apps: ["notepad.exe"] }), "the builder reads at and under: " + JSON.stringify([r.pill.at, r.pill.under]));
  r = reply({ at: { area: "edge", edge: "left" }, under: { what: "taskbar" } });
  ok(same(r.pill.at, { area: "edge", edge: "left" }) && same(r.pill.under, { what: "taskbar" }), "an edge and the taskbar");
  r = reply({ at: { area: "corner", corner: "middle" }, under: { what: "app", apps: [] } });
  ok(!("at" in r.pill) && !("under" in r.pill) && r.warnings.length === 2, "malformed ones are left out, with a warning each: " + r.warnings.join(" | "));
  const open = { label: "P", input: "none", steps: [{ type: "notify", text: "x" }], at: { area: "edge", edge: "top" }, under: { what: "desktop" } };
  const ec = Object.assign({}, cat, { pill: open });
  ok(/"at":\{"area":"edge","edge":"top"\},"under":\{"what":"desktop"\}\}$/m.test(A.systemParts(ec)[1]), "the open pill shows its at and under");
  r = reply({ at: { area: "anywhere" }, under: { what: "anything" } }, ec);
  ok(r.pill.at === null && r.pill.under === null && same(A.diffPill(open, r.pill, ec).look, ["at", "under"]), "anywhere / anything clear them, in the diff");
  r = reply({}, ec);
  ok(!("at" in r.pill) && !("under" in r.pill), "left out: kept");
  r = reply({ at: { area: "corner", corner: "top-left" } }, ec);
  ok(same(r.pill.at, { area: "corner", corner: "top-left" }) && same(A.diffPill(open, r.pill, ec).look, ["at"]), "an edge is changed to a corner");
  // a monitor or drawn area the user picked: not shown to the model, its answer's at ignored (agentOpenDraft keeps the pill's)
  for (const at of [{ area: "region", monitor: D2, rect: [0.1, 0.2, 0.5, 0.6] }, { area: "monitor", monitor: D2 }]) {
    const mo = Object.assign({}, open, { at }), mc = Object.assign({}, cat, { pill: mo });
    ok(!A.systemParts(mc)[1].includes("DISPLAY2") && /"under":\{"what":"desktop"\}\}$/m.test(A.systemParts(mc)[1]), at.area + ": not shown, under is");
    for (const a of [{ area: "anywhere" }, { area: "corner", corner: "top-left" }, { area: "edge", edge: "left" }, undefined]) {
      r = reply(a ? { at: a } : {}, mc);
      ok(r.ok && !("at" in r.pill) && !A.diffPill(mo, r.pill, mc).look.includes("at") && !r.warnings.length, at.area + " kept against " + JSON.stringify(a));
    }
    r = reply({ at: { area: "anywhere" }, under: { what: "anything" } }, mc);
    ok(!("at" in r.pill) && r.pill.under === null, at.area + ": under still cleared");
  }
  const sc = A.buildSchema(cat, "anthropic", 1).properties.pill.properties;
  ok(same(sc.at.properties.area.enum, ["corner", "edge", "anywhere"]) && same(sc.under.properties.what.enum, ["taskbar", "desktop", "titlebar", "app", "anything"]), "the schema has at and under");
}

if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log(`cursor-conds: ${n} checks passed; playwright not found: skipped the page`); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const { settled, poll } = require("./lib/wait");
const out = process.argv[2] || path.join(__dirname, "out");

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium);
  const errors = [];
  const { open, saved } = settingsPage(browser, errors, out);
  const set = settingsPage.stock();
  // malformed: an unknown corner, an app's window with no app, a region the wrong way round or out of 0-1, a monitor with no id
  const i = set.rules.findIndex((r) => r.id === "rule_text");
  set.rules.splice(i + 1, 0, { id: "r_words", when: "contains", values: ["todo"], ring: "text" },
    { id: "r_bad", when: "contains", values: ["x"], ring: "text", at: { area: "corner", corner: "middle" }, under: { what: "app", apps: [] } },
    { id: "r_bad2", when: "contains", values: ["y"], ring: "text", at: { area: "region", monitor: D1, rect: [0.6, 0.1, 0.2, 0.9] }, under: { what: "window" } },
    { id: "r_ok", when: "contains", values: ["z"], ring: "text", at: { area: "region", monitor: D2, rect: [0.123456, 0, 1, 0.5] }, under: { what: "app", apps: ["Notepad"] } });
  set.rules.push({ id: "r_late", when: "text", ring: "programs" });
  const imp = set.rings.find((g) => g.id === "text").pills.find((q) => q.id === "sel_improve");
  imp.at = { area: "region", monitor: D1, rect: [0, 0, 1.5, 1] };
  imp.under = { what: "titlebar", extra: 1 };
  const p = await open({ settings: set });
  const rule = (id) => p.evaluate((id) => S.settings.rules.find((r) => r.id === id), id);
  const pill = (id) => p.evaluate((id) => pillById(id), id);

  // 1. Loading: malformed fields dropped, valid ones kept (rect to 4 decimals, apps as exe names)
  let r = await rule("r_bad");
  ok(!("at" in r) && !("under" in r), "an unknown corner and an app's window with no app are dropped: " + JSON.stringify(r));
  r = await rule("r_bad2");
  ok(!("at" in r) && !("under" in r), "a reversed rect and an unknown under are dropped: " + JSON.stringify(r));
  r = await rule("r_ok");
  ok(same(r.at, { area: "region", monitor: D2, rect: [0.1235, 0, 1, 0.5] }), "a region kept, 4 decimals: " + JSON.stringify(r.at));
  ok(same(r.under, { what: "app", apps: ["notepad.exe"] }), "an app's window kept, its apps as exe names: " + JSON.stringify(r.under));
  let q = await pill("sel_improve");
  ok(!("at" in q) && same(q.under, { what: "titlebar" }), "a pill's out-of-range region dropped, its title bar kept without extras: " + JSON.stringify([q.at, q.under]));

  // 2. whenNote: an earlier any-text rule catches a later one, unless it has a Where or Under
  const note = () => p.evaluate(() => whenNote(ringById("programs"), rulesFor("programs")));
  ok(/comes first and catches this/.test(await note()), "an earlier any-text rule catches: " + (await note()));
  await p.evaluate(() => { S.settings.rules.find((r) => r.id === "rule_text").under = { what: "desktop" }; });
  ok((await note()) === "", "with Under it doesn't catch: " + (await note()));
  await p.evaluate(() => { const r = S.settings.rules.find((r) => r.id === "rule_text"); delete r.under; r.at = { area: "edge", edge: "top" }; });
  ok((await note()) === "", "with Where it doesn't catch either");
  await p.evaluate(() => { delete S.settings.rules.find((r) => r.id === "rule_text").at; });

  // 3. A rule: each Where kind through the dropdowns, saved as the engine reads it
  await p.click('#nav .nav-ring[data-key="ring:text"]');
  await p.click(".when-edit");
  await settled(p);
  const row = ".when-rule[data-rule='r_words']";
  // several rules that can match: each starts closed; its line opens its rows
  ok(!(await p.$(`${row} .cc-at`)) && (await p.getAttribute(`${row} .when-sum`, "aria-expanded")) === "false", "with several rules, r_words starts closed");
  await p.click(`${row} .when-sum`);
  await settled(p);
  const pickIn = async (sel, label) => { await p.click(sel); await p.click(`.popup [role=option]:has-text("${label}")`); await settled(p); };
  const savedRule = (id, test) => saved(p, (s) => { const x = s.rules.find((r) => r.id === id); return x && test(x); });
  ok((await p.textContent(`${row} .cc-at`)).trim() === "Anywhere" && (await p.textContent(`${row} .cc-under`)).trim() === "Anything", "a rule starts at Anywhere / Anything");
  ok(await p.$eval(row, (e) => { const at = e.querySelector(".when-at"), over = e.querySelector(".when-over");
    return !!at && !!over && at.querySelector(":scope > .nm").textContent === "Cursor at" && !!at.querySelector(":scope > .c .cc-at") && over.querySelector(":scope > .nm").textContent === "Cursor over" && !!over.querySelector(":scope > .c .cc-under")
      && at.previousElementSibling.matches(".when-site") && at.previousElementSibling.previousElementSibling.matches(".when-app") && at.nextElementSibling === over && !e.querySelector(".when-what .cc-at, .when-app .cc-at"); }), "Where and Under sit on their own rows (Cursor at, Cursor over) after App and Site");
  await pickIn(`${row} .cc-at`, "Corner");
  ok((await p.textContent(`${row} .cc-pick`)).trim() === "Top left", "Corner starts top left");
  ok(await p.evaluate(() => document.activeElement && document.activeElement.matches(".when-rule[data-rule='r_words'] .cc-at")), "focus stays on Where after a pick");
  await pickIn(`${row} .cc-pick`, "Bottom right");
  ok(await savedRule("r_words", (x) => same(x.at, { area: "corner", corner: "bottom-right" })), "a corner saves {area, corner}");
  await pickIn(`${row} .cc-at`, "Edge");
  await pickIn(`${row} .cc-pick`, "Left");
  ok(await savedRule("r_words", (x) => same(x.at, { area: "edge", edge: "left" })), "an edge saves {area, edge}");
  await pickIn(`${row} .cc-at`, "Monitor");
  ok(await savedRule("r_words", (x) => x.at && x.at.area === "monitor" && x.at.monitor === D1), "Monitor starts on the primary one");
  ok((await p.textContent(`${row} .cc-pick`)).trim() === "Display 1", "named as the host names it");
  await pickIn(`${row} .cc-pick`, "Display 2");
  ok(await savedRule("r_words", (x) => same(x.at, { area: "monitor", monitor: D2 })), "a monitor saves its device name");
  ok(/ on Display 2/.test(await p.textContent(".when .when-t")), "the sentence names the monitor: " + (await p.textContent(".when .when-t")));

  // 4. Drawn area: the cover opens (op cover), a drag draws, letting go keeps it as fractions with the cover's monitor
  const W = 1160, H = 760;
  const logs0 = p.__logs.length;
  await pickIn(`${row} .cc-at`, "Drawn area");
  await p.waitForSelector(".backdrop.full .region-cv");
  await poll(() => p.__logs.slice(logs0).some((l) => /cover true/.test(l)), { what: "cover on" });
  ok(await p.$eval(".region-hint", (e) => !e.hidden) && (await p.$eval(".region-box", (e) => e.hidden)), "no area yet: Draw here");
  await p.mouse.move(W * 0.25, H * 0.2);
  await p.mouse.down();
  await p.mouse.move(W * 0.5, H * 0.4, { steps: 4 });
  await p.mouse.move(W * 0.75, H * 0.6, { steps: 4 });
  ok(await p.$eval(".region-box", (e) => !e.hidden && e.style.left === "25%" && e.style.width === "50%"), "the area follows the drag");
  await p.screenshot({ path: path.join(out, "cursor-conds-draw.png") });
  await p.mouse.up();
  await p.waitForSelector(".backdrop.full", { state: "detached" });
  const region = { area: "region", monitor: D1, rect: [0.25, 0.2, 0.75, 0.6] };
  ok(await savedRule("r_words", (x) => same(x.at, region)), "letting go keeps the area as fractions with the cover's monitor");
  await poll(() => p.__logs.slice(logs0).some((l) => /cover false/.test(l)), { what: "cover off" });
  ok((await p.textContent(`${row} .cc-at`)).trim() === "Drawn area" && (await p.$(`${row} .cc-draw`)), "Where says Drawn area, with Draw");
  ok(await p.$eval(`${row} .cc-draw`, (e) => Math.round(e.getBoundingClientRect().height) === Math.round(e.previousElementSibling.getBoundingClientRect().height) && e.offsetHeight === 30), "Draw is 30 px, as Where's dropdown beside it");
  // reopened: the current one shows; Escape (mid-drag too) keeps it
  await p.click(`${row} .cc-draw`);
  await p.waitForSelector(".backdrop.full .region-cv");
  ok(await p.$eval(".region-box", (e) => !e.hidden && e.style.left === "25%" && e.style.top === "20%"), "reopened, it shows the current area");
  await p.mouse.move(W * 0.1, H * 0.1);
  await p.mouse.down();
  await p.mouse.move(W * 0.3, H * 0.3, { steps: 3 });
  await p.keyboard.press("Escape");
  await p.mouse.up();
  await p.waitForSelector(".backdrop.full", { state: "detached" });
  ok(same((await rule("r_words")).at, region), "Escape keeps the old area");
  ok(await p.evaluate(() => document.activeElement && document.activeElement.matches(".cc-draw")), "focus back on Draw");
  // a click (no drag) keeps it too; then Cancel
  await p.click(`${row} .cc-draw`);
  await p.waitForSelector(".backdrop.full .region-cv");
  await p.mouse.click(W * 0.5, H * 0.3);
  ok(await p.$(".backdrop.full .region-cv"), "a click doesn't end it");
  await p.click(".backdrop.full .modal-foot .btn:has-text('Cancel')");
  await p.waitForSelector(".backdrop.full", { state: "detached" });
  ok(same((await rule("r_words")).at, region), "Cancel keeps it");
  ok(/ in a drawn area/.test(await p.textContent(".when .when-t")), "the sentence says a drawn area");

  // 5. Under: each kind; an app's window opens the apps list at once
  await pickIn(`${row} .cc-under`, "Taskbar");
  ok(await savedRule("r_words", (x) => same(x.under, { what: "taskbar" })), "the taskbar saves {what}");
  // to An app's window, the list closed with nothing picked: an edit (the ring holds it, N85), so Save shows and saves
  // the rule without the taskbar
  await p.click(".save-bar .btn.primary");
  await settled(p);
  ok(!(await p.isVisible(".save-bar")), "saved: nothing held");
  await p.click(`${row} .cc-under`);
  await p.click(`.popup [role=option]:has-text("An app’s window")`);
  await p.waitForSelector(".popup[role=dialog], .popup [role=dialog]");
  await p.keyboard.press("Escape");
  await settled(p);
  ok(await p.isVisible(".save-bar") && !/ over the taskbar/.test(await p.textContent(".when .when-t")), "the switch is an edit: Save shows, the sentence drops the taskbar");
  const saves0 = p.__saves.length;
  await p.click(".save-bar .btn.primary");
  await poll(() => p.__saves.length > saves0, { what: "the save" });
  ok(!("under" in p.__saves.at(-1).rules.find((x) => x.id === "r_words")), "Taskbar to An app's window, nothing picked: saved without under");
  await pickIn(`${row} .cc-under`, "Title bar");
  ok(await savedRule("r_words", (x) => same(x.under, { what: "titlebar" })), "a title bar saves {what: titlebar}");
  ok(/ over a title bar/.test(await p.textContent(".when .when-t")), "the sentence says over a title bar");
  await p.click(`${row} .cc-under`);
  await p.click(`.popup [role=option]:has-text("An app’s window")`);
  await p.waitForSelector(".popup[role=dialog], .popup [role=dialog]");
  ok(!("under" in (await rule("r_words"))), "no app picked yet: no under");
  ok((await p.textContent(".popup .dd-head .dd-sec")) === "Over these apps" && (await p.$$eval(".popup .opt.foot", (e) => e.map((x) => x.textContent.trim()))).join() === "Browse…,Anything", "the apps list, its own head and reset");
  await p.waitForSelector(".popup .dd-list .opt:has-text('Visual Studio Code')");
  const app = "Visual Studio Code";
  await p.click(".popup .dd-list .opt:has-text('Visual Studio Code')");
  await p.keyboard.press("Escape");
  await settled(p);
  const ru = await rule("r_words");
  ok(ru.under && ru.under.what === "app" && ru.under.apps.length === 1 && /\.exe$/.test(ru.under.apps[0]), "an app's window saves {what: app, apps}: " + JSON.stringify(ru.under) + " " + app);
  ok(await savedRule("r_words", (x) => same(x.under, ru.under)), "and it's saved");
  ok((await p.textContent(`${row} .cc-under`)).trim() === "An app’s window" && (await p.$(`${row} .cc-under ~ .apps-b`)), "Under shows An app’s window and its apps chip");
  ok(await p.$eval(`${row} .cc-under ~ .apps-b`, (e) => e.matches(".dd.inline") && !e.matches(".chip") && e.offsetHeight === 30), "its apps picker is a dropdown, as Under beside it");
  const sentence = await p.textContent(".when .when-t");
  ok(sentence.includes(" in a drawn area over " + ru.under.apps[0].replace(/\.exe$/, "")), "the sentence: " + sentence);
  ok((await p.evaluate(() => ruleText(S.settings.rules.find((r) => r.id === "r_words")))).endsWith(" in a drawn area over " + ru.under.apps[0].replace(/\.exe$/, "")), "ruleText too");
  await settled(p);
  await p.screenshot({ path: path.join(out, "cursor-conds-rule.png") });

  // 6. Reload: the saved file brings them back as they were
  const file = await saved(p, (s) => { const x = s.rules.find((r) => r.id === "r_words"); return x && x.under && x.under.what === "app"; });
  const p2 = await open({ settings: file });
  const r2 = await p2.evaluate(() => S.settings.rules.find((r) => r.id === "r_words"));
  ok(same(r2.at, region) && same(r2.under, ru.under), "reload keeps Where and Under: " + JSON.stringify([r2.at, r2.under]));
  await p2.click('#nav .nav-ring[data-key="ring:text"]');
  await p2.click(".when-edit");
  await settled(p2);
  await p2.click(`${row} .when-sum`);
  await settled(p2);
  ok((await p2.textContent(`${row} .cc-at`)).trim() === "Drawn area" && (await p2.textContent(`${row} .cc-under`)).trim() === "An app’s window", "and shows them");
  await p2.close();

  // 7. Clearing: Anywhere and Anything remove the fields
  await pickIn(`${row} .cc-at`, "Anywhere");
  await pickIn(`${row} .cc-under`, "Anything");
  ok(await savedRule("r_words", (x) => !("at" in x) && !("under" in x)), "Anywhere and Anything remove at and under");
  ok(!(await p.$(`${row} .cc-pick, ${row} .cc-draw, ${row} .cc .apps-b`)), "and their picks go");

  // 8. A pill: the same controls beside Show it in
  await p.keyboard.press("Escape");
  await p.evaluate(() => openPill("sel_improve"));
  await p.waitForSelector(".where-row .cc-at");
  ok(await p.$eval(".apps-row", (e) => e.nextElementSibling.matches(".where-row") && e.nextElementSibling.nextElementSibling.matches(".under-row")), "Where and Under follow the apps row");
  ok((await p.textContent(".under-row .cc-under")).trim() === "Title bar", "the pill's saved Under shows");
  const savedPill = (test) => saved(p, (s) => { const x = s.rings.flatMap((g) => g.pills).find((y) => y.id === "sel_improve"); return x && test(x); });
  await pickIn(".where-row .cc-at", "Edge");
  await pickIn(".where-row .cc-pick", "Bottom");
  await pickIn(".under-row .cc-under", "Desktop");
  q = await pill("sel_improve");
  ok(same(q.at, { area: "edge", edge: "bottom" }) && same(q.under, { what: "desktop" }), "the pill holds {area: edge}, {what: desktop}: " + JSON.stringify([q.at, q.under]));
  await pickIn(".where-row .cc-at", "Corner");
  q = await pill("sel_improve");
  ok(same(q.at, { area: "corner", corner: "top-left" }), "a pill's corner");
  // a drawn area on the pill
  await pickIn(".where-row .cc-at", "Drawn area");
  await p.waitForSelector(".backdrop.full .region-cv");
  await p.mouse.move(W * 0.6, H * 0.1);
  await p.mouse.down();
  await p.mouse.move(W, H * 0.3, { steps: 4 });
  await p.mouse.up();
  await p.waitForSelector(".backdrop.full", { state: "detached" });
  q = await pill("sel_improve");
  ok(same(q.at, { area: "region", monitor: D1, rect: [0.6, 0.1, 1, 0.3] }), "a pill's drawn area: " + JSON.stringify(q.at));
  await pickIn(".where-row .cc-at", "Edge");
  await pickIn(".where-row .cc-pick", "Bottom");
  await settled(p);
  await p.screenshot({ path: path.join(out, "cursor-conds-pill.png") });
  // the editor holds its edits until saved (N85): Save, then the file has them
  await p.evaluate(() => { const b = [...document.querySelectorAll(".save-bar .btn")].find((x) => x.textContent.trim() === "Save"); if (b) b.click(); });
  ok(await savedPill((x) => same(x.at, { area: "edge", edge: "bottom" }) && same(x.under, { what: "desktop" })), "the pill saves at and under");

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`cursor-conds: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
