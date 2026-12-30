/* Settings page, first of its scripts: index.html loads them in order and they share one global scope, so a top-level
   name is declared once across them (tests/settings-scripts.test.js) and code that runs at load uses only its own file and
   earlier ones. This one: helpers, icons and logos, providers, rule kinds and languages, data references and the host (shell.js
   sets window.settingsHost). Without window.ipc the page runs against a mock host, so it can be opened straight from disk. */
'use strict';

let seq = 0;
const nid = p => `${p}${++seq}`;
const clone = o => JSON.parse(JSON.stringify(o));
const $ = (s, r = document) => r.querySelector(s);
/* After a repaint replaced the focused control: focus its new copy (sel), unless focus already went somewhere */
const refocus = (sel, root = document) => {
  const a = document.activeElement;
  if (a && a !== document.body && a.isConnected) return;
  const el = root && root.isConnected !== false ? $(sel, root) : null;
  if (el) el.focus({ preventScroll: true });
};

/* props.html is set as innerHTML: trusted strings only */
function h(spec, props, ...kids) {
  const m = spec.match(/^([a-z][a-z0-9]*)?((?:[.#][\w-]+)*)/i);
  const el = document.createElement(m[1] || 'div');
  for (const t of (m[2].match(/[.#][\w-]+/g) || [])) {
    if (t[0] === '.') el.classList.add(t.slice(1)); else el.id = t.slice(1);
  }
  if (props && (props.nodeType || typeof props !== 'object' || Array.isArray(props))) { kids.unshift(props); props = null; }
  for (const k in props || {}) {
    const v = props[k];
    if (v == null || v === false) continue;
    if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (k === 'class') v.split(/\s+/).filter(Boolean).forEach(c => el.classList.add(c));
    else if (k === 'html') el.innerHTML = v;
    else if (k === 'text') el.textContent = v;
    else if (k === 'style') el.style.cssText = v;
    else if (k === 'value' || k === 'draggable' || k === 'inert' || k === 'hidden') el[k] = v;
    else el.setAttribute(k, v === true ? '' : v);
  }
  append(el, kids);
  return el;
}
function append(el, kids) {
  for (const c of kids.flat(Infinity)) if (c != null && c !== false) el.append(c.nodeType ? c : document.createTextNode(String(c)));
  return el;
}
const setKids = (el, ...kids) => { el.replaceChildren(); return append(el, kids); };
const uid = (p = 'p') => p + '_' + Math.random().toString(36).slice(2, 8);
const debounce = (fn, ms) => { let t; return (...a) => { clearTimeout(t); t = setTimeout(() => fn(...a), ms); }; };
// (never through an emoji: half of one in a saved name stops the host reading every save: parseShare)
const trunc = (s, n) => { s = String(s || '').replace(/\s+/g, ' ').trim(); return s.length > n ? s.slice(0, n - 1).replace(/[\ud800-\udbff]$/, '').trimEnd() + '…' : s; };
// A font family's name (panel.font, as store.rs and qs-page.js applyFont take it): trimmed, 1–100 characters, no control
// characters, not an unfilled mark; else ''. cssFamily quotes it as one CSS string, so a name never becomes CSS of its own
const fontName = v => { const f = typeof v === 'string' ? v.trim() : ''; return f && [...f].length <= 100 && !/[\u0000-\u001f\u007f-\u009f]/.test(f) && !f.startsWith('__QS_') ? f : ''; };
const cssFamily = name => '"' + String(name).replace(/\\/g, '\\\\').replace(/"/g, '\\"') + '"';

const IC = {
  close: 'M6 6l12 12M18 6L6 18',
  plus: 'M12 5v14M5 12h14',
  check: 'M5 12.5l4.5 4.5L19 7.5',
  library: 'M6.5 4h11v16l-5.5-4-5.5 4z',
  chev: 'M9 6l6 6-6 6',
  chevdown: 'M6 9l6 6 6-6',
  grip: 'M9 6h.01M15 6h.01M9 12h.01M15 12h.01M9 18h.01M15 18h.01',
  trash: 'M4 7h16M10 11v6M14 11v6M6 7l1 12a2 2 0 002 2h6a2 2 0 002-2l1-12M9 7V4h6v3',
  dup: 'M9 9h11v11H9zM5 15H4V4h11v1',
  chat: 'M5 4.5h14a1.5 1.5 0 011.5 1.5v9.5a1.5 1.5 0 01-1.5 1.5h-8L6.5 20.5V17H5a1.5 1.5 0 01-1.5-1.5V6A1.5 1.5 0 015 4.5zM8 9h8M8 12.5h5',
  pen: 'M4 20h4L19.5 8.5a2.1 2.1 0 00-3-3L5 17zM14.5 7.5l2 2',
  search: 'M11 4a7 7 0 100 14 7 7 0 000-14zM20 20l-4-4',
  panel: 'M4 5h16v14H4zM14 5v14',
  spell: 'M4 17l4-10 4 10M5.5 13h5M14 14.5l2.5 2.5L21 9.5',
  paste: 'M9 4h6v3H9zM7 5.5H6a1 1 0 00-1 1V20a1 1 0 001 1h12a1 1 0 001-1V6.5a1 1 0 00-1-1h-1M8.5 12h7M8.5 16h5',
  copy: 'M9 9h11v11H9zM5 15H4V4h11v1',
  bell: 'M6 16v-5a6 6 0 0112 0v5l1.5 2h-15zM10 20.5a2 2 0 004 0',
  play: 'M8 5l11 7-11 7z',
  pause: 'M8 5v14M16 5v14',
  playpause: 'M4 5l8 7-8 7zM15 5v14M20 5v14',
  next: 'M5 5l9 7-9 7zM18 5v14',
  prev: 'M19 5l-9 7 9 7zM6 5v14',
  volup: 'M4 10v4h4l5 4V6L8 10zM16.5 9a4 4 0 010 6M19 6.5a8 8 0 010 11',
  voldown: 'M4 10v4h4l5 4V6L8 10zM16.5 9a4 4 0 010 6',
  mute: 'M4 10v4h4l5 4V6L8 10zM17 9.5l4 5M21 9.5l-4 5',
  download: 'M12 4v11M7.5 10.5L12 15l4.5-4.5M5 20h14',
  globe: 'M12 3a9 9 0 100 18 9 9 0 000-18zM3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18',
  run: 'M4 5h16v14H4zM7.5 10l3 2.5-3 2.5M13 15h4',
  keys: 'M3 7h18v10H3zM7 11h.01M11 11h.01M15 11h.01M8 14.5h8',
  // Lucide's mouse-pointer-click; sliders below is its sliders-horizontal (icons-lucide-LICENSE.txt)
  actions: 'M14 4.1L12 6M5.1 8L2.2 7.2M6 12l-1.9 2M7.2 2.2L8 5.1M9.04 9.69a.5.5 0 01.65-.65l11 4.5a.5.5 0 01-.07.95l-4.35 1.04a1 1 0 00-.74.74l-1.04 4.35a.5.5 0 01-.95.07z',
  scroll: 'M12 3a5 5 0 00-5 5v8a5 5 0 0010 0V8a5 5 0 00-5-5zM12 7v4',
  clock: 'M12 4a8 8 0 100 16 8 8 0 000-16zM12 8v4.5l3 1.5',
  blank: 'M12 5v14M5 12h14',
  pills: 'M7 5h10a3.5 3.5 0 010 7H7a3.5 3.5 0 010-7zM7 14h5a3.5 3.5 0 010 7H7a3.5 3.5 0 010-7z',
  // Tabler's circle-dashed: a ring in Settings (nav, rule and Shortcuts rows, Open a ring); a ring pill keeps AUTO_ICONS.ring
  ring: 'M 8.56 3.69 a 9 9 0 0 0 -2.92 1.95 M 3.69 8.56 a 9 9 0 0 0 -0.69 3.44 M 3.69 15.44 a 9 9 0 0 0 1.95 2.92 M 8.56 20.31 a 9 9 0 0 0 3.44 0.69 M 15.44 20.31 a 9 9 0 0 0 2.92 -1.95 M 20.31 15.44 a 9 9 0 0 0 0.69 -3.44 M 20.31 8.56 a 9 9 0 0 0 -1.95 -2.92 M 15.44 3.69 a 9 9 0 0 0 -3.44 -0.69',
  // Iconoir frame-simple and square-dashed: the Screenshot and Render element steps
  // Iconoir's text-magnifying-glass and color-picker
  readtext: 'M 19.5 19.5 L 21 21 M 14 17 C 14 18.657 15.343 20 17 20 C 17.83 20 18.581 19.663 19.124 19.119 C 19.665 18.576 20 17.827 20 17 C 20 15.343 18.657 14 17 14 C 15.343 14 14 15.343 14 17 Z M 9 5 L 9 17 M 9 17 H 7 M 9 17 H 11 M 15 7 V 5 L 3 5 L 3 7',
  pickcolor: 'M 7 13.161 L 12.464 7.697 C 12.855 7.306 13.488 7.306 13.879 7.697 L 16 9.818 C 16.39 10.208 16.39 10.842 16 11.232 L 14.071 13.161 M 7 13.161 L 4.828 15.333 C 4.734 15.427 4.66 15.538 4.61 15.66 L 3.582 18.156 C 3.074 19.389 4.307 20.622 5.54 20.114 L 8.037 19.087 C 8.159 19.036 8.27 18.962 8.363 18.869 L 14.071 13.161 M 7 13.161 H 14.071 M 13.878 3.454 L 15.999 5.575 M 20.242 9.818 L 18.121 7.697 M 15.999 5.575 L 17.413 4.161 C 17.804 3.771 18.437 3.771 18.828 4.161 L 19.535 4.868 C 19.925 5.259 19.925 5.892 19.535 6.282 L 18.121 7.697 M 15.999 5.575 L 18.121 7.697',
  screenshot: 'M 4.998 2 H 2 V 4.998 H 4.998 V 2 Z M 4.998 3.501 H 18.998 M 3.499 4.998 V 19 M 20.497 5 V 19.002 M 4.998 20.501 H 18.998 M 4.998 19 H 2 V 21.998 H 4.998 V 19 Z M 21.996 2.002 H 18.998 V 5 H 21.996 V 2.002 Z M 21.996 19.002 H 18.998 V 22 H 21.996 V 19.002 Z',
  showbox: 'M 7 4 H 4 V 7 M 4 11 V 13 M 11 4 H 13 M 11 20 H 13 M 20 11 V 13 M 17 4 H 20 V 7 M 7 20 H 4 V 17 M 17 20 H 20 V 17',
  // Iconoir's, as an API call's pill wears it (AUTO_ICONS)
  'data-transfer-both': 'M 17 20 V 4 M 17 4 L 20 7 M 17 4 L 14 7 M 7 4 V 20 M 7 20 L 10 17 M 7 20 L 4 17',
  // Iconoir's bookmark: the Show bookmarks step (its pill wears it too: AUTO_ICONS)
  bookmark: 'M 5 21 V 5 C 5 3.895 5.895 3 7 3 H 17 C 18.105 3 19 3.895 19 5 V 21 L 13.082 17.195 C 12.423 16.772 11.577 16.772 10.918 17.195 L 5 21 Z',
  key: 'M8 14.5a4 4 0 100-.01M10.8 11.7L20 2.5M16 6.5l2.5 2.5M13.5 9l2 2',
  media: 'M12 4a8 8 0 100 16 8 8 0 000-16zM10.5 9l4.5 3-4.5 3z',
  reset: 'M4 12a8 8 0 112.5 5.8M4 5v5h5',
  sliders: 'M21 4h-7M10 4H3M21 12h-9M8 12H3M21 20h-5M12 20H3M14 2v4M8 10v4M16 18v4',
  link: 'M10 14a4 4 0 005.7 0l3-3a4 4 0 00-5.7-5.7l-1 1M14 10a4 4 0 00-5.7 0l-3 3a4 4 0 005.7 5.7l1-1',
  type: 'M4 7V5h16v2M12 5v14M9 19h6',
  clipboard: 'M9 4h6v3H9zM7 5.5H6a1 1 0 00-1 1V20a1 1 0 001 1h12a1 1 0 001-1V6.5a1 1 0 00-1-1h-1',
  calendar: 'M4 6h16v14H4zM4 10h16M8 3v4M16 3v4',
  cursor: 'M6 3l13 7.5-5.5 1.8L10.5 18z',
  eye: 'M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12zM12 9.5a2.5 2.5 0 100 5 2.5 2.5 0 000-5z',
  text: 'M5 7h14M5 12h14M5 17h9',
  back: 'M15 6l-6 6 6 6',
  arrow: 'M5 12h14M13 6l6 6-6 6',
  alert: 'M12 4l9 16H3zM12 10v4.5M12 17.5h.01',
  jev: 'M12 3l9 9-9 9-9-9zM8.5 12.2l2.3 2.3 4.7-4.9',
  list: 'M9 6h11M9 12h11M9 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01',
  gauge: 'M4 16a8 8 0 1116 0M12 16l4-5',
  stop: 'M6 6h12v12H6z',
  more: 'M6 12h.01M12 12h.01M18 12h.01',
  branch: 'M6 4v8a4 4 0 004 4h8M6 4v16M15 13l3 3-3 3',
  note: 'M6 3h9l4 4v14H6zM14 3v5h5M9 13h7M9 17h5',
  // Iconoir notes: the Note step (a sticky note)
  notes: 'M 8 14 L 16 14 M 8 10 L 10 10 M 8 18 L 12 18 M 10 3 H 6 C 4.895 3 4 3.895 4 5 V 20 C 4 21.105 4.895 22 6 22 H 18 C 19.105 22 20 21.105 20 20 V 5 C 20 3.895 19.105 3 18 3 H 14.5 M 10 3 V 1 M 10 3 V 5',
  upload: 'M12 16V5M7.5 9.5L12 5l4.5 4.5M5 20h14',
  power: 'M12 3v8M7 6.3a7 7 0 1010 0',
  // Iconoir's wifi: System's Wi-Fi or Bluetooth
  wifi: 'M 12 19.51 L 12.01 19.499 M 2 8 C 8 3.5 16 3.5 22 8 M 5 12 C 9 9 15 9 19 12 M 8.5 15.5 C 10.75 14.1 13.25 14.1 15.5 15.5',
  app: 'M4 5h16v14H4zM4 9h16M7 7h.01M9.5 7h.01',
  // Iconoir sidebar-expand, text-size, code-brackets, help-circle and import: the Chat panel, Text, Set a value, Ask me
  // and Read a file steps (Window is app)
  panelopen: 'M 19 21 L 5 21 C 3.895 21 3 20.105 3 19 L 3 5 C 3 3.895 3.895 3 5 3 L 19 3 C 20.105 3 21 3.895 21 5 L 21 19 C 21 20.105 20.105 21 19 21 Z M 9.5 21 V 3 M 5.5 10 L 7.25 12 L 5.5 14',
  textcase: 'M 3 7 L 3 5 L 17 5 V 7 M 10 5 L 10 19 M 10 19 H 12 M 10 19 H 8 M 13 14 L 13 12 H 21 V 14 M 17 12 V 19 M 17 19 H 15.5 M 17 19 H 18.5',
  variable: 'M 9 21 L 8 21 C 6.895 21 6 20.106 6 19.001 C 6 17.45 6 15.344 6 14 C 6 13 4.5 12 4.5 12 C 4.5 12 6 11 6 10 C 6 8.827 6 6.622 6 4.999 C 6 3.895 6.895 3 8 3 L 9 3 M 15 21 L 16 21 C 17.105 21 18 20.106 18 19.001 C 18 17.45 18 15.344 18 14 C 18 13 19.5 12 19.5 12 C 19.5 12 18 11 18 10 C 18 8.827 18 6.622 18 4.999 C 18 3.895 17.105 3 16 3 L 15 3',
  ask: 'M 12 22 C 17.523 22 22 17.523 22 12 C 22 6.477 17.523 2 12 2 C 6.477 2 2 6.477 2 12 C 2 17.523 6.477 22 12 22 Z M 9 9 C 9 5.5 14.5 5.5 14.5 9 C 14.5 11.5 12 11 12 14 M 12 18.01 L 12.01 17.999',
  fileread: 'M 4 13 V 19 C 4 20.105 4.895 21 6 21 H 18 C 19.105 21 20 20.105 20 19 V 13 M 12 3 L 12 15 M 12 15 L 8.5 11.5 M 12 15 L 15.5 11.5',
};
const ico = (n, size = 18) => h('span.i', { html: `<svg class="ico" viewBox="0 0 24 24" width="${size}" height="${size}" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${IC[n] || ''}"/></svg>` });

/* Provider logos come from the host (24x24 viewBox with a fill colour). White is a mark with no colour of its own: on a
   light surface it takes the ink around it, as the glyphs do */
const NS = 'http://www.w3.org/2000/svg';
function logo(key, size = 16) {
  // no brand: the pills' icons for a model on this PC, and for one of the Antigravity CLI
  if (key === 'local') return libIcon(LOCAL_ICON, size);
  if (key === 'builtin') return libIcon(BUILTIN_ICON, size);
  if (key === 'antigravity') return libIcon(ANTIGRAVITY_ICON, size);
  const ic = S.icons[key];
  if (!ic) return null;
  const svg = document.createElementNS(NS, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('width', size); svg.setAttribute('height', size);
  svg.setAttribute('class', 'logo'); svg.setAttribute('aria-hidden', 'true');
  const p = document.createElementNS(NS, 'path');
  p.setAttribute('d', ic.path); p.setAttribute('fill', /^#ffffff$/i.test(ic.color || '#ffffff') ? 'light-dark(currentColor, #fff)' : ic.color);
  svg.append(p);
  return svg;
}
const PROVIDERS = {
  anthropic: { name: 'Anthropic', logo: 'claude', sub: 'Claude models' },
  google: { name: 'Google Gemini', logo: 'gemini', sub: 'Gemini models' },
  openai: { name: 'OpenAI', logo: 'openai', sub: 'GPT models' },
  local: { name: 'Local', logo: 'local', sub: 'Ollama, LM Studio' },
  builtin: { name: 'Built-in', logo: 'builtin', sub: 'Runs in Rondell' },
  antigravity: { name: 'Antigravity CLI', logo: 'antigravity' },
  /* Cloud providers that speak OpenAI's API (Rondell's provider.rs COMPAT): their logo is the provider id, env the
     variable their own tools read; Models & keys folds them under More providers until one is switched on */
  deepseek: { name: 'DeepSeek', logo: 'deepseek', sub: 'DeepSeek models', env: 'DEEPSEEK_API_KEY', compat: true },
  mistral: { name: 'Mistral', logo: 'mistral', sub: 'Mistral models', env: 'MISTRAL_API_KEY', compat: true },
  xai: { name: 'xAI', logo: 'xai', sub: 'Grok models', env: 'XAI_API_KEY', compat: true },
  groq: { name: 'Groq', logo: 'groq', sub: 'Fast open models', env: 'GROQ_API_KEY', compat: true },
  moonshot: { name: 'Moonshot', logo: 'moonshot', sub: 'Kimi models', env: 'MOONSHOT_API_KEY', compat: true },
  minimax: { name: 'MiniMax', logo: 'minimax', sub: 'MiniMax models', env: 'MINIMAX_API_KEY', compat: true },
  zai: { name: 'Z.ai', logo: 'zai', sub: 'GLM models', env: 'ZHIPU_API_KEY', compat: true },
  together: { name: 'Together AI', logo: 'together', sub: 'Open models', env: 'TOGETHER_API_KEY', compat: true },
  fireworks: { name: 'Fireworks', logo: 'fireworks', sub: 'Open models', env: 'FIREWORKS_API_KEY', compat: true },
  huggingface: { name: 'Hugging Face', logo: 'huggingface', sub: 'Inference providers', env: 'HF_TOKEN', compat: true },
  vercel: { name: 'Vercel AI Gateway', logo: 'vercel', sub: 'Every model, one key', env: 'AI_GATEWAY_API_KEY', compat: true },
  nvidia: { name: 'NVIDIA', logo: 'nvidia', sub: 'NVIDIA NIM models', env: 'NVIDIA_API_KEY', compat: true },
};
const PROV_KEYS = Object.keys(PROVIDERS);
const isCompat = k => !!(PROVIDERS[k] && PROVIDERS[k].compat);
const COMPAT_KEYS = PROV_KEYS.filter(isCompat);
/* The services with a key; a built-in model needs none (Rondell starts its server), nor does the Antigravity CLI (a program
   with its own sign-in, which Rondell never reads) */
const noKey = k => k === 'builtin' || k === 'antigravity';
const SERVICE_KEYS = PROV_KEYS.filter(k => !noKey(k));
/* Models reached on this PC: a pill sends them files without asking first, and a new one starts at Low (thinking off) */
const onThisPc = prov => prov === 'local' || prov === 'builtin';
/* A local model server is on this PC only, as 127.0.0.1 (localhost tries ::1 first, which costs seconds), with no
   trailing slash and /v1 when no path is given; '' = not on this PC. Rondell's pure.rs local_base does the same. */
const LOCAL_BASE = 'http://127.0.0.1:11434/v1';
function normLocalBase(v) {
  let s = String(v || '').trim();
  if (!/^https?:\/\//i.test(s)) s = 'http://' + s;
  const m = s.match(/^(https?):\/\/(127\.0\.0\.1|localhost)(?::(\d{1,5}))?(\/[^?#\s]*)?$/i);
  if (!m || (m[3] && !(+m[3] > 0 && +m[3] < 65536))) return '';
  const scheme = m[1].toLowerCase(), port = m[3] && +m[3] !== (scheme === 'https' ? 443 : 80) ? ':' + +m[3] : '';
  return `${scheme}://127.0.0.1${port}${(m[4] || '').replace(/\/+$/, '') || '/v1'}`;
}
const KEY_PROVS = [...SERVICE_KEYS, 'typesafe'];
/* The host a provider's own key may go to as {key.<id>} in an API call (provider.rs host_of: COMPAT bases and the four) */
const PROV_HOST = { anthropic: 'api.anthropic.com', google: 'generativelanguage.googleapis.com', openai: 'api.openai.com', typesafe: 'api.typesafe.ai',
  deepseek: 'api.deepseek.com', mistral: 'api.mistral.ai', xai: 'api.x.ai', groq: 'api.groq.com', moonshot: 'api.moonshot.ai',
  minimax: 'api.minimax.io', zai: 'api.z.ai', together: 'api.together.ai', fireworks: 'api.fireworks.ai', huggingface: 'router.huggingface.co',
  vercel: 'ai-gateway.vercel.sh', nvidia: 'integrate.api.nvidia.com' };
/* A key {key.<name>} names on this PC: a named key (Models → API keys) or a provider's own; {host, has} (has: a value is
   saved or typed), null when there is none by that name */
function keyOf(name) {
  const e = (S.settings.apiKeys || []).find(x => x.name === name);
  if (e) return { host: e.host, has: !!(e.key || S.apiKeyPending.get(e)) };
  const p = PROV_HOST[name] && S.settings.providers[name];
  if (!p) return null;
  return { host: PROV_HOST[name], has: p.keySource === 'paste' ? !!(p.key || S.keyPending[name]) : p.keySource === 'env' && S.env.some(x => x.name === p.env && x.set) };
}
// the keys an API call can name here, saved ones first: [name]
const keyNames = () => [...(S.settings.apiKeys || []).filter(e => e.name).map(e => e.name), ...Object.keys(PROV_HOST).filter(k => (keyOf(k) || {}).has)];
const provInfo = k => PROVIDERS[k] || { name: 'TypeSafe (Jev)', logo: 'typesafe' };
const LOGO_NAMES = { claude: 'Claude', gemini: 'Gemini', openai: 'OpenAI', typesafe: 'TypeSafe', ...Object.fromEntries(COMPAT_KEYS.map(k => [k, PROVIDERS[k].name])) };
/* The pill icon libraries beside Iconoir: an icon "<prefix>:<name>", its file (tools/icon-libs.js) loaded only when first
   used (pills.js loadIconLib), so Settings starts without them; brands are filled shapes */
const ICON_LIBS = { lucide: { file: 'icons-lucide.js', key: 'ICONS_LUCIDE', name: 'Lucide' }, tabler: { file: 'icons-tabler.js', key: 'ICONS_TABLER', name: 'Tabler' },
  brand: { file: 'icons-brands.js', key: 'ICONS_BRANDS', name: 'Brands', fill: true } };
const ICON_PREFIXED = /^(lucide|tabler|brand):([a-z0-9_-]+)$/;   // (a brand's Simple Icons slug may hold a _)

const RULE_KINDS = [
  { value: 'any', label: 'anything or nothing is selected' },
  { value: 'nothing', label: 'nothing is selected' },
  { value: 'files', label: 'files are selected' },
  { value: 'text', label: 'any text is selected' },
  { value: 'kind', label: 'the selection is' },
  { value: 'contains', label: 'selected text contains' },
  { value: 'regex', label: 'selected text matches' },
  { value: 'jev', label: 'Jev says yes to' },
];
/* "the selection is …": what Rondell's core/route tells apart on this PC (route::KINDS) */
const KINDS = { url: 'a link', email: 'an email address', phone: 'a phone number', address: 'a street address', date: 'a date or time',
  math: 'math', code: 'code', foreign: 'in another language', prose: 'ordinary text' };
/* The languages Rondell tells apart (route::LANGUAGES); settings.languages picks the user's, none = Windows' */
const LANGUAGES = { en: 'English', cs: 'Czech', da: 'Danish', nl: 'Dutch', et: 'Estonian', fi: 'Finnish', fr: 'French', de: 'German', is: 'Icelandic',
  it: 'Italian', lv: 'Latvian', lt: 'Lithuanian', nb: 'Norwegian Bokmål', nn: 'Norwegian Nynorsk', pl: 'Polish', pt: 'Portuguese', ro: 'Romanian',
  ru: 'Russian', es: 'Spanish', sv: 'Swedish', uk: 'Ukrainian' };
const checkerName = o => (o.model ? modelName(o.model) || 'A missing model' : 'Jev');
/* A pill's slot is its rank in the ring: the ring's pills go clockwise from the top in this order (pure.rs SLOTS), and
   where they sit comes from how many there are (ringLayout), not from the slot's name. A ring holds as many pills as
   its formation's cap of them (RING_CAPS); the 9th on came later, so their names are just ranks */
const CLOCKWISE = ['top', 'top-right', 'right', 'bottom-right', 'bottom', 'bottom-left', 'left', 'top-left', 'ninth', 'tenth',
  ...Array.from({ length: 38 }, (_, i) => String(i + 11))];
/* How many pills a ring holds by its formation (pure.rs, tests/fixtures/ring-caps.json): a grid fills three rings of cells */
const RING_CAPS = { circle: 10, row: 10, column: 10, sphere: 10, hexagon: 36, square: 48 };
const RING_MAX = 10;   // the cap of a formation without one of its own
const formCap = f => RING_CAPS[f] || RING_MAX;
// a ring's cap from its look (an unpainted ring's is still the globals': ringPane copies them in)
const ringMax = rg => formCap(((rg && rg.look) || (S.settings && S.settings.ringLook) || {}).formation);

/* The data a pill passes from step to step (docs/data-flow.md). From you: the built-ins, {name}, that no step
   makes. A step's own fields are references, {s2.x} (what each step gives: STEPS[t].gives). The old names ({result},
   {decision}, {confidence}, {box}) are the latest step that gave it (from: which steps; key: its field, '*' the whole
   result, or the step's own field; need: the step that gives it), as the engine keeps them; they are never rewritten in a pill. */
// {result} = the newest text an earlier step gave: the steps whose text is "the result", and that field (the engine's
// RESULT_FIELD in core/engine/mod.rs: N33). Not Set a value (its value is {name}) nor an Input yes/no (a branch, like If);
// Input's is its choice, or Type it's text. Alone in a field that takes a picture it can also be a picture Convert's (the
// engine's last_made; steps.js pictureConvert), which gives no text
const RESULT_FIELD = { ai: 'answer', transform: 'text', readfile: 'text', ask: 'choice|text', readtext: 'text', pickcolor: 'hex' };
// A dial's level: its last step's field that is one (LEVEL_FIELD in core/engine/mod.rs: N33)
const LEVEL_FIELD = { media: 'level', system: 'brightness' };
const resultKey = st => ((st.type === 'ask' && st.mode === 'yesno') || isDecide(st) ? null : (RESULT_FIELD[st.type] || '').split('|')[st.type === 'ask' && st.mode === 'type' ? 1 : 0] || null);
// an Ask AI's question from before Ask AI (id ""): it gives the old keys, and the old names {decision} / {confidence} / {box}
const oldQ = (st, kind) => isDecide(st) && st.questions.some(q => q.id === '' && q.kind === kind);
const VARS = {
  selection: { label: 'Selected text', icon: 'text', plain: 'the selected text' },
  prompt: { label: 'What I type', icon: 'type', plain: 'what you type' },
  clipboard: { label: 'Clipboard', icon: 'clipboard', plain: 'the clipboard' },
  link: { label: 'Link', icon: 'link', plain: 'the link' },
  date: { label: "Today's date", icon: 'calendar', plain: "today's date" },
  time: { label: 'Time', icon: 'clock', plain: 'the time' },
  uuid: { label: 'Unique ID', icon: 'fingerprint', plain: 'a unique ID' },
  files: { label: 'Selected files', icon: 'multiple-pages', plain: 'the selected files' },
  app: { label: 'App in front', icon: 'app', plain: 'the app in front' },
  // a dial's: the notches the wheel turned it × its notch (up +, down −); 0 as the ring opens (only in a dial: ownHere)
  scroll: { label: 'Scroll', icon: 'mouse', plain: 'the scroll' },
  result: { label: 'AI answer', icon: 'chat', plain: 'the result', from: st => !!resultKey(st), key: resultKey, need: 'Ask AI', msg: 'Needs text from an earlier action' },
  decision: { label: 'Jev’s answer', icon: 'jev', plain: 'Jev’s answer', from: st => st.type === 'jev' || oldQ(st, 'yesno'), key: 'decision', need: 'Yes or no check' },
  confidence: { label: 'Confidence', icon: 'jev', plain: 'the confidence', from: st => st.type === 'jev' || oldQ(st, 'yesno'), key: 'confidence', need: 'Yes or no check' },
  box: { label: 'Find on screen', icon: 'showbox', plain: 'where Jev found it', from: st => st.type === 'find' || oldQ(st, 'find'), key: '*', need: 'Find on screen' },
};
const OWN = Object.keys(VARS).filter(k => !VARS[k].from);
// {name} as the engine reads it (text.rs var_spans): a step's field, a saved key ({key.github}), or a name of letters and
// digits of any script and _; only a built-in, a field, a key or a Set a value's id is a datum (isDatum), any other stays
// text as written
const VAR_RE = /\{(s\d+\.[a-z]\w*|key\.[a-z][a-z0-9_]*|[\p{Alphabetic}\p{N}_]+)\}/gu;
// a reference's step id and field ('*': all of a Find on screen's place, for a sentence)
const parseRef = v => { const m = /^(s\d+)\.([a-z]\w*|\*)$/.exec(v || ''); return m ? { id: m[1], key: m[2] } : null; };
// a key's reference, "key.github": its name (only an API call fills it in, at send time: N84)
const keyRef = v => { const m = /^key\.([a-z][a-z0-9_]*)$/.exec(v || ''); return m ? m[1] : null; };
let REF_PILL = { steps: [] };   // the pill whose sentences are being written (the open one, a preview): what a reference names
const stepOfId = (id, steps = REF_PILL.steps) => (id ? flatSteps(steps || []).find(s => s.id === id) || null : null);
// the pill's Set a value step whose name's id is v ("email_subject" for Email subject), else null
const setStepOf = (v, steps = REF_PILL.steps) => flatSteps(steps || []).find(s => s.type === 'set' && setId(s.name) === v) || null;
const isDatum = v => !!(VARS[v] || parseRef(v) || keyRef(v) || setStepOf(v));
// what an If's source names for a step's field: a Set a value's value by its id (by name), any other field as sN.key
const datumOf = (s, key) => (s.type === 'set' && key === 'value' && setId(s.name)) || `${s.id}.${key}`;
// a template that is one datum and nothing more ("{s2.x}", "{result}"): that datum, else null
const oneVar = v => { const m = new RegExp(`^${VAR_RE.source}$`, 'u').exec(String(v || '')); return m && isDatum(m[1]) ? m[1] : null; };
const friendly = s => String(s || '').replace(VAR_RE, (all, v) => (isDatum(v) ? plainOf(v) : all));
function plainOf(v) {
  if (keyRef(v)) return `Key · ${keyRef(v)}`;
  const r = parseRef(v);
  if (!r) return VARS[v] ? VARS[v].plain : setStepOf(v).name;
  const st = stepOfId(r.id), f = st && fieldOf(st, r.key), n = f && dataNo(REF_PILL.steps || [], st);
  return f ? (n ? `${dataName(st, f)} ${n}` : f.plain || dataName(st, f)) : `an action’s ${r.key}`;   // a shared name says which one
}

/* Kinds of data (docs/data-flow.md "What each step gives"): [word, glyph]. A field fits an input of another kind like this: a text takes
   text, numbers and yes/no; a number also takes text (that is a number); a picture only a picture; an old Render element's
   box (want 'box') a text it reads as one; a spot (a place on the screen) only a spot, and a text as its text; a file (a
   model's sound or video) only an input that says so */
const DKIND = { text: ['text', 'text'], number: ['number', 'hashtag'], yesno: ['yes/no', 'check'], picture: ['picture', 'screenshot'], spot: ['spot', 'showbox'], file: ['file', 'page'] };
const KIND_A = { text: 'text', number: 'a number', yesno: 'a yes or no', picture: 'a picture', box: 'a box', spot: 'a spot', file: 'a file', look: 'a text or a picture', files: 'a text or a picture', made: 'a text, a picture or a file' };
// look: what an Ask AI looks at, a text or a picture; files: Convert's Files when it is one datum alone, the same, and every
// built-in; any: Paste's, Copy's and Save's Text when it is one datum alone; made: a Note's Add, a text, a picture or a file
const fits = (k, want) => (want === 'any' ? true : want === 'text' ? k !== 'picture' && k !== 'file' : want === 'look' || want === 'files' ? k !== 'spot' && k !== 'file' : want === 'made' ? k !== 'spot' : want === 'number' ? k === 'number' || k === 'text' : want === 'box' ? k === 'text' : k === want);
const dIco = (n, size = 13) => (IC[n] ? ico(n, size) : h('span.i', libIcon(n, size)));
/* What a step gives: STEPS[t].gives(st) → [{key, label, kind, unit?, name?, plain?, icon?}] (unit: 'px' screen pixels, 'pic'
   a fraction of the picture, 'pct' a whole percent). Its one name everywhere (chips, tokens, pickers, sentences): its own, else its step's and its
   label ("Find on screen · X") */
const givesOf = st => ((STEPS[st.type] || {}).gives || (() => []))(st);
// the keys a step still gives so saved {sN.x} text keeps working (STEPS[t].old): they resolve, but no list offers them
const oldOf = st => ((STEPS[st.type] || {}).old || (() => []))(st);
const fieldOf = (st, key) => (key === '*' ? { key: '*', kind: 'text', icon: 'showbox' } : givesOf(st).find(f => f.key === key) || oldOf(st).find(f => f.key === key) || null);
const stepTitle = st => ((STEPS[st.type] || {}).title || st.type).replace(/…$/, '');
// a step's one line on its card and in the builder's rows: "Chat panel · Close"
const stepLine = (st, kind) => { const T = STEPS[st.type], s = T && T.short ? T.short(st, kind) : ''; return [h('span.step-name', stepTitle(st)), s ? [h('span.step-dot', ' · '), h('span.step-set', s)] : '']; };
const dataName = (st, f) => (f.key === '*' ? stepTitle(st) : f.name || `${stepTitle(st)} · ${f.label}`);
/* Two steps of a pill whose data share a name (its first field's own, else its title) are told apart by a number in canvas
   order (flatSteps): "AI answer 1", "AI answer 2"; 0 when no other step shares it. Shown after the name, never a position. */
const dataKey = st => { const g = givesOf(st)[0]; return (g && g.name) || stepTitle(st); };
function dataNo(steps, st) {
  const k = dataKey(st), same = flatSteps(steps).filter(s => givesOf(s).length && dataKey(s) === k);
  return same.length > 1 ? same.indexOf(st) + 1 : 0;
}
const UNIT = { px: 'px', pic: 'of the picture', pct: 'percent' };
const realStep = s => s.src || s;   // a lane's owner in a path is a copy without its lanes; src is the step
/* The steps that run before st on its path (docs/data-flow.md "References"): the ones before it in its list, then its lane's owner and
   the steps before that, up to the pill's own list; not the lanes of earlier steps (they may not run). Nearest last. */
function pathTo(list, st, depth = 1, pre = []) {
  for (let i = 0; i < (list || []).length; i++) {
    const s = list[i], here = [...pre, ...list.slice(0, i)];
    if (s === st) return here;
    if (hasLanes(s, depth)) for (const [, k] of LANES) { const r = pathTo(s[k], st, depth + 1, [...here, s]); if (r) return r; }
  }
  return null;
}
/* Where a datum comes from for a step. cx: path (the steps on its path), before (every step that runs first, lanes too: the
   old names are the latest that ran), all (the pill's steps), want (the kind its input takes).
   'picture' is the picture a step reads by itself (the latest Screenshot). → {name, icon, kind, unit, step, key, state, msg,
   need}; state: ok, missing (nothing gives it; need: the step that would), later (its step doesn't run before this one), gone
   (no such step), nofield, wrong (another kind) */
function resolve(v, { path, before, all, want = 'text' }) {
  if (v === 'picture') {
    const s = before.filter(x => x.type === 'screenshot').pop();
    return { name: 'Screenshot', icon: 'screenshot', kind: 'picture', step: s ? realStep(s) : null, key: 'picture', ...(s ? { state: 'ok' } : { state: 'missing', msg: 'Needs Screenshot first', need: 'Screenshot' }) };
  }
  const d = VARS[v], r = parseRef(v), kn = keyRef(v);
  if (kn) { const k = keyOf(kn); return { name: `Key · ${kn}`, icon: 'key', kind: 'text', step: null, key: v, ...(k && k.has ? { state: 'ok' } : { state: 'missing', msg: `No key named ${kn}` }) }; }
  const judged = out => (fits(out.kind, want) ? { ...out, state: 'ok' } : { ...out, state: 'wrong', msg: `${out.name} isn’t ${KIND_A[want]}` });
  if (d && !d.from) return { name: d.label, icon: d.icon, kind: 'text', step: null, key: v, state: 'ok' };
  if (d) {
    const lone = v === 'result' && ['any', 'made', 'files', 'picture'].includes(want);
    const s = before.filter(x => d.from(x) || (lone && pictureConvert(realStep(x)))).pop(), st = s ? realStep(s) : null, key = st && st.type === 'convert' ? 'picture' : typeof d.key === 'function' ? st && d.key(st) : d.key, f = st && fieldOf(st, key);
    const out = { name: f ? dataName(st, f) : d.label, icon: (f && f.icon) || d.icon, kind: f ? f.kind : 'text', unit: f && f.unit, step: st, key: key || 'answer' };
    return st ? judged(out) : { ...out, state: 'missing', msg: d.msg || `Needs ${d.need} first`, need: d.need };
  }
  if (!r) {
    // a Set a value's id (an If tests one; {id} in a template), named as typed: the nearest step before that sets it, else
    // the pill's first (a value the pill sets is empty, or the value kept from an earlier run, until then)
    const sets = x => x.type === 'set' && setId(x.name) === v;
    const s = [...before.map(realStep).filter(sets).reverse(), ...all.filter(sets)][0];
    if (s) return judged({ name: s.name, icon: 'variable', kind: 'text', step: s, key: 'value' });
    return { name: v, icon: 'alert', kind: 'text', step: null, key: v, state: 'gone', msg: 'Rondell doesn’t know this' };
  }
  const s = path.map(realStep).find(x => x.id === r.id);
  if (!s) {
    const any = all.find(x => x.id === r.id), f = any && fieldOf(any, r.key);
    return { name: f ? dataName(any, f) : r.key, icon: 'alert', kind: f ? f.kind : 'text', step: any || null, key: r.key,
      state: any ? 'later' : 'gone', msg: any ? `${stepTitle(any)} doesn’t run before this` : 'Its action is gone' };
  }
  const f = fieldOf(s, r.key);
  if (!f) return { name: `${stepTitle(s)} · ${r.key}`, icon: 'alert', kind: 'text', step: s, key: r.key, state: 'nofield', msg: `${stepTitle(s)} gives no ${r.key}` };
  return judged({ name: dataName(s, f), icon: f.icon || DKIND[f.kind][1], kind: f.kind, unit: f.unit, step: s, key: f.key });
}
/* The data token (.dtok): the datum's glyph, its name, its number when another step's data share the name (dataNo) and its
   last Try it value in grey ("AI answer 2 They’re going…"); a warning one when bad (the message in its tooltip; the glyph
   says it too). tag 'button': one that does something; the editor sets .dk = {step, key}, what its hover lights */
function dataTok({ name, icon, n, val, bad, tag = 'span' }) {
  return h(tag + '.token.dtok' + (bad ? '.warn' : ''), { 'data-k': name, title: bad || null, type: tag === 'button' ? 'button' : null },
    dIco(bad ? 'alert' : icon || 'text', 13), h('span.nm', name), n ? h('span.n', ` ${n}`) : null, val ? h('span.val', val) : null);
}
/* What a step gave in the last Try it (the trace's out: {id, of, fields}, docs/data-flow.md "Try it's trace"); null before a run */
function tryOut(st) {
  const lines = st && TRY.res && TRY.res.of && TRY.res.of.get(st), t = (lines || []).find(x => x.out && x.out.fields);
  return t ? t.out : null;
}
const tryVal = (st, key) => { const o = tryOut(st); return o && o.fields[key] != null ? o.fields[key] : undefined; };
/* A spot (docs/data-flow.md): "812, 340, 160, 48" = left, top, width, height in screen pixels. Read leniently as the
   engine does (pure.rs parse_spot): four numbers split on commas or spaces, rounded; a negative width or height once rounded
   is none (agent.js isSpot: the same) */
function parseSpot(v) {
  const n = String(v ?? '').split(/[\s,]+/).filter(Boolean).map(x => roundOut(strictNum(x)));
  return n.length === 4 && n.every(isFinite) && n[2] >= 0 && n[3] >= 0 ? n : null;
}
// a number as Rust's str::parse::<f64> reads one (no hex, no empty text; infinities fail isFinite after), rounded as f64::round
// (halves away from zero: -10.5 is -11)
const strictNum = s => (/^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i.test(s) ? +s : NaN);
const roundOut = v => Math.sign(v) * Math.round(Math.abs(v));
// its parts as the engine gives them ({key}_cx …): the centre rounds down, right and bottom are left + width, top + height
const spotParts = ([l, t, w, hh]) => ({ cx: l + Math.floor(w / 2), cy: t + Math.floor(hh / 2), left: l, top: t, right: l + w, bottom: t + hh, width: w, height: hh });
/* The point Click clicks (pure.rs spot_point): a part of the spot (edge points inside it: the right edge is left + width - 1,
   the left one when it has no width), moved by dx, dy (as the engine reads them: else 0) */
function spotPoint([l, t, w, hh], part, dx, dy) {
  const p = String(part || 'centre'), cx = l + Math.floor(w / 2), cy = t + Math.floor(hh / 2), r = l + Math.max(0, w - 1), b = t + Math.max(0, hh - 1);
  const x = /left$/.test(p) ? l : /right$/.test(p) ? r : cx, y = /^top/.test(p) ? t : /^bottom/.test(p) ? b : cy;
  const n = v => { const k = roundOut(typeof v === 'number' ? v : strictNum(String(v ?? '').trim())); return isFinite(k) ? k : 0; };
  return [x + n(dx), y + n(dy)];
}
// a value as the editor writes it (docs/data-flow.md "References"): pixels whole, a percent whole with its % ("85%"), other numbers
// to 4 decimals, a picture by its size, a spot as its size and place
function fmtVal(f, v) {
  if (v == null || v === '') return '';
  if (f.kind === 'picture') return v.w ? `${v.w}×${v.h}` : '';
  if (f.kind === 'spot') { const s = parseSpot(v); return s ? `${s[2]}×${s[3]} at ${s[0]}, ${s[1]}` : String(v); }
  if (typeof v === 'number' && f.unit === 'pct') return `${Math.round(v)}%`;
  if (typeof v === 'number') return f.unit === 'px' ? String(Math.round(v)) : String(+v.toFixed(4));
  return String(v);
}
/* A picture of the screen: a Screenshot's thumbnail (pic: {thumb, w, h}) and, for a Find on screen, the box it found drawn
   over it (box: its fractions of the picture, as Jev gives them) */
function dthumb(pic, box, big) {
  const wrap = h('span.dthumb' + (big ? '.big' : ''), pic && pic.thumb ? h('img', { src: pic.thumb, alt: box ? 'The screenshot with the box on it' : 'The screenshot', draggable: 'false' }) : null);
  // the frame has the picture's own shape (--ar), so the box's fractions land on it as they are (a window, a wide screen set)
  wrap.style.setProperty('--ar', pic && pic.w > 0 && pic.h > 0 ? Math.min(20, Math.max(0.2, pic.w / pic.h)) : 16 / 9);
  if (box) {
    const r = h('span.dbox');
    Object.assign(r.style, { left: box.left * 100 + '%', top: box.top * 100 + '%', width: (box.right - box.left) * 100 + '%', height: (box.bottom - box.top) * 100 + '%' });
    wrap.append(r);
  }
  return wrap;
}
/* A close-up of a found spot (Click's pane after a run): the part of the picture around the box (fractions of the picture),
   the box outlined and a dot at pt (fractions of the picture); the frame takes the cut's own shape */
function dzoom(pic, box, pt, alt) {
  const ar = pic.w > 0 && pic.h > 0 ? pic.w / pic.h : 16 / 9, bw = Math.max(0.001, box.right - box.left), bh = Math.max(0.001, box.bottom - box.top);
  // about 2.2 wide to 1 high, with room around the box (and the dot); never more than the whole picture
  let cw = Math.min(1, Math.max(bw * 2.6, 0.12)), ch = Math.min(1, cw * ar / 2.2);
  if (ch < bh * 1.8) { ch = Math.min(1, bh * 1.8); cw = Math.min(1, ch * 2.2 / ar); }
  const mid = (a, b, size) => Math.min(1 - size, Math.max(0, (a + b) / 2 - size / 2));
  const cl = mid(box.left, box.right, cw), ct = mid(box.top, box.bottom, ch), at = (v, o, size) => (v - o) / size * 100 + '%';
  const img = h('img', { src: pic.thumb, alt, draggable: 'false' });
  Object.assign(img.style, { left: at(0, cl, cw), top: at(0, ct, ch), width: 100 / cw + '%', height: 100 / ch + '%' });
  const r = h('span.dbox'), dot = h('span.dpt');
  Object.assign(r.style, { left: at(box.left, cl, cw), top: at(box.top, ct, ch), width: bw / cw * 100 + '%', height: bh / ch * 100 + '%' });
  Object.assign(dot.style, { left: at(pt[0], cl, cw), top: at(pt[1], ct, ch) });
  const wrap = h('span.dthumb.big.zoom', img, r, dot);
  wrap.style.setProperty('--ar', Math.min(20, Math.max(0.2, cw * ar / ch)));
  return wrap;
}
/* A Find on screen's last run (an Ask AI's find question q, else its first), when it found it: the picture it looked in (its
   Screenshot's, by the out's of) and the box as fractions of it (the old one's own, else its spot on the Screenshot's area) */
function foundPic(st, q) {
  const o = tryOut(st);
  q = q || (isDecide(st) ? st.questions.find(x => x.kind === 'find') : null);
  const k = q ? qKeys(q) : { found: 'found', spot: 'spot' };
  if (!o || o.fields[k.found] !== 'Yes') return null;
  const shot = stepOfId(o.of), pic = tryVal(shot, 'picture') || null;
  if (o.fields.left != null && !(q && q.id)) return { pic, box: o.fields };
  const s = parseSpot(o.fields[k.spot]), a = parseSpot(tryVal(shot, 'area'));
  return s && a && a[2] && a[3] ? { pic, box: { spot: o.fields[k.spot], left: (s[0] - a[0]) / a[2], top: (s[1] - a[1]) / a[3], right: (s[0] + s[2] - a[0]) / a[2], bottom: (s[1] + s[3] - a[1]) / a[3] } } : null;
}
/* A step's chip on the line under its card: what it gives as one thing and, after Try it, its value (a thumbnail, where it
   found it, the answer's start); null for a step that gives nothing */
function chipOf(st) {
  const g = givesOf(st), f = (tryOut(st) || {}).fields;
  if (!g.length) return null;
  if (st.type === 'screenshot') return { name: 'Screenshot', icon: 'screenshot', thumb: f && f.picture ? dthumb(f.picture) : null, val: f && f.picture ? fmtVal(g[0], f.picture) : '' };
  if (st.type === 'find') {
    const fp = foundPic(st);
    return { name: dataKey(st), icon: 'showbox', thumb: fp ? dthumb(fp.pic, fp.box) : null, val: !f ? '' : fp ? fmtVal({ kind: 'spot' }, f.spot) || 'Found' : 'Not found' };
  }
  return { name: dataName(st, g[0]), icon: g[0].icon || DKIND[g[0].kind][1], thumb: null, val: f ? trunc(fmtVal(g[0], f[g[0].key]), 40) : '' };
}
/* An Ask AI's chips: one per question, its name and, after Try it, its answer and how sure ("Yes 91%"); a find question its
   thumbnail with the box and its spot ("160×48 at 812, 340") */
function qChip(st, q, i) {
  const f = (tryOut(st) || {}).fields, k = qKeys(q), name = qName(q, i), conf = f && typeof f[k.conf] === 'number' ? ` ${Math.round(f[k.conf])}%` : '';
  if (q.kind === 'find') {
    const fp = foundPic(st, q);
    return { name, icon: Q_KIND[q.kind][1], thumb: fp ? dthumb(fp.pic, fp.box) : null, key: k.v, val: !f ? '' : fp ? fmtVal({ kind: 'spot' }, f[k.spot]) : f[k.found] ? 'Not found' : '' };
  }
  return { name, icon: Q_KIND[q.kind][1], thumb: null, key: k.v, val: f && f[k.v] != null ? trunc(String(f[k.v]), 30) + conf : '' };
}

const IS_MOCK = !(window.ipc && typeof window.ipc.postMessage === 'function');
// Half a character (a lone surrogate), from any source: it becomes U+FFFD. The host's JSON reader refuses a whole message that holds one
const wellFormed = v => (typeof v === 'string' ? v.toWellFormed() : Array.isArray(v) ? v.map(wellFormed)
  : v && typeof v === 'object' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k.toWellFormed(), wellFormed(x)])) : v);
/* The mock host (mock.js) isn't in the exe, so the page loads it only without the app; it runs after the page's other scripts
   may have posted, and those posts wait for it */
let mockQueue = [];
if (IS_MOCK) document.head.append(h('script', { src: 'mock.js', onload: () => { const q = mockQueue; mockQueue = null; q.forEach(m => mock.handle(m)); } }));
const waiting = new Map();
const localWait = new Map();   // localModels requests by id
let localSeq = 0;

const host = {
  post(msg) {
    if (IS_MOCK && mockQueue) mockQueue.push(msg);
    else if (IS_MOCK) mock.handle(msg);
    else window.ipc.postMessage(JSON.stringify(wellFormed(msg)));
  },
  keyValue(arg) {
    return new Promise(resolve => {
      const k = `${arg.provider || ''}|${arg.env || ''}`;
      const done = v => { clearTimeout(t); resolve(v || ''); };
      const t = setTimeout(() => { (waiting.get(k) || []).splice(0); waiting.delete(k); resolve(''); }, 6000);
      waiting.set(k, [...(waiting.get(k) || []), done]);
      host.post({ op: 'keyValue', ...arg });
    });
  },
};
