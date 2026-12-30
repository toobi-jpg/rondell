// Helpers of the answer page's tests (followup, content): what a negative check ("nothing was requested") needs.
const { poll, until } = require("./wait");

// A "nothing was requested" check may run once what the page asked for has reached the test's route handler. Two frames let
// the page apply its styles (which ask for their images); then an image of the test's own is requested from
// BARRIER_HOST, and once the handler has recorded that one (it pushes the URL of every request to that host into `barriers`
// and refuses it, before its other branches), the page's earlier requests have been recorded too. Replaces a fixed wait
// that just hoped to be long enough. It orders only the requests the page has already made: one it makes later (a timer's,
// a fetch it hasn't started) isn't covered, so a check that expects one waits for whatever starts it first.
// The frames are counted by Playwright's own polling, not the page's requestAnimationFrame: on a page whose context has the
// clock installed that one is the fake clock's, and never fires while the clock is paused.
const BARRIER_HOST = "barrier.example";
let probes = 0;   // (each call takes the next number: its barrier request has an address of its own, so an earlier one can't be taken for this one, and its frame count is its own)

async function routed(page, barriers) {
  const id = ++probes;
  // (the first poll comes at once and sets the count up; the next two come with the next two frames)
  await until(page, (id) => {
    const f = window.__routedFrames;
    if (!f || f.id !== id) { window.__routedFrames = { id, n: 0 }; return false; }
    return ++f.n >= 2;
  }, id, { what: "two animation frames" });
  const probe = `https://${BARRIER_HOST}/${id}`;
  // (an <img> element: the page's own Image constructor loads only data: images)
  await page.evaluate((u) => { document.createElement("img").src = u; }, probe);
  await poll(() => barriers.includes(probe), { what: "the barrier request to be routed" });
}

module.exports = { BARRIER_HOST, routed };
