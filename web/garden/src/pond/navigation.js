import { BATCH, locationOf } from '../sanctuary/plan.js';
export { BATCH, eventOn, recordedOn, filtered } from '../sanctuary/plan.js';

export const clamp=(v,min,max)=>Math.min(max,Math.max(min,v));
export const PLACES={
  lake:{name:'Lily pond', angle: .64},
  books:{name:'East bank', angle: 1.87},
  glass:{name:'North garden', angle: Math.PI},
  tree:{name:'Fern grove', angle: -1.87},
  lights:{name:'Cherry walk', angle: -.64},
};
export const benches=[[9,8.97,-2.78],[-9,8.97,2.78],[-7,-9.65,.31],[7,-9.65,-.31]];
const trunks=[[-5.6,7.6],[5.6,7.6]];

// The first person camera follows the same arch as the planks.
export function floorAt(x,z) {
  if(Math.hypot(x/22,z/17)>1)return null;
  if(Math.abs(x)<1.06)return .92*Math.max(0,1-(z/6.5)**2);
  if(Math.abs(z)<6.65 && Math.abs(x)<1.68)return null;
  if(Math.hypot(x/14.65,z/6.94)<1)return null;
  for(const [a,b] of trunks)if(Math.hypot(x-a,z-b)<.67)return null;
  for(const [a,b] of benches)if(Math.hypot(x-a,z-b)<.82)return null;
  return 0;
}
const position=(a,band=0)=>[(16.65+band)*Math.sin(a),(8.8+band)*Math.cos(a)];

export function beds(records) {
  const counts=new Map();
  return records.slice(0,BATCH).map(record=>{
    const place=locationOf(record),i=counts.get(place)||0;
    counts.set(place,i+1);
    const row=Math.floor(i/16),col=(i%16);
    const gap=place==='glass'?.138:.032;
    const angle=PLACES[place].angle+(col%2?1:-1)*(gap+.064*Math.floor(col/2));
    const [x,z]=position(angle,2.55+row*.72);
    let [u,v]=position(angle,1.02+row*.72);
    if(floorAt(u,v)===null){
      for(const delta of [.076,-.076,.134,-.134]) {
        [u,v]=position(angle+delta,1.02+row*.72);
        if(floorAt(u,v)!==null)break;
      }
    }
    return {record,place,x,y:0,z,eye:[u,1.64,v]};
  });
}

// Keep both entrance cuttings in frame on tall displays. Only reframe
// before the first step or after an explicit return to the entrance.
export function entranceZ(aspect,fov) {
  const spread=aspect*Math.tan(fov/2);
  return clamp(7.84+2.72/spread,11.5,16.6);
}

export function walker() {
  const p={};
  function go(key) {
    if(key==='start') Object.assign(p,{x:0,z:11.5,yaw:0,pitch:-.114});
    else {
      const a=PLACES[key].angle,[x,z]=position(a);
      Object.assign(p,{x,z,yaw:Math.atan2(-x,z),pitch:-.16});
    }
  }
  go('start');
  function step(dt,keys,{x=0,y=0,pace=1,turn=1}={}) {
    const held=k=>Number(keys.has(k));
    const forward=held('w')-held('s')+y,side=held('d')-held('a')+x;
    p.yaw+=(held('right')-held('left'))*dt*1.56*turn;
    p.pitch=clamp(p.pitch+(held('up')-held('down'))*dt*1.15*turn,-1.42,1.42);
    const distance=(held('shift')?4.6:2.48)*pace*dt/Math.max(1,Math.hypot(forward,side));
    const dx=(side*Math.cos(p.yaw)+forward*Math.sin(p.yaw))*distance;
    const dz=(-forward*Math.cos(p.yaw)+side*Math.sin(p.yaw))*distance;
    // Small steps let the camera slide alongside the curved shore and rails.
    const steps=Math.max(1,Math.ceil(distance/.06));
    for(let i=0;i<steps;i++) {
      if(floorAt(p.x+dx/steps,p.z)!==null)p.x+=dx/steps;
      if(floorAt(p.x,p.z+dz/steps)!==null)p.z+=dz/steps;
    }
  }
  return {p,go,step};
}
