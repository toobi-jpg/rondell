// The Notes page: the sticky note and the notes panel over the native glass. Rust owns the notes (notes.json); this page
// edits one note and posts it back. Page -> Rust: window.ipc.postMessage (ready, height:, save:, select:, new, panel,
// close, paste:, open:, reveal:, pin:, move:, resize:, voice*) and chrome.webview.postMessageWithAdditionalObjects (drop:);
// Rust -> page: window.notesHost({op: show|note|list|hide|quote|add|mode|pin|calm|attach|files|thumb|voice*}). Never log a note's text (N71); never a path either way.
"use strict";

// Iconoir paths (icons.js isn't served here)
const ICON = {
  list: "M 8 6 L 20 6 M 4 6.01 L 4.01 5.999 M 4 12.01 L 4.01 11.999 M 4 18.01 L 4.01 17.999 M 8 12 L 20 12 M 8 18 L 20 18",
  plus: "M 6 12 H 12 M 18 12 H 12 M 12 12 V 6 M 12 12 V 18",
  pin: "M 9.5 14.5 L 3 21 M 5 9.485 L 14.193 18.678 L 15.889 16.981 L 15.497 13.194 L 21.006 8.521 L 15.157 2.671 L 10.483 8.18 L 6.697 7.788 L 5 9.485 Z",
  pinSlash: "M 9.5 14.5 L 3 21 M 7.676 7.89 L 6.697 7.788 L 5 9.485 L 14.193 18.678 L 15.889 16.981 L 15.788 16 M 11.485 7 L 15.157 2.671 L 21.006 8.521 L 16.699 12.175 M 3 3 L 21 21",
  xmark: "M 6.758 17.243 L 12.001 12 M 17.244 6.757 L 12.001 12 M 12.001 12 L 6.758 6.757 M 12.001 12 L 17.244 17.243",
  folder: "M 2 11 V 4.6 C 2 4.269 2.269 4 2.6 4 H 8.778 C 8.921 4 9.06 4.051 9.169 4.144 L 12.332 6.856 C 12.44 6.949 12.579 7 12.722 7 H 21.4 C 21.731 7 22 7.269 22 7.6 V 11 M 2 11 V 19.4 C 2 19.731 2.269 20 2.6 20 H 21.4 C 21.731 20 22 19.731 22 19.4 V 11 M 2 11 H 22",
  page: "M 4 21.4 V 2.6 C 4 2.269 4.269 2 4.6 2 H 16.252 C 16.411 2 16.563 2.063 16.676 2.176 L 19.824 5.324 C 19.937 5.437 20 5.589 20 5.749 V 21.4 C 20 21.731 19.731 22 19.4 22 H 4.6 C 4.269 22 4 21.731 4 21.4 Z M 8 10 L 16 10 M 8 18 L 16 18 M 8 14 L 12 14 M 16 2 V 5.4 C 16 5.731 16.269 6 16.6 6 H 20",
  emptyPage: "M 4 21.4 V 2.6 C 4 2.269 4.269 2 4.6 2 H 16.252 C 16.411 2 16.563 2.063 16.676 2.176 L 19.824 5.324 C 19.937 5.437 20 5.589 20 5.749 V 21.4 C 20 21.731 19.731 22 19.4 22 H 4.6 C 4.269 22 4 21.731 4 21.4 Z M 16 2 V 5.4 C 16 5.731 16.269 6 16.6 6 H 20",
  notFound: "M 12 8 L 12 12 M 12 16.01 L 12.01 15.999 M 9 3 H 4 V 6 M 4 11 V 13 M 20 11 V 13 M 15 3 H 20 V 6 M 9 21 H 4 V 18 M 15 21 H 20 V 18",
  drive: "M 10 17.01 L 10.01 16.999 M 6 17.01 L 6.01 16.999 M 2 13 V 20.4 C 2 20.731 2.269 21 2.6 21 H 21.4 C 21.731 21 22 20.731 22 20.4 V 13 M 2 13 H 22 M 2 13 L 4.872 3.428 C 4.948 3.174 5.181 3 5.446 3 H 18.554 C 18.819 3 19.052 3.174 19.128 3.428 L 22 13",
  image: "M 21 3.6 V 20.4 C 21 20.731 20.731 21 20.4 21 H 3.6 C 3.269 21 3 20.731 3 20.4 V 3.6 C 3 3.269 3.269 3 3.6 3 H 20.4 C 20.731 3 21 3.269 21 3.6 Z M 3 16 L 10 13 L 21 18 M 16 10 C 14.895 10 14 9.105 14 8 C 14 6.895 14.895 6 16 6 C 17.105 6 18 6.895 18 8 C 18 9.105 17.105 10 16 10 Z",
  mic: "M 12 2 L 12 2 A 3 3 0 0 1 15 5 L 15 11 A 3 3 0 0 1 12 14 L 12 14 A 3 3 0 0 1 9 11 L 9 5 A 3 3 0 0 1 12 2 Z M 5 10 V 11 C 5 14.866 8.134 18 12 18 V 18 V 18 C 15.866 18 19 14.866 19 11 V 10 M 12 18 V 22 M 12 22 H 9 M 12 22 H 15",
  "no-memory": "M 21 14 L 21 18 M 21 22.01 L 21.01 21.999 M 10 2 L 10 2 A 3 3 0 0 1 13 5 L 13 11 A 3 3 0 0 1 10 14 L 10 14 A 3 3 0 0 1 7 11 L 7 5 A 3 3 0 0 1 10 2 Z M 3 10 V 11 C 3 14.866 6.134 18 10 18 V 18 V 18 C 13.866 18 17 14.866 17 11 V 10 M 10 18 V 22 M 10 22 H 7 M 10 22 H 13",
  "mic-blocked": "M 3 3 L 21 21 M 9 9 V 9 C 9 11.761 11.239 14 14 14 V 14 M 15 10.5 V 5 C 15 3.343 13.657 2 12 2 V 2 C 10.343 2 9 3.343 9 5 V 5.5 M 5 10 V 11 C 5 14.866 8.134 18 12 18 V 18 V 18 C 15.866 18 19 14.866 19 11 V 10 M 12 18 V 22 M 12 22 H 9 M 12 22 H 15",
  video: "M 21 3.6 V 20.4 C 21 20.731 20.731 21 20.4 21 H 3.6 C 3.269 21 3 20.731 3 20.4 V 3.6 C 3 3.269 3.269 3 3.6 3 H 20.4 C 20.731 3 21 3.269 21 3.6 Z M 9.898 8.513 C 9.498 8.284 9 8.573 9 9.034 V 14.966 C 9 15.427 9.498 15.716 9.898 15.487 L 15.088 12.521 C 15.491 12.291 15.491 11.709 15.088 11.479 L 9.898 8.513 Z",
};
const ico = (n, s) => `<svg class="ic" width="${s}" height="${s}" viewBox="0 0 24 24" aria-hidden="true"><path d="${ICON[n]}"/></svg>`;

const post = (m) => { if (window.ipc) window.ipc.postMessage(m); };
const root = document.documentElement;
const cssVar = (n) => getComputedStyle(root).getPropertyValue(n).trim();
// Reduced motion: Settings → System → Reduce motion alone (html.calm, from the show and calm ops)
const still = () => root.classList.contains("calm");
const list = document.getElementById("list");
let ed = document.getElementById("ed");
let noteId = null, mode = "note", saveTimer = 0, dirty = false, composing = false, lastHeight = null, atBottom = true;   // lastHeight: null until the first show

document.getElementById("all").innerHTML = ico("list", 16);
document.getElementById("x").innerHTML = ico("xmark", 16);

// --- The editor's text as blocks: consecutive lines make one text block (joined by \n), a quote is its own ---
const INLINE = /^(SPAN|B|I|U|S|EM|STRONG|FONT|A|SUB|SUP|SMALL|MARK|CODE)$/;
function readLines(node, out, isLine) {
  let cur = null, pushed = false;
  const flush = () => { if (cur !== null) { out.push(cur); pushed = true; cur = null; } };
  const inline = (n) => {
    for (const c of n.childNodes) {
      if (c.nodeType === 3) cur = (cur ?? "") + c.data;
      else if (c.nodeType === 1 && c.classList.contains("vpart")) continue;   // words still being heard are never saved
      else if (c.nodeName === "BR") { out.push(cur ?? ""); pushed = true; cur = null; }
      else if (c.nodeType === 1 && INLINE.test(c.nodeName)) inline(c);
      else if (c.nodeType === 1) { flush(); block(c); pushed = true; }
    }
  };
  const block = (b) => {
    if (b.classList.contains("att")) out.push({ t: "file", id: b.dataset.id || "" });
    else if (b.nodeName === "BLOCKQUOTE") {
      const q = b.querySelector(".qt"), s = b.querySelector(".src");
      out.push({ t: "quote", text: (q ? q.textContent : b.textContent), src: s ? s.textContent : "" });
    } else readLines(b, out, true);
  };
  inline(node);
  flush();
  if (isLine && !pushed) out.push("");
}
function serialize(el = ed) {
  const items = [];
  readLines(el, items, false);
  const blocks = [];
  for (const it of items) {
    if (typeof it !== "string") { blocks.push(it); continue; }
    const line = it.replace(/ /g, " ");
    const last = blocks[blocks.length - 1];
    if (last && last.t === "text") last.text += "\n" + line;
    else blocks.push({ t: "text", text: line });
  }
  return blocks;
}

// --- Blocks to the editor (DOM only: note text never goes through innerHTML) ---
function lineEl(text) {
  const d = document.createElement("div");
  if (text) d.textContent = text; else d.appendChild(document.createElement("br"));
  return d;
}
function quoteEl(q) {
  const b = document.createElement("blockquote");
  b.contentEditable = "false";
  const t = document.createElement("div");
  t.className = "qt";
  t.textContent = q.text || "";
  b.appendChild(t);
  if (q.src) {
    const s = document.createElement("span");
    s.className = "src";
    s.textContent = q.src;
    b.appendChild(s);
  }
  return b;
}
// --- Files: one non-editable row per file or folder. Rust sends views {id, name, kind, state, meta, copy}, never a path;
// a click or Enter posts open:<id>, a shortcut's Show in folder reveal:<id> ---
let views = new Map();
const GLYPH = { image: "image", video: "video", pdf: "page", folder: "folder" };
const BROKEN = { missing: ["Not found", "notFound"], offline: ["Drive not connected", "drive"] };
const PLAY = '<span class="play"><svg width="9" height="9" viewBox="0 0 24 24" aria-hidden="true"><path d="M7 4.5v15l12.5-7.5z"/></svg></span>';
const viewOf = (id) => views.get(id) || { id, name: "", kind: "file", state: "ok", meta: "", copy: true };
function span(cls, text) {
  const s = document.createElement("span");
  s.className = cls;
  if (text) s.textContent = text;
  return s;
}
// CSS's ellipsis sits after the last whole glyph that fits, leaving the rest of the head's box as a gap before the tail
// (and keeps a space before it under white-space: pre), so the head is cut here: the longest prefix, trailing spaces
// dropped, plus "…" that fits its box exactly. Widths are fractional (a Range), as the line box's are.
const fits = (hd) => { const r = document.createRange(); r.selectNodeContents(hd); return r.getBoundingClientRect().width <= hd.getBoundingClientRect().width + 0.01; };
function elide(nm) {
  const hd = nm.firstChild, full = hd.dataset.full;
  if (hd.textContent !== full) hd.textContent = full;
  if (!nm.isConnected || fits(hd)) return;
  const cs = Array.from(full), head = (k) => cs.slice(0, k).join("").trimEnd() + "…";
  let lo = 0, hi = cs.length - 1;
  while (lo < hi) {
    const k = (lo + hi + 1) >> 1;
    hd.textContent = head(k);
    if (fits(hd)) lo = k; else hi = k - 1;
  }
  hd.textContent = head(lo);
}
const sized = new ResizeObserver((es) => { for (const e of es) elide(e.target); });
// Rows inserted as HTML (attach, paste, Undo) are watched once they are in
const watch = () => ed.querySelectorAll(".att .nm").forEach((nm) => sized.observe(nm));
// A font arriving later (Cyrillic, a CJK fallback) changes the widths but not the boxes
document.fonts.addEventListener("loadingdone", () => { document.querySelectorAll(".att .nm").forEach(elide); measure(); });
function thumb(th, img, video) {
  th.textContent = "";
  th.appendChild(img);
  if (video) th.insertAdjacentHTML("beforeend", PLAY);
}
// (Re)fills a row in place; a thumbnail it already has stays unless the file is broken
function fill(row, v) {
  const broken = BROKEN[v.state], name = String(v.name || ""), meta = broken ? broken[0] : String(v.meta || "");
  const img = row.querySelector(".th img"), old = row.querySelector(".nm");
  if (old) sized.unobserve(old);
  row.textContent = "";
  row.className = "att" + (broken ? " off" : "") + (v.kind === "image" ? " img" : "") + (v.kind === "video" ? " vid" : "");
  const op = document.createElement("button");
  op.type = "button";
  op.className = "op";
  op.title = name;
  op.setAttribute("aria-label", meta ? name + ", " + meta : name);
  const th = span("th");
  if (img && !broken) thumb(th, img, v.kind === "video");
  else th.innerHTML = ico(broken ? broken[1] : GLYPH[v.kind] || "emptyPage", 16);
  // The name keeps its end: the head ellipses (elide), the stem's last word when it has 8 characters at most, else its
  // last 4, and the extension stay (_v2.xlsx, озера.mp4). An extension has a letter ("14.05" in a copy's name isn't one)
  const dot = v.kind === "folder" ? -1 : name.lastIndexOf("."), ext = dot > 0 && /^\.(?=.*\p{L})[\p{L}\p{N}]{1,8}$/u.test(name.slice(dot)) ? name.slice(dot) : "";
  const stem = Array.from(ext ? name.slice(0, dot) : name), cut = stem.findLastIndex((c) => /[\s_\-.]/.test(c)), word = stem.length - cut - 1;
  const keep = !ext || stem.length <= 8 ? 0 : cut > 0 && word >= 1 && word <= 8 ? word : 4;
  const nm = span("nm"), hd = span("hd", stem.slice(0, stem.length - keep).join(""));
  hd.dataset.full = hd.textContent;
  nm.append(hd, span("tl", stem.slice(stem.length - keep).join("") + ext));
  sized.observe(nm);
  const tx = span("tx");
  tx.append(nm, span("mt", meta));
  row.append(op, th, tx);
  // The slot is always laid out, so nothing moves when Show in folder appears (N66); copies have none
  if (!v.copy && !broken) {
    const rv = document.createElement("button");
    rv.type = "button";
    rv.className = "rv";
    rv.setAttribute("aria-label", "Show in folder");
    rv.innerHTML = ico("folder", 16);
    row.appendChild(rv);
  } else row.appendChild(span("slot"));
}
function fileEl(v) {
  const d = document.createElement("div");
  d.contentEditable = "false";
  d.dataset.id = v.id;
  fill(d, v);
  return d;
}
const rowsOf = (id) => ed.querySelectorAll('.att[data-id="' + CSS.escape(String(id)) + '"]');

function render(blocks) {
  // A fresh editor per note, so Undo never reaches into the note shown before
  const fresh = ed.cloneNode(false);
  hover(null);
  for (const b of blocks || []) {
    if (b.t === "quote") fresh.appendChild(quoteEl(b));
    else if (b.t === "file") fresh.appendChild(fileEl(viewOf(b.id)));
    else for (const line of String(b.text ?? "").split("\n")) fresh.appendChild(lineEl(line));
  }
  // Always a line to write on at the end (after a quote or a file too)
  if (!fresh.lastElementChild || fresh.lastElementChild.contentEditable === "false") fresh.appendChild(lineEl(""));
  ed.replaceWith(fresh);
  ed = fresh;
  wire(ed);
}

function caretToEnd() {
  ed.focus({ preventScroll: true });
  const last = ed.lastElementChild;
  const r = document.createRange();
  r.selectNodeContents(last);
  r.collapse(false);
  const sel = getSelection();
  sel.removeAllRanges();
  sel.addRange(r);
  ed.scrollTop = ed.scrollHeight;
}

// The selection dropped in: a quote at the end and an empty line under it with the caret, as one Undo step. It slides up
// 8 px and fades in over 200 ms (a fade only under reduced motion)
function insertQuote(q, live) {
  // Trailing empty lines go (the note was just rendered, so this isn't an edit), except the one after a quote: Chrome's
  // insertHTML puts a block flat after a text line's end or into an empty editor, but can't place it after a quote
  const drop = (el) => el && el.nodeName === "DIV" && !el.textContent && !(el.previousElementSibling && el.previousElementSibling.contentEditable === "false");
  // Into the open note (live) the edit stays the user's: nothing is removed outside the Undo step
  if (!live) while (drop(ed.lastElementChild)) ed.lastElementChild.remove();
  ed.focus({ preventScroll: true });
  const r = document.createRange(), last = ed.lastElementChild;
  if (last && last.nodeName === "DIV") { r.selectNodeContents(last); r.collapse(false); } else r.setStart(ed, ed.childNodes.length);
  getSelection().removeAllRanges();
  getSelection().addRange(r);
  document.execCommand("insertHTML", false, quoteEl(q).outerHTML + "<div><br></div>");
  // The caret on the empty line after the quote
  const qs = ed.querySelectorAll("blockquote"), bq = qs[qs.length - 1], after = bq && bq.nextElementSibling;
  if (after) {
    const c = document.createRange();
    c.setStart(after, 0);
    getSelection().removeAllRanges();
    getSelection().addRange(c);
  }
  if (bq) bq.animate(still() ? [{ opacity: 0 }, { opacity: 1 }] : [{ opacity: 0, transform: "translateY(8px)" }, { opacity: 1, transform: "none" }],
    { duration: 200, easing: cssVar("--ease-out") || "ease-out" });
  ed.scrollTop = ed.scrollHeight;
}

// --- Saving: 400 ms after the last edit, at once on hide / select / new / panel ---
function saveNow() {
  clearTimeout(saveTimer);
  if (!dirty || noteId === null) return;
  dirty = false;
  post("save:" + JSON.stringify({ id: noteId, blocks: serialize() }));
}
function edited() {
  dirty = true;
  clearTimeout(saveTimer);
  saveTimer = setTimeout(saveNow, 400);
  measure();
}

// The sticky note's wanted height (Rust clamps it to 64..276 and grows the glass); the fade once scrolled
function measure() {
  // Content that grows (rows, a late font, the glass growing) keeps a reader at the bottom there, the caret line in view
  if (atBottom) ed.scrollTop = ed.scrollHeight;
  if (mode === "note" && lastHeight !== null) {
    const h = Math.ceil(ed.scrollHeight);
    if (h !== lastHeight) { lastHeight = h; post("height:" + h); }
  }
  scrolled();
}
function scrolled() {
  ed.classList.toggle("scrolled", ed.scrollTop > 0);
  atBottom = ed.scrollTop + ed.clientHeight >= ed.scrollHeight - 2;
}

function wire(el) {
  el.addEventListener("input", edited);
  el.addEventListener("input", watch);
  el.addEventListener("scroll", scrolled, { passive: true });
  // Plain text only: no formatting shortcuts, pasted HTML or drops
  el.addEventListener("beforeinput", (e) => {
    if (/^format|^insertFromDrop$/.test(e.inputType)) e.preventDefault();
    else if (voice.writing || !voice.state) return;
    // Typing stops listening; an edit over the words still being heard cancels (what comes after them is dropped)
    else if (!getSelection().isCollapsed && part() && getSelection().getRangeAt(0).intersectsNode(part())) voiceCancel();
    else if (voice.state === "on") voiceStop();
  });
  el.addEventListener("paste", (e) => {
    e.preventDefault();
    const cd = e.clipboardData;
    // Copied in a note: its blocks, rows included. Any web page can put this format on the clipboard, so only what this
    // page put there last counts; anything else is pasted as if it weren't there
    const own = cd && cd.getData(NOTE_TYPE);
    if (own && own === lastClip) { pasteBlocks(own); return; }
    // No text: Rust reads the clipboard (files as shortcuts, pixels as a copy) and answers with attach
    if (cd && !cd.types.includes("text/plain")) { if (noteId !== null) post("paste:" + want(caretRange())); return; }
    const text = cd ? cd.getData("text/plain") : "";
    if (text) document.execCommand("insertText", false, text.replace(/\r\n?/g, "\n"));
  });
  // File rows: the caret stays put on a click; a click or Enter opens, Show in folder reveals
  el.addEventListener("mousedown", (e) => { if (e.target.closest(".att button")) e.preventDefault(); });
  el.addEventListener("click", (e) => {
    const row = e.target.closest(".att");
    if (row) post((e.target.closest(".rv") ? "reveal:" : "open:") + row.dataset.id);
  });
  // Backspace / Delete on a focused row, or next to one, removes it like a character (one Undo step brings it back)
  el.addEventListener("keydown", (e) => {
    if (e.key !== "Backspace" && e.key !== "Delete") return;
    const row = e.target.closest(".att") || besideRow(e.key === "Backspace");
    if (!row) return;
    e.preventDefault();
    removeRow(row);
  });
  el.addEventListener("copy", clip);
  el.addEventListener("cut", clip);
  el.addEventListener("mouseover", (e) => hover(e.target.closest(".att")));
  el.addEventListener("mouseleave", () => hover(null));
}

// --- Files in: a drop (WebView2 hands Rust the dropped files' paths) or a paste without text; the page remembers where,
// per token, and Rust answers attach. Anything else dropped stays blocked ---
// Keys are strings: Rust may answer with the token as a string or a number
let token = 0;
const pending = new Map();
function want(range) {
  pending.set(String(++token), { range, note: noteId });
  return token;
}
// The caret when it's in the editor, else its end
function caretRange() {
  const s = getSelection();
  if (s.rangeCount && ed.contains(s.getRangeAt(0).startContainer)) return s.getRangeAt(0).cloneRange();
  const r = document.createRange();
  r.selectNodeContents(ed);
  r.collapse(false);
  return r;
}
// A point on a row or quote means after it
function beside(r) {
  if (!r || !ed.contains(r.startContainer)) return caretRange();
  const n = r.startContainer.nodeType === 1 ? r.startContainer : r.startContainer.parentNode, b = n.closest(".att, blockquote");
  if (!b || !ed.contains(b)) return r;
  const a = document.createRange();
  a.setStartAfter(b);
  return a;
}
document.addEventListener("dragover", (e) => {
  e.preventDefault();
  if (e.dataTransfer) e.dataTransfer.dropEffect = e.dataTransfer.types.includes("Files") && window.chrome?.webview ? "copy" : "none";
});
document.addEventListener("drop", (e) => {
  e.preventDefault();
  const files = e.dataTransfer && e.dataTransfer.files, wv = window.chrome?.webview;
  if (!files || !files.length || !wv || noteId === null) return;
  // Synchronously: the files can only be handed over during the event
  wv.postMessageWithAdditionalObjects("drop:" + want(beside(document.caretRangeFromPoint(e.clientX, e.clientY))), files);
});
const lineOf = (n) => { while (n && n.parentNode !== ed) n = n.parentNode; return n; };
const isText = (n) => n && n.nodeType === 1 && n.contentEditable !== "false";
// Chrome's insertHTML nests a block inside an empty line, so rows dropped on one go after the line above or before the
// line below when that line has text
function insertPoint(r) {
  const line = lineOf(r.startContainer), full = (n) => isText(n) && n.textContent && !n.querySelector('[contenteditable="false"]');
  if (!isText(line) || line.textContent) return r;
  const a = document.createRange();
  if (full(line.previousElementSibling)) { a.selectNodeContents(line.previousElementSibling); a.collapse(false); }
  else if (full(line.nextElementSibling)) a.setStart(line.nextElementSibling, 0);
  else return r;
  return a;
}
// Rust's answer: one row per file at the token's point, as one Undo step, saved at once
function attach(op) {
  const p = pending.get(String(op.token)), files = op.files || [];
  pending.delete(String(op.token));
  if (!p || p.note !== noteId || !files.length) return;
  for (const v of files) views.set(v.id, v);
  insertAt(insertPoint(beside(ed.contains(p.range.startContainer) ? p.range : null)), files.map((v) => fileEl(v).outerHTML).join(""), files[files.length - 1].id);
}
// A pill's Note step adds to the open note (Rust's add: text lines, a quote, file rows): at its end as one Undo step, saved
// at once, no re-render, so unsaved typing stays
function addLive(op) {
  const files = (Array.isArray(op.files) ? op.files : []).filter((v) => v && typeof v.id === "string");
  const text = typeof op.text === "string" ? op.text.replace(/\s+$/, "") : "", q = op.quote && op.quote.text ? op.quote : null;
  if (noteId === null || (!text && !q && !files.length)) return;
  for (const v of files) views.set(v.id, v);
  const last = ed.lastElementChild, r = document.createRange(), lines = text ? text.split("\n") : [];
  const own = lines.map((l) => lineEl(l).outerHTML).join("");
  if (!q && !files.length) {
    // text only, as new lines: Chrome's insertHTML joins the first inserted line onto a last line with text, so that line's
    // content is replaced by itself and the new lines (still one Undo step); an empty last line takes them
    if (isText(last) && last.textContent) { r.selectNodeContents(last); insertAt(r, "<div>" + last.innerHTML + "</div>" + own, null); }
    else { r.setStart(ed, ed.childNodes.length); insertAt(r, own, null); }
    return;
  }
  // a quote or rows: blocks after the last line (an empty one takes them), then a line to write on
  if (isText(last) && !last.textContent) r.setStart(last, 0); else r.setStart(ed, ed.childNodes.length);
  const html = (q ? quoteEl(q).outerHTML : "") + files.map((v) => fileEl(v).outerHTML).join("") + own;
  insertAt(r, html + (!lines.length && !files.length ? "<div><br></div>" : ""), !lines.length && files.length ? files[files.length - 1].id : null);
}
// Copy and cut keep rows: the selection's blocks (and its rows' views, never a path) go along as NOTE_TYPE; other apps
// get plain text. A paste of them inserts the blocks; Rust adopts the file ids on the next save
const NOTE_TYPE = "application/x-rondell-note+json";
let lastClip = null;
function clip(e) {
  const s = getSelection();
  if (!e.clipboardData || !s.rangeCount || s.isCollapsed || !ed.contains(s.getRangeAt(0).commonAncestorContainer)) return;
  const box = document.createElement("div");
  box.appendChild(s.getRangeAt(0).cloneContents());
  if (!box.querySelector(".att")) return;   // text only: Chrome's own copy
  e.preventDefault();
  // A selection from a line's end or to a line's start brings an empty line along: not copied
  const bl = serialize(box), blank = (b) => b && b.t === "text" && !b.text;
  while (blank(bl[0])) bl.shift();
  while (blank(bl[bl.length - 1])) bl.pop();
  const ids = new Set(bl.filter((b) => b.t === "file").map((b) => b.id));
  e.clipboardData.setData("text/plain", bl.map((b) => b.t === "file" ? viewOf(b.id).name : b.text).join("\n"));
  lastClip = JSON.stringify({ blocks: bl, files: [...ids].map(viewOf) });
  e.clipboardData.setData(NOTE_TYPE, lastClip);
  if (e.type === "cut") document.execCommand("delete");
}
function pasteBlocks(json) {
  let data;
  try { data = JSON.parse(json); } catch { return; }
  const bl = (Array.isArray(data.blocks) ? data.blocks : []).filter((b) => b && (b.t === "file" ? /^[0-9a-f]{16}$/.test(b.id) : typeof b.text === "string"));
  if (!bl.length || noteId === null) return;
  for (const v of Array.isArray(data.files) ? data.files : []) {
    if (v && typeof v.id === "string" && !views.has(v.id)) views.set(v.id, { id: v.id, name: String(v.name || ""), kind: String(v.kind || "file"), state: String(v.state || "ok"), meta: String(v.meta || ""), copy: !!v.copy });
  }
  const html = bl.map((b) => b.t === "file" ? fileEl(viewOf(b.id)).outerHTML : b.t === "quote" ? quoteEl(b).outerHTML
    : String(b.text).split("\n").map((l) => lineEl(l).outerHTML).join("")).join("");
  const last = bl[bl.length - 1], r = caretRange();
  insertAt(bl[0].t === "text" ? r : insertPoint(r), html, last.t === "file" ? last.id : null);
}
// One insertHTML (one Undo step) at r, then saved; after a row the caret goes to the start of the line after it
function insertAt(r, html, lastRow) {
  ed.focus({ preventScroll: true });
  getSelection().removeAllRanges();
  getSelection().addRange(r);
  // At the note's end, a line to write on after the rows comes in the same step
  const rest = document.createRange();
  rest.setStart(r.startContainer, r.startOffset);
  rest.setEnd(ed, ed.childNodes.length);
  const last = ed.lastChild, atEnd = !rest.toString() && (!last || r.startContainer === ed || last.contains(r.startContainer));
  document.execCommand("insertHTML", false, html + (atEnd && lastRow ? "<div><br></div>" : ""));
  const rows = lastRow ? rowsOf(lastRow) : [], after = rows.length && rows[rows.length - 1].nextElementSibling;
  if (isText(after)) {
    const c = document.createRange();
    c.setStart(after, 0);
    getSelection().removeAllRanges();
    getSelection().addRange(c);
  }
  dirty = true;
  saveNow();
  measure();
  caretInView();
}
// The caret's line above the editor's bottom padding (an insert scrolls nothing itself: preventScroll)
function caretInView() {
  const s = getSelection(), line = s.rangeCount && ed.contains(s.anchorNode) ? lineOf(s.anchorNode) : null;
  if (!line || line === ed) return;
  const over = line.getBoundingClientRect().bottom - (ed.getBoundingClientRect().bottom - 20);
  if (over > 0) ed.scrollTop += over;
  scrolled();
}
// The row just before (Backspace) or after (Delete) a caret at the start or end of its line
function besideRow(back) {
  const s = getSelection();
  if (!s.rangeCount || !s.isCollapsed) return null;
  const r = s.getRangeAt(0), line = lineOf(r.startContainer);
  if (!isText(line)) return null;
  const side = document.createRange();
  side.selectNodeContents(line);
  if (back) side.setEnd(r.startContainer, r.startOffset); else side.setStart(r.startContainer, r.startOffset);
  const n = back ? line.previousElementSibling : line.nextElementSibling;
  return !side.toString() && n && n.classList.contains("att") ? n : null;
}
function removeRow(row) {
  row.classList.add("cut");
  const r = document.createRange();
  r.selectNode(row);
  ed.focus({ preventScroll: true });
  getSelection().removeAllRanges();
  getSelection().addRange(r);
  // Between two lines a plain delete would join them: a line break in its place keeps them apart, still one step
  const between = row.parentNode === ed && isText(row.previousElementSibling) && isText(row.nextElementSibling);
  document.execCommand(between ? "insertParagraph" : "delete");
  row.classList.remove("cut");
}

// The panel's image preview: after 300 ms on an image row its thumbnail grows into a 16:9 picture above the name and the
// rows below slide (none under reduced motion)
let hov = null, hovTimer = 0;
function hover(row) {
  if (row === hov) return;
  clearTimeout(hovTimer);
  if (hov) hov.classList.remove("big");
  hov = row;
  if (!row || mode !== "panel" || !row.matches(".img:not(.off)") || !row.querySelector(".th img") || still()) return;
  hovTimer = setTimeout(() => grow(row), 300);
}
function grow(row) {
  const tx = row.querySelector(".tx"), a = tx.getBoundingClientRect();
  row.classList.add("big");
  const b = tx.getBoundingClientRect();
  tx.animate([{ transform: "translate(" + (a.left - b.left) + "px, " + (a.top - b.top) + "px)" }, { transform: "none" }],
    { duration: 430, easing: getComputedStyle(root).getPropertyValue("--spring-flat").trim() || "ease-out" });
  // Grown, the whole row is scrolled into view, clear of the editor's padding (N66)
  const th = row.querySelector(".th"), done = (e) => {
    if (e.propertyName !== "height") return;
    th.removeEventListener("transitionend", done);
    if (hov !== row) return;
    const b = ed.getBoundingClientRect(), r = row.getBoundingClientRect(), pad = 20;
    const down = Math.ceil(r.bottom - (b.bottom - pad)), up = Math.ceil(b.top + pad - r.top);
    if (down > 0) ed.scrollBy({ top: Math.min(down, -up), behavior: "smooth" });
    else if (up > 0) ed.scrollBy({ top: -up, behavior: "smooth" });
  };
  th.addEventListener("transitionend", done);
}
document.execCommand("defaultParagraphSeparator", false, "div");
wire(ed);

// Esc closes, but never ends an IME composition
document.addEventListener("compositionstart", () => { composing = true; });
document.addEventListener("compositionend", () => { composing = false; });
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || e.isComposing || composing || e.keyCode === 229) return;
  e.preventDefault();
  // The mic's menu closes, then listening stops, before the note does
  if (vmenu || vgrow) return closeVoiceMenu(true);
  if (voice.state === "on") return voiceStop();
  saveNow();
  post("close");
});
// The height follows the window's width and late fonts too, not only edits
window.addEventListener("resize", measure);
document.fonts.ready.then(measure);
// The faded top (N66): what's there can't be clicked while faded (the pane's ::before covers it, under All notes); a click
// there brings its line into full view instead, the wheel still scrolls
const pane = document.getElementById("pane");
pane.addEventListener("mousedown", (e) => {
  if (e.target !== pane) return;
  e.preventDefault();
  const hit = document.elementsFromPoint(e.clientX, e.clientY).find((n) => n !== ed && ed.contains(n)), line = hit && lineOf(hit);
  if (line) ed.scrollBy({ top: line.getBoundingClientRect().top - ed.getBoundingClientRect().top - 60, behavior: still() ? "auto" : "smooth" });
});
pane.addEventListener("wheel", (e) => { if (e.target === pane) ed.scrollBy(e.deltaX, e.deltaY); }, { passive: true });

// Rust only resizes the window for "panel": the page becomes the panel itself, the note and its caret as they are, no in
document.getElementById("all").addEventListener("click", () => toPanel(true));
// (Rust's mode op: a Note step showing the panel over the open sticky note; Rust already knows, so nothing is posted)
function toPanel(ask) {
  const sel = getSelection(), r = sel.rangeCount && ed.contains(sel.getRangeAt(0).startContainer) ? sel.getRangeAt(0) : null;
  saveNow();
  if (ask) post("panel");
  setMode("panel");
  renderList(lastList);
  ed.focus({ preventScroll: true });
  if (r) { sel.removeAllRanges(); sel.addRange(r); }
}
document.getElementById("x").addEventListener("click", () => { saveNow(); post("close"); });

// Pin (panel): pinned, a click outside leaves the panel open; Rust keeps it (notes.pinned) and sends it with show and pin
const pinBtn = document.getElementById("pin");
function setPin(on) {
  pinBtn.setAttribute("aria-pressed", on ? "true" : "false");
  pinBtn.innerHTML = ico(on ? "pin" : "pinSlash", 16);
}
setPin(false);
pinBtn.addEventListener("click", () => {
  const on = pinBtn.getAttribute("aria-pressed") !== "true";
  setPin(on);
  post(on ? "pin:1" : "pin:0");
});

// --- Voice input ---
// Rust says whether the note may listen ({op: "voice", on, hold, listen, device, devices}, also show's voice), then
// while listening voiceReady, voiceListening (the mic opened), voiceLevel, voiceBehind, voicePartial, voiceFinal, voiceDone, voiceError: the chat page's
// qsVoice ops. The words still being heard are a .vpart span at the caret (not editable, never saved); a final replaces
// it through insertText, one Undo step. Posts voiceStart, voiceStop (finish what was heard), voiceCancel,
// voiceDevice:<id>, voiceHold:<0|1>, voicePrivacy. Never log what was heard (N71).
const VOICE_ERR = { "no-memory": "Not enough memory to listen", "mic-blocked": "Microphone blocked in Windows", "no-mic": "No microphone found" };
const WAVE = 40;
const voice = { on: false, hold: false, listen: false, device: "default", devices: [], state: "", ready: false, mic: false, behind: false, err: "", partial: "", writing: false, levels: [] };
const micBtn = document.getElementById("mic"), vfoot = document.getElementById("vfoot"), vwave = vfoot.querySelector(".vwave"), vmsg = vfoot.querySelector(".vmsg");
vwave.innerHTML = "<i></i>".repeat(WAVE);
// A space before what was heard, except at a line's start, after a space, before punctuation or between CJK characters
const CJK = /[　-ヿ㐀-鿿가-힯豈-﫿＀-￯]/;
const joined = (prev, text) => (!text || !prev || /\s/.test(prev) || /^[.,!?;:)\]}»”’、。，．！？]/.test(text) || (CJK.test(prev) && CJK.test(text[0])) ? text : " " + text);

function setVoice(v) {
  Object.assign(voice, { on: !!v.on, hold: !!v.hold, listen: !!v.listen, device: String(v.device || "default"), devices: Array.isArray(v.devices) ? v.devices : [] });
  if (!voice.on) { voiceCancel(); closeVoiceMenu(); }
  paintMic();
}
function paintMic() {
  const on = voice.state === "on";
  micBtn.hidden = !voice.on;
  micBtn.classList.toggle("on", on);
  micBtn.classList.toggle("warn", !on && voice.err === "no-memory");
  micBtn.classList.toggle("bad", !on && voice.err === "mic-blocked");
  micBtn.innerHTML = on ? '<span class="stop"></span>' : ico(ICON[voice.err] ? voice.err : "mic", 16);
  micBtn.setAttribute("aria-label", on ? "Stop listening" : "Talk");
  vwave.hidden = !on;
  vfoot.hidden = !on && !vmsg.textContent;
  root.classList.toggle("voice", voice.on);
  root.classList.toggle("footed", !vfoot.hidden);
  paintWave();
  measure();
}
// The newest level at the right; silence is a flat row of dots
function paintWave() {
  const bars = vwave.children, L = voice.levels;
  for (let i = 0; i < bars.length; i++) bars[i].style.transform = `scaleY(${Math.max(0.125, Math.min(1, (L[L.length - bars.length + i] || 0) * 1.4))})`;
}
const say = (text) => { vmsg.textContent = text; };

// The span with the words still being heard: made at the caret (the end when the note doesn't have it), the caret before it
const part = () => ed.querySelector(".vpart");
function caretBefore(sp) {
  const r = document.createRange();
  r.setStartBefore(sp);
  const s = getSelection();
  s.removeAllRanges();
  s.addRange(r);
}
function partAt() {
  let sp = part();
  if (sp) return sp;
  const s = getSelection();
  if (!s.rangeCount || !ed.contains(s.getRangeAt(0).startContainer)) caretToEnd();
  const r = s.getRangeAt(0).cloneRange();
  r.collapse(false);
  sp = document.createElement("span");
  sp.className = "vpart";
  sp.contentEditable = "false";
  r.insertNode(sp);
  caretBefore(sp);
  return sp;
}
// What's in the line before the span
function prevChar(sp) {
  const r = document.createRange();
  r.setStart(lineOf(sp), 0);
  r.setEndBefore(sp);
  return r.toString().slice(-1);
}
function paintPart() {
  const sp = part();
  if (!sp) return;
  sp.textContent = joined(prevChar(sp), voice.partial.trim());
  const mark = voice.state === "on" && !voice.ready ? "dots" : voice.behind ? "behind" : "";
  if (mark) {
    const m = document.createElement("span");
    m.className = "vind " + mark;
    if (mark === "dots") m.append(document.createElement("i"), document.createElement("i"), document.createElement("i"));
    sp.appendChild(m);
  }
  measure();
}
// A final: it replaces the span through insertText (one Undo step, saved); listening goes on after it
function finalText(text) {
  const sp = part(), s = getSelection();
  if (!sp) return;   // the reader deleted the words being heard: the rest of them goes too
  closeVoiceMenu();   // (insertText takes the keyboard)
  const t = joined(prevChar(sp), text.trim());
  const atSpan = s.rangeCount && s.isCollapsed && (() => { const r = document.createRange(); r.setStartBefore(sp); return s.getRangeAt(0).compareBoundaryPoints(Range.START_TO_START, r) === 0; })();
  const mine = !atSpan && s.rangeCount && ed.contains(s.getRangeAt(0).startContainer) ? s.getRangeAt(0).cloneRange() : null;
  const at = document.createRange();
  at.setStartBefore(sp);
  sp.remove();
  voice.partial = "";
  if (t) {
    ed.focus({ preventScroll: true });
    s.removeAllRanges();
    s.addRange(at);
    voice.writing = true;
    document.execCommand("insertText", false, t);
    voice.writing = false;
  }
  if (mine) { s.removeAllRanges(); s.addRange(mine); }
  if (voice.state === "on") partAt();
  paintPart();
}
function dropPart() {
  const sp = part();
  if (sp) sp.remove();
  voice.partial = "";
}

function voiceStart() {
  if (!voice.on || voice.state || noteId === null) return;
  closeVoiceMenu();
  say("");
  if (voice.err === "mic-blocked") { voice.err = ""; post("voicePrivacy"); return paintMic(); }   // Windows' microphone page; the next click listens
  voice.err = "";
  Object.assign(voice, { state: "on", ready: false, mic: false, behind: false, partial: "", levels: [] });
  ed.focus({ preventScroll: true });
  partAt();
  paintPart();
  post("voiceStart");
  paintMic();
}
function voiceStop() {
  if (voice.state !== "on") return;
  voice.state = "stopping";
  post("voiceStop");
  paintPart();
  paintMic();
}
function voiceCancel() {
  if (!voice.state) return;
  post("voiceCancel");
  voice.state = "";
  dropPart();
  paintMic();
}
function voiceOp(op) {
  if (op.op === "voice") return setVoice(op);
  if (!voice.state) return;   // after a cancel: what still comes is dropped
  if (op.op === "voiceLevel") {
    voice.levels.push(+op.v || 0);
    if (voice.levels.length > WAVE) voice.levels.shift();
    return paintWave();
  }
  if (op.op === "voiceReady") voice.ready = true;
  else if (op.op === "voiceListening") voice.mic = true;
  else if (op.op === "voiceBehind") voice.behind = !!op.v;
  else if (op.op === "voicePartial") voice.partial = String(op.text || "");
  else if (op.op === "voiceFinal") return finalText(String(op.text || ""));
  else if (op.op === "voiceDone" || op.op === "voiceError") {
    // A microphone lost after voiceListening: the take's last words and voiceDone still come. One that didn't open
    // (its voiceDone follows, dropped), or any other error: nothing more for these words
    const lost = op.op === "voiceError" && voice.state === "on" && voice.mic && (op.code === "no-mic" || op.code === "mic-blocked");
    voice.state = lost ? "stopping" : "";
    if (!lost) dropPart();
    if (op.op === "voiceError") { voice.err = String(op.code || ""); say(VOICE_ERR[voice.err] || "Voice input couldn't start"); }
    paintPart();
    return paintMic();
  }
  paintPart();
}

// The mic: a click toggles; with Hold to record the press listens until the release (a key still toggles); a
// right-click opens the microphone menu
micBtn.addEventListener("mousedown", (e) => e.preventDefault());   // the caret stays where it is
micBtn.addEventListener("click", (e) => {
  if (voice.hold && e.detail && voice.state !== "on") return;   // (Stop still stops: listening that a press didn't start)
  if (voice.state === "on") voiceStop(); else voiceStart();
});
micBtn.addEventListener("pointerdown", (e) => {
  if (!voice.hold || e.button !== 0 || voice.state) return;
  voiceStart();
  addEventListener("pointerup", voiceStop, { once: true });
});
micBtn.addEventListener("contextmenu", (e) => { e.preventDefault(); openVoiceMenu(); });

// The microphone menu, the shared list (menu.js): Default, Communications, each microphone (a check on the one in use),
// a hairline, Hold to record. A resize closes it, so a sticky note first grows to hold it (measured on a hidden copy, at
// most to notes.rs MAX_H, then the list scrolls) and it opens once the note has grown
const NOTE_MAX = 276;
let vmenu = null, vgrow = null;
function openVoiceMenu() {
  if (vmenu || vgrow) return closeVoiceMenu(true);
  const mics = [{ id: "default", name: "Default" }, { id: "communications", name: "Communications" },
    ...voice.devices.filter((d) => d && d.id && d.id !== "default" && d.id !== "communications")].map((d) => ({ value: d.id, label: d.name }));
  const hold = { switch: true, label: "Hold to record", checked: voice.hold, onChange: (on) => { voice.hold = on; post("voiceHold:" + (on ? 1 : 0)); } };
  const show = () => {
    vmenu = rondellMenu.open({
      anchor: micBtn, label: "Microphone", align: "end", value: voice.device, items: [...mics, "-", hold],
      onPick: (it) => { voice.device = it.value; post("voiceDevice:" + it.value); },
      onClose: () => { vmenu = null; if (mode === "note") { lastHeight = 0; measure(); } },   // back to the note's own height
    });
    if (vmenu) vmenu.el.classList.add("vmenu");
  };
  if (mode === "note") {
    const probe = rondellMenu.list({ groups: () => [{ items: mics }, { items: [hold] }], mode: "menu", search: false, onPick() {} }).el;
    probe.style.cssText = "position: fixed; visibility: hidden";
    document.body.appendChild(probe);
    const need = Math.min(NOTE_MAX, Math.ceil(micBtn.getBoundingClientRect().bottom + 6 + probe.offsetHeight + 8));
    probe.remove();
    if (need > innerHeight) {
      const go = () => { removeEventListener("resize", go); if (!vgrow) return; clearTimeout(vgrow); vgrow = null; show(); };
      vgrow = setTimeout(go, 400);   // (in case the window never grows)
      addEventListener("resize", go);
      return post("height:" + need);
    }
  }
  show();
}
function closeVoiceMenu(refocus) {
  if (vgrow) { clearTimeout(vgrow); vgrow = null; lastHeight = 0; measure(); }
  if (vmenu) rondellMenu.close(!!refocus);
}
paintMic();

// Move (the top band) and resize (the edge grips), panel only: Rust moves or sizes the window and its glass by the screen
// distance since the press (CSS px), one post per frame, as the chat page's grips do
function track(el, kind, edge) {
  el.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    e.preventDefault();   // the editor keeps focus and caret
    el.setPointerCapture(e.pointerId);
    const x0 = e.screenX, y0 = e.screenY, head = kind + ":" + (edge ? edge + ":" : "");
    let frame = 0, last = null;
    const send = () => post(head + Math.round(last.screenX - x0) + ":" + Math.round(last.screenY - y0));   // whole px: pointer coordinates can be fractional
    post(kind + ":start");
    const move = (ev) => { last = ev; frame = frame || requestAnimationFrame(() => { frame = 0; send(); }); };
    const up = () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("lostpointercapture", up);
      cancelAnimationFrame(frame);
      if (last) send();
      post(kind + ":end");
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("lostpointercapture", up);
  });
}
track(document.getElementById("drag"), "move");
document.querySelectorAll(".grip").forEach((g) => track(g, "resize", g.dataset.edge));

// --- The panel's list: New note, then the notes (newest first), the open one highlighted ---
function renderList(items) {
  const had = document.activeElement && list.contains(document.activeElement) ? document.activeElement.dataset.id : null;
  const was = list.offsetWidth ? new Map([...list.children].map((b) => [b.dataset.id, b.offsetTop])) : null;
  list.textContent = "";
  const add = document.createElement("button");
  add.type = "button";
  add.className = "nrow add";
  add.dataset.id = "+";
  add.innerHTML = ico("plus", 16) + "<span>New note</span>";
  add.addEventListener("click", () => {
    if (add.hasAttribute("aria-current")) { ed.focus(); return; }
    saveNow();
    post("new");
  });
  list.appendChild(add);
  // Rust lists the open note even while it's empty (no title): no row for it, New note stands for it
  const shown = (items || []).filter((n) => n.title);
  if (!shown.some((n) => n.id === noteId)) add.setAttribute("aria-current", "true");
  for (const n of shown) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "nrow";
    b.dataset.id = n.id;
    if (n.id === noteId) b.setAttribute("aria-current", "true");
    const s = document.createElement("span");
    s.textContent = n.title || "";
    b.appendChild(s);
    b.title = n.title || "";
    b.addEventListener("click", () => {
      if (n.id === noteId) { ed.focus(); return; }
      saveNow();
      post("select:" + n.id);
    });
    list.appendChild(b);
  }
  if (had) { const b = [...list.children].find((c) => c.dataset.id === had); if (b) b.focus(); }
  // A new note: the rows below slide down to make room (--spring-flat), it fades in; only a list already in view moves
  if (!was || !list.offsetWidth) return;
  for (const b of list.children) {
    const t = was.get(b.dataset.id);
    if (t === undefined) b.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 200, easing: cssVar("--ease-out") || "ease-out" });
    else if (t !== b.offsetTop && !still()) b.animate([{ transform: "translateY(" + (t - b.offsetTop) + "px)" }, { transform: "none" }], { duration: 430, easing: cssVar("--spring-flat") || "ease-out" });
  }
}
let lastList = [];

function showNote(note) {
  voiceCancel();   // the words being heard were for the note going away
  saveNow();
  noteId = note ? note.id : null;
  views = new Map(((note && note.files) || []).map((v) => [v.id, v]));
  render(note ? note.blocks : []);
  caretToEnd();
}

// Keys typed while the page loads, before the first show: the editor has the focus from the start, and its text goes into
// the note shown, at its caret, as typing there would (one Undo step, saved 400 ms later)
function typedEarly() {
  if (noteId !== null || !dirty) return "";
  const text = serialize().map((b) => b.t === "text" ? b.text : "").join("\n");
  return /\S/.test(text) ? text : "";
}

function setMode(m) {
  mode = m === "panel" ? "panel" : "note";
  root.classList.toggle("mode-panel", mode === "panel");
  root.classList.toggle("mode-note", mode === "note");
}

window.notesHost = (op) => {
  if (!op) return;
  if (op.op === "show") {
    root.classList.toggle("calm", op.calm === true);
    setMode(op.mode);
    setPin(op.pinned === true);
    if (op.list) lastList = op.list;
    // what the note's window held while the page loaded (notes.rs), then what reached the editor before this show
    const early = (typeof op.typed === "string" ? op.typed : "") + typedEarly();
    showNote(op.note);
    renderList(lastList);
    if (op.quote && op.quote.text) { insertQuote(op.quote); dirty = true; saveNow(); }
    if (early && noteId !== null) document.execCommand("insertText", false, early);
    lastHeight = 0;
    if (op.voice) setVoice(op.voice);
    measure();
    if (voice.on && voice.listen) { voice.err = ""; say(""); voiceStart(); }   // Listen when a note opens (never Windows' microphone page)
    // In: from .96 and transparent (the class holds it there for one frame)
    root.classList.remove("out");
    root.classList.add("pre");
    void document.body.offsetWidth;
    root.classList.remove("pre");
  } else if (op.op === "note") {
    if (op.list) lastList = op.list;
    showNote(op.note);
    renderList(lastList);
    measure();
  } else if (op.op === "list") {
    lastList = op.list || [];
    renderList(lastList);
  } else if (op.op === "quote") {
    // The note is open already: the quote goes at its end, as an edit (no re-render, typing kept)
    if (noteId === null || !op.quote || !op.quote.text) return;
    insertQuote(op.quote, true);
    dirty = true;
    saveNow();
    measure();
  } else if (op.op === "attach") {
    attach(op);
  } else if (op.op === "add") {
    addLive(op);
  } else if (op.op === "pin") {
    setPin(op.pinned === true);
  } else if (op.op === "calm") {
    root.classList.toggle("calm", op.calm === true);
  } else if (op.op === "mode") {
    if (op.mode === "panel" && mode !== "panel") toPanel(false);
  } else if (op.op === "files") {
    for (const v of op.files || []) {
      views.set(v.id, v);
      for (const row of rowsOf(v.id)) fill(row, v);
    }
    measure();
  } else if (op.op === "thumb") {
    if (!/^data:image\//.test(op.url || "")) return;
    for (const row of rowsOf(op.id)) {
      if (row.classList.contains("off")) continue;
      const img = document.createElement("img");
      img.alt = "";
      img.width = img.height = 32;
      img.src = op.url;
      thumb(row.querySelector(".th"), img, row.classList.contains("vid"));
    }
  } else if (/^voice/.test(op.op)) {
    voiceOp(op);
  } else if (op.op === "hide") {
    voiceCancel();
    closeVoiceMenu();
    saveNow();
    root.classList.add("out");
  }
};

window.__notes = { serialize, render };   // for tests
ed.focus({ preventScroll: true });   // keys typed before the first show land in the editor (typedEarly)
post("ready");
