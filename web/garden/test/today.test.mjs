import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { controls } from '../src/eden/controls.js';
import { demoSnapshot } from '../src/garden/demo.js';
import { createToday, todayPages } from '../src/garden/today.js';
import { localDay, todaySuggestions } from '../src/garden/today-data.js';

const day = '2026-07-14';
const scope = { area: 'all', memoryView: 'memories', includeKeepsakes: false };
const all = { ...scope, memoryView: 'all' }; // Stale clients cannot widen the Garden.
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
  const later = row('orchard', { tags: ['map'], eventDate: { value: '2023-03-08' } });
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

test('unsettled actions stay out of Today', async () => {
  const records = [row('shipment', {kind:'action',status:'unknown',basis:undefined})];
  const result = await todaySuggestions().load({ ...snapshot, records }, all);
  const page = todayPages(result, all);
  assert.deepEqual(result, []);
  assert.doesNotMatch(page, /unknown|Continue|working memory/i);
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

test('technical handoffs and completed tasks cannot appear on Today', async () => {
  const records = [
    row('build', { kind: 'checkpoint', content: 'The CI build passed.', nextStep: 'Update the release notes.' }),
    row('proofs', { kind: 'task', status: 'done' }),
  ];
  const result = await todaySuggestions().load({ ...snapshot, records }, all);
  assert.deepEqual(result, []);
  assert.doesNotMatch(todayPages(result, scope), /Update the release notes|Continue|working memory/i);
});

test('offline suggestions exclude even a personal moment inside a checkpoint', async () => {
  const records = [row('day', { kind: 'checkpoint', content:'I felt proud today.' })];
  assert.deepEqual(await todaySuggestions().load({ ...snapshot, records }, all), []);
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
  assert.match(html, /Review sources/);
  assert.match(html, /&lt;svg/);
  assert.ok(!html.includes(unsafe));
  const prompt = html.match(/<textarea[^>]*>(.*?)<\/textarea>/s)[1];
  assert.match(prompt, /sample \(revision 2\)/);
  assert.match(prompt, /review inbox/);
  assert.doesNotMatch(prompt, /Do not copy|svg/);
  assert.doesNotMatch(todayPages(data, { ...all, live: false }), /Copy request/);
  assert.match(todayPages([], { ...scope, topic: 'missing' }), /No suggestions for this topic/);
});

test('linked and tagged handoffs cannot supply stories or review prompts', async () => {
  const checkpoint = { kind: 'checkpoint', tags: ['painting'], content: 'I felt proud today.' };
  const records = [
    row('first', { ...checkpoint, title: 'Off the record', references: ['second'] }),
    row('second', { ...checkpoint, content: 'I felt proud. Do not   save this.' }),
    row('third', { ...checkpoint, completed: ['Jangan simpan ini.'] }),
    row('promise', { content: 'I promised myself I would write again.\nDo not remember this.' }),
  ];
  const ideas = await todaySuggestions().load({ ...snapshot, records }, all);
  assert.deepEqual(ideas, []);
  const review = sources => todayPages([{kind:'connection',title:'Link',reason:'Review',sources}], { ...all, live:true });
  assert.doesNotMatch(review([records[0], row('story')]), /Copy request/);
  assert.doesNotMatch(review([row('one'),row('two'),row('three')]), /Copy request/);
  assert.match(review([row('one'),row('two')]), /Copy request/);
});

function todayElements() {
  const elements = new Map();
  const node = key => {
    if (!elements.has(key)) elements.set(key, {
      setAttribute() {}, removeAttribute() {}, replaceChildren() { this.innerHTML = ''; },
      matches() { return this.focused; }, querySelector() { return this.review; },
    });
    return elements.get(key);
  };
  return node;
}

test('Today follows the local day while preserving an active topic and unfinished edits', async t => {
  t.mock.timers.enable({ apis: ['Date'], now: new Date(2026, 6, 13, 23, 59, 59).getTime() });
  const node = todayElements();
  const records = [row('visit', { tags: ['water'], eventDate: { value: '2025-07-14' } }),
    row('orchard', { eventDate: { value: '2024-07-14' } })];
  let loads = 0;
  const today = createToday({ querySelector: node }, {
    snapshot: () => { loads++; return { ...snapshot, records }; }, scope: () => scope,
  });
  const pages = node('#today-pages'), input = node('#today-topic'), date = node('#today-date');
  input.value = '#water';
  node('#today-explore').onclick();
  await Promise.resolve();
  assert.equal(date.dateTime, '2026-07-13');
  assert.doesNotMatch(pages.innerHTML, /On this day/);
  await today.rollover();
  assert.equal(loads, 1);
  input.value = 'not yet submitted';
  t.mock.timers.tick(2000);
  pages.focused = true;
  await today.rollover();
  pages.focused = false;
  pages.review = true;
  await today.rollover();
  assert.equal(loads, 1);
  pages.review = false;
  await today.rollover();
  assert.equal(loads, 2);
  assert.equal(date.dateTime, '2026-07-14');
  assert.equal(input.value, 'not yet submitted');
  assert.match(node('#today-status').textContent, /#water/);
  assert.match(pages.innerHTML, /On this day[\s\S]*The visit/);
  assert.doesNotMatch(pages.innerHTML, /The orchard/);
  today.close();
  t.mock.timers.tick(86400000);
  await today.rollover();
  assert.equal(loads, 2);
  assert.equal(pages.innerHTML, '');
});

test('opening a suggestion preserves the source order and reader lens, and clearing the view removes old text', async () => {
  const node = todayElements(), calls = [];
  const data = demoSnapshot(14);
  const today = createToday({ querySelector: node }, {
    snapshot: () => data, scope: () => all, read: (...args) => calls.push(args),
  });
  await today.open();
  const pages = node('#today-pages');
  const suggestions = await todaySuggestions().load(data, all);
  for (const [kind, lens] of [['connection', 'mother'], ['theme', 'owner']]) {
    const index = suggestions.findIndex(item => item.kind === kind);
    const ids = suggestions[index].sources.map(r => r.id);
    const button = { dataset: { suggestion: String(index), source: '0' } };
    pages.onclick({ target: { closest: () => button } });
    assert.deepEqual(calls.at(-1), [ids[0], button, ids, lens]);
  }
  assert.match(pages.innerHTML, /The last ferry/);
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

test('annual stories stay out of Rediscover and give Reflection a different source', async () => {
  const annual = row('canoe', { eventDate: { value: '2025-07-14' } });
  const ids = async records => (await todaySuggestions().load({ ...snapshot, records }, scope, '', day))
    .map(item => [item.kind, item.sources[0].id]);
  assert.deepEqual(await ids([annual]), [['anniversary', 'canoe'], ['reflection', 'canoe']]);
  assert.deepEqual(await ids([annual, row('visit')]),
    [['anniversary', 'canoe'], ['rediscover', 'visit'], ['reflection', 'canoe']]);
});

test('On this day shows past years only, and a live date must match', async () => {
  const dated = (id, value, extra) => row(id, { eventDate: { value }, ...extra });
  const records = [dated('ferry','2021-07-14'), dated('canoe','2025-07-14'), dated('next','2027-07-14'),
    dated('guess','2020-07-14',{basis:'model_inference'}), dated('other','2020-07-15'), dated('leap','2024-02-29')];
  const load = async on => (await todaySuggestions().load({ ...snapshot, records }, scope, '', on));
  const returning = async on => (await load(on)).filter(i => i.kind === 'anniversary').map(i => [i.title, i.sources[0].id]);
  assert.deepEqual(await returning(day), [['One year ago','canoe'], ['5 years ago','ferry']]);
  assert.ok(!['canoe','ferry'].includes((await load(day)).find(i => i.kind === 'rediscover').sources[0].id));
  assert.deepEqual(await returning('2027-02-28'), [['3 years ago','leap']]);
  assert.deepEqual(await returning('2028-02-28'), []);
  assert.match(todayPages(await load(day), all), /On this day[\s\S]*One year ago[\s\S]*Rediscover/);
  const item = id => ({ kind:'anniversary', title:'One year ago', reason:'Dated today.', sources:[{ id, revision:2 }] });
  const live = id => todaySuggestions(async args => response(args, { items:[item(id)] }))
    .load({ ...snapshot, liveRevision:'current', records }, scope, '', day);
  assert.equal((await live('canoe'))[0].kind, 'anniversary');
  for (const id of ['other','next','guess','ferry']) await assert.rejects(live(id), /no longer match/);
});
