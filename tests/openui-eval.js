// How often models write OpenUI the answer page draws (panel.openui): five questions to each model with the chat panel's
// OpenUI system prompt, each reply drawn as qs-page.js draws it (the same component list), and the system prompt's
// extra input tokens (the providers' own counters). Keys only from the environment, sent only to their provider.
//   node tests/openui-eval.js [--only claude,gemini,local] [--local http://127.0.0.1:18093] [--out <dir>]
//   claude: ANTHROPIC_API_KEY (claude-haiku-5-5); gemini: GEMINI_API_KEY (gemini-3.8-flash); local: a llama-server
//   with the built-in Qwen3.5 2B (thinking off, as the chat panel's low effort)
const fs = require("fs"), path = require("path");
const ROOT = path.join(__dirname, "..");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const arg = (k, d) => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : d; };
const only = arg("--only", "claude,gemini,local").split(",");
const LOCAL = arg("--local", "http://127.0.0.1:18093");
const OUT = arg("--out", path.join(__dirname, "out", "openui-eval"));
const date = new Date().toISOString().slice(0, 10);
const SYSTEM = fs.readFileSync(path.join(ROOT, "src", "core", "answers", "openui-prompt.txt"), "utf8").trimEnd().replace("{date}", date);
const STANDARD = /pub const STANDARD_SYSTEM: &str = "([^"]+)";/.exec(fs.readFileSync(path.join(ROOT, "src", "core", "answers", "mod.rs"), "utf8"))[1].replace("{date}", date);
const page = fs.readFileSync(path.join(ROOT, "QuickSearch", "lib", "qs-page.js"), "utf8");
const KEEP = JSON.parse(/const OPENUI_KEEP = (\[[^\]]*\]);/.exec(page)[1]);

const QUESTIONS = [
  "What is the capital of Australia?",
  "Compare Python, JavaScript and Rust for a beginner: speed, learning curve and what each is used for.",
  "How do I change my Windows 11 PIN? Step by step.",
  "Roughly how has Japan's population changed each decade since 1960, and why?",
  "What's the difference between TCP and UDP? Include a short Python UDP sender.",
];

const post = async (url, headers, body) => {
  const r = await fetch(url, { method: "POST", headers: { "content-type": "application/json", ...headers }, body: JSON.stringify(body) });
  const j = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(`${r.status} ${JSON.stringify(j).slice(0, 300)}`);
  return j;
};
const MODELS = {
  claude: { name: "Claude Haiku 5.5", env: "ANTHROPIC_API_KEY",
    async ask(key, system, q) {
      const j = await post("https://api.anthropic.com/v1/messages", { "x-api-key": key, "anthropic-version": "2023-06-01" },
        { model: "claude-haiku-5-5", max_tokens: 4000, system, messages: [{ role: "user", content: q }] });
      return { text: j.content.filter((c) => c.type === "text").map((c) => c.text).join(""), out: j.usage.output_tokens, input: j.usage.input_tokens };
    },
    async count(key, system) {
      const j = await post("https://api.anthropic.com/v1/messages/count_tokens", { "x-api-key": key, "anthropic-version": "2023-06-01" },
        { model: "claude-haiku-5-5", system, messages: [{ role: "user", content: "Hi" }] });
      return j.input_tokens;
    } },
  gemini: { name: "Gemini 3.8 Flash", env: "GEMINI_API_KEY",
    async ask(key, system, q) {
      const j = await post("https://generativelanguage.googleapis.com/v1beta/models/gemini-3.8-flash:generateContent", { "x-goog-api-key": key },
        { system_instruction: { parts: [{ text: system }] }, contents: [{ role: "user", parts: [{ text: q }] }] });
      const parts = (j.candidates && j.candidates[0].content && j.candidates[0].content.parts) || [];
      return { text: parts.filter((p) => !p.thought).map((p) => p.text || "").join(""), out: (j.usageMetadata || {}).candidatesTokenCount, input: (j.usageMetadata || {}).promptTokenCount };
    },
    async count(key, system) {
      const j = await post("https://generativelanguage.googleapis.com/v1beta/models/gemini-3.8-flash:countTokens", { "x-goog-api-key": key },
        { generateContentRequest: { model: "models/gemini-3.8-flash", system_instruction: { parts: [{ text: system }] }, contents: [{ role: "user", parts: [{ text: "Hi" }] }] } });
      return j.totalTokens;
    } },
  local: { name: "Qwen3.5 2B (built-in)", env: null,
    async ask(_, system, q) {
      const j = await post(LOCAL + "/v1/chat/completions", {}, { model: "local", max_tokens: 3000, temperature: 0.6,
        reasoning_effort: "none", chat_template_kwargs: { enable_thinking: false }, messages: [{ role: "system", content: system }, { role: "user", content: q }] });
      return { text: j.choices[0].message.content || "", out: j.usage.completion_tokens, input: j.usage.prompt_tokens };
    },
    async count(_, system) {
      const j = await post(LOCAL + "/tokenize", {}, { content: system });
      return j.tokens.length;
    } },
};

(async () => {
  fs.mkdirSync(OUT, { recursive: true });
  const browser = await chromium.launch();
  const p = await browser.newPage({ viewport: { width: 640, height: 900 } });
  await p.setContent("<!doctype html><html data-openui-theme=dark><body style='background:#111'><div id=root></div></body></html>");
  await p.addStyleTag({ path: path.join(ROOT, "QuickSearch", "lib", "openui-styles.css") });
  await p.addScriptTag({ path: path.join(ROOT, "QuickSearch", "lib", "openui-bundle.min.js") });
  // Draws a reply as the page does: is it a program (its first line a statement), did it parse to a root and draw text
  const draw = (text) => p.evaluate(async ({ text, KEEP }) => {
    const O = window.__OpenUI, L = O.openuiChatLibrary;
    const components = Object.fromEntries(KEEP.map((n) => [n, L.components[n]]));
    const t = text.trimStart().replace(/^```(?:openui(?:-lang)?)?[ \t]*\n/, "").replace(/\n```\s*$/, "");
    const nl = t.indexOf("\n"), statement = /^[A-Za-z_]\w*\s*=\s*[A-Z]\w*\s*\(/.test(nl < 0 ? t : t.slice(0, nl));
    const box = document.getElementById("root");
    box.replaceChildren();
    const el = document.createElement("div");
    box.append(el);
    let parsed = null;
    const root = O.createRoot(el), t0 = performance.now();
    root.render(O.React.createElement(O.Renderer, { response: t, library: { ...L, components }, isStreaming: false, onParseResult: (r) => { parsed = r; } }));
    for (let i = 0; i < 60 && !(parsed && el.innerText.trim()); i++) await new Promise((r) => requestAnimationFrame(r));
    const ms = performance.now() - t0, meta = (parsed && parsed.meta) || {};
    return { statement, root: !!(parsed && parsed.root), drew: el.innerText.trim().length, errors: (meta.errors || []).map((e) => e.code + (e.component ? ":" + e.component : "")),
      orphaned: (meta.orphaned || []).length, ms: Math.round(ms) };
  }, { text, KEEP });

  const report = { date, systemChars: SYSTEM.length, standardChars: STANDARD.length, models: {} };
  for (const id of only) {
    const m = MODELS[id], key = m.env ? process.env[m.env] : "";
    if (m.env && !key) { console.log(`${m.name}: no ${m.env}, skipped`); continue; }
    const r = report.models[id] = { name: m.name, runs: [] };
    try { r.tokens = { openui: await m.count(key, SYSTEM), standard: await m.count(key, STANDARD) }; } catch (e) { r.tokens = { error: String(e.message).slice(0, 200) }; }
    for (const [i, q] of QUESTIONS.entries()) {
      const t0 = Date.now();
      let res;
      try { res = await m.ask(key, SYSTEM, q); } catch (e) { r.runs.push({ q, error: String(e.message).slice(0, 300) }); console.log(`${m.name} #${i + 1}: ${e.message.slice(0, 120)}`); continue; }
      const d = await draw(res.text);
      // as the page: a program with a root statement that drew text (else it shows as Markdown); clean: no part dropped
      const valid = d.statement && d.root && d.drew > 0 && !d.errors.some((e) => e.startsWith("no-root")), clean = valid && !d.errors.length;
      r.runs.push({ q, secs: (Date.now() - t0) / 1000, out: res.out, input: res.input, valid, clean, ...d });
      fs.writeFileSync(path.join(OUT, `${id}-${i + 1}.txt`), res.text);
      await p.screenshot({ path: path.join(OUT, `${id}-${i + 1}.png`), fullPage: true });
      console.log(`${m.name} #${i + 1}: ${clean ? "clean" : valid ? "drawn" : "MARKDOWN"}${d.errors.length ? " (" + [...new Set(d.errors)].join(", ") + ")" : ""}, ${res.out} out tokens, ${((Date.now() - t0) / 1000).toFixed(1)} s, drawn in ${d.ms} ms`);
    }
    const ok = r.runs.filter((x) => x.valid).length, clean = r.runs.filter((x) => x.clean).length;
    console.log(`${m.name}: ${ok}/${QUESTIONS.length} drawn as OpenUI, ${clean} with nothing dropped; system prompt ${JSON.stringify(r.tokens)} tokens`);
  }
  fs.writeFileSync(path.join(OUT, "report.json"), JSON.stringify(report, null, 1));
  console.log("report: " + path.join(OUT, "report.json"));
  await browser.close();
})().catch((e) => { console.error(e); process.exit(1); });
