// Builds the pill icon libraries beside Iconoir's icons.js from their packages, each unpacked in its own folder:
//   npm pack lucide-static@1.61.0 && tar xzf lucide-static-1.61.0.tgz && node tools/icon-libs.js lucide package
//   npm pack @tabler/icons@3.49.0 && tar xzf tabler-icons-3.49.0.tgz && node tools/icon-libs.js tabler package
//   npm pack simple-icons@16.36.0 && tar xzf simple-icons-16.36.0.tgz && node tools/icon-libs.js brands package
// Writes settings/icons-<lib>.js (line 1 a comment, line 2 window.ICONS_<LIB> = {name: [path, search words]};
// Rust finds that line by its prefix) and icons-<lib>-LICENSE.txt. Lucide and Tabler (outline) go through icons.js's
// normalizer and stroke-only rule; brands keep their one filled path, normalized, and a brand with its own licence
// (anything but CC0, some of it copyleft or non-commercial) is skipped.
const fs = require("fs");
const path = require("path");
const { iconPath, toPath } = require("./icons.js");
const [lib, pkg] = process.argv.slice(2);
const read = (f) => fs.readFileSync(path.join(pkg, f), "utf8");
const words = (...texts) => [...new Set(texts.flatMap((t) => String(t ?? "").toLowerCase().split(/\s+/)).filter(Boolean))].join(" ");

const LIBS = {
  lucide: {
    title: "Lucide", licence: "ISC", dir: "icons", license: "LICENSE", draw: "drawn with a 2 px round stroke",
    words: () => { const tags = JSON.parse(read("tags.json")); return (n) => words(n.replace(/-/g, " "), ...(tags[n] || [])); },
  },
  tabler: {
    title: "Tabler Icons (outline)", licence: "MIT", dir: "icons/outline", license: "LICENSE", draw: "drawn with a 2 px round stroke",
    words: () => {
      const meta = JSON.parse(read("icons.json"));
      return (n) => words(n.replace(/-/g, " "), ...(meta[n] ? [...meta[n].tags, meta[n].category || ""] : []));
    },
  },
  brands: {
    title: "Simple Icons", licence: "CC0-1.0", dir: "icons", license: "LICENSE.md", filled: true,
    draw: "drawn filled", note: " A name is the Simple Icons slug; the brands are their owners' trademarks.",
    words: () => {
      const meta = Object.fromEntries(JSON.parse(read("data/simple-icons.json")).map((b) => [b.slug, b]));
      return (n) => {
        const b = meta[n], al = b.aliases || {};
        if (b.license && b.license.type !== "CC0-1.0") throw new Error("own licence " + (b.license.type || "custom"));
        return words(b.title, ...(al.aka || []), ...(al.old || []), ...(al.dup || []).map((d) => d.title), ...Object.values(al.loc || {}));
      };
    },
  },
};
const L = LIBS[lib];
if (!L || !pkg) { console.error("usage: node tools/icon-libs.js <" + Object.keys(LIBS).join("|") + "> <package dir>"); process.exit(1); }
const version = JSON.parse(read("package.json")).version;
const wordsOf = L.words();

const icons = {}, skipped = [];
for (const f of fs.readdirSync(path.join(pkg, L.dir)).filter((f) => f.endsWith(".svg")).sort()) {
  const name = f.slice(0, -4), svg = read(path.join(L.dir, f));
  try {
    const w = wordsOf(name);
    icons[name] = [L.filled ? toPath("path", { d: /<path\b[^>]*\bd="([^"]*)"/.exec(svg)[1] }) : iconPath(svg), w];
  } catch (e) { skipped.push(name + " (" + e.message + ")"); }
}
const base = "icons-" + lib, settings = path.join(__dirname, "..", "settings"), out = path.join(settings, base + ".js");
fs.writeFileSync(out, `/* Pill icons: ${L.title} ${version} (${L.licence}, see ${base}-LICENSE.txt), built by tools/icon-libs.js; never edit. name: [path in a 24 x 24 box, ${L.draw}, search words].${L.note || ""} */\nwindow.ICONS_${lib.toUpperCase()} = ${JSON.stringify(icons)};\n`);
fs.copyFileSync(path.join(pkg, L.license), path.join(settings, base + "-LICENSE.txt"));
console.log(Object.keys(icons).length + " icons → " + out + " (" + Math.round(fs.statSync(out).size / 1024) + " KB)");
if (skipped.length) console.log("skipped " + skipped.length + ": " + skipped.join(", "));
