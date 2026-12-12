import test from 'node:test';
import assert from 'node:assert/strict';
import {Box3, Vector3} from 'three';
import {createKeeper} from '../src/sanctuary/keeper.js';
import {disposeTree} from '../src/sanctuary/shapes.js';

test('the keeper stands at ground level and shares one cloth material across moving parts', () => {
  const {group} = createKeeper();
  const materials = new Set(), meshes = [];
  group.traverse(node => {
    if (!node.geometry) return;
    meshes.push(node);
    materials.add(node.material);
    for (const attribute of Object.values(node.geometry.attributes))
      assert.ok(attribute.array.every(Number.isFinite));
  });
  const bounds = new Box3().setFromObject(group,true);
  assert.ok(Math.abs(bounds.min.y)<.001);
  assert.ok(bounds.max.y>1.55 && bounds.max.y<1.72);
  assert.ok(meshes.length<=12 && materials.size===3);
  let disposed=0;
  for(const material of materials) material.addEventListener('dispose',()=>disposed++);
  disposeTree(group);
  assert.equal(disposed,materials.size);
});

test('the gait rolls between boots and the shadow stays grounded through jumps', () => {
  const {group,tick} = createKeeper();
  const boots=group.children.filter(o=>o.name==='Travelling boot');
  assert.equal(boots.length,2);
  for(let i=0;i<60;i++){
    tick(i/60,1,1/60,false);
    group.updateMatrixWorld();
    const heights=boots.map(boot=>new Box3().setFromObject(boot,true).min.y);
    assert.ok(Math.abs(Math.min(...heights))<.006);
  }
  group.position.set(3,1.35,2);
  group.rotation.y=.73;
  tick(4,1,.016,false,1.2);
  const shadow=group.getObjectByName('Contact shadow').getWorldPosition(new Vector3());
  assert.ok(Math.abs(shadow.y-.162)<.001);
  assert.equal(group.rotation.y,.73);
  const pose=()=>{
    const values=[];
    group.updateMatrixWorld();
    group.traverse(node=>values.push(...node.matrixWorld.elements));
    return values;
  };
  tick(4,1,.016,true);
  const still=pose();
  tick(5,1,.016,true);
  assert.deepEqual(pose(),still);
  disposeTree(group);
});
