// Settings' container layout on the mock host at 1360 x 900, measured from real boxes: five containers on the sky, one radius, one
// gap; the left pane's list and its pinned pages; the Opens when row; the canvas with its count and quick tap; the builder in every
// state; the flat right pane; the pill editor in the same frame; narrow windows, the welcome, light mode, the toast.
// node tests/settings-containers.test.js [out dir]  (each labelled)
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { settled, pause } = require("./lib/wait");
const settingsPage = require("./lib/settings-page");
const { stock, CLOCKWISE } = settingsPage;
const out = process.argv[2] || path.join(__dirname, "out");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const near = (a, b, t = 0.5) => Math.abs(a - b) <= t;
const REPLY = 600;   // the mock host answers a build after 600 ms (mock.js agentBuild)
const W = 1360, H = 900;

const box = (p, sel) => p.$eval(sel, (e) => { const r = e.getBoundingClientRect(); return { l: r.left, t: r.top, r: r.right, b: r.bottom, w: r.width, h: r.height }; });
const inside = (a, o) => a.l >= o.l - 0.5 && a.r <= o.r + 0.5 && a.t >= o.t - 0.5 && a.b <= o.b + 0.5;
// The topmost element at a control's centre is that control: it can be clicked
const hit = (p, sel) => p.$eval(sel, (e) => { const r = e.getBoundingClientRect(), t = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2); return !!t && e.contains(t); });
// Settings with ring `id` holding k plain pills, in clockwise slots
const withPills = (k, id = "text", tap) => {
  const s = stock(), r = s.rings.find((x) => x.id === id);
  r.pills = Array.from({ length: k }, (_, i) => ({ id: "c" + i, label: "Pill " + (i + 1), slot: CLOCKWISE[i], icon: "auto", input: "none", hint: "", steps: [{ type: "copy" }] }));
  if (tap) { r.pills.push({ id: "ctap", label: "Tap it", slot: "", icon: "auto", input: "none", hint: "", steps: [{ type: "copy" }] }); r.tap = "ctap"; }
  else delete r.tap;
  delete r.look; delete r.pick; delete r.sound; delete r.iconsOnly;
  return s;
};

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const { open, addPill } = settingsPage(browser, errors, out);
  const at = async (mock, opts) => {
    const q = await open(mock, false, opts);
    await q.setViewportSize({ width: W, height: H });
    await settled(q);
    return q;
  };
  const ringText = async (q) => { await q.click(".nav-ring:has-text('Text selected')"); await q.waitForFunction(() => document.querySelector(".rb-title")?.textContent === "Text selected"); await settled(q); };
  const label = (q, text, foot) => q.evaluate(([t, foot]) => {
    document.querySelector("#shotLabel")?.remove();
    const d = document.createElement("div");
    d.id = "shotLabel"; d.textContent = t;
    d.style.cssText = "position:fixed;left:50%;" + (foot ? "bottom" : "top") + ":18px;transform:translateX(-50%);z-index:99999;padding:4px 12px;border-radius:8px;background:#000d;color:#fff;font:700 16px/1.3 sans-serif;pointer-events:none";
    document.body.append(d);
  }, [text, foot]);
  // The "Saved" notice and any toast gone (the load's own save, 2.2 s), the pointer and focus away, the picture labelled
  // (foot: the label under the content, where a narrow window's title would meet it)
  const shot = async (q, name, text, foot) => {
    await q.mouse.move(0, 0);
    await q.evaluate(() => { document.querySelectorAll(".toast").forEach((t) => t.remove()); document.activeElement?.blur(); });
    await q.waitForFunction(() => !document.querySelector("#saved").classList.contains("on"));
    await settled(q);
    await label(q, text, foot);
    await q.screenshot({ path: path.join(out, `settings-layout-${name}.png`) });
    await q.evaluate(() => document.querySelector("#shotLabel").remove());
  };

  // ---------- The containers ----------
  let p = await at();
  await ringText(p);
  const C = { side: await box(p, ".side"), when: await box(p, ".rb > .when"), main: await box(p, ".rb > .rb-main"), wrap: await box(p, ".rb > .ag-wrap"), pane: await box(p, ".rb > .insp") };
  const radii = await p.evaluate(() => ({ token: getComputedStyle(document.documentElement).getPropertyValue("--box-r").trim(), ...Object.fromEntries([".side", ".rb > .when", ".rb > .rb-main", ".rb > .ag-wrap", ".rb > .insp"].map((q) => [q, getComputedStyle(document.querySelector(q)).borderRadius])) }));
  ok(radii.token === "20px" && Object.entries(radii).every(([, v]) => v === "20px"), "every container's radius is --box-r, 20 px: " + JSON.stringify(radii));
  const gaps = { sideWhen: C.when.l - C.side.r, whenMain: C.main.t - C.when.b, mainWrap: C.wrap.t - C.main.b, mainPane: C.pane.l - C.main.r, whenPane: C.pane.l - C.when.r, wrapPane: C.pane.l - C.wrap.r };
  ok(Object.values(gaps).every((g) => near(g, 10)), "10 px between neighbouring containers: " + JSON.stringify(gaps));
  ok(near(C.when.l, C.main.l) && near(C.wrap.l, C.main.l) && near(C.when.w, C.main.w) && near(C.wrap.w, C.main.w), "Opens when, canvas and builder are the centre column's full width: " + JSON.stringify(C));
  ok(near(C.side.b, C.wrap.b) && near(C.pane.b, C.wrap.b) && near(C.pane.t, C.when.t), "the panes run from the column's top to its foot: " + JSON.stringify(C));
  ok(near(C.side.w, 196), "the left pane is 196 px: " + C.side.w);
  await shot(p, "rings-add", "Rings, Add pill tab");

  // ---------- The right pane ----------
  ok(near(C.pane.w, 348), "the right pane is 348 px at 1360: " + C.pane.w);
  const tiles = await p.$$eval(".insp .sh-grid .sc-main", (e) => e.map((x) => ({ t: x.textContent.trim(), h: x.offsetHeight, l: x.querySelector(".sc-l").getBoundingClientRect().height })));
  const rec = tiles.find((x) => x.t === "Record and replay"), plain = tiles.find((x) => x.t === "Ask AI") || tiles[0];
  const recLine = await p.$eval(".insp .sh-grid .sc-main:has-text('Record and replay') .sc-l", (e) => { const r = document.createRange(); r.selectNodeContents(e); return new Set([...r.getClientRects()].map((c) => Math.round(c.top))).size; });
  ok(rec && rec.h === plain.h && recLine === 1, "Record and replay is on one line, its tile as tall as the others: " + JSON.stringify({ rec, plain, recLine }));
  // N11: no box in the pane, on any of its tabs
  const flat = (q) => q.$$eval(".insp :is(.lg, .ed-rows, .grp-rows)", (e) => e.map((x) => { const c = getComputedStyle(x); return [c.backgroundColor, c.backgroundImage, c.boxShadow, c.borderTopWidth].join("|"); }).filter((v) => v !== "rgba(0, 0, 0, 0)|none|none|0px"));
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.waitForSelector(".insp .lk");
  ok(!(await flat(p)).length, "N11: Edit ring's lists have no fill or rim: " + (await flat(p)));
  await shot(p, "rings-edit-ring", "Rings, Edit ring tab");
  await p.click(".pane-tabs .seg-b:has-text('Add pill')");

  // ---------- The left pane ----------
  const left = () => p.evaluate(() => {
    const r = (e) => { const b = e.getBoundingClientRect(); return { t: b.top, b: b.bottom }; }, list = document.querySelector("#nav .nav-list");
    return { brand: r(document.querySelector(".brand")), list: r(list), pin: r(document.querySelector("#nav .nav-pin")), side: r(document.querySelector(".side")),
      pins: [...document.querySelectorAll("#nav .nav-pin > .nav-b")].map((x) => x.textContent.trim()), rings: list.querySelectorAll(".nav-ring[data-key^='ring:']").length, secs: list.querySelectorAll(".nav-secs .nav-ring").length, order: [...list.parentElement.children].filter((x) => x.matches(".nav-list, .nav-pin")).map((x) => x.className) };
  });
  let L = await left();
  ok(L.brand.b <= L.list.t && L.list.b <= L.pin.t && L.pin.b <= L.side.b && L.side.b - L.pin.b <= 14, "the logo over the ring list, the pages at the pane's foot: " + JSON.stringify(L));
  ok(L.pins.join() === "Models,Shortcuts,Settings", "on Rings: Models, Shortcuts, Settings, no Rings row: " + L.pins);
  ok(L.rings > 0 && L.secs === 0, "rings in the list, no sections: " + JSON.stringify(L));
  for (const [page, row] of [["Models", ".nav-b[data-key='page:models']"], ["Shortcuts", ".nav-b[data-key='page:shortcuts']"], ["Settings", ".nav-b[data-key='page:settings']"]]) {
    await p.click("#nav " + row);
    await settled(p);
    L = await left();
    ok(L.pins.join() === "Rings,Models,Shortcuts,Settings", `on ${page}: the Rings row comes first in the pin: ` + L.pins);
    ok(L.rings === 0, `on ${page}: no rings listed: ` + L.rings);
    ok(page === "Settings" ? L.secs > 0 : L.secs === 0, `on ${page}: its sections only on Settings: ` + L.secs);
    const ringD = await p.evaluate(() => IC.ring);
    ok(await p.$eval("#nav .nav-b[data-key='page:rings'] svg path", (e, d) => e.getAttribute("d") === d, ringD), `on ${page}: the Rings row shows the dashed ring`);
    await shot(p, page.toLowerCase(), page);
    await p.click("#nav .nav-b[data-key='page:rings']");
    await p.waitForSelector(".rb.has-pane .ring-stage");
    ok(!(await p.$("#nav .nav-b[data-key='page:rings']")) && (await left()).rings > 0, `clicking Rings on ${page} returns to Rings, whose row goes`);
  }
  await p.close();

  // 30 rings: the list scrolls, the pinned pages stay
  const many = stock();
  for (let i = 0; i < 30; i++) many.rings.push({ id: "many" + i, name: "Ring " + i, pills: [] });
  p = await at({ settings: many });
  const listScroll = await p.$eval("#nav .nav-list", (e) => [e.scrollHeight, e.clientHeight]);
  ok(listScroll[0] > listScroll[1], "30 rings overflow the list: " + listScroll);
  const pin0 = await box(p, "#nav .nav-pin"), brand0 = await box(p, ".brand"), side0 = await box(p, ".side");
  await p.$eval("#nav .nav-list", (e) => { e.scrollTop = e.scrollHeight; });
  const pin1 = await box(p, "#nav .nav-pin"), top1 = await p.$eval("#nav .nav-list", (e) => e.scrollTop), side1 = await box(p, ".side"), brand1 = await box(p, ".brand");
  ok(top1 > 0 && pin1.t === pin0.t && pin1.b === pin0.b && brand1.t === brand0.t && side1.h === side0.h && pin1.b <= side1.b, "with 30 rings the list scrolls and the pin and logo stay put: " + JSON.stringify({ top1, pin0, pin1 }));
  await p.close();

  // ---------- Opens when ----------
  p = await at();
  await ringText(p);
  const W0 = { when: await box(p, ".when"), s: await box(p, ".when-s"), edit: await box(p, ".when-edit") };
  ok(near(W0.when.h, 58), "the row is 58 px: " + W0.when.h);
  ok(W0.s.l - W0.when.l >= 12 && W0.s.r <= W0.edit.l && near(W0.when.r - W0.edit.r, 14) && W0.s.w > W0.edit.w, "the sentence left, Edit at the right: " + JSON.stringify(W0));
  ok((await p.$eval(".when-s", (e) => e.tagName)) === "DIV" && !(await p.$(".when-s button, .when-s input")), ".when-s is a plain div");
  await p.click(".when-s");
  ok(!(await p.$(".when-pane")) && (await p.getAttribute(".when-edit", "aria-expanded")) === "false", "a click on the sentence opens nothing");
  ok(!(await p.$(".when .switch")) && !(await p.textContent(".when")).includes("Active"), "Active isn't in the row");
  const idleBg = await p.$eval(".when-edit", (e) => getComputedStyle(e).backgroundColor);
  await p.click(".when-edit");
  await p.waitForSelector(".when-pane");
  await p.mouse.move(0, 0);
  await settled(p, ".when");
  const on = await p.$eval(".when-edit", (e) => { const c = getComputedStyle(e), probe = document.createElement("i"); probe.style.cssText = "background:var(--sel)"; e.append(probe); const sel = getComputedStyle(probe).backgroundColor; probe.remove(); return { ex: e.getAttribute("aria-expanded"), bg: c.backgroundColor, sel }; });
  ok(on.ex === "true" && on.bg === on.sel && on.bg !== idleBg, "Edit opens the pane; while open it reads selected: " + JSON.stringify({ on, idleBg }));
  ok(await p.isVisible(".when-pane .switch-row:has-text('Active') .switch"), "Active is in the pane");
  ok((await p.$$(".insp .lg")).length > 0 && !(await flat(p)).length, "N11: the pane's lists have no fill or rim: " + (await flat(p)));
  await shot(p, "rings-opens-when", "Rings, Opens when open");
  await p.click(".when-edit");
  ok(!(await p.$(".when-pane")) && (await p.getAttribute(".when-edit", "aria-expanded")) === "false" && await p.isVisible(".pane-tabs"), "a second click closes it");

  // ---------- The canvas ----------
  const fill = await p.$eval(".rb-main", (e) => { const c = getComputedStyle(e); return { image: c.backgroundImage, size: c.backgroundSize, blend: c.backgroundBlendMode }; });
  ok(/^linear-gradient\(rgb\(51, 51, 51\), rgb\(51, 51, 51\)\), url\(.*bg\.jpg"\)$/.test(fill.image) && /auto 130%$/.test(fill.size) && fill.blend.startsWith("color-dodge"), "the ring's canvas is the mountains, 25 % brighter: " + JSON.stringify(fill));
  const glass = await p.$$eval(".ring-count, .tap-slot, .rb-main > .undo-b, .rb-main > .save-bar .btn:not(.primary)", (e) => e.map((x) => { const c = getComputedStyle(x); return [x.className, c.backgroundColor, c.backdropFilter]; }));
  ok(glass.length === 4 && glass.every((g) => g[1] === "rgba(0, 0, 0, 0.55)" && g[2] === "blur(30px)"), "the count, the empty quick tap, Undo and Discard are glass, readable on the photo: " + JSON.stringify(glass));
  const count = await box(p, ".ring-count"), main0 = await box(p, ".rb-main");
  ok(inside(count, main0) && near(main0.r - count.r, 14) && near(count.t - main0.t, 14), ".ring-count is inside the canvas's top right: " + JSON.stringify({ count, main0 }));
  await p.close();

  // ---------- The quick tap: below the ring, never in its middle ----------
  const tapFacts = (q) => q.evaluate(() => {
    const R = (e) => e.getBoundingClientRect(), main = R(document.querySelector(".rb-main")), slot = R(document.querySelector(".tap-slot")), tap = R(document.querySelector(".tap-p")), lab = R(document.querySelector(".tap-l"));
    const st = document.querySelector(".ring-stage"), sr = R(st), k = sr.width / st.offsetWidth, cx = sr.left + sr.width / 2, cy = sr.top + STAGE_CY * k;
    const pills = [...st.querySelectorAll(".rpill")].map(R), on = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
    return { pills: pills.length, lowest: Math.max(...pills.map((x) => x.bottom)), slotTop: slot.top, slotBottom: slot.bottom, tapTop: tap.top, mainMid: main.top + main.height / 2, mainBottom: main.bottom,
      groupMid: (lab.left + tap.right) / 2, mainX: main.left + main.width / 2, ringInSlot: cx >= slot.left && cx <= slot.right && cy >= slot.top && cy <= slot.bottom, ringInTap: cx >= tap.left && cx <= tap.right && cy >= tap.top && cy <= tap.bottom,
      overSlot: pills.filter((x) => on(x, slot)).length, overTap: pills.filter((x) => on(x, tap)).length };
  });
  for (const [k, withTap] of [[2, false], [2, true], [5, false], [5, true], [10, false], [10, true]]) {
    const q = await at({ settings: withPills(k, "text", withTap) });
    await ringText(q);
    await q.click(".pane-tabs .seg-b:has-text('Edit ring')");
    await q.click(".insp .lk-forms .mode-card:has-text('Circle')");   // (Circle at any count, the formation with a middle)
    await settled(q, ".rb-main");
    const f = await tapFacts(q), what = `Circle, ${k} pills, ${withTap ? "a quick tap set" : "no quick tap"}: `;
    ok(f.pills === k, what + "the ring shows them: " + f.pills);
    ok(f.slotTop >= f.lowest, what + "the quick tap is below every pill: " + JSON.stringify(f));
    ok(f.tapTop > f.mainMid && f.slotBottom <= f.mainBottom, what + "in the canvas's lower half: " + JSON.stringify(f));
    ok(near(f.groupMid, f.mainX, 1), what + "centred in the canvas: " + JSON.stringify(f));
    ok(!f.ringInSlot && !f.ringInTap, what + "the ring's centre isn't in its box: " + JSON.stringify(f));
    ok(!f.overSlot && !f.overTap, what + "it overlaps no pill: " + JSON.stringify(f));
    await q.close();
  }

  // ---------- The builder ----------
  p = await at(undefined, { clock: true });
  await ringText(p);
  const barBoxes = () => p.evaluate(() => {
    const R = (q) => { const e = document.querySelector(q); if (!e) return null; const b = e.getBoundingClientRect(); return { l: b.left, t: b.top, r: b.right, b: b.bottom, w: b.width, h: b.height }; };
    return { wrap: R(".ag-wrap"), bar: R(".ag-wrap .ag-bar"), input: R(".ag-in"), main: R(".rb-main"), tap: R(".tap-slot .tap-p"), tapL: R(".tap-slot .tap-l"), undo: R(".rb-main > .undo-b"), save: R(".rb-main > .save-bar"), hidden: document.querySelector(".save-bar").hidden, btns: [...document.querySelectorAll(".save-bar .btn")].map((x) => x.textContent).join() };
  });
  const idle = await barBoxes();
  ok(idle.hidden && !(await p.isVisible(".save-bar")), "no changes: no Discard or Save");
  await addPill(p, "Translate");
  await settled(p);
  const dirty = await barBoxes();
  ok(!dirty.hidden && dirty.btns === "Discard,Save" && inside(dirty.save, dirty.main), "a change: Discard and Save inside the canvas: " + JSON.stringify(dirty));
  ok(near(dirty.main.r - dirty.save.r, 16) && near(dirty.main.b - dirty.save.b, 15), "in its bottom right corner: " + JSON.stringify(dirty.save));
  ok(!(await p.$(".ag-wrap .save-bar")) && await p.$eval(".ag-wrap", (w) => w.children.length === 1 && w.firstElementChild.matches(".agent")), "the builder holds only the input and Build");
  ok(near(dirty.wrap.h, idle.wrap.h) && near(dirty.input.w, idle.input.w), "the builder doesn't change: " + idle.wrap.h + " to " + dirty.wrap.h + ", input " + idle.input.w + " to " + dirty.input.w);
  ok(near(dirty.tap.t, idle.tap.t) && near(dirty.tap.l, idle.tap.l), "the quick tap stays exactly where it was");
  const apart = (a, b) => a.r <= b.l || b.r <= a.l || a.b <= b.t || b.b <= a.t;
  ok(apart(dirty.save, dirty.tap) && apart(dirty.save, dirty.tapL) && apart(dirty.save, dirty.undo), "and covers neither the quick tap nor Undo");
  const undo0 = await box(p, ".rb-main > .undo-b"), main1 = await box(p, ".rb-main");
  ok(near(undo0.l - main1.l, 16) && near(main1.b - undo0.b, 16), "Undo is at the canvas's foot, left: " + JSON.stringify({ undo0, main1 }));
  await shot(p, "rings-unsaved", "Rings, unsaved changes");
  await p.click(".save-bar .btn:text-is('Discard')");
  await settled(p);
  const back = await barBoxes();
  ok(back.hidden && near(back.input.w, idle.input.w), "Discard: they go and the input keeps its width");
  await p.close();

  // Spinner and Cancel, a question, an error, a draft: inside the container, what you act on visible and clickable (the bar's
  // own mocks: tests/agent-builder.test.js)
  const bs = stock();
  bs.providers.google = { keySource: "env", env: "GEMINI_API_KEY", key: "" };
  p = await at({ settings: bs, left: 0 }, { clock: true });
  await ringText(p);
  const say = async (t) => { await p.fill(".ag-in", t); await p.press(".ag-in", "Enter"); };
  const inWrap = async (sel, what) => {
    const w = await box(p, ".ag-wrap"), b = await box(p, sel);
    ok(inside(b, w) && await p.isVisible(sel), `${what}: ${sel} stays inside the builder: ` + JSON.stringify({ b, w }));
    ok(await hit(p, sel), `${what}: ${sel} can be clicked`);
  };
  await pause(p);
  await say("translate to German");
  await p.waitForSelector(".ag-bar.busy");
  ok(await p.$eval(".ag-go", (e) => e.textContent.includes("Cancel")), "building: Build reads Cancel");
  ok(await p.$(".ag-go .spinner, .ag-go.busy"), "building: the button is busy");
  await inWrap(".ag-go", "building");
  await p.clock.runFor(REPLY);
  await p.waitForSelector(".ag-draft");
  await p.clock.resume();
  await settled(p);
  await inWrap(".ag-draft .ag-apply", "a draft");
  await inWrap(".ag-draft .ag-discard", "a draft");
  await shot(p, "builder-draft", "Builder draft, Discard and Apply");
  await p.click(".ag-draft .ag-discard");
  await settled(p);
  await pause(p);
  await say("nonsense please");
  await p.waitForSelector(".ag-bar.busy");
  await p.clock.runFor(2 * REPLY);   // the reply and its repair's
  await p.waitForSelector(".ag-err");
  await p.clock.resume();
  await settled(p);
  await inWrap(".ag-err", "an error");
  await p.fill(".ag-in", "");
  await p.reload();
  await p.waitForSelector(".nav-rings");
  await ringText(p);
  await pause(p);
  await say("hmm");
  await p.waitForSelector(".ag-bar.busy");
  await p.clock.runFor(REPLY);
  await p.waitForSelector(".ag-q");
  await p.clock.resume();
  await settled(p);
  await inWrap(".ag-q .ag-guess", "a question");
  await inWrap(".ag-q .ag-discard", "a question");
  await p.close();

  // ---------- The pill editor, in the same frame ----------
  p = await at();
  await ringText(p);
  const when0 = await box(p, ".rb > .when");
  await p.click(".ring-stage .rpill >> nth=0");
  await p.waitForSelector(".pill-panel.editor .ed-canvas");
  await settled(p);
  const E = { start: await box(p, ".pill-panel > .flow-start"), main: await box(p, ".pill-panel > .ed-main"), wrap: await box(p, ".pill-panel > .ag-wrap"), insp: await box(p, ".pill-panel > .insp") };
  ok(near(E.start.t, when0.t) && near(E.start.l, when0.l), "the summary row is where the Rings page's Opens when is: " + JSON.stringify({ start: E.start, when0 }));
  ok(near(E.start.w, when0.w) && near(E.start.h, 58), "as wide, 58 px: " + JSON.stringify(E.start));
  ok(await p.$eval(".pill-panel", (e) => [...e.children].map((x) => x.classList[0]).join().endsWith("flow-start,ed-main,ag-wrap,insp")), "the editor's children: top, summary, canvas, builder, inspector");
  const edBg = await p.$eval(".ed-main", (e) => { const c = getComputedStyle(e); return [c.backgroundColor, c.backgroundImage].join("|"); });
  const skyOn = await p.evaluate(() => { const probe = document.createElement("i"); probe.style.cssText = "background:var(--sky-bg)"; document.querySelector(".ed-main").append(probe); const c = getComputedStyle(probe).backgroundColor; probe.remove(); return c; });
  ok(edBg.split("|")[0] !== skyOn && edBg.split("|")[1] === "none", "the editor's canvas has no sky: " + edBg);
  ok(near(E.wrap.t - E.main.b, 10) && near(E.wrap.w, E.main.w) && near(E.wrap.l, E.main.l), "the builder is under it, as wide: " + JSON.stringify(E));
  ok(near(E.insp.l - E.main.r, 10) && near(E.insp.t, E.start.t) && near(E.insp.b, E.wrap.b), "the inspector at its right, the column's height: " + JSON.stringify(E));
  await p.fill("#pillName", "Renamed");
  await p.press("#pillName", "Tab");
  await p.waitForSelector(".ed-main > .undo-b:not([hidden])");
  const edUndo = await box(p, ".ed-main > .undo-b");
  ok(near(edUndo.l - E.main.l, 16) && near(E.main.b - edUndo.b, 16), "Undo at the canvas's foot, left: " + JSON.stringify(edUndo));
  const edSave = await box(p, ".ed-main > .save-bar"), edWrap = await box(p, ".ag-wrap");
  ok(near(E.main.r - edSave.r, 16) && near(E.main.b - edSave.b, 15), "Discard and Save in the canvas's bottom right corner: " + JSON.stringify(edSave));
  ok(near(edWrap.h, E.wrap.h) && !(await p.$(".ag-wrap .save-bar")), "the builder keeps its height, with only the input and Build: " + E.wrap.h + " to " + edWrap.h);
  await shot(p, "pill-editor", "Pill editor");
  await p.close();

  // A long chain: the pair stays in the corner while it scrolls, and the flow ends above the pair and Undo, so no step passes under them
  p = await open(undefined, true);
  await p.setViewportSize({ width: W, height: H });
  await p.evaluate(() => { const rg = curRing(), pl = rg.pills.find((x) => !x.steps.some((t) => t.type === "ring")); pl.steps = Array.from({ length: 14 }, () => ({ type: "copy" })); S.pillId = pl.id; paintRings(); });
  await p.waitForSelector(".pill-panel.editor .step-head");
  await p.fill("#pillName", "Long chain");
  await p.press("#pillName", "Tab");
  await p.waitForSelector(".ed-main > .save-bar:not([hidden])");
  await settled(p);
  const chain = (y) => p.evaluate((y) => {
    const c = document.querySelector(".ed-canvas"); c.scrollTop = y; const R = (e) => e.getBoundingClientRect();
    const s = R(document.querySelector(".ed-main > .save-bar")), u = R(document.querySelector(".ed-main > .undo-b")), v = R(c);
    return { scrolls: c.scrollHeight > c.clientHeight, top: c.scrollTop, save: [s.left, s.top], undo: [u.left, u.top], clear: v.bottom <= Math.min(s.top, u.top) };
  }, y);
  const c0 = await chain(0), c1 = await chain(300), c2 = await chain(1e5);
  ok(c0.scrolls && c1.top === 300 && c2.top > 300, "the chain scrolls: " + JSON.stringify([c0.top, c1.top, c2.top]));
  ok(c0.save.join() === c1.save.join() && c1.save.join() === c2.save.join() && c0.undo.join() === c2.undo.join(), "the corner's buttons stay put while it scrolls: " + JSON.stringify([c0.save, c2.save]));
  ok(c0.clear && c1.clear && c2.clear, "the flow ends above them, so no step passes under them");
  await chain(300);
  await shot(p, "long-chain-scrolled", "Long chain scrolled, Discard and Save stay");
  await p.close();

  // T17: a click on a ring's pill still morphs it into the editor's, with the same name; only that pair
  p = await open(undefined, true);
  await p.setViewportSize({ width: W, height: H });
  await settled(p, "html");
  await p.click(".nav-ring:has-text('Text selected')");
  await settled(p, "html");
  await p.evaluate(() => { const o = document.startViewTransition.bind(document); window.__vt = []; document.startViewTransition = (f) => o(() => { f(); const vtn = (q) => { const e = document.querySelector(q); return e ? getComputedStyle(e).viewTransitionName : "-"; }; window.__vt.push(vtn(".ed-pill") + "/" + vtn(".flow-start")); }); });
  await p.click(".ring-stage .rpill >> nth=0");
  await p.waitForSelector(".pill-panel.editor .ed-pill");
  const morph = await p.evaluate(() => window.__vt.join());
  ok(morph === "pill-hero/none", "the morph still runs, from the ring's pill to the editor's: " + morph);
  await p.close();

  // ---------- Under 760 px ----------
  p = await at();
  await ringText(p);
  await p.setViewportSize({ width: 700, height: H });
  await settled(p);
  const N = { main: await box(p, ".rb > .rb-main"), wrap: await box(p, ".rb > .ag-wrap"), pane: await box(p, ".rb > .insp"), view: await box(p, "#view") };
  ok(N.pane.t >= N.main.b && near(N.pane.l, N.main.l) && N.pane.w <= N.view.w, "under 760 px the pane is below the canvas: " + JSON.stringify(N));
  const sideways = await p.evaluate(() => [document.documentElement.scrollWidth - innerWidth, document.querySelector("#view").scrollWidth - document.querySelector("#view").clientWidth]);
  ok(sideways.every((d) => d <= 0), "no sideways page scroll: " + sideways);
  await shot(p, "rings-narrow", "Rings at 700 px", true);
  // Unsaved at 700 px: the pair in the canvas's corner, beside the quick tap, covering nothing, clickable
  await addPill(p, "Summarize");
  await p.waitForSelector(".rb-main > .save-bar:not([hidden])");
  await settled(p);
  const narrow = { save: await box(p, ".rb-main > .save-bar"), undo: await box(p, ".rb-main > .undo-b"), tap: await box(p, ".tap-slot"), main: await box(p, ".rb-main") };
  ok(inside(narrow.save, narrow.main) && near(narrow.main.r - narrow.save.r, 16) && narrow.save.l >= narrow.tap.r && narrow.undo.r <= narrow.tap.l, "700 px: Discard and Save stay in the corner, beside the quick tap: " + JSON.stringify(narrow));
  await p.locator(".rb-main > .save-bar").scrollIntoViewIfNeeded();
  ok(await hit(p, ".rb-main > .save-bar .btn.primary"), "and can be clicked");
  await shot(p, "rings-unsaved-narrow", "Rings unsaved at 700 px", true);
  await p.close();
  // a short page at 700 px (Settings → Media): its inspector the boxes' gap under the canvas's list, not pushed down
  p = await at();
  await p.setViewportSize({ width: 700, height: H });
  await p.click("#nav .nav-b:has-text('Settings')");
  await p.click("#nav .nav-ring:has-text('Media')");
  await settled(p);
  const md = { list: await box(p, ".wb > .canvas .md-card"), canvas: await box(p, ".wb > .canvas"), pane: await box(p, ".wb > .insp") };
  ok(near(md.canvas.b - md.list.b, 16, 1) && near(md.pane.t - md.canvas.b, 10, 1), "700 px Media: the volume sound the boxes' gap under the canvas, its end the list's: " + JSON.stringify(md));
  await p.close();

  // ---------- The toast sits in the title row ----------
  p = await at();
  await ringText(p);
  await p.evaluate(() => toast({ text: "A short notice" }));
  await p.waitForSelector(".toast");
  await settled(p, ".toasts");
  const toastB = await box(p, ".toast"), topB = await box(p, ".rb-top"), mainB = await box(p, ".rb-main");
  ok(toastB.t >= topB.t - 1 && toastB.b <= topB.b + 1 && toastB.b <= (await box(p, ".when")).t, "the toast sits in the title row, over no container: " + JSON.stringify({ toastB, topB }));
  ok(near((toastB.l + toastB.r) / 2, (mainB.l + (await box(p, ".rb > .insp")).r) / 2, 2), "centred on the page column: " + JSON.stringify(toastB));
  await p.close();

  // ---------- Light mode: .when follows the light token, the canvas stays dark ----------
  const ctx = await browser.newContext({ viewport: { width: W, height: H }, colorScheme: "light" });
  p = await ctx.newPage();
  p.on("pageerror", (e) => errors.push(e.message));
  await p.goto(settingsPage.page);
  await p.waitForSelector(".nav-rings");
  await settled(p);
  await ringText(p);
  const light = await p.evaluate(() => {
    const c = (q) => getComputedStyle(document.querySelector(q));
    return { when: c(".when").backgroundColor, whenInk: c(".when").color, s1: tokenColor("--s1", document.querySelector(".when")), main: c(".rb-main").backgroundColor, scheme: c(".rb-stage").colorScheme, pillBg: c(".ring-stage .rpill").backgroundColor, count: c(".ring-count").color, pill: c(".ring-stage .rpill").color };
  });
  ok(light.when === "rgba(255, 255, 255, 0.95)" && light.whenInk === "rgb(26, 26, 26)", "light mode: the Opens when row wears the light --s1, dark ink: " + JSON.stringify(light));
  ok(light.scheme === "dark" && light.count === "rgb(237, 235, 231)" && light.pill === "rgb(237, 235, 231)" && /^rgba\(/.test(light.pillBg), "and the canvas is a desktop, dark on a light page too, its pills see-through: " + JSON.stringify(light));
  await shot(p, "rings-light", "Rings, light");
  await addPill(p, "Summarize");
  await p.waitForSelector(".rb-main > .save-bar:not([hidden])");
  await shot(p, "rings-unsaved-light", "Rings unsaved, light");
  await p.click(".rb-main > .save-bar .btn:text-is('Discard')");
  await settled(p);
  await p.click("#nav .nav-b[data-key='page:settings']");
  await settled(p);
  await shot(p, "settings-light", "Settings, light");
  await ctx.close();

  // ---------- The welcome: edge to edge ----------
  const wq = await browser.newPage({ viewport: { width: 1080, height: 680 } });
  wq.on("pageerror", (e) => errors.push(e.message));
  await wq.goto(settingsPage.page.replace("#still=1", "#still=1&welcome=1"));
  await wq.waitForSelector(".wl-step");
  ok(await wq.$eval(".app", (a) => a.classList.contains("welcome") && getComputedStyle(a).padding === "0px" && getComputedStyle(a).columnGap === "0px"), ".app.welcome has no padding or gap");
  await wq.close();

  // A centred page keeps its 704 px column; Undo moves over the quick tap's row only when a wide look's slot leaves no room beside it
  const cq = await browser.newPage({ viewport: { width: 1360, height: 900 } });
  cq.on("pageerror", (e) => errors.push(e.message));
  await cq.goto(settingsPage.page + "&page=settings&section=backup");
  await cq.waitForSelector(".col.center");
  ok(near((await box(cq, ".col.center")).w, 704), "Backup's centred column is 704 px");
  await cq.goto(settingsPage.page.replace("#still=1", "#still=1&page=rings&ring=text"));
  await cq.reload();
  await cq.waitForSelector(".tap-slot .tap-p");
  const footRow = () => cq.$eval(".rb-main", (m) => m.classList.contains("foot-row"));
  ok(!(await footRow()), "1360 px: Undo, Discard and Save beside the quick tap");
  await cq.setViewportSize({ width: 861, height: 900 });
  await cq.evaluate(() => { curRing().look.w = 260; paintRings(); });
  await cq.waitForFunction(() => document.querySelector(".tap-slot .tap-p"));
  const tapL = await box(cq, ".tap-slot .tap-l"), mainL = await box(cq, ".rb-main");
  ok(await footRow(), "861 px, a 260 px look: no room beside the slot, so the canvas keeps a row under it: " + (tapL.l - mainL.l));
  await cq.evaluate(() => { curRing().pills.push({ id: "foot1", label: "Foot", slot: "", icon: "auto", input: "none", hint: "", steps: [{ type: "copy" }] }); touch(); refreshPills(); });
  await cq.waitForSelector(".rb-main > .save-bar:not([hidden])");
  const footS = await box(cq, ".rb-main > .save-bar"), footU = await box(cq, ".rb-main > .undo-b"), footT = await box(cq, ".tap-slot .tap-p"), footL = await box(cq, ".tap-slot .tap-l");
  ok(footS.t >= footT.b && footS.t >= footL.b && footU.t >= footT.b && footS.l >= footU.r, "narrow: Undo, Discard and Save in their row under the slot, covering nothing: " + JSON.stringify({ footS, footU, footT }));
  await cq.close();

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log("settings-containers: " + n + " checks passed");
})().catch((e) => { console.error(e); process.exit(1); });
