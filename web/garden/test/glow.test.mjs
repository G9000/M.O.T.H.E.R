import test from 'node:test';
import assert from 'node:assert/strict';
import { Scene, PerspectiveCamera, Vector3 } from 'three';
import { plant, specimen, portrait } from '../src/eden/memories.js';
import { bloomLight } from '../src/eden/glow.js';

const drop=mesh=>{
  mesh.removeFromParent();
  mesh.geometry.dispose();
};

function setup(t) {
  const scene = new Scene();
  const camera = new PerspectiveCamera();
  const glow = bloomLight(scene,{});
  const air = scene.children[0];
  const plot = plant(scene,glow.material,Array.from({length:16},(_,i)=>({id:'bloom-'+i})));
  const stop = plot.cuttings[0];
  camera.position.set(...stop.eye);
  camera.lookAt(...stop.center);
  t.after(()=>{drop(plot.mesh); if(air.parent)glow.dispose();});
  return {camera,scene,glow,air,plot,stop};
}

test('each flower, companion and entrance cutting has distinct light coordinates', t=>{
  const {camera,scene,glow,air,plot,stop} = setup(t);
  const crowns = [...plot.stops,...plot.cuttings].flatMap(s=>s.crowns);
  const slots = crowns.map(head=>head.slot);
  assert.equal(new Set(slots).size, crowns.length);
  const tags = plot.mesh.geometry.attributes.uv.array;
  const coords = plot.mesh.geometry.attributes.petal.array;
  assert.equal(tags.length,2*plot.mesh.geometry.attributes.position.count);
  assert.ok(coords.every(n=>n>=0 && n<=1));
  const regions=new Set(), luminous=new Set();
  for(let i=0;i<tags.length;i+=2){
    regions.add(tags[i+1]);
    if(tags[i+1]) luminous.add(tags[i]);
  }
  assert.deepEqual(luminous,new Set(slots));
  assert.deepEqual(regions,new Set([0,1,2,3,4]));
  assert.equal(air.visible,false);
  for(const mode of ['gaze','hover','selected','reading']){
    glow.update(camera,0,stop,mode,null);
    scene.updateMatrixWorld();
    assert.equal(scene.children.filter(m=>m.visible).length,2);
    const lit = glow.material.uniforms.litSlots.value.toArray();
    assert.deepEqual(lit,stop.crowns.map(c=>c.slot));
    const original=plot.stops.find(s=>s.record.id===stop.record.id);
    assert.ok(original.crowns.every(c=>!lit.includes(c.slot)));
    assert.deepEqual(air.material.uniforms.firstHead.value.toArray().slice(0,3),stop.crowns[0].center);
  }
});

test('orbit uses the transformed close-up crown and clears the other light', t=>{
  const {camera,scene,glow,air,plot,stop} = setup(t);
  plot.mesh.visible=false;
  for(const pair of [false,true]){
    const lens={...specimen(scene,glow.material,stop,pair),pair};
    lens.mesh.position.set(stop.x,stop.y,stop.z);
    lens.mesh.rotation.y=.81;
    glow.update(camera,0,stop,'reading',lens);
    scene.updateMatrixWorld();
    const {crown}=lens.mesh.userData;
    assert.equal(crown.slot,stop.crowns[Number(pair)].slot);
    assert.deepEqual(glow.material.uniforms.litSlots.value.toArray(),[crown.slot,-1]);
    const expected=lens.mesh.localToWorld(new Vector3(...crown.center));
    const values=air.material.uniforms;
    assert.deepEqual(values.firstHead.value.toArray().slice(0,3),expected.toArray());
    assert.deepEqual(values.secondHead.value.toArray(),[0,0,0,0]);
    assert.equal(values.seconds.value,0);
    drop(lens.mesh);
  }
});

test('a selected plant replaces only its own pair in the bed and returns when released', t=>{
  const {scene,glow,plot,stop}=setup(t);
  const held=glow.material.uniforms.heldSlots.value;
  const close=portrait(scene,glow.material,stop,true);
  t.after(()=>drop(close.mesh));
  glow.standIn(plot.mesh,close);
  plot.mesh.onBeforeRender();
  assert.deepEqual(held.toArray(),stop.crowns.map(c=>c.slot));
  assert.ok(plot.mesh.visible && glow.material.uniformsNeedUpdate);
  plot.mesh.onAfterRender();
  assert.deepEqual(held.toArray(),[-1,-1]);
  glow.standIn(plot.mesh,null);
  plot.mesh.onBeforeRender();
  assert.deepEqual(held.toArray(),[-1,-1]);
});

test('nearby idle glimmers yield both lights to the flower being read',t=>{
  const {scene,camera,plot,glow,air,stop}=setup(t);
  const visible=plot.cuttings.map((s,i)=>({stop:s,distance:i+2}));
  glow.update(camera,0,null,'none',null,visible);
  assert.ok(air.visible);
  assert.ok(air.material.uniforms.invitation.value.toArray().every(v=>v>0));
  assert.deepEqual(glow.material.uniforms.litSlots.value.toArray(),[-1,-1]);
  glow.update(camera,0,stop,'selected',null,visible);
  assert.deepEqual(air.material.uniforms.invitation.value.toArray(),[0,0]);
  assert.ok(glow.material.uniforms.focusRange.value>0);
  plot.mesh.visible=false;
  const count=scene.children.length;
  for (const s of [...plot.cuttings,...plot.stops]){
    const pair=portrait(scene,glow.material,s);
    glow.update(camera,0,pair,'reading',null,visible);
    const shader=glow.material.uniforms;
    assert.equal(shader.focusRange.value,0);
    assert.deepEqual(shader.litSlots.value.toArray(),s.crowns.map(c=>c.slot));
    assert.ok(pair.crowns.every(c=>c.center.every(Number.isFinite)&&c.radius>0));
    assert.deepEqual(air.material.uniforms.secondHead.value.toArray().slice(0,3),pair.crowns[1].center);
    drop(pair.mesh);
  }
  assert.equal(scene.children.length,count);
  glow.update(camera,0,null,'none',null,[{stop,distance:8.9}]);
  assert.equal(air.visible,false);
});

test('a stationary clock holds the emission and removing focus releases the extra draw',t=>{
  const {camera,scene,glow,air,stop}=setup(t);
  const pulse=()=>glow.material.uniforms.pulse.value;
  glow.update(camera,0,stop,'selected',null);
  const still=pulse();
  glow.update(camera,1,stop,'selected',null);
  assert.notEqual(pulse(),still);
  glow.update(camera,0,stop,'selected',null);
  assert.equal(pulse(),still);
  assert.deepEqual(glow.material.uniforms.breeze.value.toArray(),[0,0]);
  glow.update(camera,0,null,'none',null);
  scene.updateMatrixWorld();
  assert.equal(pulse(),0);
  assert.equal(scene.children.filter(m=>m.visible).length,1);
  assert.equal(air.visible,false);
  let released=0;
  for (const resource of [air.geometry,air.material,glow.material])
    resource.addEventListener('dispose',()=>released++);
  glow.dispose();
  assert.equal(air.parent,null);
  assert.equal(released,3);
});

test('portrait breeze leaves attachment points, crowns and minerals anchored',t=>{
  const {camera,scene,glow,plot}=setup(t);
  const {mesh,stops}=plot;
  const tags=mesh.geometry.attributes.uv.array, coords=mesh.geometry.attributes.petal.array;
  const positions=mesh.geometry.attributes.position.array;
  const stoneSlots=new Set(stops.filter(s=>s.appearance.stone).map(s=>s.crowns[0].slot));
  assert.ok(stoneSlots.size);
  let roots=0, blades=0, tips=0;
  for(let i=0;i<mesh.geometry.attributes.position.count;i++){
    const slot=tags[2*i], kind=tags[2*i+1], flex=coords[2*i+1];
    if(stoneSlots.has(slot))assert.equal(kind,4);
    if(kind===0 && Math.abs(positions[3*i+1]-.018)<1e-7){
      assert.equal(flex,0);
      roots++;
    }
    if(kind===0 && flex===1)blades++;
    if(kind===1 && flex===1)tips++;
  }
  assert.ok(roots && blades && tips);
  const pair=portrait(scene,glow.material,stops[0]);
  const first=pair.crowns[0].center.slice();
  const geometry=pair.mesh.geometry.attributes.position.array.slice();
  for(const seconds of [0,1,2,0]){
    glow.update(camera,seconds,pair,'reading',null);
    const breeze=glow.material.uniforms.breeze.value.toArray();
    assert.ok(breeze.every(x=>Math.abs(x)<=1));
    assert.equal(breeze.every(x=>x===0),seconds===0);
    assert.deepEqual(pair.crowns[0].center,first);
  }
  assert.deepEqual(pair.mesh.geometry.attributes.position.array,geometry);
  drop(pair.mesh);
});
