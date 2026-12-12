import test from 'node:test';
import assert from 'node:assert/strict';
import { Scene, PerspectiveCamera } from 'three';
import { wildlife } from '../src/eden/wildlife.js';

function garden() {
  const scene=new Scene(), camera=new PerspectiveCamera();
  camera.position.set(0,1.64,10.48);
  camera.lookAt(0,1.3,6.4);
  const animals=wildlife(scene,camera);
  const [left,right,court,lights]=scene.children;
  return {scene,camera,animals,left,right,court,lights};
}

test('three butterflies and a single bank of fireflies share two materials',()=>{
  const {scene,animals,left,right,court}=garden();
  assert.equal(scene.children.length,4);
  assert.equal(new Set(scene.children.map(m=>m.material)).size,2);
  assert.equal(left.material,right.material);
  assert.equal(right.material,court.material);
  for(const mesh of scene.children){
    for(const attr of Object.values(mesh.geometry.attributes)){
      assert.ok(attr.array.every(Number.isFinite));
    }
    const count=mesh.geometry.attributes.position.count;
    assert.ok(mesh.geometry.index.array.every(i=>Number.isInteger(i) && i>=0 && i<count));
  }
  for(const [index,m] of [left,right,court].entries()){
    const parts=new Set(m.geometry.attributes.color.array.filter((_,i)=>i%4===3));
    assert.deepEqual(parts,new Set([0,index+1,-(index+1)]));
  }
  animals.dispose();
  assert.equal(scene.children.length,0);
  assert.equal(new Set(scene.children.map(m=>m.material)).size,0);
});

test('evening lights, moonrise, portraits and camera proximity control visibility',()=>{
  const {camera,animals,left,right,court,lights}=garden();
  const visible=()=>[left,right,court,lights].map(m=>m.visible);
  assert.deepEqual(visible(),[true,true,true,false]);
  animals.update(1.2,1,false);
  assert.deepEqual(visible(),[true,true,true,true]);
  camera.position.copy(left.position);
  animals.update(1.2,1,false);
  assert.deepEqual(visible(),[false,true,true,true]);
  animals.update(1.2,2,false);
  assert.deepEqual(visible(),[false,false,false,true]);
  for(const hour of [0,1,2]){
    animals.update(1.2,hour,true);
    assert.deepEqual(visible(),[false,false,false,false]);
  }
});

test('a supplied zero clock restores a still pose after gliding and resting alongside the arbor',()=>{
  const {animals,left,right,court,lights}=garden();
  const pose=()=>[left,right,court].map(m=>[...m.position.toArray(),...m.rotation.toArray()]);
  const start=pose(), fold=left.material.uniforms.fold.value.toArray();
  const perches=new Set(), visits=new Set();
  for(let i=1;i<600;i++){
    animals.update(i/30,1,false);
    assert.ok(left.position.x< -1.3 && right.position.x>1.3);
    assert.ok(Math.abs(Math.hypot(court.position.x,court.position.z+3.35)-1.99)<1e-6);
    for(const mesh of [left,right]){
      const {x,y,z}=mesh.position;
      if(Math.abs(x)===1.48 && z===5.41 && y===1.19)perches.add(mesh);
      if(Math.hypot(Math.abs(x)-1.56,z-6.48)<.3){
        visits.add(mesh);
        assert.ok(y>1.60,'flight path passes above the flower head');
      }
    }
  }
  assert.equal(perches.size,2);
  assert.equal(visits.size,2);
  assert.notDeepEqual(pose(),start);
  animals.update(0,1,false);
  assert.deepEqual(pose(),start);
  assert.deepEqual(left.material.uniforms.fold.value.toArray(),fold);
  assert.equal(lights.material.uniforms.seconds.value,0);
});
