import test from 'node:test';
import assert from 'node:assert/strict';
import { MeshBasicMaterial, PerspectiveCamera, Scene, Vector3 } from 'three';
import { plant, portrait, walkingBowl } from '../src/eden/memories.js';
import { gardenAppearance } from '../src/garden/seed.js';
import { bloomLight } from '../src/eden/glow.js';
import { butterflyGuide, perch, pickCutting } from '../src/eden/butterfly.js';
import { beds, entrance, floorAt, statueView } from '../src/eden/navigation.js';
import { pathIndex } from '../src/eden/paths.js';
import { walkPool, makeWalk, flightPath } from '../src/eden/wander.js';

const memory = (id, rest = {}) => ({
  id, title:id, kind:'memory', basis:'owner_statement', status:'active', area:'personal',
  content:'At the old gate.', references:[], ...rest,
});
const pick = (rows, seen = new Set(), start) =>
  makeWalk(walkPool(rows), pathIndex(rows), seen, start, () => 0);

test('butterfly walks put saved links before common details and remember which stop they refer to', () => {
  const rows = [memory('off'), memory('gate',{pinned:true, tags:['coast']}),
    memory('tide',{tags:['coast']}), memory('letter',{basis:'model_inference',references:['gate']})];
  const walk = pick(rows);
  assert.deepEqual(walk.map(step=>step.record.id),['gate','letter','tide']);
  assert.equal(walk[0].reason,'Pinned memory');
  assert.equal(walk[1].reason,'Reflection on “gate”');
  assert.equal(walk[1].source.id,'gate');
  assert.equal(walk[2].source.id,'gate');
  assert.equal(walk[2].reason,'#coast in common with “gate”');
  assert.equal(pick(rows,new Set(['gate','letter','tide']))[0].record.id,'off');
  assert.equal(pick(rows,new Set(),'tide')[0].record.id,'tide');
});

test('the guide only visits eligible memories and never resurrects a hidden source', () => {
  const rows = [memory('sketch',{keepsake:true}), memory('reply',{references:['sketch']}),
    memory('linked',{references:['reply']}), memory('log',{kind:'checkpoint'}),
    memory('hidden',{keepsakeSafe:false}), memory('old',{status:'superseded'}),
    memory('review',{sourceReview:{state:'needs_review'}})];
  assert.deepEqual(pick(rows),[]);
  const only = pick([...rows,memory('one')]);
  assert.deepEqual(only.map(step=>step.record.id),['one']);
  const two = pick([memory('one'),memory('two')]);
  assert.equal(two.length,2);
  assert.equal(two[1].source,undefined);
  assert.equal(two[1].reason,'A different memory');
});

test('an unconnected collection rotates without inventing links and can reach another page', () => {
  const rows = Array.from({length:130},(_,i)=>memory('day'+i));
  const seen = new Set(rows.slice(0,96).map(row=>row.id));
  const result = pick(rows,seen);
  assert.deepEqual(result.map(step=>step.record.id),['day96','day97','day98']);
  assert.ok(result.every(step=>!step.source));
  assert.equal(seen.size,96);
  assert.equal(new Set(pick(rows,new Set(rows.map(r=>r.id))).map(step=>step.record.id)).size,3);
});

test('guided routes stay on walkable ground and face each memory with no jump at either end', () => {
  const rows = [memory('gate',{pinned:true}),memory('pier',{basis:'model_inference'}),
    memory('tree'),memory('work',{area:'work'}),memory('fern',{kind:'artifact'})];
  const endpoints = beds(rows).map(stop=>({...stop,crowns:[{center:[stop.x,1.1,stop.z]}]}));
  for (const start of [entrance(1.7),entrance(.42),statueView(1), ...endpoints.map(s=>({
    x:s.eye[0], z:s.eye[2], yaw:2.98, pitch:-.37,
  }))]) {
    for (const stop of endpoints) {
      const leg = flightPath(start,stop);
      const first = leg.at(0), last = leg.at(leg.duration);
      assert.ok(leg.duration>0 && leg.duration<17);
      for(const key of ['x','z','yaw','pitch'])assert.ok(Math.abs(first[key]-start[key])<1e-6);
      assert.ok(Math.hypot(last.x-stop.eye[0],last.z-stop.eye[2])<1e-6);
      assert.ok(Math.cos(last.yaw-Math.atan2(stop.x-last.x,last.z-stop.z))>.999);
      assert.ok(Math.abs(last.pitch+.115-Math.atan2(1.1-1.64,Math.hypot(stop.x-last.x,stop.z-last.z)))<1e-6);
      let prev = first;
      for (let i=1;i<=500;i++){
        const p=leg.at(i*leg.duration/500);
        assert.notEqual(floorAt(p.x,p.z),null);
        assert.ok(Number.isFinite(p.pitch) && Number.isFinite(p.yaw));
        assert.ok(Math.cos(p.yaw-prev.yaw)>.97,'turn stays smooth across the angle seam');
        assert.ok(Math.hypot(p.x-prev.x,p.z-prev.z)<=4*leg.duration/500);
        prev=p;
      }
    }
  }
});

test('a walk names the earlier memory in both directions and never mistakes text for a link', () => {
  const rows=[memory('A',{title:'$1 & #lake'}), memory('B',{references:['A']}),
    memory('C',{references:['D']}), memory('D',{references:['C']})];
  const index=pathIndex(rows);
  assert.equal(index.from('A',true)[0].reason,'Mentions “$1 & #lake”');
  assert.equal(index.from('B',true)[0].reason,'Referenced by “B”');
  assert.equal(index.from('C',true)[0].reason,'Linked both ways with “C”');
  assert.equal(index.from('C')[0].reason,'Linked both ways');
  const reply=memory('reply',{basis:'model_inference',references:['A']});
  assert.equal(pick([reply,rows[0]],new Set(),'reply')[1].reason,'Source for “reply”');
  assert.equal(pick([memory('a',{title:'this memory'}),memory('b',{content:'this memory'})])[1].source,undefined);
});

test('the full wing outline is clickable and a zero clock restores the still pose', t => {
  const scene=new Scene(), camera=new PerspectiveCamera(57,1.6,.05,100);
  const guide=butterflyGuide(scene,camera);
  t.after(()=>guide.dispose());
  const [body,dust]=scene.children;
  const pose={x:0,z:10,yaw:0};
  camera.position.set(0,1.64,10);
  camera.lookAt(0,1.74,9);
  camera.updateMatrixWorld();
  const frame=time=>{
    guide.update(time,0,900,pose,null,null);
    body.updateMatrixWorld();
    const {fold,flex}=body.material.uniforms;
    return [fold.value,flex.value,...body.matrixWorld.elements];
  };
  const start=frame(0);
  const {position,color,uv}=body.geometry.attributes;
  const wings=new Set();
  for(let i=0;i<position.count;i++){
    if(!color.getW(i) || uv.getX(i)!==1)continue;
    const tip=new Vector3().fromBufferAttribute(position,i);
    wings.add([Math.sign(tip.x),Math.sign(color.getW(i))].join());
    tip.applyMatrix4(body.matrixWorld).project(camera);
    assert.ok(guide.hit((1+tip.x)*720,(1-tip.y)*450,1440,900));
  }
  assert.equal(wings.size,4);
  assert.notDeepEqual(frame(.42),start);
  assert.ok(dust.visible);
  assert.deepEqual(frame(0),start);
  assert.ok(!dust.visible);
});

test('the blue guide can be picked only at the entrance and releases its wing and trail resources', () => {
  const scene=new Scene(), camera=new PerspectiveCamera(55,1.5,.05,100);
  const guide=butterflyGuide(scene,camera);
  const [body,dust]=scene.children;
  let disposed=0;
  for(const mesh of [body,dust]){
    for(const resource of [mesh.geometry,mesh.material])resource.addEventListener('dispose',()=>disposed++);
  }
  const pose={x:0,z:10,yaw:0};
  camera.position.set(0,1.64,10);
  camera.updateMatrixWorld();
  guide.update(0,0,600,pose,null,null);
  assert.ok(body.visible && !dust.visible);
  const screen=body.position.clone().project(camera);
  const x=(1+screen.x)*450,y=(1-screen.y)*300;
  assert.equal(guide.hit(x,y,900,600),true);
  assert.equal(guide.hit(10,10,900,600),false);
  const goal=new Vector3(.12,1.08,8.65);
  guide.update(.7,1,600,pose,{takeoff:1,landing:.25},goal);
  assert.equal(guide.hit(x,y,900,600),false);
  assert.ok(dust.visible && dust.geometry.attributes.position.array.every(Number.isFinite));
  guide.update(.9,2,600,pose,null,goal);
  assert.ok(!dust.visible && body.position.distanceTo(goal)<.007);
  guide.hop(1);
  const next=goal.clone().add(new Vector3(.6,0,0));
  guide.update(1.24,2,600,pose,null,next);
  assert.ok(body.position.y>goal.y+.13 && body.position.x>goal.x && body.position.x<next.x);
  guide.update(1.52,2,600,pose,null,next);
  assert.ok(body.position.distanceTo(next)<.007);
  guide.hide();
  assert.ok(!body.visible && !dust.visible);
  guide.dispose();
  assert.equal(scene.children.length,0);
  assert.equal(disposed,4);
});

test('the planter keeps the order, stone forms and picking of the original stops on rotation', t => {
  const scene=new Scene(), material=new MeshBasicMaterial();
  const rows=Array.from({length:100},(_,i)=>memory('walk-'+i));
  const chosen=['river stone','rose','slate cairn'].map(form=>rows.find(row=>gardenAppearance(row.id).form===form));
  const original=plant(scene,material,chosen);
  const camera=new PerspectiveCamera(60,1,.1,200);
  t.after(()=>{
    for(const mesh of scene.children)mesh.geometry.dispose();
    material.dispose();
  });
  for (const stop of original.stops){
    const close=portrait(scene,material,stop,true);
    assert.ok(Math.abs(close.height-stop.center[1])<1e-6);
    assert.deepEqual(close.crowns,stop.crowns);
    assert.ok(perch(close.crowns[0]).y>close.crowns[0].top);
  }
  for(let n=1;n<=3;n++){
    const bowl=walkingBowl(scene,material,chosen.slice(0,n));
    assert.equal(bowl.crowns.length,n);
    assert.ok(bowl.mesh.geometry.attributes.position.array.every(Number.isFinite));
    assert.ok(bowl.mesh.geometry.attributes.normal.array.every(Number.isFinite));
    assert.deepEqual(bowl.crowns.map(c=>c.stone),[true,false,true].slice(0,n));
    camera.position.set(bowl.x,1.9,bowl.z+3);
    camera.lookAt(bowl.x,1,bowl.z);
    camera.updateMatrixWorld();
    for(const [w,h,offset] of [[390,844,0],[844,390,186],[1280,768,0]]){
      camera.setViewOffset(w,h,offset,25,w,h);
      assert.equal(pickCutting(bowl.crowns,camera,w,h,1,1),-1);
      for(const [i,crown] of bowl.crowns.entries()){
        const p=new Vector3().fromArray(crown.center).project(camera);
        assert.equal(pickCutting(bowl.crowns,camera,w,h,(1+p.x)*w/2,(1-p.y)*h/2),i);
      }
    }
  }
});

test('taking back the camera resets the depth transition and glow without carrying them into a free walk', () => {
  const camera=new PerspectiveCamera(), scene=new Scene();
  const glow=bloomLight(scene,{});
  const {stops,mesh}=plant(scene,glow.material,[memory('gate')]);
  const {pulse,fade}=glow.material.uniforms;
  glow.update(camera,0,stops[0],'visiting',null,[],600,.34);
  assert.equal(fade.value,.34);
  const halfway=pulse.value;
  glow.update(camera,0,stops[0],'visiting',null);
  assert.ok(halfway>0 && halfway<pulse.value);
  glow.update(camera,0,null,'none',null);
  assert.equal(fade.value,0);
  assert.equal(pulse.value,0);
  mesh.geometry.dispose();
  glow.dispose();
});
