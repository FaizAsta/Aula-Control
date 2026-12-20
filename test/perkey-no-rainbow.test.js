'use strict';
// Per-key paint has no Rainbow: the Paint with control is Solid / Gradient / Image on every keyboard (the standard Per-key page in
// index.html + app.js, and the F75 Max's own copy of the card in max-ui.js). The Rainbow LIGHTING effect (mode 3) and the Multicolour
// swatch are different things and stay.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const read = (f) => fs.readFileSync(path.join(__dirname, '..', 'src', f), 'utf8');
const P = require('../src/js/protocol.js');

test('the standard Per-key page offers Solid, Gradient and Image only', () => {
  const html = read('index.html');
  const seg = html.match(/<div class="seg[^"]*" id="segPaint"[^>]*>([\s\S]*?)<\/div>/);
  assert.ok(seg, 'the Paint with control is there');
  const modes = [...seg[1].matchAll(/data-paint="([a-z]+)"/g)].map((m) => m[1]);
  assert.deepEqual(modes, ['solid', 'gradient', 'image']);
  assert.match(seg[0], /class="seg seg-3"/, 'three equal segments');
  assert.match(seg[0], /--n:3/, 'and the sliding highlight is sized for three');
  assert.ok(!/data-paint="rainbow"/.test(html));
});

test('app.js paints with solid, gradient or image, and an old saved Rainbow falls back to Solid', () => {
  const js = read('js/app.js');
  assert.match(js, /const PAINT_MODES = \['solid', 'gradient', 'image'\];/);
  assert.ok(!/rainbowAt|prefs\.paint === 'rainbow'|mode === 'rainbow'/.test(js), 'no rainbow paint left');
  // The whitelist is what migrates a saved value: anything not in PAINT_MODES becomes 'solid'.
  assert.match(js, /prefs\.paint = PAINT_MODES\.includes\(prefs\.paint\) \? prefs\.paint : 'solid';/);
});

test('the F75 Max Per-key card offers Solid, Gradient and Image only, and an old saved Rainbow falls back to Solid', () => {
  const js = read('js/max-ui.js');
  assert.match(js, /const PAINTS = \['solid', 'gradient', 'image'\];/);
  assert.match(js, /pseg\('mxPaintWith', 3, 'Paint with', \[\{ v: 'solid', label: 'Solid' \}, \{ v: 'gradient', label: 'Gradient' \}, \{ v: 'image', label: 'Image' \}\]/);
  assert.ok(!/pk\.paint === 'rainbow'|v: 'rainbow'/.test(js), 'no rainbow paint left');
  assert.match(js, /paint: PAINTS\.includes\(saved\.paint\) \? saved\.paint : 'solid'/);
});

test('the Per-key stylesheet has no Rainbow rules left', () => {
  const css = read('css/keys.css').replace(/\/\*[\s\S]*?\*\//g, '');
  assert.ok(!/rainbow/i.test(css));
});

test('the Rainbow lighting effect and the Multicolour swatch are untouched', () => {
  assert.equal(P.effectOf(3).name, 'Rainbow');
  assert.match(read('js/app.js'), /class: 'swatch rainbow'/);
  assert.match(read('js/max-ui.js'), /class: 'swatch rainbow'/);
});
