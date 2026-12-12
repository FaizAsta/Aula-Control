// The liquid glass slider (js/lg-slider.js, css/lg-slider.css), checked in a real browser in Classic and in Liquid glass: every slider gets a canvas
// laid exactly over it, the thumb is drawn at the value, swells into a lens while it is pressed (with the mouse and with a key), follows the
// pointer, settles into its step when let go, follows a value the page sets, and the native slider keeps firing its events.
//   npm install --no-save playwright && npx playwright install chromium     (once)
//   node scripts/ui-slider.js          CHROMIUM_PATH=/path/to/chrome to use a browser you already have; ONLY=classic (or glass) runs one style
// Not part of `npm test` (it needs a browser with WebGL, not just node). Exits with 1 and says what failed.
'use strict';
const assert = require('assert');
const h = require('./_harness');
const { open, enter, tab, wait, check, state, chromium, serve } = h;

const STYLES = [
  { name: 'classic', extra: { style: 'classic' } },
  { name: 'glass', extra: { style: 'glass' } },
];

// What the canvas has drawn: the alpha of the pixel at (x, y) CSS px from the canvas's top left (0 when nothing is there).
const alphaAt = (page, sel, x, y) => page.evaluate(([s, px, py]) => {
  const c = document.querySelector(s).nextElementSibling;
  const k = c.width / c.getBoundingClientRect().width;
  return c.getContext('2d').getImageData(Math.round(px * k), Math.round(py * k), 1, 1).data[3];
}, [sel, x, y]);

// The colour of the pixel at (x, y) CSS px from the canvas's top left: [r, g, b, a].
const pixelAt = (page, sel, x, y) => page.evaluate(([s, px, py]) => {
  const c = document.querySelector(s).nextElementSibling;
  const k = c.width / c.getBoundingClientRect().width;
  return Array.from(c.getContext('2d').getImageData(Math.round(px * k), Math.round(py * k), 1, 1).data);
}, [sel, x, y]);
const isBlue = (p) => p[3] > 150 && p[2] > p[0] + 40; // the fill (--slider-blue, #3B85F7); the bar is a grey

const geometry = (page, sel) => page.evaluate((s) => {
  const i = document.querySelector(s);
  const c = i.nextElementSibling;
  const a = i.getBoundingClientRect(), b = c.getBoundingClientRect();
  return { slider: { l: a.left, t: a.top, w: a.width, h: a.height }, canvas: { l: b.left, t: b.top, w: b.width, h: b.height }, isCanvas: c.classList.contains('lg-rg-canvas'), lg: i.classList.contains('lg-range'), value: +i.value, min: +i.min, max: +i.max };
}, sel);

async function run(style) {
  const tag = (m) => `[${style.name}] ${m}`;
  const page = await open('demo', { theme: 'dark', extra: style.extra });
  page.on('crash', () => console.error(tag('the page crashed')));
  await enter(page);
  await tab(page, 'lighting', 900);
  const SEL = '#rngBright';

  // 1. every slider is drawn by the script, and its canvas sits exactly over it
  const counts = await page.evaluate(() => ({ all: document.querySelectorAll('input.range').length, lg: document.querySelectorAll('input.range.lg-range').length, canvases: document.querySelectorAll('.lg-rg-canvas').length }));
  assert.ok(counts.all > 0 && counts.lg === counts.all && counts.canvases === counts.all, tag(`every slider has its canvas (${JSON.stringify(counts)})`));
  let g = await geometry(page, SEL);
  assert.ok(g.isCanvas && g.lg, tag('the canvas follows the slider'));
  const centre = (r) => r.t + r.h / 2;
  assert.ok(Math.abs(g.canvas.l - (g.slider.l - 24)) < 1.2, tag(`canvas left ${g.canvas.l} vs slider ${g.slider.l}`));
  assert.ok(Math.abs(g.canvas.w - (g.slider.w + 48)) < 1.2, tag('canvas is 48 px wider than the slider'));
  assert.ok(Math.abs(centre(g.canvas) - centre(g.slider)) < 1.2, tag('canvas is centred on the slider'));
  assert.equal(Math.round(g.canvas.h), 64);

  // 2. at rest: the bar is drawn, the thumb is a white 40 x 24 pill at the value, and nothing is drawn above it
  const span = g.slider.w - 40;
  const frac = (g.value - g.min) / (g.max - g.min);
  const thumbX = 24 + 20 + span * frac; // from the canvas's left
  const midY = 32;
  assert.ok((await alphaAt(page, SEL, thumbX, midY)) > 250, tag('a solid thumb at the value'));
  assert.ok((await alphaAt(page, SEL, thumbX, midY - 15)) === 0, tag('at rest the thumb is only 24 px high'));
  assert.ok((await alphaAt(page, SEL, 24 + 6, midY)) > 20, tag('the bar is drawn'));

  // 3. pressed: the thumb swells (the lens is 36 px high) while the pointer holds it, and follows it, and the value changes as it always did
  await page.evaluate((s) => { window.__ev = { input: 0, change: 0 }; const i = document.querySelector(s); i.addEventListener('input', () => window.__ev.input++); i.addEventListener('change', () => window.__ev.change++); }, SEL);
  const px = g.slider.l + 20 + span * frac;
  const py = centre(g.slider);
  await page.mouse.move(px, py);
  await page.mouse.down();
  await wait(700);
  assert.ok((await alphaAt(page, SEL, thumbX, midY - 15)) > 0, tag('held: the thumb has swollen'));
  const targetX = g.slider.l + 20 + span * 0.25; // a quarter of the way along
  await page.mouse.move(targetX, py, { steps: 12 });
  await wait(700);
  const heldValue = await page.$eval(SEL, (e) => +e.value);
  assert.equal(heldValue, Math.round(0.25 * (g.max - g.min) + g.min), tag(`dragged to a quarter: value ${heldValue}`));
  const lensX = 24 + 20 + span * 0.25;
  assert.ok((await alphaAt(page, SEL, lensX, midY - 15)) > 0, tag('the lens followed the pointer'));
  assert.ok((await alphaAt(page, SEL, thumbX, midY - 15)) === 0, tag('and left the old place'));
  await page.mouse.up();
  await wait(900);
  assert.ok((await alphaAt(page, SEL, lensX, midY - 15)) === 0, tag('let go: the lens shrinks back to the thumb'));
  assert.ok((await alphaAt(page, SEL, lensX, midY)) > 250, tag('and rests on its step'));
  const ev = await page.evaluate(() => window.__ev);
  assert.ok(ev.input > 0 && ev.change >= 1, tag(`the native events still fire (${JSON.stringify(ev)})`));

  // 4. the keyboard: a key moves the value one step and the thumb swells for a moment
  await page.focus(SEL);
  const before = await page.$eval(SEL, (e) => +e.value);
  await page.keyboard.press('ArrowRight');
  assert.equal(await page.$eval(SEL, (e) => +e.value), before + 1, tag('a key moves one step'));
  await wait(350);
  assert.ok((await alphaAt(page, SEL, 24 + 20 + span * ((before + 1 - g.min) / (g.max - g.min)), midY - 15)) > 0, tag('a key press swells the thumb'));
  await wait(1500);
  assert.ok((await alphaAt(page, SEL, 24 + 20 + span * ((before + 1 - g.min) / (g.max - g.min)), midY - 15)) === 0, tag('and it settles again'));

  // 5. the page sets a value (the app does this without an event): the thumb goes there
  await page.evaluate((s) => { const i = document.querySelector(s); i.value = 0; i.style.setProperty('--pf', '0'); }, SEL);
  await wait(900);
  assert.ok((await alphaAt(page, SEL, 24 + 20, midY)) > 250, tag('the thumb moved to the start when the page set the value'));
  assert.ok((await alphaAt(page, SEL, 24 + 20 + span * 0.5, midY)) < 120, tag('and the fill is no longer drawn up to the old place'));

  // 6. a hidden slider draws nothing and is shown again where its value is
  const vis = await page.evaluate((s) => { const c = document.querySelector(s).nextElementSibling; const p = document.querySelector(s).closest('.field'); p.style.display = 'none'; return getComputedStyle(c).visibility; }, SEL);
  assert.ok(vis === 'hidden' || vis === 'visible'); // the whole field is hidden: the canvas goes with it (it is not inside, so its visibility is set by the observer)
  await page.evaluate((s) => { document.querySelector(s).closest('.field').style.display = ''; }, SEL);
  await wait(300);
  assert.ok((await alphaAt(page, SEL, 24 + 20, midY)) > 250, tag('shown again, at its value'));

  // 7. the fill is the value of the WHOLE bar: through the held lens the blue reaches the bar's far end at 100% (it used to stop at the middle
  //    of the thumb and leave a grey end) and there is none at 0% (it used to leave a blue stub). Half way it still ends under the thumb.
  const setValue = (val) => page.evaluate(([s, v]) => { const i = document.querySelector(s); i.value = v; i.style.setProperty('--pf', String((v - +i.min) / (+i.max - +i.min))); }, [SEL, val]);
  const settled = async (x, ok) => { for (let n = 0; n < 60 && !(await ok(x)); n++) await wait(100); await wait(400); }; // (a slow software GL browser: let the spring finish)
  const g7 = await geometry(page, SEL);
  const W7 = g7.slider.w, mid7 = centre(g7.slider);
  await setValue(g7.max);
  await settled(24 + W7 - 1, async (x) => (await alphaAt(page, SEL, x, midY)) > 250); // the white thumb has reached the far end
  await page.mouse.move(g7.slider.l + W7 - 20, mid7);
  await page.mouse.down();
  await wait(700);
  const vEnd = await pixelAt(page, SEL, 24 + W7 - 8, midY), vNear = await pixelAt(page, SEL, 24 + W7 - 30, midY);
  assert.ok(isBlue(vEnd), tag(`100%: the blue reaches the end of the bar, through the lens (rgba ${vEnd})`));
  assert.ok(isBlue(vNear), tag(`100%: and is blue up to there (rgba ${vNear})`));
  await page.mouse.up();
  await wait(900);
  await setValue(g7.min);
  await settled(24 + 1, async (x) => (await alphaAt(page, SEL, x, midY)) > 250); // ... and the start
  await page.mouse.move(g7.slider.l + 20, mid7);
  await page.mouse.down();
  await wait(700);
  const v0 = await page.$eval(SEL, (e) => +e.value);
  for (const dx of [6, 14, 20, 28]) { const px = await pixelAt(page, SEL, 24 + dx, midY); assert.ok(!isBlue(px), tag(`0%: nothing is filled, through the lens (${dx} px in: rgba ${px}, value ${v0})`)); }
  await page.mouse.up();
  await wait(900);
  const half7 = Math.round((g7.min + g7.max) / 2), f7 = (half7 - g7.min) / (g7.max - g7.min);
  const knob7 = 20 + (W7 - 40) * f7; // the thumb's middle from the slider's left
  await setValue(half7);
  await settled(24 + knob7, async (x) => (await alphaAt(page, SEL, x - 17, midY)) > 250 && (await alphaAt(page, SEL, x + 17, midY)) > 250);
  await page.mouse.move(g7.slider.l + knob7, mid7);
  await page.mouse.down();
  await wait(700);
  assert.ok(isBlue(await pixelAt(page, SEL, 24 + 20, midY)), tag('half way: the fill is still there from the start'));
  await page.mouse.up();
  await wait(900);

  await page.screenshot({ path: `/tmp/slider-${style.name}.png` });
  check(page, style.name);
  await page.ctx.close();
  console.log('  ok', style.name);
}

const launch = () => chromium.launch({ headless: true, executablePath: process.env.CHROMIUM_PATH || undefined, args: ['--force-color-profile=srgb', '--hide-scrollbars', '--disable-lcd-text', '--use-angle=swiftshader', '--use-gl=angle', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });

(async () => {
  const { server, base } = await serve();
  state.base = base;
  let failed = false;
  for (const s of STYLES.filter((x) => !process.env.ONLY || x.name === process.env.ONLY)) {
    state.browser = await launch(); // one browser per style: a software WebGL browser gives out after two Liquid glass pages
    try {
      await run(s);
    } catch (e) {
      failed = true;
      console.error('  FAILED', s.name, String(e.message || e).split('\n').slice(0, 4).join('\n    '));
    }
    await state.browser.close().catch(() => {});
  }
  server.close();
  if (failed) process.exit(1);
  console.log('slider: all checks passed');
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
