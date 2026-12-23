'use strict';

/*
 * GitHub issue #5: the AppImage showed a transparent window on a computer where `unshare -Ur true` works but mounting /proc in
 * the new namespace is blocked. The launcher then does not add --no-sandbox, and the switch main.js appends is too late for
 * Chromium's zygotes, so every renderer died on /dev/shm. The app now starts itself once more with a real --no-sandbox argument
 * when the stronger check fails. These tests cover the decision, and that main.js and package.json use it in the right order.
 */

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const { spawnSync } = require('node:child_process');
const S = require('../appimage-sandbox');

const root = path.join(__dirname, '..');
const read = (f) => fs.readFileSync(path.join(root, f), 'utf8');

const APPIMAGE = '/home/me/Aula-Control-x86_64.AppImage';
const ARGV = ['/tmp/.mount_AulaCoXYZ/aula-control'];
const ask = (over) => S.shouldRelaunchWithoutSandbox({ platform: 'linux', env: { APPIMAGE }, argv: ARGV, probe: () => false, ...over });

// ---- the namespace check -------------------------------------------------------------------------------------------------

test('the check runs the same command as the report: user + map-root-user + mount + mount-proc', () => {
  let seen;
  const ok = S.mountNamespaceWorks((cmd, args, opts) => {
    seen = { cmd, args, opts };
    return { status: 0 };
  });
  assert.equal(ok, true);
  assert.equal(seen.cmd, 'unshare');
  assert.deepEqual(seen.args, ['--user', '--map-root-user', '--mount', '--mount-proc', 'true']);
  assert.ok(seen.opts.timeout > 0, 'a stuck check cannot hold the start-up for ever');
});

test('mounting /proc refused (the reported computer), a missing unshare, a timeout or a crash all count as "does not work"', () => {
  assert.equal(S.mountNamespaceWorks(() => ({ status: 1 })), false, 'unshare: mount /proc failed');
  assert.equal(S.mountNamespaceWorks(() => ({ status: null, error: Object.assign(new Error('spawn unshare ENOENT'), { code: 'ENOENT' }) })), false);
  assert.equal(S.mountNamespaceWorks(() => ({ status: null, error: Object.assign(new Error('timed out'), { code: 'ETIMEDOUT' }) })), false);
  assert.equal(S.mountNamespaceWorks(() => { throw new Error('boom'); }), false);
  assert.equal(S.mountNamespaceWorks(() => undefined), false);
});

test('the real check never throws on this computer', () => {
  assert.equal(typeof S.mountNamespaceWorks(), 'boolean');
});

// ---- when the app starts itself again --------------------------------------------------------------------------------------

test('an AppImage without the argument, on a computer where the namespace check fails, restarts itself', () => {
  assert.equal(ask(), true);
});

test('where the namespace check passes, the sandbox is left alone and nothing restarts', () => {
  assert.equal(ask({ probe: () => true }), false);
});

test('the check is not even run when the answer is already known', () => {
  const never = () => { throw new Error('probe must not run'); };
  assert.equal(ask({ probe: never, argv: [...ARGV, '--no-sandbox'] }), false, 'the launcher already passed the argument');
  assert.equal(ask({ probe: never, env: { APPIMAGE } , argv: [...ARGV, '--hidden', '--no-sandbox'] }), false);
  assert.equal(ask({ probe: never, platform: 'win32' }), false);
  assert.equal(ask({ probe: never, platform: 'darwin' }), false);
  assert.equal(ask({ probe: never, env: {} }), false, 'the installed .deb is not an AppImage and keeps its sandbox');
  assert.equal(ask({ probe: never, env: { APPIMAGE, [S.GUARD]: '1' } }), false, 'it has restarted once already');
});

test('the restart keeps the arguments the person gave and adds --no-sandbox', () => {
  assert.deepEqual(S.relaunchArgs(ARGV), ['--no-sandbox']);
  assert.deepEqual(S.relaunchArgs([...ARGV, '--hidden']), ['--hidden', '--no-sandbox']);
});

test('the restarted app does not restart again (argument present, so no loop)', () => {
  const again = S.relaunchArgs([...ARGV, '--hidden']);
  assert.equal(ask({ argv: [...ARGV, ...again] }), false);
});

// ---- how the restart is started (GitHub issue #6) ------------------------------------------------------------------------------

const fakeChild = (pid) => ({ pid, on() {}, unref() { this.unreffed = true; } });

test('the restart runs the AppImage file itself, detached, with the arguments and the once-only mark', () => {
  const env = { APPIMAGE, HOME: '/home/me' };
  const child = fakeChild(123);
  let seen;
  const ok = S.relaunchWithoutSandbox({ env, argv: [...ARGV, '--hidden'], run: (cmd, args, opts) => { seen = { cmd, args, opts }; return child; } });
  assert.equal(ok, true);
  assert.equal(seen.cmd, APPIMAGE);
  assert.deepEqual(seen.args, ['--hidden', '--no-sandbox']);
  assert.deepEqual(seen.opts, { detached: true, stdio: 'ignore', env: { ...env, [S.GUARD]: '1' } });
  assert.equal(child.unreffed, true);
});

test('a restart that could not be started says so', () => {
  const go = (run) => S.relaunchWithoutSandbox({ env: { APPIMAGE }, argv: ARGV, run });
  assert.equal(go(() => fakeChild(undefined)), false);
  assert.equal(go(() => { throw new Error('boom'); }), false);
});

test('the restarted program outlives the app and may still gain privileges (fusermount3 needs that)', { skip: process.platform !== 'linux' }, async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'aula-relaunch-'));
  const out = path.join(dir, 'out');
  const fake = path.join(dir, 'Fake.AppImage');
  fs.writeFileSync(fake, `#!/bin/sh\nsleep 0.3\n{ grep NoNewPrivs /proc/self/status; echo "$* $${S.GUARD}"; } > "${out}.part"\nmv "${out}.part" "${out}"\n`, { mode: 0o755 });
  // A process of its own stands in for the app: it starts the restart and exits at once, like main.js does.
  const app = `require(${JSON.stringify(path.join(root, 'appimage-sandbox.js'))}).relaunchWithoutSandbox({ env: { ...process.env, APPIMAGE: ${JSON.stringify(fake)} }, argv: ['app', '--hidden'] }); process.exit(0);`;
  assert.equal(spawnSync(process.execPath, ['-e', app]).status, 0);
  for (let i = 0; i < 100 && !fs.existsSync(out); i++) await new Promise((r) => setTimeout(r, 50));
  const mine = /NoNewPrivs:.*/.exec(fs.readFileSync('/proc/self/status', 'utf8'))[0];
  assert.equal(fs.readFileSync(out, 'utf8'), `${mine}\n--hidden --no-sandbox 1\n`);
  fs.rmSync(dir, { recursive: true, force: true });
});

// ---- main.js and package.json ----------------------------------------------------------------------------------------------

test('main.js restarts the AppImage through the AppImage file itself, before the sandbox switch and before the single-instance lock', () => {
  const main = read('main.js');
  const req = main.indexOf("require('./appimage-sandbox')");
  const decide = main.indexOf('appImageSandbox.shouldRelaunchWithoutSandbox(');
  const relaunch = main.indexOf('appImageSandbox.relaunchWithoutSandbox({ env: process.env, argv: process.argv })');
  const exit = main.indexOf('app.exit(started ? 0 : 1)', relaunch);
  const sw = main.indexOf("app.commandLine.appendSwitch('no-sandbox')");
  const lock = main.indexOf('app.requestSingleInstanceLock()');
  for (const [name, at] of Object.entries({ req, decide, relaunch, exit, sw, lock })) assert.ok(at > 0, `${name} is in main.js`);
  assert.ok(req < decide && decide < relaunch && relaunch < exit && exit < sw && sw < lock, 'the order is: decide, restart, exit, then the usual start-up');
  assert.doesNotMatch(main, /app\.relaunch\(/, 'Electron\'s relaunch cannot start an AppImage (issue #6)');
  assert.match(main, /const gotLock = !relaunchingWithoutSandbox && app\.requestSingleInstanceLock\(\);/, 'the instance that is leaving does not take the lock or start up');
  assert.match(main, /if \(gotLock\) app\.whenReady\(\)/, 'no lock, no window');
});

test('the old switch stays for the GPU and utility processes, and the .deb is not touched', () => {
  const main = read('main.js');
  assert.match(main, /process\.platform === 'linux' && process\.env\.APPIMAGE\) app\.commandLine\.appendSwitch\('no-sandbox'\)/);
  assert.equal(S.shouldRelaunchWithoutSandbox({ platform: 'linux', env: {}, argv: ARGV, probe: () => false }), false);
});

test('the built app contains appimage-sandbox.js (main.js loads it at start-up)', () => {
  const pkg = JSON.parse(read('package.json'));
  assert.ok(pkg.build.files.includes('appimage-sandbox.js'), 'listed in build.files, or the built app would not start');
  assert.ok(fs.existsSync(path.join(root, 'appimage-sandbox.js')));
});
