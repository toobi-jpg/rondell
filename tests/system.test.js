// Start with Windows, pill hotkeys, export / import, the "If text…" and "Append to file" steps, against the Settings
// page's mock host and a fake Rondell host: node tests/system.test.js [screenshot dir]
const fs = require("fs");
const os = require("os");
const path = require("path");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, flushSave, answerLeave } = require("./lib/wait");
const { launch } = require("./lib/browser");
const shots = process.argv[2] || path.join(__dirname, "out");
const page = "file://" + path.join(__dirname, "..", "settings", "index.html") + "#still=1";
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const goSection = async (p, name) => { await p.click("#nav .nav-b:has-text('Settings')"); await p.click(`#nav .nav-ring:has-text('${name}')`); };   // Settings → a section
const openStep = async (p, sel) => { const m = p.locator(sel).first(); if ((await m.getAttribute("aria-expanded")) !== "true") await m.click(); };   // the first step opens with the pill
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "rondell-sys-"));

(async () => {
  fs.mkdirSync(shots, { recursive: true });
  const browser = await launch(chromium, { fast: true });   // (nothing endless moves in these still pages: a frame as soon as the last is drawn)
  const errors = [];

  // Mock host: saves show up as "[mock host] save" in the console
  const p = await browser.newPage({ viewport: { width: 1200, height: 900 }, acceptDownloads: true });
  await p.addInitScript((s) => { window.rondellMock = { settings: s }; }, require("./lib/stock-rings").oldStock());
  await p.clock.install();   // time flows as usual; runFor steps the mock host's reply timer at once
  p.on("pageerror", (e) => errors.push(e.message));
  const saves = [];
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] save")) saves.push(await m.args()[1].jsonValue()); });
  // Armed before an action; `await wait()` after it gives the newest save since then that test accepts (the check that follows
  // is about it). The page saves an edit 400 ms after the change: flushSave saves it now.
  const nextSave = (test) => {
    const from = saves.length;
    return () => poll(async () => { await flushSave(p); return saves.slice(from).filter(test).at(-1); }, { what: "the save the check is about" });
  };
  const improveIn = (x) => x.rings.find((r) => r.id === "text").pills.find((q) => q.label === "Improve");
  const shot = async (name) => { await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove())); await p.screenshot({ path: path.join(shots, name) }); };
  await p.goto(page);
  await p.waitForSelector(".nav-rings");

  // Settings → System: Start with Windows and the settings file
  await goSection(p, "System");
  ok(await p.isVisible(".lrow:has-text('Start with Windows') [aria-checked='false']"), "start with Windows is off by default");
  let wait = nextSave((x) => x.startup === true);
  await p.click(".lrow:has-text('Start with Windows') button.switch");
  ok((await wait()).startup === true, "the switch saves startup: true");
  // Keep result on clipboard (keepPasted): off by default, a switch with its ? help, saved; normalize keeps only true
  const keepRow = ".sys-card .lrow:has-text('Keep result on clipboard')";
  ok(await p.isVisible(`${keepRow} [aria-checked='false']`) && /stays on the clipboard/.test(await p.$eval(`${keepRow} .help`, (b) => b.title || b.dataset.tip)),
    "keep result on clipboard is off by default, with its ? help");
  wait = nextSave((x) => x.keepPasted === true);
  await p.click(`${keepRow} button.switch`);
  ok((await wait()).keepPasted === true, "the switch saves keepPasted: true");
  ok(await p.evaluate(() => [true, false, 1, "true", null].map((v) => normalize({ ...clone(S.defaults), keepPasted: v }).keepPasted).join()) === "true,false,false,false,false", "normalize: keepPasted on only when true");
  // Reduce motion (reduceMotion): off by default, a switch with its ? help, saved; normalize keeps only true. It alone
  // reduces motion: Windows' (prefers-reduced-motion) doesn't
  const calmRow = ".sys-card .lrow:has-text('Reduce motion')";
  ok(await p.isVisible(`${calmRow} [aria-checked='false']`) && /Turns off movement/.test(await p.$eval(`${calmRow} .help`, (b) => b.title || b.dataset.tip)),
    "reduce motion is off by default, with its ? help");
  await p.emulateMedia({ reducedMotion: "reduce" });
  ok(!(await p.$eval("html", (e) => e.classList.contains("calm"))), "Windows' reduced motion with the switch off: no html.calm");
  wait = nextSave((x) => x.reduceMotion === true);
  await p.click(`${calmRow} button.switch`);
  ok((await wait()).reduceMotion === true && (await p.isVisible(`${calmRow} [aria-checked='true']`)), "the switch saves reduceMotion: true");
  ok(await p.$eval("html", (e) => e.classList.contains("calm")), "the switch on: html.calm");
  await p.emulateMedia({ reducedMotion: "no-preference" });
  ok(await p.evaluate(() => [true, false, 1, "true", null].map((v) => normalize({ ...clone(S.defaults), reduceMotion: v }).reduceMotion).join()) === "true,false,false,false,false", "normalize: reduceMotion on only when true");
  // Messages stay (noticeMs): the shared segmented control, Short / Normal / Long (800 / 1100 / 3000 ms), Normal the stock
  // one, with its ? help; a pick saves it; normalize takes the nearest (a tie: the longer)
  const noticeRow = ".sys-card .lrow:has(.nm:text-is('Messages stay'))", noticeSeg = `${noticeRow} .seg[aria-label='Messages stay']`;
  ok((await p.$$eval(`${noticeSeg} .seg-b`, (e) => e.map((x) => x.textContent))).join() === "Short,Normal,Long" && (await p.textContent(`${noticeSeg} .seg-b.on`)) === "Normal"
    && /stay on screen/.test(await p.$eval(`${noticeRow} .nm + .help.at-label`, (b) => b.title || b.dataset.tip)) && !(await p.$(`${noticeRow} [title]:not(.help)`)),
    "Messages stay offers Short, Normal (picked) and Long, with its ? help and no row tooltip");
  for (const [name, ms] of [["Long", 3000], ["Short", 800], ["Normal", 1100]]) {
    wait = nextSave((x) => x.noticeMs === ms);
    await p.click(`${noticeSeg} .seg-b:text-is('${name}')`);
    ok((await wait()).noticeMs === ms && (await p.textContent(`${noticeSeg} .seg-b.on`)) === name, `${name} saves noticeMs: ${ms}`);
  }
  ok(await p.evaluate(() => [1100, 800, 3000, 949, 950, 2049, 2050, 500, 60000, "3000", null].map((v) => normalize({ ...clone(S.defaults), noticeMs: v }).noticeMs).join()) === "1100,800,3000,800,1100,1100,3000,800,3000,1100,1100",
    "normalize: noticeMs is the nearest of 800, 1100 and 3000 (a tie: the longer), else 1100");
  // Appearance (appearance): System / Light / Dark right above Messages stay, System the stock one, no ? help; a pick saves it
  // and repaints at once (<html data-appearance>); light's window veil is light (an empty slot's dashed line
  // turns black where the page is light)
  const lookRow = ".sys-card .lrow:has(.nm:text-is('Appearance'))", lookSeg = `${lookRow} .seg[aria-label='Appearance']`;
  const scheme = () => p.evaluate(() => [document.documentElement.dataset.appearance, getComputedStyle(document.querySelector(".app")).backgroundImage.match(/rgba?\([^)]*\)/)[0]].join("|"));
  ok((await p.$$eval(`${lookSeg} .seg-b`, (e) => e.map((x) => x.textContent))).join() === "System,Light,Dark" && (await p.textContent(`${lookSeg} .seg-b.on`)) === "System"
    && !(await p.$(`${lookRow} .help`)) && (await p.$eval(`${lookRow} + .lrow .nm`, (e) => e.textContent)) === "Messages stay" && (await scheme()) === "system|rgba(18, 18, 18, 0.9)",
    "Appearance offers System (picked, dark as this Windows), Light and Dark above Messages stay, no ? help");
  wait = nextSave((x) => x.appearance === "light");
  await p.click(`${lookSeg} .seg-b:text-is('Light')`);
  ok((await wait()).appearance === "light" && (await scheme()) === "light|rgba(236, 236, 234, 0.92)", "Light saves appearance: light and turns the page light: " + await scheme());
  ok(await p.evaluate(() => [getComputedStyle(document.querySelector(".switch .knob")).backgroundColor, tokenColor("--t1"), tokenColor("--ghost-line")].join()) === "rgb(255, 255, 255),#1a1a1a,rgba(0, 0, 0, 0.28)",
    "light: the off knob is white, the ink near-black, an empty ring slot's dashed line black 28 %");
  wait = nextSave((x) => x.appearance === "dark");
  await p.click(`${lookSeg} .seg-b:text-is('Dark')`);
  ok((await wait()).appearance === "dark" && (await scheme()) === "dark|rgba(18, 18, 18, 0.9)", "Dark saves appearance: dark");
  wait = nextSave((x) => x.appearance === "system");
  await p.click(`${lookSeg} .seg-b:text-is('System')`);
  ok((await wait()).appearance === "system", "System saves appearance: system");
  ok(await p.evaluate(() => ["system", "light", "dark", "Light", "auto", 1, null].map((v) => normalize({ ...clone(S.defaults), appearance: v }).appearance).join()) === "system,light,dark,system,system,system,system",
    "normalize: appearance is system, light or dark, else system");
  // On a light Windows (colorScheme light): System follows it, a Dark pick wins over it; the Rings canvas is
  // a desktop, dark on both; the rest follows the page; the theme cards' art stays dark on a light page
  {
    const L = await browser.newPage({ viewport: { width: 1200, height: 900 }, colorScheme: "light" });
    L.on("pageerror", (e) => errors.push(e.message));
    const set = (v) => L.evaluate((v) => { S.settings.appearance = v; applyAppearance(); renderPage(); }, v);
    const look = () => L.evaluate(() => { const m = document.querySelector(".rb-main"), ink = (s) => getComputedStyle(document.querySelector(s)).color;
      return [ink(".app"), getComputedStyle(m).backgroundColor, ink(".when"), tokenColor("--s1", document.querySelector(".ag-wrap .agent .ag-bar")), ink(".ring-stage .rpill")].join("|"); });
    await L.goto(page);
    await L.waitForFunction(() => S.ready);
    await L.waitForSelector(".ag-wrap .agent .ag-bar");
    await L.waitForSelector(".ring-stage .rpill");
    await set("system");
    ok((await look()) === "rgb(26, 26, 26)|rgb(29, 59, 63)|rgb(26, 26, 26)|rgba(255, 255, 255, 0.95)|rgb(237, 235, 231)",
      "System on a light Windows: dark ink, the trigger's row, the builder follow the page, the Rings canvas and its pills dark: " + await look());
    // ...and its pills read: the light ink holds 4.5:1 against the pill's fill (its tint over the photo's brightest part, blurred) in
    // the look's glass and in Flat (no blur). Not in a pill colour of the user's own: that glass shows as it is on a desktop
    const pillContrast = () => L.evaluate(() => {
      const e = document.querySelector(".ring-stage .rpill"), cs = getComputedStyle(e), probe = document.body.appendChild(document.createElement("i"));
      const rgba = (c) => { probe.style.backgroundColor = c; const m = getComputedStyle(probe).backgroundColor.match(/[\d.]+/g).map(Number); return [m[0], m[1], m[2], m[3] ?? 1]; };
      // the fill as drawn: its one-colour gradient layers over its background colour, over the photo where see-through
      const layers = [...cs.backgroundImage.matchAll(/rgba?\([^)]*\)/g)].map((m) => rgba(m[0])).reverse();
      const ink = rgba(cs.color);
      let fill = [186, 180, 161];
      for (const c of [rgba(cs.backgroundColor), ...layers]) fill = [0, 1, 2].map((i) => c[i] * c[3] + fill[i] * (1 - c[3]));
      probe.remove();
      const lum = (c) => { const [r, gg, b] = c.map((v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * gg + 0.0722 * b; };
      const a = lum(ink.slice(0, 3)), b = lum(fill);
      return +((Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05)).toFixed(1);
    });
    const glassCr = await pillContrast();
    await L.evaluate(() => { S.noBlur = true; renderPage(); });
    const flatCr = await pillContrast();
    await L.evaluate(() => { S.noBlur = false; renderPage(); });
    ok(glassCr >= 4.5 && flatCr >= 4.5, `light Rings canvas: the pills' ink holds 4.5:1 on their fill (glass ${glassCr}, Flat ${flatCr})`);
    await set("dark");
    ok((await look()) === "rgb(237, 235, 231)|rgb(29, 59, 63)|rgb(237, 235, 231)|rgba(255, 255, 255, 0.05)|rgb(237, 235, 231)",
      "Dark on a light Windows: light ink, the Rings canvas and its pill builder dark: " + await look());
    await L.goto(page + "&page=settings&section=theme"); await L.reload();   // (a hash-only goto keeps the document)
    await L.waitForFunction(() => S.ready);
    await set("light");
    await L.waitForSelector(".mode-card svg.art.on-dark .a-ink", { state: "attached" });
    const art = await L.$$eval(".mode-card svg.art.on-dark .a-ink", (r) => [r.length, getComputedStyle(r[0]).fill, getComputedStyle(document.querySelector(".app")).color].join("|"));
    ok(/^[1-9]\d*\|rgb\(15, 15, 14\)\|rgb\(26, 26, 26\)$/.test(art), "light: the theme cards' art ink (.a-ink) stays the dark --art on a light page: " + art);
    // the preview's notes panel (the shared component, no faked document) is a native surface: dark on a light page
    const np = await L.$eval(".th-prev .np-panel", (e) => [getComputedStyle(e).colorScheme, getComputedStyle(e.querySelector(".ed > div")).color, !!document.querySelector(".th-prev .tp-doc")].join("|"));
    ok(np === "dark|rgb(237, 235, 231)|false", "light: the Theme preview's notes panel stays dark, no faked document: " + np);
    // Chat panel: the faked document follows the page (white, dark text), the chat panel on it stays dark
    await L.goto(page + "&page=settings&section=answer"); await L.reload();
    await L.waitForFunction(() => S.ready);
    await set("light");
    await L.waitForSelector(".ap-prev .ap-doc");
    const doc = await L.evaluate(() => { const c = (s, k = "color") => getComputedStyle(document.querySelector(s))[k];
      return [c(".ap-doc", "backgroundColor"), c(".ap-tx"), c(".ap-doc .tp-tb i", "backgroundColor"), c(".ap-prev .qs-panel", "colorScheme")].join("|"); });
    ok(doc === "rgb(255, 255, 255)|rgb(85, 83, 78)|rgba(0, 0, 0, 0.18)|dark", "light: the Chat panel's faked document is light, the panel dark: " + doc);
    // Models: a provider's mark with no colour of its own (white from Rondell) has the glyphs' ink on a light page, and stays
    // white on a dark one and on a ring pill, which is dark on both; a coloured one keeps its colour
    await L.goto(page + "&page=models"); await L.reload();
    await L.waitForFunction(() => S.ready);
    const MONO = ["TypeSafe (Jev)", "OpenAI", "xAI", "Moonshot", "Z.ai", "Vercel AI Gateway"];
    for (const mode of ["light", "dark"]) {
      await set(mode);
      if ((await L.getAttribute(".more-b", "aria-expanded")) !== "true") await L.click(".more-b");
      await L.waitForSelector(".more-provs .prow");
      const [fills, glyph, onPill] = await L.evaluate(() => {
        const rp = document.body.appendChild(h("div.rpill", logo("openai")));
        const r = [Object.fromEntries([...document.querySelectorAll(".prow .ico-c svg.logo path")].map((e) => [e.closest(".prow").querySelector(".nm").textContent, getComputedStyle(e).fill])),
          getComputedStyle(document.querySelector(".prow:has(svg.lic) .ico-c")).color, getComputedStyle(rp.querySelector("path")).fill];
        rp.remove();
        return r;
      });
      const want = mode === "light" ? "rgb(84, 84, 84)" : "rgb(255, 255, 255)";
      ok(MONO.every((n) => fills[n] === want) && (mode === "dark" || glyph === want) && fills.Anthropic === "rgb(217, 119, 87)" && onPill === "rgb(255, 255, 255)",
        `${mode}: the white marks read on the Models page (${want}): ` + JSON.stringify({ ...fills, glyph, onPill }));
      await L.screenshot({ path: path.join(shots, `settings-built-providers-${mode}.png`) });
    }
    await L.close();
  }
  // Done sound and Error sound (sounds.done / error): off by default, switches with their ? help; turned on, each is saved
  // and played once (soundPlay with no volume: Rondell plays it at 50 %); normalize keeps only true
  const played = [];
  p.on("console", (m) => { if (m.text().startsWith("[mock host] soundPlay")) played.push(m.text()); });
  for (const [name, k, tip] of [["Done sound", "done", /finishes without an error/], ["Error sound", "error", /stops with an error/]]) {
    const row = `.sys-card .lrow:has-text('${name}')`;
    ok(await p.isVisible(`${row} [aria-checked='false']`) && tip.test(await p.$eval(`${row} .help`, (b) => b.title || b.dataset.tip)), name + " is off by default, with its ? help");
    wait = nextSave((x) => x.sounds[k] === true);
    await p.click(`${row} button.switch`);
    ok((await wait()).sounds[k] === true && played.at(-1) === `[mock host] soundPlay ${k} undefined`, `the switch saves sounds.${k}: true and plays it: ` + played);
  }
  ok(await p.evaluate(() => [{ done: true, error: 1 }, { error: "true" }, true, null].map((v) => JSON.stringify(normalize({ ...clone(S.defaults), sounds: v }).sounds)).join("|"))
    === '{"done":true,"error":false}|{"done":false,"error":false}|{"done":false,"error":false}|{"done":false,"error":false}', "normalize: each sound on only when true");
  // One --s0 list group of 44 px rows, Your languages picked (--sel); the languages are checklist
  // rows (34 px option rows, a 20 px check column showing on the checked ones), --sel on the active row, hover or keys
  const sys = await p.$eval(".sys-card", (g) => { const s = getComputedStyle(g); return [s.backgroundColor, s.borderRadius, [...g.children].map((r) => Math.round(r.getBoundingClientRect().height)).join("/"),
    getComputedStyle(g.querySelector(".lrow.sel")).backgroundColor].join(); });
  ok(sys === "rgba(255, 255, 255, 0.04),12px,44/44/44/44/44/44/44/44/44/44/44,rgba(255, 255, 255, 0.1)", "System is one list group of 44 px rows, Your languages picked: " + sys);
  const ck = await p.$$eval(".langs-list .opt", (os) => os.map((o) => { const c = o.querySelector(".ck"); return [Math.round(o.getBoundingClientRect().height), Math.round(c.getBoundingClientRect().width), o.getAttribute("aria-checked"), getComputedStyle(c.firstElementChild).visibility].join(); }));
  ok(ck.length > 10 && ck.every((x) => /^34,20,(true,visible|false,hidden)$/.test(x)) && ck.filter((x) => x.includes("true")).length >= 1, "the languages are 34 px checklist rows with a 20 px check column: " + ck.slice(0, 3).join(" | "));
  await p.focus(".langs-list .opt >> nth=2");
  await p.keyboard.press("Shift+Tab"); await p.keyboard.press("Tab");   // (from the keyboard: :focus-visible)
  ok(await p.$eval(".langs-list .opt:focus-visible", (o) => getComputedStyle(o).backgroundColor) === "rgba(255, 255, 255, 0.1)", "the active row from the keyboard is --sel");
  const code = await p.evaluate(() => document.activeElement.dataset.code);
  await p.keyboard.press("Space");
  ok(await p.evaluate((c) => document.activeElement.matches(`.langs-list .opt[data-code="${c}"][aria-checked="true"]`), code), "Space checks the language and focus stays on its row");
  await p.keyboard.press("Space");
  ok(await p.evaluate((c) => document.activeElement.matches(`.langs-list .opt[data-code="${c}"][aria-checked="false"]`), code), "and unchecks it, focus still there");
  await p.hover(".langs-list .opt >> nth=4");
  ok(await p.$eval(".langs-list .opt:hover", (o) => getComputedStyle(o).backgroundColor) === "rgba(255, 255, 255, 0.1)", "and the hovered one");
  await p.locator(".sys-card >> nth=0").scrollIntoViewIfNeeded();
  await shot("system-settings-system.png");
  await goSection(p, "Backup");
  ok(await p.isVisible(".sys-card button:has-text('Export…')") && await p.isVisible(".sys-card button:has-text('Import…')"), "export and import buttons");

  // A pasted key never goes into an export
  await p.click("#nav >> text=Models");
  await p.click(".prow:has-text('Anthropic')");
  await p.click("#modInsp .seg-b:has-text('Paste')");
  wait = nextSave((x) => x.providers.anthropic.key.startsWith("mock-encrypted:"));
  await p.fill("#modInsp input[type=password]", "sk-ant-SECRET");
  await wait();
  await p.clock.runFor(150);   // the mock host's "saved" reply (40 ms) with the encrypted key reaches the page
  await goSection(p, "Backup");
  const [dl] = await Promise.all([p.waitForEvent("download"), p.click(".sys-card button:has-text('Export…')")]);
  const exported = fs.readFileSync(await dl.path(), "utf8");
  const ex = JSON.parse(exported);
  ok(!exported.includes("SECRET") && !exported.includes("mock-encrypted") && ex.providers.anthropic.key === "" && !("plainKey" in ex.providers.anthropic), "export leaves the API keys out");
  ok(ex.providers.anthropic.keySource === "paste" && ex.startup === true && Array.isArray(ex.rings) && ex.rules.every((r) => !("values" in r) || r.when === "contains"), "export is the saved settings shape");
  await p.waitForSelector(".toast:has-text('Exported to')");

  // Import: confirm, then it replaces the settings and keeps the key saved here
  const imp = JSON.parse(exported);
  imp.rings.push({ id: "imp", name: "Imported", tap: "ring", pills: [{ id: "imp_p", label: "Notes", slot: "left", hotkey: "^!n",
    steps: [{ type: "if", source: "selection", test: "link", yesSteps: [{ type: "stop" }] }, { type: "append", file: "Notes.md", text: "{selection}", stamp: true }] }] });
  imp.rules.push({ id: "r_imp", when: "regex", pattern: "^notes", ring: "imp" });
  const impFile = path.join(tmp, "import.json");
  fs.writeFileSync(impFile, "\uFEFF" + JSON.stringify(imp));
  let [fc] = await Promise.all([p.waitForEvent("filechooser"), p.click(".sys-card button:has-text('Import…')")]);
  await fc.setFiles(impFile);
  await p.waitForSelector(".modal h2:has-text('Import “import.json”?')");
  wait = nextSave((x) => x.rings.some((r) => r.id === "imp"));
  await p.click(".modal .btn:has-text('Import')");
  const after = await wait();
  ok(after.rings.some((r) => r.id === "imp") && after.rings.find((r) => r.id === "imp").pills[0].hotkey === "^!n", "import saves the file's rings, pill hotkeys included");
  ok(after.providers.anthropic.key.startsWith("mock-encrypted:"), "import keeps the key saved here");
  ok(await p.isVisible(".toast:has-text('Imported import.json')"), "import says so");
  const bad = path.join(tmp, "bad.json");
  fs.writeFileSync(bad, "{ nope");
  [fc] = await Promise.all([p.waitForEvent("filechooser"), p.click(".sys-card button:has-text('Import…')")]);
  await fc.setFiles(bad);
  await p.waitForSelector(".toast:has-text(\"Couldn't import\")");
  ok(!(await p.isVisible(".modal")), "a broken file is refused without a dialog");

  // Pill shortcut: a key the global ring or another pill has is shown as taken, not refused
  await p.click("#nav >> text=Rings");
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await p.click(".rpill:has-text('Improve')");
  await p.waitForSelector(".pp-hk");
  const gone = () => p.click(".pp-hk .keychip[data-combo] .icon-btn");
  await p.click(".pp-hk .keys button:has-text('Key')");
  await p.keyboard.press("Control+Space");
  await p.waitForSelector(".pp-hk .keychip.bad");   // a recorded key is added once the probe answers
  ok((await p.$$eval(".pp-hk .help.warn[aria-label='Key clash']", (m) => m.filter((b) => !b.hidden).map((b) => b.title || b.dataset.tip).join("|"))).includes("Global uses this") && (await p.isVisible(".pp-hk .keychip.bad")), "a global hotkey is shown as taken");
  await gone();
  await p.click(".pp-hk .keys button:has-text('Key')");
  await p.keyboard.press("Control+Alt+KeyN");
  await p.waitForSelector(".pp-hk .keychip.bad");
  ok((await p.$$eval(".pp-hk .help.warn[aria-label='Key clash']", (m) => m.filter((b) => !b.hidden).map((b) => b.title || b.dataset.tip).join("|"))).includes("Notes uses this"), "another pill's hotkey is shown as taken");
  await gone();
  ok(!(await p.$$eval(".pp-hk .help.warn", (m) => m.filter((b) => !b.hidden).map((b) => b.title || b.dataset.tip).join("|"))), "and the warning goes with the key");
  await p.click(".pp-hk .keys button:has-text('Key')");
  wait = nextSave((x) => improveIn(x).hotkey === "^!i");
  await p.keyboard.press("Control+Alt+KeyI");
  let s = await wait();
  const improve = () => improveIn(s);
  ok(improve().hotkey === "^!i", "the pill saves its hotkey");
  ok((await p.textContent(".pp-hk .keychip")).replace(/\s/g, "") === "Ctrl+Alt+I" && !(await p.isVisible(".pp-hk .keys button:has-text('Key')")), "one hotkey per pill");
  await shot("system-pill-hotkey.png");

  // If text…
  await p.click(".pill-panel .add-step");
  await p.click(".step-pick .sc-main:has-text('If…')");
  const ifStep = ".pill-panel .step:last-child";
  ok((await p.getAttribute(`${ifStep} .step-sum .step-warn`, "aria-label")) === "No words", "new If text step asks for words: " + (await p.textContent(`${ifStep} .step-sum`)));
  await p.fill(".insp .ci-in", "http");
  wait = nextSave((x) => (improveIn(x).steps.at(-1).values || [])[0] === "http");
  await p.keyboard.press("Enter");
  s = await wait();
  let st = improve().steps.at(-1);
  ok(st.type === "if" && st.test === "contains" && st.values[0] === "http" && !("yes" in st) && !("no" in st), "If text step shape: no outcomes");
  await p.click(".insp .step-body .dd >> nth=1");
  await p.click(".popup .opt:has-text('is longer than')");
  wait = nextSave((x) => improveIn(x).steps.at(-1).n === 500);
  await p.fill(".insp .if-n input", "500");
  s = await wait();
  st = improve().steps.at(-1);
  ok(st.test === "longer" && st.n === 500 && !(await p.$(".insp label:text-is('If yes'), .insp label:text-is('If no'), .insp label:has-text('Message if')")), "longer than; no outcomes to choose");
  ok((await p.textContent(`${ifStep} .step-sum`)) === "If · AI answer is longer than 500 characters", "nothing left to choose: the card reads its condition (added after Improve, it tests the AI answer)");
  await p.locator(ifStep).scrollIntoViewIfNeeded();
  await shot("system-if-step.png");
  await openStep(p, `${ifStep} .step-main`);

  // Append to file, and the Sticky note recipe (a Note step)
  await p.click(".pill-panel .add-step");
  await p.click(".step-pick .sc-main:has-text('Append to file')");
  const ap = ".pill-panel .step:last-child";
  ok((await p.textContent(`${ap} .step-sum`)) === "Append to file · Notes.md", "append step card: its file");
  wait = nextSave((x) => improveIn(x).steps.at(-1).file === "Journal\\{date}.md");
  await p.fill(".insp .field:has(> label:text-is('File')) .tpl-edit", "Journal\\{date}.md");
  await wait();
  wait = nextSave((x) => { const a = improveIn(x).steps.at(-1); return a.type === "append" && !a.stamp; });
  await p.click(".insp .switch-row:has-text('Add the date and time') .switch");
  s = await wait();
  st = improve().steps.at(-1);
  ok(st.type === "append" && st.file === "Journal\\{date}.md" && st.text === "{s1.answer}" && !st.stamp, "append step shape (added after Improve, it appends the AI answer)");
  await p.locator(ap).scrollIntoViewIfNeeded();
  await shot("system-append-step.png");

  await p.click(".ed-back");
  await p.click(".sc-main:has-text('Sticky note')");
  await p.click(".toast:last-child .btn:has-text('Edit')");
  await p.waitForSelector(".pill-panel .step-sum");
  const noteSum = await p.textContent(".pill-panel .step-sum");
  ok((await p.inputValue("#pillName")) === "Note" && noteSum === "Note · Adds the selected text", "Sticky note recipe makes a Note step: " + noteSum);

  // Settings → Media (not on Shortcuts): the default player picker (mock host: Chrome and Spotify have sound,
  // each with its icon; Browse… gives MusicBee), the volume's keys as chips, its step, look and tick
  await p.click("#nav >> text=Shortcuts"); await answerLeave(p);
  ok(!(await p.$("#view .player-b, #view .insp")) && !(await p.isVisible("#view h3:text-is('Music')")), "Shortcuts has no player and no Music group");
  const hk = await p.$eval("#view .sc-card:has(h3:text-is('Global')) .keychip[data-combo]", (x) => [...x.querySelector(".kc-t").childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent));
  await p.click("#nav >> text=Settings");
  await p.click("#nav .nav-ring:has-text('Media')");
  ok((await p.textContent(".page-head h2")) === "Media" && (await p.$$eval(".md-card .lrow .nm", (e) => e.map((x) => x.textContent))).join() === "Default player,Volume,Volume step,Volume look,Overlay time,Show song,Brightness,Brightness step",
    "Media: Default player, Volume, Volume step, Volume look, Overlay time, Show song, Brightness, Brightness step (the card is its own song look)");
  ok((await p.$$eval(".md-card .lrow, .insp", (e) => e.map((x) => x.querySelector("p.hint, small, [title^='Hold'], [title^='Volume, play']")).filter(Boolean).length)) === 0, "no hint lines");
  const hold = await p.$eval(".md-hold", (e) => [e.textContent.replace(/\s+/g, " ").trim(), [...e.querySelectorAll(".keychip")].flatMap((x) => [...x.querySelector(".kc-t").childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent))]);
  ok(hk.length && hold[1].join() === hk.join() && hold[0].startsWith("Hold") && hold[0].endsWith("+ scroll"), "the volume's keys: Hold, the hotkey as key chips, + scroll: " + JSON.stringify(hold) + " / " + hk);
  ok((await p.textContent(".insp .gh")) === "Volume sound" && (await p.textContent(".insp .lk-snd .chip[aria-checked='true']")).trim() === "Tick" &&
    (await p.$$eval(".insp .lk-snd .chip", (e) => e.map((x) => x.textContent.trim()))).join() === "Off,Tock,Click,Klonk,Clink,Tick,Deep", "the volume sound: Off and the six, Tick by default");
  // One --s0 list group of 44 px rows with a hairline from x 12; the sounds are the shared .chip
  // (28 px, radius 8, --s4, the picked one the accent); Volume and its bare ▶ are an inspector group
  const lg = await p.$eval(".md-card", (g) => { const s = getComputedStyle(g), r = g.children[1], rs = getComputedStyle(r);
    return [s.backgroundColor, s.borderRadius, [...g.children].every((x) => x.matches(".lrow") && Math.round(x.getBoundingClientRect().height) >= 44), rs.paddingLeft, rs.backgroundPositionX].join(); });
  ok(lg === "rgba(255, 255, 255, 0.04),12px,true,12px,12px", "Media is one list group: --s0, radius 12, 44 px rows, padding 12, a hairline from x 12: " + lg);
  const chip = await p.$$eval(".insp .lk-snd .chip", (cs) => cs.map((c) => { const s = getComputedStyle(c); return [Math.round(c.getBoundingClientRect().height), s.borderRadius, s.backgroundColor, s.fontWeight].join(); }));
  ok(chip.filter((c) => c === "28,8px,rgb(238, 234, 227),600").length === 1 && chip.filter((c) => c === "28,8px,rgba(255, 255, 255, 0.09),600").length === 6, "the sounds are 28 px .chips: --s4, the picked one the accent: " + chip.join(" | "));
  const vg = await p.$eval(".insp .grp-rows", (g) => { const s = getComputedStyle(g), r = g.firstElementChild; return [s.backgroundColor, s.borderRadius, r.matches(".lk-vol"), Math.round(r.getBoundingClientRect().height),
    !!r.querySelector("input[type=range]"), r.querySelector("button.icon-btn[aria-label='Play']") && getComputedStyle(r.querySelector("button.icon-btn")).backgroundColor].join(); });
  ok(vg === "rgba(0, 0, 0, 0),0px,true,44,true,rgba(0, 0, 0, 0)", "Volume, its slider and a bare ▶ are one flat list in the pane: " + vg);
  // Overlay time (media.overlayMs): the shared slider in seconds, 0.9 s by default; a move saves it; normalize keeps it
  // 500–5000 ms in steps of 100 (store.rs overlay_ms)
  const overlayRow = ".md-card .lrow:has(label:text-is('Overlay time'))";
  ok((await p.textContent(`${overlayRow} output`)) === "0.9 s" && (await p.getAttribute(`${overlayRow} input[type=range]`, "aria-valuetext")) === "0.9 seconds"
    && await p.$eval(`${overlayRow} label`, (l) => l.control && l.control.type === "range" && !l.title && l.nextElementSibling.matches(".help.at-label") && /after the last change/.test(l.nextElementSibling.title)), "Overlay time shows 0.9 s, its label names the slider and its ? says what it is");
  wait = nextSave((x) => x.media.overlayMs === 2500);
  await p.$eval(`${overlayRow} input`, (i) => { i.value = "2500"; i.dispatchEvent(new Event("input", { bubbles: true })); });
  ok((await wait()).media.overlayMs === 2500 && (await p.textContent(`${overlayRow} output`)) === "2.5 s", "moving it saves media.overlayMs: 2500, shown as 2.5 s");
  ok(await p.evaluate(() => [900, 1440, 1450, 100, 60000, "2000", null].map((v) => normalize({ ...clone(S.defaults), media: { ...S.defaults.media, overlayMs: v } }).media.overlayMs).join()) === "900,1400,1500,500,5000,900,900",
    "normalize: media.overlayMs is 500–5000 ms in steps of 100, else 900");
  await shot("settings-media.png");
  // Brightness: Off by default (only the key's choice); with a key: Hold, the hotkey, + that key + scroll
  const bright = async () => p.$eval(".md-card .lrow:has(> .nm:text-is('Brightness')) .md-hold", (e) => [e.textContent.replace(/\s+/g, " ").trim(), [...e.querySelectorAll(".keychip")].flatMap((x) => [...x.querySelector(".kc-t").childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent))]);
  let br = await bright();
  ok(br[0] === "Off" && !br[1].length && (await p.inputValue(".md-card .lrow:has(> .nm:text-is('Brightness step')) input")) === "5",
    "brightness off by default, only the key's choice; a 5 % step: " + JSON.stringify(br));
  wait = nextSave((x) => x.media.brightnessWheel === "shift");
  await p.click(".md-card .lrow:has(> .nm:text-is('Brightness')) .dd");
  await p.click(".popup .opt:has(.grow:text-is('Shift'))");
  ok((await wait()) && (br = await bright()) && br[1].join() === hk.join() && br[0].startsWith("Hold") && br[0].endsWith("+Shift+ scroll"), "brightness with Shift: Hold, the hotkey, + Shift + scroll: " + JSON.stringify(br));
  await shot("settings-media-brightness.png");
  wait = nextSave((x) => x.media.brightnessWheel === "ctrl");
  await p.click(".md-card .lrow:has(> .nm:text-is('Brightness')) .dd");
  await p.click(".popup .opt:has(.grow:text-is('Ctrl'))");
  ok((await wait()) && (await bright())[0].endsWith("+Ctrl+ scroll"), "brightness with Ctrl");
  ok((await p.textContent(".player-b")).trim() === "Now playing", "the player is now playing by default");
  await p.click(".player-b");
  await p.waitForSelector(".popup .opt:has-text('Google Chrome')");
  ok(await p.isVisible(".popup .opt[aria-selected='true']:has-text('Now playing')") && await p.isVisible(".popup .opt:has-text('Windows volume')") &&
    (await p.getAttribute(".popup .opt:has-text('Spotify')", "title")) === "spotify.exe" && await p.isVisible(".popup .opt.foot:has-text('Browse…')"),
    "the picker: now playing (picked), the Windows volume, the apps with sound (the exe in the tooltip) and Browse…");
  ok(await p.$$eval(".popup .dd-sec", (e) => e.length === 1 && !e[0].textContent), "rows only: the apps follow a hairline, no heading");
  ok(await p.$$eval(".popup .dd-list .opt", (os) => os.map((o) => { const i = o.querySelector(".opt-ico > *"); return i && (i.tagName === "IMG" ? "img:" + i.getAttribute("src").slice(0, 18) : "glyph"); }).join()) ===
    "glyph,glyph,img:data:image/svg+xml,img:data:image/svg+xml", "every row has an icon: a glyph for now playing and the Windows volume, the exe's own for an app");
  ok(await p.$$eval(".popup .dd-list .opt .opt-ico", (e) => e.every((x) => { const r = x.getBoundingClientRect(), i = x.firstElementChild.getBoundingClientRect(); return Math.round(r.width) === 20 && Math.round(i.width) === (x.querySelector("img") ? 20 : 16) && Math.round(x.parentElement.getBoundingClientRect().height) === 34; })), "the icon column is 20 px (an app's icon 20, a glyph 16), the rows 34");
  ok(await p.$eval(".popup", (e) => { const s = getComputedStyle(e); return s.backgroundColor === "rgb(35, 35, 35)" && s.backdropFilter === "none" && s.backgroundImage === "none"; }),
    "the popup is the opaque --pop pane, no glow (no blur without a GPU)");
  await shot("media-picker-icons.png");
  await shot("system-player.png");
  wait = nextSave((x) => x.media.player === "chrome.exe");
  await p.click(".popup .opt:has-text('Google Chrome')");
  const pk = await wait();   // (a save of the pill added just before may still be on its way: only one with the player counts)
  ok(pk && pk.media.player === "chrome.exe" && (await p.textContent(".player-b")).trim() === "Google Chrome", "an app with sound is picked by its exe: " + (pk && pk.media.player) + " / " + (await p.textContent(".player-b")));
  await p.click(".player-b");
  wait = nextSave((x) => x.media.player === "musicbee.exe");
  await p.click(".popup .opt.foot:has-text('Browse…')");
  ok((await wait()).media.player === "musicbee.exe" && (await p.textContent(".player-b")).trim() === "Musicbee", "Browse… picks a program by its exe");
  await p.click(".player-b");
  await p.waitForSelector(".popup .opt:has-text('Google Chrome')");
  ok(await p.isVisible(".popup .opt[aria-selected='true']:has-text('Musicbee')"), "a picked app without sound stays listed");
  ok(await p.waitForSelector(".popup .opt[aria-selected='true'] .opt-ico img", { timeout: 3000 }).then(() => true, () => false) && await p.isVisible(".player-b img.pl-ico"),
    "and keeps its own icon in the list and on the trigger (mediaApps' icons for the wanted apps)");
  ok((await p.getAttribute(".player-b", "title")) === null, "the trigger's tooltip is put away while its list is open");
  wait = nextSave((x) => x.media.player === "system");
  await p.click(".popup .opt:has-text('Windows volume')");
  ok((await wait()).media.player === "system" && (await p.textContent(".player-b")).trim() === "Windows volume", "the Windows volume");
  ok((await p.getAttribute(".player-b", "title")) === "Default player" && await p.$eval(".player-b .dd-label", (l) => getComputedStyle(l).color === getComputedStyle(l.closest(".lrow").querySelector(".nm")).color),
    "its tooltip is back once the list closes, and the picked player reads as the row's name does (not the row's quiet meta)");
  // The volume look: Card (the default: the song card with its level line), Round or Bar
  const look = '.seg[aria-label="Volume look"]';
  ok((await p.textContent(`${look} .seg-b.on`)).trim() === "Card" && (await p.$$eval(`${look} .seg-b`, (e) => e.map((x) => x.textContent.trim()))).join() === "Card,Round,Bar", "the volume look is the card by default, then Round and Bar");
  wait = nextSave((x) => x.media.volumeLook === "bar");
  await p.click(`${look} .seg-b:has-text('Bar')`);
  ok((await wait()).media.volumeLook === "bar" && (await p.textContent(`${look} .seg-b.on`)).trim() === "Bar", "the bar is picked and saved");
  await p.locator(look).scrollIntoViewIfNeeded();
  await shot("system-volume-look.png");
  wait = nextSave((x) => x.media.volumeLook === "round");
  await p.click(`${look} .seg-b:has-text('Round')`);
  ok((await wait()).media.volumeLook === "round" && await p.isVisible('.md-card .lrow:has-text("Song look")'), "round, and its Song look row shows");
  // The song on a track change: shown by default, as a pill (of three); its look is listed only while it shows
  const song = '.md-card .lrow:has-text("Show song") button.switch', songLook = '.seg[aria-label="Song look"]';
  ok((await p.getAttribute(song, "aria-checked")) === "true" && (await p.textContent(`${songLook} .seg-b.on`)).trim() === "Pill" && (await p.locator(`${songLook} .seg-b`).count()) === 3,
    "Show song is on by default and Song look shows Pill, of three");
  ok(await p.$eval(song, (b) => { const l = document.getElementById(b.getAttribute("aria-labelledby")); return !!l && l.textContent === "Show song"; }), "the switch is labelled by its row's name");
  await p.locator(songLook).scrollIntoViewIfNeeded();
  await p.mouse.move(0, 0);
  await shot("settings-media-song.png");
  wait = nextSave((x) => x.media.songLook === "card");
  await p.click(`${songLook} .seg-b:has-text('Card')`);
  ok((await wait()).media.songLook === "card" && (await p.textContent(`${songLook} .seg-b.on`)).trim() === "Card", "Card is picked and saved");
  wait = nextSave((x) => x.media.showSong === false);
  await p.click(song);
  ok((await wait()).media.showSong === false && (await p.locator(songLook).count()) === 0 && (await p.locator('.md-card .lrow:has-text("Song look")').count()) === 0,
    "Show song off is saved and the Song look row goes");
  wait = nextSave((x) => x.media.showSong === true);
  await p.click(song);
  ok((await wait()).media.showSong === true && await p.isVisible('.md-card .lrow.fade-in:has-text("Song look")') && (await p.textContent(`${songLook} .seg-b.on`)).trim() === "Card",
    "on again brings the row back (fading in), still on Card");
  ok((await p.$$eval(".md-card .lrow .nm", (e) => e.map((x) => x.textContent))).join() === "Default player,Volume,Volume step,Volume look,Overlay time,Show song,Song look,Brightness,Brightness step",
    "the row comes back under Show song, above Brightness");
  wait = nextSave((x) => x.media.volumeLook === "card");
  await p.click(`${look} .seg-b:has-text('Card')`);
  ok((await wait()).media.volumeLook === "card" && (await p.locator(songLook).count()) === 0, "the card again: no Song look row (the card is its own)");
  // The volume sound: picked and saved, Off too
  wait = nextSave((x) => x.media.volumeSound.sound === "klonk");
  await p.click(".insp .lk-snd .chip:has-text('Klonk')");
  ok((await wait()).media.volumeSound.sound === "klonk", "another volume sound is saved");
  wait = nextSave((x) => x.media.volumeSound.sound === "off");
  await p.click(".insp .lk-snd .chip:has-text('Off')");
  ok((await wait()).media.volumeSound.sound === "off" && await p.isDisabled(".insp .lk-vol .icon-btn"), "Off is saved, ▶ is off");
  // The key chip goes to Shortcuts
  await p.click(".md-hold .keychip");
  ok((await p.textContent(".page-head h2")) === "Shortcuts", "the volume's key chip opens Shortcuts");

  // A media step's own player: the default player until one is picked, which its card names
  await p.click("#nav >> text=Rings");
  await p.click("#nav .nav-ring:has-text('Nothing selected')");
  await p.click(".ring-stage .rpill[data-id='empty_next']");   // (icon only, no label of its own)
  await p.waitForSelector(".pill-panel .step-sum");
  await p.click(".pill-panel .step-main:has-text('Next track')");
  ok((await p.textContent(".insp .player-b")).trim() === "Default player", "a media step uses the default player");
  await p.click(".insp .player-b");
  await p.waitForSelector(".popup .opt:has-text('Spotify')");
  ok(await p.isVisible(".popup .opt[aria-selected='true']:has-text('Default player')") && (await p.getAttribute(".popup .opt[aria-selected='true']", "title")) === "Windows volume", "Default player first, the default in its tooltip");
  const nextStep = (x) => x.rings.flatMap((r) => r.pills).find((q) => q.id === "empty_next").steps[0];
  wait = nextSave((x) => nextStep(x).player === "spotify.exe");
  await p.click(".popup .opt:has-text('Spotify')");
  let ns = await wait();
  ok(nextStep(ns).player === "spotify.exe" && (await p.textContent(".pill-panel .step-sum")) === "Control the music · Next track", "a picked player is the step's own (the card names only the action): " + JSON.stringify(nextStep(ns)));
  await shot("media-step-player.png");
  await p.click(".insp .player-b");
  wait = nextSave((x) => !("player" in nextStep(x)));
  await p.click(".popup .opt:has-text('Default player')");
  ns = await wait();
  ok(!("player" in nextStep(ns)) && (await p.textContent(".insp .player-b")).trim() === "Default player", "Default player again: no player on the step");
  await p.click("#nav >> text=Shortcuts");

  // A global hotkey a pill already has is shown as taken, not refused (and removing it clears the warning)
  const anyCard = "#view .sc-card:has(h3:text-is('Global'))";
  await p.click(`${anyCard} .keys button[aria-label='Add another key']`);
  await p.keyboard.press("Control+Alt+KeyI");
  ok((await p.$$eval(`${anyCard} .help.warn[aria-label='Key clash']`, (m) => m.filter((b) => !b.hidden).map((b) => b.title || b.dataset.tip).join("|"))).includes("Improve uses this"), "global hotkeys check the pills");
  await p.click(`${anyCard} .keychip[data-combo='^!i'] .icon-btn`);
  ok(!(await p.$$eval(`${anyCard} .help.warn`, (m) => m.filter((b) => !b.hidden).map((b) => b.title || b.dataset.tip).join("|"))), "removed: no warning");
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));

  // Rondell host: the page sends export / import ops and the tray's Start with Windows reaches an open page
  const q = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  q.on("pageerror", (e) => errors.push(e.message));
  await q.addInitScript(() => {
    window.__posts = [];
    const settings = { version: 2, startup: false, providers: { anthropic: { keySource: "paste", env: "", key: "DPAPI-BLOB" } }, models: [], rings: [], rules: [] };
    window.ipc = { postMessage: (t) => {
      const m = JSON.parse(t);
      window.__posts.push(m);
      const reply = (r) => setTimeout(() => window.settingsHost(r), 10);
      if (m.op === "load") reply({ op: "loaded", settings: window.__file || settings, defaults: null, env: [], monitors: [], icons: {} });
      if (m.op === "save") reply({ op: "saved", ok: true });
      if (m.op === "export") reply({ op: "exported", ok: true, path: "C:\\Users\\me\\Rondell settings.json" });
      if (m.op === "import") reply({ op: "imported", ok: true, name: "other.json", settings: { hotkeys: ["^F9"], rings: [{ id: "x", name: "X", pills: [] }], rules: [{ when: "text", ring: "x" }], providers: { anthropic: { keySource: "paste", key: "" } } } });
    } };
  });
  await q.goto(page + "&page=settings&section=backup");
  await q.waitForSelector(".sys-card");
  await q.click(".sys-card button:has-text('Export…')");
  await q.waitForSelector(".toast:has-text('Exported to Rondell settings.json')");
  const exp = (await q.evaluate(() => window.__posts)).find((m) => m.op === "export");
  ok(exp && exp.settings.providers.anthropic.key === "" && !JSON.stringify(exp).includes("DPAPI-BLOB"), "export op carries no key");
  await q.click(".sys-card button:has-text('Import…')");
  await q.click(".modal .btn:has-text('Import')");
  await poll(async () => { await flushSave(q); return q.evaluate(() => window.__posts.some((m) => m.op === "save" && m.settings.hotkeys[0] === "^F9")); }, { what: "the import's save with hotkeys[0] ^F9" });
  const imported = (await q.evaluate(() => window.__posts)).filter((m) => m.op === "save").at(-1).settings;
  ok(imported.providers.anthropic.key === "DPAPI-BLOB" && imported.rings[0].id === "x" && imported.startup === false, "import through the host keeps the key");
  await q.evaluate(() => { window.__file = { version: 2, startup: true, providers: {}, models: [], rings: [], rules: [] }; window.settingsHost({ op: "loaded", settings: window.__file }); });
  await goSection(q, "System");
  ok(await q.isVisible(".lrow:has-text('Start with Windows') [aria-checked='true']"), "the tray's change shows in an open window");
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));

  await browser.close();
  fs.rmSync(tmp, { recursive: true, force: true });
  console.log(n + " checks passed");
})();
