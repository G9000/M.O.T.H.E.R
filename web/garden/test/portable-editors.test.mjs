import test from 'node:test';
import assert from 'node:assert/strict';
import {createChapters} from '../src/garden/chapters.js';
import {createWalks} from '../src/garden/walks.js';

const records = ['first', 'second', 'third'].map((id, i) => ({
  id, title: id, content: 'Original ' + id, kind: 'memory', actor: 'synthetic',
  createdAt: '2026-10-01T00:00:00Z', eventDate: {value: '2026-09-0' + (i + 1)},
}));
const identity = {workspaceId: 'garden', generation: 'one'};
const artifact = (kind, name = 'Loaded', ids = ['first', 'second']) => ({
  format: 'mother-' + kind + '-v1', workspace: 'garden', generation: 'one', name,
  ...(kind === 'chapter' ? {from: '2026-09-01', through: '2026-09-30', records: ids} : {stops: ids}),
});

function fixture(kind) {
  const nodes = new Map();
  const node = () => ({children: [], dataset: {}, value: '', checked: false, disabled: false,
    replaceChildren(...items) {this.children = items;}, append(...items) {this.children.push(...items);},
    add(item) {this.children.push(item);}, focus() {}, setAttribute() {}});
  const panel = {
    // Real innerHTML replacement discards controls. Never reuse fake input values on remount.
    set innerHTML(value) {nodes.clear();},
    querySelector(selector) {if (!nodes.has(selector)) nodes.set(selector, node()); return nodes.get(selector);},
  };
  globalThis.Option = class {constructor(text, value) {Object.assign(this, {text, value});}};
  let download;
  globalThis.document = {createElement(tag) {
    const el = {...node(), tagName: tag};
    if (tag === 'a') el.click = () => {download = fetch(el.href).then(r => r.json());};
    return el;
  }};
  const field = name => panel.querySelector('[data-' + name + ']');
  const edit = (name, value) => {
    field(name)[name === 'undated' ? 'checked' : 'value'] = value;
    field(name).oninput?.({target: field(name)});
  };
  const click = action => panel.onclick({target: {closest: () => ({dataset: {[action]: ''}, disabled: field(action).disabled})}});
  const load = file => field('file').onchange({target: Object.assign(field('file'), {files: [file], value: 'selected.json'})});
  const open = data => load(new Blob([JSON.stringify(data)]));
  const pending = () => {
    let resolve, reject;
    const text = new Promise((yes, no) => {resolve = yes; reject = no;});
    const done = load({size: 100, text: () => text});
    return {done, resolve: data => resolve(JSON.stringify(data)), reject};
  };
  const reads = [];
  const editor = (kind === 'chapter' ? createChapters : createWalks)(identity, id => reads.push(id));
  editor.update(records, []); editor.mount(panel);
  const ids = () => kind === 'walk' ? field('order').children.map(option => option.value) :
    field('entries').children.map(card => card.children.find(el => el.tagName === 'h3').textContent);
  return {editor, panel, field, edit, click, load, open, pending, ids, reads,
    status: () => panel.querySelector('[role=status]').textContent, download: () => download};
}

for (const kind of ['chapter', 'walk']) {
  test(kind + ': remounts preserve selections and discard retired content, controls and reader links', async () => {
    const f = fixture(kind);
    await f.open(artifact(kind, 'Selections', ['first']));
    if (kind === 'walk') f.click('start');
    const shown = () => kind === 'walk' ? f.field('stop') : f.field('entries').children[0];
    const open = shown().children.find(item => item.textContent?.startsWith('Open full'));
    open.onclick(); assert.deepEqual(f.reads, ['first']);
    const name = f.field('name'), file = f.field('file');
    f.panel.open = true;
    f.editor.unmount();
    assert.equal(f.panel.onclick, null); assert.equal(name.oninput, null); assert.equal(file.onchange, null);
    const other = (kind === 'chapter' ? createChapters : createWalks)(identity, () => {});
    other.mount(f.panel);
    assert.equal(f.panel.open, false); assert.equal(f.field('name').value, '');
    other.unmount();
    const retired = [{...records[0], status:'retracted'}, {...records[1], sourceReview:{state:'needs_review'}}, records[2]];
    f.editor.update(retired, []); f.editor.mount(f.panel);
    assert.equal(f.panel.open, true);
    assert.equal(f.field('name').value, 'Selections');
    assert.match(JSON.stringify(shown()), /Unavailable/);
    assert.doesNotMatch(JSON.stringify(shown()), /Original first/);
    assert.deepEqual(f.field('pick').children.map(option => option.value), ['', 'third']);
    open.onclick(); assert.deepEqual(f.reads, ['first']);
    f.editor.update(records, []);
    assert.match(JSON.stringify(shown()), /Original first/);
    f.editor.unmount();
  });

  test(kind + ': sample photo previews use their local blob and release it on unmount', async () => {
    const f = fixture(kind);
    const photo = {sha256:'a'.repeat(64), mediaType:'image/png', blob:new Blob(['sample']),
      acquisitions:[{originalFilename:'sample.png'}], memoryLinks:[{memoryId:'first'}]};
    f.editor.update(records, [photo]);
    await f.open(artifact(kind, 'Camera', [kind === 'chapter' ? 'first' : 'media:' + photo.sha256]));
    let preview;
    if (kind === 'chapter') {
      preview = f.field('entries').children[0].children.find(node => node.tagName === 'figure');
      await preview.children.find(node => node.textContent === 'Show photo').onclick();
    } else {
      f.click('start');
      preview = f.field('stop');
    }
    const image = preview.children.find(node => node.tagName === 'img');
    assert.equal(image.alt, 'sample.png');
    assert.equal(await (await fetch(image.src)).text(), 'sample');
    f.editor.unmount();
    await assert.rejects(fetch(image.src));
  });

  test(kind + ': newest file wins; stale success or failure cannot change status or newer input', async () => {
    const f = fixture(kind);
    for (const failure of [false, true]) {
      const older = f.pending();
      const newer = f.pending();
      f.field('file').value = 'newer-selection.json';
      if (failure) older.reject(Error('Obsolete failure'));
      else older.resolve(artifact(kind, 'Obsolete'));
      await older.done;
      assert.equal(f.field('file').value, 'newer-selection.json');
      assert.doesNotMatch(f.status() ?? '', /Obsolete/);
      newer.resolve(artifact(kind, 'Newest', ['third'])); await newer.done;
      assert.equal(f.field('name').value, 'Newest');
      assert.deepEqual(f.ids(), ['third']);
    }
    const older = f.pending();
    await f.open(artifact(kind, 'Final'));
    const status = f.status();
    older.resolve(artifact(kind, 'Late')); await older.done;
    assert.equal(f.field('name').value, 'Final');
    assert.equal(f.status(), status);
    f.editor.unmount();
  });

  test(kind + ': a newer invalid selection supersedes an older valid read', async () => {
    const f = fixture(kind); await f.open(artifact(kind, 'Keep'));
    for (const file of [new Blob(['{bad json']), {size: 20000, text: () => {throw Error('Do not read oversized input');}}]) {
      const older = f.pending(); await f.load(file);
      const error = f.status(); assert.ok(error);
      older.resolve(artifact(kind, 'Obsolete')); await older.done;
      assert.equal(f.field('name').value, 'Keep'); assert.equal(f.status(), error);
    }
    f.editor.unmount();
  });

  test(kind + ': edits invalidate pending files, while refreshes preserve the new state', async () => {
    const f = fixture(kind);
    const mutations = kind === 'chapter' ? [
      () => f.edit('name', 'Owner name'), () => f.edit('from', '2026-08-01'),
      () => f.edit('through', '2026-10-01'), () => f.edit('undated', true),
      () => {f.field('pick').value = 'third'; f.click('add');},
      () => f.click('gather'),
      () => f.field('entries').children[0].children.find(el => el.textContent === 'Remove from chapter').onclick(),
    ] : [
      () => f.edit('name', 'Owner name'),
      () => {f.field('pick').value = 'third'; f.click('add');},
      () => f.click('remove'), () => f.click('down'),
      () => {f.field('order').selectedIndex = 1; f.field('order').onchange({target: f.field('order')}); f.click('up');},
    ];
    for (const mutate of mutations) {
      await f.open(artifact(kind, 'Before'));
      const older = f.pending(); mutate();
      const state = [f.field('name').value, f.field('from').value, f.field('through').value, f.field('undated').checked, f.ids()];
      f.editor.update(records, []);
      older.resolve(artifact(kind, 'Obsolete', ['third'])); await older.done;
      assert.deepEqual([f.field('name').value, f.field('from').value, f.field('through').value, f.field('undated').checked, f.ids()], state);
    }
    f.editor.unmount();
  });

  test(kind + ': closing and remounting the same root invalidates pending callbacks', async () => {
    const f = fixture(kind); await f.open(artifact(kind, 'Keep'));
    const older = f.pending(); f.editor.unmount(); f.editor.mount(f.panel);
    older.resolve(artifact(kind, 'Obsolete')); await older.done;
    assert.equal(f.field('name').value, 'Keep');
    assert.deepEqual(f.ids(), ['first', 'second']);
    f.editor.unmount();
  });

  test(kind + ': refresh and viewing do not cancel a current file load', async () => {
    const f = fixture(kind); await f.open(artifact(kind));
    const older = f.pending(); f.editor.update([...records], []);
    if (kind === 'walk') {
      f.field('order').selectedIndex = 1; f.field('order').onchange({target: f.field('order')});
      f.click('start'); f.click('next'); f.click('edit');
    }
    older.resolve(artifact(kind, 'Current', ['third'])); await older.done;
    assert.equal(f.field('name').value, 'Current'); assert.deepEqual(f.ids(), ['third']);
    f.click('save'); assert.equal((await f.download()).name, 'Current');
    f.editor.unmount();
  });
}

test('chapter: date fields and undated choice survive close/reopen before gather or save', async () => {
  const before = JSON.stringify(records);
  const f = fixture('chapter');
  f.edit('name', 'Draft'); f.edit('from', '2026-09-02'); f.edit('through', '2026-09-03'); f.edit('undated', true);
  f.editor.unmount(); f.editor.mount(f.panel);
  assert.equal(f.field('name').value, 'Draft'); assert.equal(f.field('from').value, '2026-09-02');
  assert.equal(f.field('through').value, '2026-09-03'); assert.equal(f.field('undated').checked, true);
  f.click('gather'); assert.deepEqual(f.ids(), ['second', 'third']);
  f.click('save'); const saved = await f.download();
  assert.equal(saved.from, '2026-09-02'); assert.equal(saved.through, '2026-09-03');
  await f.open(artifact('chapter')); assert.equal(f.field('undated').checked, false);
  assert.equal(JSON.stringify(records), before); f.editor.unmount();
});
