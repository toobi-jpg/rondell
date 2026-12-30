// Settings → Rings, what opens a ring (docs/ring-editor.md "The trigger"): a read-only sentence on the canvas, and a click
// that edits it in the pane: a line per rule that opens its rows (one flat list of what it checks, its apps, ×, its words / pattern / question),
// another ring's rule checked in between, + Or, Not in, the keys (the global ones read-only), the order, the notes; a ring with
// no rule ("Opens with", Never opens, Add a condition), a sub ring and a ring its own pill opens (From opens that pill).
// node tests/opens-with.test.js [out dir]  (-pane.png, -none.png, -sub.png, -from.png)
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

const pill = (id, label, steps = [{ type: "copy" }], slot = "top") => ({ id, label, slot, icon: "auto", input: "none", hint: "", steps });
const base = () => JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
// The Text ring opens on words in Outlook or Teams, a pattern, a Jev question not typed yet or any text, never in Steam,
// with Alt+1 too; the Code ring's Jev rule is checked between its first two; Links opens a sub ring, Tools, from a pill;
// Lonely has no rule, key or opener; the stock global gesture is removed
function setup() {
  const s = base(), text = s.rings.find((r) => r.id === "text");
  s.gesture = { points: [], ms: 0, margin: 20, timeMargin: 60, size: 0, useSize: false, sizeMargin: 50 };
  text.notApps = ["steam.exe"];
  text.hotkeys = ["!1"];
  s.rings.push({ id: "code", name: "Code", tap: "ring", pills: [pill("c1", "Explain")] },
    { id: "links", name: "Links", tap: "ring", pills: [pill("l1", "Tools", [{ type: "ring", ring: "tools" }])] },
    { id: "tools", name: "Tools", tap: "ring", pills: [pill("t1", "Copy")] },
    { id: "lonely", name: "Lonely", tap: "ring", pills: [pill("o1", "Copy")] });
  const others = s.rules.filter((r) => r.ring !== "text");
  s.rules = [
    { id: "r_words", when: "contains", values: ["todo", "invoice"], apps: ["outlook.exe", "teams.exe"], ring: "text" },
    { id: "r_code", when: "jev", question: "Is it code?", ring: "code" },
    { id: "r_pat", when: "regex", pattern: "^https?://", ring: "text" },
    { id: "r_jev", when: "jev", question: "", ring: "text" },
    { id: "r_link", when: "kind", kind: "url", ring: "links" },
    { id: "r_text", when: "text", ring: "text" },
    ...others,
  ];
  // The model that tells addresses apart is here: without it a link rule's note comes once the mock has answered (40 ms)
  return { settings: s, builtin: { installed: ["multilingual-e5-small"] } };
}

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium);
  const errors = [];
  const { open, saved } = settingsPage(browser, errors, out);
  const sentence = (p) => p.$eval(".when .when-s", (b) => ({ text: b.querySelector(".when-t").textContent, bold: [...b.querySelectorAll("b")].map((x) => x.textContent),
    keys: [...b.querySelectorAll(".when-k")].map((k) => k.textContent.replace(/\s+/g, "")), warn: ((m) => (m ? m.title || m.dataset.tip : ""))(b.querySelector(".help.warn:not([hidden])")),
    controls: b.querySelectorAll("button:not(.help), input, [contenteditable]").length, expanded: b.parentElement.querySelector(".when-edit").getAttribute("aria-expanded") }));
  const rulesOf = (p, ring) => p.evaluate((ring) => S.settings.rules.filter((r) => r.ring === ring).map((r) => ({ when: r.when, kind: r.kind, values: r.values, apps: r.apps, question: r.question, model: r.model })), ring);
  const shot = async (p, name, label) => {   // a screenshot with its label drawn in
    await p.mouse.move(0, 0);
    await p.evaluate((t) => { document.querySelectorAll(".toast").forEach((x) => x.remove()); const d = document.createElement("div"); d.id = "shotLabel"; d.textContent = t; d.style.cssText = "position:fixed;left:16px;bottom:16px;z-index:99999;padding:6px 16px;border-radius:10px;background:#000d;color:#fff;font:800 40px/1.1 sans-serif"; document.body.append(d); }, label);
    await p.screenshot({ path: path.join(out, name) });
    await p.evaluate(() => document.getElementById("shotLabel").remove());
  };
  const ring = async (p, name) => { await p.click(`.nav-rings .nav-ring:has-text('${name}')`); await p.waitForSelector(".when .when-s"); };
  // a rule's rows exist only while it is open: its line (.when-sum) opens it
  const openRule = async (p, id) => { const l = `.when-rule[data-rule='${id}'] .when-sum`; if ((await p.getAttribute(l, "aria-expanded")) !== "true") await p.click(l); await p.waitForSelector(`.when-rule[data-rule='${id}'].open`); };
  const lineOf = (x) => x.querySelector(":scope > .when-sum > .nm").textContent + ":" + x.querySelector(".when-sum-t").textContent + ":" + (x.querySelector(":scope > .when-sum").getAttribute("aria-expanded") === "true" ? "open" : "closed");

  // 1. At rest the trigger is one read-only sentence: the rules, the apps, Not in, a warning for the missing question, the keys
  let p = await open(setup());
  await ring(p, "Text");
  let s = await sentence(p);
  ok(s.text === "Opens when text has todo or invoice in outlook +1, fits ^https?://, Jev says yes, or any text, not in steam", "the sentence: " + s.text);
  ok(s.bold.join("|") === "todo|invoice|outlook +1|^https?://|Jev|steam", "its values stand out: " + s.bold);
  ok(s.keys.join(" ") === "Ctrl+Space Alt+1" && s.warn === "Type a question for Jev." && s.controls === 0 && s.expanded === "false", "the global and the ring's keys as caps, the note as a warning sign, nothing to type in: " + JSON.stringify(s));
  ok(await p.$eval(".when .when-s .help.warn", (m) => m.previousElementSibling.matches(".when-t") && m.getAttribute("aria-label") === "Condition problem"), "the sign sits at the sentence's end, before the keys");
  ok(await p.isVisible(".insp .pane-tabs") && !(await p.$(".when-pane")), "the pane shows its tabs");
  // the app the sentence names leads with its icon, as its chip does (the program's: the mock's orange dot), as tall as the
  // text; none for the "+1". The card is one line: at 1160 this sentence is cut short with … (rings.js fitWhen keeps one
  // key and "+1"), so steam's icon (loaded when seen) is checked with room for the whole line
  const fit = await p.$eval(".when", (e) => { const t = e.querySelector(".when-t"), m = e.querySelector(".when-more");
    return [Math.round(e.getBoundingClientRect().height), t.scrollWidth > t.clientWidth, [...e.querySelectorAll(".when-k")].filter((k) => !k.hidden).length, m && !m.hidden ? m.textContent : ""].join(); });
  ok(fit === "58,true,1,+1", "too long for one line: one line in the 58 px row, the words cut short, a key and +1: " + fit);
  await p.setViewportSize({ width: 1920, height: 760 });
  await p.$eval(".app", (e) => { e.style.width = "1920px"; });
  await p.waitForFunction(() => document.querySelectorAll(".when .when-ico img.pl-ico").length === 2);
  ok(await p.$eval(".when", (e) => { const t = e.querySelector(".when-t"); return t.scrollWidth <= t.clientWidth && [...e.querySelectorAll(".when-k")].every((k) => !k.hidden) && e.querySelector(".when-more").hidden; }), "with room the whole sentence and every key show, no +N");
  const icos = await p.$$eval(".when .when-apps", (bs) => bs.map((b) => [b.firstElementChild.matches(".when-ico") && b.firstChild === b.firstElementChild,
    ...[...b.querySelectorAll(".when-ico > *")].map((i) => i.src.startsWith("data:image/svg") && Math.round(i.getBoundingClientRect().height) + "/" + parseFloat(getComputedStyle(b).fontSize))].join(":")));
  ok(icos.join() === "true:13/13,true:13/13", "outlook +1, then steam: one icon before each name shown, the text's size: " + icos);
  await p.$eval(".app", (e) => { e.style.width = ""; });
  await p.setViewportSize({ width: 1160, height: 760 });
  await shot(p, "opens-with-rest.png", "At rest");

  // 2. A click opens the pane: a line per rule in file order (only the one that can't match yet open), the Code and Links rings' rules in between, + Or, Not in, Shared keys, Keys, Order, the note
  await p.click(".when-edit");
  await p.waitForSelector(".when-pane");
  ok((await sentence(p)).expanded === "true", "Edit is selected while the pane is open");
  ok((await p.textContent(".when-pane .pane-head h2")) === "Opens when" && !(await p.$(".when-pane .pane-tabs")), "the pane is titled Opens when, with a back button");
  const lines = await p.$$eval(".when-rules > *", (e, lineOf) => e.map((x) => (x.matches(".when-other") ? "other:" + x.querySelector(".nm").textContent + ":" + x.querySelector(".r").textContent : eval(lineOf)(x))), lineOf.toString());
  ok(lines.join(" | ") === "When:Text has todo or invoice in outlook +1:closed | other:Code:Jev says yes to “Is it code?” | Or:Fits ^https?://:closed | Or:Jev says yes:open | other:Links:the selection is a link | Or:Any text:closed",
    "a line per rule, When then Or, in words; with several that can match only the empty Jev question starts open: " + lines.join(" | "));
  ok(await p.evaluate(() => document.activeElement.matches(".when-rule[data-rule='r_jev'] .when-kind")), "the open rule's Selected list takes the focus");
  for (const id of ["r_words", "r_pat", "r_text"]) await openRule(p, id);
  const rows = await p.$$eval(".when-rules > *", (e) => e.map((x) => (x.matches(".when-other") ? "other:" + x.querySelector(".nm").textContent + ":" + x.querySelector(".r").textContent
    : x.querySelector(".when-kind").textContent.trim() + ":" + x.querySelector(".apps-b").textContent.trim() + ":" + (x.querySelector(".when-x") ? "x" : "") + ":" + (x.querySelector(".when-field:not(.when-site) .chip-input") ? [...x.querySelectorAll(".when-field:not(.when-site) .token .vt")].map((t) => t.textContent).join(",")
      : x.querySelector(".pat input") ? x.querySelector(".pat input").value : x.querySelector(".when-q") ? "q=" + x.querySelector(".when-q").value : ""))));
  ok(rows.join(" | ") === "Text with words:outlook +1:x:todo,invoice | other:Code:Jev says yes to “Is it code?” | Text that fits a pattern:Any app:x:^https?:// | Jev says yes to:Any app:x:q= | other:Links:the selection is a link | Any text:Any app:x:", "rows: " + rows.join(" | "));
  ok(!(await p.$(".when-pane .pat-hint")) && !(await p.isVisible(".when-pane .pat .help")) && (await p.$eval(".when-pane .when-q", (e) => e.placeholder)) === "For example: Is it code?", "a valid pattern says nothing; the question's example");
  // a broken pattern: a warn mark right after its input (the input's warn rim); no line
  const patH = () => p.$eval(".when-rule[data-rule='r_pat']", (e) => e.offsetHeight);
  const patH0 = await patH();
  await p.fill(".when-rule[data-rule='r_pat'] .pat input", "^(https");
  const pm = await p.$eval(".when-rule[data-rule='r_pat'] .pat", (w) => { const i = w.querySelector("input"), m = w.querySelector(".help.warn"), d = document.getElementById(m.getAttribute("aria-describedby")), mid = (e) => { const r = e.getBoundingClientRect(); return r.top + r.height / 2; };
    return { shown: !m.hidden, after: m.previousElementSibling === i, rim: i.classList.contains("warn"), tip: m.title || m.dataset.tip, desc: d.textContent, off: Math.abs(mid(m) - mid(i)) }; });
  ok(pm.shown && pm.after && pm.rim && pm.tip.startsWith("This pattern looks broken: ") && pm.desc === pm.tip && pm.off < 1 && (await patH()) === patH0, "a broken pattern: its mark after the input, centred, the rim, no height: " + JSON.stringify(pm));
  await p.fill(".when-rule[data-rule='r_pat'] .pat input", "^https?://");
  ok(!(await p.isVisible(".when-rule[data-rule='r_pat'] .pat .help")) && !(await p.$eval(".when-rule[data-rule='r_pat'] .pat input", (i) => i.classList.contains("warn"))), "fixed: the mark and the rim go");
  const sec = await p.$$eval(".when-pane .wp > .lg > .when-f, .when-pane .wp > .row:not([hidden])", (e) => e.map((x) => x.querySelector(":scope > .nm, :scope > .lab, .sw-text").textContent + "=" + [...x.querySelectorAll(".apps-b, .keychip, .btn, .switch")].map((b) => b.textContent.replace(/\s+/g, "") || b.getAttribute("aria-checked")).join(",")));
  ok(sec.join(" | ") === "Not in=steam | Order=Earlier,Later", "Not in, then Order: " + sec.join(" | "));
  const keyRows = await p.$$eval(".when-pane .when-keys .kt > .lrow", (e) => e.map((x) => [...x.querySelectorAll(".keychip, .sw-text, .btn, .switch")].map((b) => b.textContent.replace(/\s+/g, "") || b.getAttribute("aria-checked")).join(",")));
  ok(keyRows.join(" | ") === "Ctrl+Space,Shared,true | Alt+1 | Key,Gesture", "Keys: the global Ctrl+Space (read-only, Shared on), the ring's Alt+1, then + Key and + Gesture: " + keyRows.join(" | "));
  ok(await p.$eval(".when-pane .when-shared .keychip.shared", (e) => e.tagName === "BUTTON" && /global/.test(e.title)), "the global key is the shared chip that goes to Shortcuts");
  // the note: a warn mark beside the Question label of the rule it is about, no line
  const jm = await p.$eval(".when-rule[data-rule='r_jev'] .when-field", (row) => { const m = row.querySelector(".help.warn"), d = m && document.getElementById(m.getAttribute("aria-describedby"));
    return m && { shown: !m.hidden, after: m.previousElementSibling.matches(".nm"), label: m.getAttribute("aria-label"), tip: m.title || m.dataset.tip, desc: d.textContent }; });
  ok(jm && jm.shown && jm.after && jm.label === "Condition problem" && jm.tip === "Type a question for Jev." && jm.desc === jm.tip && !(await p.$(".when-pane .when-note")), "the note is a mark beside the question's label: " + JSON.stringify(jm));
  // a words rule left with no words: the mark moves beside that rule's Words label, named, its message the description;
  // the rule's rows and the pane keep their height
  const paneH = () => p.$eval(".when-pane .wp", (w) => [w.scrollHeight, w.querySelector(".when-rule[data-rule='r_words']").offsetHeight].join());
  const paneH0 = await paneH();
  await p.evaluate(() => { const r = S.settings.rules.find((x) => x.id === "r_words"); window.wordsWas = r.values.splice(0); paintWhenNote(); });
  const wm = await p.$eval(".when-pane", (pane) => { const m = pane.querySelector(".help.warn[aria-label='Condition problem']"), d = document.getElementById(m.getAttribute("aria-describedby")), l = m.previousElementSibling, mid = (e) => { const r = e.getBoundingClientRect(); return r.top + r.height / 2; };
    return { row: m.closest(".when-rule").dataset.rule, field: !!m.closest(".when-field"), after: l.matches(".nm") && l.textContent === "Words", shown: !m.hidden, tip: m.title || m.dataset.tip, desc: d.textContent, live: d.getAttribute("role"), off: Math.abs(mid(m) - mid(l)), n: pane.querySelectorAll(".help.warn[aria-label='Condition problem']").length }; });
  ok(wm.row === "r_words" && wm.field && wm.after && wm.shown && wm.tip === "Add a word or address, or this never matches." && wm.desc === wm.tip && wm.live === "status" && wm.off < 1.5 && wm.n === 1 && !(await p.$(".when-pane .when-note")), "no words: the mark in that rule's Words row, after its label, centred: " + JSON.stringify(wm));
  ok((await paneH()) === paneH0, "the mark adds no height: " + (await paneH()) + " vs " + paneH0);
  await p.evaluate(() => { S.settings.rules.find((x) => x.id === "r_words").values.push(...window.wordsWas); paintWhenNote(); });
  ok(await p.$eval(".when-pane .help.warn[aria-label='Condition problem']", (m) => !!m.closest(".when-rule[data-rule='r_jev']") && (m.title || m.dataset.tip) === "Type a question for Jev."), "words back: the mark returns to the empty question");
  await p.setViewportSize({ width: 1160, height: 1000 });   // (the whole pane in the picture; at 760 it scrolls)
  await shot(p, "opens-with-pane.png", "Click: edit in the pane");
  await p.setViewportSize({ width: 1160, height: 760 });

  // 3. What a rule checks is one flat list, Anything first: the selection's kinds are picks of their own
  await p.click(".when-rule[data-rule='r_text'] .when-kind");
  const picks = await p.$$eval(".popup .opt", (e) => e.map((x) => x.textContent.trim()));
  ok(picks.length === 16 && picks[0] === "Anything" && picks[1] === "Nothing selected" && picks.includes("A link") && picks.includes("Code") && picks.at(-2) === "Text that fits a pattern" && picks.at(-1) === "Jev says yes to", "16 picks in one list, Anything first: " + picks.join(", "));
  await p.click(".popup .opt:has-text('A link')");
  ok(JSON.stringify((await rulesOf(p, "text")).at(-1)) === JSON.stringify({ when: "kind", kind: "url", values: [] }), "A link: a kind rule of url: " + JSON.stringify((await rulesOf(p, "text")).at(-1)));
  ok((await sentence(p)).text.includes("or the selection is a link,"), "the sentence follows: " + (await sentence(p)).text);
  ok(await p.isVisible(".when-rule[data-rule='r_text'] .when-kind"), "and the row stays (focus too)");

  // 4. Typing the question clears the note and the warning sign; × removes a rule; + Or adds one and its field takes the focus
  await p.fill(".when-rule[data-rule='r_jev'] .when-q", "Is it a recipe?");
  ok(!(await sentence(p)).warn && !(await p.isVisible(".when-pane .help.warn")) && (await rulesOf(p, "text"))[2].question === "Is it a recipe?", "a question typed: no note, no sign");
  await p.click(".when-rule[data-rule='r_pat'] .when-x");
  ok((await rulesOf(p, "text")).length === 3 && !(await sentence(p)).text.includes("fits"), "× removes the pattern rule");
  await p.click(".when-pane .when-add");
  ok((await rulesOf(p, "text")).length === 4 && (await rulesOf(p, "text"))[3].when === "contains" && await p.evaluate(() => document.activeElement.classList.contains("ci-in") && !!document.activeElement.closest(".when-rule")), "+ Or adds a words rule, its field focused");
  await p.keyboard.type("draft");
  await p.keyboard.press("Escape");
  ok(await p.isVisible(".when-pane"), "Escape while typing doesn't close the pane");

  // 5. A saved model's check says only Jev answers it; another ring's rule opens that ring (and the pane, the ring's, closes)
  await p.evaluate(() => { S.settings.rules.find((r) => r.id === "r_jev").model = "gpt-5"; paintTrigger(); });
  ok(await p.$eval(".when-rule[data-rule='r_jev'] .when-what .help.warn[aria-label='Only Jev']", (m) => !m.hidden && m.previousElementSibling.matches(".when-kind") && (m.title || m.dataset.tip) === "Only Jev answers yes/no checks: pick Jev") && await p.$eval(".when-rule[data-rule='r_jev'] .when-kind", (e) => e.classList.contains("warn")), "a saved model: the only-Jev mark after Selected and a warn rim");
  await p.click(".when-pane .when-other");
  await p.waitForSelector(".rb-title:text-is('Code')");
  ok(!(await p.$(".when-pane")) && !(await p.$eval(".when", (e) => e.classList.contains("on"))), "the in-between row opens the Code ring; its pane is closed");

  // 6. Back and Escape close the pane; the tabs come back
  await ring(p, "Text");
  if (await p.$(".modal")) await p.click(".modal-foot .btn:text-is('Save')");
  await p.click(".when-edit");
  await p.click(".when-pane .pane-back");
  ok(!(await p.$(".when-pane")) && await p.isVisible(".insp .pane-tabs") && await p.evaluate(() => document.activeElement.classList.contains("when-edit")), "Back closes it; focus returns to Edit");
  await p.click(".when-edit");
  await p.click(".when-pane .pane-head h2");
  await p.keyboard.press("Escape");
  ok(!(await p.$(".when-pane")), "Escape closes it");
  // a word typed without a comma is kept when the sentence is clicked straight after (its commit repaints the sentence mid-click)
  await p.click(".when-edit");
  await openRule(p, "r_words");
  await p.click(".when-rule[data-rule='r_words'] .when-field:not(.when-site) .ci-in");
  await p.keyboard.type("receipt");
  await p.click(".when-edit");
  ok(!(await p.$(".when-pane")) && (await rulesOf(p, "text"))[0].values.includes("receipt"), "the click after typing still closes the pane, the word kept");
  // Replace… takes the pane over: the sentence isn't selected any more
  await p.click(".when-edit");
  await p.click(".ring-stage .rpill >> nth=0", { button: "right" });
  await p.click(".popup .opt:has-text('Replace')");
  ok(!(await p.$(".when-pane")) && !(await p.$eval(".when", (e) => e.classList.contains("on"))) && (await sentence(p)).expanded === "false", "Replace… shows its list; the sentence is no longer selected");
  await p.keyboard.press("Escape");
  // Edit ring keeps its own rows; the order lives in the trigger's pane now
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  ok(!(await p.$(".lk-ring .row:has-text('Order')")) && await p.isVisible(".lk-ring .row:has-text('Name')"), "Edit ring has no Order row");
  await p.close();

  // 7. An earlier ring catching the press: the note says where the order is, and Earlier fixes it
  const first = setup();
  first.settings.rules = [{ id: "r_any", when: "text", ring: "code" }, { id: "r_w", when: "contains", values: ["todo"], ring: "text" }, ...base().rules.filter((r) => r.ring !== "text")];
  p = await open(first);
  await ring(p, "Text");
  ok((await sentence(p)).warn === "“Code” comes first and catches this. Use Order: Earlier.", "the note names the pane's Order: " + (await sentence(p)).warn);
  await p.click(".when-edit");
  await p.click(".when-pane .row:has-text('Order') .btn:has-text('Earlier')");
  ok(!(await sentence(p)).warn && await p.isVisible(".when-pane") && (await p.evaluate(() => S.settings.rules[0].ring)) === "text", "Earlier: Text's rule is checked first, the note goes, the pane stays");
  await p.close();

  // 8. A ring with no rule: "Opens with no key, Never opens"; its pane: the keys, Never opens and Add a condition
  p = await open(setup());
  await ring(p, "Lonely");
  s = await sentence(p);
  ok(s.text === "Opens with no key" && s.warn === "Never opens. Give it a key, a gesture or a condition." && !s.keys.length, "no rule, key or opener: " + JSON.stringify(s));
  await p.click(".when-edit");
  ok((await p.textContent(".when-pane .pane-head h2")) === "Opens with" && await p.isVisible(".when-pane .when-keys") && (await p.textContent(".when-pane .when-foot")).replace(/\s+/g, "") === "WhenAddacondition"
    && await p.isVisible(".when-pane .kt-gh .help.warn[aria-label='Never opens']"), "the pane: Keys and its Never opens mark, then Add a condition");
  await shot(p, "opens-with-none.png", "No condition");
  await p.click(".when-pane .when-add");
  ok((await p.textContent(".when-pane .pane-head h2")) === "Opens when" && (await rulesOf(p, "lonely")).length === 1 && (await sentence(p)).text.startsWith("Opens when text has"), "Add a condition: the ring now opens when");
  await p.close();

  // 9. A sub ring opens from its pill: "Opens from" that pill in its parent, its keys, no Never opens, no condition to add
  p = await open(setup());
  await ring(p, "Tools");
  s = await sentence(p);
  ok(s.text === "Opens from Tools in Links" && s.bold.join() === "Tools" && !s.warn, "a sub ring: Opens from its pill in its parent, no Never opens: " + JSON.stringify(s));
  await p.click(".when-edit");
  ok((await p.textContent(".when-pane .pane-head h2")) === "Opens with" && !(await p.$(".when-pane .when-add")) && await p.isVisible(".when-pane .when-keys")
    && (await p.textContent(".when-pane .when-from .when-jump")).replace(/\s+/g, "") === "ToolsinLinks", "its pane: From (the pill in its parent) and the keys");
  await p.evaluate(() => { curRing().hotkeys = ["^!k"]; touch(); paintTrigger(); });
  ok((await sentence(p)).text === "Opens from Tools in Links or" && (await sentence(p)).keys.join() === "Ctrl+Alt+K", "with a key: or its caps");
  await shot(p, "opens-with-sub.png", "Sub ring");
  await p.close();

  // 10. A ring opened by its own pill: "Opens from" that pill; the pane's From button opens the pill
  const loop = setup();
  loop.settings.rings.find((r) => r.id === "lonely").pills.push(pill("o2", "Again", [{ type: "ring", ring: "lonely" }]));
  p = await open(loop);
  await ring(p, "Lonely");
  s = await sentence(p);
  ok(s.text.startsWith("Opens from") && s.bold.join() === "Again" && !s.warn, "opened by its own pill: " + JSON.stringify(s));
  await p.click(".when-edit");
  const jump = (await p.textContent(".when-pane .when-from .when-jump")).replace(/\s+/g, "");
  ok(jump === "AgaininLonely", "From names the pill and its ring: " + jump);
  await shot(p, "opens-with-from.png", "From its own pill");
  await p.click(".when-pane .when-from .when-jump");
  await p.waitForSelector("#pillName");
  ok(await p.evaluate(() => S.pillId === "o2" && S.ringId === "lonely"), "From opens that pill");
  await p.close();

  // 11. A lone rule opens with its rows; its line reads When and the rule in words
  const lone = setup();
  lone.settings.rules = [{ id: "r_one", when: "nothing", apps: ["krita.exe"], ring: "text" }, ...base().rules.filter((r) => r.ring !== "text")];
  p = await open(lone);
  await ring(p, "Text");
  await p.click(".when-edit");
  await p.waitForSelector(".when-pane");
  const one = ".when-rule[data-rule='r_one']";
  ok(await p.$eval(one, lineOf) === "When:Nothing selected in krita:open", "a lone rule's line: When, the rule in words, open: " + (await p.$eval(one, lineOf)));
  const labels = await p.$$eval(`${one} > .when-f > .nm`, (e) => e.map((x) => x.textContent));
  ok(labels.join() === "Selected,App,Site,Cursor at,Cursor over", "its rows in order: " + labels);
  ok(!(await p.$(`${one} .when-x`)) && (await p.textContent(`${one} .when-app .apps-b`)) === "krita", "a lone rule has no ×; its App chip names the app, no 'In '");
  ok(await p.evaluate(() => document.activeElement.matches(".when-rule[data-rule='r_one'] .when-kind")), "its Selected list takes the focus");
  // the cards: Not in alone; then Keys, one list: the shared key first, then the ring's own
  ok(await p.$eval(".when-pane .when-not", (r) => { const c = r.parentElement, t = c.nextElementSibling, k = t.nextElementSibling;
    return c.matches(".wp > .lg") && c.children.length === 1 && t.matches("h3.kt-gh") && t.textContent === "Keys" && k.matches(".when-keys") && k.querySelector(".kt > .lrow:first-child").matches(".when-shared"); }),
    "Not in sits in a card of its own; Keys follows, titled, the shared key leading its list");
  // Order's ? says what the order does
  const help = await p.$eval(".when-pane .when-order > .lab", (l) => { const b = l.nextElementSibling, d = b && document.getElementById(b.getAttribute("aria-describedby"));
    return { at: !!b && b.matches("button.help.at-label"), title: b && b.title, desc: d && d.textContent }; });
  const ORDER_HELP = "When more than one ring fits, the earliest in this order opens.";
  ok(help.at && help.title === ORDER_HELP && help.desc === ORDER_HELP, "Order's ? comes right after its label and says: " + JSON.stringify(help));
  await p.close();

  // 12. Two rules that can match: both lines start closed; a click opens one (focus stays on its line), a second closes it;
  // + Or opens its new rule; Anything (when: any) is the line, the sentence and the saved rule
  const two = setup();
  two.settings.rules = [{ id: "r_a", when: "text", ring: "text" }, { id: "r_b", when: "files", ring: "text" }, ...base().rules.filter((r) => r.ring !== "text")];
  p = await open(two);
  await ring(p, "Text");
  await p.click(".when-edit");
  await p.waitForSelector(".when-pane");
  const A = ".when-rule[data-rule='r_a']", B = ".when-rule[data-rule='r_b']";
  const st = () => p.$$eval(".when-rules > .when-rule", (e, f) => e.map((x) => eval(f)(x) + ":" + x.querySelectorAll(".when-f").length), lineOf.toString());
  ok((await st()).join(" | ") === "When:Any text:closed:0 | Or:Files:closed:0", "both lines closed, no rows: " + (await st()).join(" | "));
  ok(await p.evaluate(() => document.activeElement.matches(".when-rule[data-rule='r_a'] .when-sum")), "no rule open: the first line takes the focus");
  await p.click(`${A} .when-sum`);
  ok((await st()).join(" | ") === "When:Any text:open:5 | Or:Files:closed:0", "a click opens that rule's rows only: " + (await st()).join(" | "));
  ok((await p.$$eval(`${A} > .when-f > .nm`, (e) => e.map((x) => x.textContent))).join() === "Selected,App,Site,Cursor at,Cursor over" && !!(await p.$(`${A} .when-x`)), "its rows, with × (two rules)");
  ok(await p.evaluate(() => document.activeElement.matches(".when-rule[data-rule='r_a'] .when-sum")), "focus stays on its line");
  await p.click(`${A} .when-sum`);
  ok((await st()).join(" | ") === "When:Any text:closed:0 | Or:Files:closed:0", "a second click closes it: " + (await st()).join(" | "));
  ok(await p.evaluate(() => document.activeElement.matches(".when-rule[data-rule='r_a'] .when-sum")), "focus still on its line");
  await p.click(".when-pane .when-add");
  ok((await st()).join(" | ") === "When:Any text:closed:0 | Or:Files:closed:0 | Or:Text has …:open:6", "+ Or adds an open words rule, the others stay closed: " + (await st()).join(" | "));
  ok((await p.textContent(".when-rules > .when-rule:last-child .when-field:not(.when-site) > .nm")) === "Words", "the new rule's field row is Words");
  // Anything: first in the list; the line, the sentence and the saved rule follow
  await openRule(p, "r_a");
  await p.click(`${A} .when-kind`);
  ok((await p.textContent(".popup .opt >> nth=0")).trim() === "Anything", "the Selected list's first row is Anything");
  await p.click(".popup .opt >> nth=0");
  ok((await p.textContent(`${A} .when-sum-t`)).startsWith("Anything"), "the line starts Anything: " + (await p.textContent(`${A} .when-sum-t`)));
  ok(/^Opens when anything\b/.test((await sentence(p)).text), "the sentence says anything: " + (await sentence(p)).text);
  const sv = await saved(p, (x) => x.rules.some((r) => r.id === "r_a" && r.when === "any"));
  ok(!!sv && JSON.stringify(sv.rules.find((r) => r.id === "r_a")) === JSON.stringify({ id: "r_a", when: "any", ring: "text" }), "the saved rule is when: any: " + JSON.stringify(sv && sv.rules.find((r) => r.id === "r_a")));
  // Anything can match, and is a catch-all a new ring's rule goes before
  ok(await p.evaluate(() => canMatch({ when: "any" }) && !canMatch({ when: "bogus" })), "canMatch: when any can match (an unknown kind can't)");
  ok((await p.evaluate(() => catchAllAt([{ when: "contains", values: ["x"] }, { when: "any" }, { when: "text" }]))) === 1, "catchAllAt puts a new ring's rule before an any rule");
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`opens-with: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
