#!/usr/bin/env node
// Check of the pinned llama.cpp runtime (Rondell.models.json): the ggml-org/llama.cpp security advisories
// whose vulnerable range includes our build, the ones published since our build came out, and the newest b-tag.
// Prints WARN lines only; it always exits 0, offline too (tools/check.sh --all runs it).
//   node tools/llama-advisories.js
const path = require('path');

const API = 'https://api.github.com/repos/ggml-org/llama.cpp';
const tag = require(path.join(__dirname, '..', 'assets', 'Rondell.models.json')).runtime.tag;
const build = Number(tag.replace(/^b/, ''));

// A range like "<= b8145", "< b7437", ">= b100, < b200": true when build n is in it; null when it names no build
function inRange(range, n) {
  const parts = [...String(range || '').matchAll(/(<=|>=|<|>|=)?\s*b?(\d+)/g)];
  if (!parts.length) return null;
  return parts.every(([, op, v]) => {
    const x = Number(v);
    return op === '<=' ? n <= x : op === '<' ? n < x : op === '>=' ? n >= x : op === '>' ? n > x : n === x;
  });
}

async function get(url) {
  const r = await fetch(url, { headers: { accept: 'application/vnd.github+json', 'user-agent': 'rondell-check' }, signal: AbortSignal.timeout(10000) });
  if (!r.ok) throw new Error(`HTTP ${r.status}`);
  return r.json();
}

async function main() {
  const [ours, latest, advisories] = await Promise.all([
    get(`${API}/releases/tags/${tag}`), get(`${API}/releases?per_page=50`), get(`${API}/security-advisories?per_page=100`),
  ]);
  const since = Date.parse(ours.published_at);
  const hits = [];
  for (const a of advisories) {
    const ranges = (a.vulnerabilities || []).map(v => inRange(v.vulnerable_version_range, build)).filter(v => v !== null);
    const affects = ranges.some(Boolean);
    const isNew = Date.parse(a.published_at) > since;
    if (affects || (isNew && !ranges.length)) hits.push(`${a.ghsa_id} (${a.severity}, ${a.published_at.slice(0, 10)}${affects ? ', includes ' + tag : ', range unknown'}): ${a.summary}`);
    else if (isNew) hits.push(`${a.ghsa_id} (${a.severity}, ${a.published_at.slice(0, 10)}, not ${tag}): ${a.summary}`);
  }
  for (const h of hits) console.log(`WARN llama.cpp advisory ${h}`);
  // The newest b-tag among recent releases ("latest" can be another kind of release)
  const newest = Math.max(0, ...latest.map(r => Number((/^b(\d+)$/.exec(r.tag_name) || [])[1]) || 0));
  if (newest > build) console.log(`WARN llama.cpp's newest build is b${newest}; Rondell pins ${tag}`);
}

if (require.main === module) {
  main().catch(e => console.log(`WARN llama.cpp advisories not checked (${e.message})`));
}
module.exports = { inRange };
