import test from 'node:test';
import assert from 'node:assert/strict';
import { createReader, fromSnapshot } from '../src/garden/reader.js';
import { mountJournal } from '../src/eden/journal.js';

test('the live canvas joins the scrollable story and its controls stay independent', t => {
  class Element {
    classList = new Set();
    setAttribute(key, value) { this[key] = value; }
    prepend(node) { this.first = node; }
    append(...nodes) { this.children = nodes; }
    querySelector(key) { return nodes[key]; }
    querySelectorAll(key) { return key === 'button' ? zoom : [sources, tags]; }
  }
  const nodes = Object.fromEntries(['.rpage', '.rpages', '.sg-hour', '.sg-orbit', '.sg-motion', '.sg-loupe']
    .map(key => [key, new Element()]));
  const zoom = [new Element(), new Element(), new Element()];
  const canvas = {}, sources = {}, tags = {}, changes = [];
  let frame, details;
  nodes['.rhead'] = {before(node) {frame = node;}};
  nodes['.rpanel'] = {after(node) {details = node;}};
  for (const name of ['HTMLElement', 'HTMLButtonElement', 'document']) {
    const original = Object.getOwnPropertyDescriptor(globalThis, name);
    t.after(() => original ? Object.defineProperty(globalThis, name, original) : delete globalThis[name]);
    globalThis[name] = name === 'document' ? {createElement: () => new Element()} : Element;
  }
  const record = value => changes.push(value);
  mountJournal(new Element(), {canvas, specimen:'Daisy', place:'East arbor', lights:['Day','Dusk'],
    light:'Day', showLight:record, adjust:record, paused:false, pause:record});
  assert.equal(frame.first, canvas);
  assert.equal(canvas.inert, true);
  assert.deepEqual(details.children, [sources, tags]);
  assert.equal(nodes['.rpage'].children[0], nodes['.rpages']);
  const zone = nodes['.sg-orbit'];
  assert.match(zone['aria-label'], /Daisy, East arbor/);
  nodes['.sg-motion'].onclick();
  assert.match(nodes['.sg-motion'].title, /Resume/);
  zone.onkeydown({key:'ArrowRight', preventDefault() {}});
  zoom[1].onclick();
  nodes['.sg-hour'].onclick();
  nodes['.sg-motion'].onclick();
  assert.deepEqual(changes, [true, {turn:.17}, {reset:true}, 'Dusk', false]);
});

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
