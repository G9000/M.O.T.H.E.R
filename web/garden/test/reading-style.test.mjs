import test from 'node:test';
import assert from 'node:assert/strict';
import { readingStyle } from '../src/garden/reading-style.js';

function storage(t, value) {
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value });
  t.after(() => {
    if (previous) Object.defineProperty(globalThis, 'localStorage', previous);
    else delete globalThis.localStorage;
  });
}

function page() {
  const state = {};
  const style = readingStyle({
    style: { setProperty: (key, value) => { state[key] = value; } },
    toggleAttribute: (key, enabled) => { state[key] = enabled; },
    querySelectorAll: () => [],
  });
  return { state, ...style };
}

test('reading preferences apply to the page and to controls created later', t => {
  const saved = new Map([['garden-reader-size', '18']]);
  storage(t, { getItem: key => saved.get(key), setItem: (key, value) => saved.set(key, value) });
  const reader = page();
  assert.equal(reader.state['--rsize'], '18px');
  reader.change({ dataset: { size: '1' } });
  reader.change({ dataset: { face: 'sans' } });
  reader.change({ dataset: { spacing: '' } });
  assert.deepEqual(reader.state, { '--rsize': '19px', 'data-sans': true, 'data-roomy': true });
  const reopened = page();
  assert.deepEqual(reopened.state, reader.state);
  assert.match(reopened.controls(), /data-face="sans" aria-pressed="true"/);
  assert.match(reopened.controls(), /data-spacing aria-pressed="true"/);
  reopened.change({ dataset: { spacing: '' } });
  assert.equal(page().state['data-roomy'], false);
});

test('text stays adjustable within the supported range without browser storage', t => {
  const blocked = () => { throw Error('Storage blocked'); };
  storage(t, { getItem: blocked, setItem: blocked });
  const reader = page();
  for (let n = 0; n < 10; n++) reader.change({ dataset: { size: '1' } });
  assert.equal(reader.state['--rsize'], '24px');
  assert.match(reader.controls(), /data-size="1"[^>]*disabled/);
  for (let n = 0; n < 10; n++) reader.change({ dataset: { size: '-1' } });
  assert.equal(reader.state['--rsize'], '15px');
  assert.match(reader.controls(), /data-size="-1"[^>]*disabled/);
});

test('new readers start in sans serif and an explicit serif choice persists', t => {
  const saved = new Map();
  storage(t, { getItem: key => saved.get(key), setItem: (key, value) => saved.set(key, value) });
  const reader = page();
  assert.equal(reader.state['data-sans'], true);
  reader.change({ dataset: { face: 'serif' } });
  assert.equal(page().state['data-sans'], false);
  assert.match(page().controls(), /data-face="serif" aria-pressed="true"/);
});
