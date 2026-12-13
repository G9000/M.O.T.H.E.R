import test from 'node:test';
import assert from 'node:assert/strict';
import { Scene, PerspectiveCamera, Vector3 } from 'three';
import { PLACES, entrance, floorAt, locationName, walker } from '../src/eden/navigation.js';
import { plant } from '../src/eden/memories.js';
import { markers, markerWidth, visiblePlants, hitPlant, focusPlant, gazePlant } from '../src/eden/sight.js';

const project=([x,y,z])=>({x:250+60*x,y:300-y*68,z:z>0?1.03:.95});
const flower=(x,z)=>({x,y:0,z,center:[x,1,z],partner:[x+.28,.6,z]});
const eye={x:0,y:1.64,z:0};

test('the entrance features only filtered records, preferring pins without inflating the list',()=>{
  const scene=new Scene();
  const a={id:'a'},b={id:'b'},c={id:'c',pinned:true};
  const {stops,cuttings}=plant(scene,null,[a,b,c]);
  assert.deepEqual(stops.map(s=>s.record),[a,b,c]);
  assert.deepEqual(cuttings.map(s=>s.record),[c,a]);
  for(const s of cuttings) {
    assert.equal(s.appearance.seed,stops.find(f=>f.record===s.record).appearance.seed);
    assert.equal(floorAt(s.eye[0],s.eye[2]),0);
  }
  assert.deepEqual(plant(scene,null,[b]).cuttings.map(s=>s.record),[b]);
  assert.deepEqual(plant(scene,null,[]).cuttings,[]);
});

test('the entrance keeps both names and their tips separate on phones and desktops',()=>{
  for(const [w,h] of [[1280,720],[390,844],[320,690],[800,900],[1680,1050]]){
    const aspect=w/h, {x,z,yaw,pitch}=entrance(aspect);
    const fov=Math.min(1.39,Math.max(1.006,1.006*(h/w)**.26));
    assert.equal(floorAt(x,z),0);
    const camera=new PerspectiveCamera(fov*180/Math.PI,aspect,.04,80);
    camera.position.set(x,1.64,z);
    camera.lookAt(x+Math.sin(yaw),1.64+Math.tan(pitch),z-Math.cos(yaw));
    camera.updateMatrixWorld();
    const project=xyz=>{
      const p=new Vector3(...xyz).project(camera);
      return {x:(1+p.x)*w/2,y:(1-p.y)*h/2,z:p.z};
    };
    const {cuttings}=plant(new Scene(),null,[{id:'a'},{id:'b'}]);
    const visible=visiblePlants(cuttings,camera.position,project,w,h);
    assert.equal(markers(visible,w,h).length,2,'clear the edges at '+w);
    const names=markers(visible,w,h,true);
    const width=markerWidth(w,true);
    assert.equal(names.length,2,'both titles at '+w);
    assert.ok(Math.abs(names[0].left-names[1].left)>=width+8);
    for (const name of names) {
      assert.ok(name.left-width/2>=0 && name.left+width/2<=w);
      assert.equal(name.x,visible.find(tip=>tip.stop===name.stop).x);
      assert.ok(name.y-name.thread>60 && name.y<h);
      if (w<650 && h>w) assert.ok(name.y-name.thread<=h*.4, 'labels leave the statue clear');
    }
  }
});

test('the location button follows the path and each bed',()=>{
  assert.equal(locationName({x:0,z:12}),'Garden entrance');
  assert.equal(locationName({x:0,z:3}),'Rose arcade');
  assert.equal(locationName({x:0,z:-3}),'Statue court');
  for(const {name,angle} of Object.values(PLACES))
    assert.equal(locationName({x:12*Math.sin(angle),z:12*Math.cos(angle)}),name);
});

test('only nearby visible tips are tagged and both stems and partners can select the record',()=>{
  const target=flower(.5,-1.94);
  const visible=visiblePlants([flower(0,2),flower(0,-12),target],eye,project,500,600);
  assert.equal(visible.length,1);
  assert.equal(focusPlant(visible,500,600),target);
  assert.equal(hitPlant(visible,280,259),target);
  assert.equal(hitPlant(visible,306,260),target);
  assert.equal(hitPlant(visible,100,540),null);
  assert.equal(hitPlant(visible,280,390),null);
  assert.equal(focusPlant([],500,600),null);
});

test('nearer labels win collisions and a column hides a memory behind its shaft',()=>{
  const front=flower(0,-1.5),rear=flower(.9,-3.1);
  const visible=visiblePlants([rear,front],eye,project,500,600);
  assert.deepEqual(markers(visible,500,600,true).map(p=>p.stop),[front]);
  assert.deepEqual(markers(visible,500,600,true,rear).map(p=>p.stop),[rear]);
  const hidden=visiblePlants([flower(5.25,5)],{x:5.25,z:11},()=>({x:200,y:300,z:.6}),500,600);
  assert.deepEqual(hidden,[]);
  assert.equal(markers(Array.from({length:20},(_,i)=>({x:120+i*100,y:310})),2200,700).length,6);
});

test('gaze catches either bloom, holds across small turns and releases on empty ground',()=>{
  const at=(stop,x,y,distance=3)=>({stop,radius:22,distance,tips:[{x,y},{x:x+32,y:y+6}]});
  const left=at('left',218,294),right=at('right',253,300);
  assert.equal(gazePlant([left,right],500,600),'left');
  assert.equal(gazePlant([left,right],500,600,'right'),'right');
  assert.equal(gazePlant([at('right',310,300)],500,600),null);
  assert.equal(gazePlant([at('right',310,300)],500,600,'right'),'right');
  assert.equal(gazePlant([at('right',318,300)],500,600,'right'),null);
  assert.equal(gazePlant([at('left',70,300),at('right',430,300)],500,600),null);
  assert.equal(gazePlant([],500,600,'left'),null);
  assert.equal(gazePlant([at('far',250,300,8),at('near',250,300,1)],500,600),'near');
});

test('marker threads move above the head without changing petal hit targets',()=>{
  const target=flower(.5,-1.94);
  const visible=visiblePlants([target],eye,project,500,600);
  const [badge]=markers(visible,500,600);
  assert.ok(badge.y<visible[0].y-10);
  assert.equal(hitPlant(visible,visible[0].x,visible[0].y),target);
});

test('turn sensitivity, walk speed and analog direction use the same collision rules',()=>{
  const slow=walker(),fast=walker(),forward=new Set(['w']);
  const {z,yaw}=slow.p;
  slow.step(.25,forward,{pace:.5});
  fast.step(.25,forward,{pace:1.5});
  assert.ok(Math.abs((z-slow.p.z)*3-(z-fast.p.z))<.00001);
  slow.step(.25,new Set(['right']),{turn:.5});
  fast.step(.25,new Set(['right']),{turn:1.5});
  assert.ok(Math.abs(fast.p.yaw-yaw-3*(slow.p.yaw-yaw))<.00001);
  const stick=walker();
  stick.step(.76,new Set(),{x:1,y:0});
  stick.step(5,new Set(),{x:0,y:1});
  assert.ok(stick.p.z>6.5);
});
