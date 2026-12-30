// The premade AI actions' presets as an Anthropic key makes them (models.js switchPresets): Rondell.defaults.json ships
// no models, so a test that needs its stock actions to have one adds these.
// const { withPresets } = require("./lib/presets"); const s = withPresets(JSON.parse(defaultsText));
const PRESETS = [
  { id: "fast", name: "Haiku", provider: "anthropic", model: "claude-haiku-5-5", effort: "medium", fallback: false },
  { id: "strong", name: "Sonnet", provider: "anthropic", model: "claude-sonnet-5-5", effort: "high", fallback: true },
];
const withPresets = (s) => { s.models = PRESETS.map((m) => ({ ...m })); return s; };
module.exports = { PRESETS, withPresets };
