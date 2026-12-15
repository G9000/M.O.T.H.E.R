import test from 'node:test';
import assert from 'node:assert/strict';
import {inArea, readingInArea, snapshotPage} from '../src/garden/browse.js';

test('owner filters independently select visibility and sensitivity before paging and linked readings', () => {
  const records = [
    {kind:'memory',id:'old'},
    {kind:'memory',id:'s',content:'Privacy: PRIVATE, SENSITIVE.\n\nA note.'},
    {kind:'memory',id:'p',privacy:{visibility:'public',sensitivity:'non_sensitive'}},
    {kind:'memory',id:'x',privacy:{visibility:'public',sensitivity:'sensitive'}},
  ];
  const scope = {area:'all',includeKeepsakes:true,privacy:{visibility:'public'}};
  assert.deepEqual(inArea(records,scope).map(r=>r.id),['p','x']);
  assert.deepEqual(inArea(records,{...scope,privacy:{sensitivity:'sensitive'}}).map(r=>r.id),['s','x']);
  assert.deepEqual(inArea(records,{...scope,privacy:{sensitivity:'unclassified'}}).map(r=>r.id),['old']);
  const privacy = {visibility:'public',sensitivity:'non_sensitive'};
  const page = snapshotPage(records,{...scope,privacy,clue:'',limit:1,offset:0});
  assert.equal(page.total,1);
  assert.equal(page.records[0].id,'p');
  const current = readingInArea({...records[2],references:records,referencedBy:[],witnessAccounts:[records[1]]},
    {...scope,privacy},new Set(records.map(r=>r.id)));
  assert.equal(current.witnessAccounts.length,0);
  assert.deepEqual(current.references.map(r=>r.id),['p']);
});
