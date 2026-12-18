import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { gunzipSync } from 'node:zlib';
import { Matrix4, PerspectiveCamera, Scene, Vector3 } from 'three';
import { BATCH, PLACES, beds, floorAt, walker } from '../src/eden/navigation.js';
import { plant, specimen } from '../src/eden/memories.js';
import { decodeField, decodeScene } from '../src/eden/model.js';
import { batches } from '../src/eden/batches.js';
import { petalFall } from '../src/eden/petals.js';
import { statuePicker } from '../src/eden/statue.js';
import layout from '../src/eden/layout.json' with { type: 'json' };

function asset(name) {
  const data=gunzipSync(readFileSync(new URL('../src/eden/art/'+name+'.gz',import.meta.url)));
  return data.buffer.slice(data.byteOffset,data.byteOffset+data.byteLength);
}

test('the central aisle is open but a long step cannot cross stone or a planted island',()=>{
  const {p,step,go}=walker();
  const move=(key,seconds)=>step(seconds,new Set([key]));
  move('w',3.2);
  assert.ok(p.z<layout.crossing && p.z>0);
  move('w',5);
  assert.ok(p.z<0 && p.z>layout.statue[1]);
  move('s',20);
  assert.ok(p.z>layout.outerBed+5);
  Object.assign(p,{x:3,z:13,yaw:0});
  move('s',20);
  assert.ok(Math.abs(Math.hypot(p.x,p.z)-layout.outerBed)<.1);
  for(const place of Object.keys(PLACES)){
    go(place);
    assert.equal(floorAt(p.x,p.z),0,place);
  }
  for(const [x,z] of [...layout.cuttings,...layout.islands,...layout.urns,layout.statue]) {
    assert.equal(floorAt(x,z),null);
  }
});

test('every flower and viewing position fits the outer beds, even for one full category',()=>{
  for (const r of [{},{kind:'action'},{pinned:true},{basis:'model_inference'},{kind:'artifact'}]){
    const group=beds(Array(BATCH+1).fill(r));
    assert.equal(group.length,BATCH);
    assert.equal(new Set(group.map(s=>[s.x,s.z].join())).size,BATCH);
    for(const {x,z,eye:[u,h,v]} of group) {
      assert.equal(h,1.64);
      assert.equal(floorAt(u,v),0);
      assert.equal(floorAt(x,z),0);
      assert.ok(Math.hypot(x,z)>layout.innerBed);
    }
  }
});

function checkGeometry(mesh) {
  const {attributes,index}=mesh.geometry;
  assert.ok(attributes.position.count>0);
  for(const a of Object.values(attributes)) assert.ok(a.array.every(Number.isFinite),mesh.name);
  assert.equal(index.count%3,0);
  assert.ok(index.array.every(i=>i<attributes.position.count),mesh.name);
}

test('a full page and both inspection meshes have finite vertices and valid indices',()=>{
  const scene=new Scene();
  assert.equal(plant(scene,null,[]).mesh,null);
  const plot=plant(scene,null,Array.from({length:BATCH},(_,i)=>({id:'sample-'+i})));
  for(const pair of [false,true]) {
    const close=specimen(scene,null,plot.stops[0],pair);
    assert.ok(close.height>0 && close.height<3);
  }
  scene.children.forEach(checkGeometry);
});

test('the embedded Blender export matches the plan and can switch between shadow and camera batches',async()=>{
  const bytes=asset('eden.glb');
  const header=new DataView(bytes);
  assert.equal(header.getUint32(0),0x676c5446);
  assert.equal(header.getUint32(8,true),bytes.byteLength);
  const gltf=JSON.parse(new TextDecoder().decode(new Uint8Array(bytes,20,header.getUint32(12,true))));
  assert.ok(gltf.extensionsUsed.includes('EXT_mesh_gpu_instancing'));
  assert.ok([...gltf.buffers,...(gltf.images??[])].every(item=>!item.uri));
  const scene=await decodeScene(bytes);
  scene.traverse(m=>{ if (m.isMesh) checkGeometry(m); });
  scene.updateMatrixWorld();
  for(const part of ['Mother','Face','Veil','Blossoms','Seal',
    ...['Crown','Mantle','Train'].flatMap(row=>['L','R'].map(side=>'Wing'+row+side))]){
    const mesh=scene.getObjectByName('Marble_'+part);
    assert.ok(mesh?.isMesh && mesh.geometry.attributes.color,part);
    const {x,z}=mesh.getWorldPosition(new Vector3());
    assert.ok(Math.hypot(x-layout.statue[0],z-layout.statue[1])<.001,part);
  }
  const pearl=scene.getObjectByName('Pearl_Heart').getWorldPosition(new Vector3());
  assert.ok(pearl.y>3 && pearl.y<3.6 && Math.abs(pearl.x)<.6 && pearl.z>layout.statue[1]);
  for (const [name,positions] of [
    ['Lime_FlutedShaft',layout.gate.map(x=>[x,layout.crossing]).concat(
      layout.wings.flatMap(x=>layout.bays.filter(z=>z!==layout.crossing).map(z=>[x,z])))],
    ['Lime_Campana',layout.urns],
    ['Lime_Offering',layout.cuttings],
  ]){
    const mesh=scene.getObjectByName(name);
    assert.equal(mesh.count,positions.length);
    for (let i=0;i<mesh.count;i++){
      const m=new Matrix4();
      mesh.getMatrixAt(i,m);
      const {x,z}=new Vector3().setFromMatrixPosition(m);
      assert.ok(positions.some(([a,b])=>Math.hypot(x-a,z-b)<.001),name);
      assert.equal(floorAt(x,z),null);
    }
  }
  const camera=new PerspectiveCamera(58,1.6,.04,80);
  camera.position.set(0,1.64,10.48);
  camera.lookAt(0,2,-3);
  camera.updateMatrixWorld();
  const pick=statuePicker(scene,camera);
  const orb=pearl.project(camera);
  assert.ok(pick(.5,.5));
  assert.ok(pick((orb.x+1)/2,(1-orb.y)/2));
  assert.equal(pick(.09,.77),false);
  camera.position.set(3.5,1.64,10.35);
  camera.lookAt(0,2,-3.35);
  camera.updateMatrixWorld();
  assert.equal(pick(.5,.5),false,'a column hides the statue');
  camera.position.set(0,1.64,10.48);
  camera.lookAt(0,2,-3);
  camera.updateMatrixWorld();
  const view=batches(scene);
  const rose=scene.getObjectByName('Rose_Rambler0');
  const total=rose.count, far=scene.getObjectByName(rose.name+'_LOD');
  view.update(camera);
  const first=[rose.count,far.count];
  assert.ok(first.every(n=>n>0) && rose.count+far.count<total);
  view.update(camera,1,true);
  assert.equal(rose.count,0);
  assert.ok(far.count>=first[0]+first[1] && far.count<=total);
  const grass=scene.getObjectByName('Grove_Meadow');
  view.update(camera,.65,true);
  assert.equal(grass.visible,false);
  view.update(camera,.65);
  assert.ok(grass.visible && grass.count>0);
  assert.ok(grass.geometry.drawRange.count<grass.geometry.index.count);
  assert.equal(grass.geometry.drawRange.count%12,0);
  view.update(camera);
  assert.deepEqual([rose.count,far.count],first);
  assert.equal(grass.geometry.drawRange.count,grass.geometry.index.count);
  view.dispose();
});

test('the irradiance volume covers all beds and supplies distinct directional light',()=>{
  const bytes=asset('sky.bin');
  const {volume,grid}=decodeField(bytes);
  const {data,width,height,depth}=volume.image;
  const [n,layers,step,base]=grid.toArray();
  assert.deepEqual([width,height,depth],[n,n,layers*6]);
  assert.ok((n-1)*step>layout.outerBed*2 && base+(layers-1)*step>6);
  const faces=new Set();
  for(let f=0;f<6;f++){
    const slice=data.subarray(f*n*n*layers*4,(f+1)*n*n*layers*4);
    const red=slice.filter((_,i)=>i%4===0);
    assert.ok(new Set(red).size>32);
    faces.add(red.reduce((a,b)=>a+b,0));
  }
  assert.equal(faces.size,6);
  assert.throws(()=>decodeField(bytes.slice(0,6)),/Invalid Garden/);
  assert.throws(()=>decodeField(bytes.slice(0,-1)),/Invalid Garden/);
  new DataView(bytes).setFloat32(8,0,true);
  assert.throws(()=>decodeField(bytes),/Invalid Garden/);
  volume.dispose();
});

test('the falling petals share a draw, stay on the arcade and release both resources',()=>{
  const scene=new Scene();
  const effect=petalFall(scene,{});
  assert.equal(scene.children.length,1);
  checkGeometry(effect.mesh);
  const {geometry,material}=effect.mesh;
  const seeds=geometry.attributes.seed;
  for (let i=0;i<seeds.count;i++){
    const x=seeds.getX(i), z=seeds.getY(i);
    assert.ok(Math.abs(z-layout.crossing)<.55 || layout.wings.some(u=>Math.abs(u-x)<.41));
  }
  let released=0;
  for(const item of [geometry,material])item.addEventListener('dispose',()=>released++);
  effect.dispose();
  assert.equal(scene.children.length,0);
  assert.equal(released,2);
});
