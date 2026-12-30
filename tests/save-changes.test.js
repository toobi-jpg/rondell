// A ring and a pill's editor hold their edits until you leave them: Save / Don't save / Cancel, each place's own Undo
// (editor.js PLACES, askLeave), the close button and the page going away
// node tests/save-changes.test.js [out dir]  (-ring-undo.png, -pill-undo.png, save-bar-ring.png, -pill.png)
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const { settled, flushSave } = require("./lib/wait");
const out = process.argv[2] || path.join(__dirname, "out");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const { open, addPill } = settingsPage(browser, errors, out);
  // past the 400 ms autosave, every logged save read (allSaved would flush with pagehide, which keeps held edits)
  const allSaved = async (p) => { await settled(p); await p.waitForTimeout(600); await p.evaluate(() => 0); };
  const p = await open();
  const ringPills = () => p.$$eval(".ring-stage .rpill", (e) => e.map((x) => x.textContent.trim()));
  const textRing = (s) => s.rings.find((r) => r.id === "text");
  const savedWith = (test) => p.__saves.some((s) => test(s));
  const modal = async () => ((await p.$(".modal")) ? { title: await p.textContent(".modal h2"), btns: await p.$$eval(".modal-foot .btn", (b) => b.map((x) => x.textContent)) } : null);
  const answer = (label) => p.click(`.modal-foot .btn:text-is("${label}")`);
  // each screenshot gets a caption
  const shot = async (name, label) => {
    await p.mouse.move(0, 0);
    await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
    await p.evaluate((t) => { const d = document.createElement("div"); d.id = "shotLabel"; d.textContent = t; d.style.cssText = "position:fixed;left:12px;bottom:12px;z-index:99999;padding:4px 10px;border-radius:6px;background:#000c;color:#fff;font:600 13px sans-serif"; document.body.append(d); }, label);
    await p.screenshot({ path: path.join(out, name) });
    await p.evaluate(() => document.getElementById("shotLabel").remove());
  };

  // 1. The ring holds what you add: no save, no Saved; its own Undo sits left of the builder bar, none in the nav
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  const before = await ringPills();
  await addPill(p, "Translate");
  await allSaved(p);
  const added = (await ringPills()).find((t) => !before.includes(t));
  ok(added && !savedWith((s) => textRing(s).pills.length > before.length), "an added pill isn't saved while the ring is open: " + added);
  ok(!(await p.$("#undoBtn, .side-foot .undo-b")) && await p.isVisible(".rb-main > .undo-b"), "Undo is the ring's, in its canvas, not in the nav");
  const ub = await p.$eval(".rb-main > .undo-b", (u) => { const b = u.getBoundingClientRect(), c = u.parentElement.getBoundingClientRect(); return { left: b.left - c.left, foot: c.bottom - b.bottom, label: u.getAttribute("aria-label") }; });
  ok(ub.left === 16 && ub.foot === 16 && ub.label === "Undo", "it sits at the canvas's foot, left: " + JSON.stringify(ub));
  await shot("save-changes-ring-undo.png", "Undo in the ring");

  // 2. Leaving asks: Cancel stays, Don't save puts the ring back as it was, Save saves it
  await p.click("#nav .nav-b:has-text('Models')");
  let m = await modal();
  ok(m && m.title === "Save changes to “Text selected”?" && m.btns.join() === "Cancel,Don't save,Save", "leaving asks: " + JSON.stringify(m));
  await shot("save-changes-modal.png", "Save changes");
  await answer("Cancel");
  ok(!(await modal()) && (await ringPills()).includes(added), "Cancel: still on the ring, the pill still there");
  await p.click("#nav .nav-b:has-text('Models')");
  await answer("Don't save");
  await p.waitForSelector("#view .page:not(:has(.ring-stage))");
  await p.click("#nav .nav-b:has-text('Rings')");
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await allSaved(p);
  ok(!(await ringPills()).includes(added) && !savedWith((s) => textRing(s).pills.length > before.length), "Don't save: the ring as it was, nothing saved");
  ok(!(await p.isVisible(".rb-main > .undo-b")), "and nothing to undo");
  await addPill(p, "Translate");
  await p.click(".nav-rings .nav-ring:has-text('Nothing selected')");
  await answer("Save");
  await allSaved(p);
  ok(savedWith((s) => textRing(s).pills.some((x) => x.label === added)), "Save: saved, and the other ring opens");
  ok(!(await modal()), "nothing more to ask");

  // 3. A pill's editor: its own Undo; Back with changes asks; Don't save keeps the pill as it was
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await p.click(`.ring-stage .rpill:has-text('${added}')`);
  await p.waitForSelector("#pillName");
  ok(!(await p.isVisible(".ed-main > .undo-b")), "a pill opens with nothing to undo (the ring's history stays the ring's)");
  await p.fill("#pillName", "Renamed");
  await p.press("#pillName", "Tab");
  ok(await p.isVisible(".ed-main > .undo-b"), "its Undo shows once the pill changed");
  await shot("save-changes-pill-undo.png", "Undo in the pill editor");
  await p.click(".ed-main > .undo-b");
  ok((await p.inputValue("#pillName")) === added, "Undo puts the name back");
  await p.click(".ed-back");
  ok(!(await modal()), "back with nothing changed: no question");
  await p.waitForSelector(".ring-stage");
  await p.click(`.ring-stage .rpill:has-text('${added}')`);
  await p.fill("#pillName", "Renamed");
  await p.press("#pillName", "Tab");
  await p.click(".ed-back");
  m = await modal();
  ok(m && m.title === "Save changes to “Renamed”?", "Back asks about the pill: " + JSON.stringify(m));
  await answer("Don't save");
  await p.waitForSelector(".ring-stage");
  await allSaved(p);
  ok((await ringPills()).includes(added) && !(await ringPills()).includes("Renamed") && !savedWith((s) => textRing(s).pills.some((x) => x.label === "Renamed")), "Don't save: the pill as it was");

  // 4. Save from the pill, then the ring's Undo takes the pill's changes back in one step
  await p.click(`.ring-stage .rpill:has-text('${added}')`);
  await p.fill("#pillName", "Renamed");
  await p.press("#pillName", "Tab");
  await p.keyboard.press("Escape");
  await answer("Save");
  await p.waitForSelector(".ring-stage");
  await allSaved(p);
  ok(savedWith((s) => textRing(s).pills.some((x) => x.label === "Renamed")), "Save from the pill saves it");
  await p.click(".rb-main > .undo-b");
  ok((await ringPills()).includes(added) && !(await ringPills()).includes("Renamed"), "the ring's Undo takes the pill's changes back");
  await p.click("#nav .nav-b:has-text('Shortcuts')");
  ok((await modal()) && (await modal()).title === "Save changes to “Text selected”?", "and that is a change of the ring's");
  await answer("Save");
  await allSaved(p);
  ok(p.__saves.at(-1) && textRing(p.__saves.at(-1)).pills.some((x) => x.label === added), "saved back");

  // 5. Closing: a person's click on × asks; Rondell's Alt+F4 click (untrusted) and the page going away keep the edits
  await p.click("#nav .nav-b:has-text('Rings')");
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await p.click(`.ring-stage .rpill:has-text('${added}')`);
  await p.fill("#pillName", "Closed");
  await p.press("#pillName", "Tab");
  const closes = () => p.__logs.filter((l) => l === "[mock host] close").length;
  const c0 = closes();
  await p.click("#closeBtn");
  ok((await modal()) && closes() === c0, "× asks before it closes");
  await answer("Save");
  await allSaved(p);
  ok(closes() === c0 + 1 && savedWith((s) => textRing(s).pills.some((x) => x.label === "Closed")), "Save, then it closes");
  await p.fill("#pillName", "Alt F4");
  await p.press("#pillName", "Tab");
  await p.evaluate(() => document.getElementById("closeBtn").click());
  await allSaved(p);
  ok(!(await modal()) && closes() === c0 + 2 && savedWith((s) => textRing(s).pills.some((x) => x.label === "Alt F4")), "Alt+F4's click keeps the changes and closes");
  await p.fill("#pillName", "Hidden");
  await p.press("#pillName", "Tab");
  await flushSave(p);
  await allSaved(p);
  ok(savedWith((s) => textRing(s).pills.some((x) => x.label === "Hidden")), "the page going away keeps them too");

  // 5b. Deleting a ring is saved at once; its toast's Undo brings it back (the ring's Undo history went with it)
  await p.click(".ed-back");
  await p.click(".nav-rings .nav-ring:has-text('Nothing selected')");
  if (await modal()) await answer("Save");
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.click(".lk-ring button:has-text('Delete')");
  await p.click(".modal-foot .btn:has-text('Delete ring')");
  await allSaved(p);
  ok(!(await p.$(".nav-rings .nav-ring:has-text('Nothing selected')")) && p.__saves.at(-1).rings.every((r) => r.name !== "Nothing selected"), "a deleted ring is saved gone");
  await p.click(".toast:has-text('Deleted') .btn:has-text('Undo')");
  await allSaved(p);
  ok(await p.$(".nav-rings .nav-ring:has-text('Nothing selected')") && p.__saves.at(-1).rings.some((r) => r.name === "Nothing selected"), "its toast's Undo brings it back, saved");

  // 5c. Discard and Save in the canvas's bottom right corner: shown only while the ring or pill holds changes; they go through the same
  // save as the modal (Discard = Don't save, Save = Save) and hide again
  const barGeom = (wrap) => p.$eval(wrap + " > .save-bar", (s, wrap) => {
    const b = s.getBoundingClientRect(), box = document.querySelector(wrap).getBoundingClientRect();
    return { right: box.right - b.right, foot: box.bottom - b.bottom, inBox: b.left >= box.left && b.right <= box.right && b.top >= box.top && b.bottom <= box.bottom, inView: b.right <= innerWidth && b.bottom <= innerHeight,
      btns: [...s.querySelectorAll(".btn")].map((x) => x.textContent + (x.classList.contains("primary") ? "*" : "")).join(), label: s.getAttribute("aria-label") };
  }, wrap);
  // From the window's 1360 x 900 down to the 900 x 552 minimum: Discard and Save keep 8 px clear of Undo and the quick tap,
  // in the window and on top
  const SIZES = [[1360, 900], [1076, 700], [1036, 700], [900, 552]];
  const barFits = async (wrap) => {
    const fails = [];
    for (const [w, hgt] of SIZES) {
      await p.setViewportSize({ width: w, height: hgt });
      await settled(p);
      fails.push(...await p.$eval(wrap + " > .save-bar", (s, at) => {
        document.querySelectorAll(".toast").forEach((t) => t.remove());   // a passing toast isn't the layout
        s.scrollIntoView({ block: "nearest" });   // (a narrow window stacks the page, which then scrolls)
        const R = (e) => e.getBoundingClientRect(), near = [...s.parentNode.querySelectorAll(":scope > .undo-b:not([hidden]), :scope > .tap-slot > *")].map((e) => [e.className.split(" ")[0], R(e)]);
        const apart = (a, b) => Math.max(b.left - a.right, a.left - b.right, b.top - a.bottom, a.top - b.bottom);
        return [...s.querySelectorAll(".btn")].flatMap((x) => {
          const b = R(x), f = [], top = document.elementFromPoint((b.left + b.right) / 2, (b.top + b.bottom) / 2);
          for (const [o, r] of near) if (apart(b, r) < 8) f.push(`${at}: ${x.textContent} within ${Math.round(apart(b, r))} px of ${o}`);
          if (b.left < 0 || b.top < 0 || b.right > innerWidth || b.bottom > innerHeight) f.push(`${at}: ${x.textContent} outside the window`);
          else if (!x.contains(top)) f.push(`${at}: ${x.textContent} covered or clipped`);
          return f;
        });
      }, `${wrap} at ${w}x${hgt}`));
    }
    await p.setViewportSize({ width: 1160, height: 760 });
    await settled(p);
    return fails;
  };
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  if (await modal()) await answer("Save");
  ok(!(await p.isVisible(".save-bar")), "a ring with nothing held shows no Save");
  const t0 = await ringPills();
  await addPill(p, "Translate");
  ok(await p.isVisible(".save-bar"), "a change shows Discard and Save");
  let sb = await barGeom(".rb-main");
  ok(sb.btns === "Discard,Save*" && Math.abs(sb.right - 16) < 1 && Math.abs(sb.foot - 15) < 1 && sb.inBox && sb.inView, "in the canvas's bottom right corner, Save the primary: " + JSON.stringify(sb));
  let fits = await barFits(".rb-main");
  ok(!fits.length, "the ring's pair clear of Undo and the quick tap at every size: " + fits.join("; "));
  await shot("save-bar-ring.png", "Discard and Save in the ring");
  await p.click(".save-bar .btn:text-is('Discard')");
  await allSaved(p);
  ok((await ringPills()).join() === t0.join() && !(await p.isVisible(".save-bar")) && !savedWith((s) => textRing(s).pills.length > t0.length), "Discard: the ring as it was, nothing saved, the pair gone");
  await addPill(p, "Translate");
  const t1 = (await ringPills()).find((x) => !t0.includes(x));
  p.__saves.length = 0;
  await p.click(".save-bar .btn:text-is('Save')");
  await allSaved(p);
  ok(savedWith((s) => textRing(s).pills.some((x) => x.label === t1)) && !(await p.isVisible(".save-bar")), "Save: saved, the pair gone");
  await p.click(`.ring-stage .rpill:has-text('${t1}') >> nth=0`);
  await p.waitForSelector("#pillName");
  ok(!(await p.isVisible(".save-bar")), "the pill opens with nothing to save");
  await p.fill("#pillName", "Bar saved");
  await p.press("#pillName", "Tab");
  sb = await barGeom(".ed-main");
  ok(await p.isVisible(".save-bar") && sb.btns === "Discard,Save*" && Math.abs(sb.right - 16) < 1 && Math.abs(sb.foot - 15) < 1 && sb.inBox && sb.inView, "a pill's change shows them in its canvas's corner too: " + JSON.stringify(sb));
  fits = await barFits(".ed-main");
  ok(!fits.length, "the pill's pair clear of Undo at every size: " + fits.join("; "));
  await shot("save-bar-pill.png", "Discard and Save in the action editor");
  await p.click(".save-bar .btn:text-is('Save')");
  await allSaved(p);
  ok(savedWith((s) => textRing(s).pills.some((x) => x.label === "Bar saved")) && !(await p.isVisible(".save-bar")), "Save from the pill: saved, the pair gone");
  await p.click(".ed-back");
  ok(!(await modal()), "and leaving asks nothing");
  await p.waitForSelector(".ring-stage");
  // Discard is one Undo away; a ring change then a pill's Discard leaves nothing to ask about or bring back
  const t2 = await ringPills();
  await addPill(p, "Translate");
  await p.click(".save-bar .btn:text-is('Discard')");
  await p.click(".rb-main > .undo-b");
  ok((await ringPills()).length === t2.length + 1 && await p.isVisible(".save-bar"), "Undo after Discard brings the discarded pill back, unsaved");
  await p.click(`.ring-stage .rpill:has-text('Bar saved') >> nth=0`);
  await p.waitForSelector("#pillName");
  await p.fill("#pillName", "Dropped");
  await p.press("#pillName", "Tab");
  await p.click(".save-bar .btn:text-is('Discard')");
  ok((await p.inputValue("#pillName")) === "Bar saved" && !(await p.isVisible(".save-bar")), "Discard in the pill: its name and the ring's unsaved pill both go");
  await p.click(".ed-back");
  ok(!(await modal()), "Back after Discard asks nothing");
  await p.waitForSelector(".ring-stage");
  await allSaved(p);
  ok((await ringPills()).join() === t2.join() && !(await p.isVisible(".save-bar")), "and the ring is as saved: " + (await ringPills()));

  // 6. Outside a ring there is no Undo, and Ctrl+Z does nothing
  await p.click("#nav .nav-b:has-text('Shortcuts')");
  ok(!(await modal()) && !(await p.$(".undo-b")), "Shortcuts: no Undo");
  await settled(p);

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`save-changes: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
