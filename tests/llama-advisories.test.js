// tools/llama-advisories.js's reading of an advisory's vulnerable range (no network): node tests/llama-advisories.test.js
const { inRange } = require("../tools/llama-advisories.js");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

ok(inRange("<= b8145", 12008) === false && inRange("<= b12008", 12008) === true, "<= is inclusive");
ok(inRange("< b12008", 12008) === false && inRange("< b12100", 12008) === true, "< is exclusive");
ok(inRange(">= b11000, < b12009", 12008) === true && inRange(">= b12009, < b12100", 12008) === false, "both ends must hold");
ok(inRange("b12008", 12008) === true && inRange("", 12008) === null && inRange(undefined, 12008) === null, "a bare build; none named");
console.log(n + " checks passed");
