import { Mesh } from '@babylonjs/core/Meshes/mesh.js';
import { VertexData } from '@babylonjs/core/Meshes/mesh.vertexData.js';
import { ShaderMaterial } from '@babylonjs/core/Materials/shaderMaterial.js';
import { Texture } from '@babylonjs/core/Materials/Textures/texture.js';
import '@babylonjs/core/Meshes/thinInstanceMesh.js';
import '@babylonjs/core/Shaders/ShadersInclude/instancesDeclaration.js';
import '@babylonjs/core/Shaders/ShadersInclude/instancesVertex.js';
import { atmosphere } from './sun.js';
import { random, TAU } from './clay.js';
import { benches } from './navigation.js';

import fern from './models/fern_02.glb?url&inline';
import daisy from './models/flower_gazania.glb?url&inline';
import blue from './models/flower_heliophila.glb?url&inline';
import grass from './models/grass_medium_01.glb?url&inline';
import bench from './models/painted_wooden_bench.glb?url&inline';
import vinca from './models/periwinkle_plant.glb?url&inline';
import stone from './models/rock_moss_set_01.glb?url&inline';
import sorrel from './models/shrub_sorrel_01.glb?url&inline';

// Only the repository's packed GLBs enter here. All are single-material,
// indexed triangles with tightly packed float attributes and a WebP map.
// No external references, runtime decoder downloads or network requests.
function readModel(url) {
  const raw=atob(url.substring(url.indexOf(',')+1));
  const bytes=Uint8Array.from(raw,c=>c.charCodeAt(0));
  const length=new DataView(bytes.buffer).getUint32(12,true);
  const gltf=JSON.parse(new TextDecoder().decode(bytes.subarray(20,20+length)));
  const start=28+length;
  function buffer(i) {
    const {bufferView,count,type}=gltf.accessors[i];
    const offset=start+gltf.bufferViews[bufferView].byteOffset;
    return type==='SCALAR'?new Uint16Array(bytes.buffer,offset,count):
      new Float32Array(bytes.buffer,offset,count*(type==='VEC2'?2:3));
  }
  const view=gltf.bufferViews[gltf.images[0].bufferView],offset=start+view.byteOffset;
  const image='data:image/webp;base64,'+btoa(raw.slice(offset,offset+view.byteLength));
  const shapes=gltf.meshes.map(({primitives:[{attributes:a,indices}]})=>({
    positions:buffer(a.POSITION),normals:buffer(a.NORMAL),uvs:buffer(a.TEXCOORD_0),indices:buffer(indices),
  }));
  return {image,shapes};
}

const vertex=`
attribute vec3 position,normal;
attribute vec2 uv;
uniform mat4 viewProjection;
varying vec2 vUV;
varying vec3 vNormal,vPoint;
varying float height,variation;
#include<instancesDeclaration>
void main(){
  #include<instancesVertex>
  vPoint=(finalWorld*vec4(position,1.)).xyz;
  vNormal=normalize(mat3(finalWorld)*normal);
  height=vPoint.y-finalWorld[3].y;
  variation=fract(dot(finalWorld[3].xz,vec2(31.71,19.88)));
  vUV=uv;
  gl_Position=viewProjection*vec4(vPoint,1.);
}`;
const fragment=atmosphere+`
uniform sampler2D albedo;
varying vec2 vUV;
varying vec3 vNormal,vPoint;
varying float height,variation;
void main(){
  vec4 sampleColor=texture2D(albedo,vUV);
  if(sampleColor.a<.44)discard;
  vec3 N=normalize(vNormal);
  vec3 L=normalize(vec3(-.43,.87,-.39));
  float diffuse=dot(L,N);
  float light=.84*max(0.,diffuse)+.45*max(0.,-diffuse);
  float sun=patches(vPoint);
  vec3 surface=sampleColor.rgb;
  float green=smoothstep(.01,.13,surface.g-max(surface.r*.83,surface.b));
  surface*=mix(vec3(1.13,1.09,1.08),vec3(.98,1.25,.97),green);
  vec3 c=surface*(vec3(.63,.74,.85)+vec3(.91,.78,.49)*light*sun);
  c*=.65+.35*smoothstep(-.035,.22,height);
  c*=mix(vec3(.93,.98,1.),vec3(1.19,1.08,.93),variation);
  c+=vec3(.11,.135,.02)*green*sun*light;
  gl_FragColor=vec4(mix(tint(c),mist(),.68*smoothstep(9.,48.,distance(eye,vPoint))),1.);
}`;

export function planting(scene,shade) {
  const rng=random(20633),materials=[],beds=[];
  function model(name,url,radius) {
    const {image,shapes}=readModel(url);
    const mat=new ShaderMaterial(name,scene,{vertexSource:vertex,fragmentSource:fragment},{
      attributes:['position','normal','uv'],uniforms:['world','viewProjection','eye','hour'],samplers:['albedo'],
    });
    mat.backFaceCulling=false;
    mat.setTexture('albedo',new Texture(image,scene,false,false));
    materials.push(mat);
    const groups=shapes.map(()=>[]);
    function put(x,z,s,y=0,a=rng()*TAU,variant=Math.floor(rng()*shapes.length)) {
      // Leave a strip outside the paths for the changing memory beds.
      if(url!==bench){
        if(benches.some(([u,v])=>Math.hypot(x-u,z-v)<1.12))return;
        const inner=Math.hypot(x/18.7,z/10.85);
        const outer=Math.hypot(x/23.7,z/15.9);
        if(inner>1 && outer<1 && (url===stone || url===fern))return;
        if(url===stone && inner<1 && Math.hypot(x/17.9,z/10)>1)return;
      }
      const u=Math.cos(a)*s,v=Math.sin(a)*s;
      groups[variant].push(u,0,-v,0, 0,s,0,0, v,0,u,0, x,y,z,1);
      shade(x,z,radius*s);
    }
    put.finish=()=>groups.forEach((group,i)=>{
      if(!group.length)return;
      const mesh=new Mesh(name+i,scene);
      Object.assign(new VertexData(),shapes[i]).applyToMesh(mesh);
      mesh.material=mat;
      mesh.isPickable=false;
      const source=new Float32Array(group),visible=source.slice();
      mesh.thinInstanceSetBuffer('matrix',visible,16,false);
      const range=radius>1?32:radius>.4?26:16;
      beds.push({source,visible,mesh,range});
    });
    return put;
  }

  const rocks=model('Mossy boulders',stone,1.21),ferns=model('Ferns',fern,.48);
  const daisies=model('Gazanias',daisy,.77),blues=model('Blue flax',blue,.32);
  const violet=model('Periwinkles',vinca,.11),grassTufts=model('Grasses',grass,.11);
  const wood=model('Park benches',bench,.71),clover=model('Wood sorrel',sorrel,.044);
  for(const [x,z,angle] of benches)wood(x,z,1.25,0,angle);
  for(let i=0;i<76;i++){
    const a=(i+rng()*.45)*TAU/76,s=.33+rng()*.48;
    const x=Math.sin(a)*14,z=Math.cos(a)*6.15;
    if(Math.abs(x)<1.8)continue;
    if(rng()<.68)rocks(x,z,s,-.15);
    if(i%3===0)ferns(1.04*x,1.08*z,1.07+rng()*1.17);
  }
  // Irregular drifts follow the gravel and continue below the trees.
  for(const side of [-1,1]) {
    for(const end of [-1,1]){
      for(let i=0;i<11;i++){
        const x=(1.77+rng()*2.55)*side,z=(6.55+rng()*.82)*end;
        if(i%4===0)rocks(x,z,.37+rng()*.47,-.075);
        else ferns(x,z,1.35+rng());
      }
      for(let i=0;i<7;i++){
        const x=(1.55+rng()*1.3)*side,z=(9.97+i*.7)*end;
        ferns(x+.52*side,z,1.21+rng()*1.4);
        if(i%2===0)rocks(x+.85*side,z,.52+rng()*.69,-.036);
      }
      for(const [u,v] of [[1.71,7.25],[2.85,9.94],[1.68,10.39],[4.38,6.66],[8.5,5.4],[12.7,7.07]]){
        const x=u*side,z=v*end;
        for(let j=0;j<8;j++){
          const px=x+side*(rng()-.25)*1.23,pz=z+(rng()-.5)*.79;
          if(j%3===0)violet(px,pz,1.7+rng()*1.44);
          else daisies(px,pz,.28+rng()*.32);
        }
        if(u===1.71 || u===2.85)blues(x,z,1.85);
      }
    }
    for(let i=0;i<21;i++) {
      const a=TAU*rng(),x=side*(17+2.6*rng())*Math.abs(Math.sin(a)),z=(10.3+rng())*Math.cos(a);
      if(Math.abs(x)<3||Math.abs(z)>9.75)continue;
      ferns(x,z,1.8+2.3*rng());
    }
    for(let i=0;i<25;i++){
      const a=rng()*Math.PI;
      const x=side*(24.81+rng()*2.4)*Math.sin(a),z=(16.85+rng()*1.87)*Math.cos(a);
      if(Math.abs(x)<2.3)continue;
      ferns(x,z,2+rng()*3);
      if(i%2===0)rocks(x,z,.86+rng(),-.17);
    }
    for(let i=0;i<175;i++){
      const a=rng()*Math.PI;
      const x=side*(14+rng()*1.35)*Math.sin(a),z=(6.3+rng()*1.27)*Math.cos(a);
      if(Math.abs(x)<1.45)continue;
      if(i%2)grassTufts(x,z,.49+rng()*.9);
      else clover(x,z,3+rng()*4);
    }
  }
  for(const item of [rocks,ferns,daisies,blues,violet,grassTufts,wood,clover])item.finish();
  return (camera,hour,moved)=>{
    // Retain a single GPU buffer per variant. Only submit clumps in
    // front of the eye, with a wider margin for boulders and ferns.
    if(moved){
      const {x,z}=camera.position,aim=camera.getTarget();
      const length=Math.max(.0001,Math.hypot(aim.x-x,aim.z-z));
      const dx=(aim.x-x)/length,dz=(aim.z-z)/length;
      const horizontal=length/Math.hypot(length,aim.y-camera.position.y);
      const aspect=scene.getEngine().getAspectRatio(camera);
      const limit=Math.cos(Math.atan(Math.tan(camera.fov/2)*aspect)+.14);
      for(const {mesh,source,visible,range} of beds) {
        let count=0;
        for(let i=0;i<source.length;i+=16){
          const u=source[i+12]-x,v=source[i+14]-z;
          const d=Math.hypot(u,v);
          if(d>range || (horizontal>.87 && u*dx+v*dz+2.3<d*limit))continue;
          visible.set(source.subarray(i,i+16),count*16);
          count++;
        }
        mesh.setEnabled(count>0);
        mesh.thinInstanceCount=count;
        if(count)mesh.thinInstanceBufferUpdated('matrix');
      }
    }
    for(const m of materials)m.setVector3('eye',camera.position).setFloat('hour',hour);
  };
}
