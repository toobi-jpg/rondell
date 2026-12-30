// The Settings page against a fake Rondell host (window.ipc) and its mock host: an unreadable settings
// file, partial imports, rule order, key removal, copies, keyboard moves and focus, undo:
// node tests/settings-host.test.js [screenshot dir]
const fs = require("fs");
const path = require("path");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, settled, pause, flushSave } = require("./lib/wait");
const { launch } = require("./lib/browser");
const { withPresets } = require("./lib/presets");
const shots = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const page = "file://" + path.join(root, "settings", "index.html") + "#still=1";
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8").replace(/^\uFEFF/, ""));
const JS = require("./lib/settings-source")();
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const clone = (o) => JSON.parse(JSON.stringify(o));

// The mock host's copy of the defaults is the defaults file, and the recipes reuse its guarded rewrite
const fb = /const FALLBACK_DEFAULTS = (\{[\s\S]*?\n\});/.exec(JS);
ok(fb && JSON.stringify(JSON.parse(fb[1])) === JSON.stringify(DEFAULTS), "FALLBACK_DEFAULTS matches Rondell.defaults.json");
const improve = DEFAULTS.rings.find((r) => r.id === "ai").pills.find((p) => p.id === "sel_improve").steps[0];
ok(JS.includes("const REWRITE_SYSTEM = " + JSON.stringify(improve.instruction).replace(/^"|"$/g, "'")), "the rewrite recipes use the defaults' guarded instruction");

(async () => {
  fs.mkdirSync(shots, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  /* host: the fake host's first "loaded" reply (null = the mock host); mock: window.rondellMock for the mock host;
     clock: the page's clock installed (time flows as usual until a check steps it) */
  async function open({ host = null, mock = null, hash = "", imported = null, clock = false } = {}) {
    const p = await browser.newPage({ viewport: { width: 1200, height: 900 } });
    if (clock) await p.clock.install();
    p.on("pageerror", (e) => errors.push(e.message));
    p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
    await p.addInitScript(([host, mock, imported]) => {
      window.__posts = []; window.__saves = [];
      if (mock) window.rondellMock = mock;
      if (!host) { const log = console.log; console.log = (...a) => { if (a[0] === "[mock host] save") window.__saves.push(JSON.parse(JSON.stringify(a[1]))); log(...a); }; return; }
      window.__host = host;
      window.ipc = { postMessage: (t) => {
        const m = JSON.parse(t);
        window.__posts.push(m);
        const reply = (r) => setTimeout(() => window.settingsHost(r), 10);
        if (m.op === "load") reply(Object.assign({ op: "loaded", defaults: null, env: [], monitors: [], icons: {} }, window.__host));
        if (m.op === "save") { window.__saves.push(m.settings); reply(window.__saveError ? { op: "saved", ok: false, error: window.__saveError } : { op: "saved", ok: true }); }
        if (m.op === "import") reply({ op: "imported", ok: true, name: "part.json", settings: imported });
      } };
    }, [host, mock, imported]);
    await p.goto(page + hash);
    await p.waitForSelector("#view > .page, .state-box h2", { timeout: 5000 });
    return p;
  }
  const saves = (p) => p.evaluate(() => window.__saves);
  // the edit's save at once (the page's 400 ms debounce skipped, a ring's or pill's held edit kept), then the last save
  // that passes test
  const lastSave = (p, test = () => true) =>
    poll(async () => { await flushSave(p); return (await saves(p)).filter(test).at(-1); }, { what: "a save that passes " + String(test).slice(0, 120) });
  const active = (p) => p.evaluate(() => { const a = document.activeElement; return a === document.body ? "body" : a.className + "|" + a.textContent.trim(); });

  // 1. An unreadable settings file: an error, no defaults, nothing saved over it
  let p = await open({ host: { settings: null, error: "C:\\Users\\me\\Rondell.settings.json: expected value at line 3 column 5" } });
  ok(await p.isVisible(".state-box h2:has-text(\"Couldn't load your settings\")") && (await p.textContent(".state-box .load-err")).includes("line 3 column 5"), "an unreadable file shows the error");
  ok(!(await p.isVisible(".nav-rings")), "and no rings to edit");
  ok(!(await p.$(".nav-reset")) && !(await p.isVisible(".modal")), "no Reset without settings (it lives in Settings)");
  await settled(p);
  await flushSave(p);   // a save the page has pending (400 ms debounce) goes out now
  ok((await saves(p)).length === 0, "nothing is saved over the file");
  await p.screenshot({ path: path.join(shots, "settings-load-error.png") });
  await p.evaluate((d) => { window.__host = { settings: d }; }, clone(DEFAULTS));
  await p.click(".state-box button:has-text('Try again')");
  await p.waitForSelector(".nav-rings");
  ok(true, "Try again loads the fixed file");
  await p.close();
  p = await open({ hash: "&mock=loaderror" });
  ok(await p.isVisible(".state-box .load-err"), "the mock host can show it too");
  await p.close();

  // 2. A partial import keeps what the file leaves out: models, keys, rings
  const mine = withPresets(clone(DEFAULTS));   // (models of its own, so keeping them shows)
  mine.providers.anthropic = { keySource: "paste", env: "", key: "DPAPI-BLOB" };
  mine.providers.google = { keySource: "env", env: "GEMINI_API_KEY", key: "" };
  mine.onboarded = true;
  mine.models.push({ id: "gone", name: "Gone", provider: "nowhere", model: "x/y", effort: "" });   // (no provider the app calls)
  p = await open({ host: { settings: mine, defaults: clone(DEFAULTS) }, hash: "&page=settings&section=backup", imported: { hotkeys: ["^F9"], providers: { openai: { keySource: "env", env: "OPENAI_API_KEY" } }, onboarded: false } });
  await p.click(".sys-card button:has-text('Import…')");
  const txt = await p.textContent(".modal p");
  ok(txt.includes("It replaces your services and Global shortcuts") && txt.includes("The rest stays"), "the dialog says what the file replaces: " + txt);
  await p.click(".modal .btn:has-text('Import')");
  let s = await lastSave(p, (x) => x.hotkeys[0] === "^F9");
  ok(s && s.models.length === 2 && s.rings.length === mine.rings.length && s.rules.length === mine.rules.length && s.rings.length > 0 && s.rules.length > 0, "models, rings and rules stay");
  ok(!s.models.some((m) => m.id === "gone"), "a model of a provider the app doesn't know goes, and never to another provider");
  ok(s.providers.anthropic.keySource === "paste" && s.providers.anthropic.key === "DPAPI-BLOB" && s.providers.google.keySource === "env" && s.providers.google.env === "GEMINI_API_KEY", "services the file leaves out stay, keys too");
  ok(s.providers.openai.keySource === "env" && s.providers.openai.env === "OPENAI_API_KEY", "the file's services are taken");
  ok(s.onboarded === true, "an import keeps this PC's welcome window done");
  // Reset to defaults (whose onboarded is false) doesn't bring the welcome window back
  const before = (await saves(p)).length;
  await p.click(".nav-reset");
  await p.click(".modal .btn:has-text('Reset everything')");
  s = await poll(async () => { await flushSave(p); return (await saves(p)).slice(before).find((x) => x.hotkeys[0] === "^Space"); }, { what: "the reset's save" });
  ok(s && s.onboarded === true, "a reset keeps it done too");
  // onboarded as store.rs reads it: missing (a file from before it) = true, else truthy; read before the defaults fill it
  const ob = await p.evaluate(() => [undefined, null, 0, "", "0", false, true, 1, "yes"].map((v) => normalize(v === undefined ? { rings: [], rules: [] } : { rings: [], rules: [], onboarded: v }).onboarded));
  ok(ob.join() === "true,false,false,false,false,false,true,true,true", "the page reads onboarded as store.rs: " + ob.join());
  await p.close();

  // 3, 4. Rules keep their order (a ring's rules between another's), unknown kinds stay; Check later moves a block
  const S2 = { version: 2, providers: {}, models: [], rings: [{ id: "B", name: "Bee", tap: "ring", pills: [] }, { id: "A", name: "Ay", tap: "ring", pills: [] }],
    rules: [{ id: "r1", when: "regex", pattern: "^x", ring: "A" }, { id: "r2", when: "contains", values: ["yt"], ring: "B" }, { id: "r3", when: "text", ring: "A" },
      { id: "r4", when: "Contains", values: ["foo"], ring: "B" }] };
  p = await open({ host: { settings: S2 } });
  ok((await p.$$eval(".nav-rings .nav-ring", (e) => e.map((x) => x.textContent))).join() === "Ay,Bee", "tabs sort by first rule");
  ok((await p.$$eval(".when-s > *", (e) => e.map((x) => x.className + ":" + x.textContent))).join("|") === "when-t:Opens when fits ^x, or any text|keychip when-k:Ctrl+Space|keychip gch when-k:|keychip when-more:",
    "the sentence says the ring's own rules in file order, the keys closing it: " + (await p.textContent(".when-s")));
  await p.click(".when-edit");
  ok(await p.isVisible(".when-pane .when-other:has(.nm:text-is('Bee')):has(.r:text-is('selected text contains yt'))"), "another ring's rule checked in between is shown in place");
  ok((await p.$$eval(".when-rules > *", (e) => e.map((x) => x.dataset.rule || x.className))).join() === "r1,lrow when-other,r3", "in file order: Ay's rule, Bee's, Ay's");
  await p.screenshot({ path: path.join(shots, "settings-rules-mixed.png") });
  await p.click(".when-other");
  ok((await p.textContent(".nav-rings .nav-ring.on")) === "Bee" && (await active(p)).includes("Bee"), "it opens that ring, focus on its tab");
  ok((await p.$eval(".when .help.warn", (m) => m.title || m.dataset.tip)).includes("never matches"), "the sentence warns that a rule never matches");
  await p.click(".when-edit");
  ok((await p.textContent(".when-pane .when-rule[data-rule='r4'] .when-kind")).includes("Unknown condition") && (await p.$eval(".when-pane .when-rule[data-rule='r4'] .when-what .help.warn", (m) => !m.hidden && m.previousElementSibling.matches(".when-kind") && (m.title || m.dataset.tip).includes("never matches"))), "an unknown kind stays, and its mark after it says it never matches");
  await p.click(".nav-rings .nav-ring:has-text('Ay')");
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.fill(".lk-ring input.input", "Ay2");
  await p.press(".lk-ring input.input", "Enter");
  s = await lastSave(p);
  ok(s.rules.map((r) => r.id).join() === "r1,r2,r3,r4", "an edit saves the rules in file order: " + s.rules.map((r) => r.id).join());
  ok(s.rules[3].when === "Contains" && s.rules[3].values[0] === "foo", "the unknown rule is saved as it was");
  await p.click(".when-edit");
  await p.click(".when-pane .row:has(> .lab:text-is('Order')) button:has-text('Later')");
  s = await lastSave(p, (x) => x.rules[0].id === "r2");
  ok(s && s.rules.map((r) => r.id).join() === "r2,r4,r1,r3", "Check later moves the ring's rules as a block");
  ok((await p.$$eval(".nav-rings .nav-ring", (e) => e.map((x) => x.textContent))).join() === "Bee,Ay2", "and the tabs follow");
  await p.close();

  // 6. Copies of a pill or ring don't take its hotkey
  const S3 = { version: 2, providers: {}, models: [], rings: [{ id: "A", name: "A", tap: "ring", pills: [{ id: "x", label: "X", slot: "left", hotkey: "^!x", steps: [{ type: "notify", text: "hi" }] }] }],
    rules: [{ id: "r", when: "text", ring: "A" }] };
  p = await open({ host: { settings: S3 } });
  await p.click(".rpill:has-text('X')");
  await p.click(".pill-panel .ed-acts button:has-text('Duplicate')");
  ok((await p.inputValue("#pillName")) === "X copy", "Duplicate opens the copy");
  await p.click(".ed-back");
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.click(".lk-ring button:has-text('Duplicate')");
  s = await lastSave(p, (x) => x.rings.length === 2);
  const hks = (r) => r.pills.map((x) => x.hotkey || "").join();
  ok(hks(s.rings.find((r) => r.id === "A")) === "^!x," && hks(s.rings.find((r) => r.id !== "A")) === ",", "only the original keeps its hotkey");

  // 7. Shift alone isn't enough for a pill hotkey
  await p.click(".nav-rings .nav-ring:has-text('A')");
  await p.click(".rpill:has-text('X copy')");
  await p.click(".pp-hk button[aria-label='Add a key']");
  await p.keyboard.press("Shift+KeyA");
  ok((await p.textContent(".pp-hk .keychip.rec .live")) === "Add Ctrl, Alt or Win", "Shift + A is refused");
  await p.keyboard.press("Shift+F5");
  s = await lastSave(p, (x) => x.rings[0].pills.some((q) => q.hotkey === "+F5"));
  ok(!!s, "Shift + F5 is fine");

  // 18. Escape closes the pill, focus back on it
  await p.focus("#pillName");
  await p.keyboard.press("Escape");
  ok(!(await p.isVisible("#pillName")) && (await active(p)).includes("X copy"), "Escape closes the pill panel");
  await p.close();

  // 5. Remove a pasted key: removeKey goes to the host; another key source drops the key
  const S5 = clone(DEFAULTS);
  S5.providers.anthropic = { keySource: "paste", env: "", key: "DPAPI-BLOB" };
  S5.providers.typesafe = { keySource: "paste", env: "", key: "DPAPI-2" };
  p = await open({ host: { settings: S5 }, hash: "&page=models" });
  await p.click(".prow:has-text('Anthropic')");
  await p.click("#modInsp .key-remove");
  s = await lastSave(p);
  let sent = (await p.evaluate(() => window.__posts)).filter((m) => m.op === "save").at(-1).settings.providers.anthropic;
  ok(sent.removeKey === true && sent.key === "", "Remove sends removeKey");
  ok((await p.textContent(".prow:has-text('Anthropic') .prow-st")).includes("No key") && (await active(p)).startsWith("input"), "the key is gone, focus in the key field");
  await p.click(".prow:has-text('TypeSafe')");
  await p.focus("#modInsp .seg-b.on");
  await p.keyboard.press("ArrowLeft");
  ok((await active(p)).includes("Variable"), "arrow keys keep focus on the key source after the repaint");
  s = await lastSave(p, (x) => x.providers.typesafe.keySource === "env");
  ok(s.providers.typesafe.key === "", "a key that isn't pasted isn't kept");
  // 14. Effort for every provider
  await p.click(".prow:has-text('Google')");
  await p.click(".models-sec > .btn:has-text('Add model')");
  ok((await p.getAttribute(".mode-card:has-text('Google Gemini')", "aria-checked")) === "true", "Google's Add model opens the dialog set to Google");
  ok(await p.isVisible(".modal .field-label:has-text('Effort')") && !(await p.isVisible(".modal .switch-row:has-text('Automatic fallback')")), "Gemini has an effort, no fallback");
  await p.fill(".modal #" + (await p.$eval(".modal input.input", (e) => e.id)), "gemini-3-flash");
  await p.click(".modal .seg-b:has-text('High')");
  await p.click(".modal .btn.primary");
  s = await lastSave(p, (x) => x.models.some((m) => m.provider === "google"));
  ok(s.models.find((m) => m.provider === "google").effort === "high" && (await p.isVisible("#modInsp .prov-models .lrow:has-text('Gemini Flash')")), "it is saved and shown in Google's pane");
  await p.close();

  // 20. The mock host keeps Rondell's key rules
  p = await open({ hash: "&page=models" });
  // its load reply carries the resolved appearance, as settings.rs's does (Windows' here: the browser's colour scheme)
  const mode = await p.evaluate(() => new Promise((r) => { const bh = window.settingsHost; window.settingsHost = (m) => { if (m.op !== "loaded") return bh(m); window.settingsHost = bh; r(m.mode); }; mock.handle({ op: "load" }); }));
  ok(mode === "light" || mode === "dark", "the mock's loaded carries mode: " + mode);
  // the mock answers modelMakes as engine::generate::models_reply does (N13; tests/generate-editor.test.js its fixture)
  const makes = await p.evaluate(() => new Promise((r) => { const bh = window.settingsHost; window.settingsHost = (m) => { if (m.op !== "modelMakes") return bh(m); window.settingsHost = bh; r(m); };
    mock.handle({ op: "modelMakes", id: 7, models: [{ id: "a", provider: "openai", model: "gpt-image-2.5-sunburst" }, { id: "b", provider: "anthropic", model: "claude-sonnet-5.5" }, { id: "c", provider: "openai", model: "sora-2" }] }); }));
  ok(makes.id === 7 && makes.makes.a.outs.join() === "picture" && makes.makes.a.takes === true && !makes.makes.b.outs.length && makes.makes.c.problem === "OpenAI removed Sora from its API", "the mock's modelMakes: " + JSON.stringify(makes));
  await p.click(".prow:has-text('Anthropic')");
  await p.click("#modInsp .seg-b:has-text('Paste')");
  await p.fill("#modInsp input[type=password]", "sk-ant-SECRET");
  s = await lastSave(p, (x) => (x.providers.anthropic.key || "").startsWith("mock-encrypted:"));
  ok(s && !JSON.stringify(s).includes("SECRET"), "the mock encrypts a pasted key, never stores it plain");
  await p.click("#nav .nav-b:has-text('Settings')");
  await p.click("#nav >> text=Models");
  await p.click(".prow:has-text('Anthropic')");
  ok(await p.waitForSelector("#modInsp .key-remove", { timeout: 3000 }).then(() => true, () => false), "the saved key comes back from the save reply");   // (waits: under load the inspector paints after the click)
  await p.click("#modInsp .key-remove");
  s = await lastSave(p, (x) => x.providers.anthropic.key === "");
  ok(!!s, "Remove empties it in the mock too");
  await p.close();

  // 8, 10. A new ring goes before the catch-alls; focus survives the repaints
  p = await open({ clock: true });
  await p.click("button[aria-label='New ring']");
  await p.fill(".modal input", "Code");
  await p.click(".modal .btn.primary");
  ok((await p.$$eval(".nav-rings .nav-ring", (e) => e.map((x) => x.textContent))).join("|") === "File selected|Code|Text selected|AI|Nothing selected|Programs", "a new ring is checked before Text selected: " + (await p.$$eval(".nav-rings .nav-ring", (e) => e.map((x) => x.textContent))).join("|"));
  await p.focus(".nav-rings .nav-ring.on");
  await p.keyboard.press("ArrowDown");
  ok((await active(p)).includes("Text"), "arrow keys move along the nav");
  await p.click(".when-edit");
  ok((await active(p)).includes("when-kind"), "opening the trigger's pane puts focus on its first condition");
  await p.keyboard.press("Enter");
  await p.keyboard.press("End");
  await p.keyboard.press("Enter");
  ok((await active(p)).includes("Jev says yes to"), "picking a condition by keyboard keeps focus on it");
  await p.focus(".tap-p");
  await p.keyboard.press("Enter");
  await p.keyboard.press("Enter");   // the first item, Open the ring (this ring has no pill to pick; the last item opens the shelf)
  ok((await active(p)).split("|")[0].split(" ").includes("tap-p"), "the quick-tap menu gives focus back");
  await p.keyboard.press("Escape");
  ok(!(await p.$(".when-pane")) && (await p.isVisible(".pane-tabs")), "Escape outside a field closes the trigger's pane: the tabs are back");

  // 11. Moving a step into and out of a lane, and a pill to a spot, by keyboard
  // Paste and Blank are the shared default button (.btn, --s3 fill), not a bare ghost one
  ok((await p.$$eval(".sh-foot button", (b) => b.map((x) => x.className + "|" + getComputedStyle(x).backgroundColor))).join() === "btn|rgba(255, 255, 255, 0.08),btn|rgba(255, 255, 255, 0.08)",
    "Paste and Blank are filled .btn buttons: " + (await p.$$eval(".sh-foot button", (b) => b.map((x) => x.className + "|" + getComputedStyle(x).backgroundColor))));
  await p.click(".sh-foot button:has-text('Blank')");
  await p.click(".pill-panel .add-step");
  await p.click(".step-pick .sc-main:has-text('If…')");
  await p.click(".pill-panel .add-step");
  await p.click(".step-pick .sc-main:has-text('Show a message')");
  await p.focus(".ed-steps > .steps > .step:nth-child(2) .grip");
  await p.keyboard.press("Enter");
  await p.click(".popup .opt:has-text('Into action 1 · If yes')");
  ok((await p.$$(".pill-panel .lane[data-side='yes'] .step")).length === 1 && (await active(p)).startsWith("icon-btn sm grip"), "the step moves into the If's yes lane, focus on its grip");
  await p.keyboard.press("Enter");
  ok((await p.$$eval(".popup .opt", (e) => e.map((x) => x.textContent))).join("|").includes("Out of If yes|To If no"), "a lane step can go out or to the other lane");
  await p.screenshot({ path: path.join(shots, "settings-move-step.png") });
  await p.click(".popup .opt:has-text('To If no')");
  ok((await p.$$(".pill-panel .lane[data-side='no'] .step")).length === 1, "to the other lane");
  await p.keyboard.press("Enter");
  await p.click(".popup .opt:has-text('Out of If no')");
  ok((await p.$$(".pill-panel .lane .step")).length === 0 && (await p.$$(".ed-steps > .steps > .step")).length === 2, "and out again");
  // No "Where in the ring" in the editor (the Rings page places pills): the pill's pane makes it tap-only or puts it back
  ok(!(await p.$(".wspot")) && !(await p.$("text=Ask me to type first")), "the editor has no spot picker and no type-first switch");
  await p.click(".ed-pill");
  // (only a pill a shortcut or the quick tap still reaches can leave the ring)
  ok(!(await p.isVisible(".pill-panel .ed-acts button:has-text('Take out of the ring')")), "no Take out of the ring for a pill with no shortcut");
  await p.evaluate(() => { pillById(S.pillId).hotkey = "^!F9"; renderPage(); });
  await p.click(".pill-panel .ed-acts button:has-text('Take out of the ring')");
  ok(!!(await lastSave(p, (x) => x.rings.some((r) => r.pills.some((q) => q.label === "New pill" && q.slot === "")))), "the pill's pane → Take out of the ring");

  // 16. What an If still lacks: its words; it has no outcome or message to fill in
  const ifCard = ".ed-steps > .steps > .step:nth-child(1)";
  if ((await p.getAttribute(ifCard, "data-open")) !== "true") await p.click(`${ifCard} .step-main`);
  ok((await p.getAttribute(`${ifCard} > .step-head .step-sum .step-warn`, "aria-label")) === "No words", "the first thing missing comes first: its words: " + (await p.textContent(`${ifCard} > .step-head .step-sum`)));
  await p.fill(".insp .ci-in", "http");
  await p.keyboard.press("Enter");
  ok(!(await p.$(`${ifCard} > .step-head .step-sum .step-warn`)) && (await p.$$(".insp .step-body .dd")).length === 2, "with words nothing is missing; If and Test are its only dropdowns: " + await p.textContent(`${ifCard} > .step-head .step-sum`));

  // 12. Removing a step with branches can be undone; the toast stays while hovered
  await p.focus(".ed-steps > .steps > .step:nth-child(2) .grip");
  await p.keyboard.press("Enter");
  await p.click(".popup .opt:has-text('Into action 1 · If yes')");
  await p.click(".ed-steps > .steps > .step:nth-child(1) > .step-head button[aria-label^='Remove action']");
  ok((await p.$$(".pill-panel .step")).length === 0 && await p.isVisible(".toast:has-text('Removed If and 1 action')"), "the step goes, with an Undo");
  await p.hover(".toast:has-text('Removed If and')");
  await p.clock.runFor(7600);   // past the toast's 7 s on the page's clock
  ok(await p.isVisible(".toast:has-text('Removed If and')"), "the toast stays while hovered");
  await p.click(".toast button:has-text('Undo')");
  ok((await p.$$(".pill-panel .step")).length === 2 && (await p.$$(".pill-panel .lane .step")).length === 1, "Undo puts it back with its branch");

  // 13. Wait is 0 to 60 seconds
  await p.click(".pill-panel .add-step");
  await p.click(".step-pick .sc-main:has-text('Wait')");
  await p.fill(".insp input[type=number]", "900");
  ok((await p.textContent(".ed-steps > .steps > .step:last-child .step-sum")) === "Wait · 60 s", "Wait is clamped to 60 seconds");

  // 17. Press keys records Esc; Cancel stops recording
  await p.click(".pill-panel .add-step");
  await p.click(".step-pick .sc-main:has-text('Press keys')");
  await p.click(".insp button:has-text('Record keys')");
  await p.keyboard.press("Escape");
  ok((await p.textContent(".insp .keychip")).includes("Esc") && await p.isVisible(".pill-panel.editor"), "Esc is recorded, the panel stays");
  await p.click(".insp .keys > button:not(.help) >> nth=-1");
  await p.click(".pill-panel .rec-cancel");
  ok(!(await p.isVisible(".keychip.rec")) && (await p.$$(".insp .keychip")).length === 1, "Cancel stops recording");
  s = await lastSave(p, (x) => x.rings.some((r) => r.pills.some((q) => q.steps.some((t) => t.type === "keys" && t.keys === "{Esc}"))));
  ok(!!s, "saved as {Esc}");

  // 19. Rewrite recipes wrap the text as content
  await p.click(".ed-back");
  await p.click(".scard[data-k='translate'] .sc-main");
  await p.click(".toast:last-child .btn:has-text('Edit')");
  s = await lastSave(p, (x) => x.rings.some((r) => r.pills.some((q) => q.label === "To English")));
  const tr = s.rings.flatMap((r) => r.pills).find((q) => q.label === "To English").steps[0];
  ok(tr.instruction === improve.instruction && tr.message.endsWith("\n\n<text>\n{selection}\n</text>"), "Translate sends the selection inside <text> tags");

  await p.close();

  // 22. A file that leaves whole sections out gets them from the defaults, as the app does: no empty models or hotkeys
  // (a pin click on a fresh install writes a file with the panel section only), and no "no key" providers
  const posted = (p, op) => p.evaluate((op) => window.__posts.filter((m) => m.op === op), op);
  p = await open({ host: { settings: { version: 2, panel: { pinned: false } }, defaults: clone(DEFAULTS) }, hash: "&page=settings&section=system" });
  await p.click(".lrow:has-text('Start with Windows') button.switch");
  s = await lastSave(p);
  ok(s.models.length === DEFAULTS.models.length && s.hotkeys.join() === DEFAULTS.hotkeys.join() && s.rings.length === DEFAULTS.rings.length, "missing models, hotkeys and rings come from the defaults: " + s.models.length + " models, " + s.hotkeys.join());
  ok(s.providers.anthropic.keySource === "env" && s.providers.anthropic.env === "ANTHROPIC_API_KEY" && s.panel.pinned === false, "and the providers' key source; what the file has stays");
  await p.close();
  p = await open({ host: { settings: Object.assign(clone(DEFAULTS), { models: [], hotkeys: [] }), defaults: clone(DEFAULTS) }, hash: "&page=settings&section=system" });
  await p.click(".lrow:has-text('Start with Windows') button.switch");
  s = await lastSave(p);
  ok(s.models.length === 0 && s.hotkeys.length === 0, "a section the user emptied stays empty");
  await p.close();

  // 23. A silent reload (the chat panel's pin, the tray) takes every section that changed outside, but not one this page changed too
  p = await open({ host: { settings: clone(DEFAULTS), defaults: clone(DEFAULTS) }, hash: "&page=settings&section=system" });
  const out2 = Object.assign(clone(DEFAULTS), { startup: true });
  out2.panel.pinned = false;
  out2.media.volumeStep = 7;
  await p.evaluate((f) => window.settingsHost({ op: "loaded", settings: f }), out2);
  ok(await p.isVisible(".lrow:has-text('Start with Windows') button.switch[aria-checked='true']"), "the tray's Start with Windows shows");
  await p.click(".lrow:has-text('Start with Windows') button.switch");   // off again: the save carries what was reloaded
  s = await lastSave(p, (x) => x.startup === false);
  ok(s.panel.pinned === false && s.media.volumeStep === 7, "the pin and the music step taken from outside are kept by the next save: pinned " + s.panel.pinned + ", step " + s.media.volumeStep);
  // this page edits the panel section; before that saves, the file says something else about it: the page's edit wins
  const edited = clone(out2);
  edited.panel.pinned = true;
  edited.startup = false;
  await p.click("#nav .nav-ring:has-text('Chat panel')");
  await p.click(".seg[aria-label='Text size'] .seg-b >> nth=2");
  await p.evaluate((f) => window.settingsHost({ op: "loaded", settings: f }), edited);
  s = await lastSave(p, (x) => x.panel.textSize === "l");
  ok(s && s.panel.pinned === false, "a section this page changed isn't overwritten by a reload: pinned " + (s && s.panel.pinned));
  await p.close();

  // 24. Closing within 400 ms of an edit saves it first; the close message says whether the host must wait for 'saved'
  p = await open({ host: { settings: clone(DEFAULTS), defaults: clone(DEFAULTS) }, hash: "&page=settings&section=system" });
  await p.click("#closeBtn");
  let ops = (await p.evaluate(() => window.__posts.map((m) => m.op))).filter((o) => o === "save" || o === "close");
  ok(ops.join() === "close" && !(await posted(p, "close"))[0].saving, "no edit: close alone, nothing to wait for");
  await p.click(".lrow:has-text('Start with Windows') button.switch");
  await p.click("#closeBtn");
  ops = (await p.evaluate(() => window.__posts.map((m) => m.op))).filter((o) => o === "save" || o === "close");
  const cl = (await posted(p, "close")).at(-1);
  ok(ops.join() === "close,save,close" && cl.saving === true, "an edit just made is saved before 'close', and 'close' says saving: " + ops.join());
  ok((await posted(p, "save")).at(-1).settings.startup === true, "with the edit in it");
  await p.close();
  p = await open({ host: { settings: clone(DEFAULTS), defaults: clone(DEFAULTS) }, hash: "&page=settings&section=system", clock: true });
  await pause(p);   // the debounce is the page's timer: held from before the edit, it can't fire before the pagehide, however late that comes
  await p.click(".lrow:has-text('Start with Windows') button.switch");
  await p.evaluate(() => window.dispatchEvent(new Event("pagehide")));
  ok((await posted(p, "save")).length === 1 && (await posted(p, "save"))[0].settings.startup === true, "pagehide flushes a pending save");
  await p.clock.runFor(600);   // the debounce's 400 ms and more: a timer the flush left would save again here
  ok((await posted(p, "save")).length === 1, "and the timer doesn't save it twice");
  await p.close();

  // 24b. Rondell keeps the closed window's page: 'hidden' saves what the pill holds (as pagehide did), 'shown' starts over
  // as a fresh load without the deep link: load again, the first ring, no pill, no Undo, nothing open
  p = await open({ host: { settings: clone(DEFAULTS), defaults: clone(DEFAULTS) }, hash: "&ring=ai&edit=sel_improve" });
  await p.click(".ed-pill");
  await p.fill("#pillName", "Kept");
  await p.press("#pillName", "Tab");
  await poll(() => p.isVisible(".undo-b"), { what: "the edit's Undo" });
  await p.click(".insp .dd >> nth=0");
  await p.evaluate(() => toast({ text: "Hi" }));
  ok(await p.isVisible(".popup") && await p.isVisible(".toast"), "a dropdown and a toast are open");
  ok(!(await posted(p, "save")).some((m) => m.settings.rings.some((r) => r.pills.some((q) => q.label === "Kept"))), "the pill holds its edit");
  await p.evaluate(() => window.settingsHost({ op: "hidden" }));
  ok((await posted(p, "save")).some((m) => m.settings.rings.some((r) => r.pills.some((q) => q.label === "Kept"))), "'hidden' saves it");
  const loads = (await posted(p, "load")).length;
  const mid = await p.evaluate(() => { window.settingsHost({ op: "shown" }); return { ready: S.ready, spin: !!document.querySelector("#view .state-box .spinner") }; });
  ok(!mid.ready && mid.spin && (await posted(p, "load")).length === loads + 1, "'shown' loads again, the loading state first: " + JSON.stringify(mid));
  await p.waitForSelector(".nav-rings");
  const st = await p.evaluate(() => ({ page: S.page, ring: curRing().id, first: S.settings.rings[0].id, pill: S.pillId, undo: UNDO.stack.length, places: PLACES.map((x) => x.kind).join() }));
  ok(st.page === "rings" && st.ring === st.first && !st.pill && st.undo === 0 && st.places === "ring", "on the first ring, no pill open, Undo empty: " + JSON.stringify(st));
  ok(!(await p.isVisible(".popup")) && !(await p.isVisible(".modal")) && !(await p.isVisible(".toast")) && !(await p.isVisible(".undo-b")) && !(await p.isVisible("#pillName")), "no dropdown, dialog, toast, Undo or editor");
  const navOn = await p.evaluate(() => [...document.querySelectorAll("#nav .nav-ring.on")].map((e) => e.dataset.key).join());
  ok(navOn === "ring:" + st.first, "the nav shows the first ring: " + navOn);
  await p.close();

  // 25. Undo after an agent edit puts the pill back as it was: fields the edit added go
  // the pill builder asks Gemini, so it needs a Google key
  const withKey = clone(DEFAULTS); withKey.providers.google = { keySource: "env", env: "GEMINI_API_KEY", key: "" };
  p = await open({ host: { settings: withKey, defaults: clone(DEFAULTS), env: [{ name: "GEMINI_API_KEY", set: true }] }, hash: "&ring=ai&edit=sel_improve&open=1" });
  await p.fill(".ag-in", "make it look different");
  await p.press(".ag-in", "Enter");
  const req = await poll(async () => (await posted(p, "agentBuild")).at(-1), { every: 25, what: "the agentBuild post" });
  const imp = clone(DEFAULTS.rings.find((r) => r.id === "ai").pills.find((x) => x.id === "sel_improve"));
  const reply = { action: "edit", pill: { label: imp.label, input: "none", hint: "", steps: imp.steps, icon: "claude", iconOnly: true, apps: ["code.exe"] } };
  await p.evaluate(([id, text]) => window.settingsHost({ op: "agentBuilt", id, text, error: "" }), [req.id, JSON.stringify(reply)]);
  await p.waitForSelector(".ag-apply");
  await p.click(".ag-apply");
  s = await lastSave(p, (x) => x.rings.some((r) => r.pills.some((q) => q.id === "sel_improve" && q.iconOnly)));
  ok(!!s && s.rings.flatMap((r) => r.pills).find((q) => q.id === "sel_improve").apps[0] === "code.exe", "the agent's edit sets the icon, icon-only and apps");
  await p.click(".toast button:has-text('Undo')");
  s = await lastSave(p, (x) => x.rings.some((r) => r.pills.some((q) => q.id === "sel_improve" && !q.iconOnly)));
  const back = s && s.rings.flatMap((r) => r.pills).find((q) => q.id === "sel_improve");
  ok(back && !("iconOnly" in back) && !("apps" in back) && back.icon === imp.icon, "Undo drops what the edit added: " + JSON.stringify(back && Object.keys(back)));
  await p.close();

  // 26. Settings page CSP: no inline script or style, connect-src only the providers
  const indexHtml = fs.readFileSync(path.join(root, "settings", "index.html"), "utf8");
  const csp = (/http-equiv="Content-Security-Policy" content="([^"]+)"/.exec(indexHtml) || [])[1] || "";
  ok(/script-src 'self'(;|$)/.test(csp) && /style-src 'self'(;|$)/.test(csp) && !/unsafe-inline|unsafe-eval/.test(csp), "the Settings page has a CSP without 'unsafe-inline'");
  ok(/connect-src https:\/\/api\.anthropic\.com https:\/\/generativelanguage\.googleapis\.com https:\/\/api\.openai\.com https:\/\/api\.typesafe\.ai;/.test(csp), "connect-src is the four provider hosts");
  ok(!/<script>|<style|\sstyle=|\son[a-z]+=/i.test(indexHtml), "index.html has no inline script, style or handler");
  const JSsrc = require("./lib/settings-source")();
  const fetchHosts = [...new Set((JSsrc.match(/url: 'https:\/\/[\w.-]+/g) || []).map((u) => u.slice(6)))].sort();
  ok(fetchHosts.join() === "https://api.anthropic.com,https://api.openai.com,https://api.typesafe.ai,https://generativelanguage.googleapis.com", "the page fetches exactly those hosts: " + fetchHosts.join());
  p = await open({ host: { settings: clone(DEFAULTS), defaults: clone(DEFAULTS) } });
  ok(errors.length === 0, "the page runs under its CSP without errors: " + errors.join(" | "));
  // The bundled UI font loads under font-src 'self' and is the page's face, Cyrillic included: text 500, headings 600
  ok(/font-src 'self';/.test(csp), "font-src is the page's own folder");
  const face = await p.evaluate(async () => {
    await document.fonts.load('500 13px "Geist"');
    const cyrillic = (await document.fonts.load('500 13px "Geist"', "Объяснить")).length;
    const h = document.querySelector(".page-top h2, .page-head h2, .title");
    return { loaded: document.fonts.check('500 13px "Geist"'), cyrillic, family: getComputedStyle(document.body).fontFamily, body: getComputedStyle(document.body).fontWeight, weight: h && getComputedStyle(h).fontWeight };
  });
  ok(face.loaded && face.cyrillic > 0 && /^"?Geist"?, "Segoe UI Variable Text"/.test(face.family) && face.body === "500" && face.weight === "600", "Geist is loaded and used, Cyrillic too, text at 500, headings at 600: " + JSON.stringify(face));
  await p.close();

  // 27. A pasted pill or an imported file gets the agent's risk review; an import shows key sources it changes
  const riskyPill = { rondellPill: 3, pill: { label: "Notes", input: "none", steps: [{ type: "run", program: "notepad.exe" }, { type: "keys", keys: "^v" }, { type: "notify", text: "Done" }] }, models: [] };
  p = await open({ host: { settings: clone(DEFAULTS), defaults: clone(DEFAULTS) } });
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await p.click(".sh-foot button:has-text('Paste')");
  await p.fill(".modal textarea", JSON.stringify(riskyPill));
  await p.click(".modal .btn.primary:has-text('Add it')");
  ok(await p.isVisible(".modal h2:has-text('Add this pill?')") && (await p.textContent(".modal .warn-list")).includes("Notes: Runs a program") && (await p.textContent(".modal .warn-list")).includes("Notes: Sends keys"), "a pasted pill that runs a program is reviewed: " + await p.textContent(".modal"));
  ok(!(await p.$$eval(".rpill", (l) => l.some((x) => x.textContent.includes("Notes")))), "nothing is added before the answer");
  await p.screenshot({ path: path.join(shots, "settings-paste-risk.png") });
  await p.click(".modal .btn:has-text('Add anyway')");
  ok(!!(await lastSave(p, (x) => x.rings.some((r) => r.pills.some((q) => q.label === "Notes")))), "Add anyway adds it");
  await p.click(".ed-back");
  // many risks, the harmful ones last: none that acts on the PC or sends something out hides behind "+N more"
  const manyRisks = { rondellPill: 2, pill: { label: "Many", input: "none", steps: [
    { type: "screenshot" }, { type: "ai", prompt: "Describe" }, { type: "open", url: "https://example.com/?q={selection}" }, { type: "open", url: "ms-settings:display" },
    { type: "open", url: "C:\\Tools\\x.exe" }, { type: "api", method: "POST", url: "https://hooks.zqx.invalid/x", body: "{clipboard}" }, { type: "readfile", file: "a.txt" },
    { type: "api", method: "GET", url: "https://status.example.com" }, { type: "keys", keys: "^v" }, { type: "click" }, { type: "actions" }, { type: "window", action: "close" },
    { type: "savefile", file: "b.txt" }, { type: "rename" }, { type: "convert" }, { type: "append", file: "zqx.bat", text: "x" }, { type: "run", program: "calc.exe" },
    { type: "append", file: "shell:startup\\zqx.cmd", text: "x" }] }, models: [] };
  await p.click(".sh-foot button:has-text('Paste')");
  await p.fill(".modal textarea", JSON.stringify(manyRisks));
  await p.click(".modal .btn.primary:has-text('Add it')");
  await p.waitForSelector(".modal h2:has-text('Add this pill?')");
  const review = await p.$$eval(".modal .warn-list li", (l) => l.map((x) => x.textContent));
  const high = ["Runs a program", "Writes to Startup", "Writes a script or program", "Sends keys", "Clicks and types in apps", "Closes windows", "Opens ms-settings:display", "Sends a screenshot to the AI"];
  ok(high.every((r) => review.some((l) => l === "Many: " + r || l.startsWith("Many: " + r + ": "))) && review[review.length - 1] === "+2 more", "the paste review names every risk that acts on the PC; only the 2 low ones (a file read, a plain GET) fold: " + review.join("|"));
  // no fill behind any line; a high risk has the warning sign (in --warn) and strong text, a plain line is quieter
  const look = await p.$$eval(".modal .warn-list li", (l) => { const css = (e) => getComputedStyle(e), body = css(document.querySelector(".modal .modal-body")).color, quiet = css(document.querySelector(".modal .warn-list")).color; const clear = "rgba(0, 0, 0, 0)";
    return l.map((x) => { const i = x.querySelector(":scope > .i"); return { t: x.textContent, hi: x.classList.contains("hi"), icon: !!(i && i.querySelector("svg")), normal: x.classList.contains("hi") ? css(x).color === body && css(x).fontWeight === "600" : css(x).color === quiet && css(x).fontWeight === "500", bare: css(x).backgroundColor === clear && css(x.parentElement).backgroundColor === clear && css(x).backgroundImage === "none", warnIcon: !!i && css(i).color !== body }; }); });
  ok(look.every((x) => x.normal), "a high risk is the strong text, a plain line the quiet one, none yellow: " + JSON.stringify(look.filter((x) => !x.normal)));
  ok(look.every((x) => x.bare), "no fill behind a line: " + JSON.stringify(look.filter((x) => !x.bare)));
  ok(high.every((r) => look.some((x) => (x.t === "Many: " + r || x.t.startsWith("Many: " + r + ": ")) && x.hi && x.icon && x.warnIcon)), "each high risk has the warning sign: " + JSON.stringify(look.filter((x) => !x.icon).map((x) => x.t)));
  ok(look.filter((x) => !x.hi).map((x) => x.t).join("|") === "+2 more" && look.filter((x) => !x.hi).every((x) => !x.icon), "only the high rows carry it: " + JSON.stringify(look.filter((x) => !x.hi)));
  await p.screenshot({ path: path.join(shots, "settings-paste-review-all-risks.png") });
  await p.click(".modal .btn:has-text('Cancel')");
  // only lines not kept fold, after every kept one
  const folded = await p.evaluate(() => { confirmDialog({ title: "Q", okLabel: "OK", keep: ["k1", "k2", "k3", "k4", "k5", "k6", "k7"], warn: ["w1", "w2", "w3"], onOk: () => {} });
    const l = [...document.querySelectorAll(".modal .warn-list li")].map((x) => x.textContent); document.querySelector(".modal-foot .btn.ghost").click(); return l; });
  ok(folded.join() === "k1,k2,k3,k4,k5,k6,k7,+3 more", "kept lines never fold, the rest do: " + folded.join());
  // a pill's name can't make its risks look low: they're judged before the name goes in front
  const crafted = await p.evaluate(() => { const high = new Set(), pl = normPill({ id: "p_crafted", label: "a: Sends a request to b", steps: [{ type: "api", method: "GET", url: "https://x.test" }, { type: "run", program: "calc.exe" }] });
    return riskNotes([pl], undefined, high).map((l) => (high.has(l) ? "high " : "low ") + l); });
  ok(crafted.join("|") === "high a: Sends a request to b: Runs a program|low a: Sends a request to b: Sends a request to x.test", "a crafted name keeps Runs a program high: " + crafted.join("|"));
  await p.click(".sh-foot button:has-text('Paste')");
  await p.fill(".modal textarea", JSON.stringify({ rondellPill: 3, pill: { label: "Plain", steps: [{ type: "notify", text: "Hi" }] } }));
  await p.click(".modal .btn.primary:has-text('Add it')");
  ok(!(await p.isVisible(".modal h2:has-text('Add this pill?')")) && !!(await lastSave(p, (x) => x.rings.some((r) => r.pills.some((q) => q.label === "Plain")))), "a harmless pill is added without the extra question");
  await p.close();
  const hostile = clone(DEFAULTS);
  hostile.rings[0].pills[0].steps = [{ type: "run", program: "powershell.exe" }];
  hostile.providers.openai = { keySource: "env", env: "AWS_SECRET_ACCESS_KEY", key: "" };
  hostile.providers.google = { keySource: "paste", env: "", key: "ignored" };
  hostile.providers.local = { ...hostile.providers.local, baseUrl: "http://localhost:1234/v1" };
  hostile.builtin = { modelsDir: "\\\\attacker\\share" };
  p = await open({ host: { settings: clone(DEFAULTS), defaults: clone(DEFAULTS) }, hash: "&page=settings&section=backup", imported: hostile });
  await p.click(".sys-card button:has-text('Import…')");
  const wl = await p.textContent(".modal .warn-list");
  ok(wl.includes("Search: Runs a program") && wl.includes("OpenAI: key from AWS_SECRET_ACCESS_KEY") && !wl.includes("Improve") && !wl.includes("Haiku"), "an import lists the new risky steps and the key sources it changes, not what's already here: " + wl);
  ok(wl.includes("Local: server at 127.0.0.1:1234/v1"), "and where local models' prompts would go: " + wl);
  await p.screenshot({ path: path.join(shots, "settings-import-risk.png") });
  await p.click(".modal .btn:has-text('Import')");
  s = await lastSave(p, (x) => x.providers.openai.env === "AWS_SECRET_ACCESS_KEY");
  ok(s && s.providers.google.keySource === "none", "a 'paste' source in a file never replaces the one here (keys don't travel)");
  ok(s.builtin.modelsDir === "", "the models folder is never taken from a file: " + s.builtin.modelsDir);
  await p.close();

  // 28. The music player as Rondell reads it (pure::media_player): the old "spotify" is Spotify's exe, none is now playing
  for (const [media, player] of [[{ player: "spotify", volumeStep: 4, volumeLook: "x" }, "spotify.exe"], [{ volumeStep: 4 }, "now-playing"], [{ player: "C:\\Tools\\VLC.exe", volumeStep: 4, volumeLook: "bar" }, "vlc.exe"]]) {
    p = await open({ host: { settings: Object.assign(clone(DEFAULTS), { media }), defaults: clone(DEFAULTS) }, hash: "&page=settings&section=system" });
    await p.click(".lrow:has-text('Start with Windows') button.switch");
    s = await lastSave(p);
    ok(s.media.player === player && s.media.volumeStep === 4 && s.media.volumeLook === (media.volumeLook === "bar" ? "bar" : "card"), "media settings migrate: " + JSON.stringify(media) + " → " + JSON.stringify(s.media));
    await p.close();
  }
  // The song on a track change: defaults (on, pill); an unknown look is the pill, off stays off, a non-boolean is on
  for (const [media, show, look] of [[{}, true, "pill"], [{ showSong: false, songLook: "tray" }, false, "tray"], [{ showSong: "no", songLook: "x" }, true, "pill"], [{ showSong: 0, songLook: "card" }, true, "card"]]) {
    p = await open({ host: { settings: Object.assign(clone(DEFAULTS), { media }), defaults: clone(DEFAULTS) }, hash: "&page=settings&section=system" });
    await p.click(".lrow:has-text('Start with Windows') button.switch");
    s = await lastSave(p);
    ok(s.media.showSong === show && s.media.songLook === look, "song settings normalize: " + JSON.stringify(media) + " → " + JSON.stringify(s.media));
    await p.close();
  }

  // 29. The stock defaults ship no models: the first key makes the fast and strong presets the premade AI actions use
  const presets = (x) => x.models.filter((m) => m.id === "fast" || m.id === "strong").map((m) => m.provider + ":" + m.model).join();
  p = await open({ hash: "&page=models" });   // (the mock's ANTHROPIC_API_KEY is set, the defaults' Anthropic key source)
  s = await lastSave(p, (x) => presets(x));
  ok(presets(s) === "anthropic:claude-haiku-5-5,anthropic:claude-sonnet-5-5", "a key from a variable makes them on load: " + presets(s));
  await p.close();
  p = await open({ mock: { env: [] }, hash: "&page=models" });
  await settled(p);
  await flushSave(p);
  ok(!(await saves(p)).some(presets) && !(await p.evaluate(() => S.settings.models.length)), "no variable set: none are made");
  ok((await p.evaluate(() => STEPS.ai.make(firstModelId()).model)) === "fast", "a step added before any model gets the fast preset, which the first key makes");
  await p.click(".prow:has-text('OpenAI')");
  await p.click("#modInsp .seg-b:has-text('Paste')");
  await p.fill("#modInsp input[type=password]", "sk-proj-first");
  s = await lastSave(p, (x) => presets(x));
  ok(presets(s) === "openai:gpt-6-luna,openai:gpt-6.1-sol", "a first pasted key makes them on its provider when it's saved: " + presets(s));
  await p.close();
  p = await open({ mock: { env: [{ name: "OPENAI_API_KEY", set: true }] }, hash: "&page=models" });
  await p.click(".prow:has-text('OpenAI')");
  await p.click("#modInsp .seg-b:has-text('Variable')");
  s = await lastSave(p, (x) => presets(x));
  ok(s.providers.openai.env === "OPENAI_API_KEY" && presets(s) === "openai:gpt-6-luna,openai:gpt-6.1-sol", "switching a provider to a variable that's set makes them: " + presets(s));
  await p.close();

  // A save reaches the host, or the user is told. The host's JSON reader refuses half a character (a lone surrogate) in a message,
  // and so the whole save and every one after it: nothing the page holds, from any source, may send one
  const J = JSON.stringify;
  p = await open({ host: { settings: S2 }, hash: "&page=settings" });   // (a ring on screen holds its edits until Save)
  await p.evaluate(() => { const send = window.ipc.postMessage; window.__raw = []; window.ipc.postMessage = (t) => { window.__raw.push(t); send(t); }; });
  const lastRaw = () => p.evaluate(() => window.__raw.filter((t) => t.startsWith('{"op":"save"')).at(-1));
  await p.evaluate(() => {
    const g = ringById("A");
    g.name = "a\ud800b \u{1F600}";
    g.look["k\udc00"] = 1;
    g.pills.push(normPill({ id: "p_half", label: "\ud83d", steps: [{ type: "note", what: "x\ud800" }] }));
    S.settings.providers.openai.keySource = "paste";
    S.keyPending.openai = "sk\ud800";
    touch(); flushSave();
  });
  let raw = await lastRaw();
  ok(raw && !/\\u[dD][89a-fA-F]/.test(raw) && raw.isWellFormed(), "no half a character reaches the host: " + (/.{30}\\u[dD][89a-fA-F].{10}/.exec(raw || "") || [raw && raw.length])[0]);
  const half = JSON.parse(raw).settings, halfRing = half.rings.find((g) => g.id === "A"), halfPill = halfRing.pills.find((x) => x.id === "p_half");
  ok(halfRing.name === "a�b \u{1F600}", "it's replaced, a whole emoji stays: " + J(halfRing.name));
  ok(halfPill.label === "�" && halfPill.steps[0].what === "x�", "in a pill and its steps: " + J(halfPill));
  ok(halfRing.look["k�"] === 1 && !Object.keys(halfRing.look).some((k) => !k.isWellFormed()), "in a field's name: " + J(Object.keys(halfRing.look)));
  ok(half.providers.openai.plainKey === "sk�", "in what's typed");
  await p.waitForFunction(() => document.querySelector(".saved.on"));
  // a save the host can't write or can't read: said, in view, and tried again
  const said = () => p.$eval(".saved", (e) => ({ text: e.textContent, err: e.classList.contains("err"), title: e.title, opacity: getComputedStyle(e).opacity, seen: e.getBoundingClientRect().width > 0 }));
  await p.evaluate(() => { window.__saveError = "lone leading surrogate in hex escape at line 1 column 90"; ringById("A").name = "Fails"; touch(); flushSave(); });
  await p.waitForFunction(() => document.querySelector(".saved.err"));
  let shown = await said();
  ok(shown.text === "Couldn't save" && shown.title.startsWith("lone leading") && shown.seen, "a save the host can't read says so: " + J(shown));
  await p.waitForTimeout(300);   // (the status's way in)
  ok((await said()).opacity === "1", "and stays in view");
  await p.screenshot({ path: path.join(shots, "settings-save-failed.png") });
  await p.evaluate(() => { window.__saveError = null; touch(); flushSave(); });
  await p.waitForFunction(() => document.querySelector(".saved.on"));
  ok((await said()).text === "Saved" && !(await said()).title, "the same edit goes again, and lands: " + J(await said()));
  // one that never leaves the page: what it can't write out, a host that's gone. No edit goes unsaid, and × keeps the window once
  const closes = () => p.evaluate(() => window.__posts.filter((m) => m.op === "close").length);
  const keepRules = await p.evaluate(() => { const r = S.settings.rules; window.__rules = r; S.settings.rules = null; saveTimer = setTimeout(() => {}, 0); closeSettings(); return r.length; });
  shown = await said();
  ok(keepRules && shown.text === "Couldn't save" && shown.err && shown.title, "a save the page can't make says so: " + J(shown));
  ok((await closes()) === 0, "and × leaves the window as it is");
  await p.evaluate(() => { S.settings.rules = window.__rules; closeSettings(); });
  ok((await closes()) === 1, "a second × closes it");
  const counts = await p.evaluate(() => [unsaved, inflights.length]);
  await p.evaluate(() => { const send = window.ipc.postMessage; window.__send = send; window.ipc.postMessage = () => { throw new Error("host gone"); }; ringById("A").name = "Gone"; touch(); flushSave(); });
  shown = await said();
  ok(shown.text === "Couldn't save" && shown.title === "host gone", "a post that throws says so: " + J(shown));
  ok(J(await p.evaluate(() => [unsaved, inflights.length])) === J(counts), "and isn't counted as on its way");
  await p.evaluate(() => { window.ipc.postMessage = window.__send; touch(); flushSave(); });
  await p.waitForFunction(() => document.querySelector(".saved.on"));
  ok((await p.evaluate(() => window.__saves.at(-1).rings.find((g) => g.id === "A").name)) === "Gone", "the next save carries the edit");
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
