// A pill's abbreviation (pill.abbrev, docs/hotkeys-and-gestures.md): abbrevOk against the cases Rust's
// pure::abbrev_ok reads (tests/fixtures/abbrev-cases.json), normPill keeping only a good one; the chip after the key chip on
// the Shortcuts page and in the pill inspector (add, edit, a refused one shakes, Escape, remove); copies drop it; a clash
// (the same, or one starting the other) flags the chip and adds a ! whose tooltip says why; the Snippet card builds a
// paste pill with its field ready.
// node tests/abbrev.test.js [out dir]  (abbrev-display.png, abbrev-snippet.png)
const fs = require("fs");
const path = require("path");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { poll, flushSave } = require("./lib/wait");
const { withOldRings } = require("./lib/stock-rings");
const root = path.join(__dirname, "..");
const out = process.argv[2] || path.join(__dirname, "out");
const page = "file://" + path.join(root, "settings", "index.html") + "#still=1";
const DEFAULTS = withOldRings(JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8").replace(/^﻿/, "")));
const CASES = JSON.parse(fs.readFileSync(path.join(__dirname, "fixtures", "abbrev-cases.json"), "utf8"));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const clone = (o) => JSON.parse(JSON.stringify(o));
const J = JSON.stringify;

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const mockOf = (edit = () => {}) => { const s = clone(DEFAULTS); edit(s); return { settings: s, defaults: clone(DEFAULTS) }; };
  const open = async ({ hash = "", mock = mockOf(), width = 1200, height = 900 } = {}) => {
    const p = await browser.newPage({ viewport: { width, height } });
    p.on("pageerror", (e) => errors.push(e.message));
    p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
    await p.addInitScript((mock) => {
      window.__saves = [];
      window.rondellMock = mock;
      const log = console.log;
      console.log = (...a) => { if (a[0] === "[mock host] save") window.__saves.push(JSON.parse(JSON.stringify(a[1]))); log(...a); };
    }, mock);
    await p.goto(page + hash);
    await p.waitForSelector("#view > .page, .rb");
    return p;
  };
  const lastSave = async (p, test) => { await flushSave(p); return poll(async () => (await p.evaluate(() => window.__saves)).filter(test).at(-1), { what: "a save where " + test }); };
  const pills = (s) => s.rings.flatMap((r) => r.pills);
  const pillOf = (s, id) => pills(s).find((x) => x.id === id);
  const active = (p) => p.evaluate(() => document.activeElement && (document.activeElement.getAttribute("aria-label") || document.activeElement.className));
  const labelShot = async (p, text, file) => {
    await p.evaluate((t) => { document.activeElement.blur(); const d = document.createElement("div"); d.id = "shotLabel"; d.textContent = t;
      d.style.cssText = "position:fixed;left:12px;bottom:12px;z-index:99999;padding:4px 10px;border-radius:6px;background:#000c;color:#fff;font:600 13px sans-serif"; document.body.append(d); }, text);
    await p.screenshot({ path: path.join(out, file) });
    await p.evaluate(() => document.getElementById("shotLabel").remove());
  };

  // 1. The rule, as Rust has it; normPill keeps a good one trimmed and drops the rest (a dial never has one)
  let p = await open({ hash: "&page=shortcuts" });
  const got = await p.evaluate((cs) => cs.map((c) => abbrevOk(c.text)), CASES);
  CASES.forEach((c, i) => ok(got[i] === c.ok, `case ${J(c.text)}: the page says ${got[i]}`));
  ok(await p.evaluate(() => [normPill({ steps: [], abbrev: "  ;addr " }).abbrev, "abbrev" in normPill({ steps: [], abbrev: "a b" }), "abbrev" in normPill({ steps: [], abbrev: 7 }),
    "abbrev" in normPill({ steps: [], abbrev: ";dl", dial: { notch: 5 } })].join()) === ";addr,false,false,false", "normPill: trimmed when good, else none; a dial has none");
  await p.close();

  // 2. The Shortcuts page: a picked pill gets + Abbreviation after + Key; Enter saves, a click on the text edits, a refused
  // one shakes and stays unsaved, Escape cancels, × removes
  p = await open({ hash: "&page=shortcuts" });
  const card = "#view .sc-card:has(h3:text-is('Pills'))";
  await p.click(`${card} .sc-add`);
  await p.fill(".popup .search input", "summ");
  await p.keyboard.press("Enter");
  const row = `${card} .sc-row[data-ref='file_summarize']`;
  ok(await p.$eval(`${row} .sc-k .keys`, (k) => [...k.children].filter((c) => !c.matches(".help.warn, .sr-only")).map((c) => (c.matches("button") ? c : c.querySelector("button")).getAttribute("aria-label")).join()) === "Add a key,Add an abbreviation", "the keys cell: + Key, then + Abbreviation");
  ok(await p.$eval(`${row} .ab-add`, (b) => b.className === "btn ghost sm ab-add" && b.textContent === "Abbreviation"), "+ Abbreviation is the + Key button");
  await p.click(`${row} .ab-add`);
  ok((await active(p)) === "Abbreviation", "a click opens the field, focused");
  const [fh, kh] = [await p.$eval(`${row} .ab-in`, (e) => [e.getBoundingClientRect().height, getComputedStyle(e).fontFamily]), 24];
  ok(Math.round(fh[0]) === kh && !/Cascadia|Consolas|monospace/.test(fh[1]), "the field is a key chip's height, in the UI font: " + fh);
  await p.keyboard.type(";sum");
  await p.keyboard.press("Enter");
  let s = await lastSave(p, (x) => pillOf(x, "file_summarize").abbrev);
  ok(pillOf(s, "file_summarize").abbrev === ";sum", "Enter saves pill.abbrev");
  ok((await p.textContent(`${row} .ab-chip .ab-t`)) === ";sum" && await p.isVisible(`${row} .ab-chip [aria-label='Remove abbreviation']`) && (await active(p)) === "Abbreviation ;sum. Change", "a key chip with the text and its ×; focus on the text");
  ok(await p.$eval(`${row} .ab-chip`, (c) => [...c.children].map((e) => e.matches(".i") ? "glyph" : e.matches(".ab-t") && e.firstElementChild.matches(".kc-t") ? "text" : e.getAttribute("aria-label")).join()
    + "|" + /Cascadia|Consolas|monospace/.test(getComputedStyle(c.querySelector(".kc-t")).fontFamily) + "|" + c.getBoundingClientRect().height) === "glyph,text,Remove abbreviation|false|24", "the chip: the typed glyph, the text in the UI font, its ×, on one 24 px key chip");
  await p.click(`${row} .ab-t`);
  await p.fill(`${row} .ab-in`, "; x");
  await p.keyboard.press("Enter");
  ok(await p.$eval(`${row} .ab-in`, (e) => e.classList.contains("shake") && e.classList.contains("warn") && document.activeElement === e), "a refused one shakes and the field stays");
  await flushSave(p);
  ok(pillOf((await p.evaluate(() => window.__saves)).at(-1), "file_summarize").abbrev === ";sum", "and isn't saved");
  await p.keyboard.press("Escape");
  ok((await p.textContent(`${row} .ab-t`)) === ";sum" && (await active(p)) === "Abbreviation ;sum. Change" && await p.isVisible(`${row}`), "Escape keeps the old one; the row stays");
  await p.click(`${row} .ab-t`);
  await p.fill(`${row} .ab-in`, "  ;summary ");
  await p.click(".page-head h2");   // blur saves
  s = await lastSave(p, (x) => pillOf(x, "file_summarize").abbrev === ";summary");
  ok(s && (await p.textContent(`${row} .ab-t`)) === ";summary", "blur saves it, trimmed");
  await p.click(`${row} [aria-label='Remove abbreviation']`);
  s = await lastSave(p, (x) => !("abbrev" in pillOf(x, "file_summarize")));
  ok(s && (await active(p)) === "Add an abbreviation", "× removes it; focus on + Abbreviation");
  // a pill with only an abbreviation is listed; its row × takes it too
  await p.click(`${row} .ab-add`);
  await p.keyboard.type(";sum");
  await p.keyboard.press("Enter");
  await lastSave(p, (x) => pillOf(x, "file_summarize").abbrev);
  ok(await p.evaluate(() => hasShortcut(pillById("file_summarize"))), "an abbreviation counts as a shortcut");
  await p.hover(row);
  await p.click(`${row} .sc-rm`);
  s = await lastSave(p, (x) => !("abbrev" in pillOf(x, "file_summarize")));
  ok(s && !(await p.$(row)), "the row's × drops the abbreviation and the row");
  await p.close();

  // 3. The pill inspector: the chip in the start card after the key chip; copies (Duplicate, Copy as text, a ring copy,
  // the library) have none
  p = await open({ hash: "&page=rings&ring=text", mock: mockOf((m) => { m.rings[0].pills.find((x) => x.id === "sel_improve").hotkey = "!2"; }) });
  await p.click(".rpill:has-text('Improve')");
  await p.waitForSelector(".pp-hk");
  ok(await p.$eval(".pp-hk .keys", (k) => [...k.children].filter((c) => !c.matches(".help.warn, .sr-only")).map((c) => c.className.split(" ")[0]).join()) === "keychip,ab,gch", "key chip, abbreviation, gesture");
  await p.click(".pp-hk .ab-add");
  await p.keyboard.type(";imp");
  await p.keyboard.press("Enter");
  s = await lastSave(p, (x) => pillOf(x, "sel_improve").abbrev);
  ok(pillOf(s, "sel_improve").abbrev === ";imp" && pillOf(s, "sel_improve").hotkey === "!2", "saved from the inspector, the key kept");
  await p.click(".pp-hk .ab-t");
  await p.fill(".pp-hk .ab-in", ";improve");
  await p.keyboard.press("Enter");
  s = await lastSave(p, (x) => pillOf(x, "sel_improve").abbrev === ";improve");
  ok(!!s, "edited in the inspector");
  await p.click(".pill-panel .ed-acts button:has-text('Duplicate')");
  s = await lastSave(p, (x) => pills(x).some((q) => q.label === "Improve copy"));
  ok(!("abbrev" in pills(s).find((q) => q.label === "Improve copy")) && pillOf(s, "sel_improve").abbrev === ";improve", "Duplicate: the copy has none, the source keeps it");
  ok(await p.isVisible(".pp-hk .ab-add"), "the copy's inspector offers + Abbreviation");
  ok(await p.evaluate(() => { const t = pillShareText(pillById("sel_improve")); return !t.includes('"abbrev"') && !("abbrev" in readSharedPill(JSON.stringify({ rondellPill: 2, pill: { ...pillById("sel_improve") } })).pill); }),
    "Copy as text carries none and a pasted pill arrives without");
  ok(await p.evaluate(() => !("abbrev" in libItem(pillById("sel_improve"))) && copyRing(ringOfPill("sel_improve"), "Copy").pills.every((q) => !("abbrev" in q))), "the library's and a ring copy's pills have none");
  ok(await p.evaluate(() => autoRunNotes([{ label: "Theirs", steps: [], abbrev: ";t" }], []).join()) === "Theirs: runs on its own when you type ;t", "an imported pill's abbreviation is listed");
  await p.close();

  // 4. A clash: the same one, or one starting the other; on the page and in the inspector, never refused
  const clash = mockOf((m) => {
    const t = m.rings[0].pills;
    t.find((x) => x.id === "sel_improve").abbrev = ";ad";
    t.find((x) => x.id === "sel_ask").abbrev = ";addr";
    t.find((x) => x.id === "sel_reply").abbrev = ";sum";
    m.rings.find((r) => r.id === "files").pills.find((x) => x.id === "file_summarize").abbrev = ";sum";
  });
  p = await open({ hash: "&page=shortcuts", mock: clash });
  const rowOf = (id) => `${card} .sc-row[data-ref='${id}']`;
  // the clash's why: the ! mark's tooltip text (its title, or what the tooltip took from it) and its description
  const why = (id, at = rowOf(id)) => p.$eval(`${at} .ab .help.warn:not([hidden])`, (b) => [b.getAttribute("title") || b.dataset.tip, document.getElementById(b.getAttribute("aria-describedby")).textContent].join("|"));
  const twice = (t) => t + "|" + t;
  ok((await why("file_summarize")) === twice("Reply uses ;sum too. Change one of them.") && (await why("sel_reply")) === twice("Summarize uses ;sum too. Change one of them."), "the same: " + (await why("file_summarize")));
  const prefix = "Typing ;addr runs Improve at ;ad first, so Ask never runs. Change one of them.";
  ok((await why("sel_ask")) === twice(prefix) && (await why("sel_improve")) === twice(prefix), "one starting the other, the same why on both: " + (await why("sel_ask")));
  ok(await p.$eval(rowOf("sel_ask"), (r) => { const ab = r.querySelector(".sc-k .keys > .ab"), m = ab.querySelector(".help.warn");
    let pr = ab.previousElementSibling; while (pr.matches(".help.warn[hidden], .sr-only")) pr = pr.previousElementSibling;
    return pr.matches(".keychip, .btn") && [...ab.children].filter((e) => !e.hidden).map((e) => e.className).join() === "keychip ab-chip bad,help warn,sr-only"
      && m.textContent === "" && !!m.querySelector("svg") && m.getAttribute("aria-label") === "Abbreviation clash" && m.matches("button") && getComputedStyle(m).color === "rgb(240, 201, 135)"
      && getComputedStyle(r.querySelector(".ab-chip")).boxShadow.includes("inset"); }), "after the key: the chip in the warn outline, then a warning triangle in warn ink");
  ok(!(await p.$(`${card} .help.warn[aria-label='Key clash']:not([hidden])`)), "no key clash mark for an abbreviation's clash");
  ok(!(await p.$(`${rowOf("sel_translate")} .ab .help.warn:not([hidden])`)), "no ! without a clash");
  // the why in the shared tooltip: on hover, and when the keyboard reaches the !
  await p.hover(`${rowOf("sel_ask")} .ab .help.warn`);
  await p.waitForSelector(".tip.on");
  ok((await p.textContent(".tip.on")) === prefix, "hover: the tooltip says why");
  await p.mouse.move(0, 0);
  await p.focus(`${rowOf("sel_improve")} [aria-label='Remove abbreviation']`);
  await p.keyboard.press("Tab");
  ok((await active(p)) === "Abbreviation clash" && (await p.textContent(".tip.on")) === prefix, "Tab reaches the ! and the tooltip says why");
  await p.$eval(card, (c) => c.scrollIntoView({ block: "end" }));
  await labelShot(p, "Shortcuts · Pills: abbreviation chips, a clash", "abbrev-shortcuts.png");
  // editing one away clears the other row's mark at once
  await p.click(`${rowOf("sel_reply")} .ab-t`);
  await p.fill(`${rowOf("sel_reply")} .ab-in`, ";zz");
  await p.keyboard.press("Enter");
  ok(!(await p.$(`${rowOf("file_summarize")} .ab .help.warn:not([hidden])`)) && !(await p.$(`${rowOf("file_summarize")} .ab-chip.bad`)), "a change repaints the other row's mark at once");
  await p.close();
  p = await open({ hash: "&page=rings&ring=text", mock: clash });
  await p.click(".rpill:has-text('Ask')");
  await p.waitForSelector(".pp-hk");
  ok((await why("", ".pp-hk")) === twice(prefix) && !(await p.$(".pp-hk .help.warn[aria-label='Key clash']:not([hidden])")), "the inspector shows the mark too, no key clash");
  await p.close();

  // 4b. Light, a Snippets ring whose pills carry Latin, Cyrillic and CJK
  // abbreviations, a key beside one, the ;sig / ;sign clash with Sign-off's ! tooltip open
  const snips = mockOf((m) => {
    const ring = (id) => m.rings.find((r) => r.id === id);
    ring("text").hotkeys = ["^!T"];
    ring("programs").hotkeys = ["^!P"];
    ring("text").pills.find((x) => x.id === "sel_improve").hotkey = "^!J";
    ring("text").pills.find((x) => x.id === "sel_translate").hotkey = "PenButton";
    const tpl = ring("text").pills.find((x) => x.id === "sel_improve");
    const pill = (id, label, icon, abbrev, hotkey) => ({ ...clone(tpl), id, label, icon, abbrev, hotkey: hotkey || "" });
    m.rings.push({ ...clone(ring("programs")), id: "snips", name: "Snippets", hotkeys: [], pills: [
      pill("sn_addr", "Home address", "home", ";addr", "^!A"), pill("sn_adres", "Адрес", "map-pin", ";адрес"), pill("sn_jusho", "住所", "map-pin", ";住所"),
      pill("sn_sig", "Sign-off", "page-edit", ";sig", "^!+F7"), pill("sn_sign", "Signature", "design-nib", ";sign")] });
  });
  p = await browser.newPage({ viewport: { width: 1200, height: 900 }, colorScheme: "light" });
  p.on("pageerror", (e) => errors.push(e.message));
  await p.addInitScript((m) => { window.rondellMock = m; }, snips);
  await p.goto(page + "&page=shortcuts");
  await p.waitForSelector(`${rowOf("sn_sig")} .ab .help.warn:not([hidden])`);
  ok(await p.$eval(rowOf("sn_addr"), (r) => [...r.querySelector(".sc-k .keys").children].filter((e) => !e.matches(".help.warn, .sr-only")).map((e) => e.className.split(" ")[0]).join()) === "keychip,ab", "a key, then the abbreviation");
  ok(await p.evaluate(() => document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll(".sc-k")].every((k) => k.scrollWidth <= k.clientWidth + 1)), "every keys cell fits its column");
  // a four-key combo (Ctrl + Alt + Shift + F7) with a clashing abbreviation: the chip and its ! beside the key, clear of
  // the Gesture column, the row as tall as its neighbours; at 1200 px and at the narrowest width before rows stack
  for (const width of [1200, 1009]) {
    await p.setViewportSize({ width, height: 900 });
    const line = await p.$eval(rowOf("sn_sig"), (r) => {
      const b = (s) => r.querySelector(s).getBoundingClientRect(), k = b(".keychip[data-combo]"), c = b(".ab-chip"), m = b(".ab .help.warn"), g = b(".sc-g");
      const hs = [r, r.previousElementSibling, r.nextElementSibling].map((e) => Math.round(e.getBoundingClientRect().height));
      return [getComputedStyle(r).gridTemplateColumns.split(" ").length, [c, m].every((e) => Math.abs(e.top + e.height / 2 - (k.top + k.height / 2)) < 1) && c.left > k.right,
        m.right <= g.left, new Set(hs).size === 1].join() + " " + hs;
    });
    ok(line.startsWith("4,true,true,true"), `at ${width} px: Ctrl + Alt + Shift + F7, then ;sig and its ! on the key's line, clear of Gesture, an even row: ${line}`);
  }
  await p.setViewportSize({ width: 1200, height: 900 });
  await p.evaluate(() => { document.querySelectorAll(".toast").forEach((e) => e.remove()); const v = document.querySelector(".canvas"); v.scrollTop = v.scrollHeight; });
  await p.hover(`${rowOf("sn_sig")} .ab .help.warn`);
  await p.waitForSelector(".tip.on");
  ok((await p.textContent(".tip.on")) === "Typing ;sign runs Sign-off at ;sig first, so Signature never runs. Change one of them.", "the ! says why");
  await p.waitForTimeout(300);   // (the tooltip's rise)
  await labelShot(p, "Abbreviations beside keys", "abbrev-display.png");
  await p.close();

  // 5. Snippet on the shelf: a paste pill whose editor opens with its abbreviation field focused
  p = await open({ hash: "&page=rings&ring=text" });
  const snip = ".sh-list ul[aria-labelledby='shReady'] .scard[data-k='snippet']";
  ok((await p.textContent(`${snip} .sc-l`)) === "Snippet", "Snippet is a Ready-made card");
  await p.click(`${snip} .sc-main`);
  await p.waitForSelector(".pp-hk .ab-in");
  await p.waitForTimeout(150);   // (past openPill's name focus)
  ok((await active(p)) === "Abbreviation", "its editor opens with the abbreviation's field focused");
  await p.keyboard.type(";sig");
  await p.keyboard.press("Enter");
  s = await lastSave(p, (x) => pills(x).some((q) => q.label === "Snippet" && q.abbrev));
  const sp = pills(s).find((q) => q.label === "Snippet");
  ok(J(sp.steps.map((x) => [x.type, x.text])) === '[["paste",""]]' && sp.abbrev === ";sig" && sp.icon === "paste-clipboard", "one Paste text step, its abbreviation, its card's icon: " + J(sp));
  await p.mouse.move(0, 0);
  await labelShot(p, "Snippet: the inspector with its abbreviation", "abbrev-snippet.png");
  await p.close();

  // 6. Narrow: the chips wrap and stay in view
  p = await open({ hash: "&page=shortcuts", mock: clash, width: 600, height: 800 });
  ok(await p.evaluate(() => document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll(".ab-chip, .ab .help.warn:not([hidden])")].every((e) => e.getBoundingClientRect().right <= innerWidth)), "at 600 px every chip and ! stays in view");
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})().catch((e) => { console.error(e); process.exit(1); });
