// The Settings page's own scripts as one text, for the tests that cut constants and functions out of the page's source:
// index.html's <script src> files in order, without the libraries (icons*.js, agent.js), and the mock host after base.js (which
// loads it in a plain browser), joined as they are (each ends with a line break).
// const js = require("./lib/settings-source")();
const fs = require("fs");
const path = require("path");
const dir = path.join(__dirname, "..", "..", "settings");
const LIBS = ["icons.js", "icons-lucide.js", "icons-tabler.js", "icons-brands.js", "agent.js"];

module.exports = () => [...fs.readFileSync(path.join(dir, "index.html"), "utf8").matchAll(/<script\b[^>]*\bsrc="([^"]+)"/g)]
  .map((m) => m[1]).filter((f) => !LIBS.includes(f)).flatMap((f) => (f === "base.js" ? [f, "mock.js"] : [f]))
  .map((f) => fs.readFileSync(path.join(dir, f), "utf8")).join("");
