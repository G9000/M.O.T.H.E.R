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

test('a repeat build leaves embedded files untouched, even on a CRLF checkout', async t => {
  const f = fixture(t);
  f.write('index.html', 'same\r\n');
  const file = path.join(f.root, 'index.html');
  fs.utimesSync(file, 1_600_000_000, 1_600_000_000);
  const before = fs.statSync(file).mtimeMs;
  const changes = await module.refreshAssets(f.root, out => {
    fs.writeFileSync(path.join(out, 'index.html'), 'same\n');
  });
  assert.deepEqual(changes, []);
  assert.equal(fs.readFileSync(file, 'utf8'), 'same\r\n');
  assert.equal(fs.statSync(file).mtimeMs, before);
});

test('a stale build reports and refreshes only the changed inventory', async t => {
  const f = fixture(t);
  f.write('old.txt', 'obsolete');
  f.write('index.html', 'old');
  f.write('same.js', 'same');
  const unchanged = path.join(f.root, 'same.js');
  fs.utimesSync(unchanged, 1_600_000_000, 1_600_000_000);
  const before = fs.statSync(unchanged).mtimeMs;
  const changes = await module.refreshAssets(f.root, out => {
    fs.mkdirSync(path.join(out, 'assets'));
    fs.writeFileSync(path.join(out, 'assets/new.bin'), Buffer.from([0, 13, 10, 255]));
    fs.writeFileSync(path.join(out, 'index.html'), 'new');
    fs.writeFileSync(path.join(out, 'same.js'), 'same');
  });
  assert.deepEqual(changes, ['added assets/new.bin', 'changed index.html', 'removed old.txt']);
  assert.equal(fs.existsSync(path.join(f.root, 'old.txt')), false);
  assert.equal(fs.readFileSync(path.join(f.root, 'index.html'), 'utf8'), 'new');
  assert.deepEqual(fs.readFileSync(path.join(f.root, 'assets/new.bin')), Buffer.from([0, 13, 10, 255]));
  assert.equal(fs.statSync(unchanged).mtimeMs, before);
});

test('a failed build discards partial output and preserves the embedded page', async t => {
  const f = fixture(t);
  f.write('index.html', 'working');
  let staging;
  await assert.rejects(module.refreshAssets(f.root, async out => {
    staging = out;
    fs.writeFileSync(path.join(out, 'index.html'), 'partial');
    throw Error('bundle failed');
  }), /bundle failed/);
  assert.equal(fs.readFileSync(path.join(f.root, 'index.html'), 'utf8'), 'working');
  assert.equal(fs.existsSync(staging), false);
});

test('a case-only path change keeps the new file on case-insensitive volumes', async t => {
  const f = fixture(t);
  f.write('Assets/INDEX.js', 'old');
  await module.refreshAssets(f.root, out => {
    fs.mkdirSync(path.join(out, 'assets'));
    fs.writeFileSync(path.join(out, 'assets/index.js'), 'new');
  });
  assert.deepEqual([...f.snapshot().keys()], ['assets/index.js']);
  assert.equal(fs.readFileSync(path.join(f.root, 'assets/index.js'), 'utf8'), 'new');
});

test('a build repairs corrupt old text but rejects corrupt generated text', async t => {
  const f = fixture(t);
  f.write('index.html', Buffer.from([255]));
  const build = data => module.refreshAssets(f.root, out => {
    fs.writeFileSync(path.join(out, 'index.html'), data);
  });
  assert.deepEqual(await build('valid'), ['changed index.html']);
  await assert.rejects(build(Buffer.from([255])), /encoded data|encoding/i);
  assert.equal(fs.readFileSync(path.join(f.root, 'index.html'), 'utf8'), 'valid');
});
