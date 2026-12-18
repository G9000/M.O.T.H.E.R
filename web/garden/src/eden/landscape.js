import { BufferAttribute, DynamicDrawUsage, Frustum, Group, InstancedBufferAttribute, InstancedMesh, Matrix4, Sphere, Vector3 } from 'three';
import { originAt, TILE } from './trails.js';
import { groundMaterial, groundTile, shapeTile } from './terrain.js';
import { grove } from './grove.js';
import { lilyPads, wildflowers } from './wildflowers.js';

const radius=3;
const near=name=>name.startsWith('Flowers') || name==='Grove_Meadow' || name==='Fern_Bracken' || name==='Grass_Sedge';

export function landscape(garden,uniforms) {
  const ground=new Group(),woods=new Group(),origin=new Vector3();
  const fields=new Map(),groups=new Map(),special=new Map();
  const material=groundMaterial(garden.textures,uniforms);
  for(let i=0;i<4;i++)special.set('Flowers'+i,wildflowers(i));
  special.set('Pads',lilyPads());
  const clip=new Matrix4(),frustum=new Frustum(),sphere=new Sphere(),matrix=new Matrix4();
  const lastView=new Vector3(Infinity,0,Infinity);
  let col=Infinity,row=Infinity;
  function move(x,z){
    const i=Math.round(x/TILE),j=Math.round(z/TILE);
    if(i===col && j===row)return false;
    col=i;
    row=j;
    origin.set(originAt(i*TILE),0,originAt(j*TILE));
    const pool=[];
    for(const [key,field] of fields){
      if(Math.abs(field.i-i)>radius || Math.abs(field.j-j)>radius){
        fields.delete(key);
        pool.push(field.tile);
      }
    }
    for(let u=i-radius;u<=i+radius;u++)for(let v=j-radius;v<=j+radius;v++){
      const key=u+','+v;
      let field=fields.get(key);
      if(!field) {
        const tile=pool.pop() || groundTile(material);
        if(!tile.parent)ground.add(tile);
        shapeTile(tile,u,v);
        field={i:u,j:v,tile,items:grove(u,v)};
        fields.set(key,field);
      }
      field.tile.position.set(u*TILE-origin.x,0,v*TILE-origin.z);
      field.level=-1;
    }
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
  function pack(name,batch) {
    const {items}=batch;
    let mesh=batch.mesh;
    if(!items.length){
      if(mesh)mesh.visible=false;
      return;
    }
    if(!mesh || items.length>mesh.instanceMatrix.count) {
      mesh?.removeFromParent();
      mesh?.dispose();
      batch.mesh=mesh=allocate(name,items.length);
    }
    mesh.visible=true;
    mesh.count=items.length;
    for(let i=0;i<items.length;i++){
      const {x,y,z,yaw,size,depth,tint}=items[i];
      matrix.makeRotationY(yaw);
      const e=matrix.elements;
      e[0]*=size;e[2]*=size;e[5]=size;e[8]*=depth;e[10]*=depth;
      matrix.setPosition(x-origin.x,y,z-origin.z);
      mesh.setMatrixAt(i,matrix);
      if(tint)mesh.instanceColor.array.set(tint,i*3);
    }
    for(const attribute of [mesh.instanceMatrix,mesh.instanceColor])if(attribute){
      attribute.clearUpdateRanges();
      attribute.addUpdateRange(0,attribute.itemSize*items.length);
      attribute.needsUpdate=true;
    }
  }
  // Repack visible patches only when a tile enters or leaves the view or changes detail.
  function update(camera,quality,shadow=false) {
    camera.updateMatrixWorld();
    frustum.setFromProjectionMatrix(clip.multiplyMatrices(camera.projectionMatrix,camera.matrixWorldInverse));
    const {x,z}=camera.position,back=camera.matrixWorld.elements;
    const court=!shadow && x*x+z*z<12**2 && (x*x+z*z<64 || x*back[8]+z*back[10]>0);
    const range=23*quality,limit=13+range;
    let changed=!shadow && (range!==uniforms.patchRange.value || (!court && camera.position.distanceToSquared(lastView)>4));
    if(!shadow)uniforms.patchRange.value=range;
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
    for(const batch of groups.values())batch.items.length=0;
    for(const {items,level} of fields.values()){
      if(!level)continue;
      for(const item of items) {
        if(near(item.name)){
          if(level!==2)continue;
          const dx=item.x-origin.x-x,dz=item.z-origin.z-z;
          if(dx*dx+dz*dz>(range+2.5)**2)continue;
        }
        if(level===4 && item.x**2+item.z**2>19.5**2)continue;
        if(!groups.has(item.name))groups.set(item.name,{items:[]});
        groups.get(item.name).items.push(item);
      }
    }
    for(const [name,batch] of groups)pack(name,batch);
  }
  return {
    ground,woods,origin,move,update,
    dispose(){
      for(const {tile} of fields.values())tile.geometry.dispose();
      for(const {mesh} of groups.values())mesh?.dispose();
      for(const geometry of special.values())geometry.dispose();
      material.dispose();
    },
  };
}
