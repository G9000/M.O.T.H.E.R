import test from 'node:test';
import assert from 'node:assert/strict';
import { mountCollection } from '../src/garden/collection-ui.js';

const note = {id: 'a', title: 'Lake', kind: 'memory', status: 'active', actor: 'author',
  revision: 1, basis: 'source', createdAt: '2025-02-01T12:00:00Z', content: 'Original text.'};
const letter = {...note, title: 'The shore', basis: 'model_inference', eventDate: {value: '2015-06-01'},
  id: 'b', references: ['a'], content: 'A reflection from the shore.'};
const records = [note, letter];

function fixture(t) {
  const listeners = new Set(), state = {}, reads = [];
  let current, selection, downloaded;
  const walk = node => [node, ...node.children.flatMap(walk)];
  class Element {
    constructor(tag) {
      this.tag = tag;
      this.children = [];
      this.textContent = '';
    }
    get childElementCount() {return this.children.length;}
    append(...nodes) {for (const node of nodes) {node.parent = this; this.children.push(node);}}
    replaceChildren(...nodes) {this.children = []; this.append(...nodes);}
    remove() {this.parent.children = this.parent.children.filter(n => n !== this);}
    setAttribute(key, value) {this[key] = value;}
    focus() {}
    add(node) {this.append(node);}
    querySelector(tag) {return walk(this).find(node => node.tag === tag);}
    click() {
      if (this.tag === 'a') downloaded = fetch(this.href).then(response => response.text());
      else if (!this.disabled && !this.hidden) this.onclick();
    }
  }
  const root = new Element('root');
  const previous = [globalThis.document, globalThis.window, globalThis.Option];
  globalThis.document = {createElement: tag => new Element(tag)};
  globalThis.Option = class extends Element {
    constructor(text, value) {super('option'); this.value = value; this.textContent = text;}
  };
  globalThis.window = {
    confirm() {return false;},
    addEventListener(name, fn) {if (name === 'beforeunload') listeners.add(fn);},
    removeEventListener(name, fn) {if (name === 'beforeunload') listeners.delete(fn);},
  };
  t.after(() => {
    current?.destroy();
    [globalThis.document, globalThis.window, globalThis.Option] = previous;
  });
  function mount(view, extra = {}) {
    current?.destroy();
    current = mountCollection(root, {
      view, state, workspaceId: 'garden', generation: 'one', area: 'personal', records,
      read(id, opener, order) {reads.push({id, opener, order});},
      total: 12, live: true, listing: {images: []}, ...extra,
    });
    return current;
  }
  const all = tag => walk(root).filter(node => node.tag === tag);
  const find = text => all('button').find(node => node.textContent === text);
  const type = (node, value) => {node.value = value; node.oninput();};
  const check = text => {
    selection = all('input').find(node => node['aria-label'] === 'Choose ' + text);
    selection.checked = true;
    selection.onchange();
  };
  return {mount, all, find, type, check, reads, listeners, download: () => downloaded,
    text: () => walk(root).map(n => n.textContent).join(' ')};
}

test('Owner edits survive navigation and cancelled replacement. A download alone does not settle the warning.', async t => {
  const f = fixture(t);
  const app = f.mount('letters');
  f.check('Lake');
  f.find('Compose a letter').click();
  f.type(f.all('textarea')[0], 'Owner edits');
  f.find('Replace draft').click();
  assert.equal(f.all('textarea')[0].value, 'Owner edits');
  assert.equal(app.dirty(), true);
  assert.equal(f.listeners.size, 1);
  f.mount('timeline');
  assert.equal(f.listeners.size, 1);
  assert.ok(!f.all('textarea').length);
  f.mount('letters', {area: 'work', records: []});
  assert.ok(!f.all('textarea').length);
  f.mount('letters', {records: [letter]});
  assert.match(f.text(), /Draft set aside/);
  assert.ok(!f.find('Download letter'));
  f.mount('letters');
  assert.equal(f.all('textarea')[0].value, 'Owner edits');
  f.find('Download letter').click();
  assert.match(await f.download(), /Owner edits[\s\S]*Record a · revision 1/);
  assert.equal(app.dirty(), true);
  f.find('I saved this copy').click();
  assert.equal(f.listeners.size, 0);
  assert.equal(app.dirty(), false);
  f.type(f.all('textarea')[0], 'More edits');
  assert.equal(f.listeners.size, 1);
  globalThis.window.confirm = () => true;
  f.find('Discard draft').click();
  assert.equal(f.listeners.size, 0);
  assert.equal(app.dirty(), false);
  assert.equal(note.content, 'Original text.');
});

test('Timeline opens the correct reader order and keeps dates and filters after a remount', t => {
  const f = fixture(t);
  f.mount('timeline');
  assert.match(f.text(), /2015[\s\S]*Undated/);
  const opener = f.find('The shore');
  opener.click();
  assert.deepEqual(f.reads[0], {id: 'b', opener, order: ['b', 'a']});
  f.type(f.all('input')[0], 'shore');
  f.mount('letters');
  f.mount('timeline');
  assert.equal(f.all('input')[0].value, 'shore');
  assert.match(f.text(), /1 account · 1 dated · 0 undated/);
  f.type(f.all('input')[0], 'nonexistent');
  assert.match(f.text(), /No matching accounts/);
  assert.equal(f.find('The shore'), undefined);
});

test('Timeline reads a chapter only in its own generation and drops stale file completions', async t => {
  const f = fixture(t);
  f.mount('timeline');
  const file = f.all('input').find(node => node.type === 'file');
  const source = {format: 'mother-chapter-v1', name: 'Summer', workspace: 'garden', generation: 'one',
    from: '', through: '', records: ['a', 'missing']};
  const open = data => {
    file.files = [new Blob([JSON.stringify(data)])];
    return file.onchange();
  };
  await open(source);
  assert.match(f.text(), /Summer · 1 unavailable/);
  assert.equal(f.all('article').length, 1);
  assert.equal(f.find('The shore').parent.tag, 'details', 'linked letter remains readable from a selected account');
  await open({...source, generation: 'old'});
  assert.match(f.text(), /Garden generation/);
  assert.equal(f.all('article').length, 1);
  let finish;
  file.files = [{size: 1024, text: () => new Promise(resolve => {finish = resolve;})}];
  const pending = file.onchange();
  f.find('Clear chapter').click();
  finish(JSON.stringify(source));
  await pending;
  assert.equal(f.all('article').length, 2);
  assert.doesNotMatch(f.text(), /Summer/);
});

test('Preservation opens matching records without editing and withholds recovery claims', t => {
  const f = fixture(t);
  f.mount('preservation', {records: [note, {...note, title: 'Repeated note', id: 'copy'}]});
  const group = f.all('details').find(n => n.children[0].textContent === 'Possible duplicate groups');
  group.open = true;
  group.ontoggle();
  f.find('Repeated note').click();
  assert.deepEqual(f.reads[0].order, ['a', 'copy']);
  assert.match(f.text(), /Backup status unknown/);
  const report = {workspaceId: 'garden', generation: 'one', rows: 20, chunks: 1, bytes: 512};
  f.type(f.all('textarea')[0], JSON.stringify(report));
  f.find('Compare garden identity').click();
  assert.match(f.text(), /reported workspace and generation match[\s\S]*cannot establish freshness/);
  f.type(f.all('textarea')[0], JSON.stringify({...report, generation: 'old'}));
  assert.doesNotMatch(f.text(), /reported workspace and generation match/);
  f.find('Compare garden identity').click();
  assert.match(f.text(), /generation differs/);
});
