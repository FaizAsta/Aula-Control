'use strict';

/*
 * Music rhythm (js/music-core.js): the sound analysis, the painting of the keys and the stream of colour frames. No sound card and
 * no keyboard are needed: the spectrum is made up in the tests, and the keyboard is a transport that records what it was sent.
 */

const test = require('node:test');
const assert = require('node:assert/strict');

const P = require('../src/js/protocol.js');
const L = require('../src/js/layout.js');
const M = require('../src/js/music-core.js');

L.use('f75');

const BINS = 1024;
const RATE = 48000;
const hzBin = (hz) => Math.round((hz / (RATE / 2)) * BINS);

/** One frame of fake spectrum: `amp` (0..255) between two frequencies, `floor` everywhere else. */
function spectrum({ lo = 0, hi = 0, amp = 0, floor = 0 } = {}) {
  const f = new Uint8Array(BINS).fill(floor);
  for (let i = hzBin(lo); i <= hzBin(hi) && i < BINS; i++) f[i] = amp;
  return f;
}

/** Runs the analyzer for `ms` at 50 fps over a frame that may change with time. */
function run(an, ms, frameAt, step = 20) {
  const beats = [];
  for (let t = 0; t < ms; t += step) {
    an.process(frameAt(t), step);
    if (an.beat) beats.push(t);
  }
  return beats;
}

// ------------------------------------------------------------------ bands

test('band edges rise, stay inside the spectrum and give every band at least one bin', () => {
  for (const [bins, rate] of [[1024, 48000], [1024, 44100], [512, 48000], [256, 22050], [128, 16000]]) {
    const e = M.bandEdges(M.BANDS, bins, rate);
    assert.equal(e.length, M.BANDS + 1);
    for (let i = 1; i < e.length; i++) assert.ok(e[i] > e[i - 1] || e[i] === bins, `edge ${i} (${e[i]}) rises over ${e[i - 1]} for ${bins} bins at ${rate}`);
    assert.ok(e[0] >= 1 && e[M.BANDS] <= bins);
  }
});

test('the low bands are narrow and the high bands wide (log spacing)', () => {
  const e = M.bandEdges(M.BANDS, 1024, 48000);
  assert.ok(e[1] - e[0] < e[M.BANDS] - e[M.BANDS - 1]);
});

// ------------------------------------------------------------------ analyzer

test('silence gives dark levels, no beat, and no amplified noise', () => {
  const an = new M.Analyzer({ bins: BINS, sampleRate: RATE });
  const beats = run(an, 2000, () => spectrum({ floor: 3 })); // the hiss of an idle sound card
  assert.equal(beats.length, 0);
  assert.ok(an.level < 0.01, `level ${an.level}`);
});

test('a bass note lights the low bands and not the high ones', () => {
  const an = new M.Analyzer({ bins: BINS, sampleRate: RATE });
  run(an, 600, () => spectrum({ lo: 50, hi: 120, amp: 230 }));
  const low = an.levels[0] + an.levels[1] + an.levels[2];
  const high = an.levels[13] + an.levels[14] + an.levels[15];
  assert.ok(low > 1.5, `low ${low}`);
  assert.ok(high < 0.1, `high ${high}`);
});

/** A song-like spectrum: loud bass, falling about 5.5 dB per octave towards the highs, a little life in every region. */
function songFrame(t, wob, bump) {
  const f = new Uint8Array(BINS);
  for (let i = 1; i < BINS; i++) {
    const hz = (i / BINS) * (RATE / 2);
    let db = -32 - 5.5 * Math.log2(Math.max(hz, 100) / 100);
    if (hz < 140 && t % 500 < 110) db += 7; // kick
    if (bump && Math.abs(Math.log2(hz / bump.hz)) < 0.5) db += bump.db;
    const region = Math.min(wob.length - 1, Math.floor(Math.log2(Math.max(hz, 40) / 40) * 2.6));
    f[i] = Math.max(0, Math.min(255, Math.round(((db + wob[region] + 85) / 65) * 255)));
  }
  return f;
}
const wobble = (seed) => {
  let s = seed;
  const r = () => (s = (s * 16807) % 2147483647) / 2147483647 - 0.5;
  return (w) => w.forEach((_, i) => (w[i] = w[i] * 0.85 + r() * 8));
};

test('music that falls towards the highs still moves the right side as much as the left (equal effect on every band)', () => {
  const an = new M.Analyzer({ bins: BINS, sampleRate: RATE });
  const w = new Float64Array(24);
  const step = wobble(11);
  const sums = new Float64Array(M.BANDS);
  let n = 0;
  for (let t = 0; t < 20000; t += 20) {
    step(w);
    an.process(songFrame(t, w), 20);
    if (t >= 6000) {
      for (let b = 0; b < M.BANDS; b++) sums[b] += an.levels[b];
      n++;
    }
  }
  const mean = (lo, hi) => Array.from(sums.slice(lo, hi)).reduce((a, b) => a + b, 0) / ((hi - lo) * n);
  const left = mean(0, 4);
  const right = mean(12, 16);
  assert.ok(left > 0.4 && right > 0.4, `left ${left} right ${right}`);
  assert.ok(Math.abs(left - right) < 0.12, `left ${left} against right ${right}: one side is overloaded`);
});

test('a bump in the highs lifts its bar as clearly as a bump in the lows', () => {
  const rise = (hz) => {
    const an = new M.Analyzer({ bins: BINS, sampleRate: RATE });
    const w = new Float64Array(24);
    const step = wobble(5);
    const band = an.edges.findIndex((e, i) => i < M.BANDS && (e / BINS) * (RATE / 2) <= hz && (an.edges[i + 1] / BINS) * (RATE / 2) > hz);
    let before = 0;
    let peak = 0;
    for (let t = 0; t < 22000; t += 20) {
      step(w);
      const on = t >= 18000 && t < 19500;
      an.process(songFrame(t, w, on ? { hz, db: 12 } : null), 20);
      if (t >= 16000 && t < 18000) before += an.levels[band] / 100;
      if (on) peak = Math.max(peak, an.levels[band]);
    }
    return peak - before;
  };
  const low = rise(150);
  const high = rise(4000);
  assert.ok(low > 0.12 && high > 0.12, `low ${low} high ${high}`);
});

test('empty bands stay dark while the music plays (the tilt does not lift hiss into bars)', () => {
  const an = new M.Analyzer({ bins: BINS, sampleRate: RATE });
  run(an, 3000, () => spectrum({ lo: 45, hi: 600, amp: 200, floor: 3 }));
  const high = an.levels[12] + an.levels[13] + an.levels[14] + an.levels[15];
  assert.ok(high < 0.05, `high ${high}`);
});

test('a steady kick drum is one beat per kick, never two inside 190 ms', () => {
  const an = new M.Analyzer({ bins: BINS, sampleRate: RATE });
  // a 120 bpm kick: a 100 ms thump every 500 ms over a quiet bed
  const frameAt = (t) => (t % 500 < 100 ? spectrum({ lo: 45, hi: 140, amp: 235, floor: 20 }) : spectrum({ lo: 45, hi: 140, amp: 40, floor: 20 }));
  const beats = run(an, 8000, frameAt);
  assert.ok(beats.length >= 12 && beats.length <= 17, `${beats.length} beats for 16 kicks`);
  for (let i = 1; i < beats.length; i++) assert.ok(beats[i] - beats[i - 1] >= 190, `beats ${beats[i - 1]} and ${beats[i]} are too close`);
});

test('a steady wall of sound is not a beat every few frames', () => {
  const an = new M.Analyzer({ bins: BINS, sampleRate: RATE });
  const beats = run(an, 10000, () => spectrum({ lo: 45, hi: 8000, amp: 150 }));
  assert.ok(beats.length <= 2, `${beats.length} beats from a constant tone`);
});

test('a quiet song and a loud one fill the keyboard about the same (automatic gain)', () => {
  const peakLevel = (amp) => {
    const an = new M.Analyzer({ bins: BINS, sampleRate: RATE });
    let best = 0;
    run(an, 6000, (t) => {
      const bar = Math.round(amp * (0.45 + 0.55 * Math.abs(Math.sin(t / 130))));
      return spectrum({ lo: 45, hi: 9000, amp: bar });
    });
    for (const v of an.levels) best = Math.max(best, v);
    return best;
  };
  const quiet = peakLevel(70);
  const loud = peakLevel(230);
  assert.ok(quiet > 0.35, `the quiet one still reaches ${quiet}`);
  assert.ok(Math.abs(quiet - loud) < 0.4, `quiet ${quiet} against loud ${loud}`);
});


test('the beat pulse jumps to 1 on a beat and fades', () => {
  const an = new M.Analyzer({ bins: BINS, sampleRate: RATE });
  run(an, 400, () => spectrum({ lo: 45, hi: 140, amp: 40, floor: 10 }));
  an.process(spectrum({ lo: 45, hi: 140, amp: 240, floor: 10 }), 20);
  assert.ok(an.beat && an.pulse === 1);
  run(an, 600, () => spectrum({ lo: 45, hi: 140, amp: 40, floor: 10 }));
  assert.ok(an.pulse < 0.2, `pulse ${an.pulse}`);
});

// ------------------------------------------------------------------ painting

const lit = (colors, led) => P.getKeyColor(colors, led).reduce((a, b) => a + b, 0);
const geo = () => M.makeGeometry(L.KEYS, L.WIDTH, L.HEIGHT);
const fresh = () => new Uint8Array(378);

/** An analyzer whose state is set by hand, so the painting is tested without any audio. */
function state(levels, extra = {}) {
  const an = new M.Analyzer({ bins: BINS, sampleRate: RATE });
  an.levels.set(levels);
  an.level = levels.reduce((a, b) => a + b, 0) / levels.length;
  Object.assign(an, extra);
  return an;
}

test('geometry covers every key of the layout, with its band and its distance from the middle', () => {
  const g = geo();
  assert.equal(g.keys.length, L.KEYS.length);
  const esc = g.keys.find((k) => k.led === 0);
  const space = g.keys.find((k) => k.led === L.KEYS.find((x) => x.n === 'Space').led);
  assert.equal(esc.band, 0);
  assert.ok(esc.height > 0.85, 'Esc is on the top row');
  assert.ok(space.height < 0.15, 'Space is on the bottom row');
  assert.ok(space.dist < esc.dist, 'Space is nearer the middle than Esc');
  assert.ok(g.keys.every((k) => k.band >= 0 && k.band < M.BANDS && k.dist >= 0 && k.dist <= 1));
});


test('spectrum: a bar half the height lights the bottom rows and not the top ones', () => {
  const g = geo();
  const lv = new Float32Array(M.BANDS).fill(0.5);
  const out = fresh();
  M.render(out, g, state(lv), { style: 'spectrum', scheme: 'classic' });
  const bottom = g.keys.filter((k) => k.height < 0.3);
  const top = g.keys.filter((k) => k.height > 0.7);
  assert.ok(bottom.every((k) => lit(out, k.led) > 150));
  assert.ok(top.every((k) => lit(out, k.led) < 40));
});

test('spectrum: each column follows its own band', () => {
  const g = geo();
  const lv = new Float32Array(M.BANDS);
  lv[0] = 1; // only the leftmost band
  const out = fresh();
  M.render(out, g, state(lv), { style: 'spectrum', scheme: 'classic' });
  const left = g.keys.filter((k) => k.band === 0 && k.height > 0.5);
  const right = g.keys.filter((k) => k.band === M.BANDS - 1 && k.height > 0.5);
  assert.ok(left.length && right.length);
  assert.ok(left.every((k) => lit(out, k.led) > 150));
  assert.ok(right.every((k) => lit(out, k.led) < 40));
});





test('paints a block of any length the keyboard uses (cable 378, dongle 384, a small demo)', () => {
  const g = geo();
  for (const len of [378, 384, 288]) {
    const out = new Uint8Array(len);
    M.render(out, g, state(new Float32Array(M.BANDS).fill(1)), { style: 'spectrum', scheme: 'rainbow' });
    assert.ok(out.some((b) => b > 0));
  }
});

// ------------------------------------------------------------------ the keyboard

/** A fake clock and timer queue, so the stream runs without waiting. */
function clock() {
  let now = 1000;
  let seq = 0;
  const q = [];
  return {
    now: () => now,
    setTimer: (fn, ms) => (q.push({ id: ++seq, at: now + ms, fn }), seq),
    clearTimer: (id) => {
      const i = q.findIndex((x) => x.id === id);
      if (i >= 0) q.splice(i, 1);
    },
    async advance(ms, step = 5) {
      const end = now + ms;
      while (now < end) {
        now = Math.min(end, now + step);
        for (;;) {
          const i = q.findIndex((x) => x.at <= now);
          if (i < 0) break;
          const [t] = q.splice(i, 1);
          await t.fn();
        }
      }
    },
  };
}

function fakeSession(over = {}) {
  const writes = [];
  const transport = {
    kind: 'feature',
    delay: 0,
    fail: false,
    inFlight: 0,
    maxInFlight: 0,
    async writeBlock(cmd, data, sub) {
      if (this.fail) throw new Error('no answer');
      this.maxInFlight = Math.max(this.maxInFlight, ++this.inFlight);
      try {
        if (this.delay) await new Promise((r) => setTimeout(r, this.delay));
        writes.push({ cmd, data: Uint8Array.from(data), sub });
      } finally {
        this.inFlight--;
      }
    },
  };
  const led = new Uint8Array(P.LED_SIZE);
  P.setMode(led, P.MODE_CUSTOM);
  return { status: 'ready', mode: 'wired', transport, cur: { colors: new Uint8Array(378), led }, perKeyDim: 'keyboard', brightMax: 4, writes, ...over };
}

function streamer(session, extra = {}) {
  const c = clock();
  let amp = 200;
  const s = new M.Streamer({
    session,
    layout: L,
    spectrum: () => ({ bytes: spectrum({ lo: 45, hi: 9000, amp }), sampleRate: RATE }),
    settings: () => ({ style: 'spectrum', scheme: 'rainbow', bright: 1, sens: 0.5, fps: 20 }),
    now: c.now,
    setTimer: c.setTimer,
    clearTimer: c.clearTimer,
    ...extra,
  });
  return { s, c, setAmp: (v) => (amp = v) };
}









test('the layout is rebuilt when the board changes under the same KEYS array', async () => {
  const session = fakeSession();
  const { s, c } = streamer(session);
  s.start();
  await c.advance(100);
  const before = s.geo;
  L.use('f87');
  await c.advance(100);
  const after = s.geo;
  L.use('f75');
  await s.stop();
  assert.notEqual(before, after);
  assert.equal(after.keys.length, 87);
});

test('the Brightness slider dims every colour that is sent', () => {
  const geo = M.makeGeometry([{ led: 0, x: 0, y: 5, w: 1, h: 1 }], 16, 6);
  const st = { levels: new Float32Array(M.BANDS), t: 0, level: 1, pulse: 0, beats: 0 };
  const o = { colorful: false, color: [200, 100, 0] };
  assert.deepEqual([...M.renderLeds(new Uint8Array(3), geo, st, { ...o, bright: 50 })], [100, 50, 0]);
  assert.deepEqual([...M.dongleFrame(geo, st, { ...o, bright: 50 }).slice(0, 3)], [100, 50, 0]);
  assert.deepEqual(M.boardLook(st, { ...o, bright: 50 }).rgb, [100, 52, 0]);
  assert.deepEqual([...M.renderLeds(new Uint8Array(3), geo, st, o)], [200, 100, 0]);
});
