// Settings, Theme, "Customisation screen" > Open: the "Which UI do you want to use?" screen again, checked in a real browser. It opens from the app on the style
// in use, Back and Escape return to the app with nothing changed, Continue applies a different choice and returns to the app, and Start never asks again.
//   npm install --no-save playwright && npx playwright install chromium     (once)
//   node scripts/ui-style-again.js        CHROMIUM_PATH=/path/to/chrome to use a browser you already have; SHOTS=/dir keeps the pictures
// Not part of `npm test` (it needs a browser). Exits with 1 and says what failed.
'use strict';
const assert = require('assert');
const h = require('./_harness');
const { open, enter, tab, wait, check, state, chromium, serve } = h;

const shot = async (page, name) => { if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/${name}.png` }); };
const where = (page) => page.evaluate(() => ({
  screen: document.querySelector('.shell').dataset.screen,
  style: window.aulaApp.prefs.style,
  asked: window.aulaApp.prefs.styleAsked,
  picked: (document.querySelector('.sp-card[aria-checked="true"]') || {}).dataset ? document.querySelector('.sp-card[aria-checked="true"]').dataset.styleChoice : null,
}));
const rowVisible = (page) => page.evaluate(() => { const r = document.getElementById('styleAgainRow'); return !!r && !r.hidden && r.offsetHeight > 0; });
const reopen = async (page) => {
  await page.evaluate(() => document.getElementById('styleAgain').scrollIntoView({ block: 'center' }));
  await wait(200);
  await page.click('#styleAgain');
  await page.waitForFunction(() => document.querySelector('.shell').dataset.screen === 'style');
  await wait(1200);
};

async function run(style) {
  const page = await open('demo', { theme: 'dark', extra: { style } });
  page.on('crash', () => console.error('the page crashed'));
  await enter(page);
  const t = (m) => `[style again, ${style}] ${m}`;

  // 1. the button is on Settings, Theme, under the UI choice
  await tab(page, 'settings', 700);
  await page.click('[data-set-page="theme"]');
  await wait(500);
  assert.ok(await rowVisible(page), t('the Customisation screen row is on the Theme page'));
  await shot(page, `${style}-1-settings`);

  // 2. Open: the question, on the style in use, over the app that is still there
  await reopen(page);
  let w = await where(page);
  assert.equal(w.screen, 'style', t('the question is on screen'));
  assert.equal(w.picked, style, t(`it opens on the style in use (${style})`));
  assert.equal(w.asked, true, t('styleAsked was already true and stays so'));
  assert.ok(await page.evaluate(() => !!document.querySelector('.sp-live')), t('the live picture is made'));
  await shot(page, `${style}-2-question`);

  // 3. Back: the app again, nothing changed, the Settings page is where it was
  await page.click('#hmBack');
  await page.waitForFunction(() => document.querySelector('.shell').dataset.screen === 'app');
  await wait(900);
  w = await where(page);
  assert.equal(w.style, style, t('Back changes nothing'));
  assert.ok(await page.evaluate(() => !document.querySelector('.sp-live')), t('the live picture stopped costing anything'));
  assert.equal(await page.evaluate(() => window.aulaApp.session.connected || window.aulaApp.prefs.demo), true, t('still connected'));
  await shot(page, `${style}-3-back`);

  // 4. Escape does the same
  await reopen(page);
  await page.keyboard.press('Escape');
  await page.waitForFunction(() => document.querySelector('.shell').dataset.screen === 'app');
  await wait(600);
  assert.equal((await where(page)).style, style, t('Escape changes nothing'));

  // 5. pick the other style: nothing is applied until Continue, then it is, and the app is back
  const other = style === 'glass' ? 'classic' : 'glass';
  await reopen(page);
  await page.click(`.sp-card[data-style-choice="${other}"]`);
  await wait(500);
  assert.equal((await where(page)).style, style, t('picking a card applies nothing yet'));
  await shot(page, `${style}-4-picked-${other}`);
  await page.click('#spGo');
  await page.waitForFunction(() => document.querySelector('.shell').dataset.screen === 'app');
  await wait(1200);
  w = await where(page);
  assert.equal(w.style, other, t(`Continue applied ${other}`));
  assert.equal(w.asked, true);
  assert.equal(await page.evaluate(() => document.documentElement.classList.contains('glass')), other === 'glass', t('the page really switched'));
  await shot(page, `${style}-5-after-continue`);

  // 6. the Start screen never asks again: Aula logo -> devices is the devices (the question is not in the way)
  assert.equal(await page.evaluate(() => window.aulaApp.styleOwed()), false, t('nobody is asked on Start'));

  check(page, `style again ${style}`);
  await page.ctx.close();
  console.log(`  ok (${style})`);
}

const launch = () => chromium.launch({ headless: true, executablePath: process.env.CHROMIUM_PATH || undefined, args: ['--force-color-profile=srgb', '--hide-scrollbars', '--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });

(async () => {
  const { server, base } = await serve();
  state.base = base;
  state.browser = await launch();
  let failed = false;
  try {
    for (const style of ['classic', 'glass']) await run(style);
  } catch (e) {
    failed = true;
    console.error('  FAILED', String(e.stack || e).split('\n').slice(0, 6).join('\n    '));
  }
  await state.browser.close().catch(() => {});
  server.close();
  if (failed) process.exit(1);
  console.log('style again: all checks passed');
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
