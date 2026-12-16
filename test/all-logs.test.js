'use strict';

/*
 * Settings > Debugging > Diagnostics > Save all logs: ONE file instead of three exports (connection log, compatibility report, traffic
 * recording). The page builds sections 1 and 2, the main program adds the whole recording as section 3 (capture:save-all, tested in
 * capture-main.test.js).
 */

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const root = path.join(__dirname, '..');
const read = (f) => fs.readFileSync(path.join(root, f), 'utf8');
const html = read('src/index.html');
const app = read('src/js/app.js');

const NEW_TEXTS = [
  'All logs',
  'One file with everything a developer needs: the compatibility report, the connection log and the whole traffic recording. Nothing personal: keyboard reports only, never what you type.',
  'Save all logs',
  'Saved: one file with everything. It contains no personal data.',
  'Save all logs (Diagnostics, above) puts this whole recording into the one file to send to the developer. It holds keyboard reports only, never what you type.',
];

test('the Debugging page has one Save all logs button and none of the three old export buttons', () => {
  assert.equal((html.match(/id="devAllLogs"/g) || []).length, 1);
  for (const id of ['devLog', 'devReport', 'capCopy']) assert.ok(!html.includes(`id="${id}"`), id);
  const at = (s) => html.indexOf(s);
  assert.ok(at('id="devAllLogs"') > at('id="setpage-debug"'), 'it is on the Debugging page');
  assert.ok(at('id="devAllLogs"') < at('id="capSection"'), 'it is in Diagnostics, above the Traffic recorder');
  for (const id of ['devLog', 'devReport', 'capCopy']) assert.ok(!app.includes(`#${id}`) && !read('src/js/capture-ui.js').includes(`#${id}`), `no code still looks for #${id}`);
});

test('the file is built in three sections and a failed save is reported, not silent', () => {
  const all = app.match(/async function buildAllLogs\(\) \{[\s\S]*?\n  \}\n/)[0];
  for (const t of ['1. COMPATIBILITY REPORT', '2. CONNECTION LOG']) assert.ok(all.includes(t), t);
  assert.match(all, /In this file: 1\. compatibility report, 2\. connection log, 3\. traffic recording\./);
  const handler = app.match(/\$\('#devAllLogs'\)\.addEventListener\('click', async \(\) => \{[\s\S]*?\n    \}\);/)[0];
  assert.match(handler, /C\.hasHost && C\.saveAll/, 'the desktop app adds the recording');
  assert.match(handler, /3\. TRAFFIC RECORDING/, 'a browser tab (no recorder) still gets all three sections');
  assert.match(handler, /Could not save the file/);
  assert.match(handler, /allLogsBusy/, 'a double click does not save twice');
});

test('the bridge offers saveAll and no longer saveCopy', () => {
  const pre = read('preload.js');
  assert.match(pre, /saveAll: \(text\) => ipcRenderer\.invoke\('capture:save-all'/);
  assert.doesNotMatch(pre, /saveCopy|capture:save-copy/);
  const cap = read('src/js/capture.js');
  assert.match(cap, /saveAll: \(text\) => \(host && host\.saveAll \? host\.saveAll\(text\) : Promise\.resolve\(false\)\)/);
  assert.doesNotMatch(cap, /saveCopy/);
});

test('the recorder card text says where the recording goes now', () => {
  assert.doesNotMatch(html, /Send the newest file to the developer/);
  assert.ok(html.includes(NEW_TEXTS[4]));
});

test('every new text is translated to Russian and Arabic', () => {
  for (const code of ['ru', 'ar']) {
    const ctx = { window: { addEventListener() {}, aulaHost: { loadMemory: () => ({ 'aula.lang': code }) } }, document: { readyState: 'complete', body: null, documentElement: { setAttribute() {}, classList: { toggle() {} }, dataset: {} } }, localStorage: { getItem: () => null, setItem() {} } };
    ctx.window.window = ctx.window;
    vm.createContext(ctx);
    for (const f of ['src/js/i18n.js', 'src/js/i18n-ru.js', 'src/js/i18n-ar.js']) vm.runInContext(read(f), ctx, { filename: f });
    for (const s of NEW_TEXTS) assert.notEqual(ctx.window.AulaI18n.t(s), s, `${code}: ${s}`);
  }
});

test('the README points to the one button and has no changelog about it', () => {
  const readme = read('README.md');
  assert.match(readme, /Save all logs/);
  assert.doesNotMatch(readme, /Save compatibility report|Save a copy/);
});
