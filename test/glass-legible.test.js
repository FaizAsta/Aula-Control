// Liquid glass: legible text on clear glass. With Transparency near 100 (no tint left) or a strong picture Opacity, the words sit straight on the wallpaper,
// so they get a soft halo (css/glass-legible.css). The amount is --ag-leg, worked out in js/glass.js (legibility / syncLegible); at the usual look it is 0.
// glass.js needs a browser, so it is run here against a tiny fake page; the stylesheet, the page and app.js are checked from their source.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const src = (...p) => fs.readFileSync(path.join(__dirname, '..', 'src', ...p), 'utf8');

function loadGlass(saved, bgop) {
  const classes = new Set();
  const vars = new Map();
  if (bgop != null) vars.set('--ag-bgop', String(bgop));
  const root = {
    classList: { toggle: (c, on) => (on ? classes.add(c) : classes.delete(c)), contains: (c) => classes.has(c) },
    style: { setProperty: (k, v) => vars.set(k, v), removeProperty: (k) => vars.delete(k), getPropertyValue: (k) => vars.get(k) || '' },
  };
  const window = { aulaHost: null };
  const ctx = {
    window,
    document: { documentElement: root, readyState: 'complete', body: null, addEventListener() {} },
    localStorage: { getItem: () => (saved ? JSON.stringify(saved) : null) },
    ResizeObserver: class { observe() {} unobserve() {} },
    MutationObserver: class { observe() {} disconnect() {} },
    requestAnimationFrame: () => 0,
    setTimeout,
    clearTimeout,
  };
  vm.runInNewContext(src('js', 'glass.js'), ctx);
  return { G: window.AulaGlass, classes, vars };
}

const LIGHT = { blur: 2.5, bezel: 14, amount: 0, chroma: 0 };

test('legibility: the usual look needs no help; clear glass and a strong picture ask for more', () => {
  const { G } = loadGlass(null);
  assert.strictEqual(G.legibility(50, 0.5), 0, 'Transparency 50, Opacity 50%: nothing changes for anybody');
  assert.strictEqual(G.legibility(50, undefined), 0, 'no picture opacity known: the default');
  assert.strictEqual(G.legibility(0, 0.5), 0, 'solid glass hides the picture: no halo');
  assert.strictEqual(G.legibility(100, 0.5), 1, 'fully clear glass: the full halo');
  assert.strictEqual(G.legibility(75, 0.5), 0.5, 'half way to clear: half the halo');
  assert.strictEqual(G.legibility(50, 1), 0.6, 'a picture at full Opacity on the usual glass');
  assert.strictEqual(G.legibility(50, 0.3), 0, 'a faint picture needs nothing');
  assert.strictEqual(G.legibility(100, 1), 1, 'the larger of the two, not their sum');
  assert.strictEqual(G.legibility('x', 'y'), 0, 'nonsense is the default look');
  let last = -1;
  for (let t = 50; t <= 100; t += 5) {
    const v = G.legibility(t, 0.5);
    assert.ok(v >= last, `${t}: more transparent, never less help`);
    last = v;
  }
});

test('syncLegible: --ag-leg and the class ag-legible follow Transparency and the picture Opacity, only while the glass is on', () => {
  const usual = loadGlass({ style: 'glass', glass: LIGHT });
  assert.ok(!usual.vars.has('--ag-leg') && !usual.classes.has('ag-legible'), 'default: no variable, no class, the stylesheet costs nothing');
  const clear = loadGlass({ style: 'glass', glass: LIGHT, glassTransparency: 100 });
  assert.strictEqual(clear.vars.get('--ag-leg'), '1');
  assert.ok(clear.classes.has('ag-legible'));
  const { G, vars, classes } = loadGlass({ style: 'glass', glass: LIGHT });
  G.setTransparency(80);
  assert.strictEqual(vars.get('--ag-leg'), String(G.legibility(80, 0.5)), 'moving the slider updates it at once');
  assert.ok(classes.has('ag-legible'));
  G.setTransparency(50);
  assert.ok(!vars.has('--ag-leg') && !classes.has('ag-legible'), 'back to the usual look: gone again');
  vars.set('--ag-bgop', '1'); // app.js (paintOpacity) publishes the picture Opacity, then asks for a refresh
  G.syncLegible();
  assert.strictEqual(vars.get('--ag-leg'), '0.6');
  assert.ok(classes.has('ag-legible'));
  G.set(false);
  assert.ok(!vars.has('--ag-leg') && !classes.has('ag-legible'), 'Classic is untouched');
  G.set(true);
  assert.strictEqual(vars.get('--ag-leg'), '0.6', 'and it is back with the glass');
  const classic = loadGlass({ style: 'classic', glass: LIGHT, glassTransparency: 100 }, 1);
  assert.ok(!classic.vars.has('--ag-leg') && !classic.classes.has('ag-legible'), 'Classic never has it, whatever the settings');
});

test('glass-legible.css: a halo that grows with --ag-leg, opposite to the text colour, only over a picture or a frosted window', () => {
  const css = src('css', 'glass-legible.css');
  assert.ok(/html\.glass\.ag-legible:is\(\.has-picture, \.frost\)/.test(css), 'only while the glass is on, the class is set, and something is behind the glass');
  assert.ok(/--ag-halo: 0 0 0;/.test(css), 'dark halo for the light text of the dark theme');
  assert.ok(/\[data-theme="light"\][^{]*\{[^}]*--ag-halo: 255 255 255;/.test(css), 'light halo for the dark text of the light theme');
  for (const n of ['--ag-h1', '--ag-h2', '--ag-h3']) assert.ok(new RegExp(`${n}: calc\\(var\\(--ag-leg, 0\\) \\*`).test(css), `${n} scales with --ag-leg, so the halo fades in with no step`);
  assert.ok(/text-shadow: var\(--ag-text-halo\)/.test(css));
  assert.ok(/:is\(button, select, input, textarea\)[^{]*\{\s*text-shadow: inherit;/.test(css), 'buttons, dropdowns and inputs are asked to inherit it (the browser gives them none)');
  assert.ok(/svg\.ico\s*\{\s*filter: var\(--ag-icon-halo\)/.test(css), 'the line icons get the same halo');
  assert.ok(!/background-clip/.test(css) && !/color: transparent/.test(css), 'no gradient text in the scope; the start screens and the rainbow title are not touched');
  // the glass itself is not repainted: no backdrop, no background, no tint here
  assert.ok(!/backdrop-filter|background:|--ag-tint|--ag-solid/.test(css.replace(/\/\*[\s\S]*?\*\//g, '')), 'the glass keeps its look; only the words change');
});

test('the page loads the sheet after the other glass sheets; app.js tells glass.js the picture Opacity', () => {
  const page = src('index.html');
  const at = (n) => page.indexOf(`css/${n}.css`);
  assert.ok(at('glass-legible') > at('glass-g2') && at('glass-g2') > at('glass'), 'glass-legible.css loads after glass.css and glass-g2.css');
  assert.strictEqual(page.split('css/glass-legible.css').length - 1, 1, 'once');
  const app = src('js', 'app.js');
  assert.ok(/setProperty\('--ag-bgop', String\(op\)\)/.test(app), 'paintOpacity leaves the Opacity on <html>');
  assert.ok(/G\.syncLegible\(\)/.test(app), 'and asks for the halo to be worked out again');
});
