import { clay, random, TAU } from './clay.js';

const level = -.29;
const { sin, cos, PI } = Math;

// Drifts follow the banks, with a few smaller groups breaking away from them.
// Centre, radii, turn, leaf count, flower count, flower colour, emergent lotus.
const drifts = [
  [-4.62, 4.22, 1.83,.78, .22, 28,5, 1,true],
  [ 4.52, 4.21, 1.68,.84,-.25, 27,4, 0,true],
  [-8.47, 2.74, 1.45,.74, .32, 15,2, 0],
  [ 8.52, 2.25, 1.57,.70,-.46, 15,2, 2],
  [-10.8, -.43, 1.09,1.51,-.14,17,2, 2],
  [ 9.73,-1.65, 1.62,.94, .35, 18,3, 1,true],
  [-6.81,-3.41, 2.12,.88,-.28, 23,3, 1,true],
  [ 4.68,-4.02, 1.77,.77, .24, 15,2, 0],
  [-3.26,-1.34, .73,.49, .38,   6,1, 0],
  [ 3.27,  .86, .64,.44,-.34,   5,1, 2],
  [ 6.65,  .08, .60,.38,-.46,   4,0, 2],
];
const greens = [0x49743d,0x638141,0x557740,0x59783f,0x36674a,0x416c41,0x7d873d];
// Shadow at the petal base, lit throat, petal body, rim and outer tips.
const petals = [
  [0xce996e,0xffedb8,0xfff4e7,0xfffaf3,0xf3cad2],
  [0xac505d,0xffd8b5,0xf898ac,0xffc5cc,0xe36b8f],
  [0xcb7928,0xffc844,0xffe886,0xfff4b8,0xffed9f],
];

function mix(a,b,f) {
  const channel = n => Math.round(((a>>n)&255)*(1-f)+((b>>n)&255)*f);
  return channel(16)*65536+channel(8)*256+channel(0);
}

function leaf(c,rand,{x,z,r},raised) {
  const phase=rand()*TAU;
  const dye=raised ? 0x4d8060 : r<.15 && rand()<.34 ? 0x8b5735 : greens[Math.floor(rand()*greens.length)];
  const top=level+(raised ? .085+.14*rand() : .008+.009*rand());
  const basin=raised ? .28 : .021;
  const incline=raised ? .255 : .012;
  const width=.83+.18*rand();
  const notch=raised ? 0 : .052+.16*rand();
  const n=raised || (z>2 && Math.abs(x)<7) ? 24 : 18;
  const wave=rand()*TAU;
  const ribs=[];
  // Water lilies are cleft to the centre. The taller, peltate lotus leaves
  // have an unbroken, rippling lip which rises above a cupped centre.
  for(let i=0;i<=n;i++){
    const a=phase+notch+(TAU-2*notch)*i/n;
    const lobe=raised ? 1 : 1-.28*Math.exp(-.91*Math.min(i,n-i));
    const radius=r*lobe*(1+.034*sin(a*3+wave)+.023*cos(a*8+phase));
    const rise=r*(incline*cos(a-wave)+basin+.026*sin(5*a+wave)+.014*sin(7*a));
    const point=(t,h)=>[x+sin(a)*radius*t,top+h,z+cos(a)*radius*t*width];
    ribs.push([point(.52,rise*.38),point(.963,rise*.88),point(1,rise+.003),
      point(1,rise-.006)]);
  }
  const heart=[x,top,z];
  if(raised) c.rod(0x527137,[x+.053,level-.034,z-.065],heart,.008,.005,5);
  const tint=mix(dye,0xc8ca6d,.34);
  for(let i=0;i<n;i++) {
    const [a,b,d,e]=ribs[i], [f,g,h,k]=ribs[i+1];
    const wash=mix(dye,0xc2bd68,.045+.035*sin(i*2.1+wave));
    c.tri(wash,heart,a,f);
    c.quad(dye,a,b,g,f);
    c.quad(mix(wash,0xd7c264,.13),b,d,h,g);
    c.quad(mix(dye,0x3c2122,.53),d,e,k,h);
    if(i%2===0) {
      // Follow the same sections as the blade to keep the veins attached.
      const line=(p,q,w)=>[p[0]+(q[0]-p[0])*w,p[1]+(q[1]-p[1])*w+.0011,p[2]+(q[2]-p[2])*w];
      const base=line(heart,a,.042), mid=line(a,f,.008);
      c.tri(tint,base,mid,line(a,f,.135));
      c.tri(tint,mid,line(b,g,.04),line(a,f,.135));
      c.tri(mix(dye,tint,.66),line(a,f,.07),line(b,g,.65),line(a,f,.157));
    }
  }
}

function flower(c,rand,{x,z,r},palette,lotus,bud=false) {
  const hue=petals[palette];
  const turn=TAU*rand(), tilt=.06+.31*rand();
  const lift=lotus ? .24+.20*rand() : bud ? .074 : .017+.034*rand();
  const y=level+lift;
  const size=r*(bud ? .81 : 1);
  const lean=tilt*size;
  c.rod(0x698044,[x+lean,level-.035,z-.048],[x,y+.011,z],.009,.006,6);
  // A petal bends upwards from its base and rolls in at both margins.
  function petal(a,length,rise,width,dyes) {
    const twist=(rand()-.5)*.4;
    function point(t,u) {
      const radius=size*(.082+length*(t+.09*sin(t*PI)));
      const h=size*(rise*(.35*t+.65*t*t)+.081*u*u*sin(PI*t));
      const w=size*width*u*sin(PI*t)**.72;
      const theta=a+twist*t;
      return [x+radius*sin(theta)+w*cos(theta),y+h+radius*tilt*cos(theta-turn),
        z+radius*cos(theta)-w*sin(theta)];
    }
    const base=point(0,0),tip=point(1,0);
    const section=t=>[-1,0,1].map(u=>point(t,u));
    const p=section(.29),q=section(.59),s=section(.845);
    for(let j=0;j<2;j++){
      c.tri(dyes[0],base,p[j],p[j+1]);
      c.quad(dyes[1],p[j],q[j],q[j+1],p[j+1]);
      c.quad(dyes[2+j],q[j],s[j],s[j+1],q[j+1]);
      c.tri(dyes[4],s[j],tip,s[j+1]);
    }
  }
  const sepals=[0x3d5126,0x67743c,0x728a42,0x90a453,0x839143];
  if(bud){
    for(let i=0;i<6;i++) petal(turn+TAU*i/6,.051,1.16,.282,hue);
    for(let i=0;i<5;i++) petal(turn+TAU*i/5,.15,.91+.16*rand(),.39,sepals);
    return;
  }
  for(let i=0;i<5;i++) petal(turn+TAU*i/5,.72,.14,.249,sepals);
  const opening=.79+rand()*.26;
  const tiers=lotus ? [[9,.91,.51,.304],[7,.69,.78,.298],[5,.427,.87,.228]]
    : [[11,.938,.325,.207],[9,.81,.502,.193],[7,.551,.633,.15]];
  for(const [index,[count,length,rise,width]] of tiers.entries()) {
    for(let i=0;i<count;i++){
      const angle=turn+TAU*(i+rand()*.21)/count+index*2.4;
      const dye=hue.map(tone=>mix(tone,0xfff1dc,.12*index+.14*rand()));
      petal(angle,length*opening*(.92+.15*rand()),rise*(1.89-opening+.18*rand()),width,dye);
    }
  }
  // Golden filaments surround the seed head, with anthers tipped in pollen.
  const centre=[x,y+.21*size,z];
  c.rod(0xd78b25,[x,y,z],centre,size*.14,size*.175,11);
  for(let i=0;i<15;i++){
    const a=TAU*i/15;
    const point=(t,h)=>[x+sin(a)*size*t,y+size*h,z+cos(a)*size*t];
    const anther=point(.258,.279+.094*rand());
    c.rod(i%2 ? 0xf1a322 : 0xffcb41,point(.137,.064),anther,.005,.003,3);
    c.tri(0xffea85,anther,point(.31,.255),point(.21,.232));
  }
  if(lotus){
    c.rod(0xebba39,centre,[x,y+.32*size,z],size*.093,size*.155,9);
    for(let i=0;i<6;i++){
      const a=TAU*i/6;
      c.oval(0xa57b2f,x+sin(a)*size*.1,y+.321*size,z+cos(a)*size*.1,.003,.002,.003,0,4,2);
    }
  }
}

// Still water carries the movement in the reflections. All drifts share a
// single static mesh and the garden's daylight material.
export function lilies(scene,material) {
  const c=clay(), rand=random(17529);
  const occupied=[];
  for(const [cx,cz,rx,rz,bearing,leaves,flowers,colour,lotus] of drifts){
    function place(radius,space=1) {
      for(let trial=0;trial<48;trial++){
        const angle=rand()*TAU, distance=Math.sqrt(rand());
        const dx=cos(angle)*rx*distance,dz=sin(angle)*rz*distance;
        const x=cx+dx*cos(bearing)-dz*sin(bearing);
        const z=cz+dx*sin(bearing)+dz*cos(bearing);
        const r=radius*(1-.009*trial);
        if(Math.abs(x)<2.14+r || ((Math.abs(x)+r)/14)**2+((Math.abs(z)+r)/6.15)**2>.97) continue;
        if(occupied.some(p=>Math.hypot(p.x-x,p.z-z)<(p.r+r)*space)) continue;
        const point={x,z,r};
        occupied.push(point);
        return point;
      }
    }
    for(let i=0;i<flowers;i++){
      const point=place(.139+.07*rand());
      const emergent=lotus && i<Math.ceil(flowers*.55);
      if(point) flower(c,rand,point,colour,emergent);
    }
    if(flowers>1){
      const bud=place(.104);
      if(bud)flower(c,rand,bud,colour,lotus,true);
    }
    for(let i=0;i<leaves;i++){
      const mature=i<leaves*.55;
      const point=place(mature ? .214+.106*rand() : .095+.094*rand(),.904);
      if(point)leaf(c,rand,point,lotus&&i<3);
    }
  }
  c.finish('Water lilies and lotus',scene,material);
}
