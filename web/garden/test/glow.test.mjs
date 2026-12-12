import test from 'node:test';
import assert from 'node:assert/strict';
import { NullEngine } from '@babylonjs/core/Engines/nullEngine.js';
import { Scene } from '@babylonjs/core/scene.js';
import { FreeCamera } from '@babylonjs/core/Cameras/freeCamera.js';
import { Vector3 } from '@babylonjs/core/Maths/math.vector.js';
import { plant, specimen, portrait } from '../src/pond/memories.js';
import { bloomLight } from '../src/pond/glow.js';

// The browser supplies the garden's sky and shadow functions. Keep this
// NullEngine fixture independent of browser image imports.
const atmosphere = 'uniform vec3 eye; uniform float hour; vec3 tint(vec3 c){return c;} '+
  'vec3 mist(){return vec3(1.);} float patches(vec3 p){return 1.;}';

function setup(t) {
  const engine = new NullEngine();
  const scene = new Scene(engine);
  scene.useRightHandedSystem = true;
  const camera = new FreeCamera('Walker', new Vector3(0,1.64,11.5), scene);
  scene.activeCamera = camera;
  const glow = bloomLight(scene,atmosphere);
  const air = scene.meshes[0];
  const plot = plant(scene,glow.material,Array.from({length:16},(_,i)=>({id:'bloom-'+i})));
  const stop = plot.cuttings[0];
  camera.position.set(...stop.eye);
  camera.setTarget(Vector3.FromArray(stop.center));
  t.after(()=>{scene.dispose(); engine.dispose();});
  return {camera,scene,glow,air,plot,stop};
}

test('each flower, companion and entrance cutting has distinct light coordinates', t=>{
  const {camera,scene,glow,air,plot,stop} = setup(t);
  const crowns = [...plot.stops,...plot.cuttings].flatMap(s=>s.crowns);
  const slots = crowns.map(head=>head.slot);
  assert.equal(new Set(slots).size, crowns.length);
  const tags = plot.mesh.getVerticesData('uv');
  const coords = plot.mesh.getVerticesData('uv2');
  assert.equal(tags.length,2*plot.mesh.getTotalVertices());
  assert.ok(coords.every(n=>n>=0 && n<=1));
  const regions=new Set(), luminous=new Set();
  for(let i=0;i<tags.length;i+=2){
    regions.add(tags[i+1]);
    if(tags[i+1]) luminous.add(tags[i]);
  }
  assert.deepEqual(luminous,new Set(slots));
  assert.deepEqual(regions,new Set([0,1,2,3,4]));
  assert.equal(air.isEnabled(),false);
  for(const mode of ['gaze','hover','selected','reading']){
    glow.update(camera,0,2,stop,mode,null);
    scene.render();
    assert.equal(scene.getActiveMeshes().length,2);
    const lit = glow.material.serialize().vectors2.litSlots;
    assert.deepEqual(lit,stop.crowns.map(c=>c.slot));
    const original=plot.stops.find(s=>s.record.id===stop.record.id);
    assert.ok(original.crowns.every(c=>!lit.includes(c.slot)));
    assert.deepEqual(air.material.serialize().vectors4.firstHead.slice(0,3),stop.crowns[0].center);
  }
});

test('orbit uses the transformed close-up crown and clears the other light', t=>{
  const {camera,scene,glow,air,plot,stop} = setup(t);
  plot.mesh.setEnabled(false);
  for(const pair of [false,true]){
    const lens={...specimen(scene,glow.material,stop,pair),pair};
    lens.mesh.position.set(stop.x,stop.y,stop.z);
    lens.mesh.rotation.y=.81;
    glow.update(camera,0,0,stop,'reading',lens);
    scene.render();
    const {crown}=lens.mesh.metadata;
    assert.equal(crown.slot,stop.crowns[Number(pair)].slot);
    assert.deepEqual(glow.material.serialize().vectors2.litSlots,[crown.slot,-1]);
    const expected=Vector3.TransformCoordinates(Vector3.FromArray(crown.center),lens.mesh.getWorldMatrix());
    const values=air.material.serialize();
    assert.deepEqual(values.vectors4.firstHead.slice(0,3),expected.asArray());
    assert.deepEqual(values.vectors4.secondHead,[0,0,0,0]);
    assert.equal(values.floats.seconds,0);
    lens.mesh.dispose();
  }
});

test('nearby idle glimmers yield both lights to the flower being read',t=>{
  const {scene,camera,plot,glow,air,stop}=setup(t);
  const visible=plot.cuttings.map((s,i)=>({stop:s,distance:i+2}));
  glow.update(camera,0,0,null,'none',null,visible);
  assert.ok(air.isEnabled());
  assert.ok(air.material.serialize().vectors2.invitation.every(v=>v>0));
  assert.deepEqual(glow.material.serialize().vectors2.litSlots,[-1,-1]);
  glow.update(camera,0,0,stop,'selected',null,visible);
  assert.deepEqual(air.material.serialize().vectors2.invitation,[0,0]);
  assert.ok(glow.material.serialize().floats.focusRange>0);
  plot.mesh.setEnabled(false);
  const count=scene.meshes.length;
  for (const s of [...plot.cuttings,...plot.stops]){
    const pair=portrait(scene,glow.material,s);
    glow.update(camera,0,1,pair,'reading',null,visible);
    const shader=glow.material.serialize();
    assert.equal(shader.floats.focusRange,0);
    assert.deepEqual(shader.vectors2.litSlots,s.crowns.map(c=>c.slot));
    assert.ok(pair.crowns.every(c=>c.center.every(Number.isFinite)&&c.radius>0));
    assert.deepEqual(air.material.serialize().vectors4.secondHead.slice(0,3),pair.crowns[1].center);
    pair.mesh.dispose();
  }
  assert.equal(scene.meshes.length,count);
  glow.update(camera,0,0,null,'none',null,[{stop,distance:8.9}]);
  assert.equal(air.isEnabled(),false);
});

test('a stationary clock holds the emission and removing focus releases the extra draw',t=>{
  const {camera,scene,glow,air,stop}=setup(t);
  const pulse=()=>glow.material.serialize().floats.pulse;
  glow.update(camera,0,0,stop,'selected',null);
  const still=pulse();
  glow.update(camera,1,0,stop,'selected',null);
  assert.notEqual(pulse(),still);
  glow.update(camera,0,0,stop,'selected',null);
  assert.equal(pulse(),still);
  assert.deepEqual(glow.material.serialize().vectors2.breeze,[0,0]);
  glow.update(camera,0,0,null,'none',null);
  scene.render();
  assert.equal(pulse(),0);
  assert.equal(scene.getActiveMeshes().length,1);
  assert.equal(air.isEnabled(),false);
  assert.equal(air.isPickable,false);
  const airMaterial=air.material;
  glow.dispose();
  assert.ok(air.isDisposed());
  assert.ok(!scene.materials.includes(airMaterial) && !scene.materials.includes(glow.material));
});

test('portrait breeze leaves attachment points, crowns and minerals anchored',t=>{
  const {camera,glow,plot}=setup(t);
  const {mesh,stops}=plot;
  const tags=mesh.getVerticesData('uv'), coords=mesh.getVerticesData('uv2');
  const positions=mesh.getVerticesData('position');
  const stoneSlots=new Set(stops.filter(s=>s.appearance.stone).map(s=>s.crowns[0].slot));
  assert.ok(stoneSlots.size);
  let roots=0, blades=0, tips=0;
  for(let i=0;i<mesh.getTotalVertices();i++){
    const slot=tags[2*i], kind=tags[2*i+1], flex=coords[2*i+1];
    if(stoneSlots.has(slot))assert.equal(kind,4);
    if(kind===0 && positions[3*i+1]===0){
      assert.equal(flex,0);
      roots++;
    }
    if(kind===0 && flex===1)blades++;
    if(kind===1 && flex===1)tips++;
  }
  assert.ok(roots && blades && tips);
  const pair=portrait(camera.getScene(),glow.material,stops[0]);
  const first=pair.crowns[0].center.slice();
  const geometry=pair.mesh.getVerticesData('position').slice();
  for(const seconds of [0,1,2,0]){
    glow.update(camera,seconds,0,pair,'reading',null);
    const {breeze}=glow.material.serialize().vectors2;
    assert.ok(breeze.every(x=>Math.abs(x)<=1));
    assert.equal(breeze.every(x=>x===0),seconds===0);
    assert.deepEqual(pair.crowns[0].center,first);
  }
  assert.deepEqual(pair.mesh.getVerticesData('position'),geometry);
  pair.mesh.dispose();
});
