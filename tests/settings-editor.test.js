// Settings on the mock host, the pill editor: the flow and its inspector, Try it, the icon picker (library, only the
// icon, uploads), the icon a rename picks, the icon's colour, show when, the steps list, sharing a pill as text, Jev's
// icons, normalization of the new fields, the right-click deep link, the steps' switches and bar line, and Run on a
// step node tests/settings-editor.test.js [out dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const { openStep, pillIn, stock } = settingsPage;
const { withPresets } = require("./lib/presets");
const { pause, poll, answerLeave } = require("./lib/wait");
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const js = require("./lib/settings-source")();
const { withOldRings } = require("./lib/stock-rings");
const lib = {};
new Function("window", fs.readFileSync(path.join(root, "settings", "icons.js"), "utf8"))(lib);
const iconsRs = fs.readFileSync(path.join(root, "src", "icons.rs"), "utf8");
// the stock settings with the AI steps' presets (Haiku, Sonnet) and the mock's Google key, as an unmocked page has
const preset = () => { const s = withPresets(stock()); s.providers.google = { keySource: "env", env: "GEMINI_API_KEY", key: "" }; return s; };

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const { open, saved, addCard, addPill } = settingsPage(browser, errors, out);
  let s;

  // 6-11 run on the Text ring as the Rings page's tests leave it: Ready-made shown in full. The page's clock is installed,
  // so a mock reply's delay can be skipped (time flows as usual otherwise)
  let p = await open({ settings: preset() }, false, { clock: true });
  await p.click(".nav-rings .nav-ring:has-text('Text')");

  // 6. The editor fills the page: back to the ring top left, the pill's own card, then its
  // steps as a flow; the picked card's fields on the right; Try it in the top row, how each step went on its card
  // (the pill as the ring draws it, to compare with the editor's own pill)
  const face = (sel) => p.$eval(sel, (e) => { const i = e.querySelector("svg path, img"); return { label: (e.querySelector(".rl") || {}).textContent || "", icon: i ? i.getAttribute("d") || i.getAttribute("src") : "", pc: e.style.getPropertyValue("--pc"), bg: getComputedStyle(e).backgroundImage + " " + getComputedStyle(e).backgroundColor, w: e.offsetWidth, h: e.offsetHeight }; });
  const improveId = await p.getAttribute(".ring-stage .rpill:has-text('Improve')", "data-id");
  await p.mouse.move(0, 0);
  const ringFace = await face(`.ring-stage .rpill[data-id="${improveId}"]`);
  await p.click(".rpill:has-text('Improve')");
  await p.waitForSelector(".ed-back");
  ok((await p.getAttribute(".ed-back", "aria-label")) === "Back to Text selected" && (await p.textContent(".ed-top .ed-name")) === "Improve" && !(await p.$(".ed-title")) && !(await p.$(".ring-stage, .pane-tabs")), "back to the ring and the pill's name in the top row; the editor takes the place of the ring and its pane");
  ok(await p.$eval(".ed-back", (b) => { const r = b.getBoundingClientRect(), v = document.querySelector("#view").getBoundingClientRect(); return r.left - v.left < 60 && r.top - v.top < 90; }), "the back button is top left of the editor");
  ok(await p.$eval(".pill-panel.editor", (e) => { const r = e.getBoundingClientRect(), v = document.querySelector("#view").getBoundingClientRect(); return r.width > v.width * .9 && r.height > v.height * .9; }) && await p.$eval("#edInsp", (e) => e.getBoundingClientRect().width > 300), "the editor fills the page: the flow on a canvas, the inspector at its side");
  ok(await p.isVisible(".pill-panel.editor > .flow-start") && (await p.$$eval(".ed-steps > .steps > .step .step-sum", (e) => e.map((x) => x.textContent))).join("|") === "Ask AI · Haiku|Paste text"
    && !(await p.$(".ed-steps .step-n")), "the pill's card, then its steps, one line each and not numbered");
  ok((await p.$$eval(".ed-steps .flow-gap .gap-add", (e) => e.length)) === 2 && await p.isVisible(".ed-steps > .flow-gap .add-step"), "a + above each step and one at the end");
  ok((await p.inputValue(".insp #pillName")) === "Improve" && (await p.getAttribute(".ed-pill", "aria-expanded")) === "true", "it opens on the pill's own card: its name and look in the inspector");
  // The pill itself tops the canvas, under the trigger's row and above its first step, as the ring draws it; opened, it's selected
  const order = await p.$eval(".ed-steps", (e) => { const k = [...e.children], i = (q) => k.findIndex((x) => x.matches(q)); return [i(".ed-pill"), i(".steps")]; });
  const between = await p.evaluate(() => { const g = (q) => document.querySelector(q).getBoundingClientRect(), s = g(".flow-start"), b = g(".ed-pill"), f = g(".ed-steps > .steps > .step:nth-child(1) > .step-head"); return b.top >= s.bottom && b.bottom <= f.top; });
  ok(order[0] === 0 && order[0] < order[1] && between, "the pill sits under the trigger's row, above the first step: " + order);
  ok(await p.$eval(".ed-pill", (e) => e.tagName === "BUTTON" && e.classList.contains("rpill") && e.getAttribute("aria-controls") === "edInsp") && (await p.getAttribute(".ed-pill", "aria-label")) === "Pill settings: Improve", "it's a ring pill button that controls the inspector, named 'Pill settings: Improve'");
  ok(await p.$eval(".ed-pill", (e) => e.classList.contains("sel") && e.classList.contains("hot")) && await p.isVisible("#pillName"), "opened, the pill is selected (.sel, .hot) and its pane shows");
  const edFace = await face(".ed-pill");
  ok(edFace.label === "Improve" && edFace.label === ringFace.label && !!edFace.icon && edFace.icon === ringFace.icon && !!edFace.pc && edFace.pc === ringFace.pc && edFace.h === 40,
    "its label, icon and colour are the Rings page pill's, 40 high: " + JSON.stringify([edFace, ringFace]));
  // the model colour as the page computes it at 100 %, 55 % and 20 % (a probe inside the pill, so it reads the pill's --pc)
  const mix = (k) => p.$eval(".ed-pill", (e, k) => { const s = document.createElement("i"); s.style.color = k ? `color-mix(in srgb, var(--pc) ${k}%, transparent)` : "var(--pc)"; e.append(s); const c = getComputedStyle(s).color; s.remove(); return c; }, k);
  const hero = await p.$eval(".ed-pill", (e) => { const c = getComputedStyle(e), g = e.querySelector("svg.logo path"); return { pad: [c.paddingLeft, c.paddingRight].join(), r: c.borderRadius, bg: c.backgroundColor, rim: c.boxShadow, ink: c.color, w: c.fontWeight, logo: g ? getComputedStyle(g).fill : "" }; });
  const pc = await mix(0);
  ok(hero.pad === "18px,22px" && parseFloat(hero.r) > 100 && hero.bg === await mix(20) && hero.rim === pc + " 0px 0px 0px 1px inset" && hero.ink === "rgb(237, 235, 231)" && hero.w === "600" && hero.logo === pc,
    "the hero: padding 18 / 22, a pill, the model colour at 20 %, picked its rim the full colour, text t1 600, the logo in the model colour: " + JSON.stringify([hero, pc]));
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "prompts-editor-pill-selected.png") });
  await p.click(".ed-steps > .steps > .step:nth-child(1) .step-main");
  await p.mouse.move(0, 0);
  ok(await p.$eval(".ed-pill", (e) => !e.classList.contains("sel") && !e.classList.contains("hot")) && (await p.getAttribute(".ed-pill", "aria-expanded")) === "false", "picking a step clears the pill's selected state");
  ok((await face(".ed-pill")).bg === edFace.bg && (await p.$eval(".ed-pill", (e) => getComputedStyle(e).boxShadow)) === (await mix(55)) + " 0px 0px 0px 1px inset",
    "unselected, the same fill with a 55 % rim: " + await p.$eval(".ed-pill", (e) => getComputedStyle(e).boxShadow));
  await p.screenshot({ path: path.join(out, "prompts-editor-pill.png") });
  // The trigger card picks nothing: neither its "Picked from" words nor its background
  const stepStays = async () => (await p.getAttribute(".ed-steps > .steps > .step:nth-child(1)", "data-open")) === "true" && !(await p.$("#pillName")) && (await p.getAttribute(".ed-pill", "aria-expanded")) === "false";
  await p.click(".flow-start .when-l");
  ok(await stepStays(), "clicking 'Picked from' leaves the step in the inspector");
  const bgAt = await p.$eval(".flow-start", (e) => { const r = e.getBoundingClientRect(), x = 4, y = r.height / 2; return { x, y, self: document.elementFromPoint(r.left + x, r.top + y) === e }; });
  ok(bgAt.self, "the trigger card's left edge is the card itself");
  await p.click(".flow-start", { position: { x: bgAt.x, y: bgAt.y } });
  ok(await stepStays(), "clicking the trigger card's background leaves the step in the inspector");
  await p.click(".ed-pill");
  ok(await p.isVisible("#pillName") && await p.$eval(".ed-pill", (e) => e.classList.contains("sel")) && (await p.getAttribute(".ed-pill", "aria-expanded")) === "true" && (await p.getAttribute(".ed-steps > .steps > .step:nth-child(1)", "data-open")) === "false", "clicking the pill opens its pane again");
  await p.fill("#pillName", "Improve it");
  ok((await p.textContent(".ed-pill .rl")) === "Improve it" && (await p.getAttribute(".ed-pill", "aria-label")) === "Pill settings: Improve it", "renaming shows on the canvas pill as you type");
  await p.fill("#pillName", "Improve");
  await p.click(".ed-steps > .steps > .step:nth-child(1) .step-main");
  ok(await p.isVisible(".ed-steps > .steps > .step:nth-child(1)[data-open='true']") && await p.isVisible(".insp .step-body .dd") && !(await p.$(".insp #pillName")), "a step's card: its fields instead");
  ok(!(await p.$(".insp .ins-ico, .insp .ins-head small")) && (await p.textContent(".insp .ins-head b")).length > 0, "a step's inspector starts with its title: no icon tile, no 'Step 1' eyebrow");
  await p.click(".ed-pill");
  // The pill's inspector starts with its name (the pill itself is on the canvas): no icon tile, no 'Starts when you pick it' eyebrow, no 'The pill' title
  ok(!(await p.$("#edInsp .ins-head, #edInsp .ins-ico, #edInsp small, #edInsp .rpill")) && await p.$eval("#edInsp", (e) => e.firstElementChild.classList.contains("ed-namef")) && !/Starts when you pick it|The pill/.test(await p.textContent("#edInsp")), "the pill's inspector starts with its name: no preview pill, tile, eyebrow or 'The pill'");
  // its rows: 44 px, each control beside its label (Show it when's Always too), 30 px, on one right edge; Show it in a dropdown as Look, Where, Under
  const pr = await p.$eval("#edInsp .ed-rows", (e) => {
    const rows = [...e.children].filter((r) => !r.hidden), box = (x) => x.getBoundingClientRect(), mid = (b) => b.top + b.height / 2;
    const ctl = (r) => r.querySelector(".ic-pick, .switch, .pc-seg, .dd, .seg");
    return { hs: [...new Set(rows.map((r) => Math.round(box(r).height)))], beside: rows.every((r) => Math.abs(mid(box(r.firstElementChild)) - mid(box(ctl(r)))) <= 1),
      ctl: [...new Set(rows.map((r) => ctl(r)).filter((c) => c.matches(".ic-pick, .dd")).map((c) => Math.round(box(c).height)))],
      rights: [...new Set(rows.map((r) => Math.round(box([...r.children].filter((c) => box(c).width).at(-1)).right)))], apps: e.querySelector(".apps-row .apps-b").className };
  });
  ok(pr.hs.join() === "44" && pr.beside && pr.ctl.join() === "30" && pr.rights.length === 1 && pr.apps === "dd inline apps-b",
    "the pill's rows: 44 px, each control on its label's line, 30 px, one right edge, Show it in a dropdown: " + JSON.stringify(pr));
  // A pill with no name draws just its icon, centred (the pill keeps its width), in the editor's preview and on the ring
  await p.fill("#pillName", "");
  const centred = (sel) => p.$eval(sel, (e) => { const g = (x) => x.getBoundingClientRect(), pb = g(e), ib = g(e.querySelector("svg, img")); return { text: e.querySelectorAll(".rl").length, txt: e.textContent.trim(), dx: (ib.left + ib.right) / 2 - (pb.left + pb.right) / 2, dy: (ib.top + ib.bottom) / 2 - (pb.top + pb.bottom) / 2, w: e.offsetWidth, only: e.classList.contains("only") }; });
  const prevU = await centred(".ed-pill");
  ok(prevU.text === 0 && prevU.txt === "" && Math.abs(prevU.dx) <= 1 && Math.abs(prevU.dy) <= 1 && !prevU.only && prevU.w >= 56, "unnamed pill, editor preview: no text, the icon centred in a pill of its own: " + JSON.stringify(prevU));
  ok(!/Untitled/.test(await p.textContent(".ed-top .ed-name")) && (await p.textContent(".ed-top .ed-name")).length > 0, "the editor's top row still names it for text: " + (await p.textContent(".ed-top .ed-name")));
  await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "settings-pill-unnamed.png") });
  await p.click(".ed-back"); await answerLeave(p);
  await p.waitForSelector(".ring-stage");
  const unnamed = ".ring-stage .rpill:not(.only):not(:has(.rl))";
  await p.waitForSelector(unnamed);
  const ringU = await centred(unnamed);
  ok(ringU.text === 0 && Math.abs(ringU.dx) <= 1 && Math.abs(ringU.dy) <= 1 && ringU.w >= 100 && !/Untitled/.test(await p.getAttribute(unnamed, "aria-label")), "unnamed pill, on the ring: no text, the icon centred, a name for the screen reader: " + JSON.stringify(ringU) + " " + (await p.getAttribute(unnamed, "aria-label")));
  await p.click(unnamed);
  await p.waitForSelector("#pillName");
  await p.fill("#pillName", "Improve");
  await p.click(".ed-pill");
  await p.click(".ed-steps > .steps > .step:nth-child(2) .st-go");   // Run on the last step: the whole pill
  await p.clock.runFor(600);   // the mock's reply comes now (500 ms after its run)
  await p.waitForSelector(".ed-steps > .steps > .step:nth-child(2)[data-run='ok']");
  ok((await p.getAttribute(".ed-steps > .steps > .step:nth-child(1)", "data-run")) === "ok" && (await p.textContent(".ed-steps > .steps > .step:nth-child(1) .st-run")) === "0.8 s", "each card says how its step went");
  ok((await p.getAttribute(".ed-steps > .steps > .step:nth-child(2)", "data-open")) === "true" && (await p.textContent(".insp .try-out")).startsWith("They’re going to the meeting tomorrow"), "Run opens the step it ran up to, with the result");
  await p.click(".ed-pill");
  ok((await p.textContent(".insp .try-trace")).includes("Haiku answered: They’re going to the meeting tomorrow") && (await p.textContent(".insp .try-trace")).includes("Would replace the selection"), "the pill's card: the whole run");
  ok((await p.textContent(".insp .try-out")).startsWith("They’re going to the meeting tomorrow"), "and its result");
  await p.click(".ed-steps > .steps > .step:nth-child(1) .step-main");
  ok((await p.textContent(".insp .try-trace")).includes("Haiku answered: They’re going to the meeting tomorrow") && !(await p.textContent(".insp .try-trace")).includes("Would replace"), "a step's card: its own line");
  await p.setViewportSize({ width: 1360, height: 880 });
  await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "settings-flow.png") });
  await p.click(".ed-pill");
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "settings-flow-pill.png") });
  await p.setViewportSize({ width: 1160, height: 760 });
  await p.screenshot({ path: path.join(out, "settings-rings-pill.png") });
  // A step keeps its result when it moves
  await p.focus(".ed-steps > .steps > .step:nth-child(2) .grip");
  await p.keyboard.press("ArrowUp");
  ok((await p.textContent(".ed-steps > .steps > .step:nth-child(2) .st-run")) === "0.8 s" && (await p.getAttribute(".ed-steps > .steps > .step:nth-child(1)", "data-run")) === "ok", "a moved step keeps its result");
  await p.focus(".ed-steps > .steps > .step:nth-child(1) .grip");
  await p.keyboard.press("ArrowDown");
  // The left nav: rings only (a ring's pills are on its page), each with a ring of dots; the open pill's ring marked
  ok(!(await p.$(".nav-pill")) && (await p.getAttribute(".nav-ring.on", "aria-current")) === "true" && (await p.textContent(".nav-ring.on")) === "Text selected", "the nav marks the open pill's ring, no pills under it");
  ok((await p.$$eval(".nav-rings .nav-ring", (e) => e.map((x) => x.textContent))).join() === "File selected,Text selected,Nothing selected,Programs", "every ring");
  ok((await p.$$eval(".nav-ring .i svg", (e) => e.map((x) => x.querySelectorAll("circle").length))).every((n) => n === 9), "each ring: a centre and eight dots");
  await p.click(".nav-ring.on"); await answerLeave(p);
  ok(await p.isVisible(".ring-stage") && (await p.getAttribute(".nav-ring.on", "aria-current")) === "true", "its ring opens the ring");
  await p.focus(".nav-ring.on");
  await p.keyboard.press("ArrowDown");
  ok((await p.evaluate(() => document.activeElement.textContent)) === "Nothing selected", "the arrow keys move along the nav");
  await p.click(".rpill:has-text('Improve')");
  await p.click(".ed-pill");
  // A run that ends while you type leaves the field alone (the mock answers a run whose prompt says "slow" after 4 s)
  await p.evaluate(() => { (window.rondellMock = window.rondellMock || {}).onTry = (m) => { m.prompt = "slow"; }; });
  await p.click(".ed-steps > .steps > .step:nth-child(2) .st-go");
  await p.click(".ed-pill");
  await p.click(".insp #pillName");
  await p.clock.runFor(4000);   // the mock's reply to "slow" comes now
  await p.waitForSelector(".ed-steps > .steps > .step:nth-child(2)[data-run='ok']", { timeout: 8000 });
  ok(await p.evaluate(() => document.activeElement.id === "pillName"), "a run that ends keeps the focus in the field being typed in");
  await p.evaluate(() => { delete window.rondellMock.onTry; });

  // 7. Icons: the library with search, only the icon, uploads
  await p.click(".ic-pick");
  ok((await p.$$(".ic-grid .ic-tile")).length > 100 && await p.isVisible(".ic-quick .ic-tile[aria-label='Claude']"), "the picker: Auto, None, the logos and the everyday icons");
  await p.fill(".ic-bar input", "sparkle");
  ok((await p.textContent(".ic-more")) === "" || (await p.$$(".ic-grid .ic-tile")).length > 0, "search looks through names and tags");
  await p.fill(".ic-bar input", "edit-pencil");
  await p.screenshot({ path: path.join(out, "settings-icons.png") });
  await p.click(".ic-grid .ic-tile[aria-label='edit pencil']");
  s = await saved(p, (x) => (pillIn(x, "Improve") || {}).icon === "edit-pencil");
  ok(!!s && await p.isVisible(".ed-pill svg.lic"), "a library icon is saved and shown");
  await p.click("button.switch[aria-labelledby='onlyLbl']");
  s = await saved(p, (x) => (pillIn(x, "Improve") || {}).iconOnly === true);
  ok(!!s && await p.isVisible(".ed-pill.only"), "Only the icon: a round pill");
  ok(await p.$eval(".ed-pill", (e) => !e.querySelector(".rl") && !!e.querySelector("svg") && e.offsetWidth === e.offsetHeight && e.offsetWidth > 0), "the canvas pill turns round: its icon, no label");
  // an upload: the page scales it to 96 x 96 PNG and Rondell saves it
  const png = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAFklEQVR4nGP8z8Dwn4GBgYGJAQoAAB8EAgFqm7gHAAAAAElFTkSuQmCC", "base64");
  await p.click(".ic-pick");
  await p.click(".ic-tabs .seg-b:has-text('Your icons')");
  await p.setInputFiles(".modal input[type=file]", { name: "My Logo!.png", mimeType: "image/png", buffer: png });
  s = await saved(p, (x) => (pillIn(x, "Improve") || {}).icon === "file:My-Logo.png");
  ok(!!s && await p.isVisible(".ed-pill img.uicon"), "an uploaded icon is picked: file:My-Logo.png");
  await p.click(".ic-pick");
  await p.click(".ic-tabs .seg-b:has-text('Your icons')");
  ok((await p.$$(".ic-grid .ic-tile img.uicon")).length === 1, "Your icons lists it");
  await p.keyboard.press("Escape");

  // 8. Show it when the selected text is a link
  await p.click(".show-if .si-src");
  await p.click(".popup .opt:has-text('Selected text')");
  await p.click(".show-if .si-test");
  await p.click(".popup .opt:has-text('is a link')");
  s = await saved(p, (x) => ((pillIn(x, "Improve") || {}).showIf || {}).test === "link");
  ok(!!s, "show when: saved as showIf {test: link}");

  // 9. One list, no Advanced view: one step open at a time
  ok(!(await p.$(".ed-view")) && !(await p.$(".flow")), "no Advanced view and no flow");
  await openStep(p, ".ed-steps > .steps > .step:nth-child(2) .step-main");
  ok((await p.$$(".ed-steps > .steps > .step[data-open='true']")).length === 1, "opening a step folds the other");

  // 10. Back: the ring shows the icon-only pill
  await p.click(".ed-back");
  ok(await p.isVisible(".rpill.only[aria-label^='Improve,'] img.uicon"), "the ring shows it round, icon only");
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "settings-rings-icons.png") });

  // 11. Paste a pill: a shared pill's model maps to one set up here
  const shared = JSON.stringify({ rondellPill: 3, pill: { label: "Haiku poem", icon: "feather", hotkey: "^!h", steps: [{ type: "ai", model: "their-claude", instruction: "Write a haiku about it.", message: "{selection}" }, { type: "paste", text: "{result}" }] },
    models: [{ id: "their-claude", name: "Their Claude", provider: "anthropic", model: "claude-opus-5" }] });
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.click(".lk-ring button:has-text('Paste…')");
  await p.fill(".modal textarea", "not a pill");
  await p.click(".modal .btn.primary:has-text('Add it')");
  ok((await p.textContent(".modal .pat-hint.bad")).includes("isn’t a shared pill"), "nonsense is refused");
  await p.fill(".modal textarea", shared);
  await p.click(".modal .btn.primary:has-text('Add it')");
  s = await saved(p, (x) => pillIn(x, "Haiku poem"));
  const hp = pillIn(s, "Haiku poem");
  ok(hp.steps[0].model === "fast" && hp.icon === "design-nib" && !hp.hotkey && (await p.inputValue("#pillName")) === "Haiku poem", "pasted: opened, its model mapped to Haiku (same provider), no hotkey");
  await p.click(".ed-back");
  await p.close();

  // 11c. Jev: the Ask Jev card adds its pill, wearing the check; a pill that only asks Jev shows TypeSafe's logo
  // (one checked by a model, that model's icon), as do the TypeSafe row and "Jev" in Check with
  const typesafe = (iconsRs.match(/const TYPESAFE: &str = "([^"]+)"/) || [])[1];
  ok(typesafe && js.includes(`typesafe: { path: '${typesafe}'`), "the mock host's TypeSafe logo is icons.rs's");
  const jevSet = withOldRings(JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8")));
  jevSet.models.push({ id: "q", name: "Qwen", provider: "local", model: "qwen3.5:0.8b" });
  jevSet.rings.find((r) => r.id === "text").pills.push(
    { id: "j1", label: "Scam?", slot: "top", icon: "auto", input: "none", hint: "", steps: [{ type: "jev", question: "Is it a scam?", sure: 0.8, yes: "show", no: "show" }] },
    { id: "j2", label: "Code?", slot: "top-left", icon: "auto", input: "none", hint: "", steps: [{ type: "jev", model: "q", question: "Is it code?", yes: "show", no: "show" }] });
  p = await open({ settings: jevSet });
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  ok((await p.$eval(".rpill:has-text('Scam?') svg.logo path", (e) => e.getAttribute("d"))) === typesafe, "a Jev pill's auto icon is TypeSafe's logo");
  ok((await p.$eval(".rpill:has-text('Code?') svg.lic path", (e) => e.getAttribute("d"))) === lib.ICONS.server[0], "checked by a local model: that model's icon");
  await addCard(p, ".scard[data-k='jev_own'] .sc-main");
  s = await saved(p, (x) => pillIn(x, "Check"));
  // (a yes or no check, made an Ask AI asking Jev one yes or no question as the pill is added)
  const aj = pillIn(s, "Check").steps;
  ok(aj.length === 1 && aj[0].type === "ai" && aj[0].model === "jev" && JSON.stringify(aj[0].questions) === JSON.stringify([{ id: "", kind: "yesno", name: "Question 1", text: "" }])
    && aj[0].yesSteps[0].text === "{s1.decision}" && aj[0].noSteps[0].text === "{s1.decision}" && !("yes" in aj[0]) && aj[0].sure === 80 && pillIn(s, "Check").icon === "check", "Yes or no check's card adds the Check pill, icon check: " + JSON.stringify(pillIn(s, "Check")));
  await p.click(".rpill:has-text('Code?')");
  await p.waitForSelector(".ed-back");
  await openStep(p, ".ed-steps .step-main");
  const model = ".insp .step-body > .field:first-child .dd";
  ok(await p.isVisible(model + " svg.lic"), "Model shows the check model's icon");
  await p.click(model);
  ok((await p.$eval(".popup .opt:has-text('Jev') svg.logo path", (e) => e.getAttribute("d"))) === typesafe, "and Jev in its list TypeSafe's logo");
  await p.keyboard.press("Escape");
  await p.click("#nav >> text=Models");
  ok((await p.$eval(".prow:has-text('TypeSafe') .ico-c svg.logo path", (e) => e.getAttribute("d"))) === typesafe, "the TypeSafe row wears its logo");
  await p.close();

  // 12. Normalization of the new fields
  p = await open({ settings: { version: 2, providers: {}, models: [], rules: [{ id: "r", when: "text", ring: "t" }],
    rings: [{ id: "t", name: "T", tap: "ring", pills: [
      { id: "a", label: "A", slot: "left", icon: "no-such-icon", iconOnly: "yes", iconSet: "yes", iconColor: "orange", showIf: { test: "telepathy" }, steps: [] },
      { id: "b", label: "B", slot: "right", icon: "file:../evil.png", iconOnly: true, iconSet: true, iconColor: "#FF8A3D", showIf: { test: "longer", n: "40" }, steps: [] },
      { id: "c", label: "C", slot: "top", icon: "", steps: [] }] }] } });
  await p.click(".rpill:has-text('A')");
  await p.fill("#pillName", "A2");
  s = await saved(p, (x) => pillIn(x, "A2"));
  const [a, b, c] = s.rings[0].pills;
  ok(a.icon === "auto" && !("iconOnly" in a) && !("iconSet" in a) && !("iconColor" in a) && !("showIf" in a), "an unknown icon is auto; a bad iconOnly, iconSet, iconColor and test are dropped");
  ok(b.icon === "auto" && b.iconOnly === true && b.iconSet === true && b.iconColor === "#ff8a3d" && JSON.stringify(b.showIf) === '{"test":"longer","n":40}', "a file icon with a path is auto; iconSet stays, iconColor in lowercase; showIf keeps its number");
  ok(c.icon === "", "no icon stays none");
  await p.close();

  // 13. A right click on a pill in the ring opens Settings at that pill
  p = await open({ focus: "sel_spelling" });
  ok((await p.inputValue("#pillName")) === "Spelling" && (await p.getAttribute(".ed-back", "aria-label")).includes("Text") && !(await p.$(".ring-stage")), "focus: Settings opens at that pill's editor, filling the page");
  await p.close();

  // 13b. Renaming a pill whose icon wasn't picked by hand (iconSet) picks the icon its name names: the premade Website renamed
  // YouTube wears the Brands' YouTube; a name that names none gives back the premade's globe; a hand-picked icon stays; an
  // older pill's own icon (no iconSet) and an uploaded one stay; only curated names match (NAME_ICONS), each in its library
  for (const f of ["icons-brands.js", "icons-tabler.js"]) new Function("window", fs.readFileSync(path.join(root, "settings", f), "utf8"))(lib);
  const named = [...js.slice(js.indexOf("const NAME_ICONS"), js.indexOf("function nameIcon")).matchAll(/'([a-z]+):([a-z0-9-]+)'/g)];
  const missing = named.filter(([, l, n]) => !(l === "brand" ? lib.ICONS_BRANDS : lib.ICONS_TABLER)[n]).map((m) => m[0]);
  ok(named.length > 60 && !missing.length, "every curated name's icon is in its library: " + named.length + " " + missing);
  const legacySet = preset();
  legacySet.rings.find((r) => r.id === "text").pills.push(
    { id: "p_legacy", label: "Old", slot: "", icon: "edit-pencil", input: "none", hint: "", steps: [{ type: "copy" }] },
    { id: "p_plain", label: "Plain", slot: "", icon: "auto", input: "none", hint: "", steps: [{ type: "copy" }] },
    { id: "p_mine", label: "Mine", slot: "", icon: "file:me.png", iconSet: false, input: "none", hint: "", steps: [{ type: "copy" }] });
  p = await open({ settings: legacySet });
  const renamed = async (id, name) => { await p.evaluate((x) => openPill(x), id); await p.waitForSelector("#pillName"); await p.fill("#pillName", name); return p.evaluate(() => { const x = pillById(S.pillId); return x.icon + (x.iconSet === false ? " unset" : x.iconSet ? " set" : ""); }); };
  const legacy = [await renamed("p_legacy", "YouTube"), await renamed("p_plain", "YouTube"), await renamed("p_mine", "YouTube")];
  ok(legacy.join() === "edit-pencil,brand:youtube unset,file:me.png unset", "an older pill's own icon and an uploaded one stay; an older Auto one follows: " + legacy);
  await p.close();
  p = await open({ settings: preset() });
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await addPill(p, "Open a website");
  await p.click(".ring-stage .rpill:has-text('Website')");
  await p.waitForSelector("#pillName");
  const edIcon = () => p.$eval(".ed-pill svg path", (e) => e.getAttribute("d")).catch(() => "");
  const openIcon = () => p.evaluate(() => { const x = pillById(S.pillId); return x.icon + (x.iconSet ? " set" : ""); });
  ok((await openIcon()) === "globe" && (await p.evaluate(() => pillById(S.pillId).iconSet)) === false, "the premade wears its card's icon, marked not set by hand (iconSet false)");
  await p.fill("#pillName", "Note");
  ok((await openIcon()) === "globe" && !(await p.evaluate(() => !!window.ICONS_BRANDS || !!window.ICONS_TABLER)), "an everyday word names no icon, and no icon library loads for it");
  await p.fill("#pillName", "YouTube");
  await poll(async () => (await edIcon()) === lib.ICONS_BRANDS.youtube[0], { what: "the canvas pill's YouTube icon" }).catch(() => {});
  ok((await edIcon()) === lib.ICONS_BRANDS.youtube[0] && (await p.textContent(".ed-pill .rl")) === "YouTube" && (await openIcon()) === "brand:youtube",
    "renamed YouTube: the pill wears brand:youtube, drawn on the canvas once its library loads: " + (await openIcon()));
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "pill-rename-icon.png") });
  const typed = [];
  for (const name of ["YouTub", "YouTube", "YouTubes", "Weather report"]) { await p.fill("#pillName", name); typed.push(await openIcon()); }
  ok(typed.join() === "globe,brand:youtube,globe,globe" && (await edIcon()) === lib.ICONS.globe[0], "typing past the name leaves no stray icon: the premade's globe again: " + typed);

  // 13c. The icon's colour: the icon popup's Colour row (the shared colorSeg) sets iconColor at once and shows the tiles in it;
  // it is no icon pick (no iconSet); the inspector's glyph and the canvas pill wear it; Auto takes it away
  const inks = () => p.evaluate(() => [".ic-cur svg.lic", ".ed-pill svg.lic"].map((q) => getComputedStyle(document.querySelector(q)).color));
  const auto = await inks();
  await p.click(".ic-pick");
  ok((await p.textContent(".modal .ic-color .pp-l")) === "Colour" && await p.isVisible(".modal .ic-color .pc-seg .pc-wheel") && (await p.$$(".modal .pc-seg")).length === 1,
    "the popup has one Colour row: Auto and the colour wheel");
  await p.$eval(".modal .ic-color .pc-in", (e) => { e.value = "#ff8a3d"; e.dispatchEvent(new Event("input", { bubbles: true })); });
  const tiles = await p.$$eval(".modal .ic-grid .ic-tile svg.lic", (s) => s.map((x) => getComputedStyle(x).color));
  ok((await openIcon()) === "globe" && (await p.evaluate(() => pillById(S.pillId).iconColor)) === "#ff8a3d" && tiles.length > 20 && tiles.every((c) => c === "rgb(255, 138, 61)"),
    "a colour: iconColor at once, not an icon pick, and the tiles shown in it");
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "pill-icon-colour.png") });
  await p.keyboard.press("Escape");
  ok((await inks()).every((c) => c === "rgb(255, 138, 61)") && auto.every((c) => c !== "rgb(255, 138, 61)"), "the inspector's glyph and the canvas pill wear it: " + (await inks()) + " (were " + auto + ")");
  await p.hover(".ed-pill");
  ok((await p.$eval(".ed-pill svg.lic", (e) => getComputedStyle(e).color)) === "rgb(255, 255, 255)", "hovered, the pill's icon is --hot as any");
  await p.mouse.move(0, 0);
  await p.click(".ic-pick");
  await p.click(".modal .ic-color .seg-b:not(.pc-custom)");
  await p.keyboard.press("Escape");
  ok(!(await p.evaluate(() => "iconColor" in pillById(S.pillId))) && JSON.stringify(await inks()) === JSON.stringify(auto), "Auto takes the colour away: " + (await inks()));
  await p.click(".ic-pick");
  await p.fill(".ic-bar input", "edit-pencil");
  await p.click(".ic-grid .ic-tile[aria-label='edit pencil']");
  await p.fill("#pillName", "YouTube");
  ok((await openIcon()) === "edit-pencil set", "an icon picked by hand stays through a rename: " + (await openIcon()));
  await p.close();

  // 16c. The editor: no type-first switch; the bar line follows the steps; the builder bar centred under the flow; Try it on top
  p = await open(undefined, false, { clock: true });   // (the clock for Try it's reply)
  await p.click(".nav-rings .nav-ring:has-text('Nothing selected')");
  await addCard(p, ".scard[data-k='ask_web'] .sc-main");
  await p.click(".rpill[aria-label^='Ask + web,']");   // (an icons-only ring: named by its label)
  await p.waitForSelector(".ed-back");
  ok(!(await p.$("text=Ask me to type first")) && !(await p.$(".wspot")), "no type-first switch, no spot picker");
  await openStep(p, ".ed-steps .step-main");
  ok(await p.isVisible(".ed-bar") && (await p.inputValue(".ed-bar input")) === "Ask anything", "the step asks what you type: the bar line shows what it says");
  // The switches are switch rows (flag); nothing is selected in this ring, so there are no files to send
  const flags = await p.$$eval(".insp .step-body .flags .switch-row", (fs) => fs.map((f) => {
    const sw = f.querySelector(".switch").getBoundingClientRect(), t = f.querySelector(".sw-text").getBoundingClientRect();
    return { text: f.querySelector(".sw-text").textContent, top: sw.top, left: t.right <= sw.left + 1, off: f.querySelector(".switch").disabled };
  }));
  ok(flags.map((f) => f.text).join("|") === "Show in the chat panel|Search the web|Follow up recent answers|Send the selected files",
    "Show in the chat panel with Search the web and Follow up recent answers, then Send the selected files: " + JSON.stringify(flags));
  ok(flags.every((f, i) => f.left && (!i || f.top > flags[i - 1].top)), "in the inspector: a row each, the name left of its switch");
  ok(flags[3].off && !flags[0].off && ((await p.getAttribute(".flags .switch-row:has-text('Send the selected files') .help", "title")) || "").includes("nothing is selected") && !(await p.$(".flags .fl-note")), "files can't be sent from a ring for when nothing is selected, and its tooltip says why");
  ok(await p.isVisible(".insp .step-body .field > label:text-is('System prompt')") && !(await p.$(".insp .step-body .more-b")), "the instruction is called System prompt, in the pane");
  ok(await p.$eval(".ed-bar", (e) => !!e.closest(".step-body")), "the bar line sits in the step that asks what you type");
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "settings-editor-simple.png") });
  await p.click(".ed-pill");
  ok(!(await p.isVisible(".ed-bar")), "another card picked: the bar line goes with the step");
  await openStep(p, ".ed-steps .step-main");
  const q = p.locator(".insp .step-body .field:has(> label:text-is('Prompt')) [contenteditable='true']");
  await q.click();
  await p.keyboard.press("Control+a");
  await p.keyboard.type("What's new in Windows?");
  s = await saved(p, (x) => (pillIn(x, "Ask + web") || {}).input === "none");
  ok(!!s && !(await p.isVisible(".ed-bar")), "a fixed question: the bar isn't needed, and its line goes");
  // (across its container, under the canvas)
  const bar = await p.$eval(".ag-wrap > .ed-agent", (e) => {
    const r = e.getBoundingClientRect(), w = e.parentElement.getBoundingClientRect(), m = document.querySelector(".ed-main").getBoundingClientRect();
    return { left: r.left - w.left, right: w.right - r.right, top: w.top - m.bottom, width: w.width - m.width };
  });
  ok(Math.abs(bar.left - 8) < 1 && bar.right >= 0 && bar.right <= 9 && Math.abs(bar.top - 10) < 1 && Math.abs(bar.width) < 1, "the pill builder fills its container under the canvas: " + JSON.stringify(bar));
  ok((await p.getAttribute(".ed-agent .ag-in", "placeholder")) === "Change “Ask + web”…", "and says which pill it changes");
  // its question is fixed now: Run runs it at once, no prompt bar
  await p.evaluate(() => { window.__bars = 0; const h0 = mock.handle; mock.handle = (m) => { if (m.op === "promptBar") window.__bars++; return h0.call(mock, m); }; });
  await p.click(".ed-steps > .steps > .step:last-child > .step-head .st-go");
  ok((await p.evaluate(() => window.__bars)) === 0, "a pill that doesn't ask what you type runs without the prompt bar");
  await p.clock.runFor(600);   // the mock's reply comes now (500 ms after its run)
  await p.waitForSelector(".ed-steps > .steps > .step:last-child[data-run]");
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "settings-editor-try.png") });
  await p.close();

  // 17. Run on a step: the top bar is the title only (N64); each card's Run runs the pill dry up to it (its path as upTo),
  // the clipboard standing in for the selection; a pill that asks for what you type asks first in Rondell's prompt bar; the pill's
  // own pane ends in Duplicate, Copy as text, in or out of the ring and Delete
  const runSet = preset();
  runSet.rings.find((r) => r.id === "text").pills.push(
    { id: "p_three", label: "Three", slot: "", icon: "auto", input: "none", hint: "", steps: [{ type: "ai", model: "fast", instruction: "Fix it.", message: "{selection}" },
      { type: "transform", op: "upper", text: "{selection}" }, { type: "paste", text: "{result}" }] },
    // the clipboard has no "zebra": the If says no, and Run on its yes lane's step has to go the yes way to reach it
    { id: "p_lane", label: "Lane", slot: "", icon: "auto", input: "none", hint: "", steps: [{ type: "if", source: "selection", test: "contains", values: ["zebra"], yes: "continue", no: "stop",
      yesSteps: [{ type: "transform", op: "upper", text: "{selection}" }] }, { type: "paste", text: "{result}" }] },
    { id: "p_askp", label: "Say", slot: "", icon: "auto", input: "prompt", hint: "Say something", steps: [{ type: "transform", op: "upper", text: "{prompt}" }, { type: "paste", text: "{result}" }] });
  const runOpen = async (id) => {
    const q = await open({ settings: runSet, focus: id }, false, { clock: true });
    await q.setViewportSize({ width: 1360, height: 900 });
    await q.waitForSelector(".pill-panel .step-sum");
    await q.evaluate(() => { window.__tries = []; window.rondellMock.onTry = (m) => window.__tries.push(JSON.parse(JSON.stringify({ upTo: m.upTo, prompt: m.prompt, sample: m.sample }))); });
    // the prompt bar's requests (the mock answers them as Rondell's bar would)
    await q.evaluate(() => { window.__bars = []; const h0 = mock.handle; mock.handle = (m) => { if (m.op === "promptBar") window.__bars.push({ ...m }); return h0.call(mock, m); }; });
    return q;
  };
  const stepAt = (i) => `.ed-steps > .steps > .step:nth-child(${i})`;
  const goOf = (i) => `${stepAt(i)} > .step-head > .st-go`;
  const opacity = (sel) => p.$eval(sel, (e) => getComputedStyle(e).opacity);
  const tries = () => p.evaluate(() => window.__tries);
  p = await runOpen("p_three");
  ok(await p.$eval(".ed-top", (t) => [...t.querySelectorAll("button, input, select, textarea, [role='button']")].every((e) => e.matches(".ed-back")) && t.querySelectorAll("button").length === 1)
    && (await p.textContent(".ed-top .ed-name")) === "Three", "the top bar holds only Back and the pill's name (N64)");
  ok(!(await p.$(".try-in, .try-run, .try-stat, .try-time, [aria-label='Pill options']")), "no Sample, Try it, run status or ⋯ menu");
  ok((await p.$$(".ed-steps .step .st-go[aria-label='Run up to this action']")).length === 3, "every step card has its Run");
  await p.evaluate(() => document.activeElement && document.activeElement.blur());
  await p.mouse.move(0, 0);
  ok((await opacity(goOf(2))) === "0", "Run is hidden until the card is hovered");
  await p.hover(`${stepAt(2)} > .step-head .step-main`);
  ok((await opacity(goOf(2))) === "1" && (await opacity(goOf(1))) === "0", "hovering a card shows its Run, only its own");
  ok((await opacity(`${stepAt(2)} > .step-head > .grip`)) === "1" && (await opacity(`${stepAt(2)} > .step-head > .icon-btn.danger`)) === "1", "and its grip and trash too");
  await p.screenshot({ path: path.join(out, "prompts-editor-run-hover.png") });
  await p.mouse.move(0, 0);
  await p.focus(`${stepAt(3)} > .step-head .step-main`);
  ok((await opacity(goOf(3))) === "1" && (await opacity(goOf(2))) === "0", "keyboard focus on a card shows its Run");
  // N12: a trash or grip reached from the keyboard shows (the card's order: grip, the card, Run, trash)
  await p.keyboard.press("Tab"); await p.keyboard.press("Tab");
  ok(await p.evaluate((sel) => document.activeElement === document.querySelector(sel), `${stepAt(3)} > .step-head > .icon-btn.danger`) && (await opacity(`${stepAt(3)} > .step-head > .icon-btn.danger`)) === "1", "a focused trash shows");
  await p.keyboard.press("Shift+Tab"); await p.keyboard.press("Shift+Tab"); await p.keyboard.press("Shift+Tab");
  ok(await p.evaluate((sel) => document.activeElement === document.querySelector(sel), `${stepAt(3)} > .step-head > .grip`) && (await opacity(`${stepAt(3)} > .step-head > .grip`)) === "1", "a focused grip shows");
  // Run on step 2 of 3: upTo [1]; while it runs that card says so and every Run is off
  await pause(p);   // the mock's 500 ms reply is the page's clock's: the running state is looked at first
  await p.click(goOf(2));
  ok(JSON.stringify(await tries()) === JSON.stringify([{ upTo: [1] }]), "Run on step 2 posts upTo [1], no sample and no prompt: " + JSON.stringify(await tries()));
  ok((await p.getAttribute(stepAt(2), "data-run")) === "busy" && (await p.textContent(`${stepAt(2)} .st-run`)).startsWith("Running"), "the step it runs up to says it's running: " + (await p.textContent(`${stepAt(2)} .st-run`)));
  ok(await p.$$eval(".ed-steps .st-go", (b) => b.length === 3 && b.every((x) => x.disabled)), "every Run is off while a run goes");
  await p.click(goOf(3), { force: true });
  ok((await tries()).length === 1, "a second Run while one goes sends nothing");
  await p.clock.runFor(600);
  await p.clock.resume();
  await p.waitForSelector(`${stepAt(2)}[data-run='ok']`);
  ok((await p.getAttribute(stepAt(1), "data-run")) === "ok" && (await p.$eval(`${stepAt(1)} .st-run`, (e) => !!e.querySelector("svg"))), "step 1: its ✓");
  ok((await p.$eval(`${stepAt(2)} .st-run`, (e) => !!e.querySelector("svg"))), "step 2: its ✓");
  ok(!(await p.getAttribute(stepAt(3), "data-run")) && (await p.textContent(`${stepAt(3)} .st-run`)) === "", "step 3, after it, says nothing (not Skipped)");
  ok(await p.$$eval(".ed-steps .st-go", (b) => b.every((x) => !x.disabled)), "the Runs are back on");
  ok((await p.getAttribute(stepAt(2), "data-open")) === "true" && (await p.$$(".insp .ins-rh .lbl:text-is('Last run')")).length === 1
    && (await p.textContent(".insp .try-trace")).startsWith("Changed to: THEIR GOING") && !(await p.textContent(".insp .try-trace")).includes("Would replace"),
    "the inspector opens on step 2 with its Last run: " + (await p.textContent(".insp .try-trace")));
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "prompts-editor-run-result.png") });
  // Result's Copy shows one icon: the copy glyph, the check on the same spot hidden until it's pressed, then swapped
  const copyIcons = () => p.$$eval(".insp .ins-result .btn .swap > .i", (is) => is.map((i) => { const r = i.getBoundingClientRect(); return `${Math.round(r.x + r.width / 2)},${Math.round(r.y + r.height / 2)}:${getComputedStyle(i).opacity}`; }));
  let ci = await copyIcons();
  ok(ci.length === 2 && ci[0].split(":")[0] === ci[1].split(":")[0] && ci[0].endsWith(":1") && ci[1].endsWith(":0"), "Result's Copy shows one icon, the check centred on it and hidden: " + ci);
  await p.click(".insp .ins-result .btn");
  await poll(async () => { ci = await copyIcons(); return ci[0].endsWith(":0") && ci[1].endsWith(":1"); }, { what: "Copy's check" });
  ok((await p.textContent(".insp .ins-result .btn")) === "Copied", "pressed, it swaps to the check and says Copied: " + ci);
  // the pill's own pane: its actions, under its rows
  await p.click(".ed-pill");
  ok((await p.$$eval(".insp .ed-acts button", (b) => b.map((x) => x.textContent))).join("|") === "Duplicate|Copy as text|Put in the ring|Save to library|Move to library|Delete pill", "the pill's pane: Duplicate, Copy as text, Put in the ring (it's off the ring), Save to library, Move to library, Delete pill");
  await p.screenshot({ path: path.join(out, "prompts-editor-pill-actions.png") });
  // a run that fails before its target (step 1's AI has no key): the target's Last run says it wasn't reached and why
  await p.evaluate(() => { window.rondellMock.tryError = "No API key for Anthropic"; });
  await p.focus(goOf(3));
  await p.keyboard.press("Enter");
  await p.waitForSelector(`${stepAt(1)}[data-run='bad']`);
  ok((await p.getAttribute(stepAt(3), "data-open")) === "true" && (await p.textContent(".insp .ins-run")).includes("Not reached in the last run") && !(await p.textContent(".insp .ins-run")).includes("Not reached in the last run.")
    && (await p.textContent(".insp .ins-run .pat-hint.bad")) === "No API key for Anthropic", "the target's Last run shows the run's error: " + (await p.textContent(".insp .ins-run")));
  await p.evaluate(() => { delete window.rondellMock.tryError; });
  await p.click(".ed-pill");
  await p.click(".insp .ed-acts button:has-text('Put in the ring')");
  s = await saved(p, (x) => !!(pillIn(x, "Three") || {}).slot);
  ok(!!s && !(await p.isVisible(".insp .ed-acts button:nth-child(3)")), "Put in the ring gives it a slot; with no shortcut nothing would reach it out of the ring, so no Take out of the ring");
  await p.evaluate(() => { pillById(S.pillId).hotkey = "^!F9"; renderPage(); });
  ok((await p.textContent(".insp .ed-acts button:nth-child(3)")) === "Take out of the ring", "with a shortcut the button is Take out of the ring");
  await p.click(".insp .ed-acts button:has-text('Take out of the ring')");
  s = await saved(p, (x) => (pillIn(x, "Three") || {}).slot === "");
  ok(!!s && (await p.textContent(".insp .ed-acts button:nth-child(3)")) === "Put in the ring", "Take out of the ring clears its slot");
  await p.click(".insp .ed-acts button:has-text('Duplicate')");
  s = await saved(p, (x) => !!pillIn(x, "Three copy"));
  ok(!!s && (await p.inputValue("#pillName")) === "Three copy", "Duplicate adds a copy and opens it");
  await p.click(".insp .ed-acts button:has-text('Delete pill')");
  s = await saved(p, (x) => !pillIn(x, "Three copy") && !!pillIn(x, "Three"));
  ok(!!s && await p.isVisible(".ring-stage"), "Delete pill removes it and goes back to the ring");
  await p.click(".toast button:has-text('Undo')");
  s = await saved(p, (x) => !!pillIn(x, "Three copy"));
  ok(!!s, "and Undo brings it back");
  await p.close();

  // A pill that asks for what you type: Run opens Rondell's prompt bar (op promptBar); what it sends runs the pill, a cancel
  // goes back to Run (the mock's bar sends "x" after 300 ms, or cancels with barCancel)
  p = await runOpen("p_askp");
  const bars = () => p.evaluate(() => window.__bars);
  await pause(p);
  await p.click(goOf(2));
  ok(JSON.stringify((await bars()).map(({ op, hint }) => ({ op, hint }))) === JSON.stringify([{ op: "promptBar", hint: "Say something" }]) && (await bars())[0].id && (await tries()).length === 0,
    "Run posts promptBar with the pill's hint, nothing run yet: " + JSON.stringify(await bars()));
  ok(!(await p.$(".popup")), "no popover in the page");
  ok(await p.$$eval(".ed-steps .st-go", (b) => b.length === 2 && b.every((x) => x.disabled)), "every Run is off while the bar is up");
  await p.click(goOf(1), { force: true });
  ok((await bars()).length === 1, "a second Run while the bar is up sends nothing");
  await p.clock.runFor(400);   // the bar sends "x": the pill runs with it
  ok(JSON.stringify(await tries()) === JSON.stringify([{ upTo: [1], prompt: "x" }]), "what the bar sent runs it as the prompt: " + JSON.stringify(await tries()));
  await p.clock.runFor(600);
  await p.clock.resume();
  await p.waitForSelector(`${stepAt(1)}[data-run='ok']`);
  ok(((await p.getAttribute(`${stepAt(1)} .st-run`, "title")) || "") === "Changed to: X", "the run read what was sent: " + (await p.getAttribute(`${stepAt(1)} .st-run`, "title")));
  ok(await p.$$eval(".ed-steps .st-go", (b) => b.every((x) => !x.disabled)), "the Runs are back on");
  // the bar cancelled (Escape, focus lost…): nothing runs and the focus is back on Run
  await p.evaluate(() => { window.rondellMock.barCancel = true; });
  await pause(p);
  await p.focus(goOf(2));
  await p.keyboard.press("Enter");
  ok((await bars()).length === 2, "Run asks the bar again");
  await p.clock.runFor(400);
  ok((await tries()).length === 1, "a cancelled bar runs nothing");
  ok(await p.evaluate((sel) => document.activeElement === document.querySelector(sel), goOf(2)), "the focus is back on Run");
  ok(await p.$$eval(".ed-steps .st-go", (b) => b.every((x) => !x.disabled)) && await p.isVisible(".pill-panel.editor"), "the Runs are back on and the editor stays open");
  await p.clock.resume();
  await p.close();

  // Run on a step in an If's yes lane whose test says no: the If goes the yes way and says so; the lane step runs
  p = await runOpen("p_lane");
  const laneGo = ".ed-steps .lane[data-side='yes'] .step > .step-head > .st-go";
  ok((await p.$$(laneGo)).length === 1, "a lane step has its Run");
  await p.focus(laneGo);   // from the keyboard (the pointer's way is checked below)
  await p.keyboard.press("Enter");
  await p.clock.runFor(600);
  await p.waitForSelector(".ed-steps .lane[data-side='yes'] .step[data-run='ok']");
  ok(JSON.stringify((await tries())[0].upTo) === JSON.stringify([0, "yesSteps", 0]), "it posts the lane step's path: " + JSON.stringify(await tries()));
  ok((await p.getAttribute(`${stepAt(1)} > .step-head .st-run`, "title")) === "No, the selected text didn't contain “zebra”, but the yes actions ran to reach your action" && (await p.textContent(`${stepAt(1)} > .step-head .st-run`)) === "No", "the If's line says no, why, and that the yes steps ran to reach the step; its chip says No: " + (await p.getAttribute(`${stepAt(1)} > .step-head .st-run`, "title")));
  ok(((await p.getAttribute(".ed-steps .lane[data-side='yes'] .step .st-run", "title")) || "").startsWith("Changed to: THEIR GOING"), "the lane step ran on the clipboard's text");
  ok(!(await p.getAttribute(stepAt(2), "data-run")), "the step after the If says nothing");
  // a pointer can reach it: hovered, the lane step's Run is what's under its own centre (not the lane beside it)
  await p.hover(".ed-steps .lane[data-side='yes'] .step .step-main");
  const under = await p.$eval(laneGo, (e) => { const r = e.getBoundingClientRect(), x = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2); return e.contains(x) ? "" : x ? x.tagName + "." + x.className : "nothing"; });
  ok(under === "", "a yes lane step's Run is under the pointer, not covered by the no lane: " + under);
  await p.close();

  // a pasted step's field name is any text: one with a quote and brackets, reading a step that isn't there, still paints
  // its inspector and its problem
  const oddSet = preset();
  oddSet.rings.find((r) => r.id === "text").pills.push({ id: "p_odd", label: "Odd", slot: "", icon: "auto", input: "none", hint: "", steps: [{ type: "copy", 'te"]x[': "{s99.text}" }] });
  p = await open({ settings: oddSet, focus: "p_odd" });
  await p.waitForSelector(".pill-panel .step-sum");
  await p.click(".ed-steps > .steps > .step:nth-child(1) .step-main");
  await p.waitForSelector(".insp .step-body");
  ok(errors.length === 0 && await p.isVisible(".insp .df-need:not([hidden])"), "an odd field name: the inspector paints with its problem, no page error: " + errors.join(" | "));
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
