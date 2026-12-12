import { createHash } from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

// Git checkouts may convert text newlines. Never normalize binary media bytes.
const textAsset = /\.(?:html|css|js|mjs|json|md|txt|svg)$/i;
const utf8 = new TextDecoder('utf-8', {fatal: true, ignoreBOM: true});

export function snapshotAssets(root, {repairInvalidText = false} = {}) {
  const hashes = new Map();
  function walk(directory) {
    for (const entry of fs.readdirSync(directory, {withFileTypes: true})) {
      const file = path.join(directory, entry.name);
      if (entry.isDirectory()) {walk(file); continue;}
      if (!entry.isFile()) throw Error('Unsupported asset entry: ' + file);
      const relative = path.relative(root, file).split(path.sep).join('/');
      const bytes = fs.readFileSync(file);
      let content = bytes;
      if (textAsset.test(relative)) {
        try {
          content = utf8.decode(bytes).replace(/\r\n/g, '\n');
        } catch (error) {
          // Only old output can be repaired. Its raw bytes cannot match valid UTF-8.
          if (!repairInvalidText || error.code !== 'ERR_ENCODING_INVALID_ENCODED_DATA') throw error;
        }
      }
      hashes.set(relative, createHash('sha256').update(content).digest('hex'));
    }
  }
  walk(root);
  return hashes;
}

export function changedAssets(before, after) {
  return [...new Set([...before.keys(), ...after.keys()])].sort().flatMap(name =>
    !before.has(name) ? ['added ' + name] : !after.has(name) ? ['removed ' + name] :
      before.get(name) !== after.get(name) ? ['changed ' + name] : []);
}

// Cargo tracks the mtime of each include_bytes! input. Build away from the
// embedded files so failed bundles and identical rebuilds leave them alone.
export async function refreshAssets(root, generate) {
  const staging = fs.mkdtempSync(path.join(os.tmpdir(), 'mother-garden-build-'));
  try {
    await generate(staging);
    const after = snapshotAssets(staging);
    const existing = fs.lstatSync(root, {throwIfNoEntry: false});
    if (existing && !existing.isDirectory()) throw Error('Expected an asset directory: ' + root);
    const before = existing ? snapshotAssets(root, {repairInvalidText: true}) : new Map();
    const changes = changedAssets(before, after);
    // Remove obsolete spellings first. On Windows, removing INDEX.js after
    // copying index.js would delete the new file too.
    for (const name of before.keys()) {
      if (after.has(name)) continue;
      fs.unlinkSync(path.join(root, name));
      for (let dir = path.dirname(name); dir !== '.'; dir = path.dirname(dir)) {
        const folder = path.join(root, dir);
        if (fs.readdirSync(folder).length) break;
        fs.rmdirSync(folder);
      }
    }
    for (const [name, hash] of after) {
      if (before.get(name) === hash) continue;
      const file = path.join(root, name);
      fs.mkdirSync(path.dirname(file), {recursive: true});
      fs.copyFileSync(path.join(staging, name), file);
    }
    return changes;
  } finally {
    fs.rmSync(staging, {recursive: true, force: true});
  }
}
