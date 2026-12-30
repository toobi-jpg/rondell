// Right-click a ring in the left nav (shell.js ringNavMenu): Edit, Rename (in place), Duplicate and Delete, through
// Edit ring's own functions (renameRing, duplicateRing, deleteRing), so they save as there; going to another ring with
// changes asks first; Copy command / Copy link post copyLaunch. node tests/nav-ring-menu.test.js [out dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const { settled } = require("./lib/wait");
const out = process.argv[2] || path.join(__dirname, "out");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const { open, saved } = settingsPage(browser, errors, out);
  // (File selected with icons only, apps it skips and a shortcut: a copy keeps all but the shortcut)
  const set = settingsPage.stock();
  Object.assign(set.rings.find((g) => g.id === "files"), { iconsOnly: true, notApps: ["x.exe"], hotkeys: ["^!j"] });
  const p = await open({ settings: set });
  const row = (name) => `#nav .nav-ring:has(.nl:text-is('${name}'))`;
  const navNames = () => p.$$eval("#nav .nav-rings .nav-ring .nl", (e) => e.map((x) => x.textContent));
  const items = () => p.$$eval(".popup [role=menuitem]", (e) => e.map((x) => x.textContent.trim()));
  const pick = async (name, item) => { await p.click(row(name), { button: "right" }); await p.click(`.popup [role=menuitem]:has-text('${item}')`); await settled(p); };
  const ringNames = () => p.evaluate(() => S.settings.rings.map((g) => g.name));

  // 1. The menu: the shared one (menu.js rows), on the row it was opened from
  await p.click(row("Text selected"));
  await p.click(row("File selected"), { button: "right" });
  ok((await items()).join() === "Edit,Rename,Duplicate,Copy as sub ring,Link as sub ring,Copy command,Copy link,Copy as text,Delete", "the menu lists Edit, Rename, Duplicate, Copy / Link as sub ring, Copy command / link, Copy as text, Delete: " + (await items()).join());
  ok(await p.$(".popup [role=menu]") && (await p.$eval(".popup [role=menuitem]:has-text('Delete')", (e) => e.classList.contains("danger"))), "a menu of menuitems; Delete is the danger row");
  const [pop, anchor] = [await p.locator(".popup").boundingBox(), await p.locator(row("File selected")).boundingBox()];
  ok(Math.abs(pop.y - (anchor.y + anchor.height)) < 16 && Math.abs(pop.x - anchor.x) < 24, "it opens under the row");
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "nav-ring-menu-menu.png") });
  await p.evaluate(() => { const d = document.createElement("div"); d.id = "shotLabel"; d.textContent = "Ring menu: Copy command, Copy link";
    d.style.cssText = "position:fixed;left:12px;bottom:12px;z-index:99999;padding:4px 10px;border-radius:6px;background:#000c;color:#fff;font:600 13px sans-serif"; document.body.append(d); });
  await p.screenshot({ path: path.join(out, "launch-ring-menu.png") });
  await p.evaluate(() => document.getElementById("shotLabel").remove());
  await p.keyboard.press("Escape");
  ok(!(await p.$(".popup")), "Escape closes it");

  // 2. Rename in place. A ring that isn't shown is shown first (as its click does), so the rename is held with that
  // ring's changes, as Edit ring's Name is (Undo takes it back)
  await pick("File selected", "Rename");
  const field = ".nav-rings input.nav-rename";
  ok((await p.$eval(field, (e) => e === document.activeElement && e.value === "File selected" && e.selectionStart === 0 && e.selectionEnd === e.value.length)), "a field in its place, focused, its name selected");
  ok((await p.textContent(".rb-title")) === "File selected", "the ring is shown first");
  const fit = (sel) => p.$eval(field, (e, sel) => { const n = document.getElementById("nav"), r = e.getBoundingClientRect(), nl = n.querySelector(sel).getBoundingClientRect();
    return n.scrollLeft === 0 && r.right <= n.getBoundingClientRect().right && Math.abs(r.left + 8 - nl.left) < 2; }, sel);
  ok(await fit(".nav-ring:not(.sub) .nl"), "the field fits the nav (it doesn't scroll it) and its text starts where the names do");
  await p.keyboard.type("Files");
  await settled(p);
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "nav-ring-menu-rename.png") });
  await p.keyboard.press("Enter");
  await settled(p);
  ok(!(await p.$(field)) && (await navNames()).includes("Files") && (await ringNames()).includes("Files") && (await p.textContent(".rb-title")) === "Files", "Enter renames it: " + (await navNames()).join());
  ok((await p.$eval(row("Files"), (e) => e === document.activeElement)), "focus goes back to its row");
  // Escape and an empty name keep the name
  await pick("Files", "Rename");
  await p.keyboard.type("Nope");
  await p.keyboard.press("Escape");
  ok((await navNames()).includes("Files") && !(await navNames()).includes("Nope") && !(await p.$(field)), "Escape keeps the name");
  ok((await p.$eval(row("Files"), (e) => e === document.activeElement)), "and focus goes back to its row");
  await pick("Files", "Rename");
  await p.keyboard.press("Backspace");
  await p.click(".rb-title");   // (leaving the field: blur)
  await settled(p);
  ok((await navNames()).includes("Files") && !(await p.$(field)), "an empty name keeps the old one");
  await p.click(".undo-b");
  await settled(p);
  ok((await navNames()).includes("File selected"), "Undo takes the rename back");
  // leaving an unchanged field puts the row back without rebuilding the nav: a click on another row still lands
  await pick("File selected", "Rename");
  await p.click(row("Text selected"));
  await settled(p);
  ok(!(await p.$(".modal")) && (await p.textContent(".rb-title")) === "Text selected" && !(await p.$(field)), "a click on another row while the field is open opens that ring");
  // a sub ring's field starts where its name does
  const subAt = await p.$eval(`${row("Programs")} .nl`, (e) => e.getBoundingClientRect().left);
  await pick("Programs", "Rename");
  ok(await p.$eval(field, (e, x) => Math.abs(e.getBoundingClientRect().left + 8 - x) < 2, subAt), "a sub ring's field lines up with its name");
  await p.keyboard.press("Escape");
  await p.click(row("Text selected"));
  await settled(p);

  // 3. Duplicate: duplicateRing ("<name> copy", shown); with the shown ring changed it asks first, as a click would
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.fill(".lk-ring input", "Texts");
  await p.press(".lk-ring input", "Enter");
  await pick("File selected", "Duplicate");
  ok((await p.textContent(".modal")).includes("Save changes to “Texts”?"), "with the shown ring changed, Duplicate of another ring asks to save first");
  await p.click(".modal .btn:has-text('Cancel')");
  await settled(p);
  ok(!(await ringNames()).includes("File selected copy") && (await p.textContent(".rb-title")) === "Texts", "Cancel duplicates nothing and stays");
  await p.click(".undo-b");
  await settled(p);
  await pick("File selected", "Duplicate");
  ok(!(await p.$(".modal")) && (await ringNames()).includes("File selected copy") && (await p.textContent(".rb-title")) === "File selected copy", "Duplicate makes and shows the copy");
  const copy = await saved(p, (s) => s.rings.some((g) => g.name === "File selected copy"));
  ok(copy, "the copy is saved, as Edit ring's Duplicate saves it");
  const src = copy.rings.find((g) => g.name === "File selected"), dup = copy.rings.find((g) => g.name === "File selected copy");
  ok(dup.pills.length === src.pills.length && dup.pills.every((q, i) => q.id !== src.pills[i].id && q.label === src.pills[i].label), "with copies of its pills (new ids)");
  // the whole look (icons only, layout, any field it has) but no shortcuts; listed right after its source, opened as it
  // is (its rules copied, no empty contains rule); a second copy is "copy 2"
  ok(dup.iconsOnly === true && dup.notApps.join() === "x.exe" && JSON.stringify(dup.look) === JSON.stringify(src.look) && !dup.hotkeys, "the copy keeps the whole look and nothing else: " + JSON.stringify({ ...dup, pills: 0 }));
  const order = copy.rings.map((g) => g.name);
  ok(order.indexOf("File selected copy") === order.indexOf("File selected") + 1, "the copy is listed right after its source: " + order.join());
  const rulesOf = (id) => copy.rules.filter((r) => r.ring === id).map((r) => r.when + ":" + (r.values || []).join("|"));
  ok(rulesOf(dup.id).join() === rulesOf(src.id).join() && !rulesOf(dup.id).includes("contains:"), "it opens as its source does: " + rulesOf(dup.id).join());
  ok((await navNames()).indexOf("File selected copy") === (await navNames()).indexOf("File selected") + 1, "and the nav shows it right after");
  await pick("File selected", "Duplicate");
  const nav2 = await navNames();
  ok(nav2.indexOf("File selected copy 2") === nav2.indexOf("File selected copy") + 1, "a second copy is “File selected copy 2”, listed after the first: " + nav2.join());
  await pick("File selected copy 2", "Delete");
  await p.click(".modal .btn:has-text('Delete ring')");
  await settled(p);

  // 4. Delete of a ring that isn't shown: it is shown, deleteRing asks, then it's gone and saved at once (nothing held)
  await p.click(row("Text selected"));
  await settled(p);
  await pick("File selected copy", "Delete");
  ok((await p.textContent(".modal")).includes("Delete “File selected copy”?"), "Delete asks first");
  await p.click(".modal .btn:has-text('Delete ring')");
  await settled(p);
  ok(!(await navNames()).includes("File selected copy"), "the ring is gone from the nav");
  ok(await saved(p, (s) => !s.rings.some((g) => g.name === "File selected copy")), "and from the saved rings");
  await p.click(row("Nothing selected"));
  await settled(p);
  ok(!(await p.$(".modal")) && (await p.textContent(".rb-title")) === "Nothing selected", "nothing is left held: going to another ring doesn't ask");

  // 5. Edit: shows the ring with its Edit ring tab
  await p.click(".pane-tabs .seg-b:has-text('Add pill')");
  await pick("Text selected", "Edit");
  ok((await p.textContent(".rb-title")) === "Text selected" && await p.$(".insp .lk-ring"), "Edit shows the ring on its Edit ring tab");

  // 6. The keyboard: the menu key on a focused row opens it too
  await p.focus(row("Programs"));
  await p.keyboard.press("Shift+F10");
  ok((await items()).join() === "Edit,Rename,Duplicate,Copy as sub ring,Link as sub ring,Copy command,Copy link,Copy as text,Delete", "Shift+F10 on a row opens its menu");
  await p.keyboard.press("Escape");
  ok((await p.$eval(row("Programs"), (e) => e === document.activeElement)), "Escape returns focus to the row");

  // 7. Copy command / Copy link: copyLaunch to the host, a Copied toast; a name another ring shares (trimmed, any case,
  // as Rust's launch lookup) is still copied, with a warning
  await p.evaluate(() => { window.__posts = []; const post = host.post; host.post = (m) => { window.__posts.push(m); post(m); }; });
  const launches = () => p.evaluate(() => window.__posts.filter((m) => m.op === "copyLaunch").map((m) => `${m.kind}:${m.name}`));
  const toastSays = (t) => p.isVisible(`.toast:has-text('${t}')`);
  const noToasts = () => p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
  await noToasts();
  await pick("Programs", "Copy command");
  ok((await launches()).join() === "ring:Programs" && (await toastSays("Copied")), "Copy command posts copyLaunch {kind: ring, name} and says Copied: " + (await launches()).join());
  await noToasts();
  await pick("Programs", "Copy link");
  ok((await launches()).pop() === "link:Programs" && (await toastSays("Copied")), "Copy link posts copyLaunch {kind: link}");
  await noToasts();
  await p.evaluate(() => { S.settings.rings.find((g) => g.name === "Nothing selected").name = " programs "; });
  await pick("Programs", "Copy command");
  ok((await launches()).pop() === "ring:Programs" && (await toastSays("Another ring has this name")) && !(await toastSays("Copied")), "a shared name still copies, and warns");
  await p.evaluate(() => { S.settings.rings.find((g) => g.name === " programs ").name = "Nothing selected"; });
  await noToasts();
  // an off ring's name is no clash (Rust skips off rings); a ring with no name offers neither item
  const offClash = await p.evaluate(() => { const g = S.settings.rings.find((g) => g.name === "Nothing selected"); g.name = "Programs"; g.off = true;
    const n = launchMatches("ring", "Programs"); g.name = "Nothing selected"; delete g.off; return n; });
  ok(offClash === 1, "an off ring sharing the name doesn't count: " + offClash);
  await p.evaluate(() => { S.settings.rings.find((g) => g.name === "Nothing selected").name = ""; paintNav(); });
  await p.click(row("Untitled ring"), { button: "right" });
  ok(!(await items()).some((x) => x.startsWith("Copy command") || x.startsWith("Copy link")), "an unnamed ring has no Copy command or Copy link: " + (await items()).join());
  await p.keyboard.press("Escape");
  await p.evaluate(() => { S.settings.rings.find((g) => g.name === "").name = "Nothing selected"; paintNav(); });

  // 8. A name too long for its tail: the copies' cut names are still known as copies (copy 2 after copy)
  const long = await p.evaluate(() => { const src = createRing("Translate and summarise it"), a = createRing(copyName(src), src.id), b = createRing(copyName(src), src.id);
    const ns = S.settings.rings.map((g) => g.name); return [ns.indexOf(src.name), ns.indexOf(a.name), ns.indexOf(b.name), a.name, b.name]; });
  ok(long[1] === long[0] + 1 && long[2] === long[1] + 1 && long[4].endsWith(" copy 2"), "a long name's copies list in order: " + JSON.stringify(long));

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`nav-ring-menu: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
