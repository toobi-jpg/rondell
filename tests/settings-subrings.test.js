// Settings on the mock host, sub rings: the Ring card's ring pill and its ring, the nav's nesting, how a sub ring
// opens (its own pick, an older file's from its parent), removing a folder pill or its ring (and Undo), and a ring rule
// or a pill limited to apps node tests/settings-subrings.test.js [out dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const { openStep, pillIn, order, editTab, stock } = settingsPage;
const R = stock().rings.length;   // the stock rings
const { answerLeave } = require("./lib/wait");
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const lib = {};
new Function("window", fs.readFileSync(path.join(root, "settings", "icons.js"), "utf8"))(lib);

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const { open, saved, addPill, addRing } = settingsPage(browser, errors, out);
  let p, s;

  // 14. Sub rings: the Ring card makes a "Ring" pill (the ring icon) and a ring of that name with no rules; clicking
  // the pill opens that ring, the nav lists it under its parent, its title leads back, Remove takes it along
  p = await open({ env: [] });   // (no key in a variable: one would save the presets on load, without the sub ring)
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  const navRows = () => p.$$eval(".nav-rings .nav-ring", (els) => els.map((e) => [e.textContent, Math.round(e.querySelector(".nl").getBoundingClientRect().left)]));
  const nrows0 = await navRows();
  await addRing(p);
  s = await saved(p, (x) => pillIn(x, "Ring"));
  const fold = pillIn(s, "Ring"), sub = s.rings.find((r) => r.id === fold.steps[0].ring);
  ok(fold.steps[0].type === "ring" && fold.icon === "auto" && order(s, "text").at(-1) === "Ring" && sub && sub.name === "Ring" && !s.rules.some((r) => r.ring === sub.id), "the Ring card: a pill named Ring at the ring's end that opens a new ring named Ring without rules");
  ok((await p.getAttribute(".rpill:has-text('Ring') svg.lic path", "d")) === lib.ICONS["color-wheel"][0], "its pill shows the ring icon (Auto: the ring step's, AUTO_ICONS.ring)");
  ok(await p.isVisible(".toast:last-child .btn:has-text('Open its ring')"), "the toast offers its ring");
  let nrows = await navRows();
  const txt = nrows.findIndex((r) => r[0] === "Text selected");
  ok(nrows[txt + 1][0] === "Ring" && nrows[txt + 1][1] > nrows[txt][1] && JSON.stringify(nrows.filter((_, i) => i !== txt + 1)) === JSON.stringify(nrows0), "the nav lists the sub ring right under its parent, indented; nothing else moved: " + JSON.stringify(nrows));
  await p.evaluate(() => document.querySelector("#toasts").replaceChildren());
  // folding the shown sub ring's parent (shell.js foldRing) goes to the parent; unfolding shows the sub ring again
  const PAR = ".nav-par:has(.nav-ring .nl:text-is('Text selected'))";
  await p.click(".nav-rings .nav-ring:has(.nl:text-is('Ring'))");
  await p.click(`${PAR} .nav-fold`);
  ok((await p.textContent(".nav-rings .nav-ring.on")) === "Text selected" && !(await navRows()).some((r) => r[0] === "Ring"), "folding the shown sub ring's parent goes to the parent");
  await p.click(`${PAR} .nav-fold`);
  ok((await navRows()).some((r) => r[0] === "Ring"), "unfolding shows the sub ring again");
  await p.screenshot({ path: path.join(out, "settings-subring-parent.png") });
  await editTab(p);
  const ways = ["Swipe back", "Back arrow", "Back from the middle"], waySw = (w) => `.insp .switch-row:has-text('${w}') .switch`;
  ok(!(await p.$(".insp .seg[aria-label='Sub ring opening'], " + ways.map((w) => `.insp .switch-row:has-text('${w}')`).join(", "))) && (await p.isVisible(".insp .switch-row:has-text('Pick by dragging past')")), "the parent's Picking has only Pick by dragging past");
  await p.click(".rpill:has-text('Ring')");
  ok((await p.textContent(".nav-rings .nav-ring.on")) === "Ring" && (await p.textContent(".rb-title")) === "Ring", "clicking the pill opens its ring: the nav and the title (parent / name)");
  ok((await p.textContent(".when .when-t")) === "Opens from Ring in Text selected" && !(await p.$(".when .help.warn")) && !(await p.$(".pill-panel, #pillName")), "a sub ring's trigger: Opens from its pill in the parent, no Never opens, and the pill editor stays shut");
  await p.click(".when-edit");
  ok((await p.textContent(".when-pane .pane-head h2")) === "Opens with" && !(await p.$(".when-pane .when-kind, .when-pane .when-add, .when-pane .when-foot")) && !(await p.isVisible(".when-pane .help.warn")) && (await p.isVisible(".when-pane .when-keys")) && (await p.isVisible(".when-pane .when-from .when-jump")),
    "a sub ring's pane: Opens with, From its pill, its keys, no condition to add");
  await p.keyboard.press("Escape");
  ok(!(await p.$(".when-pane")) && (await p.getAttribute(".when-edit", "aria-expanded")) === "false", "Escape closes the pane");
  // How it opens from its pill is the sub ring's own (its pick): Hover by default, with its Hover time only then
  const subSeg = ".insp .seg[aria-label='Sub ring opening']", subTime = p.locator(".insp .rl-field:has-text('Hover time')");
  ok((await p.textContent(`${subSeg} .seg-b.on`)) === "Hover" && (await subTime.isVisible()) && (await subTime.locator("output").textContent()) === "300 ms", "a sub ring's page has Sub ring opening: Hover, after 300 ms");
  await p.click(`${subSeg} .seg-b:has-text('Release')`);
  s = await saved(p, (x) => x.rings.find((r) => r.id === sub.id).pick.sub === "release");
  ok(!!s && !(await subTime.isVisible()) && s.rings.filter((r) => r.id !== sub.id).every((r) => r.pick.sub === "hover") && s.ringPick.sub === "hover", "Release is saved on the sub ring only and hides the Hover time");
  const shown = async () => Promise.all(ways.map((w) => p.isVisible(waySw(w))));
  ok(JSON.stringify(await shown()) === "[false,false,false]", "Release without dragging past: never held, so no way back to switch");
  await p.click(".insp .switch-row:has-text('Pick by dragging past') .switch");
  ok(JSON.stringify(await shown()) === "[true,true,false]", "Release with dragging past: Swipe back and Back arrow, no middle (Hover only)");
  await p.click(".insp .switch-row:has-text('Pick by dragging past') .switch");
  await p.click(`${subSeg} .seg-b:has-text('Hover')`);
  await subTime.locator("input").fill("500");
  s = await saved(p, (x) => x.rings.find((r) => r.id === sub.id).pick.hoverMs === 500);
  ok(!!s && s.rings.find((r) => r.id === sub.id).pick.sub === "hover" && (await subTime.locator("output").textContent()) === "500 ms", "the hover time is saved on the sub ring");
  // Its ways back to the parent: Swipe back on, Back arrow and Back from the middle off; each saved on the sub ring only
  const states = async () => Promise.all(ways.map((w) => p.getAttribute(waySw(w), "aria-checked")));
  ok(JSON.stringify(await shown()) === "[true,true,true]" && JSON.stringify(await states()) === '["true","false","false"]', "a sub ring with Hover has all three ways back, only Swipe back on");
  for (const w of ways) ok(!!(await p.getAttribute(waySw(w), "aria-describedby")), w + " has its ? help (N86)");
  await p.$eval(subSeg, (e) => e.scrollIntoView({ block: "center" }));
  await p.screenshot({ path: path.join(out, "settings-ring-pick.png") });
  for (const w of ways) await p.click(waySw(w));
  const own = (x) => x.rings.find((r) => r.id === sub.id).pick;
  s = await saved(p, (x) => !own(x).backSwipe && own(x).backArrow && own(x).backCentre);
  const others = s && s.rings.filter((r) => r.id !== sub.id).every((r) => r.pick.backSwipe && !r.pick.backArrow && !r.pick.backCentre);
  ok(!!s && others && s.ringPick.backSwipe && !s.ringPick.backArrow && !("back" in own(s)), "the three switched are saved on the sub ring only");
  await addPill(p, "More formal");
  // A sub ring made in a ring looks, sounds (its open and choose sounds too), hides the cursor and picks as that ring (not
  // the stock template)
  await p.evaluate((id) => { const g = S.settings.rings.find((r) => r.id === id); g.look.ms = 500; g.sound.volume = 20; g.sound.open = g.sound.choose = true; g.hideCursor = true; }, sub.id);
  await addRing(p);
  s = await saved(p, (x) => pillIn(x, "Ring") && x.rings.length === R + 2);
  const sub1 = s.rings.find((r) => r.id === sub.id), sub2 = s.rings.find((r) => r.id === sub1.pills.find((x) => x.label === "Ring").steps[0].ring);
  const style = (r) => JSON.stringify([r.look, r.sound, r.hideCursor, r.pick]);
  ok(!!sub2 && style(sub2) === style(sub1) && sub2.look.ms === 500 && sub2.sound.open && sub2.sound.choose && sub2.pick.hoverMs === 500 && sub2.pick.backArrow && style(sub2) !== JSON.stringify([s.ringLook, s.ringSound, !!s.hideCursor, s.ringPick]),
    "a sub ring takes its parent's look, sound, cursor and picking: " + style(sub2));
  nrows = await navRows();
  ok(JSON.stringify(nrows.map((r) => r[0]).slice(txt, txt + 3)) === '["Text selected","Ring","Ring"]' && nrows[txt + 2][1] > nrows[txt + 1][1], "a sub ring inside a sub ring nests one level further: " + JSON.stringify(nrows));
  await p.evaluate(() => document.querySelector("#toasts").replaceChildren());
  await p.screenshot({ path: path.join(out, "settings-subring.png") });
  await p.locator(".nav-rings .nav-ring").filter({ hasText: /^Text selected$/ }).click();
  ok((await p.textContent(".nav-rings .nav-ring.on")) === "Text selected" && (await p.textContent(".rb-title")) === "Text selected", "the parent's nav row goes back to it");
  await p.focus(".rpill:has-text('Ring')");
  await p.keyboard.press("Enter");
  ok((await p.textContent(".rb-title")) === "Ring", "Enter on the pill opens its ring too");
  await p.locator(".nav-rings .nav-ring").filter({ hasText: /^Text selected$/ }).click();
  await p.click(".rpill:has-text('Ring')", { button: "right" });
  await p.click("[role=menu] button:has-text('Edit')");
  await openStep(p, ".step-main");
  ok((await p.textContent(".step-sum")) === "Open a ring · Ring","Edit in the right-click menu opens the pill, its step names the ring");
  await p.click(".step-body button:has-text('Edit its pills')");
  ok((await p.textContent(".nav-rings .nav-ring.on")) === "Ring" && (await p.textContent(".rb-title")) === "Ring", "Edit its pills: the sub ring's page");
  // A second one in the same ring is "Ring 2"
  await p.locator(".nav-rings .nav-ring").filter({ hasText: /^Text selected$/ }).click();
  await addRing(p);
  ok(!!(await saved(p, (x) => pillIn(x, "Ring 2") && x.rings.some((r) => r.name === "Ring 2"))), "a second ring in the same ring is Ring 2");
  await p.close();
  // An older file, where the parent's pick said how its folders open: an untouched sub ring takes it, an edited one keeps
  // its own, the parent goes back to the template (store.rs sub_picks_from_parents); its back: false (the way-back slot
  // off) is Swipe back off, any back goes (normRingPick, store.rs ring_pick)
  const pk = (sub, hoverMs, past, backSwipe = true) => ({ sub, hoverMs, past, backSwipe, backArrow: false, backCentre: false });
  const old = (sub, hoverMs, past, back = true) => ({ sub, hoverMs, past, back }), fold2 = (to, slot) => ({ id: "f" + to, label: to, slot, steps: [{ type: "ring", ring: to }] });
  p = await open({ settings: { version: 2, rules: [{ id: "r", when: "text", ring: "top" }], rings: [
    { id: "top", name: "Top", pick: old("release", 700, 40), pills: [fold2("alpha", "top-left"), fold2("beta", "bottom")] },
    { id: "alpha", name: "Alpha", pick: old("hover", 300, 20), pills: [] }, { id: "beta", name: "Beta", pick: old("hover", 500, 0, false), pills: [] }] } });
  await p.click(".nav-rings .nav-ring:has-text('Alpha')");
  await editTab(p);
  ok((await p.textContent(".insp .seg[aria-label='Sub ring opening'] .seg-b.on")) === "Release", "the untouched sub ring opens as its parent said");
  await p.click(".insp .seg[aria-label='Sub ring opening'] .seg-b:has-text('Hover')");
  s = await saved(p, (x) => x.rings[1].pick.sub === "hover");
  ok(!!s && JSON.stringify(s.rings.map((r) => r.pick)) === JSON.stringify([pk("hover", 300, 40), pk("hover", 700, 20), pk("hover", 500, 0, false)]), "its hover time came along, the edited one kept its own, the parent's is the template's, back: false is Swipe back off: " + JSON.stringify(s && s.rings.map((r) => r.pick)));
  await p.close();

  // 14a. Open beside (pick.beside): a sub ring's switch only; absent, on; a saved value wins, but under a Sphere parent
  // (one turned Sphere too) it shows off and disabled whatever is saved; toggling saves it (normRingPick keeps only the
  // ring's own boolean)
  const BESIDE = ".insp .switch-row:has-text('Open beside')", besideOn = () => p.getAttribute(`${BESIDE} .switch`, "aria-checked");
  const PICKING = ".insp div:has(> h4:text-is('Picking'))";
  const shot = async (file, caption) => {
    await p.$eval(PICKING, (e, c) => { e.scrollIntoView({ block: "center" }); const d = document.createElement("div"); d.className = "shot-cap"; d.textContent = c;
      d.style.cssText = "font: 600 13px/1.4 system-ui; padding: 4px 8px; margin-bottom: 8px; border-radius: 6px; background: #ffd84d; color: #111; display: inline-block"; e.prepend(d); }, caption);
    const b = await p.locator(PICKING).boundingBox();
    await p.screenshot({ path: path.join(out, file), clip: { x: b.x - 12, y: b.y - 12, width: b.width + 24, height: b.height + 24 } });
    await p.$eval(".shot-cap", (e) => e.remove());
  };
  const ringOf = (id, name, formation, pills = [], pick = {}) => ({ id, name, look: { formation }, pick: { sub: "hover", ...pick }, pills });
  p = await open({ settings: { version: 2, rules: [{ id: "r1", when: "text", ring: "top" }, { id: "r2", when: "text", ring: "orb" }], rings: [
    ringOf("top", "Top", "circle", [fold2("alpha", "top-left"), fold2("gamma", "bottom")]), ringOf("orb", "Orb", "sphere", [fold2("beta", "top"), fold2("delta", "bottom")]),
    ringOf("alpha", "Alpha", "circle"), ringOf("beta", "Beta", "circle"), ringOf("gamma", "Gamma", "circle", [], { beside: false }), ringOf("delta", "Delta", "circle", [], { beside: true })] } });
  const norm = await p.evaluate(() => [normRingPick({ beside: true }, {}).beside, normRingPick({ beside: false }, {}).beside, "beside" in normRingPick({ beside: "yes" }, {}), "beside" in normRingPick({}, { beside: true })]);
  ok(JSON.stringify(norm) === "[true,false,false,false]", "normRingPick keeps the ring's own boolean beside, drops others and never takes d's: " + JSON.stringify(norm));
  await p.click(".nav-rings .nav-ring:has(.nl:text-is('Top'))");
  await editTab(p);
  ok(!(await p.$(BESIDE)), "a top ring has no Open beside");
  await p.click(".nav-rings .nav-ring:has(.nl:text-is('Alpha'))");
  ok((await p.isVisible(BESIDE)) && (await besideOn()) === "true" && !!(await p.getAttribute(`${BESIDE} .switch`, "aria-describedby")), "under a Circle parent, untouched: Open beside shows on, with its ? help");
  const rowsOrder = await p.$$eval(".insp .switch-row .sw-text", (els) => els.map((e) => e.textContent));
  ok(rowsOrder.indexOf("Open beside") + 1 === rowsOrder.indexOf("Swipe back"), "Open beside comes right before Swipe back: " + JSON.stringify(rowsOrder));
  await shot("subring-beside-toggle-on.png", "Circle parent: on");
  const besideOff = async () => (await besideOn()) === "false" && (await p.$eval(`${BESIDE} .switch`, (e) => e.disabled));
  await p.click(".nav-rings .nav-ring:has(.nl:text-is('Beta'))");
  ok(await besideOff(), "under a Sphere parent, untouched: off and disabled");
  await shot("subring-beside-toggle-off.png", "Sphere parent: off, disabled");
  await p.click(".nav-rings .nav-ring:has(.nl:text-is('Delta'))");
  ok(await besideOff(), "under a Sphere parent, a saved beside: true: off and disabled too");
  await p.click(".nav-rings .nav-ring:has(.nl:text-is('Gamma'))");
  ok((await besideOn()) === "false" && !(await p.$eval(`${BESIDE} .switch`, (e) => e.disabled)), "a saved beside: false wins over the Circle parent's on, and can be turned on");
  await p.click(".nav-rings .nav-ring:has(.nl:text-is('Alpha'))");
  await p.click(`${BESIDE} .switch`);
  s = await saved(p, (x) => x.rings.find((r) => r.id === "alpha").pick.beside === false);
  ok(!!s && !("beside" in s.rings.find((r) => r.id === "beta").pick) && s.rings.find((r) => r.id === "gamma").pick.beside === false && s.rings.find((r) => r.id === "delta").pick.beside === true && !("beside" in s.ringPick), "toggling saves beside on that sub ring only; the others stay as they were");
  await p.click(".nav-rings .nav-ring:has(.nl:text-is('Top'))");
  await p.click(".lk-forms .mode-card:has-text('Sphere')");
  await p.click(".nav-rings .nav-ring:has(.nl:text-is('Gamma'))");
  ok(await besideOff(), "the parent turned Sphere: off and disabled");
  await p.click(".nav-rings .nav-ring:has(.nl:text-is('Top'))");
  await p.click(".lk-forms .mode-card:has-text('Circle')");
  await p.click(".nav-rings .nav-ring:has(.nl:text-is('Alpha'))");
  await p.click(".insp .seg[aria-label='Sub ring opening'] .seg-b:has-text('Release')");
  ok(!(await p.isVisible(BESIDE)), "never held (Release, no dragging past): hidden, as Swipe back");
  await p.close();

  // 14b. Removing: a folder pill takes its empty ring along (Undo brings both back), asks when the ring has pills; deleting
  // the ring takes its pill; a ring with conditions stays on top even when a pill opens it
  p = await open();
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await addRing(p);
  await saved(p, (x) => pillIn(x, "Ring"));
  await p.click(".rpill:has-text('Ring')", { button: "right" });
  await p.click("[role=menu] button:has-text('Remove')");
  await p.click(".modal .btn:has-text('Remove')");
  s = await saved(p, (x) => !pillIn(x, "Ring") && x.rings.length === R);
  ok(!!s && !s.rings.some((r) => r.name === "Ring"), "Remove on an empty sub ring's pill removes the ring too");
  p.__saves.length = 0;
  await p.click(".toast:has-text('Deleted') .btn:has-text('Undo')");
  s = await saved(p, (x) => pillIn(x, "Ring") && x.rings.length === R + 1);
  ok(!!s && s.rings.some((r) => r.name === "Ring" && r.id === pillIn(s, "Ring").steps[0].ring), "Undo brings the pill and its ring back");
  await p.click(".rpill:has-text('Ring')");
  await addPill(p, "More formal");
  await p.locator(".nav-rings .nav-ring").filter({ hasText: /^Text selected$/ }).click(); await answerLeave(p);
  await p.click(".rpill:has-text('Ring')", { button: "right" });
  await p.click("[role=menu] button:has-text('Remove')");
  ok((await p.textContent(".modal-body")).includes("Its ring has 1 pill."), "a ring with pills asks first");
  p.__saves.length = 0;
  await p.click(".modal .btn:has-text('Keep the ring')");
  s = await saved(p, (x) => !pillIn(x, "Ring") && x.rings.length === R + 1);
  ok(!!s, "Keep the ring: only the pill goes");
  nrows = await navRows();
  ok(nrows.find((r) => r[0] === "Ring")[1] === nrows.find((r) => r[0] === "Text selected")[1], "a ring nothing opens is on top again");
  p.__saves.length = 0;
  await p.click(".undo-b");
  // (Undo's toast lifts the add's toast over the menu's last item until it goes, 1.5 s: clear them first)
  await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
  await p.click(".rpill:has-text('Ring')", { button: "right" });
  await p.click("[role=menu] button:has-text('Remove')");
  p.__saves.length = 0;
  await p.click(".modal .btn:has-text('Remove both')");
  s = await saved(p, (x) => !pillIn(x, "Ring") && x.rings.length === R);
  ok(!!s, "Remove both: the pill and the ring");
  p.__saves.length = 0;
  await p.click(".undo-b");
  s = await saved(p, (x) => pillIn(x, "Ring") && x.rings.length === R + 1);
  ok(!!s && s.rings.find((r) => r.name === "Ring").pills.length === 1, "Undo brings both back, with the ring's pill");
  // Delete in the sub ring's Edit ring removes its folder pill
  await p.click(".rpill:has-text('Ring')");
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.click(".lk-ring .btn.danger:has-text('Delete')");
  p.__saves.length = 0;
  await p.click(".modal .btn:has-text('Delete ring')");
  s = await saved(p, (x) => !pillIn(x, "Ring") && x.rings.length === R);
  ok(!!s && (await p.textContent(".rb-title")) === "Text selected", "Delete ring on a sub ring: its folder pill goes too, and the parent shows");
  // A pill that opens a ring with conditions doesn't move it (a new Ring pill: the delete left the sub ring's place, so
  // Text's Undo can't bring it back)
  p.__saves.length = 0;
  await addRing(p);
  await p.click(".rpill:has-text('Ring')", { button: "right" });
  await p.click("[role=menu] button:has-text('Edit')");
  await openStep(p, ".step-main");
  await p.click(".insp .step-body .dd");
  await p.click(".opt:has-text('File selected')");
  nrows = await navRows();
  ok(nrows.find((r) => r[0] === "Ring")[1] === nrows.find((r) => r[0] === "Text selected")[1], "a ring with conditions stays on top though a pill opens it: " + JSON.stringify(nrows));
  await p.close();
  p = await open();
  await p.click(".nav-rings .nav-ring:has-text('Text')");

  // 15. Active app: a ring rule and a pill limited to apps, picked from the open ones
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await p.click(".when-edit");
  const ruleApps = ".when-pane .when-app .apps-b";
  ok((await p.textContent(ruleApps)) === "Any app", "a rule is for any app by default");
  await p.click(ruleApps);
  await p.click(".popup .dd-list .opt:has-text('outlook')");
  s = await saved(p, (x) => x.rules.some((r) => r.ring === "text" && (r.apps || []).includes("outlook.exe")));
  ok(!!s, "picking an open app limits the rule to it");
  await p.click(".popup .opt.foot:has-text('Browse…')");
  s = await saved(p, (x) => x.rules.some((r) => r.ring === "text" && (r.apps || []).join() === "outlook.exe,my app.exe"));
  ok(!!s, "a browsed .exe is added by its exe name");
  await p.keyboard.press("Escape");
  await p.click(ruleApps);
  await p.screenshot({ path: path.join(out, "settings-apps.png") });
  await p.keyboard.press("Escape");
  ok((await p.textContent(ruleApps)) === "outlook +1" && (await p.textContent(".when .when-t")) === "Opens when any text in outlook +1", "the chip and the sentence say where");
  await p.click(".rpill:has-text('Improve')");
  await p.click(".apps-row .apps-b");
  await p.click(".popup .dd-list .opt:has-text('code')");
  s = await saved(p, (x) => ((pillIn(x, "Improve") || {}).apps || []).join() === "code.exe");
  ok(!!s, "a pill can be limited to apps too");
  await p.click(".popup .opt.foot:has-text('Any app')");
  s = await saved(p, (x) => pillIn(x, "Improve") && !("apps" in pillIn(x, "Improve")));
  ok(!!s, "Any app takes it back");
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
