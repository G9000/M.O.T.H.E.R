import test from 'node:test';
import assert from 'node:assert/strict';
import { filterCount, inArea, readingInArea, readingSource, resultCount, scopedMedia, searchPages, snapshotPage, splitClue, tagSuggestions } from '../src/garden/browse.js';

const record = (id, fields = {}) => ({
  id,
  actor: 'writer',
  kind: 'memory',
  title: 'Blue ticket',
  content: 'At the pier',
  status: 'active',
  area: 'personal',
  ...fields,
});
const all = { area: 'all', includeKeepsakes: false };
const personal = { ...all, area: 'personal' };
const snapshot = { workspaceId: 'example', generation: 'first' };
const params = { ...personal, offset: 0, limit: 50, clue: 'blue pier' };
const page = { ...snapshot, offset: 0, total: 1, shown: 1, records: [record('visible')], nextOffset: null };

test('the sidebar reports a single count unless more results are available', () => {
  assert.equal(resultCount(1, 1, false), '1 memory');
  assert.equal(resultCount(11, 11, false), '11 memories');
  assert.equal(resultCount(0, 0, true), '0 results');
  assert.equal(resultCount(1, 1, true), '1 result');
  assert.equal(resultCount(50, 83, true), '50 of 83');
  assert.equal(resultCount(83, 83, true), '83 results');
});

test('the source identifies partial snapshots separately from live full-text searches', () => {
  const partial = { ...page, total: 2 };
  const live = { ...partial, liveRevision: 8 };
  assert.equal(readingSource({ ...page, demo: true }, false), 'Sample Garden');
  assert.equal(readingSource(page, false), 'Offline snapshot');
  assert.equal(readingSource(page, true), 'Snapshot history');
  assert.equal(readingSource(partial, false), 'Partial snapshot');
  assert.equal(readingSource(live, false), 'Live Garden · Full text');
  assert.equal(readingSource(live, true), 'History · Partial snapshot');
});

test('the filter label counts each selection separately and excludes the search words and tags', () => {
  assert.equal(filterCount({ ...all, actor: '', history: false, tags: ['ticket'], clue: 'pier' }), 0);
  const scope = { ...personal, privacy: { visibility: 'private', sensitivity: 'sensitive' }, includeKeepsakes: true };
  assert.equal(filterCount(scope), 4);
  assert.equal(filterCount({ ...scope, actor: 'writer', history: true }), 6);
});

test('only saved accounts remain visible across legacy view choices and work areas', () => {
  const story = record('story', { area:'work', title:'Proud of my first release', tags:['working'] });
  const reminder = record('note', { memorySpace:'working', truncated:true, pinned:true });
  const rows = [reminder, story, record('handoff',{kind:'checkpoint'}),record('task',{kind:'task',status:'doing'}),
    record('sent',{kind:'action',status:'succeeded'}), record('waiting',{kind:'action',status:'unknown'}),
    record('done',{kind:'task',status:'done'}),record('private',{memorySpace:'working',keepsake:true}),
    record('derived',{kind:'checkpoint',references:['private']})];
  const ids = (memoryView, area='all') => inArea(rows, { ...all, area, memoryView }).map(r=>r.id);
  assert.deepEqual(ids('memories'), ['story']);
  assert.deepEqual(ids('memories', 'work'), ['story']);
  for (const choice of [undefined,'working','all']) assert.deepEqual(ids(choice), ['story']);
  const view = {...params, memoryView:'memories', area:'all', clue:'', limit:1};
  assert.deepEqual(snapshotPage(rows, view), {records:[story], total:1, nextOffset:null});
  const reading = {...story, references:[reminder], referencedBy:[rows[2]],witnessAccounts:[]};
  const scoped = readingInArea(reading, view, new Set(rows.map(r=>r.id)));
  assert.deepEqual(scoped.references, []);
  assert.deepEqual(scoped.referencedBy, []);
  assert.equal(readingInArea({...reading, memorySpace:'working'},view,new Set()),null);
});

test('a live page from a different memory selection is rejected even if the area matches', async () => {
  const request = {...params,memoryView:'memories'};
  for (const response of [
    {...page,memoryView:'all'},
    {...page,memoryView:'memories',records:[record('note',{memorySpace:'working'})]},
  ]) await assert.rejects(searchPages(async()=>response).run(request,snapshot),/changed/);
});

test('hidden sources across areas and keepsakes exclude indirect references and source URLs', () => {
  const records = [
    record('kept', { keepsake: true }),
    record('visible'),
    record('receipt', { sources: [{ uri: 'record:kept' }] }),
    record('summary', { references: ['receipt'] }),
    record('project', { area: 'work' }),
    record('minutes', { references: ['project'] }),
  ];
  assert.deepEqual(
    inArea(records, all).map((r) => r.id),
    ['visible', 'project', 'minutes']
  );
  assert.deepEqual(
    inArea(records, personal).map((r) => r.id),
    ['visible']
  );
  assert.deepEqual(
    inArea(records, { ...personal, includeKeepsakes: true }).map((r) => r.id),
    ['kept', 'visible', 'receipt', 'summary']
  );
  assert.deepEqual(inArea(records, { ...all, includeKeepsakes: true }), records);
});

test('a native snapshot can establish safety beyond its page, and cannot override a hidden derivative', () => {
  const rows = [
    record('cross-page', { areaSafe: true, keepsakeSafe: true, references: ['earlier'] }),
    record('derived', { areaSafe: true, keepsakeSafe: false }),
    record('other', { areaSafe: false, keepsakeSafe: true }),
  ];
  assert.deepEqual(inArea(rows, personal), [rows[0]]);
  assert.deepEqual(inArea(rows, all), [rows[0], rows[2]]);
  assert.deepEqual(inArea([record('uncertain', { references: ['earlier'] })], personal), []);
});

test('record navigation filters references, witnesses and linked media, including a late keepsake change', () => {
  const allowed = new Set(['visible', 'private']);
  const linked = record('linked', { areaSafe: true, keepsakeSafe: true });
  const refs = [
    linked,
    record('work', { area: 'work' }),
    record('private', { keepsake: true }),
    record('summary', { keepsakeSafe: false }),
  ];
  const full = record('visible', {
    defaultLens: 'mother',
    references: refs,
    referencedBy: refs,
    relatedMemories: refs,
    witnessAccounts: refs.slice(1),
  });
  const view = readingInArea(full, personal, allowed);
  assert.deepEqual(view.references, [linked]);
  assert.deepEqual(view.referencedBy, [linked]);
  assert.deepEqual(view.relatedMemories, [linked]);
  assert.deepEqual(view.witnessAccounts, []);
  assert.equal(view.defaultLens, 'owner');
  assert.equal(readingInArea({ ...full, keepsake: true }, personal, allowed), null);
  const images = [
    { memoryLinks: [{ memoryId: 'visible' }, { memoryId: 'private' }], uses: 2 },
    { memoryLinks: [{ memoryId: 'work' }] },
    { memoryLinks: [] },
  ];
  const listing = scopedMedia({ images, unavailableMemories: ['private', 'visible'] }, [record('visible')], personal);
  assert.deepEqual(listing.images, [{ memoryLinks: [{ memoryId: 'visible' }], uses: 1 }]);
  assert.deepEqual(listing.unavailableMemories, ['visible']);
  assert.equal(images[0].memoryLinks.length, 2);
});

test('snapshot previews require all clue words, exclude working records, and separate prior history', () => {
  const records = [
    record('one'),
    record('two'), record('decision', { kind:'decision' }),
    record('three', { content: 'Another garden' }),
    record('four', { status: 'retracted' }),
    record('five', { sourceReview: { state: 'needs_review' } }),
  ];
  const first = snapshotPage(records, { ...params, limit: 1 });
  assert.equal(first.total, 2);
  assert.equal(first.nextOffset, 1);
  assert.deepEqual(first.records[0].matchedWords, ['blue', 'pier']);
  assert.equal(snapshotPage(records, { ...params, offset: first.nextOffset, limit: 1 }).records[0].id, 'two');
  assert.equal(snapshotPage(records, { ...params, history: true }).total, 4);
  for (const clue of ['blue jazz', 'the', 'blue pier Paris'])
    assert.equal(snapshotPage(records, { ...params, clue }).total, 0);
  assert.equal(snapshotPage(records, { ...params, actor: 'someone' }).total, 0);
  assert.equal(snapshotPage(records, { ...params, kind: 'decision' }).total, 0);
});

test('a slow search cannot restore results after a different clue or area is selected', async () => {
  let finish, signal;
  const pending = new Promise((resolve) => {
    finish = resolve;
  });
  const pages = searchPages((p, s) => {
    if (p.clue === 'old') {
      signal = s;
      return pending;
    }
    return page;
  });
  const old = pages.run({ ...params, clue: 'old' }, snapshot);
  assert.deepEqual(await pages.run(params, snapshot), page);
  assert.ok(signal.aborted);
  finish({ ...page, generation: 'old' });
  assert.equal(await old, null);
  const another = pages.run(params, snapshot);
  pages.cancel();
  assert.equal(await another, null);
});

test('snapshot search and history prefer whole phrases and show the original matching passage', () => {
  const text = 'Ticketless passengers. ' + 'İ🌱 '.repeat(280) + 'We kept our blue ticket. ' + 'Late. '.repeat(90);
  const records = [
    record('a', { title:'Ticket stub', content:'The sky was blue.' }),
    record('b', { title:'Trip', content:text }),
    record('c', { title:'Inventory', content:'Blue tickets' }),
    record('d', { title:'Blue ticketless travel', content:'No passes' }),
    record('e', { title:'Blue ticket', keepsake:true }),
  ];
  for (const history of [true, false]) {
    const page = snapshotPage(records,{...params, clue:'blue ticket', history});
    assert.deepEqual(page.records.map(r => r.id), ['b','a','c']);
    const snippet = page.records[0].matchExcerpt;
    assert.match(snippet, /^….+We kept our blue ticket\..+…$/u);
    assert.ok(snippet.length <= 440 && snippet.isWellFormed() && text.includes(snippet.slice(1,-1)));
    assert.deepEqual(page.records[2].matchedWords, ['blue','tickets']);
  }
});

test('snapshot results search conversation text and exclude clipped data and metadata keys', () => {
  const content = JSON.stringify({format:'mother.selected-conversation.v1',
    originals:[{speaker:'user', author:'Mira', text:'The paper ferry.'}]});
  const rows = [record('one',{content}),record('clipped',{content:content.slice(0,-5),truncated:true})];
  const query = clue => snapshotPage(rows,{...params,clue}).records;
  assert.deepEqual(query('originals'),[]);
  assert.deepEqual(query('paper').map(r => r.matchExcerpt),['User · Mira · The paper ferry.']);
});

test('rejects changed identity, broken paging and responses inconsistent with a scope', async () => {
  for (const change of [
    { generation: 'new' },
    { workspaceId: 'elsewhere' },
    { offset: 2 },
    { nextOffset: 0 },
    { nextOffset: 1 },
    { shown: 2 },
    { total: 2 },
    { records: [record('unrelated', { area: 'work' })] },
    { records: [record('hidden', { keepsake: true })] },
    { records: [record('history', { status: 'superseded' })] },
  ]) {
    await assert.rejects(searchPages(async () => ({ ...page, ...change })).run(params, snapshot), /changed/);
  }
});

test('live clue goes only in the JSON body, with blank optional filters omitted', async (t) => {
  const saved = {};
  const calls = [];
  for (const [name, value] of Object.entries({
    location: { hash: '#synthetic', pathname: '/', search: '' },
    history: { replaceState() {} },
    sessionStorage: { getItem() {}, setItem() {} },
    fetch: async (path, init) => {
      calls.push([path, init]);
      return { ok: true, json: async () => (path === './api/session' ? { session: 'example-session' } : page) };
    },
  })) {
    saved[name] = Object.getOwnPropertyDescriptor(globalThis, name);
    Object.defineProperty(globalThis, name, { value, configurable: true });
  }
  t.after(() => {
    for (const [name, desc] of Object.entries(saved)) {
      if (desc) Object.defineProperty(globalThis, name, desc);
      else delete globalThis[name];
    }
  });
  const session = await import('../src/garden/session.js?isolated');
  await session.loadSnapshot();
  const signal = new AbortController().signal;
  await session.searchGarden({ ...params, kind: '', actor: '', history: false }, signal);
  const [path, init] = calls.at(-1);
  assert.equal(path, './api/garden/search');
  assert.equal(init.method, 'POST');
  assert.equal(init.headers.Authorization, 'Bearer example-session');
  assert.equal(init.headers['Content-Type'], 'application/json');
  assert.equal(init.signal, signal);
  assert.deepEqual(JSON.parse(init.body), {...params,memoryView:'memories'});
  await session.fetchSnapshot('rev');
  assert.equal(calls.at(-1)[0], './api/garden?memoryView=memories&since=rev');
  await session.fetchReading('id', {});
  assert.equal(calls.at(-1)[0], './api/garden/records/id?memoryView=memories');
  await session.searchGarden({...params, memoryView:'working'}, signal);
  assert.equal(JSON.parse(calls.at(-1)[1].body).memoryView,'memories');
  Object.defineProperty(globalThis, 'fetch', {value:async () => ({ok:false,status:404}), configurable:true});
  assert.deepEqual(await session.fetchReading('id', {}, true), {filtered:true});
  assert.equal(await session.fetchReading('id', {}, false), null);
});

test('tag filters intersect aliases and ordinary clues without treating C# as a tag', () => {
  assert.deepEqual(splitClue('C# #Night-Sky #NIGHT-sky #星'), {clue:'C#',tags:['night-sky','星']});
  const tagged = record('a', {tags:['night-sky','family'], tagAliases:[{alias:'stars',tag:'night-sky'}]});
  const others = [record('b', {tags:['family']}), record('c')];
  assert.deepEqual(tagSuggestions([tagged, ...others], '#sta'), ['night-sky']);
  assert.deepEqual(tagSuggestions([tagged, record('hidden', {tags:['hidden'],status:'retracted'})], '#family #'), ['night-sky']);
  for (const input of ['#stars #family', 'pier #stars #family']) {
    const page = snapshotPage([tagged, ...others], {...params, ...splitClue(input)});
    assert.deepEqual(page.records.map(r => r.id), ['a']);
  }
});
