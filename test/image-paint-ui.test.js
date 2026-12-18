'use strict';

/*
 * Image paint, the page part (js/image-paint-ui.js): the empty box under the Colour columns is the one way to choose a picture.
 * There is no browser here, so a very small made-up page stands in: just enough elements, events and attributes for the script.
 */

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

class El {
  constructor(tag) {
    this.tagName = tag.toUpperCase();
    this.children = [];
    this.attrs = {};
    this.listeners = {};
    this.style = { setProperty() {} };
    this.dataset = {};
    this.className = '';
    this.disabled = false;
    const cls = new Set();
    this.classList = { add: (c) => cls.add(c), remove: (c) => cls.delete(c), contains: (c) => cls.has(c) };
    this._text = '';
  }
  append(...nodes) { this.children.push(...nodes); }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  getAttribute(k) { return k in this.attrs ? this.attrs[k] : null; }
  removeAttribute(k) { delete this.attrs[k]; }
  addEventListener(t, fn) { (this.listeners[t] = this.listeners[t] || []).push(fn); }
  click() { fire(this, 'click'); }
  getBoundingClientRect() { return { width: 100, height: 100 }; }
  getContext() {
    return { fillRect() {}, drawImage() {}, getImageData: (x, y, w, h) => ({ width: w, height: h, data: new Uint8ClampedArray(w * h * 4) }) };
  }
  get textContent() { return this._text + this.children.map((c) => c.textContent || '').join(''); }
  set textContent(v) { this._text = String(v); this.children = []; }
}
const fire = (el, type, extra = {}) => (el.listeners[type] || []).forEach((fn) => fn({ type, target: el, preventDefault() {}, ...extra }));
const all = (el, out = []) => (out.push(el), el.children.forEach((c) => c instanceof El && all(c, out)), out);

function page() {
  const IP = require('../src/js/image-paint.js');
  const ctx = {
    window: { AulaImagePaint: IP },
    document: { createElement: (t) => new El(t), createElementNS: (ns, t) => new El(t) },
    requestAnimationFrame: (fn) => fn(),
    createImageBitmap: async () => ({ width: 200, height: 100, close() {} }),
    URL,
  };
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, '../src/js/image-paint-ui.js'), 'utf8'), ctx);
  const L = require('../src/js/layout.js');
  L.use('f75');
  const ed = ctx.window.AulaImagePaint.createEditor({ keys: () => L.KEYS, size: () => ({ w: L.WIDTH, h: L.HEIGHT }), toast() {} });
  const file = [...all(ed.controls), ...all(ed.stage)].find((e) => e.tagName === 'INPUT' && e.attrs.type === 'file');
  const opened = { n: 0 };
  file.click = () => opened.n++;
  return { ed, file, opened };
}
const picture = { name: 'cat.png', type: 'image/png', size: 1000 };

test('there is no separate Choose picture button: the column holds Fit frame, Remove and Saturation only', () => {
  const { ed } = page();
  const buttons = all(ed.controls).filter((e) => e.tagName === 'BUTTON').map((e) => e.textContent);
  assert.deepEqual(buttons, ['Fit frame', 'Remove']);
  assert.ok(!all(ed.controls).some((e) => e.textContent === 'Choose picture'));
  assert.ok(all(ed.stage).some((e) => e.textContent === 'Choose a picture, or drop one here.'));
  assert.ok(!all(ed.controls).some((e) => e.tagName === 'INPUT' && e.attrs.type === 'file'), 'the file input is part of the box now');
});

test('the empty box is the button: a click, Enter or Space on it opens the file picker', () => {
  const { ed, opened } = page();
  assert.equal(ed.stage.getAttribute('role'), 'button');
  assert.equal(ed.stage.getAttribute('tabindex'), '0');
  fire(ed.stage, 'click');
  assert.equal(opened.n, 1);
  fire(ed.stage, 'keydown', { key: 'Enter' });
  fire(ed.stage, 'keydown', { key: ' ' });
  assert.equal(opened.n, 3);
  fire(ed.stage, 'keydown', { key: 'a' });
  fire(ed.stage, 'keydown', { key: 'Enter', target: new El('div') }); // a key pressed inside, not on the box itself
  assert.equal(opened.n, 3);
});

test('a picture dropped on the box is loaded, and then the box is a canvas, not a button', async () => {
  const { ed, opened } = page();
  fire(ed.stage, 'drop', { dataTransfer: { files: [picture] } });
  await new Promise((r) => setTimeout(r, 20));
  assert.equal(ed.hasImage(), true);
  assert.equal(ed.stage.dataset.has, 'true');
  assert.equal(ed.stage.getAttribute('role'), null);
  assert.equal(ed.stage.getAttribute('tabindex'), null);
  fire(ed.stage, 'click');
  assert.equal(opened.n, 0, 'with a picture a click belongs to the frame, not to the picker');
});

test('Remove gives the box back as the button', async () => {
  const { ed, opened } = page();
  await ed.load(picture);
  assert.equal(ed.hasImage(), true);
  ed.clear();
  assert.equal(ed.stage.dataset.has, 'false');
  assert.equal(ed.stage.getAttribute('role'), 'button');
  fire(ed.stage, 'click');
  assert.equal(opened.n, 1);
});

test('while the keyboard is not ready the box does not open the picker', () => {
  const { ed, opened } = page();
  ed.setEnabled(false);
  assert.equal(ed.stage.dataset.enabled, 'false');
  assert.equal(ed.stage.getAttribute('tabindex'), null, 'not a tab stop while it does nothing');
  fire(ed.stage, 'click');
  fire(ed.stage, 'keydown', { key: 'Enter' });
  assert.equal(opened.n, 0);
  ed.setEnabled(true);
  assert.equal(ed.stage.dataset.enabled, 'true');
  assert.equal(ed.stage.getAttribute('tabindex'), '0');
  fire(ed.stage, 'click');
  assert.equal(opened.n, 1);
});
