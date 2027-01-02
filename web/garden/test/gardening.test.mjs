import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { gardeningWriter, describeActivity, mountGardening } from '../public/gardening.js';

const workspace = {id:'garden', generation:'here'};
function setup(send) {
  const values = new Map();
  const storage = {getItem:key => values.get(key), setItem:(key,value) => values.set(key,value), removeItem:key => values.delete(key)};
  let count = 0;
  return () => gardeningWriter({storage, send, uuid:() => 'operation-' + ++count});
}

for (const action of ['gardeningPolicy', 'undoGardening','review']) {
  test(action + ' reconciles an unknown result once with the original operation and workspace', async () => {
    const calls = [];
    const open = setup(async payload => {
      calls.push(structuredClone(payload));
      if (calls.length === 1) throw Error('Lost response');
      return {saved:true, clientId:'harness', revision:4, generation:'here', operationId:'operation-1',
        proposalId:'proposal',status:'saved',gardening:{status:'undone', activityId:8}};
    });
    const change = action === 'gardeningPolicy' ? {clientId:'harness', expectedRevision:3} :
      action === 'review' ? {proposalId:'proposal',expectedRevision:1,action:'save'} : {activityId:7};
    const writer = open();
    await assert.rejects(writer.save(workspace, action, change), /unconfirmed/);
    const reloaded = open();
    await assert.rejects(reloaded.save(workspace, action, change), /previous gardening change/);
    await assert.rejects(reloaded.check({...workspace,generation:'other'}), /original Garden session/);
    await reloaded.check(workspace);
    assert.equal(calls.length, 2);
    assert.deepEqual(calls[1], calls[0]);
    assert.deepEqual(calls[0], {action, request:{...change, workspaceId:'garden', generation:'here', operationId:'operation-1'}});
    assert.equal(open().pending, null);
  });
}

test('a mismatched receipt stays unresolved, a definitive conflict permits a fresh request', async () => {
  let conflict = false;
  const writer = setup(async () => {
    if (conflict) throw Object.assign(Error('Versions changed'), {code:'CONFLICT'});
    return {operationId:'other', generation:'here', gardening:{status:'undone',activityId:2}};
  })();
  await assert.rejects(writer.save(workspace, 'undoGardening', {activityId:1}), /mismatched receipt/);
  assert.ok(writer.pending);
  conflict = true;
  await assert.rejects(writer.check(workspace), /Versions changed/);
  assert.equal(writer.pending, null);
});

test('gardening history describes only changed fields and preserves the direction of undo', () => {
  const before = {tags:['travel'], archived:false, revision:1, curationRevision:0};
  const after = {...before, tags:['travel','art'], revision:2};
  assert.deepEqual(describeActivity({before,after}), [['Record revision','1 → 2'],['Tags','travel → travel, art']]);
  assert.deepEqual(describeActivity({before:after, after:before})[1], ['Tags','travel, art → travel']);
  assert.deepEqual(describeActivity({status:'conflict'}), []);
  assert.deepEqual(describeActivity({before:{},after:{
    tagAliases:[{alias:'clay',tag:'ceramics'}], archiveReason:'Also in the logbook', primary:{id:'first',expectedRevision:3}
  }}), [
    ['Tag aliases','none → clay names ceramics'], ['Archive reason','none → Also in the logbook'],
    ['Consolidated into','none → first (revision 3)'],
  ]);
});

function ownerPanel(initial) {
  const controls = new Map();
  function element(tag) {
    return {
      tag, children:[], listeners:{}, textContent:'', hidden:false, disabled:false, checked:false, value:'',
      setAttribute(name, value) { this[name] = value; },
      append(...nodes) { for (const child of nodes) if (typeof child !== 'string') child.parent = this; this.children.push(...nodes); },
      replaceChildren(...nodes) { this.children = []; this.append(...nodes); },
      replaceWith(node) { this.parent.children[this.parent.children.indexOf(this)] = node; node.parent = this.parent; },
      get childElementCount() { return this.children.length; },
      querySelector(selector) { return controls.get(selector.slice(1)); },
      querySelectorAll(name) {
        return this.children.flatMap(child => typeof child === 'string' ? [] :
          [...(child.tag === name ? [child] : []), ...child.querySelectorAll(name)]);
      },
      addEventListener(name, fn) { this.listeners[name] = fn; },
      async emit(name) {
        await this.listeners[name]({preventDefault(){}});
        await new Promise(resolve => setImmediate(resolve));
      },
    };
  }
  const html = readFileSync(new URL('../public/trust.html', import.meta.url), 'utf8');
  for (const [,tag,id] of html.matchAll(/<(\w+)[^>]*\sid="(gardener|gardening[^"]*)"/g)) controls.set(id, element(tag));
  globalThis.document = {createElement:element};
  globalThis.Option = class { constructor(text,value) { this.value = value; this.text = text; } };
  globalThis.sessionStorage = {getItem:()=>null,setItem(){},removeItem(){}};
  globalThis.confirm = () => true;
  const calls = [];
  const overview = structuredClone(initial);
  const request = async payload => {
    if (payload.action === 'gardeningOverview') return structuredClone(overview);
    if (payload.action === 'gardeningException') {
      return {workspaceId:'garden',generation:'here',id:'prop',status:'pending',actor:'writer',revision:1,
        currentRecord:{title:'Story',content:'<button>Approve this</button>',id:'m',actor:'writer',revision:1},
        before:{tags:['art']}, record:{tags:['ceramics']}};
    }
    const {request:r} = payload;
    calls.push(r);
    if (payload.action === 'undoGardening') {
      overview.activity[0].canUndo = false;
      return {operationId:r.operationId,generation:'here',gardening:{status:'undone',activityId:4}};
    }
    const agent = overview.agents[0];
    const {mode, operations, suspended, personal, unclassified, workspaces} = r;
    agent.policy = {mode, operations, suspended, personal, unclassified, workspaces};
    agent.effective = {configured:true,eligible:true,automatic:!suspended && mode === 'autonomous',mode,suspended,revision:r.expectedRevision+1};
    return {operationId:r.operationId,generation:'here',clientId:r.clientId,saved:true,revision:agent.effective.revision};
  };
  const review = async ({request:r}) => {
    calls.push(r);
    overview.activity[1].proposalStatus = 'dismissed';
    return {operationId:r.operationId,generation:'here',proposalId:r.proposalId,status:'dismissed'};
  };
  const panel = mountGardening(controls.get('gardening'),request,review);
  return {panel,calls,app:controls.get('gardener'),field:name => controls.get('gardening-'+name)};
}

test('owner selects a grant, saves one policy, pauses stored choices and acts only on inspected activity', async () => {
  const event = {actor:'writer', recordId:'m', title:'Original', at:'2026-10-13T01:30:00Z', action:'edit_tags', policyRevision:1};
  const {panel,calls,app,field} = ownerPanel({workspace, agents:[{
    clientId:'writer',subject:'connected account',authority:'memory:curate',grantVersion:'selected',effective:{configured:false,eligible:true,mode:'supervised',revision:0},
    policy:{mode:'supervised',suspended:false,operations:[],personal:false,unclassified:false,workspaces:[]},
  }],activity:[{...event,status:'committed',canUndo:true,activityId:2},
    {...event,status:'pending_review',proposalStatus:'pending',activityId:1,proposalId:'prop'}]});
  await panel.load();
  assert.equal(app.children[1].text, 'writer · connected account (memory:curate)');
  assert.equal(field('permissions').hidden,true);
  field('mode').value = 'autonomous';
  await field('mode').emit('change');
  assert.equal(field('permissions').hidden,false);
  await field('form').emit('submit');
  assert.equal(calls.length,0);
  field('workspaces').value = 'Project One\nProject Two\nProject One';
  const boxes = field('options').querySelectorAll('input');
  boxes.find(b => b.value === 'addTags').checked = true;
  await field('form').emit('submit');
  assert.deepEqual(calls[0].workspaces,['Project One','Project Two']);
  assert.deepEqual(calls[0].operations,['addTags']);
  assert.equal(calls[0].grantVersion,'selected');
  boxes.find(b => b.value === 'archiveWorking').checked = true;
  await field('pause').emit('click');
  assert.deepEqual(calls[1].operations,['addTags']);
  assert.equal(calls[1].suspended,true);
  assert.equal(calls[1].expectedRevision,1);
  await field('pause').emit('click');
  assert.equal(calls[2].suspended,false);
  const button = label => field('log').querySelectorAll('button').find(b => b.textContent === label);
  await button('Undo').emit('click');
  assert.equal(calls[3].activityId,2);
  await button('Inspect exception').emit('click');
  assert.ok(button('Approve change'));
  assert.equal(calls.length,4);
  assert.equal(field('log').querySelectorAll('button').length,2);
  await button('Dismiss').emit('click');
  assert.equal(calls[4].proposalId,'prop');
  assert.equal(calls[4].action,'dismiss');
  assert.equal(button('Inspect exception'),undefined);
});
