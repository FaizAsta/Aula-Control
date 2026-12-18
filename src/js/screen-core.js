/*
 * Screen sync: the part that needs no page and no screen capture, so it can be tested on its own.
 *
 *   makeZones       the part of the screen each key follows (the key's own rectangle, in 0..1 of the board).
 *   ScreenAnalyzer  one picture of the screen (RGBA, small) -> one colour per key: average of its zone, a little more colour,
 *                   gamma and brightness, then smoothed over time so the keys do not flicker.
 *   ScreenStreamer  every frame: asks for a picture of the screen, works out the colours and sends them to the keyboard.
 *
 * It is the sibling of Music rhythm (music-core.js) and sends to the keyboard the same ways:
 *   F75, F75 Pro, F87   USB-C cable: the keyboard's live command, one colour for every key (nothing is stored on it).
 *                       2.4G dongle: its live frame holds up to eight colour groups, so the board is eight vertical slices.
 *   F75 Max, F75 HE     a `sink` (see Streamer in music-core.js): one R G B per key, the page's keyboard module writes it.
 *
 * The frames are written straight to the transport, not through Session.apply(). The page switches the keyboard over once before the
 * first frame and puts the old lighting back after the last one (screen-fx.js).
 */
(function (root, factory) {
  const api = factory(
    root.AulaProtocol || (typeof require === 'function' ? require('./protocol.js') : null),
    root.AulaMusic || (typeof require === 'function' ? require('./music-core.js') : null)
  );
  if (typeof module === 'object' && module.exports) module.exports = api;
  else root.AulaScreen = api;
})(typeof self !== 'undefined' ? self : globalThis, function (P, M) {
  'use strict';

  const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v);
  const clamp01 = (v) => clamp(v, 0, 1);

  /** The size of the small picture of the screen the page takes every frame (16:9, a key covers several pixels of it). */
  const GRAB_W = 96;
  const GRAB_H = 54;
  /** LEDs look much brighter than a screen at low levels, so dark parts of the picture are pulled down by this curve. */
  const GAMMA = 1.6;
  /** How long a colour takes to follow the screen at Smoothness 1 (ms). 0 follows at once. */
  const MS_PER_SMOOTH_STEP = 60;

  // ------------------------------------------------------------------ what each key looks at

  /**
   * @param keys [{ led, x, y, w, h }] in key units (layout.js)
   * @returns { keys: [{ led, x0, y0, x1, y1, cx, cy }], rows, cols } with every coordinate as a share of the board (0..1)
   */
  function makeZones(keys, width, height) {
    const W = Math.max(1, width);
    const H = Math.max(1, height);
    const out = [];
    for (const k of keys || []) {
      if (!k || !Number.isFinite(k.led) || k.led < 0) continue;
      const w = k.w > 0 ? k.w : 1;
      const h = k.h > 0 ? k.h : 1;
      out.push({
        led: k.led,
        x0: clamp01(k.x / W),
        x1: clamp01((k.x + w) / W),
        y0: clamp01(k.y / H),
        y1: clamp01((k.y + h) / H),
        cx: clamp01((k.x + w / 2) / W),
        cy: clamp01((k.y + h / 2) / H),
      });
    }
    return { keys: out, rows: H, cols: W };
  }

  /** The average colour of every zone of an RGBA picture, into `out` (R G B per zone, 0..255, not rounded). */
  function sampleZones(data, w, h, zones, out) {
    const n = zones.keys.length;
    for (let i = 0; i < n; i++) {
      const z = zones.keys[i];
      let x0 = Math.floor(z.x0 * w);
      let x1 = Math.ceil(z.x1 * w);
      let y0 = Math.floor(z.y0 * h);
      let y1 = Math.ceil(z.y1 * h);
      x1 = Math.min(w, Math.max(x1, x0 + 1));
      y1 = Math.min(h, Math.max(y1, y0 + 1));
      x0 = Math.min(x0, x1 - 1);
      y0 = Math.min(y0, y1 - 1);
      let r = 0;
      let g = 0;
      let b = 0;
      for (let y = y0; y < y1; y++) {
        let p = (y * w + x0) * 4;
        for (let x = x0; x < x1; x++, p += 4) {
          r += data[p];
          g += data[p + 1];
          b += data[p + 2];
        }
      }
      const c = (x1 - x0) * (y1 - y0);
      out[i * 3] = r / c;
      out[i * 3 + 1] = g / c;
      out[i * 3 + 2] = b / c;
    }
    return out;
  }

  /** The average colour of the whole picture, into `out` ([r, g, b]). */
  function averageColor(data, w, h, out) {
    let r = 0;
    let g = 0;
    let b = 0;
    const px = w * h;
    for (let p = 0, e = px * 4; p < e; p += 4) {
      r += data[p];
      g += data[p + 1];
      b += data[p + 2];
    }
    const d = Math.max(1, px);
    out[0] = r / d;
    out[1] = g / d;
    out[2] = b / d;
    return out;
  }

  // ------------------------------------------------------------------ colour

  const luts = new Map();
  /** Brightness (10..100 %) and the gamma curve as a table from a screen level (0..255) to an LED level. */
  function lutFor(bright) {
    const b = clamp01((Number.isFinite(bright) ? bright : 100) / 100);
    let t = luts.get(b);
    if (!t) {
      t = new Uint8Array(256);
      for (let i = 0; i < 256; i++) t[i] = Math.round(255 * Math.pow(i / 255, GAMMA) * b);
      if (luts.size > 32) luts.clear();
      luts.set(b, t);
    }
    return t;
  }

  /**
   * A screen colour as the colour the key shows: more colour (`sat`, 1 = as it is), then the brightness and gamma table, and rounded to a
   * multiple of `step` (0 = no rounding: a frame that changes in small steps writes fewer table pages on a keyboard written page by page).
   */
  function shade(r, g, b, opts, out, at, step) {
    const sat = Number.isFinite(opts.sat) ? clamp(opts.sat, 0, 3) : 1;
    const lum = 0.299 * r + 0.587 * g + 0.114 * b;
    const t = lutFor(opts.bright);
    const ch = [r, g, b];
    for (let j = 0; j < 3; j++) {
      const v = t[clamp(Math.round(lum + (ch[j] - lum) * sat), 0, 255)];
      out[at + j] = step > 1 ? Math.min(255, Math.round(v / step) * step) : v;
    }
  }

  // ------------------------------------------------------------------ analysis

  class ScreenAnalyzer {
    constructor(zones) {
      this.setZones(zones);
    }

    setZones(zones) {
      this.zones = zones;
      const n = zones.keys.length;
      this.seen = new Float32Array(n * 3); // this picture, per zone
      this.cur = new Float32Array(n * 3); // smoothed, per zone
      this.out = new Uint8Array(n * 3); // what the keys show
      this.seenAvg = [0, 0, 0];
      this.curAvg = [0, 0, 0];
      this.avg = [0, 0, 0]; // the whole screen's colour as the keys show it (the F75 Max's one-colour board uses this)
      this.primed = false;
      this.t = 0;
    }

    reset() {
      this.primed = false;
      this.t = 0;
    }

    /**
     * @param data RGBA picture of the screen, w x h
     * @param dt   ms since the previous picture
     * @param opts { mode: 'zones' | 'average', bright, sat, smooth }
     * @param step round every channel to a multiple of this (0 = off)
     */
    process(data, w, h, dt, opts = {}, step = 0) {
      dt = clamp(dt || 0, 1, 250);
      this.t += dt;
      const n = this.zones.keys.length;
      sampleZones(data, w, h, this.zones, this.seen);
      averageColor(data, w, h, this.seenAvg);

      const smooth = clamp(Number.isFinite(opts.smooth) ? opts.smooth : 3, 0, 10);
      const k = !this.primed || smooth === 0 ? 1 : 1 - Math.exp(-dt / (smooth * MS_PER_SMOOTH_STEP));
      for (let i = 0; i < n * 3; i++) this.cur[i] += (this.seen[i] - this.cur[i]) * k;
      for (let j = 0; j < 3; j++) this.curAvg[j] += (this.seenAvg[j] - this.curAvg[j]) * k;

      const whole = opts.mode === 'average';
      for (let i = 0; i < n; i++) {
        if (whole) shade(this.curAvg[0], this.curAvg[1], this.curAvg[2], opts, this.out, i * 3, step);
        else shade(this.cur[i * 3], this.cur[i * 3 + 1], this.cur[i * 3 + 2], opts, this.out, i * 3, step);
      }
      const a = [0, 0, 0];
      shade(this.curAvg[0], this.curAvg[1], this.curAvg[2], opts, a, 0, 4); // steps of 4: a tiny change is not worth a report on a slow link
      this.avg = a;
      this.primed = true;
      return this;
    }
  }

  // ------------------------------------------------------------------ frames for the F75 family

  /** The F75's planar block (all red, all green, all blue) with one colour per key. */
  function paintPlanar(block, zones, rgb) {
    for (let i = 0; i < zones.keys.length; i++) P.setKeyColor(block, zones.keys[i].led, [rgb[i * 3], rgb[i * 3 + 1], rgb[i * 3 + 2]]);
    return block;
  }

  /**
   * The 2.4G dongle's frame: groups of [R G B count key...], keys left out are dark. It takes eight groups, so the board is cut into eight
   * vertical slices and every slice shows the average colour of its keys.
   */
  function dongleFrame(zones, rgb, bands = 8) {
    const groups = Array.from({ length: bands }, () => ({ r: 0, g: 0, b: 0, leds: [] }));
    zones.keys.forEach((z, i) => {
      const g = groups[Math.min(bands - 1, Math.floor(z.cx * bands))];
      g.r += rgb[i * 3];
      g.g += rgb[i * 3 + 1];
      g.b += rgb[i * 3 + 2];
      g.leds.push(z.led);
    });
    const out = [];
    for (const g of groups) {
      const n = g.leds.length;
      if (!n) continue;
      const c = [g.r, g.g, g.b].map((v) => Math.round(v / n));
      if (c[0] + c[1] + c[2] < 6) continue; // a dark slice is simply not listed
      out.push(...c, n, ...g.leds);
    }
    return Uint8Array.from(out);
  }

  // ------------------------------------------------------------------ talking to the keyboard

  class ScreenStreamer {
    /**
     * @param o {
     *   session,                       F75 family: the engine Session (transport, cur)
     *   layout,                        { KEYS, WIDTH, HEIGHT } (layout.js, or the Max / HE keyboard's own)
     *   grab(): { data, width, height } | null     a small RGBA picture of the screen (null: nothing to read yet)
     *   settings(): { mode, bright, sat, smooth }
     *   onFrame(colours, analyzer, zones),         every frame, for the picture on screen (F75: the planar block; with a sink: R G B per key)
     *   onFatal(error),                the keyboard stopped taking frames
     *   sink                           the F75 Max / F75 HE way: sink.fps, sink.step and sink.send({ geo, rgb, avg, set }) (see Streamer in music-core.js)
     *   now(), setTimer(fn, ms), clearTimer(id)   injectable for tests
     * }
     */
    constructor(o) {
      this.o = o;
      this.sink = o.sink || null;
      this.now = o.now || (() => Date.now());
      this.setTimer = o.setTimer || ((fn, ms) => setTimeout(fn, ms));
      this.clearTimer = o.clearTimer || ((id) => clearTimeout(id));
      this.running = false;
      this.busy = false;
      this.timer = null;
      this.zones = null;
      this.zonesFor = null;
      this.analyzer = null;
      this.block = null;
      this.lastAt = 0;
      this.fails = 0;
      this.stats = { frames: 0, sent: 0, dropped: 0, errors: 0, waiting: 0 };
    }

    start() {
      if (this.running) return;
      this.running = true;
      if (this.analyzer) this.analyzer.reset();
      this.lastAt = this.now();
      this.fails = 0;
      this._schedule(0);
    }

    /** Stops the loop and waits for the write in flight, so nothing lands after the caller puts the old lighting back. */
    async stop() {
      this.running = false;
      if (this.timer != null) this.clearTimer(this.timer);
      this.timer = null;
      while (this.busy) await new Promise((r) => this.setTimer(r, 5));
    }

    _schedule(ms) {
      if (!this.running) return;
      this.timer = this.setTimer(() => this._tick(), ms);
    }

    _zones() {
      const L = this.o.layout;
      // The layout object keeps the same KEYS array for life and replaces its contents, so it is rebuilt when the board changes.
      const stamp = `${L.id || ''}|${L.KEYS.length}|${L.WIDTH}|${L.HEIGHT}`;
      if (this.zones && this.zonesFor === stamp) return this.zones;
      this.zonesFor = stamp;
      this.zones = makeZones(L.KEYS, L.WIDTH, L.HEIGHT);
      if (this.analyzer) this.analyzer.setZones(this.zones);
      else this.analyzer = new ScreenAnalyzer(this.zones);
      return this.zones;
    }

    async _tick() {
      if (!this.running) return;
      const set = (this.o.settings && this.o.settings()) || {};
      const fps = (this.sink && this.sink.fps) || 30;
      const t0 = this.now();
      try {
        const zones = this._zones();
        const dt = clamp(t0 - this.lastAt, 1, 250);
        this.lastAt = t0;
        const pic = this.o.grab();
        if (pic && pic.data && pic.width > 0 && pic.height > 0) this.analyzer.process(pic.data, pic.width, pic.height, dt, set, this.sink ? this.sink.step || 0 : 0);
        else this.stats.waiting++;
        if (this.analyzer.primed) {
          if (this.sink) {
            this.stats.frames++;
            if (this.o.onFrame) this.o.onFrame(this.analyzer.out, this.analyzer, zones);
            await this._sendSink(zones, set);
          } else {
            const s = this.o.session;
            const want = s && s.cur && s.cur.colors ? s.cur.colors.length : 0;
            if (want) {
              if (!this.block || this.block.length !== want) this.block = new Uint8Array(want);
              paintPlanar(this.block, zones, this.analyzer.out);
              this.stats.frames++;
              if (this.o.onFrame) this.o.onFrame(this.block, this.analyzer, zones);
              await this._send(zones);
            }
          }
        }
      } catch (err) {
        this.stats.errors++;
        if (++this.fails >= 4) {
          this.running = false;
          if (this.o.onFatal) this.o.onFatal(err);
          return;
        }
      }
      this._schedule(Math.max(0, 1000 / fps - (this.now() - t0)));
    }

    /** One frame to a keyboard that is written key by key. The sink's own write is the pace: the next frame is only drawn once it is done. */
    async _sendSink(zones, set) {
      if (this.busy) {
        this.stats.dropped++;
        return;
      }
      this.busy = true;
      try {
        await this.sink.send({ geo: zones, rgb: this.analyzer.out, avg: this.analyzer.avg, set });
        this.stats.sent++;
        this.fails = 0;
      } finally {
        this.busy = false;
      }
    }

    /** Every frame goes out, changed or not: the keyboard leaves live mode when frames stop. */
    async _send(zones) {
      const t = this.o.session && this.o.session.transport;
      if (!t || (!t.writeDirect && !t.writeLive)) return; // demo: the picture on screen only
      if (this.busy) {
        this.stats.dropped++;
        return;
      }
      this.busy = true;
      try {
        if (t.writeLive) await t.writeLive(dongleFrame(zones, this.analyzer.out));
        else await t.writeDirect(M.interleave(this.block));
        this.stats.sent++;
        this.fails = 0;
      } finally {
        this.busy = false;
      }
    }
  }

  return { GRAB_W, GRAB_H, GAMMA, makeZones, sampleZones, averageColor, shade, ScreenAnalyzer, paintPlanar, dongleFrame, ScreenStreamer };
});
