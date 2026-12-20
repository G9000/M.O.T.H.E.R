import test from 'node:test';
import assert from 'node:assert/strict';
import { eligible, inArea, readingInArea, searchPages, snapshotPage, tagSuggestions } from '../src/garden/browse.js';
import { archiveChange, archiveControls, archiveNotice } from '../src/garden/archival.js';
import { createCuration } from '../src/garden/curation.js';
import { connections, memoryLabel } from '../src/garden/reading-nav.js';

const record = {id:'main', status:'active', kind:'memory', title:'Blue ticket', revision:2, content:'A train', area:'personal'};
const previous = {...record, id:'old', tags:['copy'], pinned:true, lifecycle:{
  state:'archived', reason:'Kept <original>', archivedAt:'2026-10-20', consolidatedInto:{id:'main', revision:2},
}};
const scope = {area:'personal', includeKeepsakes:true, clue:'', offset:0, limit:5};
const snapshot = {workspaceId:'workspace', generation:'generation'};

test('ordinary browsing, tag hints, walk and snapshot history exclude archived memories even when pinned', () => {
  assert.equal(eligible(previous),false);
  assert.equal(eligible(record),true);
  assert.deepEqual(inArea([previous,record],scope),[record]);
  assert.deepEqual(tagSuggestions([previous,record],'#co'),[]);
  for (const history of [true,false])
    assert.deepEqual(snapshotPage([previous,record],{...scope,history}).records,[record]);
});

test('the three collections validate returned rows and still check area and keepsake filters', async () => {
  const page = row => searchPages(async () => ({...snapshot, offset:0, total:1, shown:1, records:[row], nextOffset:null}));
  const load = (row, collection, extra) => page(row).run({...scope,collection,...extra},snapshot);
  await assert.rejects(load(previous,'living'), /changed/);
  await assert.rejects(load(record,'archived'), /changed/);
  await assert.rejects(load(record,'consolidated'), /changed/);
  await assert.rejects(load(previous,'archived',{area:'work'}), /changed/);
  await assert.rejects(load({...previous,keepsake:true},'archived',{includeKeepsakes:false}), /changed/);
  for (const name of ['archived','consolidated']) assert.deepEqual((await load(previous,name)).records,[previous]);
  const restored = {...previous,lifecycle:{...previous.lifecycle,state:'active'}};
  for (const name of ['living','consolidated']) assert.deepEqual((await load(restored,name)).records,[restored]);
});

test('an explicit primary is navigable and escaped only inside the selected scope', () => {
  const info = {...previous,recordId:'old',primaryMemory:record,references:[record],referencedBy:[],witnessAccounts:[]};
  const visible = readingInArea(info,scope,new Set(['main']));
  assert.match(archiveNotice(visible, String),/Kept &lt;original&gt;/);
  assert.match(archiveNotice(visible, String),/data-read="main"/);
  assert.match(connections(visible),/Consolidated into/);
  assert.equal(connections(visible).match(/data-read/g).length,1);
  assert.match(memoryLabel(previous),/Archived · Consolidated/);
  const filtered = readingInArea({...info, primaryMemory:{...record,area:'work'}},scope,new Set(['main']));
  assert.doesNotMatch(archiveNotice(filtered, String),/data-read=/);
  assert.match(archiveNotice(filtered, String),/outside this view/);
});

test('confirmation requires a reason, never infers links by title and offers only valid primary choices', () => {
  const current = {...record,recordId:'copy',id:'copy'};
  const html = archiveControls(current,[previous,record,current],'');
  assert.match(html,/Confirm archive/);
  assert.match(html,/No primary memory/);
  assert.match(html,/data-archive-reason required/);
  assert.match(html,/value="main" data-revision="2"/);
  assert.doesNotMatch(html,/value="old"|value="copy"| selected/);
  const restore = archiveControls(previous,[record],'');
  assert.match(restore,/Confirm restore/);
  assert.doesNotMatch(restore,/data-archive-reason|data-primary/);
  assert.equal(archiveControls({...record,status:'retracted'},[],''),'');
  const primary = {value:'',dataset:{revision:'2'}};
  const reason = {value:'  ',setCustomValidity(text) { this.error = text; },reportValidity() { return !this.error; }};
  const root = {querySelector:selector => selector === '[data-primary]' ? {selectedOptions:[primary]} : reason};
  assert.equal(archiveChange(root),null);
  reason.value = ' First draft ';
  assert.deepEqual(archiveChange(root),{action:'archive',reason:'First draft'});
  primary.value='main';
  assert.deepEqual(archiveChange(root),{action:'archive',reason:'First draft',consolidatedInto:{id:'main',expectedRevision:2}});
});

test('uncertain archive outcomes wait for the identical operation and a matching lifecycle receipt', async () => {
  let stored = null;
  const storage = {getItem:()=>stored,setItem:(_,raw)=>{stored=raw;},removeItem:()=>{stored=null;}};
  const reading = {...record,recordId:'copy',curation:{...snapshot,editable:true,revision:7}};
  const attempts = [];
  const send = async request => {
    attempts.push(request);
    return {...snapshot,saved:true,recordId:request.recordId,operationId:request.operationId,
      lifecycle:{action:attempts.length === 1 ? 'restore':'archive',items:[{id:request.recordId,revision:2,state:'archived',curationRevision:8}]}};
  };
  const editor = createCuration({storage,send,uuid:()=> 'same-id'});
  await assert.rejects(editor.save(reading,{action:'archive',reason:'Retain draft'}),/uncertain/);
  assert.deepEqual(JSON.parse(stored),{...snapshot,operationId:'same-id',recordId:'copy',expectedRecordRevision:2,
    expectedCurationRevision:7,action:'archive',reason:'Retain draft'});
  await createCuration({storage,send}).check();
  assert.deepEqual(attempts[0],attempts[1]);
  assert.equal(stored,null);
});
