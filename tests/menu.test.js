// The shared popup list alone (settings/menu.js + menu.css, rondellMenu): a bare page under the note window's strict
// CSP with only those two files and the tokens menu.css lists (taken from settings.css :root), the way the note window and
// the chat panel load it. The microphone menu: rows with a check, a hairline, a switch row; mouse, keys, Escape, Tab.
// node tests/menu.test.js [screenshot dir]
const fs = require("fs"), path = require("path");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

const DIR = path.join(__dirname, "..", "settings");
const read = (f) => fs.readFileSync(path.join(DIR, f), "utf8");
const menuCss = read("menu.css"), menuJs = read("menu.js"), settingsCss = read("settings.css");

// menu.css names its tokens in its header; every var() it uses is among them (--pop-dy is menu.js's own, with a fallback)
const header = (menuCss.match(/^\/\*[\s\S]*?\*\//) || [""])[0];
const listed = new Set(header.match(/--[\w-]+/g) || []);
const used = new Set([...menuCss.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/var\((--[\w-]+)/g)].map((m) => m[1]).filter((t) => t !== "--pop-dy"));
const missing = [...used].filter((t) => !listed.has(t));
ok(listed.size > 10 && !missing.length, "menu.css's header lists every token it uses; missing: " + missing.join(" "));
ok(/@import url\("menu\.css"\);/.test(settingsCss.split(/@font-face/)[0]), "settings.css imports menu.css first");
// strict CSP: no eval, no inline handlers or style attributes (style properties set from script are fine)
ok(!/\beval\(|new Function|setAttribute\(\s*['"](style|on)|\.cssText|\.style\s*=/.test(menuJs), "menu.js sets no style attribute, handler attribute or eval");
ok(!/\b(h|ico|anim|\$)\(/.test(menuJs.replace(/\/\*[\s\S]*?\*\//g, "")), "menu.js uses none of the Settings helpers");

// The tokens, as settings.css :root defines them (a var() in a value is resolved, so the page needs nothing else)
const root = settingsCss.match(/^:root \{([\s\S]*?)\n\}/m)[1].replace(/\/\*[\s\S]*?\*\//g, "");
const defs = Object.fromEntries([...root.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));
const value = (t) => defs[t].replace(/var\((--[\w-]+)\)/g, (_, x) => value(x));
// (and the UI font, as the pages bundle it)
const fonts = (settingsCss.match(/^@font-face \{[\s\S]*?\}/gm) || []).join("\n");
const tokens = `${fonts}
:root { color-scheme: dark; ${[...listed].map((t) => `${t}: ${value(t)};`).join(" ")} }
html, body { margin: 0; height: 100%; background: #141414; color: #edebe7; font: 500 13px/1.4 var(--font); }
.cap { position: absolute; left: 24px; top: 20px; font-weight: 600; color: #9b9995; }
#mic, #other { position: absolute; left: 24px; top: 64px; height: 30px; padding: 0 12px; border: 0; border-radius: 8px; background: rgba(255, 255, 255, .08); color: inherit; font: inherit; font-weight: 600; }
#other { left: auto; top: auto; right: 24px; bottom: 24px; }`;
const CSP = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; base-uri 'none'; form-action 'none'; object-src 'none'";
const PAGE = `<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="${CSP}">
<link rel="stylesheet" href="tokens.css"><link rel="stylesheet" href="menu.css"></head>
<body><p class="cap">menu.js + menu.css alone: the microphone menu</p><button type="button" id="mic">Microphone</button><button type="button" id="other">Other</button>
<script src="menu.js"></script></body></html>`;
const FILES = { "/": ["text/html", PAGE], "/tokens.css": ["text/css", tokens], "/menu.css": ["text/css", menuCss], "/menu.js": ["text/javascript", menuJs],
  "/geist-latin-wght.woff2": ["font/woff2", "geist-latin-wght.woff2"], "/geist-cyrillic-wght.woff2": ["font/woff2", "geist-cyrillic-wght.woff2"] };

const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { until } = require("./lib/wait");

(async () => {
  const browser = await launch(chromium);
  const ctx = await browser.newContext({ viewport: { width: 420, height: 330 } });
  const other = [], errors = [];
  await ctx.route("**/*", (route) => {
    const u = new URL(route.request().url()), f = u.hostname === "menu.localhost" && FILES[u.pathname];
    if (f) return route.fulfill({ contentType: f[0], headers: { "content-security-policy": CSP }, ...(f[0] === "font/woff2" ? { path: path.join(DIR, f[1]) } : { body: f[1] }) });
    other.push(u.href);
    return route.fulfill({ status: 404, body: "" });
  });
  const p = await ctx.newPage();
  p.on("pageerror", (e) => errors.push(e.message));
  p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
  await p.goto("http://menu.localhost/");
  ok(await p.evaluate(() => typeof rondellMenu === "object" && !("rondellMenu" in window)), "one global, rondellMenu, not on window");

  // The mic menu: Default (picked), Communications, two named mics, a hairline, Hold to record
  const open = () => p.evaluate(() => {
    window.log = [];
    const items = [{ value: "default", label: "Default" }, { value: "communications", label: "Communications" },
      { value: "usb1", label: "Микрофон (USB)" }, { value: "usb2", label: "マイク (USB)" }, "-",
      { switch: true, label: "Hold to record", checked: !!window.hold, onChange: (v) => { window.hold = v; log.push("hold:" + v); } }];
    document.getElementById("mic").focus();
    rondellMenu.open({ anchor: document.getElementById("mic"), items, value: window.dev || "default", label: "Microphone",
      onPick: (it) => { window.dev = it.value; log.push("pick:" + it.value); }, onClose: () => log.push("close") });
  });
  const state = () => p.evaluate(() => {
    const pop = document.querySelector(".popup:not(.out)"), rows = pop ? [...pop.querySelectorAll(".opt")] : [];
    return {
      open: !!pop, layer: !!(pop && pop.parentElement.classList.contains("menu-layer")),
      role: pop && pop.querySelector(".dd-list").getAttribute("role"),
      rows: rows.map((r) => [r.getAttribute("role"), r.getAttribute("aria-checked"), r.textContent.trim(),
        !!r.querySelector(".ck svg") && getComputedStyle(r.querySelector(".ck svg")).visibility === "visible"]),
      sep: pop ? [...pop.querySelectorAll(".dd-sec")].map((s) => s.textContent + "|" + getComputedStyle(s, "::after").height) : [],
      sw: pop && pop.querySelector(".opt-sw .switch") ? getComputedStyle(pop.querySelector(".opt-sw .switch")).backgroundColor : "",
      bg: pop ? getComputedStyle(pop).backgroundColor : "", h: rows[0] ? rows[0].offsetHeight : 0,
      focus: document.activeElement.textContent.trim(), expanded: document.getElementById("mic").getAttribute("aria-expanded"),
      log: window.log.join(),
    };
  });
  const closed = () => until(p, () => !document.querySelector(".popup"), null, { what: "the popup leaving" });

  await open();
  let s = await state();
  ok(s.open && s.layer && s.role === "menu" && s.expanded === "true", "it opens as a menu in its own layer, the anchor expanded: " + JSON.stringify(s));
  ok(JSON.stringify(s.rows.map((r) => r.slice(0, 3))) === JSON.stringify([["menuitemradio", "true", "Default"], ["menuitemradio", "false", "Communications"],
    ["menuitemradio", "false", "Микрофон (USB)"], ["menuitemradio", "false", "マイク (USB)"], ["menuitemcheckbox", "false", "Hold to record"]]), "the rows: " + JSON.stringify(s.rows));
  ok(s.rows.map((r) => r[3]).join() === "true,false,false,false,false", "the check shows on the picked row only");
  ok(s.sep.length === 1 && s.sep[0] === "|1px", "one hairline before the switch row: " + s.sep);
  ok(s.bg === "rgb(35, 35, 35)" && s.h === 34 && s.sw === "rgba(255, 255, 255, 0.16)", "the tokens reach it: --pop surface, 34 px rows, the switch off: " + [s.bg, s.h, s.sw]);
  ok(s.focus === "Default", "focus starts on the picked row");

  // keys: arrows wrap, End, Home, a letter jumps
  // (a Cyrillic letter as a layout would send it: Playwright's keyboard has no such key)
  const key = async (k, want) => {
    if (/^[^\x00-\x7f]$/.test(k)) await p.evaluate((key) => document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true })), k);
    else await p.keyboard.press(k);
    const f = (await state()).focus; ok(f === want, `${k} goes to ${want}, not ${f}`); };
  await key("ArrowDown", "Communications");
  await key("End", "Hold to record");
  await key("ArrowDown", "Default");
  await key("ArrowUp", "Hold to record");
  await key("Home", "Default");
  await key("м", "Микрофон (USB)");
  await key("c", "Communications");

  // the switch row: Space turns it, the menu stays open
  await key("End", "Hold to record");
  await p.keyboard.press("Space");
  await until(p, () => getComputedStyle(document.querySelector(".opt-sw .switch")).backgroundColor === "rgb(238, 234, 227)", null, { what: "the switch's fill" });
  s = await state();
  ok(s.open && s.log === "hold:true" && s.rows[4][1] === "true" && s.sw === "rgb(238, 234, 227)", "Space turns the switch on (accent), the menu stays: " + JSON.stringify(s));
  await p.click(".opt-sw");
  s = await state();
  ok(s.open && s.log === "hold:true,hold:false" && s.rows[4][1] === "false", "a click turns it off again: " + s.log);

  // Enter picks: the menu closes, focus back on the anchor, then onPick
  await p.focus(".opt:has-text('マイク (USB)')");
  await p.keyboard.press("Enter");
  await closed();
  s = await state();
  ok(s.log === "hold:true,hold:false,close,pick:usb2" && s.focus === "Microphone" && s.expanded === "false", "Enter picks, closes, focus back on the mic: " + JSON.stringify(s));

  // the new pick has the check; Escape closes only the menu (a page's own Escape doesn't see it)
  await p.evaluate(() => document.addEventListener("keydown", (e) => { if (e.key === "Escape") log.push("page-esc"); }));
  await open();
  s = await state();
  ok(s.rows.map((r) => r[1]).slice(0, 4).join() === "false,false,false,true" && s.focus === "マイク (USB)", "the pick is checked and focused when it opens again");
  await p.keyboard.press("Escape");
  await closed();
  s = await state();
  ok(s.log === "close" && s.focus === "Microphone", "Escape closes it, focus back, the page's Escape untouched: " + s.log);

  // Tab closes and moves on; a click outside closes; a mouse pick works; opening it on its own anchor closes it
  await open();
  await p.keyboard.press("Tab");
  await closed();
  ok((await state()).log === "close", "Tab closes it");
  await open();
  await p.mouse.click(300, 40);
  await closed();
  ok((await state()).log === "close", "a click outside closes it");
  await open();
  await p.click(".opt:has-text('Communications')");
  await closed();
  ok((await state()).log === "close,pick:communications", "a click picks");
  await open();
  ok(await p.evaluate(() => rondellMenu.open({ anchor: document.getElementById("mic"), items: [] }) === null), "open() on the open anchor closes it");
  await closed();

  // align 'end': the popup's right edge on the anchor's
  await p.evaluate(() => rondellMenu.open({ anchor: document.getElementById("other"), items: [{ value: 1, label: "One" }], align: "end" }));
  const edges = await p.evaluate(() => { const e = document.querySelector(".popup"); return [e.offsetLeft + e.offsetWidth, document.getElementById("other").getBoundingClientRect().right]; });   // (its box, not mid-scale)
  ok(Math.abs(edges[0] - edges[1]) < 1, "align end lines up the right edges: " + edges);
  await p.keyboard.press("Escape");
  await closed();

  // reduced motion (Settings' Reduce motion: html.calm, as the note window and chat panel set it): the popup only fades in
  await p.evaluate(() => document.documentElement.classList.add("calm"));
  await open();
  const frames = await p.evaluate(() => document.querySelector(".popup").getAnimations().flatMap((a) => a.effect.getKeyframes()).map((k) => k.transform || "-").join());
  ok(!/scale|translate/.test(frames), "reduced motion: no movement in its entrance: " + frames);
  await p.keyboard.press("Escape");
  await closed();
  await p.evaluate(() => document.documentElement.classList.remove("calm"));

  if (process.argv[2]) {
    await p.evaluate(() => { window.dev = "default"; window.hold = false; });
    await open();
    await p.evaluate(() => { document.getAnimations().forEach((a) => a.finish()); document.querySelector(".olist").classList.remove("kbd"); });
    await p.mouse.move(0, 0);
    await p.screenshot({ path: path.join(process.argv[2], "menu.png") });
  }

  ok(!errors.length, "no page or CSP errors: " + errors.join(" | "));
  ok(!other.length, "nothing else requested: " + other.join(" "));
  await browser.close();
  console.log(`menu: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
