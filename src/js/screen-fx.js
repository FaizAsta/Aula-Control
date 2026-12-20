/*
 * Screen sync: a Custom lighting effect (Lighting tab, Stock / Custom switch) that makes the keys show the colours of the screen,
 * the way the RGB of a PC's fans follows the monitor. The effect picture is on the left with the other pictures; its controls
 * (mode, brightness, colour boost, smoothness, Start / Stop) are a card in the right-hand column.
 *
 *   screen  ->  one small picture per frame  ->  AulaScreen.ScreenStreamer  ->  one colour per key, straight to the keyboard
 *
 * Two looks:
 *   Zones         every key follows the part of the screen it sits above (the left of the board shows the left of the screen).
 *   Whole screen  the whole board takes the average colour of the screen.
 *
 * It sends to the keyboard exactly like Music rhythm (music-fx.js), and only one of the two can run at a time:
 *   F75, F75 Pro, F87   the keyboard's live command (USB-C cable: one colour per key; 2.4G dongle: eight vertical slices).
 *   F75 HE              the keyboard has no live command, so the per-key table is written, only the pages that changed (he.js liveStart).
 *   F75 Max             USB-C: the keyboard's own realtime frame (max.js liveStart).
 * The F75 HE and F75 Max are drawn by this app, so the first time on a real keyboard the person is told and says go on.
 *
 * Where the picture comes from: main.js answers the page's getDisplayMedia() with the main screen (video only, no sound). The page
 * keeps the capture in a hidden <video>, shrinks it to a small canvas and reads that. Nothing is recorded, saved or sent anywhere.
 * Protected video (some streaming apps) is drawn black by Windows, so the keys go dark while it plays.
 */
(() => {
  'use strict';

  const SC = window.AulaScreen;
  const M = window.AulaMusic;
  const CF = window.AulaCustomFx;
  const P = window.AulaProtocol;
  if (!SC || !M || !CF || !P || window.AULA_PREVIEW) return; // the small live pictures on the UI cards never capture the screen

  const host = window.aulaHost;
  const A = () => window.aulaApp || null;
  const KEY = 'aula.screen';
  const ID = 'screen-sync';
  const MODES = [
    { id: 'zones', label: 'Zones (each key follows the screen above it)' },
    { id: 'average', label: 'Whole screen (one average colour)' },
  ];
  const DEFAULTS = { mode: 'zones', bright: 100, sat: 1.3, smooth: 3 };

  // ---------------------------------------------------------------- saved choices
  function clean(raw) {
    const r = raw && typeof raw === 'object' ? raw : {};
    const num = (v, lo, hi, d) => (Number.isFinite(Number(v)) && v !== null && v !== '' ? Math.min(hi, Math.max(lo, Number(v))) : d);
    return {
      mode: MODES.some((m) => m.id === r.mode) ? r.mode : DEFAULTS.mode,
      bright: num(r.bright, 10, 100, DEFAULTS.bright),
      sat: num(r.sat, 0.5, 2.5, DEFAULTS.sat),
      smooth: num(r.smooth, 0, 10, DEFAULTS.smooth),
    };
  }

  function load() {
    let raw = null;
    try {
      if (host && host.loadMemory) raw = (host.loadMemory() || {})[KEY] ?? null;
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
    return clean(raw);
  }

  function save() {
    try {
      if (host && host.setMemory) host.setMemory(KEY, set);
    } catch (_) {
      /* not remembered: the choice still applies for this run */
    }
    try {
      localStorage.setItem(KEY, JSON.stringify(set));
    } catch (_) {
      /* no localStorage */
    }
  }

  const set = load();

  // ---------------------------------------------------------------- state
  const S = {
    picked: false, // the tile was chosen, so the panel shows
    starting: false,
    running: false,
    streamer: null,
    screen: null, // { stream, video, canvas, ctx }
    unsub: [],
    target: null, // the keyboard the stream is for ({ kind, session, api }), while it runs
    cols: new Map(), // F75 Max / F75 HE: what each key shows in the picture, light number -> [r, g, b]
    sendMap: new Map(), // the same frame in the form the keyboard's table takes
    board: null, // F75 Max over 2.4G: the one colour of the whole board
    paint: null, // the function the Max / HE keyboard picture asks for every key while the stream runs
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

  /** The keyboard on screen (the same choice Music rhythm makes): the F75 family, or the F75 Max / F75 HE session that is showing. */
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
    return (layouts[t.kind] = { id: `${t.kind}-screen`, KEYS: keys, WIDTH: grid.w, HEIGHT: grid.h });
  }

  // ---------------------------------------------------------------- the panel
  const ui = { panel: null, group: null, home: null, effect: null, hint: null };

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

  /** The little monitor icon in the card title, drawn like the other field icons (skipped where svg cannot be made). */
  function screenIcon() {
    if (!document.createElementNS) return null;
    const NS = 'http://www.w3.org/2000/svg';
    const svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('class', 'fh-ico');
    svg.setAttribute('viewBox', '0 0 24 24');
    svg.setAttribute('aria-hidden', 'true');
    const rect = document.createElementNS(NS, 'rect');
    rect.setAttribute('x', '3');
    rect.setAttribute('y', '4');
    rect.setAttribute('width', '18');
    rect.setAttribute('height', '12');
    rect.setAttribute('rx', '2');
    const stand = document.createElementNS(NS, 'path');
    stand.setAttribute('d', 'M9 20h6M12 16v4');
    svg.append(rect, stand);
    return svg;
  }

  function build() {
    const grid = document.getElementById('effects');
    const list = grid && grid.nextElementSibling && grid.nextElementSibling.classList.contains('fx-custom-list') ? grid.nextElementSibling : null;
    const card = document.getElementById('cardBright'); // the first card of the right-hand column
    const group = card && card.parentNode && card.parentNode.classList && card.parentNode.classList.contains('group') ? card.parentNode : null;
    if (!list && !group) return false;

    const panel = el('div', { class: 'field music-panel screen-panel', id: 'screenPanel' });
    panel.hidden = true;

    const mode = el('select', { class: 'select', id: 'screenMode', 'aria-label': 'Look' });
    for (const m of MODES) mode.append(el('option', { value: m.id, text: m.label }));
    mode.value = set.mode;
    mode.addEventListener('change', () => {
      set.mode = MODES.some((m) => m.id === mode.value) ? mode.value : DEFAULTS.mode;
      save();
    });

    const bright = range('screenBright', 'Brightness', 10, 100, set.bright, 1, (v) => `${v}%`, (v) => {
      set.bright = v;
      save();
    });
    const sat = range('screenSat', 'Colour boost', 0.5, 2.5, set.sat, 0.1, (v) => `${Math.round(v * 100)}%`, (v) => {
      set.sat = v;
      save();
    });
    const smooth = range('screenSmooth', 'Smoothness', 0, 10, set.smooth, 1, (v) => String(v), (v) => {
      set.smooth = v;
      save();
    });

    const preview = el('canvas', { class: 'music-meter screen-preview', width: '320', height: '120', 'aria-hidden': 'true' });
    const go = el('button', { class: 'btn primary music-go', type: 'button', id: 'screenGo', text: 'Start' });
    go.addEventListener('click', () => (S.running || S.starting ? stop({ restore: true }) : start()));
    const note = el('p', { class: 'note music-note', id: 'screenNote', 'aria-live': 'polite' });
    const hint = el('p', { class: 'hint music-hint' });

    const effect = el('span', { class: 'val music-effect', title: 'How the keyboard gets the colours', text: 'Drawn by this app' });
    const head = el('div', { class: 'field-head' }, [el('h3', {}, [screenIcon(), el('span', { text: 'Screen sync' })]), effect]);

    panel.append(
      head,
      row('Look', 'screenMode', [mode]),
      row('Brightness', 'screenBright', bright.wrap, bright.val),
      row('Colour boost', 'screenSat', sat.wrap, sat.val),
      row('Smoothness', 'screenSmooth', smooth.wrap, smooth.val),
      el('div', { class: 'music-live' }, [preview, go]),
      note,
      hint
    );

    if (group) {
      group.prepend(panel); // the first card of the right-hand column
      ui.group = group;
      ui.home = group;
    } else list.after(panel); // a page without that column keeps the controls under the pictures
    Object.assign(ui, { panel, mode, preview, go, note, effect, hint });
    return true;
  }

  /** The F75 Max / F75 HE Lighting page has a column of its own that is built again every time one of them takes the window (max-ui.js). */
  function attach(group) {
    if (!ui.panel || !group || ui.group === group) return false;
    if (ui.group && ui.group.classList) ui.group.classList.toggle('is-screenfx', false);
    group.prepend(ui.panel);
    ui.group = group;
    render();
    return true;
  }

  function detach() {
    if (!ui.panel || !ui.home || ui.group === ui.home) return false;
    if (ui.group && ui.group.classList) ui.group.classList.toggle('is-screenfx', false);
    ui.home.prepend(ui.panel);
    ui.group = ui.home;
    render();
    return true;
  }

  // ---------------------------------------------------------------- the screen
  const WHY = {
    NotAllowedError: 'The system did not allow the app to see the screen. Check the screen recording privacy settings.',
    SecurityError: 'The system did not allow the app to see the screen. Check the screen recording privacy settings.',
    NotFoundError: 'No screen was found to follow.',
    NotReadableError: 'The screen could not be read. Another program may be holding it.',
    AbortError: 'Looking at the screen was cancelled.',
  };
  const why = (err) => WHY[err && err.name] || `Could not look at the screen: ${(err && err.message) || 'unknown error'}`;

  async function openScreen() {
    if (!navigator.mediaDevices || typeof navigator.mediaDevices.getDisplayMedia !== 'function') throw new Error('This window cannot capture the screen.');
    const stream = await navigator.mediaDevices.getDisplayMedia({ video: { frameRate: { ideal: 30, max: 30 } }, audio: false });
    for (const t of stream.getAudioTracks()) {
      t.stop(); // only the picture is wanted, never the sound
      stream.removeTrack(t);
    }
    if (!stream.getVideoTracks().length) {
      stream.getTracks().forEach((t) => t.stop());
      throw new Error('No picture of the screen came with it.');
    }
    const video = el('video', { class: 'screen-capture', muted: '', playsinline: '', 'aria-hidden': 'true', tabindex: '-1' });
    video.muted = true;
    video.srcObject = stream;
    (document.body || document.documentElement).append(video); // kept in the page (hidden by css) so the browser keeps decoding it
    try {
      await video.play();
    } catch (err) {
      stream.getTracks().forEach((t) => t.stop());
      video.remove();
      throw err;
    }
    const canvas = el('canvas', { width: String(SC.GRAB_W), height: String(SC.GRAB_H) });
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    if (ctx) ctx.imageSmoothingQuality = 'high'; // a big picture shrunk to a few pixels: take the average, not every 20th pixel
    const scr = { stream, video, canvas, ctx };
    for (const t of stream.getVideoTracks()) {
      t.addEventListener('ended', () => {
        if (S.screen === scr && S.running) stop({ restore: true, note: 'The screen capture ended, so Screen sync stopped.', bad: true });
      });
    }
    return scr;
  }

  function closeScreen(s) {
    if (!s) return;
    try {
      s.stream.getTracks().forEach((t) => t.stop());
    } catch (_) {
      /* already stopped */
    }
    try {
      s.video.srcObject = null;
      s.video.remove();
    } catch (_) {
      /* already gone */
    }
  }

  /** A small RGBA picture of the screen as it is now, or null while the capture has not delivered a picture yet. */
  function grab() {
    const s = S.screen;
    if (!s || !s.ctx || !s.video || s.video.readyState < 2 || !s.video.videoWidth) return null;
    const w = s.canvas.width;
    const h = s.canvas.height;
    s.ctx.drawImage(s.video, 0, 0, w, h);
    const img = s.ctx.getImageData(0, 0, w, h);
    return { data: img.data, width: w, height: h };
  }

  // ---------------------------------------------------------------- start and stop
  function say(text, bad = false) {
    S.message = text;
    S.bad = !!bad;
    render();
  }

  function listen(t) {
    const s = t.session;
    const off = [];
    const gone = 'The keyboard went away, so Screen sync stopped.';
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
          if (S.running && !s.liveKind) stop({ restore: false, note: 'Another lighting was applied, so Screen sync stopped.' });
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
        ? `Screen sync on the F75 Max is drawn by this app, not by the keyboard. While it runs, the app sends the keyboard a new picture of the keys many times a second over the USB-C cable, using the keyboard's own live-lighting command. Nothing is saved on the keyboard and its per-key colours are not touched. When you stop it, your lighting is put back. If the app is closed while it runs, the keyboard keeps its last picture until you apply a lighting from the app.\n\nStart it?`
        : `Screen sync on the ${name} is drawn by this app, not by the keyboard. While it runs, the app sends the keyboard new key colours many times a second and puts it in its per-key mode. When you stop it, the lighting the keyboard had is written back. If the app is closed while it runs, the keyboard keeps its last picture until you apply a lighting from the app.\n\nThis has not been tried on a real ${name} yet, and it is not known whether the keyboard keeps every update in its permanent memory. Start it?`;
    const ok = window.confirm(text);
    if (ok && s.ackSoft) s.ackSoft();
    return ok;
  }

  /** Music rhythm, Screen sync and GIF lighting (gif-fx.js) all own the keyboard's live mode: whichever starts second ends the others, putting their lighting back. */
  async function stopMusic() {
    for (const m of [window.AulaMusicFx, window.AulaGifFx]) {
      if (!m || typeof m.running !== 'function') continue;
      const busy = m.running() || !!(m.state && m.state.starting);
      if (busy && typeof m.stop === 'function') await m.stop({ restore: true });
    }
  }

  const settings = () => ({ mode: set.mode, bright: set.bright, sat: set.sat, smooth: set.smooth });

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
        // picture costs is the number of pages it changes: colours in steps of 8 keep a slowly changing screen from rewriting every page.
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

  async function start() {
    if (S.running || S.starting) return false;
    const a = A();
    const t = target();
    if (!a || !t.session) return false;
    const keyed = t.kind !== 'f75';
    const s = t.session;
    const block = keyed ? M.whyNotKeyed(s) : M.whyNot(s);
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
    await stopMusic();
    if (!S.starting) return false; // Stop was pressed while Music rhythm was being ended
    let scr = null;
    try {
      scr = await openScreen(); // the screen first: if it fails, the keyboard has not been touched
    } catch (err) {
      S.starting = false;
      say(why(err), true);
      return false;
    }
    S.screen = scr;

    if (keyed) {
      const res = await s.liveStart();
      if (!S.starting) {
        // Stop was pressed while the keyboard was being switched over: put it back
        await s.liveStop({ restore: res.ok });
        closeScreen(S.screen);
        S.screen = null;
        return false;
      }
      if (!res.ok) {
        S.starting = false;
        closeScreen(S.screen);
        S.screen = null;
        say(res.error || 'The keyboard did not take it.', true);
        return false;
      }
      S.cols.clear();
      S.board = null;
      S.paint = (k) => (S.board ? S.board.rgb : S.cols.get(k.led) || null);
    }
    if (!S.starting) {
      // Stop was pressed while the screen was being opened (F75 family: the keyboard has not been touched)
      closeScreen(S.screen);
      S.screen = null;
      return false;
    }

    S.target = t;
    S.streamer = new SC.ScreenStreamer({
      session: keyed ? undefined : s,
      layout: keyed ? layoutOf(t) : window.AulaLayout,
      sink: keyed ? makeSink(t) : undefined,
      grab,
      settings,
      onFrame: (colours, an, zones) => (keyed ? showKeyedFrame(t, colours, an, zones) : showFrame(colours, an, zones)),
      onFatal: () => stop({ restore: keyed, note: 'The keyboard stopped taking colours, so Screen sync stopped.', bad: true }),
    });
    S.starting = false;
    S.running = true;
    listen(t);
    S.streamer.start();
    say(`${keyed && s.liveKind === 'board' ? 'The whole board takes the colour of the screen. ' : ''}Following the screen.`);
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
      S.unsub.forEach((f) => f());
      S.unsub = [];
      const t = S.target;
      if (st) await st.stop();
      closeScreen(S.screen);
      S.screen = null;
      S.streamer = null;
      S.target = null;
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
    if (t.kind === 'max') return 'The board shows the colours of the main screen. Needs the USB-C cable: nothing is saved on the keyboard, and your lighting is put back when you stop.';
    if (t.kind === 'he') return 'The keys show the colours of the main screen. USB-C cable or 2.4G dongle. Drawn by this app: the keyboard keeps its last picture if the app closes.';
    return 'The keys show the colours of the main screen. USB-C cable (every key) or 2.4G dongle (eight slices). Protected video plays black.';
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
    if (ui.group) ui.group.classList.toggle('is-screenfx', show && custom); // the stock cards give way (css)
    ui.panel.classList.toggle('is-running', S.running);
    ui.go.textContent = S.starting ? 'Starting…' : S.running ? 'Stop' : 'Start';
    ui.go.disabled = S.starting;
    const block = busy ? '' : t.kind === 'f75' ? M.whyNot(s) : M.whyNotKeyed(s);
    if (ui.hint) ui.hint.textContent = hintFor(t);
    ui.note.textContent = S.message && (busy || !block) ? S.message : block || 'Ready. Press Start, then use the screen as you normally do.';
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
    // a monitor showing a sunset, and the colours spilling onto a row of keys under it
    const mx = 36;
    const mw = w - mx * 2;
    const mh = h - 30;
    const g = c.createLinearGradient(mx, 0, mx + mw, 0);
    [M.hue(0.62), M.hue(0.8), M.hue(0.93), M.hue(0.05), M.hue(0.12)].forEach((rgb, i, all) => g.addColorStop(i / (all.length - 1), `rgb(${rgb[0] | 0} ${rgb[1] | 0} ${rgb[2] | 0})`));
    c.fillStyle = g;
    c.fillRect(mx, 6, mw, mh);
    const n = 14;
    const gap = 3;
    const kw = (mw - gap * (n - 1)) / n;
    for (let i = 0; i < n; i++) {
      const rgb = M.hue(0.62 + (i / (n - 1)) * (1.12 - 0.62));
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
        // the window is closing: let go of the screen and the timer. The keyboard goes back to its own effect by itself.
        if (S.streamer) S.streamer.running = false;
        closeScreen(S.screen);
      }
    });
  }

  CF.add({
    id: ID,
    name: 'Screen sync',
    tag: 'Follows the screen',
    info: 'Makes the keys show the colours of your screen, like the RGB of PC fans that follows the monitor. Works on every model on the USB-C cable; the F75, F75 Pro, F87 and F75 HE also work on the 2.4G dongle.',
    draw,
    select() {
      S.picked = true;
      render();
      start();
    },
  });

  // The F75 Max / F75 HE page may have been built before this script ran: its column is looked for once, so the card is not left behind.
  if (build.ok) {
    const early = document.querySelector ? document.querySelector('#mxLighting .group') : null;
    if (early) attach(early);
  }

  window.AulaScreenFx = {
    start,
    stop,
    running: () => S.running,
    settings: () => ({ ...set }),
    state: S,
    attach,
    detach,
    /** While a stream runs on an F75 Max / F75 HE: what each key of its picture shows (max-ui.js draws the picture from this), else null. */
    paint: () => (S.running && S.paint && S.target && S.target.kind !== 'f75' ? S.paint : null),
  };
})();
