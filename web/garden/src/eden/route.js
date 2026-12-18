import { floorAt, walkable } from './navigation.js';
import { elevation } from './trails.js';

const valid = p => Number.isFinite(p?.x) && Number.isFinite(p?.z) && floorAt(p.x, p.z) !== null;
const distance = (a, b) => Math.hypot(a.x - b.x, a.z - b.z);

function clear(a, b) {
  const dx = b.x - a.x, dz = b.z - a.z;
  const length = Math.hypot(dx, dz);
  const steps = Math.max(2, Math.ceil(length / .045));
  for (let i = 1; i < steps; i++) {
    const f = i / steps;
    const x = a.x + dx * f, z = a.z + dz * f;
    const margin = Math.min(.035 / length, f * .25, (1 - f) * .25);
    if (!walkable(x, z) ||
        !walkable(x - dz * margin, z + dx * margin) ||
        !walkable(x + dz * margin, z - dx * margin)) return false;
  }
  return true;
}

const spacing = .5;
function cell(cells, x, z) {
  const key = x + ',' + z;
  if (!cells.has(key)) cells.set(key, walkable(x,z) ? { x, z } : null);
  return cells.get(key);
}

function nearby(cells,p) {
  const x = Math.round(p.x / spacing) * spacing;
  const z = Math.round(p.z / spacing) * spacing;
  const result = [];
  for (let i = -1; i <= 1; i++) {
    for (let j = -1; j <= 1; j++) {
      const q = cell(cells,x + i * spacing, z + j * spacing);
      if (q && q !== p && clear(p, q)) result.push(q);
    }
  }
  return result;
}

function simplify(path) {
  const result = [];
  for (let i = 0; i < path.length - 1;) {
    let j = path.length - 1;
    while (j > i + 1 && !clear(path[i], path[j])) j--;
    const { x, z } = path[j];
    if (x !== path[i].x || z !== path[i].z) result.push({ x, z });
    i = j;
  }
  return result;
}

export function route(from, to) {
  if (!valid(from) || !valid(to) || !distance(from,to) || distance(from,to)>48) return [];
  if (clear(from, to)) return [{ x: to.x, z: to.z }];
  const cells=new Map();
  const ends = new Set(nearby(cells,to));
  if(!ends.size)return [];
  const open = [], costs = new Map(), previous = new Map();
  function enqueue(point, cost, parent) {
    if (cost >= (costs.get(point) ?? Infinity)) return;
    costs.set(point, cost);
    previous.set(point, parent);
    const score = cost + distance(point, to);
    let lo = 0, hi = open.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (open[mid].score >= score) lo = mid + 1;
      else hi = mid;
    }
    open.splice(lo, 0, { point, cost, score });
  }
  for (const point of nearby(cells,from)) enqueue(point, distance(from, point), null);
  while (open.length && cells.size<=8192) {
    const { point, cost } = open.pop();
    if (cost !== costs.get(point)) continue;
    if (ends.has(point)) {
      const path = [to];
      for (let p = point; p; p = previous.get(p)) path.push(p);
      path.push(from);
      return simplify(path.reverse());
    }
    point.links ??= nearby(cells,point);
    for (const next of point.links) enqueue(next, cost + distance(point, next), point);
  }
  return [];
}

export function groundPoint(p, u, v, fov, aspect) {
  if (!p || ![p.x, p.z, p.yaw, p.pitch, u, v, fov, aspect].every(Number.isFinite) ||
      u < 0 || u > 1 || v < 0 || v > 1 || fov <= 0 || fov >= Math.PI || aspect <= 0) return null;
  const scale = Math.tan(fov / 2);
  const right = (2 * u - 1) * aspect * scale;
  const up = (1 - 2 * v) * scale;
  const norm = Math.hypot(1, right, up);
  const forward = Math.cos(p.pitch) - up * Math.sin(p.pitch);
  const dx = (forward * Math.sin(p.yaw) + right * Math.cos(p.yaw)) / norm;
  const dz = (-forward * Math.cos(p.yaw) + right * Math.sin(p.yaw)) / norm;
  const dy = (Math.sin(p.pitch) + up * Math.cos(p.pitch)) / norm;
  if (dy >= 0) return null;
  const ground = floorAt(p.x, p.z);
  if (ground === null) return null;
  const eye = 1.64 + ground;
  const hit = t => ({ x: p.x + dx * t, z: p.z + dz * t });

  const flat=-1.64/dy;
  const target=hit(flat);
  if(flat<=30 && ground===0 && Math.hypot(target.x,target.z)<=18 && Math.hypot(p.x,p.z)<=18)
    return walkable(target.x,target.z) ? target : null;
  const above=t=>eye+t*dy-elevation(p.x+dx*t,p.z+dz*t);
  for(let high=.25;high<=30;high+=.25){
    if(above(high)>0)continue;
    let low=high-.25;
    for(let i=0;i<12;i++){
      const mid=(low+high)*.5;
      if(above(mid)>0)low=mid;
      else high=mid;
    }
    const land=hit(high);
    return walkable(land.x,land.z) ? land : null;
  }
  return null;
}
