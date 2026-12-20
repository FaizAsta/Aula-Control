'use strict';

/*
 * GIF lighting, the page side (js/gif-fx.js). The page, the browser's GIF decoder, the files the desktop app keeps and the keyboards are
 * small stand-ins: what is checked is the order of things (the GIF is read first, the keyboard is switched over once, frames stream, Stop
 * puts the lighting back), that the list of GIFs is kept and remembered, that a file that is not a GIF never gets in, that only one of
 * Music rhythm / Screen sync / GIF lighting owns the keyboard, and that the card sits where the other effect cards do.
 */

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const P = require('../src/js/protocol.js');
const L = require('../src/js/layout.js');
const enc = require('../src/js/gifenc.js');
const { wait } = require('./fake-hid.js');

const root = path.join(__dirname, '..');
const read = (f) => fs.readFileSync(path.join(root, f), 'utf8');
const musicCore = read('src/js/music-core.js');
const screenCore = read('src/js/screen-core.js');
const gifCore = read('src/js/gif-core.js');
const fxCode = read('src/js/gif-fx.js');

L.use('f75');

// ---- a tiny page
class FakeEl {
  constructor(doc, tag) {
    this.doc = doc;
    this.tag = tag;
    this.children = [];
    this.attrs = {};
    this.listeners = {};
    this.dataset = {};
    this.style = { props: {}, setProperty(k, v) { this.props[k] = v; } };
    this.hidden = false;
    this.disabled = false;
    this.value = '';
    this.files = [];
    this.className = '';
    this.parentNode = null;
    this._text = '';
    this.width = 320;
    this.height = 120;
    this.clicks = 0;
    const self = this;
    this.classList = {
      contains: (c) => self.className.split(/\s+/).includes(c),
      toggle(c, on) {
        const set = new Set(self.className.split(/\s+/).filter(Boolean));
        if (on === undefined ? !set.has(c) : on) set.add(c);
        else set.delete(c);
        self.className = [...set].join(' ');
      },
    };
  }
  get textContent() { return this._text; }
  set textContent(v) { this._text = String(v); if (v === '') this.children.length = 0; }
  get nextElementSibling() { const p = this.parentNode; return p ? p.children[p.children.indexOf(this) + 1] || null : null; }
  setAttribute(k, v) {
    this.attrs[k] = String(v);
    if (k === 'id') this.doc.byId.set(String(v), this);
    if (k === 'value') this.value = String(v);
    if (k === 'width') this.width = Number(v);
    if (k === 'height') this.height = Number(v);
  }
  getAttribute(k) { return this.attrs[k] ?? null; }
  addEventListener(t, fn) { (this.listeners[t] ||= []).push(fn); }
  fire(t, ev = {}) { for (const fn of this.listeners[t] || []) fn({ preventDefault() {}, ...ev }); }
  append(...n) { for (const c of n) { c.parentNode = this; this.children.push(c); } }
  prepend(...n) { for (const c of n) c.parentNode = this; this.children.unshift(...n); }
  after(...n) { const p = this.parentNode; for (const c of n) c.parentNode = p; p.children.splice(p.children.indexOf(this) + 1, 0, ...n); }
  remove() { if (this.parentNode) this.parentNode.children = this.parentNode.children.filter((c) => c !== this); }
  click() { this.clicks++; }
  getContext() { return this.doc.ctx(this); }
  toDataURL() { return 'data:image/jpeg;base64,AAAA'; }
  find(pred, out = []) {
    if (pred(this)) out.push(this);
    for (const c of this.children) c.find(pred, out);
    return out;
  }
}

function makeDocument() {
  const doc = { byId: new Map(), documentElement: { dir: 'ltr' }, previews: 0, thumbs: 0 };
  doc.ctx = () => {
    // one fake 2d surface for every canvas: drawImage takes the colour of the decoded picture, getImageData hands it back
    let cur = [0, 0, 0, 0];
    return {
      imageSmoothingQuality: '',
      fillStyle: '',
      clearRect() { cur = [0, 0, 0, 0]; },
      fillRect() { doc.previews++; },
      drawImage(img) { if (img && img.rgb) cur = [...img.rgb, 255]; else doc.thumbs++; },
      putImageData() {},
      getImageData: (x, y, w, h) => {
        const a = new Uint8ClampedArray(w * h * 4);
        for (let i = 0; i < a.length; i += 4) a.set(cur, i);
        return { data: a, width: w, height: h };
      },
      createLinearGradient: () => ({ addColorStop() {} }),
      beginPath() {}, moveTo() {}, lineTo() {}, closePath() {}, fill() {},
    };
  };
  doc.createElement = (tag) => new FakeEl(doc, tag);
  doc.getElementById = (id) => doc.byId.get(id) || null;
  doc.body = new FakeEl(doc, 'body');
  const block = doc.createElement('div');
  const grid = doc.createElement('div');
  grid.setAttribute('id', 'effects');
  const list = doc.createElement('div');
  list.className = 'effects fx-custom-list';
  block.append(grid, list);
  const group = doc.createElement('div');
  group.className = 'group';
  const bright = doc.createElement('div');
  bright.setAttribute('id', 'cardBright');
  group.append(bright);
  doc.group = group;
  return doc;
}

// ---- GIFs, files and the decoder
const COLOURS = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 0]];

function makeGif(delays, w = 4, h = 2) {
  const frames = delays.map((ms, i) => {
    const rgba = new Uint8ClampedArray(w * h * 4);
    for (let p = 0; p < w * h; p++) rgba.set([...COLOURS[i % COLOURS.length], 255], p * 4);
    return { rgba, ms };
  });
  return enc.encode(frames, { width: w, height: h });
}

/** A File the way a file input or a drop gives it. */
function fileOf(name, bytes) {
  return { name, size: bytes.length, arrayBuffer: async () => bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) };
}

/** ImageDecoder stand-in: picture i is COLOURS[i % 4], and the delays are the ones in the file (gifenc wrote them). */
function makeDecoderClass(log) {
  return class FakeImageDecoder {
    constructor(init) {
      assert.equal(init.type, 'image/gif');
      const b = new Uint8Array(init.data);
      this.n = 0;
      // count the pictures like a decoder would: image descriptors (0x2c) are found by the core's own scan
      this.n = require('../src/js/gif-core.js').readDelays(b).length;
      this.tracks = { ready: Promise.resolve(), selectedTrack: { frameCount: this.n } };
      this.completed = Promise.resolve();
      log.decoders++;
    }
    async decode({ frameIndex }) {
      log.decoded++;
      return { image: { displayWidth: 4, displayHeight: 2, duration: 100000, rgb: COLOURS[frameIndex % COLOURS.length], close() {} } };
    }
    close() {
      log.closed++;
    }
  };
}

/** The desktop app's file store, in memory. */
function makeStore() {
  const files = new Map();
  const log = { saved: [], read: [], removed: [], tidied: [] };
  let n = 0;
  return {
    files,
    log,
    api: {
      save: async (bytes) => {
        const name = `gif-${1767000000000 + n++}.gif`;
        files.set(name, Uint8Array.from(bytes));
        log.saved.push(name);
        return { ok: true, name };
      },
      read: async (name) => {
        log.read.push(name);
        return files.has(name) ? { ok: true, data: files.get(name) } : { ok: false, error: 'That GIF is gone.' };
      },
      remove: async (name) => {
        log.removed.push(name);
        files.delete(name);
        return true;
      },
      tidy: async (keep) => {
        log.tidied.push(keep);
        return [];
      },
    },
  };
}

function cableSession() {
  const log = { direct: [] };
  const handlers = {};
  const s = {
    status: 'ready',
    ready: true,
    mode: 'wired',
    cur: { colors: new Uint8Array(P.WIRE.colors.size) },
    transport: { kind: 'feature', writeDirect: async (b) => log.direct.push(Uint8Array.from(b)) },
    on: (ev, fn) => ((handlers[ev] ||= []).push(fn), () => (handlers[ev] = handlers[ev].filter((f) => f !== fn))),
    emit: (ev) => (handlers[ev] || []).slice().forEach((f) => f()),
  };
  return { s, log };
}

function keyedSession(extra = {}) {
  const calls = [];
  const handlers = {};
  const s = {
    present: true,
    demo: false,
    liveAck: true,
    liveKind: null,
    liveStreaming: false,
    on: (ev, fn) => ((handlers[ev] ||= []).push(fn), () => (handlers[ev] = handlers[ev].filter((f) => f !== fn))),
    emit: (ev) => (handlers[ev] || []).slice().forEach((f) => f()),
    liveStart: async () => (calls.push('start'), (s.liveKind = 'keys'), { ok: true }),
    liveFrame: async (colors) => (calls.push({ frame: new Map([...colors].map(([k, v]) => [k, Array.from(v)])) }), { ok: true }), // the page reuses one map for every frame: copied here
    liveStop: async (o) => (calls.push({ stop: o }), (s.liveKind = null), { ok: true }),
    ...extra,
  };
  return { s, calls };
}

const lib = (names) => names.map((name, i) => ({ name, label: `Fire ${i}`, w: 4, h: 2, n: 2, ms: 200, thumb: '' }));

function loadPage({ session, memory = {}, keyed = null, cf = null, store = makeStore(), desktop = true, music = null, screen = null }) {
  const doc = makeDocument();
  const views = [];
  const seen = { on: true };
  const added = [];
  const mem = { ...memory };
  const dlog = { decoders: 0, decoded: 0, closed: 0 };
  const sandbox = {
    console, setTimeout, clearTimeout, performance, Uint8Array, Uint8ClampedArray, Float32Array, Float64Array, ArrayBuffer, Math, Date, Number, Object, Array, String, JSON, Error, Promise, Map, Set, RegExp,
    AulaProtocol: P,
    AulaLayout: L,
    ImageDecoder: makeDecoderClass(dlog),
    ImageData: class { constructor(d, w, h) { this.data = d; this.width = w; this.height = h; } },
    localStorage: { getItem: () => null, setItem() {} },
    document: doc,
    confirm: () => true,
  };
  sandbox.window = sandbox;
  sandbox.addEventListener = () => {};
  sandbox.aulaHost = { loadMemory: () => mem, setMemory: (k, v) => { mem[k] = v; } };
  if (desktop) sandbox.aulaHost.gifs = store.api;
  sandbox.AulaCustomFx = cf || { add: (e) => (added.push(e), true) };
  if (cf) cf.add = (e) => (added.push(e), true);
  sandbox.aulaApp = {
    session,
    view: { setState: (s) => views.push(s) },
    shown: () => seen.on,
    max: keyed ? { active: () => true, family: () => keyed.kind, session: () => keyed.s, render() {} } : { active: () => false },
  };
  if (keyed) sandbox.AulaHe = keyed.api;
  if (music) sandbox.AulaMusicFx = music;
  if (screen) sandbox.AulaScreenFx = screen;
  vm.createContext(sandbox);
  vm.runInContext(musicCore, sandbox);
  vm.runInContext(screenCore, sandbox);
  vm.runInContext(gifCore, sandbox);
  vm.runInContext(fxCode, sandbox);
  const get = (id) => doc.getElementById(id);
  return {
    sandbox, doc, views, seen, added, mem, store, dlog, fx: sandbox.AulaGifFx, effect: added[0],
    note: () => get('gifNote').textContent,
    go: () => get('gifGo'),
    items: () => get('gifPanel').find((e) => /\bgif-item\b/.test(e.className)),
    saved: () => JSON.parse(mem['aula.gifFx'] || 'null'),
  };
}

/** Values made inside the fake page are of its own realm: compared as plain data. */
const plain = (v) => JSON.parse(JSON.stringify(v));

const SMOOTH0 = { 'aula.gifFx': JSON.stringify({ smooth: 0 }) };

// ------------------------------------------------------------------ registration

test('index.html loads the stylesheet and the scripts in the right order, and the effect is registered once', () => {
  const html = read('src/index.html');
  assert.match(html, /href="css\/gif-fx\.css"/);
  const core = html.indexOf('js/gif-core.js');
  const fx = html.indexOf('js/gif-fx.js');
  assert.ok(core > html.indexOf('js/screen-core.js') && core > html.indexOf('js/music-core.js'), 'GIF lighting borrows the engine of Screen sync');
  assert.ok(fx > core && fx > html.indexOf('js/app.js') && fx > html.indexOf('js/custom-fx.js'), 'core, then glue, after app.js (the glue reads window.aulaApp)');
  assert.ok(fs.existsSync(path.join(root, 'src/css/gif-fx.css')));
  assert.doesNotMatch(read('src/js/gif-fx.js'), /innerHTML|localStorage\.setItem\(['"]aula\.(keep|backup)/, 'no markup from strings, no writes into the app\'s own settings');
  const { s } = cableSession();
  const page = loadPage({ session: s });
  assert.equal(page.added.length, 1);
  assert.equal(page.effect.id, 'gif-light');
  assert.equal(page.effect.name, 'GIF lighting');
});

test('the controls are a card in the right-hand column, hidden until the picture is chosen, and the stock cards give way', () => {
  const { s } = cableSession();
  let source = 'custom';
  let picked = null;
  const watchers = { source: [], pick: [] };
  const cf = { source: () => source, picked: () => picked, onSource: (f) => watchers.source.push(f), onPick: (f) => watchers.pick.push(f) };
  const page = loadPage({ session: s, cf });
  const panel = page.doc.getElementById('gifPanel');
  assert.ok(panel);
  assert.equal(panel.parentNode, page.doc.group);
  assert.equal(page.doc.group.children[0], panel, 'first card of that column');
  for (const id of ['gifFit', 'gifSpeed', 'gifBright', 'gifSat', 'gifSmooth', 'gifGo', 'gifNote', 'gifFile']) assert.ok(page.doc.getElementById(id), id);
  assert.equal(panel.hidden, true, 'nothing until the picture is chosen');
  picked = 'gif-light';
  watchers.pick.forEach((f) => f(picked));
  assert.equal(panel.hidden, false);
  assert.equal(page.doc.group.classList.contains('is-giffx'), true, 'the stock cards are tucked away (css)');
  picked = 'screen-sync';
  watchers.pick.forEach((f) => f(picked));
  assert.equal(panel.hidden, true, 'another custom effect was picked: this card goes');
  assert.equal(page.doc.group.classList.contains('is-giffx'), false);
  picked = 'gif-light';
  source = 'stock';
  watchers.source.forEach((f) => f(source));
  assert.equal(panel.hidden, true, 'Stock: the card goes');
});

test('the stylesheet puts the stock cards away only while the card is showing, and the Max / HE page is wired to it', () => {
  const css = read('src/css/gif-fx.css');
  assert.match(css, /\.group\.is-giffx\s*>\s*:is\(#cardBright, #cardSpeed, #cardColor\)\s*\{\s*display:\s*none/);
  assert.match(css, /#mxApplyField/);
  assert.doesNotMatch(read('src/js/app.js'), /gifPanel|is-giffx|AulaGifFx/, 'app.js has no hook');
  const ui = read('src/js/max-ui.js');
  assert.match(ui, /AulaGifFx\.attach\(controlsGroup\)/);
  assert.match(ui, /AulaGifFx\.detach\(\)/);
  assert.match(ui, /AulaGifFx\.paint\(\)/);
  // each of the three live effects ends the others
  assert.match(read('src/js/music-fx.js'), /AulaGifFx/);
  assert.match(read('src/js/screen-fx.js'), /AulaGifFx/);
});

test('the desktop app can keep the GIFs: the page bridge, the main process and the build all know the store', () => {
  assert.match(read('preload.js'), /gifs:\s*\{[\s\S]*host:gif-save[\s\S]*host:gif-read[\s\S]*host:gif-remove[\s\S]*host:gif-tidy/);
  const main = read('main.js');
  for (const ch of ['host:gif-save', 'host:gif-read', 'host:gif-remove', 'host:gif-tidy']) assert.match(main, new RegExp(`ipcMain\\.handle\\('${ch}'`));
  assert.match(read('package.json'), /"gifstore\.js"/);
});

// ------------------------------------------------------------------ the list

test('with no GIF yet Start is off and the card says what to do', () => {
  const { s } = cableSession();
  const page = loadPage({ session: s });
  assert.equal(page.go().disabled, true);
  assert.match(page.note(), /No GIF yet/);
  assert.equal(page.items().length, 0);
});

test('adding a GIF reads it first, keeps a copy, lists it with its size and picks it', async () => {
  const { s, log } = cableSession();
  const page = loadPage({ session: s, memory: SMOOTH0 });
  const bytes = makeGif([100, 100]);
  assert.equal(await page.fx.add([fileOf('C:\\gifs\\Fire place.GIF', bytes)]), true);
  assert.equal(page.store.log.saved.length, 1, 'a copy is kept by the desktop app');
  assert.deepEqual(Array.from(page.store.files.get(page.store.log.saved[0])), Array.from(bytes));
  const items = page.items();
  assert.equal(items.length, 1);
  assert.equal(items[0].dataset.name, page.store.log.saved[0]);
  assert.equal(page.fx.library()[0].label, 'Fire place');
  assert.equal(page.fx.library()[0].n, 2);
  assert.equal(page.fx.library()[0].ms, 200);
  assert.equal(page.fx.library()[0].w, 4);
  assert.match(page.fx.library()[0].thumb, /^data:image\/jpeg;base64,/);
  assert.equal(page.dlog.closed, page.dlog.decoders, 'every decoder is closed');
  assert.equal(log.direct.length, 0, 'adding a GIF alone does not touch the keyboard');
  assert.equal(page.fx.running(), false);
  // and it is remembered, as text, under one key
  assert.equal(typeof page.mem['aula.gifFx'], 'string');
  const saved = page.saved();
  assert.equal(saved.picked, page.store.log.saved[0]);
  assert.equal(saved.lib.length, 1);
  assert.equal(saved.lib[0].label, 'Fire place');
});

test('a file that is not a GIF never gets in, and the card says so', async () => {
  const { s, log } = cableSession();
  const page = loadPage({ session: s });
  assert.equal(await page.fx.add([fileOf('photo.gif', Uint8Array.from(Buffer.from('\x89PNG\r\n\x1a\nnot a gif')))]), false);
  assert.equal(page.fx.library().length, 0);
  assert.equal(page.store.log.saved.length, 0, 'nothing is kept');
  assert.match(page.note(), /photo: could not be read: this is not a GIF file/);
  assert.equal(page.doc.getElementById('gifNote').dataset.bad, 'true');
  assert.equal(log.direct.length, 0);
});

test('a file that is too big is refused before it is read', async () => {
  const { s } = cableSession();
  const page = loadPage({ session: s });
  let readIt = false;
  const big = { name: 'huge.gif', size: 101 * 1024 * 1024, arrayBuffer: async () => ((readIt = true), new ArrayBuffer(8)) };
  assert.equal(await page.fx.add([big]), false);
  assert.equal(readIt, false);
  assert.match(page.note(), /most is 100 MB/);
});

test('several files at once: the good ones are added, the bad one is told about, the last good one is picked', async () => {
  const { s } = cableSession();
  const page = loadPage({ session: s });
  const ok1 = fileOf('one.gif', makeGif([100, 100]));
  const bad = fileOf('two.gif', Uint8Array.from([1, 2, 3, 4, 5, 6, 7, 8]));
  const ok2 = fileOf('three.gif', makeGif([50, 50, 50]));
  assert.equal(await page.fx.add([ok1, bad, ok2]), true);
  assert.deepEqual(plain(page.fx.library().map((x) => x.label)), ['three', 'one'], 'newest first');
  assert.equal(page.saved().picked, page.fx.library()[0].name);
  assert.match(page.note(), /two: could not be read/);
});

test('the list holds at most 24 GIFs', async () => {
  const { s } = cableSession();
  const names = Array.from({ length: 24 }, (_, i) => `gif-${1767000000000 + 100 + i}.gif`);
  const page = loadPage({ session: s, memory: { 'aula.gifFx': JSON.stringify({ lib: lib(names), picked: names[0] }) } });
  assert.equal(page.fx.library().length, 24);
  assert.equal(await page.fx.add([fileOf('more.gif', makeGif([100, 100]))]), false);
  assert.equal(page.fx.library().length, 24);
  assert.match(page.note(), /list is full/);
});

test('removing a GIF takes its copy off the disk and out of the list', async () => {
  const { s } = cableSession();
  const page = loadPage({ session: s });
  await page.fx.add([fileOf('a.gif', makeGif([100, 100]))]);
  await page.fx.add([fileOf('b.gif', makeGif([100, 100]))]);
  const [b, a] = page.fx.library().map((x) => x.name);
  assert.equal(await page.fx.remove(a), true);
  assert.deepEqual(plain(page.store.log.removed), [a]);
  assert.equal(page.store.files.has(a), false);
  assert.deepEqual(plain(page.fx.library().map((x) => x.name)), [b]);
  assert.deepEqual(plain(page.saved().lib.map((x) => x.name)), [b]);
  assert.equal(await page.fx.remove(a), false, 'a second time there is nothing to remove');
});

test('the list is remembered across a restart and the files are read back by name; stale names and bad entries are dropped', async () => {
  const { s } = cableSession();
  const first = loadPage({ session: s });
  await first.fx.add([fileOf('keep.gif', makeGif([100, 100]))]);
  const memory = { 'aula.gifFx': first.mem['aula.gifFx'] };
  const second = loadPage({ session: cableSession().s, memory, store: first.store });
  assert.deepEqual(plain(second.fx.library().map((x) => x.label)), ['keep']);
  assert.equal(second.items().length, 1, 'the list is drawn at once, from the saved thumbnails');

  const dirty = { 'aula.gifFx': JSON.stringify({ lib: [{ name: '../../etc/passwd', label: 'x' }, { name: 'gif-1767000000000.gif', label: 'ok', thumb: 'javascript:alert(1)' }, 5, null], picked: '../nope', speed: 99, smooth: 'x', fit: 'sideways' }) };
  const third = loadPage({ session: cableSession().s, memory: dirty });
  assert.deepEqual(plain(third.fx.library().map((x) => x.name)), ['gif-1767000000000.gif']);
  assert.equal(third.fx.library()[0].thumb, '', 'a thumbnail that is not an image address is dropped');
  const set = third.fx.settings();
  assert.equal(set.picked, 'gif-1767000000000.gif');
  assert.equal(set.speed, 4, 'held to the limit');
  assert.equal(set.smooth, 1, 'a bad number falls back to the default');
  assert.equal(set.fit, 'fill');
});

test('in a plain browser tab the list lasts until the page closes and nothing is written into the app\'s files', async () => {
  const { s } = cableSession();
  const page = loadPage({ session: s, desktop: false });
  assert.equal(await page.fx.add([fileOf('tab.gif', makeGif([100, 100]))]), true);
  assert.equal(page.fx.library().length, 1);
  assert.equal(page.store.log.saved.length, 0);
  // the list is not written to the remembered data (the GIF itself would be lost on a reload)
  const again = loadPage({ session: cableSession().s, desktop: false, memory: { 'aula.gifFx': page.mem['aula.gifFx'] } });
  assert.equal(again.fx.library().length, 0);
});

test('files dropped on the card are added like chosen ones, and other drags are left alone', async () => {
  const { s } = cableSession();
  const page = loadPage({ session: s });
  const panel = page.doc.getElementById('gifPanel');
  let prevented = 0;
  panel.fire('dragover', { dataTransfer: { types: ['text/plain'] }, preventDefault: () => prevented++ });
  assert.equal(prevented, 0, 'text is not ours');
  panel.fire('dragover', { dataTransfer: { types: ['Files'] }, preventDefault: () => prevented++ });
  assert.equal(prevented, 1);
  assert.equal(panel.classList.contains('is-drop'), true);
  panel.fire('dragleave');
  assert.equal(panel.classList.contains('is-drop'), false);
  panel.fire('drop', { dataTransfer: { types: ['Files'], files: [fileOf('drop.gif', makeGif([100, 100]))] }, preventDefault: () => prevented++ });
  await wait(60);
  assert.equal(page.fx.library().length, 1);
  assert.equal(page.fx.library()[0].label, 'drop');
});

test('the + tile opens the file chooser, and a chosen file goes through the same door', async () => {
  const { s } = cableSession();
  const page = loadPage({ session: s });
  const add = page.doc.getElementById('gifPanel').find((e) => /\bgif-add\b/.test(e.className))[0];
  assert.ok(add);
  add.fire('click');
  assert.equal(page.doc.getElementById('gifFile').clicks, 1);
  const input = page.doc.getElementById('gifFile');
  input.files = [fileOf('chosen.gif', makeGif([100, 100]))];
  input.fire('change');
  await wait(60);
  assert.equal(page.fx.library()[0].label, 'chosen');
});

// ------------------------------------------------------------------ playing on an F75

test('choosing the picture with a GIF in the list reads it, switches nothing over twice, and streams the GIF to the cable keyboard; Stop ends it', async () => {
  const { s, log } = cableSession();
  const page = loadPage({ session: s, memory: SMOOTH0 });
  await page.fx.add([fileOf('flash.gif', makeGif([100, 100]))]);
  assert.equal(page.fx.running(), false);
  assert.equal(await page.fx.start(), true);
  assert.equal(page.fx.running(), true);
  assert.equal(page.go().textContent, 'Stop');
  assert.match(page.note(), /Playing flash/);
  await wait(450); // a little more than two turns of the 200 ms loop
  assert.ok(log.direct.length >= 5, `${log.direct.length} frames written`);
  const firstLight = log.direct.map((f) => Array.from(f.slice(0, 3)).join(','));
  assert.ok(firstLight.includes('255,0,0'), 'the first picture (red) was sent');
  assert.ok(firstLight.includes('0,255,0'), 'and the second (green)');
  assert.ok(page.views.length > 0, 'the keyboard picture on the page follows too');
  assert.ok(page.doc.previews > 0, 'and the small picture in the card');

  await page.fx.stop();
  assert.equal(page.fx.running(), false);
  assert.equal(page.go().textContent, 'Start');
  const written = log.direct.length;
  await wait(120);
  assert.equal(log.direct.length, written, 'nothing is written after Stop');
  assert.equal(page.dlog.closed, page.dlog.decoders);
});

test('the tile picks and plays: select() starts the GIF that is picked, and says so when there is none', async () => {
  const { s, log } = cableSession();
  const page = loadPage({ session: s, memory: SMOOTH0 });
  page.effect.select();
  await wait(30);
  assert.equal(page.fx.running(), false);
  assert.match(page.note(), /Add a GIF first|No GIF yet/);
  assert.equal(log.direct.length, 0);

  await page.fx.add([fileOf('go.gif', makeGif([100, 100]))]);
  await wait(250); // the add started it, because the picture is the chosen effect
  assert.equal(page.fx.running(), true, 'a GIF that is added while the picture is chosen starts at once');
  assert.ok(log.direct.length > 0);
  await page.fx.stop();
});

test('after a restart the GIF is read back from its copy when it starts', async () => {
  const first = loadPage({ session: cableSession().s });
  await first.fx.add([fileOf('again.gif', makeGif([100, 100]))]);
  const { s, log } = cableSession();
  const memory = { 'aula.gifFx': JSON.stringify({ ...first.saved(), smooth: 0 }) };
  const page = loadPage({ session: s, memory, store: first.store });
  assert.deepEqual(plain(page.store.log.read), []);
  assert.equal(await page.fx.start(), true);
  assert.equal(page.store.log.read.length, 1, 'the copy was asked for by its name');
  await wait(200);
  assert.ok(log.direct.length > 0);
  await page.fx.stop();
});

test('a copy that is gone: the card says so and the keyboard is not touched', async () => {
  const { s, log } = cableSession();
  const name = 'gif-1767000000000.gif';
  const page = loadPage({ session: s, memory: { 'aula.gifFx': JSON.stringify({ lib: lib([name]), picked: name }) } });
  assert.equal(await page.fx.start(), false);
  assert.equal(page.fx.running(), false);
  assert.match(page.note(), /That GIF is gone/);
  assert.equal(log.direct.length, 0);
  assert.equal(page.go().textContent, 'Start');
});

test('picking another GIF while one plays swaps it without stopping the stream', async () => {
  const { s, log } = cableSession();
  const page = loadPage({ session: s, memory: SMOOTH0 });
  await page.fx.add([fileOf('first.gif', makeGif([100, 100]))]);
  await page.fx.add([fileOf('second.gif', makeGif([100, 100, 100]))]); // blue is the third picture
  const [second, first] = page.fx.library().map((x) => x.name);
  await page.fx.start();
  assert.equal(page.fx.running(), true);
  await page.fx.pick(first);
  assert.equal(page.fx.running(), true, 'still running');
  assert.equal(page.saved().picked, first);
  await wait(300);
  const lights = log.direct.map((f) => Array.from(f.slice(0, 3)).join(','));
  assert.ok(lights.includes('255,0,0'));
  await page.fx.pick(second);
  await wait(450);
  const later = log.direct.slice(-6).map((f) => Array.from(f.slice(0, 3)).join(','));
  assert.ok(later.some((l) => l === '0,0,255') || log.direct.some((f) => f[2] === 255), 'the second GIF has a blue picture the first never had');
  await page.fx.stop();
});

test('removing the GIF that plays stops the stream and says why', async () => {
  const { s, log } = cableSession();
  const page = loadPage({ session: s, memory: SMOOTH0 });
  await page.fx.add([fileOf('only.gif', makeGif([100, 100]))]);
  await page.fx.start();
  const [name] = page.fx.library().map((x) => x.name);
  await page.fx.remove(name);
  assert.equal(page.fx.running(), false);
  assert.match(page.note(), /only was removed, so GIF lighting stopped/);
  const written = log.direct.length;
  await wait(100);
  assert.equal(log.direct.length, written);
});

test('the keyboard going away stops it', async () => {
  const { s } = cableSession();
  const page = loadPage({ session: s, memory: SMOOTH0 });
  await page.fx.add([fileOf('gone.gif', makeGif([100, 100]))]);
  await page.fx.start();
  s.ready = false;
  s.emit('status');
  await wait(60);
  assert.equal(page.fx.running(), false);
  assert.match(page.note(), /keyboard went away/);
});

test('without a connected keyboard it does not start and says what to do', async () => {
  const page = loadPage({ session: { status: 'idle', on: () => () => {} } });
  await page.fx.add([fileOf('x.gif', makeGif([100, 100]))]);
  assert.equal(await page.fx.start(), false);
  assert.match(page.note(), /Connect the keyboard first/);
});

test('a Music rhythm error text is not shown under GIF lighting\'s name', async () => {
  const { s } = cableSession();
  s.mode = 'bluetooth';
  const page = loadPage({ session: s });
  await page.fx.add([fileOf('x.gif', makeGif([100, 100]))]);
  assert.equal(await page.fx.start(), false);
  assert.doesNotMatch(page.note(), /Music rhythm/);
  assert.match(page.note(), /GIF lighting needs the keyboard on the USB-C cable/);
});

// ------------------------------------------------------------------ the three live effects share the keyboard

test('starting GIF lighting ends Music rhythm and Screen sync first, putting their lighting back', async () => {
  const { s } = cableSession();
  const order = [];
  const music = { running: () => true, state: {}, stop: async (o) => order.push(['music', o]) };
  const screen = { running: () => false, state: { starting: true }, stop: async (o) => order.push(['screen', o]) };
  const page = loadPage({ session: s, music, screen });
  await page.fx.add([fileOf('x.gif', makeGif([100, 100]))]);
  assert.equal(await page.fx.start(), true);
  assert.deepEqual(plain(order), [['music', { restore: true }], ['screen', { restore: true }]]);
  await page.fx.stop();
});

// ------------------------------------------------------------------ the F75 HE and F75 Max

test('on an F75 HE the keyboard is switched over once, every frame is a key table, and Stop writes the old lighting back', async () => {
  const { s, calls } = keyedSession();
  const he = {
    GRID: { w: 16, h: 6 },
    keyLayout: () => [
      { led: 0, x: 0, y: 0, w: 1, h: 1 },
      { led: 1, x: 8, y: 0, w: 1, h: 1 },
      { led: 2, x: 15, y: 5, w: 1, h: 1 },
    ],
  };
  const page = loadPage({ session: cableSession().s, keyed: { s, kind: 'he', api: he, calls }, memory: SMOOTH0 });
  await page.fx.add([fileOf('he.gif', makeGif([100, 100]))]);
  assert.equal(await page.fx.start(), true);
  await wait(300);
  assert.equal(calls[0], 'start', 'switched over first, once');
  assert.equal(calls.filter((c) => c === 'start').length, 1);
  const frames = calls.filter((c) => c && c.frame);
  assert.ok(frames.length >= 3, `${frames.length} frames`);
  const lit = frames.map((f) => Array.from(f.frame.get(0) || []).join(','));
  assert.ok(lit.includes('255,0,0') && lit.includes('0,255,0'), `key 0 saw both pictures: ${[...new Set(lit)]}`);
  assert.equal(typeof page.fx.paint(), 'function', 'the keyboard picture is drawn from what was sent');
  await page.fx.stop();
  assert.equal(page.fx.paint(), null);
  const stop = calls.find((c) => c && c.stop);
  assert.ok(stop && stop.stop.restore === true, 'the old lighting goes back');
  assert.equal(calls.filter((c) => c && c.stop).length, 1);
});

test('on a real F75 HE the first start asks, and a no leaves the keyboard alone', async () => {
  const { s, calls } = keyedSession({ liveAck: false });
  const he = { GRID: { w: 16, h: 6 }, keyLayout: () => [{ led: 0, x: 0, y: 0, w: 1, h: 1 }] };
  const page = loadPage({ session: cableSession().s, keyed: { s, kind: 'he', api: he, calls } });
  let asked = 0;
  page.sandbox.confirm = () => (asked++, false);
  await page.fx.add([fileOf('he.gif', makeGif([100, 100]))]);
  assert.equal(await page.fx.start(), false);
  assert.equal(asked, 1);
  assert.deepEqual(calls, []);
  assert.equal(page.note(), 'Not started.');
});

// ------------------------------------------------------------------ settings

test('the settings are remembered and held to their limits', async () => {
  const { s } = cableSession();
  const page = loadPage({ session: s });
  const fit = page.doc.getElementById('gifFit');
  fit.value = 'fit';
  fit.fire('change');
  assert.equal(page.saved().fit, 'fit');
  const speed = page.doc.getElementById('gifSpeed');
  speed.value = '1'; // two to the power of 1
  speed.fire('input');
  assert.equal(page.saved().speed, 2);
  speed.value = '-2';
  speed.fire('input');
  assert.equal(page.saved().speed, 0.25);
  const bright = page.doc.getElementById('gifBright');
  bright.value = '40';
  bright.fire('input');
  assert.equal(page.saved().bright, 40);
  fit.value = 'nonsense';
  fit.fire('change');
  assert.equal(page.saved().fit, 'fill', 'a bad choice falls back');
  assert.equal(page.fx.settings().speed, 0.25);
});

test('the GIF files the list no longer has are tidied up a few seconds after the start (desktop app only)', async () => {
  const names = ['gif-1767000000000.gif', 'gif-1767000000001.gif'];
  const store = makeStore();
  const page = loadPage({ session: cableSession().s, store, memory: { 'aula.gifFx': JSON.stringify({ lib: lib(names), picked: names[0] }) } });
  assert.ok(page.fx);
  await wait(5200);
  assert.deepEqual(plain(store.log.tidied), [names]);
});
