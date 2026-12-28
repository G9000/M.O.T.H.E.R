import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { inArea } from '../src/garden/browse.js';
import { pathIndex, journey } from '../src/eden/paths.js';
import { snapshotQuestion, questionPassage } from '../src/garden/questions.js';
import { demoSnapshot } from '../src/garden/demo.js';

const entry = (id, extra = {}) => ({
  id, title: 'Summer ' + id, kind: 'memory', area:'personal', status:'active', basis:'owner_statement',
  content:'We took the last ferry.', createdAt:'2026-06-13T00:00:00Z', references:[], ...extra,
});

test('the Garden leads, Ask is a dialog and the graph controls are gone', () => {
  const html = readFileSync(new URL('../index.html',import.meta.url),'utf8');
  assert.match(html, /<nav[^>]*class="views">\s*<button data-view="walk"/);
  assert.match(html, /id="ask"[^>]*role="dialog"/);
  assert.doesNotMatch(html, /map-field|map-selection|map-nodes|class="atlas"/);
});


test('the sample includes work stories without operational records', () => {
  const {records} = demoSnapshot(420);
  assert.ok(records.every(r => r.kind === 'memory' && r.memorySpace !== 'working'));
  const stories = inArea(records,{area:'work',includeKeepsakes:false});
  assert.ok(stories.some(r => r.title === 'The first field notebook'));
});

test('paths explain outgoing, reciprocal and reflected accounts before common attributes', () => {
  const a=entry('a',{references:['b','c','gone','a','b'],tags:['harbour']});
  const index=pathIndex([a,entry('b',{tags:['harbour']}),entry('c',{references:['a']}),
    entry('d',{references:['a'],basis:'model_inference'}),entry('e',{tags:['harbour']}),
    entry('f',{content:a.content}),entry('gone',{status:'retracted'})]);
  assert.deepEqual(index.from('a').map(item=>[item.record.id,item.reason]),[
    ['b','Referenced here'], ['c','Linked both ways'], ['d','Reflection on this memory'], ['e','Shared tag · #harbour'],
  ]);
  assert.equal(index.from('d')[0].reason,'Source of this reflection');
  assert.equal(index.from('b')[0].reason,'Mentions this memory');
  assert.equal(index.from('f').length,0);
  assert.equal(index.count('a'),4);
  assert.equal(index.count('missing'),0);
});

test('explicit metadata is a cue, never a saved reference or a guess from prose', () => {
  const a=entry('a',{content:'Person: Mira\nPlace: Pier',eventDate:{value:'2020-02-29'}});
  const rows=[a,entry('b',{content:'Person: Mira'}),entry('c',{content:'I saw Mira.'}),
    entry('d',{content:'Place: PIer'}),entry('e',{content:'Person: Mira',truncated:true}),
    entry('f',{eventDate:{value:'2020-02-29'}}),entry('g',{basis:'model_inference',content:'Person: Mira'})];
  const paths=pathIndex(rows).from('a');
  assert.deepEqual(paths.map(p=>p.record.id),['b','d','f']);
  assert.ok(paths.every(p=>!p.direct));
  assert.match(paths[0].reason,/Mira/);
  assert.match(paths[1].reason,/Pier/);
  assert.match(paths[2].reason,/event date/i);
});

test('paths respect the current selection, include later pages and discard stale history', () => {
  const rows=Array.from({length:110},(_,i)=>entry(String(i)));
  rows[109].references=['0'];
  rows.push(entry('retired',{references:['0'],status:'cancelled'}),
    entry('review',{references:['0'],sourceReview:{state:'needs_review'}}),
    entry('other',{references:['0'],area:'work'}),entry('hidden',{references:['0'],keepsake:true}));
  const index=pathIndex(inArea(rows,{area:'personal',includeKeepsakes:false}));
  assert.deepEqual(index.from('0').map(p=>p.record.id),['109']);
  const trail=journey();
  trail.follow('0','109');
  trail.follow('109','1');
  assert.equal(trail.previous,'109');
  assert.equal(trail.back(),'109');
  assert.equal(trail.previous,'0');
  trail.follow('109','0');
  assert.equal(trail.previous,undefined);
  trail.follow('0','1');
  trail.prune(new Set(['1']));
  assert.equal(trail.previous,undefined);
});

const opts={question:'When did we take the ferry?',kind:'memory',area:'personal',limit:2,order:'relevance'};
test('offline Ask shows the matching word after a title hit, ignoring partial words and case expansion', () => {
  const content = 'Ticketless passengers. ' + 'İ🌱 '.repeat(210) + 'One ticket in my pocket.';
  const rows = [entry('a',{title:'Ferry',content})];
  const args = {...opts,question:'ferry tickets',previewMaxChars:80};
  const [hit] = snapshotQuestion(rows,args).records;
  assert.match(hit.excerpt, /One ticket in my pocket\.$/u);
  assert.ok(hit.excerpt.startsWith('…') && hit.excerpt.length <= 80 && hit.excerpt.isWellFormed());
  assert.ok(content.endsWith(hit.excerpt.slice(1)));
  assert.equal(snapshotQuestion(rows,{...args,previewMaxChars:0}).records[0].excerpt, '');
});
test('offline Ask applies memory view before paging or counting matching dates', () => {
  const rows=[entry('ordinary'),entry('work',{kind:'task',status:'todo'}),entry('note',{memorySpace:'working'})];
  const working = {...opts,kind:undefined,memoryView:'working',limit:1};
  assert.equal(snapshotQuestion(rows,working).pagination.matchingRecords,1);
  assert.equal(snapshotQuestion(rows,{...opts,memoryView:'memories'}).pagination.matchingRecords,1);
  assert.equal(snapshotQuestion(rows,{...working,memoryView:'all'}).pagination.matchingRecords,1);
});
test('offline questions stay inside the permitted selection, support more and exclude keepsakes', () => {
  const rows=[entry('a'),entry('b'),entry('c'),entry('retired',{status:'retracted'}),
    entry('hidden',{keepsake:true}),entry('other',{area:'work'}),entry('derived',{references:['hidden']})];
  const a=snapshotQuestion(rows,opts);
  assert.equal(a.pagination.matchingRecords,3);
  assert.equal(a.pagination.hasMore,true);
  const b=snapshotQuestion(rows,opts,2);
  assert.deepEqual([...a.records,...b.records].map(r=>r.id),['a','b','c']);
  assert.equal(b.pagination.hasMore,false);
  assert.equal(snapshotQuestion(rows,{...opts,question:'Which stars did you see?'}).records.length,0);
  assert.equal(snapshotQuestion(rows,{...opts,question:'What did we do?'}).records.length,0);
});

test('offline comparisons use event dates, actor perspective and explicit person filters', () => {
  const dated=(id,value,extra={})=>entry(id,{eventDate:{value},content:'Person: Mira\nI took a ferry.',...extra});
  const rows=[dated('b','2025-02-01'),dated('a','2024-02-29'),dated('h','2025-03-01',{basis:'model_inference'}),
    entry('c',{content:'Person: Mira\nFerry'}),dated('t','2025-02-25',{content:'A ferry'})];
  const result=snapshotQuestion(rows,{...opts,person:'Mira',basis:'owner_statement',order:'earliest',
    compare:{earlier:{since:'2024-02-01',before:'2024-03-01'},later:{since:'2025-02-01',before:'2025-04-01'}}});
  assert.deepEqual(result.records.map(r=>[r.id,r.period]),[['a','earlier'],['b','later']]);
  assert.deepEqual(result.comparison,{earlier:1,later:1});
  assert.equal(result.dateCoverage.undated,1);
});

test('selected conversations keep speaker labels without leaking clipped JSON into passages', () => {
  const excerpt = JSON.stringify({format:'mother.selected-conversation.v1', originals:[
    {speaker:'user',author:'Mira',text:'The first ferry.'},
    {speaker:'assistant',text:'Who came with you?'},
  ]});
  const match = {startByte:84, text:'"author":"Mira","text":"The first ferry."'};
  assert.equal(questionPassage({excerpt,match}), 'User · Mira · The first ferry.\nAssistant · Who came with you?');
  assert.equal(questionPassage({excerpt:excerpt.slice(0,83),match,truncated:true}), '');
  assert.equal(questionPassage({excerpt:'Our morning',match:{startByte:12,text:'on the pier',truncated:true}}), '…on the pier…');
  assert.equal(questionPassage({excerpt:'The ferry',truncated:true}), 'The ferry…');
  const hit = snapshotQuestion([entry('a',{content:excerpt})],opts).records[0];
  assert.match(hit.excerpt,/User · Mira/);
  assert.doesNotMatch(hit.excerpt,/originals|format/);
});
