// The pill editor's steps for people who don't know templates, on the mock host: Render element (X, Y, Width and Height
// from a step before it, old box steps keep working), Screenshot's Capture, the step picker a + opens in the inspector,
// and the shared choice chips (the ring's animation and Render element's), and the cards' one line (name · short
// setting). node tests/pill-editor.test.js [out dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, flushSave } = require("./lib/wait");
const { launch } = require("./lib/browser");
const { withPresets } = require("./lib/presets");
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// A pill from before Render element: Show box steps as they were saved (a template value, screen pixels), and Screenshots
const OLD = { id: "p_old", label: "Boxes", slot: "", input: "prompt", hint: "Where is…", steps: [
  { type: "screenshot" },
  { type: "jev", mode: "box" },
  { type: "box", value: "{box}" },
  { type: "box", value: "120, 340, 260, 380", units: "px", color: "#22aaff", animation: "fade" },
  { type: "box", value: "{result}" },
  { type: "screenshot", capture: "all" },
  { type: "screenshot", capture: "somewhere" },
] };
// Cards of several kinds, and an If with a step in each lane: each card is one line, its name · a short setting
const CARDS = { id: "p_cards", label: "Cards", slot: "", input: "selection", hint: "", steps: [
  { type: "ai", model: "fast", instruction: "Fix the spelling.", message: "{selection}" },
  { type: "open", url: "https://www.imdb.com" },
  { type: "panel", action: "close" },
  { type: "readfile", file: "" },
  { type: "wait", ms: 500 },
] };
const NOWORDS = { id: "p_nowords", label: "No words", slot: "", input: "selection", hint: "", steps: [
  { type: "if", source: "selection", test: "contains", values: [] }] };
const BRANCH = { id: "p_branch", label: "Branch", slot: "", input: "selection", hint: "", steps: [
  { type: "if", source: "selection", test: "link",
    yesSteps: [{ type: "open", url: "{link}" }],
    noSteps: [{ type: "ai", model: "fast", instruction: "Summarize it.", message: "{selection}" }, { type: "notify", text: "Summarized" }] },
] };
// an If card per kind of test: each reads its condition
const ifOf = (source, test, more) => ({ type: "if", source, test, ...more });
const CONDS = { id: "p_conds", label: "Conditions", slot: "", input: "selection", hint: "", steps: [
  { id: "s1", type: "ai", model: "fast", instruction: "Fix it.", message: "{selection}" },
  { id: "s2", type: "ai", model: "fast", instruction: "Is it?", message: "{selection}" },
  { id: "s3", type: "set", name: "tone", value: "formal" },
  ifOf("panel", "open"), ifOf("selection", "link"), ifOf("app", "is", { apps: ["chrome.exe"] }), ifOf("selection", "contains", { values: ["invoice"] }),
  ifOf("time", "between", { from: "09:00", to: "17:00" }), ifOf("time", "weekday", { days: ["mon", "tue", "wed", "thu", "fri"] }),
  ifOf("tone", "contains", { values: ["formal"] }), ifOf("s2.answer", "contains", { values: ["yes"] }), ifOf("file", "exists", { path: "Notes.md" }),
  ifOf("clipboard", "contains", { values: ["a very long word list to look for"] }), ifOf("panel", "closed"), ifOf("selection", "longer", { n: 500 }),
] };
// Ask me yes or no: no outcomes, so nothing to type
const ASKYN = { id: "p_askyn", label: "Ask yes/no", slot: "", input: "selection", hint: "", steps: [
  { type: "ask", mode: "yesno" }] };
// A narrow lane card with a long setting and a missing datum: the setting is cut, the warning stays whole
const WARN = { id: "p_warn", label: "Warn", slot: "", input: "selection", hint: "", steps: [
  { type: "if", source: "selection", test: "link",
    yesSteps: [{ type: "copy", text: "Summary of the whole conversation so far: {result}" }],
    noSteps: [{ type: "notify", text: "Not a link" }] },
] };

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });   // (#still=1: nothing endless moves)
  const errors = [];
  const settings = withPresets(clone(DEFAULTS));
  settings.rings.find((r) => r.id === "text").pills.push(OLD, CARDS, NOWORDS, BRANCH, CONDS, ASKYN, WARN);
  const p = await browser.newPage({ viewport: { width: 1360, height: 900 } });
  p.on("pageerror", (e) => errors.push(e.message));
  // The mock host logs each save it gets: kept in the page, and read here in order (a console line's payload reaches the test
  // later, in no set order)
  await p.addInitScript(() => {
    window.__saves = [];
    const log = console.log;
    console.log = (...a) => { if (a[0] === "[mock host] save") window.__saves.push(JSON.parse(JSON.stringify(a[1]))); return log.apply(console, a); };
  });
  const saves = [];
  // Saves a pending edit now (no waiting out its 400 ms debounce) and takes in what the page has logged; returns how many saves there are
  const collect = async () => {
    await flushSave(p);
    saves.push(...await p.evaluate((n) => window.__saves.slice(n), saves.length));
    return saves.length;
  };
  // The newest save that `test` accepts, once a pending edit is flushed; null if none comes. From an index taken with collect()
  // before the action, only the saves that action made count (an earlier save in the same state can't answer for it).
  const saved = (test, from = 0) => poll(async () => {
    await collect();
    return saves.slice(from).filter(test).at(-1) || null;
  }, { what: "a save with the state the check is about" }).catch(() => null);
  const pill = (s) => s.rings.flatMap((r) => r.pills).find((x) => x.id === "p_old");
  await p.addInitScript((o) => { window.rondellMock = o; }, { settings, defaults: clone(DEFAULTS) });
  await p.goto("file://" + path.join(root, "settings", "index.html") + "#still=1&page=rings&ring=text&edit=p_old");
  await p.waitForSelector(".pill-panel .step-sum");
  const sums = () => p.$$eval(".ed-steps > .steps > .step .step-sum", (e) => e.map((x) => x.textContent + (x.querySelector(".step-warn") ? " " + x.querySelector(".step-warn").getAttribute("aria-label") : "")));   // (the glyph's label after the line)
  const open = (i) => p.locator(".ed-steps > .steps > .step .step-main").nth(i).click();
  const field = (label) => p.locator(`.insp .field:has(> label:text-is("${label}"))`);
  const shot = async (name) => { await p.mouse.move(0, 0); await p.screenshot({ path: path.join(out, name) }); };

  // 1. Old box steps load and read in plain words; the type stays "box", only its name changed; the old {box} takes Find on
  // screen's spot (docs/data-flow.md); Ask Jev's mode "box" is Find on screen's own step
  let s = await sums();
  ok(s[1] === "Ask AI · Found spot" && s[2] === "Render element" && s[3] === "Render element · Fixed spot" && s[4] === "Render element Needs text from an earlier action", "Render element: its name, its spot when not the found one, and what it lacks: " + s.slice(1, 5).join(" | "));
  ok(s[0] === "Screenshot · Screen under the cursor" && s[5] === "Screenshot · All screens" && s[6] === "Screenshot · Screen under the cursor",
    "Screenshot says what it captures; an unknown capture is the default: " + [s[0], s[5], s[6]].join(" | "));
  ok((await p.textContent(".ed-steps > .steps > .step:nth-child(3) .step-name")) === "Render element", "its card is named Render element");

  // 2. Render element's editor: Where, the Find on screen's spot as a read-only row; no template field; its look under More
  // options
  await open(2);
  ok((await p.textContent(".insp .ins-head b")) === "Render element", "the inspector's title");
  ok(!(await p.$(".insp .tpl-edit, .insp .token:not(.dtok)")) && !(await field("Box").count()) && !(await p.$(".insp .bx-units, .insp .in-row")), "no raw template field, no insert chips, no units, no X/Y rows");
  ok((await p.$$eval(".insp .df-rows .df-l", (e) => e.map((x) => x.textContent))).join() === "Where" && (await p.textContent(".insp .df-rows .dtok .nm")) === "Found spot"
    && !(await p.$(".insp .df-need:not([hidden])")), "Where: Found spot, no step number; nothing missing");
  await p.click(".insp .more-b");
  ok((await p.$$eval(".insp .bx-anim.chip-grid .chip", (b) => b.map((x) => x.textContent))).join("|") === "Draw|Fade|None"
    && (await p.textContent(".insp .bx-anim .chip[aria-checked='true']")) === "Draw" && !(await p.$(".insp .bx-anim .seg-b")), "Animation: the shared choice chips, Draw by default");
  ok((await p.textContent(".insp .bx-color .seg-b.on")) === "Red", "Colour: Red by default");
  await shot("pill-editor-render-element.png");

  // 3. A screen-pixels step from before (left, top, right, bottom) is a fixed spot: typed as one, its look kept; changed, it is
  // saved as a where
  await open(3);
  ok((await p.locator(".insp .in-row input").inputValue()) === "120, 340, 140, 40", "Fixed spot: 120, 340, 140 × 40");
  ok((await p.textContent(".insp .bx-anim .chip[aria-checked='true']")) === "Fade" && await p.isVisible(".insp .bx-color .pc-custom.on"), "its look as saved: Fade, its own colour");
  await p.locator(".insp .in-row input").fill("120, 340, 200, 40");
  let st = pill(await saved((x) => pill(x).steps[3].where === "120, 340, 200, 40"))?.steps[3];
  ok(st && !("units" in st) && !("value" in st) && st.color === "#22aaff" && st.animation === "fade", "typed: a where, its look kept: " + JSON.stringify(st));
  await p.locator(".insp .in-row input").fill("120, 340");
  ok(await p.locator(".insp .in-row input.warn").count() === 1, "a typed spot that isn't four numbers warns");
  await p.locator(".insp .in-row input").fill("120, 340, 200, 40");

  // 4. A template from before still draws as it did, Where to choose; a pick makes it a where
  await open(4);
  ok((await p.textContent(".insp .in-row .in-l")) === "Where" && (await p.textContent(".insp .in-row .dd-label")) === "Choose…" && await p.isVisible(".insp .df-need:not([hidden])") && !(await p.$(".insp .tpl-edit")),
    "Where to choose, what its old text lacks, no template field");
  await p.click(".insp .in-row .dd.in-ref");
  await p.click(".popup .opt:has(.grow:text-is('Found spot'))");
  st = pill(await saved((x) => pill(x).steps[4].where === "{s2.spot}"))?.steps[4];
  ok(st && !("value" in st) && (await sums())[4] === "Render element", "Found spot: the Find on screen before it, its card says nothing more");
  ok(JSON.stringify(pill(saves.at(-1)).steps[2]) === JSON.stringify({ type: "box", id: "s3", where: "{s2.spot}" }) && pill(saves.at(-1)).steps[1].type === "ai" && pill(saves.at(-1)).steps[1].questions[0].id === "",
    "Find on screen is an Ask AI whose find question gives the old spot key, the box saved with its spot: " + JSON.stringify(pill(saves.at(-1)).steps.slice(1, 3)));

  // 5. Screenshot: Capture, the screen under the cursor by default
  await open(0);
  ok((await p.textContent(".insp .ins-head b")) === "Screenshot" && (await p.textContent(".insp .sh-area .dd-label")) === "Screen under the cursor", "Capture: the screen under the cursor");
  await shot("pill-editor-screenshot.png");
  await p.click(".insp .sh-area");
  ok((await p.$$eval(".popup .opt", (o) => o.map((x) => x.textContent))).join("|") === "Screen under the cursor|Active window|All screens|A region I drag", "four choices");
  await p.click(".popup .opt:has-text('Active window')");
  st = pill(await saved((x) => pill(x).steps[0].capture === "window"))?.steps[0];
  ok(st && (await sums())[0] === "Screenshot · Active window", "saved as capture window, the card follows");
  await p.click(".insp .sh-area");
  const from = await collect();   // (the saves of sections 3-4 leave the capture out too: only a save made by this pick counts)
  await p.click(".popup .opt:has-text('Screen under the cursor')");
  ok(await saved((x) => pill(x).steps[0].type === "screenshot" && !("capture" in pill(x).steps[0]), from) && JSON.stringify(pill(saves.at(-1)).steps[6]) === JSON.stringify({ type: "screenshot", id: "s7" }),
    "the default is left out (and an unknown capture is dropped)");

  // 6. A + opens the step picker in the inspector: back button, the shelf's search and cards in groups; Esc is back
  const plus = ".ed-steps > .steps > .step:nth-child(2) > .flow-gap .gap-add";   // between Screenshot and Ask Jev
  await p.click(plus);
  ok(await p.isVisible(".insp .pane-head .pane-back[aria-label='Back']") && (await p.textContent(".insp .pane-head h2")) === "Add an action", "a back button and the title on top");
  ok(await p.isVisible(".insp .search input") && (await p.$$(".insp .step-pick .sh-grid .scard .sc-main")).length === 42, "the Add pill tab's search and cards (35 steps, Ask AI's 4 shortcuts and three suggestions)");
  const heads = await p.$$eval(".insp .step-pick .gh h3", (e) => e.map((x) => x.textContent));
  ok(heads.join("|") === "Suggested next|Ask|Logic|Screen|Text|Files|Open|Do", "grouped like the shelf, Suggested next first: " + heads.join("|"));
  ok((await p.textContent(".insp .step-pick .sh-grid >> nth=0")) === "Read textFind on screenAsk AI", "after a Screenshot: Read text, Find on screen, Ask AI");
  ok((await p.getAttribute(plus, "aria-expanded")) === "true" && (await p.$eval(plus, (e) => getComputedStyle(e).backgroundColor)) === "rgb(238, 234, 227)", "its + stays the accent");
  ok((await p.$eval(".insp .step-pick .sc-main", (e) => getComputedStyle(e).borderRadius)) === (await p.evaluate(() => {
    const t = document.createElement("ul"); t.className = "sh-grid"; t.innerHTML = '<li><div class="scard"><button class="sc-main">x</button></div></li>'; document.body.append(t);
    const r = getComputedStyle(t.querySelector(".sc-main")).borderRadius; t.remove(); return r;
  })), "the shelf's card style");
  // Picker tiles: 38 high, two to a row 8 px apart, the icon 15 centred on the label's capitals; group labels 13.5 / 600 t2
  const tiles = await p.evaluate(() => {
    const ts = [...document.querySelectorAll(".insp .step-pick .sh-grid")].find((g) => g.children.length > 1).querySelectorAll(".sc-main");
    const a = ts[0].getBoundingClientRect(), b = ts[1].getBoundingClientRect(), g = ts[0].querySelector("svg").getBoundingClientRect(), l = ts[0].querySelector(".sc-l").getBoundingClientRect();
    const gh = getComputedStyle(document.querySelector(".insp .step-pick .gh"));
    return { h: Math.round(a.height), gap: Math.round(b.left - a.right), same: Math.round(a.top) === Math.round(b.top), icon: [Math.round(g.width), Math.round(g.height)].join(), mid: Math.abs((g.top + g.bottom) / 2 - (l.top + l.bottom + parseFloat(getComputedStyle(ts[0].querySelector(".sc-l")).marginBottom)) / 2),
      label: [gh.fontSize, gh.fontWeight, gh.color].join() };
  });
  ok(tiles.h === 38 && tiles.gap === 8 && tiles.same && tiles.icon === "15,15" && tiles.mid <= 1, "tiles 38 high, two to a row 8 apart, the icon 15 on the label's middle: " + JSON.stringify(tiles));
  ok(tiles.label === "13.5px,600,rgb(170, 168, 164)", "group labels 13.5 / 600 t2: " + tiles.label);
  await p.hover(".insp .step-pick .sc-main >> nth=0");
  await p.waitForTimeout(250);   // (its colour eases in)
  ok((await p.$eval(".insp .step-pick .sc-main .i", (e) => getComputedStyle(e).color)) === "rgb(237, 235, 231)", "a hovered tile's glyph turns t1");
  ok(await p.$eval(".insp .step-pick", (e) => getComputedStyle(e).overflowY === "auto" && e.scrollHeight > e.clientHeight), "the list scrolls instead of clipping");
  await shot("pill-editor-add-step.png");
  await p.fill(".insp .search input", "wait");
  ok((await p.$$eval(".insp .step-pick .sc-main", (b) => b.map((x) => x.textContent))).join() === "Wait", "search narrows it");
  await p.keyboard.press("Escape");
  ok(!(await p.$(".insp .step-pick")) && (await p.textContent(".insp .ins-head b")) === "Screenshot" && (await p.evaluate(() => document.activeElement.classList.contains("gap-add"))),
    "Escape: back to the step's editor, focus on the +");
  ok((await p.getAttribute(plus, "aria-expanded")) === "false", "the + lets go");
  await p.click(plus);
  await p.click(".insp .pane-back");
  ok(!(await p.$(".insp .step-pick")) && (await p.textContent(".insp .ins-head b")) === "Screenshot", "Back does the same");

  // 7. Picking inserts at that + and opens the step's editor; a Render element with no Find on screen before it says what it needs
  const n0 = (await sums()).length;
  await p.click(".ed-steps > .steps > .step:nth-child(1) > .flow-gap .gap-add");
  ok((await p.$$eval(".insp .step-pick .gh h3", (e) => e.map((x) => x.textContent)))[0] === "Suggested next" && (await p.textContent(".insp .step-pick .sh-grid >> nth=0")) === "Ask AI",
    "at the top, nothing before it: Ask AI is suggested");
  await p.click(".insp .step-pick .sc-main:has-text('Render element')");
  st = pill(await saved((x) => pill(x).steps.length === n0 + 1))?.steps[0];
  ok(st && JSON.stringify(st) === JSON.stringify({ type: "box", where: "", id: "s8" }) && (await sums()).length === n0 + 1, "a new Render element at the top, a new id: " + JSON.stringify(st));
  ok((await p.getAttribute(".ed-steps > .steps > .step:nth-child(1)", "data-open")) === "true" && (await p.textContent(".insp .ins-head b")) === "Render element", "its editor opens");
  ok((await p.$eval(".insp .df-need:not([hidden])", (m) => m.title)) === "Needs Find on screen first" && (await p.$$eval(".insp .in-row .dd-label", (e) => e.map((x) => x.textContent))).join() === "Choose…",
    "no Find on screen before it: a warning, Where to choose");
  // the Suggested card makes its step in its own mode
  await p.click(".ed-steps > .steps > .step:nth-child(3) > .flow-gap .gap-add");   // after the Screenshot (now step 2)
  await p.click(".insp .step-pick .sh-grid >> nth=0 >> .sc-main:has-text('Find on screen')");
  st = pill(await saved((x) => pill(x).steps.length === n0 + 2))?.steps[2];
  ok(st && st.type === "ai" && st.model === "jev" && st.id === "s9" && st.input === "{s1.picture}" && JSON.stringify(st.questions) === JSON.stringify([{ id: "q1", kind: "find", name: "Question 1", text: "" }]),
    "Find on screen: an Ask AI asking Jev one find question, looking at the Screenshot before it: " + JSON.stringify(st));

  // 8. One shared choice-chip component: the ring's Open/close animation and Render element's Animation
  await open(0);
  const chip = (sel) => p.$eval(sel, (e) => { const c = getComputedStyle(e); return [c.backgroundColor, c.color, c.height, c.borderRadius, c.fontSize, c.fontWeight].join(); });
  const boxChip = await chip(".insp .bx-anim .chip[aria-checked='true']");
  await p.click(".ed-back");
  await p.waitForSelector(".ring-stage");
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  ok(await p.isVisible(".insp .lk-motion.chip-grid .chip") && await p.isVisible(".insp .lk-snd.chip-grid .chip"), "the ring's animation and sound are the same chips");
  ok((await chip(".insp .lk-motion .chip[aria-checked='true']")) === boxChip, "and look the same picked: " + boxChip);

  // 9. A card is one line: the step's name, then " · " and a short setting (or the name alone); what's missing is a warning
  // in it; no step numbers
  const canvas = async (name) => { await p.mouse.move(0, 0); await p.locator(".ed-canvas").screenshot({ path: path.join(out, name) }); };
  const edit = async (id) => { await p.goto("about:blank"); await p.goto("file://" + path.join(root, "settings", "index.html") + "#still=1&page=rings&ring=text&edit=" + id); };   // (a new load, not a hash change)
  await edit("p_cards");
  await p.waitForSelector(".pill-panel .step-sum");
  s = await sums();
  ok(s[0] === "Ask AI · Haiku", "Ask AI names its model: " + s[0]);
  ok(s[1] === "Open a website · imdb.com", "Open a website: the address without https:// or www.: " + s[1]);
  ok(s[2] === "Chat panel · Close", "Chat panel close: " + s[2]);
  ok(s[3] === "Read a file No file chosen" && (await p.getAttribute(".ed-steps > .steps > .step:nth-child(4) .step-sum .step-warn", "aria-label")) === "No file chosen", "a missing file is only a warning glyph on the card, its label the problem: " + s[3]);
  ok(s[4] === "Wait · 0.5 s", "Wait: its time: " + s[4]);
  ok((await p.$$eval(".ed-steps > .steps > .step > .step-head .step-sum", (e) => e.map((x) => [x.querySelector(".step-name") && x.querySelector(".step-name").textContent, x.querySelector(".step-set") && x.querySelector(".step-set").textContent]))).join("|")
    === "Ask AI,Haiku|Open a website,imdb.com|Chat panel,Close|Read a file,|Wait,0.5 s", "the name and the setting are their own spans");
  await canvas("prompts-chat-step.png");
  // the card: 380 x 56, radius 12, --s1 with a --hair rim; the icon 16 on a 30 px --s3 tile 16 px in; the name left
  // in t1 600, the setting right in t2 500 (the " · " between them only for screen readers and text)
  const card = await p.$eval(".ed-steps > .steps > .step:nth-child(1) > .step-head", (h) => {
    const c = getComputedStyle(h), b = h.getBoundingClientRect(), t = h.querySelector(".step-ico"), tc = getComputedStyle(t), tr = t.getBoundingClientRect(), g = t.firstElementChild.getBoundingClientRect();
    const nm = h.querySelector(".step-name"), set = h.querySelector(".step-set"), sr = set.getBoundingClientRect(), dot = h.querySelector(".step-dot").getBoundingClientRect();
    return { w: Math.round(b.width), h: Math.round(b.height), r: c.borderRadius, bg: c.backgroundColor, rim: c.boxShadow, tile: [Math.round(tr.width), Math.round(tr.height), tc.borderRadius, tc.backgroundColor, Math.round(tr.left - b.left)].join(),
      icon: [Math.round(g.width), Math.round(g.height)].join(), name: [getComputedStyle(nm).color, getComputedStyle(nm).fontWeight].join(), set: [getComputedStyle(set).color, getComputedStyle(set).fontWeight].join(),
      right: Math.round(b.right - sr.right), dot: dot.width <= 1 };
  });
  ok(card.w === 380 && card.h === 56 && card.r === "12px" && card.bg === "rgba(255, 255, 255, 0.05)" && card.rim.includes("rgba(255, 255, 255, 0.08)") && card.rim.includes("inset"),
    "a step card is 380 x 56, radius 12, --s1 with a --hair rim: " + JSON.stringify(card));
  ok(card.tile === "30,30,8px,rgba(255, 255, 255, 0.08),16" && card.icon === "16,16", "its icon is 16 on a 30 px --s3 tile, 16 px in: " + card.tile + " " + card.icon);
  ok(card.name === "rgb(237, 235, 231),600" && card.set === "rgb(170, 168, 164),500" && card.right === 16 && card.dot, "the name t1 600 at the left, its setting t2 500 at the right edge (16 px in): " + JSON.stringify(card));
  await p.click(".ed-steps > .steps > .step:nth-child(2) > .step-head .step-main");
  await p.mouse.move(0, 0);
  await p.waitForTimeout(300);   // (the hover fades out)
  const openLook = await p.$eval(".ed-steps > .steps > .step:nth-child(2) > .step-head", (h) => { const c = getComputedStyle(h); return [c.backgroundColor, c.boxShadow].join(" | "); });
  ok(openLook.startsWith("rgba(255, 255, 255, 0.1) | ") && openLook.includes("rgba(255, 255, 255, 0.3) 0px 0px 0px 1px inset"), "the card whose pane is open: --sel with a --line-hi rim: " + openLook);
  // the data chip between steps: 26 high, a pill, --chip with a --line rim, padding 10, 12 / 600 t2, its icon 13
  const oc = await p.$eval(".ed-steps .o-chip", (e) => { const c = getComputedStyle(e), i = e.querySelector("svg").getBoundingClientRect();
    return [c.height, parseFloat(c.borderRadius) > 100, c.backgroundColor, c.boxShadow.includes("rgba(255, 255, 255, 0.12)"), c.paddingLeft, c.paddingRight, c.fontSize, c.fontWeight, c.color, Math.round(i.width)].join(); });
  ok(oc === "26px,true,rgb(30, 30, 30),true,10px,10px,12px,600,rgb(170, 168, 164),13", "the data chip: " + oc);
  ok(!(await p.$(".ed-steps .step-n, .ed-steps .step-kind, .ed-steps .step-txt")) &&(await p.$$eval(".ed-steps .step-main", (e) => e.every((x) => !/^\s*\d/.test(x.textContent)))), "no step numbers, no old wrappers");
  await canvas("prompts-editor-steps.png");
  await edit("p_nowords");
  await p.waitForSelector(".pill-panel .step-sum");
  ok((await p.textContent(".ed-steps > .steps > .step > .step-head .step-sum")) === "If · text contains" && (await p.getAttribute(".ed-steps > .steps > .step > .step-head .step-sum .step-warn", "aria-label")) === "No words",
    "an If missing its words says so: " + await p.textContent(".ed-steps > .steps > .step > .step-head .step-sum"));
  await edit("p_branch");
  await p.waitForSelector(".pill-panel .lanes .step-sum");
  ok((await p.textContent(".ed-steps > .steps > .step:nth-child(1) > .step-head .step-sum")) === "If · text is a link" && !(await p.$(".ed-steps > .steps > .step:nth-child(1) > .step-head .step-sum .step-warn")), "a complete If reads its condition");
  ok((await p.$$eval(".ed-steps .lane[data-side='no'] .step-sum", (e) => e.map((x) => x.textContent))).join("|") === "Ask AI · Haiku|Show a message · “Summarized”", "its lane's cards read the same way");
  // the If card and its lane cards (330 wide) lay out as every card: the tile 16 px in, the setting 16 px from the right
  const laneOffs = await p.$$eval(".ed-steps > .steps > .step:nth-child(1) > .step-head, .ed-steps .lane .step-head", (hs) => hs.map((h) => {
    const b = h.getBoundingClientRect(), i = h.querySelector(".step-ico").getBoundingClientRect(), s = h.querySelector(".step-set");
    return [Math.round(i.left - b.left), s ? Math.round(b.right - s.getBoundingClientRect().right) : 16, Math.round(b.width)].join("/");
  }));
  ok(laneOffs.length >= 3 && laneOffs.every((d) => /^16\/16\/(380|330)$/.test(d)), "the If card and its lane cards lay out alike: " + laneOffs.join(","));
  await canvas("prompts-editor-if.png");
  await edit("p_conds");
  await p.waitForSelector(".pill-panel .step-sum");
  const conds = (await p.$$eval(".ed-steps > .steps > .step > .step-head .step-sum", (e) => e.map((x) => x.textContent))).slice(3);
  ok(conds.join("|") === ["chat panel is open", "text is a link", "app is chrome", "text contains “invoice”", "time is between 09:00 and 17:00", "today is a weekday",
    "tone contains “formal”", "AI answer 2 contains “yes”", "Notes.md exists", "clipboard contains “a very long word list t…”", "chat panel is closed",
    "text is longer than 500 characters"].map((x) => "If · " + x).join("|"), "each If card reads its condition: " + conds.join("|"));
  await edit("p_askyn");
  await p.waitForSelector(".pill-panel .step-sum");
  ok((await p.textContent(".ed-steps > .steps > .step > .step-head .step-sum")) === "Input · Yes or no" && !(await p.$(".ed-steps > .steps > .step > .step-head .step-sum .step-warn")),
    "Ask me yes/no: its card has nothing to warn about: " + await p.textContent(".ed-steps > .steps > .step > .step-head .step-sum"));
  await edit("p_warn");
  await p.waitForSelector(".pill-panel .lanes .step-sum");
  const cut = await p.$eval(".ed-steps .lane[data-side='yes'] .step-sum", (e) => {
    const line = e.querySelector(".step-line"), w = e.querySelector(":scope > .step-warn"), box = e.getBoundingClientRect(), wb = w && w.getBoundingClientRect();
    return { text: e.textContent, warn: w ? w.getAttribute("aria-label") : "", cut: [...line.children].some((c) => c.scrollWidth > c.clientWidth), inside: !!wb && wb.width > 0 && wb.left >= box.left && wb.right <= box.right + 0.5 };
  });
  ok(cut.text.startsWith("Copy to clipboard · “Summary of") && cut.warn === "Needs text from an earlier action" && cut.cut && cut.inside,
    "a long setting is cut, its warning glyph shows whole: " + JSON.stringify(cut));
  await canvas("prompts-editor-warn.png");
  // the stock settings as shipped (no models): a chat-panel AI step with no model has no empty part on its card
  const bare = await browser.newPage({ viewport: { width: 1360, height: 900 } });
  bare.on("pageerror", (e) => errors.push(e.message));
  await bare.addInitScript((o) => { window.rondellMock = o; }, { settings: clone(DEFAULTS), defaults: clone(DEFAULTS) });
  await bare.goto("file://" + path.join(root, "settings", "index.html") + "#still=1&page=rings&ring=text&edit=sel_ask");
  await bare.waitForSelector(".pill-panel .step-sum");
  const bareSum = await bare.textContent(".ed-steps > .steps > .step > .step-head .step-sum .step-line");
  ok(bareSum === "Ask AI · Chat panel", "a model-less Ask AI step's card skips the model: " + bareSum);
  await bare.close();

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  console.log(`pill-editor: ${n} checks passed`);
  await browser.close();
})().catch((e) => { console.error(e); process.exit(1); });
