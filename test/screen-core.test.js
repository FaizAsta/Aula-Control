'use strict';

/*
 * Screen sync, the part that needs no page (js/screen-core.js): what each key looks at, how a picture of the screen becomes key colours,
 * and what the streamer sends to a keyboard.
 */

const test = require('node:test');
const assert = require('node:assert/strict');

const P = require('../src/js/protocol.js');
const L = require('../src/js/layout.js');
const M = require('../src/js/music-core.js');
const S = require('../src/js/screen-core.js');

L.use('f75');

const W = S.GRAB_W;
const H = S.GRAB_H;

/** An RGBA picture of the screen, every pixel from fn(x, y) -> [r, g, b]. */
function picture(fn) {
  const data = new Uint8ClampedArray(W * H * 4);
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      const [r, g, b] = fn(x, y);
      const p = (y * W + x) * 4;
      data[p] = r;
      data[p + 1] = g;
      data[p + 2] = b;
      data[p + 3] = 255;
    }
  }
  return data;
}
const solid = (r, g, b) => picture(() => [r, g, b]);
const leftRight = (a, b) => picture((x) => (x < W / 2 ? a : b));
const still = { mode: 'zones', bright: 100, sat: 1, smooth: 0 };
const keyOf = (zones, led) => zones.keys.findIndex((k) => k.led === led);
const rgbAt = (an, i) => Array.from(an.out.slice(i * 3, i * 3 + 3));

// ------------------------------------------------------------------ zones

test('every key looks at its own rectangle of the screen, and wide keys at wide strips', () => {
  const z = S.makeZones(L.KEYS, L.WIDTH, L.HEIGHT);
  assert.equal(z.keys.length, L.KEYS.filter((k) => Number.isFinite(k.led) && k.led >= 0).length);
  for (const k of z.keys) {
    assert.ok(k.x0 >= 0 && k.x1 <= 1 && k.y0 >= 0 && k.y1 <= 1 && k.x1 > k.x0 && k.y1 > k.y0, `key ${k.led} has a real rectangle`);
    assert.ok(k.cx > k.x0 && k.cx < k.x1 && k.cy > k.y0 && k.cy < k.y1);
  }
  const widest = z.keys.reduce((a, b) => (b.x1 - b.x0 > a.x1 - a.x0 ? b : a));
  assert.ok(widest.x1 - widest.x0 > 0.3, 'the space bar covers a wide strip');
  assert.equal(S.makeZones([{ led: -1, x: 0, y: 0, w: 1, h: 1 }, null, { led: NaN, x: 0, y: 0 }], 4, 2).keys.length, 0, 'keys without a light are left out');
});

// ------------------------------------------------------------------ colours

test('the left of the board follows the left of the screen and the right follows the right', () => {
  const z = S.makeZones(L.KEYS, L.WIDTH, L.HEIGHT);
  const an = new S.ScreenAnalyzer(z);
  an.process(leftRight([255, 0, 0], [0, 0, 255]), W, H, 33, still);
  const left = z.keys.reduce((a, b) => (b.cx < a.cx ? b : a));
  const right = z.keys.reduce((a, b) => (b.cx > a.cx ? b : a));
  assert.deepEqual(rgbAt(an, z.keys.indexOf(left)), [255, 0, 0]);
  assert.deepEqual(rgbAt(an, z.keys.indexOf(right)), [0, 0, 255]);
});

test('top and bottom follow the screen the same way', () => {
  const z = S.makeZones(L.KEYS, L.WIDTH, L.HEIGHT);
  const an = new S.ScreenAnalyzer(z);
  an.process(picture((x, y) => (y < H / 2 ? [0, 255, 0] : [255, 255, 0])), W, H, 33, still);
  const top = z.keys.reduce((a, b) => (b.cy < a.cy ? b : a));
  const bottom = z.keys.reduce((a, b) => (b.cy > a.cy ? b : a));
  assert.deepEqual(rgbAt(an, z.keys.indexOf(top)), [0, 255, 0]);
  assert.deepEqual(rgbAt(an, z.keys.indexOf(bottom)), [255, 255, 0]);
});

test('Whole screen: every key takes the one average colour', () => {
  const z = S.makeZones(L.KEYS, L.WIDTH, L.HEIGHT);
  const an = new S.ScreenAnalyzer(z);
  an.process(leftRight([200, 0, 0], [0, 0, 200]), W, H, 33, { ...still, mode: 'average' });
  const first = rgbAt(an, 0);
  assert.ok(first[0] > 0 && first[2] > 0 && first[1] === 0, 'red and blue mixed');
  for (let i = 1; i < z.keys.length; i++) assert.deepEqual(rgbAt(an, i), first);
});

test('a black screen turns the keys off, and a dark screen stays dark (gamma)', () => {
  const z = S.makeZones(L.KEYS, L.WIDTH, L.HEIGHT);
  const an = new S.ScreenAnalyzer(z);
  an.process(solid(0, 0, 0), W, H, 33, still);
  assert.ok(Array.from(an.out).every((v) => v === 0));
  an.process(solid(64, 64, 64), W, H, 33, still);
  const v = rgbAt(an, 0)[0];
  assert.ok(v > 0 && v < 64 * 0.5, `a quarter-bright grey (${v}) is shown dimmer than a quarter of full strength`);
  an.process(solid(255, 255, 255), W, H, 33, still);
  assert.deepEqual(rgbAt(an, 0), [255, 255, 255]);
});

test('Brightness scales the keys, Colour boost makes dull colours stronger and 0 makes them grey', () => {
  const z = S.makeZones(L.KEYS, L.WIDTH, L.HEIGHT);
  const an = new S.ScreenAnalyzer(z);
  const dull = solid(180, 120, 120);
  an.process(dull, W, H, 33, { ...still, bright: 100 });
  const full = rgbAt(an, 0);
  an.process(dull, W, H, 33, { ...still, bright: 50 });
  const half = rgbAt(an, 0);
  assert.ok(half[0] < full[0] && half[0] > 0, 'half brightness is dimmer');
  an.process(dull, W, H, 33, { ...still, sat: 1 });
  const plain = rgbAt(an, 0);
  an.process(dull, W, H, 33, { ...still, sat: 2 });
  const strong = rgbAt(an, 0);
  assert.ok(strong[0] - strong[1] > plain[0] - plain[1], 'the gap between red and the rest grows');
  an.process(dull, W, H, 33, { ...still, sat: 0 });
  const grey = rgbAt(an, 0);
  assert.equal(grey[0], grey[1]);
  assert.equal(grey[1], grey[2]);
});

test('Smoothness: the keys move towards the screen instead of jumping, and 0 follows at once', () => {
  const z = S.makeZones(L.KEYS, L.WIDTH, L.HEIGHT);
  const an = new S.ScreenAnalyzer(z);
  an.process(solid(0, 0, 0), W, H, 33, { ...still, smooth: 5 });
  an.process(solid(255, 255, 255), W, H, 33, { ...still, smooth: 5 });
  const mid = rgbAt(an, 0)[0];
  assert.ok(mid > 0 && mid < 255, `after one frame the key is on its way (${mid})`);
  for (let i = 0; i < 150; i++) an.process(solid(255, 255, 255), W, H, 33, { ...still, smooth: 5 });
  assert.equal(rgbAt(an, 0)[0], 255, 'and gets there');
  an.process(solid(0, 0, 0), W, H, 33, { ...still, smooth: 0 });
  assert.equal(rgbAt(an, 0)[0], 0, 'Smoothness 0 follows at once');
});

test('the first picture is shown as it is, not faded up from black', () => {
  const z = S.makeZones(L.KEYS, L.WIDTH, L.HEIGHT);
  const an = new S.ScreenAnalyzer(z);
  assert.equal(an.primed, false);
  an.process(solid(255, 255, 255), W, H, 33, { ...still, smooth: 10 });
  assert.equal(rgbAt(an, 0)[0], 255);
  assert.equal(an.primed, true);
});

test('a step rounds the colours, so a slowly changing screen writes fewer pages on the F75 HE', () => {
  const z = S.makeZones(L.KEYS, L.WIDTH, L.HEIGHT);
  const an = new S.ScreenAnalyzer(z);
  an.process(solid(143, 97, 211), W, H, 33, still, 8);
  for (const v of an.out) assert.ok(v % 8 === 0 || v === 255, `${v} is a multiple of 8`);
});

// ------------------------------------------------------------------ frames

test('the cable frame is the F75 colour block: every key has its own colour', () => {
  const z = S.makeZones(L.KEYS, L.WIDTH, L.HEIGHT);
  const an = new S.ScreenAnalyzer(z);
  an.process(leftRight([255, 0, 0], [0, 0, 255]), W, H, 33, still);
  const block = new Uint8Array(P.WIRE.colors.size);
  S.paintPlanar(block, z, an.out);
  const live = M.interleave(block);
  const left = z.keys.reduce((a, b) => (b.cx < a.cx ? b : a));
  const right = z.keys.reduce((a, b) => (b.cx > a.cx ? b : a));
  assert.deepEqual(Array.from(live.slice(left.led * 3, left.led * 3 + 3)), [255, 0, 0]);
  assert.deepEqual(Array.from(live.slice(right.led * 3, right.led * 3 + 3)), [0, 0, 255]);
});

test('the dongle frame has at most eight colour groups, lists dark slices not at all, and counts every key it names', () => {
  const z = S.makeZones(L.KEYS, L.WIDTH, L.HEIGHT);
  const an = new S.ScreenAnalyzer(z);
  an.process(picture((x) => [Math.floor((x / W) * 255), 255 - Math.floor((x / W) * 255), 90]), W, H, 33, still);
  const frame = S.dongleFrame(z, an.out);
  let i = 0;
  let groups = 0;
  let keys = 0;
  while (i < frame.length) {
    const n = frame[i + 3];
    assert.ok(n > 0 && i + 4 + n <= frame.length, 'the count matches the keys that follow');
    keys += n;
    groups++;
    i += 4 + n;
  }
  assert.ok(groups >= 2 && groups <= 8, `${groups} groups`);
  assert.equal(keys, z.keys.length, 'every key is in exactly one group');

  const dark = new S.ScreenAnalyzer(z);
  dark.process(solid(0, 0, 0), W, H, 33, still);
  assert.equal(S.dongleFrame(z, dark.out).length, 0, 'a black screen lists nothing');
});

// ------------------------------------------------------------------ the streamer

function fakeClock() {
  const c = { t: 0, queue: [] };
  c.now = () => c.t;
  c.setTimer = (fn, ms) => (c.queue.push({ fn, at: c.t + ms }), c.queue.length);
  c.clearTimer = () => {};
  c.run = async (ms) => {
    const end = c.t + ms;
    while (c.queue.length) {
      c.queue.sort((a, b) => a.at - b.at);
      if (c.queue[0].at > end) break;
      const j = c.queue.shift();
      c.t = Math.max(c.t, j.at);
      j.fn(); // like a real timer: the tick is not waited for (it may be waiting for a write that has not finished)
      await new Promise((r) => setImmediate(r)); // let the writes that finish at once settle
    }
    c.t = end;
  };
  return c;
}

test('the streamer sends every frame to a cable keyboard and shows it on screen', async () => {
  const clock = fakeClock();
  const sent = [];
  const shown = [];
  const session = { cur: { colors: new Uint8Array(P.WIRE.colors.size) }, transport: { writeDirect: async (b) => sent.push(Uint8Array.from(b)) } };
  const st = new S.ScreenStreamer({
    session,
    layout: L,
    grab: () => ({ data: solid(0, 255, 0), width: W, height: H }),
    settings: () => still,
    onFrame: (block) => shown.push(block.length),
    ...clock,
  });
  st.start();
  await clock.run(400);
  await st.stop();
  assert.ok(sent.length >= 5, `${sent.length} frames in 400 ms`);
  assert.equal(sent[0].length, P.WIRE.colors.size);
  assert.deepEqual(Array.from(sent[0].slice(0, 3)), [0, 255, 0]);
  assert.equal(shown.length, st.stats.frames);
});

test('the dongle gets the grouped frame, and a keyboard with no live write gets nothing (demo)', async () => {
  const clock = fakeClock();
  const live = [];
  const make = (transport) =>
    new S.ScreenStreamer({ session: { cur: { colors: new Uint8Array(P.WIRE.colors.size) }, transport }, layout: L, grab: () => ({ data: solid(255, 0, 0), width: W, height: H }), settings: () => still, ...clock });
  const st = make({ writeLive: async (b) => live.push(Uint8Array.from(b)) });
  st.start();
  await clock.run(200);
  await st.stop();
  assert.ok(live.length > 0);
  assert.deepEqual(Array.from(live[0].slice(0, 3)), [255, 0, 0]);
  const demo = make({});
  demo.start();
  await clock.run(200);
  await demo.stop();
  assert.equal(demo.stats.sent, 0);
});

test('a keyboard written key by key gets one R G B per key through its sink, at the sink\'s pace', async () => {
  const clock = fakeClock();
  const frames = [];
  let release = null;
  const sink = {
    fps: 30,
    step: 0,
    send: ({ geo, rgb, avg }) => {
      frames.push({ n: geo.keys.length, rgb: Uint8Array.from(rgb), avg: avg.slice() });
      return new Promise((r) => (release = r)); // the write takes a while
    },
  };
  const layout = { id: 'test', KEYS: [{ led: 5, x: 0, y: 0, w: 1, h: 1 }, { led: 9, x: 1, y: 0, w: 1, h: 1 }], WIDTH: 2, HEIGHT: 1 };
  const st = new S.ScreenStreamer({ layout, sink, grab: () => ({ data: leftRight([255, 0, 0], [0, 0, 255]), width: W, height: H }), settings: () => still, ...clock });
  st.start();
  await clock.run(100);
  assert.equal(frames.length, 1, 'while the write is out, no second frame is sent');
  assert.equal(st.stats.frames, 1, 'the next picture is only drawn once the write is done, so nothing queues up');
  assert.deepEqual(Array.from(frames[0].rgb), [255, 0, 0, 0, 0, 255]);
  release();
  await new Promise((r) => setImmediate(r)); // the write is done: the tick carries on and plans the next picture
  await clock.run(100);
  assert.ok(frames.length >= 2, 'once the write is done the next picture goes');
  const stopping = st.stop(); // waits for the write in flight (on the fake clock)
  release();
  await clock.run(30);
  await stopping;
  assert.equal(st.running, false);
});

test('no picture yet: nothing is sent; four failed writes in a row end it with onFatal', async () => {
  const clock = fakeClock();
  const sent = [];
  let pic = null;
  const st = new S.ScreenStreamer({ session: { cur: { colors: new Uint8Array(P.WIRE.colors.size) }, transport: { writeDirect: async (b) => sent.push(b) } }, layout: L, grab: () => pic, settings: () => still, ...clock });
  st.start();
  await clock.run(200);
  assert.equal(sent.length, 0, 'the capture has not delivered a picture');
  assert.ok(st.stats.waiting > 0);
  await st.stop();

  let fatal = null;
  const bad = new S.ScreenStreamer({
    session: { cur: { colors: new Uint8Array(P.WIRE.colors.size) }, transport: { writeDirect: async () => { throw new Error('unplugged'); } } },
    layout: L,
    grab: () => ({ data: solid(1, 2, 3), width: W, height: H }),
    settings: () => still,
    onFatal: (e) => (fatal = e),
    ...clock,
  });
  bad.start();
  await clock.run(600);
  assert.ok(fatal && /unplugged/.test(fatal.message));
  assert.equal(bad.running, false);
});
