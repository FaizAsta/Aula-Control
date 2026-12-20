// Liquid glass > Glass engine (Original or iOS 27): the Original engine is every line of glass the app had before the choice existed, and iOS 27 is
// the Liquid Glass of iOS 27 (js/glass-engine27.js: the lens and the shader, css/glass-engine27.css: the paint).
// glass.js needs a browser, so it is run here against a tiny fake page; the shader, the stylesheet, the page and app.js are checked from their source.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const src = (...p) => fs.readFileSync(path.join(__dirname, '..', 'src', ...p), 'utf8');
const noComments = (css) => css.replace(/\/\*[\s\S]*?\*\//g, '');

// the selectors of a rule: split at the commas that are not inside :is( ) and the like
function topLevel(prelude) {
  const out = [];
  let depth = 0;
  let cur = '';
  for (const ch of prelude) {
    if (ch === '(') depth++;
    if (ch === ')') depth--;
    if (ch === ',' && depth === 0) {
      out.push(cur.trim());
      cur = '';
    } else cur += ch;
  }
  out.push(cur.trim());
  return out.filter(Boolean);
}

function loadEngine() {
  const window = {};
  vm.runInNewContext(src('js', 'glass-engine27.js'), { window });
  return window.AulaGlassEngine27;
}

// glass.js on a fake page that is just big enough to switch the glass on. `engine` is the engine file's export, or null for a page that lacks it.
function loadGlass(saved, engine = loadEngine()) {
  const classes = new Set();
  const vars = new Map();
  const root = {
    classList: { toggle: (c, on) => (on ? classes.add(c) : classes.delete(c)), contains: (c) => classes.has(c) },
    style: { setProperty: (k, v) => vars.set(k, v), removeProperty: (k) => vars.delete(k), getPropertyValue: (k) => vars.get(k) || '' },
  };
  const window = { aulaHost: null };
  const ctx = {
    window,
    document: {
      documentElement: root,
      readyState: 'complete',
      body: { append() {} },
      addEventListener() {},
      querySelectorAll: () => [],
      createElement: () => ({
        set innerHTML(_) {
          this.firstChild = { firstChild: { isConnected: true, append() {}, replaceChildren() {} } };
        },
      }),
    },
    localStorage: { getItem: () => (saved ? JSON.stringify(saved) : null) },
    ResizeObserver: class { observe() {} unobserve() {} },
    MutationObserver: class { observe() {} disconnect() {} },
    requestAnimationFrame: () => 0,
    setTimeout: (f, ms) => {
      const t = setTimeout(f, ms);
      if (t && t.unref) t.unref();
      return t;
    },
    clearTimeout,
  };
  if (engine) ctx.AulaGlassEngine27 = engine;
  vm.runInNewContext(src('js', 'glass.js'), ctx);
  return { G: window.AulaGlass, classes, vars };
}

// ---- the engine file

test('glass-engine27.js: the lens peaks at 1, is gone at the end of the bezel, and falls away smoothly after its peak', () => {
  const E = loadEngine();
  for (const curve of [2, 4]) {
    let peak = 0;
    let at = 0;
    for (let i = 0; i <= 4000; i++) {
      const v = E.lens(i / 4000, curve);
      assert.ok(Number.isFinite(v) && v >= 0, `finite and not negative at ${i / 4000} (curve ${curve})`);
      if (v > peak) {
        peak = v;
        at = i / 4000;
      }
    }
    assert.ok(Math.abs(peak - 1) < 0.002, `curve ${curve}: peak is 1 (${peak})`);
    assert.strictEqual(E.lens(1, curve), 0, 'nothing left at the end of the bezel');
    let last = peak;
    for (let t = at; t <= 1; t += 0.01) {
      const v = E.lens(t, curve);
      assert.ok(v <= last + 1e-9, `curve ${curve}: never rises again after the peak (t=${t})`);
      last = v;
    }
    assert.ok(E.lens(0.8, curve) < 0.12, `curve ${curve}: nearly gone well before the inside of a corner`);
  }
});

test('glass-engine27.js: the circle bends over a wider band than the squircle, and the squircle packs it against the rim', () => {
  const E = loadEngine();
  assert.ok(E.lens(0.3, 2) > E.lens(0.3, 4), 'at 30% in the circle still bends more');
  let atCircle = 0;
  let atSquircle = 0;
  let mc = 0;
  let ms = 0;
  for (let i = 0; i <= 2000; i++) {
    const t = i / 2000;
    if (E.lens(t, 2) > mc) [mc, atCircle] = [E.lens(t, 2), t];
    if (E.lens(t, 4) > ms) [ms, atSquircle] = [E.lens(t, 4), t];
  }
  assert.ok(atSquircle < atCircle, 'the squircle peaks closer to the rim');
  assert.strictEqual(E.lens(0.2), E.lens(0.2, 2), 'no curve given is the circle, the default edge');
});

test('glass-engine27.js: diffusion is a little more than the Blur setting, even at 0, and never more than the limit', () => {
  const E = loadEngine();
  assert.strictEqual(E.diffuse(0), 0.6, 'a clear glass still scatters a little');
  let last = -1;
  for (const b of [0, 0.5, 1, 2.5, 5, 9, 12, 14, 50]) {
    const d = E.diffuse(b);
    assert.ok(d >= b || d === E.LIMIT_BLUR, `never less than the setting (${b} -> ${d})`);
    assert.ok(d <= E.LIMIT_BLUR, 'never over the limit');
    assert.ok(d >= last, 'wider setting, wider diffusion');
    last = d;
  }
  for (const bad of [NaN, undefined, null, 'x', -5, Infinity]) assert.ok(Number.isFinite(E.diffuse(bad)) && E.diffuse(bad) >= 0, String(bad));
});

test('glass-engine27.js: the iOS 27 shader is the original shader with only the glass at one spot replaced', () => {
  const E = loadEngine();
  const original = ['#version 300 es', 'uniform float uBevel;', 'float backdrop() { return 1.0; }', 'vec3 shade(vec2 p, float depth, vec2 n) {', '  return vec3(0.0);', '}', 'float reach = max(uRimW + 0.5, SPEC_W);', 'void main() {', '}'].join('\n');
  const copy = original;
  const out = E.fragment(original);
  assert.strictEqual(original, copy, 'the original text is not touched');
  assert.ok(typeof out === 'string' && out.startsWith('#version 300 es'));
  assert.ok(out.includes('float lens27(float t)') && out.includes('uniform float uDark27') && out.includes('uniform float uHi27') && out.includes('uniform float uPanel27'));
  assert.ok(out.includes('vec3 shade(vec2 p, float depth, vec2 n) {') && !out.includes('return vec3(0.0);'), 'shade() is the new one');
  assert.ok(out.includes('SPEC27_REACH') && !out.includes('max(uRimW + 0.5, SPEC_W)'), 'the fast path starts below the ring and the glow');
  assert.ok(out.indexOf('float lens27') < out.indexOf('vec3 shade('), 'the lens is declared before shade() uses it');
  assert.ok(out.includes('void main() {'), 'main() is the original');
  // a text that is not in the shape it expects gives null (the original then keeps drawing), never half a shader
  for (const bad of [null, undefined, 3, '', 'void main() {}', original.replace('vec3 shade(vec2 p, float depth, vec2 n) {', 'vec3 shade2() {'), original.replace('max(uRimW + 0.5, SPEC_W)', 'x')]) assert.strictEqual(E.fragment(bad), null);
});

test('glass-engine27.js: the iOS 27 shader has the five things Apple changed (lens, diffusion, darkened edge, specular line and glow)', () => {
  const E = loadEngine();
  const out = E.fragment('uniform float uBevel;\nvec3 shade(vec2 p, float depth, vec2 n) {\n}\nmax(uRimW + 0.5, SPEC_W)\nvoid main() {');
  assert.ok(/asin\(sin\(t1\) \/ IOR27\)/.test(out), "Snell's law");
  assert.ok(/backdrop\(p \+ d, g\)/.test(out) && /uCa/.test(out), 'frost read through the lens, with the colour fringe');
  assert.ok(/o \*= 1\.0 - uDark27/.test(out), 'the darkened edge');
  assert.ok(/float line = /.test(out) && /float glow = /.test(out), 'the crisp highlight line and the soft glow');
  assert.ok(/uCurve/.test(out), 'it follows the Edge shape');
  assert.ok(E.IOR === 1.5 && E.LOOK.dark === 0 && E.LOOK.darkLight === 0 && E.LOOK.hi > 0 /* the darkened edge is off: no black shade on any glass */);
});

// ---- glass-gpu.js: the original program is the default, and iOS 27 is a second program built the first time it is asked for

test('glass-gpu.js: the original shader and its program stay the default, iOS 27 is a second program that is only built when asked for', () => {
  const js = src('js', 'glass-gpu.js');
  const frag = js.slice(js.indexOf('const FS_GLASS = `'), js.indexOf('`;', js.indexOf('const FS_GLASS = `')));
  for (const marker of ['vec3 shade(vec2 p, float depth, vec2 n) {', 'void main() {', 'max(uRimW + 0.5, SPEC_W)', 'uniform float uBevel;']) assert.strictEqual(frag.split(marker).length - 1, 1, `the original shader has ${marker} once, where the iOS 27 engine expects it`);
  assert.ok(!/lens27|uDark27|uHi27|uPanel27/.test(frag), 'the original shader knows nothing of iOS 27');
  assert.ok(/let engine = 'classic';/.test(js), 'the original engine is the start');
  assert.ok(/E27\.fragment\(FS_GLASS\)/.test(js), 'built from the original text');
  assert.ok(/progGlass27 = program\(VS_QUAD, FS_GLASS27\)/.test(js) && /let progGlass27 = null;/.test(js), 'built only inside setEngine, not at start');
  assert.ok(/const is27 = engine === 'ios27' && !!progGlass27;/.test(js) && /const P = is27 \? progGlass27 : progGlass;/.test(js), 'the original program draws unless iOS 27 is picked and built');
  assert.ok(/catch \(_\) \{[\s\S]*?progGlass27 = null;[\s\S]*?return false;/.test(js), 'a card that refuses the shader leaves the original drawing');
  for (const u of ['uDark27', 'uHi27', 'uPanel27']) assert.ok(js.includes(`U('${u}')`), `${u} is set`);
  assert.ok(/if \(is27\) gl\.uniform1f\(U\('uPanel27'\)/.test(js), 'the iOS 27 uniforms are only set for the iOS 27 program');
  assert.ok(/setEngine,\s*\n\s*engine: \(\) => engine,/.test(js), 'exported');
});

// ---- glass.js

test('glass.js: Original is the default engine, and the saved engine is read; anything unknown is Original', () => {
  const { G } = loadGlass(null);
  assert.deepStrictEqual([...G.ENGINES], ['original', 'ios27']);
  assert.strictEqual(G.DEFAULT_ENGINE, 'original');
  assert.strictEqual(G.engine(), 'original', 'nothing saved: Original');
  assert.strictEqual(loadGlass({ glassEngine: 'ios27' }).G.engine(), 'ios27');
  for (const bad of ['iOS27', 'IOS27', '', null, 7, {}, '__proto__', 'toString', 'classic']) assert.strictEqual(loadGlass({ glassEngine: bad }).G.engine(), 'original', String(bad));
  for (const bad of ['x', undefined, null, 'constructor', 0]) assert.strictEqual(G.cleanEngine(bad), 'original');
  assert.strictEqual(G.cleanEngine('ios27'), 'ios27');
});

test('glass.js: with Classic (glass off) nothing of iOS 27 is on the page, whatever is saved', () => {
  const { G, classes } = loadGlass({ style: 'classic', glassEngine: 'ios27' });
  assert.strictEqual(G.engine(), 'ios27', 'the choice is remembered');
  assert.strictEqual(G.engineActive(), 'original', 'but nothing is drawing it');
  assert.strictEqual(classes.has('ag-ios27'), false);
  assert.strictEqual(G.engineBlocked(), false, 'not blocked, just off');
  assert.strictEqual(G.setEngine('ios27'), 'original');
  assert.strictEqual(classes.has('ag-ios27'), false);
});

test('glass.js: Original draws exactly as before: no iOS 27 class, no extra diffusion', () => {
  const { G, classes, vars } = loadGlass({ style: 'glass', glass: { amount: 0, blur: 2.5, bezel: 14, chroma: 0 } });
  assert.strictEqual(G.engine(), 'original');
  assert.strictEqual(G.engineActive(), 'original');
  assert.strictEqual(classes.has('ag-ios27'), false);
  assert.strictEqual(classes.has('glass'), true);
  assert.strictEqual(vars.get('--ag-filter'), 'blur(2.5px)', 'the blur is the Blur setting, as it always was');
});

test('glass.js: iOS 27 puts its class on, widens the blur, and Original takes both away again, in either order', () => {
  const E = loadEngine();
  const { G, classes, vars } = loadGlass({ style: 'glass', glassEngine: 'ios27', glass: { amount: 0, blur: 2.5, bezel: 14, chroma: 0 } });
  assert.strictEqual(G.engineActive(), 'ios27');
  assert.strictEqual(classes.has('ag-ios27'), true, 'the class is on from the first paint');
  assert.strictEqual(classes.has('glass'), true);
  assert.strictEqual(G.engineBlocked(), false);
  const wide = `blur(${Math.round(E.diffuse(2.5) * 10) / 10}px)`;
  assert.strictEqual(vars.get('--ag-filter'), wide, 'one blur on the page, a little wider');
  assert.notStrictEqual(wide, 'blur(2.5px)');
  assert.strictEqual(G.setEngine('original'), 'original');
  assert.strictEqual(classes.has('ag-ios27'), false);
  assert.strictEqual(vars.get('--ag-filter'), 'blur(2.5px)', 'the old blur is back, exactly');
  assert.strictEqual(G.setEngine('ios27'), 'ios27');
  assert.strictEqual(classes.has('ag-ios27'), true);
  assert.strictEqual(vars.get('--ag-filter'), wide);
  G.setEngine('nonsense');
  assert.strictEqual(G.engine(), 'original', 'an unknown engine is Original');
  assert.strictEqual(classes.has('ag-ios27'), false);
  G.setEngine('ios27');
  G.set(false);
  assert.strictEqual(classes.has('ag-ios27'), false, 'switching the glass off takes the class away');
  assert.strictEqual(G.engine(), 'ios27', 'and the choice stays');
  G.set(true);
  assert.strictEqual(classes.has('ag-ios27'), true, 'and it is back when the glass is');
});

test('glass.js: moving the sliders or the shape does not change the engine, and the engine does not change the four numbers', () => {
  const { G } = loadGlass({ style: 'glass', glassEngine: 'ios27', glass: { amount: 0, blur: 4, bezel: 20, chroma: 10 } });
  G.setParams({ blur: 6 });
  G.setShape('squircle');
  G.setTransparency(70);
  assert.strictEqual(G.engine(), 'ios27');
  G.setEngine('original');
  assert.deepStrictEqual({ ...G.params() }, { blur: 6, bezel: 20, amount: 0, chroma: 10 }, 'the numbers are still exactly the four');
  assert.strictEqual(G.shape(), 'squircle');
});

test('glass.js: if the engine file is missing, iOS 27 never half-applies and the page says it is blocked', () => {
  const { G, classes } = loadGlass({ style: 'glass', glassEngine: 'ios27', glass: { amount: 0 } }, null);
  assert.strictEqual(G.engine(), 'ios27');
  assert.strictEqual(G.engineActive(), 'original');
  assert.strictEqual(classes.has('ag-ios27'), false);
  assert.strictEqual(G.engineBlocked(), true);
  assert.strictEqual(G.setEngine('ios27'), 'original');
});

test('glass.js: every use of the engine is behind ios27Now(), so Original runs the same lines as before', () => {
  const js = src('js', 'glass.js');
  assert.ok(/const ios27Now = \(\) => on && engine === 'ios27' && !!E27 && !\(gpu && gpu\.engine\(\) !== 'ios27'\);/.test(js));
  assert.ok(/const frost = \(b\) => \(ios27Now\(\) \? E27\.diffuse\(b\) : b\);/.test(js), 'the blur is untouched unless iOS 27 is drawing');
  assert.ok(/root\.classList\.toggle\('ag-ios27', ios27Now\(\)\)/.test(js));
  assert.ok(/frost\(params\.blur\)/.test(js) && /frost\(params\.blur \+ panelFrost\(true\)\)/.test(js) && /frost\(params\.blur \+ panelFrost\(panel\)\)/.test(js), 'the light blur, the light boxes and the filters all go through it');
  assert.ok(/slider \? Math\.round\(params\.blur \* SLIDER\.blur \* 100\) \/ 100/.test(js), 'the slider lens keeps its own blur');
  assert.ok(!/window\.AulaGlass/.test(js.slice(0, js.indexOf('function enterRealistic'))), 'no window.AulaGlass before the export: tests cut this file there');
});

// ---- css/glass-engine27.css

test('glass-engine27.css: every rule starts with html.glass.ag-ios27, so the original engine and Classic are untouched', () => {
  const css = noComments(src('css', 'glass-engine27.css'));
  let rules = 0;
  for (const m of css.matchAll(/([^{}]+)\{/g)) {
    const prelude = m[1].trim();
    if (prelude.startsWith('@')) continue;
    for (const sel of topLevel(prelude)) {
      rules++;
      assert.ok(/^html\.glass\.ag-ios27\b/.test(sel), `selector outside html.glass.ag-ios27: ${sel}`);
    }
  }
  assert.ok(rules >= 8);
});

test('glass-engine27.css: no darkened edge anywhere (hairline only), the card-drawn ones keep a hairline, light glass gets the highlights', () => {
  const css = noComments(src('css', 'glass-engine27.css')).replace(/calc\((-?[\d.]+px) \* var\(--ag-rimk, 1\)\)/g, '$1');
  const rule = (sel) => {
    const m = css.match(new RegExp(`${sel.replace(/[.[\]"=():,*]/g, '\\$&').replace(/\s+/g, '\\s+')}\\s*\\{([^}]*)\\}`));
    assert.ok(m, `rule ${sel}`);
    return m[1];
  };
  const base = rule('html.glass.ag-ios27');
  assert.ok(/--ag-rim:\s*inset 0 0 0 1px rgb\(255 255 255 \/ 0\.07\);/.test(base) && !/rgb\(0 0 0/.test(base), 'a hairline and no black, dark theme');
  assert.ok(/--ag-rim:\s*inset 0 0 0 1px rgb\(20 28 50 \/ 0\.06\);/.test(rule('html.glass.ag-ios27[data-theme="light"]')), 'and light theme');
  const gpu = rule('html.glass.ag-ios27.glass-gpu :is(.ag, .ag-panel).ag-gpu');
  assert.ok(/--ag-rim: inset 0 0 0 1px/.test(gpu) && !/2\.5px/.test(gpu), 'the shader paints the ring: a hairline only');
  const normal = rule('html.glass.ag-ios27.glass-normal');
  assert.ok(/inset 1\.5px 1\.5px 0 -0\.5px rgb\(255 255 255 \/ 0\.62\)/.test(normal) && !/2\.5px 0\.5px/.test(normal) && !/rgb\(0 0 0/.test(normal), 'light glass: highlight, no dark ring');
  assert.ok(/--ag-rim:/.test(rule('html.glass.ag-ios27.glass-normal[data-theme="light"]')));
});

// ---- the page, app.js, the translations

test('index.html: the Glass engine row is the first of the Liquid glass settings, with Original and iOS 27, and the new files load in the right order', () => {
  const html = src('index.html');
  const head = html.slice(0, html.indexOf('</head>'));
  assert.ok(head.indexOf('css/glass-gpu.css') < head.indexOf('css/glass-engine27.css'), 'after the stylesheets it overrides');
  assert.ok(head.indexOf('js/glass-engine27.js') < head.indexOf('js/glass-gpu.js') && head.indexOf('js/glass-gpu.js') < head.indexOf('js/glass.js'), 'the engine file loads before the two that use it');
  const row = html.slice(html.indexOf('<b>Glass engine</b>'), html.indexOf('<b>Glass style</b>'));
  assert.ok(html.indexOf('id="glassSection"') < html.indexOf('<b>Glass engine</b>') && html.indexOf('<b>Glass engine</b>') < html.indexOf('<b>Glass style</b>'));
  assert.ok(row.includes('id="segGlassEngine"') && row.includes('role="radiogroup"') && row.includes('aria-label="Glass engine"'));
  assert.ok(row.includes('data-glass-engine="original"') && row.includes('data-glass-engine="ios27"') && row.includes('id="glassEngineHint"'));
  assert.ok(!/data-glass="engine"/.test(html), 'it is not one of the four sliders');
});

test('app.js: the engine is cleaned on start, drawn with the others, applied before the numbers, saved on its own, and a look or Reset leaves it alone', () => {
  const app = src('js', 'app.js');
  assert.ok(/prefs\.glassEngine = G\.cleanEngine\(prefs\.glassEngine\)/.test(app), 'cleaned on start');
  assert.ok(/function renderGlassEngine\(\)/.test(app) && /renderGlassEngine\(\);\s*renderGlassTransparency\(\);/.test(app), 'drawn with the others');
  assert.ok(/G\.setEngine\(prefs\.glassEngine\);\s*G\.setParams\(prefs\.glass\);/.test(app), 'applied first, so the numbers are painted once');
  assert.ok(/for \(const b of \$\$\('#segGlassEngine \.seg-btn'\)\)/.test(app));
  assert.ok(/prefs\.glassEngine = G\.cleanEngine\(b\.dataset\.glassEngine\);\s*G\.setEngine\(prefs\.glassEngine\);\s*savePrefs\(\);\s*renderStyle\(\);/.test(app), 'a click applies, saves and repaints');
  const look = app.slice(app.indexOf("for (const b of $$('#segGlass .seg-btn'))"), app.indexOf("$('#glassCustomBtn')"));
  assert.ok(!/glassEngine|setEngine/.test(look), 'a ready-made look does not touch the engine');
  const reset = app.slice(app.indexOf("$('#glassReset')"), app.indexOf('// theme page: background'));
  assert.ok(!/glassEngine|setEngine/.test(reset), 'Reset is the Default look: it does not change the engine');
  assert.ok(/G\.engineBlocked\(\)/.test(app), 'the hint says when this computer cannot draw iOS 27');
});

test('i18n: the new strings are translated into Russian and Arabic', () => {
  const html = src('index.html');
  const app = src('js', 'app.js');
  const strings = ['Glass engine', 'Original'];
  const long = [/const GLASS_ENGINE_HINT = '([^']+)'/, /const GLASS_ENGINE_BLOCKED = '([^']+)'/].map((re) => app.match(re)[1]);
  assert.ok(html.includes(long[0]), 'the hint in the page is the same text as in app.js');
  for (const f of ['i18n-ru.js', 'i18n-ar.js']) {
    const dict = src('js', f);
    for (const s of [...strings, ...long]) assert.ok(dict.includes(`${JSON.stringify(s)}:`), `${f}: ${s.slice(0, 40)}`);
  }
});
