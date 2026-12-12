// The liquid glass slider (js/lg-slider.js, css/lg-slider.css): a port of LiquidSlider from Kyant0/AndroidLiquidGlass, the same in Classic and
// Liquid glass. WebGL and CSS anchor positioning need a real browser, so the picture and the drag are checked by scripts/ui-slider.js; here the
// sources are checked: that the numbers of the original are kept, that the native slider stays the only truth, and that nothing of the old
// glass.js slider lens is left behind.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const src = (...p) => fs.readFileSync(path.join(__dirname, '..', 'src', ...p), 'utf8');
const noComments = (css) => css.replace(/\/\*[\s\S]*?\*\//g, '');
const js = src('js', 'lg-slider.js');
const css = noComments(src('css', 'lg-slider.css'));

test('lg-slider.js: is valid JavaScript, credits Kyant0/AndroidLiquidGlass and ships under its Apache licence', () => {
  assert.doesNotThrow(() => new vm.Script(js, { filename: 'lg-slider.js' }));
  assert.match(js, /LiquidSlider in Kyant0\/AndroidLiquidGlass/);
  assert.match(js, /Apache License 2\.0/);
  assert.ok(fs.existsSync(path.join(__dirname, '..', 'src', 'js', 'lg-switch-LICENSE.txt')), 'the licence text is in the app');
});

test('index.html: the slider sheet comes after glass.css and the script after glass.js', () => {
  const html = src('index.html');
  const at = (s) => html.indexOf(s);
  assert.ok(at('css/lg-slider.css') > at('css/glass.css') && at('css/lg-slider.css') > 0, 'later than the glass sheets, so the thumb stays invisible');
  assert.ok(at('js/lg-slider.js') > at('js/glass.js') && at('js/lg-slider.js') > 0);
});

test('lg-slider.js: keeps the numbers of LiquidSlider (thumb 40 x 24, bar 6, swell 1.5, springs, lens 10 / 14, shadow 5%)', () => {
  assert.match(js, /const TW = 40, TH = 24;/);
  assert.match(js, /const BAR = 6;/);
  // DampedDragAnimation: the value and the press are critically damped (k 1000), the two scales and the speed are springy
  assert.match(js, /value: spring\(f, 1, 1000,/);
  assert.match(js, /press: spring\(0, 1, 1000,/);
  assert.match(js, /sx: spring\(1, 0\.6, 250,/);
  assert.match(js, /sy: spring\(1, 0\.7, 250,/);
  assert.match(js, /velocity: spring\(0, 0\.5, 300,/);
  assert.match(js, /s\.sx\.target = s\.sy\.target = 1\.5/, 'held: the thumb grows to 1.5 times its size');
  // lens(refractionHeight = 10dp, refractionAmount = 14dp, chromaticAberration = true), scaled by how far it is pressed
  assert.match(js, /float refH = 10\.0 \* u_dpr \* u_p/);
  assert.match(js, /\* -14\.0 \* u_dpr \* u_p/);
  assert.match(js, /vec4 c0 = content[\s\S]*c6 = content/, 'seven samples: the colours are split');
  // the bar the thumb looks at: full size while held, flat and two thirds as wide at rest (scaleX 2/3 -> 1, scaleY 0 -> 1)
  assert.match(js, /vec2 ts = vec2\(mix\(2\.0 \/ 3\.0, 1\.0, u_p\), mix\(0\.0, 1\.0, u_p\)\)/);
  // Shadow(radius 4dp, black 5%), solid white at rest and clear when held
  assert.match(js, /float shadow = 0\.05 \*/);
  assert.match(js, /float white = 1\.0 - u_p/);
  // the drop stretches wider and flatter the faster it moves, by the original's 0.75 and 0.25, never more than 0.2
  assert.match(js, /s\.sx\.x \/ \(1 - clamp\(v \* 0\.75, 0, 0\.2\)\), s\.sy\.x \* \(1 - clamp\(v \* 0\.25, 0, 0\.2\)\)/);
});

test('lg-slider.js: the fill is the value of the WHOLE bar (nothing at 0%, all of it at 100%), not cut at the middle of the thumb', () => {
  // the thumb's middle only travels from half a thumb in to half a thumb short of the bar's ends, so a fill that stops there leaves a blue
  // stub at 0% and a grey end at 100% when it is seen through the clear lens (scripts/ui-slider.js checks the pixels in a real browser)
  assert.match(js, /uniform float u_dpr, u_knob, u_fill,/);
  assert.match(js, /float len = max\(u_fill \+ u_half, 0\.0\);/);
  const bar = js.slice(js.indexOf('vec4 bar('), js.indexOf('// What the thumb looks through'));
  assert.ok(bar.includes('u_fill') && !/u_knob/.test(bar), 'the fill ends at u_fill, not at the thumb');
  assert.match(js, /gl\.uniform1f\(U\.fill, \(-s\.W \/ 2 \+ s\.W \* clamp\(s\.value\.x, 0, 1\)\) \* dpr\)/, 'u_fill: the start of the bar at 0, its end at 1');
  assert.match(js, /smoothstep\(0\.0, 1\.5 \* u_dpr, len\)/, 'with nothing to show the fill is gone, not a dot');
});

test('lg-slider.js: the native slider stays the only truth (it never sets the value, fires events or cancels the pointer)', () => {
  const code = js.replace(/\/\*[\s\S]*?\*\//g, '').replace(/\/\/.*$/gm, '');
  assert.ok(!/\.value\s*=[^=]/.test(code), 'no write to .value');
  // (the one preventDefault is on the hidden canvas's own "context lost" event, so the browser may restore it)
  assert.ok(!/dispatchEvent|\.click\(\)|stopPropagation|setPointerCapture/.test(code), 'no event is made, stopped or captured');
  assert.deepEqual(code.match(/.{0,40}preventDefault/g).map((l) => /webglcontextlost/.test(l)), [true], 'the pointer and key events are never cancelled');
  assert.match(code, /\+input\.value/, 'the drawn thumb comes from the value');
  // it listens in the capture phase, so the slider's own handlers and the app's are untouched
  assert.match(code, /addEventListener\('pointerdown'[\s\S]*?, true\);/);
  assert.match(code, /addEventListener\('input'[\s\S]*?, true\);/);
});

test('lg-slider.js: the thumb follows the pointer, not the step, and settles into the step when let go; the page can move it too', () => {
  assert.match(js, /s\.value\.target = contFrom\(s, e\.clientX\)/, 'held: the target is the pointer');
  assert.match(js.replace(/\/\/.*$/gm, ''), /s\.value\.target = fracOf\(s\.input\);[\s\S]{0,80}letGo\(s\)/, 'let go: back to the value');
  assert.match(js, /new MutationObserver\(\(\) => \{ if \(sigOf\(input\) !== s\.sig\) follow\(s\); \}\)/, 'app.js sets .value and --pf without an event: the style is watched');
  assert.match(js, /attributeFilter: \['style', 'min', 'max', 'disabled'\]/);
  assert.match(js, /prefers-reduced-motion: reduce/, 'reduced motion: no spring');
  assert.match(js, /const grab|s\.grab = onThumb \? e\.clientX - mid : 0/, 'picked up on the thumb it keeps its distance to the pointer, like the native slider');
});

test('lg-slider.js: every slider is laid against its own canvas (one shared anchor name puts every canvas on the last slider)', () => {
  assert.match(js, /const name = `--lg-rg-\$\{\+\+count\}`;/);
  assert.match(js, /input\.style\.setProperty\('anchor-name', name\)/);
  assert.match(js, /canvas\.style\.setProperty\('position-anchor', name\)/);
  assert.ok(!/anchor-name:|position-anchor:/.test(css), 'the sheet does not give them one name for all');
  assert.match(css, /\.lg-rg-canvas\s*\{[^}]*position:\s*absolute[^}]*left:\s*calc\(anchor\(left\) - 24px\)[^}]*width:\s*calc\(anchor-size\(width\) \+ 48px\)[^}]*top:\s*calc\(anchor\(center\) - 32px\)[^}]*height:\s*64px[^}]*pointer-events:\s*none/);
  // without WebGL or anchor positioning the plain slider stays: the class that hides it is added only when the canvas is made
  assert.match(js, /CSS\.supports\('anchor-name'/);
  assert.match(js, /if \(!gl\) return;/);
  assert.match(js, /input\.classList\.add\('lg-range'\)/);
  assert.match(css, /\.range\.lg-range::-webkit-slider-thumb[\s\S]*?width:\s*40px;[\s\S]*?height:\s*24px;[\s\S]*?background:\s*transparent !important/);
  assert.match(css, /\.range\.lg-range::-webkit-slider-runnable-track\s*\{[^}]*height:\s*6px[^}]*background:\s*transparent/);
});

test('lg-slider.js: colours come from the app (--slider-blue for the fill, the switch\'s off colour for the bar), in both themes', () => {
  assert.match(css, /--lg-rg-on:\s*var\(--slider-blue\) 1;/);
  assert.match(css, /--lg-rg-off:\s*var\(--lg-sw-off\);/);
  assert.match(js, /getPropertyValue\('--lg-rg-on'|colour\(style, '--lg-rg-off'\)/);
  assert.match(js, /attributeFilter: \['data-theme', 'class', 'style', 'dir'\]/, 'a theme, accent or style change redraws them');
});

test('lg-slider.js: nothing runs at rest, and a slider that goes away is let go', () => {
  assert.match(js, /frame = moving\.size \? requestAnimationFrame\(tick\) : 0;/);
  assert.match(js, /if \(!busy && !s\.releasing\) moving\.delete\(s\)/);
  assert.match(js, /removedNodes\.forEach/);
  assert.match(js, /s\.canvas\.remove\(\);[\s\S]*ro\.unobserve\(input\)/);
});

test('glass.js and the glass sheets no longer carry a slider lens (js/lg-slider.js draws the sliders in both styles)', () => {
  const glassJs = src('js', 'glass.js');
  for (const gone of ['function mountRange', 'function unmountRanges', 'const lensOf', "'input.range'", "className = 'range-lens'"]) {
    assert.ok(!glassJs.includes(gone), `glass.js still has ${gone}`);
  }
  for (const f of ['glass.css', 'glass-motion.css', 'glass-normal.css', 'glass-gpu.css', 'lite.css', 'motion.css', 'app.css']) {
    assert.ok(!/range-lens/.test(src('css', f)), `${f} still styles .range-lens`);
  }
  assert.ok(!/range-lens/.test(src('js', 'glass-motion.js') + src('js', 'glass-gpu.js') + src('js', 'app.js')));
});

test('slider colour: the fill is #3B85F7 (59 133 247) in both themes, for the glass slider and the plain one, and the other controls keep --ctl', () => {
  const app = noComments(src('css', 'app.css'));
  const blue = /--slider-blue:\s*(\d+)\s+(\d+)\s+(\d+)\s*;/.exec(app);
  assert.ok(blue, '--slider-blue is defined in css/app.css');
  assert.equal('#' + blue.slice(1, 4).map((v) => Number(v).toString(16).padStart(2, '0')).join('').toUpperCase(), '#3B85F7');
  const light = /:root\[data-theme="light"\]\s*\{[^}]*\}/.exec(app);
  const lightBlue = light && /--slider-blue:\s*(\d+)\s+(\d+)\s+(\d+)\s*;/.exec(light[0]);
  assert.ok(lightBlue, 'the light theme spells it out too (test/theme.test.js wants every token in both)');
  assert.deepEqual(lightBlue.slice(1, 4), blue.slice(1, 4), 'and it is the same blue in both themes');
  assert.equal(app.match(/--slider-blue\s*:/g).length, 2, 'once for each theme, nowhere else');

  // the glass slider: the script reads "r g b a" from --lg-rg-on, so the variable plus an alpha of 1 must come out as that
  assert.match(css, /--lg-rg-on:\s*var\(--slider-blue\) 1;/);
  const [r, g, b, a] = `${blue.slice(1, 4).join(' ')} 1`.trim().split(/\s+/).map(Number);
  assert.deepEqual([r, g, b, a], [59, 133, 247, 1]);

  // the plain slider (no WebGL): the fill, the thumb's border and the focus ring
  const rule = (sel) => new RegExp(sel.replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + '\\s*\\{([^}]*)\\}').exec(app);
  assert.match(rule('.range::-webkit-slider-runnable-track')[1], /rgb\(var\(--slider-blue\)\)/);
  assert.match(rule('.range::-webkit-slider-thumb')[1], /border:\s*2px solid rgb\(var\(--slider-blue\)\)/);
  assert.match(rule('.range:focus-visible::-webkit-slider-thumb')[1], /rgb\(var\(--slider-blue\) \/ 0\.35\)/);
  assert.ok(!/--ctl/.test(rule('.range::-webkit-slider-runnable-track')[1]), 'no old accent left in the fill');

  // the switches, the Apply button and the status chip are not touched
  assert.match(app, /--ctl:\s*124 214 255;/);
});
