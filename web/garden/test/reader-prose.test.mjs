import test from 'node:test';
import assert from 'node:assert/strict';
import { createReader, fromSnapshot } from '../src/garden/reader.js';

const heading = 'HIGHLY PRIVATE, RETROSPECTIVE ASSISTANT REFLECTION, WRITTEN 2026-01-01.';
const base = {
  id: 'letter', title: 'Witness | The workshop', kind: 'memory', status: 'active',
  actor: 'Finch', basis: 'model_inference', revision: 1, updatedAt: '2026-01-01',
};

async function open(t, record, linked = [], overrides = {}) {
  const records = [record, ...linked];
  const reading = { ...fromSnapshot(record, records), partial: false, curation: { editable: true }, ...overrides };
  const previous = globalThis.document;
  globalThis.document = {};
  t.after(() => { globalThis.document = previous; });
  const handlers = {};
  const root = {
    hidden: true, setAttribute() {}, addEventListener(name, fn) { handlers[name] = fn; },
    querySelector() { return { focus() {} }; },
  };
  createReader(root, {
    fetchReading: async () => reading,
    snapshotOf: id => records.find(s => s.id === id), all: () => records, order: () => [record.id],
  }).open(record.id, null);
  await new Promise(resolve => setImmediate(resolve));
  return {
    html: () => root.innerHTML,
    pick: lens => handlers.click({ target: { closest: () => ({ dataset: { lens } }) } }),
  };
}

test('a dense reflection keeps every sentence, its visible privacy label and its original version', async t => {
  const body = 'You told me you stayed until the last lantern was lit. '.repeat(10) + 'I may be mistaken.';
  const content = heading + ' ' + body;
  const view = await open(t, { ...base, content, keepsake: true, references: ['missing'] });
  const [page, source] = view.html().split('<details class="roriginal">');
  assert.match(page, /<h2[^>]*>The workshop<\/h2>/);
  assert.match(page, /Highly private/);
  assert.match(page, /A reflection by Finch/);
  assert.match(page, /Review status unavailable/);
  assert.match(page, /Memory · Keepsake/);
  assert.match(page, /<details class="rcuration"\s*>/);
  assert.doesNotMatch(page, /RETROSPECTIVE/);
  const paragraphs = page.match(/class="rtext rletter">([\s\S]+?)<\/div>/)[1].split('</p><p>');
  assert.ok(paragraphs.length > 1);
  assert.equal(paragraphs.join('').slice(3, -4), body);
  assert.ok(source.includes(content));
  assert.match(source, /a record not in this garden view/);
  view.pick('archive');
  assert.match(view.html(), /Witness \| The workshop/);
  assert.match(view.html(), /Record ID/);
});

test('authored breaks and evidence stay distinct across linked reflections and owner accounts', async t => {
  const owner = { ...base, id: 'owner', basis: 'owner_statement', content: heading + ' Her account.' };
  const linked = { ...base, references: [owner.id], truncated: true,
    sources: [{ label: '<img>', uri: 'https://example.org' }],
    content: 'A line.\nAnother line.\r\n\r\n<script> & a note.' };
  const view = await open(t, owner, [linked]);
  assert.match(view.html(), /A linked reflection by Finch/);
  assert.match(view.html(), /<p>A line\.\nAnother line\.<\/p><p>&lt;script&gt; &amp; a note\.<\/p>/);
  assert.match(view.html(), /Original excerpt/);
  assert.doesNotMatch(view.html(), /<script>|<img>|rprivate/);
  view.pick('owner');
  assert.match(view.html(), /Paraphrased from your conversation/);
  assert.ok(view.html().includes(owner.content));
  assert.doesNotMatch(view.html(), /rletter|A linked reflection/);
});

test('partial reflections keep warnings visible and cannot be curated', async t => {
  const view = await open(t, { ...base, truncated: true, content: 'HIGHLY PRIVATE, other wording.',
    sourceReview: { state: 'needs_review' } }, [], { partial: true });
  assert.match(view.html(), /Source review needed/);
  assert.match(view.html(), /Only the beginning/);
  assert.match(view.html(), /<p>HIGHLY PRIVATE, other wording\.<\/p>/);
  assert.doesNotMatch(view.html(), /data-curate/);
});
