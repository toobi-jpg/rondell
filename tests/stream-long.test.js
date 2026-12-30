// A long streamed answer (12 KB+: headings, lists, links, a long growing code fence, a table, a callout, citations, a
// file) in template.html in Chromium, under reduced motion (each flush shows all that came): streamed push by push it
// ends as the same DOM as the same pushes replayed at once, and while it streams its links, tables and callout are
// enhanced. Prints the stream's script time (CDP), not checked.
// node tests/stream-long.test.js   (QS_PAGE_JS=<path>: serve that file as lib/qs-page.js, for an old-vs-new compare)
const fs = require("fs"), path = require("path");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const ROOT = path.join(__dirname, "..");
const LIBDIR = path.join(ROOT, "QuickSearch", "lib");
const PAGE_JS = process.env.QS_PAGE_JS || path.join(LIBDIR, "qs-page.js");
const template = fs.readFileSync(path.join(ROOT, "QuickSearch", "template.html"), "utf8");
const pageHtml = (d, look = {}) => template.replace("__QS_DATA__", JSON.stringify(d).replace(/</g, "\\u003c"))
  .replace("__QS_VIEW__", look.view || "advanced").replace("__QS_THEME__", look.theme || "dark").replace("__QS_SIZE__", look.size || "m")
  .replace("__QS_CALM__", "calm");

// --- The fixture -------------------------------------------------------------------------------------------------
const SOURCES = [{ url: "https://developer.mozilla.org/x", title: "setTimeout()", host: "developer.mozilla.org" },
  { url: "https://lodash.com/docs/#debounce", title: "Lodash", host: "lodash.com" }];
const PNG = { mime: "image/png", name: "timeline.png", data: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==" };
const para = (i) => `Paragraph ${i}: each keystroke clears the **pending timer** and starts a new one, so only the last keystroke ` +
  `in a burst fires. See [the MDN page](https://developer.mozilla.org/en-US/docs/Web/API/setTimeout#${i}) and the ` +
  `**Lodash** [debounce docs](https://lodash.com/docs/#debounce-${i}) for the details of leading and trailing calls.\n\n`;
const code = Array.from({ length: 110 }, (_, i) => i % 10 === 0 ? `// step ${i / 10}: wire the handler\n` :
  `  const value${i} = input.value.trim(); if (value${i}.length > ${i % 7}) schedule(() => search(value${i}), ${100 + i});\n`).join("");
// Segments: text (c: the sources it cites), or a file the model made
const SEGMENTS = [
  { t: "# Debouncing a search box\n\nA **debounce** waits until typing pauses before it runs the search, so a fast typist " +
    "sends one request, not twenty. [The timer API](https://developer.mozilla.org/x) is all it needs.", c: [0] },
  { t: "\n\n## Steps\n\n" + [1, 2, 3, 4, 5, 6].map((i) => `${i}. Step ${i}: keep **one timer** per input and [reset it](https://example.com/step-${i}) on each key.\n`).join("") +
    "\n" + para(1) + Array.from({ length: 8 }, (_, i) => `- Point ${i}: the **last call** wins, see [note ${i}](https://example.com/note-${i})\n`).join("") +
    "\n## The code\n\n" + para(2) + "```js\n" + code + "```\n\nThat is the whole hook, cited from the docs.", c: [1] },
  { m: PNG },
  { t: "\n\n## Compared\n\n| Approach | Delay | Leading call | Notes |\n|---|---|---|---|\n" +
    Array.from({ length: 8 }, (_, i) => `| Option ${i} | ${100 + i * 50} ms | ${i % 2 ? "yes" : "no"} | **${i % 3 ? "fine" : "best"}** for [case ${i}](https://example.com/case-${i}) |\n`).join("") +
    "\n> [!NOTE]\n> A debounce of 200 to 300 ms feels instant and still saves **most** requests.\n\n" +
    "### More detail\n\n" + Array.from({ length: 12 }, (_, i) => para(10 + i)).join("") + "That's all: **debounce** the handler and the box stays fast." },
];
// Deltas of 20-40 characters, a few cut between the stars of a ** (others end mid-word on their own)
function deltas() {
  const ops = [];
  for (const s of SEGMENTS) {
    if (s.m) { ops.push({ op: "media", m: s.m }); continue; }
    const t = s.t, stars = [];
    for (let at = t.indexOf("**"); at >= 0; at = t.indexOf("**", at + 2)) if (stars.length < 40) stars.push(at + 1);
    let pos = 0, k = 0;
    while (pos < t.length) {
      const mid = stars.find((p) => p >= pos + 20 && p <= pos + 40);
      const end = Math.min(t.length, mid !== undefined && k % 3 === 0 ? mid : pos + 20 + (k * 7) % 21);
      ops.push({ op: "delta", t: t.slice(pos, end) });
      pos = end;
      k++;
    }
    if (s.c) ops[ops.length - 1].c = s.c;
  }
  return ops;
}
// The turn's parts as the page keeps them from those pushes (qsStream: a c ends a part, a file is a part of its own)
function partsOf(ops) {
  const parts = [];
  for (const o of ops) {
    if (o.op === "media") { parts.push({ t: "", c: [], m: o.m }, { t: "", c: [] }); continue; }
    if (o.t) { if (!parts.length) parts.push({ t: "", c: [] }); parts[parts.length - 1].t += o.t; }
    if (o.c) { parts[parts.length - 1].c = o.c; parts.push({ t: "", c: [] }); }
  }
  return parts;
}
const PEND = { kind: "pending", question: "How do I debounce a search box?", context: "", files: [], label: "Quick Search · Haiku",
  created: "2026-10-12T09:41:00", nonce: "n9", deadline: 4102444800000, provider: "Claude" };
const finalData = (parts) => ({ kind: "answer", provider: "Claude", question: PEND.question, context: "", files: [], label: PEND.label, created: PEND.created,
  requestedModel: "claude-haiku-4-5", effort: "medium", followup: true, nonce: "n9", elapsedMs: 9000, error: "", model: "claude-haiku-4-5", stop: "end_turn",
  queries: [{ query: "debounce input", results: [0, 1], error: "" }], sources: SOURCES, parts, usage: { input: 5400, cached: 0, output: 3800, searches: 1, usd: 0.01 } });
const op = (o) => Object.assign({ cmd: "qs-stream", file: "a.html", nonce: "n9" }, o);
const OPS = [op({ op: "sources", sources: SOURCES, queries: [{ query: "debounce input", results: [0, 1], error: "" }] }), ...deltas().map(op)];
const DONE = op({ op: "done", turn: 0, data: finalData(partsOf(OPS)) });

// A browser context whose qs.localhost serves the template (under reduced motion: html.calm), QuickSearch/lib and PAGE_JS
async function harness(chromium, pageJs = PAGE_JS) {
  const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
  const ctx = await browser.newContext({ viewport: { width: 640, height: 900 } });
  const served = {}, errors = [];
  await ctx.route("**/*", (route) => {
    const u = new URL(route.request().url());
    if (u.hostname !== "qs.localhost") return route.abort();
    const rel = decodeURIComponent(u.pathname.slice(1));
    if (rel === "lib/qs-page.js") return route.fulfill({ path: pageJs, contentType: "text/javascript" });
    if (rel === "lib/menu.js" || rel === "lib/menu.css") return route.fulfill({ path: path.join(ROOT, "settings", rel.slice(4)), contentType: rel.endsWith(".js") ? "text/javascript" : "text/css" });   // (qsguard Served::Shared)
    if (rel.startsWith("lib/")) return route.fulfill({ path: path.join(LIBDIR, rel.slice(4)), contentType: rel.endsWith(".js") ? "text/javascript" : rel.endsWith(".css") ? "text/css" : "font/woff2" });
    return served[rel] ? route.fulfill({ contentType: "text/html", body: served[rel] }) : route.fulfill({ status: 404, body: "" });
  });
  const open = async () => {
    served["a.html"] = pageHtml(PEND);
    const p = await ctx.newPage();
    p.on("pageerror", (e) => errors.push(e.message));
    await p.addInitScript(() => { window.__msgs = []; window.ipc = { postMessage: (m) => window.__msgs.push(m) }; });
    await p.goto("http://qs.localhost/a.html?panel&shown");
    await p.waitForSelector(".first .pending");
    return p;
  };
  return { browser, ctx, open, errors };
}
// A push, then two animation frames (the flush it schedules has run)
const pushDrawn = (p, m) => p.evaluate((m) => new Promise((r) => { window.qsStream(m); requestAnimationFrame(() => requestAnimationFrame(r)); }), m);
const scriptMs = async (cdp) => {
  const m = Object.fromEntries((await cdp.send("Performance.getMetrics")).metrics.map((x) => [x.name, x.value]));
  return { script: m.ScriptDuration * 1000, task: m.TaskDuration * 1000 };
};
// A block's fade-in (.fresh, its animation-delay) taken off at done leaves an empty class="" style="" on the blocks drawn
// within 240 ms of their birth, and none on a block drawn again later: when that happened differs streamed and at once
const answerHtml = (p) => p.$eval(".first .answer", (a) => {
  a.querySelectorAll("[class=''], [style='']").forEach((e) => {
    if (!e.getAttribute("class")) e.removeAttribute("class");
    if (!e.getAttribute("style")) e.removeAttribute("style");
  });
  return a.outerHTML;
});

// What the per-block enhancement must keep true in every flush: links open outside, tables scroll in their wrap, and the
// callout (once two blocks follow it, so its block is fixed) is drawn as one
const enhanced = (p) => p.evaluate(() => {
  const a = document.querySelector(".first .answer");
  if (!a) return { links: 0, bare: [], tables: 0, unwrapped: 0, fixed: false, callout: false, raw: false };
  const links = [...a.querySelectorAll("a:not(.cite)[href]")];
  const q = [...a.querySelectorAll(":scope > blockquote")].find((b) => /\[!NOTE\]|^\s*Note/.test(b.textContent));
  let after = 0;
  for (let e = q && q.nextElementSibling; e; e = e.nextElementSibling) after++;
  return { links: links.length, bare: links.filter((l) => l.target !== "_blank" || !l.rel).map((l) => l.getAttribute("href")),
    tables: a.querySelectorAll("table").length, unwrapped: [...a.querySelectorAll("table")].filter((t) => !t.parentElement.classList.contains("table-wrap")).length,
    fixed: after >= 2, callout: !!q && q.matches("blockquote.callout[data-kind=note]") && !!q.querySelector(".callout-label"), raw: a.textContent.includes("[!NOTE]") };
});

(async () => {
  const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
  const text = DONE.data.parts.map((x) => x.t).join("");
  const cuts = OPS.filter((o) => o.op === "delta" && o.t);
  ok(text.length >= 12000, "the fixture is 12 KB or more: " + text.length);
  ok(cuts.every((o) => o.t.length <= 40) && cuts.filter((o) => o.t.length < 20).length <= SEGMENTS.length, "deltas of 20-40 characters (each segment's last may be shorter)");
  ok(cuts.filter((o) => /\*$/.test(o.t) && !/\*\*$/.test(o.t)).length >= 3, "a few deltas end between the stars of a **");
  ok(cuts.filter((o) => /[a-z]$/i.test(o.t)).length >= 10, "deltas end mid-word");
  ok(OPS.some((o) => o.c && o.c[0] === 0) && OPS.some((o) => o.c && o.c[0] === 1) && OPS.some((o) => o.op === "media"), "citations to both sources and a file");

  const { browser, open, errors } = await harness(chromium);
  // Streamed: push by push, each drawn before the next; the enhancement checked in every flush
  let p = await open();
  const cdp = await p.context().newCDPSession(p);
  await cdp.send("Performance.enable");
  const before = await scriptMs(cdp);
  let seen = { links: 0, tables: 0, fixedCallout: 0 };
  for (const [i, o] of OPS.entries()) {
    await pushDrawn(p, o);
    const e = await enhanced(p);
    ok(!e.bare.length, `flush ${i}: every link opens outside (target and rel): ` + e.bare.join(", "));
    ok(!e.unwrapped, `flush ${i}: every table sits in its .table-wrap`);
    if (e.fixed) ok(e.callout && !e.raw, `flush ${i}: the callout, two blocks on, is a blockquote.callout with its label: ` + JSON.stringify(e));
    seen = { links: Math.max(seen.links, e.links), tables: Math.max(seen.tables, e.tables), fixedCallout: seen.fixedCallout + (e.fixed ? 1 : 0) };
  }
  ok(seen.links >= 30 && seen.tables === 1 && seen.fixedCallout >= 10, "the checks saw the links, the table and the callout fixed mid-stream: " + JSON.stringify(seen));
  const after = await scriptMs(cdp);
  console.log(`streamed ${OPS.length} pushes: ScriptDuration ${(after.script - before.script).toFixed(1)} ms, TaskDuration ${(after.task - before.task).toFixed(1)} ms`);
  ok(await p.$eval(".first .answer", (a) => a.textContent.includes("the box stays fast.")), "the whole answer streamed out");
  await pushDrawn(p, DONE);
  ok(await p.$eval(".first .answer", (a) => !a.classList.contains("streaming") && !!a.querySelector(".hljs-keyword")) && !(await p.$(".first .pending")), "done: the turn is final, code highlighted");
  const streamed = await answerHtml(p);
  await p.close();

  // At once: the same pushes as one replay, drawn, then done
  p = await open();
  await pushDrawn(p, OPS);
  await pushDrawn(p, DONE);
  const atOnce = await answerHtml(p);
  await p.close();
  const at = [...streamed].findIndex((c, i) => c !== atOnce[i]);
  ok(streamed === atOnce, `streamed and at once end as the same answer (first difference at ${at}): ` + JSON.stringify(streamed.slice(Math.max(0, at - 120), at + 120)) +
    " vs " + JSON.stringify(atOnce.slice(Math.max(0, at - 120), at + 120)));

  // Windows line ends (a \r\n cut between two pushes too) and a citation after lines of no-break spaces, which marked
  // takes for text: a fixed block's length must still match the text it came from
  const crText = Array.from({ length: 8 }, (_, i) => `Paragraph ${i}:\r\n` + Array.from({ length: 6 }, (_, k) => `line ${i}.${k} of the answer`).join("\r\n")).join("\r\n\r\n") +
    "\r\n\r\n \n\n　\n\n ";
  const crOps = [];
  for (let pos = 0, k = 0; pos < crText.length; k++) {
    let end = Math.min(crText.length, pos + 20 + (k * 7) % 21);
    if (crText[end - 1] !== "\r" && crText.indexOf("\r", pos + 5) > 0 && k % 4 === 0) end = Math.min(crText.indexOf("\r", pos + 5) + 1, crText.length);
    crOps.push(op({ op: "delta", t: crText.slice(pos, end) }));
    pos = end;
  }
  crOps[crOps.length - 1].c = [0];
  crOps.push(op({ op: "delta", t: "\n\nThe end." }));
  ok(crOps.some((o) => o.t.endsWith("\r")), "a \\r\\n is cut between two pushes");
  const crDone = op({ op: "done", turn: 0, data: finalData(partsOf(crOps)) });
  const crRun = async (each) => {
    const q = await open();
    if (each) {
      for (const o of crOps) await pushDrawn(q, o);
      const lines = await q.$eval(".first .answer", (a) => a.textContent.split(" of the answer").length - 1);
      ok(lines === 48, "\\r\\n streamed: every line drawn once while it streams: " + lines);
    } else await pushDrawn(q, crOps);
    await pushDrawn(q, crDone);
    const html = await answerHtml(q);
    await q.close();
    return html;
  };
  const crStreamed = await crRun(true), crAtOnce = await crRun(false);
  ok(crStreamed === crAtOnce && (crStreamed.match(/line 3\.5 of the answer/g) || []).length === 1,
    "\\r\\n and no-break blanks: streamed and at once end as the same answer, each line once: " + JSON.stringify(crStreamed.slice(0, 600)));
  ok(!errors.length, "no page errors: " + errors.join("; "));
  await browser.close();
  console.log(`stream-long: ${n} checks passed` + (process.env.QS_PAGE_JS ? ` (page script ${process.env.QS_PAGE_JS})` : ""));
})().catch((e) => { console.error(e); process.exit(1); });
