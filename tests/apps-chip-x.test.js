// The Opens when pane's apps chips (rings.js appsClearable): a rule's Only in and the ring's Not in chip, with apps set,
// have a round × beside them, shown on hover or keyboard focus; a click clears the chip's apps (Any app / None) as one
// Undo step and focus goes back to the chip. Clear of the chip, the remove-rule × and the pane's edge.
// node tests/apps-chip-x.test.js [out dir]  (-focus.png)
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
  const { open } = settingsPage(browser, errors, out);
  // (Text: its stock rule only in Chrome, a words rule with no apps, a words rule in Chrome (its line full), never in Steam)
  const set = settingsPage.stock();
  set.rings.find((g) => g.id === "text").notApps = ["steam.exe"];
  const i = set.rules.findIndex((r) => r.id === "rule_text");
  set.rules[i].apps = ["chrome.exe"];
  set.rules.splice(i + 1, 0, { id: "r_words", when: "contains", values: ["todo"], ring: "text" },
    { id: "r_web", when: "contains", values: ["invoice"], apps: ["chrome.exe"], ring: "text" });
  const p = await open({ settings: set });
  await p.click('#nav .nav-ring[data-key="ring:text"]');
  await p.click(".when-edit");
  await settled(p);
  // three rules that can match: each starts closed; its line opens its rows
  const openRule = async (id) => { const l = `.when-rule[data-rule='${id}'] .when-sum`; if ((await p.getAttribute(l, "aria-expanded")) !== "true") { await p.click(l); await settled(p); } };
  for (const id of ["rule_text", "r_words", "r_web"]) await openRule(id);

  const only = ".when-rule[data-rule='rule_text'] .apps-b", onlyX = ".when-rule[data-rule='rule_text'] .apps-x";
  const notIn = ".when-pane .when-not > .c > .apps-c > .apps-b", notX = ".when-pane .when-not > .c > .apps-c > .apps-x";   // (Not in: its own row in its own card)
  const web = ".when-rule[data-rule='r_web'] .apps-b", webX = ".when-rule[data-rule='r_web'] .apps-x";
  const sentence = () => p.textContent(".when .when-t");
  // what's under a point just inside the chip's edge (on the × side): the chip, never the ×
  const edgeHit = (chip, side) => p.$eval(chip, (c, side) => { c.scrollIntoView({ block: "center" }); const r = c.getBoundingClientRect();
    const e = document.elementFromPoint(side === "left" ? r.left + 1 : r.right - 1, r.top + r.height / 2); return !!e && e.closest(".apps-b") === c; }, side);
  const shown = (sel) => p.$eval(sel, (e) => getComputedStyle(e).opacity);
  const waitOp = (sel, v) => p.waitForFunction(([s, v]) => { const e = document.querySelector(s); return e && getComputedStyle(e).opacity === v; }, [sel, v], { timeout: 3000 }).then(() => true, () => false);
  const ruleOf = (id) => p.evaluate((id) => S.settings.rules.find((r) => r.id === id), id);
  const ring = () => p.evaluate(() => S.settings.rings.find((g) => g.id === "text"));

  // 1. At rest: a × before each chip with apps, invisible, named; none on the chip with no apps
  await p.mouse.move(0, 0);
  ok((await shown(onlyX)) === "0" && (await shown(notX)) === "0", "the × is hidden at rest");
  ok((await p.getAttribute(onlyX, "aria-label")) === "Clear apps" && (await p.getAttribute(notX, "aria-label")) === "Clear Not in apps", "each × is named");
  ok(await p.$eval(onlyX, (e) => e.matches(".icon-btn.round") && e.nextElementSibling.matches(".apps-b") && !e.previousElementSibling), "the shared round icon button, right before its chip (it leads, as Not in's does)");
  ok(!(await p.$(".when-rule[data-rule='r_words'] .apps-x")), "no × on a chip with no apps");

  // 2. Layout: clear of the chip, the remove-rule ×, and inside the pane, for both
  // (three open rules make the pane scroll: the × is scrolled into view first, so "inside" is about its edges)
  const geo = (chip, x) => p.evaluate(([c, x]) => {
    document.querySelector(x).scrollIntoView({ block: "center" });
    const r = (e) => e.getBoundingClientRect(), hit = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
    const xe = document.querySelector(x), xr = r(xe), pane = r(document.querySelector(".when-pane .wp"));
    const rm = xe.closest(".when-rule") && xe.closest(".when-rule").querySelector(".when-x");
    return { chip: hit(xr, r(document.querySelector(c))), rm: rm ? hit(xr, r(rm)) : false, hasRm: !!rm,
      inside: xr.left >= pane.left && xr.right <= pane.right && xr.top >= pane.top && xr.bottom <= pane.bottom, w: xr.width };
  }, [chip, x]);
  let g = await geo(only, onlyX);
  ok(g.hasRm && !g.chip && !g.rm && g.inside && g.w === 24, "Only in ×: 24 px, clear of the chip and the remove-rule ×, inside the pane: " + JSON.stringify(g));
  g = await geo(notIn, notX);
  ok(!g.chip && g.inside, "Not in ×: clear of the chip, inside the pane: " + JSON.stringify(g));
  const edges = await p.evaluate(([c, x]) => ({ chip: document.querySelector(c).getBoundingClientRect().right, x: document.querySelector(x).getBoundingClientRect().right,
    row: document.querySelector(".when-pane .when-not > .c").getBoundingClientRect().right }), [notIn, notX]);
  ok(Math.abs(edges.chip - edges.row) <= 1 && edges.x < edges.chip, "Not in's × leads; the chip stays flush right in its row: " + JSON.stringify(edges));
  const redges = await p.evaluate(([c, x]) => ({ chip: document.querySelector(c).getBoundingClientRect().right, x: document.querySelector(x).getBoundingClientRect().right,
    row: document.querySelector(c).closest(".when-app").querySelector(":scope > .c").getBoundingClientRect().right, not: document.querySelector(".when-pane .when-not > .c").getBoundingClientRect().right }), [only, onlyX]);
  ok(Math.abs(redges.chip - redges.row) <= 1 && Math.abs(redges.chip - redges.not) <= 1 && redges.x < redges.chip, "the rule's × leads too; its chip stays flush right in its App row, in line with Not in's: " + JSON.stringify(redges));
  // a "Text with words" rule's App row: the × stays beside its chip, on its row, no row of its own
  const w = await p.evaluate(([c, x]) => {
    const cr = document.querySelector(c).getBoundingClientRect(), xe = document.querySelector(x), xr = xe.getBoundingClientRect(), lr = xe.closest(".when-app").getBoundingClientRect();
    return { gap: cr.left - xr.right, dy: Math.abs((xr.top + xr.bottom) / 2 - (cr.top + cr.bottom) / 2), below: lr.bottom - Math.max(cr.bottom, xr.bottom) };
  }, [web, webX]);
  ok(w.gap > 0 && w.gap <= 8 && w.dy < 1 && w.below <= 12, "the words rule's × sits right beside its chip, left of it, on its row: " + JSON.stringify(w));
  ok((await edgeHit(only, "left")) && (await edgeHit(notIn, "left")), "the chip's edge by the × is the chip's at rest");
  await p.hover(onlyX);
  await waitOp(onlyX, "1");
  await p.hover(notX);
  await waitOp(notX, "1");
  await p.waitForTimeout(400);   // (the hover scale's spring)
  ok(await edgeHit(notIn, "left"), "the Not in chip's left edge is still the chip's with its × hovered (scaled)");
  await p.hover(onlyX);
  await p.waitForTimeout(400);
  ok(await edgeHit(only, "left"), "the rule chip's left edge is still the chip's with its × hovered (scaled)");

  // 3. Hover shows it, with no layout shift
  const before = await p.$eval(only, (e) => JSON.stringify(e.getBoundingClientRect()));
  await p.hover(only);
  ok(await waitOp(onlyX, "1"), "hovering the chip shows its ×");
  ok((await p.$eval(only, (e) => JSON.stringify(e.getBoundingClientRect()))) === before, "the reveal moves nothing");
  await p.hover(onlyX);
  ok(await waitOp(onlyX, "1"), "the pointer on the × keeps it shown");
  await p.hover(notIn);
  ok(await waitOp(notX, "1"), "hovering the Not in chip shows its leading ×");
  await p.locator(".when-pane").screenshot({ path: path.join(out, "apps-chip-x-notin.png") });
  await p.hover(web);
  ok(await waitOp(webX, "1"), "hovering the words rule's chip shows its ×");
  await p.locator(".when-pane").screenshot({ path: path.join(out, "apps-chip-x-words.png") });
  await p.hover(only);
  await waitOp(onlyX, "1");
  await p.screenshot({ path: path.join(out, "apps-chip-x-hover.png") });

  // 4. Keyboard: Tab from the rule's remove × (end of its Selected row) reaches the leading × (shown), then the chip
  // (× still shown); Shift+Tab goes back to the ×
  await p.mouse.move(0, 0);
  await waitOp(onlyX, "0");
  await p.focus(".when-rule[data-rule='rule_text'] .when-x");
  await p.keyboard.press("Tab");
  ok(await p.$eval(onlyX, (e) => e === document.activeElement), "Tab reaches the ×, the App row's first control");
  ok(await waitOp(onlyX, "1"), "the focused × is shown");
  await p.keyboard.press("Tab");
  ok(await p.$eval(only, (e) => e === document.activeElement), "the next Tab reaches the chip");
  ok(await waitOp(onlyX, "1"), "a focused chip shows its ×");
  await p.keyboard.press("Shift+Tab");
  ok(await p.$eval(onlyX, (e) => e === document.activeElement), "Shift+Tab goes back to the ×");
  ok(await p.$eval(onlyX, (e) => getComputedStyle(e).outlineStyle !== "none"), "the focused × has its focus ring");
  await p.screenshot({ path: path.join(out, "apps-chip-x-focus.png") });

  // 5. Enter clears Only in: Any app, no apps in the rule, × gone, focus on the chip, the card's sentence follows
  ok(/^Opens when any text in chrome,/.test(await sentence()), "the sentence names Chrome first: " + (await sentence()));
  await p.keyboard.press("Enter");
  await settled(p);
  ok((await p.textContent(only)) === "Any app", "the chip reads Any app");
  ok(!("apps" in (await ruleOf("rule_text"))), "the rule has no apps");
  ok(!(await p.$(onlyX)), "the × is gone");
  ok(await p.$eval(only, (e) => e === document.activeElement), "focus is back on the chip");
  ok(/^Opens when any text,/.test(await sentence()), "the sentence drops it: " + (await sentence()));

  // 6. A click clears Not in: None, no notApps
  await p.hover(notIn);
  await waitOp(notX, "1");
  await p.click(notX);
  await settled(p);
  ok((await p.textContent(notIn)) === "None" && !("notApps" in (await ring())) && !(await p.$(notX)), "Not in reads None, the ring has no notApps, no ×");
  ok(await p.$eval(notIn, (e) => e === document.activeElement), "focus is back on the Not in chip");

  // 7. Undo, one step each: Not in back, then Only in back
  await p.click(".undo-b");
  await settled(p);
  ok(((await ring()).notApps || []).join() === "steam.exe" && ((await ruleOf("rule_text")).apps || []).length === 0, "the first Undo brings Not in back only");
  await p.click(".undo-b");
  await settled(p);
  ok(((await ruleOf("rule_text")).apps || []).join() === "chrome.exe", "the second Undo brings Only in back");
  if (!(await p.$(".when-pane"))) { await p.click(".when-edit"); await settled(p); }
  await openRule("rule_text");
  ok((await p.textContent(only)) === "chrome" && !!(await p.$(onlyX)) && (await p.textContent(notIn)) === "steam" && !!(await p.$(notX)), "the chips and their × are back");

  // 8. Picking apps adds the ×; the picker's reset takes it away
  await openRule("r_words");
  await p.click(".when-rule[data-rule='r_words'] .apps-b");
  await p.click(".popup .dd-list .opt:has-text('Outlook')");
  ok(!!(await p.$(".when-rule[data-rule='r_words'] .apps-x")), "a picked app adds the ×");
  await p.click(".popup .opt.foot:has-text('Any app')");
  await settled(p);
  ok(!(await p.$(".when-rule[data-rule='r_words'] .apps-x")), "Any app takes it away");

  // 9. Not in through its picker: cleared, then an app picked, the × comes back left of the chip
  await p.hover(notIn);
  await waitOp(notX, "1");
  await p.click(notX);
  await settled(p);
  await p.click(notIn);
  await p.click(".popup .dd-list .opt:has-text('chrome')");
  ok(await p.$eval(notX, (x) => x.nextElementSibling && x.nextElementSibling.matches(".apps-b") && !x.previousElementSibling), "a picked Not in app brings its × back, left of the chip");
  await p.keyboard.press("Escape");
  await settled(p);

  // 10. A clear right after typing (inside Undo's 700 ms merge) is still its own Undo step
  await openRule("r_words");
  await openRule("r_web");
  await p.fill(".when-rule[data-rule='r_words'] .when-field:not(.when-site) .ci-in", "draft");
  await p.press(".when-rule[data-rule='r_words'] .when-field:not(.when-site) .ci-in", "Enter");
  await p.hover(web);
  await p.click(webX);
  ok(!("apps" in (await ruleOf("r_web"))) && (await ruleOf("r_words")).values.join() === "todo,draft", "typed, then cleared");
  await p.click(".undo-b");
  await settled(p);
  ok(((await ruleOf("r_web")).apps || []).join() === "chrome.exe" && (await ruleOf("r_words")).values.join() === "todo,draft", "one Undo brings the apps back and keeps the typing");

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`apps-chip-x: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
