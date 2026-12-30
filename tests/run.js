// Runs tests/*.test.js a few at a time, slowest first: node tests/run.js [name …] [-j N]
// A name picks tests by part of the file name ("ring-drag" → ring-drag-ring, ring-drag-tap, …). Each file's
// output goes to tests/out/logs/<file>.log; a failing file's last lines are printed. Exit 1 when any file fails.
// A file that fails among the others runs once more alone at the end: if it passes then, it's FLAKY (a line in
// tests/out/flaky.log), not a failure. The files share nothing (no ports, unique screenshot names), and they mostly wait
// on Chromium, so 8 at a time is many times faster than one after another.
const { spawn } = require("child_process");
const fs = require("fs");
const path = require("path");

const args = process.argv.slice(2);
const j = args.indexOf("-j");
const jobs = j >= 0 ? Math.max(1, +args.splice(j, 2)[1] || 1) : 8;
const out = path.join(__dirname, "out");
const logs = path.join(out, "logs");
const timesFile = path.join(out, "times.json");
fs.mkdirSync(logs, { recursive: true });

let times = {};
try { times = JSON.parse(fs.readFileSync(timesFile, "utf8")); } catch (e) {}
const files = fs.readdirSync(__dirname).filter((f) => f.endsWith(".test.js") && (!args.length || args.some((a) => f.includes(a))));
if (!files.length) { console.error("no test matches " + args.join(" ")); process.exit(1); }
files.sort((a, b) => (times[b] || 0) - (times[a] || 0));

// One run of a file: its exit code, seconds and output
function runFile(f) {
  const log = path.join(logs, f + ".log");
  const fd = fs.openSync(log, "w");
  const s = Date.now();
  return new Promise((done) => {
    const p = spawn(process.execPath, [path.join(__dirname, f)], { cwd: path.join(__dirname, ".."), stdio: ["ignore", fd, fd] });
    p.on("exit", (code) => {
      fs.closeSync(fd);
      done({ code, secs: (Date.now() - s) / 1000, text: fs.readFileSync(log, "utf8") });
    });
  });
}
const tail = (text) => text.trimEnd().split("\n").slice(-30).map((l) => "  " + l).join("\n");
const why = (text) => (text.split("\n").find((l) => /^FAIL: |Error/.test(l)) || text.trim().split("\n").at(-1) || "").trim();

const t0 = Date.now();
let next = 0;
const failed = [], again = [], flaky = [];
function run() {
  if (next >= files.length) return Promise.resolve();
  const f = files[next++];
  return runFile(f).then(({ code, secs, text }) => {
    times[f] = secs;
    // A test that couldn't load Playwright skips its pages and still exits 0: that's not a pass
    const skipped = /playwright not found/i.test(text);
    if (skipped) {
      failed.push(f);
      console.log(`FAIL ${f} ${secs.toFixed(1)}s (playwright not found)`);
      console.log(tail(text));
    } else if (code) {
      again.push({ f, code, secs, text });
      console.log(`again ${f} ${secs.toFixed(1)}s: ${why(text)}`);
    } else console.log(`ok   ${f} ${secs.toFixed(1)}s`);
  }).then(run);
}
Promise.all(Array.from({ length: Math.min(jobs, files.length) }, run)).then(async () => {
  fs.writeFileSync(timesFile, JSON.stringify(times, null, 1));
  // A failure among the others runs again alone; more than a few at once is a real break, not load: no reruns then
  const rerun = again.length <= 3;
  for (const first of again) {
    const { code, secs, text } = rerun ? await runFile(first.f) : first;
    if (code) {
      failed.push(first.f);
      console.log(`FAIL ${first.f} ${secs.toFixed(1)}s`);
      console.log(tail(text));
    } else {
      flaky.push(first.f);
      console.log(`FLAKY ${first.f} ${secs.toFixed(1)}s (passed alone; among the others: ${why(first.text)})`);
      const d = new Date(), z = (x) => String(x).padStart(2, "0");
      const day = `${d.getFullYear()}-${z(d.getMonth() + 1)}-${z(d.getDate())} ${z(d.getHours())}:${z(d.getMinutes())}`;
      fs.appendFileSync(path.join(out, "flaky.log"), `${day} ${first.f} ${why(first.text)}\n`);
    }
  }
  const secs = ((Date.now() - t0) / 1000).toFixed(0);
  const note = flaky.length ? ` (flaky: ${flaky.join(" ")})` : "";
  console.log(failed.length ? `NODE FAILED ${failed.length} of ${files.length} ${secs}s${note}` : `NODE OK ${files.length} files ${secs}s${note}`);
  process.exit(failed.length ? 1 : 0);
});
