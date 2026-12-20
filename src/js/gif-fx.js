/*
 * GIF lighting: a Custom lighting effect (Lighting tab, Stock / Custom switch) that plays an animated GIF on the keys, like a tiny
 * screen made of key lights. The person adds any GIF (a button or a drop), the GIFs they added stay in a list, and the effect picture is
 * on the left with the other pictures; its controls (the list, fit, speed, brightness, colour boost, smoothness, Start / Stop) are a card
 * in the right-hand column, built like the Screen sync card (screen-fx.js).
 *
 *   GIF  ->  pictures (gif-core.js decodeGif)  ->  GifPlayer.grab()  ->  AulaScreen.ScreenStreamer  ->  one colour per key, to the keyboard
 *
 * The picture of the GIF is read by the same engine as the picture of the screen in Screen sync, so the colour work (a key takes the
 * average of the part of the picture above it, colour boost, gamma, smoothing) and every way of sending it to the keyboard are shared
 * (screen-core.js). Like Music rhythm and Screen sync it owns the keyboard's live mode, so only one of the three runs at a time:
 *   F75, F75 Pro, F87   the keyboard's live command (USB-C cable: one colour per key; 2.4G dongle: eight vertical slices).
 *   F75 HE              the keyboard has no live command, so the per-key table is written, only the pages that changed (he.js liveStart).
 *   F75 Max             USB-C: the keyboard's own realtime frame (max.js liveStart).
 * The F75 HE and F75 Max are drawn by this app, so the first time on a real keyboard the person is told and says go on.
 *
 * Where the GIFs live: the desktop app keeps a copy of every GIF in its own data folder (main.js, gifstore.js) and the list (names, a
 * little first-picture thumbnail, size, length) under one remembered key. Without the desktop app (a plain browser tab) the list lasts
 * until the page closes. Nothing leaves the computer.
 */
(() => {
  'use strict';

  const SC = window.AulaScreen;
  const M = window.AulaMusic;
  const CF = window.AulaCustomFx;
  const P = window.AulaProtocol;
  const G = window.AulaGifLight;
  if (!SC || !M || !CF || !P || !G || window.AULA_PREVIEW) return; // the small live pictures on the UI cards never play GIFs

  const host = window.aulaHost;
  const A = () => window.aulaApp || null;
  const KEY = 'aula.gifFx';
  const ID = 'gif-light';
  const NAME = 'GIF lighting';
  const DEFAULTS = { fit: 'fill', speed: 1, bright: 100, sat: 1.2, smooth: 1 };
  const hasStore = () => !!(host && host.gifs && typeof host.gifs.save === 'function');

  // ---------------------------------------------------------------- saved choices
  const num = (v, lo, hi, d) => (Number.isFinite(Number(v)) && v !== null && v !== '' ? Math.min(hi, Math.max(lo, Number(v))) : d);

  function cleanItem(r) {
    if (!r || typeof r !== 'object' || !G.isName(r.name)) return null;
    return {
      name: r.name,
      label: typeof r.label === 'string' && r.label.trim() ? r.label.trim().slice(0, G.MAX_LABEL) : 'GIF',
      w: Math.max(0, Math.round(num(r.w, 0, 65535, 0))),
      h: Math.max(0, Math.round(num(r.h, 0, 65535, 0))),
      n: Math.max(0, Math.round(num(r.n, 0, 100000, 0))),
      ms: Math.max(0, Math.round(num(r.ms, 0, 36000000, 0))),
      thumb: typeof r.thumb === 'string' && /^data:image\/(jpeg|png|webp);base64,[\w+/=]+$/.test(r.thumb) && r.thumb.length <= 30000 ? r.thumb : '',
    };
  }

  function clean(raw) {
    const r = raw && typeof raw === 'object' ? raw : {};
    const lib = [];
    if (hasStore() && Array.isArray(r.lib)) {
      for (const x of r.lib) {
        const it = cleanItem(x);
        if (it && !lib.some((y) => y.name === it.name)) lib.push(it);
        if (lib.length >= G.MAX_LIBRARY) break;
      }
    }
    return {
      fit: G.FITS.some((f) => f.id === r.fit) ? r.fit : DEFAULTS.fit,
      speed: num(r.speed, G.SPEED_MIN, G.SPEED_MAX, DEFAULTS.speed),
      bright: num(r.bright, 10, 100, DEFAULTS.bright),
      sat: num(r.sat, 0.5, 2.5, DEFAULTS.sat),
      smooth: num(r.smooth, 0, 10, DEFAULTS.smooth),
      lib,
      picked: lib.some((x) => x.name === r.picked) ? r.picked : lib[0] ? lib[0].name : null,
    };
  }

  /** @returns {{ value: object, fromHost: boolean }} */
  function load() {
    let raw = null;
    let fromHost = false;
    try {
      if (host && host.loadMemory) {
        const m = host.loadMemory();
        fromHost = !!m && typeof m === 'object';
        raw = (m || {})[KEY] ?? null;
      }
    } catch (_) {
      raw = null;
    }
    if (raw == null) {
      try {
        raw = JSON.parse(localStorage.getItem(KEY));
      } catch (_) {
        raw = null;
      }
    }
    if (typeof raw === 'string') {
      try {
        raw = JSON.parse(raw);
      } catch (_) {
        raw = null;
      }
    }
    return { value: clean(raw), fromHost };
  }

  function save() {
    const text = JSON.stringify(set);
    try {
      if (host && host.setMemory) host.setMemory(KEY, text);
    } catch (_) {
      /* not remembered: the choice still applies for this run */
    }
    try {
      localStorage.setItem(KEY, text);
    } catch (_) {
      /* no localStorage */
    }
  }

  const loaded = load();
  const set = loaded.value;

  // ---------------------------------------------------------------- state
  const S = {
    picked: false, // the tile was chosen, so the panel shows
    starting: false,
    running: false,
    adding: false, // a GIF is being read
    streamer: null,
    player: null,
    loop: null, // the pictures of the GIF that is picked, once read
    loopName: null,
    loadId: 0, // counts the reads, so a read that was overtaken stops
    layout: null, // the board the stream is for
    unsub: [],
    target: null, // the keyboard the stream is for ({ kind, session, api }), while it runs
    cols: new Map(), // F75 Max / F75 HE: what each key shows in the picture, light number -> [r, g, b]
    sendMap: new Map(), // the same frame in the form the keyboard's table takes
    board: null, // F75 Max over 2.4G: the one colour of the whole board
    paint: null, // the function the Max / HE keyboard picture asks for every key while the stream runs
    mem: new Map(), // GIFs kept in the page only (no desktop app): name -> bytes
    seq: 0,
    message: '',
    bad: false,
  };

  const el = (tag, attrs = {}, kids = []) => {
    const n = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) {
      if (k === 'text') n.textContent = v;
      else if (k === 'class') n.className = v;
      else n.setAttribute(k, v);
    }
    for (const c of [].concat(kids)) if (c) n.append(c);
    return n;
  };

  const session = () => (A() ? A().session : null);
  const current = () => set.lib.find((x) => x.name === set.picked) || null;

  /** The keyboard on screen (the same choice Music rhythm and Screen sync make): the F75 family, or the F75 Max / F75 HE session that is showing. */
  function target() {
    const a = A();
    if (a && a.max && a.max.active && a.max.active()) {
      const kind = (a.max.family && a.max.family()) || 'max';
      const s = (a.max.session && a.max.session(kind)) || a.max.max || null;
      return { kind, session: s, api: kind === 'he' ? window.AulaHe : window.AulaMax };
    }
    return { kind: 'f75', session: a ? a.session : null, api: null };
  }

  const NAMES = { f75: 'F75', max: 'F75 Max', he: 'F75 HE' };
  const layouts = {};
  function layoutOf(t) {
    if (layouts[t.kind]) return layouts[t.kind];
    const grid = t.api.GRID || { w: 16, h: 6 };
    const keys = t.api.keyLayout().map((k) => ({ led: k.led, x: k.x, y: k.y, w: k.w, h: k.h || 1 }));
    return (layouts[t.kind] = { id: `${t.kind}-gif`, KEYS: keys, WIDTH: grid.w, HEIGHT: grid.h });
  }

  const asText = (s) => String(s || '').replace('Music rhythm', NAME);

  // ---------------------------------------------------------------- the panel
  const ui = { panel: null, group: null, home: null, effect: null, hint: null, lib: null, file: null, add: null };

  function range(id, label, min, max, value, step, fmt, onInput) {
    const input = el('input', { class: 'range', id, type: 'range', min: String(min), max: String(max), step: String(step), value: String(value), 'aria-label': label });
    const val = el('span', { class: 'val music-val' });
    const sync = () => {
      input.style.setProperty('--pf', String((input.value - min) / (max - min)));
      val.textContent = fmt(Number(input.value));
    };
    input.addEventListener('input', () => {
      sync();
      onInput(Number(input.value));
    });
    sync();
    return { input, val, sync, wrap: el('div', { class: 'range-wrap music-range' }, [input]) };
  }

  const row = (label, forId, body, right) =>
    el('div', { class: 'music-row' }, [
      el('div', { class: 'music-row-head' }, [el('label', { class: 'music-label', for: forId, text: label }), right || null]),
      el('div', { class: 'music-ctl' }, [].concat(body)),
    ]);

  /** The little film-frame icon in the card title, drawn like the other field icons (skipped where svg cannot be made). */
  function gifIcon() {
    if (!document.createElementNS) return null;
    const NS = 'http://www.w3.org/2000/svg';
    const svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('class', 'fh-ico');
    svg.setAttribute('viewBox', '0 0 24 24');
    svg.setAttribute('aria-hidden', 'true');
    const rect = document.createElementNS(NS, 'rect');
    rect.setAttribute('x', '3');
    rect.setAttribute('y', '5');
    rect.setAttribute('width', '18');
    rect.setAttribute('height', '14');
    rect.setAttribute('rx', '2');
    const play = document.createElementNS(NS, 'path');
    play.setAttribute('d', 'M10 9.5v5l4.2-2.5z');
    svg.append(rect, play);
    return svg;
  }

  const fmtSpeed = (v) => `${Math.round(Math.pow(2, v) * 100) / 100}×`;

  function build() {
    const grid = document.getElementById('effects');
    const list = grid && grid.nextElementSibling && grid.nextElementSibling.classList.contains('fx-custom-list') ? grid.nextElementSibling : null;
    const card = document.getElementById('cardBright'); // the first card of the right-hand column
    const group = card && card.parentNode && card.parentNode.classList && card.parentNode.classList.contains('group') ? card.parentNode : null;
    if (!list && !group) return false;

    const panel = el('div', { class: 'field music-panel screen-panel gif-panel', id: 'gifPanel' });
    panel.hidden = true;

    const lib = el('div', { class: 'gif-lib', role: 'radiogroup', 'aria-label': 'Your GIFs' });
    const file = el('input', { type: 'file', id: 'gifFile', accept: 'image/gif,.gif', multiple: '', 'aria-label': 'Choose GIF files' });
    file.hidden = true;
    file.addEventListener('change', () => {
      const files = Array.from(file.files || []);
      file.value = ''; // the same file can be chosen again
      if (files.length) addFiles(files);
    });
    const dropHint = el('p', { class: 'hint gif-drop-hint', text: `Add an animated GIF with the + tile, or drop it here. Up to ${Math.floor(G.MAX_BYTES / 1048576)} MB each, ${G.MAX_LIBRARY} in the list.` });

    const fit = el('select', { class: 'select', id: 'gifFit', 'aria-label': 'How the GIF sits on the keys' });
    for (const f of G.FITS) fit.append(el('option', { value: f.id, text: f.label }));
    fit.value = set.fit;
    fit.addEventListener('change', () => {
      set.fit = G.FITS.some((f) => f.id === fit.value) ? fit.value : DEFAULTS.fit;
      save();
    });

    const speed = range('gifSpeed', 'Speed', -2, 2, Math.log2(set.speed), 0.05, fmtSpeed, (v) => {
      set.speed = Math.min(G.SPEED_MAX, Math.max(G.SPEED_MIN, Math.pow(2, v)));
      save();
    });
    const bright = range('gifBright', 'Brightness', 10, 100, set.bright, 1, (v) => `${v}%`, (v) => {
      set.bright = v;
      save();
    });
    const sat = range('gifSat', 'Colour boost', 0.5, 2.5, set.sat, 0.1, (v) => `${Math.round(v * 100)}%`, (v) => {
      set.sat = v;
      save();
    });
    const smooth = range('gifSmooth', 'Smoothness', 0, 10, set.smooth, 1, (v) => String(v), (v) => {
      set.smooth = v;
      save();
    });

    const preview = el('canvas', { class: 'music-meter screen-preview', width: '320', height: '120', 'aria-hidden': 'true' });
    const go = el('button', { class: 'btn primary music-go', type: 'button', id: 'gifGo', text: 'Start' });
    go.addEventListener('click', () => (S.running || S.starting ? stop({ restore: true }) : start()));
    const note = el('p', { class: 'note music-note', id: 'gifNote', 'aria-live': 'polite' });
    const hint = el('p', { class: 'hint music-hint' });

    const effect = el('span', { class: 'val music-effect', title: 'How the keyboard gets the colours', text: 'Drawn by this app' });
    const head = el('div', { class: 'field-head' }, [el('h3', {}, [gifIcon(), el('span', { text: NAME })]), effect]);

    panel.append(
      head,
      lib,
      file,
      dropHint,
      row('Look', 'gifFit', [fit]),
      row('Speed', 'gifSpeed', speed.wrap, speed.val),
      row('Brightness', 'gifBright', bright.wrap, bright.val),
      row('Colour boost', 'gifSat', sat.wrap, sat.val),
      row('Smoothness', 'gifSmooth', smooth.wrap, smooth.val),
      el('div', { class: 'music-live' }, [preview, go]),
      note,
      hint
    );

    // drop a GIF anywhere on the card
    const hasFiles = (e) => !!(e.dataTransfer && Array.from(e.dataTransfer.types || []).includes('Files'));
    panel.addEventListener('dragover', (e) => {
      if (!hasFiles(e)) return;
      e.preventDefault();
      panel.classList.toggle('is-drop', true);
    });
    panel.addEventListener('dragleave', () => panel.classList.toggle('is-drop', false));
    panel.addEventListener('drop', (e) => {
      panel.classList.toggle('is-drop', false);
      if (!hasFiles(e)) return;
      e.preventDefault();
      const files = Array.from(e.dataTransfer.files || []);
      if (files.length) addFiles(files);
    });

    if (group) {
      group.prepend(panel); // the first card of the right-hand column
      ui.group = group;
      ui.home = group;
    } else list.after(panel); // a page without that column keeps the controls under the pictures
    Object.assign(ui, { panel, lib, file, fit, speed, bright, sat, smooth, preview, go, note, effect, hint });
    renderLibrary();
    return true;
  }

  /** The F75 Max / F75 HE Lighting page has a column of its own that is built again every time one of them takes the window (max-ui.js). */
  function attach(group) {
    if (!ui.panel || !group || ui.group === group) return false;
    if (ui.group && ui.group.classList) ui.group.classList.toggle('is-giffx', false);
    group.prepend(ui.panel);
    ui.group = group;
    render();
    return true;
  }

  function detach() {
    if (!ui.panel || !ui.home || ui.group === ui.home) return false;
    if (ui.group && ui.group.classList) ui.group.classList.toggle('is-giffx', false);
    ui.home.prepend(ui.panel);
    ui.group = ui.home;
    render();
    return true;
  }

  // ---------------------------------------------------------------- the list of GIFs
  const lengthText = (ms) => (ms >= 10000 ? `${Math.round(ms / 1000)} s` : `${Math.round(ms / 100) / 10} s`);

  function itemInfo(it) {
    const parts = [];
    if (it.w && it.h) parts.push(`${it.w}×${it.h}`);
    if (it.n) parts.push(`${it.n} ${it.n === 1 ? 'picture' : 'pictures'}`);
    if (it.ms) parts.push(lengthText(it.ms));
    return parts.join(' · ');
  }

  function renderLibrary() {
    const box = ui.lib;
    if (!box) return;
    box.textContent = '';
    for (const it of set.lib) {
      const on = it.name === set.picked;
      const pic = el('span', { class: 'gif-thumb', 'aria-hidden': 'true' });
      if (it.thumb && pic.style) pic.style.backgroundImage = `url("${it.thumb}")`;
      const pick = el('button', { class: 'gif-pick', type: 'button', role: 'radio', 'aria-checked': on ? 'true' : 'false', title: `${it.label}${itemInfo(it) ? ` (${itemInfo(it)})` : ''}` }, [
        pic,
        el('span', { class: 'gif-name', text: it.label }),
      ]);
      pick.dataset.name = it.name;
      pick.addEventListener('click', () => pickItem(it.name));
      const del = el('button', { class: 'gif-del', type: 'button', 'aria-label': `Remove ${it.label}`, title: 'Remove from the list', text: '×' });
      del.dataset.name = it.name;
      del.addEventListener('click', () => removeItem(it.name));
      const cell = el('div', { class: `gif-item${on ? ' is-on' : ''}` }, [pick, del]);
      cell.dataset.name = it.name;
      box.append(cell);
    }
    const full = set.lib.length >= G.MAX_LIBRARY;
    const add = el('button', { class: 'gif-add', type: 'button', 'aria-label': 'Add a GIF', title: full ? `The list is full (${G.MAX_LIBRARY}). Remove one first.` : 'Add a GIF', text: '+' });
    add.disabled = S.adding || full;
    add.addEventListener('click', () => {
      if (ui.file && !add.disabled) ui.file.click();
    });
    ui.add = add;
    box.append(add);
  }

  /** A small picture of the first frame, as a data: address for the list (does not need the GIF again). '' where a canvas cannot be made. */
  function makeThumb(frame) {
    try {
      const W = 96;
      const H = 54;
      const src = document.createElement('canvas');
      src.width = frame.w;
      src.height = frame.h;
      const sc = src.getContext('2d');
      sc.putImageData(new ImageData(new Uint8ClampedArray(frame.data), frame.w, frame.h), 0, 0);
      const out = document.createElement('canvas');
      out.width = W;
      out.height = H;
      const c = out.getContext('2d');
      c.fillStyle = '#000';
      c.fillRect(0, 0, W, H);
      const k = Math.min(W / frame.w, H / frame.h);
      c.drawImage(src, (W - frame.w * k) / 2, (H - frame.h * k) / 2, frame.w * k, frame.h * k);
      const url = out.toDataURL('image/jpeg', 0.7);
      return typeof url === 'string' && /^data:image\/jpeg;base64,/.test(url) ? url : '';
    } catch (_) {
      return '';
    }
  }

  // ---------------------------------------------------------------- reading GIFs
  /** What to tell the person about a failed read ('' for a read that was only overtaken by another one or by Stop). */
  const why = (err) => {
    const m = String((err && err.message) || err || '');
    if (m === 'cancelled') return '';
    return `Could not read that GIF: ${m.slice(0, 120) || 'unknown error'}.`;
  };

  function say(text, bad = false) {
    S.message = text;
    S.bad = !!bad;
    render();
  }

  async function bytesOf(it) {
    if (S.mem.has(it.name)) return S.mem.get(it.name);
    if (hasStore()) {
      const r = await host.gifs.read(it.name);
      if (!r || !r.ok) throw new Error((r && r.error) || 'That GIF is gone.');
      return r.data instanceof Uint8Array ? r.data : new Uint8Array(r.data);
    }
    throw new Error('That GIF is gone.');
  }

  /** Reads the GIF in the list into pictures, unless they are already read. Throws Error('cancelled') when another read or Stop overtook it. */
  async function ensureLoop(it) {
    if (S.loop && S.loopName === it.name) return S.loop;
    const id = ++S.loadId;
    const bytes = await bytesOf(it);
    let lastSay = 0;
    const r = await G.decodeGif(bytes, {
      cancelled: () => id !== S.loadId,
      onProgress: (done, total) => {
        const t = Date.now();
        if (total > 40 && t - lastSay > 250 && done < total) {
          lastSay = t;
          say(`Reading the GIF… ${done} of ${total}`);
        }
      },
    });
    if (id !== S.loadId) throw new Error('cancelled');
    S.loop = r.loop;
    S.loopName = it.name;
    return r.loop;
  }

  /** Adds the GIFs of a file picker or a drop to the list, one after the other. The last one that could be read is picked. */
  async function addFiles(files) {
    if (S.adding) return false;
    S.adding = true;
    renderLibrary();
    let last = null;
    const notes = [];
    try {
      for (const file of files) {
        if (set.lib.length >= G.MAX_LIBRARY) {
          notes.push(`The list is full (${G.MAX_LIBRARY} GIFs). Remove one first.`);
          break;
        }
        const label = file && file.name ? file.name : 'a file';
        try {
          last = (await addOne(file)) || last;
        } catch (err) {
          const m = why(err);
          if (!m) break; // overtaken by Stop or another read
          notes.push(`${G.labelFor(label)}: ${m.replace(/^Could not read that GIF: /, 'could not be read: ')}`);
        }
      }
    } finally {
      S.adding = false;
    }
    if (last) {
      save();
      renderLibrary();
      const running = S.running || S.starting;
      if (running) {
        // the GIF that plays is swapped for the new one without stopping the keyboard's stream
        say(notes.join(' ') || `Playing ${last.label}.`, notes.length > 0);
        return true;
      }
      say(notes.join(' ') || `${last.label} is ready.`, notes.length > 0);
      if (chosenNow()) start();
      return true;
    }
    renderLibrary();
    say(notes.join(' ') || 'No GIF was added.', true);
    return false;
  }

  /** One file -> a list item. Reads it first (so a file that is not a GIF never gets in), then keeps a copy. */
  async function addOne(file) {
    if (!file || typeof file.arrayBuffer !== 'function') throw new Error('that is not a file');
    if (file.size > G.MAX_BYTES) throw new Error(`that file is ${Math.round(file.size / 1048576)} MB; the most is ${Math.floor(G.MAX_BYTES / 1048576)} MB`);
    const bytes = new Uint8Array(await file.arrayBuffer());
    if (!G.isGifBytes(bytes)) throw new Error('this is not a GIF file');
    const id = ++S.loadId;
    say(`Reading ${G.labelFor(file.name)}…`);
    const r = await G.decodeGif(bytes, { cancelled: () => id !== S.loadId });
    let name;
    if (hasStore()) {
      const res = await host.gifs.save(bytes);
      if (!res || !res.ok) throw new Error((res && res.error) || 'could not keep a copy');
      name = res.name;
    } else {
      name = G.newName(Date.now() + ++S.seq);
      S.mem.set(name, bytes);
    }
    const it = { name, label: G.labelFor(file.name), w: r.width, h: r.height, n: r.sourceFrames, ms: Math.round(r.loopMs), thumb: makeThumb(r.thumb) };
    set.lib.unshift(it);
    while (set.lib.length > G.MAX_LIBRARY) dropItem(set.lib.pop());
    set.picked = it.name;
    S.loop = r.loop;
    S.loopName = it.name;
    if (S.player && (S.running || S.starting)) S.player.setLoop(r.loop);
    return it;
  }

  function dropItem(it) {
    if (!it) return;
    S.mem.delete(it.name);
    if (hasStore()) Promise.resolve(host.gifs.remove(it.name)).catch(() => {});
  }

  async function pickItem(name) {
    const it = set.lib.find((x) => x.name === name);
    if (!it || S.adding) return false;
    if (set.picked === name && S.loopName === name && (S.running || S.starting)) return true;
    set.picked = name;
    save();
    renderLibrary();
    try {
      say(`Reading ${it.label}…`);
      const loop = await ensureLoop(it);
      if (set.picked !== name) return false; // another one was picked while this was read
      const playing = S.running && !!S.player;
      if (playing) S.player.setLoop(loop); // the stream goes on with the new GIF
      say(playing ? `Playing ${it.label}.` : `${it.label} is ready.`);
    } catch (err) {
      const m = why(err);
      if (m) say(m, true);
      else if (set.picked === name) render();
      return false;
    }
    if (!S.running && !S.starting && chosenNow()) start();
    return true;
  }

  async function removeItem(name) {
    const i = set.lib.findIndex((x) => x.name === name);
    if (i < 0) return false;
    const [it] = set.lib.splice(i, 1);
    const wasCurrent = set.picked === name;
    if (wasCurrent) {
      set.picked = set.lib[0] ? set.lib[0].name : null;
      S.loop = null;
      S.loopName = null;
      S.loadId++;
    }
    dropItem(it);
    save();
    renderLibrary();
    if (wasCurrent && (S.running || S.starting)) await stop({ restore: true, note: `${it.label} was removed, so ${NAME} stopped.` });
    else render();
    return true;
  }

  // ---------------------------------------------------------------- start and stop
  function listen(t) {
    const s = t.session;
    const off = [];
    const gone = `The keyboard went away, so ${NAME} stopped.`;
    if (t.kind === 'f75') {
      off.push(
        s.on('status', () => {
          if (S.running && !s.ready) stop({ restore: false, note: gone, bad: true });
          else render();
        }),
        s.on('lost', () => {
          if (S.running) stop({ restore: false, note: gone, bad: true });
        })
      );
    } else {
      off.push(
        s.on('presence', () => {
          if (S.running && !s.present) stop({ restore: false, note: gone, bad: true });
          else render();
        }),
        // The session ends its stream when the person applies something else (Apply on a page, a reset): then it is not ours any more.
        s.on('animation', () => {
          if (S.running && !s.liveKind) stop({ restore: false, note: `Another lighting was applied, so ${NAME} stopped.` });
        })
      );
    }
    S.unsub = off;
  }

  /** The first time on a real F75 Max / F75 HE: the person is told what a stream does to the keyboard and says go on. Remembered. */
  function agree(t) {
    const s = t.session;
    if (s.demo || s.liveAck || typeof window.confirm !== 'function') return true;
    const name = NAMES[t.kind];
    const text =
      t.kind === 'max'
        ? `${NAME} on the F75 Max is drawn by this app, not by the keyboard. While it runs, the app sends the keyboard a new picture of the keys many times a second over the USB-C cable, using the keyboard's own live-lighting command. Nothing is saved on the keyboard and its per-key colours are not touched. When you stop it, your lighting is put back. If the app is closed while it runs, the keyboard keeps its last picture until you apply a lighting from the app.\n\nStart it?`
        : `${NAME} on the ${name} is drawn by this app, not by the keyboard. While it runs, the app sends the keyboard new key colours many times a second and puts it in its per-key mode. When you stop it, the lighting the keyboard had is written back. If the app is closed while it runs, the keyboard keeps its last picture until you apply a lighting from the app.\n\nThis has not been tried on a real ${name} yet, and it is not known whether the keyboard keeps every update in its permanent memory. Start it?`;
    const ok = window.confirm(text);
    if (ok && s.ackSoft) s.ackSoft();
    return ok;
  }

  /** Music rhythm, Screen sync and GIF lighting all own the keyboard's live mode: whichever starts second ends the others, putting their lighting back. */
  async function stopOthers() {
    for (const o of [window.AulaMusicFx, window.AulaScreenFx]) {
      if (!o || typeof o.running !== 'function') continue;
      if ((o.running() || !!(o.state && o.state.starting)) && typeof o.stop === 'function') await o.stop({ restore: true });
    }
  }

  const settings = () => ({ mode: 'zones', bright: set.bright, sat: set.sat, smooth: set.smooth });

  /** What a frame does for a keyboard that is written key by key. The write itself is the pace: the next frame is drawn once it is done. */
  function makeSink(t) {
    const s = t.session;
    const check = (r) => {
      if (r && !r.ok && !r.skipped) throw new Error(r.error || 'The keyboard did not take the picture.');
    };
    if (t.kind === 'he') {
      return {
        fps: 30,
        // With the keyboard's live command a picture is sent whole. Without it the per-key table is written page by page, and what a
        // picture costs is the number of pages it changes: colours in steps of 8 keep a slowly changing picture from rewriting every page.
        get step() {
          return s.liveStreaming ? 0 : 8;
        },
        send: async ({ geo, rgb }) => check(await s.liveFrame(M.ledMap(geo, rgb, S.sendMap))),
      };
    }
    return {
      get fps() {
        return s.liveKind === 'board' ? 12 : 20;
      },
      get step() {
        return s.liveKind === 'board' ? 8 : 0;
      },
      send: async ({ geo, rgb, avg }) => {
        if (s.liveKind === 'board') check(await s.liveFrame({ rgb: avg.map((v) => Math.min(255, v)) }));
        else check(await s.liveFrame({ colors: M.ledMap(geo, rgb, S.sendMap) }));
      },
    };
  }

  /** The picture of the GIF that is due now, for the engine (the board's shape decides how Fill and Whole picture sit on it). */
  function grab() {
    if (!S.player) return null;
    const lay = S.layout;
    const aspect = lay && lay.HEIGHT > 0 && lay.WIDTH > 0 ? lay.WIDTH / lay.HEIGHT : 16 / 6;
    return S.player.grab({ fit: set.fit, speed: set.speed, aspect });
  }

  const chosenNow = () => (CF.picked ? CF.picked() === ID : S.picked);

  async function start() {
    if (S.running || S.starting) return false;
    const a = A();
    const t = target();
    if (!a || !t.session) return false;
    const it = current();
    if (!it) {
      say('Add a GIF first: press the + tile.', true);
      return false;
    }
    const keyed = t.kind !== 'f75';
    const s = t.session;
    const block = asText(keyed ? M.whyNotKeyed(s) : M.whyNot(s));
    if (block) {
      say(block, true);
      return false;
    }
    if (keyed && !agree(t)) {
      say('Not started.');
      return false;
    }
    S.starting = true;
    say('Starting…');
    await stopOthers();
    if (!S.starting) return false; // Stop was pressed while the others were being ended
    let loop = null;
    try {
      loop = await ensureLoop(it); // the GIF first: if it cannot be read, the keyboard has not been touched
    } catch (err) {
      S.starting = false;
      const m = why(err);
      if (m) say(m, true);
      else render();
      return false;
    }
    if (!S.starting) return false;

    if (keyed) {
      const res = await s.liveStart();
      if (!S.starting) {
        // Stop was pressed while the keyboard was being switched over: put it back
        await s.liveStop({ restore: res.ok });
        return false;
      }
      if (!res.ok) {
        S.starting = false;
        say(res.error || 'The keyboard did not take it.', true);
        return false;
      }
      S.cols.clear();
      S.board = null;
      S.paint = (k) => (S.board ? S.board.rgb : S.cols.get(k.led) || null);
    }

    S.target = t;
    S.layout = keyed ? layoutOf(t) : window.AulaLayout;
    S.player = new G.GifPlayer({ now: () => (typeof performance !== 'undefined' && performance.now ? performance.now() : Date.now()), width: SC.GRAB_W, height: SC.GRAB_H });
    S.player.setLoop(S.loop && S.loopName === set.picked ? S.loop : loop);
    S.streamer = new SC.ScreenStreamer({
      session: keyed ? undefined : s,
      layout: S.layout,
      sink: keyed ? makeSink(t) : undefined,
      grab,
      settings,
      onFrame: (colours, an, zones) => (keyed ? showKeyedFrame(t, colours, an, zones) : showFrame(colours, an, zones)),
      onFatal: () => stop({ restore: keyed, note: `The keyboard stopped taking colours, so ${NAME} stopped.`, bad: true }),
    });
    S.starting = false;
    S.running = true;
    listen(t);
    S.streamer.start();
    say(`${keyed && s.liveKind === 'board' ? 'The whole board takes the average colour of the GIF. ' : ''}Playing ${it.label}.`);
    return true;
  }

  let stopping = null;
  /** Stops the stream. `restore`: put the effect that was running before back (not when the keyboard is gone or someone changed it). */
  function stop(o = {}) {
    if (stopping) return stopping;
    if (!S.running && !S.starting) return Promise.resolve();
    stopping = (async () => {
      const st = S.streamer;
      S.running = false;
      S.starting = false;
      S.loadId++; // a GIF that is still being read for this start gives up
      S.unsub.forEach((f) => f());
      S.unsub = [];
      const t = S.target;
      if (st) await st.stop();
      S.streamer = null;
      S.target = null;
      S.player = null;
      let note = o.note;
      let bad = !!o.bad;
      if (t && t.kind !== 'f75') {
        // the lighting the keyboard had goes back (the write that was in flight has finished: stop() waited for it)
        S.paint = null;
        S.board = null;
        const r = await t.session.liveStop({ restore: o.restore !== false });
        if (r && !r.ok) {
          note = `${note ? `${note} ` : ''}The keyboard's lighting could not be put back: ${r.error}`;
          bad = true;
        }
        const a = A();
        if (a && a.max && a.max.render) a.max.render(); // the picture shows the keyboard's own lighting again
      }
      const a = A();
      if (a && a.view && a.view.setState && (!t || t.kind === 'f75') && a.session && a.session.cur) a.view.setState({ colors: a.session.cur.colors }); // back to the keyboard's own colours
      say(note || 'Stopped.', bad);
    })().finally(() => {
      stopping = null;
    });
    return stopping;
  }

  // ---------------------------------------------------------------- what is shown
  let lastDraw = 0;

  /** Whether anybody can see the page: false while the window is minimised or in the tray (see seen() in music-fx.js). */
  function seen() {
    const a = A();
    return !(a && typeof a.shown === 'function' && !a.shown());
  }

  /** Every painted frame on an F75 / F75 Pro / F87: the keyboard picture on the page takes the colours. */
  function showFrame(block, an, zones) {
    if (!seen()) return;
    const a = A();
    if (a && a.view && a.view.setState) a.view.setState({ colors: block });
    drawPreview(an.out, zones);
  }

  /** F75 Max / F75 HE: the picture takes what the keyboard was just given (the picture is drawn from `paint`, see max-ui.js). */
  function showKeyedFrame(t, rgb, an, zones) {
    if (!seen()) return;
    if (t.kind === 'max' && t.session.liveKind === 'board') S.board = { rgb: an.avg.slice() };
    else {
      S.board = null;
      M.ledMap(zones, rgb, S.cols);
    }
    const a = A();
    if (a && a.view && a.view.setState) a.view.setState({ paint: S.paint, dim: false });
    drawPreview(rgb, zones);
  }

  /** The small picture in the card: every key as a rectangle in the colour it was just given. */
  function drawPreview(rgb, zones) {
    const now = performance.now();
    if (now - lastDraw < 66 || !ui.preview || !ui.panel || ui.panel.hidden) return;
    lastDraw = now;
    const c = ui.preview.getContext('2d');
    if (!c) return;
    const w = ui.preview.width;
    const h = ui.preview.height;
    c.clearRect(0, 0, w, h);
    const gap = 1.5;
    zones.keys.forEach((z, i) => {
      c.fillStyle = `rgb(${rgb[i * 3] | 0} ${rgb[i * 3 + 1] | 0} ${rgb[i * 3 + 2] | 0})`;
      c.fillRect(z.x0 * w + gap, z.y0 * h + gap, Math.max(1, (z.x1 - z.x0) * w - gap * 2), Math.max(1, (z.y1 - z.y0) * h - gap * 2));
    });
  }

  function hintFor(t) {
    if (t.kind === 'max') return 'The board plays your GIF. Needs the USB-C cable: nothing is saved on the keyboard, and your lighting is put back when you stop.';
    if (t.kind === 'he') return 'The keys play your GIF. USB-C cable or 2.4G dongle. Drawn by this app: the keyboard keeps its last picture if the app closes.';
    return 'The keys play your GIF like a tiny screen. USB-C cable (every key) or 2.4G dongle (eight slices).';
  }

  function render() {
    if (!ui.panel) return;
    hook();
    hookKeyed();
    const t = target();
    const s = t.session;
    const busy = S.running || S.starting;
    const custom = !CF.source || CF.source() === 'custom';
    const chosen = CF.picked ? CF.picked() === ID : S.picked;
    const show = busy || (chosen && custom); // while it runs the controls stay, so Stop is always in reach
    ui.panel.hidden = !show;
    if (ui.group) ui.group.classList.toggle('is-giffx', show && custom); // the stock cards give way (css)
    ui.panel.classList.toggle('is-running', S.running);
    ui.go.textContent = S.starting ? 'Starting…' : S.running ? 'Stop' : 'Start';
    ui.go.disabled = S.starting || (!busy && !current());
    if (ui.add) ui.add.disabled = S.adding || set.lib.length >= G.MAX_LIBRARY;
    const block = busy ? '' : asText(t.kind === 'f75' ? M.whyNot(s) : M.whyNotKeyed(s));
    if (ui.hint) ui.hint.textContent = hintFor(t);
    const idle = current() ? 'Ready. Press Start to play the GIF on the keys.' : 'No GIF yet. Press the + tile and choose an animated GIF.';
    ui.note.textContent = S.message && (busy || !block || S.bad) ? S.message : block || idle;
    ui.note.dataset.bad = S.bad || (!busy && !!block) ? 'true' : 'false';
    if (!busy && ui.preview) {
      const c = ui.preview.getContext('2d');
      if (c) c.clearRect(0, 0, ui.preview.width, ui.preview.height);
    }
  }

  // ---------------------------------------------------------------- the picture on the tile, and the registration
  function draw(canvas) {
    const c = canvas.getContext('2d');
    const w = canvas.width;
    const h = canvas.height;
    c.clearRect(0, 0, w, h);
    // a little film frame with a play mark, and the colours of it on a row of keys under it
    const mx = 36;
    const mw = w - mx * 2;
    const mh = h - 30;
    const g = c.createLinearGradient(mx, 0, mx + mw, 0);
    [M.hue(0.02), M.hue(0.14), M.hue(0.4), M.hue(0.58), M.hue(0.82)].forEach((rgb, i, all) => g.addColorStop(i / (all.length - 1), `rgb(${rgb[0] | 0} ${rgb[1] | 0} ${rgb[2] | 0})`));
    c.fillStyle = g;
    c.fillRect(mx, 6, mw, mh);
    c.fillStyle = 'rgba(0, 0, 0, 0.45)';
    const cx = mx + mw / 2;
    const cy = 6 + mh / 2;
    c.beginPath();
    c.moveTo(cx - 7, cy - 9);
    c.lineTo(cx - 7, cy + 9);
    c.lineTo(cx + 10, cy);
    c.closePath();
    c.fill();
    const n = 14;
    const gap = 3;
    const kw = (mw - gap * (n - 1)) / n;
    for (let i = 0; i < n; i++) {
      const rgb = M.hue(0.02 + (i / (n - 1)) * 0.8);
      c.fillStyle = `rgb(${rgb[0] | 0} ${rgb[1] | 0} ${rgb[2] | 0})`;
      c.fillRect(mx + i * (kw + gap), h - 18, kw, 12);
    }
  }

  // The page's session exists once app.js has run. It is looked for again whenever the panel redraws, so a late start is fine too.
  let hooked = false;
  function hook() {
    if (hooked) return;
    const s = session();
    if (!s || !s.on) return;
    hooked = true;
    s.on('status', render);
    s.on('change', render);
  }

  let hookedKeyed = false;
  function hookKeyed() {
    if (hookedKeyed) return;
    const a = A();
    const list = a && a.max && a.max.sessions;
    if (!list || !list.length) return;
    hookedKeyed = true;
    for (const s of list) if (s && s.on) s.on('presence', render);
  }

  build.ok = build();
  if (build.ok) {
    hook();
    render();
    if (CF.onSource) CF.onSource(render); // Stock / Custom: the card shows with Custom and goes with Stock
    if (CF.onPick) CF.onPick(render); // another custom effect was picked: this card goes
    window.addEventListener('beforeunload', () => {
      if (S.running) {
        // the window is closing: let go of the timer. The keyboard goes back to its own effect by itself.
        if (S.streamer) S.streamer.running = false;
      }
    });
    // GIF files that are not in the list any more (one that could not be deleted at the time) are cleaned up, once per start.
    if (loaded.fromHost && hasStore() && typeof host.gifs.tidy === 'function') {
      setTimeout(() => {
        try {
          Promise.resolve(host.gifs.tidy(set.lib.map((x) => x.name))).catch(() => {});
        } catch (_) {
          /* nothing to tidy */
        }
      }, 5000);
    }
  }

  CF.add({
    id: ID,
    name: NAME,
    tag: 'Plays your GIF',
    info: 'Plays any animated GIF on the keys, like a tiny screen made of key lights. Works on every model on the USB-C cable; the F75, F75 Pro, F87 and F75 HE also work on the 2.4G dongle.',
    draw,
    select() {
      S.picked = true;
      render();
      if (current()) start();
    },
  });

  // The F75 Max / F75 HE Lighting page may have been built before this script ran: its column is looked for once, so the card is not left behind.
  if (build.ok) {
    const early = document.querySelector ? document.querySelector('#mxLighting .group') : null;
    if (early) attach(early);
  }

  window.AulaGifFx = {
    start,
    stop,
    running: () => S.running,
    settings: () => ({ ...set, lib: set.lib.slice() }),
    state: S,
    attach,
    detach,
    add: addFiles,
    pick: pickItem,
    remove: removeItem,
    library: () => set.lib.slice(),
    /** While a stream runs on an F75 Max / F75 HE: what each key of its picture shows (max-ui.js draws the picture from this), else null. */
    paint: () => (S.running && S.paint && S.target && S.target.kind !== 'f75' ? S.paint : null),
  };
})();
