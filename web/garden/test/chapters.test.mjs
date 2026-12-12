import assert from 'node:assert/strict';
import test from 'node:test';

const chapters = await import('../src/garden/chapters.js').catch(() => ({}));
const saved = {
  format: 'mother-chapter-v1', workspace: 'garden', generation: 'one',
  name: 'September', from: '2026-09-01', through: '2026-09-30',
  records: ['late', 'unknown', 'letter'],
};
const accounts = [
  {id: 'late', title: 'A remembered opening', kind: 'memory', actor: 'recorder',
    createdAt: '2026-10-18T10:00:00Z', eventDate: {value: '2026-09-03', source: 'owner'}, content: 'Original words.'},
  {id: 'unknown', title: 'An undated account', kind: 'memory', actor: 'witness',
    createdAt: '2026-09-05T10:00:00Z', content: 'Possibly September, possibly October.'},
  {id: 'letter', title: 'A letter', kind: 'artifact', actor: 'letter-writer',
    createdAt: '2026-09-25T10:00:00Z', content: JSON.stringify({format: 'mother.selected-conversation.v1',
      eventDate: '2026-09-02', originals: [{speaker: 'user', author: 'River', text: 'The opening felt peaceful.'}]})},
];
const media = [{sha256: 'a'.repeat(64), mediaType: 'image/png',
  acquisitions: [{originalFilename: 'Opening.png'}], memoryLinks: [{memoryId: 'late'}]}];

test('chapters order by event date while keeping undated and unavailable accounts readable', () => {
  assert.equal(typeof chapters.chapterEntries, 'function', 'Life Chapters must resolve selected accounts');
  const entries = chapters.chapterEntries(saved, accounts, media);
  assert.deepEqual(entries.map(e => e.id), ['letter', 'late', 'unknown']);
  assert.equal(entries[1].record, accounts[0]);
  assert.equal(entries[1].event.source, 'owner');
  assert.equal(entries[0].event.source, 'selected conversation');
  assert.equal(entries[2].event, null);
  assert.equal(entries[1].media[0], media[0]);
  assert.deepEqual(chapters.chapterEntries(saved, accounts.slice(1), media).map(e => e.id),
    ['letter', 'unknown', 'late']);
  assert.deepEqual(accounts[0].eventDate, {value: '2026-09-03', source: 'owner'});
});

test('event dates are explicit and valid, with owner dates taking precedence', () => {
  assert.equal(typeof chapters.chapterEventDate, 'function', 'Chapter dates must distinguish event and recording time');
  assert.equal(chapters.chapterEventDate({createdAt: '2026-09-01', content: 'On 2026-09-02 we met.'}), null);
  assert.equal(chapters.chapterEventDate({eventDate: {value: '2026-02-30'}}), null);
  assert.equal(chapters.chapterEventDate({content: '{"format":"mother.selected-conversation.v1","eventDate":'}), null);
  assert.equal(chapters.chapterEventDate({...accounts[2], eventDate: {value: '2026-09-07'}}).value, '2026-09-07');
});

test('truncated conversations retain their projected date without exposing raw JSON', () => {
  const partial = {truncated:true, capturedEventDate:'2026-09-02', content:'{"format":"mother.selected-conversation.v1","originals":['};
  assert.deepEqual(chapters.chapterEventDate(partial), {value:'2026-09-02', source:'selected conversation'});
  assert.deepEqual(chapters.chapterEventDate({...partial,eventDate:{value:'2026-09-08'}}), {value:'2026-09-08',source:'owner'});
  assert.equal(chapters.chapterEventDate({...partial,capturedEventDate:'2026-02-29'}), null);
  assert.match(chapters.accountPreview(partial), /Open the full account/);
  assert.match(chapters.accountPreview(accounts[2]), /user · River/);
});

test('portable chapter files validate identity, dates and account references', () => {
  assert.equal(typeof chapters.parseChapter, 'function', 'Life Chapters must reopen portable files');
  assert.deepEqual(chapters.parseChapter(JSON.stringify(saved), 'garden', 'one'), saved);
  for (const change of [
    {workspace: 'another'}, {generation: 'two'}, {format: 'mother-walk-v1'}, {name: ' '},
    {from: '2026-02-30'}, {through: '2026-08-01'}, {records: ['late', 'late']},
    {records: ['https://example.test/']}, {records: []}, {records: ['media:' + 'a'.repeat(64)]},
  ]) assert.throws(() => chapters.parseChapter(JSON.stringify({...saved, ...change}), 'garden', 'one'));
});

test('the chapter editor saves, reopens and links each media item to its supporting account', async () => {
  assert.equal(typeof chapters.createChapters, 'function', 'Life Chapters need a working editor');
  const nodes = new Map();
  const node = () => ({children: [], dataset: {}, value: '', checked: false,
    replaceChildren(...items) {this.children = items;}, append(...items) {this.children.push(...items);},
    add(item) {this.children.push(item);}, focus() {}, setAttribute() {}});
  const panel = {querySelector(selector) {
    if (!nodes.has(selector)) nodes.set(selector, node());
    return nodes.get(selector);
  }};
  globalThis.Option = class {constructor(text, value) {Object.assign(this, {text, value});}};
  let download;
  globalThis.document = {createElement(tag) {
    const el = node(); el.tagName = tag;
    if (tag === 'a') el.click = () => {download = fetch(el.href).then(r => r.text());};
    return el;
  }};
  const field = name => panel.querySelector('[data-' + name + ']');
  const click = action => panel.onclick({target: {closest: () => ({dataset: {[action]: ''}, disabled: false})}});
  const reads = [];
  const editor = chapters.createChapters({workspaceId: 'garden', generation: 'one'}, id => reads.push(id));
  editor.update(accounts, media);
  editor.mount(panel);
  field('name').oninput({target: {value: saved.name}});
  field('from').value = saved.from;
  field('through').value = saved.through;
  field('undated').checked = true;
  click('gather');
  click('save');
  const exported = JSON.parse(await download);
  assert.deepEqual([...exported.records].sort(), [...saved.records].sort());
  assert.equal(exported.from, saved.from);
  assert.equal(exported.through, saved.through);
  assert.equal(exported.name, saved.name);
  assert.equal(exported.format, saved.format);
  assert.ok(!JSON.stringify(exported).includes('Original words.'));
  const cards = field('entries').children;
  assert.equal(cards.length, 3);
  editor.update([...accounts, {id: 'unrelated', title: 'Unrelated new account'}], media);
  assert.equal(field('entries').children, cards, 'An unrelated refresh must retain the open chapter and media controls');
  const late = cards.find(card => card.children.some(el => el.textContent === accounts[0].title));
  const figure = late.children.find(el => el.tagName === 'figure');
  const sourceButton = figure.children.find(el => el.textContent === 'Open supporting account');
  sourceButton.onclick();
  assert.deepEqual(reads, ['late']);
  const reopener = chapters.createChapters({workspaceId: 'garden', generation: 'one'}, () => {});
  reopener.update(accounts.slice(1), media);
  reopener.mount(panel);
  await field('file').onchange({target: {files: [new Blob([JSON.stringify(exported)])]}});
  assert.match(panel.querySelector('[role=status]').textContent, /Opened September/);
  assert.equal(field('entries').children.length, 3);
  assert.ok(field('entries').children.some(card => card.children.some(el => el.textContent?.includes('Unavailable'))));
  editor.unmount(); reopener.unmount();
});
