import { clay, random } from './clay.js';

const halfLength = 6.5, halfWidth = 1.46, spacing = 1.596;
const sides = [-1, 1];
const arch = z => .92 * (1 - (z / halfLength) ** 2);
const red = 0xa44431, lacquer = 0xb65239, oxblood = 0x793023;
const cedar = 0x81513b, endGrain = 0x855940, shade = 0x573829;
const bronze = 0x353c38, patina = 0x4c5448, brass = 0xb58a4e;

// A small value shift preserves the hue of the surrounding cedar or lacquer.
function value(rgb, shift) {
  return rgb + Math.round(shift) * 0x010101;
}

// Sweep a bevelled timber along the same parabola as the walking surface.
// The upper corners catch sunlight, and a darker underside defines the arch
// even where the bridge is reflected in the pond.
function curvedBeam(b, x, y, width, height, bevel, color) {
  const w = width / 2, h = height / 2;
  const shape = [
    [w, h - bevel], [w - bevel, h], [-w + bevel, h], [-w, h - bevel],
    [-w, -h + bevel], [-w + bevel, -h], [w - bevel, -h], [w, -h + bevel],
  ];
  const light = [10, 5, 10, -2, -10, -16, -10, -2];
  const section = z => shape.map(([u, v]) => [x + u, arch(z) + y + v, z]);
  let prev = section(-halfLength);
  for (let i = 1; i <= 40; i++) {
    const next = section(halfLength * (i / 20 - 1));
    for (let j = 0; j < 8; j++) {
      const k = (j + 1) % 8;
      b.quad(value(color, light[j]), prev[j], prev[k], next[k], next[j]);
    }
    prev = next;
  }
  for (const side of sides) {
    const points = section(side * halfLength);
    for (let j = 1; j < points.length - 1; j++) {
      b.tri(value(color, -10), points[0], points[j], points[j + 1]);
    }
  }
}

function cedarDeck(b, rand) {
  const tones = [0xaf7e58, 0xb78760, 0xb88359, 0xad7952, 0xaf815f, 0xb98965];
  const count = 51, step = halfLength * 2 / count;
  const stripCount = 10, sections = 8;
  for (let i = 0; i < count; i++) {
    const color = tones[Math.floor(rand() * tones.length)];
    const lo = i === 0 ? -halfLength : -halfLength + i * step + .002;
    const hi = i === count - 1 ? halfLength : -halfLength + (i + 1) * step - .002;
    const first = i === 0 ? lo : lo + .005;
    const last = i === count - 1 ? hi : hi - .005;
    const phase = rand() * 6.28;
    const knot = rand() * 2.08 - 1.04;
    const bend = rand() * .03 - .015;
    const grain = Array.from({ length: stripCount }, (_, n) =>
      value(color, n === 0 || n === stripCount - 1 ? -3 : rand() * 9 - 5));
    // The grain runs across the path. Shared boundaries between the lighter
    // and darker fibres avoid coplanar overlays and shimmering at a distance.
    function fibres(x) {
      const ripple = .006 * Math.sin(3.3 * x + phase) + .003 * Math.cos(6.3 * x - phase);
      const swirl = Math.exp(-((x - knot) ** 2) * 18) * bend;
      return Array.from({ length: stripCount + 1 }, (_, j) => {
        const f = j / stripCount;
        const wave = Math.sin(f * Math.PI) * (ripple + swirl * Math.sin(f * 6.28));
        const z = i === (count - 1) / 2 && f === .5 ? 0 : first + (last - first) * f + wave;
        return [x, arch(z), z];
      });
    }
    let left = fibres(-halfWidth);
    for (let j = 1; j <= sections; j++) {
      const right = fibres(halfWidth * (2 * j / sections - 1));
      const fade = (j === 1 || j === sections) ? -7 : 0;
      for (let k = 0; k < stripCount; k++) {
        b.quad(value(grain[k], fade), left[k], left[k + 1], right[k + 1], right[k]);
      }
      left = right;
    }
    // Eased board edges on both sides of each expansion joint.
    const at = (x, z, dy) => [x, arch(z) + dy, z];
    for (const side of sides) {
      const z = side < 0 ? lo : hi;
      const top = side < 0 ? first : last;
      b.quad(value(color, 4), at(-halfWidth, top, 0), at(halfWidth, top, 0),
        at(halfWidth, z, -.006), at(-halfWidth, z, -.006));
      b.quad(shade, at(-halfWidth, z, -.006), at(halfWidth, z, -.006),
        at(halfWidth, z, -.094), at(-halfWidth, z, -.094));
      const x = side * halfWidth;
      b.quad(endGrain, at(x, lo, -.006), at(x, hi, -.006),
        at(x, hi, -.094), at(x, lo, -.094));
      const center = (lo + hi) / 2;
      b.tower(0x6c513d, side * 1.15, arch(center) - .002, center, .011, .011, .009, 6);
    }
    b.quad(shade, at(-halfWidth, lo, -.094), at(halfWidth, lo, -.094),
      at(halfWidth, hi, -.094), at(-halfWidth, hi, -.094));
  }
}

// Low, turned giboshi caps. Larger end and crown posts have a dark bronze
// bud above the collar. The other uprights have a plain shallow cap.
function cap(b, x, y, z, major) {
  const size = major ? .17 : .128;
  b.box(bronze, x, y, z, size + .021, .061, size + .021);
  b.box(patina, x, y + .031, z, size + .031, .019, size + .031);
  b.box(bronze, x, y + .052, z, size + .019, .024, size + .019);
  if (!major) return;
  const ring = (c, dy, r, top, h) => b.tower(c, x, y + dy, z, r, top, h, 12);
  ring(bronze, .084, .097, .069, .045);
  ring(brass, .108, .074, .074, .011);
  ring(patina, .131, .069, .086, .037);
  ring(bronze, .165, .086, .079, .033);
  ring(bronze, .198, .079, .051, .034);
  ring(patina, .238, .051, .013, .047);
  ring(bronze, .266, .013, .005, .013);
}

function handrail(b, side) {
  const x = side * 1.347;
  curvedBeam(b, x, .092, .133, .163, .009, oxblood);
  curvedBeam(b, x, .18, .142, .042, .006, lacquer);
  curvedBeam(b, x, .513, .075, .085, .008, red);
  curvedBeam(b, x, .865, .09, .066, .007, oxblood);
  curvedBeam(b, x, .944, .124, .111, .024, lacquer);
  for (let i = -4; i <= 4; i++) {
    const z = i * spacing, y = arch(z);
    const major = i % 2 === 0;
    const postWidth = major ? .169 : .129;
    const postTop = major ? 1.089 : 1.025;
    b.box(red, x, y + (postTop - .115) / 2, z, postWidth, postTop + .115, postWidth);
    b.box(oxblood, x, y + .184, z, postWidth + .049, .095, postWidth + .049);
    b.box(lacquer, x, y + .239, z, postWidth + .026, .027, postWidth + .026);
    cap(b, x, y + postTop, z, major);
    // Flush metal pins on the inside of the pegged joinery.
    for (const dy of [.515, .928]) {
      const u = x - side * postWidth / 2;
      b.rod(bronze, [u, y + dy, z], [u - side * .005, y + dy, z], .02, .02, 8);
      if (major) b.rod(brass, [u - side * .005, y + dy, z],
        [u - side * .008, y + dy, z], .011, .011, 7);
    }
    if (i < 4) {
      const between = z + spacing / 2;
      b.box(red, x, arch(between) + .521, between, .069, .668, .079);
      b.box(oxblood, x, arch(between) + .799, between, .092, .068, .166);
    }
  }
}

function frame(b) {
  for (const side of sides) {
    curvedBeam(b, side * 1.218, -.217, .172, .267, .009, cedar);
    curvedBeam(b, side * .426, -.195, .135, .209, .006, shade);
    // A narrow fascia covers the outer stringers below the board ends.
    curvedBeam(b, side * 1.392, -.172, .094, .159, .008, 0x7b4736);
    curvedBeam(b, side * 1.394, -.241, .101, .021, .003, 0x613a2b);
  }
  for (let i = -4; i <= 4; i++) {
    const z = i * spacing, y = arch(z);
    b.box(cedar, 0, y - .309, z, 2.913, .144, .152);
    for (const side of sides) {
      b.box(endGrain, side * 1.422, y - .308, z, .076, .123, .135);
    }
  }
  // Short paired trestles touch the water near the banks. The centre span
  // stays open to the reflection and the view from either shore.
  for (const bank of sides) {
    const z = bank * 4.8, y = arch(z) - .36;
    b.box(shade, 0, y - .049, z, 2.637, .158, .216);
    for (const side of sides) {
      const x = side * 1.071;
      b.box(cedar, x, (y - .802) / 2, z, .198, y + .802, .209);
      b.box(0x503f32, x, -.472, z, .205, .486, .215);
      b.rod(shade, [x, y - .382, z], [x, y + .104, z - bank * .586], .073, .081, 6);
    }
  }
}

export function bridge(scene, material) {
  const b = clay();
  frame(b);
  cedarDeck(b, random(823));
  for (const side of sides) handrail(b, side);
  return b.finish('Arched cedar footbridge', scene, material);
}
