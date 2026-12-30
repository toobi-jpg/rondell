// The pill editor's canvas, on the mock host: a control shown on hover or focus never overlaps another element and is
// never clipped. Generic over cards (.step-head, the pill) and their controls (grip, Run, remove, a lane card's too),
// so a new card or control is covered as it comes: hovered with the mouse and focused from the keyboard, each control
// now shown keeps clear of every other card, every other control (hidden ones too: they still take clicks), the lanes'
// labels and Undo, and lies inside the canvas's visible area; with nothing hovered, no two cards' hang zones (the card
// and its controls) meet; the builder is its own container under the canvas, so no card or + ever lies under it. A
// straight pill, an If with two filled lanes, lanes nested three deep, a lane that ends beside an empty one, and uneven
// lanes with a nested If, at 1360x900 down to 900x552. At the largest size, the line's layout too (and again after a
// keyboard move): every gap's + in the middle of the span its chips leave (a lane's tail: above its corner) and on the
// line; a + only in a gap; a tail only on a lane that carries on, down to the lanes' bottom; the join dot iff one does,
// under the card's centre on the lanes' bottom; two equal lanes meeting under the card, each label centred on its lane;
// no label, +, card, chip or dot on another; no .lane-then or .lane-end. node tests/canvas-controls.test.js [out dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

const ifOf = (yesSteps, noSteps) => ({ type: "if", source: "selection", test: "link", yes: "stop", no: "stop", yesSteps, noSteps });
const STRAIGHT = { id: "p_straight", label: "Straight", slot: "", input: "selection", hint: "", steps: [
  { type: "ai", model: "haiku", instruction: "Fix it.", message: "{selection}" },
  { type: "open", url: "https://www.imdb.com" },
  { type: "panel", action: "close" },
  { type: "readfile", file: "" },
  { type: "wait", ms: 500 },
] };
const LANES = { id: "p_lanes", label: "Lanes", slot: "", input: "selection", hint: "", steps: [
  ifOf([{ type: "open", url: "{link}" }, { type: "notify", text: "Hi" }],
    [{ type: "ai", model: "haiku", instruction: "Fix it.", message: "{selection}" }, { type: "panel", action: "close" }]),
] };
// root If > yes: If > yes: If (no lanes of its own) and a step; every other lane filled; a step after the root If
const NESTED = { id: "p_nested", label: "Nested", slot: "", input: "selection", hint: "", steps: [
  ifOf([ifOf([ifOf([], []), { type: "notify", text: "Hi" }], [{ type: "open", url: "{link}" }])],
    [{ type: "ai", model: "haiku", instruction: "Fix it.", message: "{selection}" }, { type: "notify", text: "Hi" }]),
  { type: "panel", action: "close" },
] };
// a lane that ends (a Stop) beside an empty one, then a step after the If
const ENDS = { id: "p_ends", label: "Ends", slot: "", input: "selection", hint: "", steps: [
  ifOf([{ type: "notify", text: "Hi" }, { type: "stop" }], []),
  { type: "panel", action: "close" },
] };
// lanes of 3 and 1 steps (the yes lane's last gives text: its tail holds a chip), then an If at the end of the no lane:
// one lane finds files (ends), the other is empty
const UNEVEN = { id: "p_uneven", label: "Uneven", slot: "", input: "selection", hint: "", steps: [
  ifOf([{ type: "open", url: "{link}" }, { type: "notify", text: "Hi" }, { type: "ai", model: "haiku", instruction: "Fix it.", message: "{selection}" }],
    [{ type: "notify", text: "Hi" }, ifOf([{ type: "files", query: "{selection}" }], [])]),
] };
// after the layout's first check, one keyboard move on the canvas: the grip to focus, the key, and what is drawn after it
// (the yes lane, which ended, now carries on; the nested If moves up the no lane)
const ROOT = ".ed-steps > .steps > .step > .lanes > .lane";
const MOVES = {
  ends: [`${ROOT}[data-side=yes] > .steps > .step:first-child > .step-head .grip`, "ArrowDown", `${ROOT}[data-side=yes][data-ends=false] > .lane-tail`],
  uneven: [`${ROOT}[data-side=no] > .steps > .step:last-child > .step-head .grip`, "ArrowUp", `${ROOT}[data-side=no] > .steps > .step:first-child > .lanes`],
};
// the Settings window is 1360x900 clamped to the work area; the narrowest is a 3:2 laptop at its largest scale
const SIZES = [[1360, 900], [1076, 700], [1036, 700], [900, 552]];
const CANVASES = [["straight", STRAIGHT], ["lanes", LANES], ["nested", NESTED], ["ends", ENDS], ["uneven", UNEVEN]];

// In the page: the geometry, one call per card (failures come back as strings that name the card, control, obstacle and rects)
function geometry() {
  const CARD = ".step-head, .rpill.ed-pill";
  const CTL = 'button, a[href], input, select, textarea, [tabindex]:not([tabindex="-1"]), [role=button]';
  const TOL = 0.5;
  const canvas = () => document.querySelector(".ed-canvas");
  const rendered = (e) => {
    const cs = getComputedStyle(e), r = e.getBoundingClientRect();
    return cs.display !== "none" && cs.visibility !== "hidden" && r.width > 0 && r.height > 0;
  };
  const shown = (e) => {
    if (!rendered(e)) return false;
    for (let a = e; a; a = a.parentElement) if (parseFloat(getComputedStyle(a).opacity) <= 0) return false;
    return true;
  };
  const cards = () => [...canvas().querySelectorAll(CARD)];
  const name = (card) => {
    const s = card.querySelector(".step-sum");
    return JSON.stringify(s ? s.textContent : card.getAttribute("aria-label") || "." + [...card.classList].join("."));
  };
  const what = (e) => e.tagName.toLowerCase() + "." + [...e.classList].join(".") + (e.getAttribute("aria-label") ? ` "${e.getAttribute("aria-label")}"` : "");
  const controls = (card) => [...card.querySelectorAll(CTL)].filter((e) => e.closest(CARD) === card && !e.matches(".step-main") && rendered(e));
  const rect = (e) => { const r = e.getBoundingClientRect(); return { l: r.left, t: r.top, r: r.right, b: r.bottom }; };
  // the join's dot is its ::before, placed from the join's box
  const dot = (j) => {
    const r = j.getBoundingClientRect(), s = getComputedStyle(j, "::before"), l = r.left + parseFloat(s.left), t = r.top + parseFloat(s.top);
    return { l, t, r: l + parseFloat(s.width), b: t + parseFloat(s.height) };
  };
  const fmt = (r) => `[${r.l.toFixed(1)},${r.t.toFixed(1)} → ${r.r.toFixed(1)},${r.b.toFixed(1)}]`;
  const meet = (a, b) => a.l < b.r - TOL && b.l < a.r - TOL && a.t < b.b - TOL && b.t < a.b - TOL;
  const inside = (a, b) => a.l >= b.l - TOL && a.r <= b.r + TOL && a.t >= b.t - TOL && a.b <= b.b + TOL;
  const area = () => {
    const c = canvas(), r = c.getBoundingClientRect();
    const l = r.left + c.clientLeft, t = r.top + c.clientTop;
    return { l: Math.max(l, 0), t: Math.max(t, 0), r: Math.min(l + c.clientWidth, innerWidth), b: Math.min(t + c.clientHeight, innerHeight) };
  };
  const obstacles = (card) => {
    const os = cards().filter((c) => c !== card && rendered(c)).map((c) => ({ what: "card " + name(c), r: rect(c) }));
    for (const e of canvas().querySelectorAll(CTL)) if (!card.contains(e) && !e.contains(card) && rendered(e)) os.push({ what: what(e), r: rect(e) });
    for (const e of canvas().querySelectorAll(".lane-h")) if (rendered(e)) os.push({ what: "lane label " + JSON.stringify(e.textContent), r: rect(e) });
    const u = document.querySelector(".ed-main > .undo-b");
    if (u && shown(u)) os.push({ what: "Undo", r: rect(u) });
    return os;
  };
  const check = (card, ctls, how) => {
    const fails = [], os = obstacles(card), vis = area();
    for (const c of ctls) {
      const r = rect(c);
      for (const o of os) if (meet(r, o.r)) fails.push(`${how} ${name(card)}: ${what(c)} ${fmt(r)} overlaps ${o.what} ${fmt(o.r)}`);
      if (!inside(r, vis)) fails.push(`${how} ${name(card)}: ${what(c)} ${fmt(r)} is clipped by the canvas's visible area ${fmt(vis)}`);
    }
    return fails;
  };
  // waits out a reveal's scroll: the canvas's scroll unchanged for 3 frames (at least 2 frames in all)
  const settle = () => new Promise((res) => {
    let last = "", same = 0, k = 0;
    const f = () => {
      const c = canvas(), s = c.scrollLeft + "," + c.scrollTop;
      same = s === last ? same + 1 : 0; last = s;
      if (same >= 3 || ++k > 120) res(); else requestAnimationFrame(f);
    };
    requestAnimationFrame(f);
  });
  let home = [0, 0];
  window.__cc = {
    count() { const c = canvas(); home = [c.scrollLeft, c.scrollTop]; return cards().length; },
    // each card from the editor's opening view: back to its scroll, then the least scrolling that brings the card's
    // whole card into the canvas's visible area (a user points at a card they can
    // see); a card past an edge comes in until that edge of it meets the area's. Playwright's
    // hover would centre it, hiding a clipped control. Its centre, or null if it's still covered.
    aim(i) {
      const c = canvas(), card = cards()[i];
      c.scrollTo(...home);
      const pt = area;
      const mid = () => { const r = card.getBoundingClientRect(); return { r, x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }; };
      let { r, x, y } = mid(), v = pt();
      const dx = r.left < v.l ? r.left - v.l : r.right > v.r ? r.right - v.r : 0, dy = r.top < v.t ? r.top - v.t : r.bottom > v.b ? r.bottom - v.b : 0;
      if (dx || dy) c.scrollBy(dx, dy);
      ({ x, y } = mid()); v = pt();
      const e = document.elementFromPoint(x, y);
      return x > v.l && x < v.r && y > v.t && y < v.b && e && card.contains(e) ? { x, y, l: card.getBoundingClientRect().left } : null;
    },
    async hovered(i) {
      await settle();
      const card = cards()[i], ctls = controls(card).filter(shown);
      return { head: card.matches(".step-head"), shown: ctls.length, fails: check(card, ctls, "hovered") };
    },
    async focused(i) {
      const fails = [];
      let checked = 0;
      for (const c of controls(cards()[i])) {
        canvas().scrollTo(...home);
        await settle();
        c.focus();
        await settle();
        const card = cards()[i];
        if (document.activeElement === c && shown(c)) { checked++; fails.push(...check(card, [c], "focused")); }
      }
      document.activeElement && document.activeElement.blur();
      return { head: cards()[i].matches(".step-head"), checked, fails };
    },
    zones() {
      const zs = cards().filter(rendered).map((c) => ({ card: c, rs: [{ what: "its card", r: rect(c) }, ...controls(c).map((e) => ({ what: what(e), r: rect(e) }))] }));
      const fails = [];
      for (let i = 0; i < zs.length; i++) for (let j = i + 1; j < zs.length; j++)
        for (const a of zs[i].rs) for (const b of zs[j].rs) if (meet(a.r, b.r))
          fails.push(`at rest ${name(zs[i].card)} (${a.what} ${fmt(a.r)}) meets ${name(zs[j].card)} (${b.what} ${fmt(b.r)})`);
      return fails;
    },
    // the builder under the canvas scrolled to its end: no card and no + under it, its centre hits it, its container the
    // canvas's width, 10 px below it; also the lowest card's centre, for the pointer
    async end(scroll) {
      const c = canvas(), ag = document.querySelector(".ed-agent"), fails = [];
      if (!ag || !shown(ag)) return { fails: ["no builder bar"] };
      if (scroll) c.scrollTo(home[0], c.scrollHeight);
      ag.scrollIntoView({ block: "nearest" });   // (a narrow window stacks the page, which then scrolls)
      await settle();
      const b = rect(ag), x = (b.l + b.r) / 2, y = (b.t + b.b) / 2, e = document.elementFromPoint(x, y);
      if (!e || !ag.contains(e)) fails.push(`at the end: the builder bar's centre (${x.toFixed(1)},${y.toFixed(1)}) hits ${e ? what(e) : "nothing"}, not the bar`);
      // The bar 44 high, flat in its container, which is as wide as the canvas's and 10 px under it
      const bb = ag.querySelector(".ag-bar").getBoundingClientRect(), wr = rect(ag.closest(".ag-wrap")), cr = rect(c.parentElement);
      if (Math.round(bb.height) !== 44 || Math.abs(wr.l - cr.l) > 1 || Math.abs(wr.r - cr.r) > 1 || Math.abs(wr.t - cr.b - 10) > 1)
        fails.push(`the builder isn't 44 high in a container as wide as the canvas, 10 under it: ${fmt(rect(ag.querySelector(".ag-bar")))} in ${fmt(wr)}, canvas ${fmt(cr)}`);
      for (const k of [...cards(), ...c.querySelectorAll(".gap-add, .add-step")]) if (rendered(k) && meet(rect(k), b))
        fails.push(`at the end: ${k.matches("button") ? what(k) : "card " + name(k)} ${fmt(rect(k))} under the builder bar ${fmt(b)}`);
      const low = cards().filter(rendered).reduce((p, k) => (rect(k).b > rect(p).b ? k : p)), r = rect(low);
      return { fails, x: (r.l + r.r) / 2, y: (r.t + r.b) / 2 };
    },
    // the line's layout (size-independent): each gap's + centred in its free span, lanes forking evenly under their card
    // and meeting at the join dot, a tail only where a lane carries on, and no label, +, card, chip or dot on another
    layout() {
      const fails = [], c = canvas(), mid = (r) => ({ x: (r.l + r.r) / 2, y: (r.t + r.b) / 2 }), near = (a, b, t) => Math.abs(a - b) <= t;
      const ADD = ".gap-add, .add-step", f1 = (v) => v.toFixed(1);
      for (const k of [".lane-then", ".lane-end"]) if (c.querySelector(k)) fails.push(`a ${k} is still drawn`);
      // every gap holds one +, in the middle of the span the chips leave it
      for (const g of [...c.querySelectorAll(".flow-gap")].filter(rendered)) {
        const gr = rect(g), adds = [...g.querySelectorAll(ADD)].filter(rendered), at = what(g) + " " + fmt(gr);
        if (adds.length !== 1) { fails.push(`${at} holds ${adds.length} + buttons, not 1`); continue; }
        const outs = g.querySelector(":scope > .outs"), top = outs && rendered(outs) ? rect(outs).b : gr.t;
        const bot = gr.b - (g.matches(".lane-tail") ? 10 : 0), a = rect(adds[0]), m = mid(a);
        if (!near(m.y, (top + bot) / 2, 1.5)) fails.push(`${at}: its + ${fmt(a)} centre y ${f1(m.y)}, not the middle ${f1((top + bot) / 2)} of its free span ${f1(top)}..${f1(bot)}`);
        if (!near(m.x, mid(gr).x, 1)) fails.push(`${at}: its + ${fmt(a)} centre x ${f1(m.x)}, off the line at ${f1(mid(gr).x)}`);
      }
      for (const b of [...c.querySelectorAll(ADD)].filter(rendered)) {
        const g = b.closest(".flow-gap");
        if (!g || !inside(rect(b), rect(g))) fails.push(`${what(b)} ${fmt(rect(b))} lies outside a gap ${g ? fmt(rect(g)) : "(none)"}`);
      }
      for (const ls of [...c.querySelectorAll(".lanes")].filter(rendered)) {
        const owner = ls.parentElement, head = owner.querySelector(":scope > .step-head"), lr = rect(ls), hx = mid(rect(head)).x;
        const lanes = [...ls.querySelectorAll(":scope > .lane")], own = (e, l) => e.closest(".lane") === l, at = `the lanes under ${name(head)}`;
        if (lanes.length !== 2) { fails.push(`${at}: ${lanes.length} lanes`); continue; }
        const [y, n] = lanes.map(rect);
        if (!near(y.r - y.l, n.r - n.l, 1)) fails.push(`${at}: unequal widths ${f1(y.r - y.l)} and ${f1(n.r - n.l)}`);
        if (!near(y.r, hx, 1) || !near(n.l, hx, 1)) fails.push(`${at}: they meet at ${f1(y.r)}/${f1(n.l)}, not under the card's centre ${f1(hx)}`);
        for (const l of lanes) {
          const side = `${at}, lane ${l.dataset.side}`, pill = l.querySelector(":scope > .lane-h .lane-l");
          if (!pill || !near(mid(rect(pill)).x, mid(rect(l)).x, 1)) fails.push(`${side}: its label ${pill ? fmt(rect(pill)) : "(none)"} isn't centred on the lane ${fmt(rect(l))}`);
          const gaps = [...l.querySelectorAll(".flow-gap")].filter((g) => own(g, l)), adds = [...l.querySelectorAll(ADD)].filter((b) => own(b, l) && rendered(b));
          if (adds.length !== gaps.length || adds.some((b) => !b.closest(".flow-gap"))) fails.push(`${side}: ${adds.length} + buttons in ${gaps.length} gaps`);
          const tail = l.querySelector(":scope > .flow-gap.lane-tail");
          if (l.dataset.ends === "true" && tail) fails.push(`${side} ends but has a .lane-tail`);
          if (l.dataset.ends === "false" && (!tail || !near(rect(tail).b, lr.b, 1))) fails.push(`${side} carries on but its tail ${tail ? fmt(rect(tail)) : "(none)"} doesn't reach the lanes' bottom ${f1(lr.b)}`);
        }
        const join = ls.nextElementSibling && ls.nextElementSibling.matches(".lane-join") ? ls.nextElementSibling : null, goes = lanes.some((l) => l.dataset.ends === "false");
        if (!!join !== goes || owner.querySelectorAll(":scope > .lane-join").length !== +goes) fails.push(`${at}: ${goes ? "a lane carries on but there's no" : "every lane ends but there's a"} .lane-join`);
        if (join) {
          const d = dot(join), m = mid(d);
          if (!near(m.x, hx, 1) || !near(m.y, lr.b, 1)) fails.push(`${at}: the join dot ${fmt(d)} centre (${f1(m.x)},${f1(m.y)}), not (${f1(hx)},${f1(lr.b)})`);
        }
      }
      const items = [
        ...[...c.querySelectorAll(".lane-l")].filter(rendered).map((e) => ({ what: "label " + JSON.stringify(e.textContent), r: rect(e) })),
        ...[...c.querySelectorAll(ADD)].filter(rendered).map((e) => ({ what: what(e), r: rect(e) })),
        ...cards().filter(rendered).map((e) => ({ what: "card " + name(e), r: rect(e) })),
        ...[...c.querySelectorAll(".o-chip")].filter(rendered).map((e) => ({ what: "chip " + JSON.stringify(e.textContent), r: rect(e) })),
        ...[...c.querySelectorAll(".lane-join")].map((e) => ({ what: "join dot", r: dot(e) })),
      ];
      for (let i = 0; i < items.length; i++) for (let j = i + 1; j < items.length; j++)
        if (meet(items[i].r, items[j].r)) fails.push(`${items[i].what} ${fmt(items[i].r)} overlaps ${items[j].what} ${fmt(items[j].r)}`);
      return fails;
    },
    // after a move: once every finite animation is done (the cards glide)
    settled: () => Promise.all(document.getAnimations().filter((a) => a.effect && a.effect.getComputedTiming().endTime !== Infinity).map((a) => a.finished.catch(() => {}))).then(settle),
    // index of a card for the screenshots
    pick(kind) {
      const cs = cards(), lane = cs.filter((c) => c.matches(".lane .step-head"));
      if (kind === "left") return cs.indexOf(lane.find((c) => c.closest(".lane").matches(":first-child")));
      if (kind === "right") return cs.indexOf(lane.find((c) => c.closest(".lane").matches(":last-child")));
      if (kind === "rightmost") return cs.indexOf(lane.reduce((a, c) => (rect(c).r > rect(a).r ? c : a)));
      const depth = (c) => { let d = 0; for (let a = c.parentElement; a; a = a.parentElement) d += a.matches(".lane"); return d; };
      return cs.indexOf(lane.reduce((a, c) => (depth(c) > depth(a) ? c : a)));
    },
  };
}

const SHOTS = [
  ["lanes", 1360, "left", "canvas-left-lane.png"],
  ["lanes", 1360, "right", "canvas-right-lane.png"],
  ["nested", 1360, "rightmost", "canvas-inspector-edge.png"],
  ["nested", 900, "deep", "canvas-narrow.png"],
];

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const t0 = Date.now();
  const browser = await launch(chromium, { fast: true });   // (#still=1: nothing endless moves, motion is instant)
  const errors = [];
  const settings = clone(DEFAULTS);
  settings.rings.find((r) => r.id === "text").pills.push(STRAIGHT, LANES, NESTED, ENDS, UNEVEN);
  const results = [], layouts = [];
  for (const [w, h] of SIZES) for (const [cname, pill] of CANVASES) {
    const label = `${cname} at ${w}x${h}`;
    const p = await browser.newPage({ viewport: { width: w, height: h } });
    p.on("pageerror", (e) => errors.push(e.message));
    await p.addInitScript((o) => { window.rondellMock = o; }, { settings, defaults: clone(DEFAULTS) });
    await p.addInitScript(geometry);
    await p.goto("file://" + path.join(root, "settings", "index.html") + "#still=1&page=rings&ring=text&edit=" + pill.id);
    await p.waitForSelector(".pill-panel .ed-canvas .step-sum");
    // the real mouse over card i (out of the canvas first, so the last card lets go); false if nothing brings it under the pointer
    const hover = async (i) => {
      await p.mouse.move(0, 0);
      const at = await p.evaluate((i) => window.__cc.aim(i), i);
      // in from the left, over the grip first, the way a pointer comes from the lane beside it
      if (at) { await p.mouse.move(at.l - 12, at.y); await p.mouse.move(at.x, at.y, { steps: 4 }); }
      return !!at;
    };
    const count = await p.evaluate(() => window.__cc.count());
    const want = { straight: 1 + 5, lanes: 1 + 5, nested: 1 + 8, ends: 1 + 4, uneven: 1 + 7 }[cname];
    ok(count === want, `${label}: ${want} cards (the pill, one per step): ${count}`);
    const fails = [];
    // 0. the line's layout, at the largest size only (it doesn't depend on the size)
    const big = w === SIZES[0][0];
    if (big) layouts.push({ label, fails: (await p.evaluate(() => window.__cc.layout())).map((f) => `${label}: ${f}`) });
    // 1. at rest: no two hang zones meet
    fails.push(...await p.evaluate(() => window.__cc.zones()));
    // 2. hovered with the mouse: what it shows keeps clear and stays in sight
    for (let i = 0; i < count; i++) {
      if (!(await hover(i))) { fails.push(`${label}: card ${i} can't be brought under the pointer`); continue; }
      const r = await p.evaluate((i) => window.__cc.hovered(i), i);
      if (r.head && !r.shown) fails.push(`${label}: hovering step card ${i} shows none of its controls`);
      fails.push(...r.fails);
    }
    // 3. from the keyboard: each control focused (keyboard modality first), with the mouse out of the canvas
    await p.mouse.move(0, 0);
    await p.keyboard.press("Tab");
    for (let i = 0; i < count; i++) {
      const r = await p.evaluate((i) => window.__cc.focused(i), i);
      if (r.head && !r.checked) fails.push(`${label}: focusing step card ${i}’s controls shows none of them`);
      fails.push(...r.fails);
    }
    // 4. scrolled to the end: the last card and its + clear of the builder bar, which stays on top, the lowest card hovered too
    await p.mouse.move(0, 0);
    const e = await p.evaluate(() => window.__cc.end(true));
    fails.push(...e.fails.map((f) => `${label}: ${f}`));
    await p.mouse.move(e.x, e.y, { steps: 4 });
    fails.push(...(await p.evaluate(() => window.__cc.end(false))).fails.map((f) => `${label}: hovered: ${f}`));
    results.push({ label, fails });
    for (const [c, sw, kind, file] of SHOTS) if (c === cname && sw === w) {
      await hover(await p.evaluate((k) => window.__cc.pick(k), kind));
      await p.evaluate(() => window.__cc.hovered(0));   // (waits out the reveal's scroll)
      await p.screenshot({ path: path.join(out, file) });
    }
    // 5. a step moved from the keyboard: once the cards stop gliding, the layout holds again
    if (big && MOVES[cname]) {
      const [grip, key, after] = MOVES[cname];
      await p.mouse.move(0, 0);
      await p.focus(grip);
      await p.keyboard.press(key);
      await p.waitForSelector(after, { timeout: 3000 });
      await p.evaluate(() => window.__cc.settled());
      await p.evaluate(() => document.activeElement && document.activeElement.blur());
      layouts.push({ label: label + " after a move", fails: (await p.evaluate(() => window.__cc.layout())).map((f) => `${label} after ${key}: ${f}`) });
    }
    await p.close();
  }
  const bad = results.filter((r) => r.fails.length);
  for (const r of bad) console.error(`${r.label}: ${r.fails.length} failures\n  ` + r.fails.slice(0, 4).join("\n  "));
  const lay = layouts.filter((r) => r.fails.length);
  for (const r of lay) console.error(`${r.label}: ${r.fails.length} layout failures\n  ` + r.fails.slice(0, 6).join("\n  "));
  ok(!bad.length, `controls on hover or focus overlap or are clipped in ${bad.length} of ${results.length} canvases (above)`);
  ok(layouts.length === CANVASES.length + Object.keys(MOVES).length, `the layout checked on every canvas and after every move: ${layouts.length}`);
  ok(!lay.length, `the line's layout is off in ${lay.length} of ${layouts.length} canvases (above)`);
  ok(!errors.length, "no page errors: " + errors.join(" | "));
  console.log(`canvas-controls: ${n} checks passed (${((Date.now() - t0) / 1000).toFixed(1)} s)`);
  await browser.close();
})().catch((e) => { console.error(e); process.exit(1); });
