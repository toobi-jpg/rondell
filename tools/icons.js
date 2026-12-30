// Builds settings/icons.js (the pill icon library) from the iconoir package's regular icons:
//   npm pack iconoir@7.12.1 && tar xzf iconoir-7.12.1.tgz && node tools/icons.js package
// Every icon becomes one SVG path (24 x 24, drawn with Iconoir's 1.5 px round stroke): circles, rects, lines, polylines,
// polygons and ellipses are turned into path commands, and paths are rewritten with plain separators so any SVG path
// parser (the browser's, Slint's) reads them the same. A filled element wider than a dot or a bar can't be drawn by the
// stroke, so its icon is skipped (and listed).
// tools/icon-renames.json maps each old (Lucide) name to an Iconoir one: it's written out as window.ICON_RENAMES, so
// saved pills keep their icon, and its names join the target's search words (Iconoir has no tags). Every target must
// exist.
// tools/icon-libs.js requires this file for iconPath and toPath (the other icon libraries go through the same normalizer).
const fs = require("fs");
const path = require("path");

const num = (v) => +(+v).toFixed(3);
// Re-serializes path data: commands and numbers with single spaces, arc flags as their own tokens
function normPath(d) {
  const re = /[MmLlHhVvCcSsQqTtAaZz]|-?(?:\d+\.?\d*|\.\d+)(?:e-?\d+)?/g;
  let i = 0, cmd = "";
  const src = d;
  let m;
  const tokens = [];
  // Arc flags can be written without separators ("a2 2 0 012 2"): read them one character at a time
  while (i < src.length) {
    const c = src[i];
    if (/[\s,]/.test(c)) { i++; continue; }
    if (/[A-Za-z]/.test(c)) { tokens.push(c); cmd = c.toLowerCase(); i++; continue; }
    re.lastIndex = i;
    m = re.exec(src);
    if (!m || m.index !== i) throw new Error("bad path near " + src.slice(i, i + 12));
    tokens.push(m[0]);
    i = re.lastIndex;
  }
  // Then the numbers, with arc flags split off the number they were written against
  const t2 = [];
  let k = 0;
  while (k < tokens.length) {
    const tk = tokens[k];
    if (/[A-Za-z]/.test(tk)) { t2.push(tk); cmd = tk.toLowerCase(); k++; continue; }
    if (cmd === "a") {
      // rx ry rot flag flag x y, repeated
      const args = [];
      while (args.length < 7 && k < tokens.length && !/[A-Za-z]/.test(tokens[k])) {
        const v = tokens[k];
        if ((args.length === 3 || args.length === 4) && v.length > 1) {
          args.push(v[0]); tokens[k] = v.slice(1); continue;
        }
        args.push(v); k++;
      }
      t2.push(...args.map((v, j) => (j === 3 || j === 4) ? v : String(num(v))));
      continue;
    }
    t2.push(String(num(tk))); k++;
  }
  return t2.join(" ");
}
// A path's first moveto is absolute even when written "m" (its extra pairs are relative linetos); joined after another
// element it would be relative, so it's written "M x y l …"
function absStart(d) {
  const t = d.split(" ");
  if (t[0] !== "m") return d;
  t[0] = "M";
  if (t.length > 3 && !/[A-Za-z]/.test(t[3])) t.splice(3, 0, "l");
  return t.join(" ");
}
// The same path with relative commands as absolute ones, for extent() only (the libraries keep the smaller relative form)
const ARGS = { M: 2, L: 2, H: 1, V: 1, C: 6, S: 4, Q: 4, T: 2, A: 7, Z: 0 };
function toAbs(d) {
  const t = d.split(" "), out = [];
  let x = 0, y = 0, sx = 0, sy = 0, cmd = "";
  for (let k = 0; k < t.length;) {
    if (/^[A-Za-z]$/.test(t[k])) {
      cmd = t[k++];
      out.push(cmd.toUpperCase());
      if (cmd === "Z" || cmd === "z") { x = sx; y = sy; continue; }
    }
    const C = cmd.toUpperCase(), n = ARGS[C], args = t.slice(k, k + n);
    if (!n || args.length < n) throw new Error("bad path arguments after " + cmd);
    k += n;
    const v = args.map(Number);
    if (cmd !== C) {
      // x and y offsets: every pair, but H (x only), V (y only) and A (its end point only)
      if (C === "H") v[0] += x;
      else if (C === "V") v[0] += y;
      else if (C === "A") { v[5] += x; v[6] += y; }
      else for (let j = 0; j < n; j += 2) { v[j] += x; v[j + 1] += y; }
      out.push(...v.map((a, j) => (C === "A" && (j === 3 || j === 4)) ? args[j] : String(num(a))));
    } else out.push(...args);
    if (C === "H") x = v[0];
    else if (C === "V") y = v[0];
    else { x = v[n - 2]; y = v[n - 1]; }
    // a moveto's extra pairs are linetos
    if (C === "M") { sx = x; sy = y; cmd = cmd === "M" ? "L" : "l"; }
  }
  return out.join(" ");
}
// The narrow side of the box a path's points span (end and control points; enough to tell a dot or a bar from a shape),
// read off toAbs's absolute commands
function extent(d) {
  const t = d.split(" "), xs = [], ys = [];
  let cmd = "", n = 0, rx = 0, arcs = 0;
  for (const tk of t) {
    if (/[A-Za-z]/.test(tk)) {
      if (!/[MLHVCSQTAZ]/.test(tk)) throw new Error("relative command in a filled shape");
      cmd = tk; n = 0; continue;
    }
    const v = +tk, i = n++;
    if (cmd === "H") xs.push(v);
    else if (cmd === "V") ys.push(v);
    // an arc's end points can sit on one line (a disc drawn as two half circles), so its diameter counts too
    else if (cmd === "A") { if (i % 7 === 0) rx = v; else if (i % 7 === 1) arcs = Math.max(arcs, 2 * Math.min(rx, v)); else if (i % 7 === 5) xs.push(v); else if (i % 7 === 6) ys.push(v); }
    else (i % 2 ? ys : xs).push(v);
  }
  return Math.max(arcs, Math.min(Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys)));
}
const arc = (cx, cy, rx, ry) => `M ${num(cx - rx)} ${num(cy)} A ${num(rx)} ${num(ry)} 0 1 0 ${num(cx + rx)} ${num(cy)} A ${num(rx)} ${num(ry)} 0 1 0 ${num(cx - rx)} ${num(cy)} Z`;
function rect(a) {
  const x = +a.x || 0, y = +a.y || 0, w = +a.width, h = +a.height;
  let rx = a.rx != null ? +a.rx : (a.ry != null ? +a.ry : 0), ry = a.ry != null ? +a.ry : rx;
  rx = Math.min(rx, w / 2); ry = Math.min(ry, h / 2);
  if (!rx) return `M ${num(x)} ${num(y)} L ${num(x + w)} ${num(y)} L ${num(x + w)} ${num(y + h)} L ${num(x)} ${num(y + h)} Z`;
  return `M ${num(x + rx)} ${num(y)} L ${num(x + w - rx)} ${num(y)} A ${num(rx)} ${num(ry)} 0 0 1 ${num(x + w)} ${num(y + ry)} L ${num(x + w)} ${num(y + h - ry)}`
    + ` A ${num(rx)} ${num(ry)} 0 0 1 ${num(x + w - rx)} ${num(y + h)} L ${num(x + rx)} ${num(y + h)} A ${num(rx)} ${num(ry)} 0 0 1 ${num(x)} ${num(y + h - ry)}`
    + ` L ${num(x)} ${num(y + ry)} A ${num(rx)} ${num(ry)} 0 0 1 ${num(x + rx)} ${num(y)} Z`;
}
const pts = (p) => p.trim().split(/[\s,]+/).map(num);
function poly(p, close) {
  const n = pts(p); let s = `M ${n[0]} ${n[1]}`;
  for (let i = 2; i < n.length; i += 2) s += ` L ${n[i]} ${n[i + 1]}`;
  return close ? s + " Z" : s;
}
// A transform attribute as a matrix [a b c d e f]; only quarter turns and mirrors (all Iconoir uses), so arcs stay arcs
function matrix(tf) {
  let m = /^matrix\(([^)]*)\)$/.exec(tf.trim());
  if (m) return m[1].trim().split(/[\s,]+/).map(Number);
  m = /^rotate\(([^)]*)\)$/.exec(tf.trim());
  if (!m) throw new Error("transform " + tf);
  const [deg, cx = 0, cy = 0] = m[1].trim().split(/[\s,]+/).map(Number);
  const r = (deg * Math.PI) / 180, cos = Math.round(Math.cos(r) * 1e9) / 1e9, sin = Math.round(Math.sin(r) * 1e9) / 1e9;
  return [cos, sin, -sin, cos, cx - cos * cx + sin * cy, cy - sin * cx - cos * cy];
}
// Applies a matrix to an absolute M/L/A/Z path (rect's, poly's, arc's output)
function transform(d, [a, b, c, e, f, g]) {
  if (![a, b, c, e].every((v) => v === 0 || Math.abs(v) === 1)) throw new Error("transform not a quarter turn");
  const t = d.split(" "), out = [], p = (x, y) => [num(a * x + c * y + f), num(b * x + e * y + g)];
  for (let k = 0; k < t.length;) {
    const cmd = t[k++];
    if (cmd === "M" || cmd === "L") { out.push(cmd, ...p(+t[k], +t[k + 1])); k += 2; }
    else if (cmd === "A") {
      const [rx, ry, rot, large, sweep, x, y] = t.slice(k, k + 7); k += 7;
      out.push("A", ...(a === 0 ? [ry, rx] : [rx, ry]), rot, large, a * e - b * c < 0 ? String(1 - sweep) : sweep, ...p(+x, +y));
    } else if (cmd === "Z") out.push("Z");
    else throw new Error("transform: command " + cmd);
  }
  return out.join(" ");
}
function toPath(type, a) {
  let d;
  switch (type) {
    case "path": d = absStart(normPath(a.d)); break;
    case "circle": d = arc(+a.cx, +a.cy, +a.r, +a.r); break;
    case "ellipse": d = arc(+a.cx, +a.cy, +a.rx, +a.ry); break;
    case "rect": d = rect(a); break;
    case "line": d = `M ${num(a.x1)} ${num(a.y1)} L ${num(a.x2)} ${num(a.y2)}`; break;
    case "polyline": d = poly(a.points, false); break;
    case "polygon": d = poly(a.points, true); break;
    default: throw new Error("unknown element " + type);
  }
  return a.transform ? transform(d, matrix(a.transform)) : d;
}
const attrs = (raw) => Object.fromEntries([...raw.matchAll(/([\w-]+)="([^"]*)"/g)].map(([, k, v]) => [k, v]));
// An icon's elements as one path: <defs> (clip paths) and unpainted elements (a white backdrop) are left out. An element
// without its own stroke or fill takes the <svg>'s (Lucide and Tabler set stroke="currentColor" there)
function iconPath(svg) {
  const parts = [];
  const root = attrs(/<svg\b([^>]*)>/.exec(svg)[1]);
  const body = svg.replace(/<defs>[\s\S]*?<\/defs>/g, "");
  for (const [, type, raw] of body.matchAll(/<(path|circle|rect|ellipse|line|polyline|polygon)\b([^>]*?)\/?>/g)) {
    const a = attrs(raw);
    const stroked = (a.stroke ?? root.stroke) === "currentColor", filled = (a.fill ?? root.fill) === "currentColor";
    if (!stroked && !filled) continue;
    const d = toPath(type, a);
    if (filled && extent(toAbs(d)) > 3) throw new Error("a filled shape");
    parts.push(d);
  }
  if (!parts.length) throw new Error("nothing drawn");
  return parts.join(" ");
}
module.exports = { iconPath, toPath, toAbs };
if (require.main !== module) return;

const pkg = process.argv[2];
if (!pkg) { console.error("usage: node tools/icons.js <iconoir package dir>"); process.exit(1); }
const dir = path.join(pkg, "icons", "regular");
const version = JSON.parse(fs.readFileSync(path.join(pkg, "package.json"), "utf8")).version;
// {fallback, names: {old: new}}: an old name with nothing like it maps to the fallback and adds no search words
const { fallback, names: renames } = JSON.parse(fs.readFileSync(path.join(__dirname, "icon-renames.json"), "utf8"));
const icons = {}, skipped = [];
for (const f of fs.readdirSync(dir).filter((f) => f.endsWith(".svg")).sort()) {
  const name = f.slice(0, -4);
  let d;
  try { d = iconPath(fs.readFileSync(path.join(dir, f), "utf8")); }
  catch (e) { skipped.push(name + " (" + e.message + ")"); continue; }
  // an old name that meant something else (Lucide's "x", Iconoir's X logo) keeps its old meaning through ICON_RENAMES
  if (renames[name]) skipped.push(name + " (an old name)"); else icons[name] = d;
}
const bad = [["fallback", fallback], ...Object.entries(renames)].filter(([, to]) => !icons[to]);
if (bad.length) { console.error("icon-renames.json: no icon " + bad.map(([k, v]) => k + " → " + v).join(", ")); process.exit(1); }
const words = {};
for (const name of Object.keys(icons)) words[name] = new Set(name.split("-"));
for (const [from, to] of Object.entries(renames)) if (to !== fallback) for (const w of from.split("-")) if (!/^\d+$/.test(w)) words[to].add(w);
const lib = Object.fromEntries(Object.keys(icons).map((n) => [n, [icons[n], [...words[n]].join(" ")]]));
const out = path.join(__dirname, "..", "settings", "icons.js");
fs.writeFileSync(out, `/* Pill icons: Iconoir ${version} (MIT, see icons-LICENSE.txt), built by tools/icons.js. name: [path in a 24 x 24 box, drawn with a 1.5 px round stroke, search words]; ICON_RENAMES: an old (Lucide) name → its icon here. src/icons.rs reads the same file. */\nwindow.ICONS = ${JSON.stringify(lib)};\nwindow.ICON_RENAMES = ${JSON.stringify(renames)};\n`);
fs.copyFileSync(path.join(pkg, "LICENSE"), path.join(__dirname, "..", "settings", "icons-LICENSE.txt"));
console.log(Object.keys(lib).length + " icons, " + Object.keys(renames).length + " renames → " + out + " (" + Math.round(fs.statSync(out).size / 1024) + " KB)");
if (skipped.length) console.log("skipped " + skipped.length + ": " + skipped.join(", "));
