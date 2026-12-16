import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import * as ask from '../src/garden/ask.js';

test('Ask distinguishes suggested sources from leads on each live page', () => {
  const evidence = {ids:['a']};
  assert.match(ask.evidenceLabel({id:'a'}, evidence), /^Suggested source/);
  assert.match(ask.evidenceLabel({id:'b'}, evidence), /^Possible lead/);
  assert.match(ask.evidenceLabel({id:'a',leadOnly:'missing_time'},evidence), /timing/);
  assert.match(ask.evidenceLabel({id:'b',leadOnly:'question_only'}, evidence), /unanswered question/i);
  assert.match(ask.evidenceLabel({id:'b',leadOnly:'multiple_accounts'}, evidence), /Compare the originals/);
  assert.match(ask.evidenceLabel({id:'b',leadOnly:'uncertain_account'}, evidence), /questions or corrects/);
  assert.match(ask.evidenceLabel({id:'b',leadOnly:'inferred_account'}, evidence), /interpretation/);
  assert.match(ask.evidenceLabel({id:'b',leadOnly:'unverified_speaker'}, evidence), /whose words/);
  assert.match(ask.evidenceLabel({id:'b',leadOnly:'translated_terms'}, evidence), /translation/i);
  assert.match(ask.evidenceLabel({id:'b',leadOnly:'working_context'}, evidence), /project/i);
  assert.match(ask.evidenceLabel({id:'b',leadOnly:'completed_terms'}, evidence), /completed step/i);
  const read = {id:'a',recallReason:{corroboration:{kind:'extractive_passage',source:'completed'}}};
  assert.match(ask.evidenceLabel(read, evidence), /^Suggested source.*completed step/i);
  assert.match(ask.evidenceLabel(read, {ids:[]}), /^Possible lead/);
  const written = {id:'a',recallReason:{lexical:{nameMatch:'transcription'}}};
  assert.match(ask.evidenceLabel(written, evidence), /^Suggested source.*name.*script/i);
  assert.match(ask.evidenceLabel(written, {ids:[]}), /^Possible lead/);
  assert.match(ask.evidenceLabel({...written,leadOnly:'multiple_accounts'}, evidence), /Compare the originals/);
  assert.match(ask.evidenceLabel({id:'a'}, {ids:[]}), /^Possible lead/);
  assert.equal(ask.evidenceLabel({id:'a'}, undefined), '');
  assert.match(ask.evidenceLabel({id:'b',leadOnly:'toString'}, evidence), /Check the original/);
});

test('the live Garden exposes an accessible question form', () => {
  const html = fs.readFileSync(new URL('../index.html', import.meta.url), 'utf8');
  assert.ok(html.includes('data-view="ask"'));
  assert.ok(html.includes('id="ask-form"'));
  assert.ok(html.includes('for="ask-question"'));
  assert.match(html,/id="memory-view"[^>]*form="garden-scope"/);
  assert.match(html,/value="memories">Memories only/);
  assert.match(html,/value="all">Include working memory/);
  assert.match(html,/value="working">Working memory only/);
});

test('Ask includes working notes and active handoffs only on request, including recent results', async () => {
  const rows = [
    {id:'1',kind:'memory',status:'active',createdAt:'2024-01-01'},
    {id:'2',kind:'memory',status:'active',memorySpace:'working',createdAt:'2024-01-03'},
    {id:'3',kind:'checkpoint',status:'active',createdAt:'2024-01-02'},
    {id:'4',kind:'task',status:'blocked',keepsake:true,createdAt:'2024-01-05'},
  ];
  assert.deepEqual(ask.recentMemories(rows,'all','','memories').map(r=>r.id),['1']);
  assert.deepEqual(ask.recentMemories(rows,'all','','working').map(r=>r.id),['2','3']);
  const request = ask.buildQuery({question:'lantern',kind:'',period:'all'},'all','working');
  assert.equal(request.memoryView, 'working');
  assert.equal(request.kind, undefined);
  const response = {...page('note'),access:{mode:'owner',area:'all',memoryView:'working'},records:[rows[2]]};
  const pages = ask.questionPages(async()=>response);
  assert.equal((await pages.run(request,garden)).records[0].id, '3');
  await assert.rejects(pages.run({...request,memoryView:'memories'},garden));
  await assert.rejects(ask.questionPages(async()=>({...response,records:[rows[0]]})).run(request,garden));
});

test('recent memories show only current, scoped titles, newest saved first', () => {
  const row = {id:'a', kind:'memory',status:'active',basis:'source',area:'work',areaSafe:true,keepsakeSafe:true,
    createdAt:'2025-12-09T00:00:00Z', updatedAt:'2026-12-09T00:00:00Z'};
  const rows = [row,{...row,id:'b',basis:'owner_statement',createdAt:'2026-01-01T00:00:00Z'},
    ...[{kind:'checkpoint'},{area:'personal'},{areaSafe:false},{keepsake:true},{keepsakeSafe:false},
      {status:'retracted'},{sourceReview:{state:'needs_review'}}].map(change=>({...row,...change,id:'hidden'}))];
  assert.deepEqual(ask.recentMemories(rows,'work').map(r=>r.id),['b','a']);
  assert.deepEqual(ask.recentMemories(rows,'work','owner_statement').map(r=>r.id),['b']);
  assert.equal(rows[0].id,'a');
});

test('turns inclusive dates into exclusive calendar ends and keeps filters separate', () => {
  assert.equal(typeof ask.buildQuery,'function');
  const base = {question:'  tea  ',period:'compare',from:'2024-02-01',through:'2024-02-29',
    laterFrom:'2024-03-01',laterThrough:'2024-12-31',basis:'owner_statement',kind:'memory',person:' Nora '};
  const q = ask.buildQuery(base,'work');
  assert.deepEqual(q.compare, {
    earlier:{since:'2024-02-01',before:'2024-03-01'},
    later:{since:'2024-03-01',before:'2025-01-01'}
  });
  assert.equal(q.area,'work');
  assert.equal(q.person,'Nora');
  assert.equal(q.question,'tea');
  assert.equal(q.basis,'owner_statement');
  assert.throws(()=>ask.buildQuery({...base,laterFrom:'2024-02-29'},'all'),/overlap/);
  assert.throws(()=>ask.buildQuery({...base,from:''},'all'),/dates/);
  assert.throws(()=>ask.buildQuery({...base,question:'   '},'all'),/question/);
  const single = ask.buildQuery({...base,period:'range',kind:'decision'},'all');
  assert.equal(single.eventBefore,'2024-03-01');
  for(const key of ['person','basis','compare']) assert.equal(key in single,false);
  assert.equal('eventBefore' in ask.buildQuery({...base,period:'all'},'all'),false);
});

const garden = {workspaceId:'test',generation:'one'};
function page(id) {
  return {workspace:{id:'test',generation:'one'},access:{mode:'owner',area:'all'},
    records:[{id,kind:'memory',status:'active',excerpt:'Sample'}],
    pagination:{matchingRecords:1,remainingAfterPage:0,offset:0,returnedRecords:1,hasMore:false,nextCursor:'not-another-page'}};
}
test('a slow page cannot replace a new question or a cleared area', async () => {
  assert.equal(typeof ask.questionPages,'function');
  let resolve;
  const pages=ask.questionPages((args)=>args.question==='slow'?new Promise(r=>resolve=r):Promise.resolve(page('new')));
  const slow=pages.run({question:'slow'},garden);
  const current=await pages.run({question:'now'},garden);
  resolve(page('old'));
  assert.equal(await slow,null);
  assert.equal(current.records[0].id,'new');
  const pending=pages.run({question:'slow'},garden);
  pages.cancel();
  resolve(page('old'));
  assert.equal(await pending,null);
});

test('the owner response must match the selected area, kind and perspective', async () => {
  const pages = ask.questionPages(async () => page('one'));
  const query = {question: 'tea', area: 'all', kind: 'memory', limit: 8};
  assert.equal((await pages.run(query, garden)).records.length, 1);
  for (const change of [{area:'work'}, {kind:'decision'}, {basis:'owner_statement'}])
    await assert.rejects(pages.run({...query, ...change},garden));
  for (const access of [null, {mode:'shared',area:'all'}]) {
    const unsafe = ask.questionPages(async () => ({...page('one'),access}));
    await assert.rejects(unsafe.run(query,garden));
  }
});

test('wrong workspace, stale page offsets and hidden records fail closed',async()=>{
  assert.equal(typeof ask.questionPages,'function');
  for (const bad of [{workspace:{id:'other',generation:'one'}},{workspace:{id:'test',generation:'two'}},
    {records:[{id:'hidden',status:'retracted'}]},{records:[{id:'hidden',keepsake:true}]},
    {pagination:{...page('a').pagination,offset:6}}]) {
    const pages=ask.questionPages(async()=>({...page('a'),...bad}));
    await assert.rejects(pages.run({question:'tea'},garden));
  }
});
