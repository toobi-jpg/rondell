// Settings → Backup → Import chats on the mock host: the row, the Open dialog's file going to the import, the line while
// it runs and after it (the count, kept when the page repaints), an error, a cancelled dialog.
// node tests/import-chats.test.js [out dir] 
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { until, pause } = require("./lib/wait");
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const page = "file://" + path.join(root, "settings", "index.html") + "#still=1&page=settings&section=backup";
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await require("./lib/browser").launch(chromium);
  const errors = [];
  const open = async (mock) => {
    const p = await browser.newPage({ viewport: { width: 1360, height: 881 } });
    await p.clock.install();   // time flows as usual; runFor steps the mock host's timers (progress at 100 ms, the result after chatsMs)
    p.on("pageerror", (e) => errors.push(e.message));
    p.imports = [];
    p.on("console", (m) => { const t = m.text(); if (t.startsWith("[mock host] chatsImport")) p.imports.push(t.slice(24)); });
    await p.addInitScript((o) => { window.rondellMock = o; }, mock || {});
    await p.goto(page);
    await p.waitForSelector(".sys-card");
    return p;
  };
  const line = (p) => p.textContent("#chatsLine");
  const btn = "#chatsBtn";

  // 1. The row: one button, the hint in its tooltip; the file the dialog picked goes to the import
  let p = await open({ chatsMs: 1200 });
  const row = p.locator(".sys-card .lrow:has(#chatsBtn)");
  ok((await row.locator(".nm").textContent()) === "Chats" && (await p.textContent(btn)).trim() === "Import chats…", "a Chats row with Import chats…");
  ok((await row.getAttribute("title")).includes("ChatGPT, Claude or Gemini") && (await row.getAttribute("title")).includes("Stays on this PC"), "the formats in the tooltip");
  ok((await line(p)) === "", "no line before an import");
  // One --s0 list group of 44 px rows; Export…, Import… and Import chats… are default small
  // buttons, Reset to defaults a danger one; its confirm is the shared modal with Cancel, then the solid danger primary last
  const lg = await p.$eval(".sys-card", (g) => { const s = getComputedStyle(g); return [s.backgroundColor, s.borderRadius, [...g.children].map((r) => r.matches(".lrow") && Math.round(r.getBoundingClientRect().height)).join("/")].join(); });
  ok(lg === "rgba(255, 255, 255, 0.04),12px,44/44/44", "Backup is one list group of 44 px rows: " + lg);
  ok(await p.$$eval(".sys-card .btn", (b) => b.map((x) => x.className).join("|")) === "btn sm|btn sm|btn sm|btn sm danger nav-reset", "default small buttons, Reset to defaults the danger one");
  await p.click("button:has-text('Reset to defaults')");
  const foot = await p.$eval(".modal", (m) => { const h2 = getComputedStyle(m.querySelector(".modal-head h2")), b = [...m.querySelectorAll(".modal-foot .btn")];
    return [h2.fontSize, h2.fontWeight, b.map((x) => x.textContent).join("|"), b.at(-1).matches(".danger.solid"), getComputedStyle(m.querySelector(".modal-foot")).justifyContent].join(); });
  ok(foot === "18px,600,Cancel|Reset everything,true,flex-end", "the Reset confirm: an 18/600 head, Cancel then the solid danger primary last, right-aligned: " + foot);
  await p.keyboard.press("Escape");
  await p.waitForSelector(".modal", { state: "detached" });
  await pause(p);   // the mock host's result comes 1200 ms after the pick, on the page's clock: held before the click, the busy state can't pass unseen
  await p.click(btn);
  await p.clock.runFor(150);   // the mock host's progress line comes at 100 ms
  await until(p, () => document.querySelector("#chatsLine").textContent === "Importing… 600", null, { polling: 50, what: "the progress line" });
  ok(await p.isDisabled(btn), "the button waits while it imports");
  await p.clock.runFor(1200);
  await p.clock.resume();
  await p.waitForFunction(() => document.querySelector("#chatsLine").textContent === "1,204 chats imported");
  ok(!(await p.isDisabled(btn)), "then it's back");
  ok((await p.getAttribute("#chatsLine", "class")) === "test-res ok", "the result is the shared result line, in ok ink with a dot");
  ok(p.imports.length === 1 && p.imports[0] === "C:\\Users\\you\\Downloads\\chatgpt-export.zip", "the picked file is imported: " + p.imports);
  await p.mouse.move(5, 5);
  await p.screenshot({ path: path.join(out, "backup-import-chats.png") });
  // A repaint keeps the line
  await p.click("#nav .nav-ring:has-text('System')");
  await p.click("#nav .nav-ring:has-text('Backup')");
  ok((await line(p)) === "1,204 chats imported", "the line stays after a repaint");
  await p.close();

  // 2. An error says why; a cancelled dialog does nothing
  p = await open({ chatsError: "That file isn't a ChatGPT, Claude or Gemini export." });
  await p.click(btn);
  await p.clock.runFor(500);   // the mock host's error comes after 400 ms
  await p.waitForFunction(() => document.querySelector("#chatsLine").textContent.startsWith("That file"));
  ok(!(await p.isDisabled(btn)), "an error ends the wait");
  ok(await p.$eval("#chatsLine", (e) => e.className === "test-res bad" && getComputedStyle(e).color === "rgb(242, 153, 141)"), "the error in danger ink with a dot");
  await p.close();
  p = await open({ chatsPick: null });
  await p.click(btn);
  await p.clock.runFor(300);   // nothing may follow the cancelled dialog: its answer is due at 40 ms, an import would start with it
  ok((await line(p)) === "" && !(await p.isDisabled(btn)) && p.imports.length === 0, "cancelled: nothing imported, nothing said");
  await p.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`import-chats: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
