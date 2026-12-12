import test from 'node:test';
import assert from 'node:assert/strict';
import { constellation, capacity, positionGroups } from '../src/garden/constellation.js';

function memory(id,title,references=[]) {
  return {id,title,references,kind:'memory',basis:'owner_statement'};
}

test('references connect only visible endpoints and take precedence over shared words',()=>{
  const records = [
    memory('a','Harbour sunrise',['b','unavailable']),
    memory('b','Mountain sunrise'),memory('c','Harbour water'),memory('d','Mountain water')
  ];
  const before = structuredClone(records);
  const graph = constellation(records);
  assert.deepEqual(graph.groups.map(g=>g.label),['Mountain','Harbour']);
  assert.deepEqual(graph.links.map(l=>[l.reference,l.word]),[[true,undefined],[false,'water']]);
  assert.deepEqual(records,before);
  assert.equal(constellation([records[0]]).links.length,0);
});

test('common title prefixes, body text, and missing metadata do not invent connections',()=>{
  const {groups,links} = constellation([memory('a','Project Tea'),memory('b','Project Walk')].map(r=>({...r,content:'Lantern'})));
  assert.equal(groups[0].label,'My accounts');
  assert.equal(links.length,0);
  assert.equal(constellation([]).groups.length,0);
});

test('all visible records have one position, including the latest page and narrow layouts',()=>{
  const records = Array.from({length:36},(_,i)=>memory(i,'Topic'+(i%7)+' item '+i));
  const {nodes,groups} = constellation(records);
  assert.equal(nodes.length,capacity);
  assert.equal(nodes.at(-1).record.id,35);
  assert.equal(new Set(groups.flatMap(g=>g.members)).size,capacity);
  for (const [width,height] of [[340,260],[1200,720],[390,640]]) {
    positionGroups(groups,width,height);
    for (const {x,y,size} of [...nodes,...groups]) {
      assert.ok(x>0 && y>0 && x<width && y<height && size>0);
    }
  }
});
