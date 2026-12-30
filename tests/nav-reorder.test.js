// Ordering rings by dragging their rows up or down the left nav (shell.js navReorder, navMoveTo, navMoveKey): a drop is the
// trigger pane's Order Earlier / Later pressed until the ring is there (one Undo); a line marks the gap; sub rings go with
// their parent; Alt+Up / Down move the focused row; Escape cancels; past the nav the drag goes onto the ring as before.
// node tests/nav-reorder.test.js [out dir]  (-after.png)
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
  const { open, dropAt } = settingsPage(browser, errors, out);
  // stock: File selected, Text selected, Nothing selected (rules in that order); Programs is Nothing selected's sub ring.
  // A fourth ring with a contains rule before the catch-alls makes the order longer.
  const set = settingsPage.stock();
  set.rings.push({ id: "todo", name: "Todo", tap: "ring", pills: [] });
  set.rules.splice(1, 0, { id: "rule_todo", when: "contains", values: ["todo"], ring: "todo" });
  const p = await open({ settings: set }, false, { clock: true });
  const row = (name) => `#nav .nav-ring:has(.nl:text-is('${name}'))`;
  const navNames = () => p.$$eval("#nav .nav-rings .nav-ring .nl", (e) => e.map((x) => x.textContent));
  const state = () => p.evaluate(() => JSON.stringify([S.settings.rings.map((g) => g.id), S.settings.rules.map((r) => r.id)]));
  const tick = () => p.clock.runFor(80);   // frames run, and the eaten click's 80 ms pass
  const box = (sel) => p.locator(sel).boundingBox();
  const grab = async (name) => { const b = await box(row(name)); await p.mouse.move(b.x + 60, b.y + b.height / 2); await p.mouse.down(); await p.mouse.move(b.x + 60, b.y + b.height / 2 - 8, { steps: 2 }); };
  const line = () => p.evaluate(() => { const l = document.querySelector("#nav .nav-drop"); if (!l) return null; const r = l.getBoundingClientRect(); return { y: r.top + r.height / 2, o: getComputedStyle(l).opacity, h: r.height }; });

  await p.click(row("Text selected"));
  await settled(p);
  const s0 = await state(), names0 = await navNames();
  ok(names0.join() === "File selected,Todo,Text selected,Nothing selected,Programs", "the nav as the rules order it: " + names0.join());

  // 1. Drag the 3rd (Text selected) above the 1st: the line shows in the gap above File selected, the row dims
  await grab("Text selected");
  const top = await box(row("File selected"));
  await p.mouse.move(top.x + 60, top.y + 6, { steps: 6 });
  await tick();
  let l = await line();
  ok(l && l.o === "1" && l.h === 2 && Math.abs(l.y - (top.y - 1)) < 2, "mid-drag a 2 px line shows in the gap above File selected: " + JSON.stringify([l, top.y]));
  ok(await p.$eval(row("Text selected"), (e) => e.classList.contains("lifted")), "the dragged row dims");
  ok((await state()) === s0, "nothing changes before the drop");
  await p.screenshot({ path: path.join(out, "nav-reorder-drag.png") });
  // over its own gaps the line hides (the drop would change nothing)
  const own = await box(row("Text selected"));
  await p.mouse.move(own.x + 60, own.y + own.height / 2, { steps: 3 });
  await tick();
  ok((await line()).o === "0", "over its own place no line shows");
  await p.mouse.move(top.x + 60, top.y + 6, { steps: 3 });
  await p.mouse.up();
  await tick();
  await settled(p);
  ok(!(await p.$("#nav .nav-drop")) && !(await p.$("#nav .nav-ring.lifted")), "after the drop the line and the dim go");
  ok((await navNames()).join() === "Text selected,File selected,Todo,Nothing selected,Programs", "Text selected is first: " + (await navNames()).join());
  ok((await p.textContent(".rb-title")) === "Text selected", "the click after the drop is eaten (the shown ring stays)");
  const dragged = await state();
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "nav-reorder-after.png") });

  // 2. One Undo puts it back; Earlier twice in the trigger pane gives exactly the dragged order
  await p.click(".undo-b");
  await tick();
  await settled(p);
  ok((await state()) === s0 && (await navNames()).join() === names0.join(), "one Undo restores the order");
  await p.click(".when-edit");
  await p.click(".when-up");
  await p.click(".when-up");
  await settled(p);
  ok((await state()) === dragged, "the drop equals Order's Earlier pressed twice: " + (await state()) + " vs " + dragged);
  await p.click(".undo-b");   // (the two clicks fall in one Undo: the page's clock holds its window open)
  await tick();
  await settled(p);
  ok((await state()) === s0, "back to the stock order");
  await p.keyboard.press("Escape");   // (the pane closes)
  await settled(p);

  // 3. A parent moves with its sub ring; the sub ring isn't ordered itself (its drag in the nav marks no gap)
  await grab("Nothing selected");
  await p.mouse.move(top.x + 60, top.y + 6, { steps: 6 });
  await p.mouse.up();
  await tick();
  await settled(p);
  const nn = await navNames();
  ok(nn.join() === "Nothing selected,Programs,File selected,Todo,Text selected", "Nothing selected moves first, Programs under it: " + nn.join());
  ok((await p.textContent(".rb-title")) === "Text selected", "the click after dropping a ring that isn't shown is eaten (it isn't opened)");
  ok(await p.$eval(row("Programs"), (e) => e.classList.contains("sub")) && (await p.evaluate(() => ringTree().find((t) => t.g.id === "programs").depth)) === 1, "Programs is still its sub ring");
  const s1 = await state();
  await grab("Programs");
  const fs1 = await box(row("Todo"));
  await p.mouse.move(fs1.x + 60, fs1.y + fs1.height - 4, { steps: 6 });
  await tick();
  ok(!(await p.$("#nav .nav-drop")), "a sub ring's drag in the nav shows no line");
  await p.mouse.up();
  await tick();
  await settled(p);
  ok((await state()) === s1, "and changes no order");
  await p.click(".undo-b");
  await tick();
  await settled(p);
  ok((await state()) === s0, "Undo puts Nothing selected back");

  // 4. Escape mid-drag: nothing changes, and the release isn't a click
  await grab("Todo");
  await p.mouse.move(top.x + 60, top.y + 6, { steps: 6 });
  await tick();
  ok(await p.$("#nav .nav-drop"), "the line shows");
  await p.keyboard.press("Escape");
  ok(!(await p.$("#nav .nav-drop")) && !(await p.$("#nav .nav-ring.lifted")), "Escape takes the line and the dim away");
  await p.mouse.up();
  await tick();
  await settled(p);
  ok((await state()) === s0 && (await p.textContent(".rb-title")) === "Text selected", "and nothing changes (Todo isn't opened)");

  // 5. Alt+Down / Alt+Up on a focused row: one place each, focus stays on the row, the place is said
  await p.focus(row("File selected"));
  await p.keyboard.press("Alt+ArrowDown");
  await tick();
  await settled(p);
  ok((await navNames()).join() === "Todo,File selected,Text selected,Nothing selected,Programs", "Alt+Down moves it one place: " + (await navNames()).join());
  ok(await p.$eval(row("File selected"), (e) => e === document.activeElement), "focus stays on its row");
  ok((await p.textContent("#live")) === "File selected, 2 of 4", "and says where it is: " + (await p.textContent("#live")));
  await p.keyboard.press("Alt+ArrowUp");
  await tick();
  await settled(p);
  ok((await state()) === s0 && (await p.$eval(row("File selected"), (e) => e === document.activeElement)), "Alt+Up moves it back, focus kept");
  await p.keyboard.press("Alt+ArrowUp");
  await tick();
  ok((await state()) === s0 && (await p.$eval(row("File selected"), (e) => e === document.activeElement)), "at the top Alt+Up does nothing and keeps focus");
  await p.focus(row("Programs"));
  await p.keyboard.press("Alt+ArrowUp");
  await tick();
  ok((await state()) === s0 && (await p.$eval(row("Programs"), (e) => e === document.activeElement)), "a sub ring doesn't move by keys (and focus doesn't wander)");

  // 5b. After an Undo the rows (not rebuilt when only rules changed) hold old ring objects: keys and drags still work, no hang
  const inTime = (pr, what) => Promise.race([pr, new Promise((_, no) => setTimeout(() => no(new Error("hung: " + what)), 5000))]);
  await p.clock.runFor(800);   // (the keys' Undo step closes: the edit is one of its own)
  await p.evaluate(() => { S.settings.rules.find((r) => r.id === "rule_todo").values = ["todo", "later"]; touch(); });
  await p.click(".undo-b");
  await tick();
  await settled(p);
  ok((await state()) === s0, "the rule edit is undone");
  await p.focus(row("Todo"));
  await inTime(p.keyboard.press("Alt+ArrowDown"), "Alt+Down after Undo");
  await tick();
  await inTime(settled(p), "settling after Alt+Down");
  ok((await navNames()).join() === "File selected,Text selected,Todo,Nothing selected,Programs", "after Undo Alt+Down still moves Todo one place: " + (await navNames()).join());
  ok((await p.textContent("#live")) === "Todo, 3 of 4", "and says where: " + (await p.textContent("#live")));
  await p.click(".undo-b");
  await tick();
  await settled(p);
  ok((await state()) === s0, "Undo takes the move back");
  await inTime((async () => { await grab("Todo"); await p.mouse.move(top.x + 60, top.y + 6, { steps: 6 }); await p.mouse.up(); await tick(); await settled(p); })(), "a drag after Undo");
  ok((await navNames()).join() === "Todo,File selected,Text selected,Nothing selected,Programs", "after Undo a drag still moves Todo: " + (await navNames()).join());
  await p.click(".undo-b");
  await tick();
  await settled(p);
  ok((await state()) === s0, "Undo puts it back");

  // 5c. Interleaved rules (files, todo, text, todo2, nothing): Later takes File selected past Todo's last rule, after Text
  // selected, so the gap between Todo and Text selected isn't a place: the line snaps to the one past Text selected
  await p.evaluate(() => { S.settings.rules.splice(S.settings.rules.findIndex((r) => r.ring === "text") + 1, 0, normRule({ id: "rule_todo2", when: "contains", values: ["later"], ring: "todo" })); touch(); });
  await settled(p);
  const s2 = await state();
  await grab("File selected");
  const tx = await box(row("Text selected")), nx = await box(row("Nothing selected"));
  await p.mouse.move(tx.x + 60, tx.y + 4, { steps: 6 });
  await tick();
  l = await line();
  ok(l && l.o === "1" && Math.abs(l.y - (tx.y + tx.height + nx.y) / 2) < 2, "the line snaps to the gap past Text selected: " + JSON.stringify([l, tx, nx]));
  await p.mouse.up();
  await tick();
  await settled(p);
  ok((await navNames()).join() === "Todo,Text selected,File selected,Nothing selected,Programs", "and the drop lands where it showed: " + (await navNames()).join());
  await p.click(".undo-b");
  await tick();
  await settled(p);
  ok((await state()) === s2, "Undo puts it back");
  await p.evaluate(() => { S.settings.rules = S.settings.rules.filter((r) => r.id !== "rule_todo2"); touch(); });
  await settled(p);
  ok((await state()) === s0, "the extra rule goes");

  // 6. Past the nav onto the ring: the drag goes on as before and the drop asks Copy here / Link here
  await dropAt(p, row("File selected"), 0, -1);
  await p.waitForSelector(".popup [role=menu]");
  const items = await p.$$eval(".popup [role=menuitem]", (e) => e.map((x) => x.textContent.trim()));
  ok(items.join() === "Copy here,Link here", "a nav ring dropped on the ring asks Copy here or Link here: " + items.join());
  ok(!(await p.$("#nav .nav-drop")), "no line once it left the nav");
  await p.keyboard.press("Escape");
  await settled(p);
  ok((await state()) === s0 && !(await p.$(".float")), "Escape there adds nothing and keeps the order");

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`nav-reorder: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
