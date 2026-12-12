import test from 'node:test';
import assert from 'node:assert/strict';
const journal = await import('../src/garden/journal.js').catch(() => ({}));
const record = (id, change={}) => ({id,kind:'memory',status:'active',revision:1,title:id,actor:'recorder',basis:'source',createdAt:'2026-11-02T10:00:00Z',content:'Preserved words for '+id,eventDate:{value:'2026-09-02'},...change});
const snapshot={workspaceId:'garden',generation:'one',total:9,records:[
 record('late'),record('edge',{eventDate:{value:'2026-09-07'}}),
 record('outside',{eventDate:{value:'2026-09-08'}}),
 record('undated',{eventDate:null,createdAt:'2026-09-01T18:00:00Z'}),
 record('reflection',{basis:'model_inference'}),
 record('retired',{status:'retracted'}),record('review',{sourceReview:{state:'needs_review'}}),
 record('letter',{kind:'artifact',content:JSON.stringify({format:'mother.selected-conversation.v1',eventDate:'2026-09-03',originals:[{speaker:'user',author:'River',text:'I remember the warm lights.'}]}),eventDate:null}),
 record('task',{kind:'task'}),
]};
test('weekly drafts use seven inclusive calendar days across month, leap-day and year boundaries',()=>{
 assert.equal(typeof journal.weekPeriod,'function','Weekly journals need a calendar week');
 assert.deepEqual(journal.weekPeriod('2026-09-01'),{from:'2026-09-01',through:'2026-09-07'});
 assert.equal(journal.weekPeriod('2024-02-26').through,'2024-03-03');
 assert.equal(journal.weekPeriod('2026-12-29').through,'2027-01-04');
 for(const value of ['2026-02-30','bad','9999-12-31'])assert.throws(()=>journal.weekPeriod(value));
});
test('drafts preserve wording and attribution while separating event dates, undated saves and assistant reflections',()=>{
 assert.equal(typeof journal.draftJournal,'function','Weekly journals need grounded drafts');
 const before=JSON.stringify(snapshot);
 const draft=journal.draftJournal(snapshot,'2026-09-01','Asia/Kuala_Lumpur');
 assert.deepEqual(draft.sources.map(s=>s.id),['late','letter','edge','undated','reflection']);
 assert.match(draft.body,/River/);assert.match(draft.body,/I remember the warm lights./);
 assert.match(draft.body,/Saved assistant reflections/);assert.match(draft.body,/Undated accounts saved this week/);
 assert.match(draft.body,/event date unknown/i);assert.match(draft.body,/recorder/);
 assert.match(draft.body,/[1]/);assert.match(draft.body,/2026-09-07/);
 assert.ok(!draft.body.includes('Preserved words for outside'));
 assert.equal(JSON.stringify(snapshot),before,'Drafting must leave source records intact');
 assert.deepEqual(journal.draftJournal(snapshot,'2026-09-01','Asia/Kuala_Lumpur'),draft);
});
test('empty, sparse, excerpted and partial weeks state their evidence limits',()=>{
 assert.equal(typeof journal.draftJournal,'function');
 const empty=journal.draftJournal({...snapshot,records:[],total:0},'2026-09-01');
 assert.match(empty.body,/insufficient saved material/i);assert.equal(empty.sources.length,0);
 const sparse=journal.draftJournal({...snapshot,records:[record('long',{content:'x'.repeat(3000),truncated:true})]},'2026-09-01');
 assert.match(sparse.body,/limited saved material/i);assert.match(sparse.body,/excerpt/i);assert.match(sparse.body,/current Garden view/i);assert.match(sparse.body,/2026-09-01/);
 assert.ok(sparse.body.length<10000);
});
test('portable journal files retain edits and reject malformed or unrelated artifacts',()=>{
 assert.equal(typeof journal.parseJournal,'function','Edited journals must reopen as separate artifacts');
 const draft={...journal.draftJournal(snapshot,'2026-09-01','UTC'),body:'My edited reflection. [1]'};
 assert.deepEqual(journal.parseJournal(JSON.stringify(draft),'garden','one'),draft);
 for(const change of [{workspace:'other'},{generation:'two'},{format:'mother-chapter-v1'},{title:' '},{through:'2026-09-08'},{body:3},{body:'x'.repeat(70000)},{timeZone:'invalid'},{sources:[{id:'https://bad.test',revision:1,title:'bad'}]},{sources:[...draft.sources,draft.sources[0]]}])assert.throws(()=>journal.parseJournal(JSON.stringify({...draft,...change}),'garden','one'));
 assert.throws(()=>journal.parseJournal(' '.repeat(300000),'garden','one'));
});
test('journal source links report missing, revised and retired sources without rewriting saved text',()=>{
 assert.equal(typeof journal.journalSources,'function');
 const draft=journal.draftJournal(snapshot,'2026-09-01');
 const current=snapshot.records.filter(r=>r.id!=='letter').map(r=>r.id==='late'?{...r,revision:2}:r.id==='edge'?{...r,status:'retracted'}:r);
 const sources=journal.journalSources(draft,current);
 assert.equal(sources.find(s=>s.id==='late').state,'revised');
 assert.equal(sources.find(s=>s.id==='letter').state,'unavailable');
 assert.equal(sources.find(s=>s.id==='edge').state,'unavailable');
 assert.match(draft.body,/Preserved words for late/);
});

test('a weekly reflection connects cited contributions rather than presenting an unframed excerpt list',()=>{
 const draft=journal.draftJournal(snapshot,'2026-09-01');
 assert.match(draft.body,/Looking back/);
 assert.match(draft.body,/On 2026-09-02.*\[1\]/);
 assert.match(draft.body,/Later in the preserved sequence, on 2026-09-03.*\[2\]/);
 assert.match(draft.body,/Taken together/);
});
test('undated saves use the stated local calendar around midnight and week boundaries',()=>{
 const records=[
  record('before',{eventDate:null,createdAt:'2026-08-31T15:59:59Z'}),
  record('start',{eventDate:null,createdAt:'2026-08-31T16:00:00Z'}),
  record('end',{eventDate:null,createdAt:'2026-09-07T15:59:59Z'}),
  record('after',{eventDate:null,createdAt:'2026-09-07T16:00:00Z'}),
 ];
 const draft=journal.draftJournal({...snapshot,records,total:4},'2026-09-01','Asia/Kuala_Lumpur');
 assert.deepEqual(draft.sources.map(s=>s.id),['start','end']);
 assert.match(draft.body,/Recording dates use Asia\/Kuala_Lumpur/);
});
test('incomplete structured conversations are omitted with explicit limits rather than serialized as narrative',()=>{
 const partial=record('partial',{eventDate:null,createdAt:'2026-09-03T00:00:00Z',truncated:true,
  content:'{"format":"mother.selected-conversation.v1","originals":[{"author":"River","text":"unfinished'});
 const draft=journal.draftJournal({...snapshot,records:[partial],total:1},'2026-09-01');
 assert.match(draft.body,/insufficient saved material/i);
 assert.match(draft.body,/incomplete structured material/);
 assert.ok(!draft.body.includes('"format"'));
 assert.equal(draft.sources.length,0);
});
test('a truncated conversation counts as incomplete in its event week only',()=>{
 const partial=record('partial',{eventDate:null,capturedEventDate:'2026-09-04',createdAt:'2026-10-02T00:00:00Z',truncated:true,
  content:'{"format":"mother.selected-conversation.v1","originals":['});
 const view={...snapshot,records:[partial],total:1};
 assert.match(journal.draftJournal(view,'2026-09-01').body,/incomplete structured material/);
 assert.doesNotMatch(journal.draftJournal(view,'2026-10-01').body,/incomplete structured material/);
});
test('preserved conversation passages retain both named author and user or assistant role',()=>{
 const recordWithRoles=record('roles',{content:JSON.stringify({format:'mother.selected-conversation.v1',originals:[
  {speaker:'user',author:'River',text:'The lamps were bright.'},
  {speaker:'assistant',author:'Mother',text:'That sounds like a turning point.'},
 ]})});
 const draft=journal.draftJournal({...snapshot,records:[recordWithRoles]},'2026-09-01');
 assert.match(draft.body,/user · River/);assert.match(draft.body,/assistant · Mother/);
 assert.equal(draft.edited,false);
});
