import * as T from 'three';
import { TAU, random } from './shapes.js';

// Sixteen locally painted cutouts, packed into one atlas. No downloaded
// art. The gutters keep filtering from sampling the next plant.
export function atlas(p) {
  if (typeof document === 'undefined') return null;
  const surface = document.createElement('canvas');
  surface.width = surface.height = 2048;
  const g = surface.getContext('2d'), rnd = random(70413);
  const pick = a => a[Math.floor(rnd() * a.length)];
  const color = (a, b, t) => '#' + new T.Color(a).lerp(new T.Color(b), T.MathUtils.clamp(t, 0, 1)).getHexString();
  function tile(index) {
    g.setTransform(1, 0, 0, 1, index % 4 * 512 + 12, (index >> 2) * 512 + 12);
    g.save();
    g.beginPath(); g.rect(0, 0, 488, 488); g.clip();
  }
  function brush(x, y, width, height, angle, paint) {
    g.fillStyle = paint;
    g.beginPath(); g.ellipse(x, y, width, height, angle, 0, TAU); g.fill();
  }
  function stroke(x, y, u, v, w, paint, bend = 0) {
    g.fillStyle = paint;
    const dx = u - x, dy = v - y, len = Math.max(.01, Math.hypot(dx, dy));
    const a = -dy / len, b = dx / len;
    g.beginPath(); g.moveTo(x, y);
    g.quadraticCurveTo(x + dx * .45 + a * (w + bend), y + dy * .45 + b * (w + bend), u, v);
    g.quadraticCurveTo(x + dx * .56 + a * (bend - w), y + dy * .56 + b * (bend - w), x, y);
    g.fill();
  }
  // Meadow blades, ferns, broad waxy leaves and lilies.
  for (let tileId = 0; tileId < 4; tileId++) {
    tile(tileId);
    const blades = [105, 11, 26, 16][tileId];
    for (let j = 0; j < blades; j++) {
      const t = j / blades, theta = (rnd() - .5) * 2.3, h = 140 + rnd() * 252;
      const x = 244 + (rnd() - .5) * (tileId === 0 ? 388 : 91), y = 510;
      const u = Math.max(3, Math.min(485, x + Math.sin(theta) * 244));
      const v = y - h * Math.cos(theta) - rnd() * 76;
      const c = color(p.leaf, p.tip, rnd() * .72 + t * .26);
      if (tileId === 1) {
        g.strokeStyle = c; g.lineWidth = 2.4;
        g.beginPath(); g.moveTo(x,y); g.lineTo(u,v); g.stroke();
        for (let k = 0; k < 16; k++) {
          const f = .09 + k / 18, dx = x + (u - x) * f, dy = y + (v - y) * f;
          const span = Math.sin(f * Math.PI) * 59;
          for (const side of [-1, 1])
            stroke(dx, dy, dx + Math.cos(theta) * span * side + 24 * Math.sin(theta),
              dy + Math.sin(theta) * span * side - 36 * Math.cos(theta), 11 - 5*f, c, -side * 11);
        }
      } else if (tileId === 3) {
        const a = TAU * j / blades;
        brush(244 + Math.sin(a) * 77, 244 + Math.cos(a) * 77, 74, 140, -a, c);
        stroke(244, 244, 244 + Math.sin(a) * 205, 244 + Math.cos(a) * 205, 5, p.tip);
      } else {
        const w = tileId ? 12 + rnd() * 46 : 3 + rnd() * 10, curve = (rnd() - .5) * 109;
        stroke(x, y, u, v, w, c, curve);
        stroke(x, y, u, v, w * .14, color(c, p.tip, .55), curve);
      }
    }
    g.restore();
  }
  // Wildflowers, foxgloves, snowdrops, and the long hanging racemes.
  for (let i = 4; i <= 9; i++) {
    tile(i);
    const falling = i >= 8;
    for (let n = 0; n < (falling ? 9 : 24); n++) {
      const x = 39 + rnd() * 410, y = falling ? -12 : 69 + rnd() * 331;
      const h = falling ? 212 + rnd() * 246 : 64 + rnd() * 101;
      const bend = rnd() * 57 - 28;
      g.strokeStyle = falling ? '#ae93c2' : p.tip; g.lineWidth = falling ? 2.5 : 3.2;
      g.beginPath(); g.moveTo(x, y);
      if (falling) g.lineTo(x + bend, h);
      else g.quadraticCurveTo(x + bend, y + 73, 244 + (x-244)*.66, 495);
      g.stroke();
      if (i === 5 || falling) {
        const count = falling ? 49 : 14;
        for (let b = 0; b < count; b++) {
          const f = b / count, t = falling ? f : 1 - f;
          const w = (falling ? 17 : 10) * (1.16 - t * t * .84);
          const u = x + f * bend + Math.sin(2.4 * b) * w, v = y + f * h;
          const shade = color(falling ? p.festoons[0] : p.bloom[0], falling ? p.festoons[1] : p.bloom[1],
            Math.max(0, t - .25) * .85 + rnd() * .36);
          brush(u,v,w*.74,w*1.18,Math.sin(b)*.65,shade);
          brush(u-w*.31,v+w*.38,w*.3,w*.58,.65,color(shade, '#fff5ff', rnd()*.52));
        }
      } else {
        const r = 6 + rnd() * 12, c = i === 4 ? pick(p.bloom) : i === 6 ? '#fff0b4' : '#c6eeff';
        for (let b = 0; b < 6; b++) {
          const a = b * TAU / 6;
          brush(x + Math.sin(a) * r * .67, y + Math.cos(a) * r * .47, r * .4, r * .69, -a, c);
        }
        brush(x, y, r * .34, r * .32, 0, '#ffba51');
        brush(x, y, r * .18, r * .16, 0, '#fffbd9');
      }
    }
    g.restore();
  }
  // Broken ridges of foliage. Build each crown from dark scallops,
  // outline branches and scatter small, high-contrast leaves at the edges.
  for (let i = 10; i <= 15; i++) {
    tile(i);
    const pine = i >= 14;
    if (pine) {
      stroke(243, 522, 237, 2, 17, '#233248');
      for (let j = 0; j < 130; j++) {
        const f = j / 130, side = j % 2 ? 1 : -1;
        const y = 15 + f * 410, spread = side * (15 + 218*f) * (.38 + rnd()*.62);
        const c = color(p.shadow, p.leaf, rnd()*.62);
        stroke(242,y,242+spread,y + 42, 19,c,17*side);
        for (let k = 0; k < 25; k++) {
          const x = 242 + spread * k / 25, z = y + k * 1.74;
          stroke(x, z, x + side * (9 + rnd()*20), z + rnd() * 65 - 31,
            5 + rnd() * 9, color(c, p.tip, rnd() * .14));
        }
      }
    } else {
      const tint = i === 13 ? p.festoons[0] : p.tip;
      for (let j = 0; j < 120; j++) {
        const a = rnd() * TAU, r = Math.sqrt(rnd());
        const x = 249 + Math.cos(a)*r*185, y = 245 + Math.sin(a)*r*162;
        const c = color(p.shadow, p.leaf, .16 + rnd() * .36 + .42 * (1 - y / 460));
        const size = 22 + rnd() * 39;
        brush(x, y, size, size*.77, a, c);
        for (let k = 0; k < 47; k++) {
          const b = rnd()*TAU, d = Math.sqrt(rnd()) * size*1.34;
          const u = x + Math.sin(b)*d, v = y + Math.cos(b)*d;
          const hue = color(c, tint, rnd() ** 3 * (v < y ? .46 : .11));
          brush(u,v,3 + rnd()*11,2+rnd()*5,a+Math.sin(k)*1.7,hue);
        }
      }
    }
    g.restore();
  }
  const texture = new T.CanvasTexture(surface);
  texture.colorSpace = T.SRGBColorSpace;
  texture.anisotropy = 4;
  return texture;
}

// Fixed intersecting sprays preserve depth when the camera walks round
// them. A whole grove has one cutout draw call and one texture lifetime.
export function sprays(p) {
  const positions = [], colors = [], uvs = [], indices = [];
  function spray(tile, x, y, z, w, h, yaw, light = 1, lean = 0) {
    const i = positions.length / 3, dx = Math.cos(yaw) * w / 2, dz = Math.sin(yaw) * w / 2;
    const u = (tile % 4 + .024) / 4, v = 1 - ((tile >> 2) + .976) / 4, d = .238;
    if (tile === 3) {
      // Turn lily leaves flat on the lake, just above the reflection.
      const tx = -Math.sin(yaw)*h/2, tz = Math.cos(yaw)*h/2;
      positions.push(x-dx-tx,y,z-dz-tz, x+dx-tx,y,z+dz-tz, x+dx+tx,y,z+dz+tz, x-dx+tx,y,z-dz+tz);
    } else {
      positions.push(x-dx,y,z-dz, x+dx,y,z+dz, x+dx+lean,y+h,z+dz, x-dx+lean,y+h,z-dz);
    }
    uvs.push(u,v, u+d,v, u+d,v+d, u,v+d);
    const low = light * (tile < 8 ? .24 : tile < 10 ? 1.08 : .42);
    colors.push(low,low,low,low,low,low,light,light,light,light,light,light);
    indices.push(i,i+1,i+2,i,i+2,i+3);
  }
  function finish() {
    const geometry = new T.BufferGeometry();
    geometry.setAttribute('position',new T.Float32BufferAttribute(positions,3));
    geometry.setAttribute('color',new T.Float32BufferAttribute(colors,3));
    geometry.setAttribute('uv',new T.Float32BufferAttribute(uvs,2));
    geometry.setIndex(indices);
    const map = atlas(p);
    const material = new T.MeshBasicMaterial({ map, vertexColors:true, alphaTest:.37, alphaToCoverage:true, side:T.DoubleSide });
    material.addEventListener('dispose', () => map?.dispose());
    const mesh = new T.Mesh(geometry, material);
    mesh.name = 'Leaf and flower sprays';
    return mesh;
  }
  return { spray, finish };
}
