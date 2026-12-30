// Holding the page's animations at their first frame, for a check of a frame mid-way that a busy PC can't miss: the check
// samples the motion an action starts, and the action's own round trip (or a slow frame) must not decide how far along it is.
// freeze(page) brings the page to rest (calm), then holds the document's animation timeline (Chrome DevTools' animation
// speed, set to 0): every CSS transition, CSS animation and Web Animation started after it stands at its first frame;
// thaw(page) lets them all go on from there. Scripted motion (timers, requestAnimationFrame) is the page clock's:
// tests/lib/wait.js pause. Thaw before a navigation.
const { settled, until } = require("./wait");

const sessions = new WeakMap();

async function devtools(page) {
  let s = sessions.get(page);
  if (!s) {
    s = await page.context().newCDPSession(page);
    await s.send("Animation.enable");
    sessions.set(page, s);
  }
  return s;
}

// Changing the timeline's speed under an animation that is in flight, or one that was created and hasn't had its first frame
// yet, can leave its clock days off (a currentTime of about -138 000 000 ms) so it never ends. So the speed changes only when
// nothing is in flight (freeze) and nothing waits for its first frame (thaw).
const speed = async (page, playbackRate) => { await (await devtools(page)).send("Animation.setPlaybackRate", { playbackRate }); };
const drawn = (page) => until(page, () => document.getAnimations().every((a) => !a.pending), null, { what: "the page's animations to have had their first frame" });
const freeze = async (page) => { await calm(page, "html"); await speed(page, 0); };
const thaw = async (page) => { await drawn(page); await speed(page, 1); };

// The page at rest, without waiting out its motion: every finite animation (CSS, Web Animations, a view transition's) is
// brought to its end at once, then settled() waits for what follows from that (an exit's removal, a repaint) and for script
// motion. When it gives up, it prints what was still running or moving (the animations and the elements whose box changed
// between two frames) before the error is thrown. Not for pages of fast frames (tests/lib/browser.js): with the frame limit
// off, a transition of opacity or transform can stay pending for good (motion.test.js's Saved indicator did), and this waits
// for it until it gives up.
async function calm(page, sel = "body") {
  await page.evaluate(() => {
    for (const a of document.getAnimations()) {
      try { if (isFinite(a.effect.getComputedTiming().endTime)) a.finish(); } catch (e) { /* an endless one, or one with no end to go to */ }
    }
  });
  try {
    await settled(page, sel);
  } catch (e) {
    const info = await page.evaluate(async (sel) => {
      const roots = [...document.querySelectorAll(sel)];
      const anims = document.getAnimations().filter((a) => a.playState === "running").map((a) => {
        const t = a.effect && a.effect.target;
        return { on: t && (t.tagName + "." + (t.className || "") + (a.effect.pseudoElement || "")), name: a.animationName || a.transitionProperty || "", kind: a.constructor.name, at: Math.round(a.currentTime), end: a.effect.getComputedTiming().endTime, pending: a.pending, start: a.startTime };
      });
      const boxes = () => new Map(roots.flatMap((r) => [r, ...r.querySelectorAll("*")]).map((el) => { const b = el.getBoundingClientRect(); return [el, [b.x, b.y, b.width, b.height].join(",")]; }));
      const before = boxes(), t0 = document.timeline.currentTime;
      await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
      const moving = [...boxes()].filter(([el, k]) => before.get(el) !== k).slice(0, 10).map(([el, k]) => el.tagName + "." + el.className + " " + before.get(el) + " -> " + k);
      return { timeline: [t0, document.timeline.currentTime], anims, moving };
    }, sel).catch((x) => ({ error: x.message }));
    console.error(`${sel} didn't settle: ` + JSON.stringify(info));
    throw e;
  }
}

module.exports = { freeze, thaw, calm };
