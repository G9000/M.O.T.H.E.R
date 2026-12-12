import * as T from 'three';
import { companionAppearance, gardenAppearance } from '../garden/seed.js';
import { beds } from './plan.js';
import { TAU, atelier, halos, vec } from './shapes.js';

function paint(a) {
  return new T.Color().setRGB(...a.pigment, T.SRGBColorSpace);
}

function stone(artist, x, z, a) {
  const height = a.form === 'slate cairn' ? .55 : .29;
  const layers = a.form === 'slate cairn' ? 4 : 1;
  for (let i = 0; i < layers; i++) {
    const w = (.215 - .031 * i) * a.width;
    artist.put('clump', paint(a).multiplyScalar(1 + i * .13), x, .12 + height * (i + .42) / layers,
      z, w, height / layers * .71, w * .9, a.turn + i);
  }
  return .12 + height;
}

function bloom(artist, x, z, a, scale, pinned) {
  const { rod, put } = artist;
  const color = paint(a);
  const h = (pinned ? 1.32 : 1.02) * a.height * scale;
  const y = .12 + h;
  const leaves = '#55965e';
  const tilt = a.curve * .17;
  rod([x, .1, z], [x + tilt, y * .62, z], .023 * scale, leaves);
  rod([x + tilt, y * .62, z], [x, y, z], .018 * scale, leaves, 'limb');
  for (let j = 0; j < 4; j++) {
    const dir = a.turn + j * 2.39;
    const dx = Math.cos(dir) * .19 * scale, dz = Math.sin(dir) * .19 * scale;
    const base = .13 + h * (.17 + .114 * j);
    rod([x + tilt / 2, base, z], [x + dx, base + .14 * scale, z + dz], .059 * scale, leaves, 'leaf');
  }
  if (['winterberry', 'hydrangea', 'lavender', 'foxglove'].includes(a.form)) {
    const spike = a.form === 'lavender' || a.form === 'foxglove';
    for (let n = 0; n < 12; n++) {
      const t = a.turn + n * 2.41, r = spike ? .032 : .079;
      const rise = spike ? n * .021 - .14 : (n % 3 - 1) * .045;
      put('clump', color.clone().multiplyScalar(.7 + n / 16),
        x + r * Math.cos(t), y + rise, z + r * Math.sin(t), .049, .058, .049, t);
    }
    return y;
  }
  const petals = ({ sunflower: 16, daisy: 11, poppy: 5, tulip: 6, bellflower: 5, 'bearded iris': 6 })[a.form] || 14;
  const raised = ['tulip', 'rose', 'bellflower', 'camellia'].includes(a.form);
  const narrow = a.form === 'sunflower' || a.form === 'daisy';
  const size = scale * a.width;
  const turnDown = a.form === 'bellflower';
  for (let n = 0; n < petals; n++) {
    const t = a.turn + n * TAU / petals;
    const r = size * (raised ? .068 : .107);
    const lift = turnDown ? -.073 : raised ? .074 : .012;
    const angle = (turnDown ? 2.67 : raised ? .49 : 1.35) + a.curve * .23;
    const tint = color.clone().multiplyScalar(n % 2 ? 1.12 : .91);
    put('round', tint, x + r * Math.sin(t), y + lift * size, z + r * Math.cos(t),
      size * (narrow ? .029 : .069), .117 * size, .026 * size, [angle, t, 0, 'YXZ']);
  }
  put('round', a.form === 'poppy' ? '#531d40' : '#f2bf52', x, y + size * .038, z, size * .065, size * .054, size * .065);
  return y;
}

export function closeUp(stop, partner) {
  const artist = atelier();
  const { x, z } = partner ? stop.partner : stop.center;
  const form = partner ? stop.companion : stop.appearance;
  if (form.stone) stone(artist, x, z, form);
  else bloom(artist, x, z, form, partner ? .67 : 1, partner ? false : stop.record.pinned);
  return artist.finish('Specimen close-up');
}

export function specimens(records) {
  const artist = atelier(), glow = [], stops = beds(records);
  for (const stop of stops) {
    const { x, z, record } = stop;
    const flower = gardenAppearance(record.id), companion = companionAppearance(flower.seed);
    const y = flower.stone ? stone(artist, x, z, flower) : bloom(artist, x, z, flower, 1, record.pinned);
    const partnerY = bloom(artist, x + .29, z + .13, companion, .67, false);
    stop.appearance = flower;
    stop.companion = companion;
    stop.center = vec(x, y, z);
    stop.partner = vec(x + .29, partnerY, z + .13);
    glow.push([x, y + .047, z, record.pinned ? .95 : .56]);
    artist.put('disc', '#9b7647', x, .141, z, .27, .032, .27);
    artist.put('disc', '#514451', x, .162, z, .24, .024, .24);
  }
  const group = artist.finish('Memory beds');
  if (stops.length) group.add(halos(glow, '#ffe3a5', .48));
  return { group, stops };
}

export function pointerHit(stops, camera, u, v, width, height) {
  // Project both halves of each pair. A small touch tolerance lets a
  // visitor choose a bloom without hitting the narrow mesh of a petal.
  let found = null, best = Infinity;
  const point = new T.Vector3();
  for (const stop of stops) {
    for (const target of [stop.center, stop.partner]) {
      const d = camera.position.distanceTo(target);
      if (d > 17) continue;
      point.copy(target).project(camera);
      if (point.z < -1 || point.z > 1 || Math.abs(point.x) > 1 || Math.abs(point.y) > 1) continue;
      const dx = (point.x * .5 + .5) * width - u;
      const dy = (.5 - point.y * .5) * height - v;
      const distance = Math.hypot(dx, dy);
      if (distance < Math.max(18, .22 * height / Math.max(1, d)) && distance < best) {
        best = distance;
        found = stop;
      }
    }
  }
  return found;
}
