import * as T from 'three';
import { SHORE } from './plan.js';
import { TAU, atelier, halos, random } from './shapes.js';

const PALETTE = {
  Spring: { grass: '#87a981', leaves: ['#447766', '#719570', '#abc080'], bloom: ['#c981a5', '#efacbf', '#f7cdd9'] },
  Summer: { grass: '#659174', leaves: ['#365863', '#467768', '#689573'], bloom: ['#78559c', '#b280cf', '#efc0ed'] },
  Autumn: { grass: '#ae9262', leaves: ['#923d4b', '#bc6546', '#da8e42'], bloom: ['#b74e56', '#f78c6e', '#fcc268'] },
  Winter: { grass: '#d3dce1', leaves: ['#38526a', '#627984', '#c4d3dc'], bloom: ['#7c8cb9', '#a8c5ed', '#e5f6ff'] },
};
export const SEASONS = Object.keys(PALETTE);
const bark = ['#593949', '#6d4651', '#754e53', '#8b5e57'];

export function lawn() {
  const shape = new T.RingGeometry(SHORE, 86, 384, 94);
  shape.rotateX(-Math.PI / 2);
  const pos = shape.attributes.position;
  shape.setAttribute('color', new T.BufferAttribute(new Float32Array(pos.count * 3), 3));
  const mesh = new T.Mesh(shape, new T.MeshLambertMaterial({ vertexColors: true }));
  mesh.name = 'Paths';
  mesh.position.y = .12;
  for (let i = 0; i < pos.count; i++) {
    const x = pos.getX(i), z = pos.getZ(i);
    if (Math.hypot(x, z) > 37) pos.setY(i, Math.abs(Math.sin(x * .12) * Math.cos(z * .16)) * 2.1);
  }
  shape.computeVertexNormals();
  return mesh;
}

function plantLawn(mesh, grass) {
  const pos = mesh.geometry.attributes.position, colors = mesh.geometry.attributes.color;
  const base = new T.Color(grass), path = new T.Color('#d6ab89'), color = new T.Color();
  const rand = random(192);
  for (let i = 0; i < pos.count; i++) {
    const x = pos.getX(i), z = pos.getZ(i), r = Math.hypot(x, z);
    const paving = Math.min(Math.abs(r - 12.7), Math.abs(r - 16.3), Math.abs(r - 19.8), Math.abs(x), Math.abs(z));
    const shade = Math.max(0, 1 - Math.hypot(x + 25, z) / 9);
    const mottling = .92 + rand() * .13 + Math.cos(x * 1.9) * Math.sin(z * 1.3) * .12;
    color.copy(base).lerp(path, T.MathUtils.smoothstep(1.2 - paving + .1 * rand(), .15, .55));
    color.multiplyScalar(mottling * (1 - shade * .6));
    colors.setXYZ(i, color.r, color.g, color.b);
  }
  colors.needsUpdate = true;
}

function wisteria(artist, palette, rand, sparks) {
  const { put, rod } = artist;
  const leaf = () => palette.leaves[Math.floor(rand() * 3)];
  const lantern = '#ffdfab';
  const trunk = [-25, .05, 0];
  function cascade(x, y, z, length, size) {
    const bend = (rand() - .5) * .36;
    rod([x, y, z], [x + bend, y - length, z], size * .09, '#a784ad', 'limb');
    for (let k = 0; k < 15; k++) {
      const f = k / 15, a = k * 2.4;
      const w = size * (1.3 - .9 * f);
      const shade = palette.bloom[Math.min(2, Math.floor(f * 2.76 + rand() * .63))];
      put('clump', shade, x + Math.sin(a) * w * .64 + f * bend, y - length * f,
        z + Math.cos(a) * w * .64, w, w * 1.44, w, a, k < 11);
    }
    if (rand() < .23) {
      const light = Math.min(.056, size * .43);
      put('round', lantern, x + bend, y - length, z, light, light * 1.8, light, 0, false);
      sparks.push([x + bend, y - length, z, light * 10]);
    }
  }

  // Six winding columns part into six independent arms. Their descending
  // racemes and shadows keep a continuous silhouette from beneath the tree.
  for (let i = 0; i < 6; i++) {
    const a = TAU * i / 6, radial = (r, h, b = a) => [-25 + r * Math.cos(b), h, r * Math.sin(b)];
    let point = radial(3.3, .12);
    for (let n = 0; n < 7; n++) {
      const next = radial([1.48, .92, .68, .8, 1.7, 3.5, 5.1][n],
        [.42, 1, 2.4, 3.6, 5.42, 6.9, 7.7][n] + rand() * .33, a + Math.sin(n * .9) * .58);
      rod(point, next, [.39, .79, .8, .75, .74, .58, .4][n], bark[n % 4], 'limb');
      point = next;
    }
    for (let b = -1; b <= 1; b++) {
      const t = a + b * .34, reach = 7.5 + rand() * 1.45;
      const tip = radial(reach, 7.52 + rand() * 1.48, t);
      rod(point, tip, .22, bark[1], 'limb');
      const inner = radial(reach - 3, 9.68 + rand(), t);
      rod(point, inner, .15, bark[2], 'limb');
      for (const [x, y, z] of [tip, inner]) {
        for (let q = 0; q < 13; q++) {
          put('clump', leaf(), x + rand() * 3.2 - 1.6, y + rand(), z + rand() * 3.2 - 1.6,
            1.18 + rand() * .7, .76 + rand() * .54, 1.15 + rand() * .8, rand() * TAU);
        }
        for (let q = 0; q < 12; q++) {
          const len = 1.32 + rand() * 2.86;
          cascade(x + (rand() - .5) * 4, y + rand() * .7, z + (rand() - .5) * 4, len, .11 + rand() * .12);
        }
      }
    }
    const high = radial(1.86, 10.66, a);
    rod(point, high, .38, bark[2], 'limb');
    put('clump', leaf(), ...high, 3.4, 2.24, 3.45, a);
  }
  rod(trunk, [-25, 4, 0], 1.17, bark[0], 'limb');
  // Two slim garden arches frame the view across the water. Leave a clear
  // line of sight down the middle for the dome and its reflection.
  for (const side of [-1, 1]) {
    const x = side * 4.94;
    rod([x, .1, 12.42], [x, 4.73, 12.42], .115, bark[1]);
    rod([x, 4.73, 12.42], [side * 1.13, 4.84, 10.65], .089, bark[2]);
    for (let q = 0; q < 57; q++) {
      const f = rand();
      const u = side * (1.13 + 3.8 * f), z = 10.65 + 1.78 * f + (rand() - .5) * .64;
      put('clump', leaf(), u, 4.78, z, .52, .21, .42, rand() * 3);
      cascade(u, 4.66, z, .57 + rand() * .53 + f * 1.21, .047 + rand() * .04);
    }
  }
}

export function grove(ground, season) {
  const artist = atelier(), { put, rod } = artist, rand = random(913);
  const p = PALETTE[season], glow = [], pick = a => a[Math.floor(rand() * a.length)];
  plantLawn(ground, p.grass);
  wisteria(artist, p, rand, glow);
  for (let i = 0; i < 225; i++) {
    const a = rand() * TAU, r = 36 + rand() * 27, x = r * Math.sin(a), z = r * Math.cos(a);
    const h = 3 + rand() * 8.8;
    put('post', pick(bark), x, h * .31, z, .23, h * .62, .23);
    if (i % 4 === 0) {
      for (let k = 0; k < 4; k++) {
        put('spire', p.leaves[k % 3], x, h * (.38 + k * .16), z, 2.24 - k * .41, h * .58, 2.24 - k * .41);
      }
    } else {
      for (let k = 0; k < 5; k++) {
        const size = 1.1 + rand() * 1.18;
        put('clump', k === 0 ? pick(p.bloom) : pick(p.leaves), x + rand() * 2 - 1,
          h * (.56 + rand() * .26), z + rand() * 2 - 1, size, size * 1.38, size, rand() * TAU);
      }
    }
  }
  for (let i = 0; i < 410; i++) {
    const a = i * TAU / 410, x = 12 * Math.sin(a), z = 12 * Math.cos(a);
    put('clump', pick(['#877981', '#93858d', '#a69791']), x, .08, z, .23, .12 + rand() * .13, .28, a);
  }
  // A few rafts of water lilies hug the edge of the water.
  for (let i = 0; i < 14; i++) {
    const a = i * TAU / 14, r = 8.7 + rand();
    if (Math.abs(Math.sin(a)) < .3) continue;
    for (let j = 0; j < 8; j++) {
      const x = Math.sin(a) * r + (rand() - .5) * 2, z = Math.cos(a) * r + (rand() - .5) * 2;
      put('clump', pick(p.leaves), x, .046, z, .37, .041, .29, rand() * TAU);
      if (j > 2) continue;
      for (let k = 0; k < 9; k++) {
        const turn = k / 9 * TAU;
        put('leaf', k % 2 ? '#f9cfdd' : '#ffecd9', x + .061 * Math.sin(turn), .15,
          z + .061 * Math.cos(turn), .068, .146, .066, [.91, turn, 0, 'YXZ']);
      }
      put('round', '#ffc165', x, .2, z, .062, .073, .062, 0, false);
    }
  }
  for (let i = 0; i < 3100; i++) {
    const a = rand() * TAU, r = 13.7 + rand() * 19.3, x = Math.sin(a) * r, z = Math.cos(a) * r;
    if (Math.min(Math.abs(x), Math.abs(z), Math.abs(r - 16.25), Math.abs(r - 19.8)) < 1.1) continue;
    const h = rand() * .24 + .09;
    for (let n = 0; n < 3; n++) {
      put('leaf', pick(p.leaves), x + n * .038, .11 + h * .43, z, .031, h * .61, .038, [rand() - .5, a, .56 - .56 * n]);
    }
    if (rand() < .2) {
      rod([x, .1, z], [x, h + .21, z], .009, p.leaves[0]);
      put('clump', pick(p.bloom), x, h + .21, z, .066, .063, .064);
    }
    if (r > 20.8 && rand() < .24 && Math.min(Math.abs(x), Math.abs(z)) > 2.74)
      put('clump', pick(p.leaves), x, .3, z, .6 + rand(), .43 + rand() * .68, .64 + rand(), rand() * TAU);
  }
  const group = artist.finish('Seasons');
  group.add(halos(glow, '#f7c2ef', .6));
  return group;
}
