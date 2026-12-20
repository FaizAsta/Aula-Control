'use strict';
// Small glass: the little controls keep the real refraction of every other surface and wear no black shade (only the hairline of the Rim thickness setting).
// There is no white line on them.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('fs');
const path = require('path');
const read = (...p) => fs.readFileSync(path.join(__dirname, '..', 'src', ...p), 'utf8');
const js = read('js', 'glass.js');
const css = read('css', 'glass-small.css');
const html = read('index.html');
const sel = (name) => js.match(new RegExp(`const ${name} = '([^']+)'`))[1].split(',').map((s) => s.trim());

test('glass.js: SMALL holds the little controls and never a panel, card, menu, message or dialog', () => {
  const small = sel('SMALL');
  for (const s of ['.tabs', '.tab-ind', '.seg', '.btn', '.pill-btn', '.icon-btn', '.select', '.chip', '.sb-chip', '.win-btn', '.stage-view', '.ag-scroll-thumb']) assert.ok(small.includes(s), s + ' is small glass');
  for (const s of ['.group', '.stage', '.applybar', '.eff-top', '.effect', '.hm-dev', '.sp-card', '.lp-card', '.toast', '.sup-pop', '.sel-pop', '.upd-card']) assert.ok(!small.includes(s), s + ' does not wear the small rim');
  assert.ok(/const isSmall = \(el, w, h\) => !el\.matches\(PANELS\)/.test(js), 'a panel is never small');
  assert.ok(/SMALL_MAX = 64/.test(js), 'a control that is ever drawn big does not wear the small rim');
  assert.ok(/'\.tabs, \.tab-ind, \.seg, \.btn, \.pill-btn, \.icon-btn'/.test(js.slice(js.indexOf('const TARGETS'))), 'the pencil and the update badge are glass surfaces');
});

test('glass.js: a small surface is drawn like every other one (graphics card, SVG filter or light glass); .ag-sm only marks it for the rim', () => {
  assert.ok(!/paintSmall/.test(js), 'no separate plain path: the real refraction stays');
  const paint = js.slice(js.indexOf('function paint('), js.indexOf('function scan()'));
  assert.ok(/const small = isSmall\(el, w, h\);/.test(paint) && /classList\.toggle\('ag-sm', small\)/.test(paint), 'marked in paint()');
  assert.ok(paint.indexOf("toggle('ag-sm'") < paint.indexOf('gpuTakes(el)'), 'marked before it is handed to the graphics card or the filters');
  assert.ok(/return paintGpu\(el, w, h, radius\)/.test(paint), 'the graphics card still draws it');
  assert.ok(/function markNormal\(el, small = isSmall\(el\)\)/.test(js) && /classList\.toggle\('ag-sm', small\)/.test(js), 'light glass marks small surfaces too');
});

test('css/glass-small.css: no black shade at all, only the hairline, in both themes, outweighing the engine27 rim, and loaded last', () => {
  const dark = css.match(/html\.glass \.ag(?:\.ag-sm){4} \{([^}]*)\}/)[1];
  const light = css.match(/html\.glass\[data-theme="light"\] \.ag(?:\.ag-sm){4} \{([^}]*)\}/)[1];
  for (const body of [dark, light]) {
    assert.ok(/--ag-rim:/.test(body) && /inset/.test(body));
    assert.ok(!/rgb\(0 0 0/.test(body), 'no black');
    assert.ok(!/inset calc\(var\(--ag-u\)/.test(body), 'no shade down the left or the right');
  }
  assert.ok(!/rgb\(20 28 50 \/ 0\.(1|2|3)/.test(light), 'no dark blue-grey shade either');
  // the only white left is the hairline of the Rim thickness setting, which is 0 in the default look (as it is for every other surface)
  assert.strictEqual((dark.match(/rgb\(255 255 255/g) || []).length, 1, 'one white shadow in the dark theme');
  assert.ok(/inset 0 0 0 calc\(1px \* var\(--ag-rimk, 1\)\) rgb\(255 255 255/.test(dark), 'and it follows the Rim thickness setting');
  assert.ok(!/rgb\(255 255 255/.test(light), 'no white in the light theme');
  assert.ok(!/backdrop-filter|--ag-filter/.test(css.replace(/\/\*[\s\S]*?\*\//g, '')), 'this sheet only paints the edge: it never changes how the glass is drawn');
  assert.ok(/prefers-reduced-transparency[\s\S]*--ag-rim: inset 0 0 0 1px/.test(css), 'a plain edge when the system asks for no transparency');
  for (const rule of css.replace(/\/\*[\s\S]*?\*\//g, '').match(/[^{}]+\{/g)) assert.ok(/html\.glass/.test(rule) || /^\s*@media/.test(rule), 'Classic is untouched: ' + rule.trim());
  assert.ok(html.indexOf('css/glass-small.css') > html.indexOf('css/glass-g2.css') && html.indexOf('css/glass-small.css') > html.indexOf('css/glass-engine27.css'), 'after the sheets that paint --ag-rim');
  // the surfaces the graphics card draws get --ag-rim from engine27 with five classes (six in the light theme): the shade here must have more
  const e27 = read('css', 'glass-engine27.css');
  assert.ok(/html\.glass\.ag-ios27\.glass-gpu :is\(\.ag, \.ag-panel\)\.ag-gpu \{/.test(e27), 'the rule the shade has to outweigh is still there');
});

test('lg-switch.js and lg-slider.js: the knob keeps its lens refraction, has no black shade down the sides and no white line', () => {
  for (const f of ['lg-slider.js', 'lg-switch.js']) {
    const s = read('js', f);
    assert.ok(/float refH = /.test(s) && /vec4 c0 = content/.test(s), f + ': the lens still bends and splits the colours');
    assert.ok(!/step\(0\.0, lit\)/.test(s), f + ': the old 45 degree rim light is gone');
    assert.ok(!/rimShade|float ba\b/.test(s), f + ': no black shade down the sides');
    assert.ok(!/rimLine|float wa\b/.test(s), f + ': no white line');
  }
});
