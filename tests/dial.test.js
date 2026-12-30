// Dial pills (docs/rings-and-pills.md) in the pill editor: Runs on Click | Scroll, Per notch, the On scroll lane,
// {scroll} as data only in a dial, Try it one notch up, the two ready-made dials; the builder's dial. agent.js in Node,
// then the Settings page on its mock host. node tests/dial.test.js [out dir] 
const path = require("path");
const fs = require("fs");
const A = require(path.join(__dirname, "..", "settings", "agent.js"));
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const CAT = require(path.join(__dirname, "agent-eval.catalog.json"));
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// 1. The builder: a dial's field in the schema and the prompt, a reply's dial kept (its notch 1-100), the media volume
const sys = A.systemPrompt(CAT);
ok(/"runsOn":"scroll" \("notch":5\)/.test(sys) && /\{scroll\}: a dial's turn/.test(sys) && /- media: .*amount: number -100-100 or \{…\}/.test(sys), "the prompt names the dial, {scroll} and the volume's amount");
const reply = (pill) => A.parseReply(JSON.stringify({ action: "create", pill }), CAT);
let r = reply({ label: "Spotify", runsOn: "scroll", notch: 400, steps: [{ type: "media", action: "volume", player: "spotify.exe", amount: "{scroll}" }] });
ok(r.ok && r.pill.dial.notch === 100 && r.pill.steps[0].amount === "{scroll}" && r.pill.steps[0].player === "spotify.exe", "a reply's dial: its notch kept within 1-100, the step's reference: " + JSON.stringify(r.pill));
ok(!("dial" in reply({ label: "Copy", steps: [{ type: "copy", text: "{selection}" }] }).pill), "no dial unless the reply has one");
// an edit: "click" turns the open dial back into a pill (dial null: agentApply clears it); left out, it keeps its dial
const OPEN = { label: "Spotify", dial: { notch: 3 }, steps: [{ id: "s1", type: "media", action: "volume", amount: "{scroll}" }] };
const edit = (pill) => A.parseReply(JSON.stringify({ action: "edit", pill }), { ...CAT, pill: OPEN });
ok(edit({ label: "Mute", runsOn: "click", steps: [{ type: "media", action: "mute" }] }).pill.dial === null, "runsOn click clears the dial");
ok(!("dial" in edit({ label: "Spotify", steps: OPEN.steps }).pill), "runsOn left out: the open pill keeps its dial");
ok(edit({ label: "Spotify", runsOn: "scroll", steps: OPEN.steps }).pill.dial.notch === 3, "scroll with no notch keeps the open dial's");
ok(/"runsOn":"scroll","notch":3/.test(A.systemParts({ ...CAT, pill: OPEN }).join("\n")), "the open pill shows as a dial");

const DIAL = { id: "p_dial", label: "Spotify", slot: "", input: "none", hint: "", dial: { notch: 5 }, steps: [{ id: "s1", type: "media", action: "volume", player: "spotify.exe", amount: "{scroll}" }] };
const PLAIN = { id: "p_plain", label: "Plain", slot: "", input: "none", hint: "", hotkey: "^!v", steps: [{ id: "s1", type: "media", action: "volume", amount: 5 }] };

const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, flushSave } = require("./lib/wait");

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
  const errors = [];
  const settings = clone(DEFAULTS);
  settings.rings.find((x) => x.id === "text").pills.push(DIAL, PLAIN);
  // a hand-written ring whose pills have no slot (a dial and a normal one): loading puts them in the ring
  settings.rings.push({ id: "bare", name: "Bare", pills: [{ id: "b1", label: "Louder", steps: [{ type: "media", action: "volup" }] },
    { id: "b2", label: "Knob", dial: { notch: 5 }, steps: [{ type: "media", action: "volume", amount: "{scroll}" }] }] });
  const p = await browser.newPage({ viewport: { width: 1360, height: 900 } });
  await p.clock.install();
  p.on("pageerror", (e) => errors.push(e.message));
  p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
  await p.addInitScript((o) => { window.rondellMock = o; }, { settings, defaults: clone(DEFAULTS) });
  const saves = [];
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] save")) { const v = await m.args()[1].jsonValue().catch(() => undefined); if (v !== undefined) saves.push(v); } });
  const pillIn = (s, id) => s.rings.flatMap((x) => x.pills).find((x) => x.id === id);
  const saved = async (id, test) => {
    const s = await poll(async () => { await flushSave(p); return saves.filter((x) => pillIn(x, id) && test(pillIn(x, id))).at(-1); }, { what: `a save of ${id} with the change the check is about` });
    return pillIn(s, id);
  };
  const open = async (id) => {
    await p.goto("about:blank");
    await p.goto("file://" + path.join(root, "settings", "index.html") + `#still=1&page=rings&ring=text&edit=${id}`);
    await p.waitForSelector(".pill-panel .step-sum");
  };
  const texts = (sel) => p.$$eval(sel, (e) => e.map((x) => x.textContent.trim()));
  const opts = () => p.$$eval(".popup .opt", (o) => o.map((x) => x.querySelector(".grow").textContent));
  const sum = () => p.textContent(".ed-steps > .steps > .step .step-sum");
  const open2 = async (ring, id) => {
    await p.goto("about:blank");
    await p.goto("file://" + path.join(root, "settings", "index.html") + `#still=1&page=rings&ring=${ring}&edit=${id}`);
    await p.waitForSelector(".pill-panel .step-sum");
  };
  const card = () => p.locator(".ed-steps > .steps > .step").first();

  // 2. A dial's editor: Runs on Scroll, Per notch 5, the On scroll lane over its steps, no shortcut; {scroll} as data
  await open("p_dial");
  await p.click(".ed-pill");
  ok((await texts(".insp .dial-row .seg-b.on")).join() === "Scroll" && (await p.inputValue(".insp .notch-row input")) === "5", "Runs on Scroll, Per notch 5");
  ok((await texts(".ed-steps .dial-h .lane-l")).join() === "On scroll" && !(await p.isVisible(".flow-start .pp-hk")), "the On scroll lane over its steps; no shortcut runs a dial");
  ok((await sum()) === "Control the music · Volume by the scroll", "its card: " + (await sum()));
  await card().locator(".step-main").first().click();
  ok(await p.isVisible(".insp .field:has(> label:text-is('Change by')) .in-ref"), "Change by holds the scroll as a chip");
  await p.click(".insp .field:has(> label:text-is('Change by')) .in-ref");
  ok((await opts()).includes("Scroll"), "the data picker offers the scroll in a dial: " + (await opts()).join());
  await p.keyboard.press("Escape");
  await p.click(".ed-pill");
  await p.fill(".insp .notch-row input", "2");
  let pl = await saved("p_dial", (x) => x.dial && x.dial.notch === 2);
  ok(pl.dial.notch === 2, "Per notch saved");
  // Try it: one notch up, as the engine's pill_try
  await p.click(".ed-steps > .steps > .step:last-child > .step-head > .st-go");
  await p.clock.runFor(1000);
  await p.waitForFunction(() => [...document.querySelectorAll(".ed-steps .st-go")].every((b) => !b.disabled) && !!document.querySelector(".ed-steps .step[data-run]:not([data-run='busy'])"));
  await card().locator(".step-main").first().click();
  ok((await texts(".insp .try-trace .tt-t")).join() === "Would turn up Spotify by 2", "Try it turns it one notch: " + (await texts(".insp .try-trace .tt-t")).join());
  await p.click(".ed-pill");
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "dial-editor.png") });
  // back to Click: no dial, no lane, the scroll no longer offered
  await p.click(".insp .dial-row .seg-b:has-text('Click')");
  pl = await saved("p_dial", (x) => !x.dial);
  ok(!(await p.$(".ed-steps .dial-h")) && !(await p.isVisible(".insp .notch-row")) && await p.isVisible(".flow-start .pp-hk"), "Click: a pill again, its shortcut back");

  // 3. A plain pill: Runs on Click, no scroll among the data; Change by a number
  await open("p_plain");
  await card().locator(".step-main").first().click();
  ok((await sum()) === "Control the music · Volume +5", "a typed change: " + (await sum()));
  await p.click(".insp .field:has(> label:text-is('Change by')) .in-pick");
  ok(!(await opts()).includes("Scroll"), "no scroll outside a dial: " + (await opts()).join());
  await p.keyboard.press("Escape");
  await p.click(".ed-pill");
  ok((await texts(".insp .dial-row .seg-b.on")).join() === "Click", "Runs on Click");
  // Scroll: a dial is only turned in its ring, so its shortcut goes
  await p.click(".insp .dial-row .seg-b:has-text('Scroll')");
  pl = await saved("p_plain", (x) => x.dial);
  ok(pl.dial.notch === 5 && !("hotkey" in pl) && (await texts(".ed-steps .dial-h .lane-l")).join() === "On scroll", "Scroll: a dial with notch 5, its shortcut dropped, the On scroll lane");
  // the builder's "runsOn": "click" (dial null) through its draft and agentApply: a pill again
  await p.evaluate(() => { AG.ring = "text"; AG.pill = "p_plain"; agentOpenDraft({ action: "edit", pill: { label: "Plain", input: "none", hint: "", steps: [{ type: "media", action: "mute" }], dial: null } }); agentApply(); });
  pl = await saved("p_plain", (x) => !x.dial && x.steps[0].action === "mute");
  ok(!("dial" in pl), "the builder turns a dial back into a pill");

  // 4. Pills without a slot are in their ring (store.rs ring_slots, normRing): the ring shows both, neither is tap only
  await p.goto("about:blank");
  await p.goto("file://" + path.join(root, "settings", "index.html") + "#still=1&page=rings&ring=bare");
  await p.waitForSelector(".rpill");
  ok((await texts(".rpill")).filter((t) => t === "Louder" || t === "Knob").length === 2, "the ring shows both slot-less pills: " + (await texts(".rpill")).join());
  await open2("bare", "b2");
  ok(!(await p.textContent(".fs-ring")).includes("not in the ring"), "the dial is in its ring: " + (await p.textContent(".fs-ring")));

  // 5. The ready-made dials are only step chains with a dial: the Windows volume and the brightness under the mouse
  const made = await p.evaluate(() => ["dial_volume", "dial_bright"].map((id) => RECIPES.find((r) => r.id === id).build("text", "")));
  ok(made[0].dial.notch === 5 && made[0].steps[0].type === "media" && made[0].steps[0].action === "volume" && made[0].steps[0].player === "system" && made[0].steps[0].amount === "{scroll}"
    && made[1].steps[0].type === "system" && made[1].steps[0].change === "up" && made[1].steps[0].amount === "{scroll}" && made[1].steps[0].screen === "mouse", "the two dials: " + JSON.stringify(made));
  ok(!errors.length, "no page errors: " + errors.join(" | "));
  console.log(`dial: ${n} checks passed`);
  await browser.close();
})().catch((e) => { console.error(e); process.exit(1); });
