// Dragging a pill in the Settings ring editor (docs/ring-editor.md "Dragging a pill"), the press: a Ring card makes its ring only when
// dropped; a press is watched only until it is released (blur, a release the page never saw, a plain release: no listeners
// left, no click eaten later); the change is made at the release, so a repaint mid-flight can't lose the drop; opening a pill
// while another shrinks out leaves that one alone.
// node tests/ring-drag-press.test.js [out dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { settled } = require("./lib/wait");
const { defaults, opener, saved, mustSave, flushed, ring, order, geom, polar, down, dragTo, CARD, settle, hold, tick, land } = require("./lib/ring-drag");
const out = process.argv[2] || path.join(__dirname, "out");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium);
  const errors = [];
  const open = opener(browser, errors);
  let p, s;

  // 12. A Ring card makes its ring only when dropped; dragging one alone changes nothing
  p = await open();
  const g6 = await geom(p);
  const rings0 = defaults.rings.length;
  p.__saves.length = 0;
  await down(p, CARD("folder"));
  await dragTo(p, polar(g6, 100));
  await flushed(p);   // (a ring the drag alone made would be saved now)
  ok(await p.$eval(".rpill.float", (e) => e.textContent === "Ring") && !p.__saves.length, "the Ring card carries a pill called Ring");
  await p.mouse.up();
  s = await saved(p, (x) => x.rings.length === rings0 + 1);
  ok(!!s && ring(s).pills.some((q) => q.steps.some((st) => st.type === "ring")), "dropped: its ring is made and the pill is in the ring");
  await p.close();

  // 12a. A press is watched only until it is released. Blur (Alt+Tab) mid-drag, a release the page never saw (a move with no button
  // down) before or after the threshold, and a plain release leave no window listeners behind and no click is eaten later
  p = await open({ live: true });
  const wl = () => p.evaluate(() => window.__wl.size);
  const base0 = await wl();
  const g7 = await geom(p);
  const cardBox = () => p.locator(CARD("shorter")).boundingBox();
  await down(p, CARD("shorter"));
  ok((await wl()) > base0, "a press is watched");
  await p.mouse.up();
  ok((await wl()) === base0, "a release before the threshold lets go of everything");
  await down(p, CARD("shorter"));
  await p.evaluate(() => window.dispatchEvent(new PointerEvent("pointermove", { pointerId: 1, buttons: 0, clientX: 900, clientY: 600 })));
  ok((await wl()) === base0 && !(await p.$(".rpill.float")), "a hover move with no button down (the release was never seen) is a release: no drag starts, nothing is left listening");
  await p.mouse.up();
  await down(p, CARD("shorter"));
  await p.evaluate(() => window.dispatchEvent(new Event("blur")));
  await dragTo(p, polar(g7, 10));
  ok(!(await p.$(".rpill.float")) && (await wl()) === base0, "the window losing focus before the threshold lets go: later moves start no drag");
  await p.mouse.up();
  const cnt = (await p.$$(".ring-stage .rpill")).length;
  await saved(p, (x) => order(x).length === cnt);   // (the earlier clicks added a pill each: their save is in before the count starts)
  p.__saves.length = 0;
  await down(p, CARD("shorter"));
  await dragTo(p, polar(g7, 10));
  await settle(p);
  ok(!!(await p.$(".rpill.float")), "(a drag, over the ring)");
  await p.evaluate(() => window.dispatchEvent(new Event("blur")));
  await settle(p);   // (it flies home)
  await flushed(p);
  ok(!(await p.$(".rpill.float")) && (await wl()) === base0 && (await p.$$(".ring-stage .rpill")).length === cnt && !p.__saves.length, "blur mid-drag cancels it (flies home, nothing saved) and tears the press down " + JSON.stringify([!!(await p.$(".rpill.float")), await wl(), base0, (await p.$$(".ring-stage .rpill")).length, p.__saves.length]));
  await p.mouse.up();
  // (the press was let go of at the blur, so this release eats nothing: it clicks the card, which the pointer is still captured by,
  // and adds a pill. Its save is awaited and cleared, so the one that follows is the real click's own)
  await mustSave(p, (x) => ring(x).pills.some((q) => q.label === "Shorter"));
  p.__saves.length = 0;
  await p.click(CARD("shorter"), { position: { x: 20, y: 10 } });
  s = await saved(p, (x) => ring(x).pills.some((q) => q.label === "Shorter"));
  ok(!!s, "and the next real click is not swallowed");
  await down(p, CARD("formal"));
  await dragTo(p, polar(g7, 10));
  await settle(p);
  await p.evaluate(() => window.dispatchEvent(new PointerEvent("pointermove", { pointerId: 1, buttons: 0, clientX: 600, clientY: 500 })));
  await settle(p);   // (it flies home)
  ok(!(await p.$(".rpill.float")) && (await wl()) === base0, "a move with no button down mid-drag cancels it too");
  await p.mouse.up();
  await p.close();

  // 12a2. The change is made at the release, not when the float has landed: a repaint during the flight (here another card
  // clicked at once) can't lose the drop. (The page's clock is paused from the release: the flight and its landing are frames
  // the test steps.)
  p = await open({ live: true, clock: true });
  const g8 = await geom(p);
  await down(p, CARD("shorter"));
  await dragTo(p, polar(g8, 10));
  await settle(p);
  await hold(p);
  await p.mouse.up();
  await p.keyboard.press("Alt+ArrowRight");   // (the dropped pill has the focus: another repaint, mid-flight)
  s = await saved(p, (x) => order(x).includes("Shorter") && order(x)[1] === "Shorter");
  ok(!!s && order(s).length === 5, "a repaint while the drop is still flying (Alt+Right on the dropped pill) can not lose it: " + (s && order(s)));
  await land(p);
  ok(!(await p.$(".rpill.float")) && (await p.$$(".ring-stage .rpill:has-text('Shorter')")).length === 1, "and the float is gone, the pill shown once");
  await p.clock.resume();
  await p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
  // and while it flies, the real pill waits hidden, then shows
  await settle(p);
  await down(p, CARD("formal"));
  await dragTo(p, polar(g8, 10));
  await settle(p);
  await hold(p);
  await p.mouse.up();
  ok(await p.evaluate(() => { const el = document.querySelector(".ring-stage .rpill[aria-label^='Formal']"); return !!el && getComputedStyle(el).opacity === "0"; }), "right after the drop the real pill is already there, hidden under the flying one");
  await land(p);   // (it lands 200 ms after the drop; the pill's transition comes back a frame later)
  await tick(p, 2);
  ok(await p.evaluate(() => { const el = document.querySelector(".ring-stage .rpill[aria-label^='Formal']"); return getComputedStyle(el).opacity === "1" && el.style.opacity === "" && el.style.transition === ""; }), "and shown when it has landed");
  await p.close();

  // 12a3. Opening a pill while another is still shrinking out doesn't repaint the ring (which would restart that shrink). (The
  // shrink, a 140 ms CSS animation, and its 400 ms fallback timer are held from the Remove on, so a busy PC can't end them first.)
  p = await open({ live: true, clock: true });
  await p.click(".ring-stage .rpill >> nth=0", { button: "right" });
  await p.click(".popup .opt:has-text('Remove')");
  await settled(p, ".modal");
  const cdp = await p.context().newCDPSession(p);
  await cdp.send("Animation.enable");
  await hold(p);
  await cdp.send("Animation.setPlaybackRate", { playbackRate: 0 });
  await p.click(".modal .btn:has-text('Remove')");
  const same = await p.evaluate(() => {
    const el = document.querySelector(".ring-stage .rpill.out");
    if (!el) return "no leaving pill";
    const a = el.getAnimations()[0];
    document.querySelector(".ring-stage .rpill[data-id]").click();
    return !!a && (el.getAnimations()[0] === a || !el.isConnected);
  });
  ok(same === true, "a pill opened mid-shrink leaves the shrinking one alone: " + same);
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
