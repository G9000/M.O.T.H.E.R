import { eligible, inArea } from '../garden/browse.js';
import { clamp } from './navigation.js';
import { route } from './route.js';

// A surprise walk never brings back a keepsake, even with the manual browsing switch enabled.
export function walkPool(records) {
  return inArea(records,{area:'all',includeKeepsakes:false})
    .filter(r => r.kind === 'memory' && r.status === 'active' && eligible(r));
}

export function makeWalk(pool, links, seen, start, random = Math.random) {
  const left = new Map(pool.map(r => [r.id,r]));
  const walk = [];
  const choose = items => {
    const fresh = items.filter(r => !seen.has(r.id));
    const options = fresh.length ? fresh : items;
    return options[Math.floor(random()*options.length)];
  };
  function add(record, reason, source = undefined) {
    walk.push({record, reason, source});
    left.delete(record.id);
  }
  if (!left.size) return walk;
  const fresh = pool.filter(r => !seen.has(r.id));
  const options = fresh.length ? fresh : pool;
  const pins = options.filter(r => r.pinned && r.basis !== 'model_inference');
  const accounts = options.filter(r => r.basis !== 'model_inference');
  const first = left.get(start) ?? choose(pins.length ? pins : accounts.length ? accounts : options);
  add(first, first.pinned ? 'Pinned memory' : 'First stop');
  while (left.size && walk.length < 3) {
    const linksHere = new Map();
    for (const {record} of walk.slice().reverse()) {
      for (const link of links.from(record.id,true)) {
        const id = link.record.id;
        if (!left.has(id)) continue;
        if (!linksHere.has(id) || (link.direct && !linksHere.get(id).direct))
          linksHere.set(id, {...link,source:record});
      }
    }
    const candidates = [...linksHere.values()];
    const saved = candidates.filter(item => item.direct);
    if (candidates.length) {
      const next = choose((saved.length ? saved : candidates).map(item=>item.record));
      const {reason,source} = linksHere.get(next.id);
      add(next,reason,source);
    } else add(choose([...left.values()]),'A different memory');
  }
  return walk;
}

const mix = (a,b,t) => a+(b-a)*t;
const ease = t => (3-2*t)*t*t;
const turn = (a,b) => Math.atan2(Math.sin(b-a),Math.cos(b-a));
const distance = (a,b) => Math.hypot(b.x-a.x,b.z-a.z);

// Aim a little below the bloom so both the wings and petals fit above the caption.
export function landingHeight(stop) {
  const depth = Math.hypot(stop.x-stop.eye[0],stop.z-stop.eye[2]);
  const pitch = Math.atan2(stop.crowns[0].center[1]-stop.eye[1],depth);
  return stop.eye[1]+depth*Math.tan(pitch-.115);
}

export function flightPath(from,stop) {
  const start = {...from};
  const end = {x:stop.eye[0],z:stop.eye[2]};
  const steps = route(start,end);
  if (!steps.length && distance(start,end)>.001) return null;
  const points = [start,...steps];
  const lengths = [0];
  for (let i=1;i<points.length;i++) lengths.push(lengths[i-1]+distance(points[i-1],points[i]));
  const length = lengths[lengths.length-1];
  function point(d) {
    if (d<=0) return start;
    if (d>=length) return end;
    const i = lengths.findIndex(value=>value>=d);
    const t = (d-lengths[i-1])/(lengths[i]-lengths[i-1]);
    const a=points[i-1], b=points[i];
    return {x:mix(a.x,b.x,t),z:mix(a.z,b.z,t)};
  }
  const facing = Math.atan2(stop.x-end.x,end.z-stop.z);
  const tilt = Math.atan2(landingHeight(stop)-stop.eye[1],distance(end,stop));
  // Look through each turn without rounding the collision-tested walking line.
  function direction(d) {
    if (length<.01) return facing;
    const a=point(d-.4), b=point(d+1.65);
    return Math.atan2(b.x-a.x,a.z-b.z);
  }
  const intro = .46 + Math.abs(turn(start.yaw,direction(0)))*.55;
  const cruise = .4*length;
  const outro = .78 + Math.abs(turn(direction(length),facing))*.5;
  const duration = intro + cruise + outro;
  function at(seconds) {
    const takeoff=ease(clamp(seconds/intro,0,1));
    const landing=ease(clamp((seconds-intro-cruise)/outro,0,1));
    const d=length*ease(clamp((seconds-intro)/Math.max(.001,cruise),0,1));
    const {x,z}=point(d);
    const heading=direction(d);
    const yaw=heading-turn(start.yaw,heading)*(1-takeoff)+turn(heading,facing)*landing;
    const pitch=mix(mix(start.pitch,-.065,takeoff),tilt,landing);
    return {x,z,yaw:takeoff===0?start.yaw:yaw,pitch,takeoff,landing};
  }
  return { at, duration, stop };
}
