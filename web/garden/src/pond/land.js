import { Texture } from '@babylonjs/core/Materials/Textures/texture.js';
import { clay, TAU, random } from './clay.js';
import { makeMaterial } from './sun.js';
import { planting } from './models.js';
import sand from './models/gravel.webp?inline';
import moss from './models/moss.webp?inline';

export function grounds(scene,solid) {
  const canvas=document.createElement('canvas');
  canvas.width=canvas.height=1024;
  const ctx=canvas.getContext('2d');
  ctx.fillStyle='#fff';
  ctx.fillRect(0,0,1024,1024);
  ctx.translate(512,512);
  ctx.scale(20,20);
  function shade(x,z,r) {
    const gradient=ctx.createRadialGradient(x,z,0,x,z,r);
    gradient.addColorStop(0,'rgba(0,0,0,.78)');
    gradient.addColorStop(1,'rgba(0,0,0,0)');
    ctx.fillStyle=gradient;
    ctx.fillRect(x-r,z-r,2*r,2*r);
  }
  const updatePlants=planting(scene,shade);
  for(const x of [-5.6,5.6])shade(x,7.6,2.7);
  const ground=makeMaterial(scene,'Gravel and moss',`
    varying vec3 vPoint;
    uniform sampler2D gravel,grass,ambient;
    void main(){
      vec2 p=vPoint.xz;
      float distanceToEye=length(vPoint-eye);
      float bank=length(p/vec2(16.65,8.8))-.085*exp(-pow(abs(abs(p.x)-5.5)/2.,2.));
      float irregular=.35*noise(p*1.9)+.26*noise(p*7.)+.11*noise(p*29.)-.35;
      float path=abs(p.x+.75*sin(max(0.,abs(p.y)-10.)*.48))-1.16;
      path=min(path,abs(bank-1.)*10.-.76);
      float sand=smoothstep(-.24,.24,path+irregular);
      vec3 leaf=texture2D(grass,p*.195).rgb;
      vec3 earth=texture2D(gravel,p*.326).rgb*vec3(1.33,1.62,1.93);
      vec3 lawn=leaf*vec3(.72,1.18,.81)+vec3(.01,.08,.075);
      lawn*=.77+.4*noise(p*.63);
      vec3 col=mix(earth,lawn,sand);
      col*=mix(vec3(.59,.69,.79),vec3(1.18,1.11,1.03),patches(vPoint));
      col*=.6+.4*smoothstep(-.26,0.,vPoint.y);
      col*=texture2D(ambient,clamp(p/51.2+.5,0.,1.)).r;
      gl_FragColor=vec4(mix(tint(col),mist(),.9*smoothstep(11.,57.,distanceToEye)),1.);
    }`,{samplers:['gravel','grass','ambient']});
  ground.setTexture('gravel',new Texture(sand,scene,false,false));
  ground.setTexture('grass',new Texture(moss,scene,false,false));
  ground.setTexture('ambient',new Texture(canvas.toDataURL(),scene,false,false));
  const b=clay();
  const point=(a,r,h)=>[(14+r)*Math.sin(a),h,(6.15+r)*Math.cos(a)];
  for(let i=0;i<156;i++){
    const a=i*TAU/156,c=(i+1)*TAU/156;
    let first=point(a,-.45,-.68),last=point(c,-.45,-.68);
    for(const [r,h] of [[.35,0],[12,0],[18,.6],[24,2.3],[45,4]]){
      const height=t=>h*(1+.35*Math.sin(t*7)+.165*Math.cos(t*12));
      const next=point(a,r,height(a)),end=point(c,r,height(c));
      b.quad(0xffffff,first,next,end,last);
      first=next;last=end;
    }
  }
  b.finish('Garden paths',scene,ground);
  // Fallen cherry petals cluster in the lee of the planks and path edges.
  const petals=clay(),randomPetal=random(224);
  for(let i=0;i<560;i++) {
    const a=randomPetal()*TAU;
    const u=Math.sin(a),v=Math.cos(a);
    const x=(randomPetal()-.5)*13,z=6.42+randomPetal()*4.28;
    if(Math.abs(x)<.86 && randomPetal()<.69)continue;
    const r=.009+randomPetal()*.017;
    const p=(s,t,y)=>[x+r*(s*u+t*v),y,z+r*(s*v-t*u)];
    const color=[0xf7aabb,0xffe2d7,0xffcad3,0xeb97b2][i%4];
    const tip=p(1,0,.011),base=p(-1,0,.004);
    for(const side of [-1,1])petals.quad(color,base,p(-.18,side*.58,.007),p(.72,side*.62,.008),tip);
  }
  petals.finish('Cherry petals',scene,solid);
  return (camera,hour,moved)=>{
    updatePlants(camera,hour,moved);
    ground.setVector3('eye',camera.position).setFloat('hour',hour);
  };
}
