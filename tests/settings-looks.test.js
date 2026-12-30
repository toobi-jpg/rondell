// Settings on the mock host: named looks (settings looks; docs/native-ui.md Themes and glass). The look a pill wears
// (lookOf = pure.rs look_id, tests/fixtures/look-resolve.json), normalize, Settings → Theme's Look (Global, New look…,
// the look's own values, Name, Used by, Delete look), Edit ring's Look row and its Edit looks…, the pill editor's Look
// row, and the Rings page's ring and pills in their looks. node tests/settings-looks.test.js [out dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const { goSection, editTab } = settingsPage;
const { settled } = require("./lib/wait");
const root = path.join(__dirname, "..");
const out = process.argv[2] || path.join(__dirname, "out");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// 1. lookOf and pure.rs look_id read one file: the pill's look, else its ring's, else Global; an unknown id is unset
const js = require("./lib/settings-source")();
const lookOf = new Function(js.slice(js.indexOf("function lookOf"), js.indexOf("/* A look's theme")) + "; return lookOf;")();
const fx = JSON.parse(fs.readFileSync(path.join(root, "tests", "fixtures", "look-resolve.json"), "utf8"));
for (const c of fx.cases) ok(lookOf(c.pill, c.ring, (id) => fx.looks.includes(id)) === c.want, "lookOf " + JSON.stringify(c));
// 1a. A pill's hover colour (pillColor = rings.rs pill_color): its own, else the hover colour of the theme it wears (its look,
// its ring's, Global's; a named look without one doesn't fall back to Global's), else its model's
const src = (from, to) => { const i = js.indexOf(from); return js.slice(i, js.indexOf(to, i)); };
const colorOf = new Function("S", "lookOf", "pillFamily", "PILL_FAMILIES", src("const isHex =", "function pillFamily") + src("const ringOfPill =", "\n") + "\n"
  + src("const lookTheme =", "/* The look Settings") + src("const themeHover =", "/* A hot pill") + "; return pillColor;");
{
  const S = { settings: { pillColors: {}, theme: { hoverColor: "#333333" }, looks: [{ id: "lk", theme: { hoverColor: "#222222" } }, { id: "lk2", theme: {} }],
    rings: [{ id: "r1", lookId: "lk", pills: [{ id: "a", color: "#111111" }, { id: "b" }, { id: "c", lookId: "global" }] }, { id: "r2", pills: [{ id: "d" }, { id: "e", lookId: "lk2" }] }] } };
  const pc = colorOf(S, (pill, ring) => lookOf(pill, ring, (id) => S.settings.looks.some((l) => l.id === id)), () => "claude", { claude: { color: "#d97757" } });
  const got = () => S.settings.rings.flatMap((r) => r.pills).map((x) => x.id + "=" + pc(x)).join();
  ok(got() === "a=#111111,b=#222222,c=#333333,d=#333333,e=#d97757", "own > the look's hover colour > Global's > the model's; a look without one is the model's: " + got());
  S.settings.theme = {};
  ok(got().endsWith("d=#d97757,e=#d97757"), "no hover colour: the model's: " + got());
}

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const { open, saved } = settingsPage(browser, errors, out);
  let p = await open();

  // 1b. Selection in the brand teal (design-core N81): the nav's highlight, the open page's tile, a picked card, a selected
  // ring pill.
  const TEAL = "rgba(91, 158, 166, 0.15)", RIM = "rgba(125, 184, 190, 0.4) 0px 0px 0px 0.5px inset";
  const css = (sel, k) => p.$eval(sel, (e, k) => getComputedStyle(e)[k], k);
  await goSection(p, "Media");
  await p.mouse.move(0, 0);
  await settled(p);
  ok((await css(".nav-ind", "backgroundColor")) === TEAL && (await css(".nav-ind", "boxShadow")) === RIM, "the nav's highlight is teal with a teal rim");
  ok((await css(".nav-b[aria-current='page'] .i", "backgroundColor")) === "rgba(0, 0, 0, 0)", "the open page's icon is flat, no tile");
  await p.screenshot({ path: path.join(out, "teal-nav.png") });
  await goSection(p, "Theme");
  await p.mouse.move(0, 0);
  await settled(p);
  const picked = ".th-card .mode-card[aria-checked='true']";
  ok((await css(picked, "backgroundColor")) === TEAL && (await css(picked, "boxShadow")) === RIM, "a picked card is teal with a teal rim");
  await p.screenshot({ path: path.join(out, "teal-cards.png") });
  await p.hover(picked);
  const hot = await css(picked, "boxShadow");
  ok(hot.startsWith("rgba(125, 184, 190, 0.4)"), "hovered, it keeps its teal rim: " + hot);
  await p.click("#nav .nav-b:has-text('Rings')");
  await p.waitForSelector(".ring-stage .rpill");
  await p.$eval(".ring-stage .rpill", (e) => e.classList.add("sel"));   // (what ringPill gives the pill S.pillId names)
  await p.mouse.move(0, 0);
  await settled(p);
  const sel = ".ring-stage .rpill.sel";
  ok((await css(sel, "borderTopColor")) === "rgba(125, 184, 190, 0.4)" && (await css(sel, "backgroundImage")).includes("rgba(91, 158, 166, 0.15)"), "a selected ring pill has a teal edge and lift");
  await p.screenshot({ path: path.join(out, "teal-ring.png") });

  // 2. normalize: an id each once (never "global"), a name (else Look), a theme as Global's; a lookId naming no look goes
  const norm = await p.evaluate(() => {
    const s = normalize({ looks: [{ id: "lk-a", name: "  Bright ", theme: { name: "flat" } }, { id: "lk-a" }, { id: "global" }, { name: "x" }, { id: "lk-b", name: "" }],
      rings: [{ id: "r", lookId: "lk-a", pills: [{ id: "p", lookId: "lk-b", steps: [] }, { id: "q", lookId: "global", steps: [] }, { id: "z", lookId: "lk-gone", steps: [] }] },
        { id: "s", lookId: "lk-gone", pills: [] }] });
    return { looks: s.looks.map((l) => [l.id, l.name, l.theme.name, l.theme.acrylic.tint, l.theme.flat.pillsInherit].join(":")),
      rings: s.rings.map((r) => (r.lookId || "-") + "/" + r.pills.map((x) => x.lookId || "-").join(",")) };
  });
  ok(norm.looks.join() === "lk-a:Bright:flat:70:false,lk-b:Look:clear:70:false" && norm.rings.join() === "lk-a/lk-b,global,-,-/",
    "normalize keeps valid looks and the lookIds that name one: " + JSON.stringify(norm));
  // a long name is cut to 28 code points as store.rs's chars().take(28): never half a surrogate pair
  const cut = await p.evaluate(() => normalize({ looks: [{ id: "lk-e", name: "a" + "\u{1F600}".repeat(30) }] }).looks[0].name);
  ok([...cut].length === 28 && cut === "a" + "\u{1F600}".repeat(27) && !/[\uD800-\uDBFF](?![\uDC00-\uDFFF])/.test(cut), "a name cuts by code points: " + JSON.stringify(cut));
  ok((await p.evaluate(() => S.settings.looks.length)) === 0, "no named looks by default");
  // the pill and hover colours (the theme's root, a look's own): a #rrggbb kept (lower case), anything else dropped
  const cols = await p.evaluate(() => { const s = normalize({ theme: { name: "acrylic", pillColor: "#3A5F8A", hoverColor: "blue" }, looks: [{ id: "lk-c", theme: { hoverColor: "#e8a33d", pillColor: 12 } }] });
    return JSON.stringify([s.theme.pillColor, "hoverColor" in s.theme, s.looks[0].theme.hoverColor, "pillColor" in s.looks[0].theme, "pillColor" in normalize({}).theme]); });
  ok(cols === '["#3a5f8a",false,"#e8a33d",false,false]', "normalize keeps valid colours and drops junk: " + cols);

  // 3. Settings → Theme: the Look it edits, Global first; New look… copies the look shown
  await goSection(p, "Theme");
  const card = ".th-card", dd = `${card} .th-look .dd`;
  const ddLabel = () => p.textContent(`${dd} .dd-label`);
  const rows = () => p.$$eval(`${card} .th-look .pp-row .pp-l`, (e) => e.map((x) => x.textContent));
  ok((await ddLabel()) === "Global" && (await rows()).join() === "Look" && !(await p.$(`${card} button:has-text('Delete look')`)), "Global: the Look row only, no Delete look");
  await p.click(dd);
  ok((await p.$$eval(".popup .opt:not(.foot)", (e) => e.map((x) => x.textContent.trim()))).join() === "Global"
    && (await p.$$eval(".popup .opt.foot", (e) => e.map((x) => x.textContent.trim()))).join() === "New look…", "the list: Global, then New look… in its footer");
  await p.click(".popup .opt.foot:has-text('New look…')");
  let s = await saved(p, (x) => x.looks && x.looks.length === 1);
  const look = s && s.looks[0];
  ok(!!look && look.name === "Look 2" && /^lk-/.test(look.id) && JSON.stringify(look.theme) === JSON.stringify(s.theme), "New look… saves a copy of Global named Look 2: " + JSON.stringify(look));
  ok((await ddLabel()) === "Look 2" && (await rows()).join() === "Look,Name,Used by" && (await p.textContent(`${card} .th-used`)) === "None"
    && (await p.evaluate(() => document.activeElement.id)) === "lookName", "it is the look shown: its Name (focused to type over) and Used by None");
  // rename inline
  await p.fill(`${card} #lookName`, "Bright");
  await p.press(`${card} #lookName`, "Enter");
  s = await saved(p, (x) => x.looks[0]?.name === "Bright");
  ok(!!s && (await ddLabel()) === "Bright", "the Name row renames it");
  // what's below edits only this look; the preview wears it
  await p.click(`${card} .mode-card:has-text('Flat')`);
  s = await saved(p, (x) => x.looks[0]?.theme.name === "flat");
  ok(!!s && s.theme.name === "clear", "a card picks this look's kind, Global keeps its own");
  const prevPill = () => p.$eval(".th-prev .rpill", (e) => getComputedStyle(e).backgroundColor);
  ok((await prevPill()) === "rgb(39, 38, 37)", "the preview wears the look: Flat");
  await p.locator(`${card} .rl-field:has-text('Pill lightness') input`).fill("30");
  s = await saved(p, (x) => x.looks[0]?.theme.flat.pillLight === 30);
  ok(!!s && s.theme.flat.pillLight === 15, "a slider changes this look only");
  await p.click(`${card} section.grp:has(> h3.gh:text-is('Pills')) .switch`);
  s = await saved(p, (x) => x.looks[0]?.theme.flat.pillsInherit === true);
  ok(!!s && s.theme.flat.pillsInherit === false, "and the Pills section is this look's too");
  await p.click(`${card} section.grp:has(> h3.gh:text-is('Pills')) .switch`);
  // its own hover colour; Global keeps Auto
  await p.locator(`${card} .th-pills .pp-row`).nth(1).locator("input.pc-in").evaluate((e) => { e.value = "#e8a33d"; e.dispatchEvent(new Event("input", { bubbles: true })); });
  s = await saved(p, (x) => x.looks[0]?.theme.hoverColor === "#e8a33d");
  ok(!!s && !("hoverColor" in s.theme), "a look's hover colour is its own");
  // back to Global: its own values
  await p.click(dd);
  await p.click(".popup .opt:not(.foot):has-text('Global')");
  ok((await p.textContent(`${card} .mode-card[aria-checked='true'] b`)) === "Clear" && (await prevPill()) === "rgba(0, 0, 0, 0.55)", "Global shows its own look again");
  // a second look copies the one shown (Global) and takes the next free name
  await p.click(dd);
  await p.click(".popup .opt.foot:has-text('New look…')");
  s = await saved(p, (x) => x.looks.length === 2);
  ok(!!s && s.looks[1].name === "Look 2" && s.looks[1].theme.name === "clear", "the next New look… copies Global: " + JSON.stringify(s && s.looks.map((l) => l.name)));
  await p.fill(`${card} #lookName`, "Calm");
  await p.press(`${card} #lookName`, "Enter");
  await saved(p, (x) => x.looks[1]?.name === "Calm");

  // 4. Rings → a ring → Edit ring: its Look (Global by default); the canvas ring wears it; Edit looks… opens Theme on it
  await p.click("#nav .nav-b:has-text('Rings')");
  await p.waitForSelector(".ring-stage .rpill");
  await editTab(p);
  const ringDD = ".insp .lk-look .dd";
  ok((await p.textContent(`${ringDD} .dd-label`)) === "Global", "Edit ring: Look, Global by default");
  await p.click(ringDD);
  ok((await p.$$eval(".popup .opt:not(.foot)", (e) => e.map((x) => x.textContent.trim()))).join() === "Global,Bright,Calm"
    && (await p.$$eval(".popup .opt.foot", (e) => e.map((x) => x.textContent.trim()))).join() === "Edit looks…", "its list: Global and the looks, Edit looks…");
  await p.click(".popup .opt:not(.foot):has-text('Bright')");
  const ringId = await p.evaluate(() => curRing().id);
  ok((await p.evaluate(() => curRing().lookId)) === (await p.evaluate(() => S.settings.looks[0].id)), "the ring picks Bright");
  const stagePill = (i = 0) => p.$eval(`.ring-stage .rpill:nth-child(${i + 1} of .rpill)`, (e) => getComputedStyle(e).backgroundColor);
  const opaque = (c) => c.startsWith("rgb(");
  ok(opaque(await stagePill()), "the canvas ring wears Bright (Flat: opaque): " + (await stagePill()));
  await p.mouse.move(0, 0);
  await settled(p);
  await p.screenshot({ path: path.join(out, "looks-edit-ring.png") });
  await p.click(ringDD);
  await p.click(".popup .opt.foot:has-text('Edit looks…')");
  // (the ring holds its edit until Save, N85: leaving asks)
  await p.click(".modal button:text-is('Save')");
  await p.waitForSelector(`${card} .th-look`);
  ok(!!(await saved(p, (x) => x.looks.length && x.rings.some((r) => r.id === ringId && r.lookId === x.looks[0].id))), "the ring's look is saved");
  ok((await ddLabel()) === "Bright" && (await p.textContent(`${card} .th-used`)) === "1 ring", "Edit looks… opens Theme on Bright; Used by 1 ring");
  await p.mouse.move(0, 0);
  await settled(p);
  await p.screenshot({ path: path.join(out, "looks-theme.png") });

  // 5. The pill editor: Look, Ring's by default, or Global or a look; the canvas pill wears its own
  await p.click("#nav .nav-b:has-text('Rings')");
  await p.waitForSelector(".ring-stage .rpill");
  ok((await p.evaluate(() => curRing().id)) === ringId, "back on the ring");
  await p.locator(".ring-stage .rpill").first().click();
  const pillDD = ".look-row .dd";
  await p.waitForSelector(pillDD);
  ok((await p.textContent(`${pillDD} .dd-label`)) === "Ring’s", "the pill's Look: Ring’s by default");
  const autoTitle = () => p.getAttribute(".pp-row:has(#colorLbl) button.seg-b", "title");
  ok((await autoTitle()) === "Theme hover colour", "its Hover colour's Auto: Bright's hover colour: " + (await autoTitle()));
  await p.click(pillDD);
  ok((await p.$$eval(".popup .opt:not(.foot)", (e) => e.map((x) => x.textContent.trim()))).join() === "Ring’s,Global,Bright,Calm", "Ring’s, Global and the looks");
  await p.click(".popup .opt:not(.foot):has-text('Calm')");
  const pillId = await p.evaluate(() => S.pillId);
  ok((await p.evaluate((id) => curRing().pills.find((x) => x.id === id).lookId === S.settings.looks[1].id, pillId)), "the pill picks Calm");
  ok((await autoTitle()).startsWith("Model color · "), "in Calm (no hover colour) Auto is the model's: " + (await autoTitle()));
  await p.mouse.move(0, 0);
  await settled(p);
  await p.screenshot({ path: path.join(out, "looks-pill.png") });
  await p.mouse.click(5, 5);
  await p.keyboard.press("Escape");
  if (await p.waitForSelector(".modal button:text-is('Save')", { timeout: 2000 }).catch(() => null)) await p.click(".modal button:text-is('Save')");
  await p.waitForSelector(".ring-stage .rpill");
  await settled(p);
  const own = await p.$eval(`.ring-stage .rpill[data-id="${pillId}"]`, (e) => getComputedStyle(e).backgroundColor);
  const other = await p.$$eval(".ring-stage .rpill", (e, id) => e.filter((x) => x.dataset.id !== id).map((x) => getComputedStyle(x).backgroundColor), pillId);
  ok(own === "rgba(0, 0, 0, 0.55)" && other.length && other.every(opaque), "on the canvas the pill wears Calm (Clear), the others the ring's Bright: " + own + " " + other);
  await p.mouse.move(0, 0);
  await p.locator(".ring-stage").screenshot({ path: path.join(out, "looks-ring-pill.png") });

  // 6. Delete look: its users go back to Global (a ring) or their ring's look (a pill)
  await goSection(p, "Theme");
  await p.click(dd);
  await p.click(".popup .opt:not(.foot):has-text('Calm')");
  ok((await p.textContent(`${card} .th-used`)) === "1 pill", "Calm: Used by 1 pill");
  await p.click(dd);
  await p.click(".popup .opt:not(.foot):has-text('Bright')");
  await p.click(`${card} button:has-text('Delete look')`);
  await p.click(".modal button:has-text('Delete')");
  s = await saved(p, (x) => x.looks.length === 1 && x.looks[0].name === "Calm");
  ok(!!s && s.looks[0].name === "Calm" && (await ddLabel()) === "Global" && (await p.evaluate((id) => !ringById(id).lookId, ringId)), "Delete look: gone, its ring back on Global, Theme on Global");
  await p.click(dd);
  await p.click(".popup .opt:not(.foot):has-text('Calm')");
  await p.click(`${card} button:has-text('Delete look')`);
  await p.click(".modal button:has-text('Delete')");
  await saved(p, (x) => x.looks.length === 0);
  ok((await p.evaluate((id) => S.settings.rings.flatMap((r) => r.pills).every((x) => x.lookId !== undefined ? x.lookId === "global" : true) && !S.settings.rings.flatMap((r) => r.pills).find((x) => x.id === id).lookId, pillId)), "and its action back on its ring's");
  await p.close();

  // 7. Where Windows can't blur (loaded/shown noBlur, op noBlur), Rondell draws Flat: the Theme page shows Flat in use, the
  // glass cards disabled and a warn mark after the values' heading saying why, the saved name kept; every preview (notes panel, welcome) wears Flat
  const EFFECTS = "Glass needs Transparency effects on in Windows: Settings → Personalization → Colors.", WIN10 = "Glass needs Windows 11.";
  const cardsNow = (q) => q.$$eval(".th-card .mode-card", (e) => e.map((x) => x.querySelector("b").textContent + (x.getAttribute("aria-checked") === "true" ? "*" : "") + (x.getAttribute("aria-disabled") === "true" ? "(off)" : "") + ":" + x.tabIndex));
  const notes = (q) => q.$$eval(".th-card .help.warn:not([hidden])", (e) => e.map((x) => x.title || x.dataset.tip));
  const openNoBlur = async (hash) => {
    const q = await browser.newPage({ viewport: { width: 1160, height: 760 } });
    q.on("pageerror", (e) => errors.push(e.message));
    await q.goto("file://" + path.join(root, "settings", "index.html") + "#still=1" + hash);
    await q.waitForSelector(".nav-rings");
    await goSection(q, "Theme");
    await q.waitForSelector(".th-card .mode-card");
    return q;
  };
  p = await openNoBlur("&noblur=effects");
  ok((await cardsNow(p)).join() === "Clear(off):-1,Acrylic(off):-1,Liquid glass(off):-1,Flat*:0", "noblur=effects: Flat in use, the glass cards disabled and out of the tab order: " + (await cardsNow(p)));
  ok((await p.$eval(".th-card .mode-card[aria-disabled='true']", (e) => getComputedStyle(e).opacity)) === "0.4", "a disabled card is at 40 %");
  ok(JSON.stringify(await notes(p)) === JSON.stringify([EFFECTS]), "the Transparency effects mark, once: " + (await notes(p)));
  const gm = await p.$eval(".th-card .grp .gh", (g) => { const m = g.querySelector(".help.warn"), d = document.getElementById(m.getAttribute("aria-describedby")), mid = (e) => { const r = e.getBoundingClientRect(); return r.top + r.height / 2; };
    return { label: m.getAttribute("aria-label"), desc: d.textContent, off: Math.abs(mid(m) - mid(g)), h: g.offsetHeight }; });
  ok(gm.label === "No glass" && gm.desc === EFFECTS && gm.off < 1 && gm.h === 32, "it sits after the heading, centred on its line, adding no height: " + JSON.stringify(gm));
  ok((await p.$eval(".th-card .grp .gh", (g) => g.firstChild.textContent)) === "Flat" && (await p.$$eval(".th-card .rl-field label", (e) => e.map((x) => x.textContent))).includes("Panel lightness"), "the sliders are Flat's");
  ok((await p.$eval(".th-prev .tp-bar", (e) => getComputedStyle(e).backdropFilter)) === "none", "the preview wears Flat (no blur)");
  ok((await p.$eval(".th-prev .np-panel", (e) => getComputedStyle(e).backdropFilter)) === "none", "the Theme page's notes panel wears Flat (no blur)");
  await p.$eval(".th-card .mode-card:has-text('Acrylic')", (e) => e.click());
  await p.focus(".th-card .mode-card[aria-checked='true']");
  await p.keyboard.press("ArrowRight");
  ok((await p.evaluate(() => S.settings.theme.name)) === "clear" && (await cardsNow(p)).at(-1) === "Flat*:0", "a click on a disabled card or an arrow changes nothing: the saved name stays Clear");
  await p.evaluate(() => document.activeElement.blur());
  await p.mouse.move(0, 0);
  await settled(p);
  await p.screenshot({ path: path.join(out, "noblur-theme-page.png") });
  await p.click(".th-card .mode-card:has-text('Flat')");
  ok((await p.evaluate(() => S.settings.theme.name)) === "flat", "clicking Flat saves it as an explicit choice");
  // live: blur back on, every card enabled, Flat (now saved) picked, no line; then off again for Windows 10
  await p.evaluate(() => window.settingsHost({ op: "noBlur", noBlur: null }));
  ok((await cardsNow(p)).join() === "Clear:-1,Acrylic:-1,Liquid glass:-1,Flat*:0" && !(await notes(p)).length, "op noBlur null: all enabled, no line: " + (await cardsNow(p)));
  await p.evaluate(() => { S.settings.theme.name = "liquid"; window.settingsHost({ op: "noBlur", noBlur: "windows10" }); });
  ok((await cardsNow(p)).join() === "Clear(off):-1,Acrylic(off):-1,Liquid glass(off):-1,Flat*:0" && JSON.stringify(await notes(p)) === JSON.stringify([WIN10]), "op noBlur windows10 live: Flat in use, the Windows 11 line");
  await p.close();
  p = await openNoBlur("&noblur=windows10");
  ok(JSON.stringify(await notes(p)) === JSON.stringify([WIN10]) && (await cardsNow(p)).at(-1) === "Flat*:0", "noblur=windows10: the Windows 11 line");
  await p.mouse.move(0, 0);
  await settled(p);
  await p.screenshot({ path: path.join(out, "noblur-theme-page-win10.png") });
  await p.close();
  // with Clear saved, a slider and Reset edit Flat's values and leave the name and Clear's alone; the Rings page's ring
  // wears Flat (ringGlass: no backdrop filter) while noBlur is set, the saved glass once it clears
  p = await openNoBlur("&noblur=effects");
  const themeNow = () => p.evaluate(() => JSON.stringify([S.settings.theme.name, S.settings.theme.clear, S.settings.theme.flat]));
  const [, clear0, flat0] = JSON.parse(await themeNow());
  await p.$eval(".th-card .rl-field:has(label:text-is('Panel lightness')) input", (e) => { e.value = String(+e.value + 5); e.dispatchEvent(new Event("input", { bubbles: true })); });
  let [name, clear, flat] = JSON.parse(await themeNow());
  ok(name === "clear" && JSON.stringify(clear) === JSON.stringify(clear0) && flat.light === flat0.light + 5, "noblur: a slider moves Flat's value, the name and Clear's stay: " + JSON.stringify([name, flat.light, flat0.light]));
  await p.click(".th-card .insp-foot button:has-text('Reset')");
  [name, clear, flat] = JSON.parse(await themeNow());
  ok(name === "clear" && JSON.stringify(clear) === JSON.stringify(clear0) && (await p.evaluate((f) => JSON.stringify(f) === JSON.stringify(themeDefaults("flat")), flat)), "noblur: Reset puts Flat back to its defaults, the name and Clear's stay");
  await p.click("#nav .nav-ring:has-text('Notes')");
  const notesFilter = () => p.$eval(".np-prev .np-panel", (e) => getComputedStyle(e).backdropFilter);
  ok((await notesFilter()) === "none", "noblur: the Notes page's notes panel wears Flat: " + (await notesFilter()));
  await p.click("#nav .nav-b:has-text('Rings')");
  await p.waitForSelector(".ring-stage .rpill");
  const ringFilter = () => p.$eval(".ring-stage .rpill", (e) => getComputedStyle(e).backdropFilter);
  ok((await ringFilter()) === "none", "noblur: the Rings page's pills wear Flat: " + (await ringFilter()));
  await p.evaluate(() => window.settingsHost({ op: "noBlur", noBlur: null }));
  await p.waitForSelector(".ring-stage .rpill");
  ok((await ringFilter()).startsWith("blur("), "op noBlur null: the ring repaints in the saved Clear: " + (await ringFilter()));
  await goSection(p, "Notes");
  ok((await notesFilter()).startsWith("blur("), "op noBlur null: the notes panel back in the saved Clear: " + (await notesFilter()));
  await goSection(p, "Theme");
  ok((await p.$eval(".th-prev .np-panel", (e) => getComputedStyle(e).backdropFilter)).startsWith("blur("), "op noBlur null: the Theme page's notes panel back in glass");
  await p.close();
  // the welcome's desk (stock Acrylic otherwise) wears Flat too
  const wlFilter = async (hash) => {
    const q = await browser.newPage({ viewport: { width: 1080, height: 680 } });
    q.on("pageerror", (e) => errors.push(e.message));
    await q.goto("file://" + path.join(root, "settings", "index.html") + "#still=1&welcome=1" + hash);
    await q.waitForSelector(".wl-canvas");
    const f = await q.$eval(".wl-canvas", (e) => getComputedStyle(e).getPropertyValue("--gl-filter").trim() + "|" + getComputedStyle(e).getPropertyValue("--pill-filter").trim());
    await q.close();
    return f;
  };
  ok((await wlFilter("&noblur=effects")) === "none|none", "noblur: the welcome's glass is Flat: " + (await wlFilter("&noblur=effects")));
  ok((await wlFilter("")).startsWith("blur("), "without noblur: the welcome keeps stock Acrylic: " + (await wlFilter("")));
  // light Settings (picked, and System under a light Windows): the disabled cards at 40 %, the mark in the page's --warn
  for (const [appearance, scheme, png] of [["light", "dark", "noblur-theme-page-light.png"], ["system", "light", null], ["light", "dark", "noblur-theme-page-win10-light.png"]]) {
    const win10 = png && png.includes("win10");
    const q = await browser.newPage({ viewport: { width: 1160, height: 760 }, colorScheme: scheme });
    q.on("pageerror", (e) => errors.push(e.message));
    await q.goto("file://" + path.join(root, "settings", "index.html") + "#still=1&noblur=" + (win10 ? "windows10" : "effects"));
    await q.waitForSelector(".nav-rings");
    await q.evaluate((a) => { S.settings.appearance = a; applyAppearance(); }, appearance);
    await goSection(q, "Theme");
    await q.waitForSelector(".th-card .gh .help.warn");
    const st = await q.evaluate(() => {
      const card = document.querySelector(".th-card .mode-card[aria-disabled='true']"), note = document.querySelector(".th-card .gh .help.warn");
      const probe = document.createElement("span"); probe.style.color = "var(--warn)"; note.after(probe);
      const warn = getComputedStyle(probe).color; probe.remove();
      const r = note.getBoundingClientRect();
      return { op: getComputedStyle(card).opacity, color: getComputedStyle(note).color, warn, shown: r.height > 0 && getComputedStyle(note).visibility === "visible", scheme: getComputedStyle(document.documentElement).colorScheme };
    });
    ok(st.op === "0.4" && st.shown && st.color === st.warn && st.scheme.startsWith("light"), `${appearance} (${scheme} Windows): cards at 40 %, the mark shown in light --warn: ` + JSON.stringify(st));
    if (png) {
      await q.mouse.move(0, 0);
      await settled(q);
      await q.screenshot({ path: path.join(out, png) });
    }
    await q.close();
  }
  p = await openNoBlur("");
  ok((await cardsNow(p)).join() === "Clear*:0,Acrylic:-1,Liquid glass:-1,Flat:-1" && !(await notes(p)).length, "without noblur: no line, all enabled, Clear picked: " + (await cardsNow(p)));
  await p.close();
  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`settings-looks: ${n} checks passed`);
})().catch((e) => { console.error("FAIL: " + (e.stack || e)); process.exit(1); });
