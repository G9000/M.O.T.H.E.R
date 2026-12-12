import assert from 'node:assert/strict';
import { readFile, readdir } from 'node:fs/promises';
import { test } from 'node:test';
import { demoSnapshot } from '../../garden/src/garden/demo.js';

const dist = new URL('../dist/', import.meta.url);
const read = (path) => readFile(new URL(path, dist), 'utf8');
const home = await read('index.html');
const demo = await read('garden.html');

test('the website ships static resources and a separate offline demo', async () => {
  assert.deepEqual((await readdir(dist)).sort(), ['LICENSE.txt', '_astro', 'art', 'fonts.txt', 'garden.html', 'index.html']);
  assert.match(await read('LICENSE.txt'), /MIT License/);
  assert.doesNotMatch(home, /<iframe|(?:src|srcset)="(?:https?:)?\/\/|127\.0\.0\.1|localhost/i);
  assert.match(demo, /connect-src 'none'/);
  assert.match(demo, /The last ferry/);
  assert.doesNotMatch(demo, /<script[^>]*\ssrc=|<link[^>]*\brel="stylesheet"/i);
});

test('all three times of day have landscape and portrait art', async () => {
  const expected = ['daylight', 'moonrise', 'sunset'].flatMap((sky) =>
    ['tall', 'wide'].map((shape) => sky + '-' + shape + '.webp'));
  assert.deepEqual((await readdir(new URL('art/', dist))).sort(), expected);
});

test('the teaser keeps the fictional account and its linked reflection separate', () => {
  const { records } = demoSnapshot(12);
  const memory = records.find((record) => record.title === 'The last ferry');
  const reflection = records.find((record) => record.basis === 'model_inference' && record.references.includes(memory.id));
  assert.equal(memory.basis, 'owner_statement');
  assert.ok(home.includes(memory.content));
  assert.ok(home.includes(reflection.content));
  assert.notEqual(memory.eventDate.value, memory.createdAt.slice(0, 10));
});

test('the documentation links point to files in this checkout', async () => {
  const links = [...home.matchAll(/href="https:\/\/github.com\/G9000\/M\.O\.T\.H\.E\.R\/blob\/main\/(docs\/[\w-]+\.md)(?:#([\w-]+))?"/g)];
  assert.ok(links.length > 0);
  for (const [, path, section] of links) {
    const doc = await readFile(new URL('../../../' + path, import.meta.url), 'utf8');
    if (section) assert.ok(doc.toLowerCase().includes('## ' + section.replaceAll('-', ' ')), path);
  }
});
