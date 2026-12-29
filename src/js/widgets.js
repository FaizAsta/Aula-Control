// Edit layout: the pencil in the header turns a page into a home screen of cards. Drag a card to put it somewhere else, pull
// the handle on its bottom-right corner to make it larger or smaller, press Done. The arrangement is remembered ("aula.widgets", with the other settings).
//
// A page opts in with markup (see the Lighting panel in index.html):
//   <div class="split wgrid" data-wgrid="lighting">                    the grid: 12 columns
//     <div class="group wg" data-wid="speed" data-wc="5" data-wmin="4">  a card: its name, the width it starts with and the narrowest it may get
//
// Every keyboard has it. The F75, F75 Pro and F87 share the Lighting panel above (grid "lighting"). The F75 Max and the F75 HE have a
// Lighting page that max-ui.js builds when one of them takes the window and throws away when it goes, so a grid can also come and go while
// the app runs: scan() finds the new ones (it runs whenever #maxRoot gets or loses children) and lets go of the old ones. Each of those
// keyboards saves its own arrangement ("lighting-max", "lighting-he"): they do not have the same cards.
//
// How it lays out. The grid has tiny rows (UNIT px). Every card measures its own height and asks for exactly the rows it needs
// (grid-row: span n), with `grid-auto-flow: dense`, so cards of different heights pack against each other without gaps. A card
// the person pulled taller gets a min-height instead of a fixed height, so its content can never be cut off. Moving a card
// only changes the order (CSS `order`; the page is never re-ordered in the DOM, which would restart the glass layers).
//
// The keyboard picture above the cards (.stage) is not in the grid, but it has the same corner handle while editing: pull it sideways to
// make the picture narrower or wider (it stays centred, in columns of the same 12) and up or down to make it shorter or taller. Its size
// is one setting for every page (saved as "stage" next to the grids) and Reset layout puts it back.
//
// Pushed to one side: a picture that is narrower than the page can also be dragged to the left or the right (or put there with the arrow
// keys). It then joins the Lighting grid as a card of its own, first in the order and in the columns at that side, so the cards that fit
// (the grid packs them densely) fill the room beside it. Anywhere else (centred, full width, another page, a narrow window) it stays above the
// cards as before. Which side is saved with its size (\"stage\": { c, h, s }) and Reset layout puts it back in the middle.
//
// Pulling is smooth: while a handle is held the card follows the pointer pixel by pixel (the cards around it already make room as it
// grows); on release it eases into the nearest column and row, and so does a size that changes in one step (arrow keys, Reset layout).
//
// Removing a card: every card has a round "-" button on its top-left corner while editing (Delete on a focused card does the same). A removed
// card is not drawn at all (data-wgone, display: none; it stays in the DOM, so the code that fills it keeps working) and waits in the
// "Removed cards" tray above the grid, where pressing it puts it back in the place it had. Which cards are removed is saved with the
// layout (`h: 1` on its entry) and Reset layout brings every one of them back.
(() => {
  'use strict';

  const KEY = 'aula.widgets';
  const COLS = 12;
  const UNIT = 8; // px: one grid row
  const GAP = 14; // px: the space under every card
  const ROW = 40; // px: one step when a card is pulled taller (5 grid rows)
  const MAX_ROWS = 30;
  const DRAG_FROM = 5; // px the pointer must move before a press becomes a drag
  const SWAP_EVERY = 170; // ms between two reorders while dragging, so cards do not trade places back and forth
  const host = window.aulaHost || null;
  const preview = !!window.AULA_PREVIEW; // the live pictures on the "Which UI" cards: laid out, but never edited or saved
  const reduce = window.matchMedia ? window.matchMedia('(prefers-reduced-motion: reduce)') : { matches: false };
  const oneColumn = window.matchMedia ? window.matchMedia('(max-width: 880px)') : { matches: false }; // widgets.css: every card is full width, so only the height can change

  const $ = (s, r = document) => r.querySelector(s);
  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
  const raf = (fn) => requestAnimationFrame(fn);

  // ------------------------------------------------------------------ saved layout
  function readAll() {
    let raw = null;
    try {
      if (host && host.loadMemory) raw = (host.loadMemory() || {})[KEY] ?? null;
    } catch (_) {
      raw = null;
    }
    if (raw == null) {
      try {
        raw = localStorage.getItem(KEY);
      } catch (_) {
        raw = null;
      }
    }
    try {
      const o = JSON.parse(raw);
      return o && typeof o === 'object' ? o : {};
    } catch (_) {
      return {};
    }
  }
  function writeAll(o) {
    if (preview) return;
    const v = JSON.stringify(o);
    try {
      if (host && host.setMemory) host.setMemory(KEY, v);
      else localStorage.setItem(KEY, v);
    } catch (_) {
      /* the layout is then only kept until the app closes */
    }
  }

  // ------------------------------------------------------------------ grids
  const grids = [];
  let editing = null; // the grid being edited
  let busy = null; // the drag or resize in progress

  // The keyboard picture. c = width in columns (12 = the full width), h = height in px (0 = automatic, the style sheet's own).
  const STAGE_MIN_C = 7; // narrower and the chips along its bottom edge would not fit
  const STAGE_MIN_H = 150;
  const STAGE_MAX_H = 600;
  const STAGE_STEP = 4; // px
  const STAGE_SNAP = 14; // px: pulled this close to its automatic height it is "automatic" again
  // side: where a picture narrower than the page sits: 'center' (the default), or at the 'start' / 'end' of the row (the left / right edge, the
  // other way round in a right-to-left language, like the grid itself).
  const SIDES = ['start', 'end'];
  const stage = { el: $('.stage'), c: COLS, h: 0, side: 'center', min: STAGE_MIN_C, label: 'Keyboard preview', ring: null, grips: null, n: 0, anim: false, th: 0, sizeAnim: null, home: null };
  const rtl = () => getComputedStyle(document.documentElement).direction === 'rtl';
  /** Which edge the picture is pushed against on the screen: 'left', 'right', or 'center' (also when it is as wide as the page). */
  function anchorOf(side = stage.side) {
    if (side === 'center' || stage.c >= COLS) return 'center';
    return (side === 'start') === !rtl() ? 'left' : 'right';
  }
  /** The side that puts the picture at a place on the screen ('left', 'right' or 'center'). */
  const sideAt = (where) => (where === 'center' ? 'center' : (where === 'left') === !rtl() ? 'start' : 'end');
  function applyStage() {
    const el = stage.el;
    if (!el) return;
    el.style.setProperty('--st-c', stage.c);
    el.toggleAttribute('data-wsized', stage.c < COLS);
    el.toggleAttribute('data-hsized', !!stage.h);
    el.style.height = stage.h ? `${stage.h}px` : '';
    if (stage.side === 'center') el.removeAttribute('data-wside');
    else el.dataset.wside = stage.side;
    el.toggleAttribute('data-wflip', anchorOf() === 'right'); // widgets.css: its handle is on the bottom-left corner, the free one
  }
  function setStage(c, h, side) {
    stage.c = clamp(Math.round(+c) || COLS, STAGE_MIN_C, COLS);
    stage.h = h ? clamp(Math.round(+h), STAGE_MIN_H, STAGE_MAX_H) : 0;
    stage.side = stage.c < COLS && SIDES.includes(side) ? side : 'center'; // a full-width picture has no side
    applyStage();
  }
  /** The height the picture has with nothing asked of it (reading it makes the browser lay out again). */
  function stageAuto() {
    const el = stage.el;
    const keep = el.style.height;
    el.style.height = '';
    const h = el.offsetHeight;
    el.style.height = keep;
    return h;
  }

  function build(el) {
    const items = [...el.children]
      .filter((c) => c.classList.contains('wg') && c.dataset.wid)
      .map((c) => ({
        id: c.dataset.wid,
        el: c,
        c0: clamp(+c.dataset.wc || 6, 1, COLS),
        min: clamp(+c.dataset.wmin || 3, 1, COLS),
        c: 0,
        r: 0,
        hidden: false, // removed by the person (see the comment at the top)
        like: c.dataset.wlike || '',
        label: c.dataset.wlabel || ($('h2, h3, label', c) || {}).textContent || c.dataset.wid,
      }));
    // Each card has a column of its own (x), so a card that grows, shrinks or goes away never sends another one across the page.
    // By default the wide cards are on the left and the narrow ones on the right. 0 = not known yet (pin() takes it from the screen).
    const side = (readAll().stage || {}).s; // the picture docked at a side takes columns of its own
    for (const i of items) i.x = side && side !== 'center' ? 0 : i.c0 >= 7 ? 1 : COLS + 1 - i.c0;
    const g = { name: el.dataset.wgrid, el, items, defaults: items.map((i) => ({ id: i.id, c: i.c0, r: 0, x: i.x })), ro: null };
    restore(g, readAll()[g.name]);
    g.ro = new ResizeObserver(() => fit(g)); // right away, in the same frame: a card that grew must not be drawn over its neighbour for even one frame
    for (const it of items) g.ro.observe(it.el);
    layout(g);
    return g;
  }

  /** Puts a saved arrangement (or the defaults) into g.items. Anything unknown in it is ignored. A card the saved list does not have (one that
   *  a newer version added) goes in front of the card that follows it by default, as wide as the card named in its data-wlike, if any. */
  function restore(g, saved) {
    const byId = new Map(g.items.map((i) => [i.id, i]));
    const defaults = g.items.slice();
    const order = [];
    const want = Array.isArray(saved) ? saved : [];
    for (const s of want) {
      const it = s && byId.get(s.id);
      if (!it || order.includes(it)) continue;
      it.c = clamp(Math.round(+s.c) || it.c0, it.min, COLS);
      it.r = clamp(Math.round(+s.r) || 0, 0, MAX_ROWS);
      it.hidden = !!s.h;
      it.x = clamp(Math.round(+s.x) || 0, 0, COLS);
      order.push(it);
    }
    defaults.forEach((it, i) => {
      if (order.includes(it)) return;
      const twin = it.like && order.find((x) => x.id === it.like);
      it.c = twin ? clamp(twin.c, it.min, COLS) : it.c0;
      it.r = 0;
      it.hidden = false;
      if (want.length) it.x = 0; // new to a saved arrangement: it goes where there is room
      const next = defaults.slice(i + 1).find((x) => order.includes(x));
      if (next) order.splice(order.indexOf(next), 0, it);
      else order.push(it);
    });
    g.items = order;
  }

  function style(it) {
    it.el.style.gridColumn = it.x ? `${Math.min(it.x, COLS + 1 - it.c)} / span ${it.c}` : `span ${it.c}`;
    it.el.style.minHeight = it.r ? `${it.r * ROW - GAP}px` : '';
    it.el.toggleAttribute('data-wgone', it.hidden); // widgets.css: not drawn at all
  }
  /** Gives each card on screen that has no column the one it is in now. Not while arranging, nor while a custom effect has changed the page. */
  function pin(g) {
    const loose = g.items.filter((it) => !it.x && it.el.offsetHeight > 0);
    if (!loose.length || editing || preview || oneColumn.matches || g.el.querySelector('.is-music, .is-screenfx, .is-giffx')) return;
    const gap = parseFloat(getComputedStyle(g.el).columnGap) || 0;
    const W = g.el.clientWidth;
    const found = loose.map((it) => (rtl() ? W - it.el.offsetLeft - it.el.offsetWidth : it.el.offsetLeft));
    loose.forEach((it, i) => {
      it.x = clamp(Math.round(found[i] / ((W + gap) / COLS)) + 1, 1, COLS);
      style(it);
    });
  }
  /** The person is moving or resizing cards: they flow freely until Edit layout ends. */
  function free() {
    if (!editing) return;
    for (const it of editing.items) {
      it.x = 0;
      style(it);
    }
  }
  function layout(g) {
    g.items.forEach((it, i) => {
      it.el.style.order = i;
      style(it);
    });
    fit(g);
  }
  /** Gives every card the grid rows its height needs. */
  function fit(g) {
    for (const it of g.items) {
      const h = it.anim ? it.th : it.el.offsetHeight; // a card that is easing to a new size asks for the rows of the size it is going to
      if (!h) continue; // not on screen (another tab): measured when it is shown, the observer fires then
      const n = Math.ceil((h + GAP) / UNIT);
      if (it.n !== n) {
        it.n = n;
        it.el.style.gridRow = `span ${n}`;
      }
    }
    const el = stage.el;
    if (el && el.parentElement === g.el) {
      // the keyboard picture pushed to one side: it asks for its rows like a card does
      const h = stage.anim ? stage.th : el.offsetHeight;
      if (h) {
        const n = Math.ceil((h + GAP) / UNIT);
        if (stage.n !== n) {
          stage.n = n;
          el.style.gridRow = `span ${n}`;
        }
      }
    }
    pin(g);
  }
  /** Where the picture lives. Normally above the cards, outside the page that scrolls (pinned). Pushed to one side, and while the Lighting grid is
   *  on screen, it is the first card of that grid, in the columns at its side: the cards that fit pack up beside it. Anywhere else it goes back. */
  function placeStage() {
    const el = stage.el;
    if (!el) return;
    if (!stage.home) stage.home = { parent: el.parentElement, next: el.nextElementSibling };
    const g = grids.find((x) => x.el.getClientRects().length) || null;
    const dock = !!g && stage.side !== 'center' && stage.c < COLS && !oneColumn.matches;
    if (dock) {
      if (el.parentElement !== g.el) {
        g.el.prepend(el);
        g.ro.observe(el); // its size changes (pulled, or a smaller window) move the cards around it
      }
      el.style.order = '-1';
      el.style.gridColumn = `${stage.side === 'end' ? COLS - stage.c + 1 : 1} / span ${stage.c}`;
      el.toggleAttribute('data-wdock', true);
      fit(g);
    } else undockStage();
  }
  /** Puts the picture back above the cards, if it was moved into a grid. */
  function undockStage() {
    const el = stage.el;
    if (!el || !el.hasAttribute('data-wdock')) return;
    const from = grids.find((x) => x.el === el.parentElement);
    if (from) from.ro.unobserve(el);
    const { parent, next } = stage.home;
    parent.insertBefore(el, next && next.parentElement === parent ? next : null);
    el.removeAttribute('data-wdock');
    el.style.order = el.style.gridColumn = el.style.gridRow = '';
    stage.n = 0;
    stage.anim = false;
  }
  if (oneColumn.addEventListener) oneColumn.addEventListener('change', () => placeStage()); // the window got narrow: no room beside the picture
  const save = (g) => {
    const all = readAll();
    const same = g.items.every((it, i) => g.defaults[i].id === it.id && g.defaults[i].c === it.c && (!it.x || g.defaults[i].x === it.x) && !it.r && !it.hidden);
    if (same) delete all[g.name];
    else all[g.name] = g.items.map((it) => ({ id: it.id, c: it.c, r: it.r, ...(it.x && { x: it.x }), ...(it.hidden && { h: 1 }) }));
    if (stage.c < COLS || stage.h) all.stage = { c: stage.c, h: stage.h, s: stage.side };
    else delete all.stage;
    writeAll(all);
  };
  const visible = (g) => g.items.filter((it) => it.el.offsetHeight > 0);

  const EASE = 'cubic-bezier(0.2, 0.8, 0.2, 1)';
  const cancelSize = (it) => {
    it.sizeAnim = null;
    it.anim = false;
    for (const a of it.el.getAnimations()) if (a.id === 'wg-size') a.cancel();
  };

  /** Runs `change` (which moves or resizes cards) and slides every other card from where it was to where it is now. */
  function flip(g, change, skip) {
    const before = new Map();
    if (!reduce.matches) for (const it of g.items) if (it !== skip && it.el.offsetHeight) before.set(it, it.el.getBoundingClientRect());
    change();
    fit(g);
    for (const [it, a] of before) {
      // a card still sliding from the last change: its drawn place is `a`; drop that slide to read where it really is now, then carry on from `a`
      for (const an of it.el.getAnimations()) if (an.id === 'wg-flip') an.cancel();
      const b = it.el.getBoundingClientRect();
      // a card that also eases its own size (glide) slides by its corner; the others by their centre
      const dx = it.anim ? a.left - b.left : a.left + a.width / 2 - (b.left + b.width / 2);
      const dy = it.anim ? a.top - b.top : a.top + a.height / 2 - (b.top + b.height / 2);
      if (Math.abs(dx) < 1.5 && Math.abs(dy) < 1.5) continue;
      it.el.animate({ translate: [`${dx}px ${dy}px`, '0px 0px'] }, { duration: 300, easing: EASE, id: 'wg-flip' });
    }
  }

  /** Like flip, but the cards in `its` (one card or a list) also ease from the size they have to the size `change` gives them. */
  function glide(g, its, change) {
    const list = [].concat(its);
    const from = list.map((it) => [it.el.offsetWidth, it.el.offsetHeight]); // where they are drawn now, even in the middle of an earlier glide
    flip(g, () => {
      change();
      list.forEach((it, i) => {
        it.tw = it.el.offsetWidth; // reading it makes the browser lay out again
        it.th = it.el.offsetHeight;
        it.anim = !reduce.matches && it.th > 0 && (Math.abs(it.tw - from[i][0]) >= 1 || Math.abs(it.th - from[i][1]) >= 1);
      });
    });
    list.forEach((it, i) => {
      if (!it.anim) return;
      for (const old of it.el.getAnimations()) if (old.id === 'wg-size') old.cancel();
      const a = it.el.animate(
        [{ width: `${from[i][0]}px`, height: `${from[i][1]}px` }, { width: `${it.tw}px`, height: `${it.th}px` }],
        { duration: 300, easing: EASE, id: 'wg-size' }
      );
      it.sizeAnim = a;
      const done = () => {
        if (it.sizeAnim !== a) return; // a newer glide (or a new pull) took over
        it.sizeAnim = null;
        it.anim = false;
        fit(g);
      };
      a.addEventListener('finish', done);
      a.addEventListener('cancel', done);
    });
  }

  // ------------------------------------------------------------------ editing
  const btnEdit = $('#wgEdit');
  const bar = $('#wgBar');
  const btnDone = $('#wgDone');
  const btnReset = $('#wgReset');
  const hint = document.createElement('p');
  hint.className = 'wg-hint';
  hint.hidden = true;
  hint.setAttribute('aria-live', 'polite');
  hint.textContent = 'Drag a card to move it, pull its corner to resize it, or press − to remove it.';
  // Only shown while the keyboard picture is narrower than the page (then it can be pushed to a side).
  const hintStage = Object.assign(document.createElement('span'), { className: 'wg-hint-stage', textContent: 'Drag the keyboard picture to the left or right to make room beside it.' });
  hintStage.hidden = true;
  hint.append(hintStage);
  const syncHint = () => (hintStage.hidden = !(stage.c < COLS));

  // The tray of removed cards: one button per card, pressing it puts the card back. Only shown while editing and while a card is removed.
  const tray = document.createElement('div');
  tray.className = 'wg-tray';
  tray.hidden = true;
  tray.setAttribute('role', 'group');
  tray.setAttribute('aria-label', 'Removed cards');
  const trayTitle = Object.assign(document.createElement('span'), { className: 'wg-tray-title', textContent: 'Removed cards' });
  const trayList = Object.assign(document.createElement('span'), { className: 'wg-tray-list' });
  tray.append(trayTitle, trayList);

  const PLUS = 'M12 5v14M5 12h14';
  const MINUS = 'M7 12h10';
  const icon = (d) => {
    const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    s.setAttribute('viewBox', '0 0 24 24');
    s.setAttribute('aria-hidden', 'true');
    const p = document.createElementNS('http://www.w3.org/2000/svg', 'path');
    p.setAttribute('d', d);
    s.append(p);
    return s;
  };

  /** Rebuilds the tray from the cards that are removed. */
  function refreshTray(g) {
    trayList.textContent = '';
    for (const it of g.items) {
      if (!it.hidden) continue;
      const b = Object.assign(document.createElement('button'), { className: 'wg-chip', type: 'button' });
      b.dataset.wchip = it.id; // not data-wid: that name belongs to the cards in the grid
      b.setAttribute('aria-label', `Add back the ${it.label} card`);
      b.title = `Add back the ${it.label} card`;
      b.append(icon(PLUS), Object.assign(document.createElement('span'), { textContent: it.label }));
      trayList.append(b);
    }
    tray.hidden = !editing || !trayList.childElementCount;
  }

  // The resize handle, like the volume tile on a phone's quick panel: one on the bottom-right corner that follows the card's rounded corner.
  // Pulling it sideways changes the width and pulling it up or down the height, both at once ('se' = south-east, as in the cursor name).
  const HANDLES = [{ edge: 'se', label: 'Change size' }];
  const GRIP = 48; // the handle's roomy invisible target, a square in the corner (widgets.css)
  const GRIP_PEN = 4; // the line's thickness
  const GRIP_INSET = 7; // from the card's rim to the outside of the line
  const GRIP_LEG = 14; // the straight bits of the line, along the right edge and along the bottom edge

  /** The line of the corner handle: a bracket whose bend is concentric with the card's own rounded corner, a few px inside its rim. */
  function cornerLine(el) {
    const R = Math.max(parseFloat(getComputedStyle(el).borderBottomRightRadius) || 0, 12); // the card's corner radius (the picture's is larger)
    const at = GRIP - GRIP_INSET - GRIP_PEN / 2; // the line's own axis, measured from the target's top-left
    const rho = Math.max(R - GRIP_INSET - GRIP_PEN / 2, 3); // radius of that axis around the corner's centre
    const cx = GRIP - R; // the corner's centre
    const d = `M${at} ${cx - GRIP_LEG}V${cx}A${rho} ${rho} 0 0 1 ${cx} ${at}H${cx - GRIP_LEG}`;
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('viewBox', `0 0 ${GRIP} ${GRIP}`);
    svg.setAttribute('aria-hidden', 'true');
    const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
    path.setAttribute('d', d);
    svg.append(path);
    return svg;
  }

  /** Makes a card (or the keyboard picture) ready for arranging: focusable, its controls resting, with its ring and handles. */
  function dress(it) {
    const el = it.el;
    it.was = { label: el.getAttribute('aria-label'), role: el.getAttribute('role'), tab: el.getAttribute('tabindex') }; // the keyboard picture has a label of its own
    el.tabIndex = 0;
    el.setAttribute('role', 'group');
    el.setAttribute('aria-label', it.label);
    for (const k of el.children) k.inert = true; // the controls rest while the cards are being arranged
    it.ring = Object.assign(document.createElement('div'), { className: 'wg-ring' });
    it.grips = HANDLES.map((h) => {
      const b = Object.assign(document.createElement('button'), { className: 'wg-grip', type: 'button' });
      b.dataset.edge = h.edge;
      b.setAttribute('aria-label', h.label);
      b.append(cornerLine(el));
      return b;
    });
    el.append(it.ring, ...it.grips);
    if (it !== stage) {
      // The round "-" on the corner. Not for the keyboard picture: it is always there.
      it.rm = Object.assign(document.createElement('button'), { className: 'wg-remove', type: 'button' });
      it.rm.setAttribute('aria-label', `Remove the ${it.label} card`);
      it.rm.title = `Remove the ${it.label} card`;
      it.rm.append(icon(MINUS));
      el.append(it.rm);
    }
  }
  function undress(it) {
    const el = it.el;
    const was = it.was || {};
    for (const [name, v] of [['tabindex', was.tab], ['role', was.role], ['aria-label', was.label]]) {
      if (v == null) el.removeAttribute(name);
      else el.setAttribute(name, v);
    }
    for (const k of el.children) k.inert = false;
    if (it.ring) it.ring.remove();
    if (it.grips) for (const b of it.grips) b.remove();
    if (it.rm) it.rm.remove();
    it.ring = it.grips = it.rm = it.was = null;
  }

  function begin(g) {
    if (editing || preview) return;
    editing = g;
    document.documentElement.classList.add('wg-editing');
    g.el.classList.add('is-editing');
    g.el.before(hint);
    hint.after(tray);
    hint.hidden = false;
    syncHint();
    refreshTray(g);
    for (const it of g.items) dress(it);
    if (stage.el) {
      stage.el.classList.add('wg-stage');
      dress(stage);
    }
    btnEdit.hidden = true;
    btnEdit.setAttribute('aria-pressed', 'true');
    bar.hidden = false;
    btnDone.focus({ preventScroll: true });
  }

  function end() {
    const g = editing;
    if (!g) return;
    stopBusy(true);
    editing = null;
    document.documentElement.classList.remove('wg-editing');
    g.el.classList.remove('is-editing');
    hint.hidden = true;
    tray.hidden = true;
    for (const it of g.items) undress(it);
    pin(g); // the arrangement as it now looks keeps its columns
    save(g);
    if (stage.el) {
      stage.el.classList.remove('wg-stage');
      undress(stage);
    }
    bar.hidden = true;
    btnEdit.setAttribute('aria-pressed', 'false');
    sync();
    if (!btnEdit.hidden) btnEdit.focus({ preventScroll: true });
  }

  const itemOf = (g, el) => g.items.find((it) => it.el === el);
  const cardAt = (g, x, y, self) => {
    // the card under a point in the grid's own coordinates (offsets ignore transforms, so a card that is still sliding counts at its new place)
    const list = visible(g);
    for (const it of list) {
      if (it === self) continue;
      const e = it.el;
      if (x >= e.offsetLeft && x <= e.offsetLeft + e.offsetWidth && y >= e.offsetTop && y <= e.offsetTop + e.offsetHeight + GAP) return it;
    }
    const rest = list.filter((it) => it !== self);
    if (!rest.length) return null;
    const st = stage.el && stage.el.parentElement === g.el ? stage.el : null;
    if (st && y >= st.offsetTop && y <= st.offsetTop + st.offsetHeight + GAP && (x < st.offsetLeft || x > st.offsetLeft + st.offsetWidth)) {
      // the room beside the picture: the card goes in front of the others, and the grid puts it there when it fits (otherwise below)
      return self && g.items.indexOf(self) < g.items.indexOf(rest[0]) ? null : rest[0];
    }
    if (y > Math.max(...rest.map((it) => it.el.offsetTop + it.el.offsetHeight))) return rest[rest.length - 1]; // below everything: to the end
    if (y < Math.min(...rest.map((it) => it.el.offsetTop))) return rest[0];
    return null;
  };

  function moveTo(g, it, index, skipFollow) {
    free();
    const from = g.items.indexOf(it);
    if (from === index || index < 0) return;
    flip(
      g,
      () => {
        g.items.splice(from, 1);
        g.items.splice(index, 0, it);
        g.items.forEach((x, i) => (x.el.style.order = i));
      },
      it
    );
    if (busy && busy.kind === 'drag' && !skipFollow) follow();
  }

  // ---- removing a card and putting it back
  /** A card that shows up (added back, or brought back by Reset layout) grows in from a little smaller. */
  function popIn(it) {
    if (reduce.matches || !it.el.offsetHeight) return;
    for (const a of it.el.getAnimations()) if (a.id === 'wg-pop') a.cancel();
    it.el.animate({ opacity: [0, 1], scale: [0.93, 1] }, { duration: 300, easing: EASE, id: 'wg-pop' });
  }

  /** The x of a card: it fades out, then is not drawn any more, and the cards around it slide into its place. */
  function hideCard(g, it) {
    free();
    if (it.hidden || it.leaving) return;
    const next = visible(g).filter((x) => x !== it);
    const to = next[Math.max(0, visible(g).indexOf(it))] || next[next.length - 1]; // where the focus goes
    const gone = () => {
      it.leaving = false;
      for (const a of it.el.getAnimations()) if (a.id === 'wg-leave') a.cancel();
      if (it.hidden) return;
      cancelSize(it); // (also when Done was pressed meanwhile: the card is still removed)
      flip(g, () => {
        it.hidden = true;
        style(it);
      }, it);
      refreshTray(g);
      save(g);
    };
    if (busy && busy.it === it) stopBusy(true);
    if (to) to.el.focus({ preventScroll: true });
    else btnDone.focus({ preventScroll: true });
    if (reduce.matches || !it.el.offsetHeight) {
      gone();
      return;
    }
    it.leaving = true;
    const a = it.el.animate({ opacity: [1, 0], scale: [1, 0.93] }, { duration: 170, easing: 'ease-in', fill: 'forwards', id: 'wg-leave' });
    a.addEventListener('finish', gone);
    a.addEventListener('cancel', () => (it.leaving = false));
  }

  /** A button of the tray: the card goes back where it was in the order, as wide as it was. */
  function showCard(g, it) {
    free();
    if (!it.hidden) return;
    flip(g, () => {
      it.hidden = false;
      style(it);
    }, it);
    popIn(it);
    refreshTray(g);
    save(g);
    it.el.scrollIntoView({ block: 'nearest', behavior: reduce.matches ? 'auto' : 'smooth' });
  }

  tray.addEventListener('click', (e) => {
    const g = editing;
    const b = e.target instanceof Element ? e.target.closest('.wg-chip') : null;
    const it = g && b ? g.items.find((x) => x.id === b.dataset.wchip) : null;
    if (!it) return;
    const near = b.nextElementSibling || b.previousElementSibling; // the tray is built again below: keep the focus on the card next to this one
    const keep = near ? near.dataset.wchip : '';
    showCard(g, it);
    const chip = keep ? [...trayList.children].find((x) => x.dataset.wchip === keep) : null;
    (chip || it.el).focus({ preventScroll: true }); // the tray is gone once its last card is back: the card itself takes the focus
  });

  // ---- dragging a card
  function follow() {
    const d = busy;
    const g = editing;
    const el = d.it.el;
    const gr = g.el.getBoundingClientRect();
    const px = d.cx - gr.left;
    const py = d.cy - gr.top;
    el.style.translate = `${px - d.gx - el.offsetLeft}px ${py - d.gy - el.offsetTop}px`;
    return { px, py };
  }
  function tick() {
    const d = busy;
    if (!d || d.kind !== 'drag') return;
    const sc = d.scroller;
    if (sc) {
      const r = sc.getBoundingClientRect();
      const edge = 60;
      if (d.cy > r.bottom - edge) sc.scrollTop += Math.min(20, 4 + (d.cy - (r.bottom - edge)) / 3);
      else if (d.cy < r.top + edge) sc.scrollTop -= Math.min(20, 4 + (r.top + edge - d.cy) / 3);
    }
    const { px, py } = follow();
    const now = performance.now();
    if (now - d.swapped > SWAP_EVERY) {
      const over = cardAt(editing, px, py, d.it);
      if (over) {
        d.swapped = now;
        moveTo(editing, d.it, editing.items.indexOf(over));
      }
    }
    d.raf = raf(tick);
  }
  function startDrag(it, e) {
    const g = editing;
    const el = it.el;
    const gr = g.el.getBoundingClientRect();
    busy = {
      kind: 'drag',
      it,
      cx: e.clientX,
      cy: e.clientY,
      gx: e.clientX - gr.left - el.offsetLeft,
      gy: e.clientY - gr.top - el.offsetTop,
      swapped: 0,
      scroller: el.closest('.panels, #maxRoot'), // the F75 pages scroll in .panels, the F75 Max / F75 HE screen in #maxRoot
      raf: 0,
      id: e.pointerId,
    };
    el.classList.add('wg-lift');
    cancelSize(it);
    el.getAnimations().forEach((a) => a.id === 'wg-slide' && a.cancel());
    busy.raf = raf(tick);
  }

  // ---- pulling the handle of a card (edge 'se': the corner, width and height together)
  function setSize(it, c, wantH) {
    free();
    const el = it.el;
    it.c = c;
    el.style.gridColumn = `span ${c}`;
    el.style.minHeight = '';
    let r = it.r;
    if (wantH != null) {
      const natural = el.offsetHeight; // its height at this width with nothing asked of it (reading it makes the browser lay out again)
      r = Math.round((wantH + GAP) / ROW);
      r = r * ROW - GAP <= natural + ROW / 2 ? 0 : Math.min(r, MAX_ROWS); // pulled back to its own height: it is "automatic" again
    }
    it.r = r;
    el.style.minHeight = r ? `${r * ROW - GAP}px` : '';
  }
  function startResize(it, e, edge) {
    const g = editing;
    cancelSize(it);
    const gap = parseFloat(getComputedStyle(g.el).columnGap) || 22;
    const step = (g.el.clientWidth + gap) / COLS; // one column and one gap
    busy = {
      kind: 'size', it, edge: oneColumn.matches ? 's' : edge, x0: e.clientX, y0: e.clientY, cx: e.clientX, cy: e.clientY,
      w0: it.el.offsetWidth, h0: it.el.offsetHeight, gap, step, minW: it.min * step - gap, maxW: COLS * step - gap,
      W: null, H: null, last: '', raf: 0, id: e.pointerId,
    };
    it.el.classList.add('wg-resizing');
  }
  /** While the handle is held the card is exactly as wide / tall as the pointer says. Only the columns it takes in the grid (so where the
   *  cards around it go) follow in whole steps; settleSize eases it into those steps when the handle is let go. */
  function sizeFrame() {
    const d = busy;
    if (!d || d.kind !== 'size') return;
    d.raf = 0;
    const it = d.it;
    const el = it.el;
    const W = d.edge.includes('e') ? clamp(d.w0 + (d.cx - d.x0), d.minW, d.maxW) : null;
    const H = d.edge.includes('s') ? Math.max(0, d.h0 + (d.cy - d.y0)) : null;
    const key = `${W == null ? '-' : Math.round(W)}:${H == null ? '-' : Math.round(H)}`;
    if (key === d.last) return;
    d.last = key;
    if (W != null) d.W = W;
    if (H != null) d.H = H;
    const c = W == null ? it.c : clamp(Math.round((W + d.gap) / d.step), it.min, COLS);
    flip(
      editing,
      () => {
        if (c !== it.c) {
          it.c = c;
          el.style.gridColumn = `span ${c}`;
        }
        if (W != null) el.style.width = `${Math.round(W)}px`;
        if (H != null) el.style.minHeight = `${Math.round(H)}px`; // below its own height this changes nothing: a card never gets cut
      },
      it
    );
  }
  /** The handle was let go: the card eases from the size it was pulled to into its column and row. */
  function settleSize(g, d) {
    const it = d.it;
    glide(g, it, () => {
      it.el.style.width = '';
      setSize(it, it.c, d.H != null ? d.H : null);
    });
  }

  // ---- pulling a handle of the keyboard picture
  function startStageResize(e, edge) {
    const g = editing;
    const el = stage.el;
    for (const a of el.getAnimations()) if (a.id === 'wg-size') a.cancel();
    const gap = parseFloat(getComputedStyle(g.el).columnGap) || 22;
    const host = el.parentElement;
    const cs = getComputedStyle(host);
    const fullW = host.clientWidth - (parseFloat(cs.paddingLeft) || 0) - (parseFloat(cs.paddingRight) || 0); // its width at 12 columns
    const step = (fullW + gap) / COLS;
    // How far the width changes for one px of the pointer: a centred picture grows on both sides (2), one pushed to the left edge grows to the
    // right (1), one pushed to the right edge grows to the left (-1: its handle is on the bottom-left corner then).
    const k = { center: 2, left: 1, right: -1 }[anchorOf()];
    busy = {
      kind: 'stage', it: stage, edge: oneColumn.matches ? 's' : edge, x0: e.clientX, y0: e.clientY, cx: e.clientX, cy: e.clientY,
      w0: el.offsetWidth, h0: el.offsetHeight, auto: stageAuto(), fullW, gap, step, k, minW: STAGE_MIN_C * step - gap,
      W: null, H: null, last: '', raf: 0, id: e.pointerId,
    };
    el.classList.add('wg-resizing');
  }
  /** The nearest allowed height to `px`; the picture's own height when that is close enough (stored as 0). */
  const stageHeight = (px, auto) => {
    const h = clamp(Math.round(px / STAGE_STEP) * STAGE_STEP, STAGE_MIN_H, STAGE_MAX_H);
    return Math.abs(h - auto) <= STAGE_SNAP ? 0 : h;
  };
  /** Sets the picture's size (columns, automatic-or-px height) and side, and eases from the size and place it is drawn at now to the new ones.
   *  `from` is the rectangle it was drawn at, when that is not where it is (it was being dragged). */
  function moveStage(c, h, side = stage.side, from = null) {
    const el = stage.el;
    if (!el) return;
    if (side !== 'center' || stage.side !== 'center') free(); // a picture beside the cards takes columns of its own
    const g = grids.find((x) => x.el.getClientRects().length) || null;
    const r0 = from || el.getBoundingClientRect();
    const w0 = el.offsetWidth;
    const h0 = el.offsetHeight;
    const before = stage.side;
    for (const a of el.getAnimations()) if (a.id === 'wg-size' || a.id === 'wg-move') a.cancel();
    stage.sizeAnim = null;
    stage.anim = false;
    el.style.width = ''; // back to the column rule in widgets.css
    const change = () => {
      setStage(c, h, side);
      placeStage();
      syncHint();
    };
    if (g) flip(g, change); // the cards around it slide to where they go now
    else change();
    const w1 = el.offsetWidth;
    const h1 = el.offsetHeight;
    if (reduce.matches) return;
    if (stage.side !== before || from) {
      // it changed its side (or was let go somewhere else): it slides from where it was drawn
      const r1 = el.getBoundingClientRect();
      const dx = r0.left + r0.width / 2 - (r1.left + r1.width / 2);
      const dy = r0.top + r0.height / 2 - (r1.top + r1.height / 2);
      if (Math.abs(dx) >= 1.5 || Math.abs(dy) >= 1.5) el.animate({ translate: [`${dx}px ${dy}px`, '0px 0px'] }, { duration: 300, easing: EASE, id: 'wg-move' });
    }
    if (Math.abs(w1 - w0) < 1 && Math.abs(h1 - h0) < 1) return;
    stage.anim = !!g && el.parentElement === g.el; // in the grid: the cards around it make room for the size it is going to
    stage.th = h1;
    const a = el.animate([{ width: `${w0}px`, height: `${h0}px` }, { width: `${w1}px`, height: `${h1}px` }], { duration: 300, easing: EASE, id: 'wg-size' });
    stage.sizeAnim = a;
    const done = () => {
      if (stage.sizeAnim !== a) return; // a newer change took over
      stage.sizeAnim = null;
      stage.anim = false;
      if (g) fit(g);
    };
    a.addEventListener('finish', done);
    a.addEventListener('cancel', done);
  }
  /** While the handle is held the picture is exactly as wide / tall as the pointer says (a centred one grows on both sides, so its width changes
   *  by twice the pointer's distance). Pushed to a side it is a card of the grid: the columns it takes follow in whole steps and the cards make room. */
  function stageFrame() {
    const d = busy;
    if (!d || d.kind !== 'stage') return;
    d.raf = 0;
    const el = stage.el;
    const docked = el.hasAttribute('data-wdock');
    let c = null;
    if (d.edge.includes('e')) {
      d.W = clamp(d.w0 + d.k * (d.cx - d.x0), d.minW, d.fullW);
      if (docked) c = clamp(Math.round((d.W + d.gap) / d.step), STAGE_MIN_C, COLS - 1); // full width waits until the handle is let go (it leaves the grid then)
    }
    if (d.edge.includes('s')) d.H = clamp(d.h0 + (d.cy - d.y0), STAGE_MIN_H, STAGE_MAX_H);
    const change = () => {
      if (d.edge.includes('e')) {
        el.setAttribute('data-wsized', ''); // centres it (widgets.css); the inline width below beats the column rule
        el.style.width = `${Math.round(d.W)}px`;
        if (c != null && c !== stage.c) {
          stage.c = c;
          el.style.setProperty('--st-c', c);
          el.style.gridColumn = `${stage.side === 'end' ? COLS - c + 1 : 1} / span ${c}`;
        }
      }
      if (d.edge.includes('s')) {
        el.setAttribute('data-hsized', '');
        el.style.height = `${Math.round(d.H)}px`;
      }
    };
    if (docked && editing) flip(editing, change);
    else change();
  }

  // ---- dragging the keyboard picture to the left or the right (only while it is narrower than the page)
  function startStageDrag(p, e) {
    const el = stage.el;
    const box = el.parentElement; // the grid, or the page's column when the picture is above the cards
    const cs = getComputedStyle(box);
    const cr = box.getBoundingClientRect();
    for (const a of el.getAnimations()) if (a.id === 'wg-size' || a.id === 'wg-move') a.cancel();
    stage.sizeAnim = null;
    stage.anim = false;
    busy = {
      kind: 'stagedrag', it: stage, x0: p.x, cx: e.clientX, cy: e.clientY, r0: el.getBoundingClientRect(),
      left: cr.left + (parseFloat(cs.paddingLeft) || 0), right: cr.right - (parseFloat(cs.paddingRight) || 0), raf: 0, id: e.pointerId,
    };
    el.classList.add('wg-lift');
    stageDragFrame();
  }
  /** The picture follows the pointer sideways, but never out of its row. */
  function stageDragFrame() {
    const d = busy;
    if (!d || d.kind !== 'stagedrag') return;
    d.raf = 0;
    const dx = clamp(d.cx - d.x0, d.left - d.r0.left, d.right - d.r0.right);
    stage.el.style.translate = `${dx}px 0px`;
  }
  /** Let go: it goes to the nearest of the three places (left edge, middle, right edge) from where it was dropped. */
  function dropStage(d) {
    const el = stage.el;
    const r = el.getBoundingClientRect(); // as drawn now: moved and lifted
    el.style.translate = '';
    const half = ((stage.c / COLS) * (d.right - d.left)) / 2; // half the picture's width: how far its middle is from the edge when it sits there
    const mid = d.left + (d.right - d.left) / 2;
    const x = r.left + r.width / 2;
    const near = [['left', d.left + half], ['center', mid], ['right', d.right - half]].sort((a, b) => Math.abs(a[1] - x) - Math.abs(b[1] - x))[0][0];
    moveStage(stage.c, stage.h, sideAt(near), r);
    el.focus({ preventScroll: true }); // moving it into (or out of) the grid took the focus with it
  }

  /** The handle was let go: the picture eases into the nearest column count and height. */
  function settleStage(d) {
    const c = d.W == null ? stage.c : clamp(Math.round((d.W + d.gap) / d.step), STAGE_MIN_C, COLS);
    const h = d.H == null ? stage.h : stageHeight(d.H, d.auto);
    moveStage(c, h);
  }

  function stopBusy(commit) {
    const d = busy;
    if (!d) return;
    if (d.raf && d.kind !== 'drag') {
      cancelAnimationFrame(d.raf); // the last move of the pointer has not been drawn yet: draw it, so the card settles from where the pointer is
      d.raf = 0;
      if (d.kind === 'size') sizeFrame();
      else if (d.kind === 'stagedrag') stageDragFrame();
      else stageFrame();
    }
    busy = null;
    const g = editing;
    const el = d.it.el;
    if (d.raf) cancelAnimationFrame(d.raf);
    if (d.kind === 'drag') {
      const from = el.style.translate;
      el.style.translate = '';
      el.classList.remove('wg-lift');
      if (from && !reduce.matches) el.animate({ translate: [from, '0px 0px'] }, { duration: 260, easing: 'cubic-bezier(0.2, 0.8, 0.2, 1)', id: 'wg-slide' });
    } else if (d.kind === 'stagedrag') {
      el.classList.remove('wg-lift');
      if (commit && g) dropStage(d);
      else el.style.translate = '';
    } else {
      el.classList.remove('wg-resizing');
      if (commit && g) {
        if (d.kind === 'size') settleSize(g, d);
        else settleStage(d);
      }
    }
    if (commit && g) save(g);
  }

  // ---- pointer input
  let press = null; // a pointer that went down on a card and has not moved far enough to be a drag yet
  document.addEventListener('pointerdown', (e) => {
    const g = editing;
    if (!g || e.button || busy || !(e.target instanceof Element)) return;
    const sg = e.target.closest('.stage.wg-stage > .wg-grip');
    if (sg) {
      e.preventDefault();
      stage.el.focus({ preventScroll: true });
      startStageResize(e, sg.dataset.edge);
      try { sg.setPointerCapture(e.pointerId); } catch (_) { /* the pointer is already gone */ }
      return;
    }
    const sb = e.target.closest('.stage.wg-stage');
    if (sb) {
      e.preventDefault();
      sb.focus({ preventScroll: true });
      if (stage.c < COLS && !oneColumn.matches) {
        // a picture narrower than the page can be pushed to the left or the right
        press = { it: stage, x: e.clientX, y: e.clientY, id: e.pointerId };
        try { sb.setPointerCapture(e.pointerId); } catch (_) { /* the pointer is already gone */ }
      }
      return;
    }
    const el = e.target.closest('.wgrid.is-editing > .wg');
    if (!el || !g.el.contains(el)) return;
    const it = itemOf(g, el);
    if (!it) return;
    e.preventDefault();
    if (e.target.closest('.wg-remove')) {
      hideCard(g, it); // right on the press, like a phone's home screen
      return;
    }
    el.focus({ preventScroll: true });
    const grip = e.target.closest('.wg-grip');
    if (grip) {
      startResize(it, e, grip.dataset.edge);
      try { grip.setPointerCapture(e.pointerId); } catch (_) { /* the pointer is already gone */ }
    } else {
      press = { it, x: e.clientX, y: e.clientY, id: e.pointerId };
      try { el.setPointerCapture(e.pointerId); } catch (_) { /* the pointer is already gone */ }
    }
  });
  document.addEventListener('pointermove', (e) => {
    if (press && e.pointerId === press.id) {
      if (Math.hypot(e.clientX - press.x, e.clientY - press.y) < DRAG_FROM) return;
      const p = press;
      press = null;
      if (p.it === stage) startStageDrag(p, e);
      else startDrag(p.it, e);
    }
    const d = busy;
    if (!d || e.pointerId !== d.id) return;
    d.cx = e.clientX;
    d.cy = e.clientY;
    if (d.kind === 'size' && !d.raf) d.raf = raf(sizeFrame);
    else if (d.kind === 'stage' && !d.raf) d.raf = raf(stageFrame);
    else if (d.kind === 'stagedrag' && !d.raf) d.raf = raf(stageDragFrame);
  });
  const release = (e) => {
    if (press && e.pointerId === press.id) press = null;
    if (busy && e.pointerId === busy.id) stopBusy(true);
  };
  document.addEventListener('pointerup', release);
  document.addEventListener('pointercancel', release);
  window.addEventListener('blur', () => {
    press = null;
    stopBusy(true);
  });

  // ---- keyboard: arrows move the focused card, Shift+arrows resize it
  document.addEventListener('keydown', (e) => {
    const g = editing;
    if (!g) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      end();
      return;
    }
    if (stage.el && e.target === stage.el && !e.shiftKey && /^Arrow(Left|Right)$/.test(e.key)) {
      e.preventDefault(); // Left / Right: the keyboard picture one place over (left edge, middle, right edge)
      if (stage.c < COLS && !oneColumn.matches) {
        const at = { left: -1, center: 0, right: 1 }[anchorOf()];
        const to = clamp(at + (e.key === 'ArrowRight' ? 1 : -1), -1, 1);
        if (to !== at) {
          moveStage(stage.c, stage.h, sideAt(to < 0 ? 'left' : to > 0 ? 'right' : 'center'));
          save(g);
          stage.el.focus({ preventScroll: true }); // moving it into (or out of) the grid took the focus with it
        }
      }
      return;
    }
    if (stage.el && e.target === stage.el && e.shiftKey && /^Arrow(Left|Right|Up|Down)$/.test(e.key)) {
      e.preventDefault(); // Shift+arrows: the keyboard picture's width (columns) and height
      const dc = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
      const dh = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
      moveStage(clamp(stage.c + dc, STAGE_MIN_C, COLS), dh ? stageHeight(stage.el.offsetHeight + dh * ROW, stageAuto()) : stage.h);
      save(g);
      stage.el.focus({ preventScroll: true }); // at full width the picture leaves the grid, which takes the focus with it
      return;
    }
    const el = e.target instanceof Element ? e.target.closest('.wgrid.is-editing > .wg') : null;
    const it = el && itemOf(g, el);
    if (it && e.target === el && (e.key === 'Delete' || e.key === 'Backspace')) {
      e.preventDefault(); // Delete on a card that has the focus removes it
      hideCard(g, it);
      return;
    }
    if (!it || !/^Arrow(Left|Right|Up|Down)$/.test(e.key) || e.target !== el) return;
    e.preventDefault();
    if (e.shiftKey) {
      const dc = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
      const dr = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
      const c = clamp(it.c + dc, it.min, COLS);
      const rows = it.r || Math.ceil((el.offsetHeight + GAP) / ROW);
      glide(g, it, () => setSize(it, c, dr ? (rows + dr) * ROW - GAP : el.offsetHeight));
    } else {
      const list = visible(g);
      const at = list.indexOf(it);
      const to = list[at + (e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 1)];
      if (to) moveTo(g, it, g.items.indexOf(to), true);
    }
    save(g);
    el.focus({ preventScroll: true });
    el.scrollIntoView({ block: 'nearest', behavior: reduce.matches ? 'auto' : 'smooth' });
  });

  // ---- the header buttons
  if (btnEdit) {
    btnEdit.addEventListener('click', () => {
      const g = grids.find((x) => x.el.getClientRects().length);
      if (g) begin(g);
    });
    btnDone.addEventListener('click', end);
    btnReset.addEventListener('click', () => {
      const g = editing;
      if (!g) return;
      const back = g.items.filter((it) => it.hidden); // cards that Reset brings back
      glide(g, visible(g), () => {
        restore(g, g.defaults);
        layout(g);
      });
      for (const it of back) popIn(it);
      refreshTray(g);
      moveStage(COLS, 0, 'center');
      save(g);
      stage.el.focus({ preventScroll: true });
    });
  }
  // A keyboard press on the "-" of a card (Enter or Space) arrives as a click with no pointer behind it; a mouse press was handled on pointerdown.
  document.addEventListener('click', (e) => {
    const g = editing;
    const rm = g && e.detail === 0 && e.target instanceof Element ? e.target.closest('.wg-remove') : null;
    const it = rm && itemOf(g, rm.closest('.wg'));
    if (it) hideCard(g, it);
  });

  /** The pencil is only there on a page that has cards to arrange; leaving that page ends the editing. */
  function sync() {
    const on = grids.some((x) => x.el.getClientRects().length);
    if (editing && !editing.el.getClientRects().length) end();
    if (!editing && btnEdit) btnEdit.hidden = !on || preview;
    placeStage(); // the picture joins the grid while its page is on screen, and goes back above the cards on the others
  }

  /** A grid that was thrown away with its page (the F75 Max / F75 HE screen is built again every time one of them takes the window). */
  function drop(g) {
    if (editing === g) end();
    undockStage(); // the picture must not go down with the page it was moved into
    g.ro.disconnect();
    const i = grids.indexOf(g);
    if (i > -1) grids.splice(i, 1);
  }
  /** Lets go of the grids that left the page and builds the ones that came. */
  function scan() {
    for (const g of grids.slice()) if (!g.el.isConnected) drop(g);
    for (const el of document.querySelectorAll('[data-wgrid]')) if (!grids.some((g) => g.el === el)) grids.push(build(el));
    sync();
  }
  /** Called by max-ui.js right before it takes its page down: editing ends and the keyboard picture goes home first, so it is not lost with the page. */
  function letGo() {
    if (editing) end();
    undockStage();
  }

  // ------------------------------------------------------------------ start
  for (const el of document.querySelectorAll('[data-wgrid]')) grids.push(build(el));
  const savedStage = readAll().stage;
  if (savedStage && typeof savedStage === 'object') setStage(savedStage.c, savedStage.h, savedStage.s);
  const watch = new MutationObserver(sync);
  const panels = $('.panels');
  if (panels) watch.observe(panels, { attributes: true, attributeFilter: ['hidden'], subtree: true });
  const shell = $('.shell');
  if (shell) watch.observe(shell, { attributes: true, attributeFilter: ['data-screen', 'data-family', 'data-max-view'] });
  // The F75 Max / F75 HE screen: its page is built into #maxRoot (and taken out again), and its sections switch by [hidden], like the panels.
  const maxRoot = $('#maxRoot');
  if (maxRoot) {
    new MutationObserver(scan).observe(maxRoot, { childList: true });
    watch.observe(maxRoot, { attributes: true, attributeFilter: ['hidden'], subtree: true });
  }
  scan(); // also finds a page that was built before this script ran
  // A language that reads the other way round turns left and right about: the grid does it by itself, the handle's corner does not.
  new MutationObserver(() => stage.el && stage.el.toggleAttribute('data-wflip', anchorOf() === 'right')).observe(document.documentElement, { attributes: true, attributeFilter: ['dir'] });
  window.AulaWidgets = { grids, stage, begin, end, sync, fit, placeStage, scan, letGo };
})();
