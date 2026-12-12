import test from 'node:test';
import assert from 'node:assert/strict';
import { arrangement, gesture } from '../src/garden/arrange.js';
import { constellation, positionGroups } from '../src/garden/constellation.js';

function fixture() {
  const records=['Harbour sky','Harbour dawn','Oak Tree','Oak leaf'].map((title,id)=>
    Object.freeze({id,title,kind:'memory',basis:'source',references:id===0 ? [2] : []}));
  const graph=constellation(records);
  const layout=arrangement();
  const draw=(width=900,height=600)=>{
    positionGroups(graph.groups,width,height);
    layout.place(graph,width,height);
    return [...graph.groups,...graph.nodes].map(n=>[n.left,n.top]);
  };
  const start=draw();
  return {graph,layout,draw,start,orb:graph.groups[0],dot:graph.groups[0].members[0]};
}
const pointer=(clientX,clientY,pointerId=1,pointerType='mouse')=>({clientX,clientY,pointerId,pointerType});
function close(a,b) { assert.ok(Math.abs(a-b)<1e-6, a+' != '+b); }

test('a large orb carries all its members at the correct zoom, preserving individual edits and links',()=>{
  const {graph,layout,draw,start,orb,dot}=fixture();
  const edit=layout.begin(dot,1);
  edit.move(24,6);
  edit.commit();
  const edited=draw();
  close(dot.left,start[2][0]+24);
  assert.deepEqual(edited[0],start[0]);
  const drag=gesture(pointer(200,100),layout.begin(orb,2));
  drag.move(pointer(215,118));
  draw();
  drag.move(pointer(260,180));
  drag.finish(false);
  const after=draw();
  for (let i=0;i<after.length;i++) {
    const member=[0,2,3].includes(i);
    close(after[i][0],edited[i][0]+(member?30:0));
    close(after[i][1],edited[i][1]+(member?40:0));
  }
  assert.equal(graph.links[0].a,dot);
  assert.equal(graph.links[0].reference,true);
  assert.equal(layout.canUndo,true);
  layout.undo();
  assert.deepEqual(draw(),edited);
  layout.undo();
  assert.deepEqual(draw(),start);
  assert.equal(layout.changed,false);
});

test('a tap, an unrelated touch and a cancelled drag never rearrange the map',()=>{
  const {layout,draw,start,orb}=fixture();
  const tap=gesture(pointer(50,50,2,'touch'),layout.begin(orb,1));
  tap.move(pointer(90,90,1));
  tap.move(pointer(53,55,2));
  assert.equal(tap.moved,false);
  tap.finish(false);
  assert.deepEqual(draw(),start);
  const drag=gesture(pointer(50,50),layout.begin(orb,1));
  drag.move(pointer(75,56));
  assert.notDeepEqual(draw(),start);
  drag.finish(true);
  assert.deepEqual(draw(),start);
  assert.equal(layout.canUndo,false);
});

test('a drag back to its start suppresses activation without adding undo history',()=>{
  const {layout,dot}=fixture();
  const drag=gesture(pointer(50,50),layout.begin(dot,1));
  drag.move(pointer(80,120));
  drag.move(pointer(50,50));
  drag.finish(false);
  assert.equal(drag.moved,true);
  assert.equal(layout.canUndo,false);
});

test('extreme moves remain reachable at fit, survive a resize and reset cleanly',()=>{
  const {layout,draw,start,orb}=fixture();
  const action=layout.begin(orb,.6);
  action.move(2000,-1500);
  action.commit();
  const moved=draw();
  for (const [width,height] of [[900,600],[380,620],[370,260]]) {
    for (const [x,y] of draw(width,height)) assert.ok(x>=8 && y>=8 && x<=width-8 && y<=height-8);
  }
  assert.deepEqual(draw(),moved);
  layout.reset();
  assert.deepEqual(draw(),start);
  assert.equal(layout.canUndo,false);
});
