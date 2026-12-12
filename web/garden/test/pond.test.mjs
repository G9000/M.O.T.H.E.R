import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { NullEngine } from '@babylonjs/core/Engines/nullEngine.js';
import { Scene } from '@babylonjs/core/scene.js';
import { BATCH, PLACES, beds, floorAt, walker } from '../src/pond/navigation.js';
import { bridge } from '../src/pond/bridge.js';
import { lilies } from '../src/pond/lilies.js';
import { plant, specimen } from '../src/pond/memories.js';

test('the walk crosses the full deck both ways and cannot step through a rail or into water',()=>{
  const {p,step,go}=walker();
  const move=(key,seconds)=>step(seconds,new Set([key]));
  assert.equal(p.z,11.5);
  move('w',11.5/2.48);
  assert.ok(Math.abs(p.z)<1e-7);
  assert.equal(floorAt(p.x,p.z),.92);
  move('d',1);
  assert.ok(p.x<1.06 && p.x>1);
  move('w',4);
  assert.ok(p.z<-9.8);
  move('s',8.5);
  assert.ok(p.z>10);
  go('start');
  move('a',1.5);
  move('w',5);
  assert.ok(p.z>6.5);
  for(const place of Object.keys(PLACES)){
    go(place);
    assert.equal(floorAt(p.x,p.z),0,place);
  }
});

test('a full page of any one type has distinct flowers and eye positions on land',()=>{
  for (const r of [{},{kind:'action'},{pinned:true},{basis:'model_inference'},{kind:'artifact'}]){
    const group=beds(Array(BATCH+1).fill(r));
    assert.equal(group.length,BATCH);
    assert.equal(new Set(group.map(s=>[s.x,s.z].join())).size,BATCH);
    for(const {x,z,eye:[u,h,v]} of group) {
      assert.equal(h,1.64);
      assert.equal(floorAt(u,v),0);
      assert.ok(Math.hypot(x/14,z/6.15)>1);
    }
  }
});

test('the bridge, water lilies and memory specimens have finite vertices and valid indices',t=>{
  const engine=new NullEngine(),scene=new Scene(engine);
  t.after(()=>engine.dispose());
  bridge(scene,null);
  lilies(scene,null);
  const empty=plant(scene,null,[]);
  assert.equal(empty.mesh,null);
  const plot=plant(scene,null,Array.from({length:BATCH},(_,i)=>({id:'sample-'+i})));
  for(const pair of [false,true]) {
    const close=specimen(scene,null,plot.stops[0],pair);
    assert.ok(close.height>0 && close.height<3);
  }
  for(const mesh of scene.meshes) {
    assert.ok(mesh.getTotalVertices()>0);
    for(const channel of ['position','normal','color'])assert.ok(mesh.getVerticesData(channel).every(Number.isFinite));
    assert.ok(mesh.getIndices().every(i=>i>=0 && i<mesh.getTotalVertices()));
  }
});

test('the bundled botanical GLBs are self-contained and match the packed mesh reader',()=>{
  const models=new URL('../src/pond/models/',import.meta.url);
  const files=readdirSync(models).filter(f=>f.endsWith('.glb'));
  assert.equal(files.length,8);
  for(const f of files) {
    const file=readFileSync(new URL(f,models));
    assert.equal(file.toString('ascii',0,4),'glTF');
    assert.equal(file.readUInt32LE(4),2);
    assert.equal(file.readUInt32LE(8),file.length);
    const end=20+file.readUInt32LE(12);
    const model=JSON.parse(file.toString('utf8',20,end));
    assert.equal(file.toString('ascii',end+4,end+7),'BIN');
    assert.equal(model.buffers.length,1);
    assert.equal(model.buffers[0].uri,undefined);
    assert.equal(model.buffers[0].byteLength,file.length-end-8);
    assert.equal(model.images[0].mimeType,'image/webp');
    const image=end+8+model.bufferViews[model.images[0].bufferView].byteOffset;
    assert.equal(file.toString('ascii',image+8,image+12),'WEBP');
    for(const {primitives:[p]} of model.meshes){
      const count=model.accessors[p.attributes.POSITION].count;
      for(const key of ['POSITION','NORMAL','TEXCOORD_0']){
        const a=model.accessors[p.attributes[key]],view=model.bufferViews[a.bufferView];
        assert.equal(a.componentType,5126);
        assert.equal(a.count,count);
        assert.equal(view.byteLength,count*(key==='TEXCOORD_0'?8:12));
        assert.equal(a.byteOffset,0);
      }
      const idx=model.accessors[p.indices];
      assert.equal(idx.componentType,5123);
      assert.equal(idx.count%3,0);
      const offset=file.byteOffset+end+8+model.bufferViews[idx.bufferView].byteOffset;
      assert.ok(new Uint16Array(file.buffer,offset,idx.count).every(i=>i<count));
    }
  }
});
