import test from 'node:test';
import assert from 'node:assert/strict';
const module=await import('../src/garden/curation.js').catch(()=>({}));
const reading={recordId:'memory',revision:2,keepsake:false,eventDate:null,curation:{editable:true,workspaceId:'workspace',generation:'generation',revision:3}};
const storage=()=>{let value=null;return{getItem:()=>value,setItem:(_,s)=>{value=s;},removeItem:()=>{value=null;}};};
test('a non-Error rejection preserves the exact curation operation for recovery', async () => {
  const saved = storage();
  const editor = create({storage: saved, uuid: () => 'same-operation', send: async () => Promise.reject(null)});
  await assert.rejects(editor.save(reading, {keepsake: true}), /uncertain/i);
  assert.equal(editor.pending.operationId, 'same-operation');
  assert.deepEqual(JSON.parse(saved.getItem()), editor.pending);
});
function create(options){assert.equal(typeof module.createCuration,'function','owner curation must exist');return module.createCuration(options);}
test('saving persists its operation before sending and retains exact retries after reload',async()=>{
 const saved=storage();const requests=[];let fail=true;
 const send=async request=>{assert.deepEqual(JSON.parse(saved.getItem()),request);requests.push(structuredClone(request));if(fail)throw Error('disconnected');return {saved:true,operationId:request.operationId,recordId:request.recordId,workspaceId:request.workspaceId,generation:request.generation};};
 let editor=create({storage:saved,send,uuid:()=> 'same-operation'});
 const privacy={visibility:'shared',sensitivity:'non_sensitive'};
 await assert.rejects(()=>editor.save(reading,{keepsake:true,privacy}),/uncertain/i);
 assert.deepEqual(editor.pending.privacy,privacy);
 assert.equal(editor.pending.keepsake,true);assert.equal(editor.pending.eventDate,null);
 await assert.rejects(()=>editor.save(reading,{eventDate:'2026-09-02'}),/Check/i);
 editor=create({storage:saved,send,uuid:()=> 'different-operation'});fail=false;await editor.check();
 assert.deepEqual(requests[0],requests[1]);assert.equal(editor.pending,null);assert.equal(saved.getItem(),null);
});
test('failed persistence and read-only records cannot send a mutation',async()=>{
 let calls=0;const editor=create({storage:{getItem:()=>null,setItem:()=>{throw Error('blocked');}},send:async()=>{calls++;},uuid:()=> 'id'});
 await assert.rejects(()=>editor.save(reading,{keepsake:true}),/storage/i);
 await assert.rejects(()=>editor.save({...reading,curation:undefined},{keepsake:true}),/live/i);
 assert.equal(calls,0);
});
test('stale state is refused definitively, while malformed receipts stay uncertain',async()=>{
 const saved=storage();let editor=create({storage:saved,uuid:()=> 'id',send:async()=>{throw Object.assign(Error('changed'),{status:409,code:'CONFLICT'});}});
 await assert.rejects(()=>editor.save(reading,{eventDate:'2026-09-02'}),/changed/);assert.equal(editor.pending,null);
 editor=create({storage:saved,uuid:()=> 'id2',send:async()=>({saved:true,operationId:'wrong'})});
 await assert.rejects(()=>editor.save(reading,{eventDate:null}),/uncertain/i);assert.equal(editor.pending.operationId,'id2');
});
