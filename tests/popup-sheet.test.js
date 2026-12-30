// Every popup is the docked sheet (openModal, controls.js): the panels' material, no ×, at the control that asked. Its
// closing button lands on the control, or it sits beside the control's panel with the control lit, or it's centred; it fits
// the smallest window, and Escape and Tab still work. node tests/popup-sheet.test.js
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const root = path.join(__dirname, "..");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const J = JSON.stringify;

// Each call's own text, from its name to its closing bracket (strings and templates may hold brackets, so they're skipped)
function callsOf(src, name) {
  const out = [];
  for (const m of src.matchAll(new RegExp(`(?<![\\w.])(?<!function )${name}\\(`, "g"))) {
    let d = 0, i = m.index + name.length, quote = null;
    for (; i < src.length; i++) {
      const c = src[i];
      if (quote) { if (c === "\\") i++; else if (c === quote) quote = null; continue; }
      if (c === "'" || c === '"' || c === "`") quote = c;
      else if ("([{".includes(c)) d++;
      else if (")]}".includes(c) && --d === 0) break;
    }
    out.push(src.slice(m.index, i + 1));
  }
  return out;
}

const center = (r) => [r.x + r.width / 2, r.y + r.height / 2];
const box = (p, sel) => p.$eval(sel, (e) => { const r = e.getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height, right: r.right, bottom: r.bottom }; });
const gone = (p) => p.waitForSelector(".backdrop", { state: "detached" });
const focused = (p) => p.evaluate(() => document.activeElement.textContent.trim());
const settle = (p) => p.waitForTimeout(60);   // the 30 ms before focus lands, a frame for the observer
const PASTE = ".sh-foot .btn:has-text('Paste')";
const RISKY = { rondellPill: 3, pill: { label: "Notes", input: "none", steps: [{ type: "run", program: "notepad.exe" }, { type: "keys", keys: "^v" }] }, models: [] };

(async () => {
  // Every call names its control and keeps a button that only closes; the × is gone from the shared code
  const dir = path.join(root, "settings");
  let calls = 0;
  for (const f of fs.readdirSync(dir).filter((x) => x.endsWith(".js") && !x.startsWith("icons"))) {
    const src = fs.readFileSync(path.join(dir, f), "utf8");
    for (const name of ["openModal", "confirmDialog"]) {
      for (const c of callsOf(src, name)) {
        if (c.startsWith("openModal({ ...o, full: true")) continue;   // coverModal's: the whole window
        calls++;
        ok(/[{,]\s*at(:|,)\s/.test(c), `${f}: a popup names its control (at): ` + c.slice(0, 80));
        if (name === "openModal") ok(/label: (['"])(Cancel|Close|Done|Keep editing|Don't send)\1/.test(c) && /actions: \[/.test(c), `${f}: a popup has a button that only closes: ` + c.slice(0, 80));
      }
    }
  }
  ok(calls >= 27, "the walk found the popups: " + calls);
  const controls = fs.readFileSync(path.join(dir, "controls.js"), "utf8"), css = fs.readFileSync(path.join(dir, "settings.css"), "utf8");
  ok(!/closeBtn/.test(controls), "no × in the shared code");
  ok(!/\.modal[^{}]*\{[^}]*backdrop-filter/.test(css) && !/\.backdrop[^{}]*\{[^}]*backdrop-filter/.test(css), "no blur on a sheet (T7)");

  const browser = await launch(chromium);
  const errors = [];
  const { open } = settingsPage(browser, errors, path.join(__dirname, "out"));
  const page = async () => { const p = await open({ settings: settingsPage.stock() }); await p.waitForSelector(".ring-stage .rpill"); return p; };
  let p = await page();

  // The material: a panel's fill over the window's sky, its radius; the head holds only the title
  await p.click(PASTE);
  await settle(p);
  const look = await p.$eval(".modal", (e) => { const s = getComputedStyle(e); return { image: s.backgroundImage, radius: s.borderRadius, head: e.querySelector(".modal-head").children.length }; });
  ok(/linear-gradient.*linear-gradient.*sky\.jpg/.test(look.image) && look.radius === "20px", "a sheet wears the panels' material: " + J(look));
  ok(look.head === 1, "its head is the title alone");

  // Cancel lands where Paste was: the same spot now cancels, and focus goes back
  const paste = await box(p, ".sh-foot .btn:first-child");
  let hit = await p.evaluate(([x, y]) => document.elementFromPoint(x, y).textContent, center(paste));
  ok(hit === "Cancel", "Cancel lands on the control that asked: " + hit);
  ok(await p.$eval(".modal", (e) => e.classList.contains("docked")) && !(await p.$eval(".backdrop", (e) => e.classList.contains("holed"))), "docked, nothing to light: the scrim is whole");
  await p.mouse.click(...center(paste));
  await gone(p);
  ok(/Paste/.test(await focused(p)), "a second click cancels, focus back on the control");

  // A double click's second press answers nothing. On the control: the sheet stays, focus where it starts
  const twice = (at) => p.mouse.click(...at, { clickCount: 2, delay: 40 });
  await twice(center(paste));
  await settle(p);
  ok(await p.$(".backdrop:not(.out)") && await p.$eval(".modal textarea", (e) => e === document.activeElement), "a double click on the control opens the sheet, focus in its field");
  // on Add it: the review opens under the pointer with Add anyway where Add it was, and stays
  await p.fill(".modal textarea", J(RISKY));
  await twice(center(await box(p, ".modal-foot .btn:last-child")));
  await settle(p);
  ok(await p.isVisible(".modal h2:has-text('Add this pill?')") && !(await p.$$eval(".rpill", (l) => l.some((x) => x.textContent.includes("Notes")))), "a double click on Add it can't skip the review");
  // on Cancel: closes, and what it uncovered isn't pressed
  await twice(center(paste));
  await settle(p);
  ok(!(await p.$(".backdrop")), "a double click on Cancel closes it and doesn't open it again");
  await p.waitForTimeout(650);   // (past the press that belongs to the closing click)
  // Tab goes round all of it, the text field too
  await p.click(PASTE);
  await settle(p);
  for (const want of ["Cancel", "Add it"]) { await p.keyboard.press("Tab"); ok((await focused(p)) === want, "Tab reaches " + want); }
  await p.keyboard.press("Tab");
  ok(await p.$eval(".modal textarea", (e) => e === document.activeElement), "and comes back to the text field");
  await p.keyboard.press("Shift+Tab");
  ok((await focused(p)) === "Add it", "Shift+Tab goes back round");
  await p.keyboard.press("Escape");
  await gone(p);

  // A pasted pill's review: Cancel is the primary and focused, the OK quiet, at the same spot; Enter cancels
  await p.click(PASTE);
  await p.fill(".modal textarea", J(RISKY));
  await p.click(".modal .btn:has-text('Add it')");
  await p.waitForSelector(".modal h2:has-text('Add this pill?')");
  await settle(p);
  ok(await p.$eval(".backdrop:not(.out) .modal-foot .btn:has-text('Cancel')", (e) => e.matches(".primary") && e === document.activeElement), "the review: Cancel is primary and focused");
  ok(await p.$eval(".backdrop:not(.out) .modal-foot .btn:has-text('Add anyway')", (e) => e.matches(".ghost")), "and its OK is quiet");
  const review = await p.evaluate(([x, y]) => document.elementFromPoint(x, y).textContent, center(paste));
  ok(review === "Cancel", "the review opens at the control the paste sheet opened at: " + review);
  await p.keyboard.press("Enter");
  await gone(p);
  ok(!(await p.$$eval(".rpill", (l) => l.some((x) => x.textContent.includes("Notes")))), "Enter on it adds nothing");

  // Delete: red OK, Cancel focused; no room to land on Edit ring's Delete, so it sits beside the panel, the control lit;
  // a click on the lit control reaches the backdrop and cancels
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  const delSel = ".insp button.danger:has-text('Delete')";
  await p.waitForSelector(delSel);
  const del = await box(p, delSel), insp = await box(p, ".insp");
  await p.click(delSel);
  await settle(p);
  let sheet = await box(p, ".modal");
  ok(Math.abs(sheet.right - (insp.x - 10)) <= 1 && Math.abs(sheet.y - (del.y - 8)) <= 1, "beside the control's panel, 8 px above the control: " + J([sheet, insp, del]));
  ok(await p.$eval(".backdrop", (e) => e.classList.contains("holed") && getComputedStyle(e).backgroundColor === "rgba(0, 0, 0, 0)"), "the scrim has a hole");
  const hole = await box(p, ".modal-hole");
  ok(Math.abs(hole.x - del.x) <= 1 && Math.abs(hole.width - del.width) <= 1 && Math.abs(hole.y - del.y) <= 1, "around the control: " + J([hole, del]));
  ok(await p.$eval(".modal-foot .btn:has-text('Cancel')", (e) => e.matches(".ghost") && e === document.activeElement) && await p.$eval(".modal-foot .btn.danger", (e) => e.matches(".solid")), "a delete: Cancel focused, the OK red");
  const rings = await p.evaluate(() => S.settings.rings.length);
  await p.mouse.click(...center(del));
  await gone(p);
  ok(await p.evaluate(() => S.settings.rings.length) === rings, "a click on the lit control cancels");

  // New ring (the sidebar): beside the sidebar, never over it; fields are rows; focus in the first, Create primary
  await p.click(".pane-tabs .seg-b:has-text('Add pill')");
  const add = await box(p, ".nav-new"), side = await box(p, ".side");
  await p.click(".nav-new");
  await settle(p);
  sheet = await box(p, ".modal");
  ok(Math.abs(sheet.x - (side.right + 10)) <= 1 && Math.abs(sheet.y - (add.y - 8)) <= 1, "New ring docks beside the sidebar: " + J([sheet, side, add]));
  ok(sheet.width === 348, "a sheet is 348 wide: " + sheet.width);
  ok(await p.$eval(".modal input", (e) => e === document.activeElement), "focus starts in its field");
  ok(await p.$eval(".modal-foot", (f) => f.querySelector(".btn:first-child").matches(".ghost") && f.querySelector(".btn:last-child").matches(".primary")), "Cancel quiet, Create primary");
  const rows = await p.$$eval(".modal .field", (l) => l.map((f) => { const a = f.querySelector("label").getBoundingClientRect(), b = f.lastElementChild.getBoundingClientRect(); return { sameLine: a.bottom > b.top && a.top < b.bottom, width: b.width }; }));
  ok(rows.length === 2 && rows.every((r) => r.sameLine && r.width === 212), "its fields are rows, as in the panels: " + J(rows));
  await p.keyboard.press("Tab");
  await p.keyboard.press("Tab");
  await p.keyboard.press("Tab");
  await p.keyboard.press("Tab");
  ok(await p.evaluate(() => !!document.activeElement.closest(".modal")), "Tab stays in the sheet");
  await p.keyboard.press("Escape");
  await gone(p);
  ok(await p.evaluate(() => document.activeElement.matches(".nav-new")), "Escape closes it, focus back on its control");
  await p.mouse.click(...center(add), { clickCount: 2, delay: 40 });
  await settle(p);
  ok(await p.$(".backdrop:not(.out)") && await p.$eval(".modal input", (e) => e === document.activeElement), "a double click on a control beside its sheet: the sheet stays, focus in its field");
  await p.keyboard.press("Escape");
  await gone(p);

  // No control, or one that can't be used: the backdrop's grid centres it
  await p.evaluate(() => openModal({ title: "x", at: null, actions: [{ label: "Cancel" }] }));
  await settle(p);
  sheet = await box(p, ".modal");
  ok(!(await p.$eval(".modal", (e) => e.classList.contains("docked"))) && Math.abs(sheet.x + sheet.width / 2 - 580) <= 1, "no control: centred: " + J(sheet));
  await p.keyboard.press("Escape");
  await gone(p);
  await p.evaluate(() => { document.activeElement.blur(); openModal({ title: "x", at: document.activeElement, actions: [{ label: "Cancel" }] }); });
  await settle(p);
  ok(!(await p.$eval(".modal", (e) => e.classList.contains("docked"))), "the focus on nothing: centred");
  await p.keyboard.press("Escape");
  await gone(p);

  // A long path wraps inside the sheet; past 6 lines the plain ones fold, the flagged never do
  const long = "Runs C:\\Users\\Someone\\AppData\\Local\\Programs\\" + "A-Very-Long-Folder-Name-".repeat(8) + "tool.exe";
  await p.evaluate((l) => confirmDialog({ title: "Add this ring?", review: true, okLabel: "Add anyway", at: null, keep: [l], warn: Array.from({ length: 9 }, (_, i) => "Line " + i) }), long);
  await settle(p);
  const wrap = await p.$eval(".modal", (e) => ({ width: e.offsetWidth, over: [...e.querySelectorAll(".warn-list li")].some((x) => x.scrollWidth > x.clientWidth + 1), lines: [...e.querySelectorAll(".warn-list li")].map((x) => x.textContent) }));
  ok(wrap.width === 348 && !wrap.over, "a long path wraps in the sheet: " + J(wrap.width));
  ok(wrap.lines.length === 6 && wrap.lines[5] === "+5 more" && wrap.lines[0].startsWith(long.slice(0, 100)) && wrap.lines[0].endsWith("tool.exeShow all"), "the folding is as it was, a long line by its ends: " + J(wrap.lines.slice(1)));
  await p.keyboard.press("Escape");
  await gone(p);
  await p.close();

  // The smallest window: everything fits, the long ones scroll in their body, the foot stays
  p = await page();
  await p.click(PASTE);
  await p.setViewportSize({ width: 900, height: 552 });   // (made smaller with a sheet open: it moves along)
  const inWindow = async (what) => {
    await settle(p);
    const b = await box(p, ".backdrop:not(.out) .modal"), foot = await box(p, ".backdrop:not(.out) .modal-foot");
    ok(b.x >= 0 && b.y >= 0 && b.right <= 900 && b.bottom <= 552 && foot.bottom <= b.bottom, `${what} fits the smallest window: ` + J(b));
    return b;
  };
  await inWindow("Paste");
  await p.keyboard.press("Escape");
  await gone(p);
  await p.evaluate(() => { document.querySelector(".nav-new").focus(); confirmDialog({ title: "Add this ring?", review: true, okLabel: "Add anyway", at: document.activeElement, keep: Array.from({ length: 30 }, (_, i) => "Runs tool " + i) }); });
  await inWindow("the longest list");
  ok(await p.$eval(".modal-body", (e) => e.scrollHeight > e.clientHeight && getComputedStyle(e).overflowY === "auto"), "its body scrolls");
  await p.keyboard.press("Escape");
  await gone(p);
  await p.evaluate(() => { document.querySelector(".nav-new").focus(); openNotices("x\n".repeat(400)); });
  await inWindow("Licenses");
  await p.keyboard.press("Escape");
  await gone(p);
  await p.click(".rpill >> nth=0");
  await p.waitForSelector(".ic-pick");
  await p.click(".ic-pick");
  const icons = await inWindow("the icon picker");
  ok(icons.width > 348, "the icon picker stays wide: " + icons.width);
  await p.keyboard.press("Escape");
  await gone(p);
  await p.close();

  await p.context().browser().close().catch(() => {});
  ok(!errors.length, "no page errors: " + errors.join(" | "));
  console.log(`popup-sheet: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
