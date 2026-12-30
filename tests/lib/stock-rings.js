// The stock rings of 1.0.1 (src/stock_1_0_1.json, frozen), for the tests that edit, move or run one of their pills
// (Spelling and Improve first in the text ring, a tap that plays or pauses): what they check isn't which rings ship.
// const { withOldRings } = require("./lib/stock-rings"); const s = withOldRings(JSON.parse(defaultsText));
const path = require("path");
const fs = require("fs");
const FROZEN = JSON.parse(fs.readFileSync(path.join(__dirname, "..", "..", "src", "stock_1_0_1.json"), "utf8"));
const withOldRings = (s) => { s.rings = JSON.parse(JSON.stringify(FROZEN.shipped)); return s; };
// The settings a page without window.rondellMock starts with (mock.js: the defaults and the mock's Google key), with these rings
const oldStock = () => {
  const s = withOldRings(JSON.parse(fs.readFileSync(path.join(__dirname, "..", "..", "Rondell.defaults.json"), "utf8")));
  s.providers.google = { keySource: "env", env: "GEMINI_API_KEY", key: "" };
  return s;
};
module.exports = { FROZEN, withOldRings, oldStock };
