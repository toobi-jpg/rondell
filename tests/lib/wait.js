// Condition waits for the page tests: wait for what a check needs instead of a fixed time, so a busy PC makes a test
// slower, never wrong. Each wait gives up after `timeout` ms (15 s) with what it was waiting for, which fails the test.
const TIMEOUT = 15000;

const timedOut = (what, timeout) => new Error(`timed out after ${timeout / 1000} s waiting for ${what}`);
const short = (f) => String(f).replace(/\s+/g, " ").slice(0, 160);

// Until fn(arg) is truthy in the page, tried every animation frame (polling: <ms> for a timer instead); returns its value.
// It polls with Playwright's own timers, so it also works while the page's clock is paused.
async function until(page, fn, arg, { timeout = TIMEOUT, polling = "raf", what } = {}) {
  try {
    return await (await page.waitForFunction(fn, arg, { timeout, polling })).jsonValue();
  } catch (e) {
    if (e.name === "TimeoutError") throw timedOut(what || short(fn), timeout);
    throw e;
  }
}

// Until test() is truthy in Node (state the test collects, like the saves the mock host logs), tried every `every` ms;
// returns its value
async function poll(test, { timeout = TIMEOUT, every = 20, what } = {}) {
  const end = Date.now() + timeout;
  for (;;) {
    const v = await test();
    if (v) return v;
    if (Date.now() > end) throw timedOut(what || short(test), timeout);
    await new Promise((r) => setTimeout(r, every));
  }
}

// Until `sel` (every match, and everything in it) is still: no finite animation (CSS or Web Animations) running there, and
// its boxes the same three frames in a row (motion written from requestAnimationFrame). Endless animations (spinners)
// and the boxes they move don't count. While the page's clock is paused, script motion stands still and so looks settled.
async function settled(page, sel = "body", { timeout = TIMEOUT, what } = {}) {
  const id = Math.random();
  await until(page, ([sel, id]) => {
    const roots = [...document.querySelectorAll(sel)];
    const loops = [];
    let busy = false;
    for (const a of document.getAnimations()) {
      const t = a.effect && a.effect.target;
      if (a.playState !== "running" || !t || !roots.some((r) => r.contains(t))) continue;
      if (isFinite(a.effect.getComputedTiming().endTime)) busy = true;
      else loops.push(t);
    }
    const key = busy ? null : roots.flatMap((r) => [r, ...r.querySelectorAll("*")]).filter((e) => !loops.some((l) => l.contains(e)))
      .map((e) => { const b = e.getBoundingClientRect(); return b.x + "," + b.y + "," + b.width + "," + b.height; }).join(";");
    const s = window.__settled;
    if (busy || !s || s.id !== id || s.key !== key) { window.__settled = { id, key, n: 0 }; return false; }
    return ++s.n >= 2;
  }, [sel, id], { timeout, what: what || `${sel} to settle` });
}

// Stops the page's clock where it is (page.clock.install() must run before the page loads; time then flows as usual):
// nothing scripted (timers, requestAnimationFrame) moves until page.clock.runFor(ms) steps it exactly, however busy the
// PC is. page.clock.resume() lets it flow again. Call it while the page is still: it may skip a few ms ahead.
async function pause(page) {
  for (const ahead of [50, 300, 2000]) {
    const now = await page.evaluate(() => Date.now());
    try { return await page.clock.pauseAt(now + ahead); } catch (e) { if (!/past/.test(e.message)) throw e; }
  }
  throw new Error("couldn't pause the page's clock");
}

// Holds the running animations (CSS and Web Animations) of `sel` and everything in it at `ms` into them, for a check of a
// mid-way frame that a busy PC can't miss; returns how many. Let them go on with
// page.evaluate(() => document.getAnimations().forEach((a) => a.playState === "paused" && a.play())).
const seek = (page, sel, ms) => page.evaluate(([sel, ms]) => {
  const roots = [...document.querySelectorAll(sel)];
  let n = 0;
  for (const a of document.getAnimations()) {
    const t = a.effect && a.effect.target;
    if (a.playState === "running" && t && roots.some((r) => r.contains(t))) { a.pause(); a.currentTime = ms; n++; }
  }
  return n;
}, [sel, ms]);

// Saves the Settings page's pending edit now instead of after its 400 ms debounce, the way the page does when it hides:
// pagehide's only listener (shell.js) saves what an open ring or pill holds (editor.js keepPlaces); with nothing held it
// calls flushSave (state.js), which saves only when an edit is pending. Relies on pagehide
// staying a pure save flush. The mock host has logged the save in the page when this returns (a collector in Node gets
// its console event a moment later: poll for it). A "nothing was saved" check flushes only once the page has settled:
// an edit that follows async work (a landing animation, a mock reply) isn't pending before that.
const flushSave = (page) => page.evaluate(() => window.dispatchEvent(new Event("pagehide")));

// Answers the question leaving a ring or a pill's editor with held edits asks (editor.js askLeave: "Save changes to …?"):
// clicks its `choice` (Save, Don't save, Cancel) when it shows, right after the click that left. True when it did
async function answerLeave(page, choice = "Save") {
  const b = page.locator(`.backdrop:not(.out) .modal:has(h2:text-matches("^Save changes")) .modal-foot .btn:text-is("${choice}")`);
  if (!(await b.count())) return false;
  await b.click();
  return true;
}

module.exports = { TIMEOUT, until, poll, settled, pause, seek, flushSave, answerLeave };
