import test from 'node:test';
import assert from 'node:assert/strict';
import { NullEngine } from '@babylonjs/core/Engines/nullEngine.js';
import { Scene } from '@babylonjs/core/scene.js';
import { FreeCamera } from '@babylonjs/core/Cameras/freeCamera.js';
import { Vector3 } from '@babylonjs/core/Maths/math.vector.js';
import { wildlife } from '../src/pond/wildlife.js';

function garden(t) {
  const engine=new NullEngine(), scene=new Scene(engine);
  scene.useRightHandedSystem=true;
  const camera=new FreeCamera('Walker',new Vector3(0,1.64,11.5),scene);
  camera.setTarget(new Vector3(0,1.3,6.4));
  scene.activeCamera=camera;
  const animals=wildlife(scene);
  const [left,right,pond,lights]=scene.meshes;
  t.after(()=>{scene.dispose();engine.dispose();});
  return {scene,camera,animals,left,right,pond,lights};
}

test('three butterflies and a single bank of fireflies share two materials',t=>{
  const {scene,animals,left,right,pond}=garden(t);
  assert.equal(scene.meshes.length,4);
  assert.equal(scene.materials.length,2);
  assert.equal(left.material,right.material);
  assert.equal(right.material,pond.material);
  for(const mesh of scene.meshes){
    assert.equal(mesh.isPickable,false);
    for(const attr of mesh.getVerticesDataKinds()){
      assert.ok(mesh.getVerticesData(attr).every(Number.isFinite));
    }
    const count=mesh.getTotalVertices();
    assert.ok(mesh.getIndices().every(i=>Number.isInteger(i) && i>=0 && i<count));
  }
  for(const [index,m] of [left,right,pond].entries()){
    const parts=new Set(m.getVerticesData('color').filter((_,i)=>i%4===3));
    assert.deepEqual(parts,new Set([0,index+1,-(index+1)]));
  }
  animals.dispose();
  assert.equal(scene.meshes.length,0);
  assert.equal(scene.materials.length,0);
});

test('evening lights, moonrise, portraits and camera proximity control visibility',t=>{
  const {scene,camera,animals,left,right,pond,lights}=garden(t);
  const visible=()=>[left,right,pond,lights].map(m=>m.isEnabled());
  assert.deepEqual(visible(),[true,true,true,false]);
  scene.render();
  animals.update(1.2,1,false);
  assert.deepEqual(visible(),[true,true,true,true]);
  scene.render();
  camera.position.copyFrom(left.position);
  animals.update(1.2,1,false);
  assert.deepEqual(visible(),[false,true,true,true]);
  animals.update(1.2,2,false);
  assert.deepEqual(visible(),[false,false,false,true]);
  for(const hour of [0,1,2]){
    animals.update(1.2,hour,true);
    assert.deepEqual(visible(),[false,false,false,false]);
  }
});

test('a supplied zero clock restores a still pose after gliding and resting on the posts',t=>{
  const {animals,left,right,pond,lights}=garden(t);
  const pose=()=>[left,right,pond].map(m=>[...m.position.asArray(),...m.rotation.asArray()]);
  const start=pose(), fold=left.material.serialize().vectors3.fold;
  const perches=new Set(), visits=new Set();
  for(let i=1;i<600;i++){
    animals.update(i/30,1,false);
    assert.ok(left.position.x< -1.3 && right.position.x>1.3);
    assert.ok(pond.position.x< -2.3 && Math.abs(pond.position.z)<3);
    for(const mesh of [left,right]){
      const {x,y,z}=mesh.position;
      if(Math.abs(x)===1.347 && z===6.384)perches.add(mesh);
      if(Math.hypot(Math.abs(x)-1.84,z-7.84)<.3){
        visits.add(mesh);
        assert.ok(y>1.69,'flight path passes above the flower head');
      }
    }
  }
  assert.equal(perches.size,2);
  assert.equal(visits.size,2);
  assert.notDeepEqual(pose(),start);
  animals.update(0,1,false);
  assert.deepEqual(pose(),start);
  assert.deepEqual(left.material.serialize().vectors3.fold,fold);
  assert.equal(lights.material.serialize().floats.seconds,0);
});
