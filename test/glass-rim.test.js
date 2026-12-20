// Customise > Rim thickness: the slider, and every place that draws the white rim following it.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const read = (f) => fs.readFileSync(path.join(__dirname, '..', f), 'utf8');

test('the Customise section has a Rim thickness slider from 0 to 300 %, 0 by default', () => {
  assert.match(read('src/index.html'), /id="gRim" data-glass-rim type="range" min="0" max="300" step="10" value="0"/);
});
test('both shaders draw no white rim at 0 and size it by the setting', () => {
  for (const f of ['src/js/glass-gpu.js', 'src/js/glass-engine27.js']) assert.match(read(f), /step\(0\.001, uRimK\)/);
});
test('the painted white rim layers follow --ag-rimk', () => {
  for (const f of ['src/css/glass.css', 'src/css/glass-normal.css', 'src/css/glass-engine27.css']) {
    for (const rule of read(f).match(/--ag-rim:[^;]*;/g)) {
      for (const layer of rule.split('\n')) if (/inset.*rgb\(255 255 255/.test(layer)) assert.match(layer, /var\(--ag-rimk, 1\)/, `${f}: ${layer}`);
    }
  }
});

test('the Default look: Transparency 35, Rim thickness 0, edge shape circle, Blur 2.5, Edge width 14, Refraction 60, Colour fringe 0', () => {
  const src = read('src/js/glass.js');
  assert.match(src, /const DEFAULT_TRANSPARENCY = 35;/);
  assert.match(src, /const DEFAULT_RIM = 0;/);
  assert.match(src, /const DEFAULTS = \{ blur: 2\.5, bezel: 14, amount: 60, chroma: 0 \};/);
  assert.match(src, /const DEFAULT_SHAPE = 'circle';/);
  assert.match(read('src/js/app.js'), /prefs\.glassRim = G\.DEFAULT_RIM;/);
});
