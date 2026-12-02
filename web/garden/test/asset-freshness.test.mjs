import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
const module = await import('../asset-freshness.mjs').catch(() => ({}));

function fixture(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mother-assets-'));
  t.after(() => fs.rmSync(root, {recursive: true, force: true}));
  assert.equal(typeof module.snapshotAssets, 'function', 'Asset freshness needs a directory snapshot');
  const write = (name, data) => {
    fs.mkdirSync(path.dirname(path.join(root, name)), {recursive: true});
    fs.writeFileSync(path.join(root, name), data);
  };
  return {root, write, snapshot: () => module.snapshotAssets(root)};
}

test('text checkout line endings do not mask real asset content changes', t => {
  const f = fixture(t);
  f.write('index.html', '<p>same</p>\r\n');
  f.write('assets/app.js', 'const text = "same";\r\n');
  const before = f.snapshot();
  f.write('index.html', '<p>same</p>\n');
  f.write('assets/app.js', 'const text = "same";\n');
  assert.deepEqual(module.changedAssets(before, f.snapshot()), []);
  f.write('assets/app.js', 'const text = "different";\n');
  assert.deepEqual(module.changedAssets(before, f.snapshot()), ['changed assets/app.js']);
});

test('binary assets compare byte for byte including CRLF bytes', t => {
  const f = fixture(t);
  f.write('audio/sound.ogg', Buffer.from([0, 13, 10, 255]));
  const before = f.snapshot();
  f.write('audio/sound.ogg', Buffer.from([0, 10, 255]));
  assert.deepEqual(module.changedAssets(before, f.snapshot()), ['changed audio/sound.ogg']);
});

test('invalid UTF-8 text assets fail instead of hiding differing corrupt bytes', t => {
  const f = fixture(t);
  f.write('assets/app.js', Buffer.from([255]));
  assert.throws(() => f.snapshot(), /encoded data|encoding/i);
});

test('added and removed assets are reported with stable relative paths', t => {
  const f = fixture(t);
  f.write('old.json', '{}');
  const before = f.snapshot();
  fs.unlinkSync(path.join(f.root, 'old.json'));
  f.write('nested/new.txt', 'new');
  assert.deepEqual(module.changedAssets(before, f.snapshot()), ['added nested/new.txt', 'removed old.json']);
});
