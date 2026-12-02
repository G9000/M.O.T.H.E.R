import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

// Git checkouts may convert text newlines. Never normalize binary media bytes.
const textAsset = /\.(?:html|css|js|mjs|json|md|txt|svg)$/i;
const utf8 = new TextDecoder('utf-8', {fatal: true, ignoreBOM: true});

export function snapshotAssets(root) {
  const hashes = new Map();
  function walk(directory) {
    for (const entry of fs.readdirSync(directory, {withFileTypes: true})) {
      const file = path.join(directory, entry.name);
      if (entry.isDirectory()) {walk(file); continue;}
      if (!entry.isFile()) throw Error('Unsupported asset entry: ' + file);
      const relative = path.relative(root, file).split(path.sep).join('/');
      const bytes = fs.readFileSync(file);
      const content = textAsset.test(relative) ? utf8.decode(bytes).replace(/\r\n/g, '\n') : bytes;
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
