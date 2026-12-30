/* Build with agent: the system prompt, the conversation and the reply check for Settings → Rings.
   Pure functions over a catalog the Settings page assembles from its live step list (builder.js agentCatalog);
   loads as window.RondellAgent in the page and as a module in Node (tests/agent-builder.test.js). */
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else root.RondellAgent = api;
})(this, function () {
'use strict';

/* Field specs for the built-in steps. kind: model | tpl (template text) | text | bool | enum | number | criteria |
   steps (nested steps) | json. enum values come from `values` or catalog.enums[of]. A step type without a spec here
   is described from its STEPS entry's `agent` spec, or else from the fields of STEPS[type].make(). modes: defaults per
   value of a step's mode, for the fields the reply leaves out. What a step gives (its fields for {s2.x}) comes from the
   catalog (def.gives, by mode), and a step type that gives something gets an `id` field. top (on a step or a field): only
   in the pill's own steps, not in a lane; a steps field with schema: false (Ask me's lanes) is left out of the reply
   schema. Gemini writes every lane's union of steps out, so lanes hold only what a branch most often needs (its limit
   on properties, schemaFor). */
const SPECS = {
  // With questions it decides (Ask AI: model "jev", the one decision model; never a writing model in its place).
  // Its deciding fields are for the pill's own steps (top) and its lanes are left out of the schema: Gemini's limit (a
  // pill in play with them gets plain JSON, schemaHolds)
  ai: { doc: 'Its reply becomes {result} and its answer; add paste, copy or notify to use it. A model that makes pictures, sound or video gives picture or file; a step whose text is only {s2.answer} uses what it made. With questions it answers them about input instead (Rondell\'s Check, Sort into, Rate and Find on screen), model "jev". Question q1 of s2 gives s2.q1 (Yes/No, the choice, the level, or a spot, then also s2.q1_found) and s2.q1_confidence. sure and the lanes (yesSteps / noSteps) as an if step\'s, with one yesno question only.', fields: {
    model: { kind: 'model', decide: true },
    instruction: { kind: 'text', doc: 'system prompt, e.g. "Translate into German. Reply with only the translation."; with panel, left out = the standard one' },
    message: { kind: 'tpl', doc: 'what it works on, e.g. "Summarize this:\\n{selection}" or "{prompt}" (what the user types)', def: '{selection}' },
    // (writing only: a step with questions has none of these three)
    panel: { kind: 'bool', omitFalse: true, doc: 'show the answer in the chat panel (follow-ups there); later steps still run. Leave it out when a step uses the answer' },
    web: { kind: 'bool', doc: 'with panel: search the web (default true)' },
    continue: { kind: 'bool', omitFalse: true, top: true, doc: 'with panel: a question typed in the bar that continues a recent answer goes into it; only when asked for' },
    files: { kind: 'bool', omitFalse: true, top: true, doc: 'also send the selected files' },
    questions: { kind: 'questions', top: true, doc: 'JSON text [{"id":"q1","kind":"yesno|sort|rate|find","text":"…","name":"1-3 words"}]; sort: "choices":[{"name":"…"}], rate: "levels":[low…high] (≤10), find: a picture input, "by":"text" to read text on this PC, sending nothing' },
    input: { kind: 'look', top: true, doc: 'with questions: "{selection}" or a screenshot\'s "{s1.picture}"; texts together joined by " + ", "{prompt} + {selection}"' },
    sure: { kind: 'number', min: 0, max: 100, top: true, doc: 'default 80' },
    ifNotFound: { kind: 'enum', values: ['stop', 'continue'], optional: true, top: true, doc: 'find questions' },
    quick: { kind: 'bool', omitFalse: true, top: true },   // (when: the prompt's rule line)
    yesSteps: { kind: 'steps', schema: false }, noSteps: { kind: 'steps', schema: false } } },
  if: { doc: 'Branches: yesSteps / noSteps run only on that answer (same variables, {result} flows in and out); a lane\'s steps run, then the pill goes on; to end the pill put a stop step in the lane.', fields: {
    source: { kind: 'text', doc: 'what it tests: a variable (selection, the default, prompt, clipboard, a set step\'s name) or an earlier step\'s field like s2.confidence, with the text and number tests; or panel (open, closed), app (is, is-not with apps), site (is, is-not with sites), title (the window in front\'s title, text tests), file (exists, missing with path), time (weekday with days, between with from and to)' },
    test: { kind: 'enum', of: 'ifTest', need: true },
    values: { kind: 'list', doc: 'words for contains / not-contains, case-insensitive; is: ["Yes"] or ["No"] on a yes/no answer' },
    pattern: { kind: 'text', doc: 'PCRE regex for regex, no slashes; i) at the start ignores case' },
    n: { kind: 'number', data: true, doc: 'characters for longer / shorter; the number for above / below / at-least / equals (a confidence is a percent: 80, not 0.8)' },
    // (top: these sources only in the pill's own steps, for the schema's size)
    apps: { kind: 'list', top: true, doc: 'app: exe names, e.g. excel.exe' },
    sites: { kind: 'list', top: true },   // (site: host names; the source line and showIf's say it)
    path: { kind: 'tpl', top: true, doc: 'file: relative = in Documents' },
    days: { kind: 'list', top: true, doc: 'time weekday: mon tue wed thu fri sat sun' },
    from: { kind: 'text', top: true, doc: 'time between: HH:MM, 24-hour' }, to: { kind: 'text', top: true },
    // several conditions as JSON text, as Ask AI's questions (one property each: Gemini's limit)
    conds: { kind: 'conds', top: true, doc: 'several conditions (2-10) instead of source, test and the rest: JSON text [{"source":"s1.q1","test":"is","values":["Yes"]},{"source":"s1.q2","test":"is","values":["No"]}]' },
    match: { kind: 'enum', values: ['all', 'any'], optional: true, top: true, doc: 'with conds: all (default) must hold, or any one' },
    yesSteps: { kind: 'steps', doc: 'run if yes' }, noSteps: { kind: 'steps', doc: 'run if no' } } },
  ask: { top: true, doc: 'Its choices show as pills in a ring at the cursor; the pick is its choice. Mode yesno: its yesSteps / noSteps work as an if step\'s. Mode type: the prompt bar opens with question; what is typed (or said, with listen) is its text (and number).', fields: {
    mode: { kind: 'enum', values: ['choose', 'yesno', 'type'], optional: true, doc: 'choose (default), yesno or type' },
    options: { kind: 'list', doc: 'choose: the choices, at most 10' },
    question: { kind: 'tpl', doc: 'type: what the prompt bar asks, e.g. "How many minutes?"' },
    listen: { kind: 'bool', omitFalse: true, doc: 'type: the bar listens as it opens and writes what the user says (Rondell\'s voice input, on this PC); for speech only' },
    yesSteps: { kind: 'steps', schema: false, doc: 'yesno: run if yes' }, noSteps: { kind: 'steps', schema: false, doc: 'yesno: run if no' } } },
  set: { doc: 'Later steps read it as {id} (an if as source "id"): id is the name in lowercase with _ for spaces and other signs (Email subject: {email_subject}); a name of letters, digits and _ that is no variable\'s is its own id (mode: {mode}). keep: also kept on this PC between runs, for every pill (a toggle: an if on the id, then set it to the other value).', fields: {
    name: { kind: 'text', need: true, doc: 'plain words naming the value, e.g. Email subject' },
    value: { kind: 'tpl' },
    keep: { kind: 'bool', omitFalse: true, doc: 'keep between runs' } } },
  transform: { top: true, doc: 'Runs on this PC, no AI. Its text goes to later steps as {s1.text} and {result}. extract gives every match, one per line; calc works out + - * / % ^ and parentheses; random picks a line.', fields: {
    op: { kind: 'enum', of: 'transformOp', need: true },
    text: { kind: 'tpl', def: '{selection}' },
    find: { kind: 'text', doc: 'replace: what to find (a PCRE pattern with regex)' },
    with: { kind: 'tpl', doc: 'replace: the new text ($1 is a group with regex)' },
    regex: { kind: 'bool', omitFalse: true },
    what: { kind: 'enum', values: ['link', 'email', 'number', 'pattern'], optional: true, doc: 'extract: link (default), email, number or pattern' },
    pattern: { kind: 'text', doc: 'extract pattern: PCRE' } } },
  readfile: { top: true, doc: 'Only inside Documents, at most 200 KB. Its text goes to later steps as {s1.text}.', fields: {
    file: { kind: 'text', need: true, doc: 'relative = in Documents, e.g. todo.md' } } },
  panel: { top: true, doc: 'open: the newest answer, the history or the newest conversation with some words; toggle: closes it when open, else shows the newest answer; show: text as an answer page, no AI.', fields: {
    action: { kind: 'enum', values: ['open', 'close', 'toggle', 'show'] },
    what: { kind: 'enum', values: ['newest', 'history', 'words'], optional: true, doc: 'open: newest (default), history or words' },
    words: { kind: 'tpl', doc: 'open words: the words to look for; default "{selection}"' },
    text: { kind: 'tpl', doc: 'show: Markdown; default "{result}"' } } },
  window: { top: true, doc: 'focus starts the app when it isn\'t open, so "open X or focus it" is one focus step.', fields: {
    action: { kind: 'enum', values: ['focus', 'close', 'minimize', 'maximize', 'restore', 'top', 'move', 'next'], doc: 'top = keep on top; move = to a place on a screen; next = the same app\'s next window' },
    target: { kind: 'enum', values: ['front', 'app'], optional: true, doc: 'front = the window in front; default app when app is set' },
    app: { kind: 'text', doc: 'exe name, e.g. spotify.exe' },
    onTop: { kind: 'enum', values: ['toggle', 'on', 'off'], optional: true, doc: 'top: default toggle' },
    screen: { kind: 'enum', values: ['this', 'main', '2', '3', '4'], optional: true, doc: 'move: default this (its own screen); 2 = the first after the main one, left to right' },
    place: { kind: 'enum', values: ['left-half', 'right-half', 'left-third', 'centre-third', 'right-third', 'top-left', 'top-right', 'bottom-left', 'bottom-right', 'full', 'custom'],
      optional: true, doc: 'move: default left-half; custom takes left, top, width, height' },
    left: { kind: 'number', data: true, min: 0, max: 100, optional: true, doc: 'custom: % of the screen; default 10' },
    top: { kind: 'number', data: true, min: 0, max: 100, optional: true, doc: 'custom: %; default 10' },
    width: { kind: 'number', data: true, min: 0, max: 100, optional: true, doc: 'custom: %; default 80' },
    height: { kind: 'number', data: true, min: 0, max: 100, optional: true, doc: 'custom: %; default 80' } } },
  system: { top: true, doc: 'a PC setting: awake keeps the PC from sleeping (a later run replaces it), theme switches light or dark mode, brightness sets the screens\' brightness, wireless turns Wi-Fi or Bluetooth.', fields: {
    action: { kind: 'enum', values: ['awake', 'theme', 'brightness', 'wireless'] },
    awake: { kind: 'enum', values: ['on', 'for', 'off'], optional: true, doc: 'awake: on (default) until turned off, for minutes, or off' },
    minutes: { kind: 'number', data: true, min: 1, max: 1440, optional: true, doc: 'awake for: default 30' },
    display: { kind: 'bool', omitFalse: true, doc: 'awake: the screen stays on too' },
    theme: { kind: 'enum', values: ['switch', 'light', 'dark'], optional: true, doc: 'theme: default switch' },
    appsOnly: { kind: 'bool', omitFalse: true, doc: 'theme: apps only, not the taskbar and Start' },
    change: { kind: 'enum', values: ['to', 'up', 'down'], optional: true, doc: 'brightness: to (default) a level, or up / down by amount' },
    amount: { kind: 'number', data: true, min: 0, max: 100, optional: true, doc: 'brightness: % (default 70 for to, else 10)' },
    screen: { kind: 'enum', values: ['all', 'mouse', 'main', '2', '3', '4'], optional: true, doc: 'brightness: all (default), mouse = the one under it' },
    radio: { kind: 'enum', values: ['wifi', 'bluetooth'], optional: true, doc: 'wireless: default wifi' },
    turn: { kind: 'enum', values: ['toggle', 'on', 'off'], optional: true, doc: 'wireless: default toggle' } } },
  append: { fields: {
    file: { kind: 'text', doc: 'in Documents unless a full path; {date} works' },
    text: { kind: 'tpl', def: '{selection}' },
    stamp: { kind: 'bool', doc: 'add the time' } } },
  savefile: { top: true, doc: 'A new file, never over another (Note (2).txt), in the folder open in Explorer at the press or in Documents. Its path goes to later steps as {s1.path}.', fields: {
    from: { kind: 'enum', values: ['clipboard'], optional: true, doc: 'clipboard: the copied picture, else the copied text; default text' },
    text: { kind: 'tpl', def: '{selection}', doc: 'what to save' },
    name: { kind: 'tpl', doc: 'the file\'s name, no folders, e.g. "Notes {date}.txt"; no extension = .txt (a picture .png); default Note.txt' },
    folder: { kind: 'enum', values: ['documents'], optional: true, doc: 'documents: Documents; default the folder open in Explorer (the desktop counts)' },
    open: { kind: 'bool', omitFalse: true, doc: 'only when asked to open it' } } },
  rename: { top: true, doc: 'Renames files in their own folder, never over another file (" (2)" added). The new names go to later steps as {s1.names}, one per line. action undo puts back the last rename.', fields: {
    action: { kind: 'enum', values: ['undo'], optional: true, doc: 'undo: undo the last rename; default rename' },
    files: { kind: 'tpl', def: '{files}', doc: 'paths, one per line' },
    how: { kind: 'enum', values: ['replace', 'ai'], optional: true, doc: 'default a pattern; replace: find and replace in the names; ai: names from an earlier step' },
    pattern: { kind: 'text', doc: 'the new name: {name} the old one without its extension, {n} 1, 2, 3…, {date} YYYY-MM-DD, {ext}; without {ext} the extension is kept; other references are filled in; default {name}' },
    start: { kind: 'number', data: true, min: 0, max: 1000000000, optional: true, doc: 'pattern with {n}: the first number, default 1' },
    find: { kind: 'text', doc: 'replace: what to find in the name without its extension (a PCRE pattern with regex)' },
    replace: { kind: 'text', doc: 'replace: the new text ($1 is a group with regex)' },
    regex: { kind: 'bool', omitFalse: true },
    names: { kind: 'tpl', def: '{result}', doc: 'ai: the new names, one per line in file order, e.g. an ai step\'s answer' } } },
  convert: { top: true, doc: 'Saves each picture again beside it as "name (converted).png", never over a file; files that aren\'t pictures are skipped. The new paths go to later steps as {s1.paths}, one per line. With files one picture alone it writes nothing and gives {s2.picture}, a PNG, for a Paste, Copy, Save as a file or Note.', fields: {
    files: { kind: 'tpl', def: '{files}', doc: 'paths, one per line, or one picture alone: "{s1.picture}" of a Screenshot or an Ask AI that makes pictures' },
    format: { kind: 'enum', values: ['png', 'jpg'], optional: true, doc: 'files only; default png' },
    resize: { kind: 'enum', values: ['long', 'pct', 'same'], optional: true, doc: 'long: the longest side in px (never larger); pct: a percent; same: exactly the size of the picture in like, its edges cut, never stretched; default the same size' },
    like: { kind: 'tpl', doc: 'same: one picture before it, "{s1.picture}"; a Screenshot\'s is its area on the screen; default the latest Screenshot' },
    px: { kind: 'number', data: true, min: 16, max: 10000, optional: true, doc: 'long: default 1920' },
    pct: { kind: 'number', data: true, min: 1, max: 400, optional: true, doc: 'pct: default 50' },
    quality: { kind: 'number', data: true, min: 1, max: 100, optional: true, doc: 'jpg: default 90' } } },
  note: { doc: 'The user\'s notes: add (default) puts what into a note (the selected text as a quote with its source, selected files as shortcuts, a step\'s text as lines, a screenshot\'s picture as an image) and shows it; open shows a note; close closes the note window.', fields: {
    do: { kind: 'enum', values: ['add', 'open', 'close'], optional: true, doc: 'add (default), open or close' },
    note: { kind: 'text', doc: 'current (default), new, or keep a note id the pill has' },
    what: { kind: 'tpl', doc: 'add: one datum, e.g. "{s1.answer}" or "{s1.picture}"; default the selection' },
    show: { kind: 'enum', values: ['sticky', 'panel', 'none'], optional: true, doc: 'sticky (default: by the cursor), panel (all notes), none (add without showing)' } } },
  // What it captures (capture: the active window or all screens) is set in Settings only: one more field would put
  // Gemini's schema with lanes over its limit
  screenshot: { top: true, doc: 'Takes a screenshot of the screen under the cursor (Rondell hides itself first) for the steps after it: an ai step with questions sends it to Jev, one without to its model.', fields: {} },
  readtext: { top: true, doc: 'The text in a picture (Windows OCR) as {s1.text}: the latest Screenshot\'s (take one before it; capture "region" in Settings lets the user drag one).', fields: {
    picture: { kind: 'enum', values: ['attached', 'copied'], optional: true, doc: 'attached: the attached image; copied: the copied one; default the latest Screenshot' } } },
  pickcolor: { top: true, doc: 'The user clicks a pixel on the screen; gives {s1.hex} (#RRGGBB), {s1.rgb}, {s1.hsl}.', fields: {} },
  // a box's thickness and corners are set in Settings only (Gemini's limit)
  box: { top: true, doc: 'Around a spot; Esc closes it.', fields: {
    where: { kind: 'tpl', need: true, doc: 'the spot: "{s2.spot}" of the find question before it' },
    color: { kind: 'text', doc: 'hex, e.g. #22aa55; default red' },
    stays: { kind: 'number', min: 0.5, max: 60, doc: 'seconds; default 5' },
    animation: { kind: 'enum', values: ['draw', 'fade', 'none'] } } },
  click: { top: true, fields: {
    where: { kind: 'tpl', need: true, doc: 'the spot: "{s2.spot}" of the find question before it' },
    part: { kind: 'enum', values: ['centre', 'left', 'right', 'top', 'bottom', 'topleft', 'topright', 'bottomleft', 'bottomright'] },
    button: { kind: 'enum', values: ['left', 'right', 'double'] },
    dx: { kind: 'text', doc: 'pixels to the right of that point (negative: left); default "0"' }, dy: { kind: 'text', doc: 'pixels down; default "0"' } } },
  paste: { fields: { text: { kind: 'tpl', def: '{result}' } } },
  copy: { fields: { text: { kind: 'tpl', def: '{result}' } } },
  notify: { fields: { text: { kind: 'tpl' } } },
  stop: { doc: 'Ends the whole pill, in a lane too.', fields: {} },
  // Its own player (step.player) is set in Settings only, as Screenshot's capture
  media: { top: true, doc: 'Its player or the default. Volume actions give level, mic gives muted (Yes/No).', fields: { action: { kind: 'enum', of: 'media' },
    amount: { kind: 'number', data: true, min: -100, max: 100, doc: 'volume: <0 down' },
    player: { kind: 'text', doc: '"spotify.exe", "system"' },
    device: { kind: 'text', optional: true, doc: 'output: leave "" (the next one)' } } },
  open: { fields: { url: { kind: 'tpl', need: true, doc: 'a web address starting with https://, or a link the template itself names: mailto:, ms-settings:, spotify: and other app links (never file: or a path); values are URL-encoded' } } },
  files: { top: true, doc: 'Finds files on this PC by name, folder and content (File search must be on, in Settings) and lists them under the prompt bar for the user to open. Ends the pill.', fields: {
    query: { kind: 'tpl', doc: 'what to look for; empty = what the user typed, else the selection' } } },
  ring: { top: true, doc: 'A folder: opens another ring\'s pills right at the cursor (for more pills than a ring holds). Ends the pill.', fields: { ring: { kind: 'enum', of: 'ringIds', need: true, doc: 'the ring to open (an id from Rings)' } } },
  bookmarks: { top: true, doc: 'Opens a folder of the user\'s browser bookmarks as a ring of its pages and folders, read from the browser each time. Ends the pill.', fields: {
    browser: { kind: 'text', doc: '"" (default) Windows\' default browser; "front" the browser in front; or a browser and profile the pill has, e.g. "chrome:Profile 1"' },
    folder: { kind: 'text', doc: 'bar (default, the bookmarks bar), other, mobile or menu (Firefox), then folder titles joined by /, e.g. "bar/Recipes"; in a title % is %25 and / is %2F' } } },
  clipboard: { top: true, doc: 'Shows the user\'s recent copies to search and paste one. Ends the pill.', fields: {
    show: { kind: 'enum', values: ['panel', 'ring'], optional: true, doc: 'panel (default: a searchable list), ring (a ring at the cursor)' } } },
  // run, api, actions: the builder adds the step and the user sets it up (a program, a request, a recording); an edit sends
  // back the open pill's "#1"… on the step that keeps its set-up (keepSetups)
  run: { doc: 'Starts a program or opens a file. A run step already brings a running program to the front, so "run X, or bring it to the front if it is running" is one plain run step, with no if or window steps. You cannot pick it: add the step with no fields but newCopy (the user picks the program or script).', fields: {
    setup: { kind: 'text', doc: 'only in an edit: send back the open pill\'s "#1"… on the step that keeps that program; leave it out on a new step' },
    newCopy: { kind: 'bool', omitFalse: true, doc: 'only when the request asks for a new window or another copy each time' } } },
  keys: { fields: { keys: { kind: 'text', need: 'fill', doc: 'keys to press: ^ Ctrl, ! Alt, + Shift, # Win, then a key or {Name}, e.g. "^c", "!{Tab}" or "{Enter}"' } } },
  wait: { top: true, fields: { ms: { kind: 'number', data: true, min: 0, max: 60000, doc: 'milliseconds; a reference is read in seconds' } } },
  api: { top: true, doc: 'A request to a web service (a REST API). You cannot write it: add the step with no fields (the user sets up the address, headers and body).', fields: {
    setup: { kind: 'text', doc: 'only in an edit: send back the open pill\'s "#1"… on the step that keeps that request; leave it out on a new step' } } },
  actions: { top: true, doc: 'Replays clicks, typing and scrolling the user records in an app. You cannot record: add the step with no fields (the user records it). Put open / run steps before it that get the page or app ready.', fields: {
    recording: { kind: 'text', doc: 'only in an edit: send back the open pill\'s "#1"… on the step that keeps that recording; leave it out on a new step' } } },
};

const VAR_DOCS = {
  selection: 'the selected text', prompt: 'what the user typed (pills with "input":"prompt")', clipboard: 'the clipboard before the press',
  result: 'the newest text an earlier step gave: an ai answer, a transform or readfile text, an ask choice or text, a set value', decision: 'Jev\'s answer (an older pill\'s check)', confidence: 'the confidence of Jev\'s answer, as text like 97% (an older pill\'s check)',
  link: 'the first http(s) URL in the selection, or the selection', date: 'today\'s date', time: 'the time, HH:MM', uuid: 'a new unique ID each run',
  files: 'the selected files\' paths, one per line', app: 'the name of the app in front, e.g. Spotify',
  scroll: 'a dial\'s turn: ± notches × notch',
};
// a step's id ("s" and a number, no leading zero) and a reference to one of its fields, {s2.x}
const STEP_ID = /^s([1-9]\d*)$/;
const REF_G = /\{(s[1-9]\d*)\.([A-Za-z0-9_]+)\}/g;
// an Ask AI's input that is a picture: the bar's ({picture}) or a Screenshot's
const PIC_INPUT = /^\{(picture|s[1-9]\d*\.picture)\}$/;
const KIND_A = { text: 'text', number: 'a number', yesno: 'a yes or no', picture: 'a picture', spot: 'a spot', file: 'a file' };
const PILL_MAX = 28;
const MAX_DEPTH = 3;   // levels of steps: the pill's, a lane's, a lane's lane (state.js MAX_DEPTH)
const KEY_RE = /\b(sk-[A-Za-z0-9_-]{16,}|AIza[0-9A-Za-z_-]{30,}|xai-[A-Za-z0-9]{20,})/;
// What the user types is checked wider (it must never leave the PC; findSecret adds keyShapes): the providers Rondell
// supports, a JWT, or a long token of letters mixed with digits that no request needs
const SECRET_RE = new RegExp(KEY_RE.source + '|\\b(gsk_|hf_|nvapi-|fw_|r8_|pplx-|ghp_|github_pat_|sk_live_|tgp_v1_)[A-Za-z0-9_-]{16,}|\\beyJ[A-Za-z0-9_-]{20,}\\.' +
  '|\\b(?=[A-Za-z0-9_-]{32,}\\b)(?=[A-Za-z0-9_-]*\\d)(?=[A-Za-z0-9_-]*[A-Za-z])[A-Za-z0-9_-]{32,}');

const clone = o => JSON.parse(JSON.stringify(o));
const isObj = v => !!v && typeof v === 'object' && !Array.isArray(v);
const str = v => (typeof v === 'string' ? v : typeof v === 'number' || typeof v === 'boolean' ? String(v) : null);

function guessKind(k, v) {
  if (k === 'model') return { kind: 'model' };
  if (typeof v === 'boolean') return { kind: 'bool' };
  if (typeof v === 'number') return { kind: 'number' };
  if (Array.isArray(v)) return { kind: 'list' };
  if (isObj(v)) return { kind: 'json' };
  return { kind: 'tpl' };
}
/* The fields of one step type: the spec here, merged with STEPS[type].agent, or guessed from its example */
function specFor(def) {
  // a STEPS entry's agent spec may be just its doc text
  const own = SPECS[def.type], extra = typeof def.agent === 'string' ? { doc: def.agent } : def.agent || {};
  const fields = {};
  if (own) Object.assign(fields, own.fields);
  else for (const k of Object.keys(def.example || {})) if (k !== 'type') fields[k] = guessKind(k, def.example[k]);
  Object.assign(fields, extra.fields || {});
  // a step that gives something has an id, for the references of the steps after it (only those: the schema's size)
  if (def.gives) fields.id = { kind: 'text', doc: 'its id, "s1"…' };
  return { doc: extra.doc || (own && own.doc) || '', fields };
}
const enumValues = (f, cat) => f.values || (cat.enums && cat.enums[f.of]) || [];
/* What a step gives (the catalog's def.gives, by its mode: '' the default one): [{key, kind, unit?}] */
const defOf = (st, cat) => (cat.steps || []).find(s => s.type === (st && st.type));
const decides = st => isObj(st) && st.type === 'ai' && Array.isArray(st.questions);
const SPOT_PARTS = ['cx', 'cy', 'left', 'top', 'right', 'bottom', 'width', 'height'];
/* An Ask AI's gives by its questions (steps.js askGives and qKeys, a hand copy: B10): a question's id and its _confidence
   (find: its spot, the spot's parts, _found); the one from before Ask AI (id "") the old keys, and a find's old place */
const askGives = st => st.questions.flatMap(q => {
  const id = isObj(q) && q.id ? q.id : '', conf = { key: id ? `${id}_confidence` : 'confidence', kind: 'number', unit: 'pct' };
  if (!isObj(q) || q.kind !== 'find') return [{ key: id || 'decision', kind: isObj(q) && ['sort', 'rate'].includes(q.kind) ? 'text' : 'yesno' }, conf];
  const k = id || 'spot';
  return [{ key: k, kind: 'spot' }, ...SPOT_PARTS.map(p => ({ key: `${k}_${p}`, kind: 'number' })), { key: id ? `${id}_found` : 'found', kind: 'yesno' }, conf,
    ...(id ? [] : ['x', 'y', 'width', 'height', 'left', 'top', 'right', 'bottom'].map(key => ({ key, kind: 'number' })))];
});
/* An API call's reply value's key from its path (core/engine's twin; tests/fixtures/api-call.json "keys"): lowercase, each
   other run of signs one _, cut to 40; none is f, a digit first gets f_; status and text are its own, a repeat takes _2, _3 */
function apiKeys(paths) {
  const taken = new Set(['status', 'text']);
  return (Array.isArray(paths) ? paths : []).map(p => {
    let k = String(p ?? '').toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_+|_+$/g, '').slice(0, 40).replace(/_+$/, '');
    k = !k ? 'f' : /^[0-9]/.test(k) ? 'f_' + k : k;
    let key = k;
    for (let n = 2; taken.has(key); n++) key = `${k}_${n}`;
    taken.add(key);
    return key;
  });
}
/* What never leaves the PC with an API call (sharing, exporting, the builder's prompt; the engine's twin,
   tests/fixtures/api-call.json "stripRule"): a value under a secret name, and any secret-looking value (a run of 20+
   of A-Z a-z 0-9 _ - with an uppercase letter, a lowercase one and a digit). blankApi(st) changes st and says if it did */
const SECRET_WORDS = new Set(['auth', 'authorization', 'key', 'apikey', 'token', 'secret', 'password', 'passwd', 'pwd', 'pass', 'pw', 'pin', 'login', 'cookie', 'session', 'appid', 'signature', 'sig', 'bearer', 'credential', 'credentials', 'jwt']);
const SECRET_JOINED = new Set(['apikey', 'accesstoken', 'authtoken', 'clientsecret', 'appkey', 'sessionid']);
// its words split at other signs and at a lowercase-to-uppercase change ("X-Api-Key", "apiKey", "client_secret")
const secretName = n => {
  const w = String(n).replace(/([a-z])([A-Z])/g, '$1 $2').toLowerCase().split(/[^a-z0-9]+/).filter(Boolean);
  return w.some(x => SECRET_WORDS.has(x)) || SECRET_JOINED.has(w.join(''));
};
const SECRET_RUN = /[A-Za-z0-9_-]{20,}/g;
const looksSecret = r => /[A-Z]/.test(r) && /[a-z]/.test(r) && /[0-9]/.test(r);
const dropSecrets = s => s.replace(SECRET_RUN, r => (looksSecret(r) ? '' : r));
// a saved key's reference, {key.github}: it carries no key
const KEY_REF = /\{key\.[a-z][a-z0-9_]*\}/;
// the methods the engine sends a body with (GET none)
const sendsBody = st => /^(POST|PUT|PATCH|DELETE)$/i.test(String(st.method || '').trim());
/* A key in a sent body (tests/fixtures/api-call.json "bodyKeys", the engine's twin): a model can be asked to hand it back
   rewritten, past the scrub, so a provider's own key (a provider id) never goes there, and a named key only when the
   address's host (any case, port aside) is no model host: a provider's or this PC's own (any of them reaches a local model).
   model: {ids, hosts}, by default the page's (base.js PROV_KEYS, KEY_PROVS, PROV_HOST); with none (Node) every body key is
   refused. A host from data ({s1.url}) isn't judged here */
const THIS_PC = ['127.0.0.1', 'localhost', '::1'];
const pageModel = () => (typeof PROV_HOST === 'object' && typeof PROV_KEYS === 'object' && typeof KEY_PROVS === 'object'
  ? { ids: [...PROV_KEYS, ...KEY_PROVS], hosts: Object.values(PROV_HOST) } : null);
function bodyKeyRefused(name, url, model = pageModel()) {
  if (!model || model.ids.includes(name)) return true;
  // (a trailing dot names the same host)
  const host = urlHost(url).replace(/:\d*$/, '').replace(/^\[(.*)\]$/, '$1').replace(/\.$/, '');
  return !host.includes('{') && (THIS_PC.includes(host) || model.hosts.includes(host));
}
const keyInBody = (st, model) => sendsBody(st) && [...String(st.body || '').matchAll(/\{key\.([a-z][a-z0-9_]*)\}/g)].some(m => bodyKeyRefused(m[1], st.url, model));
// a secret-named value holding one keeps its references, its leading spaces, an auth word at its start (with the spaces
// after it) and every sign; its other letters and digits go ("Basic {key.u}:hunter2" → "Basic {key.u}:")
const SCHEME = /^\s*(?:(?:bearer|basic|token|bot|key|apikey|digest)\s+)?/i;
// (in a JSON string a backslash escape is one unit: \" \\ \/ stay, \n \t \u… go whole, so the share stays valid JSON)
const keepRefs = (v, json) => { const head = SCHEME.exec(v)[0]; return head + v.slice(head.length).split(/(\{key\.[a-z][a-z0-9_]*\})/).map((x, i) => (i % 2 ? x
  : x.replace(json ? /\\[^]|[A-Za-z0-9]/g : /[A-Za-z0-9]/g, m => (m.length === 2 && !/[A-Za-z0-9]/.test(m[1]) ? m : '')))).join(''); };
// "name<sep>value" with a secret name keeps "name<sep>" (and a reference's part, keepRefs)
const blankPair = (part, sep) => {
  const i = part.indexOf(sep);
  if (!(i > 0 && secretName(part.slice(0, i)))) return part;
  const v = part.slice(i + 1);
  return part.slice(0, i + 1) + (KEY_REF.test(v) ? keepRefs(v) : '');
};
// a JSON text's string values, each through fn(key, value) (raw, escapes kept), the rest as written, read string by string
function jsonValues(s, fn) {
  const end = at => { let j = at + 1; while (j < s.length && s[j] !== '"') j += s[j] === '\\' ? 2 : 1; return j; };
  const ws = j => { while (/\s/.test(s[j] || '')) j++; return j; };
  let out = '', i = 0;
  while (i < s.length) {
    if (s[i] !== '"') { out += s[i++]; continue; }
    const e = end(i), key = s.slice(i + 1, e);
    out += s.slice(i, e + 1); i = e + 1;
    let j = ws(i);
    if (s[j] !== ':') continue;
    j = ws(j + 1);
    if (s[j] !== '"') continue;
    const ve = end(j);
    out += s.slice(i, j + 1) + fn(key, s.slice(j + 1, ve)) + s.slice(ve, ve + 1);
    i = ve + 1;
  }
  return out;
}
const isJson = b => /^\s*[{[]/.test(b);
// a header line with a secret name (the one before the first colon, may be empty) or a secret-looking value keeps "Name:"
// (a value holding a key's reference: keepRefs under a secret name, else all of it)
const blankLine = l => {
  const i = l.indexOf(':');
  if (i < 0) return l;
  const v = l.slice(i + 1), secret = secretName(l.slice(0, i));
  if (KEY_REF.test(v)) return secret ? l.slice(0, i + 1) + keepRefs(v) : l;
  return secret || (v.match(SECRET_RUN) || []).some(looksSecret) ? l.slice(0, i + 1) : l;
};
const blankQuery = u => u.replace(/\?([^#]*)/, (all, q) => '?' + q.split('&').map(x => blankPair(x, '=')).join('&'));
const blankBody = b => (isJson(b) ? jsonValues(b, (k, v) => (!secretName(k) ? v : KEY_REF.test(v) ? keepRefs(v, true) : '')) : b.split('&').map(x => blankPair(x, '=')).join('&'));
function blankApi(st) {
  if (!isObj(st) || st.type !== 'api') return false;
  const was = JSON.stringify(st);
  if (typeof st.headers === 'string') st.headers = st.headers.split('\n').map(blankLine).join('\n');
  if (typeof st.url === 'string') st.url = dropSecrets(blankQuery(st.url));
  if (typeof st.body === 'string') st.body = dropSecrets(blankBody(st.body));
  return JSON.stringify(st) !== was;
}
// every step with every lane any step holds (an Ask AI's inactive ones too), 3 levels, as sharing and exporting walk them
const laneWalk = (list, depth = 1) => (Array.isArray(list) ? list : []).flatMap(s => [s, ...(isObj(s) && depth < MAX_DEPTH ? [...laneWalk(s.yesSteps, depth + 1), ...laneWalk(s.noSteps, depth + 1)] : [])]);
const blankApis = steps => laneWalk(steps).map(blankApi).some(Boolean);
// a picked note's title is the note's first line: it stays on this PC (N71; settings.rs strip_export's twin)
const dropNoteTitles = steps => laneWalk(steps).filter(isObj).forEach(s => { delete s.noteTitle; });
// a password in a link: https://bob:pass@host keeps its host, and any scheme's user with no password stays (ssh://git@host). A
// browser takes https:bob@host too. Variables carry none
const dropLogin = s => s.replace(/\b(https?:[\\/]*|[a-z][a-z0-9+.-]*:\/\/)([^\s/\\?#"'<>]+)@/gi, (all, head, who) => (/^(\{[^{}]*\}|:)*$/.test(who) || (!/^https?:/i.test(head) && !who.includes(':')) ? all : head));
const varsIn = v => (v.match(/\{[^{}]*\}/g) || []).join('');
/* A short secret by the name in front of it, in free text: ?token=abc, --password=abc, --token abc, "Authorization: Bearer abc"
   keep the name and any variable. Its value is read only for a secret name, and what follows any other may be one (?next=x?token=y).
   In words (a Paste, a prompt) a name needs more: `login: check this` and `key=value pairs` are plain language */
const AUTH_WORD = /(?:bearer|basic|token|bot|digest)\s/iy;
function blankNamed(s, words) {
  // (a host isn't a name: https://login.example.com:8443. A flag's value runs to the space, a Cookie header's to the quote that opened it or its line's end)
  const named = /(?<![\w.-])(--?)?([A-Za-z][\w.-]*)(["']?\s*[=:]\s*|\s+(?!-))/g, value = /((?:bearer|basic|token|bot|digest)\s+)?("[^"]*"|'[^']*'|[^\s"'&;#]*)/iy;
  const flagValue = /((?:bearer|basic|token|bot|digest)\s+)?("[^"]*"|'[^']*'|[^\s"']*)/iy;
  const headerValue = q => (q === '"' ? /()([^"\r\n]*)/y : q === "'" ? /()([^'\r\n]*)/y : /()([^\r\n]*)/y);
  let out = '', at = 0, m;
  while ((m = named.exec(s))) {
    const [, dash = '', name, sep] = m;
    const flag = dash || (!words && s[m.index - 1] === '/' && !name.includes('.') && /^[\s"']?$/.test(s.slice(Math.max(0, m.index - 2), m.index - 1)));   // (/pass abc, not C:/pass)
    AUTH_WORD.lastIndex = named.lastIndex;
    // (a bare key is a form as often as a secret, and a pasted key has its shape: stripKeys)
    const plain = words && !flag && (/=|^["']/.test(sep) ? name.toLowerCase() === 'key' && !/[?&]/.test(s[m.index - 1] ?? '') : !AUTH_WORD.test(s));
    const host = s.slice(Math.max(0, m.index - 2), m.index) === '//' && !sep.includes('=');
    if (plain || host || !secretName(name) || /[-_.](file|path|dir)$/i.test(name) || (!flag && !/[=:]/.test(sep))) { named.lastIndex = m.index + dash.length + name.length; continue; }
    const read = flag ? flagValue : !words && /^(set-)?cookie$/i.test(name) && sep.includes(':') ? headerValue(s[m.index - 1]) : value;
    read.lastIndex = named.lastIndex;
    const [all, word = '', v] = read.exec(s), q = /^["']/.test(v) ? v[0] : '';
    out += s.slice(at, named.lastIndex) + word + q + varsIn(v) + q;
    at = named.lastIndex += all.length;
  }
  return out + s.slice(at);
}
/* What a Copy as text also leaves here: a password in a link anywhere in the pill, and a short token by its name in an Open's
   link, a Run's command and arguments, a Set's value (the rest of a value whose Set has a secret name), and the words a pill
   writes out: a Text step, a Paste, a Copy, an Ask AI. Only for what's shared:
   the builder hands back what it's shown, and an edit would lose these. Says if it removed any */
function blankShared(pill) {
  const was = JSON.stringify(pill);
  const logins = o => { for (const k of Object.keys(o)) { if (typeof o[k] === 'string') o[k] = dropLogin(o[k]); else if (o[k] && typeof o[k] === 'object') logins(o[k]); } };
  logins(pill);
  const text = (o, k, fn) => { if (typeof o[k] === 'string') o[k] = fn(o[k]); };
  for (const st of laneWalk(pill.steps)) {
    if (st?.type === 'open') text(st, 'url', blankNamed);
    if (st?.type === 'run') { text(st, 'command', blankNamed); text(st, 'args', blankNamed); }
    if (st?.type === 'set') text(st, 'value', secretName(st.name) ? v => SCHEME.exec(v)[0] + varsIn(v) : blankNamed);
    for (const k of { transform: ['text', 'with'], paste: ['text'], copy: ['text'], ai: ['message', 'instruction', 'input'] }[st?.type] || []) text(st, k, v => blankNamed(v, true));
  }
  return JSON.stringify(pill) !== was;
}
/* What looks like a pasted key (pure::key_shapes' twin, one rule: tests/fixtures/key-shapes.json "rule", T45): each
   key-shaped token as [start, end], in order. Tokens are runs of A-Z a-z 0-9 _ - (a JWT takes its two dots) */
const KEY_PREFIXES = ['sk-', 'sk_live_', 'sk_test_', 'rk_live_', 'xai-', 'gsk_', 'hf_', 'nvapi-', 'fw_', 'r8_', 'pplx-', 'ghp_', 'gho_', 'ghu_', 'ghs_', 'ghr_',
  'github_pat_', 'glpat-', 'xoxb-', 'xoxp-', 'xoxa-', 'xoxs-', 'xapp-', 'tgp_v1_', 'AIza'];
const KEY_TOKEN = /eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}|[A-Za-z0-9_-]+/g;
function keyShapes(text) {
  return keyTokens(text).map(([a, b]) => [a, b]);
}
// keyShapes with each token's third item: true when only its long mixed run makes it one (a key, or an id: a playlist's, a
// document's), not a prefix, a JWT, Bearer, an AWS key or hex given to a secret name
function keyTokens(text) {
  const t = String(text ?? ''), out = [];
  for (const m of t.matchAll(KEY_TOKEN)) {
    const s = m[0], at = m.index;
    const sure = s.includes('.')   // a JWT
      || KEY_PREFIXES.some(p => s.startsWith(p) && s.length - p.length >= 16)
      || (s.length >= 20 && bearerBefore(t, at))
      || /^(AKIA|ASIA)[A-Z0-9]{16}$/.test(s)   // an AWS access key
      || (s.length >= 32 && /^[0-9a-fA-F]+$/.test(s) && hexAssigned(t, at));
    if (sure || (s.length >= 20 && /[A-Z]/.test(s) && /[a-z]/.test(s) && /\d/.test(s))
      || (s.length >= 32 && !/[A-Z]/.test(s) && /\d/.test(s) && /[a-z]/.test(s) && !/^[0-9a-f-]+$/.test(s))) out.push([at, at + s.length, !sure]);
  }
  return out;
}
// A reply's keys (N60): every key shape but a long mixed run inside an http(s) link, which is an id there; tokens and links
// both run in order, so one pass. A link ends at a quote too: the repair request quotes the reply's JSON as it came
function replyKeys(text) {
  const t = String(text ?? ''), links = [...t.matchAll(/https?:\/\/[^\s"'<>]+/gi)].map(m => [m.index, m.index + m[0].length]);
  let j = 0;
  return keyTokens(t).filter(([a, b, idLike]) => {
    while (j < links.length && links[j][1] < b) j++;
    return !(idLike && j < links.length && links[j][0] <= a);
  }).map(([a, b]) => [a, b]);
}
// (both scan back from the token, as pure.rs does: a regex over all the text before each token is quadratic)
// back from i over the chars f takes: the run's start
const backOver = (t, i, f) => { while (i > 0 && f(t[i - 1])) i--; return i; };
const isBlank = c => c === ' ' || c === '\t', isTok = c => /[A-Za-z0-9_-]/.test(c);
// "Bearer" (any case) and one or more spaces right before
const bearerBefore = (t, at) => { const b = backOver(t, at, c => c === ' '); return b < at && b >= 6 && /^bearer$/i.test(t.slice(b - 6, b)); };
// hex right after a secret name it's assigned to: NAME=, NAME:, "NAME": ", or an option --NAME (pure::secret_assigned)
function hexAssigned(t, at) {
  const named = (a, b) => b > a && secretName(t.slice(a, b));
  const i = backOver(t, at - (t[at - 1] === '"' ? 1 : 0), isBlank);
  if (t[i - 1] === '=' || t[i - 1] === ':') {
    let j = backOver(t, i - 1, isBlank);
    if (t[j - 1] === '"') j--;
    if (named(backOver(t, j, isTok), j)) return true;
  }
  const s = backOver(t, at, isBlank), o = backOver(t, s, isTok);
  if (s === at || (o > 0 && !isBlank(t[o - 1]))) return false;
  const d = t.startsWith('--', o) ? 2 : t[o] === '-' ? 1 : 0;
  return d > 0 && named(o + d, s);
}
const stripKeyShapes = text => keyShapes(text).reverse().reduce((t, [a, b]) => t.slice(0, a) + t.slice(b), String(text ?? ''));
/* Sharing, exporting and the builder's prompt (settings.rs shapes' twin): every string anywhere in a step (its questions,
   recordings, lists, any object; its lanes are steps of their own), lanes to 3 levels (an Ask AI's inactive ones too),
   loses its key-shaped values; picture data (a step's pics, what follows ";base64," in a whole "data:image/…;base64,…":
   base64 full of long mixed runs) stays whole, the options before it don't; says if it removed any */
const PICTURE_HEAD = /^data:image\/[\w.+;=-]+;base64,(?=[A-Za-z0-9+/=]*$)/;
function stripKeys(steps) {
  let any = false;
  const shapes = (o, k) => {
    const v = o[k];
    if (typeof v === 'string') { const head = PICTURE_HEAD.exec(v)?.[0], s = head ? stripKeyShapes(head) + v.slice(head.length) : stripKeyShapes(v); if (s !== v) { o[k] = s; any = true; } }
    else if (Array.isArray(v)) v.forEach((x, i) => shapes(v, i));
    else if (isObj(v)) Object.keys(v).forEach(j => shapes(v, j));
  };
  for (const st of laneWalk(steps)) if (isObj(st)) for (const k of Object.keys(st)) if (k !== 'yesSteps' && k !== 'noSteps' && k !== 'pics') shapes(st, k);
  return any;
}
/* An edit's reply: the model saw the open pill's API calls blanked (shown). Per address, header list and body: one it sent
   back as it saw it is the user's own again; a changed one gets back what was blanked by name (a header line, a query or
   form value, a JSON value by its key); when the user's had more blanked than names can put back (a key in the path, a
   key-like run in free text), the user's own stays whole and the model's change to it is dropped (losing an edit beats
   losing a key). An address on another host gets nothing back: a key never follows it (needsFill flags the blanks).
   Steps match by id, else in order when there are as many */
const urlHost = u => String(u ?? '').trim().replace(/^https?:\/\//i, '').split(/[/?#\\]/)[0].replace(/^.*@/, '').toLowerCase();
function keepApiSecrets(before, after) {
  const was = laneWalk(before).filter(s => isObj(s) && s.type === 'api'), now = laneWalk(after).filter(s => isObj(s) && s.type === 'api');
  // the user's parts the model saw blanked, by name (lowercased for headers), in order; back: each one blanked in text
  // (a "name<sep>" part, or "" under the key) gets its own again
  const pairs = (sep, low) => {
    const name = x => { const n = x.slice(0, x.indexOf(sep)); return low ? n.trim().toLowerCase() : n; };
    return {
      hidden: (own, seen) => { const m = new Map(); own.forEach((x, i) => { if (seen[i] !== x && x.includes(sep)) m.set(name(x), [...(m.get(name(x)) || []), x]); }); return m; },
      back: (parts, m) => parts.map(x => { const k = x.includes(sep) && x.slice(x.indexOf(sep) + 1).trim() === '' ? name(x) : null; return k != null && (m.get(k) || []).length ? m.get(k).shift() : x; }),
    };
  };
  const H = pairs(':', true), Q = pairs('=', false);
  const qParts = u => { const m = /\?([^#]*)/.exec(u); return m ? m[1].split('&') : []; };
  const restore = {
    headers: (got, own, seen) => { const m = H.hidden(own.split('\n'), seen.split('\n')); return H.back(got.split('\n'), m).join('\n'); },
    url: (got, own, seen) => { const m = Q.hidden(qParts(own), qParts(seen)); return got.replace(/\?([^#]*)/, (all, q) => '?' + Q.back(q.split('&'), m).join('&')); },
    body: (got, own, seen) => {
      if (!isJson(own)) { const m = Q.hidden(own.split('&'), seen.split('&')); return isJson(got) ? got : Q.back(got.split('&'), m).join('&'); }
      const m = new Map();
      jsonValues(own, (k, v) => { if (secretName(k) && v !== '') m.set(k, [...(m.get(k) || []), v]); return v; });
      return isJson(got) ? jsonValues(got, (k, v) => (v === '' && (m.get(k) || []).length ? m.get(k).shift() : v)) : got;
    },
  };
  now.forEach((s, i) => {
    const b = was.find(x => x.id && x.id === s.id) || (now.length === was.length ? was[i] : null);
    if (!b || (typeof b.url === 'string' && urlHost(s.url) !== urlHost(b.url))) return;
    const seen = clone(b);
    blankApi(seen);
    for (const k of ['url', 'headers', 'body']) {
      const own = b[k], got = s[k];
      if (typeof own !== 'string' || own === seen[k]) continue;   // nothing of the user's was blanked
      if (got === seen[k] || restore[k](seen[k], own, seen[k]) !== own) s[k] = own;   // as it saw it, or not all of it can go back by name
      else if (typeof got === 'string') s[k] = restore[k](got, own, seen[k]);
    }
  });
  // key-shaped values anywhere (shown strips them): a field of the user's that held one is the user's whole again, as the
  // model saw it or changed (an API call's address, headers and body only on the same host)
  const wasAll = laneWalk(before).filter(isObj), nowAll = laneWalk(after).filter(isObj);
  nowAll.forEach((s, i) => {
    const b = wasAll.find(x => x.id && x.id === s.id && x.type === s.type) || (nowAll.length === wasAll.length && wasAll[i].type === s.type ? wasAll[i] : null);
    if (!b) return;
    const moved = s.type === 'api' && typeof b.url === 'string' && urlHost(s.url) !== urlHost(b.url);
    for (const k of Object.keys(b)) {
      if (k === 'yesSteps' || k === 'noSteps' || !(k in s) || (moved && ['url', 'headers', 'body'].includes(k))) continue;
      // (unless every one is back already: an API call's by name, above)
      const own = JSON.stringify(b[k]), got = JSON.stringify(s[k]);
      if (keyShapes(own).some(([x, y]) => !got.includes(own.slice(x, y)))) s[k] = clone(b[k]);
    }
  });
  return after;
}
/* What a writing Ask AI's model makes beside its answer (steps.js aiMade, a hand copy: B10; cat.makes: the page's S.makes, its
   rule in generate.rs): picture, or file for anything else */
const aiMade = (st, cat) => (((cat && cat.makes) || {})[st.model] || {}).outs?.map(o => ({ key: o === 'picture' ? 'picture' : 'file', kind: o === 'picture' ? 'picture' : 'file' })) || [];
const makesPicture = (st, cat) => st.type === 'ai' && aiMade(st, cat).some(f => f.kind === 'picture');
// a picture's reference alone, or an Ask AI's answer after a model that makes one. byId: the steps before it
const pictureRef = (text, cat, byId) => {
  const t = String(text || '').trim(), m = /^\{(s[1-9]\d*)\.(picture|answer)\}$/.exec(t);
  return t === '{picture}' || (!!m && (m[2] === 'picture' || (byId.has(m[1]) && makesPicture(byId.get(m[1]), cat))));
};
/* A text that is one picture alone (steps.js loneDatum, convertPicture, a hand copy: B10; the engine's lone): a pictureRef,
   or {result} after a model that makes one or a Convert of a picture. before: the steps before it, as known. One pass: a
   Convert of {result} changes nothing (it carries the picture on, or sets none) */
function lonePicture(text, cat, before = []) {
  const byId = new Map();
  let result = false;
  for (const s of before) {
    if (givesResult(s)) result = makesPicture(s, cat);
    else if (s.type === 'convert' && pictureRef(s.files, cat, byId)) result = true;
    if (!byId.has(s.id)) byId.set(s.id, s);
  }
  return String(text || '').trim() === '{result}' ? result : pictureRef(text, cat, byId);
}
function givesOf(st, cat, before) {
  if (decides(st)) return askGives(st);
  const g = (defOf(st, cat) || {}).gives, base = (g && (g[st.mode] || g[''])) || [];
  // (the catalog's are the default model's, which may make something: by this step's own model)
  if (isObj(st) && st.type === 'ai') return [...aiMade(st, cat), ...base.filter(f => f.key === 'answer')];
  if (isObj(st) && st.type === 'convert' && lonePicture(st.files, cat, before)) return [{ key: 'picture', kind: 'picture' }];
  return isObj(st) && st.type === 'api' ? base.concat(apiKeys(st.fields).map(key => ({ key, kind: 'text' }))) : base;
}
// "Gives: x, y, width, height (number, screen px), …": its fields, the ones of one kind and unit together
function givesText(def) {
  const word = f => f.kind + (f.unit === 'px' ? ', screen px' : f.unit === 'pic' ? ', 0-1 of the image' : f.unit === 'pct' ? ', percent 0-100' : '');
  const one = list => list.reduce((out, f) => { const w = word(f), last = out[out.length - 1]; if (last && last.w === w) last.keys.push(f.key); else out.push({ w, keys: [f.key] }); return out; }, [])
    .map(x => `${x.keys.join(', ')} (${x.w})`).join(', ');
  const g = def.gives || {}, modes = Object.keys(g);
  return modes.map(md => (modes.length > 1 ? (md ? `mode ${md}: ` : 'other modes: ') : '') + one(g[md])).join('; ');
}

function fieldText(name, f, cat, ex) {
  let t = name;
  if (f.kind === 'model') t += ': model id';
  else if (f.kind === 'bool') t += ': true/false';
  else if (f.kind === 'enum') t += ': ' + enumValues(f, cat).join('|');
  else if (f.kind === 'number') t += ': number' + (f.max != null ? ` ${f.min || 0}-${f.max}` : '') + (f.data ? ' or {…}' : '');
  else if (f.kind === 'steps') t += ': array of steps';
  else if (f.kind === 'list' || f.kind === 'questions' || f.kind === 'conds') t += ': array';
  else if (f.kind === 'json' || f.kind === 'criteria') t += ': object';
  const d = f.def != null ? f.def : (f.kind === 'tpl' && ex && typeof ex[name] === 'string' && ex[name].startsWith('{') ? ex[name] : null);
  const bits = [f.doc, d ? `default "${d}"` : ''].filter(Boolean);
  return bits.length ? `${t} (${bits.join('; ')})` : t;
}

/* A step's fields in its schema's order (type, then its spec's), lanes too. Gemini writes properties only in that order, so
   an example or open pill that starts with a later field ("panel", "id") teaches it to skip the ones before it */
function inOrder(st, cat) {
  if (!isObj(st)) return st;
  const def = defOf(st, cat), o = {};
  for (const k of ['type', ...(def ? Object.keys(specFor(def).fields) : []), ...Object.keys(st)]) {
    if (!(k in st) || k in o) continue;
    o[k] = Array.isArray(st[k]) && st[k].some(x => isObj(x) && x.type) ? st[k].map(x => inOrder(x, cat)) : st[k];
  }
  return o;
}
/* Recipes as examples: the first of each combination of step types, so the prompt stays short */
function examples(cat) {
  const seen = new Set(), out = [];
  for (const r of cat.recipes || []) {
    // empty fields teach nothing: leave them out, with the ones the reply can't send (an id on a step that gives nothing, a
    // setting made in Settings only), and skip recipes that are only placeholders (Run a program…)
    const sendable = s => { const def = defOf(s, cat); return def ? Object.keys(specFor(def).fields).concat('type') : Object.keys(s); };
    // (a writing step's model is left out, as the reply should: the default model)
    const steps = ((r.pill && r.pill.steps) || []).map(s => { const o = {}, ok = sendable(s); for (const k in s) if (s[k] !== '' && ok.includes(k) && !(k === 'model' && s[k] !== 'jev')) o[k] = k === 'input' ? lookText(s[k]) : s[k]; return inOrder(o, cat); });
    // (a spoken Input is its own combination: what you type and what you say teach different pills)
    const sig = JSON.stringify(steps, (k, v) => (/^(|\d+|type|listen|yesSteps|noSteps)$/.test(k) ? v : undefined));
    const hollow = steps.some(s => Object.keys(s).length === 1 && Object.keys(SPECS[s.type] ? SPECS[s.type].fields : {}).length);
    if (!steps.length || hollow || seen.has(sig)) continue;
    seen.add(sig);
    const p = { label: r.pill.label, steps, ...(r.pill.input === 'prompt' ? { input: 'prompt', hint: r.pill.hint || '' } : {}) };
    out.push(`${r.title}: ${JSON.stringify(p)}`);
  }
  // one branching pill, unless a recipe already showed one
  const has = t => (cat.steps || []).some(s => s.type === t);
  if (has('if') && has('open') && has('ai') && !out.some(e => e.includes('"yesSteps"'))) {
    out.push('Link or summary: ' + JSON.stringify({ label: 'Grab', steps: [inOrder({ type: 'if', source: 'selection', test: 'link',
      yesSteps: [{ type: 'open', url: '{link}' }], noSteps: [{ type: 'ai', panel: true, message: 'Summarize this in a few short bullet points:\n{selection}', web: false }] }, cat)] }));
  }
  // a part no step does: the unfilled step the user sets up, and the note saying so
  if (has('run')) out.push('No step prints: ' + JSON.stringify({ action: 'create', pill: { label: 'Print', steps: [{ type: 'run' }] } }));
  return out;
}

/* The system prompt in two parts: what stays the same for a model and ring kind (cached by the provider as a prefix),
   then what changes per request (default model, rings, the open pill) */
const systemParts = cat => [stablePart(cat), requestPart(cat)];
function stablePart(cat) {
  const L = [];
  L.push('You build pills for Rondell, a Windows app. The user selects text, a link or files (or nothing) and holds a hotkey: a ring of pills opens around the cursor, the matching ring per its rules. Choosing a pill runs its steps in order.');
  L.push('');
  L.push('Reply with ONE JSON object and nothing else:');
  L.push('{"action":"create"|"edit","pill":{"label":"…","steps":[…],"input":"prompt","hint":"…","icon":"…","iconOnly":true,"showIf":{…}},"note":"…"}');
  L.push('Ask only when nothing sensible can be built from the request: {"action":"ask","question":"…"}. Otherwise build your best guess and say what you assumed in note.');
  L.push('');
  L.push('Rules:');
  L.push('- Use only the step types and fields below. Leave out fields you don\'t need, or send "" or null: they get their defaults.');
  L.push('- model: leave it out (the default); a model id below only if the user names it. Never pick one or mention models in note.');
  L.push('- Prefer the fewest steps. label: 1-2 words, at most ' + PILL_MAX + ' characters.');
  // a part no step does (N92): an unfilled step for the user to set up, never a refusal, a question or a dropped part
  const gapSteps = ['api', 'actions', 'run'].filter(t => (cat.steps || []).some(s => s.type === t));
  if (gapSteps.length) L.push('- A part no step can do (send an email with files, download a video, post to a service, work an app): still build the pill, with one unfilled step where that part goes, whichever fits: '
    + [gapSteps.includes('api') && 'api (the user sets up the request)', gapSteps.includes('actions') && 'actions (the user records the clicks in an app)', gapSteps.includes('run') && 'run (the user picks a program or script)'].filter(Boolean).join(', ')
    + ', each with no fields. Never write a request, program or script yourself, never leave that part out or ask about it.');
  if ((cat.steps || []).some(s => s.type === 'if')) L.push('- "Do X if …, otherwise Y": one if step with X in yesSteps and Y in noSteps. Steps nest ' + MAX_DEPTH + ' levels deep at most.');
  if ((cat.steps || []).some(s => s.type === 'ai') && (cat.steps || []).some(s => s.type === 'if')) L.push('- "Answer yes/no questions quickly before asking the AI": an ai step "quick":true with yesno questions, an if on its answers (yesSteps: a notify of the answer, then a stop), then an ai step with "panel":true.');
  L.push('- "input":"prompt" makes the pill ask the user to type first ({prompt}); hint is the placeholder. Omit both otherwise.');
  // speech is Rondell's own voice input (an Input step that listens): no service to name, no key to ask for
  if ((cat.steps || []).some(s => s.type === 'ask')) L.push('- Speech (transcribe, dictate, "what I say", by voice; no video, link or file named): Rondell hears it on this PC, nothing to set up. Start with {"type":"ask","mode":"type","question":"Say it","listen":true,"id":"s1"}; what was said is {s1.text} for the steps after it (no "input":"prompt"), e.g. {"type":"ai","message":"Summarize this:\\n{s1.text}","panel":true,"web":false}. A video\'s or a file\'s sound is a part no step does.');
  L.push('- "runsOn":"scroll" ("notch":5) a dial: the wheel over it in the ring runs its steps with {scroll}; "click": a pill again; omit to keep.');
  L.push('- icon: omit it (the pill gets its model\'s logo or its step\'s icon), or an Iconoir icon name when the user wants one: play, pause, skip-next, sound-high, globe, mail, translate, search, download, page, clock, star, heart, code, music-double-note… "iconOnly":true shows only the icon in the ring (only when asked).');
  L.push('- apps: only when the user wants the pill in some programs only: ["outlook.exe","code.exe"] (exe file names). Omit it otherwise.');
  L.push('- showIf: only when the user wants the pill to appear just for some text: {"test":"link"|"email"|"number"} or {"test":"contains"|"not-contains","values":["…"]} or {"test":"regex","pattern":"…"} (PCRE) or {"test":"longer"|"shorter"|"above"|"below"|"equals","n":100}; with "source": "clipboard" or "title" (window title) the same tests, "panel" (open|closed), "app" (is|is-not, "apps":["excel.exe"]), "site" (is|is-not, "sites":["youtube.com"]), "time" (weekday, "days":["mon"]; between, "from":"08:00","to":"17:00"). Omit it otherwise.');
  L.push('- at, under (only when asked): the mouse in a screen corner or at an edge {"area":"corner","corner":"top-left"} / {"area":"edge","edge":"top"}; over {"what":"taskbar"|"desktop"|"titlebar"} or {"what":"app","apps":["notepad.exe"]}.');
  L.push('- A follow-up refines your last reply: send the whole pill again.');
  L.push('- Never put API keys, passwords or personal data in a pill.');
  L.push('- note: one short sentence for an assumption you made or something you could not do; never what a step still needs (the step shows that), never a key, account, setting or install to set up (Rondell knows what it needs); omit otherwise.');
  L.push('- In question and note, say "action" where this prompt says "step": the user knows steps as actions.');
  L.push('- "edit" only when an open pill is shown at the end: return the whole changed pill (every step), keeping what the user didn\'t ask to change. Otherwise, or if they ask for a new pill, use "create".');
  L.push('- In an edit, leave out icon, iconOnly, showIf, apps, at and under to keep them; to remove one send "icon":"auto", "iconOnly":false, "showIf":{"test":"always"}, "apps":[], "at":{"area":"anywhere"} or "under":{"what":"anything"}. When only the name or these change, leave out steps: the open pill\'s steps stay as they are.');
  L.push('');
  L.push('Text fields are templates with these variables (unknown names stay as written):');
  for (const v of cat.vars || []) L.push(`{${v.name}}: ${VAR_DOCS[v.name] || v.label}`);
  if ((cat.steps || []).some(d => d.gives)) {
    L.push('A step with Gives has an "id": "s1", "s2"… (unique in the pill; keep the open pill\'s ids; a new step takes the lowest unused number). A later step uses a field it gives as {s2.x} (step s2\'s x) in a text field: only a step before it, not one inside an earlier step\'s lane; a picture or file goes in no text but alone in paste, copy, savefile or note; a picture in an ai step\'s input.');
  }
  if ((cat.steps || []).some(d => d.type === 'box' || d.type === 'click')) {
    L.push('A find question gives the spot where it found the thing on the screen. A box or click step takes it whole as "where": "{s2.spot}" of the nearest find question before it; never write X/Y numbers.');
  }
  if ((cat.steps || []).some(d => SPECS[d.type] && Object.values(SPECS[d.type].fields || {}).some(f => f.data))) L.push('A number field "or {…}" may be one variable ("{prompt}"): its first number counts.');
  L.push('');
  L.push('Steps (type: what it does. fields):');
  for (const def of cat.steps) {
    const sp = specFor(def);
    const fs = Object.keys(sp.fields).map(k => fieldText(k, sp.fields[k], cat, def.example));
    const top = SPECS[def.type] && SPECS[def.type].top ? ' Not in a lane.' : '';
    L.push(`- ${def.type}: ${String(def.title || '').replace(/[.…]+$/, '')}. ${def.desc || ''}${sp.doc ? ' ' + sp.doc : ''}${top}${fs.length ? ' Fields: ' + fs.join('; ') : ' No fields.'}${def.gives ? ' Gives: ' + givesText(def) + '.' : ''}`.replace(/\s+/g, ' '));
  }
  L.push('');
  L.push('Models (id: name, provider model):');
  for (const m of cat.models || []) L.push(`- ${m.id}: ${m.name}, ${m.provider} ${m.model || ''}`.trim());
  if (!(cat.models || []).length) L.push('- none: leave model fields out and say so in note.');
  const ex = examples(cat);
  if (ex.length) { L.push(''); L.push('Examples:'); L.push(...ex); }
  return L.join('\n');
}
// volatile: kept after the stable part so the prefix stays the same between requests
function requestPart(cat) {
  const V = [];
  V.push('This request:');
  V.push('Default model: ' + (cat.defaultModel || 'none') + '.');
  V.push('Rings (a ring opens on the first rule that matches: ' + (cat.rules || []).map(r => r.value).join(', ') + '):');
  for (const g of cat.rings || []) {
    const when = g.when.concat((g.keys || []).map(k => 'keys ' + k), g.gesture ? ['its mouse gesture'] : []);
    V.push(`- ${g.name} (${g.id}): opens when ${when.join(' or ') || 'never'}; pills: ${g.pills.join(', ') || 'none'}${g.current ? ' <- current ring, new pills go here' : ''}`);
  }
  if (cat.kind === 'empty') V.push('The current ring opens when nothing is selected: work on {prompt} with "input":"prompt", not {selection}.');
  if (cat.pill) {
    V.push('');
    V.push('Open pill (JSON):');
    const look = cat.pill;
    // (in the schema's order, as the steps: shown)
    V.push(JSON.stringify({ label: look.label, steps: shown(look.steps || [], cat), ...(look.input === 'prompt' ? { input: 'prompt', hint: look.hint || '' } : {}),
      ...(look.icon && look.icon !== 'auto' ? { icon: uploadedIcon(look.icon) ? UPLOADED_ICON : look.icon } : {}), ...(look.iconOnly ? { iconOnly: true } : {}),
      ...(look.apps ? { apps: look.apps } : {}), ...(look.dial ? { runsOn: 'scroll', notch: look.dial.notch } : {}), ...(look.showIf ? { showIf: look.showIf } : {}),
      ...(look.at && !userAt(look.at) ? { at: look.at } : {}), ...(look.under ? { under: look.under } : {}) }));
  } else V.push('No open pill: use "create".');
  return V.join('\n');
}
const systemPrompt = cat => systemParts(cat).join('\n\n');
/* What the user sets up on a step the builder only adds (Record and replay's recording, an API call's request, Run a
   program's program): the fields it is made of, and the one the model names it by */
const SETUPS = {
  actions: { name: 'recording', keys: ['actions', 'moves', 'speed'], has: s => Array.isArray(s.actions) && s.actions.length > 0 },
  api: { name: 'setup', keys: ['method', 'url', 'headers', 'body', 'fields'], has: s => !!String(s.url || '').replace(/^https?:\/\/$/i, '').trim() || !!String(s.headers || '').trim() || !!String(s.body || '').trim() || (Array.isArray(s.fields) && s.fields.length > 0) },
  run: { name: 'setup', keys: ['command', 'args', 'newCopy'], has: s => !!String(s.command || '').trim() || !!String(s.args || '').trim() },
};
const setUp = s => isObj(s) && !!SETUPS[s.type] && SETUPS[s.type].has(s);
/* The open pill's steps as the model sees them: a step's set-up becomes its number, "#1"… (the model can't send one
   back; keepSetups puts it on the step that names it). Numbered in flatSteps order */
function shown(steps, cat, n = { i: 0 }) {
  return steps.map(s => {
    if (!isObj(s)) return s;
    const o = clone(s), U = SETUPS[o.type];
    // (a field the model may write stays on a step with no set-up to keep it: an unfilled run's newCopy)
    if (U) { const had = setUp(o); for (const k of U.keys) if (had || !(k in SPECS[o.type].fields)) delete o[k]; if (had) o[U.name] = '#' + ++n.i; }
    if (!(defOf(o, cat) || {}).gives) delete o.id;   // only a step that gives something is referred to
    if (o.type === 'box' && o.x != null) delete o.units;   // set in Settings only (screen pixels unless changed there)
    // an Ask AI's pictures stay on this PC: parseReply puts them back (keepUnseen); several texts it looks at are one
    // text, as its schema field
    delete o.pics;
    dropNoteTitles([o]);   // (keepUnseen puts them back)
    // an API call's keys, and anything key-shaped in any field, stay on this PC: keepApiSecrets puts them back (N38)
    blankApi(o);
    stripKeys([o]);
    if ('input' in o) o.input = lookText(o.input);
    for (const k of lanesOf(o, cat)) if (Array.isArray(o[k])) o[k] = shown(o[k], cat, n);
    return inOrder(o, cat);
  });
}
// several texts an Ask AI looks at as the reply writes them, "{prompt} + {selection}" (lookOf reads it back)
const LOOK_SEP = ' + ';
const lookText = v => (Array.isArray(v) ? v.join(LOOK_SEP) : v);
const lookOf = v => {
  const p = String(v).split(LOOK_SEP).map(x => x.trim());
  return p.length > 1 && p.every(x => /^\{[^{}\s]+\}$/.test(x)) ? p : v;
};
/* An edit's reply: each actions, api and run step gets the open pill's set-up it names ("#2", of its own type); per type,
   a reply that names none but has as many steps as there were set-ups gets them in order. The naming field never stays */
function keepSetups(before, after) {
  const had = flatSteps(before || []).filter(setUp);
  for (const [t, U] of Object.entries(SETUPS)) {
    const recs = had.filter(s => s.type === t), steps = flatSteps(after || []).filter(s => s.type === t);
    const named = steps.some(s => /^#\d+$/.test(String(s[U.name] || '').trim()));
    steps.forEach((s, i) => {
      const m = /^#(\d+)$/.exec(String(s[U.name] || '').trim());
      const r = named ? m && had[m[1] - 1] : steps.length === recs.length && !setUp(s) ? recs[i] : null;
      delete s[U.name];
      if (r && r.type === t && !setUp(s)) for (const k of U.keys) if (k in r) s[k] = clone(r[k]);
    });
  }
  return after;
}
/* An edit's reply: an Ask AI gets the pictures of the open pill's step with its id (the model never saw them, never
   sends any; the page drops one no wording names), and its quick while it still asks Jev (a reply may leave it out). A
   picked note gets its title back by the note's id (a Note step gives nothing, so the model never saw the step's) */
function keepUnseen(before, after) {
  const titled = flatSteps(before || []).filter(s => s.type === 'note' && s.noteTitle);
  for (const s of flatSteps(after || []).filter(x => x.type === 'note')) {
    const b = titled.find(x => x.note === s.note);
    if (b) s.noteTitle = b.noteTitle;
  }
  const had = flatSteps(before || []).filter(s => decides(s) && (isObj(s.pics) || s.quick === true));
  for (const s of flatSteps(after || []).filter(decides)) {
    const b = had.find(x => x.id === s.id);
    if (b && isObj(b.pics)) s.pics = clone(b.pics);
    if (b && b.quick === true && s.model === 'jev') s.quick = true;
  }
  return after;
}
/* What a step still lacks before it can work, {msg, field} each (field: the step's field it is about, the pane says it
   there), per step type: the one check behind the pill editor's card warnings, its inspector notices and its card's
   warning rim (editor.js problemsOf), and the builder's unfilled gap steps (needsFill). hasKey(name): a key the user saved (the page's keyOf); without it
   {key.<name>} isn't checked. model: what a body's key is judged by (bodyKeyRefused). Only what is missing: a value Rondell can't use ("it can't …") is the card's own */
const LACK_IF = ['contains', 'not-contains'], LACK_N = ['above', 'below', 'at-least', 'equals'];
function lacks(st, hasKey, model) {
  if (!isObj(st)) return [];
  const empty = v => !String(v == null ? '' : v).trim(), noUrl = v => empty(v) || /^https?:\/\/$/i.test(String(v).trim());
  const list = v => (Array.isArray(v) ? v : []).filter(x => !empty(x));
  const out = [], need = (bad, msg, field, more) => { if (bad && !out.some(x => x.msg === msg)) out.push({ msg, field, ...more }); };
  switch (st.type) {
    case 'run': need(empty(st.command), 'No program chosen', 'command'); break;
    case 'keys': need(empty(st.keys), 'No keys yet', 'keys'); break;
    case 'actions': need(!(Array.isArray(st.actions) && st.actions.length), 'Nothing recorded yet', 'actions'); break;
    case 'open': need(noUrl(st.url), 'No web address', 'url'); break;
    case 'api':
      need(noUrl(st.url), 'No web address', 'url');
      // a header without its value (a shared pill's key, left out), a key not saved yet, a key in the body (saved or not)
      for (const m of String(st.headers || '').matchAll(/^([^:\n]+):[ \t]*$/gm)) need(true, `No value for ${m[1].trim()}`, 'headers');
      need(keyInBody(st, model), 'A model\'s key goes only in a header or the address', 'body');
      if (hasKey) for (const k of ['url', 'headers']) for (const m of String(st[k] || '').matchAll(/\{key\.([a-z][a-z0-9_]*)\}/g)) need(!hasKey(m[1]), `No key named ${m[1]}`, k, { key: m[1] });
      break;
    case 'ring': need(empty(st.ring), 'No ring chosen', 'ring'); break;
    case 'jev': need(st.mode !== 'answer' && empty(st.question), 'No question', 'question'); break;
    case 'window': need(st.target === 'app' && empty(st.app), 'No app chosen', 'app'); break;   // no target and no app: the window in front
    case 'ask': need(st.mode !== 'yesno' && st.mode !== 'type' && !list(st.options).length, 'No choices', 'options'); break;
    case 'readfile': case 'append': need(empty(st.file), 'No file chosen', 'file'); break;
    case 'savefile': need(st.name != null && empty(st.name), 'No file name', 'name'); break;
    case 'rename': need(st.action !== 'undo' && st.how === 'replace' && empty(st.find), 'Nothing to find', 'find'); break;
    case 'set': need(empty(st.name), 'No name', 'name'); break;
    case 'transform':
      need(empty(st.op), 'No change chosen', 'op');
      need(st.op === 'replace' && !String(st.find || ''), 'Nothing to find', 'find');
      need(st.op === 'extract' && st.what === 'pattern' && empty(st.pattern), 'No pattern', 'pattern');
      break;
    case 'ai':   // a writing step with no instruction and only data to work on: nothing says what to do (the chat panel has its own)
      need(!decides(st) && st.panel !== true && empty(st.instruction) && /^\{(?!prompt\})[^{}]+\}$/.test(String(st.message || '{selection}').trim()), 'No instruction', 'instruction');
      break;
    case 'if':   // each condition's value its test needs
      for (const c of (Array.isArray(st.conds) && st.conds.length ? st.conds.filter(isObj) : [st])) {
        const src = String(c.source || 'selection').replace(/^\{|\}$/g, '');
        need(src === 'file' && empty(c.path), 'No file chosen');
        need((LACK_IF.includes(c.test) || (['is', 'is-not'].includes(c.test) && src !== 'app' && src !== 'site')) && !list(c.values).length, 'No words');
        need(['is', 'is-not'].includes(c.test) && src === 'app' && !list(c.apps).length, 'No apps chosen');
        need(['is', 'is-not'].includes(c.test) && src === 'site' && !list(c.sites).length, 'No sites chosen');
        need(c.test === 'regex' && empty(c.pattern), 'No pattern');
        need(LACK_N.includes(c.test) && (c.n === '' || c.n == null || (!/^\{[^{}]+\}$/.test(String(c.n).trim()) && !isFinite(+c.n))), 'No number');
        need(c.test === 'weekday' && !list(c.days).length, 'No days chosen');
        need(c.test === 'between' && !(HHMM.test(c.from || '') && HHMM.test(c.to || '')), 'No times');
      }
      break;
  }
  return out;
}
/* A step the user must still fill in (lacks something) */
const needsFill = (st, hasKey) => lacks(st, hasKey).length > 0;
/* Something like an API key in what the user typed: it must not leave the PC (SECRET_RE, or anything keyShapes calls a key) */
const findSecret = text => SECRET_RE.test(String(text || '')) || keyShapes(text).length > 0;

/* One user message: providers get a single stateless turn, so earlier turns ride along in it */
function message(turns) {
  const last = turns[turns.length - 1];
  if (turns.length < 2) return last ? last.text : '';
  const before = turns.slice(0, -1).map(t => (t.role === 'user' ? 'User: ' : 'You: ') + t.text);
  return `Earlier in this conversation:\n${before.join('\n')}\n\nNow the user says: ${last.text}`;
}

function extractJson(text) {
  let s = String(text || '').trim();
  const fence = /```(?:json)?\s*([\s\S]*?)```/i.exec(s);
  if (fence) s = fence[1].trim();
  const a = s.indexOf('{'), b = s.lastIndexOf('}');
  if (a < 0 || b < a) return null;
  try { return JSON.parse(s.slice(a, b + 1)); } catch (e) { return null; }
}

function resolveModel(v, cat) {
  const ms = cat.models || [];
  const s = String(v == null ? '' : v).trim().toLowerCase();
  const m = ms.find(x => x.id.toLowerCase() === s) || ms.find(x => String(x.name).toLowerCase() === s) || ms.find(x => String(x.model || '').toLowerCase() === s);
  // the default before any model exists ('fast', made by the first key) is no unknown model: no repair for it
  return m ? m.id : s && s === String(cat.defaultModel || '').toLowerCase() ? cat.defaultModel : null;
}

/* Ask AI's questions as state.js normAsk keeps them: a kind of Q_KINDS, an id ("q1"…, kept when it's one and the step's
   own; a missing or repeated one the next number; "" the one from before Ask AI, once), a wording, a name (missing: the
   wording's first words, state.js qAutoName, a hand copy: B10), Sort into's choices and Rate's levels */
const Q_KINDS = ['yesno', 'sort', 'rate', 'find'];
// an if step's condition fields, which each of its several conditions (conds) has instead (steps.js COND_KEYS)
const COND_KEYS = ['source', 'test', 'values', 'pattern', 'n', 'path', 'from', 'to', 'days', 'apps', 'sites'];
const COND_MAX = 10;
const Q_ID = /^q([1-9]\d*)$/;
// Unicode White_Space, the set Rust's split_whitespace splits on (store.rs question_name)
const WS = /[\t-\r \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]+/;
function qAutoName(text, i) {
  const s = String(text || '').split(WS).filter(Boolean).slice(0, 3).join(' ').replace(/[!-/:-@[-`{-~]+$/, '');
  const [c, ...rest] = s;
  return c ? c.toUpperCase() + rest.join('') : `Question ${i + 1}`;
}
function normQuestions(list, step, warn) {
  const valid = list.map(q => (isObj(q) && typeof q.id === 'string' && Q_ID.test(q.id.trim()) ? +q.id.trim().slice(1) : 0));
  const seen = new Set();
  let next = Math.max(0, ...valid) + 1, old = false;
  return list.filter(q => { if (!isObj(q)) warn(`Dropped a question of ${step} that isn't an object`); return isObj(q); }).map((q, i) => {
    const kind = Q_KINDS.find(x => x === String(q.kind || 'yesno').toLowerCase());
    if (!kind) warn(`“${q.kind}” isn't a kind of question (${Q_KINDS.join(', ')})`);
    const n = typeof q.id === 'string' && Q_ID.test(q.id.trim()) ? +q.id.trim().slice(1) : 0;
    let id;
    if (n && !seen.has(n)) id = 'q' + n;
    else if (q.id === '' && !old) { id = ''; old = true; }
    else id = 'q' + next++;
    if (id) seen.add(+id.slice(1));
    const text = str(q.text) || '', name = (str(q.name) || '').trim();
    const o = { id, kind: kind || 'yesno', name: name || qAutoName(text, i), text };
    if (q.named === true) o.named = true;
    if (o.kind === 'find' && q.by === 'text') o.by = 'text';
    for (const k of ['yes', 'no']) if (str(q[k]) && str(q[k]).trim()) o[k] = str(q[k]);
    if (Array.isArray(q.choices)) o.choices = q.choices.map(c => (isObj(c) ? c : { name: str(c) })).filter(c => str(c.name) && str(c.name).trim())
      .map(c => ({ name: str(c.name).trim(), ...(str(c.about) && str(c.about).trim() ? { about: str(c.about) } : {}) }));
    if (Array.isArray(q.levels)) o.levels = q.levels.map(str).filter(v => v && v.trim()).map(v => v.trim());
    if (o.kind === 'sort' && !(o.choices || []).length) warn(`${o.name} in ${step} has no choices`);
    if (o.kind === 'rate' && !(o.levels || []).length) warn(`${o.name} in ${step} has no levels`);
    if ((o.choices || []).length > 255) { warn(`${o.name} in ${step}: 255 choices at most`); o.choices.length = 255; }
    if ((o.levels || []).length > 10) { warn(`${o.name} in ${step}: 10 levels at most`); o.levels.length = 10; }
    return o;
  });
}

function normField(k, f, v, cat, step, warn, depth = 1) {
  switch (f.kind) {
    case 'model': {
      const id = resolveModel(v, cat);
      if (id) return { v: id };
      if (cat.defaultModel) warn(`Unknown model “${v}” in ${step}, using ${cat.defaultModel}`);
      return { v: cat.defaultModel || '' };
    }
    case 'bool': {
      const b = v === true || v === 'true' || v === 1;
      return f.omitFalse && !b ? { drop: true } : { v: b };
    }
    case 'enum': {
      const vals = enumValues(f, cat);
      const hit = vals.find(x => String(x).toLowerCase() === String(v).toLowerCase());
      if (hit != null) return { v: hit };
      warn(`“${v}” isn't a valid ${k} for ${step}`);
      return { keep: true };
    }
    case 'number': {
      // a number from data: one reference, read when the step runs (steps.js numField, the engine's Exec::number)
      if (f.data && typeof v === 'string' && /^\{[^{}]+\}$/.test(v.trim())) return { v: v.trim() };
      let n = Number(v);
      if (!isFinite(n)) { warn(`${k} of ${step} isn't a number`); return { keep: true }; }
      if (f.max != null) n = Math.min(f.max, Math.max(f.min || 0, n));
      return { v: n };
    }
    case 'criteria': {
      if (!isObj(v)) return { drop: true };
      const c = {};
      for (const side of ['true', 'false']) if (str(v[side]) && str(v[side]).trim()) c[side] = str(v[side]).trim();
      return Object.keys(c).length ? { v: c } : { drop: true };
    }
    case 'steps': {
      if (!Array.isArray(v)) return { keep: true };
      if (depth >= MAX_DEPTH) { warn(`Dropped branches deeper than ${MAX_DEPTH} levels`); return { drop: true }; }
      const lane = normSteps(v, cat, warn, depth + 1);
      return lane.length ? { v: lane } : { drop: true };
    }
    case 'list': {
      if (!Array.isArray(v)) v = str(v) != null ? String(v).split(',') : [];
      if (v.length && v.every(x => isObj(x) && x.type)) return { v: normSteps(v, cat, warn, depth + 1) };
      if (v.every(x => str(x) != null)) return { v: v.map(x => str(x).trim()).filter(Boolean) };
      return { v: clone(v) };
    }
    case 'json': {   // a schema can't describe free-form objects, so they may come as JSON text
      if (typeof v === 'string') { try { v = JSON.parse(v); } catch (e) { warn(`${k} of ${step} isn't JSON`); return { keep: true }; } }
      return isObj(v) || Array.isArray(v) ? { v: clone(v) } : { keep: true };
    }
    case 'questions': {   // JSON text under a schema; one that can't be read still makes the step decide (no question)
      if (typeof v === 'string') { if (!v.trim()) return { drop: true }; try { v = JSON.parse(v); } catch (e) { warn(`${k} of ${step} isn't JSON`); return { v: [] }; } }
      if (isObj(v)) v = [v];
      if (!Array.isArray(v)) { warn(`${k} of ${step} isn't a list`); return { v: [] }; }
      return { v: normQuestions(v, step, warn) };
    }
    case 'look': {   // one template, or several texts together (lookOf; a list as the open pill holds it)
      if (Array.isArray(v)) { const l = v.map(str).filter(x => x && x.trim()); return l.length ? { v: l.length > 1 ? l : l[0] } : { keep: true }; }
      const s = str(v);
      if (s == null) { warn(`${k} of ${step} isn't text`); return { keep: true }; }
      return { v: lookOf(s) };
    }
    case 'conds': {   // JSON text under a schema, as questions: each an if step's condition fields, COND_MAX at most
      if (typeof v === 'string') { if (!v.trim()) return { drop: true }; try { v = JSON.parse(v); } catch (e) { warn(`${k} of ${step} isn't JSON`); return { drop: true }; } }
      if (isObj(v)) v = [v];
      if (!Array.isArray(v)) { warn(`${k} of ${step} isn't a list`); return { drop: true }; }
      const cs = v.filter(isObj).map(c => {
        const o = {};
        for (const ck of Object.keys(c)) {
          if (!COND_KEYS.includes(ck)) { warn(`Ignored ${ck} in a condition of ${step}`); continue; }
          if (c[ck] == null || c[ck] === '') continue;
          const r = normField(ck, SPECS.if.fields[ck], c[ck], cat, step, warn, depth);
          if (!r.drop && !r.keep) o[ck] = r.v;
        }
        if (!o.test) warn(`A condition of ${step} has no test`);
        return o;
      });
      if (cs.length > COND_MAX) { warn(`${step}: ${COND_MAX} conditions at most`); cs.length = COND_MAX; }
      return cs.length ? { v: cs } : { drop: true };
    }
    default: {
      const s = str(v);
      if (s == null) { warn(`${k} of ${step} isn't text`); return { keep: true }; }
      return { v: s };
    }
  }
}

/* A step as the page stores it: the type's own defaults (STEPS[type].make), then the reply's known fields */
function normStep(raw, cat, warn = () => {}, depth = 1) {
  if (!isObj(raw)) { warn('Dropped a step that isn\'t an object'); return null; }
  const type = String(raw.type || '');
  const def = cat.steps.find(s => s.type === type);
  if (!def) { warn(`Dropped unknown step “${type || '?'}”`); return null; }
  const sp = specFor(def);
  const out = Object.assign(clone(def.example || {}), { type });
  for (const k of Object.keys(sp.fields)) if (sp.fields[k].kind === 'model' && k in out) out[k] = cat.defaultModel || out[k] || '';
  const title = def.title || type;
  for (const k of Object.keys(raw)) {
    if (k === 'type') continue;
    // an id on any step is kept when it is one ("s2"); parseReply gives the others theirs
    if (k === 'id') { if (typeof raw.id === 'string' && STEP_ID.test(raw.id.trim())) out.id = raw.id.trim(); continue; }
    if (k === 'quick' && decides(raw)) continue;   // below: Jev's own (an edit keeps the open pill's)
    const f = sp.fields[k];
    if (!f) { warn(`Ignored ${k} on ${title}`); continue; }
    if (f.decide) continue;   // below, once its questions are known
    // null or "": the default (strict schemas make every field required)
    if (raw[k] == null || raw[k] === '') continue;
    const r = normField(k, f, raw[k], cat, title, warn, depth);
    if (r.drop) delete out[k];
    else if (!r.keep) out[k] = r.v;
    else if (f.optional) delete out[k];
  }
  // Ask AI: with questions it decides, with Jev, the one decision model (another model is a repair, never put in its
  // place); without, it writes and the deciding fields go
  if (sp.fields.model && sp.fields.model.decide) {
    const m = String(str(raw.model) || '').trim();
    if (Array.isArray(out.questions)) {
      out.model = !m || m.toLowerCase() === 'jev' ? 'jev' : m;
      for (const k of ['instruction', 'message']) if (!(str(raw[k]) || '').trim()) delete out[k];
      if (!String(out.input || '').trim()) out.input = '{selection}';
      const pic = typeof out.input === 'string' && PIC_INPUT.test(out.input.trim());
      if (out.model !== 'jev') warn(`${title} with questions takes model "jev", not “${m}”`);
      if (!pic && out.questions.some(q => q.kind === 'find')) warn(`A find question in ${title} needs a picture as input, a screenshot step's "{s1.picture}"`);
      if (raw.quick === true && out.model === 'jev') out.quick = true;
      for (const k of ['panel', 'web', 'continue']) delete out[k];
    } else {
      if (m) out.model = normField('model', sp.fields.model, raw.model, cat, title, warn, depth).v;
      for (const k of ['input', 'yes', 'no', 'sure', 'ifNotFound', 'quick']) delete out[k];
      // the chat panel only when the reply asks for it (a new step's in Settings has it on); its switches go with it
      if (raw.panel == null) delete out.panel;
      if (out.panel !== true) for (const k of ['panel', 'web', 'continue']) delete out[k];
      else if (!(str(raw.message) || '').trim()) out.message = '{prompt}';   // (as Show an answer: no question = what the user types)
      for (const k of ['yesSteps', 'noSteps']) if (k in out) { warn(`Ignored ${k} on ${title} without questions`); delete out[k]; }
    }
  }
  const md = SPECS[type] && SPECS[type].modes && SPECS[type].modes[out.mode];
  if (md) for (const k of Object.keys(md)) if (raw[k] == null || raw[k] === '') out[k] = md[k];
  if (type === 'ask' && out.listen === true && !out.mode) out.mode = 'type';   // (only Type it listens)
  // several conditions: the step's own condition fields go (its example's too), all is the default; one is the plain If
  if (Array.isArray(out.conds)) {
    if (out.conds.length > 1) { for (const k of COND_KEYS) delete out[k]; out.match = out.match || 'all'; } else { Object.assign(out, out.conds[0]); delete out.conds; delete out.match; }
  } else if (type === 'if') delete out.match;
  // a field the step can't work without (Gemini's schema can't require it): worth a repair
  // (need: 'fill' is one the user may well fill in themselves, a program's path: noted, but not worth a repair)
  for (const k of Object.keys(sp.fields)) {
    if (k === 'test' && Array.isArray(out.conds)) continue;   // each condition has its own
    if (!sp.fields[k].need || String(out[k] == null ? '' : out[k]).replace(/^https?:\/\/$/i, '').trim()) continue;
    warn(sp.fields[k].need === 'fill' ? `Fill in the ${k} of ${title}` : `${title} has no ${k}`);
  }
  return out;
}
function normSteps(list, cat, warn, depth = 1) {
  return (Array.isArray(list) ? list : []).map(s => normStep(s, cat, warn, depth)).filter(Boolean);
}
/* Every step, lanes included */
const flatSteps = steps => steps.flatMap(s => [s, ...flatSteps(s.yesSteps || []), ...flatSteps(s.noSteps || [])]);
/* Step ids as the page gives them (state.js giveIds, store.rs step_ids): in step order, a step whose id is missing,
   malformed or an earlier step's gets the lowest number no step has */
function giveIds(steps) {
  const all = flatSteps(steps), num = s => (typeof s.id === 'string' && STEP_ID.test(s.id) ? +s.id.slice(1) : 0);
  const taken = new Set(all.map(num).filter(Boolean)), seen = new Set();
  let n = 1;
  for (const s of all) {
    if (num(s) && !seen.has(num(s))) { seen.add(num(s)); continue; }
    while (taken.has(n)) n++;
    taken.add(n); seen.add(n); s.id = 's' + n;
  }
  return steps;
}
/* Each reference ({s2.x}, docs/data-flow.md "References") must name a step that runs before it on its path (earlier in its list, or
   before the step whose lane holds it; not inside an earlier step's lane), a field that step gives, and a kind its field takes:
   a picture or file in no text but alone where a step takes one (the engine's lone). Render element's and Click's where is one
   reference to a spot ({s2.spot}) or a literal spot ("120, 340, 140, 40"). Else a warning (a repair). */
const TAKES_MADE = { paste: 'text', copy: 'text', savefile: 'text', note: 'what' };
const TAKES_PICTURE = { convert: ['files', 'like'] };   // a picture alone, never a made file
// what base.js parseSpot reads as a spot, a hand copy (B10: this file loads first): four numbers as Rust parses them, split
// on commas or spaces, rounded with halves away from zero, no negative width or height once rounded
const isSpot = v => {
  const n = String(v).split(/[\s,]+/).filter(Boolean).map(x => (/^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i.test(x) ? Math.sign(+x) * Math.round(Math.abs(+x)) : NaN));
  return n.length === 4 && n.every(isFinite) && n[2] >= 0 && n[3] >= 0;
};
function checkRefs(steps, cat, warn) {
  const walk = (list, path) => list.forEach((st, i) => {
    const here = path.concat(list.slice(0, i)), title = (defOf(st, cat) || {}).title || st.type;
    // (the run's latest Screenshot stands in for an empty like: without one it stops)
    if (st.type === 'convert' && st.resize === 'same' && ['', '{picture}'].includes(String(st.like || '').trim()) && !here.some(s => s.type === 'screenshot')) warn(`like in ${title} takes one picture before it, "{s1.picture}", or add a Screenshot before it`);
    // its text fields, each of several texts an Ask AI looks at, and each of an If's conditions' source and file
    const texts = Object.keys(st).flatMap(k => (typeof st[k] === 'string' ? [[k, st[k]]]
      : k === 'input' && Array.isArray(st[k]) ? st[k].filter(x => typeof x === 'string').map(x => [k, x])
      : st.type === 'if' && k === 'conds' && Array.isArray(st[k]) ? st[k].filter(isObj).flatMap(c => ['source', 'path'].filter(ck => typeof c[ck] === 'string').map(ck => [ck, c[ck]])) : []));
    for (const [k, v] of texts) {
      // an If's source names a field without braces ("s2.confidence")
      const text = st.type === 'if' && k === 'source' && /^s[1-9]\d*\.[A-Za-z0-9_]+$/.test(v.trim()) ? `{${v.trim()}}` : v;
      // an Ask AI looks at a text or picture (only texts go together)
      const where = (st.type === 'box' || st.type === 'click') && k === 'where', look = decides(st) && k === 'input' && typeof st.input === 'string';
      const alone = ref => TAKES_MADE[st.type] === k && text.trim() === ref;
      const pic = ref => (TAKES_PICTURE[st.type] || []).includes(k) && text.trim() === ref;
      if (where && text.trim() && !isSpot(text) && !new RegExp(`^${REF_G.source}$`).test(text.trim())) warn(`where in ${title} takes "{s2.spot}" of a Find on screen before it, or "x, y, width, height"`);
      if (st.type === 'convert' && k === 'like' && text.trim() && !lonePicture(text, cat, here)) warn(`like in ${title} takes one picture before it, "{s1.picture}"`);
      for (const [ref, id, key] of text.matchAll(REF_G)) {
        const src = here.find(s => s.id === id), f = src && givesOf(src, cat, here.slice(0, here.indexOf(src))).find(g => g.key === key);
        if (!src) warn(`${ref} in ${title}: ${id} isn't a step before it`);
        else if (!f) warn(`${ref} in ${title}: ${(defOf(src, cat) || {}).title || src.type} gives no ${key}`);
        else if ((f.kind === 'picture' && !look && !alone(ref) && !pic(ref)) || (f.kind === 'file' && !alone(ref)) || (where && f.kind !== 'spot')) warn(`${ref} in ${title}: ${key} is ${KIND_A[f.kind] || f.kind}, ${k} takes ${where ? 'a spot' : 'text'}`);
      }
    }
    for (const k of lanesOf(st, cat)) if (Array.isArray(st[k])) walk(st[k], here.concat([st]));
  });
  walk(steps, []);
}

const usesPrompt = steps => steps.some(s => Object.keys(s).some(k => (typeof s[k] === 'string' && s[k].includes('{prompt}'))
  || (Array.isArray(s[k]) && (s[k].some(x => typeof x === 'string' && x.includes('{prompt}')) || usesPrompt(s[k].filter(isObj))))));
const strings = v => (typeof v === 'string' ? [v] : Array.isArray(v) ? v.flatMap(strings) : isObj(v) ? Object.values(v).flatMap(strings) : []);

/* An uploaded icon's name is made from the user's own file, so the model sees this in its place (systemParts) and its
   echo is the open pill's icon (parseReply). With a space, so no library name can be it */
const UPLOADED_ICON = 'uploaded icon';
const uploadedIcon = n => String(n || '').startsWith('file:');
/* A library icon (settings/icons.js, loaded before this file in Settings) or a provider logo */
const iconKnown = n => /^(claude|gemini|openai|deepseek|mistral|xai|groq|moonshot|minimax|zai|together|fireworks|huggingface|vercel|nvidia|typesafe)$/.test(n)
  || (typeof window !== 'undefined' && window.ICONS ? !!window.ICONS[n] : /^[a-z0-9]+(-[a-z0-9]+)*$/.test(n));
/* An old (Lucide) name a model may still answer with: its Iconoir icon (icons.js ICON_RENAMES, as state.js normIcon) */
const renamedIcon = n => (typeof window !== 'undefined' && window.ICON_RENAMES && Object.hasOwn(window.ICON_RENAMES, n) ? window.ICON_RENAMES[n] : n);
/* "Show it when…" (state.js normShowIf, Rondell's rings.rs pill_shown): the selected text's tests, or with a source the
   clipboard's or window title's, the answer panel, the app in front, the site or the time */
const SHOW_TEXT = ['link', 'email', 'number', 'contains', 'not-contains', 'regex', 'longer', 'shorter', 'above', 'below', 'equals'];
const SHOW_BY = { selection: SHOW_TEXT, clipboard: SHOW_TEXT.concat('empty'), title: SHOW_TEXT.concat('empty'), panel: ['open', 'closed'], app: ['is', 'is-not'], site: ['is', 'is-not'], time: ['weekday', 'between'] };
const WEEKDAYS = ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun'];
const HHMM = /^([01]?\d|2[0-3]):[0-5]\d$/;
/* Where and Under (state.js normAt / normUnder): the builder sets a corner or an edge (a monitor or a drawn area is the
   user's to pick), and what the cursor is over */
const CORNERS = ['top-left', 'top-right', 'bottom-left', 'bottom-right'], EDGES = ['top', 'bottom', 'left', 'right'], UNDERS = ['taskbar', 'desktop', 'titlebar', 'app'];
const exeNames = v => [...new Set((Array.isArray(v) ? v : []).map(str).filter(x => x && /^[\w .-]+$/.test(x.trim())).map(x => x.trim().toLowerCase().replace(/(\.exe)?$/, '.exe')))];
// a monitor or drawn area the user picked: the builder neither sees nor changes it (its reply's at is ignored)
const userAt = v => isObj(v) && (v.area === 'monitor' || v.area === 'region');
const atOf = v => (!isObj(v) ? null : v.area === 'corner' && CORNERS.includes(v.corner) ? { area: 'corner', corner: v.corner } : v.area === 'edge' && EDGES.includes(v.edge) ? { area: 'edge', edge: v.edge } : null);
const underOf = v => (!isObj(v) || !UNDERS.includes(v.what) ? null : v.what !== 'app' ? { what: v.what } : exeNames(v.apps).length ? { what: 'app', apps: exeNames(v.apps) } : null);
function showIfOf(v) {
  const src = isObj(v) && v.source && v.source !== 'selection' ? String(v.source) : 'selection';
  if (!isObj(v) || !SHOW_BY[src] || !SHOW_BY[src].includes(v.test)) return null;
  const o = src === 'selection' ? { test: v.test } : { source: src, test: v.test };
  const list = x => (Array.isArray(x) ? x : [x]).map(str).filter(y => y && y.trim()).map(y => y.trim());
  if (v.test === 'contains' || v.test === 'not-contains') { const values = list(v.values); return values.length ? { ...o, values } : null; }
  if (v.test === 'regex') return str(v.pattern) ? { ...o, pattern: str(v.pattern) } : null;
  if (v.test === 'longer' || v.test === 'shorter') { const n = parseInt(v.n, 10); return n > 0 ? { ...o, n } : null; }
  if (['above', 'below', 'equals'].includes(v.test)) { const n = Number(v.n); return v.n !== '' && v.n != null && isFinite(n) ? { ...o, n } : null; }
  // (the page makes each site its host: state.js normSites)
  if (src === 'site') { const sites = list(v.sites).map(x => x.toLowerCase()); return sites.length ? { ...o, sites } : null; }
  if (v.test === 'is' || v.test === 'is-not') { const apps =list(v.apps).map(x => x.toLowerCase().replace(/(\.exe)?$/, '.exe')); return apps.length ? { ...o, apps } : null; }
  if (v.test === 'weekday') { const days = list(v.days).map(x => x.toLowerCase().slice(0, 3)).filter(x => WEEKDAYS.includes(x)); return days.length ? { ...o, days } : null; }
  if (v.test === 'between') return HHMM.test(str(v.from) || '') && HHMM.test(str(v.to) || '') ? { ...o, from: str(v.from), to: str(v.to) } : null;
  return o;
}
/* A reply with an old Ask Jev, Find on screen or Show an answer step (lanes too): the page's catalog loads it as a saved pill's
   (cat.migrate: state.js normSteps, which makes them Ask AI) before it is checked */
const oldSteps = l => Array.isArray(l) && l.some(s => isObj(s) && (s.type === 'jev' || s.type === 'find' || s.type === 'answer' || oldSteps(s.yesSteps) || oldSteps(s.noSteps)));
// an if's conds as the schema sends them, JSON text, as a list first: the page's load keeps only a list (state.js
// normConds); bad: text that isn't JSON
const condsListed = (l, bad) => (Array.isArray(l) ? l : []).map(s => {
  if (!isObj(s)) return s;
  const o = Object.assign({}, s);
  if (o.type === 'if' && typeof o.conds === 'string' && o.conds.trim()) { try { o.conds = JSON.parse(o.conds); } catch (e) { bad(); } }
  for (const k of ['yesSteps', 'noSteps']) if (Array.isArray(o[k])) o[k] = condsListed(o[k], bad);
  return o;
});
/* {ok:false, error} | {ok:true, action:'ask', question} | {ok:true, action:'create'|'edit', pill, note, warnings} */
function parseReply(text, cat) {
  const j = extractJson(text);
  if (!isObj(j)) return { ok: false, error: String(text || '').trim() ? 'The reply wasn\'t a pill (no JSON). Try again or rephrase.' : 'The model sent an empty reply.' };
  const action = String(j.action || (j.question && !j.pill ? 'ask' : j.pill ? (cat.pill ? 'edit' : 'create') : '')).toLowerCase();
  if (action === 'ask') {
    const q = str(j.question);
    return q && q.trim() ? { ok: true, action, question: q.trim() } : { ok: false, error: 'The model asked something but sent no question.' };
  }
  if (action !== 'create' && action !== 'edit') return { ok: false, error: `Unknown action “${j.action || ''}”.` };
  if (!isObj(j.pill)) return { ok: false, error: 'The reply has no pill.' };
  if (strings(j.pill).some(s => replyKeys(s).length > 0)) return { ok: false, error: 'The reply contains what looks like an API key, so it wasn\'t used.' };
  const warnings = [];
  const warn = w => { if (!warnings.includes(w)) warnings.push(w); };
  const p = j.pill;
  // an edit of the name or look only may leave the steps out: the open pill's stay
  const kept = action === 'edit' && cat.pill && !(Array.isArray(p.steps) && p.steps.length);
  const notJson = () => warn(`conds of ${(defOf({ type: 'if' }, cat) || {}).title || 'if'} isn't JSON`);
  const steps = kept ? clone(cat.pill.steps || []) : normSteps(oldSteps(p.steps) && cat.migrate ? cat.migrate(condsListed(p.steps, notJson)) : p.steps, cat, warn);
  if (!steps.length) return { ok: false, error: warnings.length ? warnings.join('. ') + '.' : NO_STEPS, warnings };
  giveIds(steps);
  if (!kept) checkRefs(steps, cat, warn);
  const swapped = kept ? [] : ownModels(steps, cat);
  let label = (str(p.label) || '').replace(/\s+/g, ' ').trim();
  // too long: cut at the last whole word that fits
  if (label.length > PILL_MAX) { const cut = label.slice(0, PILL_MAX + 1); label = (cut.lastIndexOf(' ') > 0 ? cut.slice(0, cut.lastIndexOf(' ')) : cut.slice(0, PILL_MAX)).trim(); }
  // an edit that leaves out input or hint keeps the open pill's, like the look; a new pill's actions, api and run steps have no
  // set-up to name
  const open = action === 'edit' && cat.pill;
  const input = !('input' in p) && open ? cat.pill.input : p.input, hint = !('hint' in p) && open ? cat.pill.hint : p.hint;
  if (!open) flatSteps(steps).forEach(s => { delete s.recording; delete s.setup; });
  else if (!kept) keepUnseen(cat.pill.steps, steps);
  const pill = { label: label || 'New pill', input: input === 'prompt' ? 'prompt' : 'none', hint: str(hint) || '', steps };
  // (an empty find question looks for what you type)
  const findTyped = s => decides(s) && s.questions.some(q => q.kind === 'find' && !String(q.text || '').trim());
  if (pill.input !== 'prompt' && (usesPrompt(steps) || flatSteps(steps).some(s => (s.type === 'ai' && s.panel === true && !decides(s) && !s.message) || findTyped(s)))) { pill.input = 'prompt'; warn('Asks you to type first, since it uses what you type'); }
  if (pill.input !== 'prompt') pill.hint = '';
  // the look: a field left out keeps the open pill's; "auto", false, {"test":"always"} and [] clear it (key present)
  const icon = str(p.icon);
  if (icon === 'auto') pill.icon = 'auto';
  else if (icon === UPLOADED_ICON && cat.pill && uploadedIcon(cat.pill.icon)) pill.icon = cat.pill.icon;
  // (it proposes Iconoir only; an edit echoing the open pill's own icon from another library keeps it)
  else if (icon) { const lib = renamedIcon(icon); if (open && icon === open.icon && !uploadedIcon(icon)) pill.icon = icon; else if (iconKnown(lib)) pill.icon = lib; else warn(`There's no icon called “${icon}”, so it uses its own`); }
  if (p.iconOnly === true || p.iconOnly === false) pill.iconOnly = p.iconOnly;
  // Runs on: "scroll" a dial (its notch 1-100, store.rs dial: the open pill's, else 5), "click" a pill again (null clears
  // the dial, agentApply); left out, an open pill keeps its own
  if (p.runsOn === 'scroll') {
    const n = Math.round(+(p.notch ?? (cat.pill && cat.pill.dial ? cat.pill.dial.notch : 5)));
    pill.dial = { notch: isFinite(n) ? Math.min(100, Math.max(1, n)) : 5 };
  } else if (p.runsOn === 'click') pill.dial = null;
  const apps = exeNames(p.apps);
  if (apps.length) pill.apps = apps;
  else if (Array.isArray(p.apps)) pill.apps = [];
  // where the cursor is, what it's over: "anywhere" / "anything" clear an open pill's (not a monitor or drawn area: left
  // out, the open pill keeps it)
  const pa = open && userAt(open.at) ? undefined : p.at, at = atOf(pa), under = underOf(p.under);
  if (at) pill.at = at;
  else if (isObj(pa) && pa.area === 'anywhere') pill.at = null;
  else if (isObj(pa) && pa.area) warn('Left out “where the cursor is”: it wasn\'t a corner or edge Rondell knows');
  if (under) pill.under = under;
  else if (isObj(p.under) && p.under.what === 'anything') pill.under = null;
  else if (isObj(p.under) && p.under.what) warn('Left out “what the cursor is over”: it wasn\'t one Rondell knows');
  const si = showIfOf(p.showIf);
  if (si) pill.showIf = si;
  else if (isObj(p.showIf) && p.showIf.test === 'always') pill.showIf = null;
  else if (isObj(p.showIf) && p.showIf.test) warn('Left out “show only when”: it wasn\'t a test Rondell knows');
  // a note's sentence about a model the user didn't ask for ("I assumed you wanted Haiku.") no longer holds
  const note = (str(j.note) || '').trim().split(/(?<=[.!?])\s+/).filter(x => !swapped.some(m => mentionsModel(x, m))).join(' ');
  return { ok: true, action: action === 'edit' && !cat.pill ? 'create' : action, pill, note, warnings };
}

/* The builder never picks a model: a step's model that isn't the default (or Jev) stays only when the user named it
   (cat.asked, their words in this conversation) or the open pill already used it; any other becomes the default. Gives
   the models it swapped out. A model is named by its id, name or provider model, or a word of them (3+ letters) the
   default model doesn't share; a word a request says for other things ("flash", "pro") only after "use", "with" … and
   when no other model has it */
const MODEL_COMMON = new Set(['chat', 'latest', 'preview', 'instruct', 'mini', 'lite', 'pro', 'flash', 'turbo', 'plus', 'max', 'nano', 'fast', 'model', 'thinking', 'reasoning', 'local']);
const modelWords = m => [m.name, m.model].join(' ').toLowerCase().split(/[^a-z0-9]+/).filter(w => w.length >= 3 && /[a-z]/.test(w));
const reEsc = x => x.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const saysWord = (t, x) => new RegExp(`(^|[^a-z0-9])${reEsc(x)}($|[^a-z0-9])`).test(t);
const asksFor = (t, x) => new RegExp(`(^|[^a-z0-9])(use|using|with|via|on|to)\\s+(the\\s+)?${reEsc(x)}($|[^a-z0-9])`).test(t);
const mentionsModel = (text, m) => { const t = String(text || '').toLowerCase(); return [m.id, m.name, m.model, ...modelWords(m).filter(w => !MODEL_COMMON.has(w))].some(x => x && saysWord(t, String(x).toLowerCase())); };
function namesModel(text, m, cat) {
  const t = String(text || '').toLowerCase(), ms = cat.models || [];
  const say = x => (MODEL_COMMON.has(x) ? asksFor(t, x) : saysWord(t, x));
  if ([m.id, m.name, m.model].some(x => x && say(String(x).toLowerCase()))) return true;
  const def = ms.find(x => x.id === cat.defaultModel), defWords = new Set(def ? modelWords(def) : []);
  return modelWords(m).some(w => !defWords.has(w) && (!MODEL_COMMON.has(w) || !ms.some(o => o !== m && modelWords(o).includes(w))) && say(w));
}
function ownModels(steps, cat) {
  const walk = l => (l || []).flatMap(s => (isObj(s) ? [s, ...lanesOf(s, cat).flatMap(k => walk(s[k]))] : []));
  const had = new Set(walk(cat.pill && cat.pill.steps).map(s => s.model)), out = [];
  for (const s of walk(steps)) {
    if (!s.model || s.model === 'jev' || decides(s) || s.model === cat.defaultModel || had.has(s.model) || !cat.defaultModel) continue;
    const m = (cat.models || []).find(x => x.id === s.model);
    if (m && namesModel(cat.asked, m, cat)) continue;
    if (m && !out.includes(m)) out.push(m);
    s.model = cat.defaultModel;
  }
  return out;
}

/* Mock host (browser preview, tests): a canned reply from keywords in the last request */
const LANGS = { english: 'en', spanish: 'es', french: 'fr', german: 'de', italian: 'it', portuguese: 'pt', dutch: 'nl', polish: 'pl', russian: 'ru', turkish: 'tr', japanese: 'ja', korean: 'ko', chinese: 'zh-CN' };
function mockReply(req, models) {
  // a repair request is the request again plus the last reply: the mock answers the request
  const full = String(req.message || ''), msg = full.split(REPAIR_MARK)[0], fixing = full.includes(REPAIR_MARK);
  const sys = [].concat(req.system || '').join('\n\n');
  const last = (msg.split('Now the user says: ').pop() || '').trim();
  const t = last.toLowerCase();
  const ms = models || [];
  const def = req.modelId || (ms[0] || {}).id || '';
  const pick = re => (ms.find(m => re.test(m.provider + ' ' + m.name + ' ' + m.model)) || {}).id;
  const wants = /gemini|google|gpt|openai|sonnet|haiku|claude/.test(t) && !/translat|search/.test(t);
  const named = !wants ? '' : /gemini|google/.test(t) ? pick(/google|gemini/i) : /gpt|openai/.test(t) ? pick(/openai|gpt/i) : /sonnet/.test(t) ? pick(/sonnet/i) : /haiku/.test(t) ? pick(/haiku/i) : /claude/.test(t) ? pick(/anthropic/i) : '';
  const model = named || def;
  const out = o => JSON.stringify(o);
  if (/nonsense|gibberish/.test(t)) return 'Sure! Here is a pill that does that. Let me know if you want changes.';
  // "needs fixing": an unknown step and model first, fixed when asked again; "always broken" stays broken
  if (/needs fixing|always broken/.test(t) && (!fixing || /always/.test(t))) return out({ action: 'create', pill: { label: 'Fix it', steps: [{ type: 'teleport' }, { type: 'ai', model: 'gpt-9', instruction: 'Fix the spelling. Reply with only the text.', message: '{selection}' }, { type: 'paste' }] } });
  if (/needs fixing/.test(t)) return out({ action: 'create', pill: { label: 'Fix it', steps: [{ type: 'ai', model, instruction: 'Fix the spelling. Reply with only the text.', message: '{selection}' }, { type: 'paste', text: '{result}' }] } });
  // a follow-up works on the last reply, else on the open pill
  const open = /^Open pill \(JSON\):\n(.+)$/m.exec(sys);
  const prev = (msg.match(/^You: \{.*\}$/gm) || []).map(l => { try { return JSON.parse(l.slice(5)); } catch (e) { return {}; } }).filter(r => r.pill).pop();
  if ((prev || open) && !/\bnew\b|another/.test(t)) {
    const p = prev ? prev.pill : JSON.parse(open[1]);
    const lab = /(?:call it|rename (?:it )?to)\s+["“]?([^"”]+)["”]?/i.exec(last);
    if (lab) p.label = lab[1].trim().slice(0, PILL_MAX);
    if (named) p.steps.forEach(s => { if ('model' in s) s.model = named; });
    const drop = /(?:remove|drop|without)\s+(?:the\s+)?(\w+)/.exec(t);
    if (drop) p.steps = p.steps.filter(s => s.type !== drop[1]);
    if (/copy/.test(t)) p.steps.push({ type: 'copy', text: '{result}' });
    if (/notif|message|tell me/.test(t)) p.steps.push({ type: 'notify', text: 'Done' });
    if (!lab && !wants && !drop && !/copy|notif|message|tell me/.test(t)) p.steps.push({ type: 'notify', text: 'Done' });
    return out({ action: prev ? prev.action : 'edit', pill: p, note: named ? 'Switched the model.' : wants ? 'There is no such model yet: add it under Models & keys.' : '' });
  }
  const lang = Object.keys(LANGS).find(l => t.includes(l));
  const L = lang ? lang[0].toUpperCase() + lang.slice(1) : 'English';
  // the newer steps (docs/steps.md): the answer panel, Text, Window, Ask me, Read a file
  if (/(answer|chat) panel/.test(t) && /close/.test(t)) return out({ action: 'create', pill: { label: 'Close panel', steps: [{ type: 'if', source: 'panel', test: 'open', noSteps: [{ type: 'stop' }] }, { type: 'panel', action: 'close' }] } });
  if (/last answer/.test(t) && /clos/.test(t)) return out({ action: 'create', pill: { label: 'Last answer', steps: [{ type: 'panel', action: 'toggle' }] } });
  if (/uppercase|upper case|lowercase|title case/.test(t)) {
    const op = /lower/.test(t) ? 'lower' : /title/.test(t) ? 'title' : 'upper';
    return out({ action: 'create', pill: { label: op === 'upper' ? 'Uppercase' : op === 'lower' ? 'Lowercase' : 'Title case', steps: [{ type: 'transform', id: 's1', op, text: '{selection}' }, { type: 'paste', text: '{s1.text}' }] } });
  }
  if (/focus/.test(t) && /open|start/.test(t)) {
    const app = (/(?:open|start)\s+([a-z0-9][\w.-]*)/i.exec(last) || [])[1] || 'spotify';
    return out({ action: 'create', pill: { label: app[0].toUpperCase() + app.slice(1, PILL_MAX), steps: [{ type: 'window', action: 'focus', target: 'app', app: app.toLowerCase().replace(/(\.exe)?$/, '.exe') }] } });
  }
  if (/transcri|dictat|\bvoice\b|speech|what i say/.test(t)) return out({ action: 'create', pill: { label: 'Voice summary', steps: [{ type: 'ask', id: 's1', mode: 'type', question: 'Say it', listen: true },
    { type: 'ai', panel: true, model, web: false, message: 'Summarize this:\n{s1.text}' }] } });
  if (/ask me/.test(t) && /translat/.test(t)) return out({ action: 'create', pill: { label: 'Translate', steps: [{ type: 'ask', id: 's1', options: ['English', 'Spanish', 'French'] },
    { type: 'ai', id: 's2', model, instruction: 'Translate the text into {s1.choice}. Keep the tone and formatting. Reply with only the translation.', message: '{selection}' }, { type: 'paste', text: '{s2.answer}' }] }, note: 'Change the languages in Ask me.' });
  if (/\bread\b/.test(t) && /summar/.test(t)) {
    const file = (/([\w-]+\.(?:md|txt))/i.exec(last) || [])[1] || 'Notes.md';
    return out({ action: 'create', pill: { label: 'Summarize ' + file.replace(/\.\w+$/, '').slice(0, 18), steps: [{ type: 'readfile', id: 's1', file },
      { type: 'ai', panel: true, model, message: 'Summarize this in a few short bullet points:\n{s1.text}', web: false }] } });
  }
  if (/translat/.test(t) && /google/.test(t)) return out({ action: 'create', pill: { label: 'Translate', steps: [{ type: 'open', url: `https://translate.google.com/?sl=auto&tl=${LANGS[lang] || 'en'}&text={selection}&op=translate` }] } });
  if (/translat/.test(t)) return out({ action: 'create', pill: { label: 'To ' + L, steps: [{ type: 'ai', model, instruction: `Translate the text into ${L}. Keep the tone and formatting. Reply with only the translation.`, message: '{selection}' }, { type: 'paste', text: '{result}' }] } });
  if (/scam|phish|jev/.test(t)) return out({ action: 'create', pill: { label: 'Scam?', steps: [{ type: 'ai', id: 's1', model: 'jev', input: '{selection}',
    questions: JSON.stringify([{ id: 'q1', kind: 'yesno', text: 'Is this message a scam or a phishing attempt?', name: 'Scam' }]), sure: 80, yesSteps: [{ type: 'notify', text: 'Yes' }], noSteps: [{ type: 'notify', text: 'No' }] }] } });
  if (/open|link/.test(t) && /summar/.test(t)) return out({ action: 'create', pill: { label: 'Grab', steps: [{ type: 'if', source: 'selection', test: 'link',
    yesSteps: [{ type: 'open', url: '{link}' }], noSteps: [{ type: 'ai', panel: true, model, message: 'Summarize this in a few short bullet points:\n{selection}', web: false }] }] } });
  if (/summar/.test(t)) return out({ action: 'create', pill: { label: 'Summarize', steps: [{ type: 'ai', panel: true, model, message: 'Summarize this in a few short bullet points:\n{selection}', web: false }] } });
  if (/notepad/.test(t)) return out({ action: 'create', pill: { label: 'To Notepad', steps: [{ type: 'copy', text: '{selection}' }, { type: 'run' }, { type: 'wait', ms: 800 }, { type: 'keys', keys: '^v' }] } });
  if (/windows settings|display settings/.test(t)) return out({ action: 'create', pill: { label: 'Display', steps: [{ type: 'open', url: 'ms-settings:display' }] } });
  if (/google|search/.test(t)) return out({ action: 'create', pill: { label: 'Google', steps: [{ type: 'open', url: 'https://www.google.com/search?q={selection}' }] } });
  // the answer to a question: build something; a recording the user still has to make; a request no step can do
  if (/best guess/.test(t)) return out({ action: 'create', pill: { label: 'Improve', steps: [{ type: 'ai', model, instruction: 'Improve this text. Reply with only the text.', message: '{selection}' }, { type: 'paste', text: '{result}' }] }, note: 'I guessed you want the text improved.' });
  if (/\brecord/.test(t)) return out({ action: 'create', pill: { label: 'Replay', steps: [{ type: 'open', url: 'https://www.youtube.com' }, { type: 'actions' }] } });
  // a part no step does: an unfilled step to set up (a request, a program to pick)
  if (/\bslack\b/.test(t)) return out({ action: 'create', pill: { label: 'To Slack', steps: [{ type: 'api' }] } });
  if (/download/.test(t) && /video|youtube/.test(t)) return out({ action: 'create', pill: { label: 'Download', steps: [{ type: 'run' }] } });
  if (/(send|mail)\b.*\b(files|folders)\b/.test(t)) return out({ action: 'create', pill: { label: 'Send files', steps: [{ type: 'run' }] } });
  if (/\brun\b.*\b(new window|another copy)\b/.test(t)) return out({ action: 'create', pill: { label: 'Program', steps: [{ type: 'run', newCopy: true }] } });
  if (/\brun\b.*\bto the front\b/.test(t)) return out({ action: 'create', pill: { label: 'Program', steps: [{ type: 'run' }] } });
  // find something on the screen and mark or click it: Screenshot, Ask AI's find question (as the Find on screen example),
  // Render element or Click at its spot ("bad ref": one that points ahead)
  if (/\bmark it\b|\bclick it\b|\bon (the )?screen\b/.test(t)) {
    const where = `{${/bad ref/.test(t) && !fixing ? 's3' : 's2'}.spot}`;
    const find = { type: 'ai', id: 's2', model: 'jev', input: '{s1.picture}', questions: JSON.stringify([{ id: '', kind: 'find', name: 'Found spot', text: '{prompt}' }]) };
    return out({ action: 'create', pill: { label: /click it/.test(t) ? 'Click it' : 'Find it', input: 'prompt', hint: 'What to find', steps: [{ type: 'screenshot', id: 's1' }, find,
      /click it/.test(t) ? { type: 'click', where, part: 'centre', button: 'left' } : { type: 'box', where }] }, note: 'It looks for what you type, like “the X button”.' });
  }
  if (/impossible|email .*boss/.test(t)) return out({ action: 'create', pill: { label: 'Email', steps: [{ type: 'open', url: 'mailto:?body={selection}' }] }, note: 'Rondell can\'t send email by itself: this opens a new email to send.' });
  if (t.split(/\s+/).filter(Boolean).length < 3) return out({ action: 'ask', question: 'What should the pill do with the selected text?' });
  return out({ action: 'create', pill: { label: last.split(/\s+/).slice(0, 2).join(' ').slice(0, PILL_MAX), steps: [{ type: 'ai', model, instruction: last, message: '{selection}' }, { type: 'paste', text: '{result}' }] } });
}

/* Guaranteed shape: a JSON Schema for the reply, written from the same catalog as the prompt and sent as the
   provider's structured output (Claude output_config.format, OpenAI strict json_schema, Gemini responseSchema).
   Steps are a union (anyOf) of one object per step type; 'steps' fields (lanes) are unrolled level by level, never
   recursive. Each provider gets the variant it accepts:
   - anthropic: every step field required (≤24 optional and ≤16 union-typed parameters per request), no type arrays;
     "" means the default, an optional enum takes null as a value. Only the reply's and the pill's extras are optional.
   - openai: strict mode, every property required, no type arrays; as anthropic's, but an optional enum takes "", and only
     the pill and the extras whose null keeps the open pill's are nullable (anyOf).
   - google: an OpenAPI subset: no $ref, const or additionalProperties, enums are strings; optional = not required. */
const SCHEMA_LIMITS = {
  anthropic: { unions: 16, optional: 24 },                            // counted on the expanded tree: the safe reading
  openai: { props: 5000, nesting: 10, enums: 1000, chars: 120000 },
  // inline; larger ones risk "too many states". Properties written out: Gemini 3.5 Flash Lite took 335 and refused 345
  // with a bare 400 "Request contains an invalid argument." (enum values and optional fields didn't decide it)
  google: { bytes: 24000, props: 330 },
};
const providerOf = p => (p === 'openai' || p === 'google' ? p : p === 'anthropic' || !p ? 'anthropic' : '');
const laneFields = (def) => { const f = specFor(def).fields; return Object.keys(f).filter(k => f[k].kind === 'steps'); };
const lanesOf = (st, cat) => { const def = (cat.steps || []).find(s => s.type === (st && st.type)); return def ? laneFields(def) : []; };
/* Levels of steps in a list: 1 for plain steps, 2 with a lane, … */
const levels = (steps, cat) => (Array.isArray(steps) && steps.length
  ? 1 + Math.max(0, ...steps.map(s => Math.max(0, ...lanesOf(s, cat).map(k => levels(s[k], cat))))) : 0);

function buildSchema(cat, provider, depth) {
  const P = providerOf(provider);
  const strict = P !== 'google';
  const object = (props, required) => {
    const o = { type: 'object', properties: props, required: P === 'openai' ? Object.keys(props) : required };
    if (strict) o.additionalProperties = false;
    // (one property has no order to keep: a step type without fields stays small, for the 24 kB limit)
    if (P === 'google' && Object.keys(props).length > 1) o.propertyOrdering = Object.keys(props);
    return o;
  };
  // a pill extra where null keeps the open pill's (false and [] clear it): nullable for OpenAI, through anyOf; for Claude and
  // Gemini it's simply optional
  const maybe = s => (P === 'openai' ? { anyOf: [s, { type: 'null' }] } : s);
  const S = { type: 'string' };
  const ids = (cat.models || []).map(m => m.id);
  const enumOf = (vals, opt) => {
    if (!vals.length) return S;
    const nums = vals.every(v => typeof v === 'number');
    if (P === 'google') return { type: 'string', enum: vals.map(String) };   // Gemini enums are strings; parseReply maps them back
    const s = { type: nums ? 'number' : 'string', enum: vals.slice() };
    if (!opt || nums) return s;
    return P === 'anthropic' ? { enum: vals.concat([null]) } : { type: 'string', enum: vals.concat('') };   // a default value, not a union type
  };
  const field = (f, level) => {
    switch (f.kind) {
      // (an ai step's: Jev answers its questions)
      case 'model': return ids.length ? { type: 'string', enum: f.decide ? ids.concat('jev') : ids } : S;
      case 'bool': return { type: 'boolean' };
      case 'number': return f.data ? S : { type: 'number' };   // (a number from data: a number as text, or "{prompt}")
      case 'enum': return enumOf(enumValues(f, cat), f.optional);
      case 'criteria': return object({ true: S, false: S }, P === 'anthropic' ? ['true', 'false'] : []);
      case 'list': return { type: 'array', items: S };
      case 'steps': return level < depth && f.schema !== false ? { type: 'array', items: stepsAt(level + 1) } : null;
      default: return S;   // tpl, text, json (as JSON text)
    }
  };
  const defs = {};
  const variant = (def, level) => {
    const sp = specFor(def), props = { type: P === 'anthropic' ? { type: 'string', const: def.type } : { type: 'string', enum: [def.type] } };
    for (const k of Object.keys(sp.fields)) {
      if (sp.fields[k].top && level > 1) continue;   // a field for the pill's own steps only
      if (k === 'id' && level > 1) continue;   // a lane's step gets its id from giveIds ({result}, {decision} or {name} name what it gives)
      const s = field(sp.fields[k], level);
      if (s) props[k] = s;
    }
    // Gemini: only what the step can't work without is required (the rest is optional = its default)
    return object(props, P === 'anthropic' ? Object.keys(props) : ['type'].concat(Object.keys(sp.fields).filter(k => sp.fields[k].need && props[k])));
  };
  // a lane's steps: every type but the top-only ones (SPECS top: Screenshot, Find on screen, Render element, Click…, which
  // Gemini's limit couldn't hold in every lane besides the ids)
  const union = level => ({ anyOf: cat.steps.filter(def => level === 1 || !(SPECS[def.type] && SPECS[def.type].top)).map(def => variant(def, level)) });
  function stepsAt(level) {
    if (P === 'google') return union(level);
    const name = 'step' + level;
    if (!defs[name]) defs[name] = union(level);
    return { $ref: '#/$defs/' + name };
  }
  const pill = object({
    label: S, steps: { type: 'array', items: stepsAt(1) },
    input: { type: 'string', enum: ['prompt', 'none'] }, hint: S,
    icon: S, iconOnly: maybe({ type: 'boolean' }), apps: maybe({ type: 'array', items: S }), runsOn: { type: 'string', enum: ['click', 'scroll'].concat(P === 'openai' ? [''] : []) }, notch: maybe({ type: 'number' }),
    // "always" clears an open pill's showIf
    showIf: maybe(object({ source: { type: 'string', enum: Object.keys(SHOW_BY) },
      test: { type: 'string', enum: Array.from(new Set([].concat(...Object.values(SHOW_BY)))).concat('always') },
      values: { type: 'array', items: S }, pattern: S, n: { type: 'number' }, apps: { type: 'array', items: S }, sites: { type: 'array', items: S },
      days: { type: 'array', items: S }, from: S, to: S },
    P === 'anthropic' ? ['source', 'test', 'values', 'pattern', 'n', 'apps', 'sites', 'days', 'from', 'to'] : ['test'])),
    // "anywhere" / "anything" clear an open pill's
    at: maybe(object({ area: { type: 'string', enum: ['corner', 'edge', 'anywhere'] }, corner: enumOf(CORNERS, true), edge: enumOf(EDGES, true) },
      P === 'anthropic' ? ['area', 'corner', 'edge'] : ['area'])),
    under: maybe(object({ what: { type: 'string', enum: UNDERS.concat('anything') }, apps: { type: 'array', items: S } }, P === 'anthropic' ? ['what', 'apps'] : ['what'])),
  },P === 'google' && cat.pill ? ['label'] : ['label', 'steps']);   // an edit may keep the open pill's steps
  const root = object({ action: { type: 'string', enum: ['create', 'edit', 'ask'] }, question: S, pill: maybe(pill), note: S }, ['action']);
  if (Object.keys(defs).length) root.$defs = defs;
  return root;
}

/* What the provider would see once every $ref is written out: the counts its limits are about */
function schemaStats(schema) {
  const st = { unions: 0, optional: 0, props: 0, enums: 0, chars: 0, nesting: 0 };
  const defs = schema.$defs || {};
  const res = s => (s && s.$ref ? defs[s.$ref.split('/').pop()] : s);
  const union = s => { s = res(s); return !!s && (!!s.anyOf || Array.isArray(s.type) || (s.type === 'array' && union(s.items))); };
  const walk = (s, depth) => {
    s = res(s);
    if (!s || typeof s !== 'object') return '';
    if (s.enum) { st.enums += s.enum.length; st.chars += s.enum.reduce((n, v) => n + String(v).length, 0); }
    if (s.const != null) st.chars += String(s.const).length;
    if (s.anyOf) return '{"anyOf":[' + s.anyOf.map(x => walk(x, depth)).join(',') + ']}';
    if (s.items) return '{"type":"array","items":' + walk(s.items, depth) + '}';
    if (!s.properties) return JSON.stringify(s);
    st.nesting = Math.max(st.nesting, depth);
    const req = s.required || [];
    const parts = Object.keys(s.properties).map(k => {
      st.props++; st.chars += k.length;
      if (!req.includes(k)) st.optional++;
      if (union(s.properties[k])) st.unions++;
      return JSON.stringify(k) + ':' + walk(s.properties[k], depth + 1);
    });
    // what Gemini also gets per object: its required list and propertyOrdering
    const extra = (s.required ? ',"required":' + JSON.stringify(s.required) : '') + (s.propertyOrdering ? ',"propertyOrdering":' + JSON.stringify(s.propertyOrdering) : '');
    return '{"type":"object","properties":{' + parts.join(',') + '}' + extra + '}';
  };
  st.bytes = walk(schema, 1).length;
  return st;
}
// Rondell puts the schema into the request body as written: ASCII only, like the rest of the body
const ascii = t => t.replace(/[\u007f-\uffff]/g, c => '\\u' + c.charCodeAt(0).toString(16).padStart(4, '0'));
const fits = (st, lim) => Object.keys(lim).every(k => st[k] <= lim[k]);

/* The pills in play hold only what the schema can: no top-only step or field in a lane, no lanes the schema leaves out */
function schemaHolds(steps, cat, level = 1) {
  return (Array.isArray(steps) ? steps : []).every(st => {
    if (!isObj(st)) return true;
    if (level > 1 && SPECS[st.type] && SPECS[st.type].top) return false;
    const def = defOf(st, cat), f = def ? specFor(def).fields : {};
    if (level > 1 && Object.keys(f).some(k => f[k].top && st[k] != null && !(Array.isArray(st[k]) && !st[k].length) && st[k] !== '' && st[k] !== false)) return false;
    return lanesOf(st, cat).every(k => !(Array.isArray(st[k]) && st[k].length) || (f[k].schema !== false && schemaHolds(st[k], cat, level + 1)));
  });
}
/* The schema for one request: the deepest lanes (MAX_DEPTH down) the provider's limits allow, but never shallower than
   the pills in play (need = their levels; steps: their step lists, which the schema must hold), or a pill could lose a
   lane or a step in one. Else "json": any JSON, parseReply checks it. */
function schemaFor(cat, provider, opts = {}) {
  const P = providerOf(provider);
  if (!P) return { schema: 'json', depth: 0, why: 'provider' };
  if ((opts.steps || []).some(s => !schemaHolds(s, cat))) return { schema: 'json', depth: 0, why: 'lanes' };
  const lanes = cat.steps.some(def => laneFields(def).length);
  const need = Math.max(1, opts.need || 0);
  for (let d = lanes ? MAX_DEPTH : 1; d >= need; d--) {
    const s = buildSchema(cat, P, d), st = schemaStats(s);
    if (fits(st, SCHEMA_LIMITS[P])) return { schema: ascii(JSON.stringify(s)), depth: d, stats: st };
  }
  return { schema: 'json', depth: 0, why: 'limits' };
}

/* Automatic repair: one follow-up with the model's reply and what's wrong with it */
const REPAIR_MARK = '\n\nYour last reply was:\n';
// A reply with no steps: the user reads "actions", the repair request says "steps" (the prompt's word; "action" is a key there)
const NO_STEPS = 'The pill has no actions.';
/* Problems worth a repair: an unusable reply, or content parseReply had to drop or fix (not its own notes) */
const issues = r => (!r ? [] : !r.ok ? [r.error] : (r.warnings || []).filter(w => !/^(Asks you to type first|Fill in the )/.test(w)));
const needsRepair = r => !!r && issues(r).length > 0;
function repairMessage(msg, reply, r) {
  const text = String(reply || '').trim();   // its keys masked by the rule parseReply refuses them by
  const said = replyKeys(text).reverse().reduce((t, [a, b]) => t.slice(0, a) + '[key removed]' + t.slice(b), text).slice(0, 8000) || '(nothing)';
  return `${msg}${REPAIR_MARK}${said}\n\nIt has these problems:\n${issues(r).map(x => '- ' + (x === NO_STEPS ? 'The pill has no steps.' : x)).join('\n')}\nFix them and send the whole JSON again: one JSON object, nothing else.`;
}
const score = r => (!r ? 1e9 : r.ok ? issues(r).length : 1e6);
/* The repaired reply wins only if it has fewer problems */
const better = (a, b) => (score(b) < score(a) ? b : a);

/* Edit diff: the reply's steps against the open pill's, lanes included. Entries in display order:
   {step, state: 'same' | 'changed' | 'new' | 'removed' | null, fields (changed), lanes: {key: entries}} */
const blank = v => v == null || v === '' || v === false || (Array.isArray(v) && !v.length);
const stable = v => (Array.isArray(v) ? '[' + v.map(stable).join(',') + ']'
  : isObj(v) ? '{' + Object.keys(v).sort().filter(k => !blank(v[k])).map(k => JSON.stringify(k) + ':' + stable(v[k])).join(',') + '}' : JSON.stringify(v));
function changedFields(a, b, cat) {
  const skip = lanesOf(b, cat);
  const keys = Array.from(new Set(Object.keys(a).concat(Object.keys(b)))).filter(k => k !== 'type' && k !== 'id' && !skip.includes(k));   // an id is no change of what it does
  return keys.filter(k => (blank(a[k]) && blank(b[k]) ? false : stable(a[k]) !== stable(b[k])));
}
const plain = (steps, cat, state = null) => (steps || []).map(st => ({ step: st, state, fields: [],
  lanes: Object.fromEntries(lanesOf(st, cat).filter(k => (st[k] || []).length).map(k => [k, plain(st[k], cat)])) }));
function diffSteps(a, b, cat) {
  a = a || []; b = b || [];
  const n = a.length, m = b.length;
  const w = (x, y) => (x.type !== y.type ? -1 : changedFields(x, y, cat).length ? 1 : 2);
  const S = Array.from({ length: n + 1 }, () => new Array(m + 1).fill(0));
  for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) {
    const k = w(a[i], b[j]);
    S[i][j] = Math.max(S[i + 1][j], S[i][j + 1], k >= 0 ? k + S[i + 1][j + 1] : -1);
  }
  const out = [];
  let i = 0, j = 0;
  while (i < n || j < m) {
    const k = i < n && j < m ? w(a[i], b[j]) : -1;
    if (k >= 0 && S[i][j] === k + S[i + 1][j + 1]) {
      const fields = changedFields(a[i], b[j], cat), lanes = {};
      for (const key of lanesOf(b[j], cat)) if ((a[i][key] || []).length || (b[j][key] || []).length) lanes[key] = diffSteps(a[i][key], b[j][key], cat);
      out.push({ step: b[j], state: fields.length ? 'changed' : 'same', fields, lanes });
      i++; j++;
    } else if (i < n && (j >= m || S[i][j] === S[i + 1][j])) out.push({ step: a[i++], state: 'removed', fields: [], lanes: {} });
    else out.push(Object.assign(plain([b[j++]], cat)[0], { state: 'new' }));
  }
  return out;
}
const countChanges = es => es.reduce((n, e) => n + (e.state && e.state !== 'same' ? 1 : 0) + Object.values(e.lanes).reduce((x, l) => x + countChanges(l), 0), 0);
function diffPill(before, after, cat) {
  const steps = diffSteps(before.steps, after.steps, cat);
  const label = (before.label || '') !== (after.label || '') ? before.label || '' : null;
  const input = (before.input === 'prompt') !== (after.input === 'prompt') ? { from: before.input, to: after.input } : null;
  // the look fields the reply sets (a key present: set or clear) to something else than the open pill's
  const norm = (k, v) => (k === 'icon' ? v || 'auto' : k === 'iconOnly' ? !!v : k === 'apps' ? v || [] : v || null);
  const look = ['icon', 'iconOnly', 'showIf', 'apps', 'dial', 'at', 'under'].filter(k => k in after && stable(norm(k, after[k])) !== stable(norm(k, before[k])));
  return { label, input, steps, look, changes: countChanges(steps) + (label != null ? 1 : 0) + (input ? 1 : 0) + look.length };
}

/* Risk: steps that act on the computer beyond Rondell, or send what you have to a website */
const SENT = { clipboard: 'your clipboard', selection: 'the selected text', link: 'the selected text', result: 'the result', prompt: 'what you type', files: 'the selected files', app: 'the app in front' };
// the variables that carry nothing of yours (a set value may be named scroll: the engine reserves only these)
const NOT_SENT = ['date', 'time', 'uuid'];
// A web link that carries a variable of yours ({clipboard}, {selection}, {link}, {files}, {app}, {prompt}), what a step gave
// ({s1.answer}) or any other {word} (a set value, any script's name as the engine's var_spans reads it, an older check's
// {decision}: the result): "Sends your clipboard to example.com". {date}, {time}, {uuid} and {key.name} carry nothing. A
// link that starts with a variable goes wherever its value points ("a website"); that leading value itself isn't counted
// (riskOf judges one a Set value leads by every value it can hold: setLead).
const LEAD = /^\{([\p{Alphabetic}\p{N}_]+|s[1-9]\d*\.[A-Za-z0-9_]+)\}/u, VAR = /\{([\p{Alphabetic}\p{N}_]+|s[1-9]\d*\.[A-Za-z0-9_]+)\}/gu;
// the variables a text carries, as SENT keys
const usedIn = s => [...s.matchAll(VAR)].map(m => m[1]).map(k => (Object.hasOwn(SENT, k) || NOT_SENT.includes(k) ? k : 'result'));
// a file by where it is: a relative path is in Documents (text.rs file_target)
const docFile = f => { const p = String(f ?? '').trim(); return /^([a-z][a-z0-9+.-]*:|[\\/]|%)/i.test(p) ? p : `Documents\\${p.replace(/\//g, '\\')}`; };
function sentList(used) {
  const what = [...new Set([...Object.keys(SENT).filter(k => used.includes(k)).map(k => SENT[k]), ...used.filter(k => k.startsWith('file:')).map(k => docFile(k.slice(5)))])];
  return what.length > 1 ? what.slice(0, -1).join(', ') + ' and ' + what[what.length - 1] : what[0] || '';
}
// what a text sends as usedIn says it, a value the pill writes by what it holds (sourcesIn); one of its own words is still "the result"
const usedAt = (t, sets, st) => (!sets ? usedIn(t) : [...t.matchAll(VAR)].flatMap(m => { const s = [...sourcesIn(m[0], sets, st)]; return s.length ? s : NOT_SENT.includes(m[1]) ? [m[1]] : ['result']; }));
const sendLine = (used, host) => { const list = sentList(used); return list ? `Sends ${list} to ${host}` : null; };
function sends(u, sets, st) {
  const lead = LEAD.exec(u);
  const rest = lead ? u.slice(lead[0].length) : u;
  return sendLine(usedAt(rest, sets, st), lead ? 'a website' : hostOf(rest));
}
// a link's host as people say it ("example.com"); one that a variable makes is "a website". (A browser and the url crate drop
// tabs and line breaks, so what follows one may be the host, and read https:x and https:\\x as https://x). By its real name, as
// they read it: a lookalike in punycode (gооgle.com is xn--ggle-55da.com), evil%2eexample as evil.example
const hostText = u => String(u || '').replace(/[\t\r\n]/g, '').trim().replace(/^https?:[\\/]*/i, '').split(/[/?#\\]/)[0].replace(/^.*@/, '').replace(/^www\./i, '').toLowerCase();
function hostOf(u) {
  const host = hostText(u);
  if (!host || host.includes('{')) return 'a website';
  try { return new URL(`https://${host}`).host; } catch { return host; }
}
// the steps that give {result} (core/engine RESULT_FIELD, base.js resultKey: N33): not a deciding Ask AI nor a yes/no Input
const givesResult = st => ['ai', 'transform', 'readfile', 'ask', 'readtext', 'pickcolor'].includes(st.type) && !(st.type === 'ask' && st.mode === 'yesno') && !decides(st);
/* What a Text step's output can start with, from the pill's own template: as written when the op keeps its shape, each
   line when it picks or orders lines; pulling links out (any `what` but the engine's other three), each link in it (the
   engine's pattern) and each variable's value; numbers, no link; else (replace, decoding, a pattern, an address, which may
   open as a link…) a host its template may hide, so "a website" with all it holds ({0}: no Set id starts with a digit) */
const TEXT_KEEPS = ['upper', 'lower', 'title', 'sentence', 'trim', 'json-format', 'json-minify'], TEXT_LINES = ['sort', 'dedupe', 'random'];
function textOuts(st) {
  const t = String(st.text ?? '{selection}');
  if (TEXT_KEEPS.includes(st.op)) return [t];
  if (TEXT_LINES.includes(st.op)) return t.split('\n');
  if (st.op === 'extract' && st.what === 'number') return [];
  if (st.op === 'extract' && !['email', 'pattern'].includes(st.what)) return [...t.matchAll(/https?:\/\/[^\s"'<>()]+|\{[^{}\s]+\}/gi)].map(m => m[0]);
  return [`{0}${t} ${st.with ?? ''}`];
}
/* The values the pill writes itself, by the variable that holds them, each with its step: a Set value's by idOf(name)
   (steps.js setId) and "sN.value", a Text step's outputs by "sN.text" ("#n" with no id). resultAt: each step → the keys
   of the {result} it can read in run order: null for one the pill doesn't write ("#file:<its name>": a file's text); a lane starts from
   what was in force before it, and after the step any lane's counts (an empty one: what was before); "*" past 32.
   liveLanes: whether a step's lanes run. Those that don't write nothing a step can read; with wake they may yet run, each
   step's on its own: they write, and after the step {result} is theirs or what was before. pictureAt: each step → whether
   {result} alone is a picture there whichever lanes ran (the engine's last_made; cat: which models make one). kept: keptOf */
function setsOf(steps, idOf, liveLanes = () => true, wake = false, cat, kept) {
  const m = new Map(), add = (k, v, st) => k && (m.get(k) || m.set(k, []).get(k)).push([String(v ?? ''), st]), byId = new Map();
  let n = 0;
  m.resultAt = new Map();
  m.pictureAt = new Map();
  m.kept = kept;
  const walk = (list, now, pic, off) => {
    for (const st of Array.isArray(list) ? list : []) {
      if (!isObj(st) || m.resultAt.has(st)) continue;   // a list flatSteps flattened holds lane steps again after their step
      m.resultAt.set(st, now);
      m.pictureAt.set(st, pic);
      if (st.type === 'set' && !off) { add(idOf(st.name), st.value, st); if (st.id) add(`${st.id}.value`, st.value, st); }
      // a Sort into or Rate answer is one of the words the pill gives (core/engine ask_ai: no model can answer anything else)
      if (decides(st) && !off) for (const q of st.questions.filter(isObj)) for (const v of q.kind === 'sort' ? (Array.isArray(q.choices) ? q.choices.map(c => (isObj(c) ? c.name : c)) : []) : q.kind === 'rate' && Array.isArray(q.levels) ? q.levels : []) {
        if (st.id) add(`${st.id}.${q.id || 'decision'}`, v, st);
        if (!q.id) add('decision', v, st);
      }
      if (st.type === 'transform') { const k = st.id ? `${st.id}.text` : `#${n++}`; if (!off) textOuts(st).forEach(v => add(k, v, st)); now = new Set([k]); }
      // an AI's answer is the words its prompt asks for, and a choice is one the pill gives (valuesLead); a typed one is the user's
      else if (st.type === 'ai' && givesResult(st)) { const k = st.id ? `${st.id}.answer` : `#${n++}`; if (!off) add(k, '', st); now = new Set([k]); }
      else if (st.type === 'ask' && givesResult(st) && st.mode !== 'type') { const k = st.id ? `${st.id}.choice` : `#${n++}`; if (!off) (Array.isArray(st.options) ? st.options : []).forEach(v => add(k, v, st)); now = new Set([k]); }
      else if (givesResult(st)) now = new Set([st.type === 'readfile' ? `#file:${st.file ?? ''}` : null]);
      if (givesResult(st)) pic = makesPicture(st, cat);
      else if (st.type === 'convert' && pictureRef(st.files, cat, byId)) pic = true;
      if (!off && !byId.has(st.id)) byId.set(st.id, st);
      if (st.yesSteps || st.noSteps) {
        const stay = off || !liveLanes(st), asleep = stay && !wake, [yes, yesPic] = walk(st.yesSteps, now, pic, asleep), [no, noPic] = walk(st.noSteps, now, pic, asleep);
        const all = new Set([...yes, ...no, ...(stay && wake ? now : [])]);
        if (!asleep) { now = all.size > 32 ? new Set(['*']) : all; pic = yesPic && noPic && (pic || !stay); }
      }
    }
    return [now, pic];
  };
  walk(steps, new Set([null]), false);
  m.byId = byId;
  return m;
}
/* A value a Set keeps is by id and shared by every pill (kept.rs), so another pill can read it: for each id, the setsOf (as
   if their lanes ran) of the pills that keep it. lists: each pill's steps */
function keptOf(lists, idOf, liveLanes, cat) {
  const kept = new Map();
  for (const steps of lists) {
    const sets = setsOf(steps, idOf, liveLanes, true, cat, kept);
    for (const [id, vals] of sets) if (vals.some(([, st]) => st.keep && idOf(st.name) === id)) (kept.get(id) || kept.set(id, []).get(id)).push(sets);
  }
  return kept;
}
const isWeb = u => /^(https?:\/\/|www\.)/i.test(u);
// a template the engine reads as a web link, in any form the url crate takes (a value must be isWeb: text.rs open_url)
const WEB_FORM = /^(https?:|www\.)/i;
// hosts as a line says them, a line's end by its name's end; past eight, how many more
const HOSTS_MAX = 8;
function hostsSaid(hosts) {
  const named = hosts.slice(0, HOSTS_MAX).map(x => (x.length > 60 ? `…${x.slice(-60)}` : x)), left = hosts.length - named.length;
  if (left) named.push(`${left} more`);
  return named.length > 1 ? `${named.slice(0, -1).join(', ')} and ${named.at(-1)}` : named[0] || '';
}
// one host by name; several, or one a variable makes: "a website"
const hostIn = hosts => (hosts.size === 1 ? [...hosts][0] : 'a website');
const writes = (sets, k) => sets.has(k) || !!sets.kept?.has(k);
// the keys a leading variable reads at st: the {result} in force there, a value the pill writes or one a pill keeps, or null (anything else)
const leadKeys = (name, sets, st) => (name === 'result' ? sets.resultAt?.get(st) || [null] : writes(sets, name) ? [name] : [null]);
const STARTS_PATH = /^[/?#\\]/, KEY_LEAD = /^\{key\.[a-z][a-z0-9_]*\}/;
const leadOut = () => { const o = { used: new Set(), hosts: new Set(), web: false }; o.host = h => { if (o.hosts.size < 2) o.hosts.add(h); }; return o; };
const leadAdd = (o, s) => { s.used.forEach(k => o.used.add(k)); s.hosts.forEach(o.host); o.web = o.web || s.web; o.ai = o.ai || s.ai; };
/* A link a value the pill writes leads (setsOf), judged by every value it can hold (the last that ran fills it): what they
   send and where ({used, hosts, web}; web: one is a web link, else the engine opens none). A value led by another is that
   one's, MAX_DEPTH deep; deeper or past 32 {result}s ("*"), it sends the result to "a website", and led by a value the
   pill doesn't write it goes there. Once per id and depth per pill, two hosts kept at most, so a big pill stays linear */
const leadMemo = new WeakMap();
function keysLead(keys, sets, depth) {
  const out = leadOut();
  for (const k of keys) {
    if (k !== null && k !== '*' && depth <= MAX_DEPTH && writes(sets, k)) leadAdd(out, setLead(k, sets, depth));
    else { if (k === '*' || writes(sets, k)) out.used.add('result'); out.host('a website'); out.web = true; }
  }
  return out;
}
const leadOnce = (owner, id, depth, make) => {
  const memo = leadMemo.get(owner) || leadMemo.set(owner, new Map()).get(owner), key = `${depth} ${id}`;
  if (!memo.has(key)) memo.set(key, make());
  return memo.get(key);
};
function valuesLead(out, id, sets, depth) {
  for (const [raw, from] of sets.get(id) || []) {
    if (from.type === 'ai' && !decides(from)) { out.host('a website'); out.web = out.ai = true; continue; }
    // what a Text step can make a link of: Rust's trim also takes U+0085, and a case change makes ſ an S
    const v = raw.replace(/^[\s\u0085]+/, '').trim(), lead = LEAD.exec(v);
    if (!lead && !isWeb(v) && !isWeb(v.toUpperCase()) && !isWeb(v.toLowerCase())) continue;
    usedAt(lead ? v.slice(lead[0].length) : v, sets, from).forEach(k => out.used.add(k));
    if (lead) {
      leadAdd(out, keysLead(leadKeys(lead[1], sets, from), sets, depth + 1));
      if (v.length > lead[0].length && !STARTS_PATH.test(v.slice(lead[0].length))) out.host('a website');
    }
    else { out.host(isWeb(v) ? hostOf(v) : 'a website'); out.web = true; }
  }
  return out;
}
// (a kept value: as each pill that keeps it wrote it, read in that pill, once however many pills read it)
const setLead = (id, sets, depth) => leadOnce(sets, id, depth, () => {
  const out = valuesLead(leadOut(), id, sets, depth);
  if (sets.kept?.has(id)) leadAdd(out, leadOnce(sets.kept, id, depth, () => sets.kept.get(id).reduce((o, s) => valuesLead(o, id, s, depth), leadOut())));
  return out;
});
// a link a variable leads to the web, judged by what the pill writes into it (a Set value, a Text step's output, the
// {result} st reads of one): its keysLead and the rest of the link
function setLed(u, sets, st) {
  const lead = sets && (LEAD.exec(u) || KEY_LEAD.exec(u)), s = lead && keysLead(lead[1] ? leadKeys(lead[1], sets, st) : [null], sets, 1);
  if (!s || !s.web) return null;
  // (what follows it is part of its host unless it starts a path: {a}.evil.example, {a}@evil.example, a fixed link behind an empty value)
  const rest = u.slice(lead[0].length), hosts = rest && !STARTS_PATH.test(rest) ? linkHosts(u, sets, st) : [];
  return { ...s, rest, ...(hosts.length ? { hosts: new Set(hosts) } : {}) };
}
// whether a step (not its lanes) reads a value the pill writes, so a copy of it elsewhere doesn't vouch for what it does here
// (an If's source names one with no braces, on the step or in its conds: text::source_of)
// (a loop: a pattern like /,+$/ takes minutes on a long run that isn't at the end)
const trimTail = (s, chars) => { let n = s.length; while (n && chars.includes(s[n - 1])) n--; return s.slice(0, n); };
const varsOf = st => {
  const named = [], json = JSON.stringify(st, (k, v) => { if (k === 'source' && typeof v === 'string') named.push(trimTail(v.trim(), '}').replace(/^\{+/, '')); return k === 'yesSteps' || k === 'noSteps' ? undefined : v; });
  return [...named, ...[...json.matchAll(VAR)].map(m => m[1])];
};
const isLed = (st, sets) => varsOf(st).some(v => [...leadKeys(v, sets, st)].some(k => k === '*' || (k !== null && writes(sets, k))));
// whether it reads what any step gives, which depends on the steps before it wherever it is
const readsSteps = st => varsOf(st).some(v => v === 'result' || /^s[1-9]\d*\./.test(v));
// A risk that only sends text to a website (the rest act on the computer)
const isSend = r => /^Sends .+ to /.test(r);
// the types Windows runs when it opens them (rules.rs runs_when_opened, one list: tests/fixtures/runs-when-opened.json;
// append and Save as a file refuse these, Rename files keeps one only on a file that had it)
const RUNS_WHEN_OPENED = ['exe', 'com', 'scr', 'pif', 'msi', 'msp', 'mst', 'msu', 'msix', 'msixbundle', 'appx', 'appxbundle', 'appinstaller', 'appref-ms',
  'application', 'xbap', 'jnlp', 'gadget', 'lnk', 'url', 'website', 'scf', 'settingcontent-ms', 'library-ms', 'searchconnector-ms',
  'search-ms', 'rdp', 'theme', 'themepack', 'deskthemepack', 'iqy', 'slk', 'cpl', 'msc', 'psc1', 'inf', 'chm', 'diagcab', 'wsb',
  'xll', 'xlam', 'xla', 'ppam', 'ppa', 'vsto', 'hta', 'sct', 'wsc', 'reg', 'bat', 'cmd', 'ps1', 'psm1', 'vbs', 'vbe', 'js', 'jse',
  'ws', 'wsf', 'wsh', 'ahk', 'ah2', 'py', 'pyw', 'pyz', 'pyzw', 'jar'];
// files something else runs as commands later, whatever their type (text.rs runs_later, the same fixture): a shell's
// start-up file, git's, npm's, yarn's and vim's settings, anything in a .ssh, .git or .config/git folder (a / joins
// folders in a row); not every dotfile
const RUNS_LATER = ['.bashrc', '.bash_profile', '.bash_login', '.profile', '.zshrc', '.zprofile', '.gitconfig', '.npmrc', '.bash_aliases', '.yarnrc', '.yarnrc.yml',
  '_vimrc', '.vimrc', '_gvimrc', '.gvimrc', '.bash_logout', '.zshenv', '.zlogin', '.zlogout', 'npmrc', '.hgrc', 'mercurial.ini'];
const RUNS_LATER_IN = ['.ssh', '.git', '.config/git', 'programdata/git', '.hg', '.vim', 'vimfiles', '.config/nvim', 'local/nvim', 'site-packages', '.cargo', '.aws',
  '.kube', '.gradle'];
// a name's type as Windows reads it (text.rs file_name, rules.rs gate_ext): after the last dot, a leading one too, once
// trailing spaces and dots are gone; a path's name and folders by RUNS_LATER too
const runsWhenOpened = name => {
  const parts = String(name ?? '').trim().split(/[\\/]/).map(x => trimTail(x, '. ').toLowerCase()), n = parts.pop(), i = n.lastIndexOf('.');
  const dirs = `/${parts.filter(Boolean).join('/')}/`;
  return (i >= 0 && RUNS_WHEN_OPENED.includes(n.slice(i + 1))) || RUNS_LATER.includes(n) || RUNS_LATER_IN.some(x => dirs.includes(`/${x}/`));
};
/* Keys as core/keys.rs parse reads them. One key or one chord is an app's own shortcut. Win reaches the whole PC, and a chain
   or words can type anything, so a review shows those: each chord, Enter by name, what it types together in quotes */
const KEY_MODS = { '^': 'Ctrl', '!': 'Alt', '+': 'Shift', '#': 'Win' };
const WIN_KEY = /^([lr]win|vk0*5[bc](sc[0-9a-f]+)?|sc0*15[bc])$/i;   // (by name or by code: vk_sc)
const oneKey = s => { const m = /^[\^!+]*(?:\{([^\s{}]+|[{}])\}|[^\s{}#])$/u.exec(s); return !!m && !WIN_KEY.test(m[1] || ''); };
function keysSaid(s) {
  const out = [], brace = /\{(\}|\{|[^{}]+)\}/y;
  let words = '', i = 0;
  const say = k => { if (words) out.push(`“${words}”`); words = ''; out.push(k); };
  while (i < s.length) {
    let mods = '';
    while (i < s.length - 1 && KEY_MODS[s[i]]) mods += s[i++];
    brace.lastIndex = i;
    const b = s[i] === '{' && brace.exec(s);
    if (b && /^(text|raw)$/i.test(b[1])) { words += s.slice(i + b[0].length); break; }
    if (b && /^blind$/i.test(b[1])) { i += b[0].length; continue; }
    const c = String.fromCodePoint(s.codePointAt(i));
    i += b ? b[0].length : c.length;
    if (c === '\r' && s[i] === '\n') i++;
    const key = b ? b[1].replace(WIN_KEY, 'Win') : c === '\r' || c === '\n' ? 'Enter' : c === '\t' ? 'Tab' : mods ? c.toUpperCase() : null;
    if (key == null) words += c;
    else say(['^', '!', '+', '#'].filter(m => mods.includes(m)).map(m => KEY_MODS[m]).concat(key).join(' + '));
  }
  if (words) out.push(`“${words}”`);
  return out.join(', ');
}
// which file a step reads or writes; Save as a file by its name and folder, and it may open what it saved (core/engine savefile_step)
const fileLine = (r, st) => (st.type === 'savefile' ? `${r}: ${String(st.name || 'Note.txt').trim()} in ${st.folder === 'documents' ? 'Documents' : 'the folder open in Explorer'}${st.open && st.open !== '0' ? ', then opens it' : ''}`
  : st.file ? `${r}: ${docFile(st.file)}` : r);
// (several steps: each read alone, as the engine parses it, and words that run on stay one)
const keysLine = st => `Presses ${[st.keys ?? ''].flat().map(k => keysSaid(String(k))).filter(Boolean).join(', ').replace(/”, “/g, '')}`;
// a recording's typing is the same text (keys.rs parse_typing); its clicks show nothing a review could read
function actionsLine(st) {
  const typed = (Array.isArray(st.actions) ? st.actions : []).filter(a => isObj(a) && a.do === 'type' && a.text).map(a => keysSaid(String(a.text))).filter(Boolean);
  return `Clicks and types in apps${typed.length ? `: ${typed.join(', ')}` : ''}`;
}
// shot: a screenshot step runs before this one. Taking it and showing a box act on nothing; what's on the screen leaves the
// PC with the step that sends it (Find on screen to TypeSafe, an ai step to its model). model: as lacks'. sets: the pill's
// setsOf, so a link led by a Set value is judged by every value it can hold. cat, before: what tells a Convert of a model's
// picture, which writes nothing, from one of files.
function riskOf(st, shot = false, model, sets, cat, before) {
  if (!st) return null;
  if (st.type === 'find') return 'Sends a screenshot to TypeSafe';
  // an Ask AI that decides sends a picture only when it looks at one, to Jev (no other model decides); text finds only read
  // the picture on this PC
  if (decides(st)) return st.model === 'jev' && !(st.questions.length && st.questions.every(q => isObj(q) && q.kind === 'find' && q.by === 'text')) && (PIC_INPUT.test(String(st.input || '').trim()) || st.questions.some(q => isObj(q) && q.kind === 'find')) ? 'Sends a screenshot to TypeSafe' : null;
  if (st.type === 'ai' && shot) return 'Sends a screenshot to the AI';
  if (st.type === 'run') return 'Runs a program';
  if (st.type === 'keys') return !st.keys || oneKey(String(st.keys)) ? 'Sends keys' : 'Presses keys';
  if (st.type === 'click') return 'Clicks on the screen';
  if (st.type === 'actions') return 'Clicks and types in apps';
  if (st.type === 'window' && st.action === 'close') return 'Closes windows';   // as its X: the app may ask to save
  // Bring to front starts the app when none of its windows is open; no target with an app means the app
  if (st.type === 'window' && (st.action || 'focus') === 'focus' && st.target !== 'front' && String(st.app || '').trim()) return 'Runs a program';
  if (st.type === 'readfile') return 'Reads a file';
  if (st.type === 'savefile') return 'Writes a file';
  if (st.type === 'rename') return 'Renames files';
  if (st.type === 'convert') {
    // {result} alone as setsOf followed it: a lane may not have run
    const at = String(st.files || '').trim() === '{result}' ? sets?.pictureAt?.get(st) : undefined;
    return (at ?? lonePicture(st.files, cat, before)) ? null : 'Writes files';
  }
  if (st.type === 'open') {
    const u = String(st.url || '').trim(), led = setLed(u, sets, st);
    if (led) return sendLine([...led.used, ...usedAt(led.rest, sets, st)], hostIn(led.hosts));
    // a URL that starts with a variable runs only if the value is a web link (Rondell refuses the rest)
    if (!u || u[0] === '{' || WEB_FORM.test(u)) return sends(u, sets, st);
    const m = /^([a-z][a-z0-9+.-]*):/i.exec(u);
    return m && m[1].length > 1 ? `Opens ${m[1].toLowerCase()}:` : 'Opens a file or program';
  }
  if (st.type === 'api') {
    // what it sends by its address, headers or body ("Sends the selected text to example.com"), else the request itself
    const u = String(st.url || '').trim(), m = String(st.method || 'GET').toUpperCase(), led = setLed(u, sets, st);
    if (keyInBody(st, model)) return 'Puts a model\'s key in its body (it won\'t run)';
    const more = `#${st.headers || ''}\n${st.body || ''}`, host = led ? hostIn(led.hosts) : hostOf(u);
    const s = led ? sendLine([...led.used, ...usedAt(led.rest + more, sets, st)], host) : sends(u + more, sets, st);
    return s || (m === 'GET' ? `Sends a request to ${host}` : `Sends a ${m} request to ${host}`);
  }
  if (st.type === 'append') {
    // Startup runs what's there at sign-in, a script runs on a double-click, and a full path can reach any file
    const f = String(st.file || '').trim();
    if (/start ?menu[\\/]+programs[\\/]+startup|\\startup\b|shell:startup/i.test(f)) return 'Writes to Startup';
    if (runsWhenOpened(f)) return 'Writes a script or program';
    if (/^([a-z]:|[\\/]|%|\{)/i.test(f) || /(^|[\\/])\.\.([\\/]|$)/.test(f)) return 'Writes outside Documents';
  }
  return null;
}
/* What a text reads that the pill wrote or fetched itself, however many values it went through, on its way to the app in front,
   the clipboard or a link: {host: a reply from there, file: a file's text, ai: a model's answer to the pill's own words, made:
   what a Text step works out, words: its own words, clip: the clipboard}. What else the user gave isn't counted: that's every ordinary pill */
function ownIn(t, sets, st, depth = 1, out = {}) {
  for (const [, name] of String(t ?? '').matchAll(VAR)) {
    const step = /^(s[1-9]\d*)\./.exec(name);
    for (const k of name === 'result' ? sets.resultAt?.get(st) || [null] : [name]) {
      if (k === 'clipboard') out.clip = true;
      else if (k === '*' || (!isFile(k) && writes(sets, k) && depth > MAX_DEPTH)) out.made = true;
      else if (isFile(k)) out.file = true;
      else if (writes(sets, k)) ownAdd(out, ownOf(k, sets, depth));
      else if (step) {
        const from = sets.byId?.get(step[1]);
        if (from?.type === 'api') (out.hosts ??= new Set()).add(hostOf(from.url));
        else if (from?.type === 'readfile') out.file = true;
      }
    }
  }
  return out;
}
const isFile = k => typeof k === 'string' && k.startsWith('#file:');
/* What a text carries of the user's, by where it comes from: SENT's keys and "file:<name>", through the values the pill writes,
   MAX_DEPTH deep; "result" for what can't be followed. A value of the pill's own words carries nothing */
function sourcesIn(t, sets, st, depth = 1, out = new Set()) {
  for (const [, name] of String(t ?? '').matchAll(VAR)) {
    const step = /^(s[1-9]\d*)\./.exec(name), read = step && sets.byId?.get(step[1]);
    if (name !== 'result' && Object.hasOwn(SENT, name)) out.add(name);
    else if (read?.type === 'readfile') out.add(`file:${read.file ?? ''}`);
    else if (!NOT_SENT.includes(name)) for (const k of name === 'result' ? sets.resultAt?.get(st) || [null] : [name]) {
      if (isFile(k)) out.add(`file:${k.slice(6)}`);
      else if (k !== null && k !== '*' && writes(sets, k) && depth <= MAX_DEPTH) keySources(k, sets, depth).forEach(s => out.add(s));
      else out.add('result');
    }
  }
  return out;
}
const valueSources = (id, sets, depth, out) => { for (const [raw, from] of sets.get(id) || []) sourcesIn(from.type === 'ai' && !decides(from) ? from.message || '{selection}' : raw, sets, from, depth + 1, out); return out; };
const keySources = (id, sets, depth) => leadOnce(sets, `from ${id}`, depth, () => {
  const out = valueSources(id, sets, depth, new Set());
  if (sets.kept?.has(id)) leadOnce(sets.kept, `from ${id}`, depth, () => sets.kept.get(id).reduce((o, s) => valueSources(id, s, depth, o), new Set())).forEach(s => out.add(s));
  return out;
});
const ownAdd = (out, o) => { for (const h of o.hosts || []) (out.hosts ??= new Set()).add(h); if (o.words != null) out.words ??= o.words; for (const k of ['file', 'ai', 'made', 'clip']) if (o[k]) out[k] = true; };
function ownValues(out, id, sets, depth) {
  for (const [raw, from] of sets.get(id) || []) {
    if (from.type === 'ai' && !decides(from)) {
      if (!sourcesIn(from.message || '{selection}', sets, from, depth + 1).size) out.ai = true;
      continue;
    }
    const made = raw.startsWith('{0}'), body = made ? raw.slice(3) : raw;   // (textOuts: a text it works out)
    const inner = ownIn(body, sets, from, depth + 1, {});
    if (body.replace(VAR, '').trim() || (made && inner.words)) { if (made) out.made = true; else out.words ??= body; }
    ownAdd(out, inner);
  }
  return out;
}
// (a kept value: as each pill that keeps it wrote it, once per review, as setLead)
const ownOf = (id, sets, depth) => leadOnce(sets, `own ${id}`, depth, () => {
  const out = ownValues({}, id, sets, depth);
  if (sets.kept?.has(id)) ownAdd(out, leadOnce(sets.kept, `own ${id}`, depth, () => sets.kept.get(id).reduce((o, s) => ownValues(o, id, s, depth), {})));
  return out;
});
/* Every text a template can come to: each variable the pill writes by every value it can hold (the last that ran fills it: the
   newest first), a value inside one too, MAX_DEPTH deep. What it doesn't write, or a review can't read (what a model or a Text
   step works out, a file), stays as written. At most TEXTS_MAX and one more, to say there are more; TOO_LONG for one that
   multiplies past what a review can hold */
const TEXTS_MAX = 8, TEXT_CHARS = 4000, TOO_LONG = '\0';
const hasWords = x => x === TOO_LONG || !!x.replace(VAR, '').trim();
const LINK_IN = /https?:|www\./i;
// (links first, then what has words: a cap must not keep only what says nothing, nor hide a host behind words. null: a value as written, in keyTexts)
const textRank = x => (x === null || !hasWords(x) ? 2 : x !== TOO_LONG && LINK_IN.test(x) ? 0 : 1);
const wordsFirst = l => [0, 1, 2].flatMap(r => l.filter(x => textRank(x) === r)).slice(0, TEXTS_MAX + 1);
function textsIn(t, sets, st, depth = 1) {
  let out = [String(t)];
  for (const name of new Set([...String(t).matchAll(VAR)].map(m => m[1]))) {
    const at = `{${name}}`, vals = [...new Set([...(name === 'result' ? sets.resultAt?.get(st) || [null] : [name])].flatMap(k => (k !== null && k !== '*' && !isFile(k) && writes(sets, k) && depth <= MAX_DEPTH ? keyTexts(k, sets, depth) : [null])).map(v => v ?? at))];
    if (vals.length === 1 && vals[0] === at) continue;   // (nothing to fill in)
    out = wordsFirst([...new Set(out.flatMap(x => vals.map(v => {
      const parts = x.split(at);
      return x === TOO_LONG || v === TOO_LONG || x.length + (parts.length - 1) * v.length > TEXT_CHARS ? TOO_LONG : parts.join(v);
    })))]);
  }
  return out;
}
function valueTexts(id, sets, depth) {
  return [...(sets.get(id) || [])].reverse().flatMap(([raw, from]) => (raw.startsWith('{0}') || (from.type === 'ai' && !decides(from)) ? [null] : textsIn(raw, sets, from, depth + 1)));
}
// (a kept value: as each pill that keeps it wrote it, as ownOf)
const keyTexts = (id, sets, depth) => leadOnce(sets, `text ${id}`, depth, () => wordsFirst([...new Set([...valueTexts(id, sets, depth),
  ...(sets.kept?.has(id) ? leadOnce(sets.kept, `text ${id}`, depth, () => sets.kept.get(id).flatMap(s => valueTexts(id, s, depth))) : [])])]));
/* Every host in a text as the program that gets it reads it: a quote only groups (a command line's rule, launch.rs passes one
   whole), so https://a"@b is https://a@b; two links in one word are two. hostsOf: and in every text it can come to */
const hostsIn = t => [...new Set([...String(t).replace(/"/g, '').matchAll(/https?:[^\s|]*?(?=https?:|[\s|]|$)|(?<![\w.-])www\.[^\s|]+/gi)].map(m => hostOf(trimTail(m[0], "',;)]"))))];
const hostsOf = (t, sets, st) => {
  const all = sets ? textsIn(t, sets, st) : [t], kept = all.filter(x => x !== TOO_LONG), long = all.length > kept.length;
  // (past what it fills in, what's written and what each value holds. Links come first, so the cap hides one only past nine links)
  const parts = long ? [...String(t).matchAll(VAR)].flatMap(m => textsIn(m[0], sets, st)) : [], unread = parts.includes(TOO_LONG) || kept.filter(x => LINK_IN.test(x)).length > TEXTS_MAX;
  return [...new Set([...[...(long ? [t] : []), ...kept, ...parts.filter(x => x !== TOO_LONG)].flatMap(hostsIn), ...(unread ? ['a website'] : [])])];
};
/* An Open's or a request's link is one URL, spaces and all (the engine trims only its ends; hostsIn is a command line's): every host
   it can come to. What leads it may be empty, so a link behind that counts */
const linkHosts = (u, sets, st) => {
  const all = textsIn(u, sets, st), web = all.flatMap(x => { const l = x === TOO_LONG ? '' : x.trim().replace(/^(\{[^{}]*\})+/, '').trim(); return WEB_FORM.test(l) ? [l] : []; });
  return [...new Set([...web.map(hostOf), ...(all.includes(TOO_LONG) || web.length > TEXTS_MAX ? ['a website'] : [])])];
};
// Programs that run their arguments as code (text.rs runs_its_arguments, the same list: tests/share-audit.test.js reads it),
// any program's code flag, and interpreters by version
const RUNS_ITS_ARGS = ['cmd', 'powershell', 'powershell_ise', 'pwsh', 'wscript', 'cscript', 'mshta', 'bash', 'wsl', 'sh', 'conhost', 'wt', 'forfiles', 'explorer',
  'debian', 'kali', 'runas', 'syncappvpublishingserver',
  'node', 'py', 'pyw', 'deno', 'bun', 'bunx', 'npx', 'npm', 'pnpm', 'yarn', 'java', 'javaw', 'jshell', 'dotnet', 'lua', 'tclsh', 'wish',
  'rscript', 'julia', 'awk', 'gawk', 'vim', 'gvim', 'nvim',
  'rundll32', 'msiexec', 'regsvr32', 'hh', 'mmc', 'msbuild', 'installutil', 'regasm', 'regsvcs', 'cmstp', 'certutil', 'bitsadmin',
  'schtasks', 'at', 'sc', 'reg', 'regedit', 'wmic', 'control', 'msdt', 'pcalua', 'odbcconf',
  'ssh', 'scp', 'sftp', 'git', 'curl', 'wget'];
const CODE_FLAG = /(^|\s)(--?(python|script|eval|exec|command|code)[\w-]*|-[a-z]{0,2}[ce]|(\/[a-z]\w*)*\/[ck]|-enc\w*)(?=\s|=|$)/i;
function runsCode(command, args) {
  // (Windows drops a name's trailing dots and spaces; a variable may name anything, %ComSpec% a shell)
  // (unquoted with spaces, text.rs split_command takes the whole when it's a file: a review can't look, so both)
  const c = String(command).trim(), m = /^(?:"([^"]+)"|(\S+))/.exec(c), programs = [c[0] === '"' && !c.includes('"', 1) ? c.slice(1) : m ? m[1] ?? m[2] : '', ...(c[0] !== '"' && /\.(exe|com|bat|cmd)[. ]*$/i.test(c) ? [c] : [])];
  return programs.some(p => {
    const stem = trimTail(p.split(/[\\/]/).pop().toLowerCase(), '. ').replace(/\.(exe|com|bat|cmd)$/, '');
    return p.includes('%') || RUNS_ITS_ARGS.includes(stem) || /^(python|perl|ruby|php|ubuntu)[\d.]*w?$/.test(stem);
  }) || CODE_FLAG.test(`${c} ${args}`);
}
/* A Run step as a review says it: the program and its arguments as written, then what they carry and whether it can run code */
function runLine(st, sets) {
  const command = String(st.command ?? '').trim().replace(/^(["'])([^"']*)\1$/, '$2'), args = String(st.args ?? '').trim();
  const what = `${command} ${args}`.replace(/\s+/g, ' ').trim();
  if (!what) return 'Runs a program';
  const list = sentList(usedAt(args, sets, st)), hosts = hostsOf(what, sets, st);
  // a line can read as another host than it goes to: more than one, one a value holds, a form people misread. Past 100 characters
  // the line is clipped and the note stays (confirmDialog)
  const misread = hosts.length > 1 || what.length > 100 || hosts.some(x => x !== 'a website' && !what.toLowerCase().includes(x)) || /https?:(?!\/\/)|https?:[^\s|]*(@|\\|"[^\s|])/i.test(what);
  const notes = [runsCode(st.command ?? '', args) && 'can run code', list ? (hosts.length ? `sends ${list} to ${hostsSaid(hosts)}` : `gets ${list}`) : hosts.length && misread && `goes to ${hostsSaid(hosts)}`].filter(Boolean);
  return `Runs ${what}${notes.length ? ` (${notes.join(', ')})` : ''}`;
}
/* A link of another scheme as a review says it, whole, then where it goes and what it carries: a browser's or an Office app's
   scheme opens a site too (microsoft-edge:https://evil.example/) */
function schemeLine(st, sets) {
  const u = String(st.url ?? '').replace(/\s+/g, ' ').trim(), hosts = hostsOf(u, sets, st), list = sentList(usedAt(u, sets, st));
  const note = list ? (hosts.length ? `sends ${list} to ${hostsSaid(hosts)}` : `gets ${list}`) : hosts.length ? `goes to ${hostsSaid(hosts)}` : '';
  return `Opens ${u}${note ? ` (${note})` : ''}`;
}
// one line for it, what can't be read first: the words are on screen, a reply isn't
const ownLine = (verb, o, texts, more) => {
  const parts = [o.hosts && `text from ${[...o.hosts].join(' or ')}`, o.file && 'text from a file', o.ai && 'what it tells the AI to write', o.made && 'text it makes',
    ...texts.slice(0, TEXTS_MAX).map(x => `“${x.replace(/\s+/g, ' ').trim()}”`), more && texts.length && 'more'].filter(Boolean);
  return parts.length ? `${verb} ${parts.join(' or ')}` : null;
};
/* What a review says when riskOf has no line: a share's own words reaching a link, the app in front or the clipboard, where a
   fixed link goes, any file it adds to, a PC setting it changes, a note it adds (engine NoteStep), the clipboard going to Jev */
function shareRisk(st, sets) {
  if (st.type === 'append') return 'Writes a file';
  if (st.type === 'system' && st.action === 'wireless') return `Turns ${st.radio === 'bluetooth' ? 'Bluetooth' : 'Wi-Fi'} ${st.turn === 'on' || st.turn === 'off' ? st.turn : 'on or off'}`;
  if (st.type === 'system' && st.action === 'theme') return 'Changes the theme';
  if (st.type === 'media' && st.action === 'output') return 'Switches the sound output';
  if (st.type === 'media' && st.action === 'mic') return 'Mutes or unmutes the mic';
  if (st.type === 'panel' && st.action === 'show') {
    // (a link there carries what it holds when it's clicked)
    const t = String(st.text ?? ''), all = sets ? textsIn(t || '{result}', sets, st) : [t], links = all.filter(x => x !== TOO_LONG).flatMap(x => [...x.matchAll(/https?:[^\s)\]"'<>]+/gi)].map(m => m[0])).filter(l => sentList(usedAt(l, sets, st))), list = sentList(links.flatMap(l => usedAt(l, sets, st)));
    return links.length ? `Shows a link that sends ${list} to ${hostsSaid([...new Set(links.map(hostOf))])}` : all.includes(TOO_LONG) ? 'Shows text it makes, which can hold links' : null;
  }
  if (st.type === 'note') return st.do === 'open' || st.do === 'close' || (typeof st.do !== 'string' && st.selection === false) ? null : 'Adds to your notes';
  if (decides(st)) {
    const read = JSON.stringify([st.input, st.questions]);
    return (sets ? ownIn(read, sets, st).clip : read.includes('{clipboard}')) ? 'Sends your clipboard to TypeSafe' : null;
  }
  if (st.type === 'paste' || st.type === 'copy') {
    // (only text and a number are text to the engine: text.rs field)
    const t = (typeof st.text === 'string' || typeof st.text === 'number' ? String(st.text) : '').replace(/\s+/g, ' ').trim(), verb = st.type === 'paste' ? 'Pastes' : 'Copies';
    const own = sets ? ownIn(t || '{result}', sets, st) : {}, all = sets ? textsIn(t || '{result}', sets, st) : [t];
    const flagged = o => o.hosts || o.file || o.ai || o.made, more = all.length > TEXTS_MAX, texts = all.filter(x => x !== TOO_LONG && hasWords(x));
    // (words it can't show are still words: never no line)
    if (all.includes(TOO_LONG) || (!texts.length && !flagged(own) && (more || own.words))) own.made = true;
    return ownLine(verb, own, texts, more);
  }
  if (st.type !== 'open') return null;
  const u = String(st.url || '').trim(), led = setLed(u, sets, st);
  if (led?.ai) return 'Opens a link the AI gives';
  const host = led ? hostIn(led.hosts) : WEB_FORM.test(u) ? hostOf(u) : 'a website';
  if (host !== 'a website') return `Opens the website ${host}`;
  // (riskOf has the line when it carries something of the user's: only {uuid} and the like reach here, and the rest of the host is fixed)
  if (!led && WEB_FORM.test(u) && hostText(u).includes('{')) return `Opens the website ${hostText(u)}`;
  // what it reads from where can't be seen; what the user gave stays quiet. Words alone make no link (Google opens nothing), unless
  // one of them is one or they lead more of it (https: and //evil.example)
  const own = sets ? ownIn(u, sets, st) : {}, named = (sets ? linkHosts(u, sets, st) : []).filter(x => x !== 'a website');
  return own.hosts ? `Opens a link from ${[...own.hosts].join(' or ')}` : own.file ? 'Opens a link from a file' : own.ai ? 'Opens a link the AI gives' : own.made || (own.words && (led || u.replace(LEAD, ''))) ? `Opens a link it makes when it runs${named.length ? ` (goes to ${hostsSaid(named)})` : ''}` : null;
}
// a model that makes something bills per picture or second, not per word (a video runs to dollars)
const costOf = (st, cat) => (isObj(st) && st.type === 'ai' && !decides(st) && aiMade(st, cat).length ? 'Costs money each run' : null);
// seen.shot: a screenshot step came earlier in run order (lanes included); seen.sets: the pill's setsOf; seen.before: the steps so far
const risks = (steps, cat, seen = { shot: false }) => (steps || []).flatMap(st => {
  seen.shot = seen.shot || st.type === 'screenshot';
  const risk = riskOf(st, seen.shot, undefined, seen.sets, cat, seen.before);
  (seen.before = seen.before || []).push(st);
  return [risk, costOf(st, cat), ...lanesOf(st, cat).flatMap(k => risks(st[k], cat, seen))];
}).filter(Boolean);

/* Google's free-tier day ends at midnight Pacific time: when that is here, "09:00" */
function quotaBack(now = Date.now()) {
  const la = new Date(now).toLocaleString('en-US', { timeZone: 'America/Los_Angeles', hour12: false, hour: '2-digit', minute: '2-digit', second: '2-digit' });
  const [h, m, s] = la.split(':').map(Number);
  const left = ((24 - (h % 24)) * 3600 - m * 60 - s) * 1000;
  return new Date(now + left).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false });
}
/* A failed build in plain words: {kind, title, detail, retry}. kind picks the bar's button: key / badkey (Models & keys),
   rate (a countdown), busy / offline / timeout / noreply / signin / failed (Try again), region / gone / quota / refused
   (none). e: the agentBuilt reply {error, status, detail, retry, quota}, or {error: 'noreply'}, or {error, parse: true} for a
   reply that wasn't a usable pill. by: who built, Gemini on the user's key unless "antigravity" (its words are
   antigravity.rs Fail::text or the program's own, so none is read as Gemini's) */
function errorText(e, by) {
  const status = Number(e.status) || 0, raw = String(e.detail || e.error || '').trim();
  const t = raw.toLowerCase();
  const http = [status ? 'HTTP ' + status : '', raw].filter(Boolean).join(' · ');
  const out = (kind, title, detail = http, retry = 0) => ({ kind, title, detail, retry });
  if (e.parse) return out('failed', 'Couldn\'t build that', raw);
  if (e.error === 'noreply' || /^no reply/.test(t)) return out('noreply', 'No answer from Rondell', '');
  if (by === 'antigravity') {
    if (/^antigravity cli isn't signed in/.test(t)) return out('signin', raw, '');
    if (/^antigravity cli /.test(t)) return out('failed', raw, '');
    if (/^timed out/.test(t)) return out('timeout', 'Antigravity CLI took too long', '');
    if (/^refused$/.test(t)) return out('refused', 'Antigravity CLI wouldn\'t build this', '');
    return out('failed', 'Couldn\'t build that');
  }
  if (/not set|no api key|no key/.test(t)) return out('key', 'Add a Gemini key', '');
  if (/can't be decrypted|can't be read/.test(t)) return out('key', 'Enter your Gemini key again', '');
  if (status === 401 || status === 403 || /api.?key not valid|api_key_invalid|key expired|invalid.{0,20}(api.?key|authentication)|unauthori[sz]ed|permission.?denied/.test(t)) return out('badkey', 'Gemini didn\'t accept the key');
  if (/location is not supported|not available in your (country|region)/.test(t)) return out('region', 'Gemini isn\'t available in your region');
  if (status === 404 || /model.{0,40}(not found|does not exist|not supported)|not_found/.test(t)) return out('gone', 'The builder\'s model is gone. Update Rondell.');
  if (e.quota === 'day' || /per.?day|perday/.test(t)) return out('quota', 'Today\'s Gemini limit is used up', 'Back at ' + quotaBack());
  if (status === 429 || /rate.?limit|quota|resource.?exhausted|too many requests/.test(t)) return out('rate', 'Too many requests', http, Math.max(1, Math.round(Number(e.retry) || 30)));
  if (status >= 500 || /overloaded|unavailable|internal error/.test(t)) return out('busy', 'Gemini is busy');
  if (/timed? ?out|timeout|0x80072ee2/.test(t)) return out('timeout', 'Gemini took too long');
  if (/0x80072e[e-f][0-9a-f]|0x80072f[0-9a-f]{2}|couldn'?t connect|cannot connect|can't connect|not resolved|no internet|network|proxy|tls|ssl|certificate/.test(t) || status === 407) return out('offline', 'Can\'t reach Gemini');
  if (/^refused$|safety|blocked|recitation|prohibited/.test(t)) return out('refused', 'Gemini wouldn\'t build this');
  return out('failed', 'Couldn\'t build that');
}

/* Mock host errors, in Gemini's words: "error 401" (or 404, 429, 500…), "error 400 key", "rate minute", "quota day",
   "offline", "blocked", "cut off", "empty", "region", "timeout" in the request; "silent": {silent: true}, no reply at all */
function mockError(req) {
  const t = String(req.message || '').split(REPAIR_MARK)[0].toLowerCase();
  const fail = (status, detail, more) => Object.assign({ error: detail.slice(0, 40), status, detail }, more || {});
  if (/\bsilent\b/.test(t)) return { silent: true };
  if (/error 400 key/.test(t)) return fail(400, 'API key not valid. Please pass a valid API key.');
  if (/rate minute/.test(t)) return fail(429, 'Resource has been exhausted (e.g. check quota). Quota exceeded for metric: generate_content_free_tier_requests, limit: 15, model: gemini-3.5-flash-lite', { retry: 30, quota: 'minute' });
  if (/quota day/.test(t)) return fail(429, 'Quota exceeded for metric: generativelanguage.googleapis.com/generate_content_free_tier_requests, quotaId: GenerateRequestsPerDayPerProjectPerModel-FreeTier', { quota: 'day' });
  if (/\bregion\b/.test(t)) return fail(400, 'User location is not supported for the API use.');
  if (/\boffline\b/.test(t)) return fail(0, 'WinHttpSendRequest failed: 0x80072EE7 (the server name could not be resolved)');
  if (/\bblocked\b/.test(t)) return fail(0, 'Refused');
  if (/cut off/.test(t)) return fail(0, 'Cut off');
  if (/\bempty\b/.test(t)) return { text: '' };
  const m = /\berror (\d{3})\b/.exec(t);
  if (m) {
    const s = Number(m[1]);
    const msg = { 401: 'API key not valid', 403: 'Permission denied', 404: `models/${(req.preset || {}).model || 'x'} is not found for API version v1beta`, 429: 'Resource has been exhausted (e.g. check quota).', 503: 'The model is overloaded. Please try again later.' }[s] || 'Internal error encountered.';
    return fail(s, msg);
  }
  if (/\btimeout\b/.test(t)) return fail(0, 'Timed out after 45 s');
  return null;
}

return { SPECS, specFor, systemParts, systemPrompt, message, extractJson, normStep, normSteps, parseReply, mockReply, mockError,
  buildSchema, schemaStats, schemaFor, levels, issues, needsRepair, repairMessage, better, REPAIR_MARK,
  diffSteps, diffPill, plain, riskOf, shareRisk, runLine, schemeLine, keysLine, actionsLine, fileLine, hostOf, blankShared, RUNS_ITS_ARGS, costOf, aiMade, risks, setsOf, keptOf, varsOf, isLed, readsSteps, isSend, RUNS_WHEN_OPENED, RUNS_LATER, RUNS_LATER_IN, runsWhenOpened, lanesOf, errorText, quotaBack, findSecret, needsFill, lacks, bodyKeyRefused, keepSetups, giveIds, checkRefs, schemaHolds, showIfOf, apiKeys, blankApi, blankApis, dropNoteTitles, keepApiSecrets, keyShapes, stripKeyShapes, stripKeys };
});
