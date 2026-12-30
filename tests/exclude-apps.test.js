// Apps Rondell stays out of, on the mock host: a ring's "Not in" chip in its trigger's pane (rings[].notApps) and
// Settings → System's Excluded apps (excludedApps), both the apps chip and popup the rules' "in" uses.
// The apps lists use the Run program step's list (op programs): open and installed apps, each with its icon.
// node tests/exclude-apps.test.js [out dir]  (apps-picker-browse.png, ring-exclude-apps.png, settings-excluded-apps.png, full-screen-aside.png)
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, flushSave } = require("./lib/wait");
const { launch } = require("./lib/browser");
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const page = "file://" + path.join(root, "settings", "index.html") + "#still=1";
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });   // (nothing endless moves in these still pages: a frame as soon as the last is drawn)
  const errors = [];
  const open = async (settings) => {
    const p = await browser.newPage({ viewport: { width: 1360, height: 881 } });
    p.on("pageerror", (e) => errors.push(e.message));
    p.__saves = [];
    p.on("console", async (m) => {
      if (m.text().startsWith("[mock host] save")) { const v = await m.args()[1].jsonValue().catch(() => undefined); if (v !== undefined) p.__saves.push(v); }
    });
    await p.addInitScript((o) => { window.rondellMock = o; }, { settings, defaults: clone(DEFAULTS) });
    await p.goto(page);
    await p.waitForSelector(".nav-rings");
    return p;
  };
  // the page saves an edit 400 ms after the change: flushSave saves it now, and the poll waits for the save's console line
  const saved = (p, test) => poll(async () => { await flushSave(p); return p.__saves.filter(test).at(-1); }, { what: "the save the check is about" });
  const ring = (s, id) => s.rings.find((r) => r.id === id);
  // the ops the page posts from now on (window.__posts)
  const spy = (p) => p.evaluate(() => { window.__posts = []; const post = host.post; host.post = (m) => { window.__posts.push(m); post(m); }; });
  const posts = (p) => p.evaluate(() => window.__posts.map((m) => m.op + (m.id ? ":" + m.id : "")));
  const ICON_ASK = "programIcon:c:\\tools\\my app.exe";   // the mock's browsed .exe (rondellMock.appPick), its icon asked by its path
  // the ring's Not in: the pane's "Not in" row (the trigger's sentence opens the pane)
  const notIn = ".when-pane .lrow:has(> .nm:text-is('Not in')) .apps-b";
  const sentence = (p) => p.textContent(".when .when-t");

  // 1. A ring's Not in: its own row under the rules, empty by default; the open apps or a browsed .exe
  let p = await open(clone(DEFAULTS));
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await p.click(".when-edit");
  const row = await p.$eval(".when-pane .when-rule", (e) => [...e.querySelectorAll(".apps-b")].map((x) => x.closest(".lrow").querySelector(":scope > .nm").textContent + ":" + x.textContent));
  ok(row.join() === "App:Any app", "the rule's rows: [Any app] on its App row only, no Not in in it: " + row.join());
  ok((await p.$$(notIn)).length === 1 && (await p.textContent(notIn)) === "None", "one Not in row, None by default");
  ok((await p.getAttribute(notIn, "class")) === "dd inline apps-b", "nothing excluded: the plain dropdown, as the rows above it (no state look of its own)");
  // the rule's own "Any app" (an include field): the Run program step's list, every app with its icon
  await p.click(".when-pane .when-app .apps-b");
  await p.waitForSelector(".popup .dd-list .opt:has-text('Visual Studio Code')");
  const rows = await p.$$eval(".popup .dd-list .opt", (e) => e.map((x) => [x.textContent.trim(), !!x.querySelector("img.pl-ico, svg")]));
  ok(rows.map((r) => r[0]).join() === "Google Chrome,Outlook,Spotify,Terminal,Visual Studio Code" && rows.every((r) => r[1]),
    "the open apps then the installed ones with an exe, each once, each with an icon: " + JSON.stringify(rows));
  ok(await p.$eval(".popup .dd-list .opt:has-text('Outlook') .pl-ico", (i) => i.src.startsWith("data:image/")), "an open app shows its own icon");
  ok(await p.isVisible(".popup .search input") && (await p.$$eval(".popup .opt.foot", (e) => e.map((x) => x.textContent.trim()))).join() === "Browse…,Any app", "a search, then Browse… and the reset (no Type a name…)");
  await p.fill(".popup .search input", "vis");
  ok((await p.$$eval(".popup .dd-list .opt", (e) => e.map((x) => x.textContent.trim()))).join() === "Visual Studio Code", "the search finds an installed app by name");
  await p.fill(".popup .search input", "");
  await p.mouse.move(5, 5);
  await p.screenshot({ path: path.join(out, "ring-apps-picker.png") });
  await p.keyboard.press("Escape");
  await p.click(notIn);
  ok((await p.textContent(".popup .dd-head .dd-sec")) === "Not in these apps" && (await p.$$eval(".popup .opt.foot", (e) => e.map((x) => x.textContent.trim()))).join() === "Browse…,None", "the same popup, its own head and None");
  await p.click(".popup .dd-list .opt:has-text('chrome')");
  let s = await saved(p, (x) => (ring(x, "text").notApps || []).join() === "chrome.exe");
  ok(!!s && s.rules.every((r) => !("apps" in r)), "picking an open app keeps the ring out of it; the rule's own apps stay as they were");
  await p.click(".popup .dd-list .opt:has-text('Terminal')");
  s = await saved(p, (x) => (ring(x, "text").notApps || []).join() === "chrome.exe,windowsterminal.exe");
  ok(!!s, "an open app no step can start (a packaged one) is still picked by its exe");
  await p.click(".popup .dd-list .opt:has-text('Terminal')");
  s = await saved(p, (x) => (ring(x, "text").notApps || []).join() === "chrome.exe");
  ok(!!s, "a second click takes it out");
  await spy(p);
  await p.click(".popup .opt.foot:has-text('Browse…')");
  s = await saved(p, (x) => (ring(x, "text").notApps || []).join() === "chrome.exe,my app.exe");
  ok(!!s && (await posts(p)).includes("appBrowse") && (await p.textContent(notIn)) === "chrome +1", "Browse… asks for an .exe (op appBrowse), the picked one is added by its exe name and the chip counts it");
  const firstRows = () => p.$$eval(".popup .dd-list .opt", (e) => e.slice(0, 2).map((x) => x.textContent.trim() + ":" + x.getAttribute("aria-selected")));
  ok((await firstRows()).join() === "my app:true,Google Chrome:true", "the list stays open, the browsed app checked at the top: " + (await firstRows()).join());
  await p.waitForSelector(".popup .dd-list .opt:has-text('my app') img.pl-ico");
  ok((await posts(p)).includes(ICON_ASK), "its icon is asked by the path it was browsed at (its exe name alone may not be found)");
  await p.mouse.move(5, 5);
  await p.screenshot({ path: path.join(out, "apps-picker-browse.png") });
  await p.keyboard.press("Escape");
  await p.click(notIn);
  ok((await firstRows()).join() === "Google Chrome:true,my app:true", "the picked apps come first, checked; a browsed one by its name");
  await p.mouse.move(5, 5);
  await p.screenshot({ path: path.join(out, "ring-exclude-apps.png") });
  await p.keyboard.press("Escape");
  ok(await p.$eval(notIn, (b) => !!b.querySelector("img.pl-ico")), "the chip leads with the first picked app's icon");
  await p.click(notIn);
  await p.evaluate(() => { window.rondellMock.appPick = null; });
  await p.click(".popup .opt.foot:has-text('Browse…')");
  await p.keyboard.press("Escape");
  ok((await p.textContent(notIn)) === "chrome +1", "a cancelled Browse… leaves the list as it was");
  ok((await p.textContent(notIn)) === "chrome +1" && (await p.getAttribute(notIn, "class")) === "dd inline apps-b", "the dropdown says where, in the one dropdown look");
  ok((await sentence(p)) === "Opens when any text, not in chrome +1", "the sentence says where not: " + (await sentence(p)));
  ok((await p.textContent(".when-pane .when-app .apps-b")) === "Any app", "the rule's chip is still Any app");
  await p.click(notIn);
  await p.click(".popup .opt.foot:has-text('None')");
  s = await saved(p, (x) => !("notApps" in ring(x, "text")));
  ok(!!s && (await p.textContent(notIn)) === "None" && (await sentence(p)) === "Opens when any text", "None takes it back (no notApps saved, as a rule's apps)");

  // A ring with two conditions: one Not in for the ring, in its own row; each rule its own apps (App row) and × (Selected row)
  await p.click(".when-add");
  const lines = await p.$$eval(".when-pane .when-rule", (e) => e.map((x) => [...x.querySelectorAll(".when-app > .c > .apps-c > .apps-b, .when-what > .c > .when-x")].map((c) => c.textContent || c.getAttribute("aria-label")).join("|")));
  ok(lines.length === 2 && lines[0] === "Remove this condition|Any app" && lines[1] === "Remove this condition|Any app", "each rule: its × and its apps: " + JSON.stringify(lines));
  ok((await p.$$(notIn)).length === 1, "still one Not in for the ring");
  await p.close();

  // 2. Settings → System: Excluded apps, a row with the same chip ("None" when empty, kept as [])
  p = await open(clone(DEFAULTS));
  await p.click("#nav .nav-b:has-text('Settings')");
  await p.click("#nav .nav-ring:has-text('System')");
  const exRow = ".lrow:has-text('Excluded apps') .apps-b";
  ok((await p.textContent(exRow)) === "None", "nothing excluded by default");
  await p.click(exRow);
  ok((await p.textContent(".popup .dd-head .dd-sec")) === "Excluded apps", "the popup names the list");
  await p.waitForSelector(".popup .dd-list .opt:has-text('code')");
  ok(await p.$$eval(".popup .dd-list .dd-sec", (e) => e.every((x) => !x.textContent.trim())), "the apps are rows only: no heading in the list");
  await spy(p);
  await p.click(".popup .opt.foot:has-text('Browse…')");
  await p.waitForSelector(".popup .dd-list .opt:has-text('my app')");
  await p.click(".popup .dd-list .opt:has-text('code')");
  s = await saved(p, (x) => (x.excludedApps || []).join() === "my app.exe,code.exe");
  ok(!!s, "browsed and picked apps are saved as exe names");
  await p.click(exRow);
  await p.mouse.move(5, 5);
  await p.screenshot({ path: path.join(out, "settings-excluded-apps.png") });
  await p.keyboard.press("Escape");
  ok((await p.textContent(exRow)) === "my app +1" && (await p.getAttribute(exRow, "class")) === "dd inline apps-b", "the row's dropdown names them");
  // the same dropdown as the page's others (Free memory): one height, on the list's right edge
  const dds = await p.$$eval(".view .sys-card .lrow .r > .dd", (e) => e.map((x) => [Math.round(x.getBoundingClientRect().height), Math.round(x.closest(".lrow").getBoundingClientRect().right - x.getBoundingClientRect().right)].join("/")));
  ok(dds.length === 2 && new Set(dds).size === 1 && dds[0] === "30/12", "Excluded apps is a 30 px dropdown, as Free memory, both 12 px in from the edge: " + dds);
  await p.waitForSelector(exRow + " img.pl-ico");
  const asks = await posts(p);
  ok(asks.includes(ICON_ASK) && !asks.includes("programIcon:my app.exe"), "the chip leads with the browsed app's icon, asked by its path, never its bare name: " + asks.join());
  await p.click(exRow);
  await p.click(".popup .opt.foot:has-text('None')");
  s = await saved(p, (x) => Array.isArray(x.excludedApps) && !x.excludedApps.length);
  ok(!!s && (await p.textContent(exRow)) === "None", "None empties the list, which stays in the file");
  // Step aside in full screen (fullScreenAside): the row right after Excluded apps, on by default, saved off
  const names = await p.$$eval(".sys-card > .lrow .nm", (e) => e.map((x) => x.textContent));
  ok(names[names.indexOf("Excluded apps") + 1] === "Step aside in full screen", "Step aside in full screen comes right after Excluded apps: " + names.join());
  const asideRow = ".sys-card .lrow:has-text('Step aside in full screen')";
  ok(await p.isVisible(`${asideRow} [aria-checked='true']`), "step aside in full screen is on by default");
  await p.click(`${asideRow} button.switch`);
  s = await saved(p, (x) => x.fullScreenAside === false);
  ok(!!s, "turning it off saves fullScreenAside: false");
  ok(await p.evaluate(() => [true, false, undefined, null, 0, "false"].map((v) => normalize({ ...clone(S.defaults), fullScreenAside: v }).fullScreenAside).join()) === "true,false,true,true,true,true", "normalize: fullScreenAside off only when false");
  await p.click(`${asideRow} button.switch`);
  await saved(p, (x) => x.fullScreenAside === true);
  await p.mouse.move(5, 5);
  await p.screenshot({ path: path.join(out, "full-screen-aside.png") });
  await p.close();

  // 3. Old files keep working: none of either, or hand-written names
  const old = clone(DEFAULTS);
  delete old.excludedApps;
  ring(old, "nothing").notApps = ["Steam", " ", "C:\\Games\\Game.EXE"];
  p = await open(old);
  await p.click(".nav-rings .nav-ring:has-text('Nothing selected')");
  await p.click(".when-edit");
  ok((await p.textContent(notIn)) === "steam +1", "a hand-written list reads as exe names");
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.click(".lk .switch-row:has-text('Hide while a ring is open') .switch");
  s = await saved(p, () => true);
  ok(!!s && JSON.stringify(s.excludedApps) === "[]" && ring(s, "nothing").notApps.join() === "steam.exe,game.exe" && !("notApps" in ring(s, "text")), "an older file saves excludedApps [] and the ring's list normalized");
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`exclude-apps: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
