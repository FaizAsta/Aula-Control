'use strict';

/*
 * GIF lighting, the part without a page (js/gif-core.js). Real GIF files are made with the app's own writer (gifenc.js), so the delays
 * that are read back are the ones in the bytes. The browser's ImageDecoder is a small stand-in that hands out the pictures.
 */

const test = require('node:test');
const assert = require('node:assert/strict');

const G = require('../src/js/gif-core.js');
const enc = require('../src/js/gifenc.js');

function solid(w, h, rgb) {
  const a = new Uint8ClampedArray(w * h * 4);
  for (let i = 0; i < a.length; i += 4) {
    a[i] = rgb[0];
    a[i + 1] = rgb[1];
    a[i + 2] = rgb[2];
    a[i + 3] = 255;
  }
  return a;
}

function makeGif(delays, w = 4, h = 2) {
  const colours = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 0], [0, 255, 255], [255, 0, 255]];
  const frames = delays.map((ms, i) => ({ rgba: solid(w, h, colours[i % colours.length]), ms }));
  return enc.encode(frames, { width: w, height: h });
}

// ---------------------------------------------------------------- files

test('names: only the ones this app makes pass', () => {
  assert.equal(G.isName(G.newName(1767000000000)), true);
  assert.equal(G.newName(1767000000000), 'gif-1767000000000.gif');
  for (const bad of ['gif-1.gif', '../gif-1767000000000.gif', 'gif-1767000000000.png', 'bg-1767000000000.gif', 'gif-1767000000000.gif/', '', null, 7]) {
    assert.equal(G.isName(bad), false, String(bad));
  }
});

test('isGifBytes: GIF87a and GIF89a, nothing else', () => {
  assert.equal(G.isGifBytes(makeGif([100])), true);
  assert.equal(G.isGifBytes(Uint8Array.from(Buffer.from('GIF87a....'))), true);
  assert.equal(G.isGifBytes(Uint8Array.from(Buffer.from('PNG89a....'))), false);
  assert.equal(G.isGifBytes(new Uint8Array(3)), false);
  assert.equal(G.isGifBytes(null), false);
  assert.equal(G.isGifBytes(makeGif([100]).buffer), true);
});

test('labelFor: the file name without its folder and extension, kept short', () => {
  assert.equal(G.labelFor('C:\\Users\\me\\Pictures\\fire.GIF'), 'fire');
  assert.equal(G.labelFor('/home/me/rain.gif'), 'rain');
  assert.equal(G.labelFor('.gif'), 'GIF');
  assert.equal(G.labelFor(''), 'GIF');
  assert.equal(G.labelFor('x'.repeat(100) + '.gif').length, G.MAX_LABEL);
});

// ---------------------------------------------------------------- timing

test('frameDelay: 0 and 1 hundredth of a second show for 100 ms, like a browser', () => {
  assert.equal(G.frameDelay(0), 100);
  assert.equal(G.frameDelay(10), 100);
  assert.equal(G.frameDelay(20), 20);
  assert.equal(G.frameDelay(70), 70);
  assert.equal(G.frameDelay(999999), G.MAX_MS);
  assert.equal(G.frameDelay(NaN), 100);
  assert.equal(G.frameDelay(undefined), 100);
});

test('readDelays: the delay of every picture, read from the file', () => {
  assert.deepEqual(G.readDelays(makeGif([100, 40, 250, 20])), [100, 40, 250, 20]);
  assert.deepEqual(G.readDelays(makeGif([500])), [500]);
});

test('readDelays: a damaged or cut-off file gives what was read, and a non-GIF gives nothing', () => {
  const full = makeGif([100, 100, 100, 100]);
  const cut = full.slice(0, Math.floor(full.length * 0.6));
  const got = G.readDelays(cut);
  assert.ok(got.length >= 1 && got.length < 4, `got ${got.length}`);
  assert.deepEqual(G.readDelays(Uint8Array.from([1, 2, 3])), []);
  assert.deepEqual(G.readDelays(new Uint8Array(0)), []);
  assert.deepEqual(G.readDelays(null), []);
});

test('planFrames: a GIF within the limit goes whole, with its own delays', () => {
  assert.deepEqual(G.planFrames([100, 50, 20], 10), [{ index: 0, ms: 100 }, { index: 1, ms: 50 }, { index: 2, ms: 20 }]);
  assert.deepEqual(G.planFrames([], 10), []);
});

test('planFrames: a long GIF is thinned out over time and keeps its length', () => {
  const delays = new Array(1000).fill(40); // 40 s
  const plan = G.planFrames(delays, 100);
  assert.ok(plan.length <= 100);
  const total = plan.reduce((a, f) => a + f.ms, 0);
  assert.ok(Math.abs(total - 40000) < 40000 * 0.02, `total ${total}`);
  // frames stay in order and are real indexes
  for (let i = 1; i < plan.length; i++) assert.ok(plan[i].index > plan[i - 1].index);
  assert.ok(plan.every((f) => f.index >= 0 && f.index < 1000));
});

test('planFrames: a picture that is held a long time is not repeated', () => {
  const delays = [100, 5000, 100, 100, 100];
  const plan = G.planFrames(delays, 3);
  const idx = plan.map((f) => f.index);
  assert.equal(new Set(idx).size, idx.length);
});

// ---------------------------------------------------------------- pictures

test('storeSize: longest side limited, never enlarged', () => {
  assert.deepEqual(G.storeSize(1600, 900, 160), { w: 160, h: 90 });
  assert.deepEqual(G.storeSize(900, 1600, 160), { w: 90, h: 160 });
  assert.deepEqual(G.storeSize(40, 20, 160), { w: 40, h: 20 });
  assert.deepEqual(G.storeSize(5000, 1, 160), { w: 160, h: 1 });
  assert.equal(G.storeSize(0, 10), null);
});

test('flattenOnBlack: see-through pixels go dark, solid ones stay', () => {
  const d = new Uint8ClampedArray([200, 100, 50, 255, 200, 100, 50, 0, 200, 100, 50, 128]);
  G.flattenOnBlack(d);
  assert.deepEqual(Array.from(d.slice(0, 4)), [200, 100, 50, 255]);
  assert.deepEqual(Array.from(d.slice(4, 8)), [0, 0, 0, 255]);
  assert.ok(d[8] > 90 && d[8] < 110 && d[11] === 255);
});

test('fitMapping: stretch uses everything, fill crops the long side, fit leaves bars', () => {
  assert.deepEqual(G.fitMapping(2, 2.67, 'stretch'), { s: [0, 0, 1, 1], d: [0, 0, 1, 1] });

  // a square picture on a wide board (2.5 : 1)
  const fill = G.fitMapping(1, 2.5, 'fill');
  assert.deepEqual(fill.d, [0, 0, 1, 1]);
  assert.equal(fill.s[0], 0);
  assert.equal(fill.s[2], 1);
  assert.ok(Math.abs(fill.s[3] - fill.s[1] - 0.4) < 1e-9); // only 40 % of the height is used
  assert.ok(Math.abs((fill.s[1] + fill.s[3]) / 2 - 0.5) < 1e-9); // the middle

  const fit = G.fitMapping(1, 2.5, 'fit');
  assert.deepEqual(fit.s, [0, 0, 1, 1]);
  assert.equal(fit.d[1], 0);
  assert.equal(fit.d[3], 1);
  assert.ok(Math.abs(fit.d[2] - fit.d[0] - 0.4) < 1e-9); // 40 % of the board's width is covered
  assert.ok(Math.abs((fit.d[0] + fit.d[2]) / 2 - 0.5) < 1e-9); // centred

  // a very wide picture on the same board
  const wide = G.fitMapping(5, 2.5, 'fill');
  assert.ok(Math.abs(wide.s[2] - wide.s[0] - 0.5) < 1e-9);
  const wideFit = G.fitMapping(5, 2.5, 'fit');
  assert.ok(Math.abs(wideFit.d[3] - wideFit.d[1] - 0.5) < 1e-9);

  // same shape as the board: nothing is cut either way
  assert.deepEqual(G.fitMapping(2.5, 2.5, 'fill'), { s: [0, 0, 1, 1], d: [0, 0, 1, 1] });
  // a bad size falls back to stretch
  assert.deepEqual(G.fitMapping(0, 2.5, 'fill'), { s: [0, 0, 1, 1], d: [0, 0, 1, 1] });
});

function frameOf(w, h, fn) {
  const data = new Uint8ClampedArray(w * h * 4);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const [r, g, b] = fn(x, y);
      const o = (y * w + x) * 4;
      data[o] = r;
      data[o + 1] = g;
      data[o + 2] = b;
      data[o + 3] = 255;
    }
  }
  return { w, h, data, ms: 100 };
}

test('renderPicture: left half red, right half blue stays so on the board', () => {
  const f = frameOf(20, 10, (x) => (x < 10 ? [255, 0, 0] : [0, 0, 255]));
  const out = new Uint8ClampedArray(32 * 12 * 4);
  G.renderPicture(f, G.fitMapping(2, 32 / 12, 'stretch'), out, 32, 12);
  const at = (x, y) => Array.from(out.slice((y * 32 + x) * 4, (y * 32 + x) * 4 + 3));
  assert.deepEqual(at(2, 5), [255, 0, 0]);
  assert.deepEqual(at(29, 5), [0, 0, 255]);
});

test('renderPicture: Fit leaves dark bars, Fill covers everything', () => {
  const f = frameOf(10, 10, () => [200, 200, 200]);
  const W = 40;
  const H = 10;
  const fit = new Uint8ClampedArray(W * H * 4);
  G.renderPicture(f, G.fitMapping(1, W / H, 'fit'), fit, W, H);
  const lum = (o, x, y) => o[(y * W + x) * 4];
  assert.equal(lum(fit, 0, 5), 0); // the bar on the left
  assert.equal(lum(fit, 39, 5), 0); // and on the right
  assert.equal(lum(fit, 20, 5), 200); // the picture in the middle

  const fill = new Uint8ClampedArray(W * H * 4);
  G.renderPicture(f, G.fitMapping(1, W / H, 'fill'), fill, W, H);
  for (const x of [0, 10, 20, 39]) assert.equal(lum(fill, x, 5), 200);
});

test('renderPicture: Fill keeps the middle of a tall picture', () => {
  // top third red, middle third green, bottom third blue; a wide board only sees the middle
  const f = frameOf(10, 30, (x, y) => (y < 10 ? [255, 0, 0] : y < 20 ? [0, 255, 0] : [0, 0, 255]));
  const out = new Uint8ClampedArray(40 * 8 * 4);
  G.renderPicture(f, G.fitMapping(10 / 30, 40 / 8, 'fill'), out, 40, 8);
  for (let y = 0; y < 8; y++) {
    const o = (y * 40 + 20) * 4;
    assert.ok(out[o + 1] > 200 && out[o] < 60 && out[o + 2] < 60, `row ${y}: ${out[o]},${out[o + 1]},${out[o + 2]}`);
  }
});

// ---------------------------------------------------------------- the loop and its clock

test('GifLoop: the picture due at a time, wrapping around', () => {
  const mk = (ms) => ({ ms, w: 1, h: 1, data: new Uint8ClampedArray(4) });
  const loop = new G.GifLoop([mk(100), mk(50), mk(250)]);
  assert.equal(loop.total, 400);
  assert.equal(loop.length, 3);
  assert.equal(loop.indexAt(0), 0);
  assert.equal(loop.indexAt(99), 0);
  assert.equal(loop.indexAt(100), 1);
  assert.equal(loop.indexAt(149), 1);
  assert.equal(loop.indexAt(150), 2);
  assert.equal(loop.indexAt(399), 2);
  assert.equal(loop.indexAt(400), 0);
  assert.equal(loop.indexAt(1250), 0); // 1250 % 400 = 50
  assert.equal(loop.indexAt(-10), 2);
  assert.equal(new G.GifLoop([]).indexAt(5), -1);
  assert.equal(new G.GifLoop([mk(100)]).indexAt(9999), 0);
});

function twoColourLoop() {
  const red = frameOf(8, 4, () => [255, 0, 0]);
  const blue = frameOf(8, 4, () => [0, 0, 255]);
  red.ms = 100;
  blue.ms = 100;
  return new G.GifLoop([red, blue]);
}

test('GifPlayer: nothing without a loop, then the first picture, then it moves with the clock', () => {
  let now = 1000;
  const p = new G.GifPlayer({ now: () => now, width: 16, height: 8 });
  assert.equal(p.grab(), null);
  p.setLoop(twoColourLoop());
  const first = p.grab({ fit: 'stretch', aspect: 2 });
  assert.equal(first.width, 16);
  assert.equal(first.height, 8);
  assert.equal(first.index, 0);
  assert.equal(first.data[0], 255);
  now += 60;
  assert.equal(p.grab({ fit: 'stretch', aspect: 2 }).index, 0);
  now += 60; // 120 ms in
  const second = p.grab({ fit: 'stretch', aspect: 2 });
  assert.equal(second.index, 1);
  assert.equal(second.data[2], 255);
  now += 100; // 220 ms in: round again
  assert.equal(p.grab({ fit: 'stretch', aspect: 2 }).index, 0);
});

test('GifPlayer: speed changes how fast the loop runs', () => {
  let now = 0;
  const p = new G.GifPlayer({ now: () => now, width: 8, height: 4 });
  p.setLoop(twoColourLoop());
  p.grab({ speed: 2 });
  now += 60; // 120 ms of the GIF at double speed
  assert.equal(p.grab({ speed: 2 }).index, 1);
  p.setLoop(twoColourLoop());
  now = 1000;
  p.grab({ speed: 0.5 });
  now += 120; // 60 ms of the GIF at half speed
  assert.equal(p.grab({ speed: 0.5 }).index, 0);
  // a speed out of range is held to the limits
  p.setLoop(twoColourLoop());
  now = 2000;
  p.grab({ speed: 1000 });
  now += 30; // at most 4x: 120 ms
  assert.equal(p.grab({ speed: 1000 }).index, 1);
});

test('GifPlayer: a long pause does not throw the loop off', () => {
  let now = 0;
  const p = new G.GifPlayer({ now: () => now, width: 8, height: 4 });
  p.setLoop(twoColourLoop());
  p.grab();
  now += 3_600_000; // the computer slept for an hour
  const g = p.grab();
  assert.ok(g && (g.index === 0 || g.index === 1));
});

test('GifPlayer: the picture is only drawn again when something changed', () => {
  let now = 0;
  const p = new G.GifPlayer({ now: () => now, width: 8, height: 4 });
  p.setLoop(twoColourLoop());
  const a = p.grab({ fit: 'fill', aspect: 2.5 });
  const marker = a.data[0];
  a.data[0] = 7; // somebody scribbles on it: a repeat of the same picture is not drawn again
  now += 10;
  assert.equal(p.grab({ fit: 'fill', aspect: 2.5 }).data[0], 7);
  now += 10;
  p.grab({ fit: 'stretch', aspect: 2.5 }); // another fit: drawn again
  assert.equal(p.out[0], marker);
});

// ---------------------------------------------------------------- decoding with a stand-in ImageDecoder

function fakeDecoderFor(gif, { size = { w: 8, h: 4 }, noDurations = false, frameCountOverride } = {}) {
  const delays = G.readDelays(gif);
  const colours = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 0], [0, 255, 255], [255, 0, 255]];
  const log = { decoded: [], closed: 0, decoderClosed: 0, drawn: [] };
  class FakeImageDecoder {
    constructor(init) {
      assert.equal(init.type, 'image/gif');
      assert.ok(init.data);
      this.tracks = { ready: Promise.resolve(), selectedTrack: { frameCount: frameCountOverride ?? delays.length } };
      this.completed = Promise.resolve();
    }
    async decode({ frameIndex }) {
      log.decoded.push(frameIndex);
      const rgb = colours[frameIndex % colours.length];
      return {
        image: {
          displayWidth: size.w,
          displayHeight: size.h,
          duration: noDurations ? 0 : (delays[frameIndex] || 100) * 1000,
          rgb,
          close() {
            log.closed++;
          },
        },
      };
    }
    close() {
      log.decoderClosed++;
    }
  }
  const createCanvas = (w, h) => ({
    width: w,
    height: h,
    getContext: () => {
      let cur = [0, 0, 0, 0];
      return {
        clearRect() { cur = [0, 0, 0, 0]; },
        drawImage(img, x, y, dw, dh) {
          assert.equal(dw, w);
          assert.equal(dh, h);
          cur = [...img.rgb, 255];
          log.drawn.push([w, h]);
        },
        getImageData(x, y, gw, gh) {
          const a = new Uint8ClampedArray(gw * gh * 4);
          for (let i = 0; i < a.length; i += 4) a.set(cur, i);
          return { data: a, width: gw, height: gh };
        },
      };
    },
  });
  return { ImageDecoder: FakeImageDecoder, createCanvas, log };
}

test('decodeGif: pictures, delays and size come out, and every handle is closed', async () => {
  const gif = makeGif([100, 40, 250]);
  const env = fakeDecoderFor(gif);
  const progress = [];
  const r = await G.decodeGif(gif, { ...env, onProgress: (d, t) => progress.push([d, t]) });
  assert.equal(r.sourceFrames, 3);
  assert.equal(r.loop.length, 3);
  assert.deepEqual(r.loop.frames.map((f) => f.ms), [100, 40, 250]);
  assert.equal(r.loopMs, 390);
  assert.equal(r.width, 8);
  assert.equal(r.height, 4);
  assert.equal(r.loop.width, 8);
  assert.deepEqual(Array.from(r.loop.frames[0].data.slice(0, 4)), [255, 0, 0, 255]);
  assert.deepEqual(Array.from(r.loop.frames[1].data.slice(0, 4)), [0, 255, 0, 255]);
  assert.equal(r.thumb, r.loop.frames[0]);
  assert.deepEqual(progress, [[1, 3], [2, 3], [3, 3]]);
  assert.equal(env.log.closed, 3);
  assert.equal(env.log.decoderClosed, 1);
});

test('decodeGif: a big picture is kept small', async () => {
  const gif = makeGif([100, 100]);
  const env = fakeDecoderFor(gif, { size: { w: 1920, h: 1080 } });
  const r = await G.decodeGif(gif, env);
  assert.equal(r.width, 1920);
  assert.equal(r.loop.width, 160);
  assert.equal(r.loop.height, 90);
});

test('decodeGif: a long GIF keeps its length with fewer pictures', async () => {
  const gif = makeGif(new Array(40).fill(50));
  const env = fakeDecoderFor(gif);
  const r = await G.decodeGif(gif, { ...env, maxFrames: 10 });
  assert.ok(r.loop.length <= 10);
  assert.ok(Math.abs(r.loopMs - 2000) < 100, `loop ${r.loopMs}`);
  assert.equal(env.log.decoded.length, r.loop.length); // only the pictures that are kept are decoded
});

test('decodeGif: a file whose delays cannot be read uses the pictures own', async () => {
  const gif = makeGif([60, 60]);
  const env = fakeDecoderFor(gif, { frameCountOverride: 2 });
  // make the scan disagree: the decoder says 2 pictures, the file scan finds 2 too, so damage the scan instead
  const damaged = gif.slice(0, 30);
  assert.notEqual(G.readDelays(damaged).length, 2);
  const r = await G.decodeGif(damaged, env);
  assert.equal(r.sourceFrames, 2);
  assert.equal(r.loop.length, 2);
  assert.deepEqual(r.loop.frames.map((f) => f.ms), [60, 60]); // the decoder's own delays, not the 100 ms default
});

test('decodeGif: refuses what is not a GIF, what is too big, and a missing decoder', async () => {
  await assert.rejects(() => G.decodeGif(Uint8Array.from([1, 2, 3, 4, 5, 6, 7]), {}), /not a GIF/);
  const gif = makeGif([100]);
  await assert.rejects(() => G.decodeGif(gif, { ImageDecoder: null, createCanvas: () => null }), /cannot read GIFs/);
  const env = fakeDecoderFor(gif);
  class Empty extends env.ImageDecoder {
    constructor(i) {
      super(i);
      this.tracks.selectedTrack.frameCount = 0;
    }
  }
  await assert.rejects(() => G.decodeGif(gif, { ...env, ImageDecoder: Empty }), /no picture/);
});

test('decodeGif: stopping part way stops decoding and still closes the decoder', async () => {
  const gif = makeGif(new Array(10).fill(100));
  const env = fakeDecoderFor(gif);
  let n = 0;
  await assert.rejects(
    () => G.decodeGif(gif, { ...env, cancelled: () => ++n > 3 }),
    /cancelled/
  );
  assert.ok(env.log.decoded.length <= 3);
  assert.equal(env.log.decoderClosed, 1);
  assert.equal(env.log.closed, env.log.decoded.length);
});

test('decodeGif: a decoder that cannot finish (cut-off file) still gives the pictures it has', async () => {
  const gif = makeGif([100, 100]);
  const env = fakeDecoderFor(gif);
  class Cut extends env.ImageDecoder {
    constructor(i) {
      super(i);
      this.completed = Promise.reject(new Error('cut short'));
      this.completed.catch(() => {});
    }
  }
  const r = await G.decodeGif(gif, { ...env, ImageDecoder: Cut });
  assert.equal(r.loop.length, 2);
});

test('end to end: decoded loop -> player -> the picture the Screen sync engine reads', async () => {
  const S = require('../src/js/screen-core.js');
  const gif = makeGif([100, 100]);
  const env = fakeDecoderFor(gif);
  const r = await G.decodeGif(gif, env);
  let now = 0;
  const p = new G.GifPlayer({ now: () => now, width: S.GRAB_W, height: S.GRAB_H });
  p.setLoop(r.loop);
  const pic = p.grab({ fit: 'stretch', aspect: 16 / 6 });
  assert.equal(pic.width, S.GRAB_W);
  assert.equal(pic.height, S.GRAB_H);
  const avg = S.averageColor(pic.data, pic.width, pic.height, [0, 0, 0]);
  assert.ok(avg[0] > 250 && avg[1] < 5 && avg[2] < 5, String(avg));
});
