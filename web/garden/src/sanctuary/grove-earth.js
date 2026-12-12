import * as T from 'three';
import { SHORE } from './plan.js';
import { TAU, random, vec } from './shapes.js';

export const trail = z => .39 * Math.sin((z - 12) * .74) + .09 * Math.sin(z * 1.4);
export const gap = (x, z) => {
  const r = Math.hypot(x, z);
  return Math.min(Math.abs(r - 12.7), Math.abs(r - 16.3), Math.abs(r - 19.8),
    Math.abs(x - (z > 0 ? trail(z) : 0)), Math.abs(z));
};

// A tile of broken, overlapping strokes, used in the soil and the bark.
// The per-vertex color supplies the broader pools of light and shade.
function patina() {
  if (typeof document === 'undefined') return null;
  const surface = document.createElement('canvas');
  surface.width = surface.height = 512;
  const g = surface.getContext('2d'), rnd = random(4412);
  g.fillStyle = '#e8e8e8';
  g.fillRect(0, 0, 512, 512);
  for (let i = 0; i < 20000; i++) {
    const s = i < 2500 ? 11 : i < 13000 ? 3 : 1;
    const w = (rnd() * 1.25 + .4) * s;
    g.fillStyle = rnd() < .6 ? 'rgba(255,255,255,.38)' : 'rgba(32,32,48,.16)';
    g.beginPath();
    g.ellipse(rnd()*512,rnd()*512,w*1.9,w*.65,rnd()*2.2,0,TAU);
    g.fill();
  }
  const texture = new T.CanvasTexture(surface);
  texture.wrapS = texture.wrapT = T.RepeatWrapping;
  texture.colorSpace = T.SRGBColorSpace;
  texture.anisotropy = 4;
  return texture;
}

function surfaceMaterial() {
  const map = patina();
  const material = new T.MeshLambertMaterial({ vertexColors: true, side: T.DoubleSide, map });
  material.addEventListener('dispose', () => map?.dispose());
  return material;
}

export function lawn() {
  const shape = new T.RingGeometry(SHORE, 86, 512, 128);
  shape.rotateX(-Math.PI / 2);
  const pos = shape.attributes.position;
  shape.setAttribute('color', new T.BufferAttribute(new Float32Array(pos.count * 3), 3));
  const mesh = new T.Mesh(shape, surfaceMaterial());
  mesh.name = 'Paths';
  mesh.position.y = .12;
  for (let i = 0; i < pos.count; i++) {
    const x = pos.getX(i), z = pos.getZ(i);
    const r = Math.hypot(x,z);
    // Keep close, detailed radial spacing where people can walk.
    const t = (r - SHORE) / (86 - SHORE), k = (SHORE + (86 - SHORE) * (.29 * t + .71 * t ** 3)) / r;
    pos.setXYZ(i, x*k, r*k > 37 ? Math.abs(Math.sin(x*k*.12)*Math.cos(z*k*.16))*2.1 : 0, z*k);
    shape.attributes.uv.setXY(i,x*k*.4,z*k*.4);
  }
  shape.computeVertexNormals();
  return mesh;
}

export function plantLawn(mesh, p) {
  const pos = mesh.geometry.attributes.position, colors = mesh.geometry.attributes.color;
  const base = new T.Color(p.grass), path = new T.Color('#977778'), color = new T.Color();
  const blue = new T.Color(p.tip), dark = new T.Color(p.shadow), amber = new T.Color('#ebb36d');
  const rand = random(192);
  for (let i = 0; i < pos.count; i++) {
    const x = pos.getX(i), z = pos.getZ(i);
    const near = z >= 12 && z <= 29 && Math.abs(x) < 4;
    const paving = near ? Math.abs(x - trail(z)) * .64 : gap(x, z);
    const shade = Math.max(0, 1 - Math.hypot(x + 25, z) / 10);
    const mottling = .8 + rand() * .23 + Math.cos(x * 1.9) * Math.sin(z * 1.3) * .12;
    const sun = Math.sin(x*1.3 + Math.sin(z*2.7)) * Math.cos(z*1.8);
    color.copy(base).lerp(blue, Math.max(0, sun)*.34).lerp(dark, shade*.7);
    color.lerp(path, T.MathUtils.smoothstep(1.03 - paving + .16 * rand(), .15, .69));
    if (near) {
      const lamp = Math.max(0, 1 - Math.abs(Math.abs(x)-1.94) / 2.5);
      color.lerp(amber, lamp * (.17 + .14*Math.cos((z - 16) * TAU / 2.8)));
    }
    color.multiplyScalar(mottling);
    colors.setXYZ(i, color.r, color.g, color.b);
  }
  colors.needsUpdate = true;
}

// Curving woody limbs, exposed roots and broken masonry share a single
// indexed mesh. Every cross-section carries its own grain and rim light.
export function masonry() {
  const positions = [], tex = [], colors = [], indices = [], randomize = random(7129);
  const color = new T.Color();
  function add(point, ink, u, v) {
    positions.push(point.x, point.y, point.z); colors.push(ink.r, ink.g, ink.b); tex.push(u,v);
  }
  function stitch(first, n) {
    for (let j = 0; j < n; j++) {
      const a = first + j, b = first + (j + 1) % n;
      indices.push(a, a+n, b, a+n, b+n, b);
    }
  }
  function branch(points, width, end = .016) {
    const spline = new T.CatmullRomCurve3(points.map(v => vec(...v)));
    const steps = (points.length - 1) * (width > .28 ? 5 : 2);
    const n = width > .4 ? 21 : width > .18 ? 13 : 7;
    const frame = spline.computeFrenetFrames(steps,false);
    const grain = Array.from({length:n}, () => randomize());
    for (let i = 0; i <= steps; i++) {
      const t = i / steps, center = spline.getPointAt(t);
      const radius = end + (width-end) * (1-t)**1.16;
      const first = positions.length / 3;
      for (let j = 0; j < n; j++) {
        const a = TAU*j/n + t * .93, groove = grain[j];
        const r = radius*(.84 + .26*groove + Math.sin(a*5+t*4)*.11);
        const q = center.clone().addScaledVector(frame.normals[i], Math.sin(a)*r)
          .addScaledVector(frame.binormals[i], Math.cos(a)*r);
        color.set('#554060').lerp(new T.Color('#ae7675'), groove**3*.81);
        color.multiplyScalar(.56 + groove * .53 + Math.sin(a * 7 + i*.37) * .1);
        add(q,color,j*.131,i*.069);
      }
      if (i) stitch(first-n,n);
    }
  }
  function rock(x, z, rx, rz, height, yaw, pigment) {
    const n = 10, wobble = Array.from({length:n}, () => .82+randomize()*.32);
    const first = positions.length / 3, base = new T.Color(pigment);
    for (let band = 0; band < 3; band++) {
      const r = [1,.985,.86][band], h = [0,height*.81,height][band];
      for (let j = 0; j < n; j++) {
        const a = TAU*j/n;
        const dx = Math.cos(a)*rx*r*wobble[j], dz = Math.sin(a)*rz*r*wobble[j];
        const u = x + Math.cos(yaw)*dx - Math.sin(yaw)*dz, v = z + Math.cos(yaw)*dz + Math.sin(yaw)*dx;
        color.copy(base).multiplyScalar([.28,.83,1.1][band]*(.83+randomize()*.31));
        add(vec(u,h,v),color,u*.83,v*.83);
      }
      if (band) stitch(first + n * (band-1),n);
    }
    add(vec(x,height+.01,z), base,x*.83,z*.83);
    for (let j = 0; j < n; j++) indices.push(first+3*n,first+2*n+(j+1)%n,first+2*n+j);
  }
  function finish() {
    const geometry = new T.BufferGeometry();
    geometry.setAttribute('position',new T.Float32BufferAttribute(positions,3));
    geometry.setAttribute('color',new T.Float32BufferAttribute(colors,3));
    geometry.setAttribute('uv',new T.Float32BufferAttribute(tex,2));
    geometry.setIndex(indices);
    geometry.computeVertexNormals();
    const mesh = new T.Mesh(geometry,surfaceMaterial());
    mesh.name = 'Twisted limbs and stepping stones';
    return mesh;
  }
  return { branch, rock, finish };
}
