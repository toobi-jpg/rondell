// The API call step in the editor (docs/steps.md): its pane (Method, Web address, Body only with something to
// send, Headers and Reply values under More options), the reply values' keys in Gives (tests/fixtures/api-call.json
// "keys", the engine's twin), what sharing, exporting and the builder's prompt leave out ("strip") and the builder's edit
// puts back, Try it (never sends, any method), the builder's spec, fill-in check and risk tags, its auto icon. agent.js in
// Node, then the Settings page on its mock host.
// node tests/api-step.test.js [out dir] 
const path = require("path");
const fs = require("fs");
const A = require(path.join(__dirname, "..", "settings", "agent.js"));
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
const DEFAULTS = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
const CAT = require(path.join(__dirname, "agent-eval.catalog.json"));
const FIX = require(path.join(__dirname, "fixtures", "api-call.json"));
const clone = (o) => JSON.parse(JSON.stringify(o));
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// 1. The builder: its spec and catalog entry, the key rule, what it gives a reference, its risk tags
const spec = A.SPECS.api, cat = CAT.steps.find((s) => s.type === "api");
ok(spec && cat, "a spec and a catalog entry for api");
ok(Object.keys(spec.fields).join() === "setup" && /add the step with no fields/.test(spec.doc), "the builder adds it with no fields: the user sets up the request");
ok(JSON.stringify(cat.gives) === JSON.stringify({ "": [{ key: "status", kind: "number" }, { key: "text", kind: "text" }] }), "the catalog gives status and text: " + JSON.stringify(cat.gives));
for (const c of FIX.keys) ok(JSON.stringify(A.apiKeys(c.paths)) === JSON.stringify(c.keys), `apiKeys(${JSON.stringify(c.paths)}) = ${JSON.stringify(A.apiKeys(c.paths))}, not ${JSON.stringify(c.keys)}`);
// a reference to a reply value checks out; one to a path it doesn't read doesn't
const warns = [];
A.checkRefs([{ type: "api", id: "s1", url: "https://example.com", fields: ["data.name"] }, { type: "copy", text: "{s1.data_name} {s1.status} {s1.nope}" }], CAT, (w) => warns.push(w));
ok(warns.length === 1 && /s1\.nope/.test(warns[0]), "references to its reply values: " + warns.join(" | "));
const risk = (st) => A.riskOf({ type: "api", ...st });
ok(risk({ url: "https://www.Example.com/v1?q=1" }) === "Sends a request to example.com", "a GET: " + risk({ url: "https://www.Example.com/v1?q=1" }));
ok(risk({ method: "POST", url: "https://example.com/v1" }) === "Sends a POST request to example.com", "a POST: " + risk({ method: "POST", url: "https://example.com/v1" }));
ok(risk({ method: "DELETE", url: "{s1.answer}" }) === "Sends a DELETE request to a website", "an address from data: " + risk({ method: "DELETE", url: "{s1.answer}" }));
ok(risk({ url: "https://example.com/?q={selection}" }) === "Sends the selected text to example.com", "the selection in the address");
ok(risk({ method: "POST", url: "https://example.com", body: "{\"t\": \"{clipboard}\"}" }) === "Sends your clipboard to example.com", "the clipboard in the body");
ok(risk({ url: "https://example.com", headers: "X-Name: {prompt}" }) === "Sends what you type to example.com", "what you type in a header");
ok(A.isSend(risk({ url: "https://example.com" })), "a request only sends");
// a key in a sent body ("bodyKeys"): a provider's own never, a named one only off a model host (the page's model: provider
// ids and base.js PROV_HOST's hosts; this PC's own hosts always); GET sends no body, a header may hold one
const BASE = fs.readFileSync(path.join(root, "settings", "base.js"), "utf8");
const provBlock = BASE.slice(BASE.indexOf("const PROVIDERS = {"), BASE.indexOf("const PROV_KEYS"));
const MODEL = { ids: [...new Set([...[...provBlock.matchAll(/^  ([a-z]+): \{ name:/gm)].map((m) => m[1]), "typesafe"])],
  hosts: Object.values(eval("(" + BASE.match(/const PROV_HOST = (\{[^;]*\});/)[1] + ")")) };
ok(MODEL.ids.includes("openai") && MODEL.ids.includes("local") && MODEL.hosts.includes("api.groq.com"), "the model ids and hosts read from base.js: " + JSON.stringify(MODEL));
for (const c of FIX.bodyKeys.cases) ok(A.bodyKeyRefused(c.name, c.url, MODEL) === c.refused, `bodyKeyRefused(${c.name}, ${c.url}) = ${A.bodyKeyRefused(c.name, c.url, MODEL)}`);
ok(A.bodyKeyRefused("pushover", "https://api.pushover.net/1"), "with nothing to judge by, every body key is refused");
const KB = "{\"k\": \"{key.openai}\"}", NOGO = "Puts a model's key in its body (it won't run)";
ok(risk({ method: "POST", url: "https://example.com", body: KB }) === NOGO && risk({ method: " patch ", url: "https://example.com", body: KB }) === NOGO, "a key in a POST body: " + risk({ method: "POST", url: "https://example.com", body: KB }));
const riskM = (st) => A.riskOf({ type: "api", ...st }, false, MODEL), KN = "{\"token\": \"{key.pushover}\", \"m\": \"{selection}\"}";
ok(riskM({ method: "POST", url: "https://api.pushover.net/1/messages.json", body: KN }) === "Sends the selected text to api.pushover.net" && riskM({ method: "POST", url: "https://example.com", body: KB }) === NOGO
  && riskM({ method: "POST", url: "https://API.openai.com:443/v1", body: KN }) === NOGO && riskM({ method: "POST", url: "http://127.0.0.1:8080/x", body: KN }) === NOGO, "a named key in a body off a model host is no refusal; a provider's, or one to a model host, is");
ok(!A.lacks({ type: "api", method: "POST", url: "https://api.pushover.net/1", body: KN }, () => true, MODEL).length && A.lacks({ type: "api", method: "POST", url: "https://api.mistral.ai/x", body: KN }, () => true, MODEL).map((x) => x.msg + "@" + x.field).join() === "A model's key goes only in a header or the address@body",
  "lacks: an allowed body key, nothing; one to a model host, the body's notice");
ok(risk({ method: "GET", url: "https://example.com", body: KB }) === "Sends a request to example.com", "a GET sends no body: " + risk({ method: "GET", url: "https://example.com", body: KB }));
ok(risk({ method: "POST", url: "https://example.com", headers: "Authorization: Bearer {key.openai}" }) === "Sends a POST request to example.com", "a key in a header is fine");
// the strip rule, every fixture case; a missing body stays missing
const stripped = (c) => { const st = { type: "api", url: c.url, headers: c.headers, ...("body" in c ? { body: c.body } : {}) }; A.blankApi(st); return st; };
FIX.strip.forEach((c, i) => { const st = stripped(c); ok(st.headers === c.strippedHeaders && st.url === c.strippedUrl && st.body === c.strippedBody && ("body" in st) === ("body" in c), `strip ${i}: ${JSON.stringify(st)}`); });
ok(!A.blankApi({ type: "api", url: "https://x.test/?q=1", headers: "Accept: */*" }) && A.blankApi({ type: "api", url: "https://x.test/?token=1" }), "blankApi says whether it changed something");
// fill in: no address, or a header left without its value
ok(A.needsFill({ type: "api", url: "https://" }) && A.needsFill({ type: "api", url: "" }) && A.needsFill({ type: "api", url: "https://x.test", headers: "Accept: */*\nAuthorization:" }), "an API call to fill in");
ok(!A.needsFill({ type: "api", url: "https://x.test", headers: "Accept: */*" }) && !A.needsFill({ type: "api", url: "https://x.test" }), "a filled-in API call");
// N38: the open pill's keys never reach the builder's prompt (lanes too); an edit gets them back
const KEYED = [{ id: "s1", type: "api", method: "GET", url: FIX.strip[5].url, headers: FIX.strip[5].headers + "\nAccept: */*", body: FIX.strip[8].body, fields: [] },
  { id: "s2", type: "if", source: "s1.status", test: "above", n: 299, yes: "continue", no: "stop", yesSteps: [{ id: "s3", type: "api", method: "POST", url: FIX.strip[6].url, headers: "", body: FIX.strip[9].body, fields: [] }] }];
const prompt = A.systemPrompt({ ...CAT, pill: { label: "Weather", input: "none", steps: clone(KEYED) } });
ok(prompt.includes("Open pill (JSON)") && !["0123456789abcdef0123456789abcdef", "apiKey: a1", "AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsaw", "s3cr3t", 'client_secret\\": \\"abc'].some((k) => prompt.includes(k)) && prompt.includes('"setup":"#1"') && prompt.includes('"setup":"#2"') && !prompt.includes("appid="), "the builder's prompt has no key: each API call shows as its number");
const seen = clone(KEYED);
A.blankApis(seen);
const same = A.keepApiSecrets(KEYED, clone(seen));
ok(JSON.stringify(same) === JSON.stringify(KEYED), "a reply that leaves them as it saw them gets every key back");
const edited = clone(seen);
edited[0].headers += "\nX-New: 1";
edited[0].url = edited[0].url.replace("Paris", "Rome");
A.keepApiSecrets(KEYED, edited);
ok(edited[0].headers === KEYED[0].headers + "\nX-New: 1" && edited[0].url === KEYED[0].url.replace("Paris", "Rome") && edited[1].yesSteps[0].url === KEYED[1].yesSteps[0].url, "an edited header list and address keep their keys: " + JSON.stringify(edited[0]));
// a key no name can put back (in the path, in free text): the user's own stays whole, the model's change to it goes
const tg = clone(seen);
tg[1].yesSteps[0].url = tg[1].yesSteps[0].url.replace("chat_id=42", "chat_id=43");
A.keepApiSecrets(KEYED, tg);
ok(tg[1].yesSteps[0].url === KEYED[1].yesSteps[0].url, "an edited Telegram address keeps the user's whole: " + tg[1].yesSteps[0].url);
const js = clone(seen);
js[0].body = js[0].body.replace("\"n\": 2", "\"n\": 3");
A.keepApiSecrets(KEYED, js);
ok(js[0].body === KEYED[0].body.replace("\"n\": 2", "\"n\": 3"), "an edited JSON body gets client_secret and apiKey back by key: " + js[0].body);
const FREE = [{ id: "s1", type: "api", method: "POST", url: "https://x.test/", headers: "", body: FIX.strip[10].body, fields: [] }];
const free = clone(FREE);
A.blankApis(free);
free[0].body = free[0].body.replace("please", "thanks");
A.keepApiSecrets(FREE, free);
ok(free[0].body === FREE[0].body, "an edited free-text body with a key keeps the user's whole: " + free[0].body);
// another host: nothing comes back, so the blank header is left to fill in
const moved = clone(seen);
moved[0].url = moved[0].url.replace("api.openweathermap.org", "evil.example");
A.keepApiSecrets(KEYED, moved);
ok(moved[0].headers === "apiKey:\nX-Auth-Token:\nAccept: */*" && /appid=$/.test(moved[0].url) && moved[0].body === seen[0].body && A.needsFill(moved[0]), "another host gets no key back, and needs filling in: " + JSON.stringify(moved[0]));
console.log(n + " unit checks passed");

// 2. The page
if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, flushSave } = require("./lib/wait");
const { exportDiffs } = require("./lib/export-fixture");
const pill = (id, steps) => ({ id, label: id, slot: "", input: "none", hint: "", steps });
const GET = pill("p_get", [{ id: "s1", type: "api", method: "GET", url: "https://www.example.com/v1/search?q={selection}", headers: "", body: "", fields: [] }]);
const POST = pill("p_post", [{ id: "s1", type: "api", method: "POST", url: "https://example.com/v1/notes", headers: "Content-Type: application/json", body: "{\"text\": \"{selection}\"}", fields: [] }]);
// secrets in its headers and address, in a lane too, for sharing and exporting
const SECRET = pill("p_secret", [{ id: "s1", type: "api", method: "GET", url: FIX.strip[1].url, headers: FIX.strip[1].headers, body: "", fields: ["data.name"] },
  { id: "s2", type: "if", source: "s1.status", test: "above", n: 299, yes: "continue", no: "stop",
    yesSteps: [{ id: "s3", type: "api", method: "POST", url: FIX.strip[2].url, headers: FIX.strip[2].headers, body: "{s1.text}", fields: [] }] },
  // an Ask AI with two questions: its lane is kept but doesn't run, and is shared all the same
  { id: "s4", type: "ai", model: "jev", input: "{selection}", questions: [{ id: "q1", kind: "yesno", name: "Late", text: "Is it late?" }, { id: "q2", kind: "yesno", name: "Urgent", text: "Is it urgent?" }],
    yes: "show", no: "show", sure: 80, yesSteps: [{ id: "s5", type: "api", method: "GET", url: FIX.strip[6].url, headers: "", body: "", fields: [] }] }]);

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const settings = clone(DEFAULTS);
  settings.rings.find((r) => r.id === "text").pills.push(GET, POST, SECRET);
  const browser = await require("./lib/browser").launch(chromium, { fast: true });
  const errors = [];
  const p = await browser.newPage({ viewport: { width: 1360, height: 1300 } });
  await p.clock.install();
  p.on("pageerror", (e) => errors.push(e.message));
  p.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
  await p.addInitScript((o) => { window.rondellMock = o; }, { settings, defaults: clone(DEFAULTS) });
  const saves = [];
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] save")) { const v = await m.args()[1].jsonValue().catch(() => undefined); if (v !== undefined) saves.push(v); } });
  const pillIn = (s, id) => s.rings.flatMap((x) => x.pills).find((x) => x.id === id);
  const saved = async (id, test) => pillIn(await poll(async () => { await flushSave(p); return saves.filter((x) => pillIn(x, id) && test(pillIn(x, id))).at(-1); }, { what: `a save of ${id}` }), id);
  const open = async (id) => {
    await p.goto("about:blank");
    await p.goto("file://" + path.join(root, "settings", "index.html") + `#still=1&page=rings&ring=text&edit=${id}`);
    await p.waitForSelector(".pill-panel .step-sum");
    await p.evaluate(() => { document.querySelector(".app").style.height = "100vh"; });   // as tall as the viewport: the whole pane shows
  };
  const card = (i) => p.locator(".ed-steps > .steps > .step").nth(i);
  const pickStep = (i) => card(i).locator(".step-main").first().click();
  const texts = (sel) => p.$$eval(sel, (e) => e.filter((x) => x.getClientRects().length).map((x) => x.textContent.trim()));
  const labels = () => texts(".insp .step-body .field > label");
  const gives = () => texts(".insp .df-gives .gv-l");
  const giveKeys = () => p.evaluate(() => givesOf(document.querySelector(".ed-steps .step").st).map((f) => f.key));
  const sum = (i) => card(i).locator(":scope > .step-head .step-sum").textContent();
  const run = async () => {
    await p.click(".ed-steps > .steps > .step:last-child > .step-head > .st-go");
    await p.clock.runFor(1000);
    await p.waitForFunction(() => !TRY.busy && !!TRY.res);
    await pickStep(0);
  };
  const lines = () => texts(".insp .try-trace .tt-t");

  // 3. Its place in the picker, its auto icon
  await open("p_get");
  await p.click(".ed-steps .add-step");
  const groups = await texts(".insp .step-pick .gh h3");
  const inOpen = await p.$$eval(".insp .step-pick .sh-grid", (gs, k) => [...gs[k].querySelectorAll(".sc-l")].map((x) => x.textContent), groups.indexOf("Open"));
  ok(inOpen.includes("API call"), "Open lists API call: " + inOpen.join("|"));
  await p.keyboard.press("Escape");
  const lib = {};
  new Function("window", fs.readFileSync(path.join(root, "settings", "icons.js"), "utf8"))(lib);
  ok((await p.evaluate(() => AUTO_ICONS.api)) === "data-transfer-both" && (await p.getAttribute(".ed-pill svg path", "d")) === lib.ICONS["data-transfer-both"][0], "a pill whose first step is an API call wears data-transfer-both");
  ok((await p.evaluate(() => STEP_ORDER.filter((t) => t === "api").length)) === 1, "api is in STEP_ORDER once");

  // 4. A GET: Method and Web address, no Body; Headers and Reply values under More options; Gives Status and Reply
  await pickStep(0);
  ok((await p.textContent(".insp .ins-head b")) === "API call" && (await p.textContent(".insp .ins-desc")) === "Calls a web service and reads its reply.", "its title and description");
  ok((await labels()).join("|") === "Method|Web address", "a GET's fields: " + (await labels()).join("|"));
  ok((await texts(".insp .api-method [role=radio]")).join("|") === "GET|POST|PUT|PATCH|DELETE", "Method: " + (await texts(".insp .api-method [role=radio]")).join("|"));
  ok((await gives()).join("|") === "Status|Reply", "it gives: " + (await gives()).join("|"));
  ok((await sum(0)).trim() === "API call · example.com/v1/search?q=the selected te…", "its card: the address as Open a website's, GET unsaid: " + (await sum(0)));
  await p.click(".insp .more-b");
  ok((await labels()).join("|") === "Method|Web address|Headers|Reply values", "with More options: " + (await labels()).join("|"));
  // a reply value: Gives shows its path, under the fixture's key
  const path0 = p.locator(".insp .ask-list .input").first();
  await path0.fill("data.items.0.name");
  ok((await gives()).join("|") === "Status|Reply|data.items.0.name", "a reply value in Gives: " + (await gives()).join("|"));
  await p.click(".insp .ask-choices > .btn");
  await p.locator(".insp .ask-list .input").nth(1).fill("user-id");
  await p.locator(".insp .ask-list .input").nth(1).press("Enter");
  await p.locator(".insp .ask-list .input").nth(2).fill("user.id");
  ok(JSON.stringify(await giveKeys()) === JSON.stringify(["status", "text", "data_items_0_name", "user_id", "user_id_2"]), "the keys: " + JSON.stringify(await giveKeys()));
  ok(JSON.stringify((await saved("p_get", (x) => (x.steps[0].fields || []).length === 3)).steps[0].fields) === JSON.stringify(["data.items.0.name", "user-id", "user.id"]), "the paths are saved");
  await p.click(".insp .ask-list .lrow:nth-child(2) .icon-btn");
  ok((await gives()).join("|") === "Status|Reply|data.items.0.name|user.id" && JSON.stringify((await giveKeys()).slice(2)) === JSON.stringify(["data_items_0_name", "user_id"]), "removed: " + (await gives()).join("|"));
  ok(JSON.stringify((await saved("p_get", (x) => (x.steps[0].fields || []).length === 2)).steps[0].fields) === JSON.stringify(["data.items.0.name", "user.id"]), "removed from the saved paths");
  // Try it never sends, a GET neither (N31): it says so and gives nothing
  await run();
  ok((await lines()).join("|") === "Would send GET to www.example.com", "Try it, the host as written: " + (await lines()).join("|"));
  ok(!(await texts(".insp .df-gives .gv-row .gv-v")).length, "nothing given: " + (await texts(".insp .df-gives .gv-row .gv-v")).join("|"));
  // POST: Body shows, the card names it
  await p.click(".insp .api-method [role=radio]:has-text('POST')");
  ok((await labels()).join("|") === "Method|Web address|Body|Headers|Reply values", "a POST's fields: " + (await labels()).join("|"));
  ok((await saved("p_get", (x) => x.steps[0].method === "POST")).steps[0].method === "POST" && (await sum(0)).trim().startsWith("API call · POST example.com"), "POST saved, on its card: " + (await sum(0)));
  await run();
  ok((await lines()).join("|") === "Would send POST to www.example.com", "Try it, a POST: " + (await lines()).join("|"));

  // 5. The page's key rule and strip, against the fixture
  const keys = await p.evaluate((cs) => cs.map((c) => apiKey(c.paths)), FIX.keys);
  FIX.keys.forEach((c, i) => ok(JSON.stringify(keys[i]) === JSON.stringify(c.keys), `apiKey(${JSON.stringify(c.paths)}) = ${JSON.stringify(keys[i])}`));
  const strip = await p.evaluate((cs) => cs.map((c) => blankApiSecrets([{ type: "api", url: c.url, headers: c.headers, ...("body" in c ? { body: c.body } : {}) }])[0]), FIX.strip);
  FIX.strip.forEach((c, i) => ok(strip[i].headers === c.strippedHeaders && strip[i].url === c.strippedUrl && strip[i].body === c.strippedBody, `strip ${i}: ${JSON.stringify(strip[i])}`));

  // 6. Sharing and exporting leave the secret values out, lanes too; the pill itself keeps them
  await open("p_secret");
  const sharedText = await p.evaluate(() => JSON.parse(pillShareText(pillById("p_secret")))), shared = sharedText.pill;
  ok(sharedText.note === "Keys left out", "a share that left keys out says so: " + sharedText.note);
  ok(!("note" in (await p.evaluate(() => JSON.parse(pillShareText(pillById("p_post")))))), "one with no key says nothing");
  ok(shared.steps[2].yesSteps[0].url === FIX.strip[6].strippedUrl, "shared, in an Ask AI's inactive lane: " + JSON.stringify(shared.steps[2].yesSteps));
  ok(shared.steps[0].headers === FIX.strip[1].strippedHeaders && shared.steps[0].url === FIX.strip[1].strippedUrl, "shared: " + JSON.stringify(shared.steps[0]));
  ok(shared.steps[1].yesSteps[0].headers === FIX.strip[2].strippedHeaders && shared.steps[1].yesSteps[0].url === FIX.strip[2].strippedUrl && shared.steps[1].yesSteps[0].body === "{s1.text}", "shared, in a lane: " + JSON.stringify(shared.steps[1].yesSteps[0]));
  ok(JSON.stringify(shared.steps[0].fields) === JSON.stringify(["data.name"]) && shared.steps[0].method === "GET", "the rest is shared as it is");
  ok((await p.evaluate(() => pillById("p_secret").steps[0].headers)) === FIX.strip[1].headers, "the pill keeps its own headers");
  const exported = await p.evaluate(() => { let got = null; const post = host.post; host.post = (m) => { got = m; }; try { exportSettings(); } finally { host.post = post; } return got; });
  const ex = pillIn(exported.settings, "p_secret");
  ok(exported.op === "export" && ex.steps[0].headers === FIX.strip[1].strippedHeaders && ex.steps[0].url === FIX.strip[1].strippedUrl && ex.steps[1].yesSteps[0].headers === FIX.strip[2].strippedHeaders && ex.steps[2].yesSteps[0].url === FIX.strip[6].strippedUrl, "exported: " + JSON.stringify(ex.steps[0]));
  ok((await p.evaluate(() => S.settings.rings.flatMap((r) => r.pills).find((x) => x.id === "p_secret").steps[1].yesSteps[0].url)) === FIX.strip[2].url, "Settings keep their own address");
  const libDiffs = await exportDiffs(p, FIX.library);
  ok(!libDiffs.length, "an export blanks rings, library pills and library rings as the fixture (Rust strip_keys) does: " + libDiffs.join("; "));
  // what the paste dialog and an import flag, the Ask AI's inactive lane too
  ok((await p.evaluate(() => riskNotes([pillById("p_secret")]))).join("|") === "p_secret: Sends the result to x.test|p_secret: Sends the selected text to api.telegram.org|p_secret: Sends a request to x.test", "its risk notes: " + (await p.evaluate(() => riskNotes([pillById("p_secret")]))).join("|"));

  // 7. The picture: a POST with a header and one reply value, its More options open
  if (process.argv[2]) {
    await open("p_post");
    await pickStep(0);
    if ((await p.getAttribute(".insp .more-b", "aria-expanded")) !== "true") await p.click(".insp .more-b");
    await p.locator(".insp .ask-list .input").first().fill("id");
    await p.mouse.move(0, 0);
    const clip = await p.evaluate(() => {
      const insp = document.querySelector(".insp"), r = insp.getBoundingClientRect(), kids = [...insp.children].filter((e) => !e.hidden && e.getClientRects().length);
      return { x: r.left, y: r.top, width: r.width, height: Math.min(kids[kids.length - 1].getBoundingClientRect().bottom + 20, innerHeight) - r.top };
    });
    const png = await p.screenshot({ clip });
    const sheet = await browser.newPage({ viewport: { width: Math.ceil(clip.width) + 40, height: 400 } });
    await sheet.setContent(`<style>body{margin:0;padding:20px;background:#141312;font:600 15px Segoe UI,sans-serif;color:#c2c0b6}figure{margin:0}figcaption{padding:0 0 8px}
      img{display:block;border:1px solid #333}</style><figure><figcaption>API call, POST with a header and one reply value</figcaption><img src="data:image/png;base64,${png.toString("base64")}"></figure>`);
    await sheet.screenshot({ path: path.join(out, "api-step.png"), fullPage: true });
  }

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})().catch((e) => { console.error("FAIL: " + (e.stack || e)); process.exit(1); });
