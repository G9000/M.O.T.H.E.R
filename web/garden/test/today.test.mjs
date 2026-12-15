import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { controls } from '../src/eden/controls.js';
import { demoSnapshot } from '../src/garden/demo.js';
import { createToday, todayPages } from '../src/garden/today.js';
import { localDay, todaySuggestions } from '../src/garden/today-data.js';

const day = '2026-07-14';
const scope = { area: 'all', memoryView: 'memories', includeKeepsakes: false };
const all = { ...scope, memoryView: 'all' };
const row = (id, extra = {}) => ({
  id, revision: 2, title: 'The ' + id, content: 'We met near the ferry.',
  kind: 'memory', basis: 'owner_statement', area: 'work', status: 'active',
  createdAt: '2021-01-04T00:00:00Z', updatedAt: '2022-02-02T00:00:00Z',
  references: [], ...extra,
});
const snapshot = { workspaceId: 'sample', generation: 'first', records: [row('visit')] };
const live = { ...snapshot, liveRevision: 'current' };
const entry = { kind: 'rediscover', title: 'An earlier visit', reason: 'An older story.',
  sources: [{ id: 'visit', revision: 2 }] };
function response(args, extra = {}) {
  return { workspaceId: 'sample', generation: 'first', ...args, items: [entry], ...extra };
}

test('the walk, navigation bar and direct link lead to Today without requiring a topic or a network search', () => {
  const html = readFileSync(new URL('../index.html', import.meta.url), 'utf8');
  const home = readFileSync(new URL('../src/garden/home.js', import.meta.url), 'utf8');
  assert.match(html, /data-view="today"[^>]*>Today/);
  assert.match(html, /<section id="today" aria-labelledby="today-name" hidden>/);
  assert.match(html, /<label for="today-topic">/);
  assert.match(controls, /data-action="today" aria-label="Today"/);
  assert.match(home, /onToday: \(\) => show\('today'\)/);
  assert.match(home, /'today'.*\.includes\(initial\)/);
  assert.equal(localDay(new Date(2024, 1, 29, 0, 15)), '2024-02-29');
});

test('Today uses both privacy filters and rejects stale selections even for overlapping results', async () => {
  const privacy = {visibility:'private', sensitivity:'sensitive'};
  const records = [row('visit', {privacy}), row('other')];
  const filtered = {...scope, privacy};
  const offline = await todaySuggestions().load({...snapshot, records}, filtered, '', day);
  assert.deepEqual([...new Set(offline.flatMap(item => item.sources.map(r => r.id)))], ['visit']);
  const source = {...live, records};
  const matches = await todaySuggestions(args => response(args)).load(source, filtered, '', day);
  assert.equal(matches[0].sources[0].id, 'visit');
  for (const mismatched of [undefined, {visibility:'private'}, {sensitivity:'sensitive'}, {...privacy, visibility:'public'}]) {
    const stale = todaySuggestions(args => response(args, {privacy:mismatched}));
    await assert.rejects(stale.load(source, filtered, '', day), /no longer match/);
  }
});

test('offline pages do not contact a service and exclude working notes, keepsakes and dependent accounts by default', async () => {
  const sample = demoSnapshot(14);
  const saved = structuredClone(sample);
  const garden = todaySuggestions(() => assert.fail('Offline view attempted a request.'));
  const items = await garden.load(sample, scope, '', day);
  const sources = items.flatMap(item => item.sources);
  assert.ok(items.some(item => item.kind === 'connection'));
  assert.ok(items.some(item => item.kind === 'theme'));
  assert.ok(sources.every(source => !source.keepsake && source.memorySpace !== 'working'));
  assert.ok(items.every(item => item.kind !== 'continue' && item.kind !== 'tend'));
  const selected = await garden.load(sample, { ...all, area: 'work', memoryView: 'working' });
  assert.deepEqual(selected.map(item => item.kind), ['continue', 'tend', 'reflection']);
  assert.ok(selected.flatMap(item => item.sources).every(row => row.title === 'The field guide proofs'));
  assert.deepEqual(sample, saved);

  const hidden = { ...snapshot, records: [
    row('letter', { references: ['derived'] }), row('derived', { references: ['private'] }),
    row('private', { keepsake: true }), row('removed', { status: 'retracted' }),
    row('review', { sourceReview: { state: 'needs_review' } }),
  ] };
  assert.deepEqual(await garden.load(hidden, scope), []);
  const visible = await garden.load(hidden, { ...scope, includeKeepsakes: true });
  assert.ok(visible.some(item => item.kind === 'connection'));
  assert.ok(visible.flatMap(item => item.sources).every(r => !r.sourceReview && r.status === 'active'));
});

test('only explicit, distinct event dates on eligible accounts support change over time', async () => {
  const earlier = row('pier', { tags: ['map'], eventDate: { value: '2020-06-01' } });
  const later = row('orchard', { tags: ['map'], eventDate: { value: '2023-03-08' },
    kind: 'decision', status: 'confirmed' });
  const other = row('cabin', { tags: ['snow'], eventDate: { value: '2002-01-01' } });
  const garden = todaySuggestions();
  const find = async second => (await garden.load({ ...snapshot, records: [later, second, other] },
    all, '  #map  ', day)).find(item => item.kind === 'change');
  const compare = await find(earlier);
  assert.deepEqual(compare.sources.map(r => r.id), ['pier', 'orchard']);
  for (const change of [{ eventDate: null }, { eventDate: later.eventDate }, { memorySpace: 'working' },
    { basis: 'model_inference' }, { kind: 'decision', status: 'proposed' }, { kind: 'checkpoint' }]) {
    assert.equal(await find({ ...earlier, ...change }), undefined);
  }
  assert.deepEqual(await garden.load(snapshot, scope, '#missing'), []);
});

test('unsettled actions keep their status and verification warning', async () => {
  const records = [row('shipment', {kind:'action',status:'unknown',basis:undefined})];
  const result = await todaySuggestions().load({ ...snapshot, records }, all);
  const page = todayPages(result, all);
  assert.match(page, /unknown/);
  assert.match(page, /Verify it before trying again/);
});

test('dated stories take priority over directory entries and reflection uses another account', async () => {
  const dated = value => ({ eventDate: { value } });
  const records = [row('directory'),row('clay',dated('2021-07-10')),row('kiln',dated('2022-06-20'))];
  const garden = todaySuggestions();
  const pick = async date => {
    const items = await garden.load({ ...snapshot, records }, scope, '', date);
    const id = kind => items.find(item => item.kind === kind).sources[0].id;
    assert.deepEqual([id('rediscover'),id('reflection')].sort(), ['clay','kiln']);
    return id('rediscover');
  };
  assert.notEqual(await pick(day),await pick('2026-07-15'));
});

test('a technical handoff is resumable without being interpreted as a personal milestone', async () => {
  const records = [
    row('build', { kind: 'checkpoint', content: 'The CI build passed.', nextStep: 'Update the release notes.' }),
    row('proofs', { kind: 'task', status: 'done' }),
  ];
  const result = await todaySuggestions().load({ ...snapshot, records }, all);
  assert.deepEqual(result.map(item => item.kind), ['continue']);
  assert.match(todayPages(result, all), /Update the release notes/);
});

test('offline Tend skips withdrawn, quoted, structured and clipped passages', async () => {
  const candidate = async (content, truncated = false) => {
    const records = [row('day', { kind: 'checkpoint', content, truncated })];
    const ideas = await todaySuggestions().load({ ...snapshot, records }, all);
    return ideas.some(item => item.kind === 'tend');
  };
  for (const text of ['> I felt proud.', '“I felt proud.”', '{"note":"I felt proud."}',
    'I felt proud. Don’t save this.', 'OFF THE RECORD\nI promised myself I would write.'])
    assert.equal(await candidate(text), false);
  assert.equal(await candidate('I felt proud.', true), false);
  assert.equal(await candidate('Saya rasa bangga hari ini.'), true);
  assert.equal(await candidate('我第一次畫畫。'), true);
});

test('live comparisons reject a reflection, duplicate day or inferred event date', async () => {
  const change = { ...entry, kind: 'change', sources: [...entry.sources, { id: 'later', revision: 2 }] };
  const garden = todaySuggestions(async args => response(args, { items: [change] }));
  const load = extra => garden.load({ ...live, records: [
    row('visit', { eventDate: { value: '2020-02-01' } }),
    row('later', { eventDate: { value: '2023-05-01' }, ...extra }),
  ] }, all);
  assert.equal((await load({}))[0].kind, 'change');
  for (const bad of [{ basis: 'model_inference' }, { basis: 'source' }, { memorySpace: 'working' },
    { eventDate: { value: '2020-02-01' } }, { eventDate: null }]) await assert.rejects(load(bad), /no longer match/);
});

test('a stable daily choice skips recently opened entries without permanently recording a reading history', async () => {
  const garden = todaySuggestions();
  const pick = async () => (await garden.load(snapshot, scope, '', day)).find(item => item.kind === 'rediscover');
  assert.deepEqual(await pick(), await pick());
  garden.remember('visit');
  assert.equal(await pick(), undefined);
  assert.ok((await todaySuggestions().load(snapshot, scope, '', day)).some(item => item.kind === 'rediscover'));
});

test('send only recent visible IDs and the selected scope, including Unicode topics measured by scalar values', async () => {
  const calls = [];
  const garden = todaySuggestions(async args => { calls.push(args); return response(args); });
  const records = [...live.records, ...Array.from({ length: 54 }, (_, i) => row('page-' + i)),
    row('hidden', { keepsake: true }), row('other', { area: 'personal' }),
    row('note', { memorySpace: 'working' }), row('inactive', { status: 'superseded' })];
  for (const r of records) garden.remember(r.id);
  garden.remember(null);
  garden.remember('page-53');
  const topic = '木' + '🌿'.repeat(119);
  const result = await garden.load({ ...live, records }, { ...scope, area: 'work' }, ' ' + topic + ' ', day);
  assert.equal(result[0].sources[0], records[0]);
  assert.deepEqual(calls[0], { ...scope, area: 'work', topic, day,
    recentlyRead: Array.from({ length: 46 }, (_, i) => 'page-' + (i + 8)) });
  await assert.rejects(garden.load(live, scope, topic + 'a'), /120/);
  await assert.rejects(garden.load(live, scope, '🌿'), /word or number/);
  await assert.rejects(garden.load(live, scope, 'x\u0000y'), /control characters/);
  assert.equal(calls.length, 1);
});

test('live suggestions fail closed on identity, scope, missing sources, stale revisions and withdrawn records', async () => {
  const load = (change, data = live) => todaySuggestions(async args => response(args, change))
    .load(data, scope, 'visit', day);
  for (const bad of [{ workspaceId: 'other' }, { generation: 'other' }, { topic: 'wrong' },
    { day: '2020-01-01' }, { area: 'personal' }, { memoryView: 'all' }, { includeKeepsakes: true },
    { items: null }, { items: [{ ...entry, kind: 'unknown' }] }, { items: [{ ...entry, title: 5 }] }])
    await assert.rejects(load(bad), /no longer match/);
  for (const sources of [[], [null], [{ id: 'visit', revision: 1 }], [{ id: 'absent', revision: 2 }],
    [...entry.sources, ...entry.sources], [...entry.sources, { id: 'unavailable', revision: 2 }]])
    await assert.rejects(load({ items: [entry, { ...entry, sources }] }), /no longer match/);
  for (const changed of [{ keepsake: true }, { keepsakeSafe: false }, { status: 'retracted' },
    { sourceReview: { state: 'needs_review' } }, { memorySpace: 'working' }])
    await assert.rejects(load({}, { ...live, records: [row('visit', changed)] }), /no longer match/);
});

test('stale responses and late errors cannot replace a later topic or restore a closed view', async () => {
  let resolve, reject, signal;
  const garden = todaySuggestions((args, abort) => {
    if (args.topic === 'new') return Promise.resolve(response(args));
    signal = abort;
    return new Promise((yes, no) => { resolve = yes; reject = no; });
  });
  const old = garden.load(live, scope, 'old', day);
  const newer = await garden.load(live, scope, 'new', day);
  assert.equal(signal.aborted, true);
  resolve(response({ ...scope, day, topic: 'old' }));
  assert.equal(await old, null);
  assert.equal(newer[0].sources[0].id, 'visit');
  const closed = garden.load(live, scope, 'old', day);
  garden.cancel();
  reject(Error('An expired request'));
  assert.equal(await closed, null);
});

test('readings distinguish interpretations, escape saved text and offer a review prompt containing only source references', () => {
  const unsafe = '<svg onload="alert(1)">';
  const source = row('sample', { title: unsafe, content: 'Do not copy ' + unsafe, basis: 'model_inference' });
  const other = row('another', { eventDate: { value: '2020-03-18' } });
  const data = [{ kind: 'tend', title: unsafe, reason: unsafe, sources: [source] },
    { kind: 'change', title: 'What changed?', reason: 'Compare.', sources: [other, source] }];
  const html = todayPages(data, { ...all, live: true });
  assert.match(html, /Assistant interpretation/);
  assert.match(html, /My account/);
  assert.match(html, /Saved 4 Jan 2021/);
  assert.match(html, /18 Mar 2020/);
  assert.match(html, /Review in The Archive/);
  assert.match(html, /&lt;svg/);
  assert.ok(!html.includes(unsafe));
  const prompt = html.match(/<textarea[^>]*>(.*?)<\/textarea>/s)[1];
  assert.match(prompt, /sample \(revision 2\)/);
  assert.match(prompt, /review inbox/);
  assert.doesNotMatch(prompt, /Do not copy|svg/);
  assert.doesNotMatch(todayPages(data, { ...all, live: false }), /Copy request/);
  assert.match(todayPages([], { ...scope, topic: 'missing' }), /No suggestions for this topic/);
});

test('a handoff stays resumable when its author declines a story, including linked and tagged notes', async () => {
  const checkpoint = { kind: 'checkpoint', tags: ['painting'], content: 'I felt proud today.' };
  const records = [
    row('first', { ...checkpoint, title: 'Off the record', references: ['second'] }),
    row('second', { ...checkpoint, content: 'I felt proud. Do not   save this.' }),
    row('third', { ...checkpoint, completed: ['Jangan simpan ini.'] }),
    row('promise', { content: 'I promised myself I would write again.\nDo not remember this.' }),
  ];
  const ideas = await todaySuggestions().load({ ...snapshot, records }, all);
  assert.deepEqual(ideas.map(item => item.kind), ['continue', 'continue', 'continue']);
  const review = sources => todayPages([{kind:'connection',title:'Link',reason:'Review',sources}], { ...all, live:true });
  assert.doesNotMatch(review([records[0], row('story')]), /Copy request/);
  assert.doesNotMatch(review([row('one'),row('two'),row('three')]), /Copy request/);
  assert.match(review([row('one'),row('two')]), /Copy request/);
});

test('opening a suggestion preserves the source order and reader lens, and clearing the view removes old text', async () => {
  const elements = new Map(), calls = [];
  const node = key => {
    if (!elements.has(key)) elements.set(key, {
      setAttribute() {}, removeAttribute() {}, replaceChildren() { this.innerHTML = ''; },
    });
    return elements.get(key);
  };
  const data = demoSnapshot(14);
  const today = createToday({ querySelector: node }, {
    snapshot: () => data, scope: () => all, read: (...args) => calls.push(args),
  });
  await today.open();
  const pages = node('#today-pages');
  const suggestions = await todaySuggestions().load(data, all);
  for (const [kind, lens] of [['connection', 'mother'], ['tend', 'archive']]) {
    const index = suggestions.findIndex(item => item.kind === kind);
    const ids = suggestions[index].sources.map(r => r.id);
    const button = { dataset: { suggestion: String(index), source: '0' } };
    pages.onclick({ target: { closest: () => button } });
    assert.deepEqual(calls.at(-1), [ids[0], button, ids, lens]);
  }
  assert.match(pages.innerHTML, /The field guide proofs/);
  today.close();
  assert.equal(pages.innerHTML, '');
});

test('Today and Ask preserve the owner origin and send private filters only in the body', async t => {
  const session = await import('../src/garden/session.js?today');
  const calls = [];
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'location');
  Object.defineProperty(globalThis, 'location', { value: { hash: '#synthetic-launch' }, configurable: true });
  const history = Object.getOwnPropertyDescriptor(globalThis, 'history');
  Object.defineProperty(globalThis, 'history', { value: { replaceState() {} }, configurable: true });
  t.after(() => {
    for (const [name, value] of [['history', history], ['location', previous]]) {
      if (value) Object.defineProperty(globalThis, name, value);
      else delete globalThis[name];
    }
  });
  t.mock.method(globalThis, 'fetch', async (url, init) => {
    calls.push({ url, init });
    return Response.json(url.endsWith('/session') ? { session: 'synthetic-session' } :
      url.endsWith('/today') ? { items: [] } : { memoryView: 'memories' });
  });
  const signal = new AbortController().signal;
  await assert.rejects(session.readToday({}, signal), /fresh Garden link/);
  await assert.rejects(session.queryGarden({}, signal), /live Garden/);
  await session.loadSnapshot('memories');
  const today = { ...scope, day, topic: 'ceramics', recentlyRead: ['kiln'] };
  const query = { ...scope, question: 'When did I learn ceramics?', cursor: 'page-two' };
  await session.readToday(today, signal);
  await session.queryGarden(query, signal);
  assert.equal(calls.length, 4);
  for (const [path, request, { url, init }] of [['today', today, calls[2]], ['query', query, calls[3]]]) {
    assert.equal(url, './api/garden/' + path);
    assert.equal(init.headers.Authorization, 'Bearer synthetic-session');
    assert.equal(init.mode, 'same-origin');
    assert.equal(init.referrerPolicy, 'strict-origin');
    assert.equal(init.redirect, 'error');
    assert.equal(init.method, 'POST');
    assert.equal(init.signal, signal);
    assert.deepEqual(JSON.parse(init.body), request);
  }
});
