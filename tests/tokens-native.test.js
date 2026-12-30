// The native windows' colours (docs/design-core.md): every overlay colour comes from ui/tokens.slint (Ink) or, in Rust, from
// pure::palette. Fails on a hex or rgb(a) literal in overlay.slint, and on a colour built from literal numbers in app.rs
// outside its tests (they draw stand-in glass). Comments don't count. node tests/tokens-native.test.js
const fs = require("fs");
const path = require("path");
const dir = path.join(__dirname, "..");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// Literals that may stay, each with its reason: [file, the literal, why]. Logos and model colours arrive from Rust
// (icons.rs, rings::pill_color), the glass from comp.rs (THEMES), so overlay.slint needs none today.
const ALLOW = [];

const strip = (src) => src.split("\n").map((l) => l.replace(/\/\/.*$/, ""));
const found = (file, lines, re) => {
  const bad = [];
  lines.forEach((l, i) => {
    for (const m of l.matchAll(re)) {
      if (!ALLOW.some(([f, lit]) => f === file && lit === m[0])) bad.push(`${file}:${i + 1} ${m[0]}`);
    }
  });
  return bad;
};

const slint = strip(fs.readFileSync(path.join(dir, "ui/overlay.slint"), "utf8"));
const hex = /#[0-9a-fA-F]{3,8}\b|\brgba?\s*\(|\bhsla?\s*\(/g;
const slintBad = found("overlay.slint", slint, hex);
ok(!slintBad.length, "colour literals in overlay.slint (use Ink in tokens.slint):\n  " + slintBad.join("\n  "));
ok(slint.some((l) => /import \{[^}]*\bInk\b[^}]*\} from "tokens\.slint"/.test(l)), "overlay.slint imports Ink from tokens.slint");

const tokens = fs.readFileSync(path.join(dir, "ui/tokens.slint"), "utf8");
const t = (name) => (new RegExp(`property <color> ${name}: (#[0-9a-f]{6,8});`).exec(tokens) || [])[1];
ok(t("t1") === "#edebe7" && t("t2") === "#9b9995" && t("t3") === "#888683", "text tokens");
ok(t("accent") === "#eeeae3" && t("on-accent") === "#141311", "accent and on-accent");

// app.rs before its tests: no slint::Color or RGB tuple from literal numbers (pure::palette has them)
const app = fs.readFileSync(path.join(dir, "src/app.rs"), "utf8");
const live = strip(app.slice(0, app.indexOf("\n#[cfg(test)]")));
const rgb = /from_(?:a?rgba?)_u8\(\s*0x|\(u8, u8, u8\) = \(0x/g;
const appBad = found("app.rs", live, rgb);
ok(!appBad.length, "colour literals in app.rs (use pure::palette):\n  " + appBad.join("\n  "));

console.log(`tokens-native: ${n} checks passed`);
