'use strict';

/*
 * Settings, Debugging, Connection log, Save log. The F75 (dongle or cable) is run by the engine session, which logs every interface it tries.
 * The F75 HE and the F75 Max are run by their own sessions, which never write there, so with one of them plugged in the log was empty and the
 * button only said "Nothing has been logged yet". It now always saves something: the session's own log when there is one, else the interfaces
 * the app can see and the traffic recorder's last lines.
 */

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const app = fs.readFileSync(path.join(__dirname, '..', 'src', 'js', 'app.js'), 'utf8');

test('Save all logs builds one text with buildAllLogs (which uses buildConnectionLog, so an empty F75 session log is no reason to save nothing)', () => {
  const handler = app.match(/\$\('#devAllLogs'\)\.addEventListener\('click', async \(\) => \{[\s\S]*?\n    \}\);/)[0];
  assert.match(handler, /await buildAllLogs\(\)/);
  assert.doesNotMatch(handler, /Nothing has been logged yet/);
  const all = app.match(/async function buildAllLogs\(\) \{[\s\S]*?\n  \}\n/)[0];
  assert.match(all, /await buildCompatReport\(\{ combined: true \}\)/);
  assert.match(all, /await buildConnectionLog\(\{ combined: true \}\)/);
  assert.doesNotMatch(app, /aula-connection-log-|aula-compatibility-report-/, 'no separate export files any more');
});

test('buildConnectionLog: the session log when it has lines, else the visible interfaces and the recorder\'s last lines', () => {
  const fn = app.match(/async function buildConnectionLog\(opts = \{\}\) \{[\s\S]*?\n  \}\n/)[0];
  assert.match(fn, /const own = session\.exportLog\(\);\s*if \(own\) return own;/, 'the F75 session\'s own log is kept as it was');
  assert.match(fn, /usbDeviceLines\(\)/, 'the interfaces the app can see');
  assert.match(fn, /AulaCapture\.reportText\(300\)/, 'the recorder\'s last lines carry the HE and Max sessions\' own notes');
  assert.match(fn, /catch \(_\)/, 'a recorder that fails does not stop the log from being saved');
});

test('the compatibility report and the connection log share one list of USB devices', () => {
  assert.equal((app.match(/async function usbDeviceLines\(\)/g) || []).length, 1);
  const report = app.match(/async function buildCompatReport\(opts = \{\}\) \{[\s\S]*?\n  \}\n/)[0];
  assert.match(report, /lines\.push\(\.\.\.\(await usbDeviceLines\(\)\)\)/);
});

test('inside the one file the connection log and the recorder lines are not repeated (they have their own sections)', () => {
  const report = app.match(/async function buildCompatReport\(opts = \{\}\) \{[\s\S]*?\n  \}\n/)[0];
  assert.match(report, /if \(!opts\.combined\) lines\.push\('', 'Connection log:'/, 'the embedded connection log only when the report is built on its own');
  assert.match(report, /reportText\(opts\.combined \? 0 : 200\)/, 'no last-lines copy of the recording when the whole recording follows');
  const conn = app.match(/async function buildConnectionLog\(opts = \{\}\) \{[\s\S]*?\n  \}\n/)[0];
  assert.match(conn, /if \(opts\.combined\) return /);
});
