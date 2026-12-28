import { BufferAttribute, DynamicDrawUsage, Frustum, Group, InstancedBufferAttribute, InstancedMesh, Matrix4, Sphere, Vector3 } from 'three';
import { originAt, TILE } from './trails.js';
import { groundMaterial, groundTile, shapeTile, turfOn } from './terrain.js';
import { grove } from './grove.js';
import { lilyPads, turf, wildflowers } from './wildflowers.js';

const radius=3;
const near=name=>name.startsWith('Flowers') || name.startsWith('Turf') || name==='Grove_Meadow' || name==='Fern_Bracken' || name==='Grass_Sedge';
// Within this distance flowers have rounded petals and turf its full count of blades.
const CLOSE=6.8;

/** Lay out one tile's plants as matrices from its own centre, ready to copy into a draw list. */
function layOut(items,cx,cz) {
  const names=new Map();
  for(const item of items){
    if(!names.has(item.name))names.set(item.name,[]);
    names.get(item.name).push(item);
  }
  return [...names].map(([name,list])=>{
    const matrices=new Float32Array(list.length*16),tints=list[0].tint ? new Float32Array(list.length*3) : null;
    for(const [i,{x,y,z,yaw,size,depth,tint}] of list.entries()){
      const c=Math.cos(yaw),s=Math.sin(yaw);
      matrices.set([c*size,0,-s*size,0, 0,size,0,0, s*depth,0,c*depth,0, x-cx,y,z-cz,1],i*16);
      if(tints && tint)tints.set(tint,i*3);
    }
    return {name,count:list.length,matrices,tints,near:near(name)};
  });
}

export function landscape(garden,uniforms,fine=false) {
  const ground=new Group(),woods=new Group(),origin=new Vector3();
  const fields=new Map(),groups=new Map(),special=new Map();
  const material=groundMaterial(garden.textures,uniforms,fine);
  for(let i=0;i<4;i++){
    special.set('Flowers'+i,wildflowers(i));
    if(fine)special.set('Flowers'+i+'_Near',wildflowers(i,true));
  }
  special.set('Pads',lilyPads());
  if(fine){
    special.set('Turf',turf());
    special.set('Turf_Near',turf(true));
  }
  const clip=new Matrix4(),frustum=new Frustum(),sphere=new Sphere();
  const lastView=new Vector3(Infinity,0,Infinity);
  let col=Infinity,row=Infinity,recentered=false;
  let detail=0,inCourt=false;
  const pool=[],waiting=[];

  function settle(field) {
    field.tile.position.set(field.i*TILE-origin.x,0,field.j*TILE-origin.z);
  }
  function raise(u,v) {
    const tile=pool.pop() || groundTile(material);
    if(!tile.parent)ground.add(tile);
    shapeTile(tile,u,v);
    const items=grove(u,v);
    if(fine)items.push(...turfOn(tile,u,v));
    const field={i:u,j:v,tile,level:0,plants:layOut(items,u*TILE,v*TILE)};
    fields.set(u+','+v,field);
    settle(field);
  }
  // The outermost ring is lost in mist. Raise it a tile at a time to keep the walk even.
  function move(x,z){
    const i=Math.round(x/TILE),j=Math.round(z/TILE);
    if(i===col && j===row){
      const next=waiting.pop();
      if(!next)return false;
      raise(...next);
      return true;
    }
    col=i;
    row=j;
    recentered=true;
    origin.set(originAt(i*TILE),0,originAt(j*TILE));
    waiting.length=0;
    for(const [key,field] of fields){
      if(Math.abs(field.i-i)>radius || Math.abs(field.j-j)>radius){
        fields.delete(key);
        field.tile.visible=false;
        pool.push(field.tile);
      }else settle(field);
    }
    for(let u=i-radius;u<=i+radius;u++)for(let v=j-radius;v<=j+radius;v++){
      if(fields.has(u+','+v))continue;
      if(Math.max(Math.abs(u-i),Math.abs(v-j))<radius)raise(u,v);
      else waiting.push([u,v]);
    }
    const distance=([u,v])=>(u*TILE-x)**2+(v*TILE-z)**2;
    waiting.sort((a,b)=>distance(b)-distance(a));
    return true;
  }
  function allocate(name,count) {
    const source=garden.root.getObjectByName(special.has(name)?'Grove_Meadow':name);
    const capacity=2**Math.ceil(Math.log2(Math.max(4,count)));
    const geometry=special.get(name) || source.geometry;
    if(near(name) && !geometry.hasAttribute('groundCover')){
      geometry.setAttribute('groundCover',new BufferAttribute(new Uint8Array(geometry.attributes.position.count).fill(1),1));
    }
    const mesh=new InstancedMesh(geometry,source.material,capacity);
    mesh.name=name;
    mesh.userData.surface=source.userData.surface;
    mesh.userData.caster=source.userData.caster;
    if(name.startsWith('Grove_Crown') || name.startsWith('Wood_') || name.startsWith('Lime_'))mesh.layers.enable(1);
    mesh.frustumCulled=false;
    mesh.instanceMatrix.setUsage(DynamicDrawUsage);
    if(name.startsWith('Grove_Crown')){
      mesh.instanceColor=new InstancedBufferAttribute(new Float32Array(3*capacity),3).setUsage(DynamicDrawUsage);
    }
    woods.add(mesh);
    return mesh;
  }
  function reserve(name,count) {
    let group=groups.get(name);
    if(!group)groups.set(name,group={mesh:null,room:0,count:0});
    group.room+=count;
  }
  function add(group,plant,i,p) {
    const {array}=group.mesh.instanceMatrix,to=group.count*16,from=i*16;
    for(let k=0;k<16;k++)array[to+k]=plant.matrices[from+k];
    array[to+12]+=p.x;
    array[to+14]+=p.z;
    if(plant.tints)for(let k=0;k<3;k++)group.mesh.instanceColor.array[group.count*3+k]=plant.tints[i*3+k];
    group.count++;
  }
  // Repack visible patches only when a tile enters or leaves the view or changes detail.
  function update(camera,quality,shadow=false) {
    camera.updateMatrixWorld();
    frustum.setFromProjectionMatrix(clip.multiplyMatrices(camera.projectionMatrix,camera.matrixWorldInverse));
    const {x,z}=camera.position,back=camera.matrixWorld.elements;
    const court=!shadow && x*x+z*z<12**2 && (x*x+z*z<64 || x*back[8]+z*back[10]>0);
    const range=23*quality,limit=13+range,nearby=(CLOSE*quality)**2;
    let changed=recentered || (!shadow && !court && camera.position.distanceToSquared(lastView)>4);
    recentered=false;
    if(!shadow)inCourt=court;
    if(!shadow && quality!==detail){
      changed=true;
      detail=quality;
      uniforms.patchRange.value=range;
      // Blades are scattered in drawing order, so part of the list is a thinner lawn.
      for(const name of ['Turf','Turf_Near']){
        const blades=special.get(name);
        blades?.setDrawRange(0,quality>1 ? Infinity : 9*Math.ceil(blades.index.count/9*.5*quality));
      }
    }
    for(const field of fields.values()){
      const p=field.tile.position;
      sphere.center.set(p.x,4,p.z);
      sphere.radius=17;
      const d2=(p.x-camera.position.x)**2+(p.z-camera.position.z)**2;
      if(!shadow)field.tile.visible=!court || d2<25**2;
      const level=!frustum.intersectsSphere(sphere) || (court && d2>26**2) ? 0 :
        shadow ? 3 : court ? 4 : d2>54**2 ? 0 : d2<limit*limit ? 2 : 1;
      if(field.level===level)continue;
      changed=true;
      field.level=level;
    }
    if(!changed)return;
    if(!shadow)lastView.copy(camera.position);
    for(const group of groups.values())group.room=group.count=0;
    for(const {plants,level} of fields.values()){
      if(!level)continue;
      for(const plant of plants){
        if(plant.near && level!==2)continue;
        reserve(plant.name,plant.count);
        if(special.has(plant.name+'_Near'))reserve(plant.name+'_Near',plant.count);
      }
    }
    for(const [name,group] of groups){
      if(!group.room || (group.mesh && group.room<=group.mesh.instanceMatrix.count))continue;
      group.mesh?.removeFromParent();
      group.mesh?.dispose();
      group.mesh=allocate(name,group.room);
    }
    for(const {tile,plants,level} of fields.values()){
      if(!level)continue;
      const p=tile.position;
      for(const plant of plants){
        if(plant.near && level!==2)continue;
        const group=groups.get(plant.name),close=groups.get(plant.name+'_Near');
        const reach=range+2.5;
        for(let i=0;i<plant.count;i++){
          const px=plant.matrices[i*16+12]+p.x,pz=plant.matrices[i*16+14]+p.z;
          let to=group;
          if(plant.near){
            const d2=(px-x)**2+(pz-z)**2;
            if(d2>reach*reach)continue;
            if(close && d2<nearby)to=close;
          }
          if(level===4 && (px+origin.x)**2+(pz+origin.z)**2>19.5**2)continue;
          add(to,plant,i,p);
        }
      }
    }
    for(const {mesh,count} of groups.values()){
      if(!mesh)continue;
      mesh.count=count;
      mesh.visible=count>0;
      if(count)for(const attribute of [mesh.instanceMatrix,mesh.instanceColor])if(attribute){
        attribute.clearUpdateRanges();
        attribute.addUpdateRange(0,attribute.itemSize*count);
        attribute.needsUpdate=true;
      }
    }
  }
  return {
    ground,woods,origin,move,update,
    get pending(){ return waiting.length>0; },
    // The outer ring cannot be seen from the court. Let it load on ordinary draws.
    get needsFrame(){ return !inCourt && waiting.length>0; },
    raised:(i,j)=>fields.has(i+','+j),
    dispose(){
      for(const tile of [...pool,...[...fields.values()].map(field=>field.tile)])tile.geometry.dispose();
      for(const {mesh} of groups.values())mesh?.dispose();
      for(const geometry of special.values())geometry.dispose();
      material.dispose();
    },
  };
}
