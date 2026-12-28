import test from 'node:test';
import assert from 'node:assert/strict';
import { BoxGeometry, BufferAttribute, BufferGeometry, InstancedMesh, Matrix4, Mesh, OrthographicCamera, PerspectiveCamera, Scene, Vector3 } from 'three';
import { batches } from '../src/eden/batches.js';
import { perch } from '../src/eden/butterfly.js';
import { landscape } from '../src/eden/landscape.js';
import { lighting, LIGHTS } from '../src/eden/lighting.js';
import { plant, portrait } from '../src/eden/memories.js';
import { frameBudget, gpuTimer, renderSize } from '../src/eden/quality.js';
import { sprigs } from '../src/eden/canopy.js';
import { groundTile, shapeTile, turfOn } from '../src/eden/terrain.js';
import { pathDistance, TILE } from '../src/eden/trails.js';
import { turf, wildflowers } from '../src/eden/wildflowers.js';

function terrain(t) {
  const source=new Mesh(new BoxGeometry()),camera=new PerspectiveCamera(60,1,.035,82);
  const garden={textures:{},root:{getObjectByName:()=>source}};
  const land=landscape(garden,{patchRange:{value:23}},true);
  t.after(()=>{land.dispose();source.geometry.dispose();source.material.dispose();});
  function move(x,z) {
    land.move(x,z);
    camera.position.set(x,1.64,z).sub(land.origin);
    land.update(camera,1);
  }
  return {land,camera,move};
}

test('opening the walk and jumping across the map defer the outer ring, nearest patch first',t=>{
  const {land,move}=terrain(t);
  for(const x of [0,100*TILE,-100*TILE]){
    const i=x/TILE;
    move(x+6,0);
    assert.equal(land.ground.children.length,x===0?25:26);
    assert.equal(land.needsFrame,x!==0);
    for(let u=-3;u<=3;u++)for(let v=-3;v<=3;v++)
      assert.equal(land.raised(i+u,v),Math.max(Math.abs(u),Math.abs(v))<3);
    move(x+6,0);
    assert.ok(land.raised(i+3,0));
    assert.equal(land.ground.children.length,26);
  }
  for(let expected=27;expected<=49;expected++){
    move(-100*TILE+6,0);
    assert.equal(land.ground.children.length,expected);
  }
  assert.equal(land.pending,false);
  assert.equal(land.needsFrame,false);
  assert.equal(land.raised(103,0),false);
});

test('streaming hidden terrain at the entrance leaves the visible instances untouched',t=>{
  const {land,move}=terrain(t);
  move(0,10.5);
  const versions=()=>land.woods.children.map(mesh=>mesh.instanceMatrix.version);
  const initial=versions();
  assert.ok(initial.some(version=>version>0));
  assert.equal(land.pending,true);
  for(let n=0;n<24;n++){
    assert.equal(land.needsFrame,false);
    move(0,10.5);
    assert.deepEqual(versions(),initial);
  }
  assert.equal(land.pending,false);
});

test('ordinary desktop turf starts at half density and returns there after a rich view',t=>{
  const {land,camera,move}=terrain(t);
  move(0,48);
  const turf=land.woods.children.filter(mesh=>mesh.name.startsWith('Turf'));
  assert.equal(turf.length,2);
  function checkDensity(rich) {
    for(const {geometry} of turf)
      assert.equal(geometry.drawRange.count,rich ? Infinity : geometry.index.count/2);
  }
  checkDensity(false);
  land.update(camera,1.4);
  checkDensity(true);
  land.update(camera,1);
  checkDensity(false);
});

test('the richest level is earned by measured GPU time and given up under pressure',()=>{
  const budget=frameBudget(false);
  const run=(n,cost,dt=.016,moving=false)=>{for(let i=0;i<n;i++)budget.update(dt,moving,cost);return budget.quality;};
  assert.equal(run(500),1,'no reading, no promotion');
  assert.equal(run(500,6),1,'a busy GPU stays put');
  for(let i=0;i<20;i++){run(15,2);run(1,6);}
  assert.equal(budget.quality,1,'a few quick frames are not enough');
  assert.ok(run(40,2)>1);
  assert.equal(budget.rich,true);
  assert.ok(run(200,8)>1,'work under the limit is fine');
  assert.equal(run(60,15),1);
  assert.equal(budget.rich,false);
  assert.ok(run(60,2)>1,'one more chance');
  assert.equal(run(30,2,.04,true)<=1,true,'long frames count too');
  run(200,undefined);
  assert.equal(run(500,1),1,'then settle for the visit');
  const touch=frameBudget(true),full=touch.quality;
  for(let i=0;i<500;i++)touch.update(.016,false,.5);
  assert.equal(touch.quality,full);
});

test('a rich view draws at least one pixel per screen pixel within its memory budget',()=>{
  for(const [w,h,dpr] of [[1366,850,1],[2560,1440,1],[3840,2160,1],[1512,945,2]]){
    const {width,height}=renderSize(w,h,dpr,false,1.4),plain=renderSize(w,h,dpr,false,1);
    assert.ok(width>=w*.999 && height>=h*.998,w+'x'+h);
    assert.ok(width*height<=8_300_000);
    assert.ok(width>plain.width);
  }
});

test('GPU timings use one query at a time and a fresh extension after a reset',()=>{
  let ready=false,open=0,made=0,context=1;
  const gl={QUERY_RESULT_AVAILABLE:1,QUERY_RESULT:2,getExtension:()=>({TIME_ELAPSED_EXT:context,GPU_DISJOINT_EXT:9}),
    createQuery:()=>({id:++made}),beginQuery(target){assert.equal(target,context);open++;},endQuery(target){assert.equal(target,context);open--;},
    getQueryParameter:(_q,name)=>name===1 ? ready : 2.5e6,getParameter:()=>false,deleteQuery(){}};
  const timer=gpuTimer(gl);
  timer.begin();
  assert.equal(timer.read(),undefined,'still open');
  timer.end();
  timer.begin();
  assert.equal(made,1);
  assert.equal(timer.read(),undefined);
  ready=true;
  assert.equal(timer.read(),2.5);
  timer.reset();
  context=2;
  timer.begin();
  timer.end();
  assert.deepEqual([made,open],[2,0]);
  const silent=gpuTimer({getExtension:()=>null});
  silent.begin();
  silent.end();
  silent.reset();
  silent.begin();
  assert.equal(silent.read(),undefined);
});

test('a crown leaf becomes one sprig on half the triangles, in its own place and colour',()=>{
  const source=new BufferGeometry();
  // Stem, right, right shoulder, tip, left shoulder, left.
  const leaf=[-.043,0,0, 0,0,-.05, .062,0,-.034, .1,0,0, .055,0,.036, 0,0,.05];
  source.setAttribute('position',new BufferAttribute(new Float32Array([...leaf,...leaf.map((v,i)=>i%3===1 ? v+1 : v)]),3));
  source.setAttribute('color',new BufferAttribute(new Float32Array(36).map((_,i)=>i<18 ? .2 : .7),3));
  const made=sprigs(source),{position,normal,uv,color}=made.attributes;
  assert.deepEqual([position.count,made.index.count],[8,12]);
  for(let i=0;i<8;i++){
    assert.ok(Math.abs(position.getY(i)-(i<4 ? 0 : 1))<1e-6);
    assert.ok(Math.abs(Math.hypot(normal.getX(i),normal.getY(i),normal.getZ(i))-1)<1e-5 && normal.getY(i)>0);
    assert.ok(Math.abs(color.getX(i)-(i<4 ? .2 : .7))<1e-6);
  }
  assert.ok(position.getX(0)<-.043 && position.getX(2)>.1);
  assert.deepEqual(Array.from(uv.array).slice(0,8),[0,0,0,1,1,0,1,1]);
  source.dispose();
  made.dispose();
});

test('turf keeps to the drawn ground, clear of paths and water',()=>{
  const tile=groundTile(null);
  let total=0;
  for(const [i,j] of [[1,3],[2,2],[0,2],[5,-4]]){
    shapeTile(tile,i,j);
    const items=turfOn(tile,i,j);
    assert.deepEqual(items,turfOn(tile,i,j));
    total+=items.length;
    for(const {x,z,size} of items){
      assert.ok(Math.abs(x-i*TILE)<=TILE/2 && Math.abs(z-j*TILE)<=TILE/2);
      assert.ok(pathDistance(x,z)>1.1,'a blade in the middle of the path');
      assert.ok(size>=.3 && size<1.4);
      assert.ok(Math.hypot(x,z)>=17.6);
    }
  }
  assert.ok(total>400);
  tile.geometry.dispose();
});

test('close flowers and turf keep the outline of their distant versions',()=>{
  const pairs=[0,1,2,3].map(kind=>[wildflowers(kind),wildflowers(kind,true)]);
  pairs.push([turf(),turf(true)]);
  for(const [far,near] of pairs){
    for(const geometry of [far,near]){
      geometry.computeBoundingBox();
      assert.ok(geometry.attributes.position.array.every(Number.isFinite));
      assert.ok(geometry.attributes.normal.array.every(Number.isFinite));
      assert.ok(geometry.index.array.every(k=>k<geometry.attributes.position.count));
    }
    assert.ok(near.index.count>far.index.count);
    assert.ok(far.boundingBox.min.distanceTo(near.boundingBox.min)<.08);
    assert.ok(far.boundingBox.max.distanceTo(near.boundingBox.max)<.08);
  }
  for(const geometry of pairs.flat())geometry.dispose();
});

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
