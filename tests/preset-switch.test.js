// A key gives the premade AI actions its service's models (models.js switchPresets): the stock presets (fast, strong)
// made on that service's pair where an AI step uses them, or moved onto it, everything the user changed kept. No
// browser: node tests/preset-switch.test.js
const fs = require("fs");
const path = require("path");
const root = path.join(__dirname, "..");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// The function and its table, as the page declares them (models.js has no exports)
const src = fs.readFileSync(path.join(root, "settings", "models.js"), "utf8");
const table = /^const PRESET_MODELS = \{[\s\S]*?\n\};/m.exec(src), fn = /^function switchPresets\(s, provider\) \{[\s\S]*?\n\}/m.exec(src);
ok(table && fn, "models.js declares PRESET_MODELS and switchPresets");
const [switchPresets, PRESET_MODELS] = new Function(`${table[0]}\n${fn[0]}\nreturn [switchPresets, PRESET_MODELS];`)();
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const fresh = () => JSON.parse(JSON.stringify(DEFAULTS));
const labels = (s) => JSON.stringify(s.rings.map((r) => r.pills.map((p) => p.label)));
const preset = (s, id) => s.models.find((m) => m.id === id);

// The table: Anthropic's pair; every service in it is one Rondell calls, never a model on this PC
ok(PRESET_MODELS.anthropic[0][0] === "claude-haiku-5-5" && PRESET_MODELS.anthropic[1][0] === "claude-sonnet-5-5", "Anthropic's pair is Haiku 5.5 and Sonnet 5.5");
ok(!("builtin" in PRESET_MODELS) && !("local" in PRESET_MODELS), "a model on this PC is never an action's provider");
const provs = fs.readFileSync(path.join(root, "settings", "base.js"), "utf8");
ok(Object.keys(PRESET_MODELS).every((k) => new RegExp(`^  ${k}: \\{ name:`, "m").test(provs)), "every service in it is in base.js PROVIDERS");
ok(Object.values(PRESET_MODELS).every((pair) => pair.every(([id, name]) => id && name && name.length <= 28)), "each has a model id and a name that fits a pill's name (28)");

// A fresh install has no models: OpenAI's key makes both presets, fast first, with the defaults' fields
ok(DEFAULTS.models.length === 0, "the defaults ship no models");
let s = fresh();
ok(switchPresets(s, "openai") === true, "a change is reported");
ok(JSON.stringify(s.models) === JSON.stringify([
  { id: "fast", name: "GPT-6 Luna", provider: "openai", model: "gpt-6-luna", effort: "medium", fallback: false },
  { id: "strong", name: "GPT-6.1 Sol", provider: "openai", model: "gpt-6.1-sol", effort: "high", fallback: true },
]), "fast and strong made on OpenAI's pair, in that order");
ok(labels(s) === labels(DEFAULTS), "the actions keep their labels");

// A later key moves the presets a key made; an Anthropic one after that gives Anthropic's pair
ok(switchPresets(s, "deepseek") === true && preset(s, "fast").model === "deepseek-flash" && preset(s, "fast").name === "DeepSeek Flash"
  && preset(s, "strong").model === "deepseek-v4-pro" && preset(s, "strong").provider === "deepseek", "a second key moves both");
ok(switchPresets(s, "anthropic") === true && preset(s, "fast").model === "claude-haiku-5-5" && preset(s, "fast").name === "Haiku"
  && preset(s, "strong").model === "claude-sonnet-5-5" && preset(s, "strong").name === "Sonnet" && preset(s, "strong").fallback === true, "an Anthropic key moves them to Anthropic's pair");
ok(switchPresets(s, "anthropic") === false, "the same service again changes nothing");

// What the user changed stays: a preset on another model; a renamed preset (its model still moves)
s = fresh();
switchPresets(s, "openai");
preset(s, "strong").model = "gpt-6.1-sol-pro";
preset(s, "fast").name = "Quick";
ok(switchPresets(s, "google") === true, "the stock one moves");
ok(preset(s, "fast").provider === "google" && preset(s, "fast").model === "gemini-3.5-flash-lite" && preset(s, "fast").name === "Quick", "a renamed preset keeps its name");
ok(preset(s, "strong").provider === "openai" && preset(s, "strong").model === "gpt-6.1-sol-pro", "a preset the user changed stays");

// A service with no pair, a model on this PC: nothing changes
for (const prov of ["kimi", "builtin", "local"]) {
  s = fresh();
  ok(switchPresets(s, prov) === false && JSON.stringify(s) === JSON.stringify(DEFAULTS), `${prov}: nothing changes`);
}

// Only the presets a step uses are made (lanes count too)
s = fresh();
for (const r of s.rings) for (const p of r.pills) for (const st of p.steps || []) if (st.model === "strong") st.model = "fast";
switchPresets(s, "openai");
ok(s.models.length === 1 && s.models[0].id === "fast", "no step on strong: only fast");
s = { models: [], rings: [{ pills: [{ steps: [{ type: "if", yesSteps: [{ type: "ai", model: "strong" }], noSteps: [] }] }] }] };
ok(switchPresets(s, "openai") === true && s.models.length === 1 && s.models[0].id === "strong", "a step in a lane counts");
console.log(`${n} checks passed`);
