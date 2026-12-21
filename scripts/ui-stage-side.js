// The keyboard picture pushed to one side (js/widgets.js, css/widgets.css), checked in a real browser: in edit mode it can be pulled narrower and
// dragged to the left or the right; it then joins the Lighting grid and the cards that fit fill the room beside it; the side is saved, the picture
// goes back above the page on the other tabs, and Reset layout puts it in the middle again.
//   npm install --no-save playwright && npx playwright install chromium     (once)
//   node scripts/ui-stage-side.js        CHROMIUM_PATH=/path/to/chrome to use a browser you already have; SHOTS=/dir keeps the pictures
// Not part of `npm test` (it needs a browser). Exits with 1 and says what failed.
'use strict';
const assert = require('assert');
const h = require('./_harness');
const { open, enter, tab, wait, check, state, chromium, serve } = h;

const rect = (page, sel) => page.evaluate((s) => { const r = document.querySelector(s).getBoundingClientRect(); return { l: r.left, t: r.top, r: r.right, b: r.bottom, w: r.width, h: r.height }; }, sel);
const where = (page) => page.evaluate(() => {
  const st = document.querySelector('.stage');
  return { parent: st.parentElement.className, docked: st.hasAttribute('data-wdock'), side: st.dataset.wside || 'center', cols: st.style.getPropertyValue('--st-c') || '12' };
});
const saved = (page) => page.evaluate(() => { try { return JSON.parse(window.aulaHost.loadMemory()['aula.widgets'] || '{}'); } catch (_) { return {}; } });
const shot = async (page, name) => { if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/${name}.png` }); };

async function drag(page, from, to, steps = 14) {
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(to.x, to.y, { steps });
  await wait(120);
  await page.mouse.up();
  await settled(page);
}

// The easings of js/widgets.js (cards sliding, the picture changing size or place) have run out. A browser that draws slowly takes longer than the
// 300 ms they last, so this waits for them instead of for a fixed time.
async function settled(page) {
  await wait(150);
  await page.waitForFunction(() => !document.getAnimations().some((a) => /^wg-/.test(a.id)), null, { timeout: 15000 });
  await wait(100);
}

async function run() {
  const page = await open('demo', { theme: 'dark', extra: { style: 'classic' } });
  page.on('crash', () => console.error('the page crashed'));
  await enter(page);
  await tab(page, 'lighting', 900);
  const t = (m) => `[stage side] ${m}`;

  // 0. as before: above the cards, full width, not in the grid
  let w = await where(page);
  assert.equal(w.parent, 'main', t('the picture starts above the cards'));
  assert.ok(!w.docked && w.side === 'center');

  // 1. edit mode: pull the corner handle in, the picture gets narrower and stays centred
  await page.click('#wgEdit');
  await wait(400);
  const g0 = await rect(page, '.stage .wg-grip');
  await drag(page, { x: g0.l + g0.w / 2, y: g0.t + g0.h / 2 }, { x: g0.l + g0.w / 2 - 330, y: g0.t + g0.h / 2 });
  w = await where(page);
  assert.ok(+w.cols < 12 && +w.cols >= 7, t(`narrower: ${w.cols} columns`));
  assert.equal(w.parent, 'main', t('narrow and centred it still sits above the cards'));
  await shot(page, '1-narrow');

  // 2. drag it to the left: it is in the grid now, at the left edge, and a card sits beside it
  let s = await rect(page, '.stage');
  await drag(page, { x: s.l + s.w / 2, y: s.t + s.h / 2 }, { x: s.l - 400, y: s.t + s.h / 2 });
  w = await where(page);
  assert.equal(w.side, 'start', t('pushed to the start'));
  assert.ok(w.docked && w.parent.includes('wgrid'), t('it is a card of the grid now'));
  s = await rect(page, '.stage');
  const grid = await rect(page, '.wgrid');
  assert.ok(Math.abs(s.l - grid.l) < 2, t(`at the left edge of the grid (${s.l} vs ${grid.l})`));
  const beside = await page.evaluate(() => {
    const st = document.querySelector('.stage').getBoundingClientRect();
    return [...document.querySelectorAll('.wgrid > .wg')].filter((c) => c.offsetHeight).map((c) => {
      const r = c.getBoundingClientRect();
      return { id: c.dataset.wid, l: Math.round(r.left), t: Math.round(r.top), b: Math.round(r.bottom), st: [Math.round(st.left), Math.round(st.top), Math.round(st.right), Math.round(st.bottom)], beside: r.left >= st.right - 1 && r.top < st.bottom - 10 && r.bottom > st.top + 10, overlap: !(r.right <= st.left || r.left >= st.right || r.bottom <= st.top || r.top >= st.bottom) };
    });
  });
  assert.ok(beside.some((c) => c.beside), t(`a card fills the room beside the picture: ${JSON.stringify(beside)}`));
  assert.ok(!beside.some((c) => c.overlap), t('no card is drawn over the picture'));
  await shot(page, '2-left');
  assert.ok((await saved(page)).stage && (await saved(page)).stage.s === 'start', t(`saved: ${JSON.stringify(await saved(page))}`));

  // 3. drag it to the right
  s = await rect(page, '.stage');
  await drag(page, { x: s.l + s.w / 2, y: s.t + s.h / 2 }, { x: s.r + 600, y: s.t + s.h / 2 });
  w = await where(page);
  assert.equal(w.side, 'end', t('pushed to the end'));
  s = await rect(page, '.stage');
  const gr = await rect(page, '.wgrid');
  assert.ok(Math.abs(s.r - gr.r) < 2, t(`at the right edge of the grid (${s.r} vs ${gr.r})`));
  const left = await page.evaluate(() => {
    const st = document.querySelector('.stage').getBoundingClientRect();
    return [...document.querySelectorAll('.wgrid > .wg')].filter((c) => c.offsetHeight).some((c) => { const r = c.getBoundingClientRect(); return r.right <= st.left + 1 && r.top < st.bottom - 10 && r.bottom > st.top + 10; });
  });
  assert.ok(left, t('a card sits to the left of the picture'));
  const grip = await page.evaluate(() => { const g = document.querySelector('.stage > .wg-grip').getBoundingClientRect(), r = document.querySelector('.stage').getBoundingClientRect(); return { onLeft: g.left - r.left < 5 }; });
  assert.ok(grip.onLeft, t('its handle is on the bottom-left corner, the free one'));
  await shot(page, '3-right');

  // 3b. pulling that handle to the left makes it wider (it stays against the right edge)
  const wBefore = (await rect(page, '.stage')).w;
  const gg = await rect(page, '.stage .wg-grip');
  await drag(page, { x: gg.l + gg.w / 2, y: gg.t + gg.h / 2 }, { x: gg.l + gg.w / 2 - 120, y: gg.t + gg.h / 2 });
  const wAfter = await rect(page, '.stage');
  assert.ok(wAfter.w > wBefore + 20, t(`wider: ${wBefore} -> ${wAfter.w}`));
  assert.ok(Math.abs(wAfter.r - gr.r) < 2, t('still against the right edge'));

  // 4. arrow keys: Left moves it one place (right edge -> middle -> left edge)
  await page.focus('.stage');
  await page.keyboard.press('ArrowLeft');
  await settled(page);
  assert.equal((await where(page)).side, 'center', t('ArrowLeft from the right edge: the middle'));
  await page.focus('.stage');
  await page.keyboard.press('ArrowLeft');
  await settled(page);
  assert.equal((await where(page)).side, 'start', t('ArrowLeft again: the left edge'));

  // 5. Done: it stays in the grid, and the layout is saved
  await page.click('#wgDone');
  await wait(600);
  w = await where(page);
  assert.ok(w.docked && w.side === 'start', t('after Done it is still beside the cards'));

  // 6. another tab: back above the page (at the same edge); coming back to Lighting it is in the grid again
  await tab(page, 'perkey', 900);
  w = await where(page);
  assert.equal(w.parent, 'main', t('on the other tabs it is above the page'));
  assert.equal(w.side, 'start');
  const pk = await rect(page, '.stage');
  const main = await rect(page, '.main');
  assert.ok(pk.l - main.l < 30, t('and at the left edge there too'));
  await tab(page, 'lighting', 900);
  w = await where(page);
  assert.ok(w.docked && w.parent.includes('wgrid'), t('back on Lighting it is in the grid again'));
  await shot(page, '4-after-done');

  // 7. Reset layout: back in the middle, full width, above the cards
  await page.click('#wgEdit');
  await wait(400);
  await page.click('#wgReset');
  await settled(page);
  w = await where(page);
  assert.equal(w.parent, 'main', t('Reset layout puts the picture above the cards'));
  assert.equal(w.side, 'center');
  assert.ok(!(await saved(page)).stage, t('nothing is saved for the default'));
  await page.click('#wgDone');
  await wait(300);

  check(page, 'stage side');
  await page.ctx.close();
  console.log('  ok');
}

// Classic needs no WebGL, so no software GL here: that would draw a frame every second or so and the easings would take as long.
const launch = () => chromium.launch({ headless: true, executablePath: process.env.CHROMIUM_PATH || undefined, args: ['--force-color-profile=srgb', '--hide-scrollbars'] });

(async () => {
  const { server, base } = await serve();
  state.base = base;
  state.browser = await launch();
  let failed = false;
  try {
    await run();
  } catch (e) {
    failed = true;
    console.error('  FAILED', String(e.stack || e).split('\n').slice(0, 6).join('\n    '));
  }
  await state.browser.close().catch(() => {});
  server.close();
  if (failed) process.exit(1);
  console.log('stage side: all checks passed');
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
