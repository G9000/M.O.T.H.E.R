import layout from './layout.json' with { type: 'json' };
import { elevation, trailName, trailOpen } from './trails.js';
import { BATCH, locationOf } from '../sanctuary/plan.js';
export { BATCH, eventOn, filtered, recordedOn } from '../sanctuary/plan.js';

export const clamp = (n, lo, hi) => Math.min(hi, Math.max(lo, n));
export const PLACES = {
  lake: { name: 'East arbor', angle: .64, holds: 'Reflections' },
  books: { name: 'Sun court', angle: 1.87, holds: 'Work & plans' },
  glass: { name: 'North grove', angle: Math.PI, holds: 'Other memories' },
  tree: { name: 'Fern walk', angle: -1.87, holds: 'Artifacts & keepsakes' },
  lights: { name: 'Rose walk', angle: -.64, holds: 'Pinned memories' },
};

const borders = Object.values(PLACES);
export function locationName({ x, z }) {
  if (outside(x,z)) return trailName(x,z);
  if (z > 5 && Math.abs(x) < 3.4) return 'Garden entrance';
  if (Math.hypot(x, z) < 8.4) return z < 0 || (z < 2.95 && Math.abs(x)<2.6) ? 'Statue court' : 'Rose arcade';
  const direction = Math.atan2(x, z);
  const facing = bed => Math.cos(bed.angle - direction);
  return borders.reduce((a, b) => facing(a) > facing(b) ? a : b).name;
}

const columns = [
  ...layout.gate.map(x => [x, layout.crossing]),
  ...layout.wings.flatMap(x => layout.bays.filter(z => z !== layout.crossing).map(z => [x, z])),
];
const obstacles = [
  ...columns.map(([x, z]) => [x, z, .77, .77]),
  ...layout.urns.map(([x, z]) => [x, z, .69, .69]),
  ...layout.cuttings.map(([x, z]) => [x, z, .55, .55]),
  [...layout.statue, 1.32, 1.32],
  ...[-1,1].map(side => [layout.statue[0]+side*1.26,layout.statue[1]-.50,.75,.64]),
  ...layout.islands.map(([x, z, w, d]) => [x, z, w + .09, d + .09]),
];
export const outside = (x,z) => x*x+z*z > layout.outerBed**2;

export function walkable(x, z) {
  if (!Number.isFinite(x) || !Number.isFinite(z)) return false;
  if (outside(x,z)) return trailOpen(x,z);
  for (const [u, v, w, d] of obstacles)
    if (((x-u)/w)**2 + ((z-v)/d)**2 < 1) return false;
  return true;
}

export function floorAt(x,z) {
  return walkable(x,z) ? elevation(x,z) : null;
}

export function occluded(eye, stop) {
  for (const [x,z,w,d] of obstacles) {
    const dx = (stop.x-eye.x)/w, dz = (stop.z-eye.z)/d;
    const u = (x-eye.x)/w, v = (z-eye.z)/d;
    const t = (dx*u+dz*v)/(dx*dx+dz*dz);
    if (t>0 && t<.97 && (u-t*dx)**2 + (v-t*dz)**2 < .72) return true;
  }
  return false;
}

const point = (a, radius) => [radius * Math.sin(a), radius * Math.cos(a)];
export function beds(records) {
  const counts = new Map();
  return records.slice(0,BATCH).map(record => {
    const place = locationOf(record), i = counts.get(place) || 0;
    counts.set(place,i+1);
    const row = Math.floor(i/16), col = i%16;
    const angle = PLACES[place].angle + (col%2 ? 1 : -1) * (.034 + Math.floor(col/2)*.066);
    const radius = layout.innerBed + .54 + row*.68;
    const [x,z] = point(angle,radius);
    const [u,v] = point(angle,Math.max(10.08,radius-1.48));
    return { record, place, x, y:.018, z, eye:[u,1.64,v] };
  });
}

export function entrance(aspect) {
  const fov = clamp(1.006*Math.pow(1/aspect,.26),1.006,1.39);
  const spread = aspect*Math.tan(fov/2);
  const z = clamp(layout.cuttings[0][1]+2.38/spread,10.48,14.46);
  const x = -.46*clamp((aspect-.5)*1.6,0,1);
  return { x, z, yaw:Math.atan2(.08-x,z-layout.statue[1]), pitch:Math.atan2(1.35,z-layout.statue[1]) };
}

export function statueView(aspect) {
  const [x,z]=layout.statue;
  const distance=clamp(4.38/aspect,4.26,6.22);
  return {x,z:z+distance,yaw:0,pitch:Math.atan2(.56,distance)};
}

export function walker() {
  const p = {};
  function go(key, aspect=1.6) {
    if (key==='start') Object.assign(p,entrance(aspect));
    else if (key==='court') Object.assign(p,statueView(aspect));
    else {
      const { angle } = PLACES[key];
      const [x,z] = point(angle,9.86);
      Object.assign(p,{x,z,yaw:Math.atan2(x,-z),pitch:-.29});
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
    const steps=Math.max(1,Math.ceil(distance/.06));
    for(let i=0;i<steps;i++) {
      if(walkable(p.x+dx/steps,p.z))p.x+=dx/steps;
      if(walkable(p.x,p.z+dz/steps))p.z+=dz/steps;
    }
  }
  return {p,go,step};
}
