import assert from 'node:assert/strict';
import test from 'node:test';
import { graph, records } from '../ui.js';

class Element {
  children = [];
  dataset = {};
  classList = { contains: () => false, toggle: (name, value) => { this[name] = value; }, remove() {} };
  append(...nodes) { this.children.push(...nodes); }
  prepend(node) { this.children.unshift(node); }
  replaceChildren(...nodes) { this.children = nodes; }
  getAttribute(key) { return key === 'data-id' ? this.dataset.id : this[key]; }
  setAttribute(key, value) { this[key] = value; }
  setCustomValidity(message) { this.invalid = message; }
  reportValidity() {}
  addEventListener(name, fn) { this['on' + name] = fn; }
  querySelector(selector) { return selector === '.selected' ? this.children.find(node => node.selected) : null; }
  contains() { return false; }
  closest() { return null; }
  scrollIntoView() { this.scrolled = true; }
  focus() { globalThis.document.activeElement = this; }
  close() {}
}

const settle = () => new Promise(resolve => setImmediate(resolve));

async function viewer(t, { wide = true, failCounts = false, linked = false } = {}) {
  const nodes = new Map();
  const get = key => {
    if (!nodes.has(key)) nodes.set(key, new Element());
    return nodes.get(key);
  };
  get('size').value = '2';
  get('inspector').hidden = true;
  const doc = Object.assign(new Element(), {
    createElement: () => new Element(), createElementNS: () => new Element(),
    querySelectorAll: () => [], getElementById: get,
  });
  const layout = Object.assign(new Element(), { matches: wide });
  const globals = {
    document: doc, window: new Element(), history: { replaceState() {} }, location: { hash: '#fixture' },
    matchMedia: query => query.includes('min-width') ? layout : Object.assign(new Element(), { matches: false }),
    Element, HTMLButtonElement: Element, Node: Element, Option: Element,
  };
  t.after(() => get('lock').onclick?.());
  for (const [key, value] of Object.entries(globals)) {
    const old = Object.getOwnPropertyDescriptor(globalThis, key);
    t.after(() => old ? Object.defineProperty(globalThis, key, old) : delete globalThis[key]);
    globalThis[key] = value;
  }
  const requests = [];
  const rows = ['a', 'b', 'c'].map(id => ({ id, title: id, kind: 'memory', status: 'active' }));
  const tables = [records, graph].map(name => ({ name, browse: true, rows: 3 }));
  let hold;
  t.mock.method(globalThis, 'fetch', async (url, options) => {
    if (url === '/api/session') return Response.json({ session: 'test', idleSeconds: 120 });
    if (url === '/api/lock') return new Response();
    const q = JSON.parse(options.body);
    requests.push(q);
    if (q.op === 'catalog') return Response.json({ workspace: { id: 'synthetic' }, tables });
    if (q.op === 'history') return Response.json({currentRevision:3,revisions:[{revision:1,title:'Earlier'}]});
    if (q.op === 'row') {
      const summary = {...rows.find(r => r.id === q.id), revision:q.revision ?? 3};
      const links = linked && q.id === 'a' ? [{id:'b',table:records,title:'Linked memory',relation:'source'}] : [];
      return Response.json({summary, historical:q.revision === 1, currentRevision:3, valueJson:'{}', links});
    }
    if (q.table === graph && failCounts) return new Response('Counts unavailable', { status: 503 });
    const offset = q.offset ?? 0;
    const matches = q.id ? rows.filter(r => r.id === q.id) : rows;
    const data = { rows: matches.slice(offset, offset + q.limit), total: matches.length, offset, limit: q.limit, kinds: { memory: rows.length } };
    if (hold && q.table === records) {
      const { promise } = hold;
      hold = null;
      await promise;
    }
    return Response.json(data);
  });
  await import('../viewer.js?' + encodeURIComponent(t.name));
  await settle();
  return {
    get, requests, removeFirst: () => rows.shift(),
    resize: matches => { layout.matches = matches; layout.onchange(); },
    arrow: key => doc.onkeydown({ key, target: doc, preventDefault() {} }),
    pause: () => {
      hold = Promise.withResolvers();
      return hold.resolve;
    },
  };
}

function findClass(node, name) {
  if (node.className === name) return node;
  for (const child of node.children ?? []) {
    const found = findClass(child, name);
    if (found) return found;
  }
}

test('returning from a reference restores a historical revision and scroll positions on mobile', async t => {
  const { get, requests, arrow } = await viewer(t, {wide:false, linked:true});
  arrow('ArrowDown');
  await settle();
  get('tabs').children[2].onclick();
  await settle();
  findClass(get('body'), 'version').onclick();
  await settle();
  get('body').scrollTop = 195;
  get('inspector').scrollTop = 17;
  get('scroll').scrollTop = 42;
  findClass(get('body'), 'ref').onclick();
  await settle();
  assert.equal(get('main').inert,true);
  assert.equal(get('inspector-back').hidden,false);
  assert.equal(requests.findLast(q => q.op === 'row').id, 'b');
  get('inspector-back').onclick();
  await settle();
  assert.equal(get('inspector-back').hidden,true);
  assert.equal(get('inspector').hidden,false);
  assert.equal(get('body').scrollTop,195);
  assert.equal(get('inspector').scrollTop,17);
  assert.equal(get('scroll').scrollTop,42);
  const last = () => requests.findLast(q => q.op === 'row');
  assert.deepEqual(last(),{op:'row',table:records,id:'a',revision:1});
  get('refresh').onclick();
  await settle();
  assert.deepEqual(last(),{op:'row',table:records,id:'a',revision:1});
  assert.equal(get('inspector').hidden,false);
  assert.equal(get('body').scrollTop,195);
});

test('resizing preserves an open revision without fetching the latest row or reopening a dismissed panel', async t => {
  const { get, requests, arrow, resize } = await viewer(t, { wide: false });
  arrow('ArrowDown');
  await settle();
  get('tabs').children[2].onclick();
  await settle();
  findClass(get('body'), 'version').onclick();
  await settle();
  get('tabs').children[1].onclick();
  get('body').scrollTop = 207;
  const count = requests.length;
  for (const wide of [true, false]) {
    resize(wide);
    await settle();
    assert.equal(get('main').inert, !wide);
    assert.equal(get('inspector').hidden, false);
    assert.equal(get('tabs').children[1]['aria-pressed'], 'true');
    assert.equal(get('body').scrollTop, 207);
    assert.equal(requests.length, count);
  }
  get('close').onclick();
  resize(true);
  await settle();
  assert.equal(get('inspector').hidden, true);
  assert.equal(get('main').inert, false);
  assert.equal(requests.length, count);
});

test('narrowing the window during search keeps the search field accessible', async t => {
  const { get, resize } = await viewer(t);
  const input = get('search');
  input.focus();
  input.value = 'magpies';
  input.oninput({ isComposing: false });
  resize(false);
  assert.equal(get('inspector').hidden, true);
  assert.equal(get('main').inert, false);
  assert.equal(globalThis.document.activeElement, input);
  assert.equal(input.value, 'magpies');
});

test('Back applies a pending search only to its original table and starts at the first page', async t => {
  const { get, requests } = await viewer(t, {linked:true});
  const search = get('search');
  search.value = 'pear orchard';
  search.oninput({isComposing:false});
  findClass(get('body'), 'ref').onclick();
  await settle();
  const last = () => requests.findLast(q => q.op === 'rows' && q.table === records);
  assert.equal(last().search,'');
  assert.equal(last().id,'b');
  get('back').onclick();
  await settle();
  assert.equal(search.value,'pear orchard');
  assert.equal(last().search,'pear orchard');
  assert.equal(last().offset,0);
  assert.equal(last().id,undefined);
});

test('returning to a changed result page never opens another row as the original selection', async t => {
  const { get, requests, removeFirst } = await viewer(t, {linked:true});
  findClass(get('body'), 'ref').onclick();
  await settle();
  removeFirst();
  get('back').onclick();
  await settle();
  assert.equal(get('inspector').hidden,true);
  assert.equal(get('warning').hidden,false);
  assert.match(get('warning').textContent,/no longer on this page/);
  assert.deepEqual(requests.filter(q => q.op === 'row').map(q=>q.id),['a','b']);
});

test('row navigation crosses pages in both directions, including a partial last page', async t => {
  const { get, requests, arrow } = await viewer(t);
  assert.equal(get('up').disabled, true);
  arrow('ArrowDown');
  await settle();
  assert.equal(get('down').disabled, false);
  get('down').onclick();
  await settle();
  assert.equal(get('range').textContent, '3–3 of 3');
  assert.equal(get('position').textContent, 'Row 3 of 3');
  assert.equal(get('down').disabled, true);
  assert.equal(get('up').disabled, false);
  arrow('ArrowDown');
  arrow('ArrowUp');
  await settle();
  assert.equal(get('range').textContent, '1–2 of 3');
  assert.equal(get('position').textContent, 'Row 2 of 3');
  assert.equal(get('rows').children[1].scrolled, true);
  assert.deepEqual(requests.filter(q => q.op === 'row').map(q => q.id), ['a', 'b', 'c', 'b']);
});

test('slow page changes reject stale keyboard selections and respect dismissed mobile details', async t => {
  const { get, requests, arrow, pause } = await viewer(t, { wide: false });
  arrow('ArrowDown');
  arrow('ArrowDown');
  await settle();
  const resume = pause();
  arrow('ArrowDown');
  assert.equal(get('rows').inert, true);
  arrow('ArrowUp');
  arrow('Enter');
  get('close').onclick();
  resume();
  await settle();
  assert.equal(get('inspector').hidden, true);
  assert.equal(get('range').textContent, '3–3 of 3');
  assert.deepEqual(requests.filter(q => q.op === 'row').map(q => q.id), ['a', 'b']);
});

test('failed sidebar counts leave the inspected table usable', async t => {
  const { get } = await viewer(t, { failCounts: true });
  assert.equal(get('rows').children.length, 2);
  assert.equal(get('rows').inert, false);
  assert.equal(get('next').disabled, false);
  assert.equal(get('warning').hidden, false);
});

test('late page results cannot overwrite a newer filter or reopen the old row', async t => {
  const { get, requests, arrow, pause } = await viewer(t);
  arrow('ArrowDown');
  const resume = pause();
  arrow('ArrowDown');
  get('status').value = 'active';
  get('status').onchange();
  await settle();
  assert.equal(get('position').textContent, 'Row 1 of 3');
  resume();
  await settle();
  assert.equal(get('range').textContent, '1–2 of 3');
  assert.deepEqual(requests.filter(q => q.op === 'row').map(q => q.id), ['a', 'b', 'a']);
});

test('paging or filtering during search debounce applies the new query from the first row', async t => {
  const { get, requests } = await viewer(t);
  const input = get('search');
  input.value = 'mango';
  input.oninput({ isComposing: false });
  get('next').onclick();
  await settle();
  input.value = '茶';
  input.oninput({ isComposing: false });
  get('status').value = 'active';
  get('status').onchange();
  await settle();
  const pages = requests.filter(q => q.table === records && q.op === 'rows');
  assert.deepEqual(pages.map(q => [q.search, q.status, q.offset]), [
    ['', '', 0], ['mango', '', 0], ['茶', 'active', 0],
  ]);
  input.value = '花'.repeat(110);
  input.oninput({ isComposing: false });
  get('next').onclick();
  await settle();
  assert.match(input.invalid, /320 UTF-8 bytes/);
  assert.equal(requests.findLast(q => q.op === 'rows').search, '茶');
});
