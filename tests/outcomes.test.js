// Lanes' outcomes become steps (settings version 2 → 3): the page's migrateOutcomes (state.js) judges every case of
// tests/fixtures/outcomes.json, the shared check with store.rs migrate_outcomes; a version 2 file's pills load migrated
// and save as version 5 (today's); a version 3 file is never migrated again. On the mock host.
// node tests/outcomes.test.js
const path = require("path");
const fs = require("fs");
const { isDeepStrictEqual } = require("util");
const root = path.join(__dirname, "..");
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const CASES = JSON.parse(fs.readFileSync(path.join(root, "tests", "fixtures", "outcomes.json"), "utf8")).cases;
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { poll, flushSave } = require("./lib/wait");

// a list of steps without the ids the load gives them
const noIds = (l) => (l || []).map(({ id, yesSteps, noSteps, ...s }) => ({ ...s, ...(yesSteps ? { yesSteps: noIds(yesSteps) } : {}), ...(noSteps ? { noSteps: noIds(noSteps) } : {}) }));
const withCases = (version) => {
  const s = clone(DEFAULTS);
  s.version = version;
  s.models.push({ id: "haiku", name: "Haiku", provider: "anthropic", model: "claude-haiku-5-5" });
  s.rings.find((r) => r.id === "text").pills.push(...CASES.map((c, i) => ({ id: "p_case" + i, label: "Case " + i, slot: "", input: "none", hint: "", icon: "auto", steps: clone(c.in) })));
  return s;
};

(async () => {
  ok(CASES.length >= 10, "the shared outcome cases are there");
  ok(DEFAULTS.version === 5, "the defaults are version 5");
  const browser = await launch(chromium);
  const errors = [];
  const p = await browser.newPage({ viewport: { width: 1200, height: 800 } });
  p.on("pageerror", (e) => errors.push(e.message));
  const saves = [];
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] save")) { const v = await m.args()[1].jsonValue().catch(() => undefined); if (v !== undefined) saves.push(v); } });
  await p.addInitScript((o) => { window.rondellMock = o; }, { settings: withCases(2), defaults: clone(DEFAULTS) });
  await p.goto("file://" + path.join(root, "settings", "index.html") + "#still=1&page=rings&ring=text");
  await p.waitForSelector(".nav-rings, .pill-panel");

  // every case through the page's own migrateOutcomes
  for (const c of CASES) {
    const got = await p.evaluate((l) => migrateOutcomes(l), clone(c.in));
    ok(isDeepStrictEqual(got, c.out), `${c.name}: the page made ${JSON.stringify(got)}`);
  }
  // a version 2 file: its pills load migrated (lanes' new steps get ids), and the page saves it as version 5
  const loaded = await p.evaluate(() => S.settings);
  ok(loaded.version === 5, "loaded as version 5");
  CASES.forEach((c, i) => {
    const pl = loaded.rings.flatMap((r) => r.pills).find((x) => x.id === "p_case" + i);
    const has = (l, t) => (l || []).some((s) => s.type === t || has(s.yesSteps, t) || has(s.noSteps, t));
    const flat = (l) => (l || []).flatMap((s) => [s, ...flat(s.yesSteps), ...flat(s.noSteps)]);
    ok(!flat(pl.steps).some((s) => ["yes", "no", "yesText", "noText"].some((k) => k in s)), `${c.name}: no outcome fields after the load`);
    ok(has(pl.steps, "stop") === JSON.stringify(c.out).includes('"stop"') && has(pl.steps, "notify") === JSON.stringify(c.out).includes('"notify"'), `${c.name}: its Stop and Show a message steps loaded`);
    const ids = JSON.stringify(pl.steps).match(/"id":"s\d+"/g) || [];
    ok(new Set(ids).size === ids.length, `${c.name}: every step has its own id`);
  });
  ok(isDeepStrictEqual(noIds(loaded.rings.flatMap((r) => r.pills).find((x) => x.id === "p_case3").steps), CASES[3].out), "a plain If's pill loads exactly as the case says");
  const save = await poll(async () => { await flushSave(p); return saves.at(-1); }, { what: "the migration's save" });
  ok(save.version === 5 && !JSON.stringify(save.rings).includes('"show-stop"'), "the migration reaches the file as version 5");

  // a version 3 file is never migrated again: an If without a stop stays so, even with old fields written by hand
  const again = await p.evaluate((s) => normalize(s), withCases(3));
  CASES.forEach((c, i) => {
    const pl = again.rings.flatMap((r) => r.pills).find((x) => x.id === "p_case" + i);
    ok(!JSON.stringify(pl.steps).includes('"stop"') || JSON.stringify(c.in).includes('"stop"'), `${c.name}: version 3 isn't migrated`);
  });

  // importing a version 2 file migrates only what the file brings: without rings the pills here (version 5) stay as they are
  const stepsNow = () => p.evaluate(() => JSON.stringify(S.settings.rings.flatMap((r) => r.pills).map((x) => x.steps)));
  const importFile = async (settings) => {
    await p.evaluate((settings) => onImported({ ok: true, name: "old.json", settings }), settings);
    await p.click(".modal .btn:has-text('Import')");
    await p.waitForSelector(".modal", { state: "detached" });
  };
  const before = await stepsNow();
  await importFile({ version: 2, hotkeys: ["^F9"] });
  ok(await p.evaluate(() => S.settings.version === 5 && S.settings.hotkeys[0] === "^F9"), "the v2 file without rings imported");
  ok(await stepsNow() === before, "importing a version 2 file without rings leaves the pills here untouched");
  await importFile({ version: 2, rings: [{ id: "old", name: "Old", pills: [{ id: "p_old", label: "Old", steps: [{ type: "if", test: "empty", yes: "show" }] }] }], rules: [] });
  const oldPill = await p.evaluate(() => S.settings.rings.flatMap((r) => r.pills).find((x) => x.id === "p_old").steps);
  ok(oldPill[0].yesSteps[0].type === "notify" && oldPill[0].yesSteps[0].text === "Yes" && oldPill[0].noSteps.length === 1 && oldPill[0].noSteps[0].type === "stop"
    && !("yes" in oldPill[0]), "a version 2 file's rings migrate: " + JSON.stringify(oldPill));

  // Try it (the mock, as the engine): an If's yes lane ending in a Stop ends the whole pill; the no lane goes on after it
  const tried = (sample) => p.evaluate((sample) => new Promise((res) => {
    const pill = { id: "x", label: "Stop", input: "none", steps: giveIds([{ type: "if", source: "selection", test: "empty",
      yesSteps: [{ type: "notify", text: "Empty" }, { type: "stop" }], noSteps: [{ type: "copy", text: "{selection}" }] }, { type: "notify", text: "After" }]) };
    const h = window.settingsHost;
    window.settingsHost = (m) => { if (m.op === "pillTried" && m.id === "st") { window.settingsHost = h; res(m.trace.map((t) => `${t.step}: ${t.text} ${t.ok}`)); } else h(m); };
    mock.handle({ op: "pillTry", id: "st", pill, sample });
  }), sample);
  let T = await tried("");
  ok(T.length === 3 && /^if: Yes, .*, so the yes actions ran true$/.test(T[0]) && T[1].startsWith("notify: Would show:Empty") && T[2] === "stop: Stopped the pill true", "a Stop in the yes lane: Stopped the pill, nothing after it runs: " + T.join(" | "));
  T = await tried("some text");
  ok(T.length === 3 && /^if: No, .*, so the no actions ran true$/.test(T[0]) && T[1].startsWith("copy: ") && T[2].startsWith("notify: Would show:After"), "the no lane has no Stop: the pill goes on: " + T.join(" | "));

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`outcomes: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
