// Checks the contributor docs against the code: node tools/check-docs.js [docs/<file>.md …]
//   - every file and folder that docs/*.md and the *.md of the root and .github/ name exists, and so does every link's target. A path may
//     leave out the folders in BASES (`core/hook.rs` is src/core/hook.rs); `*` and `<placeholder>` match anything
//   - docs/README.md links every other file in docs/
//   - every rule number that the code or the docs use (N12, T7, P3, B6) is defined once in docs/, as **N12**
//   - no git conflict markers
// With names it reports those files only. Prints the problems and exits 1 when there are any.
const fs = require("fs");
const path = require("path");
const { execFileSync } = require("child_process");

const root = path.resolve(__dirname, "..");
const INDEX = "docs/README.md";
const BASES = ["", "src/", "src/core/", "settings/", "QuickSearch/", "QuickSearch/lib/"];
// Made by a build or a test, or by whoever builds: named in the docs, never in the repository
const MADE = /^(target\/|tests\/(out|node_modules)(\/|$)|services\.json$|releases\.win\.json$|Rondell\.settings\.json$|rondell\.exe$|OUT_DIR)/i;
const EXT = /[^/]\.(rs|js|mjs|css|html|json|jsonl|md|slint|toml|ps1|sh|cmd|png|svg|ico|wav|woff2|yml)$/i;
// Outside backticks only a path from a top-level folder counts: prose is full of a/b
const PLAIN = /(?<![\w./\\-])(?:src|settings|ui|QuickSearch|assets|tests|tools|docs|vendor)\/[\w./*<>-]*[\w>*/]/g;
// Addresses, Windows paths, commands and code are no paths of ours
const SKIP = /^[a-z][a-z0-9+.-]*:|^[/\\%$~#.]|\\|[{}()=;,|"'…]|::|\s-/i;
const COMMAND = /^(node|cargo|bash|git|powershell|npm|npx|rustc) /;
const RULE = /(?<![\w#."'/\\-])([NTPB]\d{1,3})(?![\w"'%-])/g;
const MARKER = /^(<<<<<<< |>>>>>>> |=======\s*$)/;

const files = execFileSync("git", ["ls-files", "--cached", "--others", "--exclude-standard", "-z"], { cwd: root, maxBuffer: 1 << 26 })
  .toString("utf8").split("\0").filter((f) => f && fs.existsSync(path.join(root, f)));
const known = new Set(files.map((f) => f.toLowerCase()));
const dirs = new Set(), names = new Set();
for (const f of known) {
  const parts = f.split("/");
  for (let i = 1; i < parts.length; i++) dirs.add(parts.slice(0, i).join("/") + "/");
  names.add(parts.at(-1));
}

function exists(p) {
  p = p.toLowerCase();
  if (/[*<]/.test(p)) {
    const re = new RegExp("^" + p.replace(/<[^>]*>/g, "*").split("*").map((t) => t.replace(/[.+?^${}()|[\]\\]/g, "\\$&")).join(".*") + "$");
    return [...(p.endsWith("/") ? dirs : known)].some((f) => re.test(f));
  }
  return known.has(p) || dirs.has(p.replace(/\/*$/, "/"));
}

// A file name, or a folder path that starts at a real folder: `a/b` in prose and `x/y` lists of names are not paths
function isPath(s) {
  return EXT.test(s) || (s.includes("/") && BASES.some((b) => dirs.has(b.toLowerCase() + s.split("/")[0].toLowerCase() + "/")));
}

function resolves(s) {
  if (MADE.test(s) || BASES.some((b) => exists(b + s))) return true;
  const key = s.toLowerCase().replace(/\/+$/, "");
  if (/[*<]/.test(key)) return false;
  return key.includes("/") ? files.some((f) => f.toLowerCase().endsWith("/" + key)) : names.has(key);
}

const problems = [];
const docs = files.filter((f) => /^(docs\/|\.github\/)?[^/]+\.md$/.test(f));
const defined = new Map(), used = new Map();
const use = (id, at) => { if (!used.has(id)) used.set(id, at); };

for (const f of docs) {
  const seen = new Set();
  fs.readFileSync(path.join(root, f), "utf8").split(/\r?\n/).forEach((line, i) => {
    const at = `${f}:${i + 1}`;
    if (MARKER.test(line)) problems.push(`${at}: git conflict marker`);
    const miss = (s) => { if (!seen.has(s)) { seen.add(s); problems.push(`${at}: no such path: ${s}`); } };
    for (const m of line.matchAll(/\]\(<?([^)\s#>]+)/g)) {
      if (!/^[a-z][a-z0-9+.-]*:/i.test(m[1]) && !m[1].startsWith("../../") && !exists(path.posix.join(path.posix.dirname(f), m[1]))) miss(m[1]);
    }
    const spans = [...line.matchAll(/`([^`]+)`/g)].map((m) => m[1].trim());
    for (const s of [...spans, ...(line.replace(/`[^`]*`|\]\([^)]*\)/g, " ").match(PLAIN) || [])]) {
      const p = s.replace(/[.:]+$/, "").replace(/:\d+$/, "");
      if (!SKIP.test(p) && !COMMAND.test(p) && (!p.includes(" ") || EXT.test(p)) && isPath(p) && !resolves(p)) miss(p);
    }
    if (!f.startsWith("docs/")) return;
    for (const m of line.matchAll(/^\s*[-*] \*\*([NTPB]\d{1,3})\*\*/g)) {
      if (defined.has(m[1])) problems.push(`${at}: ${m[1]} is defined at ${defined.get(m[1])} too`);
      else defined.set(m[1], at);
    }
    for (const m of line.matchAll(RULE)) use(m[1], at);
  });
}

// Rule numbers in the code's comments and the tests' messages
for (const f of files) {
  if (!/^(src|settings|ui|QuickSearch|tests|tools|build\.rs|Cargo\.toml|deny\.toml)/.test(f) || !/\.(rs|js|css|html|slint|toml|ps1|sh)$/.test(f)) continue;
  if (/icons|\.min\.|openui-|check-docs\.js/.test(f)) continue;
  fs.readFileSync(path.join(root, f), "utf8").split("\n").forEach((line, i) => {
    if (/\/\/|\/?\*|#|<!--/.test(line)) for (const m of line.matchAll(RULE)) use(m[1], `${f}:${i + 1}`);
  });
}
for (const [id, at] of used) if (!defined.has(id)) problems.push(`${at}: ${id} is no rule: docs/ doesn't define it`);

const index = fs.readFileSync(path.join(root, INDEX), "utf8");
for (const f of docs) {
  if (f.startsWith("docs/") && f !== INDEX && !index.includes(`(${path.basename(f)}`)) problems.push(`${INDEX}: doesn't link ${path.basename(f)}`);
}

const only = process.argv.slice(2).map((a) => a.replace(/\\/g, "/"));
const shown = problems.filter((p) => !only.length || only.some((o) => p.startsWith(o)));
for (const p of shown) console.log(p);
console.log(shown.length ? `DOCS FAILED ${shown.length} problem(s)` : `DOCS OK ${docs.length} files, ${defined.size} rules`);
process.exitCode = shown.length ? 1 : 0;
