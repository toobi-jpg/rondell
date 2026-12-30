// Settings' colours (docs/design-core.md): every colour in settings.css comes from its :root tokens. A hex or rgb(a)
// literal anywhere else fails unless its rule is allowlisted below. node tests/tokens.test.js [--list]  (--list prints them all)
const fs = require("fs");
const path = require("path");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

const LIT = /#[0-9a-f]{3,8}\b|rgba?\([^)]*\)/gi;
const norm = (x) => x.toLowerCase().replace(/\s*([,()/])\s*/g, "$1").replace(/\s+/g, " ");

// Each declaration's literals, keyed by its rule's selector chain ("@keyframes flash > from"); selectors themselves are
// skipped (an id like #bad is not a colour), and only the top-level :root holds tokens
function literals(css) {
  css = css.replace(/\/\*[\s\S]*?\*\//g, "");
  const found = new Map(), stack = [];
  let start = 0;
  for (let i = 0; i < css.length; i++) {
    const c = css[i];
    if (c === "{") { stack.push(css.slice(start, i).trim().replace(/\s+/g, " ")); start = i + 1; continue; }
    if (c !== ";" && c !== "}") continue;
    if (!(stack.length === 1 && stack[0] === ":root")) for (const m of css.slice(start, i).match(LIT) || []) {
      const k = stack.join(" > ");
      if (!found.has(k)) found.set(k, []);
      found.get(k).push(norm(m));
    }
    if (c === "}") stack.pop();
    start = i + 1;
  }
  return found;
}

// A selector list's selectors (commas inside :is() and the like don't split)
const parts = (sel) => { const o = []; let d = 0, s = 0; [...sel].forEach((c, i) => { d += c === "(" ? 1 : c === ")" ? -1 : 0; if (c === "," && !d) { o.push(sel.slice(s, i).trim()); s = i + 1; } }); return [...o, sel.slice(s).trim()]; };

// Genuinely needed: any literal in a rule whose every selector matches one pattern
const ALLOW = [
  [/^(\.ap-prev\[data-theme="light"\] )?\.(qs|ap)-/, "the Chat panel preview: a hand copy of the answer page's own tokens (B8)"],
  [/^\.pc-wheel$/, "the colour wheel"],
];

const css = fs.readFileSync(path.join(__dirname, "..", "settings", "settings.css"), "utf8");
const found = literals(css);
if (process.argv.includes("--list")) { for (const [k, v] of found) console.log(JSON.stringify(k) + ": " + JSON.stringify(v) + ","); process.exit(0); }

ok(/^:root \{[\s\S]*?--accent: light-dark\(#1a1a1a, #eeeae3\);/m.test(css), ":root holds the tokens");
ok(literals(":root { --a: #fff; } .x { color: #fff; border: 1px solid rgba(0, 0, 0, .5); } #bad { color: var(--t1); } @keyframes k { from { background: rgb(1 2 3); } }").size === 2,
  "the scan finds literals outside :root and in nested rules, not in :root or selectors");
ok(parts(".qs-meta, :is(.a, .b) .c").join("|") === ".qs-meta|:is(.a, .b) .c", "a selector list splits at its own commas only");
const bad = [], used = new Set();
for (const [sel, lits] of found) {
  const allow = ALLOW.find(([re]) => parts(sel).every((x) => re.test(x)));
  if (allow) { used.add(allow[1]); continue; }
  for (const l of lits) bad.push(`${sel}: ${l}`);
}
ok(!bad.length, "a colour literal outside :root (use a token, or allowlist it with a reason):\n  " + bad.join("\n  "));
const stale = ALLOW.filter(([, why]) => !used.has(why)).map(([re]) => String(re));
ok(!stale.length, "allowlist entries that match nothing any more (remove them):\n  " + stale.join("\n  "));
// menu.css (the popup list; the note window and the chat panel load it with their own tokens) holds no colour at all
const menu = [...literals(fs.readFileSync(path.join(__dirname, "..", "settings", "menu.css"), "utf8"))].map(([sel, l]) => `${sel}: ${l.join(", ")}`);
ok(!menu.length, "a colour literal in menu.css (use a var(--…) token and list it in its header):\n  " + menu.join("\n  "));
console.log(n + " checks passed");
