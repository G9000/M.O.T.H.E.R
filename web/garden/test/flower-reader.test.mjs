import test from 'node:test';
import assert from 'node:assert/strict';
import { createReader, fromSnapshot } from '../src/garden/reader.js';
import { mountJournal } from '../src/eden/journal.js';

test('the live canvas joins the scrollable story and its controls stay independent', t => {
  class Element {
    classList = new Set();
    setAttribute(key, value) { this[key] = value; }
    prepend(node) { this.first = node; }
    querySelector(key) { return nodes[key]; }
    querySelectorAll() { return zoom; }
  }
  const nodes = Object.fromEntries(['.rpage', '.rplace', '.sg-hour', '.sg-orbit', '.sg-motion', '.sg-loupe']
    .map(key => [key, new Element()]));
  const zoom = [new Element(), new Element(), new Element()];
  const canvas = {}, changes = [];
  let frame;
  nodes['.rcaption'] = {after(node) {frame = node;}};
  for (const name of ['HTMLElement', 'HTMLButtonElement', 'document']) {
    const original = Object.getOwnPropertyDescriptor(globalThis, name);
    t.after(() => original ? Object.defineProperty(globalThis, name, original) : delete globalThis[name]);
    globalThis[name] = name === 'document' ? {createElement: () => new Element()} : Element;
  }
  const record = value => changes.push(value);
  mountJournal(new Element(), {canvas, specimen:'Daisy', place:'East arbor', lights:['Day','Dusk'],
    light:'Day', showLight:record, adjust:record, paused:false, pause:record});
  assert.equal(frame.first, canvas);
  assert.equal(frame.id, 'reader-portrait');
  assert.equal(canvas.inert, true);
  assert.equal(nodes['.rplace'].textContent, 'Daisy  /  East arbor');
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
  const handlers = {}, events = [], requests = new Map(), attrs = new Set();
  const root = {
    hidden: true, setAttribute() {}, addEventListener(name, fn) { handlers[name] = fn; },
    hasAttribute: name => attrs.has(name),
    toggleAttribute(name, enabled = !attrs.has(name)) {
      if (enabled) attrs.add(name);
      else attrs.delete(name);
      return enabled;
    },
    querySelector() { return { focus() {} }; },
  };
  const previous = globalThis.document;
  globalThis.document = {};
  t.after(() => { globalThis.document = previous; });
  const reader = createReader(root, {
    fetchReading: id => new Promise(resolve => requests.set(id, resolve)),
    snapshotOf: get, all: () => records, order: () => records.map(s => s.id),
    onDisplay(id) {
      root.toggleAttribute('data-flower', !!id);
      events.push(id);
    },
    onClose: () => events.push('closed'),
  });
  const click = dataset => {
    const button = { dataset, setAttribute(key, value) { this[key] = value; } };
    handlers.click({ target: { closest: () => button } });
    return button;
  };
  const settle = async (id, result = fromSnapshot(get(id), records)) => {
    requests.get(id)(result);
    await new Promise(resolve => setImmediate(resolve));
  };
  reader.open('rose', null);
  assert.match(root.innerHTML, /aria-controls="reader-portrait" aria-expanded="false">View in 3D/);
  const show = click({ portrait: '' });
  assert.equal(show['aria-expanded'], 'true');
  assert.match(show.innerHTML, /Hide 3D view/);
  click({ step: '1' });
  await settle('rose');
  await settle('poppy');
  click({ lens: 'archive' });
  assert.match(root.innerHTML, /aria-controls="reader-portrait" aria-expanded="true">Hide 3D view/);
  assert.equal(reader.recordId, 'poppy');
  assert.deepEqual(events, ['rose', 'poppy']);
  click({ read: 'iris' });
  await settle('iris', { filtered: true });
  assert.deepEqual(events, ['rose', 'poppy', 'iris', null]);
  assert.equal(reader.recordId, null);
  reader.close();
  reader.open('rose', null);
  assert.match(root.innerHTML, /aria-controls="reader-portrait" aria-expanded="false">View in 3D/);
  reader.close();
  await settle('rose');
  assert.deepEqual(events.slice(-3), ['closed', 'rose', 'closed']);
  assert.equal(reader.isOpen, false);
});
