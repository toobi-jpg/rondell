// Ask AI (docs/jev-and-find-on-screen.md): one step, ai, whose Model decides what it is. The load's migration (the
// twin of store.rs migrate_ask_ai, its ask_ai_migration test's input), the questions list (add, remove, rename, kind, Find
// on a text, the choices' and levels' limits, levels' order), the card's chips ("+N"), lanes with more than one question, a
// check model with a kind it can't answer, Copy as text without pictures, the picker's shortcuts. On the mock host.
// node tests/ask-ai.test.js [screenshot dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { poll, flushSave } = require("./lib/wait");
const { withPresets } = require("./lib/presets");
const root = path.join(__dirname, "..");
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const j = (x) => JSON.stringify(x);

const PNG = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
const q = (id, kind, name, more = {}) => ({ id, kind, name, text: name + "?", named: true, ...more });
const pill = (id, steps) => ({ id, label: id, slot: "", input: "none", hint: "", icon: "auto", steps });
const PILLS = [
  pill("p_one", [{ type: "ai", id: "s1", model: "jev", input: "{selection}", questions: [q("q1", "yesno", "Scam")], yes: "show", no: "show", sure: 80, yesSteps: [{ type: "copy", id: "s2", text: "x" }] }]),
  pill("p_five", [{ type: "ai", id: "s1", model: "jev", input: "{selection}", questions: [q("q1", "yesno", "Polite"), q("q2", "sort", "Topic", { choices: [{ name: "Billing" }] }),
    q("q3", "rate", "Urgency", { levels: ["Low", "High"] }), q("q4", "yesno", "Money"), q("q5", "yesno", "Scam")] }, { type: "notify", id: "s2", text: "Done" }]),
  // a check a model on this PC answered, as the load migrates it: a writing step told to answer Yes or No, an If on its answer
  pill("p_local", [{ type: "ai", id: "s1", model: "qwen", instruction: "Answer only Yes or No. Is it code?", message: "{selection}" },
    { type: "if", id: "s2", source: "s1.answer", test: "is", values: ["Yes"], yes: "continue", no: "stop", yesSteps: [{ type: "copy", id: "s3", text: "x" }] }]),
  // Ifs on what nothing gives: a writing step's confidence, a step that isn't there
  pill("p_bad_if", [{ type: "ai", id: "s1", model: "fast", instruction: "x", message: "{selection}" }, { type: "if", id: "s2", source: "s1.confidence", test: "above", n: 80, yes: "continue", no: "stop" },
    { type: "if", id: "s3", source: "s9.q1", test: "is", values: ["Yes"], yes: "continue", no: "stop" }]),
  pill("p_model", [{ type: "ai", id: "s1", model: "jev", input: "{selection}", questions: [q("q1", "yesno", "Scam")], yes: "show", no: "show", sure: 80 }]),
  // an If made on a yes or no answer
  pill("p_yn_if", [{ type: "ai", id: "s1", model: "jev", input: "{selection}", questions: [q("q1", "yesno", "Drinkable"), q("q2", "sort", "Kind", { choices: [{ name: "Food" }] })] }]),
  pill("p_pic", [{ type: "screenshot", id: "s1" }, { type: "ai", id: "s2", model: "jev", input: "{s1.picture}", pics: { "rondel-pic-1": { format: "png", data: PNG }, "rondel-pic-9": { format: "png", data: PNG } },
    questions: [q("q1", "find", "Molecule", { text: "Where is rondel-pic-1?" })] }]),
  // a Find on screen from before that carries on when it finds nothing
  pill("p_find_old", [{ type: "screenshot", id: "s1" }, { type: "find", id: "s2", ifNotFound: "continue" }]),
  pill("p_new", []),
  // Looks at what you type and the selected text; a pill that takes what you type; a quick Ask AI
  { ...pill("p_two", [{ type: "ai", id: "s1", model: "jev", input: ["{prompt}", "{selection}"], questions: [q("q1", "yesno", "Short")] }]), input: "prompt" },
  { ...pill("p_typed", [{ type: "notify", id: "s1", text: "{prompt}" }]), input: "prompt" },
  pill("p_quick", [{ type: "ai", id: "s1", model: "jev", input: "{prompt}", quick: true, questions: [q("q1", "yesno", "Short")] }]),
];

(async () => {
  const browser = await launch(chromium);
  const errors = [];
  const settings = withPresets(clone(DEFAULTS));
  settings.models.push({ id: "qwen", name: "Qwen", provider: "local", model: "qwen3.5:2b" });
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
  const texts = (sel) => p.$$eval(sel, (e) => e.map((x) => x.textContent.trim()));
  // what a step lacks: its warn marks' messages (one per field, several joined with ". ")
  const needs = () => p.$$eval(".insp .df-need:not([hidden])", (l) => l.flatMap((m) => document.getElementById(m.getAttribute("aria-describedby")).textContent.split(". ")));
  const card = (i) => p.locator(".ed-steps > .steps > .step").nth(i);
  const pickStep = (i) => card(i).locator(".step-main").first().click();

  // 1. The migration: the same input as store.rs ask_ai_migration, the same output; once
  await open("p_new");
  const mig = await p.evaluate(() => {
    const steps = [
      { type: "jev", id: "s1", question: "Is it a scam?", model: "q", sure: 0.8, criteria: { true: "Phishing", false: "" }, yes: "show-stop", yesText: "Careful",
        yesSteps: [{ type: "notify", id: "s2", text: "{s1.decision}" }], noSteps: [{ type: "screenshot", id: "s3" }, { type: "find", id: "s4" },
          { type: "jev", id: "s5", question: "", noSteps: [{ type: "if", id: "s6", source: "s5.confidence", test: "above", n: 0.5 }] }] },
      { type: "if", id: "s7", source: "s1.decision", test: "equals", values: ["Yes"] }, { type: "if", id: "s8", source: "{s1.confidence}", test: "above", n: 80 },
      { type: "jev", id: "s9", question: "Urgent", sure: 95 }, { type: "find", id: "s10", ifNotFound: "continue" },
      { type: "box", id: "s11", where: "{s4.spot}" }, { type: "click", id: "s12", where: "{s10.spot}", part: "centre" },
      { type: "jev", mode: "answer", id: "s13", sure: 0.9 }];
    const a = normSteps(JSON.parse(JSON.stringify(steps))), b = normSteps(JSON.parse(JSON.stringify(a)));
    // lanes count only with one yes or no question
    const one = { type: "ai", questions: [{ kind: "yesno" }], yesSteps: [{ type: "copy" }] }, two = { type: "ai", questions: [{ kind: "yesno" }, { kind: "sort" }], yesSteps: [{ type: "copy" }] };
    return { a, same: JSON.stringify(a) === JSON.stringify(b), lanes: [hasLanes(one, 1), hasLanes(one, 3), hasLanes(two, 1), hasLanes({ type: "ai", yesSteps: [] }, 1)],
      ids: (l => [...flatSteps(l), l[1].yesSteps[0]].map((s) => s.id || "-"))(normSteps([JSON.parse(JSON.stringify(one)), JSON.parse(JSON.stringify(two))])),
      names: ["Is it a scam?", "", "  What   kind, of thing?!", "über den Berg", "{s1.answer} is it"].map((t) => qAutoName(t, 0)),
      // the same cases as store.rs ask_ai_migration and text.rs one_yes_no_reads_as_the_editor
      spaces: [`is${String.fromCharCode(0x85)}it  ok now?`, `${String.fromCharCode(0xfeff)}x y`].map((t) => qAutoName(t, 0)),
      raw: [[{ kind: "yesno" }], [{ kind: "x" }], [null, { kind: "yesno" }], [{}], [{ kind: "sort" }], [{}, {}], [], [1, "a"]].map((q) => hasLanes({ type: "ai", questions: q }, 1)),
      kept: (l => [l[1].id, l[0].yesSteps[0].id])(giveIds([{ type: "ai", id: "s1", questions: [{ id: "q1", kind: "yesno" }, { id: "q2", kind: "sort" }], yesSteps: [{ type: "copy", id: "s2" }] }, { type: "notify" }])),
      sure: normSteps(["NaN", "inf", "-infinity"].map((v, i) => ({ type: "jev", id: "s" + (i + 1), question: "Q", sure: v }))).map((s) => s.sure),
      qids: [nextQId({ id: "s1", questions: [{ id: "q1" }] }, { steps: [{ type: "if", source: "s1.q2_confidence" }] }), nextQId({ id: "s1", questions: [] }, { steps: [{ type: "if", source: "s11.q5" }, { type: "notify", text: "{s1.q4}" }] })],
      answerIt: (st => { st[1].id = "s14"; return st; })(answerIt("s13", 90, "show-stop")),
      // the Quick yes/no recipe builds Answer it as Ask AI's directly: the same as the old Ask Jev step migrated
      quick: [RECIPES.find((r) => r.id === "jev_quick").build("selection", "m").steps,
        [{ type: "jev", mode: "answer", sure: 0.9, yes: "show-stop", no: "continue" }, ST.answer("m", "{prompt}", true)]].map((l, i) => (i ? giveIds(migrateOutcomes(normSteps(l))) : normSteps(l))) };
  });
  const s0 = mig.a[0], lane = s0.noSteps;
  const yesNo = (text, name) => ({ id: "", kind: "yesno", name, text });
  ok(s0.type === "ai" && s0.model === "q" && s0.input === "{selection}" && j(s0.questions) === j([{ ...yesNo("Is it a scam?", "Is it a"), yes: "Phishing" }]) && s0.sure === 80
    && s0.yes === "show-stop" && s0.no === "show" && s0.yesText === "Careful" && !("criteria" in s0) && !("question" in s0) && s0.yesSteps[0].text === "{s1.decision}",
    "a model not on this PC kept (the engine refuses it), criteria as its means, Sure at a percent, a missing outcome show: " + j(s0));
  ok(j(lane[1]) === j({ type: "ai", id: "s4", model: "jev", input: "{s3.picture}", questions: [{ id: "", kind: "find", name: "Found spot", text: "{prompt}" }] }), "a find looks at the Screenshot before it in its lane: " + j(lane[1]));
  ok(lane[2].model === "jev" && j(lane[2].questions) === j([yesNo("", "Question 1")]) && lane[2].sure === 80 && lane[2].noSteps[0].n === 50, "no model: Jev; a lane's lane; its If a percent: " + j(lane[2]));
  ok(mig.a[1].source === "s1.decision" && mig.a[2].source === "{s1.confidence}" && mig.a[2].n === 80, "Ifs on it as they were");
  ok(mig.a[3].sure === 95 && mig.a[3].questions[0].name === "Urgent", "a percent already");
  ok(mig.a[4].input === "{picture}" && mig.a[4].ifNotFound === "continue", "no Screenshot on its way: the run's latest picture");
  ok(mig.a[5].where === "{s4.spot}" && mig.a[6].where === "{s10.spot}", "its spot keeps its key");
  ok(j(mig.a.slice(7)) === j(mig.answerIt), "Answer it is Ask AI's: " + j(mig.a.slice(7)));
  // (the ids given after s1 differ: built, they go in file order)
  const noIds = (l) => j(l).replace(/,"id":"s[2-9]"/g, "");
  ok(mig.quick[0][0].type === "ai" && noIds(mig.quick[0]) === noIds(mig.quick[1]) && mig.quick[0].at(-1).id === "s5", "Quick yes/no builds what migrating its old step gives: " + j(mig.quick));
  ok(mig.same, "once: read again, nothing changes");
  ok(j(mig.lanes) === j([true, false, false, false]) && j(mig.ids) === j(["s1", "s2", "s3", "-"]), "lanes with one yes or no question only; ids walk the lanes that run: " + j(mig.ids));
  ok(j(mig.names) === j(["Is it a", "Question 1", "What kind, of", "Über den Berg", "{s1.answer} is it"]), "a question's name, as store.rs question_name: " + j(mig.names));
  ok(j(mig.spaces) === j(["Is it ok", String.fromCharCode(0xfeff) + "x y"]), "its words split on Unicode White_Space, as Rust's: " + j(mig.spaces));
  ok(j(mig.raw) === j([true, true, true, true, false, false, false, false]), "lanes read questions as text::one_yes_no: objects only, an unknown kind yes or no: " + j(mig.raw));
  ok(j(mig.kept) === j(["s3", "s2"]), "an inactive lane's ids are taken: a new step never gets one: " + j(mig.kept));
  ok(j(mig.sure) === j([80, 80, 80]), "Sure at that is no finite number: 80, as store.rs: " + j(mig.sure));
  ok(j(mig.qids) === j(["q3", "q5"]), "a new question's id passes the ones an If's source names, unbraced too (not another step's): " + j(mig.qids));

  // 1b. Answer it, the checks a model on this PC answered and an If's conditions: the same inputs as store.rs
  // answer_it_migration, check_models_become_writing_steps and if_conditions_normalize, the same output (keys in any
  // order); once. "is" and "at least" as text.rs text_tests
  const twins = await p.evaluate(() => {
    const canon = (x) => JSON.stringify(x, (k, v) => (v && typeof v === "object" && !Array.isArray(v) ? Object.fromEntries(Object.keys(v).sort().map((key) => [key, v[key]])) : v));
    const copy = (x) => JSON.parse(JSON.stringify(x));
    const models = [{ id: "q", provider: "local", model: "m" }, { id: "b", provider: "builtin", model: "x" }, { id: "c", provider: "anthropic", model: "y" }];
    const load = (steps, prompt = false) => normSteps(copy(steps), 1, models, prompt);
    const answer = load([{ type: "jev", mode: "answer", id: "s4", sure: 0.95, yes: "show" }, { type: "answer", id: "s1", model: "m", message: "{prompt}" }]);
    const stock = load([{ type: "jev", mode: "answer", id: "s1" }, { type: "answer" }]);
    const lanes = load([{ type: "jev", mode: "answer", id: "s1", no: "stop", yesSteps: [{ type: "copy", id: "s2" }], noSteps: [{ type: "jev", id: "s3", question: "Q" }] },
      { type: "if", id: "s4", yesSteps: [{ type: "jev", mode: "answer", id: "s5", sure: 92.5 }] }]);
    const refs = load([{ type: "jev", mode: "answer", id: "s4", yesSteps: [{ type: "notify", text: "{s4.decision}" }] },
      { type: "if", source: "s4.confidence", test: "above", n: 80, noSteps: [{ type: "copy", text: "{s4.decision} {s4.confidence}" }] }]);
    const decisions = load([{ type: "jev", id: "s1", question: "Code?", model: "q", noSteps: [{ type: "copy", id: "s2", text: "<{decision}>" }] },
      { type: "if", id: "s3", source: "decision", test: "is", values: ["Yes"] }, { type: "jev", id: "s4", question: "Jev?" }, { type: "notify", id: "s5", text: "{decision}" }], true);
    const c = (n) => ({ source: "s1.q1", test: "above", n, yes: "x" });
    const conds = load([
      { type: "if", id: "s2", source: "selection", test: "empty", match: "most", conds: [c(1), "x", c(2)], yes: "stop" },
      { type: "if", id: "s3", match: "any", conds: [c(1), c(2)] },
      { type: "if", id: "s4", match: "any", conds: [c(3)], test: "empty", no: "show" },
      { type: "if", id: "s5", conds: [], test: "empty" }, { type: "if", id: "s6", conds: "x" },
      { type: "if", id: "s7", conds: Array.from({ length: 12 }, (x, i) => c(i)), yesSteps: [{ type: "if", id: "s8", conds: [c(4)] }] }]);
    const old = [{ source: "s1.q1", test: "is", values: ["Yes"] }, { source: "s1.q2", test: "is", values: ["No"] }, { source: "s1.q3_confidence", test: "above", n: 89 }];
    const sure = load([{ type: "if", id: "s2", match: "all", conds: old }, { type: "if", id: "s3", conds: [old[1], old[2]] },
      { type: "if", id: "s4", conds: [old[0], old[1], { source: "s1.q4_confidence", test: "above", n: 89 }] }]);
    const t = (s, test, v) => mockTest({ source: "x", test, ...(test === "is" ? { values: [v] } : { n: v }) }, "", { vals: {}, last: {}, names: { x: s } });
    const tests = [["Yes.", true], ["“YES!”", true], ["'yes?'\n", true], ["\"Yes\".", true], ["Yes, sure.", false], ["..", false], ["Yess", false]].map(([s, hit]) => t(s, "is", "Yes") === hit)
      .concat([t("90", "at-least", 90), t("90.5 %", "at-least", "90"), !t("89", "at-least", 90), t("0.30000000000000004", "at-least", 0.3), !t("x", "at-least", 1)]);
    const checks = load([
      { type: "jev", id: "s1", question: "Is it a scam?", model: "q", sure: 0.8, criteria: { true: "Phishing" }, yes: "show-stop", yesText: "Careful",
        noSteps: [{ type: "notify", id: "s2", text: "{s1.decision} {s1.confidence}" }] },
      { type: "if", id: "s3", source: "s1.decision", test: "contains", values: ["Yes"] },
      { type: "ai", id: "s4", model: "b", input: "{prompt}", questions: [{ id: "q1", kind: "yesno", text: "Urgent?", name: "Urgent" }], yes: "continue" },
      { type: "copy", id: "s5", text: "{s4.q1}|{s4.q1_confidence}" },
      { type: "jev", id: "s6", question: "Q", model: "c" }]);
    return { answer: canon(answer), stock, lanes, refs, decisions, conds, sure, tests, checks: canon(checks), checks0: checks,
      once: [answer, checks, conds, sure].every((x) => canon(load(x)) === canon(x)) };
  });
  const canonJ = (x) => JSON.stringify(x, (k, v) => (v && typeof v === "object" && !Array.isArray(v) ? Object.fromEntries(Object.keys(v).sort().map((key) => [key, v[key]])) : v));
  const asks = { type: "ai", id: "s4", model: "jev", input: ["{prompt}", "{selection}"], quick: true, questions: [
    { id: "q1", kind: "yesno", name: "Yes or no question", named: true, text: "`typed_text` is a question that a plain yes or no answers.",
      no: "It is not a question, or it asks for an explanation, list, number, name, steps, comparison or opinion." },
    { id: "q2", kind: "yesno", name: "Needs a lookup", named: true,
      text: "Answering `typed_text` needs current or outside information beyond `selected_text` and common knowledge: news, prices, versions, schedules, live data or recent events." },
    { id: "q3", kind: "yesno", name: "Answer", named: true, text: "Taken as a yes/no question about `selected_text` or common knowledge, the correct answer to `typed_text` is yes." }] };
  const checkAll = { type: "if", id: "s2", match: "all", conds: [{ source: "s4.q1", test: "is", values: ["Yes"] }, { source: "s4.q2", test: "is", values: ["No"] },
    { source: "s4.q3_confidence", test: "at-least", n: 95 }], yes: "show", yesText: "{s4.q3}", no: "continue" };
  const answerSteps = JSON.parse(twins.answer);
  ok(canonJ(answerSteps.slice(0, 2)) === canonJ([asks, checkAll]) && answerSteps[2].type === "ai" && answerSteps[2].panel === true, "Answer it as store.rs makes it: " + twins.answer);
  ok(twins.stock[1].conds[2].n === 90 && twins.stock[1].yes === "show-stop", "stock Answer it: at least 90, show-stop");
  const L = twins.lanes, inLane = L[2].yesSteps;
  ok(L[1].no === "stop" && j(L[1].yesSteps) === j([{ type: "copy", id: "s2" }]) && L[1].noSteps[0].type === "ai" && L[1].noSteps[0].id === "s3"
    && inLane[0].id === "s5" && inLane[1].type === "if" && inLane[1].conds[2].n === 92.5 && inLane[1].id === "s7", "with its lanes, its not-sure end, in a lane: " + j(L));
  const R = twins.refs;
  ok(R[1].yesSteps[0].text === "{s4.q3}" && R[2].source === "s4.q3_confidence" && R[2].noSteps[0].text === "{s4.q3} {s4.q3_confidence}", "its data is its Answer question's, braced and as a source, in lanes and after it: " + j(R));
  // Try it (the mock, as engine run_steps): a saved Answer it whose not sure stopped the pill still stops when Jev isn't
  // sure; with nothing typed or selected it didn't ask, so the pill goes on past its If to the answer step
  const tried = (prompt) => p.evaluate((prompt) => new Promise((res) => {
    const pill = { id: "x", label: "Ask", input: "prompt", steps: giveIds(migrateOutcomes(normSteps([{ type: "jev", mode: "answer", id: "s1", no: "stop" }, { type: "answer", model: firstModelId(), message: "{prompt}" }], 1, [], true))) };
    const h = window.settingsHost;
    window.settingsHost = (m) => { if (m.op === "pillTried" && m.id === "qt") { window.settingsHost = h; res(m.trace.map((t) => t.step + ": " + t.text)); } else h(m); };
    mock.handle({ op: "pillTry", id: "qt", pill, prompt, sample: "" });
  }), prompt);
  let T = await tried("");
  ok(T.length === 2 && T[0] === "ai: Didn't ask (nothing was typed or selected), so the pill went on" && /^ai: .* answered: /.test(T[1]), "nothing typed: past its If to the answer step: " + j(T));
  T = await tried("Is the sky blue?");
  ok(T.length === 3 && T[1] === "if: No, Needs a lookup wasn't “No”, so the no actions ran" && T[2] === "stop: Stopped the pill", "not sure: its Stop ends the pill: " + j(T));
  const D = twins.decisions;
  ok(D[0].message === "{prompt}" && D[1].noSteps[0].text === "<{s1.answer}>" && D[2].source === "s1.answer" && D[4].text === "{decision}", "a prompt pill's check read what was typed; its raw {decision} after it moved, up to a Jev check: " + j(D));
  const bare = (n) => ({ source: "s1.q1", test: "above", n }), C = twins.conds;
  ok(canonJ(C[0]) === canonJ({ type: "if", id: "s2", match: "all", conds: [bare(1), bare(2)], yes: "stop" }) && C[1].match === "any" && j(C[1].conds) === j([bare(1), bare(2)])
    && canonJ(C[2]) === canonJ({ type: "if", id: "s4", source: "s1.q1", test: "above", n: 3, no: "show" }) && canonJ(C[3]) === canonJ({ type: "if", id: "s5", test: "empty" })
    && canonJ(C[4]) === canonJ({ type: "if", id: "s6", source: "selection", test: "contains", values: [] })
    && C[5].conds.length === 10 && j(C[5].conds[9]) === j(bare(9)) && canonJ(C[5].yesSteps[0]) === canonJ({ type: "if", id: "s8", source: "s1.q1", test: "above", n: 4 }), "an If's conditions as store.rs keeps them: " + j(C));
  const S2 = twins.sure;
  ok(S2[0].conds[2].test === "at-least" && S2[0].conds[2].n === 90 && S2[1].conds[1].test === "above" && S2[2].conds[2].test === "above", "Answer it's old above 89 is at least 90, no other: " + j(S2));
  ok(twins.tests.every(Boolean), "is and at least as text.rs: " + j(twins.tests));
  const writes = { type: "ai", id: "s1", model: "q", instruction: "Answer only Yes or No. Is it a scam? Yes means: Phishing", message: "{selection}" };
  const checkIf = { type: "if", id: "s7", source: "s1.answer", test: "is", values: ["Yes"], yes: "show-stop", no: "show", yesText: "Careful",
    noSteps: [{ type: "notify", id: "s2", text: "{s1.answer} {s1.confidence}" }] };
  const c = twins.checks0;
  ok(canonJ([c[0], c[1]]) === canonJ([writes, checkIf]) && c[2].source === "s1.answer", "a local check: its writing step, an If on its answer, the decision moved: " + twins.checks);
  ok(canonJ(c[3]) === canonJ({ type: "ai", id: "s4", model: "b", instruction: "Answer only Yes or No. Urgent?", message: "{prompt}" }) && c[4].source === "s4.answer" && c[4].no === "show"
    && c[5].text === "{s4.answer}|{s4.q1_confidence}" && c[6].type === "ai" && c[6].model === "c" && Array.isArray(c[6].questions), "a check model's Ask AI too; a cloud model's stays: " + twins.checks);
  ok(twins.once, "once: read again, nothing changes");

  // 2. The step picker: Ask AI and its shortcuts, no Ask Jev or Find on screen of their own
  await p.click(".ed-steps .add-step");
  const ask = await p.$$eval(".insp .step-pick .sh-grid", (g) => [...g[1].querySelectorAll(".sc-l")].map((x) => x.textContent));
  ok(j(ask) === j(["Ask AI", "Show an answer", "Check", "Sort into", "Rate", "Find on screen"]), "Ask: Ask AI, then its shortcuts: " + ask);
  ok(!(await p.$(".insp .scard[data-k='jev'], .insp .scard[data-k='find']")), "no Ask Jev or Find on screen card");
  await p.click(".insp .scard[data-k='ai-sort'] .sc-main");
  let st = await steps("p_new", (x) => x.length === 1);
  ok(st[0].type === "ai" && st[0].model === "jev" && st[0].questions[0].kind === "sort" && st[0].questions[0].id === "q1" && !("yesSteps" in st[0]), "Sort into: an Ask AI asking Jev one Sort into question: " + j(st[0]));

  // 3. Questions: add (its own id, named Question 2, open), rename, wording names it until named, remove (ids never handed out again)
  await p.click(".insp .q-add");
  st = await steps("p_new", (x) => x[0].questions.length === 2);
  ok(st[0].questions[1].id === "q2" && st[0].questions[1].name === "Question 2" && (await p.$$(".insp .q-open")).length === 1 && await p.evaluate(() => document.activeElement.matches(".q-open .tpl-edit")),
    "a new question: q2, Question 2, open with its wording focused");
  await p.keyboard.type("Is it urgent today?");
  st = await steps("p_new", (x) => (x[0].questions[1] || {}).text === "Is it urgent today?");
  ok(st[0].questions[1].name === "Is it urgent" && (await texts(".insp .q-row .nm"))[1] === "Is it urgent", "named from its wording: " + st[0].questions[1].name);
  await p.fill(".insp .q-open input[aria-label='Name']", "Urgent");
  await p.click(".insp .q-open .tpl-edit");
  await p.keyboard.type(" Really?");
  st = await steps("p_new", (x) => /Really/.test((x[0].questions[1] || {}).text));
  ok(st[0].questions[1].name === "Urgent" && st[0].questions[1].named === true && st[0].questions[1].id === "q2", "a name of its own stays, the id too: " + j(st[0].questions[1]));
  ok((await texts(".ed-steps .step-sum .step-line")).join() === "Ask AI · 2 questions", "the card counts them");
  await p.click(".insp .q-open .q-foot .btn");
  await p.click(".insp .q-add");
  st = await steps("p_new", (x) => x[0].questions.length === 2 && x[0].questions[1].id !== "q2");
  ok(st[0].questions[1].id === "q3", "a removed question's id isn't handed out again: " + st[0].questions[1].id);

  // 4. Kind: yes or no (Yes / No means), Sort into (choices, a description), Rate (levels, ordered); Find needs a picture
  ok((await texts(".insp .q-open .q-kind .seg-b")).join() === "Yes or no,Sort into,Rate,Find" && (await texts(".insp .q-open .q-means .in-l")).join() === "Yes means,No means", "four kinds; yes or no has Yes / No means");
  ok(await p.isDisabled(".insp .q-open .q-kind .seg-b:has-text('Find')") && /picture/.test(await p.getAttribute(".insp .q-open .q-kind .seg-b:has-text('Find')", "title")), "Find is off while it looks at a text, and says why");
  await p.click(".insp .q-open .q-kind .seg-b:has-text('Rate')");
  st = await steps("p_new", (x) => (x[0].questions[1] || {}).kind === "rate");
  ok((await texts(".insp .q-open .q-opts > label")).join() === "Levels" && (await p.$$(".insp .q-open .ch-grip")).length === 1, "Rate: Levels, one row to start, with a grip");
  for (let k = 1; k <= 10; k++) {
    if (k > 1) await p.click(".insp .q-open .q-opts .btn:has-text('Add a')");
    await p.locator(".insp .q-open .ch-f > .input").nth(k - 1).fill("L" + k);
  }
  ok(await p.isDisabled(".insp .q-open .q-opts .btn:has-text('Add a')") && (await p.getAttribute(".insp .q-open .q-opts .btn:has-text('Add a')", "title")) === "10 levels at most", "10 levels at most");
  await p.focus(".insp .q-open .ch-grip >> nth=0");
  await p.keyboard.press("ArrowDown");
  st = await steps("p_new", (x) => ((x[0].questions[1] || {}).levels || [])[0] === "L2");
  ok(j(st[0].questions[1].levels.slice(0, 3)) === j(["L2", "L1", "L3"]), "a grip's arrow key orders the levels");
  await p.locator(".insp .q-open .ch-row").nth(9).locator(".ch-grip").dragTo(p.locator(".insp .q-open .ch-row").nth(0), { targetPosition: { x: 5, y: 2 } });
  st = await steps("p_new", (x) => ((x[0].questions[1] || {}).levels || [])[0] === "L10");
  ok(st[0].questions[1].levels[0] === "L10" && st[0].questions[1].levels.length === 10, "dragging one to the top: " + j(st[0].questions[1].levels));
  await p.click(".insp .q-open .q-kind .seg-b:has-text('Sort into')");
  st = await steps("p_new", (x) => (x[0].questions[1] || {}).kind === "sort");
  await p.locator(".insp .q-open .ch-f > .input").first().fill("Food");
  await p.click(".insp .q-open .ch-row >> nth=0 >> button[aria-pressed]");
  await p.fill(".insp .q-open .ch-d", "Things to eat");
  st = await steps("p_new", (x) => (((x[0].questions[1] || {}).choices || [])[0] || {}).about === "Things to eat");
  ok(j(st[0].questions[1].choices) === j([{ name: "Food", about: "Things to eat" }]), "Sort into: a choice and its description: " + j(st[0].questions[1].choices));
  const cap = await p.evaluate(() => { const st = pillById("p_new").steps[0], c = st.questions[1]; c.choices = Array.from({ length: 254 }, (_, i) => ({ name: "C" + i })); return true; });
  await pickStep(0); await p.click(".insp .q-row >> nth=1"); if (!(await p.$(".insp .q-open"))) await p.click(".insp .q-row >> nth=1");
  await p.click(".insp .q-open .q-opts .btn:has-text('Add a')");
  ok(cap && await p.isDisabled(".insp .q-open .q-opts .btn:has-text('Add a')") && (await p.$$(".insp .q-open .ch-row")).length === 255, "255 choices at most");

  // 5. Jev is the one decision model: Model lists Jev, then every writing model (one on this PC too), rows only; no kind is off
  // for a model. A check a model on this PC answered is a writing step and an If on its answer; Ifs on what nothing gives say so
  await open("p_model");
  await pickStep(0);
  await p.click(".insp .step-body > .field:first-child .dd");
  const models = await texts(".popup .opt .grow");
  ok(models[0] === "Jev" && models.includes("Qwen") && models.includes("Haiku") && !(await p.$(".popup .dd-list .dd-sec, .popup .dd-list [role=group][aria-label]")),
    "Model: Jev, then the writing models, Qwen among them, no heading: " + models.join());
  await p.keyboard.press("Escape");
  await p.click(".insp .q-row");
  const kinds = await p.$$eval(".insp .q-open .q-kind .seg-b", (b) => b.map((x) => (x.disabled ? "off:" : "") + x.textContent));
  ok(j(kinds) === j(["Yes or no", "Sort into", "Rate", "off:Find"]), "every kind but Find (it looks at a text): " + j(kinds));
  await p.click(".insp .step-body > .field:first-child .dd");
  await p.click(".popup .opt:has(.grow:text-is('Qwen'))");
  st = await steps("p_model", (x) => x[0].model === "qwen");
  ok(!("questions" in st[0]), "Qwen writes: picking it makes a writing step");
  await open("p_local");
  ok(j(await texts(".ed-steps .step-sum .step-line")) === j(["Ask AI · Qwen", "If · AI answer is Yes", "Copy to clipboard · “x”"]) && !(await p.$(".ed-steps .step-sum .step-warn")) && (await p.$$(".ed-steps .lanes")).length === 1,
    "a migrated check: the writing step, If AI answer is Yes, its lane: " + j(await texts(".ed-steps .step-sum .step-line")));
  await pickStep(1);
  ok((await p.textContent(".insp .if-outs .field:has(> label:text-is('Test')) .dd-label")).trim() === "is Yes" && !(await p.$(".insp .if-val > *")) && !(await needs()).length,
    "its pane: Test is Yes, nothing more to fill, no problem");
  await p.click(".insp .if-outs .field:has(> label:text-is('Test')) .dd");
  ok((await texts(".popup .opt .grow")).slice(0, 2).join() === "is Yes,is No", "its tests start with is Yes, is No: " + (await texts(".popup .opt .grow")));
  await p.keyboard.press("Escape");
  await open("p_bad_if");
  await pickStep(1);
  const conf = await needs();
  await pickStep(2);
  const gone = await needs();
  ok(conf.length === 1 && gone.length === 1 && (await p.$$(".ed-steps .step-sum .step-warn")).length >= 2, "an If on a writing step's confidence, or on a step that isn't there, says so: " + j([conf, gone]));
  // a new If after a step with a yes or no answer tests it: is Yes; is No; another source drops it
  await open("p_yn_if");
  await p.click(".ed-steps .add-step");
  await p.click(".insp .scard[data-k='if'] .sc-main");
  st = await steps("p_yn_if", (x) => x.length === 2);
  ok(st[1].source === "s1.q1" && st[1].test === "is" && j(st[1].values) === j(["Yes"]) && (await texts(".ed-steps .step-sum .step-line"))[1] === "If · Drinkable is Yes",
    "a new If takes the yes or no answer: Drinkable is Yes: " + j(st[1]) + " " + (await texts(".ed-steps .step-sum .step-line"))[1]);
  await p.click(".insp .if-outs .field:has(> label:text-is('Test')) .dd");
  ok((await texts(".popup .opt .grow")).join() === "is Yes,is No", "a yes or no answer: only is Yes, is No: " + (await texts(".popup .opt .grow")));
  await p.click(".popup .opt:has(.grow:text-is('is No'))");
  st = await steps("p_yn_if", (x) => j((x[1] || {}).values) === j(["No"]));
  ok((await texts(".ed-steps .step-sum .step-line"))[1] === "If · Drinkable is No", "is No");
  await p.click(".insp .if-outs .in-ref");
  await p.click(".popup .opt:has(.grow:text-is('Kind'))");
  st = await steps("p_yn_if", (x) => (x[1] || {}).source === "s1.q2");
  ok(st[1].test === "contains" && !(st[1].values || []).includes("No"), "a text source: its text tests, the No gone: " + j(st[1]));
  // 6. Lanes: one yes or no question has them; a second hides them, kept and said
  await open("p_one");
  ok((await p.$$(".ed-steps .lanes")).length === 1 && (await texts(".ed-steps .step-sum .step-line"))[0] === "Ask AI · Scam", "one yes or no question: its lanes; the card names it");
  await pickStep(0);
  await p.click(".insp .q-add");
  st = await steps("p_one", (x) => x[0].questions.length === 2);
  ok(!(await p.$(".ed-steps .lanes")) && st[0].yesSteps.length === 1 && (await needs()).includes("Lanes run only with one yes or no question")
    && (await p.$$eval(".ed-steps .step-sum .step-warn", (l) => l.map((x) => x.getAttribute("aria-label")))).some((x) => x.split("\n").includes("Lanes run only with one yes or no question")) && !(await p.$(".insp .field:has(> label:text-is('If yes'))")),
    "two questions: no lanes on the canvas, their steps kept, the card's glyph and the pane say why; no If yes");
  // a step added after it (changed() gives ids) never takes the hidden lane's s2 (store.rs ask_ai_migration, the same case)
  await p.evaluate(() => { pillById("p_one").steps.push({ type: "notify", text: "after" }); changed(); });
  st = await steps("p_one", (x) => x.length === 2);
  ok(st[1].id === "s3" && st[0].yesSteps[0].id === "s2", "a new step after it: s3, the lane's s2 kept: " + j(st.map((s) => s.id)));
  await p.click(".insp .q-open .q-foot .btn");
  ok((await p.$$(".ed-steps .lanes")).length === 1, "one again: the lanes are back");

  // 7. Five answers: two chips, then "+3" listing the rest, by keyboard too
  await open("p_five");
  await card(0).locator(":scope > .step-head > .st-go").evaluate((b) => b.click());
  await p.waitForFunction(() => !TRY.busy && !!TRY.res);
  ok((await texts(".ed-steps .o-chip")).join("|") === "PoliteYes 91%|TopicBilling 88%|+3", "Polite, Topic, +3: " + (await texts(".ed-steps .o-chip")).join("|"));
  await p.focus(".ed-steps .o-more");
  await p.keyboard.press("Enter");
  ok((await texts(".popup .opt .grow")).join("|") === "Urgency · Low 70%|Money · Yes 91%|Scam · Yes 91%", "+3 lists the rest: " + (await texts(".popup .opt .grow")));
  await p.keyboard.press("Escape");
  ok(await p.evaluate(() => document.activeElement.matches(".o-more")), "Escape goes back to it");
  await pickStep(0);
  ok((await texts(".insp .try-trace .tt-t"))[0] === "Answered 5 questions" && (await texts(".insp .try-trace .tt-t")).length === 6, "Last run: Answered 5 questions, a line each");

  // 8. Pictures: Copy as text leaves them out and says so; one no wording names is dropped on save
  await open("p_pic");
  await pickStep(1);
  await p.click(".insp .q-row");
  ok((await texts(".insp .q-open .token.pic")).join() === "Picture 1" && await p.isVisible(".insp .q-open .add-pic"), "a picture in the wording: a token; + Add picture");
  await p.click(".insp .q-open .add-pic");
  ok((await texts(".popup .opt .grow")).join("|") === "Picture 1|Add from this PC", "+ Add picture: the step's pictures (Picture 9, which no wording names, went on load) and Add from this PC: " + (await texts(".popup .opt .grow")).join("|"));
  await p.keyboard.press("Escape");
  const shared = await p.evaluate(() => JSON.parse(pillShareText(pillById("p_pic"))));
  ok(shared.note === "Pictures in questions aren’t copied" && !("pics" in shared.pill.steps[1]), "Copy as text: no pictures, a note says so");
  await p.fill(".insp .q-open input[aria-label='Name']", "Molecule 2");
  st = await steps("p_pic", (x) => x[1].questions[0].name === "Molecule 2");
  ok(j(Object.keys(st[1].pics)) === j(["rondel-pic-1"]), "saved: the unnamed picture dropped");
  // a pasted step's picture names are text, not patterns: "(" doesn't throw, "(a+)+$" doesn't backtrack; rondel-pic-1
  // isn't kept by rondel-pic-12
  const picKeys = await p.evaluate(() => {
    const pic = { format: "png", data: "" }, mk = (text, keys) => ({ type: "ai", questions: [{ id: "q1", kind: "yesno", text }], pics: Object.fromEntries(keys.map((k) => [k, pic])) });
    const t0 = Date.now(), out = [mk("a".repeat(40) + "!", ["(", "(a+)+$", "rondel-pic-1"]), mk("Is it rondel-pic-1?", ["rondel-pic-1", "rondel-pic-2"]), mk("Is it rondel-pic-12?", ["rondel-pic-1"])]
      .map((st) => { try { normAsk(st); return Object.keys(st.pics || {}).join(); } catch (e) { return "threw " + e.message; } });
    return { out, ms: Date.now() - t0 };
  });
  ok(j(picKeys.out) === j(["", "rondel-pic-1", ""]) && picKeys.ms < 200, "normAsk: picture names matched as text: " + j(picKeys));
  ok((await p.evaluate(() => autoIcon(pillById("p_pic")))) === "frame-simple", "the first step with an icon (its Screenshot)");
  // icon and family as rings.rs pill_icon / pill_family (jev_auto_icon, the same pills): a writing AI step first, else the
  // first step that asks (its icon Jev's; a deciding step still naming another model: that model's family)
  const fam = await p.evaluate(() => {
    const a = (model) => ({ type: "ai", model, input: "{selection}", questions: [{ id: "q1", kind: "yesno", name: "Scam", text: "Scam?" }] });
    return [[a("jev"), { type: "ai", model: "fast", instruction: "x" }], [a("qwen")], [{ type: "notify" }, a("qwen"), a("jev")], [a("jev")]].map((steps) => autoIcon({ steps }) + "/" + pillFamily({ steps }));
  });
  ok(j(fam) === j(["claude/claude", "typesafe/local", "bell/local", "typesafe/jev"]), "icon and family: " + j(fam));
  // Copy as text: every step's pictures go, lanes too, and one note
  const many = await p.evaluate((png) => {
    const a = (id, more) => ({ type: "ai", id, model: "jev", input: "{selection}", questions: [{ id: "q1", kind: "yesno", name: "Pic", text: "Is it rondel-pic-1?" }], pics: { "rondel-pic-1": { format: "png", data: png } }, ...more });
    const t = JSON.parse(pillShareText({ id: "x", label: "Many", input: "none", steps: [a("s1", { yesSteps: [a("s2")] }), a("s3")] }));
    return { note: t.note, pics: JSON.stringify(t).includes("pics"), steps: t.pill.steps.length + t.pill.steps[0].yesSteps.length };
  }, PNG);
  ok(many.note === "Pictures in questions aren’t copied" && !many.pics && many.steps === 3, "Copy as text strips every step's pictures, lanes too: " + j(many));

  // 9. The Jev recipes build Ask AI steps, each as the load's migration makes its old form (the same steps once read)
  const rec = await p.evaluate(() => {
    const OLD = {
      jev_scam: [{ type: "jev", ...JEV_SCAM, yes: "show", no: "show" }],
      jev_facts: [{ type: "jev", ...JEV_FALSE, yes: "show-stop", no: "continue" }, rewrite(firstModelId(), IMPROVE_MSG), ST.paste()],
      jev_own: [{ type: "jev", question: "", sure: 0.8, yes: "show", no: "show" }],
      find_screen: [{ type: "screenshot", id: "s1" }, { type: "find", id: "s2" }, { type: "box", id: "s3", where: "{s2.spot}" }],
    };
    const cp = (x) => JSON.parse(JSON.stringify(x));
    // key order aside (a migrated step gets its id first); only the steps an old form had (Find on screen's Pick one and
    // click are new)
    // and its step ids (a lane's steps get theirs in another order when the outcomes became them: migrateOutcomes)
    const canon = (x) => JSON.stringify(x, (k, v) => (k === "id" && /^s\d+$/.test(v) ? undefined : v && typeof v === "object" && !Array.isArray(v) ? Object.fromEntries(Object.keys(v).sort().map((key) => [key, v[key]])) : v));
    return Object.entries(OLD).map(([id, old]) => {
      const raw = RECIPES.find((r) => r.id === id).build("selection", firstModelId()).steps, a = normSteps(cp(raw));
      return [id, raw.map((s) => s.type).join(), canon(a.slice(0, old.length)) === canon(migrateOutcomes(normSteps(cp(old)))), canon(raw) === canon(a)];
    });
  });
  ok(j(rec.map((r) => r[1])) === j(["ai", "ai,ai,paste", "ai", "screenshot,ai,box,ask,if"]), "the Jev recipes build Ask AI, no Ask Jev or Find on screen: " + j(rec));
  ok(rec.every((r) => r[2] && r[3]), "each equals its old form migrated, and a load changes nothing: " + j(rec));

  // 10. If not found: a find question's open row, the step's (stop the default, carry on); one from before keeps its own
  await open("p_find_old");
  await pickStep(1);
  await p.click(".insp .q-row");
  const nf = async () => ({ l: (await texts(".insp .q-open .q-nf .in-l")).join(), o: (await texts(".insp .q-open .q-nf .seg-b")).join(), on: (await texts(".insp .q-open .q-nf .seg-b.on")).join() });
  ok(j(await nf()) === j({ l: "If not found", o: "Stop,Carry on", on: "Carry on" }) && (await p.getAttribute(".insp .q-open .q-nf .seg", "aria-label")) === "If not found", "a migrated Find on screen keeps carrying on: " + j(await nf()));
  await p.click(".insp .q-open .q-nf .seg-b:has-text('Stop')");
  st = await steps("p_find_old", (x) => !("ifNotFound" in x[1]));
  ok((await nf()).on === "Stop", "Stop, the default: no ifNotFound saved");
  await p.focus(".insp .q-open .q-nf .seg-b.on");
  await p.keyboard.press("ArrowRight");
  st = await steps("p_find_old", (x) => x[1].ifNotFound === "continue");
  ok((await nf()).on === "Carry on", "by keyboard: Carry on saves ifNotFound continue");
  await open("p_one");
  await pickStep(0);
  await p.click(".insp .q-row");
  ok(!(await p.$(".insp .q-open .q-nf")) && !(await p.$(".insp .q-open .q-by")), "a yes or no question has no If not found or Find by");

  // 10b. Find by: Look (Jev, the default, no by) or Text (read on this PC: by text, the wording labelled Text); saved and
  // read back; a step of text finds only sends no screenshot
  await open("p_find_old");
  await pickStep(1);
  await p.click(".insp .q-row");
  const by = async () => ({ l: (await texts(".insp .q-open .q-by .in-l")).join(), o: (await texts(".insp .q-open .q-by .seg-b")).join(), on: (await texts(".insp .q-open .q-by .seg-b.on")).join(),
    w: await p.getAttribute(".insp .q-open .tpl-edit", "aria-label"), next: await p.$eval(".insp .q-open .q-by", (e) => e.nextElementSibling && e.nextElementSibling.matches(".q-nf")) });
  ok(j(await by()) === j({ l: "Find by", o: "Look,Text", on: "Look", w: "Question", next: true }), "Find by: Look by default, before If not found: " + j(await by()));
  await p.click(".insp .q-open .q-by .seg-b:has-text('Text')");
  st = await steps("p_find_old", (x) => x[1].questions[0].by === "text");
  ok((await by()).on === "Text" && (await by()).w === "Text" && await p.evaluate(() => document.activeElement.matches(".q-by .seg-b.on")), "Text: saves by text, the wording is Text, focus stays: " + j(await by()));
  const round = await p.evaluate(() => normSteps(JSON.parse(JSON.stringify(pillById("p_find_old").steps)))[1].questions[0].by);
  ok(round === "text", "by text survives a load: " + round);
  await p.focus(".insp .q-open .q-by .seg-b.on");
  await p.keyboard.press("ArrowLeft");
  st = await steps("p_find_old", (x) => !("by" in x[1].questions[0]));
  ok((await by()).on === "Look" && (await by()).w === "Question", "Look again: by deleted");
  const risk = await p.evaluate(() => {
    const a = (...qs) => ({ type: "ai", model: "jev", input: "{s1.picture}", questions: qs }), f = (by) => ({ id: "q1", kind: "find", name: "X", text: "X", ...(by ? { by } : {}) });
    return [a(f("text")), a(f()), a(f("text"), { id: "q2", kind: "yesno", name: "Y", text: "Y?" }), a(f("text"), { ...f("text"), id: "q2" })].map((s) => window.RondellAgent.riskOf(s));
  });
  ok(j(risk) === j([null, "Sends a screenshot to TypeSafe", "Sends a screenshot to TypeSafe", null]), "riskOf: text finds only send nothing, a mixed step still does: " + j(risk));
  const tried2 = await p.evaluate(() => new Promise((res) => {
    const pill = { id: "x", label: "Find", input: "prompt", steps: [{ type: "screenshot", id: "s1" }, { type: "ai", id: "s2", model: "jev", input: "{s1.picture}", questions: [{ id: "q1", kind: "find", by: "text", name: "Sign in", text: "Sign in" }] }] };
    const h = window.settingsHost;
    window.settingsHost = (m) => { if (m.op === "pillTried" && m.id === "ft") { window.settingsHost = h; res(m.trace.map((t) => t.step + ": " + t.text)); } else h(m); };
    mock.handle({ op: "pillTry", id: "ft", pill, prompt: "", sample: "" });
  }));
  ok(tried2.includes("ai: Found · Confidence 85%"), "Try it: a text find is Found too: " + j(tried2));
  if (process.argv[2]) {
    await p.click(".insp .q-open .q-by .seg-b:has-text('Text')");
    await steps("p_find_old", (x) => x[1].questions[0].by === "text");
    await p.mouse.move(0, 0);
    const clip = await p.evaluate(() => {
      const insp = document.querySelector(".insp"), r = insp.getBoundingClientRect(), kids = [...insp.children].filter((e) => !e.hidden && e.getClientRects().length);
      return { x: r.left, y: r.top, width: r.width, height: Math.min(kids[kids.length - 1].getBoundingClientRect().bottom + 20, innerHeight) - r.top };
    });
    const png = await p.screenshot({ clip });
    const sheet = await browser.newPage({ viewport: { width: Math.ceil(clip.width) + 40, height: 400 } });
    await sheet.setContent(`<style>body{margin:0;padding:20px;background:#141312;font:600 15px Segoe UI,sans-serif;color:#c2c0b6}figure{margin:0}figcaption{padding:0 0 8px}
      img{display:block;border:1px solid #333}</style><figure><figcaption>Ask AI, Find by Text</figcaption><img src="data:image/png;base64,${png.toString("base64")}"></figure>`);
    await sheet.screenshot({ path: path.join(process.argv[2], "find-text.png"), fullPage: true });
    await sheet.close();
  }

  // 11. Looks at two things at once: "What I type + Selected text", one row of its picker beside each alone; a new Ask AI in a
  // pill that takes what you type looks at both; the card and Gives don't change
  await open("p_two");
  await pickStep(0);
  const look = ".insp .in-row:has(.in-l:text-is('Looks at')) .in-ref";
  const gives = () => texts(".insp .df-gives .gv-row .gv-l");
  const g0 = await gives(), card0 = await texts(".ed-steps .step-sum");
  ok((await p.textContent(`${look} .nm`)) === "What I type + Selected text", "Looks at: both, as one chip");
  await p.click(look);
  ok(j(await texts(".popup .opt")) === j(["Selected text", "What I type", "Clipboard", "What I type + Selected text", "Type my own"])
    && (await texts(".popup .opt[aria-selected=true]")).join() === "What I type + Selected text", "its picker: each alone, both (picked), Type my own: " + j(await texts(".popup .opt")));
  await p.locator(".popup .opt").filter({ hasText: /^\s*Selected text\s*$/ }).click();
  st = await steps("p_two", (x) => x[0].input === "{selection}");
  ok((await p.textContent(`${look} .nm`)) === "Selected text", "one alone: saved as one template");
  await p.click(look);
  await p.click(".popup .opt:has-text('What I type + Selected text')");
  st = await steps("p_two", (x) => Array.isArray(x[0].input));
  ok(j(st[0].input) === j(["{prompt}", "{selection}"]) && j(await gives()) === j(g0) && j(await texts(".ed-steps .step-sum")) === j(card0), "both again: saved as a list; Gives and the card as before");
  await open("p_typed");
  await p.click(".ed-steps .add-step");
  await p.locator(".insp .step-pick .scard[data-k='ai-yesno'] .sc-main").last().click();
  st = await steps("p_typed", (x) => x.length === 2);
  ok(j(st[1].input) === j(["{prompt}", "{selection}"]), "a new Check in a pill that takes what you type looks at that and the selected text: " + j(st[1]));

  // 12. quick is Jev's: a switch to a writing model drops it
  await open("p_quick");
  await pickStep(0);
  await p.click(".insp .step-body .field:has(> label:text-is('Model')) .dd");
  await p.click(".popup .opt:has-text('Haiku')");
  st = await steps("p_quick", (x) => x[0].model !== "jev");
  ok(!("quick" in st[0]) && !("questions" in st[0]), "a writing model: no quick, no questions: " + j(st[0]));

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  console.log(`ask-ai: ${n} checks passed`);
  await browser.close();
})().catch((e) => { console.error(e); process.exit(1); });
