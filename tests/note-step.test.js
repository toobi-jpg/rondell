// The Note step (one step for the note window: Add to a note, Open, Close): its spec and catalog entry, the load's
// migration, its pane for each What to do (Note, Add, Show), the notes list (op notes) and a note since gone, its card
// lines and Try it lines on every path, no Gives, the auto icon, the three note recipes on the shelf, and a pill built in
// the editor (AI summary → a picked note → the panel) run with Try it.
// node tests/note-step.test.js [out dir]  (-open, -close, -add-answer)
const path = require("path");
const fs = require("fs");
const { isDeepStrictEqual } = require("util");
const A =require(path.join(__dirname, "..", "settings", "agent.js"));
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const CAT = require(path.join(__dirname, "agent-eval.catalog.json"));
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// 1. The builder: do, note, what, show (no selection any more), a catalog entry, no risk tag
const F = A.SPECS.note && A.SPECS.note.fields;
ok(F && ["do", "note", "what", "show"].every((k) => k in F) && !("selection" in F) && !("noteTitle" in F) && CAT.steps.some((s) => s.type === "note"), "a spec (without noteTitle: it stays on this PC) and a catalog entry for note");
ok(JSON.stringify(F.do.values) === '["add","open","close"]' && JSON.stringify(F.show.values) === '["sticky","panel","none"]' && F.what.kind === "tpl", "its enums and what");
ok(["add", "open", "close"].every((d) => !A.riskOf({ type: "note", do: d })), "Note: no risk tag");
ok(/- note: Note\..*notes/.test(A.systemPrompt(CAT)), "the prompt lists the Note step");
const warns = [];
const built = A.normStep({ type: "note", do: "add", note: "new", what: "{s1.answer}", show: "none" }, CAT, (w) => warns.push(w));
ok(built && built.do === "add" && built.note === "new" && built.what === "{s1.answer}" && built.show === "none" && !warns.length, "a builder reply keeps its fields: " + JSON.stringify(built) + warns.join());
console.log(n + " unit checks passed");

// 2. The page
if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { until, poll, flushSave } = require("./lib/wait");
const GROCERIES = "9f2c4a7b1e3d5068", GONE = "aaaaaaaaaaaaaaaa";   // (mock.js MOCK_NOTES: Groceries, Trip to Rome, Купить подарок Ане, an untitled one)
const AI = { type: "ai", id: "s1", model: "haiku", instruction: "Summarize the text in a few short bullet points.", message: "{selection}" };
const pill = (id, steps) => ({ id, label: id, slot: "", input: "none", hint: "", steps });

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium);
  const errors = [];
  const settings = clone(DEFAULTS);
  settings.rings.find((x) => x.id === "text").pills.push(
    pill("p_note", [{ type: "note" }]),
    pill("p_old", [{ type: "note", selection: false }]),
    pill("p_gone", [{ type: "note", note: GONE, noteTitle: "Old list" }]),
    pill("p_bare", [{ type: "note", note: GONE }]),
    pill("p_ans", [clone(AI), { type: "note", note: GROCERIES, noteTitle: "Groceries", what: "{s1.answer}", show: "none" }]),
    pill("p_e2e", [clone(AI)]),
    pill("p_long", [{ type: "set", id: "s1", name: "Name of the person who sent the invoice last month", value: "Anna Smith from accounting" }, { type: "note", what: "{s1.value}" }]),
    pill("p_title", [{ type: "note", note: GROCERIES, noteTitle: "{s9.answer} and {clipboard}", show: "{s9.answer}" }]));
  const p = await browser.newPage({ viewport: { width: 1360, height: 900 } });
  await p.clock.install();
  p.on("pageerror", (e) => errors.push(e.message));
  p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
  await p.addInitScript((o) => { window.rondellMock = o; }, { settings, defaults: clone(DEFAULTS) });
  const saves = [];
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] save")) { const v = await m.args()[1].jsonValue().catch(() => undefined); if (v !== undefined) saves.push(v); } });
  const pills = (s) => s.rings.flatMap((x) => x.pills);
  const saved = async (test) => poll(async () => { await flushSave(p); return saves.map((s) => pills(s).find(test)).filter(Boolean).at(-1); }, { what: "a save with the change the check is about" });
  const noteOf = async (id, test) => (await saved((x) => x.id === id && test(x.steps.at(-1)))).steps.at(-1);
  const go = async (id) => {
    await p.goto("about:blank");
    await p.goto("file://" + path.join(root, "settings", "index.html") + "#still=1&page=rings&ring=text&edit=" + id);
    await p.waitForSelector(".pill-panel .step-sum");
  };
  const pickLast = () => p.locator(".ed-steps > .steps > .step").last().locator(".step-main").first().click();
  const sum = () => p.$$eval(".ed-steps .step-sum", (e) => e.map((x) => x.textContent + (x.querySelector(".step-warn") ? " " + x.querySelector(".step-warn").getAttribute("aria-label") : "")).at(-1));   // (the glyph's label after the line)
  const desc = () => p.textContent(".insp .ins-desc");
  const labels = () => p.$$eval(".insp .step-body .field > label, .insp .step-body .in-l", (e) => e.map((x) => x.textContent.trim()));
  const segs = () => p.$$eval(".insp .seg[aria-label='Show'] .seg-b", (e) => e.map((x) => x.textContent + (x.getAttribute("aria-checked") === "true" ? "*" : "")));
  const dd = (label) => p.locator(`.insp .step-body button.dd[aria-label='${label}']`);
  const pickRow = async (label, row) => { await dd(label).click(); await p.waitForSelector(".popup .dd-list"); await p.locator(".popup .dd-list .opt", { hasText: row }).first().click(); };
  const rows = async (label) => { await dd(label).click(); await p.waitForSelector(".popup .dd-list .opt"); const r = await p.$$eval(".popup .dd-list .opt", (e) => e.map((x) => x.textContent.trim())); await p.keyboard.press("Escape"); return r; };
  const runTo = async () => {
    await p.locator(".ed-steps > .steps > .step").last().locator(":scope > .step-head > .st-go").evaluate((b) => b.click());
    for (let k = 0; k < 3; k++) await p.clock.runFor(1000);
    await p.waitForFunction(() => !TRY.busy && !!TRY.res);
    await pickLast();
    await p.waitForSelector(".insp .try-trace .tt-t");
    return p.$$eval(".insp .try-trace .tt-t", (e) => e.map((x) => x.textContent));
  };
  const shot = async (file) => {
    await p.mouse.move(0, 0);
    const clip = await p.evaluate(() => {
      const r = document.querySelector(".insp").getBoundingClientRect(), kids = [...document.querySelector(".insp").children].filter((e) => !e.hidden && e.getClientRects().length);
      return { x: r.left, y: r.top, width: r.width, height: Math.min((kids.length ? kids.at(-1).getBoundingClientRect().bottom : r.bottom) + 20, innerHeight) - r.top };
    });
    await p.screenshot({ path: path.join(out, file), clip });
  };

  // the load's migration: an old Note without the selection only opens (store.rs migrate_steps' twin); the plain one stays
  await go("p_old");
  ok(JSON.stringify(await p.evaluate(() => normSteps([{ type: "note", selection: false }, { type: "note" }, { type: "note", selection: true, do: 5, show: "panel" },
    { type: "note", selection: false, do: "close" }]).map(({ id, ...s }) => s)))
    === '[{"type":"note","do":"open"},{"type":"note"},{"type":"note","selection":true,"show":"panel"},{"type":"note","do":"close"}]', "normSteps: selection false → do open unless it has a Do, a non-text field dropped");
  await pickLast();
  ok((await sum()) === "Note · Opens by the cursor" && (await p.$$eval(".insp .seg[aria-label='Show'] .seg-b", (e) => e.length)) === 2, "a migrated Note opens: " + (await sum()));

  // Add (the default): What to do, Note, Add (the selected text), Show with three choices; no Gives; the notes icon
  await go("p_note");
  await pickLast();
  ok((await p.textContent(".insp .ins-head b")) === "Note" && (await desc()) === "Adds text, files or a picture to a note.", "Add: title and description: " + (await desc()));
  ok(JSON.stringify(await labels()) === '["What to do","Note","Add","Show"]', "Add: its fields in order: " + JSON.stringify(await labels()));
  ok((await dd("What to do").textContent()).trim() === "Add to a note" && (await dd("Note").textContent()).trim() === "Current note", "Add: the dropdowns' defaults");
  ok((await p.textContent(".insp .df-in .in-row .in-ref .nm")) === "Selected text", "Add: its chip is the selected text");
  ok(JSON.stringify(await segs()) === '["Sticky note*","Panel","Don’t show"]', "Add: Show: " + JSON.stringify(await segs()));
  ok(await p.isHidden(".insp .df-gives"), "Note gives nothing");
  ok((await sum()) === "Note · Adds the selected text", "Add: its card: " + (await sum()));
  ok((await p.$$eval(".ed-steps .step-ico svg path", (e) => e.map((x) => x.getAttribute("d")))).includes(await p.evaluate(() => IC.notes)), "its card has the notes icon");
  ok(JSON.stringify(await rows("What to do")) === '["Add to a note","Open","Close"]', "What to do's rows");
  // the notes list comes from Rondell (op notes): Current note, New note, then the titles (an empty one is Untitled)
  const NOTE_ROWS = '["Current note","New note","Groceries","Trip to Rome","Купить подарок Ане","Untitled"]';
  await poll(async () => JSON.stringify(await rows("Note")) === NOTE_ROWS, { what: "Note's rows: " + JSON.stringify(await rows("Note")) });
  ok((await runTo()).join("|") === "Would add the selection to the current note", "Try it: Add, default");
  await shot("notes-step-add.png");

  // a picked note: its id and title saved; New note: "new", no title; Current note: neither
  await pickRow("Note", "Groceries");
  let st = await noteOf("p_note", (s) => s.note === GROCERIES);
  ok(st.noteTitle === "Groceries" && (await sum()) === "Note · Adds the selected text to Groceries", "a picked note: " + JSON.stringify(st) + " " + (await sum()));
  await pickRow("Note", "New note");
  st = await noteOf("p_note", (s) => s.note === "new");
  ok(!("noteTitle" in st) && (await sum()) === "Note · Adds the selected text to a new one", "New note: " + JSON.stringify(st));
  await pickRow("Note", "Current note");
  st = await noteOf("p_note", (s) => !("note" in s));
  ok(!("noteTitle" in st), "Current note: the default, not kept");
  // Show: Don't show and Panel kept, Sticky note left out
  await p.click(".insp .seg[aria-label='Show'] .seg-b:has-text('Don’t show')");
  st = await noteOf("p_note", (s) => s.show === "none");
  await p.click(".insp .seg[aria-label='Show'] .seg-b:has-text('Sticky note')");
  st = await noteOf("p_note", (s) => !("show" in s));

  // Open: Note and Show (two choices), no Add
  await pickRow("What to do", "Open");
  st = await noteOf("p_note", (s) => s.do === "open");
  ok((await desc()) === "Opens a note by the cursor or in the panel." && JSON.stringify(await labels()) === '["What to do","Note","Show"]', "Open: " + JSON.stringify(await labels()));
  ok(JSON.stringify(await segs()) === '["Sticky note*","Panel"]' && (await sum()) === "Note · Opens by the cursor", "Open: Show and card: " + JSON.stringify(await segs()) + (await sum()));
  await p.click(".insp .seg[aria-label='Show'] .seg-b:has-text('Panel')");
  st = await noteOf("p_note", (s) => s.do === "open" && s.show === "panel");
  ok((await sum()) === "Note · Opens the panel", "Open the panel: " + (await sum()));
  ok((await runTo()).join("|") === "Would open the current note in the panel", "Try it: Open in the panel");
  await shot("notes-step-open.png");

  // Close: only What to do; its other fields stay saved
  await pickRow("What to do", "Close");
  st = await noteOf("p_note", (s) => s.do === "close");
  ok(st.show === "panel" && (await desc()) === "Closes the note window when it’s open." && JSON.stringify(await labels()) === '["What to do"]', "Close: " + JSON.stringify(st) + JSON.stringify(await labels()));
  ok((await sum()) === "Note · Closes it" && (await p.isHidden(".insp .step-body > .df:not(.df-gives)")), "Close: card, and no Takes");
  ok((await runTo()).join("|") === "Would close the note", "Try it: Close");
  await shot("notes-step-close.png");
  await pickRow("What to do", "Add to a note");
  st = await noteOf("p_note", (s) => !("do" in s));
  ok(JSON.stringify(await labels()) === '["What to do","Note","Add","Show"]' && JSON.stringify(await segs()) === '["Sticky note","Panel*","Don’t show"]', "back to Add: the fields again, Panel still picked");

  // a step's answer into a picked note without showing it
  await go("p_ans");
  await pickLast();
  ok((await p.textContent(".insp .df-in .in-row .in-ref .nm")) === "AI answer" && (await dd("Note").textContent()).trim() === "Groceries", "Add: the AI answer into Groceries");
  ok((await sum()) === "Note · Adds the AI answer to Groceries", "its card: " + (await sum()));
  ok((await runTo()).join("|") === "Would add the AI answer to “Groceries” without showing it", "Try it: " + (await p.$$eval(".insp .try-trace .tt-t", (e) => e.map((x) => x.textContent))).join("|"));
  await shot("notes-step-add-answer.png");

  // the Add chip with its last value: the name stays whole and the value gives way; in a narrow chip a long name ellipsizes
  // and the caret stays inside
  const chip = (w) => p.evaluate((w) => {
    const v = document.querySelector(".insp .df-in .in-row .in-v"), b = v.querySelector(".in-ref"), nm = b.querySelector(".nm"), c = b.querySelector(".dd-caret"), val = b.querySelector(".val");
    v.style.width = w ? w + "px" : ""; v.style.flex = w ? "none" : "";
    const r = b.getBoundingClientRect(), cr = c.getBoundingClientRect();
    return { whole: nm.scrollWidth <= nm.clientWidth, caretIn: cr.right <= r.right + 0.5 && cr.left >= r.left, fits: r.width <= (w || 9999) + 0.5, val: !!val && val.getBoundingClientRect().width > 0 };
  }, w);
  let c0 = await chip(0);
  ok(c0.whole && c0.caretIn && c0.val, "the Add chip: whole name, the value after it: " + JSON.stringify(c0));
  await go("p_long");
  await pickLast();
  await runTo();
  for (const w of [240, 180, 120]) { const c = await chip(w); ok(c.caretIn && c.fits && !c.whole, `a long name in a ${w} px chip ellipsizes, the caret inside: ` + JSON.stringify(c)); }
  c0 = await chip(0);
  ok(c0.caretIn, "the long name's chip unconstrained: " + JSON.stringify(c0));

  // a note since gone: its saved title with "(it's gone: pick another)", warned on the card and the dropdown; Try it says so
  await go("p_gone");
  await pickLast();
  await poll(async () => (await sum()).includes("gone"), { what: "the notes list" });
  ok((await sum()) === "Note It’s gone: pick another" && (await p.locator(".ed-steps .step-sum .step-warn").count()) === 1, "the gone note's card: " + (await sum()));
  ok((await dd("Note").textContent()).trim() === "Old list (it’s gone: pick another)" && (await dd("Note").evaluate((b) => b.classList.contains("warn"))), "the gone note's dropdown");
  ok((await runTo()).join("|") === "Would add the selection to “Old list”", "Try it: the gone note by its saved title (Try it never looks for it)");
  await pickRow("Note", "Trip to Rome");
  st = await noteOf("p_gone", (s) => s.note === "3a7e9c1b5d2f4086");
  ok(st.noteTitle === "Trip to Rome" && !(await dd("Note").evaluate((b) => b.classList.contains("warn"))), "another note picked: the warning goes");

  // an unknown note with no title (a share or an import has none): the same warning, without a made-up name
  await go("p_bare");
  await pickLast();
  await poll(async () => (await sum()).includes("gone"), { what: "the notes list" });
  ok((await sum()) === "Note It’s gone: pick another" && (await dd("Note").textContent()).trim() === "It’s gone: pick another" && (await dd("Note").evaluate((b) => b.classList.contains("warn"))), "gone with no title: " + (await sum()) + " / " + (await dd("Note").textContent()));
  ok((await runTo()).join("|") === "Would add the selection to the note you picked", "Try it: with no title");
  const unread = await p.evaluate(() => { const was = [noteList, notesLoaded], st = { type: "note", note: "aaaaaaaaaaaaaaaa" }; noteList = []; notesLoaded = false;
    try { return [st, { ...st, do: "open", show: "panel" }].map((x) => h("span", STEPS.note.short(x)).textContent); } finally { [noteList, notesLoaded] = was; } });
  ok(unread.join("|") === "Adds the selected text to the one you picked|Opens the one you picked in the panel", "before the list is read: " + unread.join("|"));

  // every path: Do × Which × What × Show, the card line and the Try it line (as the engine's dry line)
  const paths = await p.evaluate(() => {
    const steps = [{ type: "ai", id: "s1", model: "haiku", instruction: "x", message: "{selection}" }, { type: "screenshot", id: "s2" }];
    REF_PILL = { steps };
    const out = [];
    for (const d of [undefined, "open", "close"]) for (const note of [undefined, "new", "9f2c4a7b1e3d5068", "aaaaaaaaaaaaaaaa"]) for (const what of [undefined, "{s1.answer}", "{s2.picture}", "Buy milk"]) for (const show of [undefined, "panel", "none"]) {
      const st = { type: "note", ...(d ? { do: d } : {}), ...(note ? { note, noteTitle: note === "aaaaaaaaaaaaaaaa" ? "Old list" : "Groceries" } : {}), ...(what ? { what } : {}), ...(show ? { show } : {}) };
      const trace = [], s = STEPS.note.short(st), card = h("span", s).textContent;
      mockTryStep(st, "x", trace, () => {}, () => {}, () => {}, { vals: { s1: { answer: "a" }, s2: { picture: { w: 1, h: 1 } } }, last: {}, shot: "s2", steps });
      out.push({ st, card, line: trace.map((t) => t.text).join("|") });
    }
    return out;
  });
  const WHAT = { undefined: ["the selected text", "the selection"], "{s1.answer}": ["the AI answer", "the AI answer"], "{s2.picture}": ["the screenshot", "the screenshot"], "Buy milk": ["“Buy milk”", "the text"] };
  for (const { st, card, line } of paths) {
    const d = st.do || "add", show = st.show === "panel" || (st.show === "none" && d === "add") ? st.show : "sticky", gone = st.note === GONE, id = st.note === GROCERIES;
    const where = id ? "“Groceries”" : gone ? "“Old list”" : st.note === "new" ? "a new note" : "the current note", [w, wl] = WHAT[st.what];
    const wantCard = d === "close" ? "Closes it" : gone ? "(it’s gone: pick another)" : d === "add" ? `Adds ${w}${id ? " to Groceries" : st.note === "new" ? " to a new one" : ""}`
      : id ? `Opens Groceries${show === "panel" ? " in the panel" : ""}` : st.note === "new" ? `Opens a new one${show === "panel" ? " in the panel" : ""}` : show === "panel" ? "Opens the panel" : "Opens by the cursor";
    const wantLine = d === "close" ? "Would close the note" : d === "open" ? `Would open ${where}${show === "panel" ? " in the panel" : ""}`
      : `Would add ${wl} to ${where}${show === "panel" ? " in the panel" : show === "none" ? " without showing it" : ""}`;
    ok(card === wantCard, `card of ${JSON.stringify(st)}: "${card}", not "${wantCard}"`);
    ok(line === wantLine, `Try it of ${JSON.stringify(st)}: "${line}", not "${wantLine}"`);
    ok(!/\bnote\b|\{/i.test(card) || gone, `card of ${JSON.stringify(st)} says note or a raw reference: "${card}"`);
  }

  // a note's title (and its other plain fields) is never read as data: braces in it need nothing ({s9.answer} would)
  await go("p_title");
  await pickLast();
  ok(!(await p.$(".insp .df-need:not([hidden])")) && !(await p.$(".ed-steps .step-sum .step-warn")), "noteTitle with braces isn't a reference");
  await go("p_note");

  // a picked note with no title yet: Untitled on its card, "the note you picked" in Try it
  await p.evaluate(() => askNotes());
  await p.waitForFunction(() => notesLoaded);
  const untitled = await p.evaluate(() => { const st = { type: "note", note: "0b6f3d9a2c8e4171" }, trace = [];
    mockTryStep(st, "x", trace, () => {}, () => {}, () => {}, { vals: {}, last: {}, steps: [] });
    return [h("span", STEPS.note.short(st)).textContent, trace[0].text]; });
  ok(untitled.join("|") === "Adds the selected text to Untitled|Would add the selection to the note you picked", "an untitled note: " + untitled.join("|"));

  // Try it as engine note_step / note_add / note_line: its failures (and they end the run), clip, named_what
  const tries = await p.evaluate(() => {
    const steps = [{ type: "set", id: "s1", name: "Email subject", value: "x" }, { type: "ai", id: "s2", model: "jev", input: "{selection}", questions: [{ id: "q1", kind: "yesno", name: "Scam", text: "?" }, { id: "q2", kind: "yesno", text: "?" }] },
      { type: "screenshot", id: "s3" }, { type: "transform", id: "s4", op: "upper", text: "{selection}" }, { type: "set", id: "s5", name: "", value: "" }];
    const run = (st, sample = "x", vals = {}, shot) => { const trace = []; let stopped = false;
      mockTryStep({ type: "note", ...st }, sample, trace, () => {}, () => { stopped = true; }, () => {}, { vals, last: {}, steps, shot });
      return trace.map((t) => (t.ok ? "" : "!") + t.text).join("|") + (stopped ? " [stop]" : ""); };
    return [
      run({ show: "none" }, "  "), run({ show: "panel" }, "  "), run({ show: "none", what: "{s4.text}" }), run({ what: "Buy milk", show: "none" }),
      run({ what: "{s3.picture}" }), run({ what: "{s3.picture}" }, "x", { s3: { picture: { w: 1, h: 1 } } }), run({ what: "{picture}" }), run({ what: "{picture}" }, "x", {}, "s3"),
      run({ do: "open", show: "none" }, "  "), run({ do: "close", what: "{s3.picture}" }),
      run({ note: "9f2c4a7b1e3d5068", noteTitle: "  Список покупок на выходные и ещё кое-что 😀 потом  " }), run({ note: "9f2c4a7b1e3d5068", noteTitle: "x".repeat(39) + "😀" }),
      ...["{email_subject}", "{s2.q1}", "{s2.q2_confidence}", "{s4.text}", "{s1.value}", "{s5.value}", "{s9.answer}", "{prompt}", "{clipboard}", "{result}", "{picture}", "{s3.picture}", "{a} and {b}"]
        .map((what) => run({ what }, "x", { s3: { picture: {} } }, "s3")),
    ];
  });
  const TRIES = ["!Note: nothing to add [stop]", "Would add the selection to the current note in the panel", "!Note: nothing to add [stop]", "Would add the text to the current note without showing it",
    "!Note: its Screenshot didn't run [stop]", "Would add the screenshot to the current note", "!Note: add a Screenshot action first [stop]", "Would add the screenshot to the current note",
    "Would open the current note", "Would close the note",
    "Would add the selection to “Список покупок на выходные и ещё кое-что…”", "Would add the selection to “" + "x".repeat(39) + "…”",
    ...["Email subject", "Scam", "Question 2 · Confidence", "the changed text", "Email subject", "the text", "the text", "what you typed", "the clipboard", "the result", "the screenshot", "the screenshot", "the text"]
      .map((w) => `Would add ${w} to the current note`)];
  tries.forEach((t, i) => ok(t === TRIES[i], `Try it ${i}: "${t}", not "${TRIES[i]}"`));

  // built in the editor: an AI summary, then a Note from the + (its Add takes the AI answer), a picked note, the panel; Try it
  await go("p_e2e");
  await p.click(".ed-steps .add-step");
  await p.locator(".insp .step-pick .scard[data-k='note'] .sc-main").last().click();
  st = await noteOf("p_e2e", (s) => s.type === "note");
  ok(st.what === "{s1.answer}", "a new Note after Ask AI adds its answer: " + JSON.stringify(st));
  await pickLast();
  await pickRow("Note", "Groceries");
  await p.click(".insp .seg[aria-label='Show'] .seg-b:has-text('Panel')");
  const e2e = await saved((x) => x.id === "p_e2e" && x.steps.length === 2 && x.steps[1].note === GROCERIES && x.steps[1].show === "panel");
  const { id: _, ...built2 } = e2e.steps[1];
  ok(JSON.stringify(Object.keys(built2).sort()) === '["note","noteTitle","show","type","what"]' && built2.what === "{s1.answer}" && built2.noteTitle === "Groceries", "the built pill: " + JSON.stringify(e2e.steps));
  await runTo();
  const lines = await p.evaluate(() => TRY.res.trace.map((t) => t.text));
  ok(lines.length === 2 && / answered: /.test(lines[0]) && lines[1] === "Would add the AI answer to “Groceries” in the panel", "Try it of the built pill: " + lines.join("|"));
  ok((await sum()) === "Note · Adds the AI answer to Groceries", "its card: " + (await sum()));

  // the auto icon, and the step picker's Open group
  ok((await p.evaluate(() => autoIcon({ steps: [{ type: "note" }] }))) === "notes", "a Note pill's auto icon is notes");
  ok((await p.evaluate(() => STEP_GROUPS.find(([g]) => g === "Open")[1].includes("note") && STEP_ORDER.includes("note"))), "Note is in the picker's Open group");

  // the shelf: Sticky note, Summarize into note, Open notes panel in Ready-made, each adding its pill
  const RECIPES_WANT = [["note", "Sticky note", "notes", '[{"type":"note"}]'],
    ["note_sum", "Summarize into note", "journal-page", null],
    ["notes_panel", "Open notes panel", "sidebar-expand", '[{"type":"note","do":"open","show":"panel"}]']];
  for (const [k, title, lib, steps] of RECIPES_WANT) {
    await p.goto("about:blank");
    await p.goto("file://" + path.join(root, "settings", "index.html") + "#still=1&page=rings&ring=text");
    await p.waitForSelector(".shelf .search");
    await p.fill(".search input", title);
    ok((await p.$$eval(".sh-list .sc-main .sc-l", (e) => e.map((x) => x.textContent))).includes(title), `search finds the ${title} card`);
    ok((await p.$eval(`.scard[data-k='${k}'] svg.lic path`, (e) => e.getAttribute("d"))) === (await p.evaluate((l) => window.ICONS[l][0], lib)), `the ${title} card has the ${lib} icon`);
    const had = saves.length;
    await p.click(`.scard[data-k='${k}'] .sc-main`);
    const pl = await poll(async () => { await flushSave(p); return saves.slice(had).map((s) => pills(s).find((x) => x.icon === lib && !settings.rings.some((g) => g.pills.some((y) => y.id === x.id)))).filter(Boolean).at(-1); }, { what: `the ${title} pill` });
    const got = JSON.stringify(pl.steps.map(({ id, ...s }) => s));
    if (steps) ok(got === steps, `the ${title} recipe: ${got}`);
    else ok(pl.steps.length === 2 && pl.steps[0].type === "ai" && pl.steps[0].message === "{selection}" && /Summarize/.test(pl.steps[0].instruction)
      && JSON.stringify(pl.steps[1]) === JSON.stringify({ type: "note", what: `{${pl.steps[0].id}.answer}`, id: pl.steps[1].id }), `the ${title} recipe: ${JSON.stringify(pl.steps)}`);
  }
  // Chat panel on the empty ring builds the stock empty_chat pill's steps; Summarize into note there summarizes what's typed in
  // the bar, on a selection the selection (no bar)
  const stock = (id) => DEFAULTS.rings.flatMap((g) => g.pills).find((x) => x.id === id);
  const chat = await p.evaluate(() => RECIPES.find((r) => r.id === "chat_panel").build("empty"));
  ok(isDeepStrictEqual(chat.steps, stock("empty_chat").steps), "the chat_panel recipe builds empty_chat's steps: " + JSON.stringify(chat.steps));
  const [sumEmpty, sumSel] = await p.evaluate(() => ["empty", "selection"].map((c) => RECIPES.find((r) => r.id === "note_sum").build(c, "fast")));
  ok(sumEmpty.input === "prompt" && sumEmpty.steps[0].message === "{prompt}" && sumEmpty.steps[1].what === "{s1.answer}" && !sumSel.input && sumSel.steps[0].message === "{selection}",
    "Summarize into note: the bar's text on the empty ring, the selection on a selection: " + JSON.stringify([sumEmpty, sumSel]));
  // no premade Save note: neither a stock pill nor a recipe
  const recipes = await p.evaluate(() => RECIPES.map((r) => [r.id, r.title, r.build("empty", "fast", r.option ? r.option.def : null).label]));
  ok(!DEFAULTS.rings.flatMap((g) => g.pills).some((x) => x.id === "empty_note" || x.label === "Save note") && !recipes.some((r) => r[0] === "notes" || /^Save (note|to notes)$/.test(r[1]) || r[2] === "Save note"),
    "no Save note in the defaults or the recipes");

  // before Rondell has read the notes file (loaded false) no picked note is gone; the page asks again until the list is whole.
  // The file stays unread until the test says so: the page's clock flows, so a busy PC is past any number of tries
  const q = await browser.newPage({ viewport: { width: 1360, height: 900 } });
  await q.clock.install();
  q.on("pageerror", (e) => errors.push(e.message));
  await q.addInitScript((o) => { window.rondellMock = o; }, { settings, defaults: clone(DEFAULTS), notesPending: 99 });
  await q.goto("file://" + path.join(root, "settings", "index.html") + "#still=1&page=rings&ring=text&edit=p_gone");
  await q.waitForSelector(".pill-panel .step-sum");
  await q.locator(".ed-steps > .steps > .step").last().locator(".step-main").first().click();
  const qsum = () => q.evaluate(() => { const x = [...document.querySelectorAll(".ed-steps .step-sum")].at(-1), w = x.querySelector(".step-warn"); return x.textContent + (w ? " " + w.getAttribute("aria-label") : ""); });   // (the glyph's label after the line)
  const qdd = () => q.locator(".insp .step-body button.dd[aria-label='Note']");
  await q.clock.runFor(200);
  await until(q, () => noteList, null, { what: "the first reply" });
  ok((await q.evaluate(() => notesAsked && !notesLoaded)) && (await qsum()) === "Note · Adds the selected text to Old list"
    && (await qdd().textContent()).trim() === "Old list" && !(await qdd().evaluate((b) => b.classList.contains("warn"))), "not read yet: the picked note isn't gone: " + (await qsum()));
  await q.clock.runFor(2200);
  await until(q, () => window.rondellMock.notesPending <= 96, null, { what: "a third try" });   // (sent only once the second reply is in)
  ok(!(await q.evaluate(() => notesLoaded)) && (await qsum()) === "Note · Adds the selected text to Old list", "a second reply still not read: still not gone");
  await q.evaluate(() => { window.rondellMock.notesPending = 0; });
  await q.clock.runFor(1100);
  await poll(async () => (await qsum()) === "Note It’s gone: pick another", { what: "the whole list after the retries: " + (await qsum()) });
  ok((await qdd().textContent()).trim() === "Old list (it’s gone: pick another)" && (await qdd().evaluate((b) => b.classList.contains("warn"))), "once read: the pane's dropdown says it's gone");
  await q.close();

  ok(!errors.length, "page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})().catch((e) => { console.error(e); process.exit(1); });
