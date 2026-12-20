'use strict';

/*
 * GIF lighting, the file side (the main process uses this; the page never sees a path). The GIFs the person added to GIF lighting
 * (Lighting > Custom > GIF lighting) are kept in the app's own data folder under names made by src/js/gif-core.js ("gif-<time>.gif"),
 * so they keep working if the original is moved or deleted, and uninstalling removes them with the rest of the app's data.
 *
 * The page sends the bytes of a GIF it already read (a file input or a drop) and gets a name back; it asks for the bytes again by that
 * name. Only names that pass isName() are ever read, written or deleted, so nothing else in the folder can be touched.
 */

const fs = require('node:fs');
const path = require('node:path');
const gif = require('./src/js/gif-core.js');

const toBuffer = (bytes) => {
  try {
    if (Buffer.isBuffer(bytes)) return bytes;
    if (bytes instanceof ArrayBuffer) return Buffer.from(bytes);
    if (ArrayBuffer.isView(bytes)) return Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  } catch (_) {
    /* not bytes */
  }
  return null;
};

/** Keeps a GIF. Resolves { ok: true, name } or { ok: false, error } with a message that can be shown as it is. */
async function save(bytes, dir, now = Date.now()) {
  const buf = toBuffer(bytes);
  if (!buf || !(buf.length > 0)) return { ok: false, error: 'That file is empty.' };
  if (buf.length > gif.MAX_BYTES) return { ok: false, error: `That GIF is too big (over ${Math.floor(gif.MAX_BYTES / 1048576)} MB).` };
  if (!gif.isGifBytes(buf)) return { ok: false, error: 'That file is not a GIF.' };
  try {
    await fs.promises.mkdir(dir, { recursive: true });
  } catch (_) {
    return { ok: false, error: 'Could not keep that GIF. Is there enough free space?' };
  }
  // A name that is already taken is never overwritten: the next free one is used.
  for (let i = 0; i < 5; i++) {
    const name = gif.newName(now + i);
    const dest = path.join(dir, name);
    try {
      await fs.promises.writeFile(dest, buf, { flag: 'wx' });
      return { ok: true, name };
    } catch (err) {
      if (err && err.code === 'EEXIST') continue;
      await fs.promises.rm(dest, { force: true }).catch(() => {}); // our own half-written copy: never leave it behind
      break;
    }
  }
  return { ok: false, error: 'Could not keep that GIF. Is there enough free space?' };
}

/** Reads a kept GIF back by its name. Resolves { ok: true, data } (the file's bytes) or { ok: false, error }. */
async function read(name, dir) {
  if (!gif.isName(name)) return { ok: false, error: 'Could not open that GIF.' };
  try {
    const data = await fs.promises.readFile(path.join(dir, name));
    if (!(data.length > 0) || data.length > gif.MAX_BYTES || !gif.isGifBytes(data)) return { ok: false, error: 'Could not open that GIF.' };
    return { ok: true, data };
  } catch (_) {
    return { ok: false, error: 'That GIF is gone.' };
  }
}

/** Deletes one kept GIF. Resolves true when it is gone (or never was there). */
async function remove(name, dir) {
  if (!gif.isName(name)) return false;
  try {
    await fs.promises.rm(path.join(dir, name), { force: true });
    return true;
  } catch (_) {
    return false;
  }
}

/**
 * Deletes every kept GIF in `dir` that is not in `keep`, so a GIF that was taken off the list (and could not be deleted then) does not
 * stay for ever. A file made in the last `graceMs` is left alone: it may be on its way into the list. Resolves the names it deleted.
 */
async function tidy(dir, keep = [], { graceMs = 10 * 60 * 1000, now = Date.now() } = {}) {
  const keepSet = new Set((Array.isArray(keep) ? keep : [keep]).filter((n) => gif.isName(n)));
  let names;
  try {
    names = await fs.promises.readdir(dir);
  } catch (_) {
    return [];
  }
  const gone = [];
  for (const n of names) {
    if (!gif.isName(n) || keepSet.has(n)) continue;
    try {
      const st = await fs.promises.stat(path.join(dir, n));
      if (now - st.mtimeMs < graceMs) continue;
      await fs.promises.rm(path.join(dir, n), { force: true });
      gone.push(n);
    } catch (_) {
      /* in use right now: it goes the next time */
    }
  }
  return gone;
}

module.exports = { save, read, remove, tidy };
