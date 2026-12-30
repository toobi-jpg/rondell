// Text users can see names no tool Rondell doesn't ship (yt-dlp) and calls Jev by its name alone. Rust sources only for
// the name: window titles and tray text live there.
// node tests/user-copy.test.js
const fs = require("fs"), path = require("path");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const ROOT = path.join(__dirname, "..");

const walk = (dir) => fs.readdirSync(dir, { withFileTypes: true }).flatMap((e) =>
  e.isDirectory() ? walk(path.join(dir, e.name)) : [path.join(dir, e.name)]);
const rel = (f) => path.relative(ROOT, f).replace(/\\/g, "/");
const settingsDir = path.join(ROOT, "settings");

const AREAS = {
  settings: fs.readdirSync(settingsDir).filter((f) => /\.(js|html|css)$/.test(f) && !/^icons.*\.js$/.test(f)).map((f) => path.join(settingsDir, f)),
  answer: [path.join(ROOT, "QuickSearch", "template.html")],
  defaults: [path.join(ROOT, "Rondell.defaults.json")],
  readme: [path.join(ROOT, "README.md")],
  manual: [path.join(ROOT, "docs", "manual.md")],
};
const NAMES = [["yt-dlp", /yt-dlp/i], ["TypeSafe Jev", /TypeSafe Jev/]];

const text = new Map();
const read = (f) => (text.has(f) ? text.get(f) : text.set(f, fs.readFileSync(f, "utf8")).get(f));
const check = (area, files, names) => {
  ok(files.length, area + ": no files found");
  for (const [name, re] of names) {
    const hit = files.find((f) => re.test(read(f)));
    ok(!hit, `${area}: ${rel(hit || "")} contains ${name}`);
  }
};

for (const [area, files] of Object.entries(AREAS)) check(area, files, NAMES);
check("Rust sources", walk(path.join(ROOT, "src")).filter((f) => f.endsWith(".rs")), [["TypeSafe Jev", /TypeSafe Jev/]]);

console.log(n + " checks passed");
