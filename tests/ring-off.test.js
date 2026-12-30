// A ring turned off (rings.js paintWhenPane's Active switch, rg.off): the switch leads the Opens when pane, the nav row
// and the trigger card say "Off" clear of the name and sentence, Undo takes it back, Save writes off: true, and a ring
// saved off boots showing it. node tests/ring-off.test.js [out dir]  (-nav.png, -card.png)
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
  // (Programs saved off, with a name long enough to ellipsize in the nav)
  const set = settingsPage.stock();
  Object.assign(set.rings.find((g) => g.id === "programs"), { off: true, name: "Programs and the apps I open every single day" });
  const p = await open({ settings: set });
  const row = (id) => `#nav .nav-ring[data-key="ring:${id}"]`;
  const offOf = (sel) => p.$eval(sel, (e) => { const o = e.querySelector(".ring-off"); return o ? o.textContent : null; });
  // "Off" inside its box, overlapping none of the other parts (the name; the sentence's words and caps)
  const clear = (sel, others) => p.$eval(sel, (e, others) => {
    const o = e.querySelector(".ring-off"), r = o.getBoundingClientRect(), box = e.getBoundingClientRect();
    const hit = [...e.querySelectorAll(others)].some((x) => { const q = x.getBoundingClientRect(); return q.width && r.left < q.right && q.left < r.right && r.top < q.bottom && q.top < r.bottom; });
    return !hit && r.width > 0 && r.right <= box.right && r.left >= box.left && r.top >= box.top && r.bottom <= box.bottom;
  }, others);

  // 1. Booted off: the nav row says so, right of the ellipsized name
  ok((await offOf(row("programs"))) === "Off", "a ring saved off shows Off in the nav");
  ok(await clear(row("programs"), ".nl"), "Off sits clear of the name, inside the row");
  ok(await p.$eval(row("programs"), (e) => { const o = e.querySelector(".ring-off").getBoundingClientRect(), b = e.getBoundingClientRect(); return b.right - o.right < 12; }), "Off is right-aligned");
  ok((await offOf(row("text"))) === null, "a ring that's on shows nothing");

  // 2. The pane: Active leads it, on, with its ?
  await p.click(row("text"));
  await p.click(".when-edit");
  await settled(p);
  const first = () => p.$eval(".when-pane .wp", (w) => { const r = w.firstElementChild, s = r.querySelector(".switch");
    return { row: r.matches(".switch-row"), text: r.querySelector(".sw-text").textContent, on: s.getAttribute("aria-checked") === "true" || s.checked === true,
      help: !!r.querySelector(".help.at-label") && !!s.getAttribute("aria-describedby") }; });
  let f = await first();
  ok(f.row && f.text === "Active", "the pane starts with the Active switch row: " + JSON.stringify(f));
  ok(f.on, "Active is on for a ring that's on");
  ok(f.help, "Active has its ? help");
  await p.mouse.move(0, 0);

  // 3. Off: the data, the nav and the card follow
  await p.click(".when-pane .wp > .switch-row:first-child .switch");
  await settled(p);
  ok(await p.evaluate(() => S.settings.rings.find((g) => g.id === "text").off === true), "turning it off sets off: true");
  ok(!(await first()).on, "the switch shows off");
  ok((await offOf(row("text"))) === "Off", "the nav row says Off");
  ok((await offOf(".when")) === "Off", "the trigger card says Off");
  ok(await clear(".when", ".when-t, .when-k, .help.warn"), "Off on the card overlaps no word or key");
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "ring-off-pane.png") });
  await p.locator("#nav").screenshot({ path: path.join(out, "ring-off-nav.png") });
  await p.locator(".when").screenshot({ path: path.join(out, "ring-off-card.png") });

  // 4. Undo takes it back
  await p.click(".undo-b");
  await settled(p);
  ok(await p.evaluate(() => !("off" in S.settings.rings.find((g) => g.id === "text"))), "Undo turns it back on");
  ok((await offOf(row("text"))) === null && !(await p.$(".when .ring-off")), "Undo takes Off from the nav and the card");

  // 5. Off again, then Save: the file has off: true (and the ring saved off keeps it)
  if (!(await p.$(".when-pane"))) { await p.click(".when-edit"); await settled(p); }
  await p.click(".when-pane .wp > .switch-row:first-child .switch");
  await settled(p);
  await p.click(".save-bar .btn.primary");
  const s = await saved(p, (s) => (s.rings.find((g) => g.id === "text") || {}).off === true);
  ok(s, "Save writes off: true");
  ok(s && s.rings.find((g) => g.id === "programs").off === true && !("off" in s.rings.find((g) => g.id === "files")), "the ring saved off stays off; the others carry no off");

  // 6. The ring with no rule, shown off: its card says Off too
  await p.click(row("programs"));
  await settled(p);
  ok((await offOf(".when")) === "Off" && (await clear(".when", ".when-t, .when-k, .help.warn")), "a no-rule ring's card says Off, clear of its sentence");

  // 7. An off ring catches nothing and holds no key: Programs has an earlier "any text" rule and ^F9, Text a later
  // contains rule and ^F9 too. On, Programs comes first and clashes; off, Text's pane says neither
  const two = settingsPage.stock();
  two.rules = [{ id: "r_any", when: "text", ring: "programs" }, { id: "r_w", when: "contains", values: ["todo"], ring: "text" }, ...two.rules.filter((r) => r.ring !== "text")];
  two.rings.find((g) => g.id === "programs").hotkeys = ["^F9"];
  two.rings.find((g) => g.id === "text").hotkeys = ["^F9"];
  const q = await open({ settings: two });
  // (a click outside an open pane first closes it, so click the row until it's the current ring)
  const pane = async (id) => { for (let i = 0; i < 3 && !(await q.$(`${row(id)}[aria-current]`)); i++) { await q.click(row(id)); await settled(q); } ok(await q.$(`${row(id)}[aria-current]`), id + " is the current ring"); if (!(await q.$(".when-pane"))) { await q.click(".when-edit"); await settled(q); } };
  const warn = () => q.$eval(".when .when-s", (b) => { const w = b.querySelector(".help.warn:not([hidden])"); return w ? w.title || w.dataset.tip : ""; });
  const clash = () => q.$eval(".when-pane .when-keys", (k) => ({ say: [...k.querySelectorAll(".help.warn[aria-label='Key clash']")].filter((c) => !c.hidden).map((c) => c.title || c.dataset.tip).join("|"), bad: !!k.querySelector(".keychip.bad") }));
  await pane("text");
  ok((await warn()).includes("comes first and catches this"), "with Programs on, its earlier rule comes first: " + (await warn()));
  let c = await clash();
  ok(c.say.includes("uses this") && c.bad, "with Programs on, its ^F9 clashes: " + JSON.stringify(c));
  await pane("programs");
  await q.click(".when-pane .wp > .switch-row:first-child .switch");
  await settled(q);
  ok(await q.evaluate(() => S.settings.rings.find((g) => g.id === "programs").off === true), "Programs is off");
  await q.click(".save-bar .btn.primary");   // (else leaving the ring asks to save it)
  await settled(q);
  await pane("text");
  ok(!(await warn()).includes("comes first"), "with Programs off, no 'comes first' note: " + (await warn()));
  c = await clash();
  ok(!c.say && !c.bad, "with Programs off, its ^F9 doesn't clash: " + JSON.stringify(c));

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`ring-off: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
