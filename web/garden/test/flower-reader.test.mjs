import test from 'node:test';
import assert from 'node:assert/strict';
import { createReader, fromSnapshot } from '../src/garden/reader.js';

test('the flower tracks the displayed reading, never a stale or filtered response', async t => {
  const records = ['rose', 'poppy', 'iris'].map(id => ({
    id, title: id, kind: 'memory', basis: 'owner_statement', status: 'active',
    revision: 1, content: 'Fictional garden entry.',
  }));
  const get = id => records.find(s => s.id === id);
  const handlers = {}, events = [], requests = new Map();
  const root = {
    hidden: true, setAttribute() {}, addEventListener(name, fn) { handlers[name] = fn; },
    querySelector() { return { focus() {} }; },
  };
  const previous = globalThis.document;
  globalThis.document = {};
  t.after(() => { globalThis.document = previous; });
  const reader = createReader(root, {
    fetchReading: id => new Promise(resolve => requests.set(id, resolve)),
    snapshotOf: get, all: () => records, order: () => records.map(s => s.id),
    onDisplay: id => events.push(id), onClose: () => events.push('closed'),
  });
  const click = dataset => handlers.click({ target: { closest: () => ({ dataset }) } });
  const settle = async (id, result = fromSnapshot(get(id), records)) => {
    requests.get(id)(result);
    await new Promise(resolve => setImmediate(resolve));
  };
  reader.open('rose', null);
  click({ step: '1' });
  await settle('rose');
  await settle('poppy');
  click({ lens: 'archive' });
  assert.equal(reader.recordId, 'poppy');
  assert.deepEqual(events, ['rose', 'poppy']);
  click({ read: 'iris' });
  await settle('iris', { filtered: true });
  assert.deepEqual(events, ['rose', 'poppy', 'iris', null]);
  assert.equal(reader.recordId, null);
  reader.close();
  reader.open('rose', null);
  reader.close();
  await settle('rose');
  assert.deepEqual(events.slice(-3), ['closed', 'rose', 'closed']);
  assert.equal(reader.isOpen, false);
});
