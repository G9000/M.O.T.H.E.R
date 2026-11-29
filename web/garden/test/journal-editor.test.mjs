import test from 'node:test';
import assert from 'node:assert/strict';
import {draftJournal} from '../src/garden/journal.js';
const editorModule = await import('../src/garden/journal-editor.js').catch(() => ({}));
const record = {id:'memory',kind:'memory',status:'active',revision:1,basis:'source',actor:'witness',
  title:'The opening',eventDate:{value:'2026-09-02'},createdAt:'2026-10-01T00:00:00Z',content:'We lit the lamps.'};
const snapshot = {workspaceId:'garden',generation:'one',records:[record],total:1};

function fixture() {
  const nodes=new Map();
  const node=()=>({children:[],dataset:{},value:'',disabled:false,hidden:false,
    append(...items){this.children.push(...items);},replaceChildren(...items){this.children=items;}});
  const panel={querySelector(selector){if(!nodes.has(selector))nodes.set(selector,node());return nodes.get(selector);}};
  let download;
  globalThis.document={createElement(tag){const el=node();el.tagName=tag;
    if(tag==='a')el.click=()=>{download=fetch(el.href).then(r=>r.text());};return el;}};
  const field=name=>panel.querySelector('[data-journal-'+name+']');
  const edit=(name,value)=>{field(name).value=value;field(name).oninput({target:field(name)});};
  const click=action=>panel.onclick({target:{closest:()=>({dataset:{journalAction:action},disabled:field(action).disabled})}});
  const reads=[];
  assert.equal(typeof editorModule.createJournal,'function','The weekly journal needs an editor');
  const editor=editorModule.createJournal(snapshot,(...args)=>reads.push(args));
  editor.mount(panel);
  return {editor,panel,field,edit,click,reads,download:()=>download};
}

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
