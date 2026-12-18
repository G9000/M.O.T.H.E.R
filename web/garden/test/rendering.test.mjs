import test from 'node:test';
import assert from 'node:assert/strict';
import { BoxGeometry, InstancedMesh, Matrix4, Mesh, OrthographicCamera, Scene, Vector3 } from 'three';
import { batches } from '../src/eden/batches.js';
import { perch } from '../src/eden/butterfly.js';
import { lighting, LIGHTS } from '../src/eden/lighting.js';
import { plant, portrait } from '../src/eden/memories.js';
import { frameBudget, renderSize } from '../src/eden/quality.js';

test('a guided visit adds petal detail without moving the landing point in the bed',t=>{
  const scene=new Scene();
  t.after(()=>{for(const mesh of scene.children)mesh.geometry.dispose();});
  const plot=plant(scene,null,Array.from({length:16},(_,i)=>({id:'test-'+i})));
  const rose=plot.stops.find(stop=>stop.appearance.form==='rose');
  const close=portrait(scene,null,rose,true);
  assert.deepEqual(close.crowns,rose.crowns);
  const landing=perch(rose.crowns[0]);
  function petals(mesh){
    const {position,uv}=mesh.geometry.attributes;
    let count=0;
    for(let i=0;i<position.count;i++){
      if(uv.getX(i)!==rose.crowns[0].slot || uv.getY(i)!==1)continue;
      assert.ok(position.getY(i)<landing.y);
      count++;
    }
    return count;
  }
  const bed=petals(plot.mesh);
  assert.ok(bed>0 && petals(close.mesh)>bed);
});

test('only foliage in the multisampled scene uses alpha coverage',t=>{
  for(const compact of [false,true]){
    const root=new Scene(), stone=new Mesh(), leaves=new Mesh();
    stone.name='Pearl_Heart';
    stone.userData.surface='Pearl';
    leaves.userData.surface='Leaf';
    root.add(stone,leaves);
    const renderer={capabilities:{maxTextureSize:8192}};
    const light=lighting(renderer,{root,textures:{}},compact);
    t.after(()=>light.dispose());
    assert.equal(stone.material.alphaToCoverage,false);
    assert.equal(leaves.material.alphaToCoverage,!compact);
    assert.equal(leaves.userData.caster.alphaToCoverage,false);
  }
});

test('changing the light turns the shadow camera once and keeps the shafts aligned',t=>{
  const root=new Scene(), pearl=new Mesh();
  pearl.name='Pearl_Heart';
  pearl.userData.surface='Pearl';
  root.add(pearl);
  const renderer={capabilities:{maxTextureSize:4096},setRenderTarget(){},render(){}};
  const light=lighting(renderer,{root,textures:{}},false);
  t.after(()=>light.dispose());
  const {sun,sunClip}=light.uniforms;
  const directions=[];
  for(const [hour,name] of LIGHTS.entries()){
    assert.equal(light.update(0,hour),true,name);
    directions.push(sun.value.clone());
    const transform=sunClip.value.clone();
    assert.ok(Math.abs(sun.value.length()-1)<1e-6 && sun.value.y>0);
    light.bakeShadow({update(camera){
      assert.ok(camera.position.clone().normalize().distanceTo(sun.value)<1e-6);
      const point=new Vector3(3.1,1.8,-2);
      assert.ok(point.clone().project(camera).distanceTo(point.applyMatrix4(transform))<1e-6);
    }},null,{woods:new Scene(),update(){}});
    assert.equal(light.update(18,hour),false,name);
    assert.ok(sunClip.value.equals(transform));
  }
  assert.ok(directions[1].y<directions[0].y);
  assert.ok(directions[2].x*directions[0].x<0);
  assert.equal(light.update(20,0),true);
  assert.deepEqual(sun.value,directions[0]);
});

test('sustained pressure adjusts one tier at a time, with a delay before restoring detail',()=>{
  for(const compact of [false,true]){
    const budget=frameBudget(compact);
    const full=budget.quality;
    const run=(n,dt,moving=true)=>{
      for(let i=0;i<n;i++)budget.update(dt,moving);
      return budget.quality;
    };
    for(let i=0;i<6;i++){
      run(1,.09);
      assert.equal(run(15,.016),full,'isolated hitches do not accumulate');
    }
    const middle=run(7,.04);
    assert.ok(middle<full);
    const low=run(30,.04);
    assert.ok(low<middle);
    assert.equal(run(50,.04),low);
    assert.equal(run(8,.016,false),low,'a pause between steps keeps the buffers');
    assert.equal(run(30,.016),low);
    assert.equal(run(100,.016),middle,'recover during a long walk');
    assert.equal(run(30,.016,false),full);
    assert.equal(run(20,.12,false),full,'idle time does not lower the resting resolution');
  }
});

test('compact high-DPI views use the available pixel budget and every lower tier costs less',()=>{
  for(const compact of [false,true]){
    const budget=frameBudget(compact);
    const size=(w,h,dpr)=>renderSize(w,h,dpr,compact,budget.quality);
    const phone=size(412,844,3);
    assert.ok(phone.width>560);
    const wide=size(3840,2160,2);
    assert.ok(wide.width*wide.height<=(compact?1010000:3000000));
    assert.ok(Math.abs(wide.width/wide.height-16/9)<.003);
    for(let i=0;i<40;i++)budget.update(.05,true);
    assert.ok(size(3840,2160,2).width<wide.width);
    assert.ok(size(412,844,3).width<phone.width);
    assert.deepEqual(size(1,1,1),{width:1,height:1});
  }
});

function positions(mesh) {
  const matrix = new Matrix4();
  const result = [];
  for (let i=0; i<mesh.count; i++) {
    mesh.getMatrixAt(i,matrix);
    result.push(matrix.elements[12]);
  }
  return result.sort((a,b)=>a-b);
}

test('panning keeps unchanged instance slots and uploads only changed matrices',()=>{
  const scene = new Scene();
  const row = new InstancedMesh(new BoxGeometry(.1,.1,.1),undefined,12);
  row.name = 'Lime_Columns';
  for(let i=0;i<12;i++) row.setMatrixAt(i,new Matrix4().makeTranslation(i,0,0));
  scene.add(row);
  const view = batches(scene);
  const camera = new OrthographicCamera(-2.5,2.5,1,-1,.1,30);
  camera.position.set(2,0,4);
  view.update(camera);
  assert.deepEqual(positions(row),[0,1,2,3,4]);
  const buffer = row.instanceMatrix;
  const first = buffer.version;
  buffer.clearUpdateRanges();
  camera.position.x += .1;
  view.update(camera);
  assert.equal(buffer.version,first);
  assert.deepEqual(buffer.updateRanges,[]);
  camera.position.x = 3;
  view.update(camera);
  assert.deepEqual(positions(row),[1,2,3,4,5]);
  assert.ok(buffer.version>first);
  assert.ok(buffer.updateRanges.length>0);
  assert.ok(buffer.updateRanges.every(r=>r.start+r.count<=row.count*16));
  buffer.clearUpdateRanges();
  camera.position.x = 100;
  view.update(camera);
  assert.equal(row.visible,false);
  assert.deepEqual(positions(row),[]);
  camera.position.x = 9;
  view.update(camera);
  assert.deepEqual(positions(row),[7,8,9,10,11]);
  view.dispose();
});

test('near, distant and shadow batches exchange instances without duplicates or stale slots',()=>{
  const scene = new Scene();
  const row = new InstancedMesh(new BoxGeometry(.1,.1,.1),undefined,14);
  row.name = 'Rose_Test';
  row.userData.surface = 'Rose';
  const proxy = new Mesh(row.geometry);
  proxy.name = row.name+'_LOD';
  for(let i=0;i<14;i++) row.setMatrixAt(i,new Matrix4().makeTranslation(i,0,0));
  scene.add(row,proxy);
  const view = batches(scene);
  const far = scene.getObjectByName(proxy.name);
  const camera = new OrthographicCamera(-5.5,5.5,1,-1,.1,50);
  for (const [x,z,shadows] of [[2,4,false],[7,7,false],[4,9,true],[3,6,false],[9,2,false],[7,35,false],[2,4,false]]) {
    camera.position.set(x,0,z);
    view.update(camera,1,shadows);
    const nearIds=[], farIds=[];
    for (let i=0;i<14;i++) {
      const d=Math.hypot(i-x,z);
      if (Math.abs(i-x)>5.5 || (!shadows && d>26)) continue;
      (shadows || d>7.8 ? farIds : nearIds).push(i);
    }
    assert.deepEqual(positions(row),nearIds);
    assert.deepEqual(positions(far),farIds);
    assert.equal(row.visible,!!nearIds.length);
    assert.equal(far.visible,!!farIds.length);
  }
  view.dispose();
});
