// An If with several conditions (docs/steps.md): Match All / Any, a group per condition with its remove button,
// Add a condition (one condition is the plain If; ten at most), the card ("If · Yes or no question is Yes +2": the first condition and how many more), what a condition lacks, a new
// If from the picker, a step moved into its lane. On the mock host.
// node tests/if-all-of.test.js [out dir]  
const path = require("path");
const fs = require("fs");
const root = path.join(__dirname, "..");
const out = process.argv[2] || path.join(__dirname, "out");
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const j = (x) => JSON.stringify(x);

if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { poll, flushSave } = require("./lib/wait");

const pill = (id, steps, input = "none") => ({ id, label: id, slot: "", input, hint: "", icon: "auto", steps });
const yn = (id, name) => ({ id, kind: "yesno", name, text: name + "?", named: true });
// Answer it: Ask AI on what you type and the selected text, one If on all three answers, then the AI's answer
const ANSWER = [{ type: "ai", id: "s1", model: "jev", input: ["{prompt}", "{selection}"], quick: true, questions: [yn("q1", "Yes or no question"), yn("q2", "Needs a lookup"), yn("q3", "Answer")] },
  { type: "if", id: "s2", match: "all", conds: [{ source: "s1.q1", test: "is", values: ["Yes"] }, { source: "s1.q2", test: "is", values: ["No"] }, { source: "s1.q3_confidence", test: "at-least", n: 90 }],
    yes: "show-stop", yesText: "{s1.q3}", no: "continue" },
  { type: "ai", id: "s3", panel: true, model: "haiku", web: true, instruction: "", message: "{prompt}" }];
const PILLS = [
  { ...pill("p_answer", ANSWER, "prompt"), label: "Answer it" },
  pill("p_one", [{ type: "if", id: "s1", source: "selection", test: "contains", values: ["invoice"], yes: "continue", no: "stop" }]),
  pill("p_ten", [{ type: "if", id: "s1", match: "any", conds: Array.from({ length: 10 }, (x, i) => ({ source: "selection", test: "contains", values: ["w" + i] })), yes: "continue", no: "stop" }]),
  // a condition on a step that isn't there, one on a file with no path
  pill("p_bad", [{ type: "if", id: "s1", match: "all", conds: [{ source: "selection", test: "link" }, { source: "s9.q1", test: "is", values: ["Yes"] }, { source: "file", test: "exists" }], yes: "continue", no: "stop" }]),
  pill("p_new", []),
  // Answer it's confidence alone; and Answer it as it first wrote its Sure at ("above" one less), which the load makes "at least"
  pill("p_sure", [ANSWER[0], { type: "if", id: "s2", source: "s1.q3_confidence", test: "at-least", n: 90, yes: "continue", no: "stop" }]),
  pill("p_old", [ANSWER[0], { ...ANSWER[1], conds: [...ANSWER[1].conds.slice(0, 2), { source: "s1.q3_confidence", test: "above", n: 89 }] }]),
];

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium);
  const errors = [];
  const settings = clone(DEFAULTS);
  settings.rings.find((r) => r.id === "text").pills.push(...PILLS);
  const p = await browser.newPage({ viewport: { width: 1360, height: 900 } });
  p.on("pageerror", (e) => errors.push(e.message));
  await p.addInitScript((o) => { window.rondellMock = o; }, { settings, defaults: clone(DEFAULTS) });
  const saves = [];
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] save")) { const v = await m.args()[1].jsonValue().catch(() => undefined); if (v !== undefined) saves.push(v); } });
  const pillIn = (s, id) => s.rings.flatMap((r) => r.pills).find((x) => x.id === id);
  const steps = async (id, test) => pillIn(await poll(async () => { await flushSave(p); return saves.filter((x) => pillIn(x, id) && test(pillIn(x, id).steps)).at(-1); }, { what: `a save of ${id}` }), id).steps;
  const open = async (id) => {
    await p.goto("about:blank");
    await p.goto("file://" + path.join(root, "settings", "index.html") + `#still=1&page=rings&ring=text&edit=${id}`);
    await p.waitForSelector(".pill-panel .ed-steps");
  };
  const card = (i) => p.locator(".ed-steps > .steps > .step").nth(i);
  const pickStep = (i) => card(i).locator(".step-main").first().click();
  const cond = (i) => p.locator(".insp .if-cond").nth(i);
  const sums = () => p.$$eval(".ed-steps > .steps > .step > .step-head .step-sum", (e) => e.map((x) => x.textContent));
  const labels = () => p.$$eval(".insp .if-cond .if-outs > .field:first-child > label", (e) => e.map((x) => x.textContent));

  // 1. Answer it's If: Match All, three groups (If, And, And), each with its source, test and remove button; its card
  await open("p_answer");
  ok((await sums())[1] === "If · Yes or no question is Yes +2", "the card: the first condition +2: " + (await sums()).join(" | "));
  await pickStep(1);
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "if-all-of.png") });
  // a percent reads "90%" (no space): the sign sits inside the field, right after the number; no spaced percent anywhere in the
  // pane or on the cards
  const pctGap = await p.$eval(".insp .if-pct", (w) => {
    const f = w.querySelector(".input"), s = w.querySelector(".if-pct-s").getBoundingClientRect(), r = f.getBoundingClientRect();
    const m = document.createElement("canvas").getContext("2d"), cs = getComputedStyle(f);
    m.font = `${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
    const textEnd = r.left + parseFloat(cs.paddingLeft) + parseFloat(cs.borderLeftWidth) + m.measureText(f.value).width;
    return { value: f.value, inside: s.left >= r.left && s.right <= r.right, gap: s.left - textEnd };
  });
  ok(pctGap.value === "90" && pctGap.inside && pctGap.gap >= -1 && pctGap.gap <= 5, "the threshold reads 90% inside its field: " + j(pctGap));
  ok(!/\d\s%/.test((await p.textContent(".insp")) + (await sums()).join(" ")), "no spaced percent in the pane or on the cards");
  ok((await p.textContent(".insp .if-match .seg-b.on")) === "All" && (await p.$$(".insp .if-match .seg-b")).length === 2, "Match: All / Any, All picked");
  ok(j(await labels()) === j(["If", "And", "And"]), "a group per condition, named If, And, And: " + j(await labels()));
  ok(j(await p.$$eval(".insp .if-cond .in-ref .nm", (e) => e.map((x) => x.textContent))) === j(["Yes or no question", "Needs a lookup", "Answer · Confidence"]), "each condition's source");
  ok(j(await p.$$eval(".insp .if-cond .if-outs > .field:nth-child(2) .dd-label", (e) => e.map((x) => x.textContent))) === j(["is Yes", "is No", "is at least"])
    && (await cond(2).locator(".if-val input").inputValue()) === "90", "each one's test and value");
  ok(j(await p.$$eval(".insp .if-rm", (e) => e.map((x) => x.getAttribute("aria-label")))) === j(["Remove condition 1", "Remove condition 2", "Remove condition 3"])
    && j(await p.$$eval(".insp .if-cond", (e) => e.map((x) => x.getAttribute("role") + ":" + x.getAttribute("aria-label")))) === j(["group:Condition 1", "group:Condition 2", "group:Condition 3"]), "remove buttons and groups are named");
  ok(await p.isVisible(".insp .if-add") && !(await p.$(".insp .more-b")), "Add a condition; no More options (a pattern is one of its tests)");

  // 2. Any: the labels say Or; the card is the same (All or Any unsaid), saved
  await p.click(".insp .if-match .seg-b:has-text('Any')");
  ok(j(await labels()) === j(["If", "Or", "Or"]) && (await sums())[1] === "If · Yes or no question is Yes +2", "Any: If, Or, Or; the card unchanged");
  let st = (await steps("p_answer", (s) => s[1].match === "any"))[1];
  ok(st.conds.length === 3 && !("source" in st), "saved: match any, still three conditions");

  // 3. Removing: two left, then one is the plain If again (Match, groups and remove buttons go)
  await p.click(".insp .if-rm >> nth=2");
  ok((await p.$$(".insp .if-cond")).length === 2 && (await p.evaluate(() => document.activeElement.getAttribute("aria-label"))) === "Remove condition 2", "removed: two left, focus on the last remove button");
  st = (await steps("p_answer", (s) => s[1].conds && s[1].conds.length === 2))[1];
  ok(j(st.conds) === j(ANSWER[1].conds.slice(0, 2)), "saved: the two left");
  await p.click(".insp .if-rm >> nth=0");
  st = (await steps("p_answer", (s) => !s[1].conds))[1];
  ok(st.source === "s1.q2" && st.test === "is" && j(st.values) === j(["No"]) && !("match" in st) && st.yes === "show-stop" && st.yesText === "{s1.q3}", "one left: the plain If, its outcomes kept: " + j(st));
  ok(!(await p.$(".insp .if-match, .insp .if-cond, .insp .if-rm")) && (await p.evaluate(() => document.activeElement.classList.contains("if-add"))), "its pane is the plain If; focus on Add a condition");
  ok((await sums())[1] === "If · Needs a lookup is No", "and its card: " + (await sums())[1]);

  // 4. A drag's move menu still puts a step into its lanes
  await card(2).locator(".grip").first().click();
  await p.click(".popup .opt:has-text('Into action 2 · If no')");
  st = (await steps("p_answer", (s) => s.length === 2))[1];
  ok(st.noSteps && st.noSteps[0].type === "ai" && st.noSteps[0].panel === true, "the answer step moved into the If's no lane");

  // 5. A plain If looks as it did; Add a condition makes two, the first the If's own
  await open("p_one");
  await pickStep(0);
  ok(!(await p.$(".insp .if-match, .insp .if-cond")) && (await p.$$eval(".insp .if-outs:has(.in-ref) > .field > label", (e) => e.map((x) => x.textContent))).join() === "If,Test" && await p.isVisible(".insp .more-b"), "one condition: If and Test, More options");
  await p.click(".insp .if-add");
  st = (await steps("p_one", (s) => Array.isArray(s[0].conds)))[0];
  ok(st.match === "all" && j(st.conds) === j([{ source: "selection", test: "contains", values: ["invoice"] }, { source: "selection", test: "contains", values: [] }]) && !("source" in st) && !("test" in st),
    "Add a condition: match all, the If's condition first, a new one: " + j(st));
  ok((await p.evaluate(() => document.activeElement.closest(".if-cond") && document.activeElement.closest(".if-cond").getAttribute("aria-label"))) === "Condition 2", "focus on the new condition's source");
  ok(await card(0).locator(".step-sum .step-warn").isVisible() && (await card(0).locator(".step-sum .step-warn").getAttribute("aria-label")) === "No words", "the card's glyph says what the new one lacks");
  await cond(1).locator(".if-outs > .field:nth-child(2) .dd").click();
  ok((await p.$$eval(".popup .opt", (e) => e.map((x) => x.textContent))).includes("matches a pattern"), "among several, a pattern is one of the tests");
  await p.click(".popup .opt:has-text('matches a pattern')");
  ok(await cond(1).locator(".if-val .pat-in, .if-val input, .if-val textarea, .if-val .tpl-edit").first().isVisible(), "and its pattern shows under it");

  // 6. Ten at most
  await open("p_ten");
  ok(/^If · .+ \+9$/.test((await sums())[0]) && !/any|all/.test((await sums())[0]), "the first condition +9: " + (await sums())[0]);
  await pickStep(0);
  ok(await p.locator(".insp .if-add").isDisabled() && (await p.getAttribute(".insp .if-add", "title")) === "10 conditions at most", "Add a condition is off at ten");

  // 7. What a condition lacks: a step that isn't there, a file with no path
  await open("p_bad");
  const warns = await card(0).locator(".step-sum .step-warn").evaluateAll((l) => l.map((x) => x.getAttribute("aria-label")));
  ok(warns.length >= 1 && warns[0].includes("No file chosen"), "the card warns for the file with no path: " + (await card(0).locator(".step-sum").textContent()));
  await pickStep(0);
  ok(await cond(1).locator(".in-ref.warn").isVisible(), "the condition on a missing step: its source chip warns");

  // 7b. Is at least: Answer it's confidence reads as a percent; an old "above 89" loads as at least 90
  await open("p_sure");
  ok((await sums())[1] === "If · Answer · Confidence is at least 90%", "at least, a percent: " + (await sums())[1]);
  await open("p_old");
  await pickStep(1);
  ok((await cond(2).locator(".if-outs > .field:nth-child(2) .dd-label").textContent()) === "is at least" && (await cond(2).locator(".if-val input").inputValue()) === "90", "the old above 89 is at least 90");

  // 8. A new If from the picker is the plain one
  await open("p_new");
  await p.click(".ed-steps .add-step");
  await p.locator(".insp .step-pick .scard[data-k='if'] .sc-main").last().click();
  st = (await steps("p_new", (s) => s.length === 1))[0];
  ok(st.type === "if" && st.source === "selection" && st.test === "contains" && !("conds" in st) && !("match" in st), "a new If: one condition: " + j(st));

  await browser.close();
  if (errors.length) { console.error("FAIL: page errors: " + errors.join(" | ")); process.exit(1); }
  console.log(n + " checks passed");
})().catch((e) => { console.error("FAIL: " + (e.stack || e)); process.exit(1); });
