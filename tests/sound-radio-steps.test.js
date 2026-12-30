// Control the music's mic and output actions and System's Wi-Fi or Bluetooth (docs/steps.md, media.md): the builder's
// specs, then the panes on the mock host: mic hides Player, Output lists the sound outputs (op audioOutputs) and saves
// the id and its name, Wi-Fi or Bluetooth saves its radio and how it turns, an old wireless step loads as it; the
// cards, Try it lines and auto icons. node tests/sound-radio-steps.test.js [out dir]
const path = require("path");
const fs = require("fs");
const { isDeepStrictEqual } = require("util");
const A = require(path.join(__dirname, "..", "settings", "agent.js"));
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const CAT = require(path.join(__dirname, "agent-eval.catalog.json"));
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// 1. The builder: media's mic and output, System's wireless action and its fields, no wireless step type; neither carries
// a risk tag (as System's others)
const sf = A.SPECS.system.fields;
ok(!A.SPECS.wireless && !CAT.steps.some((s) => s.type === "wireless") && sf.action.values.includes("wireless") && sf.radio && sf.turn
  && ["mic", "output"].every((a) => CAT.enums.media.includes(a)) && A.SPECS.media.fields.device, "specs and catalog: System wireless, media mic / output, device");
ok(!A.riskOf({ type: "system", action: "wireless", radio: "bluetooth", turn: "off" }) && !A.riskOf({ type: "media", action: "output" }), "no risk tag for Wi-Fi or Bluetooth or Output");
const sys = A.systemPrompt(CAT);
ok(/- system: System\..*action: awake\|theme\|brightness\|wireless.*radio: wifi\|bluetooth.*turn: toggle\|on\|off/.test(sys) && !sys.includes("\n- wireless:"), "the prompt names System's wireless, its radios and turns");
console.log(n + " unit checks passed");

// 2. The page
if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { poll, flushSave } = require("./lib/wait");
const pill = (id, steps) => ({ id, label: id, slot: "", input: "none", hint: "", steps });
const MIC = pill("p_mic", [{ type: "media", action: "playpause", player: "spotify.exe" }]);
const OUT = pill("p_out", [{ type: "media", action: "output" }]);
// an output picked once and since unplugged: shown by its saved name; Try it fails as the engine does
const GONE = pill("p_gone", [{ type: "media", action: "output", device: "{0.0.0.00000000}.{77aa-usb}", deviceName: "USB Speakers" }]);
// saved before Wi-Fi or Bluetooth was a System action: its own step type, in a lane too (state.js oldStep)
const WL = pill("p_wl", [{ type: "wireless", id: "s1", radio: "wifi", action: "toggle" },
  { type: "if", id: "s2", source: "{selection}", test: "empty", yesSteps: [{ type: "wireless", id: "s3", radio: "bluetooth" }] }]);

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium);
  const errors = [];
  const settings = clone(DEFAULTS);
  settings.rings.find((x) => x.id === "text").pills.push(MIC, OUT, GONE, WL);
  const p = await browser.newPage({ viewport: { width: 1360, height: 900 } });
  await p.clock.install();
  p.on("pageerror", (e) => errors.push(e.message));
  p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
  await p.addInitScript((o) => { window.rondellMock = o; }, { settings, defaults: clone(DEFAULTS) });
  const saves = [];
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] save")) { const v = await m.args()[1].jsonValue().catch(() => undefined); if (v !== undefined) saves.push(v); } });
  const pillIn = (s, id) => s.rings.flatMap((x) => x.pills).find((x) => x.id === id);
  const saved = async (id, test) => {
    const s = await poll(async () => { await flushSave(p); return saves.filter((x) => pillIn(x, id) && test(pillIn(x, id))).at(-1); }, { what: `a save of ${id}` });
    return pillIn(s, id);
  };
  const skip = (ms = 1000) => p.clock.runFor(ms);
  const open = async (id) => {
    await p.goto("about:blank");
    await p.goto("file://" + path.join(root, "settings", "index.html") + `#still=1&page=rings&ring=text&edit=${id}`);
    await p.waitForSelector(".pill-panel .step-sum");
    await p.locator(".ed-steps > .steps > .step").first().locator(".step-main").first().click();
  };
  const labels = () => p.$$eval(".insp .step-body .field > label", (e) => e.map((x) => x.textContent.trim()));
  const fieldDD = (label) => p.locator(`.insp .field:has(> label:text-is("${label}")) .dd`).first();
  const opts = () => p.$$eval(".popup .opt", (o) => o.map((x) => x.querySelector(".grow").textContent));
  const sum = () => p.locator(".ed-steps > .steps > .step").first().locator(":scope > .step-head .step-sum").textContent();
  const run = async () => {
    await p.click(".ed-steps > .steps > .step:last-child > .step-head > .st-go");
    await skip(); await skip();
    await p.waitForFunction(() => !TRY.busy && !!TRY.res);
    await p.locator(".ed-steps > .steps > .step").first().locator(".step-main").first().click();
    return p.$$eval(".insp .try-trace .tt-t", (e) => e.map((x) => x.textContent));
  };
  const shot = async (name) => { await p.mouse.move(0, 0); await p.screenshot({ path: path.join(out, name) }); };

  // Mic: picked from What to do, Player goes; it gives Mic muted; Try it only says what it would do
  await open("p_mic");
  ok((await labels()).includes("Player"), "Play or pause has a Player");
  await fieldDD("What to do").click();
  ok((await opts()).slice(-2).join() === "Mute or unmute the mic,Switch the sound output", "What to do lists the mic and output: " + (await opts()).join());
  await p.click('.popup .opt:has(.grow:text-is("Mute or unmute the mic"))');
  let pl = await saved("p_mic", (x) => x.steps[0].action === "mic");
  ok(!(await labels()).includes("Player") && (await p.textContent(".insp .ins-desc")) === "Mutes or unmutes the microphone.", "mic: no Player, its own description: " + (await labels()).join());
  ok((await p.$$eval(".insp .df-gives .gv-row .gv-l", (e) => e.map((x) => x.textContent))).join() === "Mic muted", "mic gives Mic muted");
  ok((await sum()).includes("Mute or unmute the mic"), "the card says it: " + (await sum()));
  ok((await run()).join() === "Would mute or unmute the mic", "Try it: Would mute or unmute the mic");
  ok((await p.evaluate(() => autoIcon(pillById("p_mic")))) === "microphone-mute", "a mic pill wears microphone-mute");
  await shot("media-mic-pane.png");
  // Mute gives the volume and its own Sound muted (not the mic's name); Volume up only the volume (N33: the engine's give)
  const gives = () => p.$$eval(".insp .df-gives .gv-row .gv-l", (e) => e.map((x) => x.textContent).join());
  await fieldDD("What to do").click();
  await p.click('.popup .opt:has(.grow:text-is("Mute or unmute"))');
  pl = await saved("p_mic", (x) => x.steps[0].action === "mute");
  ok(pl && (await gives()) === "Volume,Sound muted", "mute gives Volume and Sound muted: " + (await gives()));
  await fieldDD("What to do").click();
  await p.click('.popup .opt:has(.grow:text-is("Volume up"))');
  pl = await saved("p_mic", (x) => x.steps[0].action === "volup");
  ok(pl && (await gives()) === "Volume", "volume up gives only Volume: " + (await gives()));

  // Output: Next one first, then the outputs the host lists; a pick saves the id and its name
  await open("p_out");
  ok(!(await labels()).includes("Player") && (await labels()).includes("Output"), "output: an Output, no Player: " + (await labels()).join());
  ok((await fieldDD("Output").textContent()).includes("Next one") && (await sum()).includes("Next sound output"), "a new one switches to the next output");
  await fieldDD("Output").click();
  await skip(200);
  await p.waitForFunction(() => document.querySelectorAll(".popup .opt").length === 3);
  ok((await opts()).join() === "Next one,Speakers (Realtek(R) Audio),ヘッドホン (WH-1000XM5)", "Output lists the mock's outputs: " + (await opts()).join());
  await shot("media-output-pane.png");
  await p.click('.popup .opt:has(.grow:text-is("ヘッドホン (WH-1000XM5)"))');
  pl = await saved("p_out", (x) => !!x.steps[0].device);
  ok(pl.steps[0].device === "{0.0.0.00000000}.{c81f-hp}" && pl.steps[0].deviceName === "ヘッドホン (WH-1000XM5)" && !("player" in pl.steps[0]), "saves the id and its name: " + JSON.stringify(pl.steps[0]));
  ok((await sum()).includes("Sound to ヘッドホン (WH-1000XM5)"), "the card names it: " + (await sum()));
  ok((await run()).join() === "Would switch the sound to ヘッドホン (WH-1000XM5)", "Try it names the output");
  ok((await p.evaluate(() => autoIcon(pillById("p_out")))) === "headset", "an output pill wears headset");
  await fieldDD("Output").click();
  await p.click('.popup .opt:has(.grow:text-is("Next one"))');
  pl = await saved("p_out", (x) => !("device" in x.steps[0]));
  ok(!("deviceName" in pl.steps[0]), "Next one leaves no device or name");
  ok((await run()).join() === "Would switch the sound to the next output", "Try it: the next output");

  // an unplugged one: its saved name; Try it fails, as the engine's
  await open("p_gone");
  ok((await fieldDD("Output").textContent()).includes("USB Speakers"), "an unplugged output shows by its saved name");
  const gone = await run();
  ok(gone.join() === "That sound output isn't connected" && (await p.evaluate(() => TRY.res.trace.map((t) => t.ok).join())) === "false", "Try it: That sound output isn't connected, failed: " + gone.join());

  // an old wireless step loads as System's Wi-Fi or Bluetooth, its action the turn, its id kept (a lane's too)
  await open("p_wl");
  const loaded = await p.evaluate(() => pillById("p_wl").steps);
  ok(isDeepStrictEqual(loaded[0], { type: "system", id: "s1", radio: "wifi", action: "wireless", turn: "toggle" })
    && isDeepStrictEqual(loaded[1].yesSteps[0], { type: "system", id: "s3", radio: "bluetooth", action: "wireless" }), "an old wireless step is System's: " + JSON.stringify(loaded));
  // Which and Turn after What to do, saved as picked; its card, Try it line and icon follow the radio
  ok((await labels()).join() === "What to do,Which,Turn" && (await fieldDD("What to do").textContent()).includes("Wi-Fi or Bluetooth")
    && (await p.textContent(".insp .ins-desc")) === "Turns Wi-Fi or Bluetooth on or off.", "System · Wi-Fi or Bluetooth: What to do, Which, Turn: " + (await labels()).join());
  ok(!(await p.$$eval(".insp .df-gives .gv-row", (e) => e.length)), "it gives nothing");
  ok((await sum()).includes("Wi-Fi on or off") && (await run())[0] === "Would turn Wi-Fi on or off" && (await p.evaluate(() => autoIcon(pillById("p_wl")))) === "wifi", "Wi-Fi on or off, the wifi icon");
  await p.click('.insp .seg[aria-label="Which"] .seg-b:text-is("Bluetooth")');
  await p.click('.insp .seg[aria-label="Turn"] .seg-b:text-is("Off")');
  pl = await saved("p_wl", (x) => x.steps[0].radio === "bluetooth" && x.steps[0].turn === "off");
  ok(pl.steps[0].type === "system" && pl.steps[0].action === "wireless" && pl.steps[0].id === "s1", "saved as System's: " + JSON.stringify(pl.steps[0]));
  ok((await sum()).includes("Bluetooth off"), "the card: " + (await sum()));
  ok((await p.evaluate(() => autoIcon(pillById("p_wl")))) === "bluetooth", "a Bluetooth pill wears bluetooth");
  ok((await run())[0] === "Would turn Bluetooth off", "Try it: Would turn Bluetooth off");
  await shot("system-wireless-pane.png");

  // the step picker: no Wireless step, System then Control the music in Do
  await p.click(".ed-steps .add-step");
  const doGrid = await p.$$eval(".insp .step-pick .sh-grid", (gs) => [...gs.at(-1).querySelectorAll(".sc-l")].map((x) => x.textContent));
  ok(doGrid.join().includes("System,Control the music") && !doGrid.includes("Wireless"), "Do: System, Control the music: " + doGrid.join());

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  console.log(n + " checks passed");
  await browser.close();
})().catch((e) => { console.error("FAIL: " + (e.stack || e)); process.exit(1); });
