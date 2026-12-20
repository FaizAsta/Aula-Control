'use strict';

/*
 * The kept GIFs of GIF lighting, the file side (gifstore.js): a real folder, real files. Only the names gif-core.js makes are ever read,
 * written or deleted, and nothing outside the folder can be reached.
 */

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const store = require('../gifstore.js');
const G = require('../src/js/gif-core.js');
const enc = require('../src/js/gifenc.js');

function tmp() {
  return fs.mkdtempSync(path.join(os.tmpdir(), 'aula-gif-'));
}

function gif() {
  const rgba = new Uint8ClampedArray(4 * 2 * 4).fill(200);
  return enc.encode([{ rgba, ms: 100 }, { rgba, ms: 100 }], { width: 4, height: 2 });
}

test('save keeps the bytes under a name made by this app, and read gives them back', async () => {
  const dir = path.join(tmp(), 'gif-lights'); // the folder does not exist yet
  const bytes = gif();
  const r = await store.save(bytes, dir, 1767000000000);
  assert.deepEqual({ ok: r.ok, name: r.name }, { ok: true, name: 'gif-1767000000000.gif' });
  assert.equal(G.isName(r.name), true);
  assert.deepEqual(fs.readdirSync(dir), [r.name]);
  const back = await store.read(r.name, dir);
  assert.equal(back.ok, true);
  assert.deepEqual(Array.from(back.data), Array.from(bytes));
});

test('save takes an ArrayBuffer, a typed array or a Buffer, and nothing else', async () => {
  const dir = tmp();
  const bytes = gif();
  assert.equal((await store.save(bytes.buffer.slice(0), dir, 1767000000001)).ok, true);
  assert.equal((await store.save(Buffer.from(bytes), dir, 1767000000002)).ok, true);
  assert.equal((await store.save(Uint8Array.from(bytes), dir, 1767000000003)).ok, true);
  for (const bad of ['GIF89a....', 42, null, undefined, { length: 5 }, []]) {
    const r = await store.save(bad, dir, 1767000000004);
    assert.equal(r.ok, false, String(bad));
  }
  assert.equal(fs.readdirSync(dir).length, 3);
});

test('save refuses a file that is not a GIF, an empty one and one that is too big, and leaves nothing behind', async () => {
  const dir = tmp();
  assert.match((await store.save(Buffer.from('\x89PNG....'), dir)).error, /not a GIF/);
  assert.match((await store.save(Buffer.alloc(0), dir)).error, /empty/);
  const big = Buffer.alloc(G.MAX_BYTES + 1);
  big.write('GIF89a');
  assert.match((await store.save(big, dir)).error, /too big/);
  assert.deepEqual(fs.readdirSync(dir), []);
});

test('a name that is already taken is never overwritten: the next free one is used', async () => {
  const dir = tmp();
  const a = await store.save(gif(), dir, 1767000000000);
  const b = await store.save(gif(), dir, 1767000000000);
  assert.equal(a.name, 'gif-1767000000000.gif');
  assert.equal(b.name, 'gif-1767000000001.gif');
  assert.equal(fs.readdirSync(dir).length, 2);
});

test('read and remove only touch names this app makes, never a path', async () => {
  const base = tmp();
  const dir = path.join(base, 'gif-lights');
  fs.mkdirSync(dir);
  fs.writeFileSync(path.join(base, 'secret.gif'), gif()); // next to the folder, not in it
  fs.writeFileSync(path.join(dir, 'notes.txt'), 'mine');
  fs.writeFileSync(path.join(dir, 'bg-1767000000000.gif'), gif()); // a background GIF belongs to another feature
  for (const bad of ['../secret.gif', '..\\secret.gif', '/etc/passwd', 'notes.txt', 'bg-1767000000000.gif', 'gif-1.gif', '', null, undefined, 7, {}]) {
    assert.equal((await store.read(bad, dir)).ok, false, `read ${bad}`);
    assert.equal(await store.remove(bad, dir), false, `remove ${bad}`);
  }
  assert.ok(fs.existsSync(path.join(base, 'secret.gif')));
  assert.ok(fs.existsSync(path.join(dir, 'notes.txt')));
  assert.ok(fs.existsSync(path.join(dir, 'bg-1767000000000.gif')));
});

test('read says so when the file is gone or is not a GIF any more', async () => {
  const dir = tmp();
  assert.match((await store.read('gif-1767000000000.gif', dir)).error, /gone/);
  fs.writeFileSync(path.join(dir, 'gif-1767000000001.gif'), 'not a gif at all');
  assert.equal((await store.read('gif-1767000000001.gif', dir)).ok, false);
  fs.writeFileSync(path.join(dir, 'gif-1767000000002.gif'), '');
  assert.equal((await store.read('gif-1767000000002.gif', dir)).ok, false);
});

test('remove deletes the file, and a second time is fine', async () => {
  const dir = tmp();
  const r = await store.save(gif(), dir, 1767000000000);
  assert.equal(await store.remove(r.name, dir), true);
  assert.deepEqual(fs.readdirSync(dir), []);
  assert.equal(await store.remove(r.name, dir), true);
});

test('tidy deletes the GIFs that are not in the list, but not new ones and not other files', async () => {
  const dir = tmp();
  const old1 = (await store.save(gif(), dir, 1767000000000)).name;
  const old2 = (await store.save(gif(), dir, 1767000000010)).name;
  const keep = (await store.save(gif(), dir, 1767000000020)).name;
  const fresh = (await store.save(gif(), dir, 1767000000030)).name;
  fs.writeFileSync(path.join(dir, 'notes.txt'), 'mine');
  const longAgo = new Date(Date.now() - 3600 * 1000);
  for (const n of [old1, old2, keep]) fs.utimesSync(path.join(dir, n), longAgo, longAgo);
  const gone = await store.tidy(dir, [keep, 'bogus', '../x']);
  assert.deepEqual(gone.sort(), [old1, old2].sort());
  assert.deepEqual(fs.readdirSync(dir).sort(), [fresh, keep, 'notes.txt'].sort(), 'a file made a moment ago may be on its way into the list');
  assert.deepEqual(await store.tidy(path.join(dir, 'nope'), []), []);
});
