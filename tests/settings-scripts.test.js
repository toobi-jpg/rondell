// The Settings page's own code is several classic scripts sharing one global scope (index.html loads them in order, after
// icons.js and agent.js), and nothing else guards that: a top-level name declared twice kills or replaces one script, one that
// window already has is shadowed or overwritten, a script without its own 'use strict' runs sloppy, an unlisted one never runs.
// Checks index.html's tags, that every script compiles and the page's own are strict, the top-level names V8 itself reports
// (declared once, none on window), that the page loads without errors and boots, and that with a host it never asks for mock.js:
// node tests/settings-scripts.test.js
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const dir = path.join(__dirname, "..", "settings");
const page = "file://" + path.join(dir, "index.html") + "#still=1";
const ICON_LIBS = ["icons-lucide.js", "icons-tabler.js", "icons-brands.js"];   // more pill icons (window.ICONS_*), loaded on demand
const LIBS = ["icons.js", "agent.js", ...ICON_LIBS];   // libraries the page's own scripts read at load (window.ICONS, window.RondellAgent)
const MOCK = "mock.js";   // the mock host, one of the page's own: not in the exe, base.js loads it only without the app
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

const compiles = (code, file) => { try { new vm.Script(code, { filename: file }); return null; } catch (e) { return e; } };
const WORD = /[\p{L}_$][\p{L}\p{N}_$]*/gu;

/* A script's top-level names, by V8: `let NAME;` appended to it is a redeclaration SyntaxError exactly when it declares NAME at
   its top level (var, function, let, const, class, destructured). Every word of the source is a candidate, but those that can't
   be a strict binding name; V8 names one clash per compile, so drop that one and compile again. */
function topLevel(code) {
  let pending = [...new Set(code.match(WORD))].filter((w) => !compiles(`'use strict'; let ${w};`));
  const found = [];
  for (;;) {
    const e = compiles(code + "\n;" + pending.map((w) => `let ${w};`).join(""));
    if (!e) return found;
    const m = /Identifier '(.+?)' has already been declared/.exec(e.message);
    if (!m || !pending.includes(m[1])) throw new Error("the name probe: " + e.message);
    found.push(m[1]);
    pending = pending.filter((w) => w !== m[1]);
  }
}
/* Strict at its top level: a `with` statement after it is a SyntaxError (a comment before 'use strict' doesn't matter) */
const strict = (code) => !!compiles(code + "\n;with ({}) {}");
const assignedToWindow = (code) => [...code.matchAll(/\bwindow\.([\p{L}_$][\p{L}\p{N}_$]*)\s*=(?!=)/gu)].map((m) => m[1]);

// The probes on tiny sources (a probe that always answers the same would pass the real scripts)
for (const [code, want] of [
  ["const a = 1;", "a"],
  ["let b, c = 2;", "b,c"],
  ["class D {}", "D"],
  ["function f() {}", "f"],
  ["async function g() {}", "g"],
  ["const { h, i: [j], ...k } = o;", "h,j,k"],   // i is a property, not a binding
  ["{ var l; } for (var m of o) {}", "l,m"],   // a var in a block is hoisted to the top level
  ["{ let p; } function q() { let r; var s; } (function t() { var u; })();", "q"],   // block, function and a function expression's own name are not top level
  ["// const v = 1;\n'let w'; x = y;", ""],   // words in a comment or a string, and an assignment, are not declarations
]) {
  const got = topLevel(code).sort().join();
  ok(got === want, `the top-level names of ${JSON.stringify(code)} are "${want}", the probe says "${got}"`);
}
for (const [code, want] of [
  ["/* a header\n   comment */\n// and another\n'use strict';\nlet a;", true],
  ["'use strict';\nlet a;", true],
  ["let a;\n'use strict';", false],
  ["/* 'use strict' */\nlet a;", false],
  ["let a;", false],
  ["(() => {\n'use strict';\nlet a;\n})();\n", false],   // strict inside a function only
]) ok(strict(code) === want, `strict(${JSON.stringify(code)}) is ${want}`);
ok(assignedToWindow("window.a = 1; window.b == 2; window.c === 3; window.d=4; w.e = 5; x = window.f;").join() === "a,d", "window.NAME = finds plain assignments only");

// 1. index.html: <script src> or <script defer src> tags, each a plain file name that exists, none twice, every script of the
//    folder listed, the libraries first, the page's own deferred (they still run in order, after the libraries, but the parser
//    doesn't stop for each: as blocking scripts they made the page boot about 25 ms later)
const tags = fs.readFileSync(path.join(dir, "index.html"), "utf8").match(/<script\b[^>]*>/gi) || [];
const listed = tags.map((t) => (/^<script (?:defer )?src="([^"]+)">$/.exec(t) || [])[1]);
ok(listed.length && listed.every(Boolean), "index.html: every script is a <script src=\"…\"> or <script defer src=\"…\"> (classic, in order; the CSP bars inline ones): " + tags.filter((t, i) => !listed[i]).join(" "));
const twice = listed.filter((f, i) => listed.indexOf(f) !== i);
ok(!twice.length, "index.html lists a script twice: " + twice.join(", "));
const lost = listed.filter((f) => !/^[\w.-]+\.js$/.test(f) || !fs.existsSync(path.join(dir, f)));
ok(!lost.length, "index.html lists scripts that aren't a .js file with a plain name in settings (the app serves no subfolders): " + lost.join(", "));
const OTHER_PAGES = ["notes.js", "clip.js"];   // the Notes and Clipboard pages' own scripts (notes.html, clip.html), not the Settings page's
const unlisted = fs.readdirSync(dir).filter((f) => f.endsWith(".js") && !listed.includes(f) && !OTHER_PAGES.includes(f) && !ICON_LIBS.includes(f) && f !== MOCK);
ok(!unlisted.length, "scripts in settings that index.html doesn't load: " + unlisted.join(", "));
ok(!listed.includes(MOCK), `index.html doesn't load ${MOCK}: the app would ask for a file the exe hasn't`);
const own = listed.filter((f) => !LIBS.includes(f));
ok(own.length && listed.slice(-own.length).join() === own.join(), `index.html loads the page's own scripts after ${LIBS.join(" and ")}, which they read at load`);
const blocking = own.filter((f) => !tags[listed.indexOf(f)].startsWith("<script defer "));
ok(!blocking.length, "index.html: the page's own scripts are <script defer src>: " + blocking.join(", "));
const read = (f) => { const s = fs.readFileSync(path.join(dir, f), "utf8"); return s.charCodeAt(0) === 0xFEFF ? s.slice(1) : s; };   // the browser drops a BOM
const scripts = [...listed, MOCK];
const src = Object.fromEntries(scripts.map((f) => [f, read(f)]));

// 2, 3. Each compiles as a classic script; the page's own are strict
const broken = scripts.map((f) => [f, compiles(src[f], f)]).filter(([, e]) => e);
ok(!broken.length, "doesn't compile as a classic script: " + broken.map(([, e]) => `${e.stack.split("\n")[0]}: ${e.message}`).join("; "));
const sloppy = [...own, MOCK].filter((f) => !strict(src[f]));
ok(!sloppy.length, "no 'use strict' at the top: " + sloppy.join(", "));

// 4, 5. Top-level names (every script's): declared once, none that a script also sets as window.NAME, none on window
const owners = new Map(), setBy = new Map();
for (const f of scripts) for (const nm of topLevel(src[f])) owners.set(nm, [...(owners.get(nm) || []), f]);
for (const f of scripts) for (const nm of assignedToWindow(src[f])) setBy.set(nm, [...(setBy.get(nm) || []), f]);
const named = (hits) => hits.map(([nm, files]) => `${nm} (${files.join(", ")})`).join("; ");
const twiceDeclared = [...owners].filter(([, files]) => files.length > 1);
ok(!twiceDeclared.length, "declared at the top level of two scripts: " + named(twiceDeclared));
const alsoSet = [...owners].filter(([nm]) => setBy.has(nm));
ok(!alsoSet.length, "declared at the top level, and a script sets window.NAME too: " + named(alsoSet));

(async () => {
  const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
  const p = await browser.newPage();
  await p.goto("about:blank");
  // every name a blank window has, own or inherited (Object.prototype's too: toString & co), and what the host injects (wry's ipc, WebView2's chrome)
  const win = new Set(["ipc", "chrome", ...await p.evaluate(() => {
    const all = new Set();
    for (let o = window; o; o = Object.getPrototypeOf(o)) for (const k of Object.getOwnPropertyNames(o)) all.add(k);
    return [...all];
  })]);
  ok(win.size > 500 && win.has("toString") && win.has("setTimeout"), "the blank window's names were collected: " + win.size);
  const onWindow = [...owners].filter(([nm]) => win.has(nm));
  ok(!onWindow.length, "declared at the top level, but window already has that name (or the host injects it): " + named(onWindow));

  // 6. The page loads without an error and boots (the nav's rings and the ring's pills appear)
  const errors = [];
  p.on("pageerror", (e) => errors.push(e.message));
  p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
  await p.goto(page);
  const shows = (sel) => p.waitForSelector(sel, { timeout: 10000 }).then(() => true, () => false);
  const booted = (await shows(".nav-rings")) && (await shows(".ring-stage .rpill"));
  ok(!errors.length, "loading index.html logs errors: " + errors.join(" | "));
  ok(booted, "the page doesn't boot");

  // 7. With a host (window.ipc, as in the app) the page never asks for the mock host
  const app = await browser.newPage();
  await app.addInitScript(() => { window.ipc = { postMessage() {} }; });
  const asked = [];
  app.on("request", (r) => asked.push(r.url()));
  await app.goto(page);
  ok(asked.some((u) => u.endsWith("/shell.js")) && !asked.some((u) => u.endsWith("/" + MOCK)), `with window.ipc the page loads ${MOCK}: ` + asked.join(" "));
  await browser.close();
  console.log(`settings-scripts: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
