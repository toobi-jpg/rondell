// Settings window chrome: the whole top band moves the window on every page (not just Rings), the chrome never selects text
// (fields and copyable output still do), the Add pill shelf's pills centre their icon + label as one group, and the page
// clips to the window's rounded corners.
// node tests/settings-chrome.test.js [out dir] 
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const page = "file://" + path.join(root, "settings", "index.html") + "#still=1";
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });   // (nothing endless moves in these still pages: a frame as soon as the last is drawn)
  const errors = [];
  const p = await browser.newPage({ viewport: { width: 1360, height: 881 } });
  await p.clock.install();   // time flows as usual; runFor steps the mock host's replies (40 ms) that fill a page in
  p.on("pageerror", (e) => errors.push(e.message));
  await p.addInitScript((o) => { window.rondellMock = o; }, { settings: clone(DEFAULTS), defaults: clone(DEFAULTS) });
  await p.goto(page);
  await p.waitForSelector(".nav-b");

  const nav = async (t) => { const row = `#nav .nav-b:has-text('${t}')`; if (t !== 'Rings' || await p.$(row)) await p.click(row); };   // (on Rings there is no Rings row)
  const sec = async (t) => { await nav("Settings"); await p.click(`#nav .nav-ring:has-text('${t}')`); };
  const drags = () => p.evaluate(() => (window.mockDrags || []).length);
  // a press in the band at (x, y) (relative to the window) and a 30 px move: did the window get a move? (one pointermove is
  // enough for the page to post a drag; a stroke in 3 steps took three times as long for the same answer)
  const dragFrom = async (x, y) => {
    const { l, t, before } = await p.evaluate(() => { const r = document.getElementById("app").getBoundingClientRect(); return { l: r.left, t: r.top, before: (window.mockDrags || []).length }; });
    await p.mouse.move(l + x, t + y);
    await p.mouse.down();
    await p.mouse.move(l + x + 30, t + y + 12);
    await p.mouse.up();
    return (await drags()) > before;
  };
  const interactiveAt = (x, y) => p.evaluate(([x, y]) => {
    const r = document.getElementById("app").getBoundingClientRect(), e = document.elementFromPoint(r.left + x, r.top + y);
    return !e || !!e.closest("button, input, textarea, select, a, label, [contenteditable], [role=button], [role=tab], [role=switch]");
  }, [x, y]);

  // 1. Every page's top band (the 44 px title row and the gaps around it, whatever is under it) drags the window, scrolled or not
  const pages = [["Rings", () => nav("Rings")], ["Models", () => nav("Models")], ["Shortcuts", () => nav("Shortcuts")],
    ...["Chat panel", "Theme", "File search", "System", "Backup"].map((t) => [t, () => sec(t)])];
  for (const [name, go] of pages) {
    await go();
    await p.clock.runFor(300);   // the page's replies from the mock host (40 ms) have filled it in
    await p.evaluate(() => { const c = document.querySelector(".canvas"); if (c) c.scrollTop = 400; });   // scrolled: the band stays
    let tried = 0;
    for (const x of [30, 120, 300, 560, 760, 900]) for (const y of [4, 28, 52]) {
      if (await interactiveAt(x, y)) continue;
      tried++;
      ok(await dragFrom(x, y), `${name}: a drag from (${x}, ${y}) in the top band moves the window`);
    }
    ok(tried >= 8, `${name}: the band has plenty of plain places to grab (${tried})`);
    // a button in the band still clicks and doesn't move the window
    const btn = await p.$(".page-top button, .page-head button, .rb-top button");
    if (btn) {
      const b = await btn.boundingBox(), a = await p.evaluate(() => { const r = document.getElementById("app").getBoundingClientRect(); return { l: r.left, t: r.top }; });
      ok(!(await dragFrom(b.x + b.width / 2 - a.l, b.y + b.height / 2 - a.t)), `${name}: a drag that starts on a button in the band doesn't move the window`);
    }
    // under the band, the page isn't a handle
    if (!(await interactiveAt(14, 100))) ok(!(await dragFrom(14, 100)), `${name}: below the band the window isn't dragged`);
  }
  await p.evaluate(() => { window.mockDrags = []; });

  // 2. No text selection in the chrome; fields and copyable output keep theirs
  await nav("Rings");
  await p.waitForSelector(".sh-grid .sc-main");
  const us = (sel) => p.$eval(sel, (e) => getComputedStyle(e).userSelect);
  ok((await us("body")) === "none" && (await us(".nav-b")) === "none" && (await us("h2")) === "none" && (await us(".sc-l")) === "none", "chrome text: user-select none");
  ok((await us(".search input")) === "text", "the search field: user-select text");
  ok((await p.$eval("body", (e) => document.querySelectorAll("input, textarea").length)) > 0, "there are fields to check");
  const noText = async (what, x0, y0, x1, y1) => {
    await p.mouse.move(x0, y0); await p.mouse.down(); await p.mouse.move(x1, y1, { steps: 8 }); await p.mouse.up();
    ok((await p.evaluate(() => String(getSelection()))) === "", `a drag across ${what} selects nothing`);
  };
  await noText("the nav", 20, 120, 200, 400);
  await noText("the shelf", 1000, 100, 1340, 700);
  await p.keyboard.press("Control+A");
  ok((await p.evaluate(() => String(getSelection()).trim())) === "", "Select all in the chrome selects nothing");
  await p.fill(".search input", "improve");
  await p.dblclick(".search input");
  ok((await p.$eval(".search input", (e) => e.selectionEnd - e.selectionStart)) > 0, "text in a field still selects");
  await p.fill(".search input", "");
  // the selectable output classes
  const sel = await p.evaluate(() => { const d = document.createElement("div"); d.className = "try-out"; document.body.appendChild(d); const v = getComputedStyle(d).userSelect; d.remove(); return v; });
  ok(sel === "text", "a run's result can be selected and copied");

  // 3. The shelf's picker tiles: the icon at the 10 px padding, the label 8 px after it (boxes within 1 px; the capitals' middle within 1.5 px)
  const measure = () => p.evaluate(() => [...document.querySelectorAll(".sh-grid .sc-main")].map((b) => {
    const bb = b.getBoundingClientRect(), ic = b.querySelector("svg, img").getBoundingClientRect(), l = b.querySelector(".sc-l"), lb = l.getBoundingClientRect();
    const cs = getComputedStyle(l), m = document.createElement("canvas").getContext("2d");
    m.font = `${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
    const probe = document.createElement("span"); probe.style.cssText = "display:inline-block;width:0;height:0"; l.appendChild(probe);
    const base = probe.getBoundingClientRect().bottom; probe.remove();
    const mid = bb.top + bb.height / 2;
    const gl = Math.min(ic.left, lb.left), gr = Math.max(ic.right, lb.right);
    return { t: l.textContent, dx: gl - bb.left - 10, room: bb.right - 10 - gr, gap: lb.left - ic.right, dIcon: ic.top + ic.height / 2 - mid, dBox: lb.top + (lb.height + parseFloat(cs.marginBottom)) / 2 - mid,
      dCap: base - m.measureText("H").actualBoundingBoxAscent / 2 - mid, clipped: l.scrollHeight > l.clientHeight, one: l.scrollHeight < 20, w: bb.width, lw: lb.width };
  }));
  const ms = await measure();
  ok(ms.length >= 12, "the shelf has its pills: " + ms.length);
  for (const m of ms) {
    ok(Math.abs(m.dx) <= 1 && m.room >= -0.5, `"${m.t}": icon at the left padding, nothing in the right one (${m.dx.toFixed(2)}, ${m.room.toFixed(2)})`);
    ok(Math.abs(m.gap - 8) <= 0.5, `"${m.t}": 8 px between icon and label (${m.gap.toFixed(2)})`);
    ok(Math.abs(m.dIcon) <= 1 && Math.abs(m.dBox) <= 1, `"${m.t}": icon and label box centred vertically (${m.dIcon.toFixed(2)}, ${m.dBox.toFixed(2)})`);
    ok(!m.one || Math.abs(m.dCap) <= 1.5, `"${m.t}": on one line, the capitals' middle meets the icon's (${m.dCap.toFixed(2)})`);   // (two lines: the icon on the pair's middle)
  }
  // a label too long for two lines ends in … before the right padding
  await p.evaluate(() => { document.querySelector(".sh-grid .sc-l").textContent = "Improve, after a very long label that cannot fit"; });
  const lg = (await measure())[0];
  ok(lg.clipped && Math.abs(lg.dx) <= 1 && Math.abs(lg.room) <= 0.5 && lg.w === ms[0].w, `a long label is clipped with an ellipsis at the right padding (${lg.dx.toFixed(2)}, ${lg.room.toFixed(2)}, tile ${lg.w})`);
  ok(await p.$eval(".sh-grid .sc-l", (e) => getComputedStyle(e).textOverflow === "ellipsis"), "long labels get an ellipsis");
  await p.screenshot({ path: path.join(out, "settings-shelf-centred.png"), clip: { x: 1000, y: 56, width: 360, height: 825 } });
  await p.evaluate(() => { document.querySelector(".sh-grid .sc-l").textContent = "Ask AI"; });
  // the ring's own pills share the label rule
  const ring = await p.$$eval(".ring-stage .rpill", (a) => a.map((b) => { const l = b.querySelector(".rl"), bb = b.getBoundingClientRect(), lb = l && l.getBoundingClientRect(); return l ? Math.abs(lb.top + lb.height / 2 - (bb.top + bb.height / 2)) : 0; }));
  ok(ring.every((d) => d <= 1), "the ring's pills: label centred vertically too");

  // 4. Errors, trace lines and fetch errors select and copy
  const selOf = (cls, tag = "div") => p.evaluate(([cls, tag]) => { const d = document.createElement(tag); d.className = cls; document.body.appendChild(d); const v = getComputedStyle(d).userSelect; d.remove(); return v; }, [cls, tag]);
  for (const [cls, tag] of [["pat-hint bad", "p"], ["test-res bad", "p"], ["try-trace", "ul"], ["try-out", "div"], ["load-err", "p"]]) ok((await selOf(cls, tag)) === "text", `.${cls.replace(" ", ".")} text selects`);
  await p.evaluate(() => { window.mockDrags = []; const d = document.createElement("div"); d.className = "try-out"; d.id = "selTest"; d.textContent = "error text"; d.style.cssText = "position:absolute;left:300px;top:10px;width:120px;z-index:9"; document.getElementById("app").appendChild(d); });
  ok(!(await dragFrom(340, 20)), "a press on selectable text in the band selects, it doesn't drag the window");
  await p.evaluate(() => document.getElementById("selTest").remove());

  // 5. Rounded corners: in Rondell (no body.mock) the page clips to the window's radius, which settings.rs's RADIUS (the glass
  // and the click region) equals; the gesture recorder's full-window dialog makes it square
  const clip = () => p.evaluate(() => getComputedStyle(document.body).clipPath);
  await p.evaluate(() => document.body.classList.remove("mock"));
  ok((await clip()) === "inset(0px round 14px)", "the page clips to 14 px corners: " + (await clip()));
  const r5 = await p.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--r5").trim());
  const rs = fs.readFileSync(path.join(root, "src", "settings.rs"), "utf8").match(/const RADIUS: f32 = ([\d.]+);/);
  ok(rs && parseFloat(rs[1]) + "px" === r5, `settings.rs RADIUS (${rs && rs[1]}) equals --r5 (${r5})`);
  await p.evaluate(() => { const b = document.createElement("div"); b.className = "backdrop full"; b.id = "fullTest"; document.getElementById("layer").appendChild(b); });
  ok((await clip()) === "none", "covering the monitor, the corners are square");
  await p.evaluate(() => { document.getElementById("fullTest").className = "backdrop full out"; });
  ok((await clip()) !== "none", "a leaving full dialog gives the corners back");
  await p.evaluate(() => { document.getElementById("fullTest").remove(); document.body.classList.add("mock"); });
  ok((await clip()) === "none", "the mock draws its own window");

  // 6. Narrow window: .view scrolls, and its scrollbar in the top band scrolls instead of dragging the window
  const real = await chromium.launch({ ignoreDefaultArgs: ["--hide-scrollbars"], ...(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {}) });
  const q = await real.newPage({ viewport: { width: 700, height: 600 } });
  await q.clock.install();
  q.on("pageerror", (e) => errors.push(e.message));
  await q.addInitScript((o) => { window.rondellMock = o; }, { settings: clone(DEFAULTS), defaults: clone(DEFAULTS) });
  await q.goto(page);
  await q.waitForSelector(".nav-b");
  await q.click("#nav .nav-b:has-text('Models')");
  await q.clock.runFor(300);
  await q.evaluate(() => { const v = document.querySelector(".view"); v.style.overflowY = "scroll"; v.style.scrollbarWidth = "auto"; });
  const vb = await q.$eval(".view", (v) => { const r = v.getBoundingClientRect(); return { r: r.right, t: r.top, gap: v.offsetWidth - v.clientWidth }; });
  ok(vb.gap > 4, "the narrow window's page has a scrollbar to press: " + vb.gap);
  const qDrags = () => q.evaluate(() => (window.mockDrags || []).length);
  await q.mouse.move(vb.r - 5, vb.t + 20); await q.mouse.down(); await q.mouse.move(vb.r - 5, vb.t + 60, { steps: 3 }); await q.mouse.up();
  ok((await qDrags()) === 0, "a press on the scrollbar inside the top band doesn't drag the window");
  await q.mouse.move(14, 20); await q.mouse.down(); await q.mouse.move(40, 40, { steps: 3 }); await q.mouse.up();
  ok((await qDrags()) > 0, "the nav head still drags the window in a narrow window");
  await real.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`settings-chrome: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
