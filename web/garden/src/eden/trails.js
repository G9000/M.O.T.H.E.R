import layout from './layout.json' with { type: 'json' };

export const TILE=16;
const span=2*TILE;
const { abs, cos, hypot, round, sin, PI }=Math;
const districts=['Rose meadows','Orchard walk','Bluebell wood','Sunlit fields'];

// Keep distant GPU coordinates small once the court is beyond the horizon.
export function originAt(value) {
  return Math.sign(value)*Math.max(0,Math.floor(Math.abs(value)/128)-1)*128;
}

export function nearGate(p) {
  const radius=Math.max(abs(p.x),abs(p.z));
  return radius>=10.4 && Math.min(abs(p.x),abs(p.z))<.86 &&
    p.x*sin(p.yaw)-p.z*cos(p.yaw)>.72*radius;
}

export const vistas=[...districts,'Lily pool'];

export function viewpoint(index) {
  if(index===4)return {x:16,z:41.5,yaw:Math.PI,pitch:-.216};
  const alongZ=index%2===0,sign=index<2?1:-1;
  const t=sign*24,cross=lane(t);
  const yaw=alongZ ? (sign>0 ? Math.PI : 0) : sign*Math.PI/2;
  return {x:alongZ?cross:t,z:alongZ?t:cross,yaw,pitch:-.08};
}

function smooth(t) {
  t=Math.max(0,Math.min(1,t));
  return t*t*(3-2*t);
}

function seedFor(x,z) {
  let h=Math.imul(x,0x9e3779b1)^Math.imul(z,0x85ebca77)^0x57a8df33;
  h=Math.imul(h^(h>>>16),0x7feb352d);
  h=Math.imul(h^(h>>>15),0x846ca68b);
  return (h^(h>>>16))>>>0;
}

export function randomFor(x,z) {
  let seed=seedFor(x,z);
  return ()=>((seed=Math.imul(seed,1664525)+1013904223>>>0)/4294967296);
}

export function district(x,z) {
  const i=round(x/span),j=round(z/span);
  if(i===0 && j===1)return 0;
  if(i===0 && j===-1)return 2;
  if(j===0 && i===1)return 1;
  if(j===0 && i===-1)return 3;
  return seedFor(i,j)%districts.length;
}

export function trailName(x,z) {
  if(hypot(x,z)<20)return 'Rose gates';
  const tile=features(round(x/TILE),round(z/TILE));
  return tile.pond ? vistas[4] : districts[district(x,z)];
}

// The curves meet at every crossing. The first few metres through each gate are straight.
export function lane(t,index=0) {
  const bend=sin(PI*t/span)*(3.4*sin(.075*t+1.71*index)+1.9*cos(.19*t-2.7*index));
  return index*span+bend*(index ? 1 : smooth((abs(t)-18)/10));
}

export function pathDistance(x,z) {
  return Math.min(abs(x-lane(z,round(x/span))),abs(z-lane(x,round(z/span))));
}

export function strollFrom(p) {
  const inside=hypot(p.x,p.z)<layout.outerBed && !nearGate(p);
  const alongZ=inside || abs(p.x-lane(p.z,round(p.x/span)))<=abs(p.z-lane(p.x,round(p.z/span)));
  const index=inside ? 0 : round((alongZ ? p.x : p.z)/span);
  let t=inside ? 10.73 : alongZ ? p.z : p.x;
  const ahead=alongZ ? -cos(p.yaw) : sin(p.yaw);
  const sign=index===0 ? Math.sign(t) : ahead<0 ? -1 : 1;
  return distance=>{
    const slope=(lane(t+.5,index)-lane(t-.5,index));
    t+=sign*distance/hypot(1,slope);
    const cross=lane(t,index);
    const tangent=(lane(t+1.4*sign,index)-lane(t-.4*sign,index))/1.8;
    const yaw=alongZ ? Math.atan2(tangent,-sign) : Math.atan2(sign,-tangent);
    const pitch=index ? -.085 : .045-.13*smooth((abs(t)-11)/6);
    return {x:alongZ ? cross : t,z:alongZ ? t : cross,yaw,pitch};
  };
}

function hill(x,z) {
  return (.83*sin(.096*x+.054*z)+.54*sin(.14*z-.038*x)+.21*cos(.22*x+.18*z)
    +1.26*sin(.043*x-.027*z))*smooth((hypot(x,z)-18)/15);
}

// Physics and scenery use the same handful of occupied spots in a tile.
const cache=new Map();
export function features(i,j) {
  const key=i+','+j;
  const found=cache.get(key);
  if(found)return found;
  const x=i*TILE,z=j*TILE,rand=randomFor(i,j);
  const trees=[];
  const pond=(i%2 && j%2 && hypot(x,z)>36 && ((i===1 && j===3) || rand()<.32))
    ? {x,z,r:4.4+1.45*rand(),level:hill(x,z)} : null;
  const gate=Math.abs(i)+Math.abs(j)===1;
  const arch=gate || (Math.abs(i+j)%2===1 && rand()<.23) ? archAt(i,j,gate) : null;
  const count=[5,6,10,3][district(x,z)];
  for(let n=0;n<count;n++){
    const tx=x+13.7*(rand()-.5),tz=z+13.7*(rand()-.5),size=.49+rand()*.76;
    if(hypot(tx,tz)<20 || pathDistance(tx,tz)<2.74 ||
       arch?.posts.some(p=>hypot(tx-p.x,tz-p.z)<2) ||
       (pond && hypot(tx-x,tz-z)<pond.r+1.05) || trees.some(t=>hypot(t.x-tx,t.z-tz)<4.2))continue;
    trees.push({x:tx,z:tz,size,r:.59*size});
  }
  const tile={trees,pond,arch};
  if(cache.size>=128)cache.delete(cache.keys().next().value);
  cache.set(key,tile);
  return tile;
}

function archAt(i,j,gate) {
  const alongZ=!!(j%2);
  const t=(alongZ ? j : i)*(gate ? 15.42 : TILE);
  const index=(alongZ ? i : j)/2;
  const cross=lane(t,index),slope=lane(t+.5,index)-lane(t-.5,index);
  const x=alongZ ? cross : t,z=alongZ ? t : cross;
  const yaw=alongZ ? Math.atan(slope) : Math.atan2(1,slope);
  const size=gate ? .75 : .95;
  const posts=[-1,1].map(side=>({
    x:x+1.75*size*side*cos(yaw),z:z-1.75*size*side*sin(yaw),
  }));
  return {x,z,yaw,size,posts,gate};
}

export function elevation(x,z) {
  if(x*x+z*z<=18*18)return 0;
  const pond=features(round(x/TILE),round(z/TILE)).pond;
  const y=hill(x,z);
  if(!pond)return y;
  const edge=hypot(x-pond.x,z-pond.z)-pond.r;
  return pond.level-.34*(1-smooth((edge+1.2)/1.2))+(y-pond.level)*smooth(edge/1.9);
}

export function trailOpen(x,z) {
  if(x*x+z*z<18.4**2)return Math.min(abs(x),abs(z))<.86;
  const {trees,pond,arch}=features(round(x/TILE),round(z/TILE));
  if(pond && (x-pond.x)**2+(z-pond.z)**2<(pond.r+.09)**2)return false;
  for(const tree of trees)if((x-tree.x)**2+(z-tree.z)**2<tree.r**2)return false;
  if(arch?.posts.some(p=>(x-p.x)**2+(z-p.z)**2<.65**2))return false;
  return true;
}
