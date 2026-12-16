// Settings > Theme > Liquid glass > Glass engine (Original / iOS 27), checked in a real browser.
// The original engine must look and behave exactly as before, the iOS 27 engine must draw, and switching in either direction must leave nothing behind:
// no class, no filter, no error. Every step is also checked against the page's own error log.
//   npm install --no-save playwright && npx playwright install chromium     (once)
//   node scripts/ui-glass-engine.js          CHROMIUM_PATH=/path/to/chrome to use a browser you already have
//   GLASS_SHOT=/some/dir node scripts/ui-glass-engine.js     also writes a picture of each step there
//   PART=a|b|c|restart node scripts/ui-glass-engine.js        only one part of it (the whole run takes a few minutes on a computer with no graphics card)
// Not part of `npm test` (it needs a browser, not just node). Exits with 1 and says what failed.
'use strict';
const assert = require('assert');
const h = require('./_harness');
const { open, enter, tab, settingsPage, wait, chromium, serve, state } = h;

const BG = { 'aula.bgPreset': 'pexels-mutecevvil-22931876.jpg', 'aula.bgOpacity': '0.7' };
const SHOT = process.env.GLASS_SHOT || '';

const read = (page) =>
  page.evaluate(() => {
    const root = document.documentElement;
    const G = window.AulaGlass;
    const seg = document.querySelector('#segGlassEngine');
    const lit = [...seg.querySelectorAll('.seg-btn')].filter((b) => b.getAttribute('aria-checked') === 'true').map((b) => b.dataset.glassEngine);
    let saved = null;
    try {
      const raw = (window.aulaHost && window.aulaHost.loadMemory && window.aulaHost.loadMemory()['aula.prefs']) ?? localStorage.getItem('aula.prefs');
      saved = JSON.parse(raw || '{}').glassEngine ?? null;
    } catch (_) {}
    return {
      lit,
      cls: { ios27: root.classList.contains('ag-ios27'), glass: root.classList.contains('glass'), gpu: root.classList.contains('glass-gpu'), normal: root.classList.contains('glass-normal') },
      engine: G.engine(),
      active: G.engineActive(),
      blocked: G.engineBlocked(),
      hint: document.querySelector('#glassEngineHint').textContent,
      saved,
      gpuSurfaces: document.querySelectorAll('.ag-gpu, .ag-panel.ag-gpu').length,
      surfaces: document.querySelectorAll('.ag, .ag-panel').length,
      rootFilter: root.style.getPropertyValue('--ag-filter'),
      rim: getComputedStyle(root).getPropertyValue('--ag-rim').replace(/\s+/g, ' ').trim(),
    };
  });

async function setup() {
  const page = await open('demo', { theme: 'dark', extra: { style: 'glass' }, memory: BG });
  const shot = async (name, el = '#glassSection') => {
    if (!SHOT) return null;
    await wait(500);
    const loc = page.locator(el);
    await loc.scrollIntoViewIfNeeded();
    await loc.screenshot({ path: require('path').join(SHOT, `glass-engine-${name}.png`) });
  };
  const noErrors = (when) => assert.deepEqual(page.errors, [], `no errors ${when}: ${page.errors.join(' | ').slice(0, 600)}`);
  await enter(page);
  await tab(page, 'settings');
  await settingsPage(page, 'theme');
  await page.locator('#glassSection').scrollIntoViewIfNeeded();
  await wait(500);
  return { page, shot, noErrors };
}

// a. the switch: Original is the default and untouched, iOS 27 draws, and going back leaves the old edge exactly as it was
async function partA(browserHasGpu) {
  const { page, shot, noErrors } = await setup();
  let s = await read(page);
  assert.deepEqual(s.lit, ['original'], 'Original is the default engine');
  assert.equal(s.cls.ios27, false, 'no iOS 27 class with the original engine');
  assert.equal(s.engine, 'original');
  assert.equal(s.active, 'original');
  assert.equal(s.blocked, false);
  assert.match(s.hint, /^Original is the glass/);
  assert.equal(await page.locator('#segGlassEngine .seg-btn').count(), 2);
  const originalRim = s.rim;
  noErrors('at the start');
  await shot('1-original-start');
  console.log(`  graphics card drawing the glass: ${s.cls.gpu ? 'yes' : 'no'} (${s.gpuSurfaces} surfaces of ${s.surfaces})`);

  await page.click('#segGlassEngine [data-glass-engine="ios27"]');
  await wait(700);
  s = await read(page);
  assert.deepEqual(s.lit, ['ios27']);
  assert.equal(s.saved, 'ios27', 'the engine is saved');
  assert.equal(s.cls.ios27, true, 'the iOS 27 class is on');
  assert.equal(s.cls.glass, true);
  assert.equal(s.engine, 'ios27');
  assert.equal(s.active, 'ios27', `iOS 27 is drawing (blocked: ${s.blocked})`);
  assert.equal(s.blocked, false);
  assert.match(s.hint, /^Original is the glass/);
  assert.ok(s.surfaces > 5, 'the surfaces are still glass');
  assert.notEqual(s.rim, originalRim, 'the edge is painted differently');
  assert.ok(/rgba?\(0(,| )\s*0(,| )\s*0/.test(s.rim), 'the darkened edge is in the rim: ' + s.rim);
  noErrors('after picking iOS 27');
  await shot('2-ios27');
  if (browserHasGpu) {
    assert.equal(s.cls.gpu, true, 'the graphics card is still drawing');
    assert.ok(s.gpuSurfaces > 5, 'the surfaces are still drawn by the graphics card');
  }

  await page.click('#segGlassEngine [data-glass-engine="original"]');
  await wait(700);
  s = await read(page);
  assert.deepEqual(s.lit, ['original']);
  assert.equal(s.saved, 'original');
  assert.equal(s.cls.ios27, false, 'the iOS 27 class is gone');
  assert.equal(s.active, 'original');
  assert.equal(s.rim, originalRim, 'the original edge is back, exactly');
  noErrors('after going back to Original');
  await shot('3-original-again');
  await page.ctx.close();
  console.log('  ok (switching)');
}

// b. iOS 27 through the other glass settings: the looks, the edge shape, the light path (Refraction 0), and back to a bending glass
async function partB() {
  const { page, shot, noErrors } = await setup();
  await page.click('#segGlassEngine [data-glass-engine="ios27"]');
  await wait(600);
  let s;
  for (const look of ['clear', 'frosted', 'default']) {
    await page.click(`#segGlass [data-glass-preset="${look}"]`);
    await wait(500);
    s = await read(page);
    assert.equal(s.active, 'ios27', `still iOS 27 after the ${look} look`);
    assert.equal(s.cls.ios27, true);
    noErrors(`after the ${look} look`);
    await shot(`4-ios27-${look}`);
  }
  await page.click('#glassCustomBtn'); // the edge shape is under Customise
  await wait(400);
  for (const shape of ['squircle', 'circle']) {
    await page.click(`#segGlassShape [data-glass-shape="${shape}"]`);
    await wait(500);
    s = await read(page);
    assert.equal(s.active, 'ios27', `still iOS 27 with the ${shape} edge`);
    noErrors(`after the ${shape} edge`);
    await shot(`5-ios27-${shape}`);
  }
  // Refraction 0: nothing to bend, the light paint draws; iOS 27 must still apply (blur and a painted edge)
  await page.evaluate(() => window.AulaGlass.setParams({ amount: 0 }));
  await wait(700);
  s = await read(page);
  assert.equal(s.cls.normal, true, 'Refraction 0 is the light paint');
  assert.equal(s.cls.ios27, true, 'iOS 27 applies to the light paint');
  assert.ok(/rgba?\(255(,| )\s*255(,| )\s*255(,| \/)\s*0\.62\)/.test(s.rim), 'the light paint has the crisp highlight: ' + s.rim);
  assert.ok(/blur\(/.test(s.rootFilter), 'one blur on the page');
  noErrors('with Refraction 0');
  await shot('6-ios27-light-path');
  await page.evaluate(() => window.AulaGlass.setParams({ amount: 60 }));
  await wait(700);
  s = await read(page);
  assert.equal(s.cls.normal, false);
  assert.equal(s.active, 'ios27');
  noErrors('after Refraction came back');
  await page.ctx.close();
  console.log('  ok (looks, edge shapes, light path)');
}

// c. the other Settings pages in iOS 27, then the original again on the same page
async function partC() {
  const { page, noErrors } = await setup();
  const original = (await read(page)).rim;
  await page.click('#segGlassEngine [data-glass-engine="ios27"]');
  await wait(600);
  for (const p of ['app', 'keyboard', 'debug', 'theme']) {
    console.log('   settings >', p);
    await settingsPage(page, p);
    await wait(400);
    noErrors(`on settings > ${p} in iOS 27`);
  }
  await page.click('#segGlassEngine [data-glass-engine="original"]');
  await wait(600);
  const s = await read(page);
  assert.equal(s.cls.ios27, false);
  assert.equal(s.rim, original);
  noErrors('after the whole round trip');
  await page.ctx.close();
  console.log('  ok (pages)');
}

// The saved choice is read before the first paint: a start with iOS 27 saved has the class on, a start with nothing saved does not
async function restart() {
  const old = await open('demo', { theme: 'dark', extra: { style: 'glass', glassEngine: 'ios27' }, memory: BG });
  await enter(old);
  await wait(900);
  let s = await old.evaluate(() => ({ cls: document.documentElement.classList.contains('ag-ios27'), engine: window.AulaGlass.engine(), active: window.AulaGlass.engineActive() }));
  assert.deepEqual(s, { cls: true, engine: 'ios27', active: 'ios27' }, 'iOS 27 is lit again after a restart');
  assert.deepEqual(old.errors, [], 'no errors after a restart in iOS 27: ' + old.errors.join(' | ').slice(0, 400));
  await old.ctx.close();

  // a junk value is the original
  const junk = await open('demo', { theme: 'dark', extra: { style: 'glass', glassEngine: 'bogus' }, memory: BG });
  await enter(junk);
  await wait(600);
  s = await junk.evaluate(() => ({ cls: document.documentElement.classList.contains('ag-ios27'), engine: window.AulaGlass.engine() }));
  assert.deepEqual(s, { cls: false, engine: 'original' });
  await junk.ctx.close();

  // the Classic UI never gets any of it
  const classic = await open('demo', { theme: 'dark', extra: { style: 'classic', glassEngine: 'ios27' }, memory: BG });
  await enter(classic);
  await wait(600);
  s = await classic.evaluate(() => ({ cls: document.documentElement.classList.contains('ag-ios27'), glass: document.documentElement.classList.contains('glass') }));
  assert.deepEqual(s, { cls: false, glass: false }, 'Classic carries no glass class at all');
  await classic.ctx.close();
  console.log('  ok (restart)');
}

(async () => {
  const { server, base } = await serve();
  state.base = base;
  state.browser = await chromium.launch({
    headless: true,
    executablePath: process.env.CHROMIUM_PATH || undefined,
    args: ['--force-color-profile=srgb', '--hide-scrollbars', '--disable-lcd-text', '--ignore-gpu-blocklist', '--enable-unsafe-swiftshader', '--use-angle=swiftshader'],
  });
  // is there WebGL at all in this browser? (a card that has none leaves the SVG filters drawing, and the checks that need the card are skipped)
  const probe = await state.browser.newPage();
  const hasGpu = await probe.evaluate(() => !!document.createElement('canvas').getContext('webgl'));
  await probe.close();
  console.log(`  WebGL in this browser: ${hasGpu ? 'yes' : 'no'}`);
  let failed = false;
  const parts = [
    ['a', 'switching', () => partA(hasGpu)],
    ['b', 'looks, edge shapes, light path', partB],
    ['c', 'pages', partC],
    ['restart', 'restart', restart],
  ].filter(([k]) => !process.env.PART || process.env.PART === 'all' || process.env.PART === k);
  for (const [, name, fn] of parts) {
    try {
      await fn();
    } catch (e) {
      failed = true;
      console.error('  FAILED', name, String(e.message || e).split('\n').slice(0, 6).join('\n    '));
    }
  }
  await state.browser.close();
  server.close();
  if (failed) process.exit(1);
  console.log('glass engine: all checks passed');
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
