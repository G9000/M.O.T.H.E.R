import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
const module = await import('../public/memory-controls.js').catch(() => ({}));

test('conversation edits preserve other conversations and independently choose recall and saving', () => {
  assert.equal(typeof module.preferencesForConversation, 'function');
  const original = {personalSaving:'automatic',workSaving:'ask',workspaces:['Garden'],conversations:{old:{useContext:'personal',saveMemories:'off'}}};
  for (const useContext of ['none','personal','work','both']) for (const saveMemories of ['off','ask','automatic']) {
    const result = module.preferencesForConversation(original,'new',{useContext,saveMemories,workspace:null,project:null,destination:null});
    assert.deepEqual(result.conversations.old,original.conversations.old);
    assert.equal(result.conversations.new.useContext,useContext);
    assert.equal(result.conversations.new.saveMemories,saveMemories);
    assert.equal(result.conversations.new.destination,null);
    assert.equal(result.activeConversation,'new');
  }
  assert.deepEqual(Object.keys(original.conversations),['old']);
});

test('unknown save result survives reload and repeats only the identical request on explicit check', async () => {
  assert.equal(typeof module.createPolicyWriter,'function');
  let stored=null; const calls=[]; let fail=true;
  const storage={getItem:()=>stored,setItem:(_,v)=>{stored=v;},removeItem:()=>{stored=null;}};
  const send=async payload=>{calls.push(structuredClone(payload));if(fail)throw Error('connection lost');return {saved:true,operationId:payload.request.operationId,revision:8};};
  const overview={revision:7,workspace:{id:'workspace',generation:'generation'}};
  let writer=module.createPolicyWriter({storage,send,uuid:()=> 'operation'});
  await assert.rejects(()=>writer.save(overview,{action:'preferences',clientId:'app',preferences:{}}),/uncertain/i);
  await assert.rejects(()=>writer.save(overview,{action:'preferences',clientId:'another'}),/Check save/);
  writer=module.createPolicyWriter({storage,send,uuid:()=> 'unused'});fail=false;
  await writer.check();
  assert.deepEqual(calls[1],calls[0]);assert.equal(writer.pending,null);assert.equal(stored,null);
});

test('an unexpected rejection leaves the policy save available for reconciliation', async () => {
  let stored = null;
  const writer = module.createPolicyWriter({
    storage: {getItem: () => stored, setItem: (_, value) => {stored = value;}, removeItem: () => {stored = null;}},
    send: async () => Promise.reject(null), uuid: () => 'operation'
  });
  await assert.rejects(writer.save({workspace: {id:'w', generation:'g'}, revision:0}, {action:'preferences'}), /uncertain/i);
  assert.equal(writer.pending.operationId, 'operation');
  assert.deepEqual(JSON.parse(stored), writer.pending);
});

test('policy storage failure prevents sending and conflict never silently retries',async()=>{
  let calls=0;
  const writer=module.createPolicyWriter({storage:{getItem:()=>null,setItem:()=>{throw Error('blocked');}},send:async()=>{calls++;},uuid:()=> 'id'});
  await assert.rejects(()=>writer.save({workspace:{id:'w',generation:'g'},revision:0},{action:'preferences'}),/storage/i);
  assert.equal(calls,0);
  let stored=null;
  const conflict=module.createPolicyWriter({storage:{getItem:()=>stored,setItem:(_,v)=>{stored=v;},removeItem:()=>{stored=null;}},send:async()=>{calls++;throw Object.assign(Error('Refresh and review the changed policy.'),{code:'REVISION_CONFLICT'});},uuid:()=> 'id'});
  await assert.rejects(()=>conflict.save({workspace:{id:'w',generation:'g'},revision:0},{action:'preferences'}),/Refresh/);
  assert.equal(calls,1);assert.equal(conflict.pending,null);
});

test('status dates use selected timezone and limited coverage stays explicit',()=>{
  assert.equal(typeof module.memoryStatusText,'function');
  const status={state:'no_matching_updates',filters:{updatedSince:'2026-12-01T20:00:00Z'},coverage:{details:'partial'}};
  const text=module.memoryStatusText(status,'Asia/Kuala_Lumpur','en-GB');
  assert.match(text,/02\/12\/2026/);assert.match(text,/04:00/);assert.match(text,/partial|More pages/i);
  assert.doesNotMatch(text,/stale/i);
});

function ownerPanel(initial) {
  const nodes=new Map();
  const node=(id='')=>({id,value:'',checked:false,disabled:false,children:[],listeners:{},
    addEventListener(name,fn){this.listeners[name]=fn;},replaceChildren(...items){this.children=items;},
    async emit(name){this.listeners[name]?.({preventDefault(){}});await new Promise(resolve=>setImmediate(resolve));}});
  const html=readFileSync(new URL('../public/trust.html',import.meta.url),'utf8');
  for(const [,id] of html.matchAll(/id="(memory-[^"]+)"/g)) nodes.set(id,node(id));
  globalThis.document={createElement:()=>node()};
  const panel={querySelector:s=>nodes.get(s.slice(1)),querySelectorAll:()=>[...nodes.values()].filter(n=>!['memory-controls','memory-status','memory-setup-note','memory-conversation-list','memory-setup','memory-conversation-form','memory-classify','memory-heading'].includes(n.id))};
  let overview=structuredClone(initial), stored=null;
  const calls=[];
  const request=async payload=>{
    if(payload.action==='memoryOverview')return structuredClone(overview);
    calls.push(structuredClone(payload.request));
    const p=payload.request;
    if(p.action==='preferences')overview.clients[p.clientId]=p.preferences;
    overview.revision++;
    return {saved:true,operationId:p.operationId,revision:overview.revision};
  };
  const controller=module.mountMemoryControls(panel,{request,storage:{getItem:()=>stored,setItem:(_,v)=>{stored=v;},removeItem:()=>{stored=null;}}});
  return {controller,calls,field:id=>nodes.get('memory-'+id)};
}

test('owner setup displays retained choices and work requires a separate opt-in',async()=>{
  const initial={revision:1,workspace:{id:'w',generation:'g'},connections:['app'],clients:{app:{personalSaving:'automatic',workSaving:'off',workspaces:['Garden'],conversations:{old:{useContext:'both',saveMemories:'ask'}}}}};
  const f=ownerPanel(initial);await f.controller.load();
  f.field('app').value='app';await f.field('app').emit('change');
  assert.equal(f.field('personal').value,'automatic');assert.equal(f.field('work-opt-in').checked,false);
  assert.equal(f.field('work-saving').disabled,true);
  f.field('work-saving').value='automatic';await f.field('setup').emit('submit');
  assert.equal(f.calls[0].preferences.workSaving,'off');
  assert.deepEqual(f.calls[0].preferences.conversations,initial.clients.app.conversations);
  f.field('work-opt-in').checked=true;await f.field('work-opt-in').emit('change');
  f.field('workspaces').value='';await f.field('setup').emit('submit');
  assert.equal(f.calls.length,1);assert.match(f.field('status').textContent,/workspace/);
  f.field('workspaces').value='Garden';await f.field('setup').emit('submit');
  assert.equal(f.calls[1].preferences.workSaving,'ask');
});

test('owner can select use-none and save-ask with a personal destination',async()=>{
  const f=ownerPanel({revision:0,workspace:{id:'w',generation:'g'},connections:['app'],clients:{app:{personalSaving:'ask',workSaving:'off',workspaces:[],conversations:{}}}});
  await f.controller.load();f.field('app').value='app';await f.field('app').emit('change');
  f.field('conversation').value='selected-chat';await f.field('conversation').emit('change');
  f.field('use').value='none';f.field('save').value='ask';f.field('destination').value='personal';
  await f.field('conversation-form').emit('submit');
  assert.deepEqual(f.calls[0].preferences.conversations['selected-chat'],{useContext:'none',saveMemories:'ask',workspace:null,project:null,destination:{area:'personal'}});
  assert.equal(f.calls[0].preferences.activeConversation,'selected-chat');
  await f.field('off').emit('click');
  assert.equal(f.calls[1].preferences.personalSaving,'off');
  assert.equal(f.calls[1].preferences.conversations['selected-chat'].useContext,'none');
});
