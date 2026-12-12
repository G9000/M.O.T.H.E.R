import { floorAt } from './navigation.js';

const valid = p => Number.isFinite(p?.x) && Number.isFinite(p?.z) && floorAt(p.x, p.z) !== null;
const distance = (a, b) => Math.hypot(a.x - b.x, a.z - b.z);

// Sample more finely than a walking step. Check both sides of the segment too,
// so a shortcut can't graze a rounded bank, trunk or seat between samples.
// The margin tapers to allow a click right next to an obstacle.
function clear(a, b) {
  const dx = b.x - a.x, dz = b.z - a.z;
  const length = Math.hypot(dx, dz);
  const steps = Math.max(2, Math.ceil(length / .045));
  for (let i = 1; i < steps; i++) {
    const f = i / steps;
    const x = a.x + dx * f, z = a.z + dz * f;
    const margin = Math.min(.035 / length, f * .25, (1 - f) * .25);
    if (floorAt(x, z) === null ||
        floorAt(x - dz * margin, z + dx * margin) === null ||
        floorAt(x + dz * margin, z - dx * margin) === null) return false;
  }
  return true;
}

// The garden layout is fixed. Cache only the half-metre grid cells and links
// explored by a walk, keeping the search state local to each new destination.
const spacing = .5, cells = new Map();
function cell(x, z) {
  const key = x + ',' + z;
  if (!cells.has(key)) cells.set(key, floorAt(x, z) === null ? null : { x, z });
  return cells.get(key);
}

function nearby(p) {
  const x = Math.round(p.x / spacing) * spacing;
  const z = Math.round(p.z / spacing) * spacing;
  const result = [];
  for (let i = -1; i <= 1; i++) {
    for (let j = -1; j <= 1; j++) {
      const q = cell(x + i * spacing, z + j * spacing);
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
  if (!valid(from) || !valid(to) || !distance(from, to)) return [];
  if (clear(from, to)) return [{ x: to.x, z: to.z }];
  const ends = new Set(nearby(to));
  const open = [], costs = new Map(), previous = new Map();
  function enqueue(point, cost, parent) {
    if (cost >= (costs.get(point) ?? Infinity)) return;
    costs.set(point, cost);
    previous.set(point, parent);
    // A* with a Euclidean lower bound. Keep the smallest score at the end.
    const score = cost + distance(point, to);
    let lo = 0, hi = open.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (open[mid].score >= score) lo = mid + 1;
      else hi = mid;
    }
    open.splice(lo, 0, { point, cost, score });
  }
  for (const point of nearby(from)) enqueue(point, distance(from, point), null);
  while (open.length) {
    const { point, cost } = open.pop();
    if (cost !== costs.get(point)) continue;
    if (ends.has(point)) {
      const path = [to];
      for (let p = point; p; p = previous.get(p)) path.push(p);
      path.push(from);
      return simplify(path.reverse());
    }
    point.links ??= nearby(point);
    for (const next of point.links) enqueue(next, cost + distance(point, next), point);
  }
  return [];
}

// u,v are fractions of the canvas CSS bounds, measured from its top left.
// Construct the same right-handed ray as the walking camera without a renderer.
export function groundPoint(p, u, v, fov, aspect) {
  if (!valid(p) || ![p.yaw, p.pitch, u, v, fov, aspect].every(Number.isFinite) ||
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
  const eye = 1.64 + floorAt(p.x, p.z);
  const hit = t => ({ x: p.x + dx * t, z: p.z + dz * t });

  // Solve eye + dy*t = peak - k*(z + dz*t)^2 for the nearer face
  // of the arch. The rationalized root also works when dz is zero.
  const peak = floorAt(0, 0), k = peak / (6.5 ** 2);
  const a = k * dz * dz, b = dy + 2 * k * p.z * dz, c = eye - peak + k * p.z * p.z;
  const discriminant = b * b - 4 * a * c;
  if (b < 0 && discriminant >= 0) {
    const t = 2 * c / (Math.sqrt(discriminant) - b);
    const deck = hit(t);
    if (t <= 30 && floorAt(deck.x, deck.z) > 0) return deck;
  }
  const t = -eye / dy;
  if (t > 30) return null;
  const land = hit(t);
  return floorAt(land.x, land.z) === 0 ? land : null;
}
