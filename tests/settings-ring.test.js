// Settings on the mock host, the Rings page: the auto icons Rondell's rings.rs agrees with (and ringLayout,
// sphereRest and normLocalBase as pure.rs has them), the ring's pane (Add pill and Edit ring tabs, the shelf's cards,
// search, adding by click, drag and keyboard), Undo, Edit ring's Add row, and right-click Edit / Replace / Remove node
// tests/settings-ring.test.js [out dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const { pillIn, order, stock, plainRing } = settingsPage;
const { withPresets } = require("./lib/presets");
// The stock rings these checks read, with labels: Nothing selected's Prev, Next, Ask (its model's logo), Notes and the
// tap; Text's 4 pills, none of them called Ask (the Ask AI card adds one)
const plainRings = () => plainRing(plainRing(withPresets(stock()), "nothing", ["empty_prev", "empty_next", "empty_ask", "empty_notes"]), "text", ["sel_spelling", "sel_improve", "sel_reply", "sel_translate"]);
const { settled } = require("./lib/wait");
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// 1. The auto icons: rings.rs pill_icon and pills.js AUTO_ICONS name the same icons, all in the library
const rust = fs.readFileSync(path.join(root, "src", "core", "rings.rs"), "utf8");
const js = require("./lib/settings-source")();
const { withOldRings } = require("./lib/stock-rings");
const lib = {};
new Function("window", fs.readFileSync(path.join(root, "settings", "icons.js"), "utf8"))(lib);
const pairs = (src) => Object.fromEntries([...src.matchAll(/"([a-z]+)", "([a-z0-9-]+)"/g)].map((m) => [m[1], m[2]]));
const rustIcons = pairs(rust.slice(rust.indexOf("const AUTO_ICONS"), rust.indexOf("pub fn pill_icon")));
const jsBlock = js.slice(js.indexOf("const AUTO_ICONS"), js.indexOf("function autoIcon"));
const jsIcons = Object.fromEntries([...jsBlock.matchAll(/([a-z]+): '([a-z0-9-]+)'/g)].map((m) => [m[1], m[2]]));
// 43: 32 step types, 9 media actions and System Wi-Fi or Bluetooth's 2 radios; Open History / Open last answer are Chat panel steps (icon by what they open)
ok(Object.keys(rustIcons).length === 43 &&JSON.stringify(Object.entries(rustIcons).sort()) === JSON.stringify(Object.entries(jsIcons).sort()),
  "rings.rs and pills.js auto icons match: " + JSON.stringify(rustIcons) + " vs " + JSON.stringify(jsIcons));
ok(!("history" in rustIcons) && !("last" in rustIcons), "no auto icon for history / last, which are not step types");
// a ring in Settings is Tabler's circle-dashed (base.js IC.ring): the Open a ring step, the Rings nav item, a Shortcuts
// ring row and a library ring's card; a folder pill keeps the native ring's auto icon, color-wheel (rings.rs)
const icRing = (js.match(/\n {2}ring: '([^']+)'/) || [])[1];
const tabler = {};
new Function("window", fs.readFileSync(path.join(root, "settings", "icons-tabler.js"), "utf8"))(tabler);
ok(jsIcons.ring === "color-wheel" && icRing === tabler.ICONS_TABLER["circle-dashed"][0] && /title: 'Open a ring', icon: 'ring'/.test(js) && /label: 'Rings', icon: 'ring'/.test(js)
  && /scRow\(g, \{ icon: ico\('ring', 16\)/.test(js) && /c\.ring \? '' : iconName/.test(js),
  "a ring in Settings is circle-dashed, a folder pill color-wheel: " + jsIcons.ring);
// the old ring icon on a folder pill (only step Open a ring) is Auto on both sides: normPill loads it so, pill_icon reads it so
ok(/s == "three-points-circle" && pill\["steps"\]\.as_array\(\)\.is_some_and\(\|a\| a\.len\(\) == 1 && a\[0\]\["type"\] == "ring"\)/.test(rust)
  && /p\.icon === 'three-points-circle' && Array\.isArray\(p\.steps\) && p\.steps\.length === 1 && p\.steps\[0\] && p\.steps\[0\]\.type === 'ring' \? 'auto'/.test(js), "rings.rs pill_icon and normPill treat the old icon on a folder pill alike");
// a panel step that opens: history → clock, the newest answer → message, on both sides (new-steps.test.js renders them)
const rustPill = rust.slice(rust.indexOf("pub fn pill_icon"), rust.indexOf("fn preset_icon")), jsAuto = js.slice(js.indexOf("function autoIcon"), js.indexOf("const iconName"));
ok(/"history" => return "clock"/.test(rustPill) && /_ => return "message"/.test(rustPill), "rings.rs: a Chat panel step that opens history wears clock, the newest answer message");
ok(/s\.what === 'history'\) return 'clock'/.test(jsAuto) && /s\.what !== 'words'\) return 'message'/.test(jsAuto), "pills.js: a Chat panel step that opens history wears clock, the newest answer message");
// a System step's Wi-Fi or Bluetooth wears its radio's icon (missing = Wi-Fi), the other System actions computer, on both sides
const rustWl = (rust.match(/const RADIO_ICONS[^\n]*/) || [""])[0];
ok(/kind == "system" && step\["action"\] == "wireless"/.test(rustPill) && /step\["radio"\]\.as_str\(\) == Some\("bluetooth"\) \{ "bluetooth" \} else \{ "wifi" \}/.test(rustPill) && /\("wifi", "wifi"\), \("bluetooth", "bluetooth"\)/.test(rustWl)
  && /s\.type === 'system' && s\.action === 'wireless'\) return RADIO_ICONS\[s\.radio === 'bluetooth' \? 'bluetooth' : 'wifi'\]/.test(jsAuto) && /RADIO_ICONS = \{ wifi: 'wifi', bluetooth: 'bluetooth' \}/.test(jsBlock),
  "rings.rs pill_icon and pills.js autoIcon pick a System Wi-Fi or Bluetooth step's icon by its radio");
const autoIconOf = new Function("pillSteps", "AI_STEPS", "isDecide", jsBlock + jsAuto + "; return autoIcon;")((p) => p.steps, [], () => false);
ok(["mic", "output"].map((action) => autoIconOf({ steps: [{ type: "media", action }] })).join() === "microphone-mute,headset"
  && [{}, { radio: "wifi" }, { radio: "bluetooth", turn: "on" }].map((s) => autoIconOf({ steps: [{ type: "system", action: "wireless", ...s }] })).join() === "wifi,wifi,bluetooth"
  && [{}, { action: "theme", radio: "bluetooth" }].map((s) => autoIconOf({ steps: [{ type: "system", ...s }] })).join() === "computer,computer",
  "autoIcon: mic, output and each radio wear their icons, System's other actions computer");
const iconsRs = fs.readFileSync(path.join(root, "src", "icons.rs"), "utf8");
ok(Object.values(rustIcons).concat("message").every((k) => lib.ICONS[k] || iconsRs.includes(`"${k}" => Some(`)), "every auto icon is in the library or a logo in icons.rs");
const rustBuiltin = (rust.match(/const BUILTIN_ICON: &str = "([a-z0-9-]+)"/) || [])[1], jsBuiltin = (js.match(/const BUILTIN_ICON = '([a-z0-9-]+)'/) || [])[1];
ok(rustBuiltin && rustBuiltin === jsBuiltin && lib.ICONS[rustBuiltin], "a built-in model's icon: rings.rs and pills.js agree, in the library: " + rustBuiltin + " vs " + jsBuiltin);
const rustLocal = (rust.match(/const LOCAL_ICON: &str = "([a-z0-9-]+)"/) || [])[1], jsLocal = (js.match(/const LOCAL_ICON = '([a-z0-9-]+)'/) || [])[1];
ok(rustLocal && rustLocal === jsLocal && lib.ICONS[rustLocal], "a local model's icon: rings.rs and pills.js agree, in the library: " + rustLocal + " vs " + jsLocal);
const rustAgy = (rust.match(/const ANTIGRAVITY_ICON: &str = "([a-z0-9-]+)"/) || [])[1], jsAgy = (js.match(/const ANTIGRAVITY_ICON = '([a-z0-9-]+)'/) || [])[1];
ok(rustAgy && rustAgy === jsAgy && lib.ICONS[rustAgy], "the icon of the Antigravity CLI's models: rings.rs and pills.js agree, in the library: " + rustAgy + " vs " + jsAgy);
const pageJs = fs.readFileSync(path.join(root, "QuickSearch", "lib", "qs-page.js"), "utf8");
ok(pageJs.slice(pageJs.indexOf("const terminalIcon")).split("\n")[0].includes(`d="${lib.ICONS[jsAgy][0]}"`), "the chat page draws the same one");
// A router's model id names the model last: pills.js nameLogo reads it as rings.rs model_icon does (its test has the same ids)
const nameLogo = new Function(js.slice(js.indexOf("const nameLogo"), js.indexOf("/* The logo follows")) + "; return nameLogo;")();
ok(["anthropic/claude-x", "google/gemini-3-pro", "x/y/o3", "deepseek-chat"].map(nameLogo).join() === "claude,gemini,openai,", "nameLogo reads the name after the last /");
// A local server's address: normLocalBase keeps what pure.rs local_base keeps (the table both are tested on)
const normLocalBase = new Function(js.slice(js.indexOf("const LOCAL_BASE"), js.indexOf("const KEY_PROVS")) + "; return normLocalBase;")();
const baseCases = fs.readFileSync(path.join(root, "tests", "fixtures", "local-base.txt"), "utf8").split(/\r?\n/).filter((l) => l.trim()).map((l) => l.split(" | "));
const baseBad = baseCases.filter(([i, w]) => normLocalBase(i) !== (w.trim() === "-" ? "" : w.trim())).map(([i, w]) => `${JSON.stringify(i)} -> ${normLocalBase(i)} (want ${w})`);
ok(baseCases.length >= 19 && !baseBad.length, "normLocalBase agrees with local_base on the shared table: " + baseBad.join(", "));
ok(Object.keys(lib.ICONS).length > 1350 && Object.values(lib.ICONS).every(([d]) => /^M [\d.-]/.test(d)), "the library: one path per icon, starting with an absolute move");
// Every icon name the page uses is in the library (Iconoir), and every old Lucide name maps onto one
const settingsDir = path.join(root, "settings");
const pageSrc = fs.readdirSync(settingsDir).filter((f) => f.endsWith(".js") && !/^icons(-\w+)?\.js$/.test(f)).map((f) => fs.readFileSync(path.join(settingsDir, f), "utf8")).join("\n");
const recipeBlock = js.slice(js.indexOf("const RECIPE_CARD"), js.indexOf("for (const r of RECIPES)"));
const used = [...Object.values(rustIcons), ...Object.values(jsIcons), rustLocal, rustBuiltin, jsLocal, jsBuiltin,
  ...[...recipeBlock.matchAll(/: \['([a-z0-9-]+)'/g)].map((m) => m[1]),
  .../const ICON_POPULAR = '([^']*)'/.exec(js)[1].split(" "),
  ...[...pageSrc.matchAll(/libIcon\('([a-z0-9-]+)'/g)].map((m) => m[1])].filter((k) => k !== "typesafe");
const missing = [...new Set(used.filter((k) => !lib.ICONS[k]))];
ok(used.length > 250 && !missing.length, "every auto, recipe, popular and libIcon name is an Iconoir icon: " + missing.join(", "));
const popular = /const ICON_POPULAR = '([^']*)'/.exec(js)[1].split(" ");
ok(popular.length >= 150 && new Set(popular).size === popular.length, "the picker's everyday icons: " + popular.length + ", none twice");
const renames = Object.entries(lib.ICON_RENAMES || {});
ok(renames.length > 1500 && renames.every(([from, to]) => lib.ICONS[to] && from !== to) && lib.ICON_RENAMES.x === "xmark" && !lib.ICONS.x,
  "every old name maps onto an Iconoir icon (x is the close mark, not Iconoir's X logo): " + renames.filter(([, to]) => !lib.ICONS[to]).map(([f]) => f).join(", "));
// rings.js ringLayout and pure.rs ring_layout lay a ring out alike: the rows pure.rs's ring_layout_matches_settings_js reads
// (formation w h gap distance [middle] | widths | centres), every count from 1 to 10 in every formation (a row, hexagon or
// square of icon-only circles), and the circle's snug and medium middles
const { ringLayout: jsLayout } = new Function(js.slice(js.indexOf("const iconD"), js.indexOf("/* The stage fits")) + js.slice(js.indexOf("const TAP_R"), js.indexOf("function $$(")) + "; return { ringLayout };")();
const layoutCases = fs.readFileSync(path.join(root, "tests", "fixtures", "ring-layout.txt"), "utf8").split(/\r?\n/).filter((l) => l.trim()).map((l) => l.split(" | "));
const layoutBad = layoutCases.filter(([look, widths, want]) => {
  const [formation, w, h, gap, distance, middle] = look.split(" "), got = jsLayout(widths.split(",").map(Number), { formation, w: +w, h: +h, gap: +gap, distance: +distance, middle }), pts = want.split(" ").map((xy) => xy.split(",").map(Number));
  return got.length !== pts.length || got.some((p, i) => Math.abs(p.x - pts[i][0]) > 0.06 || Math.abs(p.y - pts[i][1]) > 0.06);
});
const counts = (f) => new Set(layoutCases.filter(([look]) => look.startsWith(f + " 150 40 12 0")).map(([, widths]) => widths.split(",").length));
const middles = new Set(layoutCases.map(([look]) => look.split(" ")[5]).filter(Boolean));
ok(layoutCases.length >= 40 && !layoutBad.length && ["circle", "row", "column", "hexagon", "square"].every((f) => [1, 2, 3, 4, 5, 6, 7, 8, 9, 10].every((n) => counts(f).has(n))) && middles.has("snug") && middles.has("medium"), "ringLayout matches pure.rs's rows, 1 to 10 pills in every formation: " + layoutBad.map((r) => r.join(" | ")).join("; "));
// look.js sphereRest puts a sphere ring's pills where pure.rs does (the rows pure.rs's
// sphere_rest_matches_page reads: pill count | each pill's centre in radii, in ring order)
const { sphereRest: jsSphere } = new Function(js.slice(js.indexOf("let sphereMemo"), js.indexOf("/* How the ring opens and closes")) + "; return { sphereRest };")();
const sphereCases = fs.readFileSync(path.join(root, "tests", "fixtures", "sphere-rest.txt"), "utf8").split(/\r?\n/).filter((l) => l.trim()).map((l) => l.split(" | "));
const sphereBad = sphereCases.filter(([n, want]) => {
  const got = jsSphere(+n).filter((d) => d.pill >= 0).sort((a, b) => a.pill - b.pill), pts = want.split(" ").map((xy) => xy.split(",").map(Number));
  return got.length !== pts.length || got.some((d, i) => Math.abs(d.x - pts[i][0]) > 0.002 || Math.abs(d.y - pts[i][1]) > 0.002);
});
ok(sphereCases.length === 10 && !sphereBad.length && jsSphere(3).length === 32, "sphereRest matches pure.rs's rows, 1 to 10 pills on a ball of 32 slots: " + sphereBad.map(([n]) => n).join());

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const { open, saved, dropAt, shotWin } = settingsPage(browser, errors, out);

  // A pill saved with an old Lucide name shows its Iconoir icon (state.js normIcon), never auto or none, and keeps it
  const old = withOldRings(JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8")));
  const oldNames = { Spelling: "sparkles", Improve: "x", Ask: "a-arrow-down" };
  for (const x of old.rings.find((r) => r.id === "text").pills) if (oldNames[x.label]) x.icon = oldNames[x.label];
  const po = await open({ settings: old, defaults: withOldRings(JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"))) });
  await po.click(".nav-rings .nav-ring:has-text('Text')");
  for (const [label, name] of Object.entries(oldNames)) {
    const want = lib.ICON_RENAMES[name];
    const d = await po.$eval(`.rpill:has-text('${label}') svg.lic path`, (e) => e.getAttribute("d")).catch(() => "");
    const kept = await po.evaluate((l) => S.settings.rings.find((r) => r.id === "text").pills.find((x) => x.label === l).icon, label);
    ok(want && d === lib.ICONS[want][0] && kept === want, `a pill saved with Lucide's ${name} shows and keeps Iconoir's ${want}: ${kept}`);
  }
  await po.close();

  // A ring switch repaints only what shows the ring: the page and the pane (Add action) keep their nodes, and the kept
  // pane's cards add to the ring shown
  const pw = await open({ settings: plainRings() });
  await pw.click(".nav-rings .nav-ring:has-text('Nothing selected')");
  await pw.evaluate(() => {
    window.__kept = [document.querySelector(".page"), document.querySelector("aside.insp")]; window.__inspMuts = 0;
    new MutationObserver((m) => { window.__inspMuts += m.length; }).observe(window.__kept[1], { subtree: true, childList: true, attributes: true, characterData: true });
  });
  await pw.click(".nav-rings .nav-ring:has-text('Text')");
  const kept = await pw.evaluate(() => [window.__kept[0] === document.querySelector(".page"), window.__kept[1] === document.querySelector("aside.insp"), window.__inspMuts, curRing().id]);
  ok(kept.join() === "true,true,0,text" && (await pw.$$(".ring-stage .rpill")).length === 4, "a ring switch keeps the page and the pane untouched, the ring repainted: " + kept);
  await pw.click(".sc-main:has-text('Make it shorter')");
  ok(order(await saved(pw, (x) => pillIn(x, "Shorter")), "text").at(-1) === "Shorter", "a card of the kept pane adds to the ring shown");
  await pw.close();

  // 2. The ring page: the ring and the right pane; the media pills have their icons
  let p = await open({ settings: plainRings() }, false, { clock: true });   // (the clock for dropAt)
  await p.click(".nav-rings .nav-ring:has-text('Nothing selected')");
  const prevD = await p.$eval(".rpill:has-text('Prev') svg.lic path", (e) => e.getAttribute("d"));
  ok(prevD === lib.ICONS["skip-prev"][0], "Prev shows the skip-prev icon by itself");
  ok(await p.isVisible(".rpill:has-text('Next') svg.lic") && await p.isVisible(".rpill:has-text('Ask') svg.logo"), "Next its icon, an AI pill its model's logo");
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "settings-rings.png") });

  // 3. No + in the ring, just its pills. The right pane is always open: Add pill and Edit ring as tabs; Basics and Ready-made
  // as cards; search; click to add at the end, drag onto the ring to put it where it's dropped
  ok(!(await p.$(".ring-stage .slot, .slot-b, .slot-pop")) && (await p.$$(".ring-stage .rpill")).length === 4, "no + spots and no Add pill | Add ring popover: the ring's 4 pills");
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  const ringItems = await p.$$eval(".lk-ring button, .lk-ring a", (e) => e.map((x) => x.textContent));
  await p.click(".pane-tabs .seg-b:has-text('Add pill')");
  ok(!ringItems.some((t) => /Add pill|Add ring/.test(t)) && !ringItems.includes("Preset…") && !ringItems.includes("Gallery"), "Edit ring's ring controls have no Add pill, Add ring, Preset… or Gallery: " + ringItems);
  const tabs = await p.$$eval(".insp.shelf .pane-tabs[role=radiogroup] [role=radio]", (e) => e.map((x) => x.textContent + ":" + x.getAttribute("aria-checked")));
  ok(tabs.join() === "Add pill:true,Edit ring:false" && await p.isVisible(".shelf .search"), "the pane is open at first: tabs Add pill (picked) and Edit ring, a search");
  ok(!(await p.$(".sh-for, .sh-groups")) && !/Ring presets/.test(await p.textContent(".insp")), "no 'adding to' bar, no category chips, no Pills / Ring presets tabs");
  const heads = () => p.$$eval(".sh-list h3", (e) => e.map((x) => x.textContent));
  const cards = (sec) => p.$$eval(`.sh-list ul[aria-labelledby='${sec}'] .sc-main .sc-l`, (e) => e.map((x) => x.textContent));
  ok((await heads()).join() === "Basics,Ready-made", "two sections: Basics, then Ready-made");
  // How many Ready-made cards (READY in steps.js); every card is a Basics' or one of these
  const READY_N = 78;
  // Each of these Ready-made pills builds its chain from existing steps: types in order, an If's lanes as [yes|no]; it has a card
  // icon and a place in READY
  const SHAPES = {
    paste_plain: "if[notify,stop|],paste", clean_text: "transform,transform,transform,paste", clean_list: "transform,transform,transform,transform,transform,paste",
    pull_out: "ask,if[transform|transform],transform,if[notify,stop|],copy,notify", calc: "transform,copy,notify", datetime: "paste",
    plain_lang: "ai,paste", action_items: "ai", draft_email: "ai", tone: "ai,notify",
    screen_text: "screenshot,readtext,if[notify,stop|],copy,notify", screen_translate: "screenshot,readtext,ai", explain_screen: "screenshot,ai,panel", shot_note: "screenshot,note", copy_color: "pickcolor,copy,notify",
    dictate: "ask,paste", dictate_polish: "ask,ai,paste",
    file_paths: "if[notify,stop|],copy,notify", save_clip: "savefile", share_images: "convert", ai_rename: "if[notify,stop|],ask,transform,ai,transform,transform,panel,ask,if[rename|]", undo_rename: "rename",
    mic_mute: "media", sound_out: "media", awake: "ask,if[system,notify|],if[system,notify|],if[system,notify|]", theme: "system", on_top: "window",
    search_with: "ask,if[open|],if[open|],if[open|],if[open|]",
    rewrite_as: "ask,ai,paste", pick_one: "transform,notify", json_format: "transform,paste", clean_link: "if[|notify,stop],transform,transform,copy,notify",
    hold: "if[paste|set,notify]", journal: "append", triage: "ai,if[append,notify|],if[append,notify|],if[append,notify|],if[notify|]", maps: "open", email_to: "transform,open",
    meeting_mute: "media,media,if[media|],if[media|]", clip_text: "readtext,if[notify,stop|],copy,notify", save_shot: "screenshot,savefile", snap_left: "window", snap_right: "window",
    night: "system,system", wifi: "system", bluetooth: "system",
  };
  const shapes = await p.evaluate((ids) => ids.map((id) => {
    const r = RECIPES.find((x) => x.id === id);
    if (!r) return [id, "missing"];
    const flat = (l) => l.map((s) => s.type + (s.yesSteps || s.noSteps ? `[${flat(s.yesSteps || [])}|${flat(s.noSteps || [])}]` : "")).join(",");
    return [id, flat(r.build("selection", "fast", r.option ? r.option.def : null, null).steps), !!r.lib, READY.some((x) => x.r === r)];
  }), Object.keys(SHAPES));
  ok(shapes.every(([id, sh, lib, ready]) => sh === SHAPES[id] && lib && ready), "each listed Ready-made pill builds its chain, has an icon and a card: " + JSON.stringify(shapes.filter(([id, sh, lib, ready]) => sh !== SHAPES[id] || !lib || !ready)));
  const built = await p.evaluate(() => ["paste_plain", "clean_text", "calc", "datetime", "pull_out"].map((id) => RECIPES.find((r) => r.id === id)).map((r) => [r.build("selection", "fast"), r.build("empty", "fast")]));
  ok(built[0][0].steps[0].source === "clipboard" && built[0][0].steps[0].test === "empty" && built[0][0].steps[1].text === "{clipboard}" && built[1][0].steps[0].text === "{selection}"
    && built[1][1].steps[0].source === "clipboard" && built[1][1].steps[1].text === "{clipboard}" && built[1][0].steps.every((s, i) => i === 3 || s.regex === true)
    && built[2][1].input === "prompt" && built[2][1].steps[0].text === "{prompt}" && built[2][0].steps[0].op === "calc" && built[3][0].steps[0].text === "{date} {time}"
    && built[4][0].steps[0].options.join() === "Links,Email addresses" && built[4][0].steps[1].yesSteps[0].what === "link" && built[4][0].steps[1].noSteps[0].what === "email" && built[4][0].steps[2].text === "{s3.text}{s4.text}",
  "Paste plain text pastes the copied text; Clean up cleans the selection (nothing selected: the copied text); Calculate asks when nothing is selected; the date and time; one pill for links or emails");
  // a recipe's pill as built for a ring of selected text (or of nothing selected)
  const build = (id, c = "selection") => p.evaluate(([id, c]) => { const r = RECIPES.find((x) => x.id === id); return r.build(c, "fast", r.option ? r.option.def : null, null); }, [id, c]);
  const [items, email, emailTyped, tone] = [await build("action_items"), await build("draft_email"), await build("draft_email", "empty"), await build("tone")];
  ok(items.steps[0].panel === true && /owner and deadline/.test(items.steps[0].message) && /decisions/.test(items.steps[0].message) && email.steps[0].panel === true && email.steps[0].message.endsWith("{selection}")
    && emailTyped.input === "prompt" && emailTyped.steps[0].message.endsWith("{prompt}") && (await build("plain_lang")).steps[0].panel === false,
  "Action items (tasks, owners, deadlines, decisions) and Draft an email show in the chat panel; Plain language pastes");
  ok(tone.steps[0].model === "jev" && tone.steps[0].questions[0].kind === "rate" && tone.steps[0].questions[0].levels.length === 5 && tone.steps[1].text === "Tone: {s1.q1}", "Check the tone: Jev rates it, the status pill says which level");
  const shots = await Promise.all(["screen_text", "screen_translate", "explain_screen", "shot_note"].map((id) => build(id)));
  ok(shots.every((x) => x.steps[0].capture === "region") && shots[0].steps[3].text === "{s2.text}" && /into English/.test(shots[1].steps[2].message) && shots[1].steps[2].panel === true
    && shots[2].steps[1].panel === false && shots[2].steps[2].text === "{s2.answer}" && shots[3].steps[1].what === "{s1.picture}" && (await build("copy_color")).steps[1].text === "{s1.hex}",
  "the screen pills drag a region; Translate shows in the panel; Explain sends the picture to a writing step, the panel shows its answer; the picture goes to the note; the color's hex is copied");
  const [said, polished] = [await build("dictate"), await build("dictate_polish")];
  ok([said, polished].every((x) => x.steps[0].mode === "type" && x.steps[0].listen === true) && said.steps[1].text === "{s1.text}" && /\{s1\.text\}/.test(polished.steps[1].message) && polished.steps[2].text === "{result}",
  "Dictate here and Dictate and polish listen as the bar opens, then paste what was heard (polished by the AI)");
  const [paths, saveClip, share, names, undo] = await Promise.all(["file_paths", "save_clip", "share_images", "ai_rename", "undo_rename"].map((id) => build(id)));
  const rn = names.steps;
  ok(paths.steps[0].source === "files" && paths.steps[1].text === "{files}" && saveClip.steps[0].from === "clipboard" && saveClip.steps[0].folder === "documents"
    && share.steps[0].format === "jpg" && share.steps[0].resize === "long" && share.steps[0].px === 1920 && undo.steps[0].action === "undo"
    && rn[0].source === "files" && rn[0].test === "empty" && rn[1].mode === "type" && rn[2].text === "{files}" && rn[3].panel === false && /\{s3\.text\}/.test(rn[3].message) && !/\{files\}/.test(rn[3].message)
    && rn[4].text === "{s4.answer}" && rn[6].text === "{s6.text}" && rn[7].options.join() === "Rename,Cancel" && rn[8].values.join() === "Rename" && rn[8].yesSteps[0].how === "ai" && rn[8].yesSteps[0].names === "{s5.text}",
  "the file pills: paths, the clipboard into Documents, JPEG copies, undo; Suggest better filenames stops with no files, sends only names, drops their dots, shows them, renames only on Rename");
  // the Rust test clean_up_recipes runs these recipes' patterns through the engine: it names each one as the recipes do
  const engineSrc = fs.readFileSync(path.join(root, "src", "core", "engine", "mod.rs"), "utf8");
  const patterns = await p.evaluate(() => ["clean_text", "clean_list", "ai_rename"].flatMap((id) => flatSteps(RECIPES.find((r) => r.id === id).build("selection", "fast").steps).filter((s) => s.regex).map((s) => s.find)));
  const unpinned = [...new Set(patterns)].filter((f) => !engineSrc.includes(JSON.stringify(f)));
  ok(patterns.length === 8 && !unpinned.length, "every Clean up, Clean a list and Better file names pattern is pinned in the Rust test: " + unpinned.join(" | "));
  const [mic, sout, awake, theme, top] = await Promise.all(["mic_mute", "sound_out", "awake", "theme", "on_top"].map((id) => build(id)));
  const aw = awake.steps.slice(1).map((s) => `${s.values[0]}:${s.yesSteps[0].awake}${s.yesSteps[0].minutes ? s.yesSteps[0].minutes : ""}`);
  ok(mic.steps[0].action === "mic" && sout.steps[0].action === "output" && !sout.steps[0].device && awake.steps[0].options.join() === "On,1 hour,Off" && aw.join() === "On:on,1 hour:for60,Off:off"
    && theme.steps[0].theme === "switch" && top.steps[0].action === "top" && top.steps[0].target === "front" && !("onTop" in top.steps[0]),
  "the desktop pills: mic, next output, keep awake on / an hour / off, theme switch, the front window on top or not: " + aw);
  const [sw, swTyped, sum] = [await build("search_with"), await build("search_with", "empty"), await build("summarize")];
  const sites = (x) => x.steps.slice(1).map((s) => `${s.values[0]}>${s.yesSteps[0].url.replace(/^https:\/\/([^/]+).*?(\{\w+\})$/, "$1 $2")}`).join();
  ok(sw.steps[0].options.join() === "Google,YouTube,Maps,Wikipedia" && sites(sw) === "Google>www.google.com {selection},YouTube>www.youtube.com {selection},Maps>www.google.com {selection},Wikipedia>en.wikipedia.org {selection}"
    && swTyped.input === "prompt" && sites(swTyped).split(",").every((s) => s.endsWith("{prompt}")), "Search with… opens the picked site for the selection, or for what you type: " + sites(sw));
  ok(sum.steps[0].files === true && sum.steps[0].panel === true && sum.steps[0].message.endsWith("{selection}"), "Summarize sends selected files too");
  // the pills built from the step catalogue: what each step is set to
  const [rw, rwTyped, pick, json, clean, hold, jr, jrTyped, sorted, maps, mail, meet, clipText, shot, left, right, night, wifi, bt] = await Promise.all([["rewrite_as"], ["rewrite_as", "empty"],
    ["pick_one"], ["json_format"], ["clean_link"], ["hold"], ["journal"], ["journal", "empty"], ["triage"], ["maps"], ["email_to"], ["meeting_mute"], ["clip_text"], ["save_shot"],
    ["snap_left"], ["snap_right"], ["night"], ["wifi"], ["bluetooth"]].map(([id, c]) => build(id, c)));
  ok(rw.steps[0].options.join() === "Formal,Friendly,Shorter,Simpler,Confident" && rw.steps[1].panel === false && /\{s1\.choice\}/.test(rw.steps[1].message) && rw.steps[1].message.includes("{selection}")
    && rw.steps[2].text === "{result}" && rwTyped.input === "prompt" && rwTyped.steps[1].message.includes("{prompt}"), "Rewrite as… asks the style, rewrites in it and pastes; typed on the empty ring");
  ok(pick.steps[0].op === "random" && pick.steps[1].text === "{s1.text}" && json.steps[0].op === "json-format" && json.steps[1].text === "{s1.text}", "Pick one shows a random line; Format JSON pastes it laid out");
  // (JS regex as a stand-in for the engine's PCRE: the lookbehind and lookaheads read alike)
  const pcre = (f) => { const m = /^([a-zA-Z]*)\)/.exec(f); return new RegExp(m ? f.slice(m[0].length) : f, (m && m[1].includes("i") ? "i" : "") + "g"); };
  const tidy = (u) => u.replace(pcre(clean.steps[1].find), "").replace(pcre(clean.steps[2].find), "");
  const links = [["https://x.test/a?utm_source=x&id=7&UTM_Medium=y", "https://x.test/a?id=7"], ["https://x.test/a?id=7&fbclid=abc#top", "https://x.test/a?id=7#top"],
    ["https://x.test/a?gclid=1", "https://x.test/a"], ["https://x.test/a?gclidx=1&q=utm_source", "https://x.test/a?gclidx=1&q=utm_source"]];
  ok(clean.steps[0].test === "link" && clean.steps[0].noSteps.at(-1).type === "stop" && clean.steps.slice(1, 3).every((s) => s.regex === true) && clean.steps[2].text === "{s2.text}"
    && clean.steps[3].text === "{s3.text}" && links.every(([u, want]) => tidy(u) === want), "Copy clean link drops tracking parts and keeps the rest: " + JSON.stringify(links.map(([u]) => tidy(u))));
  // a kept value is known in the pill that sets it, not in another (why Hold this both holds and pastes)
  const held = await p.evaluate(() => { const b = RECIPES.find((r) => r.id === "hold").build("selection", "fast"), paste = b.steps[0].yesSteps[0], path = pathTo(b.steps, paste);
    return [resolve("held_text", { path, before: path, all: flatSteps(b.steps) }).state, resolve("held_text", { path: [], before: [], all: [] }).state, setId(b.steps[0].noSteps[0].name)]; });
  ok(hold.steps[0].source === "selection" && hold.steps[0].test === "empty" && hold.steps[0].yesSteps[0].text === "{held_text}" && hold.steps[0].noSteps[0].keep === true
    && hold.steps[0].noSteps[0].value === "{selection}" && held.join() === "ok,gone,held_text", "Hold this keeps the selection between runs and pastes it with nothing selected: " + held);
  ok(jr.steps[0].file === "Journal.md" && jr.steps[0].stamp === true && jr.steps[0].text === "{selection}" && jrTyped.input === "prompt" && jrTyped.steps[0].text === "{prompt}",
    "Add to journal adds the selection (or what you type) to Journal.md with the date");
  const none = sorted.steps[4];
  const lists = sorted.steps.slice(1, 4).map((s) => `${s.source}:${s.test}:${s.values.join()}>${s.yesSteps[0].file}:${s.yesSteps[0].text}`).join();
  ok(sorted.steps[0].model === "jev" && sorted.steps[0].input === "{selection}" && sorted.steps[0].questions[0].kind === "sort" && sorted.steps[0].questions[0].choices.map((c) => c.name).join() === "Ideas,Tasks,Questions"
    && lists === "s1.q1:contains:Ideas>Ideas.md:{selection},s1.q1:contains:Tasks>Tasks.md:{selection},s1.q1:contains:Questions>Questions.md:{selection}"
    && none.test === "not-contains" && none.values.join() === "Ideas,Tasks,Questions" && none.yesSteps[0].text === "Not sure which list",
  "Sort into lists: Jev sorts it, each list adds to its own file, and none says so: " + lists);
  ok(maps.steps[0].url === "https://www.google.com/maps/search/{selection}" && mail.steps[0].op === "trim" && mail.steps[1].url === "mailto:{s1.text}", "Open in Maps; Email this address opens a mailto link");
  const follows = meet.steps.slice(2).map((s) => `${s.match}:${s.conds.map((c) => `${c.source} ${c.test} ${c.values.join()}`).join("+")}>${s.yesSteps[0].action}:${s.yesSteps[0].player}`).join();
  ok(meet.steps.slice(0, 2).map((s) => s.action).join() === "mic,mute" && meet.steps[1].player === "system"
    && follows === "all:s1.muted is Yes+s2.muted is No>mute:system,all:s1.muted is No+s2.muted is Yes>mute:system" && clipText.steps[0].picture === "copied" && clipText.steps[2].text === "{s1.text}"
    && shot.steps[0].capture === "region" && shot.steps[1].text === "{s1.picture}" && shot.steps[1].folder === "documents" && /\.png$/.test(shot.steps[1].name),
  "Meeting mute switches the mic and the sound, then the sound again when it doesn't match the mic: " + follows + "; the copied picture's text is copied; a dragged screenshot saves in Documents");
  ok([left, right].map((x) => `${x.steps[0].action}:${x.steps[0].target}:${x.steps[0].place}`).join() === "move:front:left-half,move:front:right-half"
    && night.steps.map((s) => `${s.action}:${s.theme || s.change + s.amount}`).join() === "theme:dark,brightness:to30" && [wifi, bt].map((x) => `${x.steps[0].radio}:${x.steps[0].turn}`).join() === "wifi:toggle,bluetooth:toggle",
  "Snap left and right, Night mode (dark and 30%), Wi-Fi and Bluetooth on or off");
  // Reply asks first (an empty answer still drafts one), Find on screen clicks after Click it, the volume dial
  // turns Windows' volume; plain Last answer stays a recipe (the builder still gets it), not a card
  const [reply, find, dialV] = [await build("reply"), await build("find_screen"), await build("dial_volume")];
  ok(reply.steps.map((s) => s.type).join() === "ask,ai" && reply.steps[0].mode === "type" && reply.steps[0].question === "What do you want to say?" && /\{s1\.text\}\n\{selection\}$/.test(reply.steps[1].message) && reply.steps[1].panel === true,
    "Reply asks what to say, then drafts in the panel");
  ok(find.steps.map((s) => s.type).join() === "screenshot,ai,box,ask,if" && find.steps[3].options.join() === "Click it,Cancel" && find.steps[4].values.join() === "Click it"
    && find.steps[4].yesSteps[0].type === "click" && find.steps[4].yesSteps[0].where === "{s2.spot}" && find.steps[2].where === "{s2.spot}", "Find on screen boxes it, then clicks its spot on Click it");
  ok(dialV.steps[0].player === "system" && dialV.label === "Volume" && (await p.evaluate(() => !!RECIPES.find((r) => r.id === "last") && !READY.some((x) => x.r.id === "last"))), "the volume dial turns Windows' volume; Last answer is a recipe, not a card");
  // a load changes nothing in these pills: its steps are already as normSteps keeps them (no field it drops or rewrites)
  const loadKept = await p.evaluate((ids) => {
    const canon = (x) => JSON.stringify(x, (k, v) => (k === "id" && /^s\d+$/.test(v) ? undefined : v && typeof v === "object" && !Array.isArray(v) ? Object.fromEntries(Object.keys(v).sort().map((key) => [key, v[key]])) : v));
    return ids.filter((id) => { const r = RECIPES.find((x) => x.id === id), raw = r.build("selection", "fast", r.option ? r.option.def : null, null).steps; return canon(normSteps(JSON.parse(JSON.stringify(raw)))) !== canon(raw); });
  }, [...Object.keys(SHAPES), "reply", "find_screen", "dial_volume", "summarize"]);
  ok(!loadKept.length, "a load keeps these pills' steps as built: " + loadKept.join());
  // an If on a Pick one's choice uses a test the editor lists for text (contains, and its card shows the choice), never is
  const onChoice = await p.evaluate((ids) => ids.flatMap((id) => { const r = RECIPES.find((x) => x.id === id); return flatSteps(r.build("selection", "fast", r.option ? r.option.def : null, null).steps)
    .filter((s) => s.type === "if" && /\.choice$/.test(s.source)).map((s) => `${id}:${s.test}:${TEXT_TESTS.includes(s.test)}`); }), [...Object.keys(SHAPES), "find_screen"]);
  ok(onChoice.length === 10 && onChoice.every((x) => x.endsWith(":contains:true")), "every If on a choice is 'contains', a test the editor shows: " + onChoice.join());
  ok((await cards("shBasics")).join() === "Ask AI,Rewrite,Open a website,Run a program,Press keys,Record and replay,Find files,Media,Ring,Bookmarks,Clipboard", "Basics: " + (await cards("shBasics")));
  ok((await cards("shReady")).length === READY_N && (await cards("shReady"))[0] === "Improve writing" && (await cards("shReady")).includes("Volume dial") && !(await cards("shReady")).includes("Last answer") && !(await cards("shReady")).includes("Play / Pause") && !(await p.$(".sh-all")),
    "Ready-made: every pill, the dials too, none of the music ones, no Show all");
  // one scroll bar: the list scrolls, the pane round it never does (its foot sits flush on the pane's padding)
  for (const [w, h] of [[1160, 760], [1360, 900], [1000, 600]]) {
    await p.setViewportSize({ width: w, height: h });
    await settled(p);
    const sc = await p.$eval(".insp.shelf", (e) => ({ pane: e.scrollHeight - e.clientHeight, list: e.querySelector(".sh-list").scrollHeight > e.querySelector(".sh-list").clientHeight }));
    ok(sc.pane <= 0 && sc.list, `${w} × ${h}: only the list scrolls, not the pane: ` + JSON.stringify(sc));
  }
  // a narrow window: a label too long for one line ("Record and replay") wraps whole onto two, and its row grows
  const wrap = await p.$$eval(".sh-list .sc-main", (e) => e.map((x) => { const l = x.querySelector(".sc-l"); return [l.textContent, l.scrollWidth <= l.clientWidth && l.scrollHeight <= l.clientHeight, l.scrollHeight > 20, Math.round(x.getBoundingClientRect().height)]; }));
  const rr = wrap.find((w) => w[0] === "Record and replay");
  ok(rr[1] && rr[2] && rr[3] > 38 && wrap.filter((w) => !w[1]).map((w) => w[0]).join() === "Open conversation about…", "1000 wide: Record and replay wraps whole, its tile taller; only a three-line label is cut: " + JSON.stringify(wrap.filter((w) => !w[1] || w[2])));
  await p.setViewportSize({ width: 1160, height: 760 });
  await settled(p);
  ok((await p.$$eval(".sh-grid", (g) => g.every((x) => getComputedStyle(x).gridTemplateColumns.split(" ").length === 2))), "both sections are two columns");
  ok((await p.$$eval(".sh-list .sc-main", (e) => e.every((x) => x.querySelector(":scope > svg.lic")))) && !(await p.$(".insp.shelf svg.logo, .insp.shelf img")), "every card has a task icon and none a provider's logo");
  // Picker tiles: 156 × 38 (the pane's 1 px hairline makes it 155.5), padding 7 10, gap 8, radius 10, --s1 with a --hair
  // rim, a 15 px t2 icon centred on the label's capitals (its margin box: caps to baseline), the label 600 t1 from the left;
  // flat, not the ring's glass pill. A label too long for one line wraps: its row grows
  const look = await p.$$eval(".sh-list .sc-main", (e) => e.map((x) => {
    const cs = getComputedStyle(x), b = x.getBoundingClientRect(), svg = x.querySelector("svg"), ic = svg.getBoundingClientRect(), l = x.querySelector(".sc-l"), lb = l.getBoundingClientRect();
    return { t: l.textContent, w: b.width, h: b.height, pad: cs.padding, gap: cs.columnGap, rad: cs.borderRadius, bg: cs.backgroundColor, rim: cs.boxShadow, filter: cs.backdropFilter, ink: getComputedStyle(l).color + " " + getComputedStyle(l).fontWeight,
      icon: ic.width + " " + getComputedStyle(svg).color, capMid: Math.abs((ic.top + ic.bottom) / 2 - (lb.top + lb.bottom + parseFloat(getComputedStyle(l).marginBottom)) / 2), one: l.scrollHeight < 20, left: Math.abs(ic.left - b.left - 10), kids: x.children.length,
      col: x.closest("li").getBoundingClientRect().width < x.closest("ul").getBoundingClientRect().width / 2 };
  }));
  const tile = (c) => Math.abs(c.w - 156) <= 0.5 && (c.one ? c.h >= 38 && c.h < 40 : c.h < 46) && c.pad === "7px 10px" && c.gap === "8px" && c.rad === "10px" && c.bg === "rgba(255, 255, 255, 0.05)" && c.rim === "rgba(255, 255, 255, 0.08) 0px 0px 0px 0.5px inset"
    && c.filter === "none" && c.ink === "rgb(237, 235, 231) 600" && c.icon === "15 rgb(170, 168, 164)" && c.capMid < 0.6 && c.left < 0.5 && c.kids === 2 && c.col;
  ok(look.length === READY_N + 11 && look.every(tile), "the cards are 156 × 38 picker tiles (taller for two lines), the icon on the label's capitals, one column each: " + JSON.stringify(look.filter((c) => !tile(c))));
  // a label too long for two lines ends in an ellipsis inside the padding, and its tooltip starts with the whole name
  await p.$eval(".scard[data-k='formal'] .sc-l", (e) => { e.textContent = "A much longer pill name than fits on two lines"; });
  const long = await p.$eval(".scard[data-k='formal'] .sc-main", (x) => { const l = x.querySelector(".sc-l"), lb = l.getBoundingClientRect(), b = x.getBoundingClientRect(); return { cut: l.scrollHeight > l.clientHeight, over: lb.right - (b.right - 10), ell: getComputedStyle(l).textOverflow }; });
  await p.hover(".scard[data-k='formal'] .sc-main");
  ok(long.cut && long.over <= 0.5 && long.ell === "ellipsis" && (await p.$eval(".scard[data-k='formal'] .sc-main", (x) => x.dataset.tip || x.title)).startsWith("More formal. "), "a long label ends in … on its second line, before the padding; the tooltip names it whole: " + JSON.stringify(long));
  await p.mouse.move(1, 1);
  // one word too long for a line breaks onto the second, which ends in …
  await p.$eval(".scard[data-k='formal'] .sc-l", (e) => { e.textContent = "Bildschirmaufnahmeeinstellungsübersichtsseite"; });
  const word = await p.$eval(".scard[data-k='formal'] .sc-main", (x) => { const l = x.querySelector(".sc-l"), lb = l.getBoundingClientRect(), b = x.getBoundingClientRect(); return { clamped: l.scrollHeight > l.clientHeight, wide: l.scrollWidth <= l.clientWidth, over: lb.right - (b.right - 10) }; });
  ok(word.clamped && word.wide && word.over <= 0.5, "a long word breaks onto line two and is clamped there, inside the padding: " + JSON.stringify(word));
  await p.$eval(".scard[data-k='formal'] .sc-l", (e) => { e.textContent = "More formal"; });
  // initTips moves title to data-tip while its tip shows: going from the tile's padding onto its label must not put it back
  const tb = await p.locator(".scard[data-k='formal'] .sc-main").boundingBox();
  await p.mouse.move(tb.x + 3, tb.y + tb.height / 2);
  await p.mouse.move(tb.x + 60, tb.y + tb.height / 2);
  ok(await p.$eval(".scard[data-k='formal'] .sc-main", (x) => !x.hasAttribute("title") && !!x.dataset.tip), "padding, then label: no native title next to the tip");
  await p.mouse.move(1, 1);
  ok(!(await p.$(".sh-list small")), "no description line");
  ok((await p.textContent(".scard[data-k='translate'] .sc-main")) === "Translate" && !(await p.$(".sh-list .dd")) && (await p.textContent(".scard[data-k='ask_noweb'] .sc-main")) === "Ask AI",
    "short names: Translate (no language on the card), Ask AI");
  ok(!(await p.$eval(".sc-main", (e) => e.draggable)), "cards are picked up by the pointer, not by the browser's drag (tests/ring-drag-*.test.js)");
  await shotWin(p, "settings-pane-add.png");
  const cardIcon = (k) => p.$eval(`.scard[data-k='${k}'] svg.lic path`, (e) => e.getAttribute("d"));
  const ready = await cards("shReady");
  ok(ready.includes("Yes or no check") && !ready.includes("Ask Jev") && (await cardIcon("jev_own")) === lib.ICONS.check[0]
    && !(await p.$$eval(".sh-list .gh h3, .sh-list h3", (hs) => hs.some((h) => h.textContent.trim() === "Jev"))), "a Ready-made Yes or no check with the check, no Ask Jev card or Jev group: " + ready);
  await shotWin(p, "shelf-yes-no-check.png", 1360, 900, () => p.$eval(".scard[data-k='jev_own']", (e) => e.scrollIntoView({ block: "center" })));
  ok((await p.textContent(".scard[data-k='ask_web'] .sc-main")) === "Ask AI" && (await cardIcon("ask_web")) === lib.ICONS.internet[0], "web search's card is Ask AI with the internet globe");
  await shotWin(p, "settings-pane-add-scrolled.png", 1360, 900, () => p.$eval(".sh-list", (e) => { e.scrollTop = e.scrollHeight; }));
  await p.fill(".search input", "youtube");
  ok((await heads()).join() === "Ready-made" && (await cards("shReady")).join() === "Search YouTube", "search narrows the shelf: " + (await cards("shReady")));
  await p.fill(".search input", "rewrite");
  ok((await heads()).join() === "Basics,Ready-made" && (await cards("shBasics")).join() === "Rewrite", "search filters both sections: " + (await heads()) + " " + (await cards("shBasics")));
  await p.fill(".search input", "jev");
  ok((await heads()).join() === "Ready-made" && (await cards("shReady")).join() === "Sort into lists,Is it a scam?,Improve, after a fact check,Quick yes/no,Find on screen", "the pills that name Jev are Ready-made: " + (await heads()) + " " + (await cards("shReady")));
  await p.fill(".search input", "yes or no");
  ok((await cards("shReady")).includes("Yes or no check"), "Yes or no check is found by its name: " + (await cards("shReady")));
  await p.fill(".search input", "jev");
  ok((await cardIcon("find_screen")) === lib.ICONS["area-search"][0], "Find on screen's card has the area-search icon");
  await p.fill(".search input", "web search");
  ok((await cards("shReady")).join() === "Ask AI", "a card's old name still finds it: " + (await cards("shReady")));
  await p.fill(".search input", "zzzz");
  ok(await p.isVisible(".sh-none"), "nothing found says so");
  await p.fill(".search input", "");
  // All | AI | No AI: the shared segmented control under the search; AI is read from what a card builds (an Ask AI step)
  const seg = (v) => p.click(`.sh-ai .seg-b:text-is('${v}')`);
  const picked = () => p.textContent(".sh-ai .seg-b[aria-checked='true']");
  ok(await p.$eval(".insp.shelf .search", (s) => s.nextElementSibling.matches(".seg.sh-ai[role=radiogroup]") && [...s.nextElementSibling.querySelectorAll(".seg-b")].map((b) => b.textContent).join() === "All,AI,No AI")
    && (await picked()) === "All", "the filter: All, AI, No AI under the search, All picked");
  await seg("AI");
  const aiReady = await cards("shReady");
  ok((await cards("shBasics")).join() === "Ask AI,Rewrite" && ["Improve writing", "Summarize", "Is it a scam?", "Find on screen", "Link or summary"].every((t) => aiReady.includes(t)) && !aiReady.includes("Google it"),
    "AI: the cards with an Ask AI step (Jev's and lanes' too): " + aiReady);
  await seg("No AI");
  const noReady = await cards("shReady");
  ok((await cards("shBasics")).join() === "Open a website,Run a program,Press keys,Record and replay,Find files,Media,Ring,Bookmarks,Clipboard" && noReady.includes("Google it") && !noReady.includes("Improve writing")
    && aiReady.length + noReady.length === READY_N && !aiReady.some((t) => noReady.includes(t)), "No AI: the rest; each Ready-made card in one of the two: " + noReady);
  // a new recipe sorts itself: an Ask AI step only inside an If's lane is AI
  await p.evaluate(() => {
    RECIPES.push({ id: 'zz_new', title: 'Zz new', desc: '', short: '', group: '', lib: 'check', build: (c, m) => ({ label: 'Zz', steps: [{ type: 'if', source: 'selection', test: 'link', yesSteps: [ST.open('{link}')], noSteps: [ST.ai(m, '', '{selection}')] }] }) });
    READY.push({ r: RECIPES.at(-1), title: 'Zz new' });
    paintShelfList();
  });
  ok(!(await cards("shReady")).includes("Zz new"), "a new recipe with Ask AI in a lane isn't No AI");
  await seg("AI");
  ok((await cards("shReady")).includes("Zz new"), "it is AI, read from its steps");
  await p.evaluate(() => { READY.pop(); RECIPES.pop(); paintShelfList(); });
  // a search looks through all of them: typing sets All
  await seg("No AI");
  await p.fill(".search input", "improve");
  ok((await picked()) === "All" && (await cards("shReady")).includes("Improve writing"), "a search spans all three (it sets All): " + (await cards("shReady")));
  await p.fill(".search input", "");
  const before = (await p.$$(".rpill")).length;
  await p.click(".sc-main:has-text('Make it shorter')");
  let s = await saved(p, (x) => pillIn(x, "Shorter"));
  ok((await p.$$(".rpill")).length === before + 1 && order(s, "text").at(-1) === "Shorter" && pillIn(s, "Shorter").icon === "scissor", "a click adds the pill at the ring's end with its recipe's icon, not auto: " + order(s, "text"));
  ok(await p.isVisible(".shelf .search") && await p.isVisible(".rpill:has-text('Shorter') svg.lic"), "the pane stays on Add pill; the ring shows the task icon, not a provider's logo");
  await p.click(".scard[data-k='ask_noweb'] .sc-main");
  s = await saved(p, (x) => pillIn(x, "Ask"));
  ok(pillIn(s, "Ask").icon === "auto" && pillIn(s, "Ask").steps[0].type === "ai" && pillIn(s, "Ask").steps[0].panel === true, "Ask AI keeps auto (its model's logo on the ring)");
  await dropAt(p, ".scard[data-k='formal'] .sc-main", 0.2, -1);
  s = await saved(p, (x) => pillIn(x, "Formal"));
  ok(order(s, "text")[0] === "Formal" && pillIn(s, "Formal").slot === "top" && await p.isVisible(".rpill[aria-label^='Formal, 1 of 7']"), "dragging a card onto the ring's top puts it first: " + order(s, "text"));
  // the tabs: Edit ring shows the ring's look, then back to Add pill
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  ok((await p.isVisible(".insp .lk")) && !(await p.$(".search")) && (await p.getAttribute(".pane-tabs .seg-b.on", "aria-checked")) === "true" && (await p.textContent(".pane-tabs .seg-b.on")) === "Edit ring", "Edit ring: the ring's look and settings");
  await shotWin(p, "settings-pane-edit.png");
  await p.focus(".pane-tabs .seg-b.on");
  await p.keyboard.press("ArrowLeft");
  ok((await p.isVisible(".search")) && (await p.evaluate(() => document.activeElement.textContent)) === "Add pill", "the arrow keys move between the tabs");

  // 4. Undo (title bar and Ctrl+Z) takes back the last change
  ok(await p.isVisible(".undo-b"), "Undo shows once something changed");
  await p.click(".undo-b");
  ok(!(await p.isVisible(".rpill:has-text('Formal')")) && await p.isVisible(".rpill:has-text('Shorter')"), "Undo takes back the last add");
  await p.keyboard.press("Control+z");
  ok(!(await p.isVisible(".rpill:has-text('Ask')")), "Ctrl+Z the one before");
  await p.keyboard.press("Control+z");
  ok(!(await p.isVisible(".rpill:has-text('Shorter')")), "and the one before that");
  s = await saved(p, (x) => !pillIn(x, "Shorter") && !pillIn(x, "Formal"));
  ok(!!s, "and it's saved");

  // 5. Edit ring's Add row: Paste… only; no ring presets
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  const addRow = await p.$$eval(".lk-ring .row", (rows) => { const r = rows.find((x) => x.querySelector(".lab") && x.querySelector(".lab").textContent === "Add");
    return r && [...r.querySelectorAll(".c > *")].map((x) => ({ tag: x.tagName, text: x.textContent })); });
  ok(addRow && JSON.stringify(addRow) === JSON.stringify([{ tag: "BUTTON", text: "Paste…" }]), "the Add row holds only Paste…: " + JSON.stringify(addRow));
  ok(!(await p.$(".lk-ring a")), "Edit ring has no link");
  ok(!(await p.$("button:has-text('Preset…')")) && !/Preset…/.test(await p.textContent("body")), "no Preset… button anywhere");
  ok((await p.evaluate(() => [typeof presetsDialog, typeof RING_PRESETS, typeof applyPreset].join())) === "undefined,undefined,undefined", "no presetsDialog, RING_PRESETS or applyPreset");
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await p.close();

  // 11b. By keyboard: Enter on a card adds its pill at the end of the ring; Escape in the pill editor is Back, to the tab you were on
  p = await open({ settings: plainRings() });
  await p.click(".nav-rings .nav-ring:has-text('Nothing selected')");
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.click(".pane-tabs .seg-b:has-text('Add pill')");
  await p.focus(".scard[data-k='site'] .sc-main");
  await p.keyboard.press("Enter");
  ok(await p.isVisible(".rpill:has-text('Website')") && (await p.evaluate(() => document.activeElement.textContent)).includes("Website"), "Enter on a card adds its pill and puts the focus on it");
  await p.click(".rpill:has-text('Website')");
  await p.waitForSelector("#pillName");
  // The editor's own pill (.ed-pill.hot.sel), picked: its model colour at 20 % with the full colour as its rim, no glass
  const sel = await p.$eval(".ed-pill", (e) => { const c = getComputedStyle(e); return { cls: e.className, rim: c.boxShadow, img: c.backgroundImage, glass: c.backgroundColor, blur: c.backdropFilter }; });
  ok(/\bhot\b/.test(sel.cls) && /\bsel\b/.test(sel.cls) && /^rgb\([^)]*\) 0px 0px 0px 1px inset$/.test(sel.rim) && sel.img === "none" && /\/ 0\.2\)$/.test(sel.glass) && sel.blur === "none",
    "the editor's selected pill: the model colour at 20 %, the full colour as its rim: " + JSON.stringify(sel));
  await p.click("#pillName");
  await p.keyboard.press("Escape");
  ok(await p.isVisible(".pane-tabs") && (await p.textContent(".pane-tabs .seg-b.on")) === "Add pill" && !(await p.$(".pill-panel")) && (await p.evaluate(() => document.activeElement.textContent)).includes("Website"), "Escape in the pill editor goes back to the ring and its tabs, the focus on the pill");
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.click(".rpill:has-text('Website')");
  await p.click(".ed-back");
  ok((await p.textContent(".pane-tabs .seg-b.on")) === "Edit ring" && await p.isVisible(".insp .lk"), "Back returns to the tab you were on");
  await p.setViewportSize({ width: 1200, height: 800 });
  await p.click(".pane-tabs .seg-b:has-text('Add pill')");
  await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
  ok(await p.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth) && await p.$eval(".sh-list", (e) => e.scrollWidth <= e.clientWidth), "a 1200 px window: nothing scrolls sideways");
  await p.screenshot({ path: path.join(out, "settings-pane-narrow.png") });
  await p.close();

  // 16. Right-click a pill: Edit, Replace (the shelf opens for its spot), Remove (after a confirmation)
  p = await open();
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.click(".rpill:has-text('Spelling')", { button: "right" });
  ok((await p.$$eval(".popup .opt", (e) => e.map((x) => x.textContent))).join() === "Edit,Replace…,Move to library,Copy command,Remove", "the menu: Edit, Replace, Move to library, Copy command, Remove");
  await p.screenshot({ path: path.join(out, "settings-pill-menu.png") });
  await p.click(".popup .opt:has-text('Replace')");
  ok((await p.textContent(".pane-head h2")) === "Replace" && await p.isVisible(".pane-head .pane-back") && !(await p.$(".pane-tabs, .sh-foot, .sh-for")), "Replace: the shelf with a back button and the title Replace, no tabs, no bar");
  await shotWin(p, "settings-pane-replace.png");
  await p.click(".pane-back");
  ok(await p.isVisible(".pane-tabs") && (await p.textContent(".pane-tabs .seg-b.on")) === "Edit ring" && !(await p.isVisible(".rpill.out")), "Back: the tabs again, on the tab you were on");
  await p.click(".pane-tabs .seg-b:has-text('Add pill')");
  await p.click(".rpill:has-text('Spelling')", { button: "right" });
  await p.click(".popup .opt:has-text('Replace')");
  await p.keyboard.press("Escape");
  ok(await p.isVisible(".pane-tabs") && await p.isVisible(".rpill:has-text('Spelling')"), "Escape goes back too, nothing replaced");
  await p.click(".rpill:has-text('Spelling')", { button: "right" });
  await p.click(".popup .opt:has-text('Replace')");
  await p.click(".sc-main:has-text('Make it shorter')");
  s = await saved(p, (x) => pillIn(x, "Shorter") && !pillIn(x, "Spelling"));
  ok(s && pillIn(s, "Shorter").slot === "left", "the new pill takes its spot");
  await p.click(".rpill:has-text('Improve')", { button: "right" });
  await p.click(".popup .opt:has-text('Remove')");
  ok((await p.textContent(".modal")).includes("Remove “Improve”?"), "Remove asks first");
  await p.click(".modal .btn:has-text('Cancel')");
  ok(await p.isVisible(".rpill:has-text('Improve')"), "Cancel keeps it");
  await p.click(".rpill:has-text('Improve')", { button: "right" });
  await p.click(".popup .opt:has-text('Remove')");
  await p.click(".modal .btn:has-text('Remove')");
  s = await saved(p, (x) => !pillIn(x, "Improve"));
  ok(!!s && !(await p.isVisible(".rpill:has-text('Improve')")), "Remove takes it out");
  await p.click(".rpill:has-text('Reply')", { button: "right" });
  await p.click(".popup .opt:has-text('Edit')");
  ok((await p.inputValue("#pillName")) === "Reply", "Edit opens its editor");
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
