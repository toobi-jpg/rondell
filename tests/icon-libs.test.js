// The generated icon libraries beside Iconoir (tools/icon-libs.js): each file is a header comment and one
// window.ICONS_* line (Rust finds it by its prefix), every icon one path starting with an absolute move plus lowercase
// search words; and the shared normalizer: node tests/icon-libs.test.js
const fs = require("fs");
const path = require("path");
const { toPath, toAbs } = require("../tools/icons.js");
const dir = path.join(__dirname, "..", "settings");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

const rel = toPath("path", { d: "m1 1 2 2h3v-1a1 1 0 011 1zm1 0l1 1" });
ok(rel === "M 1 1 l 2 2 h 3 v -1 a 1 1 0 0 1 1 1 z m 1 0 l 1 1", "a path keeps its relative commands, plain separators, arc flags split, an absolute start: " + rel);
ok(toAbs(rel) === "M 1 1 L 3 3 H 6 V 2 A 1 1 0 0 1 7 3 Z M 2 1 L 3 2" && toAbs("m 1 1 2 2") === "M 1 1 3 3", "toAbs (the filled-shape rule's measure) makes them absolute (a moveto's pairs, H, V, an arc's end, after Z)");
ok(toAbs("M 1 2 C 3 4 5 6 7 8 S 9 10 11 12") === "M 1 2 C 3 4 5 6 7 8 S 9 10 11 12", "absolute commands stay as written");

for (const [file, name, min, known] of [
  ["icons-lucide.js", "ICONS_LUCIDE", 2000, ["house", "search", "settings"]],
  ["icons-tabler.js", "ICONS_TABLER", 5000, ["home", "search", "settings"]],
  ["icons-brands.js", "ICONS_BRANDS", 3000, ["github", "google", "spotify"]],
]) {
  const src = fs.readFileSync(path.join(dir, file), "utf8"), lines = src.split(/\r?\n/); // a checkout with autocrlf writes CRLF
  ok(lines.length === 3 && !lines[2] && /^\/\* .* \*\/$/.test(lines[0]) && /never edit/.test(lines[0]), file + ": a header comment, one line, then nothing");
  ok(lines[1].startsWith(`window.${name} = {`) && lines[1].endsWith("};"), file + ": line 2 is window." + name + " = {…};");
  const w = {};
  new Function("window", src)(w);
  const lib = w[name], icons = Object.entries(lib || {});
  ok(icons.length > min, `${file}: more than ${min} icons (${icons.length})`);
  const bad = icons.filter(([, [d, words]]) => !/^M [\d.-]/.test(d) || !/^[A-Za-z]( -?[\d.]+(e-\d+)?| [A-Za-z])*$/.test(d) || /\.\d{4}/.test(d)
    || typeof words !== "string" || words !== words.toLowerCase() || !/^\S+( \S+)*$/.test(words)).map(([k]) => k);
  ok(!bad.length, `${file}: every path starts with an absolute move, single spaces, ≤ 3 decimals, and lowercase search words: ${bad.slice(0, 5).join(", ")}`);
  const lost = known.filter((k) => !lib[k]);
  ok(!lost.length, `${file}: has ${known.join(", ")}: missing ${lost.join(", ")}`);
}
console.log(n + " checks passed");
