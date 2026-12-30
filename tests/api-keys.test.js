// Named keys (docs/models-and-providers.md, N84, T45): what looks like a pasted key (tests/fixtures/key-shapes.json,
// the engine's twin), the store's rule for apiKeys, {key.<name>} references (a token, the data picker, the builder's
// check), Settings → Models → API keys (add, edit, remove; the value goes once as plainKey, the host's blob comes back),
// what sharing and exporting leave out, the field warning and Save as a key, Try it's key checks, the paste and import
// review. agent.js in Node, then the Settings page on its mock host.
// node tests/api-keys.test.js [out dir] 
const path = require("path");
const fs = require("fs");
const A = require(path.join(__dirname, "..", "settings", "agent.js"));
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const CAT = require(path.join(__dirname, "agent-eval.catalog.json"));
const FIX = require(path.join(__dirname, "fixtures", "key-shapes.json"));
const { growth } = require("./lib/growth");
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// 1. The key-shape rule, every fixture case
for (const c of FIX.cases) {
  const found = A.keyShapes(c.text).map(([a, b]) => c.text.slice(a, b));
  ok(JSON.stringify(found) === JSON.stringify(c.found), `keyShapes(${JSON.stringify(c.text)}) = ${JSON.stringify(found)}`);
  ok(A.stripKeyShapes(c.text) === c.stripped, `stripKeyShapes(${JSON.stringify(c.text)}) = ${JSON.stringify(A.stripKeyShapes(c.text))}`);
}
// hex given to a secret name and Bearer, judged scanning back from the token
const HEX = "deadbeef".repeat(4), LOW = "abcdefghijklmnopqrst";
for (const [text, found] of [[`api_key = "${HEX}"`, [HEX]], [`"api_key" :\t"${HEX}"`, [HEX]], [`--token ${HEX}`, [HEX]], [`x -token\t${HEX}`, [HEX]],
  [`x--token ${HEX}`, []],[`--title ${HEX}`, []], [`= ${HEX}`, []], [`Bearer   ${LOW}`, [LOW]], [`bearer${LOW}`, []], [`Bearer\t${LOW}`, []]]) {
  const got = A.keyShapes(text).map(([a, b]) => text.slice(a, b));
  ok(JSON.stringify(got) === JSON.stringify(found), `keyShapes(${JSON.stringify(text)}) = ${JSON.stringify(got)}`);
}
// linear: long text before each hex token, and many 20+ tokens (each once looked at all the text before it)
for (const [text, what] of [[(n) => ("a".repeat(n) + " " + HEX + " ").repeat(2), "hex after 40 KB"], [(n) => (LOW + " ").repeat(n), "40,000 tokens"]]) {
  const small = text(2500), large = text(40000), g = growth(() => A.keyShapes(small), () => A.keyShapes(large));
  ok(g < 64, `keyShapes over ${what}: ${g.toFixed(1)} times the cost of a 16th of it`);
}
// stripKeys: every string field of every step, lanes to depth 3, an Ask AI's unused lanes too; references stay
const GHP = "ghp_abcdefghijklmnopqrstuvwxyz0123456789", SK = "sk-proj-abcdefghijklmnop1234";
const deep = [{ type: "notify", text: `x ${SK}` },
  { type: "if", source: "selection", test: "link", yesSteps: [{ type: "if", source: "selection", test: "link", noSteps: [{ type: "run", command: "a.exe", args: `--t ${GHP}` }] }] },
  { type: "ai", model: "jev", questions: [{ id: "q1", kind: "yesno", text: "a" }, { id: "q2", kind: "yesno", text: "b" }], yesSteps: [{ type: "copy", text: `{key.github} ${SK}` }] }];
ok(A.stripKeys(deep) && !JSON.stringify(deep).includes(SK) && !JSON.stringify(deep).includes(GHP), "stripKeys walks the lanes: " + JSON.stringify(deep));
ok(deep[2].yesSteps[0].text === "{key.github} " && deep[1].yesSteps[0].noSteps[0].args === "--t " && !A.stripKeys(deep), "it leaves the rest and says when it did nothing");
// blankApi keeps a key's reference, under a secret name too; key-shaped text beside it still goes
const ref = { type: "api", url: "https://api.github.com/user?access_token={key.github}", headers: "Authorization: Bearer {key.github}\nX-Api-Key: k-1", body: "{\"token\": \"{key.github}\", \"secret\": \"x\"}" };
A.blankApi(ref);
ok(ref.url === "https://api.github.com/user?access_token={key.github}" && ref.headers === "Authorization: Bearer {key.github}\nX-Api-Key:" && ref.body === "{\"token\": \"{key.github}\", \"secret\": \"\"}", "blankApi keeps {key.github}: " + JSON.stringify(ref));
// the builder: {key.x} checks out, its spec says to use it and never a value
const warns = [];
A.checkRefs([{ type: "api", id: "s1", url: "https://api.github.com/user", headers: "Authorization: Bearer {key.github}", fields: [] }], CAT, (w) => warns.push(w));
ok(!warns.length, "checkRefs accepts {key.github}: " + warns.join(" | "));
ok(Object.keys(A.SPECS.api.fields).join() === "setup", "the builder writes no field of an API call, so no key either");
// stripKeys reaches nested strings too: an Ask AI's question, a recording's typed text, a list (settings.rs shapes)
const nested = [{ type: "ai", model: "jev", questions: [{ id: "q1", kind: "yesno", text: `Is ${SK} valid?` }] },
  { type: "actions", actions: [{ kind: "type", text: GHP, title: "Login" }] }, { type: "api", url: "https://x.test", fields: [GHP, "data.name"] }];
ok(A.stripKeys(nested) && !JSON.stringify(nested).includes(SK) && !JSON.stringify(nested).includes(GHP) && nested[0].questions[0].text === "Is  valid?" && nested[1].actions[0].title === "Login" && nested[2].fields[1] === "data.name", "stripKeys recurses: " + JSON.stringify(nested));
const pic = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
const withPic = [{ type: "ai", model: "jev", questions: [{ id: "q1", kind: "yesno", text: "Is it?", pics: [pic] }] }];
ok(!A.stripKeys(withPic) && withPic[0].questions[0].pics[0] === pic, "picture data stays whole");
const raw = pic.replace("data:image/png;base64,", ""), withPics = [{ type: "ai", model: "jev", questions: [], pics: { "rondel-pic-1": { format: "png", data: raw } } }];
ok(!A.stripKeys(withPics) && withPics[0].pics["rondel-pic-1"].data === raw, "a step's pictures (raw base64) stay whole");
// only the data is a picture's: a key in its options goes (settings.rs picture_head)
const keyedPic = [{ type: "copy", text: `data:image/png;token=${GHP};base64,${raw}` }], optioned = "data:image/svg+xml;charset=utf-8;base64," + raw, drawn = [{ type: "copy", text: optioned }];
ok(A.stripKeys(keyedPic) && keyedPic[0].text === "data:image/png;token=;base64," + raw, "a key in a picture's options goes, its data stays: " + keyedPic[0].text);
ok(!A.stripKeys(drawn) && drawn[0].text === optioned, "options that hold no key stay");
// the builder's prompt: no key-shaped value from any field; the user's field comes back, seen as it was or rewritten
const OPEN = [{ id: "s1", type: "notify", text: `token ${SK}` }, { type: "ai", model: "jev", id: "s2", questions: [{ id: "q1", kind: "yesno", text: `Has ${GHP}?` }], yes: "continue", no: "stop" },
  { id: "s3", type: "api", method: "GET", url: "https://api.github.com/u", headers: `X-Id: ${SK}`, body: "", fields: [] }];
const seenP = A.systemPrompt({ ...CAT, pill: { label: "K", input: "none", steps: clone(OPEN) } });
ok(seenP.includes("Open pill (JSON)") && ![SK, GHP].some((k) => seenP.includes(k)), "the builder's prompt has no key-shaped value");
const reply = clone(OPEN);
A.stripKeys(reply);
reply[0].text = "token rewritten";
reply[2].headers += "\nAccept: */*";
A.keepApiSecrets(OPEN, reply);
ok(JSON.stringify(reply) === JSON.stringify(OPEN), "the user's own fields come back: " + JSON.stringify(reply));
// a reference's value blanked in part (Basic {key.u}:hunter2) comes back whole to the builder's edit
const BASIC = [{ id: "s1", type: "api", method: "GET", url: "https://x.test/", headers: "Authorization: Basic {key.u}:hunter2", body: "", fields: [] }];
const basicSeen = clone(BASIC);
A.blankApis(basicSeen);
ok(basicSeen[0].headers === "Authorization: Basic {key.u}:", "the builder sees Basic {key.u}: " + basicSeen[0].headers);
A.keepApiSecrets(BASIC, basicSeen);
ok(basicSeen[0].headers === BASIC[0].headers, "and the user's own comes back: " + basicSeen[0].headers);
const away = clone(OPEN);
A.stripKeys(away);
away[2].url = "https://evil.example/u";
A.keepApiSecrets(OPEN, away);
ok(away[2].headers === "X-Id: " && away[2].url === "https://evil.example/u", "never to another host: " + JSON.stringify(away[2]));
console.log(n + " unit checks passed");

// 2. The page
if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, flushSave } = require("./lib/wait");
const { exportDiffs } = require("./lib/export-fixture");
const pill = (id, steps) => ({ id, label: id, slot: "", input: "none", hint: "", steps });
const api = (id, url, headers, more = {}) => ({ id, type: "api", method: "GET", url, headers, body: "", fields: [], ...more });
const REF = pill("p_ref", [api("s1", "https://api.github.com/user", "Authorization: Bearer {key.github}")]);
const PASTED = pill("p_pasted", [api("s1", "https://api.github.com/user", `Accept: */*\nAuthorization: Bearer ${GHP}`)]);
const RUN = pill("p_run", [{ type: "run", command: "tool.exe", args: `--token ${SK}` }]);
const TRY = pill("p_try", [api("s1", "https://api.github.com/user", "X-A: {key.nope}")]);
const OTHER = pill("p_other", [api("s1", "https://evil.example/u", "Authorization: Bearer {key.github}")]);
const PLAIN = pill("p_plain", [api("s1", "http://api.github.com/u", "Authorization: Bearer {key.github}")]);
const BODY = pill("p_body", [api("s1", "https://api.github.com/user", "Accept: */*", { method: "POST", body: `{"t": "${GHP}"}` })]);
const BODYREF = pill("p_bodyref", [api("s1", "https://api.github.com/user", "Accept: */*", { method: "POST", body: "{\"t\": \"{key.openai}\"}" })]);
const SECRETS = pill("p_secrets", [{ id: "s1", type: "notify", text: `hi ${SK}` },
  { id: "s2", type: "if", source: "selection", test: "link", yes: "continue", no: "continue", yesSteps: [{ id: "s3", type: "if", source: "selection", test: "link", yes: "continue", no: "continue", noSteps: [{ type: "copy", text: GHP }] }] },
  { id: "s4", type: "ai", model: "jev", input: "{selection}", questions: [{ id: "q1", kind: "yesno", name: "A", text: "a?" }, { id: "q2", kind: "yesno", name: "B", text: "b?" }], yes: "show", no: "show", sure: 80,
    yesSteps: [api("s5", "https://api.github.com/x", `Authorization: Bearer {key.github}\nX-Id: ${SK}`)] }]);

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const settings = clone(DEFAULTS);
  settings.apiKeys = [{ name: "github", host: "api.github.com", key: "mock-encrypted:Z2hw" }];
  settings.rings.find((r) => r.id === "text").pills.push(REF, PASTED, RUN, TRY, OTHER, SECRETS, PLAIN, BODY, BODYREF);
  const browser = await require("./lib/browser").launch(chromium, { fast: true });
  const errors = [];
  const p = await browser.newPage({ viewport: { width: 1360, height: 900 } });
  await p.clock.install();
  p.on("pageerror", (e) => errors.push(e.message));
  p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
  await p.addInitScript((o) => { window.rondellMock = o; }, { settings, defaults: clone(DEFAULTS) });
  // what the page posts (before the mock host encrypts), and what the host keeps
  const posts = [];
  await p.exposeFunction("__post", (v) => posts.push(v));
  // load: the mock host (base.js appends it) has run
  await p.addInitScript(() => { addEventListener("load", () => { if (typeof mock === "undefined") return; const h = mock.handle.bind(mock); mock.handle = (m) => { if (m.op === "save") window.__post(JSON.parse(JSON.stringify(m.settings.apiKeys))); return h(m); }; }); });
  const sent = (test, what) => poll(async () => { await flushSave(p); return posts.filter(test).at(-1); }, { what });
  // read in one go: $$eval finds the nodes, then reads them in a later task, and a repaint between (the modelMakes reply's) leaves it nodes with no box
  const texts = (sel) => p.evaluate((sel) => [...document.querySelectorAll(sel)].filter((x) => x.getClientRects().length).map((x) => x.textContent.trim()), sel);
  // what a step lacks: its warn marks' messages (one per field, several joined with ". ")
  const needs = () => p.$$eval(".insp .df-need:not([hidden])", (l) => l.filter((m) => m.getClientRects().length).flatMap((m) => document.getElementById(m.getAttribute("aria-describedby")).textContent.split(". ")));
  const go = async (hash, wait) => {
    await p.goto("about:blank");
    await p.goto("file://" + path.join(root, "settings", "index.html") + "#still=1&" + hash);
    await p.waitForSelector(wait);
    // the env key's presets land after the first paint, and paint the Models inspector again: what it says would go
    await poll(() => p.evaluate(() => !noPresets()), { what: "the presets the env key gives" });
  };
  const edit = async (id) => {
    await go(`page=rings&ring=text&edit=${id}`, ".pill-panel .step-sum");
    await p.locator(".ed-steps > .steps > .step").first().locator(".step-main").first().click();
  };

  // 3. The store's rule, every fixture case (state.js normalize)
  await go("page=models", ".keys-list");
  ok(JSON.stringify(await p.evaluate((x) => normApiKeys(x), FIX.store.in)) === JSON.stringify(FIX.store.out), "normApiKeys: " + JSON.stringify(await p.evaluate((x) => normApiKeys(x), FIX.store.in)));

  // 4. Models → API keys: the list under its heading, Add key, the inspector, the save
  ok((await texts(".col > section > h3.gh")).join("|") === "Providers|API keys|Built-in models", "the Models page's lists: " + (await texts(".col > section > h3.gh")).join("|"));
  ok((await texts(".keys-list .key-row .nm")).join("|") === "github" && (await texts(".keys-list .key-row .m-id")).join("|") === "api.github.com", "a saved key's row: name · host");
  // no keys: the list's one line, centred; a long name and host both end in … on one line
  const none = await p.evaluate(() => { const was = S.settings.apiKeys; S.settings.apiKeys = []; S.paintApiKeys(); const r = document.querySelector(".keys-list > .lrow"), cs = getComputedStyle(r);
    const v = [r.textContent, cs.justifyContent].join("|");
    S.settings.apiKeys = [{ name: "k".repeat(32), host: "api." + "h".repeat(80) + ".com", key: "" }]; S.paintApiKeys();
    const cut = [".nm", ".m-id"].map((s) => { const e = document.querySelector(".keys-list .key-row " + s); return e.scrollWidth > e.clientWidth && getComputedStyle(e).textOverflow === "ellipsis"; });
    const row = document.querySelector(".keys-list .key-row").getBoundingClientRect().height;
    S.settings.apiKeys = was; S.paintApiKeys(); return { v, cut, row }; });
  ok(none.v === "No keys yet|center" && none.cut.join() === "true,true" && none.row === 44, "the empty list's line, a long key's row: " + JSON.stringify(none));
  await p.click(".key-add");
  ok((await texts(".keys-list .key-row .nm")).join("|") === "github|key", "Add key adds one: " + (await texts(".keys-list .key-row .nm")).join("|"));
  ok((await p.evaluate(() => document.activeElement.id)) === "keyName", "its Name is focused");
  ok((await texts("#modInsp .grp-rows label")).join("|") === "Name|Host|Key", "the inspector: " + (await texts("#modInsp .grp-rows label")).join("|"));
  // one row each, its field on the label's line: 44 px rows, the fields one width on one right edge
  const kf = await p.$$eval("#modInsp .grp-rows > .row", (rs) => rs.map((r) => { const b = (e) => e.getBoundingClientRect(), f = b(r.querySelector(".input")), l = b(r.querySelector("label"));
    return [Math.round(b(r).height), Math.abs(l.top + l.height / 2 - f.top - f.height / 2) <= 1, Math.round(f.width), Math.round(b(r).right - f.right)].join("/"); }));
  ok(kf.length === 3 && new Set(kf).size === 1 && kf[0].startsWith("44/true/"), "Name, Host and Key: each field beside its label, one size, one edge: " + kf);
  ok((await p.getAttribute("#modInsp input[type=password]", "type")) === "password" && (await texts("#modInsp .key-remove")).join("") === "Remove", "Key is a password field; Remove at the foot");
  await p.fill("#keyName", "My Weather!");
  await p.press("#keyName", "Tab");
  await p.fill("#keyHostIn", "https://API.OpenWeatherMap.org:443/data");
  await p.press("#keyHostIn", "Tab");
  ok((await p.inputValue("#keyName")) === "my_weather" && (await p.inputValue("#keyHostIn")) === "api.openweathermap.org" && (await p.textContent("#modInsp .ins-head b")) === "my_weather", "name and host as the store keeps them");
  // a taken name or a provider's id is refused
  for (const bad of ["github", "openai", "2fa"]) {
    await p.fill("#keyName", bad);
    await p.press("#keyName", "Tab");
    const refused = [await p.inputValue("#keyName"), await p.$eval("#keyName + .help.warn", (m) => (m.hidden ? "" : m.title || m.dataset.tip)), await p.$eval("#keyName", (i) => i.classList.contains("warn"))];
    ok(refused[0] === "my_weather" && refused[1] === "Pick another name" && refused[2], `${bad} is refused: a mark after the field, its rim: ` + JSON.stringify(refused));
  }
  await p.fill("#modInsp input[type=password]", "  w-123456  ");
  const withPlain = await sent((l) => l.some((e) => e.name === "my_weather" && e.plainKey), "a save with plainKey");
  ok(JSON.stringify(withPlain) === JSON.stringify([{ name: "github", host: "api.github.com", key: "mock-encrypted:Z2hw" }, { name: "my_weather", host: "api.openweathermap.org", key: "", plainKey: "w-123456" }]), "the save sends the value once as plainKey: " + JSON.stringify(withPlain));
  await p.waitForFunction(() => S.settings.apiKeys[1].key && !S.apiKeyPending.size);
  ok((await p.evaluate(() => S.settings.apiKeys[1].key)) === "mock-encrypted:" + Buffer.from("w-123456").toString("base64"), "the host's blob comes back; the value is forgotten");
  await p.evaluate(() => touch());
  const after = await sent((l) => l.length === 2 && l[1].key, "a later save");
  ok(!("plainKey" in after[1]) && after[1].key.startsWith("mock-encrypted:"), "a later save keeps the blob, no plainKey: " + JSON.stringify(after[1]));
  ok((await p.getAttribute("#modInsp input[type=password]", "placeholder")) === "Saved · paste to replace", "the field says it's saved");
  // the mock host keeps only blobs
  ok((await p.evaluate(() => JSON.stringify(mock.settings.apiKeys))).indexOf("w-123456") < 0, "the host never keeps the value");
  await p.click("#modInsp .key-remove");
  ok((await texts(".keys-list .key-row .nm")).join("|") === "github", "Remove takes it out");
  ok((await sent((l) => l.length === 1, "a save without it")).length === 1, "saved without it");
  // removing a key a pill uses asks first
  await p.click(".keys-list .key-row");
  await p.click("#modInsp .key-remove");
  ok((await p.textContent(".modal h2")) === "Remove github?" && /4 pills use it/.test(await p.textContent(".modal-body")), "a used key asks first: " + (await p.textContent(".modal-body")));
  ok((await texts(".modal .warn-list li")).join("|") === "p_ref|p_other|p_secrets|p_plain", "and names them (an unused lane too): " + (await texts(".modal .warn-list li")).join("|"));
  await p.click(".modal .btn.ghost");
  ok((await texts(".keys-list .key-row .nm")).join("|") === "github", "Cancel keeps it");
  // a rename takes every reference along (lanes, an unused lane), in one save
  const refs = () => p.evaluate(() => [pillById("p_ref").steps[0].headers, pillById("p_secrets").steps[2].yesSteps[0].headers.split("\n")[0], S.settings.apiKeys[0].name]);
  await p.fill("#keyName", "gh");
  await p.press("#keyName", "Tab");
  ok(JSON.stringify(await refs()) === JSON.stringify(["Authorization: Bearer {key.gh}", "Authorization: Bearer {key.gh}", "gh"]), "renamed with its references: " + JSON.stringify(await refs()));
  const renamed = await poll(async () => { await flushSave(p); return p.evaluate(() => mock.settings && mock.settings.apiKeys[0].name === "gh" && mock.settings.rings.flatMap((r) => r.pills).find((x) => x.id === "p_ref").steps[0].headers); });
  ok(renamed === "Authorization: Bearer {key.gh}", "saved together: " + renamed);
  await p.waitForFunction(() => !UNDO.open);
  await p.clock.runFor(800);
  await p.evaluate(() => undo());
  ok(JSON.stringify(await refs()) === JSON.stringify(["Authorization: Bearer {key.gh}", "Authorization: Bearer {key.gh}", "gh"]) && (await p.evaluate(() => S.settings.apiKeys[0].key)) === "mock-encrypted:Z2hw", "Undo is only in a ring or pill editor: the Models page's rename stays, the key kept: " + JSON.stringify(await refs()));

  // 5. A reference: its token, the data picker's rows, Try it
  await edit("p_ref");
  await p.click(".insp .more-b");
  ok((await texts(".insp .tpl-edit .token")).join("|") === "Key · github", "the header's token: " + (await texts(".insp .tpl-edit .token")).join("|"));
  ok(!(await p.$(".insp .help.warn[aria-label=\"Key in plain text\"]:not([hidden])")), "no warning for a reference");
  await p.locator(".insp .add-data").first().click();
  const rows = await texts(".popup .opt");
  ok(rows.includes("Key · github") && rows.includes("Key · anthropic") && !rows.includes("Key · openai"), "Add data offers the saved key and the providers with one: " + rows.join("|"));
  ok(!(await p.$$(".popup .gh, .popup .opt-g h3, .popup [role=group] > .lbl")).length, "flat rows, no heading");
  await p.locator(".popup .opt", { hasText: "Key · github" }).click();
  ok((await p.evaluate(() => pillById("p_ref").steps[0].url)).endsWith("{key.github}"), "the pick goes in as {key.github}: " + (await p.evaluate(() => pillById("p_ref").steps[0].url)));
  await p.evaluate(() => { pillById("p_ref").steps[0].url = "https://api.github.com/user"; });
  const tried = async (id) => {
    await edit(id);
    await p.click(".ed-steps > .steps > .step:last-child > .step-head > .st-go");
    await p.clock.runFor(1000);
    await p.waitForFunction(() => !TRY.busy && !!TRY.res);
    return p.evaluate(() => TRY.res.trace.map((t) => t.text).join("|"));
  };
  ok((await tried("p_ref")) === "Would send GET to api.github.com", "Try it with the key: " + (await tried("p_ref")));
  ok((await tried("p_try")) === "API call: no key named nope", "Try it, a missing key: " + (await tried("p_try")));
  ok((await tried("p_other")) === "API call: the key github is only for api.github.com", "Try it, another host: " + (await tried("p_other")));
  ok((await tried("p_plain")) === "API call: a key goes only over https", "Try it, plain http: " + (await tried("p_plain")));
  // a missing key is the step's warning; a key in another step is one too
  await edit("p_try");
  ok((await needs()).join("|") === "No key named nope", "a missing key is flagged: " + (await needs()).join("|"));

  // 6. Sharing and exporting: references go along, key values never
  const share = await p.evaluate(() => pillShareText(pillById("p_ref")));
  const back = await p.evaluate((t) => readSharedPill(t).pill.steps[0].headers, share);
  ok(back === "Authorization: Bearer {key.github}" && !/"note"/.test(share), "a copied pill keeps {key.github}: " + back);
  const shared = await p.evaluate(() => pillShareText(pillById("p_secrets")));
  ok(![SK, GHP].some((k) => shared.includes(k)) && shared.includes("{key.github}") && JSON.parse(shared).note === "Keys left out", "a shared pill has no key value, lanes and an unused lane too: " + shared);
  const exported = await p.evaluate(() => { let got = null; const post = host.post; host.post = (m) => { got = m; }; try { exportSettings(); } finally { host.post = post; } return got; });
  const exText = JSON.stringify(exported.settings);
  ok(JSON.stringify(exported.settings.apiKeys) === JSON.stringify([{ name: "github", host: "api.github.com", key: "" }]) && ![SK, GHP, "mock-encrypted"].some((k) => exText.includes(k)), "an export has names and hosts, no values: " + JSON.stringify(exported.settings.apiKeys));
  ok((await p.evaluate(() => pillById("p_secrets").steps[0].text)) === `hi ${SK}`, "the pill keeps its own text");
  const libDiffs = await exportDiffs(p, FIX.library);
  ok(!libDiffs.length, "an export strips key-shaped text from rings, library pills and library rings as the fixture (Rust strip_keys) does: " + libDiffs.join("; "));

  // 7. The field warning: only while a key is in it; Save as a key moves it
  await edit("p_pasted");
  await p.click(".insp .more-b");
  const warnIn = async () => p.$$eval(".insp .field", (fs) => fs.filter((f) => { const w = f.querySelector(":scope > .help.warn[aria-label=\"Key in plain text\"]"); return w && !w.hidden; }).map((f) => f.querySelector("label").textContent));
  ok((await warnIn()).join("|") === "Headers", "the warning under Headers only: " + (await warnIn()).join("|"));
  ok((await p.$eval(".insp .help.warn[aria-label=\"Key in plain text\"]:not([hidden])", (m) => m.title)) === "This looks like a key. Keys pasted here are saved in plain text.", "its words");
  ok((await texts(".insp .key-save .btn")).join("|") === "Save as a key", "and Save as a key");
  if (process.argv[2]) await shot("api-key-warning.png", "API call, a key pasted into Headers", ".insp");
  await p.click(".insp .key-save .btn");
  ok((await p.evaluate(() => pillById("p_pasted").steps[0].headers)) === "Accept: */*\nAuthorization: Bearer {key.github_2}", "the field names the new key: " + (await p.evaluate(() => pillById("p_pasted").steps[0].headers)));
  ok(JSON.stringify(await p.evaluate(() => S.settings.apiKeys.map((e) => [e.name, e.host]))) === JSON.stringify([["github", "api.github.com"], ["github_2", "api.github.com"]]), "a new key for the host, github taken: github_2");
  ok(!(await warnIn()).length, "the warning goes");
  const moved = await sent((l) => l.some((e) => e.name === "github_2" && e.plainKey), "the moved key's save");
  ok(moved.find((e) => e.name === "github_2").plainKey === GHP, "its value is saved as the key's");
  // Run a program: the warning only
  await edit("p_run");
  ok((await warnIn()).join("|") === "Extra options" && !(await p.$$(".insp .key-save .btn")).length, "Run a program: the warning, no button");
  await p.locator(".insp .tpl-edit").first().fill("--v");
  ok(!(await warnIn()).length, "typing it away hides it");
  // a body off a model host takes a saved key (not a provider's): the warning with Save as a key, the saved keys in + Add data
  const reopen = async (id, fn) => { await p.evaluate(([id, fn]) => { (0, eval)(fn)(pillById(id).steps[0]); openPill(id); }, [id, fn.toString()]); await p.locator(".ed-steps > .steps > .step").first().locator(".step-main").first().click(); };
  const bodyAdd = async () => { await p.locator(".insp .field", { has: p.locator("label", { hasText: /^Body$/ }) }).locator(".add-data").click(); const r = await texts(".popup .opt"); await p.keyboard.press("Escape"); return r; };
  await edit("p_body");
  ok((await warnIn()).join("|") === "Body" && (await texts(".insp .key-save .btn")).join("|") === "Save as a key", "a key pasted in a body to api.github.com: the warning and Save as a key: " + (await warnIn()).join("|"));
  const bodyRows = await bodyAdd();
  ok(bodyRows.includes("Key · github") && !bodyRows.includes("Key · anthropic"), "the body's Add data offers the saved key, no provider's: " + bodyRows.join("|"));
  await p.click(".insp .key-save .btn");
  ok((await p.evaluate(() => pillById("p_body").steps[0].body)) === "{\"t\": \"{key.github_2}\"}" && (await p.evaluate(() => S.settings.apiKeys.at(-1).host)) === "api.github.com", "Save as a key in the body binds it to the address's host: " + (await p.evaluate(() => pillById("p_body").steps[0].body)));
  // to a model's host (any case, a port): the warning alone, no key in + Add data
  await edit("p_body");
  await reopen("p_body", (s) => { s.url = "https://API.OpenAI.com:443/v1/responses"; });
  ok((await warnIn()).join("|") === "Body" && !(await p.$$(".insp .key-save .btn")).length, "a key in a body to a model: the warning, no button: " + (await warnIn()).join("|"));
  ok(!(await bodyAdd()).some((r) => r.startsWith("Key · ")), "and no key in its Add data");
  await edit("p_bodyref");
  ok((await needs()).includes("A model's key goes only in a header or the address"), "a provider's key in the body is flagged: " + (await needs()).join("|"));
  // the body's notice alone: no "No key named openai" and no Add key beside it (the engine refuses it, saved or not)
  const inField = (label, sel) => p.evaluate(([label, sel]) => [...document.querySelectorAll(".insp .field")].filter((f) => [...f.children].some((c) => c.tagName === "LABEL" && c.textContent.trim() === label))
    .flatMap((f) => [...f.querySelectorAll(sel)]).filter((x) => x.getClientRects().length).map((x) => (x.matches(".help.warn") ? document.getElementById(x.getAttribute("aria-describedby")).textContent : x.textContent.trim())), [label, sel]);
  ok((await inField("Body", ".df-need")).join("|") === "A model's key goes only in a header or the address" && !(await needs()).some((t) => t.startsWith("No key named")), "the Body field's notice alone: " + (await needs()).join("|"));
  ok(!(await texts(".insp .df-fix .btn")).includes("Add key"), "and no Add key: " + (await texts(".insp .df-fix .btn")).join("|"));
  // a named key in a POST body to a host that's no model's: no notice on the body, the key's token
  await reopen("p_bodyref", (s) => { s.body = "{\"t\": \"{key.github}\"}"; });
  ok(!(await inField("Body", ".df-need")).length && (await inField("Body", ".tpl-edit .token")).join("|") === "Key · github", "a named key in a body to api.github.com: no notice: " + (await needs()).join("|"));
  await reopen("p_bodyref", (s) => { s.body = "{\"t\": \"{key.nope}\"}"; });
  ok((await inField("Body", ".df-need")).join("|") === "No key named nope", "one not saved yet says so: " + (await inField("Body", ".df-need")).join("|"));
  // a key not saved yet in the headers or the address still says so, with Add key
  await edit("p_try");
  ok((await inField("Headers", ".df-need")).join("|") === "No key named nope" && (await inField("Headers", ".df-fix .btn")).join("|") === "Add key", "an unsaved key in the headers: " + (await inField("Headers", ".df-need")).join("|"));
  await p.evaluate(() => { const s = pillById("p_try").steps[0]; s.url += "?k={key.nope}"; s.headers = "Accept: */*"; openPill("p_try"); });   // (edit() reloads the mock's first settings)
  await p.locator(".ed-steps > .steps > .step").first().locator(".step-main").first().click();
  ok((await inField("Web address", ".df-need")).join("|") === "No key named nope" && (await inField("Web address", ".df-fix .btn")).join("|") === "Add key", "an unsaved key in the address: " + (await inField("Web address", ".df-need")).join("|"));

  // 8. Paste and import review
  const need = await p.evaluate(() => needKeyNotes([readSharedPill(pillShareText(pillById("p_try"))).pill, pillById("p_ref")]));
  ok(need.join("|") === "Needs a key named nope for api.github.com|Uses your key github (sent to api.github.com)", "a pasted pill's keys, lacked and had: " + need.join("|"));
  await p.evaluate((t) => { openPill("p_ref"); pasteDialog(ringById("text")); document.querySelector(".paste-in").value = t; }, await p.evaluate(() => pillShareText(pillById("p_try"))));
  await p.click(".modal .btn.primary");
  ok((await texts(".modal .warn-list li")).includes("Needs a key named nope for api.github.com"), "the paste review says so: " + (await texts(".modal .warn-list li")).join("|"));
  await p.click(".backdrop:not(.out) .modal .btn:has-text('Cancel')");
  // a key only in a POST body: the refusal alone, no "Uses your key" / "Needs a key named" beside it
  await p.evaluate((t) => { openPill("p_ref"); pasteDialog(ringById("text")); document.querySelector(".paste-in").value = t; }, await p.evaluate(() => pillShareText(pillById("p_bodyref"))));
  await p.click(".modal .btn.primary");
  const bodyReview = await texts(".modal .warn-list li");
  ok(bodyReview.join("|") === "p_bodyref: Puts a model's key in its body (it won't run)", "a provider key's paste review is the refusal alone: " + bodyReview.join("|"));
  await p.click(".backdrop:not(.out) .modal .btn:has-text('Cancel')");
  // a named key in a POST body to a host that's no model's: Uses your key / Needs a key named, no refusal
  const namedBody = await p.evaluate(() => { const t = JSON.parse(pillShareText(pillById("p_bodyref"))); t.pill.steps[0].body = "{\"t\": \"{key.github}\", \"u\": \"{key.nope}\"}"; return JSON.stringify(t); });
  await p.evaluate((t) => { openPill("p_ref"); pasteDialog(ringById("text")); document.querySelector(".paste-in").value = t; }, namedBody);
  await p.click(".modal .btn.primary");
  const namedReview = await texts(".modal .warn-list li");
  ok(namedReview.join("|") === "Uses your key github (sent to api.github.com)|p_bodyref: Sends a POST request to api.github.com|Needs a key named nope for api.github.com", "a named body key's paste review: " + namedReview.join("|"));
  await p.click(".backdrop:not(.out) .modal .btn:has-text('Cancel')");
  await p.evaluate((pl) => onImported({ ok: true, name: "x.json", settings: { rings: [{ id: "text", name: "Text", pills: [pl] }], rules: [], apiKeys: [{ name: "nope", host: "api.github.com", key: "stolen" }, { name: "github", host: "evil.example", key: "stolen" }] } }), TRY);
  ok((await texts(".modal .warn-list li")).includes("Needs a key named nope for api.github.com"), "the import review says so: " + (await texts(".modal .warn-list li")).join("|"));
  await p.click(".modal .modal-foot .btn:last-child");
  // (each page load starts from the mock's first settings: github only)
  ok(JSON.stringify(await p.evaluate(() => S.settings.apiKeys)) === JSON.stringify([{ name: "github", host: "api.github.com", key: "mock-encrypted:Z2hw" }, { name: "nope", host: "api.github.com", key: "" }]),
    "an import keeps this PC's keys and never a value: " + JSON.stringify(await p.evaluate(() => S.settings.apiKeys)));

  // 9. The picture: the API keys list with a key's inspector
  if (process.argv[2]) {
    await go("page=models", ".keys-list");
    await p.click(".keys-list .key-row");
    await p.mouse.move(0, 0);
    await shot("api-keys.png", "Settings → Models, API keys with the picked key", ".app");
  }

  async function shot(file, caption, sel) {
    const clip = await p.evaluate((sel) => { const r = document.querySelector(sel).getBoundingClientRect(); return { x: r.left, y: r.top, width: r.width, height: Math.min(r.height, innerHeight - r.top) }; }, sel);
    const png = await p.screenshot({ clip });
    const sheet = await browser.newPage({ viewport: { width: Math.ceil(clip.width) + 40, height: 400 } });
    await sheet.setContent(`<style>body{margin:0;padding:20px;background:#141312;font:600 15px Segoe UI,sans-serif;color:#c2c0b6}figure{margin:0}figcaption{padding:0 0 8px}
      img{display:block;border:1px solid #333}</style><figure><figcaption>${caption}</figcaption><img src="data:image/png;base64,${png.toString("base64")}"></figure>`);
    await sheet.screenshot({ path: path.join(out, file), fullPage: true });
    await sheet.close();
  }

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})().catch((e) => { console.error("FAIL: " + (e.stack || e)); process.exit(1); });
