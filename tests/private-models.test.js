// The chat model Index images asks for (models.js chatPick, imagePart's fallback): this PC's (Rust's pure::builtin_role
// picks builtinStatus' recommended), or a smaller one that fits a PC with less memory. No browser:
// node tests/private-models.test.js
const fs = require("fs");
const path = require("path");
const root = path.join(__dirname, "..");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// The function and the roles, as the page declares them (models.js has no exports)
const src = fs.readFileSync(path.join(root, "settings", "models.js"), "utf8");
const roles = /^const CHAT_ROLES = .*;/m.exec(src), pick = /^function chatPick\(b\) \{[\s\S]*?\n\}/m.exec(src);
ok(roles && pick, "models.js declares CHAT_ROLES and chatPick");
const chatPick = new Function(`${roles[0]}\n${pick[0]}\nreturn chatPick;`)();

// builtinStatus as Rust sends it, from the real catalog
const CAT = JSON.parse(fs.readFileSync(path.join(root, "assets", "Rondell.models.json"), "utf8")).models;
const status = (hw, recommended) => ({
  ok: true, recommended, hw,
  models: CAT.map((m) => ({ id: m.id, role: m.role, minRamGb: m.minRamGb, state: "none" })),
});
const id = (m) => (m ? m.id : null);
const B4 = "qwen3.5-4b", B2 = "qwen3.5-2b", B08 = "qwen3.5-0.8b";

ok(id(chatPick(status({ ramGb: 63.7, vramGb: 12, avx2: true }, B4))) === B4, "a desktop with a GPU: the 4B");
ok(id(chatPick(status({ ramGb: 7.8, vramGb: 0.1, avx2: true }, B2))) === B2, "an 8 GB laptop: the 2B (Windows reports 7.8 GB)");
ok(id(chatPick(status({ ramGb: 3.8, vramGb: 0, avx2: true }, B2))) === B08, "a 4 GB PC: the 2B needs 8 GB, so the 0.8B");
ok(chatPick(status({ ramGb: 1.9, vramGb: 0, avx2: false }, B2)) === null, "too little memory for any model: none");
ok(id(chatPick(status({ ramGb: 1.9, vramGb: 6, avx2: false }, B4))) === B4, "a 6 GB GPU runs the 4B whatever the RAM");
ok(id(chatPick(status({ ramGb: 15.3, vramGb: 0.1, avx2: true }, B4))) === B4, "Rust's 4B pick stands (a 16 GB laptop whose graphics take some)");
console.log(`${n} checks passed`);
