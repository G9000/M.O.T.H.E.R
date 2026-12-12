import { Constants } from '@babylonjs/core/Engines/constants.js';
import { ShaderMaterial } from '@babylonjs/core/Materials/shaderMaterial.js';
import { Vector3 } from '@babylonjs/core/Maths/math.vector.js';
import { Mesh } from '@babylonjs/core/Meshes/mesh.js';
import { VertexData } from '@babylonjs/core/Meshes/mesh.vertexData.js';

const { sin, cos, PI } = Math, turn = PI*2;

function meshFor(scene,name,material,attributes) {
  const mesh=new Mesh(name,scene), data=new VertexData();
  Object.assign(data,attributes);
  data.applyToMesh(mesh);
  mesh.material=material;
  mesh.isPickable=false;
  return mesh;
}

// All three butterflies share a shader. The signed fourth color channel
// identifies each individual's forewing or hindwing, zero for the body.
function scales(scene) {
  const material=new ShaderMaterial('Wing scales',scene,{
    vertexSource:`
      precision highp float;
      attribute vec3 position;
      attribute vec4 color;
      attribute vec2 uv;
      uniform mat4 worldViewProjection;
      uniform vec3 fold;
      varying vec4 dye;
      varying vec2 scaleUV;
      varying float sun;
      void main() {
        vec3 p=position;
        float id=abs(color.a);
        float angle=id<1.5?fold.x:id<2.5?fold.y:fold.z;
        if(color.a<0.) angle*=.86;
        sun=1.;
        if (id>.5) {
          angle+=.087*uv.x*uv.x;
          float r=abs(p.x)-.002;
          p.x=sign(p.x)*(.002+r*cos(angle));
          p.y+=r*sin(angle);
          sun=.84+.25*cos(angle+sign(p.x)*.52);
        }
        dye=color;
        scaleUV=uv;
        gl_Position=worldViewProjection*vec4(p,1.);
      }`,
    fragmentSource:`
      precision highp float;
      varying vec4 dye;
      varying vec2 scaleUV;
      varying float sun;
      uniform float hour;
      void main() {
        vec3 ink=vec3(.095,.082,.135);
        vec3 col=dye.rgb;
        if (abs(dye.a)>.5) {
          float r=scaleUV.x;
          float a=scaleUV.y;
          float ray=(a+.031*sin(3.14159*r+a*4.))*(dye.a>0.?8.:7.);
          float rib=abs(fract(ray)-.5);
          float edge=.81+.062*cos(6.28318*ray);
          col*=.67+.59*smoothstep(.06,.76,r);
          col=mix(col,ink,.58*smoothstep(.44,.486,rib));
          col=mix(col,ink,smoothstep(edge-.035,edge,r));
          vec2 spot=vec2((r-.861)*1.26,(fract(ray)-.5)*.21);
          col=mix(col,vec3(1.,.955,.783),1.-smoothstep(.024,.047,length(spot)));
          if (dye.a<0.) {
            float eye=length(vec2(r-.68,(a-.52)*1.63));
            col=mix(col,vec3(.99,.68,.22),1.-smoothstep(.112,.134,eye));
            col=mix(col,ink,1.-smoothstep(.064,.091,eye));
            col=mix(col,vec3(.75,.95,1.),1.-smoothstep(.018,.034,eye));
          }
          col*=sun;
        }
        if(hour>.5) col*=vec3(1.,.81,.73);
        gl_FragColor=vec4(col,1.);
      }`,
  },{attributes:['position','color','uv'],uniforms:['worldViewProjection','fold','hour']});
  material.backFaceCulling=false;
  return material;
}

function butterfly(scene,material,id,pigment) {
  const positions=[],colors=[],uvs=[],indices=[];
  function surface(w,h,sample,tag=0) {
    const start=positions.length/3;
    for(let j=0;j<=h;j++)for(let i=0;i<=w;i++){
      const u=i/w,v=j/h;
      const [x,y,z,c]=sample(u,v);
      positions.push(x,y,z);
      colors.push((c>>16)/255,((c>>8)&255)/255,(c&255)/255,tag);
      uvs.push(u,v);
      if(!i||!j)continue;
      const b=start+j*(w+1)+i;
      indices.push(b-w-2,b-w-1,b,b,b-1,b-w-2);
    }
  }
  function oval(x,y,z,rx,ry,rz,c) {
    surface(8,5,(u,v)=>{
      const a=turn*u,b=PI*(v-.5);
      return [x+rx*sin(a)*cos(b),y+ry*sin(b),z+rz*cos(a)*cos(b),c];
    });
  }
  oval(0,0,-.009,.0035,.0036,.018,0x503630);
  oval(0,0,.006,.0051,.0057,.0094,0x332332);
  oval(0,.001,.015,.0046,.0048,.005,0x3e3134);
  for(const side of [-1,1]){
    oval(side*.0033,.0024,.016,.0022,.0024,.0029,0x1b141a);
    surface(4,7,(u,v)=>[
      side*(.0023+.011*v*v)+.00048*sin(turn*u),
      .003+.011*v+.004*sin(PI*v)+.00048*cos(turn*u),.017+.021*v,0x231f25]);
    oval(side*.0133,.014,.038,.0012,.0011,.0016,0x432532);
    for(let j=0;j<3;j++){
      surface(3,4,(u,v)=>[
        side*(.002+.006*v)+.00043*cos(turn*u),
        -.002+.002*sin(PI*v)-.009*v,(j-1)*(.004+.008*v)+.00043*sin(turn*u),0x271b23]);
    }
    // The root stays fixed against the thorax. Radial UVs follow the
    // veins to the scalloped margin on two independently curved lobes.
    for(const front of [false,true]){
      surface(8,32,(r,t)=>{
        const a=front ? -.22+1.38*t : -1.46+1.58*t;
        const length=front ? .047+.035*Math.exp(-((t-.61)**2)/.107) :
          .039+.017*sin(t*PI)+.002*cos(7*t*turn);
        const x=.002+r*length*cos(a);
        const y=(front ? .0011 : -.0011)+.0035*sin(r*PI)-.004*r*r*(1-t);
        return [side*x,y,(front ? .008 : .001)+r*length*sin(a),pigment];
      },front?id:-id);
    }
  }
  return meshFor(scene,'Butterfly '+id,material,{positions,colors,uvs,indices});
}

// The two short loops start on the bronze finials at the entrance to
// the bridge. Height is the arch, the post and cap, then the leg length.
const postZ=4*1.596;
const perch=.92*(1-(postZ/6.5)**2)+1.089+.2725+.011;
function floatBy(mesh,t,i) {
  const side=i===0 ? -1 : 1;
  const phase=(t/(i===0 ? 12.9 : 16.4)+(i===0 ? .487 : .829))%1;
  const u=Math.max(0,(phase-.14)/.86);
  const a=turn*u-.73*sin(turn*u);
  const air=Math.min(1,(1-cos(a))*8);
  // Rise over the tallest possible entrance cutting on the outward leg.
  const clearance=.34*Math.max(0,sin(a))**2;
  const rise=air*(.218+clearance+.19*sin(a*2)+.066*sin(4.77*t+i));
  const x=side*(1.347+.58*(1-cos(a))+.076*(1-cos(3*a)));
  const z=postZ+1.32*sin(a)+.235*(1-cos(a));
  const dx=side*(.58*sin(a)+.228*sin(3*a));
  const dz=1.32*cos(a)+.235*sin(a);
  mesh.position.set(x,perch+rise,z);
  mesh.rotation.set(air*(.12*cos(2*a)-.13),Math.atan2(dx,dz),side*air*(.34+.23*sin(3*a)));
  return air;
}
function crossPond(mesh,t) {
  const a=t*.384+.72;
  mesh.position.set(-5.13+2.49*sin(a),.7+.32*sin(3*a)+.077*cos(t*3.71),2.88*cos(a));
  mesh.rotation.set(.16*cos(3*a),Math.atan2(2.49*cos(a),-2.88*sin(a)),.39+.18*cos(a));
  return 1;
}

function lanterns(scene) {
  // Local evening lights beside the banks. Per-particle phases keep
  // their flashes irregular and sparse, even when the clock is frozen.
  const positions=[],uvs=[],indices=[];
  const sites=[
    [-2.85,.87,7.16],[3.1,1.13,7.75],[2.67,.67,4.19],[-3.96,.97,3.37],
    [6.28,.77,1.43],[-7.8,.36,-2.24],[4.8,1.28,-4.6],[-3.84,.89,-5.22],
    [-8.21,.94,5.42],[8.79,.62,5.2],[11.74,1.2,-2.7],[-12.1,.81,2.78],
  ];
  for(const [x,y,z] of sites){
    const n=positions.length/3;
    for(let i=0;i<4;i++)positions.push(x,y,z);
    uvs.push(-1,-1,1,-1,1,1,-1,1);
    indices.push(n,n+1,n+2,n,n+2,n+3);
  }
  const material=new ShaderMaterial('Firefly glow',scene,{
    vertexSource:`
      precision highp float;
      attribute vec3 position;
      attribute vec2 uv;
      uniform mat4 view,projection;
      uniform float seconds,hour;
      varying vec2 offset;
      varying float glow;
      void main(){
        float p=position.x+2.17*position.z;
        float t=seconds*(.56+.086*sin(p))+p;
        vec3 drift=vec3(.39*sin(t),.17*cos(1.51*t),.37*sin(.73*t+p));
        vec4 q=view*vec4(position+drift,1.);
        float d=length(q.xyz);
        float blink=.5+.5*cos(t*2.89+.73*sin(p+t*1.4));
        glow=(.02+.96*pow(blink,4.))*smoothstep(.85,1.82,d);
        glow*=hour<1.5 ? .57 : .93;
        offset=uv;
        q.xy+=uv*clamp(.018*d,.065,.19);
        gl_Position=projection*q;
      }`,
    fragmentSource:`
      precision highp float;
      varying vec2 offset;
      varying float glow;
      void main(){
        float d=dot(offset,offset);
        float core=exp(-d*132.);
        vec3 light=mix(vec3(.83,1.,.27),vec3(1.,1.,.79),core);
        gl_FragColor=vec4(light,glow*(1.49*core+.27*exp(-d*5.)));
      }`,
  },{attributes:['position','uv'],uniforms:['view','projection','seconds','hour'],needAlphaBlending:true});
  material.alphaMode=Constants.ALPHA_ADD;
  material.disableDepthWrite=true;
  material.backFaceCulling=false;
  return meshFor(scene,'Fireflies',material,{positions,uvs,indices});
}

export function wildlife(scene) {
  const wings=scales(scene), fold=new Vector3();
  const insects=[0x59c8ff,0xff9529,0xffefbe].map((color,i)=>butterfly(scene,wings,i+1,color));
  const lights=lanterns(scene);
  function update(t,hour=0,reading=false) {
    const eye=scene.activeCamera?.position;
    lights.setEnabled(!reading && hour>0);
    lights.material.setFloat('seconds',t);
    lights.material.setFloat('hour',hour);
    for(let i=0;i<insects.length;i++){
      const mesh=insects[i];
      const air=i===2 ? crossPond(mesh,t) : floatBy(mesh,t,i);
      const clear=!eye || Vector3.Distance(eye,mesh.position)>.93;
      mesh.setEnabled(!reading && hour<2 && clear);
      const beat=t*(32+i*3.18)+.18*sin(t*5.7)+i*1.86;
      const glide=Math.max(0,sin(t*1.58+i*2.3))**3;
      const flare=.35+.75*sin(beat)*(1-glide);
      const rest=1.2+.163*cos(t*1.89);
      const angle=rest+(flare-rest)*air;
      if(i===0)fold.x=angle;
      if(i===1)fold.y=angle;
      if(i===2)fold.z=angle;
    }
    wings.setFloat('hour',hour);
    wings.setVector3('fold',fold);
  }
  update(0);
  return {
    update,
    dispose() {
      for(const mesh of insects)mesh.dispose();
      lights.dispose(false,true);
      wings.dispose();
    },
  };
}
