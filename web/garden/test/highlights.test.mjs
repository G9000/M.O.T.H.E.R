import test from 'node:test';
import assert from 'node:assert/strict';
import { NullEngine } from '@babylonjs/core/Engines/nullEngine.js';
import { Scene } from '@babylonjs/core/scene.js';
import { entranceZ, floorAt, walker } from '../src/pond/navigation.js';
import { plant } from '../src/pond/memories.js';
import { accent } from '../src/pond/accent.js';
import { markers, visiblePlants, hitPlant, focusPlant, gazePlant } from '../src/pond/sight.js';

const setup=t=>{
  const engine=new NullEngine();
  t.after(()=>engine.dispose());
  return new Scene(engine);
};
const project=([x,y,z])=>({x:250+60*x,y:300-y*68,z:z>0?1.03:.95});
const flower=(x,z)=>({x,y:0,z,center:[x,1,z],partner:[x+.28,.6,z]});
const eye={x:0,y:1.64,z:0};

test('the entrance features only filtered records, preferring pins without inflating the list',t=>{
  const scene=setup(t);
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

test('the initial camera keeps both gold markers inside portrait and landscape layouts',()=>{
  for(const [w,h] of [[1280,720],[390,844],[320,690],[800,900],[1680,1050]]){
    const fov=Math.min(1.38,Math.max(1.04,1.04*(h/w)**.26));
    const z=entranceZ(w/h,fov);
    assert.equal(floorAt(0,z),0);
    const left=w/2-2.11*h/((z-7.84)*2*Math.tan(fov/2));
    assert.ok(left>23,'clear the edge at '+w);
    assert.ok(Math.hypot(z-7.84,1.84)<9);
  }
});

test('only nearby visible tips are tagged and both stems and partners can select the record',()=>{
  const target=flower(.5,-4);
  const visible=visiblePlants([flower(0,2),flower(0,-12),target],eye,project,500,600);
  assert.equal(visible.length,1);
  assert.equal(focusPlant(visible,500,600),target);
  assert.equal(hitPlant(visible,280,259),target);
  assert.equal(hitPlant(visible,306,260),target);
  assert.equal(hitPlant(visible,100,540),null);
  assert.equal(hitPlant(visible,280,390),null);
  assert.equal(focusPlant([],500,600),null);
});

test('nearer labels win collisions and a tree hides a memory behind its trunk',()=>{
  const front=flower(0,-1.5),rear=flower(.9,-3.1);
  const visible=visiblePlants([rear,front],eye,project,500,600);
  assert.deepEqual(markers(visible,500,600,true).map(p=>p.stop),[front]);
  const hidden=visiblePlants([flower(5.6,5)],{x:5.6,z:11},()=>({x:200,y:300,z:.6}),500,600);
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
  const target=flower(.5,-4);
  const visible=visiblePlants([target],eye,project,500,600);
  const [badge]=markers(visible,500,600);
  assert.ok(badge.y<visible[0].y-10);
  assert.equal(hitPlant(visible,visible[0].x,visible[0].y),target);
});

test('hover and selection share one disposable, noninteractive accent',t=>{
  const scene=setup(t);
  const glow=accent(scene),mesh=scene.meshes[0];
  assert.equal(mesh.isPickable,false);
  assert.equal(mesh.isEnabled(),false);
  glow.show(flower(12,9),'hover');
  assert.ok(mesh.isEnabled());
  glow.show(flower(2,4),'selected');
  assert.equal(scene.meshes.length,1);
  assert.ok(Math.abs(mesh.position.x-2)<.28);
  glow.show(null);
  assert.equal(mesh.isEnabled(),false);
  glow.dispose();
  assert.equal(scene.meshes.length,0);
});

test('turn sensitivity, walk speed and analog direction use the same collision rules',()=>{
  const slow=walker(),fast=walker(),forward=new Set(['w']);
  slow.step(.25,forward,{pace:.5});
  fast.step(.25,forward,{pace:1.5});
  assert.ok(Math.abs((11.5-slow.p.z)*3-(11.5-fast.p.z))<.00001);
  slow.step(.25,new Set(['right']),{turn:.5});
  fast.step(.25,new Set(['right']),{turn:1.5});
  assert.ok(Math.abs(fast.p.yaw-3*slow.p.yaw)<.00001);
  const stick=walker();
  stick.step(.55,new Set(),{x:1,y:0});
  stick.step(5,new Set(),{x:0,y:1});
  assert.ok(stick.p.z>6.5);
});
