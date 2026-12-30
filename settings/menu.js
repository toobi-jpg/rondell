/* The one popup list (design-core "The one list"): every Settings dropdown, menu and picker, and the
   note window's and the chat panel's menus. It stands alone: no other Settings script, its own layer when the page has no
   #layer, icons passed in (a function returning a node, a node, or SVG markup); menu.css is its look. One global:
     rondellMenu.open({ anchor, items, value, onPick, onClose, label, align }): a menu in one call. items: rows { value, label,
       icon?, sub?, disabled?, danger? }, '-' a hairline, { switch: true, label, checked, onChange(on) } a switch row (it stays
       open; checked follows the switch). value gets the check; a pick closes the menu, focus back on the anchor, then
       onPick(item). align 'end' lines up the right edges. Returns the popup ({ el, anchor }), or null when it closed an open one.
     list(opts) + show(anchor, list, opts): the parts open() is made of (Settings' optList and openList);
     popup(anchor, el, opts), close(restore), openFor(anchor), place(), leave(el) */
'use strict';

const rondellMenu = (() => {
  let seq = 0, pop = null;
  const nid = p => `rm-${p}${++seq}`;
  function mk(tag, cls, attrs, ...kids) {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    for (const k in attrs || {}) {
      const v = attrs[k];
      if (v == null || v === false) continue;
      if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
      else e.setAttribute(k, v === true ? '' : v);
    }
    for (const c of kids.flat(Infinity)) if (c != null && c !== false) e.append(c.nodeType ? c : document.createTextNode(String(c)));
    return e;
  }
  const glyph = g => {
    if (!g) return null;
    if (typeof g === 'function') return g();
    if (g.nodeType) return g;
    const t = document.createElement('template');
    t.innerHTML = String(g).trim();
    return t.content.firstElementChild;
  };
  const SVG = 'http://www.w3.org/2000/svg';
  function tick() {
    const s = document.createElementNS(SVG, 'svg'), p = document.createElementNS(SVG, 'path');
    for (const [k, v] of Object.entries({ viewBox: '0 0 24 24', width: 16, height: 16, fill: 'none', stroke: 'currentColor', 'stroke-width': 1.8,
      'stroke-linecap': 'round', 'stroke-linejoin': 'round', 'aria-hidden': 'true' })) s.setAttribute(k, v);
    p.setAttribute('d', 'M5 12.5l4.5 4.5L19 7.5');
    s.append(p);
    return s;
  }
  const layer = () => document.getElementById('layer') || document.querySelector('.menu-layer') || document.body.appendChild(mk('div', 'menu-layer'));

  /* Runs an element's exit (its .out animation in the CSS), then removes it; at once when nothing animates */
  function leave(el) {
    el.classList.add('out');
    el.inert = true;
    const cs = getComputedStyle(el);
    if (cs.animationName === 'none' || !parseFloat(cs.animationDuration)) { el.remove(); return; }
    el.addEventListener('animationend', e => { if (e.target === el) el.remove(); });
    setTimeout(() => el.remove(), 400);   // in case the animation never ends (a hidden window)
  }
  function close(restore = true) {
    if (!pop) return;
    const { el, anchor, cleanup, tip } = pop;
    pop = null;
    cleanup();
    leave(el);
    anchor.setAttribute('aria-expanded', 'false');
    if (tip) anchor.title = tip;
    if (restore && anchor.isConnected) anchor.focus({ preventScroll: true });
  }
  /* el in a popup against anchor; opts: width, minWidth, align ('end': right edges lined up), onClose. A click outside, a
     scroll, a resize close it; Tab and Escape close it with focus back on the anchor */
  function popup(anchor, el, opts = {}) {
    close(false);
    el.classList.add('popup');
    el.style.animation = 'none';   // measured at its real size, not mid-scale
    layer().append(el);
    const r = anchor.getBoundingClientRect();
    el.style.minWidth = Math.max(r.width, opts.minWidth || 0) + 'px';
    if (opts.width) el.style.width = Math.min(opts.width, innerWidth - 16) + 'px';
    // placed below the anchor, or above it when there's more room there; again when the list fills in (place)
    const place = () => {
      el.style.maxHeight = '';
      const pr = el.getBoundingClientRect();
      let left = opts.align === 'end' ? Math.max(8, r.right - pr.width) : r.left, top = r.bottom + 6;
      if (left + pr.width > innerWidth - 8) left = Math.max(8, innerWidth - 8 - pr.width);
      if (top + pr.height > innerHeight - 8) {
        const below = innerHeight - r.bottom - 14, above = r.top - 14;
        if (above > below) {
          const hgt = Math.min(pr.height, above);
          el.style.maxHeight = hgt + 'px';
          top = r.top - 6 - hgt;
        } else el.style.maxHeight = Math.max(120, below) + 'px';
      }
      el.style.left = left + 'px'; el.style.top = top + 'px';
      // it grows from the anchor's middle, on the side the anchor is
      const up = top < r.top;
      el.style.transformOrigin = `${Math.round(r.left + r.width / 2 - left)}px ${up ? '100%' : '0'}`;
      el.style.setProperty('--pop-dy', up ? '4px' : '-4px');
    };
    place();
    el.style.animation = '';
    anchor.setAttribute('aria-expanded', 'true');
    // the anchor's tooltip would show over its list: put away while it's open (a dropdown repainting meanwhile sets .tip)
    const tip = anchor.getAttribute('title');
    anchor.removeAttribute('title');
    const onDown = e => { if (!el.contains(e.target) && !anchor.contains(e.target)) close(false); };
    const onScroll = e => { if (!el.contains(e.target)) close(false); };
    // Escape closes only the popup (stopped here, so a page's own Escape doesn't also close its window or pane)
    const onKey = e => {
      if (e.key === 'Tab') close(true);
      else if (e.key === 'Escape' && !e.defaultPrevented) { e.preventDefault(); e.stopPropagation(); close(true); }
    };
    document.addEventListener('pointerdown', onDown, true);
    const scrollTimer = setTimeout(() => document.addEventListener('scroll', onScroll, true), 200);   // ignore the scroll that revealed the anchor
    const onResize = () => close(false);
    window.addEventListener('resize', onResize);
    el.addEventListener('keydown', onKey);
    pop = { el, anchor, tip, place, cleanup() { clearTimeout(scrollTimer); document.removeEventListener('pointerdown', onDown, true); document.removeEventListener('scroll', onScroll, true); window.removeEventListener('resize', onResize); if (opts.onClose) opts.onClose(); } };
    return pop;
  }

  /* The list: 34 px rows on one grid: a 20 px check column (when rows can be picked), a 20 px icon column (when a row has
     an icon), the name, one line; a row's sub is its tooltip. A group after the first starts with a hairline, its label on
     it; a search header shows above 7 rows; footer rows sit under a hairline.
     groups: () => [{ label?, empty?, items: [{ value, label, icon?, sub?, badge?, font?, disabled?, danger? } or a switch row]}];
     onPick(item); selected(value): the check column; mode 'check': several picked, 'menu': menuitems (radios when
     selected is given); footer: [{ label, icon, onClick }]; head: elements above the list; check, searchIcon: the glyphs.
     Returns { el, rich, fill, start }: fill() repaints from groups (a list that comes later), start(kbd) shows the active
     row once the list is on screen */
  function list({ groups, onPick, selected, mode = 'listbox', footer = [], label, search = 'auto', head = null, empty = ['Nothing to choose yet.', 'No match.'], check = tick, searchIcon = null }) {
    const lid = nid('ol'), menu = mode === 'menu', ck = !!selected;
    const count = () => groups().reduce((n, g) => n + g.items.length, 0);
    const input = (search === 'auto' ? count() > 7 : search)
      ? mk('input', '', { type: 'text', placeholder: 'Search', 'aria-label': 'Search ' + String(label || '').toLowerCase(), autocomplete: 'off', spellcheck: 'false',
        role: 'combobox', 'aria-expanded': 'true', 'aria-controls': lid, oninput: () => fill() })
      : null;
    const lst = mk('div', 'dd-list', { id: lid, role: menu ? 'menu' : 'listbox', 'aria-label': label, 'aria-multiselectable': mode === 'check' ? 'true' : null });
    const foot = footer.length ? mk('div', 'dd-foot') : null;
    const el = mk('div', 'olist' + (input ? ' find' : ''), null, head ? mk('div', 'dd-head', null, head) : null, input ? mk('div', 'search', null, glyph(searchIcon), input) : null, lst, foot);
    let rows = [], act = -1, ic = false;
    const has = (it, q) => !q || `${it.label} ${it.sub || ''}`.toLowerCase().includes(q);
    const icoCol = it => (ic ? mk('span', 'opt-ico', null, glyph(it.icon)) : null);
    // the name; a row with font (a CSS font-family) draws it in that face (a property, never CSS text)
    const nameOf = it => { const n = mk('span', 'grow', null, it.label); if (it.font) n.style.fontFamily = it.font; return n; };
    // a switch row: the shared switch at its end; a click turns it, the list stays open
    function swRow(it) {
      const on = () => b.getAttribute('aria-checked') === 'true';
      const sw = mk('span', 'switch', { 'aria-hidden': 'true', 'aria-checked': String(!!it.checked) }, mk('span', 'knob'));
      const b = mk('button', 'opt opt-sw', { type: 'button', id: nid('o'), role: menu ? 'menuitemcheckbox' : 'option', 'aria-checked': String(!!it.checked), disabled: it.disabled, title: it.sub || null,
        onclick: () => { const v = !on(); b.setAttribute('aria-checked', String(v)); sw.setAttribute('aria-checked', String(v)); it.checked = v; if (it.onChange) it.onChange(v); } },
      ck ? mk('span', 'ck') : null, icoCol(it), nameOf(it), sw);
      return b;
    }
    function row(it) {
      if (it.switch) return swRow(it);
      const on = ck && it.value !== undefined && !!selected(it.value);
      return mk('button', 'opt' + (it.danger ? ' danger' : ''), { type: 'button', id: nid('o'), role: menu ? (ck ? 'menuitemradio' : 'menuitem') : 'option', disabled: it.disabled, title: it.sub || null,
        onclick: () => onPick(it), 'aria-selected': menu ? null : String(on), 'aria-checked': menu && ck ? String(on) : null },
      ck ? mk('span', 'ck', null, check()) : null, icoCol(it), nameOf(it), it.badge ? it.badge() : null);
    }
    function setAct(i, kbd) {
      if (rows[act]) rows[act].classList.remove('act');
      act = i;
      if (kbd != null) el.classList.toggle('kbd', kbd);
      const r = rows[i];
      if (input) { if (r) input.setAttribute('aria-activedescendant', r.id); else input.removeAttribute('aria-activedescendant'); }
      if (!r) return;
      r.classList.add('act');
      if (!input && document.activeElement !== r && (kbd || rows.includes(document.activeElement))) r.focus({ preventScroll: true });
      if (kbd) r.scrollIntoView({ block: 'nearest' });
    }
    function fill() {
      const q = input ? input.value.trim().toLowerCase() : '', gs = groups(), keep = rows.includes(document.activeElement) ? act : -1;
      ic = gs.some(g => g.items.some(it => it.icon));
      rows = [];
      let shown = 0;
      lst.replaceChildren(...gs.flatMap(g => {
        // a group's label is searched too
        const its = g.items.filter(it => has(it, q) || (g.label && g.label.toLowerCase().includes(q)));
        if (!its.length && !(g.empty && !q)) return [];
        const sec = shown++ || g.label ? [mk('div', 'dd-sec', { role: 'presentation' }, g.label || '')] : [];
        return [...sec, mk('div', '', { role: 'group', 'aria-label': g.label || null }, its.length
          ? its.map(it => { const r = row(it); rows.push(r); return r; })
          : mk('p', 'dd-empty', null, g.empty))];
      }));
      if (!lst.children.length) lst.append(mk('p', 'dd-empty', null, empty[q ? 1 : 0]));
      if (foot) foot.replaceChildren(...footer.map(f => {
        // its icon in the icon column, or in the check column of a list without icons
        const r = mk('button', 'opt foot', { type: 'button', id: nid('o'), role: menu ? 'menuitem' : 'option', onclick: () => f.onClick() },
          ck && ic ? mk('span', 'ck') : null, mk('span', ck && !ic ? 'ck' : 'opt-ico', null, glyph(f.icon)), mk('span', 'grow', null, f.label));
        rows.push(r);
        return r;
      }));
      const sel = rows.findIndex(r => r.getAttribute('aria-selected') === 'true' || (r.getAttribute('role') === 'menuitemradio' && r.getAttribute('aria-checked') === 'true'));
      const first = rows.findIndex(r => !r.disabled);
      setAct(keep >= 0 ? Math.min(keep, rows.length - 1) : q ? first : sel >= 0 ? sel : first, null);
      if (keep >= 0 && rows[act]) rows[act].focus({ preventScroll: true });
    }
    el.addEventListener('keydown', e => {
      const k = e.key, live = rows.filter(r => !r.disabled);
      if (['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(k) && live.length) {
        e.preventDefault();
        const i = live.indexOf(rows[act]);
        const n = k === 'Home' ? 0 : k === 'End' ? live.length - 1 : i < 0 ? (k === 'ArrowUp' ? live.length - 1 : 0) : (i + (k === 'ArrowDown' ? 1 : -1) + live.length) % live.length;
        setAct(rows.indexOf(live[n]), true);
      } else if (k === 'Enter' && input && e.target === input) {
        e.preventDefault();
        if (rows[act] && !rows[act].disabled) rows[act].click();
      } else if (!input && k.length === 1 && k !== ' ' && !e.ctrlKey && !e.altKey && !e.metaKey && rows.includes(e.target)) {
        // no search field: a letter jumps to the next row that starts with it
        const from = rows.indexOf(e.target), all = [...rows.slice(from + 1), ...rows.slice(0, from + 1)];
        const r = all.find(x => !x.disabled && x.textContent.trim().toLowerCase().startsWith(k.toLowerCase()));
        if (r) setAct(rows.indexOf(r), true);
      }
    });
    el.addEventListener('pointermove', e => {
      const r = e.target.closest && e.target.closest('.opt');
      if (r && !r.disabled && rows.includes(r) && rows[act] !== r) setAct(rows.indexOf(r), false);
      else el.classList.remove('kbd');
    });
    fill();
    return {
      el, fill, menu, rich: !menu && (ic || !!input),
      start(kbd) {
        el.classList.toggle('kbd', !!kbd);
        if (input) input.focus({ preventScroll: true });
        if (rows[act]) { if (!input) rows[act].focus({ preventScroll: true }); rows[act].scrollIntoView({ block: 'nearest' }); }
      },
    };
  }
  /* A list in a popup: 328 px with icons or a search, else the anchor's width (menus at least 220, selects 200); the
     active row shows its focus ring when the anchor was opened from the keyboard */
  function show(anchor, ol, opts = {}) {
    ol.el.classList.toggle('rich', ol.rich);
    anchor.setAttribute('aria-controls', ol.el.querySelector('.dd-list').id);
    const st = popup(anchor, ol.el, { ...(ol.rich ? { width: 328 } : { minWidth: ol.menu ? 220 : 200 }), ...opts });
    ol.start(anchor.matches(':focus-visible'));
    return st;
  }
  const openFor = a => !!pop && pop.anchor === a;
  function open({ anchor, items, value, onPick, onClose, label, align }) {
    if (openFor(anchor)) { close(true); return null; }
    // '-' starts a new group: a hairline between them
    const gs = [{ items: [] }];
    for (const it of items) if (it === '-') gs.push({ items: [] }); else if (it) gs[gs.length - 1].items.push(it);
    const groups = gs.filter(g => g.items.length), menu = groups.some(g => g.items.some(it => it.switch));
    const ol = list({ groups: () => groups, mode: menu ? 'menu' : 'listbox', label, search: false, selected: value === undefined ? undefined : v => v === value,
      onPick: it => { close(true); if (onPick) onPick(it); } });
    if (!anchor.hasAttribute('aria-haspopup')) anchor.setAttribute('aria-haspopup', menu ? 'menu' : 'listbox');
    return show(anchor, ol, { onClose, align });
  }
  return { open, list, show, popup, close, openFor, place: () => { if (pop) pop.place(); }, leave };
})();
