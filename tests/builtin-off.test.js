// A built-in model switched off keeps its files (docs/models-and-providers.md, builtin.off): Models' row switch and its
// ?, Delete only while off (it asks first; none for a shared folder), on again with no download, a download turns it
// on; the add-model dialog shows an off model but can't pick it, and from Built-in's pane offers only its three chat
// models with their state; File search and Follow up recent answers offer Turn on; an archive's unpacking phase on its
// row; Voice input's row and its pane (microphone, three switches) while installed and on, its Languages opening Your
// languages. On the Settings page's mock host. node tests/builtin-off.test.js [out dir]
const path = require("path");
const fs = require("fs");
const root = path.join(__dirname, "..");
const out = process.argv[2] || path.join(__dirname, "out");
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, flushSave } = require("./lib/wait");
const PAGE = "file://" + path.join(root, "settings", "index.html") + "#still=1&";
const B2 = "qwen3.5-2b", E5 = "multilingual-e5-small";
const row = (id) => `.brow[data-id='${id}']`;

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await require("./lib/browser").launch(chromium, { fast: true });
  const errors = [];
  // A page on the mock host: what it saves and which ops it posts are kept
  const open = async (mock, hash, wait) => {
    const p = await browser.newPage({ viewport: { width: 1200, height: 900 } });
    p.on("pageerror", (e) => errors.push(e.message));
    await p.addInitScript(() => {
      window.__saves = []; window.__ops = [];
      const log = console.log;
      console.log = (...a) => { if (a[0] === "[mock host] save") window.__saves.push(JSON.parse(JSON.stringify(a[1]))); return log.apply(console, a); };
      // load: the mock host (base.js appends it) has run
      addEventListener("load", () => { if (typeof mock === "undefined") return; const h = mock.handle.bind(mock); mock.handle = (m) => { window.__ops.push(m.op); return h(m); }; });
    });
    await p.addInitScript((o) => { window.rondellMock = o; }, mock);
    await p.goto(PAGE + hash);
    await p.waitForSelector(wait);
    return p;
  };
  const saveWhere = (p, test, what) => poll(async () => { await flushSave(p); const s = await p.evaluate(() => window.__saves.at(-1)); return s && test(s) ? s : null; }, { what });
  const ops = (p) => p.evaluate(() => window.__ops.slice());

  // 1. normalize: ids, each once
  let p = await open({ builtin: { installed: [B2, E5] } }, "page=models", `${row(B2)} .switch`);
  const norm = await p.evaluate(() => normalize({ ...clone(S.defaults), builtin: { off: ["a", "", 3, "a", "b"] } }).builtin.off);
  ok(JSON.stringify(norm) === '["a","b"]', "normalize keeps the ids, each once: " + JSON.stringify(norm));

  // 2. Models: an installed model has a switch with its ?, on; one not downloaded has none
  const sw = `${row(B2)} .switch`;
  ok((await p.getAttribute(sw, "aria-checked")) === "true" && !(await p.locator(`${row("qwen3.5-4b")} .switch`).count()), "installed: a switch, on; not downloaded: none");
  ok(await p.$eval(`${row(B2)} .nm`, (e) => !!e.nextElementSibling && e.nextElementSibling.matches(".help.at-label")), "the switch's ? sits after the name");
  ok(await p.isVisible(`${row(B2)} .prow-st:has-text('Ready')`) && !(await p.isVisible(`${row(B2)} .b-del`)), "on: Ready, no Delete");
  // Off: saved in builtin.off, its files stay (no op), Delete shows
  await p.click(sw);
  ok((await saveWhere(p, (s) => s.builtin.off.includes(B2), "the 2B saved as off")).builtin.off.join() === B2, "off is saved in builtin.off");
  ok(!(await p.isVisible(`${row(B2)} .prow-st`)) && await p.isVisible(`${row(B2)} .b-del`), "off: Delete, no Ready");
  ok(!(await ops(p)).includes("builtinRemove"), "turning it off deletes nothing");
  await p.evaluate(() => document.querySelector(".b-list").scrollIntoView({ block: "center" }));
  await (await p.$(".b-list")).screenshot({ path: path.join(out, "builtin-off.png") });
  // On again: no download, still installed
  await p.click(sw);
  ok((await saveWhere(p, (s) => !s.builtin.off.length, "the 2B saved as on")).builtin.off.length === 0, "on again is saved");
  ok(!(await ops(p)).includes("builtinDownload") && (await p.getAttribute(row(B2), "data-state")) === "installed" && await p.isVisible(`${row(B2)} .prow-st:has-text('Ready')`), "on again needs no download");
  // The add-model dialog shows a model that's off, but it can't be picked; Anthropic's Add model offers the providers
  await p.click(sw);
  await saveWhere(p, (s) => s.builtin.off.includes(B2), "off again");
  await p.click(".models-sec > .btn:has-text('Add model')");
  ok((await p.locator(".modal [role=radiogroup][aria-label='Provider'] .mode-card").count()) > 1, "Anthropic's Add model offers the providers");
  await p.click(".modal .mode-card:has-text('Built-in')");
  await p.waitForSelector(`.modal .pick-list .opt:has-text('Qwen3.5 2B')`);
  ok(await p.$eval(".modal .pick-list .opt:has-text('Qwen3.5 2B')", (o) => o.disabled && o.textContent.endsWith("Off")), "the add-model dialog shows an off model as Off, not to pick");
  await p.click(".modal button:has-text('Cancel')");
  // Delete asks first, then removes the files
  await p.click(`${row(B2)} .b-del`);
  ok((await p.textContent(".modal h2")) === "Delete Qwen3.5 2B?" && (await p.textContent(".modal .modal-body")).trim() === "1.9 GB is freed.", "Delete asks: " + (await p.textContent(".modal")));
  await p.screenshot({ path: path.join(out, "builtin-delete.png") });
  await p.click(".modal button:has-text('Delete')");
  await p.waitForSelector(`${row(B2)} button:has-text('Download')`);
  ok((await ops(p)).includes("builtinRemove"), "Delete removes its files");
  ok((await saveWhere(p, () => true, "the last save")).builtin.off.join() === B2 && await p.evaluate((id) => builtinOff(id), B2), "deleted, it's still off: Rondell never fetches it by itself (builtin::fetch_next)");
  // A download is for using it: it's on again
  await p.click(`${row(B2)} button:has-text('Download')`);
  ok((await saveWhere(p, (s) => !s.builtin.off.length, "on with its download")).builtin.off.length === 0, "a download turns it on");
  await p.close();

  // 2b. Built-in's Add model: no provider choice, no typed name; the catalog's three chat models with their state, only
  // one downloaded and on to pick
  const B4 = "qwen3.5-4b", B08 = "qwen3.5-0.8b";
  const off2 = clone(DEFAULTS);
  off2.builtin = { ...off2.builtin, off: [B2] };
  p = await open({ settings: off2, builtin: { installed: [B4, B2] } }, "page=models", `${row(B4)} .switch`);
  await p.click(".prow[data-prov='builtin']");
  await p.click("#modInsp .models-sec > .btn:has-text('Add model')");
  await p.waitForSelector(".modal .pick-list .opt");
  const picks = () => p.$$eval(".modal .pick-list .opt", (o) => o.map((x) => `${x.querySelector(".grow").textContent}|${x.querySelector(".badge").textContent}|${x.disabled}`).join(", "));
  ok(!(await p.locator(".modal [role=radiogroup][aria-label='Provider']").count()) && !(await p.isVisible(".modal input[placeholder^='Pick one']")), "Built-in's Add model: no provider radios, no model to type");
  ok((await picks()) === "Qwen3.5 4B|Downloaded|false, Qwen3.5 2B|Off|true, Qwen3.5 0.8B|Not downloaded · 0.7 GB|true", "the three chat models with their state: " + (await picks()));
  ok(!(await p.isVisible(".modal p.hint[role='status']")), "no status line under the field");
  await p.click(".modal .pick-list .opt:has-text('Qwen3.5 4B')");
  ok((await p.inputValue(".modal input[maxlength='28']")) === "Qwen3.5 4B" && !(await p.isDisabled(".modal button:has-text('Add model')")), "picked: named as in the catalog, ready to add");
  await p.screenshot({ path: path.join(out, "builtin-add-model.png") });
  await p.click(".modal button:has-text('Add model')");
  ok((await saveWhere(p, (s) => s.models.some((m) => m.provider === "builtin" && m.model === B4), "the 4B saved")) !== null, "the built-in model is saved");
  // Editing it: the same list, no provider choice
  await p.click(`#modInsp .prov-models .lrow:has-text('Qwen3.5 4B')`);
  await p.waitForSelector(".modal .pick-list .opt[aria-selected='true']:has-text('Qwen3.5 4B')");
  ok(!(await p.locator(".modal [role=radiogroup][aria-label='Provider']").count()) && (await p.locator(".modal .pick-list .opt").count()) === 3, "editing a built-in model: its list, no provider choice");
  await p.close();

  // 3. A shared folder's files are for whoever fills it to delete: no Delete
  const shared = clone(DEFAULTS);
  shared.builtin = { modelsDir: "\\\\server\\share\\Models", off: [B2] };
  p = await open({ settings: shared, builtin: { installed: [B2] } }, "page=models", `${row(B2)} .switch`);
  ok((await p.getAttribute(`${row(B2)} .switch`, "aria-checked")) === "false" && !(await p.locator(`${row(B2)} .b-del`).count()), "a shared folder: off, and no Delete");
  await p.close();

  // 4. File search: the embedding model off is turned on there, with no download
  const files = clone(DEFAULTS);
  files.files.on = true;
  files.builtin.off = [E5];
  p = await open({ settings: files, builtin: { installed: [E5] } }, "page=settings&section=files", ".fs-model");
  ok((await p.textContent(".fs-model")) === "Search by meaningTurn on", "File search: Turn on: " + (await p.textContent(".fs-model")));
  await p.click(".fs-model button:has-text('Turn on')");
  ok((await saveWhere(p, (s) => !s.builtin.off.length, "the embedding model on")).builtin.off.length === 0, "Turn on is saved");
  await p.waitForSelector(".fs-model", { state: "detached" });
  ok(!(await ops(p)).includes("builtinDownload"), "Turn on needs no download");
  await p.close();

  // 5. Follow up recent answers: the small model off is turned on there
  const fu = clone(DEFAULTS);
  fu.builtin.off = [B2];
  // the nothing ring's Ask: its answer in the chat panel (the step that follows up)
  const hk = fu.rings.find((r) => r.id === "nothing").pills.find((x) => x.id === "empty_ask");
  hk.steps.find((s) => s.panel).continue = true;
  p = await open({ settings: fu, builtin: { installed: [B2, E5] } }, `page=rings&ring=nothing&edit=${hk.id}`, ".pill-panel .step-main");
  const main = p.locator(".pill-panel .ed-steps > .steps > .step:has(.step-sum:has-text('Chat panel')) .step-main").first();
  if ((await main.getAttribute("aria-expanded")) !== "true") await main.click();
  const fuRow = p.locator(".pill-panel .fu-model");
  await fuRow.waitFor();
  ok((await fuRow.textContent()).includes("Qwen3.5 2B is off.") && await fuRow.locator("button:has-text('Turn on')").isVisible(), "Follow up: Turn on: " + (await fuRow.textContent()));
  await fuRow.locator("button:has-text('Turn on')").click();
  ok((await saveWhere(p, (s) => !s.builtin.off.length, "the 2B on")).builtin.off.length === 0, "Follow up's Turn on is saved");
  await p.waitForSelector(".pill-panel .fu-model", { state: "detached" });
  ok(!(await ops(p)).includes("builtinDownload"), "and needs no download");
  await p.close();

  // 6. An archive's unpacking phase (builtinProgress) shows on its row, with its progress
  p = await open({}, "page=models", `${row("qwen3.5-4b")} button:has-text('Download')`);
  await p.evaluate(() => window.settingsHost({ op: "builtinProgress", model: "qwen3.5-4b", phase: "unpacking", got: 5, total: 10 }));
  ok((await p.textContent(`${row("qwen3.5-4b")} .b-pct`)) === "Unpacking…" && (await p.getAttribute(`${row("qwen3.5-4b")} .progress`, "aria-valuenow")) === "50", "unpacking: its text and progress");
  await p.close();

  // 7. Voice input: its row in the list (the shared builtinRow, a mic tile and a chevron) picks it as a provider's row
  // does; its pane lists the options only while it's installed and on (settings voice: the microphone from op
  // voiceDevices, three switches). Each render carries its label
  const VOICE = "nemotron-3.5-asr-560ms", vrow = row(VOICE), pane = "#modInsp", opts = "#modInsp .grp-rows";
  const label = (t, full) => p.evaluate(([t, full]) => {
    const r = document.querySelector(".b-list").closest("section").getBoundingClientRect();
    const d = document.createElement("div"); d.id = "shotLabel"; d.textContent = t;
    d.style.cssText = (full ? "left:12px;bottom:12px;" : `right:${innerWidth - r.right}px;top:${r.top}px;`) + "position:fixed;z-index:99999;padding:4px 10px;border-radius:6px;background:#000c;color:#fff;font:600 13px sans-serif";
    document.body.append(d);
  }, [t, full]);
  // the list alone, or the window with the pane (full)
  const shot = async (name, t, full) => {
    await p.mouse.move(0, 0);
    await label(t, full);
    const clip = full ? undefined : await p.evaluate(() => {
      const b = document.querySelector(".b-list").closest("section").getBoundingClientRect();
      return { x: b.left - 16, y: b.top - 16, width: b.width + 32, height: b.height + 32 };
    });
    await p.screenshot({ path: path.join(out, name), clip });
    await p.evaluate(() => document.getElementById("shotLabel").remove());
  };
  const center = () => p.evaluate((s) => document.querySelector(s).scrollIntoView({ block: "center" }), vrow);
  const picked = () => p.$eval(vrow, (r) => r.classList.contains("sel"));
  // normalize: the device a string ('default' when none), the switches off unless true
  p = await open({ builtinTick: 1e6 }, "page=models", `${vrow} button:has-text('Download')`);
  const nv = await p.evaluate(() => [normalize({ ...clone(S.defaults), voice: { device: "", hold: 1, chat: true, notes: "yes" } }).voice, normalize({ ...clone(S.defaults), voice: null }).voice]);
  ok(JSON.stringify(nv) === '[{"device":"default","hold":false,"chat":true,"notes":false},{"device":"default","hold":false,"chat":false,"notes":false}]', "normalize voice: " + JSON.stringify(nv));
  // Not installed: Download, its size and licence, a chevron to its pane
  ok((await p.textContent(`${vrow} .nm`)) === "Voice input" && (await p.textContent(`${vrow} .b-meta`)) === "475 MB · OpenMDW-1.1", "the voice row: " + (await p.textContent(vrow)));
  ok((await p.getAttribute(`${vrow} .b-open`, "aria-label")) === "Voice input settings" && !(await picked()), "a chevron button, not picked yet");
  // every row's Download ends on one edge: the others keep the chevron's room
  const dl = await p.$$eval(".b-list > .lrow", (rs) => rs.map((r) => Math.round(r.getBoundingClientRect().right - [...r.querySelectorAll(".btn")].at(-1).getBoundingClientRect().right)));
  ok(dl.length === 5 && new Set(dl).size === 1, "the Download buttons end on one edge: " + dl);
  await center();
  await shot("voice-settings-not-installed.png", "Not installed");
  // Downloading, then unpacking (its archive); Download doesn't pick the row
  await p.click(`${vrow} button:has-text('Download')`);
  await p.waitForSelector(`${vrow} .progress`);
  ok(!(await picked()), "Download only downloads");
  await p.evaluate((id) => window.settingsHost({ op: "builtinProgress", model: id, phase: "unpacking", got: 31, total: 50 }), VOICE);
  await p.waitForFunction((s) => (document.querySelector(s + " .b-pct") || {}).textContent === "Unpacking…", vrow);
  await shot("voice-settings-unpacking.png", "Unpacking");
  // A click on the row picks it: the pane's title, no options while it isn't installed
  await p.click(`${vrow} .nm`);
  ok(await picked() && (await p.textContent(`${pane} .ins-head`)) === "Voice input" && !(await p.locator(opts).count()), "not installed: the pane's title only");
  await p.close();
  // Installed and on, picked: Microphone, Hold to record, Listen when chat opens, Listen when a note opens
  p = await open({ builtin: { installed: [VOICE] } }, "page=models", `${vrow} .switch`);
  await p.click(`${vrow} .switch`);
  ok(!(await picked()), "its switch doesn't pick the row");
  await p.click(`${vrow} .switch`);
  await saveWhere(p, (s) => !s.builtin.off.length, "on again");
  await p.click(`${vrow} .b-open`);
  await p.waitForSelector(`${opts} .dd`);
  ok(await picked(), "the chevron picks it");
  await p.waitForFunction(() => window.__ops.includes("voiceDevices"));
  const labels = await p.$$eval(`${opts} > *`, (e) => e.map((x) => (x.querySelector("label, .lab, .sw-text") || {}).textContent));
  ok(labels.join("|") === "Microphone|Hold to record|Listen when chat opens|Listen when a note opens|Languages", "the options: " + labels);
  ok((await p.textContent(`${opts} .v-langs .c`)) === "German, English", "Languages: the user's it hears, by name");
  ok(await p.$$eval(`${opts} .switch`, (s) => s.length === 3 && s.every((x) => x.getAttribute("aria-checked") === "false" && document.getElementById(x.getAttribute("aria-describedby")))), "three switches, off, each with its help");
  ok((await p.textContent(`${opts} .dd .dd-label`)) === "Default", "the microphone starts at Default");
  await center();
  await shot("voice-settings-installed.png", "Installed and on", true);
  // Off empties the pane, on fills it again
  await p.click(`${vrow} .switch`);
  ok(!(await p.locator(opts).count()) && (await p.textContent(`${pane} .ins-head`)) === "Voice input", "off: the title only");
  await p.click(`${vrow} .switch`);
  await p.waitForSelector(`${opts} .dd`);
  // The list: Default, Communications, then each device by name
  await p.click(`${opts} .dd`);
  await p.waitForSelector(".popup .opt:has-text('Микрофон (USB)')");
  const mics = await p.$$eval(".popup .opt", (e) => e.map((x) => x.textContent.trim()));
  ok(mics.join("|") === "Default|Communications|Микрофон (USB)|Headset Microphone (USB Audio)", "the microphones: " + mics);
  await shot("voice-settings-microphones.png", "Microphones", true);
  await p.click(".popup .opt:has-text('Микрофон (USB)')");
  ok((await saveWhere(p, (s) => s.voice.device !== "default", "the device saved")).voice.device === "{0.0.1.00000000}.{4f1c-usb}", "a device is saved by its id");
  ok((await p.textContent(`${opts} .dd .dd-label`)) === "Микрофон (USB)", "and shows by its name");
  // each switch saves its voice.* setting
  for (const [i, key] of [[0, "hold"], [1, "chat"], [2, "notes"]]) {
    await p.click(`${opts} .switch >> nth=${i}`);
    ok((await saveWhere(p, (s) => s.voice[key] === true, `voice.${key} saved`)).voice[key] === true, `${key} is saved`);
  }
  await p.close();
  // Installed but off: Delete, the pane's title only; on again, a saved device that's gone shows as Default (and stays saved)
  const gone = clone(DEFAULTS);
  gone.builtin.off = [VOICE];
  gone.voice = { device: "{gone}", hold: false, chat: false, notes: false };
  p = await open({ settings: gone, builtin: { installed: [VOICE] } }, "page=models", `${vrow} .switch`);
  ok(await p.isVisible(`${vrow} .b-del`) && !(await p.isVisible(`${vrow} .prow-st`)), "off: Delete, no Ready");
  await p.click(`${vrow} .b-open`);
  ok(!(await p.locator(opts).count()), "off: no options");
  await center();
  await shot("voice-settings-off.png", "Off", true);
  await p.click(`${vrow} .b-del`);
  ok((await p.textContent(".modal h2")) === "Delete Voice input?", "Delete asks first");
  ok((await p.textContent(".modal .modal-body")).trim() === "0.7 GB is freed.", "it frees what's on disk (unpacked, its runtime), not the 475 MB archive: " + (await p.textContent(".modal .modal-body")));
  await p.click(".modal button:has-text('Cancel')");
  await p.click(`${vrow} .switch`);
  await p.waitForSelector(`${opts} .dd`);
  await p.waitForFunction(() => voiceDevs !== null);
  ok((await p.textContent(`${opts} .dd .dd-label`)) === "Default" && (await p.evaluate(() => S.settings.voice.device)) === "{gone}", "a gone device shows as Default");
  await p.close();
  // Languages opens Your languages' check list (System's langsList) in a popup: Windows' until one is picked; a pick saves
  // settings.languages and, once it closes, a fresh status repaints the row
  p = await open({ builtin: { installed: [VOICE] } }, "page=models", `${vrow} .switch`);
  await p.click(`${vrow} .b-open`);
  await p.waitForSelector(`${opts} .v-lang-dd`);
  const lang = `${opts} .v-lang-dd`;
  ok((await p.textContent(lang)) === "German, English" && (await p.getAttribute(lang, "aria-label")) === "Languages: German, English", "none chosen: Windows' (German, English), a named button");
  await center();
  await shot("voice-settings-languages.png", "Languages", true);
  await p.focus(lang);
  await p.keyboard.press("Enter");
  await p.waitForSelector(".popup .langs-list");
  ok((await p.getAttribute(lang, "aria-expanded")) === "true" && (await p.$$(".popup .langs-list .opt")).length === 21, "Enter opens the 21 languages");
  ok((await p.$$eval(".popup .opt[aria-checked='true']", (o) => o.map((x) => x.textContent))).join("|") === "German|English", "Windows' checked");
  ok(await p.evaluate(() => document.activeElement.matches(".popup .opt[data-code='de']")), "focus on the first checked one");
  await p.keyboard.press("ArrowDown");
  ok(await p.evaluate(() => document.activeElement.matches(".popup .opt[data-code='en']")), "the arrows move along it");
  await shot("voice-settings-languages-open.png", "Languages open", true);
  await p.click(".popup .opt:has-text('Spanish')");
  ok((await saveWhere(p, (s) => s.languages.includes("es"), "Spanish saved")).languages.join() === "de,en,es", "a pick saves settings.languages (Windows' kept)");
  ok(await p.isVisible(".popup .langs-list"), "the list stays open for more");
  const before = (await ops(p)).filter((o) => o === "builtinStatus").length;
  await p.keyboard.press("Escape");
  await p.waitForFunction((s) => (document.querySelector(s) || {}).textContent === "German, English, Spanish", lang);
  ok((await ops(p)).filter((o) => o === "builtinStatus").length === before + 1, "closing after a change asks for the status");
  ok(await p.evaluate(() => document.activeElement.matches(".v-lang-dd")), "focus back on the button");
  await p.close();
  // Languages lists only the covered ones; none covered: "None of yours" and no options (voice can't run)
  const langs = clone(DEFAULTS);
  langs.languages = ["de", "is"];
  p = await open({ settings: langs, builtin: { installed: [VOICE] } }, "page=models", `${vrow} .switch`);
  await p.click(`${vrow} .b-open`);
  await p.waitForSelector(`${opts} .dd`);
  ok((await p.textContent(`${opts} .v-langs .c`)) === "German", "a missing language isn't listed");
  await p.close();
  p = await open({ settings: langs, voiceHears: ["en"], builtin: { installed: [VOICE] } }, "page=models", `${vrow} .switch`);
  await p.click(`${vrow} .b-open`);
  await p.waitForSelector(`${opts} .v-langs`);
  ok((await p.$$eval(`${opts} > *`, (e) => e.length)) === 1 && (await p.textContent(`${opts} .v-langs .c`)) === "None of yours", "none covered: Languages only, None of yours");
  await p.click(`${opts} .v-lang-dd`);
  ok(await p.isVisible(".popup .langs-list"), "and it still opens the list");
  await p.close();

  ok(!errors.length, "no page errors: " + errors.join("; "));
  await browser.close();
  console.log(`builtin-off: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
