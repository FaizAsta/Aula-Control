'use strict';

/*
 * Screen sync, the page side (js/screen-fx.js). The page, the screen capture and the keyboards are small stand-ins: what is checked is the
 * order of things (the screen is opened first, the keyboard is switched over once, frames stream, Stop puts the lighting back), what
 * is asked of the system (the picture of the screen, never sound), and that the card sits where the other effect cards do.
 */

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const P = require('../src/js/protocol.js');
const L = require('../src/js/layout.js');
const { wait } = require('./fake-hid.js');

const root = path.join(__dirname, '..');
const read = (f) => fs.readFileSync(path.join(root, f), 'utf8');
const musicCore = read('src/js/music-core.js');
const screenCore = read('src/js/screen-core.js');
const fxCode = read('src/js/screen-fx.js');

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
    this.className = '';
    this.parentNode = null;
    this._text = '';
    this.width = 320;
    this.height = 120;
    this.removed = false;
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
  remove() { this.removed = true; if (this.parentNode) this.parentNode.children = this.parentNode.children.filter((c) => c !== this); }
  getContext() { return this.doc.ctx(this); }
  focus() {}
}

function makeDocument(pic) {
  const doc = { byId: new Map(), documentElement: { dir: 'ltr' }, grabs: 0, previews: 0 };
  doc.ctx = (canvas) => {
    // the small canvas the screen is shrunk onto: drawImage, then getImageData gives the picture the test wants the keys to see
    if (canvas.attrs.width === '96') {
      return {
        imageSmoothingQuality: '',
        drawImage() { doc.grabs++; },
        getImageData: (x, y, w, h) => ({ data: pic.current(w, h) }),
      };
    }
    return { clearRect() {}, fillRect() { doc.previews++; }, fillStyle: '' };
  };
  doc.createElement = (tag) => {
    const e = new FakeEl(doc, tag);
    if (tag === 'video') Object.assign(e, { play: async () => {}, readyState: 4, videoWidth: 1920, videoHeight: 1080, srcObject: null });
    return e;
  };
  doc.getElementById = (id) => doc.byId.get(id) || null;
  doc.body = new FakeEl(doc, 'body');
  const block = doc.createElement('div');
  const grid = doc.createElement('div');
  grid.setAttribute('id', 'effects');
  const list = doc.createElement('div');
  list.className = 'effects fx-custom-list';
  block.append(grid, list);
  doc.block = block;
  const group = doc.createElement('div');
  group.className = 'group';
  const bright = doc.createElement('div');
  bright.setAttribute('id', 'cardBright');
  group.append(bright);
  doc.group = group;
  return doc;
}

/** A picture of the screen: every pixel one colour (the test changes `color`). */
function solidPicture(color = [255, 0, 0]) {
  const pic = {
    color,
    current(w, h) {
      const data = new Uint8ClampedArray(w * h * 4);
      for (let i = 0; i < w * h; i++) {
        data[i * 4] = pic.color[0];
        data[i * 4 + 1] = pic.color[1];
        data[i * 4 + 2] = pic.color[2];
        data[i * 4 + 3] = 255;
      }
      return data;
    },
  };
  return pic;
}

/** The F75 on the USB-C cable, as far as Screen sync looks at it. */
function cableSession() {
  const log = { direct: [], live: [] };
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

/** The F75 HE (or Max) session, as far as Screen sync looks at it. */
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
    liveFrame: async (colors) => (calls.push({ frame: colors }), { ok: true }),
    liveStop: async (o) => (calls.push({ stop: o }), (s.liveKind = null), { ok: true }),
    ...extra,
  };
  return { s, calls };
}

function loadPage({ session, memory = {}, keyed = null, cf = null, picture = solidPicture(), screen = {}, music = null }) {
  const doc = makeDocument(picture);
  const views = [];
  const seen = { on: true };
  const added = [];
  const mem = { ...memory };
  const media = { asked: [], opened: 0, stopped: 0, ended: [], fail: null };
  const makeStream = (constraints) => {
    const mk = (kind) => ({ kind, stop() { media.stopped++; }, addEventListener(ev, fn) { if (ev === 'ended') media.ended.push(fn); } });
    const video = [mk('video')];
    const audio = constraints && constraints.audio ? [mk('audio')] : [];
    return { getAudioTracks: () => audio, getVideoTracks: () => video, getTracks: () => [...video, ...audio], removeTrack() {} };
  };
  const sandbox = {
    console, setTimeout, clearTimeout, performance, Uint8Array, Uint8ClampedArray, Float32Array, Math, Date, Number, Object, Array, String, JSON, Error, Promise, Map,
    AulaProtocol: P,
    AulaLayout: L,
    navigator: {
      userAgent: 'Windows',
      mediaDevices: {
        getDisplayMedia: async (c) => {
          media.asked.push(c);
          if (media.fail) throw media.fail;
          media.opened++;
          return makeStream(c);
        },
      },
    },
    localStorage: { getItem: () => null, setItem() {} },
    document: doc,
  };
  sandbox.window = sandbox;
  sandbox.addEventListener = () => {};
  sandbox.aulaHost = { loadMemory: () => mem, setMemory: (k, v) => { mem[k] = v; } };
  sandbox.AulaCustomFx = cf || { add: (e) => (added.push(e), true) };
  if (cf) cf.add = (e) => (added.push(e), true);
  sandbox.aulaApp = {
    session,
    view: { setState: (s) => views.push(s) },
    shown: () => seen.on,
    max: keyed
      ? { active: () => true, family: () => keyed.kind, session: () => keyed.s, render() {} }
      : { active: () => false },
  };
  if (keyed) sandbox.AulaHe = keyed.api;
  if (music) sandbox.AulaMusicFx = music;
  Object.assign(sandbox, screen);
  vm.createContext(sandbox);
  vm.runInContext(musicCore, sandbox);
  vm.runInContext(screenCore, sandbox);
  vm.runInContext(fxCode, sandbox);
  return { sandbox, doc, views, seen, added, mem, media, picture, fx: sandbox.AulaScreenFx, effect: added[0], note: () => doc.getElementById('screenNote').textContent };
}

// ------------------------------------------------------------------ registration

test('index.html loads the stylesheet and the scripts in the right order, and the effect is registered once', async () => {
  const html = read('src/index.html');
  assert.match(html, /href="css\/screen-fx\.css"/);
  const core = html.indexOf('js/screen-core.js');
  const fx = html.indexOf('js/screen-fx.js');
  assert.ok(html.indexOf('js/music-core.js') < core, 'Screen sync borrows the keyboard helpers of Music rhythm');
  assert.ok(core > html.indexOf('js/app.js') && fx > core, 'core, then glue, after app.js (the glue reads window.aulaApp)');
  assert.ok(html.indexOf('js/protocol.js') < core && html.indexOf('js/custom-fx.js') < fx);
  assert.ok(fs.existsSync(path.join(root, 'src/css/screen-fx.css')));
  assert.doesNotMatch(read('src/js/screen-fx.js'), /innerHTML|localStorage\.setItem\(['"]aula\.(keep|backup)/, 'no markup from strings, no writes into the app\'s own settings');
  const { s } = cableSession();
  const page = loadPage({ session: s });
  assert.equal(page.added.length, 1);
  assert.equal(page.effect.id, 'screen-sync');
  assert.equal(page.effect.name, 'Screen sync');
});

test('the controls are a card in the right-hand column, hidden until the picture is chosen, and the stock cards give way', () => {
  const { s } = cableSession();
  let source = 'custom';
  let picked = null;
  const watchers = { source: [], pick: [] };
  const cf = { source: () => source, picked: () => picked, onSource: (f) => watchers.source.push(f), onPick: (f) => watchers.pick.push(f) };
  const page = loadPage({ session: s, cf });
  const panel = page.doc.getElementById('screenPanel');
  assert.ok(panel);
  assert.equal(panel.parentNode, page.doc.group);
  assert.equal(page.doc.group.children[0], panel, 'first card of that column');
  for (const id of ['screenMode', 'screenBright', 'screenSat', 'screenSmooth', 'screenGo', 'screenNote']) assert.ok(page.doc.getElementById(id), id);
  assert.equal(panel.hidden, true, 'nothing until the picture is chosen');
  picked = 'screen-sync';
  watchers.pick.forEach((f) => f(picked));
  assert.equal(panel.hidden, false);
  assert.equal(page.doc.group.classList.contains('is-screenfx'), true, 'the stock cards are tucked away (css)');
  picked = 'music-rhythm'; // another custom effect
  watchers.pick.forEach((f) => f(picked));
  assert.equal(panel.hidden, true, 'another custom effect was picked: this card goes');
  assert.equal(page.doc.group.classList.contains('is-screenfx'), false);
  picked = 'screen-sync';
  source = 'stock';
  watchers.source.forEach((f) => f(source));
  assert.equal(panel.hidden, true, 'Stock: the card goes');
});

test('the stylesheet puts the stock cards away only while the card is showing, and the app has a hook for nothing else', () => {
  const css = read('src/css/screen-fx.css');
  assert.match(css, /\.group\.is-screenfx\s*>\s*:is\(#cardBright, #cardSpeed, #cardColor\)\s*\{\s*display:\s*none/);
  assert.match(css, /#mxApplyField/);
  assert.doesNotMatch(read('src/js/app.js'), /screenPanel|is-screenfx|AulaScreenFx/, 'app.js has no hook');
  const ui = read('src/js/max-ui.js');
  assert.match(ui, /AulaScreenFx\.attach\(controlsGroup\)/);
  assert.match(ui, /AulaScreenFx\.detach\(\)/);
  assert.match(ui, /AulaScreenFx\.paint\(\)/);
  assert.match(read('src/js/custom-fx.js'), /picked: \(\) => picked/);
});

// ------------------------------------------------------------------ the whole round trip on an F75

test('Start asks for the picture of the screen only, streams its colours to the cable keyboard, and Stop lets the screen go', async () => {
  const { s, log } = cableSession();
  const page = loadPage({ session: s, picture: solidPicture([255, 0, 0]), memory: { 'aula.screen': { smooth: 0 } } }); // Smoothness 0: the keys follow at once
  assert.equal(await page.fx.start(), true);
  assert.equal(page.media.asked.length, 1);
  assert.equal(page.media.asked[0].audio, false, 'no sound is asked for');
  assert.ok(page.media.asked[0].video, 'the picture is');
  assert.equal(page.doc.body.children.filter((c) => c.tag === 'video').length, 1, 'the capture is held in a hidden video');
  await wait(200);
  assert.ok(log.direct.length >= 3, `${log.direct.length} frames written`);
  const frame = log.direct[log.direct.length - 1];
  assert.equal(frame.length, P.WIRE.colors.size);
  // a red screen: every lit key is red (255, 0, 0), light 0 included
  assert.deepEqual(Array.from(frame.slice(0, 3)), [255, 0, 0]);
  assert.equal(page.doc.getElementById('screenGo').textContent, 'Stop');
  assert.match(page.note(), /Following the screen/);
  assert.ok(page.views.length > 0, 'the keyboard picture on the page follows too');

  page.picture.color = [0, 0, 255]; // the screen changes
  await wait(250);
  assert.deepEqual(Array.from(log.direct[log.direct.length - 1].slice(0, 3)), [0, 0, 255], 'and so do the keys');

  await page.fx.stop();
  assert.equal(page.fx.running(), false);
  assert.ok(page.media.stopped >= 1, 'the capture was stopped');
  assert.equal(page.doc.body.children.filter((c) => c.tag === 'video').length, 0, 'the hidden video is gone');
  const written = log.direct.length;
  await wait(120);
  assert.equal(log.direct.length, written, 'nothing is written after Stop');
  assert.equal(page.doc.getElementById('screenGo').textContent, 'Start');
});

test('a window nobody can see still feeds the keyboard but draws nothing', async () => {
  const { s, log } = cableSession();
  const page = loadPage({ session: s });
  page.seen.on = false;
  await page.fx.start();
  await wait(150);
  assert.ok(log.direct.length > 0, 'the keyboard is still fed');
  assert.equal(page.views.length, 0, 'the page draws nothing');
  assert.equal(page.doc.previews, 0);
  await page.fx.stop();
});

test('when the system refuses the screen, the keyboard has not been touched and the card says why', async () => {
  const { s, log } = cableSession();
  const page = loadPage({ session: s });
  page.media.fail = Object.assign(new Error('x'), { name: 'NotAllowedError' });
  assert.equal(await page.fx.start(), false);
  assert.equal(page.fx.running(), false);
  assert.equal(log.direct.length, 0);
  assert.match(page.note(), /did not allow the app to see the screen/);
  assert.equal(page.doc.getElementById('screenNote').dataset.bad, 'true');
  assert.equal(page.doc.getElementById('screenGo').textContent, 'Start');
});

test('it will not start without a keyboard on the cable or dongle, and says so', async () => {
  const { s } = cableSession();
  s.status = 'closed';
  const page = loadPage({ session: s });
  assert.equal(await page.fx.start(), false);
  assert.equal(page.media.opened, 0, 'the screen is not even asked for');
  assert.match(page.note(), /Connect the keyboard first/);
});

test('when the screen capture ends on its own, the stream stops with a note', async () => {
  const { s } = cableSession();
  const page = loadPage({ session: s });
  await page.fx.start();
  page.media.ended.forEach((f) => f());
  await wait(50);
  assert.equal(page.fx.running(), false);
  assert.match(page.note(), /screen capture ended/);
});

test('when the keyboard goes away, the stream stops with a note', async () => {
  const { s } = cableSession();
  const page = loadPage({ session: s });
  await page.fx.start();
  s.ready = false;
  s.emit('status');
  await wait(50);
  assert.equal(page.fx.running(), false);
  assert.match(page.note(), /keyboard went away/);
});

test('Screen sync ends Music rhythm first (its lighting is put back), then starts', async () => {
  const { s } = cableSession();
  const order = [];
  let running = true;
  const music = { running: () => running, state: {}, stop: async (o) => (order.push({ musicStop: o }), (running = false)) };
  const page = loadPage({ session: s, music });
  const real = page.sandbox.navigator.mediaDevices.getDisplayMedia;
  page.sandbox.navigator.mediaDevices.getDisplayMedia = async (c) => (order.push('screen'), real(c));
  await page.fx.start();
  assert.deepEqual(JSON.parse(JSON.stringify(order)), [{ musicStop: { restore: true } }, 'screen']);
  await page.fx.stop();
});

test('Music rhythm ends Screen sync when it starts (the other way round)', () => {
  const code = read('src/js/music-fx.js');
  assert.match(code, /async function stopScreen\(\)/);
  assert.match(code, /await stopScreen\(\);/);
  assert.match(code, /window\.AulaScreenFx/);
  assert.match(code, /restore: true/);
});

// ------------------------------------------------------------------ the F75 HE (written key by key)

const HE_KEYS = [
  { led: 0, x: 0, y: 0, w: 1, h: 1 },
  { led: 1, x: 1, y: 0, w: 1, h: 1 },
  { led: 2, x: 2, y: 0, w: 1, h: 1 },
];
const heApi = { GRID: { w: 3, h: 1 }, keyLayout: () => HE_KEYS };

test('F75 HE: the keyboard is switched over once, frames go to liveFrame as one colour per light, Stop puts the lighting back', async () => {
  const { s: unused } = cableSession();
  const he = keyedSession();
  const page = loadPage({ session: unused, keyed: { kind: 'he', s: he.s, api: heApi }, picture: solidPicture([0, 255, 0]) });
  assert.equal(await page.fx.start(), true);
  await wait(200);
  await page.fx.stop();
  assert.equal(he.calls[0], 'start', 'the keyboard is switched over before the first frame');
  assert.equal(he.calls.filter((c) => c === 'start').length, 1);
  const frames = he.calls.filter((c) => c && c.frame);
  assert.ok(frames.length >= 2, `${frames.length} frames`);
  const f = frames[0].frame;
  assert.ok(f instanceof page.sandbox.Map || typeof f.get === 'function', 'a map of light number -> colour (the form the key tables take)');
  assert.ok(f.get(0)[1] >= 240 && f.get(0)[0] === 0 && f.get(0)[2] === 0, 'a green screen is green on every light (rounded to 8 while the table is written page by page)');
  assert.equal(f.size, 3);
  const last = he.calls[he.calls.length - 1];
  assert.deepEqual(JSON.parse(JSON.stringify(last)), { stop: { restore: true } });
  assert.equal(he.s.liveKind, null);
  assert.equal(page.fx.paint(), null, 'the keyboard picture goes back to the keyboard\'s own lighting');
});

test('F75 HE: while it runs the Max / HE picture is drawn from what was sent (paint)', async () => {
  const { s: unused } = cableSession();
  const he = keyedSession();
  const page = loadPage({ session: unused, keyed: { kind: 'he', s: he.s, api: heApi }, picture: solidPicture([0, 0, 255]) });
  await page.fx.start();
  await wait(150);
  const paint = page.fx.paint();
  assert.equal(typeof paint, 'function');
  const c = paint({ led: 1 });
  assert.ok(c && c[2] >= 240 && c[0] === 0 && c[1] === 0);
  assert.equal(paint({ led: 77 }), null, 'a key the keyboard was not given is not drawn');
  await page.fx.stop();
});

test('F75 HE: a refused start leaves the screen closed again, and a first run on a real keyboard asks first', async () => {
  const { s: unused } = cableSession();
  const bad = keyedSession({ liveStart: async () => ({ ok: false, error: 'The keyboard did not answer.' }) });
  const page = loadPage({ session: unused, keyed: { kind: 'he', s: bad.s, api: heApi } });
  assert.equal(await page.fx.start(), false);
  assert.match(page.note(), /did not answer/);
  assert.ok(page.media.stopped >= 1, 'the screen capture was let go again');

  const asked = [];
  const ask = keyedSession({ liveAck: false });
  const page2 = loadPage({ session: unused, keyed: { kind: 'he', s: ask.s, api: heApi }, screen: { confirm: (t) => (asked.push(t), false) } });
  assert.equal(await page2.fx.start(), false);
  assert.equal(asked.length, 1);
  assert.match(asked[0], /Screen sync on the F75 HE is drawn by this app/);
  assert.equal(page2.media.opened, 0, 'the person said no: the screen was never opened');
  assert.equal(ask.calls.length, 0, 'and the keyboard was not touched');
});

// ------------------------------------------------------------------ saved choices

test('the choices are saved, and rubbish in the saved file falls back to the defaults', () => {
  const { s } = cableSession();
  const page = loadPage({ session: s });
  assert.deepEqual(JSON.parse(JSON.stringify(page.fx.settings())), { mode: 'zones', bright: 100, sat: 1.3, smooth: 3 });
  const bright = page.doc.getElementById('screenBright');
  bright.value = '40';
  bright.fire('input');
  const mode = page.doc.getElementById('screenMode');
  mode.value = 'average';
  mode.fire('change');
  assert.equal(page.mem['aula.screen'].bright, 40);
  assert.equal(page.mem['aula.screen'].mode, 'average');
  const again = loadPage({ session: s, memory: { 'aula.screen': { mode: 'average', bright: 40, sat: 2, smooth: 7 } } });
  assert.deepEqual(JSON.parse(JSON.stringify(again.fx.settings())), { mode: 'average', bright: 40, sat: 2, smooth: 7 });
  const junk = loadPage({ session: s, memory: { 'aula.screen': { mode: 'sideways', bright: 'lots', sat: null, smooth: 99 } } });
  assert.deepEqual(JSON.parse(JSON.stringify(junk.fx.settings())), { mode: 'zones', bright: 100, sat: 1.3, smooth: 10 });
});

// ------------------------------------------------------------------ the app side

test('main.js hands the screen to the app\'s own window only: the picture without sound anywhere, sound only on Windows', () => {
  const main = read('main.js');
  assert.match(main, /permission === 'display-capture' && isOwnPage\(wc\)/);
  assert.match(main, /frame !== win\.webContents\.mainFrame/, 'only the main window\'s own page');
  assert.match(main, /request\.audioRequested !== false/, 'it knows whether sound was asked for');
  assert.match(main, /wantsSound && process\.platform !== 'win32'/, 'a request for sound anywhere but Windows is refused');
  assert.match(main, /callback\(wantsSound \? \{ video, audio: 'loopback' \} : \{ video \}\)/, 'Screen sync gets no sound track');
  assert.match(main, /getPrimaryDisplay\(\)/, 'the main screen is the one followed');
  assert.match(main, /typeof ses\.setDisplayMediaRequestHandler === 'function'/);
});
