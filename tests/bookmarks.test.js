// Show bookmarks (steps.js bookmarkPickers, bookmarksDialog, bookmarkCopy; pills.js shelfCard): Add pill's Bookmarks card
// (a click asks Browser and Folder, a drag drops the default browser's Bookmarks bar), the step's pane (Browser with The one
// in front, Folder) and Make an editable copy (a sub ring of Open a website pills, RING_MAX at most, a folder → a folder
// pill; one Undo). On the mock host's made-up bookmarks (mock.js MOCK_BM).
// node tests/bookmarks.test.js [out dir] 
const path = require("path");
const fs = require("fs");
if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const { settled, until } = require("./lib/wait");
const out = process.argv[2] || path.join(__dirname, "out");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// the image's label, inside it (the CSP drops style attributes in markup: styles through the CSSOM)
const badge = (p, tag, name) => p.evaluate(([tag, name]) => {
  const b = document.createElement("div"), t = document.createElement("span");
  b.className = "shot-badge";
  b.style.cssText = "position:fixed;left:16px;bottom:16px;z-index:999;display:flex;align-items:center;gap:10px;padding:5px 14px 5px 5px;border-radius:999px;background:var(--pop);box-shadow:var(--pop-shadow);font:600 13.5px/1 var(--font);color:var(--t1)";
  t.style.cssText = "min-width:26px;height:26px;padding:0 6px;box-sizing:border-box;border-radius:13px;display:grid;place-items:center;background:var(--accent);color:var(--on-accent);font:700 13px/1 var(--font)";
  t.textContent = tag;
  b.append(t, name);
  document.body.appendChild(b);
}, [tag, name]);
const shot = async (p, tag, name, file) => {
  await p.mouse.move(0, 0);
  await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
  await badge(p, tag, name);
  await p.screenshot({ path: path.join(out, file) });
  await p.evaluate(() => document.querySelectorAll(".shot-badge").forEach((b) => b.remove()));
};

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium);
  const errors = [];
  const { open, dropAt } = settingsPage(browser, errors, out);
  const p = await open({ settings: settingsPage.stock() }, false, { clock: true });
  await p.setViewportSize({ width: 1360, height: 900 });
  const rows = () => p.$$eval(".popup .dd-list [role=option]", (e) => e.map((x) => x.textContent.trim()));
  const heads = () => p.$$eval(".popup .dd-list .dd-sec, .popup .dd-list [role=group][aria-label]", (e) => e.length);
  const pick = async (dd, label) => { await p.click(dd); await p.waitForSelector(".popup .dd-list"); await p.click(`.popup [role=option]:has-text("${label}")`); await settled(p); };
  const last = () => p.evaluate(() => { const q = ringOrder(curRing()).at(-1); return q && { id: q.id, label: q.label, icon: q.icon, steps: q.steps }; });
  await p.click("#nav .nav-ring:has(.nl:text-is('File selected'))");
  await settled(p);
  const n0 = await p.evaluate(() => ringOrder(curRing()).length), rings0 = await p.evaluate(() => S.settings.rings.length);

  // 1. The card: in Basics, after Ring, with the bookmark icon
  await p.click(".pane-tabs .seg-b:has-text('Add pill')");
  const card = ".scard[data-k='bookmarks'] .sc-main";
  ok(await p.$(card), "Basics has a Bookmarks card");
  const basics = await p.$$eval("ul[aria-labelledby=shBasics] .scard", (e) => e.map((x) => x.dataset.k));
  ok(basics.indexOf("bookmarks") === basics.indexOf("folder") + 1, "the Bookmarks card follows Ring: " + basics.join());
  ok((await p.textContent(card)).trim() === "Bookmarks", "the card says Bookmarks");
  await shot(p, "1", "Bookmarks card", "bookmark-ring-1-card.png");

  // 2. A click asks Browser (the default preselected) and Folder (rows only), then adds one pill for that folder
  await p.click(card);
  await p.waitForSelector(".modal");
  ok((await p.textContent(".modal-head h2")).trim() === "Bookmarks", "the popup is titled Bookmarks");
  const mdd = (label) => `.modal .dd[aria-label=${label}]`;
  await until(p, (s) => document.querySelector(s).textContent.trim() === "Chrome · Personal", mdd("Browser"), { what: "the default browser preselected" });
  ok((await p.textContent(mdd("Folder"))).trim() === "Bookmarks bar", "Folder starts at the Bookmarks bar");
  await p.click(mdd("Folder"));
  await p.waitForSelector(".popup .dd-list");
  const folders = await rows();
  ok(folders.join() === "Bookmarks bar,Recipes,Italian,Pasta,Work,Reading list,Other bookmarks,Mobile bookmarks", "the folder rows in tree order: " + folders.join());
  ok(!(await heads()), "the folder list has no headings");
  ok((await p.getAttribute(".popup [role=option]:has-text('Italian')", "title")) === "Recipes", "a sub folder's parent is its sub");
  await p.click(".popup [role=option]:has-text('Recipes')");
  await settled(p);
  await p.click(mdd("Folder"));
  await p.waitForSelector(".popup .dd-list");
  await shot(p, "2", "Browser and Folder", "bookmark-ring-2-ask.png");
  await p.keyboard.press("Escape");
  await p.click(".modal-foot .btn.primary:has-text('Add')");
  await settled(p);
  let q = await last();
  ok(q && q.label === "Recipes" && q.icon === "bookmark", "Add makes a Recipes pill with the bookmark icon: " + JSON.stringify(q));
  ok(q.steps.length === 1 && q.steps[0].type === "bookmarks" && q.steps[0].browser === "" && q.steps[0].folder === "bar/Recipes", "its step: " + JSON.stringify(q.steps));
  const recipesId = q.id;

  // 3. A drag drops the default browser's Bookmarks bar, nothing asked
  const ids = await p.evaluate(() => curRing().pills.map((x) => x.id));
  await dropAt(p, card, 0, -1);
  await settled(p);
  ok(!(await p.$(".modal")), "a drag asks nothing");
  q = await p.evaluate((ids) => curRing().pills.find((x) => !ids.includes(x.id)), ids);
  ok(q && q.label === "Bookmarks bar" && q.steps[0].type === "bookmarks" && q.steps[0].browser === "" && q.steps[0].folder === "bar", "a drag adds a Bookmarks bar pill: " + JSON.stringify(q));
  ok((await p.evaluate(() => ringOrder(curRing()).length)) === n0 + 2, "two pills added");
  const barId = q.id;

  // 4. The pane: its card's short is the folder; Browser lists each browser and The one in front; Folder follows Browser
  await p.evaluate((id) => openPill(id), recipesId);
  await p.waitForSelector(".pill-panel .step-sum");
  ok((await p.textContent(".ed-steps .step-sum .step-set")).trim() === "Recipes", "the card's short is the folder's title");
  await p.locator(".ed-steps > .steps > .step").first().locator(".step-main").first().click();
  const pdd = (label) => `.insp .step-body .dd[aria-label=${label}]`;
  await p.waitForSelector(pdd("Browser"));
  ok((await p.textContent(pdd("Browser"))).trim() === "Chrome · Personal" && (await p.textContent(pdd("Folder"))).trim() === "Recipes", "the pane shows the default browser and Recipes");
  ok((await p.textContent(".insp .ins-desc")).trim() === "Opens a bookmarks folder as a ring.", "the pane's description");
  await p.click(pdd("Browser"));
  await p.waitForSelector(".popup .dd-list");
  ok((await rows()).join() === "Chrome · Personal,Chrome · Work,Edge,Firefox,The one in front", "Browser rows: " + (await rows()).join());
  ok(!(await heads()), "the browser list has no headings");
  await p.keyboard.press("Escape");
  await pick(pdd("Browser"), "Firefox");
  const stepOf = () => p.evaluate((id) => pillById(id).steps[0], recipesId);
  ok((await stepOf()).browser === "firefox:abc123.default-release" && (await stepOf()).folder === "bar/Recipes", "picking Firefox stores its id, the folder kept");
  await p.click(pdd("Folder"));
  await p.waitForSelector(".popup .dd-list");
  ok((await rows()).includes("Bookmarks menu") && !(await rows()).includes("Mobile bookmarks"), "Firefox's own folders: " + (await rows()).join());
  await p.keyboard.press("Escape");
  await pick(pdd("Browser"), "The one in front");
  ok((await stepOf()).browser === "front", "The one in front stores front");
  ok((await p.textContent(pdd("Browser"))).trim() === "The one in front", "and shows it");
  await shot(p, "3", "Show bookmarks pane", "bookmark-ring-3-pane.png");

  // 5. Make an editable copy: the pill opens a new sub ring of the folder's first 10, in order; a folder is a folder pill
  const copy = ".insp .step-body button:has-text('Make an editable copy')";
  ok(await p.$(copy), "the pane has Make an editable copy");
  await p.click(copy);
  await until(p, (id) => pillById(id).steps[0].type === "ring", recipesId, { what: "the pill turned into a folder pill" });
  await settled(p);
  const c = await p.evaluate((id) => {
    const p = pillById(id), g = ringById(p.steps[0].ring), it = (q) => ({ label: q.label, steps: q.steps });
    const sub = g && ringOrder(g)[0], ig = sub && sub.steps[0].type === "ring" ? ringById(sub.steps[0].ring) : null;
    return { steps: p.steps, name: g && g.name, parent: g && (parentRing(g) || {}).id, pills: g ? ringOrder(g).map(it) : [], italian: ig && { name: ig.name, pills: ringOrder(ig).map(it) },
      pasta: ig && (() => { const ps = ringOrder(ig)[0]; const pg = ps && ps.steps[0].type === "ring" && ringById(ps.steps[0].ring); return pg && ringOrder(pg).map((x) => x.label); })() };
  }, recipesId);
  ok(c.steps.length === 1 && c.name === "Recipes" && c.parent === (await p.evaluate(() => curRing().id)), "the pill opens a new sub ring named Recipes: " + JSON.stringify([c.steps, c.name]));
  ok(c.pills.length === 10, "capped at 10 pills: " + c.pills.length);
  ok(c.pills[0].label === "Italian" && c.pills[0].steps[0].type === "ring", "the sub folder is a folder pill");
  const pages = ["Pancakes", "Banana bread", "Ramen", "Shakshuka", "Pad thai", "Falafel", "Chili", "Gazpacho", "Paella"];
  ok(c.pills.slice(1).map((x) => x.label).join() === pages.join(), "the pages in the browser's order: " + c.pills.map((x) => x.label).join());
  ok(c.pills.slice(1).every((x, i) => x.steps.length === 1 && x.steps[0].type === "open" && x.steps[0].url === `https://recipes.example/${i + 1}`), "each an Open a website pill");
  ok(c.italian && c.italian.name === "Italian" && c.italian.pills.map((x) => x.label).join() === "Pasta,Risotto,Tiramisu,Focaccia", "Italian's own sub ring: " + JSON.stringify(c.italian));
  ok(c.pasta && c.pasta.join() === "Carbonara,Cacio e pepe", "and Pasta's, a level deeper: " + JSON.stringify(c.pasta));
  ok(await p.$(".toast:has-text('3 didn’t fit')"), "the toast says how many didn't fit");
  await until(p, () => document.activeElement.matches(".insp .step-body .btn.sm"), null, { what: "focus on the new pane's Edit its pills" });   // it moves 60 ms after the pane renders
  await p.click(".undo-b");
  await settled(p);
  const back = await p.evaluate((id) => ({ step: pillById(id).steps[0], rings: S.settings.rings.length }), recipesId);
  ok(back.step.type === "bookmarks" && back.rings === rings0, "one Undo puts the step back and takes the copied rings away: " + JSON.stringify(back));
  // again, then its ring
  await p.locator(".ed-steps > .steps > .step").first().locator(".step-main").first().click();
  await p.click(copy);
  await until(p, (id) => pillById(id).steps[0].type === "ring", recipesId, { what: "the copy again" });
  await settled(p);
  await p.click(".insp .step-body button:has-text('Edit its pills')");
  await settled(p);
  ok((await p.evaluate(() => curRing().name)) === "Recipes", "Edit its pills shows the new ring");
  await shot(p, "4", "Editable copy", "bookmark-ring-4-copy.png");

  // 6. A failed copy: the shared toast, nothing changes
  await p.evaluate((id) => { window.rondellMock.bookmarkCopyError = "Chrome's bookmarks file couldn't be read"; openPill(id); }, barId);
  await p.waitForSelector(".pill-panel .step-sum");
  await p.locator(".ed-steps > .steps > .step").first().locator(".step-main").first().click();
  await p.click(copy);
  await p.waitForSelector(".toast:has-text(\"couldn't be read\")");
  ok((await p.evaluate((id) => pillById(id).steps[0].type, barId)) === "bookmarks", "an error changes nothing");

  // 7. A stale host's links: only http(s) become Open steps, their braces encoded (an Open url is a template that ShellExecutes)
  await p.evaluate(() => {
    window.rondellMock.bookmarkCopyError = "";
    const post = host.post;
    host.post = (m) => m.op !== "bookmarkCopy" ? post.call(host, m) : setTimeout(() => gotBookmarkCopy({ op: "bookmarkCopy", id: m.id, title: "Odd", items: [
      { title: "Search", url: "search-ms:query=x" }, { title: "File", url: "file:///C:/Windows/notepad.exe" },
      { title: "Ok", url: "https://ok.example/" }, { title: "Clip", url: "https://x.test/?c={clipboard}" }] }), 0);
  });
  await p.click(copy);
  await until(p, (id) => pillById(id).steps[0].type === "ring", barId, { what: "the odd copy" });
  const odd = await p.evaluate((id) => ringOrder(ringById(pillById(id).steps[0].ring)).map((q) => q.steps[0]), barId);
  ok(odd.length === 2 && odd.every((s) => s.type === "open") && odd[0].url === "https://ok.example/" && odd[1].url === "https://x.test/?c=%7Bclipboard%7D", "only web links, braces encoded: " + JSON.stringify(odd));

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`bookmarks: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
