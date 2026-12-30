// The tests' Chromium (CHROMIUM picks another build). fast: a frame as soon as the last one is drawn instead of 60 a second,
// so input events and Playwright's checks don't idle until the next vsync (a gesture stroke replays in half the time).
// Only for pages with nothing endless moving: an endless animation then draws flat out and takes a core per page.
// Pages see a dark Windows (prefers-color-scheme: dark), so Settings' System appearance is its dark one; a test that wants
// light passes colorScheme itself.
const launch = async (chromium, { fast = false } = {}) => {
  const b = await chromium.launch({
    ...(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {}),
    ...(fast ? { args: ["--disable-frame-rate-limit"] } : {}),
  });
  const ctx = b.newContext.bind(b), page = b.newPage.bind(b);
  b.newContext = (o = {}) => ctx({ colorScheme: "dark", ...o });
  b.newPage = (o = {}) => page({ colorScheme: "dark", ...o });
  return b;
};

module.exports = { launch };
