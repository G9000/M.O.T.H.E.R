import test from 'node:test';
import assert from 'node:assert/strict';
import { gunzipSync } from 'node:zlib';
import { readFileSync } from 'node:fs';
import { PerspectiveCamera, Raycaster, UnsignedByteType, Vector3 } from 'three';
import { decodeScene } from '../src/eden/model.js';
import { batches } from '../src/eden/batches.js';
import { openGates } from '../src/eden/gates.js';
import { landscape } from '../src/eden/landscape.js';
import { lighting } from '../src/eden/lighting.js';
import { elevation, features, lane, pathDistance, strollFrom, TILE, viewpoint, vistas } from '../src/eden/trails.js';
import { poolMirror } from '../src/eden/terrain.js';
import { floorAt, locationName, walkable } from '../src/eden/navigation.js';
import { groundPoint, route } from '../src/eden/route.js';

test('the four passages lead both ways through the original railing',()=>{
  for(const [dx,dz] of [[1,0],[0,1],[-1,0],[0,-1]]){
    const start={x:dx*12,z:dz*12},end={x:dx*21,z:dz*21};
    assert.deepEqual(route(start,end),[end]);
    assert.deepEqual(route(end,start),[start]);
    assert.equal(locationName({x:16*dx,z:16*dz}),'Rose gates');
    assert.equal(floorAt(16*dx+dz*2,16*dz+dx*2),null);
    const advance=strollFrom({...start,yaw:Math.atan2(dx,-dz)});
    const next=advance(1);
    assert.ok(dx*next.x+dz*next.z>12.9);
  }
});

test('every scenic shortcut is on land and reconnects to a path without crossing water',()=>{
  for(const [i,name] of vistas.entries()){
    const p=viewpoint(i);
    assert.equal(locationName(p),name);
    assert.ok(walkable(p.x,p.z));
    const advance=strollFrom(p);
    const start=advance(0);
    if(pathDistance(p.x,p.z)>.045)assert.ok(route(p,start).length);
    assert.ok(walkable(start.x,start.z));
    const next=advance(8);
    assert.ok(walkable(next.x,next.z));
  }
  const resume=strollFrom({x:0,z:13.1,yaw:Math.PI})(0);
  assert.equal(resume.z,13.1);
});

test('the lily pool uses a separate reflected camera only in view and at higher detail',t=>{
  const mirror=poolMirror(UnsignedByteType);
  t.after(()=>mirror.dispose());
  const view=new PerspectiveCamera(60,1,.035,82);
  view.position.set(16,1,41.5);
  const land={woods:{},origin:new Vector3()};
  let renders=0,alpha=1,target=null;
  const renderer={
    getClearAlpha(){return alpha;},
    setClearAlpha(v){alpha=v;},
    setRenderTarget(v){target=v;},
    render(woods,camera){
      renders++;
      assert.equal(woods,land.woods);
      assert.notEqual(camera,view);
      assert.equal(alpha,0);
      assert.equal(target.texture,mirror.uniforms.reflectionMap.value);
      const level=mirror.uniforms.reflecting.value.y;
      assert.ok(Math.abs((view.position.y+camera.position.y)*.5-level)<1e-7);
      assert.ok(camera.layers.isEnabled(1) && !camera.layers.isEnabled(0));
    },
  };
  view.updateMatrixWorld();
  mirror.update(renderer,view,land,1);
  assert.equal(renders,0);
  view.lookAt(16,-1,48);
  view.updateMatrixWorld();
  mirror.update(renderer,view,land,.44);
  assert.equal(renders,0);
  mirror.update(renderer,view,land,1);
  assert.equal(renders,1);
  assert.equal(alpha,1);
  assert.equal(target,null);
  assert.deepEqual(view.position.toArray(),[16,1,41.5]);
  assert.equal(view.layers.mask,1);
});

test('a long stroll always has a floor, even at a crossing or above a distant valley',()=>{
  for(const sign of [1,-1])for(const alongZ of [true,false]){
    const advance=strollFrom({x:alongZ ? 0 : sign*17,z:alongZ ? sign*17 : 0,yaw:0});
    let prev=advance(0);
    for(let i=0;i<12000;i++){
      const point=advance(.36);
      const distance=Math.hypot(point.x-prev.x,point.z-prev.z);
      assert.ok(distance>.33 && distance<.39);
      assert.ok(pathDistance(point.x,point.z)<1e-8);
      assert.ok(walkable(point.x,point.z),JSON.stringify(point));
      assert.ok(Math.abs(elevation(point.x,point.z)-elevation(prev.x,prev.z))<.19);
      prev=point;
    }
    assert.ok(sign*(alongZ ? prev.z : prev.x)>3800);
  }
  const first=strollFrom({x:0,z:11,yaw:0})(8);
  assert.ok(first.z>18 && walkable(first.x,first.z));
  const branch=strollFrom({x:27,z:lane(27,1),yaw:-Math.PI/2});
  assert.ok(branch(1).x<27);
});

test('water and trunks obstruct travel, while the same plants return after leaving the area',()=>{
  const saved=features(1,3);
  assert.equal(locationName({x:16,z:48}),'Lily pool');
  assert.ok(saved.pond && !walkable(16,48));
  const from={x:7,z:48},to={x:25,z:48};
  const detour=route(from,to);
  assert.ok(detour.length>1);
  let start=from;
  for(const point of detour){
    for(let i=0;i<=100;i++){
      const f=i/100;
      assert.ok(walkable(start.x+(point.x-start.x)*f,start.z+(point.z-start.z)*f));
    }
    start=point;
  }
  assert.deepEqual(start,to);
  assert.deepEqual(route(from,{x:16,z:48}),[]);
  assert.deepEqual(route(from,{x:1e9,z:1e9}),[]);
  let checked=0;
  for(let i=4;i<204;i++){
    const tile=features(i,5);
    for(const tree of tile.trees){
      assert.equal(floorAt(tree.x,tree.z),null);
      checked++;
    }
    for(const post of tile.arch?.posts??[])assert.equal(floorAt(post.x,post.z),null);
  }
  assert.ok(checked>100);
  assert.notEqual(features(1,3),saved);
  assert.deepEqual(features(1,3),saved);
});

test('picking a path intersects the sloping ground at the actual camera height',()=>{
  const p={x:lane(1000),z:1000,yaw:0,pitch:-.52};
  const point=groundPoint(p,.5,.5,1,1.6);
  assert.ok(point && point.z<p.z);
  const ground=floorAt(p.x,p.z)+1.64+(p.z-point.z)*Math.tan(p.pitch);
  assert.ok(Math.abs(floorAt(point.x,point.z)-ground)<.0001);
  assert.ok(route(p,point).length);
});

test('the live scene reuses its ground tiles, joins edges and keeps distant coordinates local',async t=>{
  const data=gunzipSync(readFileSync(new URL('../src/eden/art/eden.glb.gz',import.meta.url)));
  const root=await decodeScene(data.buffer.slice(data.byteOffset,data.byteOffset+data.byteLength));
  root.updateMatrixWorld();
  openGates(root);
  const stone=[];
  root.traverse(o=>{if(o.name.startsWith('Lime_'))stone.push(o);});
  assert.ok(stone.length);
  for(const [x,z] of [[1,0],[0,1],[-1,0],[0,-1]]){
    const ray=new Raycaster(new Vector3(x*12,.55,z*12),new Vector3(x,0,z),0,7);
    assert.equal(ray.intersectObjects(stone).length,0);
  }
  const view=batches(root);
  const renderer={capabilities:{maxTextureSize:2048},setRenderTarget(){},render(){}};
  const garden={root,textures:{}},light=lighting(renderer,garden,true);
  const land=landscape(garden,light.uniforms);
  t.after(()=>{land.dispose();light.dispose();view.dispose();});
  const camera=new PerspectiveCamera(60,1,.035,82);
  const move=(x,z)=>{
    assert.equal(land.move(x,z),true);
    // Everything short of the misty outer ring is there at once. The rest follows a tile per call.
    const i=Math.round(x/TILE),j=Math.round(z/TILE);
    for(let u=i-2;u<=i+2;u++)for(let v=j-2;v<=j+2;v++)assert.ok(land.raised(u,v),u+','+v);
    let steps=0;
    while(land.pending){assert.equal(land.move(x,z),true);steps++;}
    assert.ok(steps<=24);
    for(let u=i-3;u<=i+3;u++)for(let v=j-3;v<=j+3;v++)assert.ok(land.raised(u,v),u+','+v);
    camera.position.set(x,1.64,z).sub(land.origin);
    camera.updateMatrixWorld();
    if(light.update(0,0,camera.position))light.bakeShadow(view,null,land);
    land.update(camera,1);
    assert.ok(land.woods.children.some(m=>m.visible));
    assert.ok(land.woods.children.every(m=>m.count<=m.instanceMatrix.count));
    assert.ok(land.ground.children.every(m=>m.position.distanceTo(camera.position)<80));
    assert.ok(Math.max(Math.abs(camera.position.x),Math.abs(camera.position.z))<270);
  };
  move(0,0);
  const tiles=new Set(land.ground.children);
  assert.equal(tiles.size,49);
  const tile=(i,j)=>land.ground.children.find(m=>m.position.x===TILE*i && m.position.z===TILE*j);
  for(const [a,b] of [[tile(0,3),tile(1,3)],[tile(1,3),tile(2,3)]]){
    const left=a.geometry.attributes,right=b.geometry.attributes;
    const n=Math.sqrt(left.position.count);
    for(let row=0;row<n;row++){
      const k=row*n+n-1,l=row*n;
      assert.equal(left.position.getY(k),right.position.getY(l));
      assert.equal(left.uv.getX(k),right.uv.getX(l));
      assert.equal(left.uv.getY(k),right.uv.getY(l));
    }
  }
  assert.equal(land.move(.1,.1),false);
  for(const [x,z] of [[0,16],[252,-256],[514,-516],[1e7,-1e7],[-76000,67200],[0,0]]){
    move(x,z);
    assert.deepEqual(new Set(land.ground.children),tiles);
    assert.ok(land.woods.children.length<40);
    assert.equal(light.update(2,0,camera.position),false);
  }
});
