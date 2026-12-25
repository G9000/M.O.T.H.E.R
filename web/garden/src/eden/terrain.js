import {
  BufferAttribute, BufferGeometry, Frustum, Matrix4, Mesh, PerspectiveCamera, ShaderMaterial,
  Sphere, Vector3, WebGLRenderTarget,
} from 'three';
import { shadows } from './lighting.js';
import { TILE, elevation, features, pathDistance, randomFor } from './trails.js';

const vertex=`
  varying vec3 point;
  varying vec2 edges;
  attribute float shade;
  varying float canopy;
  void main(){
    point=(modelMatrix*vec4(position,1.)).xyz;
    edges=uv;
    canopy=shade;
    gl_Position=projectionMatrix*viewMatrix*vec4(point,1.);
  }
`;

const fragment=`
  varying vec3 point;
  varying vec2 edges;
  varying float canopy;
  uniform sampler2D earth, stone, sky;
  uniform sampler2D reflectionMap;
  uniform mat4 mirrorClip;
  uniform vec3 reflecting;
  uniform float reflectionAmount;
  uniform vec3 indirect;
  uniform float seconds;
  ${shadows}
  #ifdef FINE
  // Cells repeat with the 128 metre rendering origin, so a stone stays put on a long walk.
  vec2 scatter(vec2 cell,float period) {
    cell=mod(cell,period);
    return fract(sin(vec2(dot(cell,vec2(12.71,31.17)),dot(cell,vec2(26.95,18.33))))*4375.8545);
  }
  // Tilt in xy, height above the soil in z and tone in w.
  vec4 pebbles(vec2 p,float period,float amount) {
    vec2 cell=floor(p),f=p-cell;
    vec4 stone=vec4(0.,0.,-1.,.5);
    for(int j=-1;j<=1;j++) for(int i=-1;i<=1;i++) {
      vec2 o=vec2(i,j),r=scatter(cell+o,period);
      float pick=fract(r.x*17.31+r.y*5.71);
      if(pick>amount)continue;
      vec2 d=f-o-.5-(r-.5)*.72;
      float a=6.2832*fract(r.y*9.13);
      vec2 axis=vec2(cos(a),sin(a));
      vec2 q=vec2(dot(d,axis),dot(d,vec2(-axis.y,axis.x))*(1.2+.6*r.x));
      float radius=.15+.27*fract(pick*43.7);
      float height=1.-dot(q,q)/(radius*radius);
      if(height>stone.z)stone=vec4(d/radius,height,r.x);
    }
    return stone;
  }
  #endif
  void main(){
    vec3 n=normalize(cross(dFdx(point),dFdy(point)));
    float shade=sunlightAt(point,n);
    vec3 direct=radiance*shade;
    vec2 p=point.xz;
    vec3 grain=texture2D(stone,p*.5).rgb;
    vec3 moss=texture2D(earth,p*.375).rgb;
    vec3 soil=texture2D(earth,p*.0625).rgb;
    vec3 gritTex=texture2D(earth,p*1.5).rgb;
    float wear=.35*(grain.g-.4)+1.16*(soil.g-.3)+.72*(moss.g-.26)+.38*(gritTex.r-.18);
    #ifdef FINE
      float far=distance(cameraPosition,point);
      float near=1.-smoothstep(5.,15.,far);
      // Brightness only: the moss picture has its own colours.
      const vec3 light=vec3(.3,.6,.1);
      float fine=near>0. ? dot(textureGrad(earth,p*4.,4.*dFdx(p),4.*dFdy(p)).rgb,light)/max(.01,dot(textureLod(earth,p*4.,8.).rgb,light)) : 1.;
      wear+=near*.2*(fine-1.);
    #endif
    float road=1.-smoothstep(.78,1.29,edges.x+wear);
    vec3 grass=mix(vec3(.037,.079,.019),vec3(.18,.24,.057),smoothstep(.095,.43,soil.g));
    grass*=.21+2.78*moss.g;
    vec3 grit=vec3(.39,.315,.23)*(.4+grain.g)*(.58+1.45*moss.r)*(.65+1.58*gritTex.r);
    grit*=.83+.17*smoothstep(.0,.4,abs(edges.x-.6));
    grit*=1.-.34*smoothstep(.19,.32,abs(gritTex.r-grain.g));
    #ifdef FINE
      grass*=mix(1.,.3+.55*fine,near);
      grit*=mix(1.,.5+.5*fine,near);
      vec4 stone=vec4(0.,0.,-1.,.5);
      if(near>0. && road>.02 && edges.y>.1) {
        // Rough outlines, gathered at the edges where feet leave them.
        vec2 rough=p+.021*(gritTex.rg-.2)+.006*(fine-1.);
        float gathered=smoothstep(.3,1.05,edges.x)*smoothstep(.12,.4,moss.r+.4*grain.g);
        stone=pebbles(rough*11.,1408.,.03+.2*gathered);
        vec4 gravel=pebbles(rough*31.,3968.,.1+.42*gathered);
        if(stone.z<0.)stone=gravel;
        float cover=near*road*smoothstep(0.,.22,stone.z);
        // A dark seat around each stone sets it into the path.
        grit*=1.-.2*near*smoothstep(-.8,0.,stone.z)*(1.-smoothstep(0.,.25,stone.z));
        vec3 mineral=mix(grit,vec3(dot(grit,light)),.45)*(.86+.62*stone.w)*(.88+.2*stone.z);
        grit=mix(grit,mineral,cover);
        n=normalize(n+vec3(stone.x,0.,stone.y)*cover*.8);
      }
      vec3 px=dFdx(point),py=dFdy(point);
      vec3 r1=cross(py,n),r2=cross(n,px);
      float det=dot(px,r1),relief=near*(.0014*fine+.011*gritTex.g);
      n=normalize(max(abs(det),.0000001)*n-(dFdx(relief)*r1+dFdy(relief)*r2)*sign(det));
    #endif
    vec3 color=mix(grass,grit,road);
    color=mix(color,vec3(.13,.12,.062)*(.5+grain.g),1.-smoothstep(.0,.46,edges.y+wear));
    float skylight=.33;
    #ifdef FINE
      skylight+=.17*(1.-road);
    #endif
    vec3 lit=color*(indirect*skylight+direct*max(0.,dot(n,sun)))*canopy;
    if(edges.y<0.){
      vec3 v=normalize(cameraPosition-point);
      vec2 wave=sin(p*4.025+seconds*1.4)+.57*cos(p.yx*7.02-seconds*1.18)+.42*(grain.rg-.5);
      vec3 ripple=normalize(vec3(wave.x*.027,1.,wave.y*.022));
      vec3 ray=reflect(-v,ripple);
      vec2 uv=vec2(.5+atan(ray.z,-ray.x)*.159155,.5+asin(clamp(ray.y,-1.,1.))*.31831);
      vec3 reflection=texture2D(sky,uv).rgb*indirect*.24;
      reflection+=mix(vec3(.13,.2,.26),vec3(.32,.52,.69),smoothstep(.0,.52,ray.y))*indirect;
      if(reflectionAmount>0. && distance(p,reflecting.xz)<6.){
        vec4 clip=mirrorClip*vec4(point,1.);
        vec2 st=clip.xy/clip.w*.5+.5+wave*.004;
        float edge=max(abs(st.x-.5),abs(st.y-.5));
        vec4 trees=texture2D(reflectionMap,st);
        reflection=mix(reflection,trees.rgb,reflectionAmount*trees.a*(1.-smoothstep(.455,.5,edge)));
      }
      float rim=pow(1.-clamp(dot(v,ripple),0.,1.),3.);
      vec3 pool=mix(vec3(.066,.25,.193),vec3(.017,.104,.099),smoothstep(0.,1.64,-edges.y));
      lit=mix(pool*(.46*indirect+.18*direct),reflection,.45+.46*rim);
      lit+=direct*pow(max(0.,dot(ray,sun)),285.)*3.5;
      lit+=indirect*vec3(.12,.15,.11)*(1.-smoothstep(.0,.11,-edges.y));
    }
    gl_FragColor=vec4(lit,1.);
  }
`;

export function groundMaterial(textures,uniforms,fine=false) {
  return new ShaderMaterial({
    defines:fine ? {FINE:1} : {},
    uniforms:{...uniforms,earth:{value:textures.Earth},stone:{value:textures.Lime},sky:{value:textures.Sky}},
    vertexShader:vertex,fragmentShader:fragment,
  });
}

// Only the nearest visible pool needs a mirror. The main camera and shadow atlas stay untouched.
export function poolMirror(type) {
  const target=new WebGLRenderTarget(512,384,{type});
  const camera=new PerspectiveCamera(),frustum=new Frustum(),bounds=new Sphere();
  const mirrorClip=new Matrix4(),center=new Vector3(),amount={value:0};
  const uniforms={reflectionMap:{value:target.texture},reflecting:{value:center},mirrorClip:{value:mirrorClip},reflectionAmount:amount};
  function update(renderer,view,land,quality){
    amount.value=0;
    if(quality<.57)return;
    const {x,z}=view.position;
    const i=Math.round((x+land.origin.x-TILE)/(2*TILE))*2+1;
    const j=Math.round((z+land.origin.z-TILE)/(2*TILE))*2+1;
    const {pond}=features(i,j);
    if(!pond)return;
    center.set(pond.x-land.origin.x,pond.level+.003,pond.z-land.origin.z);
    const distance=center.distanceTo(view.position)-pond.r;
    if(distance>=11 || view.position.y<=center.y)return;
    bounds.center.copy(center);
    bounds.radius=pond.r;
    frustum.setFromProjectionMatrix(mirrorClip.multiplyMatrices(view.projectionMatrix,view.matrixWorldInverse));
    if(!frustum.intersectsSphere(bounds))return;
    amount.value=Math.min(1,(11-distance)/4);
    camera.copy(view,false);
    camera.layers.set(1);
    camera.position.y=2*center.y-view.position.y;
    camera.quaternion.x*=-1;
    camera.quaternion.z*=-1;
    camera.updateMatrixWorld();
    mirrorClip.multiplyMatrices(camera.projectionMatrix,camera.matrixWorldInverse);
    const alpha=renderer.getClearAlpha();
    try {
      renderer.setClearAlpha(0);
      renderer.setRenderTarget(target);
      renderer.render(land.woods,camera);
    } finally {
      renderer.setClearAlpha(alpha);
      renderer.setRenderTarget(null);
    }
  }
  return {uniforms,update,dispose:()=>target.dispose()};
}

const steps=32, width=steps+1;
export function groundTile(material) {
  const geometry=new BufferGeometry(),indices=[];
  geometry.setAttribute('position',new BufferAttribute(new Float32Array(width*width*3),3));
  geometry.setAttribute('uv',new BufferAttribute(new Float32Array(width*width*2),2));
  geometry.setAttribute('shade',new BufferAttribute(new Float32Array(width*width),1));
  for(let j=0;j<steps;j++)for(let i=0;i<steps;i++){
    const a=j*width+i,b=a+width;
    indices.push(a,b,a+1,a+1,b,b+1);
  }
  geometry.setIndex(indices);
  return new Mesh(geometry,material);
}

// Store trail and shore distances at the same world samples on both sides of a seam.
export function shapeTile(tile,i,j) {
  const {position,uv,shade}=tile.geometry.attributes;
  const {pond,trees}=features(i,j);
  for(let row=0,k=0;row<width;row++)for(let col=0;col<width;col++,k++){
    const dx=(col/steps-.5)*TILE,dz=(row/steps-.5)*TILE;
    const x=i*TILE+dx,z=j*TILE+dz;
    const bank=pond ? Math.hypot(dx,dz)-pond.r : 9;
    const y=bank<0 ? pond.level : elevation(x,z);
    const underCourt=Math.min(1,Math.max(0,15.6-Math.hypot(x,z)));
    position.setXYZ(k,dx,y+.003-.15*underCourt,dz);
    uv.setXY(k,pathDistance(x,z),Math.min(1.9,bank));
    let light=1;
    for(const tree of trees){
      const d2=((x-tree.x)**2+(z-tree.z)**2)/(tree.size*tree.size);
      light-=Math.max(0,1-d2/8)*.39;
    }
    shade.setX(k,1-(1-light)*Math.min(1,TILE/2-Math.max(Math.abs(dx),Math.abs(dz))));
  }
  position.needsUpdate=true;
  uv.needsUpdate=true;
  shade.needsUpdate=true;
  tile.geometry.computeBoundingSphere();
}

/** Turf sits on the drawn surface of a tile, away from its paths and water. */
export function turfOn(tile,i,j) {
  const {position,uv}=tile.geometry.attributes;
  const rand=randomFor(i-912,j+377),items=[];
  for(let row=0;row<steps;row+=2)for(let col=0;col<steps;col+=2){
    const a=2*rand(),b=2*rand(),yaw=rand()*2*Math.PI;
    let size=.95+.4*rand();
    const k=(row+(b>1 ? 1 : 0))*width+col+(a>1 ? 1 : 0),u=a%1,v=b%1;
    const at=(item,part)=>(item['get'+part](k)*(1-u)+item['get'+part](k+1)*u)*(1-v)+
      (item['get'+part](k+width)*(1-u)+item['get'+part](k+width+1)*u)*v;
    const x=i*TILE+at(position,'X'),z=j*TILE+at(position,'Z');
    const edge=at(uv,'X');
    // Clumps shrink towards a path and stop short of it.
    size=Math.min(size,1.05*(edge-.93),1.05*at(uv,'Y'));
    if(size<.3 || x*x+z*z<17.6**2)continue;
    items.push({name:'Turf',x,y:at(position,'Y'),z,yaw,size,depth:size});
  }
  return items;
}
