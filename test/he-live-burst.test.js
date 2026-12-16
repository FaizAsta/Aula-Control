'use strict';

/*
 * F75 HE Music rhythm: a picture is a few 64-byte pages of the per-key table. On a real PC the keyboard answered one page in 17 to 21 ms,
 * and the stream waited for every answer before it sent the next page, so a three-page picture took about 55 ms and the lights lagged the
 * beat. The stream now sends the pages of a picture back to back and waits once for all the answers (Link.burst). These tests run the real
 * session and link code against simulated keyboards, so they prove what the app sends and how it falls back, not how a real F75 HE reacts.
 */

const test = require('node:test');
const assert = require('node:assert/strict');
const H = require('../src/js/he.js');
const { memoryStorage } = require('../src/js/engine.js');

const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const hid = (...devs) => ({ getDevices: async () => devs });
const session = (sim, opts = {}) => new H.HeSession({ hid: hid(sim), storage: memoryStorage(), waitMs: 120, ...opts });
const colorsOf = (n, c = [0, 184, 184]) => new Map(Array.from({ length: n }, (_, i) => [i, c]));
const litKeys = (sim) => {
  const out = [];
  for (let i = 0; i < H.LED_COUNT; i++) if (sim.keys[i * 4 + 1] || sim.keys[i * 4 + 2] || sim.keys[i * 4 + 3]) out.push(i);
  return out;
};
const setKeyFrames = (sim) => sim.log.filter((l) => l[0] === H.CMD.SET_KEYS).length;

/** A keyboard that takes one frame at a time, `serviceMs` each, and stays silent about any frame that comes while it is still busy. */
class BusyKeyboard extends H.SimKeyboard {
  constructor(o = {}) {
    super(o);
    this.serviceMs = o.serviceMs || 15;
    this.busyUntil = 0;
  }
  async sendReport(id, data) {
    const b = Uint8Array.from(data);
    const isKeys = b[0] === 0xaa && b[1] === H.CMD.SET_KEYS;
    if (isKeys && Date.now() < this.busyUntil) {
      this.log.push([b[1], b[3] | (b[4] << 8)]); // arrived, was not taken, was not answered
      return;
    }
    if (isKeys) this.busyUntil = Date.now() + this.serviceMs;
    return super.sendReport(id, data);
  }
}

/** A keyboard that answers every page but only keeps a table that comes whole (the same as the Snake test's). */
class WholeTableKeyboard extends H.SimKeyboard {
  async sendReport(id, data) {
    const b = Uint8Array.from(data);
    if (b[0] === 0xaa && b[1] === H.CMD.SET_KEYS) {
      const off = b[3] | (b[4] << 8);
      this.log.push([b[1], off]);
      if (off === 0) this._stage = { got: 0, bytes: new Uint8Array(this.keys.length) };
      if (this._stage) {
        this._stage.bytes.set(b.subarray(8, 8 + b[2]), off);
        this._stage.got += b[2];
        if (b[6] === 1) {
          if (this._stage.got === this.keys.length) this.keys.set(this._stage.bytes);
          this._stage = null;
        }
      }
      const reply = b.slice();
      reply[0] = 0x55;
      setTimeout(() => this._l.forEach((fn) => fn({ reportId: 0, data: new DataView(reply.buffer) })), this.latencyMs);
      return;
    }
    return super.sendReport(id, data);
  }
}

/** Starts a stream, writes `n` pictures whose lit keys change on every picture, and says how long each took. */
async function runPictures(s, n, width = 16) {
  assert.ok((await s.liveStart()).ok);
  const times = [];
  for (let i = 0; i < n; i++) {
    // a bar that moves: the keys of a different part of the table change on every picture
    const map = new Map();
    for (let k = 0; k < width; k++) map.set((i * 9 + k * 7) % 126, [0, 184, 184]);
    const t0 = Date.now();
    const r = await s.liveFrame(map);
    assert.ok(r.ok, r.error);
    times.push(Date.now() - t0);
  }
  return times;
}
const mean = (a) => a.reduce((x, y) => x + y, 0) / a.length;

test('a picture of several pages goes out back to back: it costs one round trip, not one per page', async () => {
  const fast = new H.SimKeyboard({ frame: 64, latencyMs: 18 });
  const slow = new H.SimKeyboard({ frame: 64, latencyMs: 18 });
  const a = session(fast);
  const b = session(slow, { liveBurst: false });
  try {
    await a.scan();
    await b.scan();
    const burst = await runPictures(a, 12);
    const acked = await runPictures(b, 12);
    const st = a.liveStats();
    assert.equal(st.mode, 'burst');
    assert.equal(st.fellBack, null);
    assert.ok(st.pagesPerPicture >= 3, `the test pictures touch several pages (${st.pagesPerPicture})`);
    assert.equal(b.liveStats().mode, 'acked');
    // skip the first picture of each run: it also reads the table back once to check the pages were kept
    const mb = mean(burst.slice(2));
    const ma = mean(acked.slice(2));
    assert.ok(mb < ma * 0.6, `back to back ${mb.toFixed(0)} ms a picture against ${ma.toFixed(0)} ms with an answer per page`);
    assert.ok(mb < 18 * 2.5, `about one round trip (${mb.toFixed(0)} ms)`);
  } finally {
    await a.disconnect();
    await b.disconnect();
  }
});

test('the keyboard holds exactly what was drawn, page by page, when the pages come back to back', async () => {
  const sim = new H.SimKeyboard({ frame: 64, latencyMs: 4 });
  const s = session(sim);
  try {
    await s.scan();
    assert.ok((await s.liveStart()).ok);
    let want = null;
    for (let i = 0; i < 25; i++) {
      want = new Map();
      for (let k = 0; k < 20; k++) want.set((i * 11 + k * 5) % 126, [(i * 10) % 256, 100, 200 - i]);
      assert.ok((await s.liveFrame(want)).ok);
    }
    assert.deepEqual(Array.from(sim.keys), Array.from(H.keyTable(want)), 'the table on the keyboard is the last picture, byte for byte');
    assert.equal(s.liveStats().mode, 'burst');
  } finally {
    await s.disconnect();
  }
});

test('every frame of a burst is one the whole-table write sends too, in order, with only the last marked last', async () => {
  const sim = new H.SimKeyboard({ frame: 64, latencyMs: 2 });
  const s = session(sim);
  try {
    await s.scan();
    assert.ok((await s.liveStart()).ok);
    const frames = [];
    const real = sim.sendReport.bind(sim);
    sim.sendReport = (id, data) => {
      if (data[1] === H.CMD.SET_KEYS) frames.push(Uint8Array.from(data));
      return real(id, data);
    };
    assert.ok((await s.liveFrame(colorsOf(1))).ok); // the first picture also checks the pages by reading them back
    const before = frames.length;
    const map = new Map([[2, [255, 0, 0]], [75, [0, 255, 0]], [110, [0, 0, 255]]]);
    assert.ok((await s.liveFrame(map)).ok);
    const sent = frames.slice(before);
    const offs = sent.map((f) => f[3] | (f[4] << 8));
    assert.deepEqual(offs, [...offs].sort((x, y) => x - y), 'ascending offsets, so the last page is the last frame');
    assert.deepEqual(sent.map((f) => f[6]), sent.map((_, i) => (i === sent.length - 1 ? 1 : 0)));
    assert.equal(offs[offs.length - 1], 504);
    const whole = H.writeFrames(H.CMD.SET_KEYS, H.keyTable(map), 64);
    for (const f of sent) assert.ok(whole.some((g) => g.every((v, i) => v === f[i])), 'same page, same offset, same length as the whole-table write');
  } finally {
    await s.disconnect();
  }
});

test('a keyboard that cannot take frames back to back is noticed, goes back to one answer per page, and loses nothing', async () => {
  const sim = new BusyKeyboard({ frame: 64, latencyMs: 3, serviceMs: 12 });
  const s = session(sim, { waitMs: 60 });
  try {
    await s.scan();
    assert.ok((await s.liveStart()).ok);
    // the first picture is the page check (acknowledged pages); then pictures that touch several pages each
    let want = null;
    for (let i = 0; i < 14; i++) {
      want = new Map();
      for (let k = 0; k < 20; k++) want.set((i * 17 + k * 6) % 126, [0, 150, 150]);
      const r = await s.liveFrame(want);
      if (!r.ok) continue; // a picture may fail once; the next one is a whole table
    }
    const st = s.liveStats();
    assert.equal(st.mode, 'acked', 'it went back to acknowledging every page');
    assert.match(st.fellBack || '', /did not answer|not kept/);
    const last = await s.liveFrame(colorsOf(30, [10, 200, 10]));
    assert.ok(last.ok, last.error);
    assert.deepEqual(Array.from(sim.keys), Array.from(H.keyTable(colorsOf(30, [10, 200, 10]))), 'nothing was left behind');
  } finally {
    await s.disconnect();
  }
});

test('pages that were answered but not kept: back to acknowledged pages first, and to whole tables if that is no better', async () => {
  const sim = new WholeTableKeyboard({ frame: 64, latencyMs: 2 });
  const s = session(sim);
  try {
    await s.scan();
    assert.ok((await s.liveStart()).ok);
    const live = s._live;
    for (let i = 0; i < 6; i++) assert.ok((await s.liveFrame(colorsOf(4 + i * 5))).ok);
    assert.equal(live.burst, false);
    assert.equal(live.partial, false, 'whole tables from then on');
    assert.equal(s.liveStats().mode, 'whole tables');
    assert.deepEqual(litKeys(sim), Array.from({ length: 29 }, (_, i) => i), 'and the keyboard shows the last picture');
  } finally {
    await s.disconnect();
  }
});

test('a link that failed is an error, not a keyboard that cannot take bursts', async () => {
  const sim = new H.SimKeyboard({ frame: 64, latencyMs: 2 });
  const s = session(sim);
  try {
    await s.scan();
    assert.ok((await s.liveStart()).ok);
    assert.ok((await s.liveFrame(colorsOf(3))).ok);
    const live = s._live;
    sim.sendReport = async () => {
      throw new Error('device gone');
    };
    const r = await s.liveFrame(colorsOf(60));
    assert.equal(r.ok, false);
    assert.equal(live.burst, true, 'burst stays on: the cable is the problem, not the burst');
    assert.equal(live.prev, null, 'what the keyboard holds is not known: the next picture is a whole table');
  } finally {
    await s.disconnect();
  }
});

test('the 2.4G dongle keeps one answer per page, and so does the option that turns bursts off', async () => {
  const dongle = new H.SimKeyboard({ frame: 32, latencyMs: 3 });
  const a = session(dongle);
  const cable = new H.SimKeyboard({ frame: 64, latencyMs: 3 });
  const b = session(cable, { liveBurst: false });
  try {
    await a.scan();
    await b.scan();
    await runPictures(a, 4);
    await runPictures(b, 4);
    assert.equal(a.liveStats().link, 'dongle');
    assert.equal(a.liveStats().mode, 'acked');
    assert.equal(b.liveStats().mode, 'acked');
  } finally {
    await a.disconnect();
    await b.disconnect();
  }
});

test('liveStats is null before any stream, counts pictures, pages and time while one runs, and keeps the last one for the report', async () => {
  const sim = new H.SimKeyboard({ frame: 64, latencyMs: 2 });
  const s = session(sim);
  try {
    await s.scan();
    assert.equal(s.liveStats(), null);
    await runPictures(s, 6);
    const st = s.liveStats();
    assert.equal(st.link, 'cable');
    assert.equal(st.pictures, 6);
    assert.equal(st.failed, 0);
    assert.equal(st.running, true);
    assert.ok(st.pagesPerPicture >= 1 && st.msPerPicture > 0 && st.maxMs >= st.msPerPicture);
    await s.liveStop({ restore: false });
    const done = s.liveStats();
    assert.equal(done.running, false, 'the numbers of the stream that ended stay for the report');
    assert.equal(done.pictures, 6);
  } finally {
    await s.disconnect();
  }
});

test('an unchanged picture still sends nothing, and a stream that ends takes nothing more from the queue', async () => {
  const sim = new H.SimKeyboard({ frame: 64, latencyMs: 2 });
  const s = session(sim);
  try {
    await s.scan();
    assert.ok((await s.liveStart()).ok);
    assert.ok((await s.liveFrame(colorsOf(10))).ok);
    const n = setKeyFrames(sim);
    const same = await s.liveFrame(colorsOf(10));
    assert.ok(same.ok && same.skipped);
    assert.equal(setKeyFrames(sim), n);
    const pending = s.liveFrame(colorsOf(50));
    await s.liveStop({ restore: false });
    await pending;
    await wait(20);
    const after = setKeyFrames(sim);
    await wait(30);
    assert.equal(setKeyFrames(sim), after, 'nothing of the stream lands later');
  } finally {
    await s.disconnect();
  }
});
