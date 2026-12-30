// The Clipboard panel: the recent copies Rust keeps (core/clipboard), searched and pasted by
// keyboard or click. Page -> Rust: window.ipc.postMessage (ready, paste:<id>, pin:<id>:1|0, delete:<id>, clear, close,
// move:start|<dx>:<dy>|end, height:<px>); Rust -> page: window.clipHost({op: show|items|thumb|hide}). Copies come by id
// only (a text's first 400 characters, a longer one's first 4,000 folded for the search, file names, data: PNG thumbnails),
// never a path; item text goes in through textContent only.
"use strict";

// Iconoir paths (icons.js isn't served here)
const ICON = {
  search: "M 17 17 L 21 21 M 3 11 C 3 15.418 6.582 19 11 19 C 13.213 19 15.216 18.102 16.664 16.649 C 18.108 15.202 19 13.205 19 11 C 19 6.582 15.418 3 11 3 C 6.582 3 3 6.582 3 11 Z",
  xmark: "M 6.758 17.243 L 12.001 12 M 17.244 6.757 L 12.001 12 M 12.001 12 L 6.758 6.757 M 12.001 12 L 17.244 17.243",
  pin: "M 9.5 14.5 L 3 21 M 5 9.485 L 14.193 18.678 L 15.889 16.981 L 15.497 13.194 L 21.006 8.521 L 15.157 2.671 L 10.483 8.18 L 6.697 7.788 L 5 9.485 Z",
  trash: "M 20 9 L 18.005 20.346 C 17.837 21.303 17.006 22 16.035 22 H 7.965 C 6.994 22 6.163 21.303 5.995 20.346 L 4 9 M 21 6 L 15.375 6 M 3 6 L 8.625 6 M 8.625 6 V 4 C 8.625 2.895 9.52 2 10.625 2 H 13.375 C 14.48 2 15.375 2.895 15.375 4 V 6 M 8.625 6 L 15.375 6",
  text: "M 19 7 V 5 L 5 5 V 7 M 12 5 L 12 19 M 12 19 H 10 M 12 19 H 14",
  code: "M 13.5 6 L 10 18.5 M 6.5 8.5 L 3 12 L 6.5 15.5 M 17.5 8.5 L 21 12 L 17.5 15.5",
  link: "M 14 11.998 C 14 9.506 11.683 7 8.857 7 C 8.522 7 7.419 7 7.143 7 C 4.303 7 2 9.238 2 11.998 C 2 14.376 3.71 16.366 6 16.871 C 6.368 16.953 6.75 16.995 7.143 16.995 M 10 11.998 C 10 14.489 12.317 16.995 15.143 16.995 C 15.478 16.995 16.581 16.995 16.857 16.995 C 19.698 16.995 22 14.758 22 11.998 C 22 9.619 20.29 7.629 18 7.124 C 17.632 7.043 17.25 7 16.857 7",
  image: "M 21 3.6 V 20.4 C 21 20.731 20.731 21 20.4 21 H 3.6 C 3.269 21 3 20.731 3 20.4 V 3.6 C 3 3.269 3.269 3 3.6 3 H 20.4 C 20.731 3 21 3.269 21 3.6 Z M 3 16 L 10 13 L 21 18 M 16 10 C 14.895 10 14 9.105 14 8 C 14 6.895 14.895 6 16 6 C 17.105 6 18 6.895 18 8 C 18 9.105 17.105 10 16 10 Z",
  files: "M 7 18 H 10.5 H 14 M 7 14 H 7.5 H 8 M 7 10 H 8.5 H 10 M 7 2 L 16.5 2 L 21 6.5 V 19 M 3 20.5 V 6.5 C 3 5.672 3.672 5 4.5 5 H 14.252 C 14.411 5 14.563 5.063 14.676 5.176 L 17.824 8.324 C 17.937 8.437 18 8.589 18 8.749 V 20.5 C 18 21.328 17.328 22 16.5 22 H 4.5 C 3.672 22 3 21.328 3 20.5 Z M 14 5 V 8.4 C 14 8.731 14.269 9 14.6 9 H 18",
};
const ico = (n, s) => `<svg class="ic" width="${s}" height="${s}" viewBox="0 0 24 24" aria-hidden="true"><path d="${ICON[n]}"/></svg>`;

const post = (m) => { if (window.ipc) window.ipc.postMessage(m); };
const root = document.documentElement;
const q = document.getElementById("q"), rows = document.getElementById("rows"), clearBtn = document.getElementById("clear");
document.getElementById("sglyph").innerHTML = ico("search", 15);
document.getElementById("x").innerHTML = ico("xmark", 16);
clearBtn.innerHTML = ico("trash", 14);
clearBtn.append("Clear all");

let items = [], shown = [], selId = null, composing = false, lastHeight = null;   // lastHeight: null until a show, and after a hide
const thumbs = new Map();   // id → data: PNG; kept across items ops, since a thumb may come before its row

// What a text copy looks like: one web address (a link), code (a line ending in ; { or }, an arrow, a tag or a keyword
// line with brackets), else text
const URL_RE = /^https?:\/\/\S+$/i;
const CODE_RE = /[;{}]\s*$|=>|^\s*<\/?[a-z][\w-]*[\s>/]|^\s*(const|let|var|function|def|class|import|return|public|private|#include|SELECT)\b.*[(){}=;:]/im;
const kindOf = (it) => it.kind !== "text" ? it.kind : URL_RE.test(it.text.trim()) ? "link" : CODE_RE.test(it.text) ? "code" : "text";
// Case- and accent-folded (é → e, ё → е), so a search matches either way
const fold = (s) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
const filesText = (it) => it.names.join(", ") + (it.more > 0 ? " +" + it.more : "");
const dims = (it) => (it.w > 0 && it.h > 0 ? it.w + " × " + it.h : "");

function norm(list) {
  return (Array.isArray(list) ? list : []).filter((it) => it && /^\d+$/.test(String(it.id)) && ["text", "image", "files"].includes(it.kind)).map((it) => {
    const c = {
      id: String(it.id), kind: it.kind, pinned: it.pinned === true, text: typeof it.text === "string" ? it.text : "",
      w: +it.w || 0, h: +it.h || 0, names: Array.isArray(it.names) ? it.names.map(String) : [], more: +it.more || 0,
    };
    // What a search reads: the text's first 4,000 characters (find, sent only past the 400-char preview), else the preview; or the names
    c.hay = fold(c.kind === "files" ? c.names.join(" ") : typeof it.find === "string" && it.find ? it.find : c.text);
    return c;
  });
}

// Every word of the search in the copy's text or file names; pictures only while the search is empty
function visible() {
  const words = fold(q.value).split(/\s+/).filter(Boolean);
  const list = words.length ? items.filter((it) => it.kind !== "image" && words.every((w) => it.hay.includes(w))) : items.slice();
  return [...list.filter((it) => it.pinned), ...list.filter((it) => !it.pinned)];
}

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text) e.textContent = text;
  return e;
}
function iconBtn(cls, label, icon) {
  const b = el("button", "icon-btn sm " + cls);
  b.type = "button";
  b.tabIndex = -1;
  b.setAttribute("aria-label", label);
  b.innerHTML = ico(icon, 16);
  return b;
}
function tile(it, kind) {
  const t = el("span", "tile " + kind);
  const url = thumbs.get(it.id);
  if (url && (kind === "image" || kind === "files")) {
    const img = document.createElement("img");
    img.alt = "";
    img.width = img.height = 40;
    img.src = url;
    t.classList.add("pic");
    t.appendChild(img);
  } else t.innerHTML = ico({ text: "text", code: "code", link: "link", image: "image", files: "files" }[kind], 16);
  return t;
}
function rowEl(it) {
  const kind = kindOf(it), r = el("div", "it");
  r.id = "c" + it.id;
  r.dataset.id = it.id;
  r.setAttribute("role", "option");
  const label = it.kind === "image" ? "Picture " + dims(it) : it.kind === "files" ? filesText(it) : it.text.trim().slice(0, 160);
  r.setAttribute("aria-label", (it.pinned ? "Pinned, " : "") + label);
  let body;
  if (it.kind === "image") body = el("span", "mt", dims(it));
  else if (it.kind === "files") body = el("span", "tx", filesText(it));
  else body = el("span", "tx" + (kind === "code" ? " mono" : kind === "link" ? " one" : ""), it.text);
  const end = el("span", "end");
  if (it.pinned) { const m = el("span", "pmark"); m.innerHTML = ico("pin", 14); end.appendChild(m); }
  const acts = el("span", "acts"), pin = iconBtn("pin", "Pin", "pin");
  pin.setAttribute("aria-pressed", it.pinned ? "true" : "false");
  acts.append(pin, iconBtn("del", "Delete", "trash"));
  end.appendChild(acts);
  r.append(tile(it, kind), body, end);
  return r;
}

// The list as items and the search say; the selection stays on its copy, else at its place
function render(keep = true) {
  const was = shown.findIndex((it) => it.id === selId);
  shown = visible();
  rows.textContent = "";
  for (let i = 0; i < shown.length; i++) {
    if (i > 0 && shown[i - 1].pinned && !shown[i].pinned) rows.appendChild(el("div", "hl")).setAttribute("aria-hidden", "true");
    rows.appendChild(rowEl(shown[i]));
  }
  if (!shown.length) rows.appendChild(el("div", "none", items.length ? "No match" : "Nothing copied yet"));
  clearBtn.disabled = !items.some((it) => !it.pinned);
  if (!keep || !shown.some((it) => it.id === selId)) selId = shown.length ? shown[Math.min(Math.max(keep ? was : 0, 0), shown.length - 1)].id : null;
  select(selId);
  measure();
}
function select(id) {
  selId = id;
  for (const r of rows.querySelectorAll(".it")) {
    const on = r.dataset.id === id;
    r.classList.toggle("sel", on);
    r.setAttribute("aria-selected", on ? "true" : "false");
    for (const b of r.querySelectorAll("button")) b.tabIndex = on ? 0 : -1;   // Tab reaches the selected row's Pin and Delete
  }
  const r = id && document.getElementById("c" + id);
  if (r) { q.setAttribute("aria-activedescendant", r.id); r.scrollIntoView({ block: "nearest" }); } else q.removeAttribute("aria-activedescendant");
}
function move(by) {
  if (!shown.length) return;
  const i = shown.findIndex((it) => it.id === selId);
  select(shown[Math.min(shown.length - 1, Math.max(0, i + by))].id);
}

// The page's wanted height (the bar, the rows, Clear all); Rust grows the panel to it, capped by the work area
function measure() {
  if (lastHeight === null) return;
  const last = rows.lastElementChild;
  const list = last ? last.offsetTop + last.offsetHeight + parseFloat(getComputedStyle(rows).paddingBottom) : 0;
  const h = Math.ceil(document.querySelector(".top").offsetHeight + list + document.querySelector(".foot").offsetHeight);
  if (h !== lastHeight) { lastHeight = h; post("height:" + h); }
}

q.addEventListener("input", () => render(false));
rows.addEventListener("click", (e) => {
  const r = e.target.closest(".it");
  if (!r) return;
  const id = r.dataset.id, it = items.find((x) => x.id === id);
  if (e.target.closest(".pin")) post("pin:" + id + ":" + (it && it.pinned ? 0 : 1));
  else if (e.target.closest(".del")) post("delete:" + id);
  else post("paste:" + id);
});
// The row buttons never take the focus from the search on a click
rows.addEventListener("mousedown", (e) => { if (e.target.closest("button")) e.preventDefault(); });
clearBtn.addEventListener("click", () => post("clear"));
document.getElementById("x").addEventListener("click", () => post("close"));

// Keys: ↑/↓ move, Enter pastes, Esc closes, Delete deletes the selected copy (in the search only with nothing after the
// caret; once per press); typing anywhere goes to the search, but Space on a button presses it. Never during an IME
// composition
document.addEventListener("compositionstart", () => { composing = true; });
document.addEventListener("compositionend", () => { composing = false; });
// Till a key reaches the page after its show ("keys"), the app's keyboard hook takes an Esc and closes the panel: having
// the focus (document.hasFocus) came before the keys did
let keyed = false;
document.addEventListener("keydown", (e) => {
  if (!keyed) { keyed = true; post("keys"); }
  if (e.isComposing || composing || e.keyCode === 229) return;
  const inQ = document.activeElement === q;
  if (e.key === "Escape") { e.preventDefault(); post("close"); }
  else if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); move(e.key === "ArrowDown" ? 1 : -1); }
  else if (e.key === "Enter" && (inQ || document.activeElement === document.body)) { e.preventDefault(); if (selId) post("paste:" + selId); }
  else if (e.key === "Delete" && !e.repeat && selId && (!inQ || (q.selectionStart === q.value.length && q.selectionEnd === q.value.length))) { e.preventDefault(); post("delete:" + selId); }
  else if (!inQ && e.key.length === 1 && !(e.key === " " && document.activeElement instanceof HTMLButtonElement) && !e.ctrlKey && !e.altKey && !e.metaKey) q.focus();
});

// Move (the top band): Rust moves the panel by the screen distance since the press (CSS px), one post per frame
const drag = document.getElementById("drag");
drag.addEventListener("pointerdown", (e) => {
  if (e.button !== 0) return;
  e.preventDefault();   // the search keeps the focus
  drag.setPointerCapture(e.pointerId);
  const x0 = e.screenX, y0 = e.screenY;
  let frame = 0, last = null;
  const send = () => post("move:" + Math.round(last.screenX - x0) + ":" + Math.round(last.screenY - y0));
  post("move:start");
  const mv = (ev) => { last = ev; frame = frame || requestAnimationFrame(() => { frame = 0; send(); }); };
  const up = () => {
    drag.removeEventListener("pointermove", mv);
    drag.removeEventListener("lostpointercapture", up);
    cancelAnimationFrame(frame);
    if (last) send();
    post("move:end");
  };
  drag.addEventListener("pointermove", mv);
  drag.addEventListener("lostpointercapture", up);
});
window.addEventListener("resize", measure);
document.fonts.ready.then(measure);

window.clipHost = (op) => {
  if (!op) return;
  if (op.op === "show") {
    if ("calm" in op) root.classList.toggle("calm", op.calm === true);
    items = norm(op.items);
    for (const id of thumbs.keys()) if (!items.some((it) => it.id === id)) thumbs.delete(id);
    // Keys typed while a cold page loaded; else what was typed since the focus (hide empties the search)
    if (typeof op.typed === "string" && op.typed) q.value = op.typed;
    selId = null;
    lastHeight = 0;
    render(false);
    rows.scrollTop = 0;
    if (op.focus !== false) { q.focus({ preventScroll: true }); q.setSelectionRange(q.value.length, q.value.length); }
    keyed = false;
    // In: from .96 and transparent (the class holds it there for one frame)
    root.classList.remove("out");
    root.classList.add("pre");
    void document.body.offsetWidth;
    root.classList.remove("pre");
  } else if (op.op === "items") {
    items = norm(op.items);
    for (const id of thumbs.keys()) if (!items.some((it) => it.id === id)) thumbs.delete(id);
    render(true);
  } else if (op.op === "thumb") {
    const id = String(op.id);
    if (!/^data:image\/png;base64,[A-Za-z0-9+/=]+$/.test(op.url || "")) return;
    thumbs.set(id, op.url);
    const r = document.getElementById("c" + id), it = items.find((x) => x.id === id);
    if (r && it) r.replaceChild(tile(it, kindOf(it)), r.querySelector(".tile"));
  } else if (op.op === "hide") {
    root.classList.add("out");
    // No copy lingers in a hidden page
    items = [];
    shown = [];
    selId = null;
    thumbs.clear();
    rows.textContent = "";
    q.value = "";
    q.removeAttribute("aria-activedescendant");
    lastHeight = null;
  }
};

window.__clip = { visible: () => shown.map((it) => it.id), kindOf, fold };   // for tests
q.focus({ preventScroll: true });
post("ready");
