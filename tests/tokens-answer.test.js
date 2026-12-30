// The answer page's colours (docs/design-core.md): every colour of QuickSearch/template.html comes from its token
// blocks (:root, the light theme, panel mode), and qs-page.js has none but the logos' brand colours (LOGOS). Panel
// mode's --ring is tokens.slint's Ink.panel-ring / light-panel-ring. node tests/tokens-answer.test.js
const fs = require("fs");
const path = require("path");
const dir = path.join(__dirname, "..");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const hex = /#[0-9a-fA-F]{3,8}\b|\brgba?\s*\(|\bhsla?\s*\(/g;

const tpl = fs.readFileSync(path.join(dir, "QuickSearch/template.html"), "utf8");
const css = tpl.split("<style>")[1].split("</style>")[0].replace(/\/\*[\s\S]*?\*\//g, "");
const block = (sel) => (new RegExp(sel.replace(/[[\]().="]/g, "\\$&") + " \\{([^}]*)\\}").exec(css) || [])[1] || "";
const blocks = { root: block(":root"), light: block('html[data-theme="light"]'), panel: block("html.panel"), panelLight: block('html.panel[data-theme="light"]') };
let rest = css;
for (const b of Object.values(blocks)) rest = rest.replace(b, "");
const stray = [...rest.matchAll(hex)].map((m) => m[0]);
ok(!stray.length, "colour literals outside template.html's token blocks: " + stray.join(", "));

const v = (b, name) => (new RegExp(`${name}: ([^;]+);`).exec(blocks[b]) || [])[1];
ok(v("root", "--text") === "#edebe7" && v("root", "--text-2") === "#9b9995" && v("root", "--text-3") === "#888683", "dark text is t1, t2, t3");
ok(v("root", "--accent") === "#eeeae3" && v("root", "--accent-text") === "#eeeae3" && v("root", "--on-accent") === "#141311", "dark primary near-white with dark ink");
ok(v("light", "--accent") === "#1b1a17" && v("light", "--on-accent") === "#f3f1ec" && v("light", "--accent-text") === "#3d3b37" && v("light", "--accent-soft") === "rgba(27, 26, 23, .07)", "light primary is dark ink");
ok(/^"Geist"/.test(v("root", "--sans")), "UI chrome in Geist");

const slint = fs.readFileSync(path.join(dir, "ui/tokens.slint"), "utf8");
const ink = (name) => (new RegExp(`property <color> ${name}: (#[0-9a-f]{6,8});`).exec(slint) || [])[1];
ok(v("panel", "--ring") === ink("panel-ring") && v("panelLight", "--ring") === ink("light-panel-ring"), "panel --ring is Ink's panel-ring / light-panel-ring");

// qs-page.js: brand colours in LOGOS only
const js = fs.readFileSync(path.join(dir, "QuickSearch/lib/qs-page.js"), "utf8").split("\n");
const jsBad = js.map((l, i) => [i + 1, l]).filter(([, l]) => !/^\s+[a-z]+: \["#[0-9A-Fa-f]{6}", "/.test(l) && new RegExp(hex.source).test(l.replace(/\/\/.*$/, "")));
ok(!jsBad.length, "colour literals in qs-page.js outside LOGOS: " + jsBad.map(([i]) => "line " + i).join(", "));

console.log(`tokens-answer: ${n} checks passed`);
