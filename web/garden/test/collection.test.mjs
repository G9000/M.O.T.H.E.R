import test from 'node:test';
import assert from 'node:assert/strict';
import {
  buildCollection, timeline, preservation, composeLetter, letterSources, letterText,
  collectionState,
} from '../src/garden/collection-data.js';
import { compareBackup, inspectBundle } from '../src/garden/collection-backup.js';

const account = {
  id: 'a', kind: 'memory', status: 'active', basis: 'owner_statement', actor: 'scribe',
  title: 'A morning by the lake', revision: 3, content: 'A saved paraphrase.',
  createdAt: '2025-02-19T08:00:00Z', eventDate: {value: '2024-07-01'},
};
const capture = {
  ...account, id: 'b', basis: 'source', actor: 'agent', title: 'Orchard',
  eventDate: null, createdAt: '2026-03-01T01:00:00Z',
  content: JSON.stringify({format: 'mother.selected-conversation.v1', eventDate: '2019-02-18',
    originals: [{speaker: 'user', author: 'Cleo', text: 'We met in Zürich.'},
      {speaker: 'assistant', author: 'Finch', text: 'What happened next?'}],
    summary: {author: 'Finch', text: 'Not the original.'}}),
};
const reflection = {...account, id: 'c', basis: 'model_inference', actor: 'Finch',
  title: 'Witness Journal | The lake', references: ['a', 'outside', 'a'],
  content: 'I wonder if the trip mattered. Possibly in March 2019.', eventDate: null};
const image = {sha256: 'a'.repeat(64), mediaType: 'image/png',
  acquisitions: [{originalFilename: 'day.png', eventTime: {at: '2024-01-02'}}],
  memoryLinks: [{memoryId: 'c'}, {memoryId: 'c'}]};
const records = [account, reflection, capture];
const collection = buildCollection(records, {images: [image]});

test('Timeline uses explicit dates and actual references, with unknown dates separate', () => {
  const visible = timeline(collection);
  assert.deepEqual(visible.map(e => e.record.id), ['a', 'b', 'c']);
  assert.equal(visible[0].date.source, 'owner');
  assert.equal(visible[1].date.source, 'selected conversation');
  assert.equal(visible[1].date.value, '2019-02-18');
  assert.equal(visible[2].date, null);
  assert.deepEqual(visible[0].incoming, [reflection]);
  assert.deepEqual(visible[2].outgoing, [account]);
  assert.equal(visible[2].unavailable, 1);
  assert.deepEqual(visible[2].media, [image]);
  assert.deepEqual(timeline(collection, {year: '2019'}).map(e => e.record.id), ['b']);
  assert.deepEqual(timeline(collection, {year: 'unknown', kind: 'media'}).map(e => e.record.id), ['c']);
  assert.equal(timeline(collection, {q: 'Cleo Zürich'})[0].record.id, 'b');
  assert.equal(timeline(collection, {q: 'day.png'})[0].record.id, 'c');
  assert.equal(timeline(collection, {q: 'outside'}).length, 0);
  assert.equal(timeline(collection, {kind: 'reflections'})[0].record.id, 'c');
  assert.equal(timeline(collection, {kind: 'linked'}).length, 2);
});

test('Timeline label shortcuts use named speakers or explicit labels, never inferred locations', () => {
  const data = buildCollection([capture, {...account, content: 'Place: Harbor\nPerson: Hannah\nSubject: Travel'},
    {...reflection, content: 'Place: Atlantis'}]);
  const selected = label => timeline(data, {label}).map(entry => entry.record.id);
  assert.deepEqual(selected('speaker · Cleo'), ['b']);
  assert.deepEqual(selected('place · Zürich'), []);
  assert.deepEqual(selected('place · Harbor'), ['a']);
  assert.deepEqual(selected('person · Hannah'), ['a']);
  assert.deepEqual(selected('subject · Travel'), ['a']);
  assert.deepEqual(selected('place · Atlantis'), []);
});

test('Retired, unchecked, and pending text never produces a timeline entry or draft', () => {
  const blocked = [{status: 'retracted'}, {status: 'superseded'}, {status: 'cancelled'},
    {status: 'pending'}, {sourceReview: {state: 'needs_review'}}, {kind: 'checkpoint'}];
  for (const patch of blocked) {
    const current = buildCollection([account, {...reflection, ...patch}]);
    assert.deepEqual(timeline(current).map(e => e.record.id), ['a']);
    assert.deepEqual(timeline(current)[0].incoming, []);
    assert.throws(() => composeLetter(current, ['c']));
  }
});

test('Letters retain selected order, attribution, date uncertainty, and uneditable source details', () => {
  const before = JSON.stringify(records);
  const draft = composeLetter(collection, ['b', 'c', 'a']);
  assert.match(draft.body, /Cleo/);
  assert.match(draft.body, /assistant.*Finch/);
  assert.match(draft.body, /We met in Zürich/);
  assert.doesNotMatch(draft.body, /Not the original/);
  assert.match(draft.body, /reflection/i);
  assert.match(draft.body, /paraphrase/i);
  assert.match(draft.body, /event date unknown/i);
  assert.deepEqual(draft.sources.map(s => s.id), ['b', 'c', 'a']);
  assert.throws(() => composeLetter(collection, []));
  assert.throws(() => composeLetter(collection, ['a', 'a']));
  draft.body = 'Owner words';
  draft.edited = true;
  const copy = letterText(draft, collection);
  assert.match(copy, /Owner words/);
  assert.match(copy, /revision 3/);
  assert.match(copy, /Cleo|Orchard/);
  assert.doesNotMatch(copy, /outside/);
  const updated = buildCollection([{...capture, revision: 4}, reflection]);
  assert.deepEqual(letterSources(draft, updated).map(s => s.state), ['revised', 'current', 'unavailable']);
  assert.throws(() => letterText(draft, updated));
  assert.equal(JSON.stringify(records), before);
});

test('Structured previews cannot masquerade as complete conversations or letters', () => {
  const bad = [ {...capture, content: capture.content.slice(0, 70), truncated: true},
    {...capture, content: JSON.stringify({format: 'mother.selected-conversation.v1', originals: [{}]})},
    {...capture, content: ' '} ];
  for (const record of bad) {
    const data = buildCollection([record]);
    assert.throws(() => composeLetter(data, ['b']));
    assert.equal(preservation(data).incomplete.length, 1);
  }
  const preview = composeLetter(buildCollection([{...account, truncated: true}]), ['a']);
  assert.match(preview.body, /excerpt/i);
  const dated = {...bad[0], capturedEventDate: '2017-04-14'};
  assert.deepEqual(timeline(buildCollection([dated]))[0].date, {value: '2017-04-14', source: 'selected conversation'});
  assert.deepEqual(timeline(buildCollection([{...dated, eventDate: account.eventDate}]))[0].date,
    {value: '2024-07-01', source: 'owner'});
});

test('Local backup inspection checks folder inventory, size, row counts, identity and SHA-256', async () => {
  const file = (name, text) => Object.assign(new Blob([text]), {name, webkitRelativePath: 'bundle/' + name});
  const text = '{"key":"state","value":"00"}\n';
  const row = file('chunk-00000000.jsonl', text);
  const sha256 = Buffer.from(await crypto.subtle.digest('SHA-256', await row.arrayBuffer())).toString('hex');
  const chunk = {file: row.name, sizeBytes: row.size, section: 'garden_metadata', rows: 1, sha256};
  const manifest = {format: 1, requiredExtensions: {'mother:full-garden': 1},
    workspaceId: 'test', generation: 'one', sections: {garden_metadata: 1}, chunks: [chunk]};
  const meta = patch => file('manifest.json', JSON.stringify({...manifest, ...patch}));
  const check = (files, canceled = () => false) => inspectBundle(files, 'test', 'one', canceled);
  assert.deepEqual(await check([meta(), row]), {chunks: 1, rows: 1, bytes: row.size});
  for (const files of [[meta()], [meta(), row, row], [meta(), row, file('other', 'x')],
    [meta(), file(row.name, text.replace('00', '01'))], [meta(), {...row, webkitRelativePath: 'bundle/r/' + row.name}],
    [meta(), file(row.name, text + 'x')], [meta({generation: 'other'}), row],
    [meta({sections: {garden_metadata: 5}}), row], [meta({requiredExtensions: {new: 1}}), row],
    [meta({chunks: [{...chunk, sizeBytes: 9 * 1024 * 1024}]}), row],
    [meta({sections: {garden_metadata: 2}, chunks: [{...chunk, rows: 2}]}), row],
    [meta({chunks: [{...chunk, file: '../' + row.name}]}), row]]) await assert.rejects(check(files));
  await assert.rejects(check([meta(), row], () => true), /cancelled/);
});

test('Preservation distinguishes incomplete previews from missing or unverified evidence', () => {
  const check = {...reflection, id: 'd', sourceReview: {state: 'needs_review'}};
  const data = buildCollection([...records, check, {...account, id: 'e', truncated: true},
    {...account, id: 'f', historyOmitted: 3}, {...account, id: 'g', status: 'retracted'}],
    {images: [], unavailableMemories: ['a', 'unknown']});
  const audit = preservation(data);
  assert.deepEqual(audit.duplicates.map(set => set.map(r => r.id)), [['a', 'f']]);
  assert.deepEqual(audit.incomplete, []);
  assert.deepEqual(audit.unavailable.map(r => r.id), ['c']);
  assert.deepEqual(audit.withheld.map(r => r.id), ['a']);
  assert.deepEqual(audit.previews.map(r => r.id), ['e']);
  assert.deepEqual(audit.history.map(r => r.id), ['f']);
  assert.deepEqual(audit.review, [check]);
  assert.deepEqual(audit.undated, [reflection]);
});

test('Only a matching owner report can be compared, with no claim of verified backup health', () => {
  const report = {workspaceId: 'test', generation: 'one', rows: 12, chunks: 2, bytes: 2034};
  assert.deepEqual(compareBackup(JSON.stringify(report), 'test', 'one'), {rows: 12, chunks: 2, bytes: 2034});
  for (const patch of [{generation: 'old'}, {workspaceId: 'other'}, {rows: -1},
    {chunks: '1'}, {bytes: 0.5}, {token: 'unrelated'}])
    assert.throws(() => compareBackup(JSON.stringify({...report, ...patch}), 'test', 'one'));
  assert.throws(() => compareBackup(JSON.stringify(report), undefined, undefined));
});

test('Letter drafts stay in memory per Garden generation, area, and keepsake choice', () => {
  const state = {};
  const scope = {workspaceId: 'garden', generation: '01', area: 'personal', includeKeepsakes: false};
  const local = collectionState(state, scope);
  local.draft = composeLetter(collection, ['a']);
  assert.equal(collectionState(state, {...scope, view: 'timeline'}).draft, local.draft);
  for (const change of [{area: 'work'}, {memoryView:'working'}, {includeKeepsakes: true}, {workspaceId: 'another'}, {generation: '02'}])
    assert.ok(!collectionState(state, {...scope, ...change}).draft);
});
