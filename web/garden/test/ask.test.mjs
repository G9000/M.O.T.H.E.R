import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import * as ask from '../src/garden/ask.js';
import { separateQuestions, shorterQueries } from '../src/garden/questions.js';
import { attachmentBlob, attachmentListing, fetchReading, fetchSnapshot, loadSnapshot, queryGarden, readToday, searchGarden } from '../src/garden/session.js';

function browser(t, globals) {
  for (const [key,value] of Object.entries(globals)) {
    const before = Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(() => before ? Object.defineProperty(globalThis,key,before) : delete globalThis[key]);
  }
}

test('a new launch fragment in the same tab starts a fresh page exactly once', async t => {
  const window = new EventTarget();
  let reloads = 0;
  const location = {hash:'',reload() {reloads++;}};
  browser(t,{window,location,sessionStorage:{getItem:()=>null}});
  await loadSnapshot();
  await loadSnapshot();
  window.dispatchEvent(new Event('hashchange'));
  assert.equal(reloads,0);
  location.hash = '#new-ticket';
  window.dispatchEvent(new Event('hashchange'));
  assert.equal(reloads,1);
});

test('a rejected launch cannot fall back to an earlier session, including after reload', async t => {
  const storage = new Map([['garden-session','earlier']]);
  const location = {hash:'',pathname:'/garden',search:'?mode=read'};
  const calls = [];
  browser(t,{
    location,
    sessionStorage:{getItem:key => storage.get(key), removeItem:key => storage.delete(key)},
    history:{replaceState(_, __, url) {
      assert.equal(url,'/garden?mode=read');
      location.hash = '';
    }},
    fetch:async (url, init) => {
      calls.push([url,init.headers.Authorization,location.hash]);
      return url === './api/session' ? new Response('',{status:401}) : Response.json({memoryView:'memories'});
    }
  });
  assert.equal((await loadSnapshot()).memoryView,'memories');
  location.hash = '#spent';
  assert.equal(await loadSnapshot(),null);
  assert.equal(await fetchSnapshot(),null);
  assert.equal(await loadSnapshot(),null);
  assert.equal(storage.has('garden-session'),false);
  for (const read of [queryGarden, searchGarden, readToday])
    await assert.rejects(read({}), {code:'SESSION_EXPIRED'});
  assert.deepEqual(calls,[
    ['./api/garden?memoryView=memories','Bearer earlier',''],
    ['./api/session','Bearer spent','']
  ]);
});

test('a background refresh that loses access also invalidates in-flight answers', async t => {
  let finish, refresh = false;
  const pending = new Promise(resolve => finish = resolve);
  browser(t, {
    location:{hash:''},sessionStorage:{getItem:()=> 'fixture',removeItem() {}},
    fetch:async path => {
      if (path === './api/garden/query') return {ok:true, status:200, json:() => pending};
      return refresh ? new Response('',{status:401}) : Response.json({memoryView:'memories'});
    }
  });
  await loadSnapshot();
  const answer = queryGarden({});
  await new Promise(resolve => setImmediate(resolve));
  refresh = true;
  assert.equal(await fetchSnapshot(),null);
  finish(page('stale'));
  await assert.rejects(answer, {code:'SESSION_EXPIRED'});
});

test('a denied live reading clears the session and discards pending media', async t => {
  const storage = new Map([['garden-session','fixture']]);
  let finish;
  const image = new Promise(resolve => finish = resolve);
  const requests = [];
  browser(t,{
    location:{hash:''},
    sessionStorage:{getItem:key => storage.get(key),removeItem:key => storage.delete(key)},
    fetch:async (url,init) => {
      requests.push(url);
      assert.equal(init.mode,'same-origin');
      assert.equal(init.redirect,'error');
      if (url.includes('/records/')) return new Response('', {status:401});
      if (url.includes('/media/')) return {ok:true,status:200,blob:() => image};
      return Response.json({memoryView:'memories'});
    },
  });
  assert.ok(await loadSnapshot());
  const blob = attachmentBlob('a'.repeat(64));
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(await fetchReading('one',null,true),{expired:true});
  finish(new Blob(['stale']));
  assert.equal(await blob,null);
  assert.equal(storage.size,0);
  assert.deepEqual(await fetchReading('two',null,true),{expired:true});
  assert.equal(await fetchReading('offline',null,false),null);
  assert.deepEqual(await attachmentListing(),{});
  assert.equal(requests.length,3);
});

test('Ask distinguishes suggested sources from leads on each live page', () => {
  const evidence = {ids:['a']};
  assert.match(ask.evidenceLabel({id:'a'}, evidence), /^Suggested source.*may not answer/);
  assert.doesNotMatch(ask.evidenceLabel({id:'a',recallReason:{corroboration:{kind:'colour',source:'content'}}}, evidence), /may not answer/);
  assert.match(ask.evidenceLabel({id:'b'}, evidence), /^Possible lead/);
  assert.match(ask.evidenceLabel({id:'a',leadOnly:'missing_time'},evidence), /timing/);
  for (const [caution, hint] of [['different_direction', /different leg/], ['missing_amount', /amount/], ['missing_time', /timing/]]) {
    const row = {id:'a',recallReason:{caution}};
    assert.match(ask.evidenceLabel(row,evidence), /^Check the original/);
    assert.match(ask.evidenceLabel(row,evidence), hint);
    assert.match(ask.evidenceLabel(row,{ids:[]}), /^Possible lead/);
    assert.equal(ask.evidenceLabel(row,undefined),'');
  }
  assert.match(ask.evidenceLabel({id:'b',leadOnly:'question_only'}, evidence), /unanswered question/i);
  assert.match(ask.evidenceLabel({id:'b',leadOnly:'multiple_accounts'}, evidence), /Compare the originals/);
  assert.match(ask.evidenceLabel({id:'b',leadOnly:'uncertain_account'}, evidence), /questions or corrects/);
  assert.match(ask.evidenceLabel({id:'b',leadOnly:'inferred_account'}, evidence), /interpretation/);
  assert.match(ask.evidenceLabel({id:'b',leadOnly:'unverified_speaker'}, evidence), /whose words/);
  assert.match(ask.evidenceLabel({id:'b',leadOnly:'translated_terms'}, evidence), /translation/i);
  assert.match(ask.evidenceLabel({id:'b',leadOnly:'word_form'}, evidence), /another form/i);
  const read = {id:'a',recallReason:{corroboration:{kind:'extractive_passage',source:'content'}}};
  assert.match(ask.evidenceLabel(read, evidence), /^Suggested source.*original wording/i);
  assert.match(ask.evidenceLabel(read, {ids:[]}), /^Possible lead/);
  const written = {id:'a',recallReason:{lexical:{nameMatch:'transcription'}}};
  assert.match(ask.evidenceLabel(written, evidence), /^Suggested source.*name.*script/i);
  assert.match(ask.evidenceLabel(written, {ids:[]}), /^Possible lead/);
  assert.match(ask.evidenceLabel({...written,leadOnly:'multiple_accounts'}, evidence), /Compare the originals/);
  assert.match(ask.evidenceLabel({id:'a'}, {ids:[]}), /^Possible lead/);
  assert.equal(ask.evidenceLabel({id:'a'}, undefined), '');
  assert.match(ask.evidenceLabel({id:'b',leadOnly:'toString'}, evidence), /Check the original/);
});

test('Ask tells partial support from a source that answers both parts', () => {
  const row = proof => ({id:'a',recallReason:{corroboration:proof}});
  const sources = {ids:['a']};
  assert.match(ask.evidenceLabel(row({questionPart:1}),sources),/first part/i);
  assert.match(ask.evidenceLabel(row({questionPart:2}),sources),/second part/i);
  assert.match(ask.evidenceLabel(row({kind:'multiple_properties'}),sources),/both parts/i);
  assert.doesNotMatch(ask.evidenceLabel(row({questionPart:2}),{ids:[]}),/second part/i);
  assert.equal(ask.evidenceLabel(row({questionPart:1}),undefined),'');
});

test('the live Garden exposes an accessible question form', () => {
  const html = fs.readFileSync(new URL('../index.html', import.meta.url), 'utf8');
  assert.ok(html.includes('data-view="ask"'));
  assert.ok(html.includes('id="ask-form"'));
  assert.ok(html.includes('for="ask-question"'));
  assert.doesNotMatch(html,/memory-view|working memory|name="kind"|id="kind"|Handoffs/i);
});

test('Ask rejects working notes and handoffs in recent and live results', async () => {
  const rows = [
    {id:'1',kind:'memory',status:'active',createdAt:'2024-01-01'},
    {id:'2',kind:'memory',status:'active',memorySpace:'working',createdAt:'2024-01-03'},
    {id:'3',kind:'checkpoint',status:'active',createdAt:'2024-01-02'},
    {id:'4',kind:'task',status:'blocked',keepsake:true,createdAt:'2024-01-05'},
  ];

  assert.deepEqual(ask.recentMemories(rows,'all','').map(r=>r.id),['1']);
  const request = ask.buildQuery({question:'lantern',period:'all'},'all');
  assert.equal(request.memoryView, 'memories');
  assert.equal(request.kind, 'memory');
  for (const record of rows.slice(1)) {
    const response = {...page('note'),access:{mode:'owner',area:'all',memoryView:'memories'},records:[record]};
    await assert.rejects(ask.questionPages(async()=>response).run(request,garden));
  }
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
  assert.throws(()=>ask.buildQuery({...base,through:'2024-02-30'},'all'),/dates/);
  assert.throws(()=>ask.buildQuery({...base,question:'   '},'all'),/question/);
  const single = ask.buildQuery({...base,period:'range'},'all');
  assert.equal(single.eventBefore,'2024-03-01');
  assert.equal('compare' in single,false);
  assert.equal(single.person,'Nora');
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

const firstPage = () => ({...page('one'), search:{answerEvidence:{ids:['one']}},
  pagination:{...page('one').pagination, matchingRecords:2, remainingAfterPage:1, hasMore:true, nextCursor:'two'}});
const nextPage = () => ({...page('two'), search:{answerEvidence:{ids:['two']}},
  pagination:{...page('two').pagination, offset:1, matchingRecords:2}});

test('a live date filter requires a real event date in the selected half-open interval', async () => {
  const query = {question:'Rain',eventSince:'2024-02-01',eventBefore:'2024-03-01'};
  const dated = value => {
    const reply = page('one');
    reply.records[0].eventDate = {value};
    return ask.questionPages(async () => reply).run(query,garden);
  };
  for (const value of ['2024-02-01','2024-02-29']) assert.equal((await dated(value)).records.length,1);
  for (const value of [undefined,'2024-01-31','2024-02-30','2024-03-01'])
    await assert.rejects(dated(value),/results changed/i);
});

test('a comparison verifies both the date of each result and the column totals across pages', async () => {
  const query = {question:'Rain',compare:{
    earlier:{since:'2024-02-01',before:'2024-03-01'},
    later:{since:'2024-03-01',before:'2024-04-01'}
  }};
  const dated = (reply,period,value) => {
    reply.comparison = {earlier:1,later:1};
    Object.assign(reply.records[0],{period,eventDate:{value}});
    return reply;
  };
  const continuation = async reply => {
    const pages = ask.questionPages(async args => args.cursor ? reply : dated(firstPage(),'earlier','2024-02-29'));
    await pages.run(query,garden);
    return pages.run({...query,cursor:'two'},garden,1);
  };
  assert.equal((await continuation(dated(nextPage(),'later','2024-03-01'))).records[0].id,'two');
  for (const bad of [dated(nextPage(),'earlier','2024-02-12'),dated(nextPage(),'later','2024-02-29'),
    dated(nextPage(),'later','2024-04-01'),dated(nextPage(),'later',null)])
    await assert.rejects(continuation(bad),/results changed/i);
});

test('Ask refuses repeated records, changed totals, and evidence from another page', async () => {
  const query = {question:'Rain',area:'all',mode:'hybrid',limit:1};
  const badPages = [
    {...nextPage(), records:page('one').records, search:firstPage().search},
    {...nextPage(), pagination:{...nextPage().pagination, matchingRecords:3, remainingAfterPage:1, hasMore:true}},
    {...nextPage(), search:firstPage().search},
    {...nextPage(), search:{answerEvidence:{ids:['two','two']}}},
    {...nextPage(), records:[{...page('two').records[0], leadOnly:'meaning_only'}]},
    {...nextPage(), records:[{...page('two').records[0], status:'proposed'}]},
    {...nextPage(), records:[{...page('two').records[0], period:'earlier'}]},
  ];
  for (const bad of badPages) {
    const pages = ask.questionPages(async args => args.cursor ? bad : firstPage());
    await pages.run(query, garden);
    await assert.rejects(pages.run({...query,cursor:'two'}, garden, 1),/results changed/i);
  }
  const pages = ask.questionPages(async () => ({...page('one'), records:[...page('one').records,...page('one').records],
    pagination:{...page('one').pagination, matchingRecords:2, returnedRecords:2}}));
  await assert.rejects(pages.run({...query,limit:2}, garden),/results changed/i);
});

test('a failed continuation can be retried only on the same active question', async () => {
  const query = {question:'Rain',area:'all',mode:'hybrid',limit:1};
  let attempts = 0;
  const pages = ask.questionPages(async args => {
    if (!args.cursor) return firstPage();
    if (!attempts++) throw Error('Offline');
    return nextPage();
  });
  await pages.run(query,garden);
  const next = {...query,cursor:'two'};
  await assert.rejects(pages.run(next,garden,1),/Offline/);
  assert.equal((await pages.run(next,garden,1)).records[0].id,'two');
  await pages.run(query,garden);
  await assert.rejects(pages.run({...next,cursor:'other'},garden,1),/results changed/i);
  await pages.run(query,garden);
  await assert.rejects(pages.run({...next,question:'Snow'},garden,1),/results changed/i);
  await pages.run(query,garden);
  pages.cancel();
  await assert.rejects(pages.run(next,garden,1),/results changed/i);
  assert.equal(attempts,2);
});

test('follow-ups split two explicit questions without guessing an ambiguous pronoun or a list', () => {
  for (const [text, first, second] of [
    ['What colour is my bike and how much did I pay for it?', 'What colour is my bike?', 'How much did I pay for my bike?'],
    ['What is my cat called, and where did I put my key?', 'What is my cat called?', 'Where did I put my key?'],
    ['¿Quién prestó el libro y cuándo fue?', '¿Quién prestó el libro?', '¿Cuándo fue?'],
    ['犬の名前は何ですか？傘は何色ですか？', '犬の名前は何ですか？', '傘は何色ですか？'],
    ['Quel est son nom ? Where was the concert?', 'Quel est son nom ?', 'Where was the concert?'],
  ]) assert.deepEqual(separateQuestions(text), [first, second], text);
  for (const text of ['What did Lee and Sam see?', 'Tea and where we drank it', 'Who and what did I see?',
    'Where was Liv and when did she leave?', 'Why? What? When?', 'Why go and how much and what time?',
    'Where was the map? Who bought it?', 'Which one? Which one?', 'https://example.test/?q=who?'])
    assert.deepEqual(separateQuestions(text), [], text);
});

test('shorter searches use a few distinct words from the question and leave identifiers intact', () => {
  assert.deepEqual(shorterQueries('What colour is my bike and how much did I pay for it?'), ['colour', 'bike', 'pay']);
  assert.deepEqual(shorterQueries('Where did Inés leave the bike from INÉS?'), ['Inés','leave','bike']);
  assert.deepEqual(shorterQueries('The ferry ride across the river at sunset'), ['ferry','ride','across','river']);
  for (const text of ['bike','Where is ABC-123?', 'Find the note user@example.org', 'What is it?'])
    assert.deepEqual(shorterQueries(text), []);
});

const emptyPage = () => ({...page('empty'),records:[],search:{answerEvidence:{ids:[]}},
  pagination:{...page('empty').pagination,returnedRecords:0,matchingRecords:0}});

async function openAsk(t, question, responses) {
  class Node {
    children = [];
    classList = {toggle(){},remove(){}};
    append(...items) { this.children.push(...items); }
    replaceChildren(...items) { this.children = items; }
    focus() { this.focused = true; }
    setAttribute() {}
    removeAttribute() {}
    addEventListener() {}
    querySelector() { return this.children[0]; }
  }
  const selectors = new Map();
  const get = key => {
    if (!selectors.has(key)) selectors.set(key, new Node());
    return selectors.get(key);
  };
  const form = get('#ask-form');
  const values = {question, period:'all', order:'earliest', mode:'hybrid', basis:'', person:'Kira'};
  form.elements = Object.fromEntries(Object.entries(values).map(([key,value]) => [key,{value}]));
  form.elements.question.focus = () => {};
  form.reportValidity = () => true;
  const requests = [];
  const storage = new Map([['garden-session','fixture']]);
  browser(t,{
    document:{createElement:() => new Node()},
    FormData:class { constructor() { return Object.entries(form.elements).map(([key, input]) => [key, input.value]); } },
    location:{hash:''},sessionStorage:{getItem:key => storage.get(key),removeItem:key => storage.delete(key)},
    fetch:async (path, options) => {
      if (path.startsWith('./api/garden?')) return Response.json({memoryView:'memories'});
      if (path === './api/garden/search') return Response.json({...garden, memoryView:'memories',
        records:page('recent').records, total:1, offset:0, shown:1, nextOffset:null});
      assert.equal(path,'./api/garden/query');
      requests.push(JSON.parse(options.body));
      const result = responses.shift();
      if (typeof result === 'number') return new Response('', {status:result});
      result.access.memoryView = 'memories';
      return Response.json(result);
    },
  });
  await loadSnapshot();
  const root = Object.assign(new Node(),{querySelector:get,querySelectorAll:()=>[]});
  const view = ask.createAsk(root,{snapshot:()=>({...garden,liveRevision:1}),scope:()=>({area:'all',memoryView:'memories'}),canWalk:()=>false});
  view.open();
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(view.byId('recent').id,'recent');
  async function submit() {
    get('.ask-submit').onclick();
    await new Promise(resolve => setImmediate(resolve));
  }
  await submit();
  const info = get('#ask-info');
  const group = name => info.children.find(node => node.className === name)?.children;
  return {view,form,get,group,info,storage,requests,submit,status:get('#ask-status'),more:get('#ask-more'),results:get('#ask-results')};
}

test('Show more keeps earlier results during an outage and clears them on expiry', async t => {
  const {view,get,storage,requests,submit,status,more,results} = await openAsk(t,'Ferry',
    [firstPage(),503,nextPage(),firstPage(),401]);
  assert.match(status.textContent,/1 of 2.*1 suggested source/);
  await more.onclick();
  assert.equal(results.children.length,1);
  assert.equal(view.byId('one').id,'one');
  assert.equal(view.byId('recent').id,'recent');
  assert.equal(more.disabled,false);
  assert.equal(more.textContent,'Try loading more');
  await more.onclick();
  assert.deepEqual(requests[2],requests[1]);
  assert.equal(requests[2].cursor,'two');
  assert.match(status.textContent,/2 suggested sources/);
  assert.equal(results.children[1].children[0].focused,true);
  assert.equal(more.hidden,true);
  await submit();
  await more.onclick();
  assert.match(status.textContent,/expired/);
  assert.equal(results.children.length,0);
  assert.equal(view.byId('one'),undefined);
  assert.equal(view.byId('recent'),undefined);
  assert.equal(get('#ask-recent').children.length,0);
  assert.equal(storage.has('garden-session'),false);
  await assert.rejects(queryGarden({}),/Reopen/);
  assert.equal(get('#ask-info').children.length,0);
  assert.equal(requests.length,5);
  assert.equal(more.hidden,true);
});

test('switching question parts and words preserves the original query and filters', async t => {
  const question = 'Who took the ferry and where did the ferry stop?';
  const {view,form,group,requests,status} = await openAsk(t,question,
    [firstPage(),emptyPage(),firstPage(),firstPage(),firstPage()]);
  const options = () => group('ask-parts');
  assert.deepEqual(options().map(el => el.textContent), ['Ask separately', 'Who took the ferry?', 'Where did the ferry stop?']);
  assert.equal(requests.length,1);
  await options()[2].onclick();
  assert.deepEqual(requests[1],{...requests[0],question:'Where did the ferry stop?'});
  assert.equal(form.elements.question.value, requests[1].question);
  assert.match(status.textContent,/No matches/);
  assert.equal(options()[1].textContent,'Both questions');
  const words = group('ask-words');
  assert.deepEqual(words.map(el => el.textContent),['Try a word','ferry','stop']);
  assert.equal(requests.length,2);
  await words[1].onclick();
  assert.deepEqual(requests[2],{...requests[0],question:'ferry'});
  assert.equal(view.byId('one').id,'one');
  await options()[2].onclick();
  assert.deepEqual(requests[3],{...requests[0],question:'Who took the ferry?'});
  await options()[1].onclick();
  assert.deepEqual(requests[4],requests[0]);
  assert.equal(form.elements.question.value,question);
});

test('a single question can recover from no matches and discard word choices on access loss', async t => {
  const question = 'What colour is my bike?';
  const {form,group,info,requests,status,more} = await openAsk(t,question,[emptyPage(),firstPage(),firstPage(),401]);
  assert.equal(group('ask-parts'),undefined);
  assert.equal(requests.length,1);
  await group('ask-words').find(button => button.textContent === 'bike').onclick();
  assert.deepEqual(requests[1],{...requests[0],question:'bike'});
  assert.equal(group('ask-words'),undefined);
  await info.children.find(el => el.textContent === 'Back to original question').onclick();
  assert.deepEqual(requests[2],requests[0]);
  assert.equal(form.elements.question.value,question);
  await more.onclick();
  assert.match(status.textContent,/expired/);
  assert.equal(info.children.length,0);
});
