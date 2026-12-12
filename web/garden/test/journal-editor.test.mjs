import test from 'node:test';
import assert from 'node:assert/strict';
import {draftJournal} from '../src/garden/journal.js';
const editorModule = await import('../src/garden/journal-editor.js').catch(() => ({}));
const record = {id:'memory',kind:'memory',status:'active',revision:1,basis:'source',actor:'witness',
  title:'The opening',eventDate:{value:'2026-09-02'},createdAt:'2026-10-01T00:00:00Z',content:'We lit the lamps.'};
const snapshot = {workspaceId:'garden',generation:'one',records:[record],total:1};

function fixture() {
  const nodes=new Map();
  const listeners=new Set(), prompts=[];
  let answer=true, downloadFailure=false;
  globalThis.window={addEventListener(type,fn){assert.equal(type,'beforeunload');listeners.add(fn);},
    removeEventListener(type,fn){assert.equal(type,'beforeunload');listeners.delete(fn);},
    confirm(message){prompts.push(message);return answer;}};
  const node=()=>({children:[],dataset:{},value:'',disabled:false,hidden:false,
    append(...items){this.children.push(...items);},replaceChildren(...items){this.children=items;}});
  const panel={set innerHTML(value){nodes.clear();},querySelector(selector){if(!nodes.has(selector))nodes.set(selector,node());return nodes.get(selector);}};
  let download;
  globalThis.document={createElement(tag){const el=node();el.tagName=tag;
    if(tag==='a')el.click=()=>{if(downloadFailure)throw Error('Download failed');download=fetch(el.href).then(r=>r.text());};return el;}};
  const field=name=>panel.querySelector('[data-journal-'+name+']');
  const edit=(name,value)=>{field(name).value=value;field(name).oninput({target:field(name)});};
  const click=action=>panel.onclick({target:{closest:()=>({dataset:{journalAction:action},disabled:field(action).disabled})}});
  const reads=[];
  assert.equal(typeof editorModule.createJournal,'function','The weekly journal needs an editor');
  const editor=editorModule.createJournal(snapshot,(...args)=>reads.push(args));
  editor.mount(panel);
  return {editor,panel,field,edit,click,reads,prompts,listeners,answer:value=>{answer=value;},failDownload:()=>{downloadFailure=true;},download:()=>download,
    leave(){const event={preventDefault(){this.prevented=true;}};for(const listener of listeners)listener(event);return !!event.prevented;},
    load:body=>field('file').onchange({target:{files:[new Blob([body])],value:'selected'}})};
}

test('generated drafts warn before leaving and canceling replacement preserves all content',()=>{
  const f=fixture();assert.equal(f.leave(),false);
  f.edit('week','2026-09-01');f.click('generate');assert.equal(f.leave(),true);
  f.edit('title','My title');f.edit('body','My words');f.edit('week','2026-09-08');
  const sources=JSON.stringify(f.field('sources').children);
  f.answer(false);f.click('replace');
  assert.equal(f.prompts.length,1);assert.equal(f.field('body').value,'My words');
  assert.equal(f.field('title').value,'My title');assert.equal(f.field('week').value,'2026-09-08');
  assert.equal(JSON.stringify(f.field('sources').children),sources);assert.equal(f.leave(),true);
  f.answer(true);f.click('replace');assert.equal(f.field('title').value,'Week of 2026-09-08');
  assert.equal(f.leave(),true);
});

test('valid opened files establish a clean baseline and edits can be reverted',async()=>{
  const f=fixture(), saved={...draftJournal(snapshot,'2026-09-01'),edited:true,body:'Previously edited'};
  await f.load(JSON.stringify(saved));assert.equal(f.leave(),false);
  f.edit('title','Changed');assert.equal(f.leave(),true);
  f.edit('title',saved.title);assert.equal(f.leave(),false);
  f.edit('body','Changed body');assert.equal(f.leave(),true);
  f.edit('body',saved.body);assert.equal(f.leave(),false);
  f.edit('week','2026-09-08');assert.equal(f.leave(),false);
  f.editor.update({...snapshot,records:[{...record,revision:2}]});assert.equal(f.leave(),false);
});

test('file discard confirmation occurs only after validation and cancel preserves edits',async()=>{
  const f=fixture();f.edit('week','2026-09-01');f.click('generate');f.edit('body','Keep me');
  f.answer(false);await f.load('invalid');assert.equal(f.prompts.length,0);assert.equal(f.leave(),true);
  await f.load(JSON.stringify({...draftJournal(snapshot,'2026-09-08'),body:'Loaded'}));
  assert.equal(f.prompts.length,1);assert.equal(f.field('body').value,'Keep me');
  assert.equal(f.field('week').value,'2026-09-01');assert.equal(f.leave(),true);
  f.answer(true);await f.load(JSON.stringify({...draftJournal(snapshot,'2026-09-08'),body:'Loaded'}));
  assert.equal(f.field('body').value,'Loaded');assert.equal(f.leave(),false);
});

test('export does not prove persistence and reopening exported bytes clears protection',async()=>{
  const f=fixture();f.edit('week','2026-09-01');f.click('generate');f.edit('body','My saved text');
  f.click('save');const bytes=await f.download();assert.equal(f.leave(),true);
  assert.match(f.field('status').textContent,/reopen/i);
  await f.load(bytes);assert.equal(f.leave(),false);
  f.edit('body','More words after export');assert.equal(f.leave(),true);
  f.failDownload();f.click('save');assert.match(f.field('status').textContent,/Download failed/);
  assert.equal(f.leave(),true);assert.equal(f.field('body').value,'More words after export');
  f.edit('body','');f.click('save');assert.equal(f.leave(),true);
});

test('hidden drafts retain their unload listener and reopen without duplicate protection',()=>{
  const f=fixture();f.edit('week','2026-09-01');f.click('generate');f.edit('body','Hidden words');
  f.editor.unmount();assert.equal(f.leave(),true);
  f.editor.mount(f.panel);assert.equal(f.field('body').value,'Hidden words');
  assert.equal(f.listeners.size,1);assert.match(f.field('unsaved').textContent,/unsaved/i);
});

test('failed and stale file reads never clear protection or prompt for superseded content',async()=>{
  const f=fixture();f.edit('week','2026-09-01');f.click('generate');f.edit('body','Keep');
  await f.field('file').onchange({target:{files:[{size:20,text:async()=>{throw Error('Read failed');}}],value:'selected'}});
  assert.match(f.field('status').textContent,/Read failed/);assert.equal(f.leave(),true);
  let finish;const input={files:[{size:20,text:()=>new Promise(resolve=>{finish=resolve;})}],value:'old'};
  const pending=f.field('file').onchange({target:input});assert.equal(input.value,'');
  f.edit('week','2026-09-08');input.value='new selection';
  finish(JSON.stringify(draftJournal(snapshot,'2026-09-01')));await pending;
  assert.equal(f.prompts.length,0);assert.equal(f.field('body').value,'Keep');
  assert.equal(f.field('week').value,'2026-09-08');assert.equal(input.value,'new selection');
  assert.equal(f.leave(),true);
});

test('the owner generates, edits, saves and reopens a separate journal without changing memories',async()=>{
  const before=JSON.stringify(snapshot);
  const f=fixture();f.field('week').value='2026-09-01';f.click('generate');
  assert.match(f.field('body').value,/We lit the lamps/);
  f.edit('body','My own weekly reflection. [1]');
  f.edit('title','My September week');
  f.click('save');const file=await f.download();
  const saved=JSON.parse(file);
  assert.equal(saved.body,'My own weekly reflection. [1]');
  assert.equal(saved.title,'My September week');
  assert.equal(saved.edited,true);
  assert.deepEqual(saved.sources,[{id:'memory',revision:1,title:'The opening'}]);
  const g=fixture();
  await g.field('file').onchange({target:{files:[new Blob([file])]}});
  assert.equal(g.field('body').value,saved.body);
  const button=g.field('sources').children[0].children.find(n=>n.tagName==='button');
  button.onclick();assert.equal(g.reads[0][0],'memory');
  assert.equal(JSON.stringify(snapshot),before);
  g.editor.unmount();f.editor.unmount();
});
test('refreshes and close/reopen preserve edits and source revisions until explicit replacement',()=>{
  const f=fixture();f.field('week').value='2026-09-01';f.click('generate');
  f.edit('body','Keep these edits.');
  f.editor.update({...snapshot,records:[{...record,revision:2,content:'Revised account'}]});
  assert.equal(f.field('body').value,'Keep these edits.');
  assert.match(f.field('sources').children[0].children[0].textContent,/revised/i);
  f.click('generate');assert.equal(f.field('body').value,'Keep these edits.');
  f.editor.unmount();f.editor.mount(f.panel);
  assert.equal(f.field('body').value,'Keep these edits.');
  f.click('replace');assert.match(f.field('body').value,/Revised account/);
  f.editor.unmount();
});
test('an invalid file cannot replace edits and stale file reads cannot replace a newer draft',async()=>{
  const f=fixture();f.field('week').value='2026-09-01';f.click('generate');
  f.edit('body','Keep these edits.');
  await f.field('file').onchange({target:{files:[new Blob(['{"format":"wrong"}'])]}});
  assert.equal(f.field('body').value,'Keep these edits.');
  let finish;
  const pending=f.field('file').onchange({target:{files:[{size:100,text:()=>new Promise(resolve=>{finish=resolve;})}]}});
  f.click('replace');
  const current=f.field('body').value;
  finish(JSON.stringify({...draftJournal(snapshot,'2026-09-01'),body:'Stale file'}));
  await pending;assert.equal(f.field('body').value,current);
  f.editor.unmount();
});
test('editing while a file is being read prevents that older selection from replacing new text',async()=>{
 const f=fixture();f.field('week').value='2026-09-01';f.click('generate');
 let finish;
 const pending=f.field('file').onchange({target:{files:[{size:100,text:()=>new Promise(resolve=>{finish=resolve;})}]}});
 f.edit('body','Newer owner words.');
 finish(JSON.stringify(draftJournal(snapshot,'2026-09-01')));
 await pending;
 assert.equal(f.field('body').value,'Newer owner words.');
 f.editor.unmount();
});
test('a changed Garden generation never resolves the old draft against restored record IDs',()=>{
 const f=fixture();f.field('week').value='2026-09-01';f.click('generate');
 f.edit('body','Keep the original journal.');
 f.editor.update({...snapshot,generation:'restored',records:[{...record,content:'Different restored account'}]});
 assert.equal(f.field('body').value,'Keep the original journal.');
 assert.match(f.field('sources').children[0].children[0].textContent,/unavailable/);
 assert.equal(f.field('sources').children[0].children.some(n=>n.tagName==='button'),false);
 assert.match(f.field('status').textContent,/identity changed/i);
 f.editor.unmount();
});

test('a source leaving a view hides quotations and titles while retaining private edits and their warning',async()=>{
 const f=fixture();f.edit('week','2026-09-01');f.click('generate');
 f.edit('title','Private title');f.edit('body','Private edits');
 const oldSource=f.field('sources').children[0].children[1];
 const oldFile=f.field('file'), oldBody=f.field('body');
 f.panel.open=true;
 f.editor.unmount();
 assert.equal(f.panel.onclick,null);assert.equal(oldFile.onchange,null);assert.equal(oldBody.oninput,null);
 const other=editorModule.createJournal({...snapshot,records:[]},()=>assert.fail('No source in this area'));
 other.mount(f.panel);
 assert.equal(f.panel.open,false);
 assert.equal(f.field('body').value,'');assert.equal(f.leave(),true);
 other.unmount();
 f.editor.update({...snapshot,records:[]});
 f.editor.mount(f.panel);
 assert.equal(f.panel.open,true);
 oldSource.onclick();assert.deepEqual(f.reads,[]);
 assert.equal(f.field('title').value,'');assert.equal(f.field('body').value,'');
 assert.equal(f.field('body').disabled,true);
 assert.doesNotMatch(JSON.stringify(f.field('sources').children),/The opening/);
 assert.match(f.field('attribution').textContent,/hidden/);
 f.answer(false);f.click('save');assert.equal(f.download(),undefined);
 f.answer(true);f.click('save');assert.equal(JSON.parse(await f.download()).body,'Private edits');
 assert.equal(f.listeners.size,1);
 f.editor.update(snapshot);
 assert.equal(f.field('title').value,'Private title');assert.equal(f.field('body').value,'Private edits');
 assert.equal(f.field('body').disabled,false);
 f.editor.update({...snapshot,records:[{...record,sourceReview:{state:'needs_review'}}]});
 assert.equal(f.field('body').value,'');
 f.editor.unmount();
});

test('opening a private journal with omitted sources never prints its saved name or body',async()=>{
 const f=fixture();
 const saved={...draftJournal(snapshot,'2026-09-01'),title:'Hidden name',body:'Hidden body'};
 f.editor.update({...snapshot,records:[]});
 await f.load(JSON.stringify(saved));
 for (const name of ['body','title','status','sources']) assert.doesNotMatch(JSON.stringify(f.field(name)),/Hidden|The opening/);
 f.editor.update(snapshot);
 assert.equal(f.field('body').value,saved.body);assert.equal(f.leave(),false);
 f.editor.unmount();
});
