// A fixture's "library" case against the page's exportSettings: load its `in` rings and library into the page's settings,
// export (host.post captured), put the settings back, and list where the export differs from `out`. The page normalizes
// steps (adds fields), so only the fields `out` has are compared: the ones that carry secrets among them.
async function exportDiffs(page, fix) {
  const got = await page.evaluate((fin) => {
    // a ring held in the editor (editor.js PLACES) would export its last-saved rings instead: set it aside meanwhile
    const s = S.settings, keep = { rings: s.rings, library: s.library }, held = PLACES.splice(0);
    s.rings = fin.rings.map((r) => normRing(r, s));
    s.library = normLibrary(fin.library, s);
    let m = null;
    const post = host.post;
    host.post = (x) => { m = x; };
    try { exportSettings(); } finally { host.post = post; s.rings = keep.rings; s.library = keep.library; PLACES.push(...held); }
    return m.settings;
  }, fix.in);
  const diffs = [];
  const walk = (want, have, at) => {
    if (want && typeof want === "object") for (const k of Object.keys(want)) walk(want[k], have == null ? undefined : have[k], `${at}.${k}`);
    else if (want !== have) diffs.push(`${at}: ${JSON.stringify(have)}, not ${JSON.stringify(want)}`);
  };
  walk({ rings: fix.out.rings, library: fix.out.library }, got, "export");
  return diffs;
}

module.exports = { exportDiffs };
