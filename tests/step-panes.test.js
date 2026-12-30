// Every step type's pane in the pill editor, each mode where a step has modes, after a Try it run: rendered on the mock
// host and put together into contact sheets. Checks the pane standard on each: descriptions, the section order (lead fields,
// Takes, settings, More options, Gives, Last run), the headings, the labels and the Last run lines.
// node tests/step-panes.test.js [out dir] [name] 
const path = require("path");
const fs = require("fs");
const root = path.join(__dirname, "..");
const out = process.argv[2] || path.join(__dirname, "out");
const name = process.argv[3] || "panes";
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const clone = (o) => JSON.parse(JSON.stringify(o));
// every check runs, the sheets still render; the failures are listed at the end
let n = 0;
const fails = [];
const ok = (c, m) => { if (!c) fails.push(m); n++; };

// A description: one sentence of at most 10 words, a capital first and a period last, no jargon
const BANNED = /\b(templates?|fields?|lanes?|payloads?|px|variables?|regex|tokens?|carries on|stops here|for the steps after it|No AI)\b/i;
const descWhy = (t) => {
  t = String(t || "").trim();
  if (!t) return "missing";
  if (!/^\p{Lu}/u.test(t)) return "doesn't start with a capital";
  if (!/[^.]\.$/.test(t)) return "doesn't end with one period";
  if (/[.!?]\s/.test(t)) return "more than one sentence";
  if (t.split(/\s+/).length > 10) return t.split(/\s+/).length + " words";
  if (/[:;()]/.test(t)) return "has : ; or ( )";
  const b = t.match(BANNED);
  return b ? `says "${b[0]}"` : "";
};
// Screenshot, Render element and Find on screen keep their text (out of the standard's text rules)
const textExempt = (st) => st.type === "screenshot" || st.type === "box" || st.type === "find";
const DECIDE = /^(Yes, |No, |Not sure, |Jev answered |Took )/;
// A field label names a thing in plain words: no unit and no internal term
const LABEL_BANNED = /\b(px|ms|seconds?|KB|exe|templates?|variables?|regex|JSON|fields?|lanes?|payloads?|tokens?)\b|%|\{[^}]*\}/i;
// The no-code rules on a fresh step (STEPS[t].make): Find on screen, Screenshot, Render element and a click step are exempt
const freshExempt = (t) => ["screenshot", "box", "click"].includes(t);
// A Gives row says its output's one name, as its data token does ("Window · App" in its own pane is "App"), and no kind word
const KIND_WORD = /^(text|yes\/no|number|picture)$/;
const givesRows = () => [...document.querySelectorAll(".insp .df-gives .gv-row")].map((r) => ({ l: r.querySelector(".gv-l").textContent, k: (r.querySelector(".gv-k") || {}).textContent || "", dk: r.dataset.k }));
const givesOk = (rows, where) => {
  for (const r of rows) {
    ok(r.l === r.dk || r.dk.endsWith(" · " + r.l), `${where} Gives row "${r.l}" isn't the name its data token uses ("${r.dk}")`);
    ok(!KIND_WORD.test(r.k.trim()), `${where} Gives row "${r.l}" shows the kind word "${r.k}"`);
  }
};

if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { poll, flushSave } = require("./lib/wait");

// [title, the steps before it, the step]
// (Find on screen is an Ask AI find question: the one from before Ask AI, id "", gives the old key spot)
const SHOT = { type: "screenshot", id: "s1" }, FIND = { type: "ai", id: "s2", model: "jev", input: "{s1.picture}", questions: [{ id: "", kind: "find", name: "Found spot", text: "{prompt}" }] };
const ANSWER = { type: "ai", id: "s1", model: "jev", input: ["{prompt}", "{selection}"], quick: true, questions: [{ id: "q1", kind: "yesno", name: "Yes or no question", text: "Is typed_text a plain yes or no question?", named: true },
  { id: "q2", kind: "yesno", name: "Needs a lookup", text: "Does answering need outside information?", named: true }, { id: "q3", kind: "yesno", name: "Answer", text: "Is the answer yes?", named: true }] };
const AI = { type: "ai", id: "s1", model: "haiku", instruction: "Fix the spelling", message: "{selection}" };
const VARIANTS = [
  ["Ask AI · writing", [], AI],
  // Ask AI asking questions (one yes or no: its lanes; four of every kind)
  ["Ask AI · one yes or no", [], { type: "ai", model: "jev", input: "{selection}", questions: [{ id: "q1", kind: "yesno", name: "Scam", text: "Is this a scam?", named: true }], sure: 80 }],
  ["Ask AI · four questions", [SHOT], { type: "ai", model: "jev", input: "{s1.picture}", questions: [
    { id: "q1", kind: "yesno", name: "Drinkable", text: "Is there something to drink?", named: true },
    { id: "q2", kind: "sort", name: "Kind", text: "What kind of item is in the middle?", named: true, choices: [{ name: "Cleaning", about: "Soap and sprays" }, { name: "Food" }] },
    { id: "q3", kind: "rate", name: "Tidy", text: "How tidy is the shelf?", named: true, levels: ["Messy", "OK", "Tidy"] },
    { id: "q4", kind: "find", name: "Water", text: "Where is the water?", named: true }] }],
  // (a fourth item: the question whose row is open in the pane)
  ["Ask AI · Find, If not found", [SHOT], { type: "ai", model: "jev", input: "{s1.picture}", questions: [{ id: "q1", kind: "find", name: "Save button", text: "Where is the Save button?", named: true }], ifNotFound: "continue" }, 0],
  ["Ask AI · Find by text", [SHOT], { type: "ai", model: "jev", input: "{s1.picture}", questions: [{ id: "q1", kind: "find", by: "text", name: "Sign in", text: "Sign in", named: true }] }, 0],
  // a check a model on this PC answered, as the load migrates it: a writing step, then an If on its answer
  ["If · AI answer is Yes", [{ type: "ai", id: "s1", model: "qwen", instruction: "Answer only Yes or No. Is it code?", message: "{selection}" }],
    { type: "if", source: "s1.answer", test: "is", values: ["Yes"] }],
  // Ask AI in the chat panel (Show an answer's shortcut): System prompt empty = the standard answer, Search the web on
  ["Ask AI · in the chat panel", [], { type: "ai", panel: true, model: "haiku", web: true, instruction: "", message: "{prompt}", continue: true }],
  ["Ask AI · makes a picture", [], { type: "ai", panel: false, model: "sun", instruction: "", message: "A red fox" }],
  // Answer it's: what you type and the selected text at once, then an If on all three answers
  ["Ask AI · What I type + Selected text", [], ANSWER],
  ["If, three conditions (all)", [ANSWER], { type: "if", match: "all", conds: [{ source: "s1.q1", test: "is", values: ["Yes"] }, { source: "s1.q2", test: "is", values: ["No"] },
    { source: "s1.q3_confidence", test: "above", n: 89 }], yesSteps: [{ type: "notify", text: "{s1.q3}" }, { type: "stop" }] }],
  ["If, two conditions (any)", [], { type: "if", match: "any", conds: [{ source: "selection", test: "regex", pattern: "\\d{5}" }, { source: "app", test: "is", apps: ["excel.exe"] }] }],
  ["Input · Pick one", [], { type: "ask", options: ["English", "French"] }],
  ["Input · Yes or no", [], { type: "ask", mode: "yesno" }],
  ["Screenshot", [], { type: "screenshot" }],
  ["Screenshot · A region I drag", [], { type: "screenshot", capture: "region" }],
  ["Read text", [SHOT], { type: "readtext" }],
  ["Pick a color", [], { type: "pickcolor" }],
  ["Render element", [SHOT, FIND], { type: "box", where: "{s2.spot}" }],
  ["Click", [SHOT, FIND], { type: "click", where: "{s2.spot}", part: "centre", button: "left", dx: "0", dy: "0" }],
  ["If · a yes or no answer", [{ type: "ai", id: "s1", model: "jev", input: "{selection}", questions: [{ id: "q1", kind: "yesno", name: "Drinkable", text: "Is there something to drink?", named: true },
    { id: "q2", kind: "sort", name: "Kind", text: "What kind?", named: true, choices: [{ name: "Food" }] }] }], { type: "if", source: "s1.q1", test: "is", values: ["Yes"] }],
  ["If · text contains", [],{ type: "if", source: "selection", test: "contains", values: ["invoice"], yesSteps: [{ type: "copy", text: "{selection}" }] }],
  ["If · text matches a pattern", [], { type: "if", source: "selection", test: "regex", pattern: "i)invoice" }],
  ["If · chat panel is open", [], { type: "if", source: "panel", test: "open", yesSteps: [{ type: "panel", action: "close" }] }],
  ["If · app in front", [], { type: "if", source: "app", test: "is", apps: ["excel.exe"] }],
  ["If · day and time", [], { type: "if", source: "time", test: "weekday", days: ["mon", "tue", "wed", "thu", "fri"] }],
  ["If · a file", [], { type: "if", source: "file", test: "exists", path: "Notes.md" }],
  ["Stop", [], { type: "stop" }],
  ["Set a value", [], { type: "set", name: "Email subject", value: "{selection}" }],
  ["Text · Uppercase", [], { type: "transform", op: "upper", text: "{selection}" }],
  ["Text · Find and replace", [], { type: "transform", op: "replace", text: "{selection}", find: "utm_", with: "" }],
  ["Text · Pull out", [], { type: "transform", op: "extract", what: "link", text: "{selection}" }],
  ["Text · Pull out a pattern", [], { type: "transform", op: "extract", what: "pattern", pattern: "\\d+", text: "{selection}" }],
  ["Paste text", [AI], { type: "paste", text: "{result}" }],
  ["Copy to clipboard", [AI], { type: "copy", text: "{result}" }],
  ["Show a message", [], { type: "notify", text: "Done" }],
  ["Read a file", [], { type: "readfile", file: "todo.md" }],
  ["Append to file", [], { type: "append", file: "Notes.md", text: "{selection}", stamp: true }],
  ["Save as a file", [], { type: "savefile", text: "{selection}", name: "Note.txt" }],
  ["Save as a file · Clipboard in Documents", [], { type: "savefile", from: "clipboard", name: "Picture.png", folder: "documents" }],
  ["Rename files · Pattern", [], { type: "rename", files: "{files}", pattern: "{date} {name} {n}" }],
  ["Rename files · Find and replace", [], { type: "rename", files: "{files}", how: "replace", find: "IMG_", replace: "Trip " }],
  ["Rename files · Names from AI", [{ type: "ai", id: "s1", model: "haiku", instruction: "Name these pictures, one per line", message: "{files}" }], { type: "rename", files: "{files}", how: "ai", names: "{s1.answer}" }],
  ["Rename files · Undo", [], { type: "rename", action: "undo" }],
  ["Convert images", [], { type: "convert", files: "{files}" }],
  ["Convert images · JPG, longest side", [], { type: "convert", files: "{files}", format: "jpg", resize: "long", px: 1280, quality: 80 }],
  ["Convert images · Files, same as a picture", [SHOT], { type: "convert", files: "{files}", resize: "same", like: "{s1.picture}" }],
  ["Convert images · A picture, same as a picture", [SHOT, { type: "screenshot", id: "s2", capture: "region" }], { type: "convert", files: "{s1.picture}", resize: "same", like: "{s2.picture}" }],
  ["Control the music", [], { type: "media", action: "playpause" }],
  ["Control the music · Mic", [], { type: "media", action: "mic" }],
  ["Control the music · Output", [], { type: "media", action: "output", device: "{0.0.0.00000000}.{c81f-hp}", deviceName: "ヘッドホン (WH-1000XM5)" }],
  ["Open a website", [], { type: "open", url: "https://www.google.com/search?q={selection}" }],
  ["API call · GET", [], { type: "api", method: "GET", url: "https://example.com/v1/search?q={selection}", headers: "", body: "", fields: ["data.items.0.name"] }],
  ["API call · POST", [], { type: "api", method: "POST", url: "https://example.com/v1/notes", headers: "Content-Type: application/json", body: "{\"text\": \"{selection}\"}", fields: [] }],
  ["Chat panel · Last answer", [], { type: "panel", action: "open" }],
  ["Chat panel · History", [], { type: "panel", action: "open", what: "history" }],
  ["Chat panel · Find a conversation", [], { type: "panel", action: "open", what: "words", words: "{selection}" }],
  ["Chat panel · Open or close", [], { type: "panel", action: "toggle" }],
  ["Chat panel · Close", [], { type: "panel", action: "close" }],
  ["Chat panel · Show text", [], { type: "panel", action: "show", text: "{selection}" }],
  ["Note · Add to a note", [], { type: "note" }],
  ["Note · Add an answer to a picked note", [AI], { type: "note", note: "9f2c4a7b1e3d5068", noteTitle: "Groceries", what: "{s1.answer}", show: "none" }],
  ["Note · Open", [], { type: "note", do: "open", show: "panel" }],
  ["Note · Close", [], { type: "note", do: "close" }],
  ["Find files", [], { type: "files", query: "{selection}" }],
  ["Open a ring", [], { type: "ring", ring: "files" }],
  ["Show bookmarks", [], { type: "bookmarks", browser: "", folder: "bar/Recipes" }],
  ["Clipboard history", [], { type: "clipboard" }],
  ["Window · Bring to front", [], { type: "window", action: "focus", target: "app", app: "spotify.exe" }],
  ["Window · Close", [], { type: "window", action: "close", target: "front" }],
  ["Window · In front", [], { type: "window", action: "focus", target: "front" }],
  ["Window · Keep on top", [], { type: "window", action: "top", onTop: "on", target: "app", app: "spotify.exe" }],
  ["Window · Move to", [], { type: "window", action: "move", screen: "2", place: "right-third", target: "front" }],
  ["Window · Move to custom", [], { type: "window", action: "move", place: "custom", left: 5, top: 5, width: 60, height: 90, target: "app", app: "spotify.exe" }],
  ["Window · Next window", [], { type: "window", action: "next", target: "front" }],
  ["System · Keep awake", [], { type: "system", action: "awake", awake: "on" }],
  ["System · Keep awake for a while", [], { type: "system", action: "awake", awake: "for", minutes: 45, display: true }],
  ["System · Theme", [], { type: "system", action: "theme", theme: "switch" }],
  ["System · Brightness", [], { type: "system", action: "brightness", change: "up", amount: 20, screen: "mouse" }],
  ["System · Wi-Fi or Bluetooth", [], { type: "system", action: "wireless", radio: "wifi", turn: "toggle" }],
  ["System · Bluetooth off", [], { type: "system", action: "wireless", radio: "bluetooth", turn: "off" }],
  ["Run a program", [], { type: "run", command: "notepad.exe", args: "{selection}" }],
  ["Run a program · New copy", [], { type: "run", command: "notepad.exe", args: "", newCopy: true }],
  ["Press keys", [], { type: "keys", keys: "^v" }],
  ["Replay", [], { type: "actions", moves: false, speed: 1, actions: [{ do: "type", text: "hello", app: "notepad.exe", gap: 0 }] }],
  ["Wait", [], { type: "wait", ms: 500 }],
];
const PER_SHEET = 8;

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium);
  const errors = [];
  const settings = clone(DEFAULTS);
  settings.models.push({ id: "qwen", name: "Qwen", provider: "local", model: "qwen3.5:2b" });   // a model on this PC (it writes)
  settings.models.push({ id: "sun", name: "Sunburst", provider: "openai", model: "gpt-image-2.5-sunburst" });   // one that makes a picture
  const ring = settings.rings.find((x) => x.id === "text");
  VARIANTS.forEach(([, before, st], i) => ring.pills.push({ id: "pv" + i, label: "V" + i, slot: "", input: "none", hint: "", steps: [...clone(before), clone(st)] }));
  const p = await browser.newPage({ viewport: { width: 1360, height: 2400 } });   // tall enough for Find on screen's pane
  await p.clock.install();
  p.on("pageerror", (e) => errors.push(e.message));
  await p.addInitScript((o) => { window.rondellMock = o; }, { settings, defaults: clone(DEFAULTS), barText: "Where is the Save button?" });
  const shots = [];
  let fresh = [];   // [type, STEPS[type].make(firstModelId())] for each of STEP_ORDER
  // the pane down to its last visible child, so the sheets have no empty space
  const clipOf = (pg) => pg.evaluate(() => {
    const insp = document.querySelector(".insp"), r = insp.getBoundingClientRect();
    const kids = [...insp.children].filter((e) => !e.hidden && e.getClientRects().length > 0);
    const bottom = kids.length ? kids[kids.length - 1].getBoundingClientRect().bottom : r.bottom;
    return { x: r.left, y: r.top, width: r.width, height: Math.min(bottom + 20, innerHeight) - r.top };
  });
  for (let i = 0; i < VARIANTS.length; i++) {
    await p.goto("about:blank");
    await p.goto("file://" + path.join(root, "settings", "index.html") + `#still=1&page=rings&ring=text&edit=pv${i}`);
    await p.waitForSelector(".pill-panel .step-sum");
    await p.evaluate(() => { document.querySelector(".app").style.height = "100vh"; });   // the mock window is 900 px at most: as tall as the viewport, so no pane scrolls
    const last = p.locator(".ed-steps > .steps > .step").last();
    await last.locator(":scope > .step-head > .st-go").evaluate((b) => b.click());   // Run up to here
    for (let k = 0; k < 4; k++) await p.clock.runFor(1000);   // the prompt bar, then the mock's reply
    await p.waitForFunction(() => !TRY.busy && !TRY.ask && !!TRY.res);
    await last.locator(".step-main").first().click();
    const [title, , st, openQ] = VARIANTS[i];
    if (openQ != null) await p.locator(".insp .q-row").nth(openQ).click();
    await p.mouse.move(0, 0);
    if (i === 0) {
      // the catalog: every step type has a description by the rules and a pane on the sheets
      fresh = await p.evaluate(() => STEP_ORDER.map((t) => [t, STEPS[t].make(firstModelId())]));
      const cat = await p.evaluate(() => STEP_ORDER.map((t) => ({ t, desc: STEPS[t] && STEPS[t].desc })));
      for (const { t, desc } of cat) {
        ok(!!String(desc || "").trim(), `STEPS.${t}.desc is missing`);
        if (!textExempt({ type: t })) { const w = descWhy(desc); ok(!w, `STEPS.${t}.desc ${w}: "${desc}"`); }
        ok(VARIANTS.some(([, , v]) => v.type === t), `${t} has no pane in VARIANTS`);
      }
    }
    const pane = await p.evaluate((type) => {
      const vis = (e) => !e.hidden && e.getClientRects().length > 0;
      const insp = document.querySelector(".insp"), body = insp.querySelector(".step-body"), run = insp.querySelector(".ins-run");
      const kids = [...body.children], takes = kids.find((e) => e.matches(".df:not(.df-gives)")), gives = kids.find((e) => e.matches(".df-gives"));
      const more = kids.find((e) => e.matches(".more-b")), at = (e) => kids.indexOf(e), shown = kids.filter(vis);
      const T = STEPS[type] || {};
      const own = (e) => [...e.childNodes].filter((x) => x.nodeType === 3).map((x) => x.textContent).join("").trim();
      const labels = [...insp.querySelectorAll(".step-body .field > label, .ed-bar label")].map((e) => e.textContent.trim())
        .concat([...insp.querySelectorAll(".in-l")].map(own)).filter(Boolean);
      const whole = [...insp.querySelectorAll(".step-body .field > label, .in-l")].map((e) => e.textContent.trim()).filter(Boolean);   // with an .in-l's unit
      const heads = run && vis(run) ? [...run.querySelectorAll(".try-trace .tt-t")].map((e) => e.textContent) : [];
      return {
        desc: (insp.querySelector(".ins-desc") || {}).textContent || "",
        headings: [...insp.querySelectorAll(".ins-rh .lbl")].map((e) => e.textContent.trim()),
        // before Takes: only the lead fields (the first T.lead, or ones marked lead)
        beforeTakes: takes ? kids.slice(0, at(takes)).filter((e, k) => !(k < (T.lead || 0) || (e.dataset && e.dataset.sec === "lead"))).map((e) => e.className || e.tagName) : [],
        takesOutside: [...body.querySelectorAll("[data-sec=takes]")].filter((e) => !(takes && takes.contains(e))).length,
        moreOk: !more || ((!takes || at(takes) < at(more)) && (!gives || at(more) < at(gives))),
        givesLast: !gives || !vis(gives) || shown[shown.length - 1] === gives,
        lastShown: shown.length ? shown[shown.length - 1].className : "",
        runAfter: !!run && vis(run) && !!(body.compareDocumentPosition(run) & Node.DOCUMENT_POSITION_FOLLOWING),
        labels, whole,
        lines: heads,
        // every card's name and its short setting, quoted user text left out
        cards: [...document.querySelectorAll(".ed-steps .step-sum")].map((e) => [(e.querySelector(".step-name") || {}).textContent || "",
          ((e.querySelector(".step-set") || {}).textContent || "").replace(/“[^”]*”/g, "")]),
        ms: run ? run.querySelectorAll(".try-trace .tt-ms").length : 0,
      };
    }, st.type);
    const exempt = textExempt(st), where = `${title}:`;
    if (!exempt) { const w = descWhy(pane.desc); ok(!w, `${where} the description ${w}: "${pane.desc}"`); }
    else ok(!!pane.desc.trim(), `${where} no description`);
    const odd = pane.headings.filter((h) => !["Takes", "Gives", "Last run"].includes(h));
    ok(!odd.length, `${where} headings other than Takes, Gives, Last run: ${odd.join(", ")}`);
    ok(!pane.beforeTakes.length, `${where} not a lead field before Takes: ${pane.beforeTakes.join(", ")}`);
    ok(!pane.takesOutside, `${where} ${pane.takesOutside} Takes input(s) outside the Takes block`);
    ok(pane.moreOk, `${where} More options isn't between Takes and Gives`);
    ok(pane.givesLast, `${where} Gives isn't the last section (last: ${pane.lastShown})`);
    ok(pane.runAfter, `${where} no Last run after the fields`);
    if (!exempt) for (const l of pane.labels) {
      ok(/^\P{L}*\p{Lu}/u.test(l) && !/[?()]/.test(l) && !/:$/.test(l), `${where} label "${l}" isn't a sentence-case noun phrase`);
    }
    // a unit goes beside the input ("Move right" … px), never in brackets in the label: every step, More options' too (its
    // closed fields are in the pane, hidden)
    for (const l of pane.labels) ok(!/[()[\]]/.test(l), `${where} label "${l}" has a bracket: put the unit beside the input`);
    if (!exempt) for (const l of pane.whole) { const b = l.match(LABEL_BANNED); ok(!b, `${where} label "${l}" says "${b && b[0]}" (a unit or an internal term)`); }
    // a card's setting never says its step's first word again ("Window · Window in front")
    for (const [name, set] of pane.cards) {
      const w = ((name.match(/\p{L}+/u) || [""])[0]).toLowerCase();
      ok(!w || !(set.toLowerCase().match(/\p{L}+/gu) || []).includes(w), `${where} the card "${name} · ${set}" says "${w}" again`);
    }
    ok(pane.lines.length > 0, `${where} no Last run lines`);
    for (const l of pane.lines) ok(!/stops here|Went the|[{^]/.test(l), `${where} Last run line "${l}"`);
    if ((st.type === "if" || st.type === "ask"|| st.type === "jev" || (st.type === "ai" && (st.questions || []).length === 1 && st.questions[0].kind === "yesno")) && !textExempt(st) && pane.lines.length)
      ok(DECIDE.test(pane.lines[0]), `${where} the first Last run line doesn't start with the decision: "${pane.lines[0]}"`);
    ok(!pane.ms, `${where} ${pane.ms} Last run line(s) with a time of their own`);
    givesOk(await p.evaluate(givesRows), where);
    // a Gives row is one 44 px line: a long value ends in …, its name never wraps
    for (const g of await p.$$eval(".insp .df-gives .gv-row", (e) => e.filter((r) => r.querySelector(".gv-v")).map((r) => ({ l: r.querySelector(".gv-l").textContent, h: Math.round(r.getBoundingClientRect().height), lh: Math.round(r.querySelector(".gv-l").getBoundingClientRect().height),
      end: Math.round(r.getBoundingClientRect().right - parseFloat(getComputedStyle(r).paddingRight) - r.querySelector(".gv-v").getBoundingClientRect().right) }))))
      ok(g.h === 44 && g.lh <= 20 && Math.abs(g.end) <= 1, `${where} Gives row "${g.l}" isn't one 44 px line with its value at the right edge: ${JSON.stringify(g)}`);
    // a number field (numField) is a row: the number, its unit and data button on the label's line, the right edge
    for (const f of await p.$$eval(".insp .step-body > .field:has(> .num-f)", (e) => e.map((x) => { const l = x.querySelector(":scope > label").getBoundingClientRect(), n = x.querySelector(":scope > .num-f").getBoundingClientRect(), r = x.getBoundingClientRect();
      return { l: x.querySelector(":scope > label").textContent, same: Math.abs((l.top + l.bottom) / 2 - (n.top + n.bottom) / 2) <= 1, right: Math.abs(n.right - (r.right - parseFloat(getComputedStyle(x).paddingRight))) <= 1 }; })))
      ok(f.same && f.right, `${where} the number field "${f.l}" isn't on its label's line at the right edge: ${JSON.stringify(f)}`);
    const file = path.join(out, `.pane-${i}.png`);
    await p.screenshot({ path: file, clip: await clipOf(p) });
    shots.push([title, file]);
    // every dropdown of the pane lists rows only: no section header or group label
    const dds = p.locator(".insp .step-body button.dd:visible");
    for (let k = 0, m = await dds.count(); k < m; k++) {
      await dds.nth(k).click();
      await p.waitForSelector(".popup .dd-list");
      const heads = await p.$$eval(".popup .dd-list .dd-sec, .popup .dd-list [role=group][aria-label]", (e) => e.map((x) => x.textContent.trim() || x.getAttribute("aria-label") || "divider"));
      ok(!heads.length, `${where} dropdown ${(await dds.nth(k).getAttribute("aria-label")) || k} has a header or group label: ${heads.join(", ")}`);
      await p.keyboard.press("Escape");
      await p.waitForSelector(".popup .dd-list", { state: "detached" });
    }
  }

  // The no-code rules, on every step type as the + makes it (a new type must pass): each Takes input shows something (a
  // datum, text, a choice, or the datum STEPS[t].empty stands for) or the card warns what's still to choose; no label says
  // a unit or an internal term; Read a file's and Append's File take data. Then auto-fill: a step added through the + picks
  // the nearest earlier whole text
  const S2 = clone(DEFAULTS), ring2 = S2.rings.find((x) => x.id === "text");
  const FRESH = fresh.filter(([t]) => !freshExempt(t));
  FRESH.forEach(([t, st]) => ring2.pills.push({ id: "pf_" + t, label: t, slot: "", input: "none", hint: "", steps: [clone(st)] }));
  // [title, pill id, the steps before the +, the picker card, the saved step's key, what it holds (s1: the step before)]
  const ADDED = [
    ["Ask an AI after Read a file", "pa_read", [{ type: "readfile", id: "s1", file: "todo.md" }], "ai", "message", "{s1.text}"],
    ["Text after Ask an AI", "pa_ai", [clone(AI)], "transform", "text", "{s1.answer}"],
    ["If after Ask me", "pa_ask", [{ type: "ask", id: "s1", options: ["English", "French"] }], "if", "source", "s1.choice"],
    ["Ask an AI at the top", "pa_top", [], "ai", "message", "{selection}"],
  ];
  for (const [, id, steps] of ADDED) ring2.pills.push({ id, label: id, slot: "", input: "none", hint: "", steps: clone(steps) });
  ring2.pills.push({ id: "pw_open", label: "pw_open", slot: "", input: "none", hint: "", steps: [{ type: "open", url: "" }] });   // a problem's warn mark
  const q = await browser.newPage({ viewport: { width: 1360, height: 2400 } });
  q.on("pageerror", (e) => errors.push(e.message));
  const saves = [];
  q.on("console", async (m) => { if (m.text().startsWith("[mock host] save")) { const v = await m.args()[1].jsonValue().catch(() => undefined); if (v !== undefined) saves.push(v); } });
  const pillIn = (s, id) => s.rings.flatMap((x) => x.pills).find((x) => x.id === id);
  const saved = async (id, test) => {
    const s = await poll(async () => { await flushSave(q); return saves.filter((x) => pillIn(x, id) && test(pillIn(x, id))).at(-1); }, { what: `a save of ${id}` });
    return pillIn(s, id);
  };
  await q.addInitScript((o) => { window.rondellMock = o; }, { settings: S2, defaults: clone(DEFAULTS) });
  const openPill = async (id, wait) => {
    await q.goto("about:blank");
    await q.goto("file://" + path.join(root, "settings", "index.html") + `#still=1&page=rings&ring=text&edit=${id}`);
    await q.waitForSelector(wait);
    await q.evaluate(() => { document.querySelector(".app").style.height = "100vh"; });
  };
  for (const [t] of FRESH) {
    await openPill("pf_" + t, ".pill-panel .step-sum");
    await q.locator(".ed-steps > .steps > .step").first().locator(".step-main").first().click();
    const r = await q.evaluate((type) => {
      const insp = document.querySelector(".insp"), T = STEPS[type] || {}, card = document.querySelector(".ed-steps > .steps > .step"), st = card.st;
      const own = (e) => [...e.childNodes].filter((x) => x.nodeType === 3).map((x) => x.textContent).join("").trim();
      // an empty template field is fine while the step reads a datum by itself for it (one per STEPS[t].empty key it leaves empty)
      let spare = Object.keys((typeof T.empty === "function" ? T.empty(st) : T.empty) || {}).filter((k) => !String(st[k] || "").trim()).length;
      // (or its placeholder names the default an empty one stands for: Ask AI's System prompt in the chat panel)
      const byDefault = (u) => [...u.querySelectorAll(".tpl-edit")].some((e) => e.dataset.ph === "Standard answer");
      const units = [...insp.querySelectorAll(".df-in .in-row, .df-in .field")].filter((u) => !u.querySelector(".field, .in-row") && !(u.parentElement && u.parentElement.closest(".in-row")));
      const bare = [], tplEmpty = (u) => !!u.querySelector(".tpl-edit") && ![...u.querySelectorAll(".tpl-edit")].some((e) => e.textContent.replace(/\u200b/g, "").trim() || e.querySelector(".token"));
      for (const u of units) {
        const label = u.matches(".in-row") ? own(u.querySelector(".in-l")) : ((u.querySelector(":scope > label") || {}).textContent || "").trim();
        if (!u.querySelector(".tpl-edit, .dd, input, textarea, .chip-input, .keys, [role=switch], .switch")) continue;   // no input to fill
        const shows = !!u.querySelector(".token, .dtok, .token, .keychip, .switch, [role=switch], [aria-checked=true], .dd-label:not(.ph)")
          || [...u.querySelectorAll("input:not(.ci-in):not([type=checkbox]), textarea")].some((i) => i.value.trim())
          || [...u.querySelectorAll(".tpl-edit")].some((e) => e.textContent.replace(/\u200b/g, "").trim());
        if (shows) continue;
        if (tplEmpty(u) && spare > 0) { spare--; continue; }
        if (tplEmpty(u) && byDefault(u)) continue;
        bare.push(label || u.className);
      }
      const fileTpl = (l) => { const f = [...insp.querySelectorAll(".step-body .field")].find((x) => (x.querySelector(":scope > label") || {}).textContent === l); return !f ? "none" : f.querySelector(".tpl-edit") ? "tpl" : "plain"; };
      return {
        title: T.title || type, bare, warned: !!card.querySelector(":scope > .step-head .step-sum .step-warn"), file: fileTpl("File"),
        labels: [...insp.querySelectorAll(".step-body .field > label, .in-l")].map((e) => e.textContent.trim()).filter(Boolean),
      };
    }, t);
    if (r.warned || !r.bare.length) ok(true, "");
    else for (const l of r.bare) ok(false, `fresh ${r.title}: "${l}" shows nothing (no data, text, choice or default) and its card warns of nothing`);
    for (const l of r.labels) { const b = l.match(LABEL_BANNED); ok(!b, `fresh ${r.title}: label "${l}" says "${b && b[0]}" (a unit or an internal term)`); }
    if (t === "readfile" || t === "append") ok(r.file === "tpl", `fresh ${r.title}: File isn't a template field with + Add data (${r.file})`);
    givesOk(await q.evaluate(givesRows), `fresh ${r.title} (before a run):`);   // before a run: no kind word in place of a value
  }
  // What a step lacks is a warn mark right after its field's label, centred on the label line, never a line: an Open a
  // website with no address; its field is as tall as with one
  await openPill("pw_open", ".pill-panel .step-sum");
  await q.locator(".ed-steps > .steps > .step").first().locator(".step-main").first().click();
  const markOf = () => q.evaluate(() => {
    const f = [...document.querySelectorAll(".insp .step-body .field")].find((x) => (x.querySelector(":scope > label") || {}).textContent === "Web address");
    const m = f && f.querySelector(":scope > .df-need"), why = m && document.getElementById(m.getAttribute("aria-describedby"));
    const lr = f.querySelector(":scope > label").getBoundingClientRect(), mr = m && !m.hidden && m.getBoundingClientRect();
    return { h: Math.round(f.getBoundingClientRect().height), shown: !!mr, after: !!m && m.previousElementSibling === f.querySelector(":scope > label"), label: m && m.getAttribute("aria-label"),
      msg: m && (m.title || m.dataset.tip), why: why && why.textContent, role: why && why.getAttribute("role"), lines: f.querySelectorAll("p, .warn-t").length,
      mid: mr ? Math.abs((mr.top + mr.bottom) / 2 - (lr.top + lr.bottom) / 2) : -1, gap: mr ? Math.round(mr.left - lr.right) : -1 };
  });
  const noUrl = await markOf();
  ok(noUrl.shown && noUrl.after && noUrl.msg === "No web address" && noUrl.why === noUrl.msg && noUrl.role === "status" && !!noUrl.label && !noUrl.lines,
    "Open a website with no address: a warn mark right after Web address, its message in its describedby span, no line: " + JSON.stringify(noUrl));
  ok(noUrl.mid <= 1 && noUrl.gap >= 2 && noUrl.gap <= 10, "the mark sits on the label line, centred, beside the label: " + JSON.stringify(noUrl));
  await q.click(".insp .field:has(> label:text-is('Web address')) .tpl-edit");
  await q.keyboard.type("https://example.com");
  const withUrl = await markOf();
  ok(!withUrl.shown && withUrl.why === "" && withUrl.h === noUrl.h, `with an address the mark hides and the field keeps its height (${noUrl.h} → ${withUrl.h} px): ` + JSON.stringify(withUrl));
  const added = [];
  for (const [title, id, before, k, key, want] of ADDED) {
    await openPill(id, ".ed-steps .add-step");
    await q.click(".ed-steps .add-step");
    await q.locator(`.insp .step-pick .scard[data-k='${k}'] .sc-main`).last().click();   // its group's card, not Suggested next's
    const pl = await saved(id, (x) => x.steps.length === before.length + 1);
    const got = pl.steps[before.length][key];
    ok(got === want, `added ${title}: ${key} is ${JSON.stringify(got)}, not ${JSON.stringify(want)}`);
    await q.locator(".ed-steps > .steps > .step").last().locator(".step-main").first().click();
    await q.mouse.move(0, 0);
    const file = path.join(out, `.added-${added.length}.png`);
    await q.screenshot({ path: file, clip: await clipOf(q) });
    added.push([title, file]);
  }

  // the sheets: panes side by side, each under its title
  const sheet = await browser.newPage({ viewport: { width: 400 * 4 + 40, height: 400 } });
  const writeSheet = async (part, file) => {
    const cells = part.map(([t, f]) => `<figure><figcaption>${t}</figcaption><img src="data:image/png;base64,${fs.readFileSync(f).toString("base64")}"></figure>`).join("");
    await sheet.setContent(`<style>body{margin:0;padding:20px;background:#141312;display:grid;grid-template-columns:repeat(4,392px);gap:20px 8px;align-items:start;font:600 13px Segoe UI,sans-serif;color:#c2c0b6}
      figure{margin:0}figcaption{padding:0 0 6px}img{display:block;width:372px;border:1px solid #333}</style>${cells}`);
    await sheet.screenshot({ path: path.join(out, file), fullPage: true });
  };
  for (let s = 0; s * PER_SHEET < shots.length; s++) await writeSheet(shots.slice(s * PER_SHEET, (s + 1) * PER_SHEET), `${name}-${s + 1}.png`);
  await writeSheet(added, `${name}-added.png`);
  for (const [, f] of [...shots, ...added]) fs.unlinkSync(f);
  await browser.close();
  if (errors.length) { console.error("FAIL: page errors: " + errors.join(" | ")); process.exit(1); }
  console.log(`${shots.length} panes in ${Math.ceil(shots.length / PER_SHEET)} sheets`);
  if (fails.length) { for (const m of fails) console.error("FAIL: " + m); console.error(`${fails.length} of ${n} checks failed`); process.exit(1); }
  console.log(`${n} checks passed`);
})().catch((e) => { console.error("FAIL: " + (e.stack || e)); process.exit(1); });
