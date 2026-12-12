import * as T from 'three';
import { TAU, atelier, halos, random } from './shapes.js';

const brass = '#b78655', edge = '#674449', ivory = '#fce1a4', slate = '#514167';
const pick = (a, rand) => a[Math.floor(rand() * a.length)];

function glasshouse() {
  const { put, rod, finish } = atelier();
  const windows = ['#ffcc88', '#ffdaa2', '#fff1cf', '#edaa7c'];
  const rand = random(53);
  const radius = 5, height = 6;
  const ring = (a, r, y) => [Math.sin(a) * r, y, Math.cos(a) * r];
  const arc = (angle, step) => {
    const f = step / 12;
    return ring(angle, radius * (1 - Math.pow(f, 2.3)) ** .68, height + 5.25 * f);
  };
  put('disc', edge, 0, .3, 0, 5.4, .6, 5.4);
  for (let i = 0; i < 32; i++) {
    const a = i * TAU / 32, b = (i + 1) * TAU / 32, m = (a + b) / 2;
    const [x, , z] = ring(m, 4.95, height);
    // Amber panes behind muntins. Recess the doors into two taller arches.
    const door = i === 0 || i === 31;
    put('box', door ? '#ca8763' : pick(windows, rand), x, 3.23, z, .975, 5.45, .06, m, false);
    rod(ring(a, 5, .62), ring(a, 5, 6.24), .068, edge);
    for (const y of [1, 3.85, 5.92, 6.17]) rod(ring(a, 5.04, y), ring(b, 5.04, y), .076, brass);
    rod(ring(a, 5.08, 3.85), ring(m, 5.08, 5.12), .033, edge);
    rod(ring(m, 5.08, 5.12), ring(b, 5.08, 3.85), .033, edge);
    for (let n = 0; n < 12; n++) {
      rod(arc(a, n), arc(a, n + 1), .048, brass);
      if (n % 3 === 0) rod(arc(a, n), arc(b, n), .072, edge);
    }
    if (i % 2 === 0) put('round', ivory, ...ring(a, 5, 6.2), .08, .17, .08, 0, false);
  }
  put('disc', edge, 0, 11.16, 0, 1.28, .25, 1.28);
  put('disc', ivory, 0, 11.68, 0, .92, 1, .92, 0, false);
  for (let i = 0; i < 8; i++) {
    const a = i * TAU / 8;
    rod(ring(a, .96, 11.22), ring(a, .96, 12.2), .082, edge);
  }
  put('spire', slate, 0, 12.97, 0, 1.5, 1.8, 1.5);
  put('post', brass, 0, 13.9, 0, .04, 1.72, .04);
  put('round', ivory, 0, 14.37, 0, .21, .21, .21, 0, false);
  for (const sign of [-1, 1]) {
    put('box', '#8c6062', sign * 7.6, .45, 0, 6.6, .9, 5);
    put('box', '#e5ac79', sign * 7.6, 2.45, 0, 6.6, 3.1, 4.86, 0, false);
    for (const side of [-1, 1])
      put('box', '#7b5e73', sign * 7.5, 4.5, side * 1.25, 7.3, .15, 3.16, [side * .49, 0, 0]);
    for (let i = 0; i < 9; i++) {
      const x = sign * (4.5 + i * .8);
      if (i < 8) put('box', pick(windows, rand), x + sign * .4, 2.29, 2.48, .78, 2.8, .07, 0, false);
      put('box', edge, x, 2.1, 2.55, .1, 3.92, .1);
      rod([x, 3.79, 2.66], [x, 5.25, 0], .047, brass);
      put('spire', brass, x, 4.14, 2.55, .098, .56, .098);
    }
    for (const y of [1.12, 3.08, 3.82]) put('box', edge, sign * 7.69, y, 2.56, 6.7, .095, .14);
  }
  for (let i = 0; i < 4; i++) put('box', '#deb68d', 0, .16 + i * .085, 5.95 - i * .23, 4 - i * .3, .18, .28);

  const group = finish('Glasshouse');
  // A fluted dome made of glass that catches the same light as the windows.
  const dome = new T.LatheGeometry(Array.from({ length: 13 }, (_, i) => {
    const [, y, z] = arc(0, i);
    return new T.Vector2(Math.max(0, z - .055), y);
  }), 32);
  const tint = new T.MeshPhongMaterial({
    color: '#c58986', emissive: '#8e4c42', shininess: 56, specular: '#ffe7b1',
    side: T.DoubleSide, transparent: true, opacity: .81, depthWrite: false,
  });
  group.add(new T.Mesh(dome, tint));
  group.add(halos([[0, 14.37, .15, 2], [0, 3, 5.5, 13], [-7, 3, 3, 7], [7, 3, 3, 7]], '#ffb354', .45));
  group.position.z = -27.8;
  return group;
}

function library() {
  const { put, rod, finish } = atelier(), rand = random(172);
  const books = ['#ca7466', '#789998', '#9a6777', '#db9d55', '#afc5aa', '#75618e', '#ac504e'];
  put('box', '#6f4a51', 0, 3.18, 0, 14, 6.3, 5);
  put('box', '#352841', 0, 2.98, 2.57, 13.75, 5.58, .3);
  for (const sign of [-1, 1]) {
    put('box', slate, 0, 6.8, sign * 1.58, 15.7, .35, 3.87, [sign * .46, 0, 0]);
    for (let i = -7; i <= 7; i++)
      rod([i, 6.22, sign * 3.35], [i, 7.84, 0], .055, brass);
    put('box', brass, 0, 6.03, 3.4 * sign, 15.65, .2, .18);
    for (let j = 0; j <= 3; j++) {
      const x = sign * (1.24 + j * 1.86);
      put('box', '#925751', x, 3.1, 3, .23, 6.1, .65);
      for (const y of [.45, 4.76, 5.58]) put('box', brass, x, y, 3, .36, .19, .79);
      if (j === 3) continue;
      const center = x + sign * .93;
      put('box', ivory, center, 5.13, 2.97, 1.62, .72, .13, 0, false);
      for (let row = 0; row < 7; row++) {
        const y = .55 + row * .58;
        put('box', '#b67854', center, y, 2.96, 1.8, .093, .5);
        for (let b = 0; b < 8; b++) {
          const h = .25 + rand() * .21;
          const u = center + (b - 3.5) * .2;
          put('box', pick(books, rand), u, y + .05 + h / 2, 2.96, .175, h, .39);
          put('box', ivory, u, y + h, 3.16, .14, .018, .025);
        }
      }
      put('box', '#b67854', center, 4.64, 2.96, 1.8, .09, .52);
    }
  }
  put('box', '#ddb37a', 0, 2.55, 2.79, 2.18, 4.3, .2, 0, false);
  for (const x of [-.8, -.4, 0, .4, .8]) put('box', '#895953', x, 2.5, 2.93, .08, 4.68, .14);
  for (const y of [.61, 1.1, 3.75, 4.19]) put('box', '#895953', 0, y, 3.03, 2.21, .09, .1);
  put('round', '#743b50', 0, 6, 3.63, 1.54, 1.54, .18);
  put('round', ivory, 0, 6, 3.75, 1.36, 1.36, .15, 0, false);
  for (let n = 0; n < 12; n++) {
    const a = n * TAU / 12;
    put('post', edge, 1.1 * Math.sin(a), 6 + 1.1 * Math.cos(a), 3.9, .021, .15, .021, [0, 0, -a]);
  }
  rod([0, 6, 3.93], [.7, 6.3, 3.93], .033, edge);
  rod([0, 6, 3.93], [-.76, 6.55, 3.93], .033, edge);
  const group = finish('Library');
  group.position.x = 26.5;
  group.rotation.y = -Math.PI / 2;
  return group;
}

function lamps() {
  const { put, rod, finish } = atelier(), glow = [];
  const lamp = (x, z, height) => {
    put('disc', edge, x, .27, z, .28, .25, .28);
    put('post', edge, x, height / 2, z, .074, height, .074);
    put('spire', brass, x, height + .51, z, .34, .44, .34);
    put('box', ivory, x, height, z, .34, .53, .34, 0, false);
    for (const i of [-1, 1]) for (const j of [-1, 1])
      put('box', brass, x + i * .18, height, z + j * .18, .028, .65, .028);
    put('box', brass, x, height - .32, z, .46, .095, .46);
    glow.push([x, height, z, 2.52]);
  };
  for (let i = 0; i < 16; i++) {
    const a = (i + .5) / 16 * TAU;
    lamp(Math.sin(a) * 12.22, Math.cos(a) * 12.22, 1.38);
  }
  for (const sign of [-1, 1]) {
    for (let i = 0; i < 6; i++) lamp(sign * 1.92, 16 + i * 2.8, 2.23 + i * .18);
    // Lanterns strung along the footpath.
    let a = [sign * 1.92, 2.33, 16];
    for (let i = 1; i <= 25; i++) {
      const p = [sign * 1.92, 2.33 + i * .036 - Math.abs(Math.sin(i * Math.PI / 5)) * .42, 16 + i * .56];
      rod(a, p, .018, edge); a = p;
      if (i % 5) {
        put('round', ivory, ...p, .079, .14, .079, 0, false);
        glow.push([...p, .81]);
      }
    }
  }
  const group = finish('Lanterns');
  group.add(halos(glow, '#febe70', .83));
  return group;
}

export function buildings(scene) {
  scene.add(glasshouse(), library(), lamps());
}
