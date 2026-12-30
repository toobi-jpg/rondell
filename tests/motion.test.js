// Motion in the Settings page: exits that leave nothing behind, popups that grow
// from their anchor, the segmented control's sliding fill, busy buttons, copy confirmation and reduced motion.
// Runs the page on the mock host with animations on (no #still=1). node tests/motion.test.js
// A check of motion mid-way holds it there (mid below: the animation timeline and the page's clock, which a busy PC would
// otherwise let run on past the frame looked at); the hover spring and the timers are stepped on the page's clock.
const fs = require("fs");
const path = require("path");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { until, pause, flushSave, answerLeave } = require("./lib/wait");
const { freeze, thaw, calm } = require("./lib/animation");
const page = "file://" + path.join(__dirname, "..", "settings", "index.html");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const goSection = async (p, name) => { await p.click("#nav .nav-b:has-text('Settings')"); await p.click(`#nav .nav-ring:has-text('${name}')`); };   // Settings → a section
const launch = () => require("./lib/browser").launch(chromium);

// An action that starts motion and a check of that motion mid-way. The page is still when it starts; from just before the
// action until the check is done, the document's animation timeline (tests/lib/animation.js: CSS and Web Animations, held at
// their first frame) and the page's own clock (the exits' fallback timers, the toasts' timeouts, the mock host's replies)
// stand still, so how far along the motion is when the check looks isn't up to the PC's speed. Then both go on (what
// the motion ends in is for the next step to wait for: calm).
// To the Rings page from anywhere: its row (away from Rings), or Back from a pill's editor; on the ring already, nothing
const toRings = async (q) => {
  const row = await q.$("#nav .nav-b[data-key='page:rings']");
  if (row) await row.click();
  else if (await q.$(".ed-back")) await q.click(".ed-back");
};
const mid = async (p, act, check) => {
  await calm(p, "html");
  await pause(p);
  await freeze(p);
  await act();
  await check();
  await thaw(p);
  await p.clock.resume();
};

// An exit's length, read where it starts (in mid's check, its animations held at their first frame): what animates on `sel`
// and in it (CSS or Web Animations) must all end within EXIT_MS in real
// time. That wait can then be as patient as a busy PC needs, and an exit that drags on still fails. Nothing animating fails
// too: the exit would be instant, and there'd be nothing to bound.
const EXIT_MS = 1000;
const exitWithin = async (p, sel, what) => {
  const ends = await p.$$eval(sel, (els) => els.flatMap((e) => e.getAnimations({ subtree: true })).map((a) => (a.effect ? a.effect.getComputedTiming().endTime : 0)));
  if (!ends.length) throw new Error(`${what}: nothing animates on ${sel}, so its exit can't be bounded`);
  if (Math.max(...ends) > EXIT_MS) throw new Error(`${what}: its animations on ${sel} run until ${Math.max(...ends)} ms (all: ${ends.join(", ")}), past the ${EXIT_MS} ms an exit is allowed`);
};

// One popIn: the ring's own pop-in has its own name, so popups no longer scale in from .85 (popups' look is menu.css;
// reduced motion swaps animation names for calmIn / calmOut, never redefines a keyframe)
const css = ["menu.css", "settings.css"].map((f) => fs.readFileSync(path.join(__dirname, "..", "settings", f), "utf8")).join("\n");
ok(css.match(/@keyframes popIn\b/g).length === 1 && /\.rpill\.enter \{ animation: pillIn/.test(css), "popIn is defined once, ring pills pop in with pillIn");
ok(!css.includes("prefers-reduced-motion"), "only Settings' Reduce motion (html.calm) reduces motion, not Windows' media query");

(async () => {
  const browser = await launch();
  const errors = [];
  const p = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  p.on("pageerror", (e) => errors.push(e.message));
  await p.addInitScript((s) => { window.rondellMock = { settings: s }; }, require("./lib/stock-rings").oldStock());
  await p.clock.install();   // time flows as usual until a check holds it
  await p.goto(page);
  await p.waitForSelector(".rpill");

  // The pill menu: grows from the pill, leaves with an exit, then is gone
  await calm(p, "html");   // (a click on a pill that is still popping in waits for it to stop, in steps of up to half a second)
  await p.click(".rpill >> nth=0", { button: "right" });
  await p.waitForSelector(".popup .opt:has-text('Remove')");
  ok((await p.$eval(".popup", (e) => getComputedStyle(e).animationName)) === "popIn", "the menu pops in");
  ok(/px (0(px)?|100%)$/.test(await p.$eval(".popup", (e) => e.style.transformOrigin)), "from its anchor's middle");
  await mid(p, () => p.keyboard.press("Escape"), async () => {
    ok(await p.$eval(".popup", (e) => e.classList.contains("out") && e.inert), "closing runs its exit, inert");
    await exitWithin(p, ".popup", "the menu's exit");
  });
  await p.waitForSelector(".popup", { state: "detached" });

  // The confirm dialog: rises in; on Cancel the app is usable at once and the backdrop leaves after its exit
  await p.click(".rpill >> nth=0", { button: "right" });
  await calm(p, "html");
  await p.click(".popup .opt:has-text('Remove')");
  await p.waitForSelector(".backdrop .modal");
  ok((await p.$eval(".modal", (e) => getComputedStyle(e).animationName)) === "modalIn", "the dialog rises in");
  const scrim = await p.$eval(".backdrop", (e) => { const s = getComputedStyle(e); return [s.backgroundColor, s.backdropFilter]; });
  ok(scrim[0] === "rgba(0, 0, 0, 0.4)" && scrim[1] === "none", "behind a dialog the page is 40 % darker, not blurred: " + scrim.join(" | "));
  const modalBg = await p.$eval(".modal", (e) => getComputedStyle(e).backgroundColor);
  ok(/^rgb\(/.test(modalBg), "the dialog itself is opaque, nothing behind shows through: " + modalBg);
  await mid(p, () => p.click(".modal-foot .btn:has-text('Cancel')"), async () => {
    ok(!(await p.$eval("#app", (e) => e.inert)), "the app is back at once");
    ok(await p.$eval(".backdrop", (e) => e.classList.contains("out")), "the dialog runs its exit");
    await exitWithin(p, ".backdrop", "the dialog's exit");
  });
  await p.waitForSelector(".backdrop", { state: "detached" });
  ok((await p.$$(".rpill")).length > 0 && (await p.$$(".popup")).length === 0, "nothing left behind");

  // Buttons and switches: press on a spring
  ok((await p.$eval(".btn", (e) => getComputedStyle(e).transitionTimingFunction)).includes("linear("), "buttons spring back");

  // Segmented (Settings → Chat panel → Text size): one fill slides to the picked segment
  await goSection(p, "Chat panel");
  const seg = ".seg[aria-label='Text size']";
  await p.waitForSelector(seg);
  await p.locator(seg).scrollIntoViewIfNeeded();
  await p.waitForFunction((s) => document.querySelector(s).classList.contains("has-ind"), seg);
  ok((await p.$eval(`${seg} .seg-b.on`, (e) => getComputedStyle(e).backgroundColor)) === "rgba(0, 0, 0, 0)", "the picked segment doesn't fill itself");
  const box = (sel) => p.$eval(sel, (e) => { const r = e.getBoundingClientRect(); return [Math.round(r.left), Math.round(r.width)].join(); });
  await mid(p, () => p.click(`${seg} .seg-b:not(.on) >> nth=0`), async () => {
    ok((await box(`${seg} .seg-ind`)) !== (await box(`${seg} .seg-b.on`)), "the fill glides rather than jumping");
  });
  await calm(p, "html");
  ok((await box(`${seg} .seg-ind`)) === (await box(`${seg} .seg-b.on`)), "and lands on the picked segment");

  // A picked choice card shows by its teal alone: no tick
  const fill = (sel) => p.$eval(sel, (e) => getComputedStyle(e).backgroundColor);
  ok(!(await p.$(".mode-card .tick")) && (await fill(".mode-card[aria-checked='true']")) !== (await fill(".mode-card:not([aria-checked='true'])")), "a picked choice card has no tick, its fill marks it");

  // Models → Local → Test: busy, then the answer; the button comes back as it was
  await p.click("#nav >> text=Models");
  const lrow = ".prow:has-text('Local')";
  await calm(p, "html");
  await p.click(lrow);
  const test = "#modInsp button:has-text('Test')";
  const w0 = await p.$eval(test, (e) => e.offsetWidth);
  await calm(p, "html");
  await pause(p);   // the mock host answers a test 40 ms after it is asked: the busy state is checked before it can
  await p.click(test);
  ok(await p.$eval("#modInsp .test-res", (e) => e.classList.contains("busy") && e.textContent === ""), "Testing shows in the button, not as a line");
  await p.clock.resume();
  await p.waitForSelector("#modInsp .test-res.ok, #modInsp .test-res.bad");
  ok(await p.$eval(test, (e) => !e.disabled && !e.classList.contains("busy") && !e.style.minWidth), "the button is back");
  ok((await p.$eval(test, (e) => e.offsetWidth)) === w0, "at its width");

  // Run → Last run's Copy says Copied with a check, then goes back
  await toRings(p);
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await p.click(".rpill:has-text('Spelling')");   // a rewrite: its run has a result
  await p.waitForSelector(".pill-panel .step .st-go");
  await calm(p, "html");
  await pause(p);   // the mock's 500 ms to a result and Copy's 1.5 s as Copied are the page's timers: stepped here, not waited for
  await p.click(".ed-steps > .steps > .step:last-child > .step-head > .st-go");
  await p.clock.runFor(600);
  await p.waitForSelector(".ins-result .btn");   // the last step's card lists the result
  await p.click(".ins-result .btn");
  ok(await p.$eval(".ins-result .btn", (e) => e.classList.contains("done") && e.textContent === "Copied"), "Copy says Copied");
  await p.clock.runFor(1600);
  await p.waitForFunction(() => document.querySelector(".ins-result .btn").textContent === "Copy", null, { timeout: 2500 });
  await p.clock.resume();

  // The nav: one highlight that glides to where you are; the row it's on doesn't fill itself
  const rect = (sel) => p.$eval(sel, (e) => { const r = e.getBoundingClientRect(); return [r.left, r.top, r.width, r.height].map(Math.round).join(); });
  await calm(p, "html");
  ok(await p.$eval("#nav", (e) => e.classList.contains("has-ind")), "the nav has its highlight");
  ok((await rect(".nav-ind")) === (await rect(".nav-ring.on")), "on the open pill's ring: " + (await rect(".nav-ind")) + " vs " + (await rect(".nav-ring.on")));
  await mid(p, () => p.click("#nav >> text=Models"), async () => {
    ok((await p.$eval("#view > .page", (e) => e.getAnimations().length > 0 && !e.classList.contains("fade-in"))), "a page comes in from the side you moved toward");
    // (a few real frames on: what a frame's ResizeObserver would do to the highlight has happened, however fast this check runs)
    await p.evaluate(() => { window.__frames = 0; });
    await until(p, () => ++window.__frames > 3, null, { what: "a few frames" });
    ok((await rect(".nav-ind")) !== (await rect(".nav-b[aria-current='page']")), "the highlight glides");
  });
  await calm(p, "html");
  ok((await rect(".nav-ind")) === (await rect(".nav-b[aria-current='page']")), "and lands on Models");
  ok((await p.$eval(".nav-b[aria-current='page']", (e) => getComputedStyle(e).backgroundColor)) === "rgba(0, 0, 0, 0)", "which doesn't fill itself");
  await mid(p, () => p.click("#nav >> text=Rings"), async () => {
    ok(await p.$eval(".nav-rings", (e) => e.getAnimations().length > 0), "the rings open under Rings");
  });
  await calm(p, "html");
  ok((await rect(".nav-ind")) === (await rect(".nav-ring.on")), "the highlight goes to the shown ring");
  ok((await p.$eval(".nav-ind", (e) => getComputedStyle(e).transitionDuration)) === "0.2s, 0.2s, 0.2s, 0.2s", "the highlight glides in 200 ms");
  // another ring while the trigger's pane is open: the pane gives way to the tab at once, no slide-in or card stagger
  await p.click(".when-edit");
  await p.waitForSelector(".insp.when-pane");
  await mid(p, () => p.click(".nav-rings .nav-ring:not(.on) >> nth=0"), async () => {
    await p.waitForSelector("aside.insp:not(.when-pane)");
    const came = await p.$eval("aside.insp", (e) => e.getAnimations({ subtree: true }).filter((a) => !(a instanceof CSSTransition) && !(a instanceof CSSAnimation)).map((a) => a.effect.target.className));
    ok(!came.length, "a ring switch from the trigger's pane shows the tab at once: " + came.join());
  });
  await calm(p, "html");

  // Saved: the word and a check that draws itself
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await p.waitForSelector(".rpill");
  await calm(p, "html");
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await mid(p, () => p.click(".pane-tabs .seg-b:has-text('Add pill')"), async () => {
    await p.waitForSelector(".shelf .scard", { state: "attached" });   // (held at their first frame, a card may have no size yet)
    ok(await p.$eval(".shelf .sh-list", (e) => [...e.querySelectorAll(".scard")].slice(0, 3).every((c) => c.getAnimations().length > 0)), "the Add pill tab's cards rise in, one after another");
  });
  // a search: the cards that stay glide, new ones fade in, no stagger
  await mid(p, () => p.fill(".shelf .search input", "rew"), async () => {
    ok(await p.$eval(".shelf .sh-list", (e) => [...e.querySelectorAll(".scard")].some((c) => c.getAnimations().length > 0)), "cards glide or fade in when the list changes");
  });
  await p.fill(".shelf .search input", "");
  await pause(p);   // the toasts below go on 4 s timers and Saved on a 2.2 s one: held while they are checked, so no check is late
  await p.click(".shelf .scard .sc-main >> nth=0");
  await p.waitForSelector(".rpill.new");
  ok((await p.$eval(".rpill.new", (e) => getComputedStyle(e).animationName)).startsWith("pillGrow"), "a new pill springs up");
  await flushSave(p);   // saved now, not after its 400 ms debounce
  await p.clock.runFor(100);   // the mock host's answer to it comes 40 ms later
  await p.waitForSelector("#saved.on svg");
  ok((await p.textContent("#saved")) === "Saved", "Saved, with a check");

  // Toasts: a stack, fanned out on hover
  await p.click(".shelf .scard .sc-main >> nth=2");
  await calm(p, ".toasts");
  const toasts = () => p.$$eval(".toast:not(.out)", (ts) => ts.map((t) => [t.classList.contains("behind"), t.getBoundingClientRect().bottom]));
  let ts = await toasts();
  ok(ts.length === 2 && ts[0][0] && !ts[1][0] && Math.abs(ts[0][1] - ts[1][1] - 8) <= 1, "the older toast is tucked behind the newer one, its edge 8 px below: " + JSON.stringify(ts));
  await p.hover(".toast:last-child");
  await calm(p, ".toasts");
  ts = await toasts();
  ok(!ts[0][0] && ts[0][1] - ts[1][1] > 30, "hovering fans them out, downward: " + JSON.stringify(ts));
  // the bridge: from the newest down across the gap to the older one, in small steps, the stack stays fanned
  const fan = await p.evaluate(() => { const b = [...document.querySelectorAll(".toast:not(.out)")].map((t) => t.getBoundingClientRect()); return { x: (b[1].left + b[1].right) / 2, from: b[1].bottom - 2, to: b[0].top + 2, gap: b[0].top - b[1].bottom }; });
  ok(fan.gap > 0, "the fanned toasts have a gap: " + JSON.stringify(fan));
  for (let y = fan.from; y <= fan.to; y += 1) {
    await p.mouse.move(fan.x, y);
    ok(await p.$eval(".toast:not(.out)", (t) => !t.classList.contains("behind")), "the stack stays fanned over the gap, at y " + y);
  }
  await p.hover(".toast:last-child");
  await p.click(".toast:last-child .btn");   // Edit: the toast leaves
  ok(await p.$eval(".toast:last-child", (e) => e.classList.contains("out")), "a toast runs its exit");
  ok(await p.$eval(".toast:last-child", (e) => / translateY\(-8px\)$/.test(e.style.transform)), "upward: " + (await p.$eval(".toast:last-child", (e) => e.style.transform)));
  await p.mouse.move(0, 0);
  // Its removal is a 220 ms timer of the page's (a transition that may be over by now is nothing to read): the clock is stepped
  // by EXIT_MS, and being paused it can't go further, so the toast is gone within that or the wait below fails
  await p.clock.runFor(EXIT_MS);
  await until(p, () => document.querySelectorAll(".toast.out").length === 0, null, { what: "the toast that left to be gone (its exit is a 220 ms timer)" });
  await p.clock.resume();
  await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
  // it enters from above: the first inline transform, which its transition starts from
  const enter = await p.evaluate(() => {
    toast({ text: "Comes in" });
    const a = document.querySelector(".toast").getAnimations().find((x) => x.transitionProperty === "transform");
    return a && a.effect.getKeyframes()[0].transform;
  });
  ok(enter && /translateY\(-16px\)/.test(enter), "a toast drops in from above, 16 px: " + enter);
  await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));

  // A toast's place: in the top bar, centred on the page column, clear of the close button and the page's title row, over a
  // modal. The mock caps .app at 1360 x 900: these viewports are under that
  const toastSpot = async (where) => {
    await p.evaluate(() => { document.querySelectorAll(".toast").forEach((t) => t.remove()); toast({ text: "Deleted “A pill with a long name” ", action: { label: "Undo", onClick() {} } }); });
    await calm(p, ".toasts");
    const g = await p.evaluate(() => {
      const box = (e) => e.getBoundingClientRect(), t = box(document.querySelector(".toast")), pg = box(document.querySelector("#view")), hit = (b) => !(b.right <= t.left || b.left >= t.right || b.bottom <= t.top || b.top >= t.bottom);
      const top = document.querySelector("#view .page-top, #view .page-head");
      return { top: t.top, bottom: t.bottom, off: (t.left + t.right) / 2 - (pg.left + pg.right) / 2, close: hit(box(document.querySelector("#closeBtn"))), bar: top ? [...top.querySelectorAll("*")].filter((e) => hit(box(e))).map((e) => e.tagName + "." + e.className) : null };
    });
    ok(g.top >= 0 && g.bottom <= 56, where + ": a toast sits in the top bar row: " + JSON.stringify(g));
    ok(Math.abs(g.off) <= 1, where + ": centred on the page column: " + JSON.stringify(g));
    ok(!g.close, where + ": clear of the close button: " + JSON.stringify(g));
    ok(g.bar && !g.bar.length, where + ": clear of the title row: " + JSON.stringify(g));
  };
  const spots = async (w) => {
    await p.setViewportSize({ width: w, height: 800 });
    await toRings(p);
    await p.waitForSelector(".ring-stage .rpill");
    await calm(p, "html");
    await toastSpot(w + " Rings");
    await p.evaluate(() => openPill(curRing().pills[0].id));
    await p.waitForSelector(".pill-panel.editor .ed-name");
    await calm(p, "html");
    await toastSpot(w + " pill editor");
    await p.click(".ed-back");
    await p.waitForSelector(".ring-stage .rpill");
    await calm(p, "html");
    await p.click("#nav .nav-b:has-text('Settings')");
    await answerLeave(p);   // the pills added above ask first
    await p.click("#nav .nav-ring:has-text('Chat panel')");
    await calm(p, "html");
    await toastSpot(w + " Settings page");
  };
  await spots(1200);
  await spots(759);   // under the 760 px query; narrower, this typical toast meets the ring title "File selected" (under 718 px)
  await p.setViewportSize({ width: 1200, height: 900 });
  // over a modal: the point at its centre is the toast's
  await toRings(p);
  await p.waitForSelector(".ring-stage .rpill");
  await calm(p, "html");
  await p.evaluate(() => { confirmDialog({ title: "A dialog", text: "Over the page", okLabel: "OK", onOk() {} }); });
  await p.waitForSelector(".backdrop .modal");
  await p.evaluate(() => { document.querySelectorAll(".toast").forEach((t) => t.remove()); toast({ text: "Over the modal", action: { label: "Undo", onClick() {} } }); });
  await calm(p, ".toasts");
  ok(await p.evaluate(() => { const t = document.querySelector(".toast"), b = t.getBoundingClientRect(), at = document.elementFromPoint((b.left + b.right) / 2, (b.top + b.bottom) / 2); return t.contains(at); }), "a toast is above a modal");
  await p.keyboard.press("Escape");
  await p.waitForSelector(".backdrop", { state: "detached" });
  await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));

  // Ring pills lean toward the cursor; a removed one shrinks out
  await toRings(p);
  await p.waitForSelector(".ring-stage .rpill");
  await calm(p, "html");   // the editor's card morphs home first (Back from the nav)
  const pill = p.locator(".rpill >> nth=0"), pb = await pill.boundingBox();
  // The elastic hover: lean + the edge pulled after the pointer, the label follows, springs back
  const mat = (t) => (t && t !== "none" ? t.match(/-?[\d.]+(?:e-?\d+)?/g).map(Number) : [1, 0, 0, 1, 0, 0]);   // matrix(a, b, c, d, e, f)
  const state = (loc) => loc.evaluate((e) => ({ own: e.style.transform, now: getComputedStyle(e).transform, kid: e.firstElementChild.style.transform }));
  const pill1 = p.locator(".rpill >> nth=1"), nb = await pill1.boundingBox();
  const rest = await pill.evaluate((e) => ({ w: e.offsetWidth, s: e.getBoundingClientRect().width / e.offsetWidth }));
  await pause(p);   // the spring is written every frame by script: the page's frames are stepped here, 16 ms each, so the PC's speed can't change what a time means
  await p.mouse.move(pb.x + pb.width / 2, pb.y + pb.height / 2);
  await p.mouse.move(pb.x + pb.width - 6, pb.y + pb.height / 2, { steps: 4 });   // by its right end
  await p.clock.runFor(250);
  let st = await state(pill), m = mat(st.own);
  ok(m[4] > 3 && m[0] > 1.01, "a hovered pill leans toward the cursor and stretches along it: " + st.own);
  const lt = /^translate\(([-\d.]+)px/.exec(st.kid);
  ok(lt && parseFloat(lt[1]) > 1 && parseFloat(lt[1]) < m[4], "its label follows the cursor, less than the pill's own offset: " + st.kid + " vs " + st.own);
  ok((await pill1.evaluate((e) => e.style.transform)) === "", "a neighbour doesn't move");
  const nb2 = await pill1.boundingBox();
  ok(Math.abs(nb2.x - nb.x) < 0.5 && Math.abs(nb2.y - nb.y) < 0.5, "and stays where it was");
  await p.mouse.move(0, 0);
  await p.clock.runFor(600);
  st = await state(pill); m = mat(st.now);
  ok(Math.abs(m[4]) < 0.5 && Math.abs(m[5]) < 0.5 && Math.abs(m[0] - 1) < 0.01, "leaving, it is back at rest within 0.6 s: " + st.now);
  await p.clock.runFor(500);
  ok((await state(pill)).own === "", "and the script lets go of the transform");
  await p.clock.resume();
  // Press and drag-over scale on their own property, so the lean doesn't fight them
  ok((await p.$eval(".rpill", (e) => getComputedStyle(e).transitionProperty)).includes("scale"), "pill scale is a transition of its own");
  // Reduced motion and #still=1: no lean at all
  for (const [label, reduce, hash] of [["reduced motion", true, ""], ["still mode", false, "#still=1"]]) {
    const q = await browser.newPage({ viewport: { width: 1200, height: 900 } });
    await q.clock.install();
    await q.goto(page + hash);
    await toRings(q);
    await q.waitForSelector(".ring-stage .rpill");
    if (reduce) await q.evaluate(() => { S.settings.reduceMotion = true; paintCalm(); });   // System → Reduce motion
    await calm(q, "html");
    const qb = await q.locator(".rpill >> nth=0").boundingBox();
    await pause(q);
    await q.mouse.move(qb.x + qb.width / 2, qb.y + qb.height / 2);
    await q.mouse.move(qb.x + qb.width - 6, qb.y + qb.height / 2, { steps: 4 });
    await q.clock.runFor(250);   // the frames a lean would have been written in
    ok((await q.$eval(".rpill", (e) => e.style.transform + getComputedStyle(e).transform)) === "none", label + ": a hovered pill doesn't move");
    await q.close();
  }
  const n0 = (await p.$$(".rpill[data-id]")).length;
  await p.click(".rpill >> nth=0", { button: "right" });
  await calm(p, "html");
  await p.click(".popup .opt:has-text('Remove')");
  await mid(p, () => p.click(".modal-foot .btn:has-text('Remove')"), async () => {
    ok((await p.$$(".rpill.out")).length === 1 && (await p.$$(".rpill[data-id]")).length === n0 - 1, "the removed pill shrinks out where it was");
    await exitWithin(p, ".rpill.out", "the removed pill's exit");
  });
  await p.waitForSelector(".rpill.out", { state: "detached" });

  // The editor: cards make room for a new step, which rises in
  await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
  // The clicked pill morphs into the editor's card (a view transition), named only while it runs
  await p.evaluate(() => { const o = document.startViewTransition.bind(document); window.__vt = []; document.startViewTransition = (f) => o(() => { f(); const vtn = (q) => { const e = document.querySelector(q); return e ? getComputedStyle(e).viewTransitionName : "-"; }; window.__vt.push(vtn(".ed-pill") + "/" + vtn(".flow-start")); }); });
  await calm(p, "html");   // (the ring's pills are still gliding into the place the removed one left)
  await p.click(".rpill:has-text('Spelling')");
  await p.waitForSelector(".pill-panel .step");
  await calm(p, "html");
  await until(p, () => !!document.querySelector(".ed-pill") && document.querySelector(".ed-pill").style.viewTransitionName === "" && document.querySelector("#view").style.viewTransitionName === "", null, { what: "the view transition to be over and its names gone" }).catch(() => {});   // (the checks say what is left)
  ok((await p.evaluate(() => window.__vt.join())) === "pill-hero/none", "opening a pill from the ring morphs it into the editor's pill, not the trigger card: " + (await p.evaluate(() => window.__vt.join())));
  ok((await p.$eval(".ed-pill", (e) => e.style.viewTransitionName)) === "" && (await p.$eval("#view", (e) => e.style.viewTransitionName)) === "", "and the names go when it's done");
  ok(!(await p.$(".ring-stage")) && await p.$eval(".pill-panel.editor", (e) => e.getBoundingClientRect().width > 900), "the editor fills the page: no ring beside it");
  const n1 = (await p.$$(".pill-panel .step")).length;
  await p.click(".pill-panel .step .gap-add >> nth=0");
  await mid(p, () => p.click(".step-pick .sc-main:has-text('Show a message')"), async () => {
    ok((await p.$$(".pill-panel .step")).length === n1 + 1, "a step is added at the top");
    ok(await p.$eval(".pill-panel .step >> nth=0", (e) => e.querySelector(".step-head").getAnimations().length > 0), "it rises in");
    ok(await p.$eval(".pill-panel .step >> nth=1", (e) => e.getAnimations().length > 0), "the card below glides down");
  });
  // picking another card: the inspector's content comes in
  await mid(p, () => p.click(".pill-panel .step >> nth=1 >> .step-main"), async () => {
    ok(await p.$eval(".insp .ins-head", (e) => e.getAnimations().length > 0), "the inspector's content fades in");
  });
  // a dragged step's landing place: a 2 px t1 line with a ring at its start
  const line = await p.$eval(".pill-panel .step >> nth=1", (e) => { e.classList.add("drop-before"); const h = e.querySelector(".step-head"), a = getComputedStyle(h, "::after"), b = getComputedStyle(h, "::before"); const r = [a.height, a.backgroundColor, b.borderRadius]; e.classList.remove("drop-before"); return r; });
  ok(line[0] === "2px" && line[1] === "rgb(237, 235, 231)" && line[2] === "50%", "the drop line: " + line);
  // removing: the card fades out, then it's gone
  await p.hover(".pill-panel .step >> nth=0 >> .step-head");
  await mid(p, () => p.click(".pill-panel .step >> nth=0 >> .step-head .icon-btn.danger"), async () => {
    ok((await p.$$(".pill-panel .step")).length === n1 + 1, "the card fades out first");
    await exitWithin(p, ".pill-panel .step >> nth=0", "the removed card's exit");
  });
  await until(p, (n) => document.querySelectorAll(".pill-panel .step").length === n, n1, { what: "the removed card to be gone" });

  // Run: the card it runs up to says Running and counts the seconds, every Run off; then the results land one by one
  const lastCard = ".pill-panel .ed-steps > .steps > .step:last-child";
  await calm(p, "html");
  await pause(p);   // the mock's 500 ms reply is the page's clock's: the running state is checked, then the clock is stepped past it
  await p.click(`${lastCard} > .step-head > .st-go`);
  ok((await p.getAttribute(lastCard, "data-run")) === "busy" && await p.$$eval(".pill-panel .st-go", (b) => b.every((x) => x.disabled)), "running: its card is busy and every Run is off");
  const t0 = await p.textContent(`${lastCard} .st-run`);
  await p.clock.runFor(400);
  const t1 = await p.textContent(`${lastCard} .st-run`);
  ok(/^Running \d\.\d s$/.test(t1) && t1 !== t0, "the seconds count up: " + t0 + " → " + t1);
  await freeze(p);   // the results land with motion, which is looked at on its first frame
  await p.clock.runFor(300);
  await p.waitForSelector(`${lastCard}[data-run='ok']`, { state: "attached" });
  ok(await p.$$eval(".pill-panel .st-go", (b) => b.every((x) => !x.disabled)) && !/Running/.test(await p.textContent(`${lastCard} .st-run`)), "done: the Runs are back and the card says how it went");
  ok((await p.$$eval(".pill-panel .st-run", (es) => es.filter((e) => e.getAnimations().length > 0).length)) > 0, "the results land on the cards");
  await thaw(p);
  await p.clock.resume();

  // Tooltips: from title, after a moment; the title comes back
  const tipped = `${lastCard} > .step-head > .st-go`;
  await calm(p, "html");
  await pause(p);   // the tooltip comes 600 ms after the pointer: the page's clock, stepped
  await p.hover(tipped);
  ok((await p.getAttribute(tipped, "title")) === null, "hovered: the native tooltip is held back");
  await p.clock.runFor(700);
  await p.waitForSelector(".tip.on");   // (it comes from a 600 ms timer: with the clock paused, no later page time can satisfy this)
  ok((await p.textContent(".tip")) === "Run up to here", "the tooltip shows the title");
  // It wears the dropdowns' popup surface (--pop-surface, --line border, --pop-shadow), not a light chip of its own
  const surf = await p.evaluate(() => {
    const probe = document.body.appendChild(Object.assign(document.createElement("div"), { className: "popup" }));
    const look = (e) => { const s = getComputedStyle(e); return [s.backgroundImage, s.backgroundColor, s.borderTopColor, s.boxShadow].join(" | "); };
    const r = { tip: look(document.querySelector(".tip")), popup: look(probe) };
    probe.remove();
    return r;
  });
  ok(surf.tip === surf.popup, "the tooltip's surface is the dropdowns' " + JSON.stringify(surf));
  await p.mouse.move(0, 0);
  ok(!(await p.$eval(".tip", (e) => e.classList.contains("on"))) && (await p.getAttribute(tipped, "title")) === "Run up to here", "it closes and the title is back");
  await p.clock.resume();

  // Back sends the card home to its spot in the ring
  await p.click(".ed-back");
  await p.waitForSelector(".ring-stage .rpill:has-text('Spelling')");
  ok((await p.evaluate(() => window.__vt.length)) === 2, "Back morphs too");
  ok(await p.isVisible(".pane-tabs"), "and the ring's pane is open again");
  await calm(p, "html");

  // Models: More providers grows its rows open; a download's parts fade in as its state changes, and its dot pops when done
  await p.click("#nav >> text=Models"); await answerLeave(p);
  await mid(p, () => p.click(".more-b"), async () => {
    ok(await p.$eval(".more-provs", (e) => e.getAnimations().length > 0), "More providers grows open");
  });
  const brow = ".brow:has-text('0.8B')";
  await mid(p, () => p.click(`${brow} button:has-text('Download')`), async () => {
    ok(await p.$eval(`${brow} .progress`, (e) => e.getAnimations().length > 0), "the track fades in where Download was");
    await p.clock.runFor(1600);   // the mock's download: 14 ticks of 90 ms
    await p.waitForSelector(`${brow} .sdot.pop`, { state: "attached" });   // (it pops from nothing: held at its first frame it has no size)
    ok(true, "a finished download's dot pops");
  });
  await browser.close();

  // Windows' reduced motion (prefers-reduced-motion) changes nothing: only System → Reduce motion counts
  const b2 = await launch();
  const r = await b2.newPage({ viewport: { width: 1200, height: 900 }, reducedMotion: "reduce" });
  r.on("pageerror", (e) => errors.push(e.message));
  await r.goto(page);
  await r.waitForSelector(".rpill");
  const tp = await r.$eval(".btn", (e) => getComputedStyle(e).transitionProperty);
  ok(tp.includes("transform"), "Windows' reduced motion: transitions still move: " + tp);
  await r.click(".rpill >> nth=0", { button: "right" });
  ok((await r.$eval(".popup", (e) => getComputedStyle(e).animationName)) === "popIn", "Windows' reduced motion: a popup still pops in");
  ok(await r.evaluate(() => !calm() && !document.documentElement.classList.contains("calm")), "Windows' reduced motion: no calm() or html.calm");
  // System → Reduce motion: transitions only fade, at once (before the save), and gone again when turned off; still
  // mode: an exit is instant
  const c = await b2.newPage({ viewport: { width: 1200, height: 900 } });
  c.on("pageerror", (e) => errors.push(e.message));
  await c.goto(page);
  await c.waitForSelector(".rpill");
  const looks = () => c.evaluate(() => [calm(), document.documentElement.classList.contains("calm"), getComputedStyle(document.querySelector(".btn")).transitionProperty.includes("transform")]);
  ok((await looks()).join() === "false,false,true", "no preference, switch off: full motion");
  await goSection(c, "System");
  const sw = ".sys-card .lrow:has-text('Reduce motion') button.switch";
  await c.click(sw);
  ok((await looks()).join() === "true,true,false", "the switch on: calm() and html.calm, transitions only fade");
  await toRings(c);
  await c.waitForSelector(".ring-stage .rpill");
  await c.click(".ring-stage .rpill >> nth=0", { button: "right" });
  ok((await c.$eval(".popup", (e) => getComputedStyle(e).animationName)) === "calmIn", "the switch on: a popup only fades in");
  await c.keyboard.press("Escape");
  await goSection(c, "System");
  await c.click(sw);
  ok((await looks()).join() === "false,false,true", "the switch off again: full motion back");
  const s = await b2.newPage({ viewport: { width: 1200, height: 900 } });
  s.on("pageerror", (e) => errors.push(e.message));
  await s.goto(page + "#still=1");
  await s.waitForSelector(".rpill");
  await s.click(".rpill >> nth=0", { button: "right" });
  await s.keyboard.press("Escape");
  ok((await s.$$(".popup")).length === 0, "still mode: an exit is instant");
  // The window opens by fading in: on its first paint and, a kept page, on 'shown'. (Not the mock's fake desktop)
  const w = await b2.newPage({ viewport: { width: 1200, height: 900 } });
  await w.goto(page);
  await w.waitForSelector(".rpill");
  const fade = await w.evaluate(() => {
    const css = document.body.classList.contains("mock") && getComputedStyle(document.body).animationName;
    document.body.classList.remove("mock");
    const real = getComputedStyle(document.body);
    return { css, name: real.animationName, ms: real.animationDuration, fill: real.animationFillMode, layer: real.willChange, grey: getComputedStyle(document.querySelector(".app")).clipPath };
  });
  ok(fade.css === "none" && fade.name === "windowIn" && fade.ms === "0.22s" && fade.fill === "backwards", "the page fades in, no fill left after it: " + JSON.stringify(fade));
  ok(fade.layer === "opacity" && fade.grey === "inset(0px round 1px)", "the page is one layer, so its rounded clip softens the corners once, its text stays grey: " + JSON.stringify(fade));
  await w.evaluate(() => document.body.classList.add("mock"));
  const again = await w.evaluate(() => { window.settingsHost({ op: "shown" }); return document.body.getAnimations().map((a) => a.effect.getKeyframes()[0].opacity); });
  ok(again.length === 1 && Number(again[0]) === 0, "'shown' fades the kept page in again: " + JSON.stringify(again));
  await w.waitForSelector(".rpill");
  await b2.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  console.log(n + " checks passed");
})();
