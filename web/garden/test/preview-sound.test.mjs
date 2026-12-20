import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { previewAsset, previewRead } from '../preview-live.mjs';

test('the read-only preview streams the bundled piano and only named assets', async () => {
  const path = '/assets/the-long-way-home.mp3';
  const score = await readFile(new URL('../src/eden/the-long-way-home.mp3', import.meta.url));
  const full = await previewAsset(path);
  assert.equal(full.status, 200);
  assert.equal(full.headers['Content-Type'], 'audio/mpeg');
  assert.equal(full.headers['Accept-Ranges'], 'bytes');
  assert.deepEqual(full.body, score);
  const probe = await previewAsset(path, 'bytes=0-1');
  assert.equal(probe.status, 206);
  assert.equal(probe.headers['Content-Range'], 'bytes 0-1/' + score.length);
  assert.deepEqual(probe.body, score.subarray(0, 2));
  assert.deepEqual((await previewAsset(path, 'bytes=-3')).body, score.subarray(-3));
  assert.equal((await previewAsset(path, 'bytes=' + score.length + '-')).status, 416);
  assert.equal((await previewAsset(path, 'bytes=0-1,7-9')).status, 200);
  assert.equal(await previewAsset('/assets/other.mp3'), null);
  assert.equal(await previewAsset('/api/media/' + '0'.repeat(64)), null);
  assert.match((await previewAsset('/')).body.toString(), /<html data-readonly /);
});

test('preview accepts scoped memory reads and refreshes but no writes or arbitrary queries', () => {
  const revision = 'a'.repeat(64);
  for (const path of ['/api/garden', '/api/garden?since=' + revision,
    '/api/garden?memoryView=memories', '/api/garden?memoryView=memories&since=' + revision,
    '/api/garden/records/abc-123?memoryView=memories', '/api/media/' + revision])
    assert.equal(previewRead(path), true, path);
  for (const path of ['/api/garden?memoryView=all', '/api/garden?memoryView=memories&extra=1',
    '/api/garden/records/abc?memoryView=all', '/api/garden/curation', '/api/trust', '/api/attachments'])
    assert.equal(previewRead(path), false, path);
});
