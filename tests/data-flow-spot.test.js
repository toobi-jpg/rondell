// The spot (docs/data-flow.md, "What each step gives"): Find on screen as its own step, Render element's and Click's Where,
// the box migration (state.js migrateBoxes, the twin of store.rs migrate_boxes), the spot's parts in the data picker, Click's
// Try it line and its close-up after a run, and the Screenshot a spot needs. On the mock host.
// node tests/data-flow-spot.test.js [out dir] 
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { poll, flushSave } = require("./lib/wait");
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// a pill: a Screenshot, Find on screen, Render element, Click, Show a message
const CLICK = { id: "p_click", label: "Click it", slot: "", input: "prompt", hint: "Where is…", steps: [
  { type: "screenshot", id: "s1" }, { type: "find", id: "s2" }, { type: "box", id: "s3", where: "{s2.spot}" },
  { type: "click", id: "s4", where: "{s2.spot}", part: "centre", button: "left", dx: "0", dy: "0" }, { type: "notify", id: "s5", text: "Clicked at " }] };
// two Find on screen spots on the path: Where is a dropdown
const TWO = { id: "p_two", label: "Two", slot: "", input: "prompt", hint: "", steps: [
  { type: "screenshot", id: "s1" }, { type: "find", id: "s2" }, { type: "find", id: "s3" }] };
// Find on screen with no Screenshot (an attached image): no spot
const NOSHOT = { id: "p_noshot", label: "No shot", slot: "", input: "prompt", hint: "", steps: [
  { type: "find", id: "s1" }, { type: "click", id: "s2", where: "{s1.spot}", part: "centre", button: "left", dx: "0", dy: "0" }] };
// a Click whose Find on screen gets removed or ends up after it
const LOST = { id: "p_lost", label: "Lost", slot: "", input: "prompt", hint: "", steps: [
  { type: "screenshot", id: "s1" }, { type: "find", id: "s2" }, { type: "find", id: "s3" }, { type: "click", id: "s4", where: "{s3.spot}", part: "centre", button: "left", dx: "0", dy: "0" }] };

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium);
  const errors = [];
  const settings = clone(DEFAULTS);
  settings.rings.find((r) => r.id === "text").pills.push(CLICK, TWO, NOSHOT, LOST);
  const p = await browser.newPage({ viewport: { width: 1360, height: 900 } });
  await p.clock.install();
  p.on("pageerror", (e) => errors.push(e.message));
  p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
  await p.addInitScript((o) => { window.rondellMock = o; }, { settings, defaults: clone(DEFAULTS), barText: "the sign in button" });
  const saves = [];
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] save")) { const v = await m.args()[1].jsonValue().catch(() => undefined); if (v !== undefined) saves.push(v); } });
  const pillIn = (s, id) => s.rings.flatMap((r) => r.pills).find((x) => x.id === id);
  const steps = async (id, test) => pillIn(await poll(async () => { await flushSave(p); return saves.filter((x) => pillIn(x, id) && test(pillIn(x, id).steps)).at(-1); }, { what: `a save of ${id}` }), id).steps;
  const open = async (id) => {
    await p.goto("about:blank");
    await p.goto("file://" + path.join(root, "settings", "index.html") + `#still=1&page=rings&ring=text&edit=${id}`);
    await p.waitForSelector(".pill-panel .step-sum");
  };
  const card = (i) => p.locator(".ed-steps > .steps > .step").nth(i);
  const pickStep = (i) => card(i).locator(".step-main").click();
  const texts = (sel) => p.$$eval(sel, (e) => e.map((x) => x.textContent.trim()));
  // what a step lacks: its warn marks' messages (one per field, several joined with ". ")
  const needs = () => p.$$eval(".insp .df-need:not([hidden])", (l) => l.flatMap((m) => document.getElementById(m.getAttribute("aria-describedby")).textContent.split(". ")));
  const sums = () => p.$$eval(".ed-steps > .steps > .step .step-sum", (e) => e.map((x) => x.textContent + (x.querySelector(".step-warn") ? " " + x.querySelector(".step-warn").getAttribute("aria-label") : "")));   // (the glyph's label after the line)
  const opts = () => p.$$eval(".popup .opt", (o) => o.map((x) => x.querySelector(".grow").textContent));
  const shot = async (name) => { await p.mouse.move(0, 0); await p.screenshot({ path: path.join(out, name) }); };
  const runTo = async (i) => {
    await card(i).locator(":scope > .step-head > .st-go").evaluate((b) => b.click());
    for (let k = 0; k < 4; k++) await p.clock.runFor(1000);   // the prompt bar, then the mock's reply
    await p.waitForFunction(() => !TRY.busy && !TRY.ask && !!TRY.res);
  };

  // 1. The migration, as store.rs's (same cases): Find on screen's own step, the box's where, Confidence a percent
  await open("p_click");
  const mig = await p.evaluate(() => {
    const B = (o) => ({ type: "box", ...o }), F = (id, more) => ({ type: "jev", mode: "box", id, ...more });
    const run = (list) => { const a = normSteps(JSON.parse(JSON.stringify(list))), b = normSteps(JSON.parse(JSON.stringify(a))); return { a, same: JSON.stringify(a) === JSON.stringify(b) }; };
    const lane = (yesSteps, noSteps) => ({ type: "if", source: "selection", test: "contains", values: ["x"], yes: "continue", no: "continue", ...(yesSteps ? { yesSteps } : {}), ...(noSteps ? { noSteps } : {}) });
    const xy = (j) => ({ x: `{${j}.x}`, y: `{${j}.y}`, width: `{${j}.width}`, height: `{${j}.height}` });
    return {
      find: run([{ type: "screenshot", id: "s1" }, F("s2", { ifNotFound: "continue", model: "m", sure: 0.8 })]),
      findLane: run([lane([F("s1")])]),
      legacy: run([F("s1"), B({ value: "{box}", units: "shot", of: "s9", color: "#22aaff" }), B({ value: "" }), B({})]),
      legacyLane: run([lane([F("s1")]), B({ value: "{box}" })]),
      legacyNo: run([F("s1"), lane(null, [B({ value: "{box}" })])]),
      v2: run([F("s1"), B({ ...xy("s1"), units: "px" }), B(xy("s1")), B({ ...xy("s1"), units: "shot", of: "s1" })]),
      v2Anywhere: run([lane([F("s1")]), B(xy("s1"))]),
      v2Odd: run([F("s1"), F("s2"), B({ x: "{s1.x}", y: "{s1.y}", width: "{s2.width}", height: "{s1.height}" }), { type: "ai", id: "s9", model: "", instruction: "", message: "" }, B(xy("s9"))]),
      nums: run([B({ x: "120", y: 340, width: " 140 ", height: "40.4", units: "px" }), B({ x: "", y: "1", width: "2", height: "3" }), B({ x: "1", y: "1", width: "-2", height: "3" })]),
      numsRs: run([B({ x: "-10.5", y: "1e3", width: "-0.4", height: "3" }), B({ x: "0x10", y: "1", width: "2", height: "3" })]),
      where: run([F("s1"), B({ where: "" }), B({ where: "120, 340, 140, 40" })]),
      whereNull: run([F("s1"), B({ where: null, ...xy("s1") })]),
      // the readers as pure.rs parse_spot / spot_point read: halves away from zero, Rust's numbers, a 0×0 spot's edges on it
      spots: [parseSpot("-10.5, 2.5, 3, 4"), parseSpot("0x10, 1, 2, 3"), parseSpot("1e3 1 2 3"), parseSpot("1, 1, -0.4, 3"), parseSpot("1, 1, -0.6, 3"), parseSpot("1, 2, 0, 0")],
      points: [spotPoint([5, 6, 0, 0], "bottomright", "-10.5", "0x10"), spotPoint([5, 6, 0, 0], "centre", "1e1", " 2.5 ")],
      pct: run([F("s1"), { type: "if", id: "s2", source: "s1.confidence", test: "above", n: 0.8 }, { type: "if", id: "s3", source: "{s1.confidence}", test: "below", n: 80 },
        { type: "jev", id: "s4", question: "Q?" }, { type: "if", id: "s5", source: "s4.confidence", test: "above", n: 0.8 }]),
      pctLater: run([{ type: "find", id: "s1" }, { type: "if", id: "s2", source: "s1.confidence", test: "above", n: 0.8 }]),
      pctStr: run([F("s1"), { type: "if", id: "s2", source: "s1.confidence", test: "equals", n: "0.5" }, { type: "if", id: "s3", source: "s1.confidence", test: "longer", n: 1 }]),
    };
  });
  const j = (x) => JSON.stringify(x), noId = (l) => l.map(({ id, ...r }) => r);   // (ids given on the way)
  // and Find on screen an Ask AI with one find question (id "": it gives the old keys), looking at its Screenshot's picture
  ok(j(mig.find.a[1]) === j({ type: "ai", id: "s2", ifNotFound: "continue", model: "jev", input: "{s1.picture}", questions: [{ id: "", kind: "find", name: "Found spot", text: "{prompt}" }] }) && mig.find.same,
    "Ask Jev's mode box becomes Find on screen, then Ask AI: its id and ifNotFound kept, mode, model and sure gone: " + j(mig.find.a[1]));
  ok(mig.findLane.a[0].yesSteps[0].type === "ai" && mig.findLane.a[0].yesSteps[0].input === "{picture}" && mig.findLane.same, "in a lane too (no Screenshot on its path: the attached picture)");
  ok(j(noId(mig.legacy.a.slice(1))) === j([{ type: "box", color: "#22aaff", where: "{s1.spot}" }, { type: "box", where: "{s1.spot}" }, { type: "box", where: "{s1.spot}" }]) && mig.legacy.same,
    "an old {box}, empty or missing value: the Find on screen's spot, value, units and of gone: " + j(mig.legacy.a.slice(1)));
  ok(mig.legacyLane.a[1].value === "{box}" && !("where" in mig.legacyLane.a[1]), "an old {box} after a Find on screen in an earlier step's lane: left alone");
  ok(mig.legacyNo.a[1].noSteps[0].where === "{s1.spot}", "one in a lane after its Find on screen: migrated");
  ok(j(noId(mig.v2.a.slice(1))) === j([{ type: "box", where: "{s1.spot}" }, { type: "box", where: "{s1.spot}" }, { type: "box", x: "{s1.x}", y: "{s1.y}", width: "{s1.width}", height: "{s1.height}", units: "shot", of: "s1" }]),
    "v2 reading exactly a Find on screen's place in pixels (units missing = pixels): its spot; in fractions: left alone: " + j(mig.v2.a.slice(1)));
  ok(mig.v2Anywhere.a[1].where === "{s1.spot}", "a v2 one names its Find on screen: migrated wherever that one is in the pill");
  ok(!("where" in mig.v2Odd.a[2]) && !("where" in mig.v2Odd.a[4]), "two Find on screens mixed, or another step's x: left alone");
  ok(j(noId(mig.nums.a)) === j([{ type: "box", where: "120, 340, 140, 40" }, { type: "box", x: "", y: "1", width: "2", height: "3", units: "px" }, { type: "box", x: "1", y: "1", width: "-2", height: "3", units: "px" }]),
    "four numbers in pixels: a fixed spot, whole; an empty one or a negative size: left alone: " + j(mig.nums.a));
  ok(mig.numsRs.a[0].where === "-11, 1000, 0, 3" && !("where" in mig.numsRs.a[1]), "numbers as Rust reads them: -10.5 is -11, 1e3 a number, -0.4 wide is 0, 0x10 none: " + j(mig.numsRs.a));
  ok(mig.where.a[1].where === "" && mig.where.a[2].where === "120, 340, 140, 40" && mig.where.same, "a where (even empty) is never migrated");
  ok(mig.whereNull.a[1].where === "{s1.spot}", "a null where is none, as in store.rs: " + j(mig.whereNull.a[1]));
  ok(j(mig.spots) === j([[-11, 3, 3, 4], null, [1000, 1, 2, 3], [1, 1, 0, 3], null, [1, 2, 0, 0]]), "parseSpot: " + j(mig.spots));
  ok(j(mig.points) === j([[-6, 6], [15, 9]]), "spotPoint: a 0×0 spot's corner is its place, nudges read as the engine reads them: " + j(mig.points));
  ok(mig.pct.a[1].n === 80 && mig.pct.a[2].n === 80 && mig.pct.a[4].n === 80 && mig.pct.same, "an If on Find on screen's Confidence: 0.8 is 80; 80 stays; Jev's check's too, as it becomes Ask AI in this load");
  ok(mig.pctLater.a[1].n === 0.8 && mig.pctStr.a[1].n === 50 && mig.pctStr.a[2].n === 1,
    "only a Find on screen that moved out of Ask Jev in this load; a numeric text too; longer/shorter untouched: " + j([mig.pctLater.a[1], mig.pctStr.a.slice(1)]));

  // 2. The canvas and Where: Find on screen leads with its Model; Render element and Click read its spot as a read-only row
  // (Find on screen is an Ask AI with one find question now, named Found spot)
  ok((await sums()).join("|") === "Screenshot · Screen under the cursor|Ask AI · Found spot|Render element|Click · Centre|Show a message · “Clicked at”", "the cards: " + (await sums()).join("|"));
  await pickStep(1);
  ok((await p.textContent(".insp .ins-head b")) === "Ask AI" && (await p.textContent(".insp .step-body > .field:first-child > label")) === "Model" && (await p.textContent(".insp .step-body > .field:first-child .dd-label")) === "Jev",
    "Find on screen: Ask AI's pane, Model Jev first");
  await p.click(".insp .step-body > .field:first-child .dd");
  ok((await opts())[0] === "Jev" && !(await opts()).includes("Qwen3.5 2B"), "Jev answers a find question; no model on this PC is offered: " + (await opts()));
  await p.keyboard.press("Escape");
  await pickStep(3);
  ok((await texts(".insp .df-rows .df-l")).join() === "Where" && (await texts(".insp .df-rows .dtok .nm")).join() === "Found spot" && !(await p.$(".insp .in-row")),
    "Click's Where: Found spot, read-only");
  ok((await texts(".insp .step-body > .field > label, .insp .df-in .field > label")).join("|") === "Which part|Button|Move right|Move down", "then Which part, Button, More options' Move right and Move down");
  ok((await texts(".insp .ck-btn .seg-b")).join("|") === "Left click|Right click|Double click" && !(await p.$(".insp .df-zoom .dthumb")), "Button: three; no close-up before a run");

  // 3. Try it: Find on screen's Gives, Click's line and its close-up, Render element's line
  await runTo(3);
  ok((await texts(".insp .try-trace .tt-t")).join() === "Would left click at 892, 364", "Click: Would left click at 892, 364");
  const z = await p.$eval(".insp .df-zoom .dthumb.zoom", (t) => {
    const f = t.getBoundingClientRect(), b = t.querySelector(".dbox").getBoundingClientRect(), d = t.querySelector(".dpt").getBoundingClientRect();
    return { box: b.width > 20 && b.left >= f.left && b.right <= f.right && b.top >= f.top && b.bottom <= f.bottom, dx: (d.left + d.width / 2 - b.left) / b.width, dy: (d.top + d.height / 2 - b.top) / b.height, alt: t.querySelector("img").alt };
  });
  ok(z.box && Math.abs(z.dx - 0.5) < 0.05 && Math.abs(z.dy - 0.5) < 0.08 && z.alt === "Centre of the found spot, at 892, 364", "the close-up: the spot outlined in it, the dot at its centre: " + j(z));
  await shot("found-spot-5-click-zoom.png");
  await p.click(".insp .ck-btn .seg-b:has-text('Right click')");
  await p.click(".insp .ck-part");
  await p.click(".popup .opt:has-text('Top left corner')");
  await p.click(".insp .more-b");
  await p.fill(".insp .field:has(> label:text-is('Move right')) input", "5");
  let st = await steps("p_click", (x) => x[3].dx === "5" && x[3].part === "topleft");
  ok(st[3].button === "right" && (await sums())[3] === "Click · Right click top left corner", "saved: right, top left, 5 px right; the card says so: " + (await sums())[3]);
  const dot = await p.$eval(".insp .df-zoom .dthumb.zoom", (t) => { const b = t.querySelector(".dbox").getBoundingClientRect(), d = t.querySelector(".dpt").getBoundingClientRect(); return [(d.left + d.width / 2 - b.left) / b.width, (d.top + d.height / 2 - b.top) / b.height]; });
  ok(dot[0] > 0.02 && dot[0] < 0.08 && dot[1] < 0.05, "the dot follows the part and the nudge at once: " + dot.map((x) => x.toFixed(3)));
  await runTo(3);
  ok((await texts(".insp .try-trace .tt-t")).join() === "Would right click at 817, 340", "Would right click at 817, 340");
  await p.click(".insp .ck-btn .seg-b:has-text('Left click')");
  await p.click(".insp .ck-part");
  await p.click(".popup .opt:has-text('Centre')");
  await p.fill(".insp .field:has(> label:text-is('Move right')) input", "0");
  await p.click(".insp .more-b");
  await runTo(4);
  await pickStep(1);
  const gv = await p.$$eval(".insp .df-gives .gv-row", (r) => r.map((x) => x.querySelector(".gv-l").textContent + "=" + x.querySelector(".gv-v").textContent));
  ok(gv.join("|") === "Found spot=160×48 at 812, 340|Found spot · Found=Yes|Found spot · Confidence=85%", "Find on screen gives Found spot, its Found and Confidence: " + gv.join("|"));
  ok((await texts(".ed-steps .o-chip")).slice(0, 2).join("|") === "Screenshot1920×1080|Found spot160×48 at 812, 340", "its chip: Found spot and where");
  await shot("found-spot-2-find.png");
  await pickStep(2);
  ok((await texts(".insp .try-trace .tt-t")).join() === "Drew a red box at 812, 340 (160×48)", "Render element drew at the spot");
  await p.click(".insp .more-b");
  ok(await p.isVisible(".insp .bx-color") && await p.isVisible(".insp .bx-anim") && !(await p.$(".insp .bx-units")), "its look under More options, no units");
  await shot("found-spot-3-render.png");
  await p.click(".insp .more-b");
  await pickStep(3);
  // scrolled to the end: no card, chip or + under the builder bar, which paints on top
  const under = await p.evaluate(async () => {
    const c = document.querySelector(".ed-canvas"), ag = document.querySelector(".ed-agent");
    c.scrollTop = c.scrollHeight;
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    const b = ag.getBoundingClientRect(), e = document.elementFromPoint((b.left + b.right) / 2, (b.top + b.bottom) / 2);
    const hit = [...c.querySelectorAll(".step-head, .o-chip, .gap-add, .add-step")].filter((k) => {
      const r = k.getBoundingClientRect();
      return r.width && r.left < b.right && b.left < r.right && r.top < b.bottom && b.top < r.bottom;
    });
    return hit.map((k) => k.className).concat(ag.contains(e) ? [] : ["the bar's centre hits " + (e && e.className)]);
  });
  ok(!under.length, "scrolled to the end, nothing lies under the builder bar: " + under.join(", "));
  await shot("found-spot-1-canvas.png");

  // 4. The picker in a text: the spot's parts with the last values, no whole spot
  await pickStep(4);
  await p.click(".insp .add-data");
  const parts = await p.$$eval(".popup .opt", (o) => o.map((x) => x.querySelector(".grow").textContent + "=" + ((x.querySelector(".opt-val") || {}).textContent || "")));
  ok(parts.slice(0, 8).join("|") === "Found spot · Centre X=892|Found spot · Centre Y=364|Found spot · Left=812|Found spot · Top=340|Found spot · Right=972|Found spot · Bottom=388|Found spot · Width=160|Found spot · Height=48"
    && parts[9] === "Found spot · Confidence=85%" && !parts.some((x) => x.startsWith("Found spot=")), "the parts, each with its value, then Found and Confidence: " + parts.slice(0, 10).join("|"));
  await shot("found-spot-4-picker.png");
  await p.click(".popup .opt:has(.grow:text-is('Found spot · Centre X'))");
  st = await steps("p_click", (x) => x[4].text.includes("{s2.spot_cx}"));
  ok((await texts(".insp .tpl-edit .token")).join().startsWith("Found spot · Centre X"), "it goes in as Found spot · Centre X: " + st[4].text);

  // 5. Auto-fill: after Find on screen the picker suggests Render element and Click; the nearest Find on screen's spot fills
  // Where; with two, Where is a dropdown of both
  await open("p_two");
  await p.click(".ed-steps .add-step");
  ok((await texts(".insp .step-pick .sh-grid:first-of-type .sc-l")).join() === "Render element,Click", "after Find on screen: Render element, Click");
  await p.click(".insp .step-pick .sh-grid:first-of-type .sc-main:has-text('Click')");
  st = await steps("p_two", (x) => x.length === 4);
  ok(j(st[3]) === j({ type: "click", where: "{s3.spot}", part: "centre", button: "left", dx: "0", dy: "0", id: "s4" }), "a new Click takes the nearest Find on screen's spot: " + j(st[3]));
  ok((await texts(".insp .in-row .in-l")).join() === "Where" && (await texts(".insp .in-row .dd-label")).join() === "Found spot 2" && (await sums())[3] === "Click · Centre", "two spots: a dropdown, Found spot 2; the card says nothing of it");
  await p.click(".insp .in-row .dd.in-ref");
  ok((await opts()).join("|") === "Found spot 2|Found spot 1|Screenshot · Area|Type my own", "the spots on its path, nearest first: " + (await opts()).join("|"));
  await p.click(".popup .opt:has(.grow:text-is('Found spot 1'))");
  st = await steps("p_two", (x) => x.length === 4 && x[3].where === "{s2.spot}");
  ok((await sums())[3] === "Click · Centre of Found spot 1", "another spot: the card names it: " + (await sums())[3]);
  await p.click(".insp .in-row .dd.in-ref");
  await p.click(".popup .opt.foot:has-text('Type my own')");
  await p.fill(".insp .in-row input", "120, 340, 140, 40");
  st = await steps("p_two", (x) => x.length === 4 && x[3].where === "120, 340, 140, 40");
  ok((await sums())[3] === "Click · Centre of a fixed spot", "a fixed spot: " + (await sums())[3]);

  // 6. Find on screen with no Screenshot (an attached image) has no spot: Click says so
  await open("p_noshot");
  ok((await sums())[1] === "Click · Centre A place on the screen needs a Screenshot", "the card: " + (await sums())[1]);
  await pickStep(1);
  ok((await needs()).join() === "A place on the screen needs a Screenshot", "the pane says it too");

  // 7. A Where whose Find on screen no longer runs first (removed, or the Click moved above it): the nearest one before it
  // again; with none, the dropdown and + Add Find on screen
  await open("p_lost");
  await card(2).locator(":scope > .step-head > .icon-btn.danger").evaluate((b) => b.click());
  st = await steps("p_lost", (x) => x.length === 3);
  ok(st[2].where === "{s2.spot}" && (await sums())[2] === "Click · Centre", "its Find on screen removed: the one before it takes over: " + j(st[2]) + " " + (await sums())[2]);
  await pickStep(2);
  await p.focus(".ed-steps > .steps > .step:nth-child(3) .grip");
  await p.keyboard.press("ArrowUp");
  st = await steps("p_lost", (x) => x[1].type === "click");
  ok(st[1].where === "{s2.spot}" && (await texts(".insp .in-row .in-l")).join() === "Where" && (await p.$(".insp .in-row .dd.in-ref.warn")) && !(await p.$(".insp .df-rows .dtok")),
    "moved above its Find on screen: Where is the dropdown again: " + j(st[1]));
  ok((await needs()).join() === "Needs Find on screen first" && (await texts(".insp .df-add")).join() === "Add Find on screen"
    && (await sums())[1] === "Click · Centre of Found spot Needs Find on screen first", "with + Add Find on screen, said once on the card: " + (await sums())[1]);
  await p.click(".insp .in-row .dd.in-ref");
  ok((await opts()).join("|") === "Screenshot · Area|Type my own", "the spots on its path: " + (await opts()).join("|"));
  await p.keyboard.press("Escape");
  await p.click(".insp .df-add");
  st = await steps("p_lost", (x) => x.length === 4 && x[2].type === "click");
  ok(st[1].type === "ai" && st[1].questions[0].kind === "find" && st[2].where === `{${st[1].id}.q1}` && (await texts(".insp .df-rows .df-l")).join() === "Where" && !(await p.$(".insp .in-row")) && !(await p.$(".insp .df-need:not([hidden])")),
    "+ Add Find on screen puts one before it and Where reads its spot: " + j(st));
  const added = st[1].id;
  await card(1).locator(":scope > .step-head > .icon-btn.danger").evaluate((b) => b.click());
  st = await steps("p_lost", (x) => x.length === 3 && x[1].where === `{${added}.q1}`);
  ok((await texts(".insp .in-row .in-l")).join() === "Where" && (await needs()).join() === "Needs Find on screen first" && (await texts(".insp .df-add")).join() === "Add Find on screen",
    "its only Find on screen removed: the dropdown and + Add Find on screen");

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  console.log(`data-flow-spot: ${n} checks passed`);
  await browser.close();
})().catch((e) => { console.error(e); process.exit(1); });
