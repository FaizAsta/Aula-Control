/*
 * GIF lighting: the part that needs no page, so it can be tested on its own.
 *
 *   readDelays      the delay of every picture of a GIF, read straight from the file (no decoding).
 *   planFrames      which pictures are kept, and for how long each is shown (a very long GIF is thinned out over time, keeping its speed).
 *   decodeGif       the bytes of a GIF -> a GifLoop of small pictures. The browser's ImageDecoder does the GIF's own transparency and
 *                   disposal; every picture is shrunk (longest side STORE_SIDE) and flattened on black, so a loop is a few MB at most.
 *   fitMapping      how the GIF sits on the keyboard: Fill (crop what sticks out), Fit (the whole picture, dark bars) or Stretch.
 *   renderPicture   one stored picture -> the small RGBA picture the Screen sync engine reads (AulaScreen.ScreenStreamer, screen-core.js).
 *   GifPlayer       the loop and its clock: which picture is due now, at the chosen speed. grab() is what the streamer asks for every frame.
 *
 * The keys are lit by the same engine as Screen sync: a GIF picture stands in for the picture of the screen, so the colour work (the key's
 * zone, colour boost, gamma, smoothing) and every way of sending it to the keyboard are shared and not repeated here.
 *
 * Kept GIF files (main.js, gifstore.js): "gif-<time>.gif" in the app's own data folder. Only names that pass isName() are ever read,
 * written or deleted.
 */
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else root.AulaGifLight = api;
})(typeof self !== 'undefined' ? self : globalThis, function () {
  'use strict';

  const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v);

  const MAX_BYTES = 100 * 1024 * 1024; // the biggest file that is read (frames are decoded one at a time, so a big file is not a big memory use)
  const MAX_FRAMES = 600; // pictures kept for one loop; a longer GIF is thinned out over time
  const STORE_SIDE = 160; // the longest side of a kept picture, in pixels (the keyboard has a few dozen keys: more is wasted)
  const MIN_MS = 20; // the shortest a picture is shown
  const MAX_MS = 10000;
  const DEFAULT_MS = 100; // what browsers show for a picture whose delay is 0 or 1 hundredth of a second
  const MAX_LIBRARY = 24; // GIFs kept in the list
  const MAX_LABEL = 40;

  const SPEED_MIN = 0.25;
  const SPEED_MAX = 4;
  const FITS = [
    { id: 'fill', label: 'Fill the board (crops the edges)' },
    { id: 'fit', label: 'Whole picture (dark bars)' },
    { id: 'stretch', label: 'Stretch to the board' },
  ];

  // ------------------------------------------------------------------ files

  const NAME = /^gif-\d{10,16}\.gif$/;
  const isName = (s) => typeof s === 'string' && NAME.test(s);
  const newName = (now = Date.now()) => `gif-${Math.floor(now)}.gif`;

  /** True when the bytes start like a GIF ("GIF87a" or "GIF89a"). */
  function isGifBytes(bytes) {
    if (!bytes || !(bytes.length >= 6 || bytes.byteLength >= 6)) return false;
    const u = bytes instanceof ArrayBuffer ? new Uint8Array(bytes, 0, 6) : bytes;
    const s = String.fromCharCode(u[0], u[1], u[2], u[3], u[4], u[5]);
    return s === 'GIF87a' || s === 'GIF89a';
  }

  /** The name shown for a file: its name without the extension, trimmed and shortened. */
  function labelFor(fileName) {
    const base = String(fileName || '')
      .replace(/^.*[\\/]/, '')
      .replace(/\.gif$/i, '')
      .replace(/[\u0000-\u001f]/g, '')
      .trim();
    return (base || 'GIF').slice(0, MAX_LABEL);
  }

  // ------------------------------------------------------------------ timing

  /** A delay in ms as the browsers show it: 0 and 1 hundredth of a second mean 100 ms; the rest is kept within MIN_MS..MAX_MS. */
  function frameDelay(ms) {
    const v = Number(ms);
    if (!(v > 10)) return DEFAULT_MS;
    return clamp(Math.round(v), MIN_MS, MAX_MS);
  }

  /**
   * The delay (ms) of every picture of a GIF, read from the file's blocks without decoding anything. A picture takes the delay of the
   * Graphic Control Extension in front of it (none: 100 ms). Stops quietly at damage, with what it found so far.
   */
  function readDelays(bytes) {
    const b = bytes instanceof ArrayBuffer ? new Uint8Array(bytes) : bytes;
    const out = [];
    if (!isGifBytes(b)) return out;
    const n = b.length;
    if (n < 13) return out;
    let p = 13;
    if (b[10] & 0x80) p += 3 * (1 << ((b[10] & 7) + 1)); // global colour table
    let pending = DEFAULT_MS;
    const skipBlocks = () => {
      while (p < n) {
        const len = b[p++];
        if (len === 0) return true;
        p += len;
      }
      return false;
    };
    while (p < n) {
      const t = b[p++];
      if (t === 0x3b) break; // trailer
      if (t === 0x21) {
        const label = b[p++];
        if (label === 0xf9 && b[p] >= 4) {
          pending = frameDelay((b[p + 2] | (b[p + 3] << 8)) * 10); // hundredths of a second
        }
        if (!skipBlocks()) break;
      } else if (t === 0x2c) {
        if (p + 9 > n) break;
        const flags = b[p + 8];
        p += 9;
        if (flags & 0x80) p += 3 * (1 << ((flags & 7) + 1)); // local colour table
        p += 1; // LZW minimum code size
        if (!skipBlocks()) break;
        out.push(pending);
        pending = DEFAULT_MS;
      } else {
        break; // not a block we know: the file is damaged
      }
    }
    return out;
  }

  /**
   * Which pictures go into the loop and for how long: [{ index, ms }] from the delay of every picture. A GIF within `maxFrames` goes
   * whole. A longer one is thinned out over TIME (not by dropping every n-th picture): the loop is cut into `maxFrames` equal slots and
   * every slot shows the picture that was on screen when it began, so the speed and the length of the loop stay as they were.
   */
  function planFrames(delaysMs, maxFrames = MAX_FRAMES) {
    const d = (delaysMs || []).map(frameDelay);
    const n = d.length;
    const cap = Math.max(1, maxFrames | 0);
    if (n <= cap) return d.map((ms, index) => ({ index, ms }));
    const total = d.reduce((a, b) => a + b, 0);
    const slot = total / cap;
    const out = [];
    let i = 0;
    let start = 0;
    for (let j = 0; j < cap; j++) {
      const t = j * slot;
      while (i < n - 1 && start + d[i] <= t) {
        start += d[i];
        i++;
      }
      const last = out[out.length - 1];
      if (last && last.index === i) last.ms += slot;
      else out.push({ index: i, ms: slot });
    }
    return out.map((f) => ({ index: f.index, ms: clamp(Math.round(f.ms), MIN_MS, MAX_MS) }));
  }

  // ------------------------------------------------------------------ pictures

  /** The size to keep a w x h picture at: longest side at most `side`, never enlarged, never smaller than 1 pixel. */
  function storeSize(w, h, side = STORE_SIDE) {
    if (!(w > 0) || !(h > 0)) return null;
    const k = Math.min(1, side / Math.max(w, h));
    return { w: Math.max(1, Math.round(w * k)), h: Math.max(1, Math.round(h * k)) };
  }

  /** Puts see-through pixels on black (a key shows black as "off"), in place. Returns the same array. */
  function flattenOnBlack(data) {
    for (let i = 0; i < data.length; i += 4) {
      const a = data[i + 3];
      if (a !== 255) {
        data[i] = (data[i] * a + 127) / 255;
        data[i + 1] = (data[i + 1] * a + 127) / 255;
        data[i + 2] = (data[i + 2] * a + 127) / 255;
        data[i + 3] = 255;
      }
    }
    return data;
  }

  /**
   * How a picture sits on the board, in shares (0..1) of each: the part of the picture that is used (`s`) and the part of the board it
   * covers (`d`). `ga` is the picture's width over its height, `ba` the board's.
   *   fill     the picture covers the board and what sticks out is cut off (the middle is kept)
   *   fit      the whole picture, with dark bars where it does not reach
   *   stretch  the whole picture on the whole board
   */
  function fitMapping(ga, ba, fit) {
    const whole = { s: [0, 0, 1, 1], d: [0, 0, 1, 1] };
    if (!(ga > 0) || !(ba > 0) || fit === 'stretch') return whole;
    if (fit === 'fit') {
      if (ga >= ba) {
        const h = ba / ga;
        return { s: [0, 0, 1, 1], d: [0, (1 - h) / 2, 1, (1 + h) / 2] };
      }
      const w = ga / ba;
      return { s: [0, 0, 1, 1], d: [(1 - w) / 2, 0, (1 + w) / 2, 1] };
    }
    if (ga >= ba) {
      const w = ba / ga;
      return { s: [(1 - w) / 2, 0, (1 + w) / 2, 1], d: [0, 0, 1, 1] };
    }
    const h = ga / ba;
    return { s: [0, (1 - h) / 2, 1, (1 + h) / 2], d: [0, 0, 1, 1] };
  }

  /**
   * One kept picture ({ w, h, data: RGBA }) -> `out` (RGBA, W x H) as it lies on the board: bilinear, dark outside the part it covers.
   * The W x H picture is the whole board stretched, which is what the Screen sync engine reads (the key zones are shares of the board).
   */
  function renderPicture(frame, map, out, W, H) {
    const { w, h, data } = frame;
    const [sx0, sy0, sx1, sy1] = map.s;
    const [dx0, dy0, dx1, dy1] = map.d;
    const dw = dx1 - dx0;
    const dh = dy1 - dy0;
    const eps = 1e-9;
    for (let py = 0; py < H; py++) {
      const v = (py + 0.5) / H;
      for (let px = 0; px < W; px++) {
        const u = (px + 0.5) / W;
        const o = (py * W + px) * 4;
        if (u < dx0 - eps || u > dx1 + eps || v < dy0 - eps || v > dy1 + eps) {
          out[o] = 0;
          out[o + 1] = 0;
          out[o + 2] = 0;
          out[o + 3] = 255;
          continue;
        }
        const x = clamp((sx0 + ((u - dx0) / dw) * (sx1 - sx0)) * w - 0.5, 0, w - 1);
        const y = clamp((sy0 + ((v - dy0) / dh) * (sy1 - sy0)) * h - 0.5, 0, h - 1);
        const x0 = Math.floor(x);
        const y0 = Math.floor(y);
        const x1 = Math.min(w - 1, x0 + 1);
        const y1 = Math.min(h - 1, y0 + 1);
        const fx = x - x0;
        const fy = y - y0;
        const a = (y0 * w + x0) * 4;
        const b = (y0 * w + x1) * 4;
        const c = (y1 * w + x0) * 4;
        const e = (y1 * w + x1) * 4;
        for (let k = 0; k < 3; k++) {
          const top = data[a + k] + (data[b + k] - data[a + k]) * fx;
          const bot = data[c + k] + (data[e + k] - data[c + k]) * fx;
          out[o + k] = top + (bot - top) * fy;
        }
        out[o + 3] = 255;
      }
    }
    return out;
  }

  // ------------------------------------------------------------------ the loop

  class GifLoop {
    /** @param frames [{ ms, w, h, data }] in order. */
    constructor(frames) {
      this.frames = frames || [];
      this.ends = new Float64Array(this.frames.length);
      let t = 0;
      this.frames.forEach((f, i) => {
        t += f.ms;
        this.ends[i] = t;
      });
      this.total = t;
    }

    get length() {
      return this.frames.length;
    }

    /** The first picture's size (a loop's pictures all have the same one). */
    get width() {
      return this.frames[0] ? this.frames[0].w : 0;
    }

    get height() {
      return this.frames[0] ? this.frames[0].h : 0;
    }

    /** The index of the picture that is on screen `pos` ms into the loop (wraps around). */
    indexAt(pos) {
      const n = this.frames.length;
      if (!n) return -1;
      if (n === 1 || !(this.total > 0)) return 0;
      let t = pos % this.total;
      if (t < 0) t += this.total;
      let lo = 0;
      let hi = n - 1;
      while (lo < hi) {
        const mid = (lo + hi) >> 1;
        if (this.ends[mid] > t) hi = mid;
        else lo = mid + 1;
      }
      return lo;
    }
  }

  // ------------------------------------------------------------------ decoding

  /** A canvas of w x h in a page. Tests give their own. */
  function pageCanvas(w, h) {
    const c = document.createElement('canvas');
    c.width = w;
    c.height = h;
    return c;
  }

  /**
   * The bytes of a GIF file -> { loop: GifLoop, sourceFrames, width, height, loopMs, thumb }.
   * `thumb` is the first picture ({ w, h, data }), for the little picture in the list.
   *
   * env: { ImageDecoder, createCanvas(w, h), maxFrames, side, onProgress(done, total), cancelled() }
   * Every picture comes out of ImageDecoder one at a time, is drawn small on one canvas and copied out, so a big file does not mean a
   * big memory use. The file may be damaged at the end: the pictures that could be read are kept.
   */
  async function decodeGif(buf, env = {}) {
    const bytes = buf instanceof ArrayBuffer ? new Uint8Array(buf) : buf;
    if (!isGifBytes(bytes)) throw new Error('this is not a GIF file');
    if (bytes.length > MAX_BYTES) throw new Error(`that file is bigger than ${Math.floor(MAX_BYTES / 1048576)} MB`);
    const ID = env.ImageDecoder || (typeof ImageDecoder !== 'undefined' ? ImageDecoder : null);
    if (!ID) throw new Error('this version of the app cannot read GIFs');
    const createCanvas = env.createCanvas || pageCanvas;
    const maxFrames = env.maxFrames || MAX_FRAMES;
    const side = env.side || STORE_SIDE;
    const gone = () => {
      if (env.cancelled && env.cancelled()) throw new Error('cancelled');
    };

    const data = bytes.buffer && bytes.byteOffset === 0 && bytes.byteLength === bytes.buffer.byteLength ? bytes.buffer : bytes.slice().buffer;
    const dec = new ID({ data, type: 'image/gif' });
    try {
      await dec.tracks.ready;
      try {
        await dec.completed; // a file cut short still has its first pictures
      } catch (_) {
        /* decode what is there */
      }
      const track = dec.tracks.selectedTrack;
      const n = track ? track.frameCount : 0;
      if (!n) throw new Error('there is no picture in this file');

      const scanned = readDelays(bytes);
      const known = scanned.length === n; // the delays read from the file are for these very pictures
      const plan = planFrames(known ? scanned : new Array(n).fill(DEFAULT_MS), maxFrames);

      let canvas = null;
      let ctx = null;
      let size = null;
      let width = 0;
      let height = 0;
      const frames = [];
      for (let k = 0; k < plan.length; k++) {
        gone();
        const { index, ms } = plan[k];
        const { image } = await dec.decode({ frameIndex: index });
        try {
          if (!size) {
            width = image.displayWidth || image.codedWidth;
            height = image.displayHeight || image.codedHeight;
            size = storeSize(width, height, side);
            if (!size) throw new Error('the picture has no size');
            canvas = createCanvas(size.w, size.h);
            ctx = canvas.getContext('2d', { willReadFrequently: true });
            if (!ctx) throw new Error('could not read the picture');
            if ('imageSmoothingQuality' in ctx) ctx.imageSmoothingQuality = 'high';
          }
          ctx.clearRect(0, 0, size.w, size.h);
          ctx.drawImage(image, 0, 0, size.w, size.h);
          const px = flattenOnBlack(new Uint8ClampedArray(ctx.getImageData(0, 0, size.w, size.h).data));
          const own = !known && image.duration ? frameDelay(image.duration / 1000) : 0; // a file we could not scan: the picture's own delay
          frames.push({ ms: own || ms, w: size.w, h: size.h, data: px });
        } finally {
          if (image && image.close) image.close();
        }
        if (env.onProgress) env.onProgress(k + 1, plan.length);
      }
      const loop = new GifLoop(frames);
      return { loop, sourceFrames: n, width, height, loopMs: loop.total, thumb: frames[0] };
    } finally {
      try {
        dec.close();
      } catch (_) {
        /* already closed */
      }
    }
  }

  // ------------------------------------------------------------------ playing

  class GifPlayer {
    /**
     * @param o { now(): ms, width, height } width x height is the size of the picture grab() gives (the Screen sync engine's, AulaScreen.GRAB_W x GRAB_H)
     */
    constructor(o = {}) {
      this.now = o.now || (() => Date.now());
      this.W = o.width || 96;
      this.H = o.height || 54;
      this.out = new Uint8ClampedArray(this.W * this.H * 4);
      this.loop = null;
      this.pos = 0; // ms into the loop
      this.last = null;
      this.key = '';
      this.index = -1;
    }

    /** Plays a loop from its start. null stops (grab() gives nothing). */
    setLoop(loop) {
      this.loop = loop && loop.length ? loop : null;
      this.pos = 0;
      this.last = null;
      this.key = '';
      this.index = -1;
    }

    /** Back to the start of the loop. */
    restart() {
      this.pos = 0;
      this.last = null;
    }

    /**
     * The picture that is due now, as the board takes it, or null with no loop.
     * @param o { fit: 'fill' | 'fit' | 'stretch', speed (1 = as the GIF is), aspect: the board's width over its height }
     */
    grab(o = {}) {
      const loop = this.loop;
      if (!loop) return null;
      const t = this.now();
      const dt = this.last == null ? 0 : clamp(t - this.last, 0, 1000);
      this.last = t;
      this.pos += dt * clamp(Number.isFinite(o.speed) ? o.speed : 1, SPEED_MIN, SPEED_MAX);
      if (loop.total > 0) this.pos %= loop.total;
      const i = loop.indexAt(this.pos);
      const f = loop.frames[i];
      if (!f) return null;
      const fit = o.fit === 'fit' || o.fit === 'stretch' ? o.fit : 'fill';
      const ba = o.aspect > 0 ? o.aspect : 16 / 9;
      const key = `${i}|${fit}|${ba.toFixed(3)}`;
      if (key !== this.key) {
        renderPicture(f, fitMapping(f.w / f.h, ba, fit), this.out, this.W, this.H);
        this.key = key;
        this.index = i;
      }
      return { data: this.out, width: this.W, height: this.H, index: i };
    }
  }

  return {
    MAX_BYTES,
    MAX_FRAMES,
    STORE_SIDE,
    MIN_MS,
    MAX_MS,
    DEFAULT_MS,
    MAX_LIBRARY,
    MAX_LABEL,
    SPEED_MIN,
    SPEED_MAX,
    FITS,
    isName,
    newName,
    isGifBytes,
    labelFor,
    frameDelay,
    readDelays,
    planFrames,
    storeSize,
    flattenOnBlack,
    fitMapping,
    renderPicture,
    GifLoop,
    decodeGif,
    GifPlayer,
  };
});
