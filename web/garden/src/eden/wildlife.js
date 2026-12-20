import {
  AdditiveBlending, BufferGeometry, DoubleSide, Float32BufferAttribute,
  Mesh, ShaderMaterial, Vector3,
} from 'three';
import { elevation, originAt, randomFor, TILE } from './trails.js';

const { sin, cos, PI } = Math, turn = PI*2;

function meshFor(scene,name,material,{positions,uvs,colors,indices}) {
  const data=new BufferGeometry();
  data.setAttribute('position',new Float32BufferAttribute(positions,3));
  data.setAttribute('uv',new Float32BufferAttribute(uvs,2));
  if(colors)data.setAttribute('color',new Float32BufferAttribute(colors,4));
  data.setIndex(indices);
  const mesh=new Mesh(data,material);
  mesh.name=name;
  scene.add(mesh);
  return mesh;
}

function scales() {
  const material=new ShaderMaterial({
    name:'Wing scales', side:DoubleSide, uniforms:{fold:{value:new Vector3()},hour:{value:0}},
    vertexShader:`
      precision highp float;
      attribute vec4 color;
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
        gl_Position=projectionMatrix*modelViewMatrix*vec4(p,1.);
      }`,
    fragmentShader:`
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
  });
  return material;
}

function arc(t,a,b,c,d) {
  const s=1-t;
  return a*s*s*s+3*b*s*s*t+3*c*s*t*t+d*t*t*t;
}

// Wing outlines in millimetres, running from the trailing edge towards the head.
function outline(front,t) {
  if(front){
    const u=t/.6,v=(t-.6)/.4;
    return t<.6 ? [arc(u,45,67,85,78),arc(u,-10,-1,46,61)]
      : [arc(v,78,71,24,9),arc(v,61,76,54,24)];
  }
  const u=t/.75,v=(t-.75)/.25;
  return t<.75 ? [arc(u,4,12,55,58),arc(u,-32,-63,-50,-18)]
    : [arc(v,58,59,38,20),arc(v,-18,1,15,13)];
}

export function butterfly(scene,material,id,pigment) {
  const positions=[],colors=[],uvs=[],indices=[];
  const swallowtail=id===4;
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
  oval(0,0,-.011,.0031,.0033,.021,0x503630);
  oval(0,0,.006,.0048,.0057,.0094,0x332332);
  oval(0,.001,.015,.0046,.0048,.005,0x3e3134);
  for(const side of [-1,1]){
    oval(side*.0033,.0024,.016,.0022,.0024,.0029,0x1b141a);
    surface(5,10,(u,v)=>[
      side*(.0023+.006*v+.011*v*v)+.00065*sin(turn*u),
      .003+.011*v+.004*sin(PI*v)+.00065*cos(turn*u),.017+.025*v,0x231f25]);
    oval(side*.0193,.014,.042,.00135,.0013,.0022,0x432532);
    for(let j=0;j<3;j++){
      surface(3,4,(u,v)=>[
        side*(.002+.006*v)+.00043*cos(turn*u),
        -.002+.002*sin(PI*v)-.009*v,(j-1)*(.004+.008*v)+.00043*sin(turn*u),0x271b23]);
    }
    for(const front of [false,true]){
      surface(8,swallowtail ? 80 : 32,(r,t)=>{
        const [x,z]=outline(front,t);
        const scallop=front ? .006*(1-t) : .024;
        const edge=r+scallop*r**4*cos(turn*t*8);
        const offset=(t-.25)/.037;
        const tail=swallowtail && !front ? r**6*Math.exp(-offset*offset) : 0;
        const y=(front ? 1.4 : -1.4)+4*sin(r*PI)-3*r*r*(1-t)+4*tail;
        const span=2+(x-2)*edge+tail*(6+7*tail);
        return [side*span/1000,y/1000,(4+(z-4)*edge-24*tail)/1000,pigment];
      },front?id:-id);
    }
  }
  return meshFor(scene,'Butterfly '+id,material,{positions,colors,uvs,indices});
}

const postZ=5.41, perch=1.19;
function floatBy(mesh,t,i) {
  const side=i===0 ? -1 : 1;
  const phase=(t/(i===0 ? 12.9 : 16.4)+(i===0 ? .487 : .829))%1;
  const u=Math.max(0,(phase-.14)/.86);
  const a=turn*u-.73*sin(turn*u);
  const air=Math.min(1,(1-cos(a))*8);
  const clearance=.34*Math.max(0,sin(a))**2;
  const rise=air*(.218+clearance+.19*sin(a*2)+.066*sin(4.77*t+i));
  const x=side*(1.48+.39*(1-cos(a))+.076*(1-cos(3*a)));
  const z=postZ+1.32*sin(a)+.235*(1-cos(a));
  const dx=side*(.39*sin(a)+.228*sin(3*a));
  const dz=1.32*cos(a)+.235*sin(a);
  mesh.position.set(x,perch+rise,z);
  mesh.rotation.set(air*(.12*cos(2*a)-.13),Math.atan2(dx,dz),side*air*(.34+.23*sin(3*a)));
  return air;
}
function circleCourt(mesh,t) {
  const a=t*.384+.72;
  mesh.position.set(1.99*sin(a),1.01+.32*sin(3*a)+.077*cos(t*3.71),-3.35+1.99*cos(a));
  mesh.rotation.set(.16*cos(3*a),Math.atan2(cos(a),-sin(a)),.39+.18*cos(a));
  return 1;
}

function lanterns(scene) {
  const positions=[],uvs=[],indices=[];
  const sites=[
    [-2.85,.87,7.16],[3.1,1.13,7.75],[2.67,.67,4.19],[-3.96,.97,3.37],
    [6.28,.77,1.43],[-7.8,.36,-2.24],[4.8,1.28,-4.6],[-3.84,.89,-5.22],
    [-8.21,.94,5.42],[8.79,.62,5.2],[11.74,1.2,-2.7],[-12.1,.81,2.78],
  ];
  const density=13;
  for(const [x,y,z] of [...sites,...Array(25*density).fill([0,0,0])]){
    const n=positions.length/3;
    for(let i=0;i<4;i++)positions.push(x,y,z);
    uvs.push(-1,-1,1,-1,1,1,-1,1);
    indices.push(n,n+1,n+2,n,n+2,n+3);
  }
  const material=new ShaderMaterial({
    name:'Firefly glow', uniforms:{seconds:{value:0},hour:{value:0}},
    side:DoubleSide, transparent:true, blending:AdditiveBlending, depthWrite:false,
    vertexShader:`
      precision highp float;
      uniform float seconds,hour;
      varying vec2 offset;
      varying float glow;
      void main(){
        float p=position.x+2.17*position.z;
        float t=seconds*(.56+.086*sin(p))+p;
        vec3 drift=vec3(.39*sin(t),.17*cos(1.51*t),.37*sin(.73*t+p));
        vec4 q=viewMatrix*vec4(position+drift,1.);
        float d=length(q.xyz);
        float blink=.5+.5*cos(t*2.89+.73*sin(p+t*1.4));
        glow=(.02+.96*pow(blink,4.))*smoothstep(.85,1.82,d);
        glow*=(hour<1.5 ? .57 : .93)*(1.-smoothstep(14.,27.,d));
        offset=uv;
        q.xy+=uv*clamp(.018*d,.065,.19);
        gl_Position=projectionMatrix*q;
      }`,
    fragmentShader:`
      precision highp float;
      varying vec2 offset;
      varying float glow;
      void main(){
        float d=dot(offset,offset);
        float core=exp(-d*132.);
        vec3 light=mix(vec3(.83,1.,.27),vec3(1.,1.,.79),core);
        gl_FragColor=vec4(light,glow*(1.49*core+.27*exp(-d*5.)));
      }`,
  });
  const mesh=meshFor(scene,'Fireflies',material,{positions,uvs,indices,colors:null});
  mesh.frustumCulled=false;
  const point=mesh.geometry.attributes.position;
  let col=Infinity,row=Infinity;
  function follow(eye) {
    const i=Math.round(eye.x/TILE),j=Math.round(eye.z/TILE);
    if(i===col && j===row)return;
    col=i;row=j;
    const dx=originAt(i*TILE),dz=originAt(j*TILE);
    const start=dx || dz ? sites.length : 0;
    let n=sites.length;
    for(let u=i-2;u<=i+2;u++)for(let v=j-2;v<=j+2;v++){
      const rand=randomFor(u-851,v+210);
      for(let s=0;s<density;s++){
        const x=(u+rand()-.5)*TILE,z=(v+rand()-.5)*TILE;
        const y=elevation(x,z)+.57+rand()*1.36;
        if(x*x+z*z<17**2)continue;
        for(let k=0;k<4;k++)point.setXYZ(4*n+k,x-dx,y,z-dz);
        n++;
      }
    }
    point.needsUpdate=true;
    mesh.geometry.setDrawRange(6*start,6*(n-start));
  }
  return {mesh,follow};
}

export function wildlife(scene,camera) {
  const wings=scales(), fold=wings.uniforms.fold.value;
  const insects=[0x59c8ff,0xff9529,0xffefbe].map((color,i)=>butterfly(scene,wings,i+1,color));
  const {mesh:lights,follow}=lanterns(scene);
  function update(t,hour=0,reading=false) {
    const eye=camera.position;
    lights.visible=!reading && hour>0;
    if(lights.visible)follow(eye);
    lights.material.uniforms.seconds.value=t;
    lights.material.uniforms.hour.value=hour;
    for(let i=0;i<insects.length;i++){
      const mesh=insects[i];
      const air=i===2 ? circleCourt(mesh,t) : floatBy(mesh,t,i);
      const clear=eye.distanceTo(mesh.position)>.93;
      mesh.visible=!reading && hour<2 && clear;
      const beat=t*(32+i*3.18)+.18*sin(t*5.7)+i*1.86;
      const glide=Math.max(0,sin(t*1.58+i*2.3))**3;
      const flare=.35+.75*sin(beat)*(1-glide);
      const rest=1.2+.163*cos(t*1.89);
      const angle=rest+(flare-rest)*air;
      if(i===0)fold.x=angle;
      if(i===1)fold.y=angle;
      if(i===2)fold.z=angle;
    }
    wings.uniforms.hour.value=hour;
  }
  update(0);
  return {
    update,
    dispose() {
      for(const mesh of [...insects,lights]){
        mesh.removeFromParent();
        mesh.geometry.dispose();
      }
      lights.material.dispose();
      wings.dispose();
    },
  };
}
