// Garden by the water. Original, deterministic illustration. No GPU, external images or animation loop.
import { gardenAppearance } from './seed.js';

export function paintLake(cv, morning = false) {
  const g = cv.getContext('2d'),
    W = 1050,
    H = 420,
    L = 259;
  if (!g) return;
  let seed = 869;
  const r = () => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 4294967296;
  const pick = (a) => a[Math.floor(r() * a.length)];
  const gradient = (y, h, colors) => {
    let q = g.createLinearGradient(0, y, 0, y + h);
    colors.forEach((c, i) => q.addColorStop(i / (colors.length - 1), c));
    return q;
  };
  const glint = (x, y, radius, c) => {
    const h = g.createRadialGradient(x, y, 0, x, y, radius);
    h.addColorStop(0, c);
    h.addColorStop(1, c.slice(0, 7) + '00');
    oval(x, y, radius, radius, h);
  };
  const oval = (x, y, w, h, c, a = 0) => {
    g.fillStyle = c;
    g.beginPath();
    g.ellipse(x, y, w, h, a, 0, Math.PI * 2);
    g.fill();
  };
  const box = (x, y, w, h, c) => {
    g.fillStyle = c;
    g.fillRect(x, y, w, h);
  };
  const line = (x, y, u, v, c, w = 1) => {
    g.strokeStyle = c;
    g.lineWidth = w;
    g.beginPath();
    g.moveTo(x, y);
    g.lineTo(u, v);
    g.stroke();
  };
  const shape = (p, c, stroke, w = 1) => {
    const path = new Path2D(p);
    if (c) {
      g.fillStyle = c;
      g.fill(path);
    }
    if (stroke) {
      g.strokeStyle = stroke;
      g.lineWidth = w;
      g.stroke(path);
    }
  };
  g.setTransform(2, 0, 0, 2, 0, 0);
  box(
    0,
    0,
    W,
    H,
    gradient(
      0,
      L,
      morning ? ['#6b9bbb', '#c6dee2', '#ffe0b9', '#fff2c6'] : ['#514e82', '#a59bc6', '#fbc1b5', '#ffe8b2']
    )
  );
  glint(457, 165, 235, '#fff4c7e3');
  for (let i = 0; i < 115; i++) oval(r() * W, 75 + r() * 130, 4 + r() * 110, r() * 2.4, '#fff5d532', -0.04);
  glint(434, 151, 66, '#fffacd');
  oval(434, 151, 18, 18, '#fffbe1');
  for (let j = 0; j < 4; j++) {
    const c = (morning ? ['#aca9b9', '#8097ab', '#688095', '#395c67'] : ['#c994a4', '#ac809b', '#816e8f', '#554e75'])[
      j
    ];
    let f = 0;
    for (let x = 0; x < W; x++) {
      f = 0.93 * f + r() * 2.4 - 1.2;
      const y =
        184 +
        j * 19 +
        (26 - j * 3) * Math.sin(x * 0.012 + 2 * j + 1) +
        Math.sin(0.023 * x + j * 5) * 8 +
        Math.sin(0.055 * x) * 3 +
        f -
        64 * Math.pow(Math.abs(x - 525) / 525, 2);
      box(x, y, 1.2, L - y + 3, c);
    }
    box(0, 130, W, 140, gradient(130, 130, ['#f8dbc300', '#f8dbc32b', '#ffddbd78']));
  }
  for (let i = 0; i < 65; i++) {
    const x = r() * W,
      y = 245 + r() * 8,
      h = 10 + r() * 58 + Math.max(0, Math.abs(x - 520) - 250) * 0.31;
    if (Math.abs(x - 520) < 92) continue;
    oval(
      x,
      y - h * 0.43,
      h * 0.115,
      h * 0.65,
      pick(morning ? ['#456969', '#547976', '#395967'] : ['#585575', '#595073', '#76617e']),
      0.05 - r() * 0.1
    );
  }
  function shrub(x, y, w, h, colors, count) {
    for (let i = 0; i < count; i++) {
      const a = r() * Math.PI * 2,
        d = Math.sqrt(r());
      let s = 1 + r() * w * 0.1;
      oval(x + Math.cos(a) * d * w, y + Math.sin(a) * d * h, s, s * 0.73, pick(colors), a);
    }
  }
  const foliage = morning
    ? ['#274f59', '#4e7472', '#30585d', '#637b69']
    : ['#403859', '#494463', '#655572', '#363456'];
  for (let j = 0; j < 18; j++) shrub(j * 65, 249, 68, 12 + r() * 16, foliage, 180);
  const brass = '#694858',
    pale = '#ffe4a3',
    light = gradient(178, 76, morning ? ['#b1c8bc', '#feefcb', '#a79f83'] : ['#bb8586', '#ffdc97', '#d58462']);
  g.save();
  g.translate(525, L - 6);
  box(-123, -4, 246, 7, '#493853');
  box(-119, -6, 238, 3, '#c6826b');
  for (const side of [-1, 1]) {
    g.save();
    g.scale(side, 1);
    box(35, -47, 78, 40, '#eeb487');
    shape('M35 -68 L94 -68 Q100 -55 116 -49 L116 -45 H34Z', '#7e6974', brass, 1.6);
    for (let i = 0; i < 8; i++) line(38 + i * 8, -67, 39 + i * 10, -48, '#d6a48e', 0.9);
    for (let i = 0; i < 6; i++) {
      const x = 40 + 12 * i;
      box(x, -46, 1.7, 39, brass);
      shape('M' + x + ' -27 q6 -26 12 0 v19 h-12Z', pick(['#ffc578', '#ffda99', '#f4ae80']), brass, 0.8);
      line(x + 6, -39, x + 6, -8, brass, 0.65);
    }
    box(35, -24, 79, 1.5, brass);
    box(35, -46, 80, 3, brass);
    box(35, -11, 80, 4, brass);
    for (let i = 0; i < 4; i++) {
      let x = 42 + i * 23;
      box(x, -52, 2, 44, brass);
      oval(x + 1, -54, 1.7, 3, brass);
    }
    g.restore();
  }
  const dome = 'M-51 -68 C-46 -110 -15 -105 0 -132 C15 -105 46 -110 51 -68Z';
  shape(dome, gradient(-132, 72, ['#725973', '#b77c80', '#ffd593']), brass, 2);
  for (let i = -6; i <= 6; i++) {
    const x = i * 8.3;
    shape('M0 -130 C' + x * 0.41 + ' -110 ' + x * 0.93 + ' -105 ' + x + ' -68', null, brass, 1.25);
  }
  box(-41, -95, 82, 1.6, brass);
  box(-29, -105, 58, 1.2, brass);
  box(-52, -72, 104, 4, brass);
  box(-49, -68, 98, 61, gradient(-68, 60, ['#cb8e78', '#ffe39f', '#f7ac73']));
  for (let i = -3; i <= 2; i++) {
    let x = i * 16;
    shape('M' + x + ' -8 v-36 q0 -12 8 -17 q8 5 8 17 v36Z', null, brass, 1.5);
    box(x, -68, 2, 61, brass);
    box(x + 8, -60, 0.9, 52, brass);
    box(x - 1, -65, 4, 3, brass);
  }
  box(-49, -42, 98, 1.6, brass);
  box(-48, -17, 96, 2, brass);
  box(-48, -10, 96, 3, brass);
  shape('M-13 -7 V-34 Q0 -59 13 -34 V-7Z', '#885764', brass, 2);
  shape('M-9 -7 V-33 Q0 -46 9 -33 V-7Z', pale, brass);
  box(-0.7, -40, 1.4, 34, brass);
  box(-11, -28, 21, 1.3, brass);
  for (let j = 0; j < 4; j++) box(-15 - j * 3, -7 + j * 2, 30 + j * 6, 1.3, '#ffcf91');
  line(0, -128, 0, -152, brass, 1.6);
  oval(0, -140, 3, 4, '#946171');
  oval(0, -151, 1.7, 2, pale);
  glint(0, -40, 62, '#ffd08085');
  g.restore();
  for (let s = 0; s < 2; s++) {
    for (let j = 0; j < 13; j++) {
      let x = s ? 599 + j * 40 : 451 - j * 40;
      shrub(x, 249, 30, 9 + r() * 17, foliage, 120);
      shrub(x, 243, 22, 8, ['#d3949a', '#ac7897', '#ffceb2', '#775880'], 38);
    }
    for (let j = 0; j < 6; j++) {
      let x = 525 + (s ? 1 : -1) * (68 + 46 * j);
      box(x - 1, 236, 2, 22, brass);
      box(x - 2, 231, 4, 8, pale);
      glint(x, 235, 14, '#ffb454');
    }
  }
  box(
    0,
    L,
    W,
    H - L,
    gradient(L, H - L, morning ? ['#c5cbc5', '#638f9a', '#30586b'] : ['#ca9eaa', '#7d7495', '#3f496b'])
  );
  const reflection = document.createElement('canvas');
  reflection.width = cv.width;
  reflection.height = L * 2;
  reflection.getContext('2d').drawImage(cv, 0, 0);
  for (let y = 0; y < 138; y++) {
    const m = y / 138;
    g.globalAlpha = 0.82 - 0.68 * m;
    g.drawImage(reflection, 0, 2 * (L - 2 - y * 1.18), 2100, 2, (r() - 0.5) * (3 + m * 23), L + y, W, 1.2);
  }
  g.globalAlpha = 1;
  for (let j = 0; j < 1200; j++) {
    let x = r() * W,
      y = L + r() * 159;
    box(
      x,
      y,
      2 + r() * 29,
      r() * 1.2,
      Math.abs(x - 520) < 65 && r() > 0.48 ? '#ffdb895d' : pick(['#ffdec341', '#49456c45', '#eea6ae41'])
    );
  }
  for (let i = 0; i < 8; i++) {
    const x = 611 + r() * 109,
      y = 103 + r() * 42;
    shape('M' + x + ' ' + y + ' q3 -1 5 3 q1 -4 5 -5', null, '#6d5269', 1.2);
  }
  for (const s of [0, 1]) {
    g.save();
    if (s) {
      g.translate(W, 0);
      g.scale(-1, 1);
    }
    shape('M0 270 Q80 266 170 329 Q250 356 385 420 H0Z', foliage[0]);
    for (let i = 0; i < 18; i++) shrub(i * 20, 300 + 7 * i, 46, 29, foliage, 120);
    if (!s) {
      shape('M75 364 L292 315 L351 318 L189 376Z', '#644859', '#9e7374', 2);
      for (let j = 0; j < 9; j++) line(80 + j * 24, 364 - j * 5.4, 194 + 18 * j, 375 - 6.4 * j, '#ba8c81', 1.5);
      for (let j = 0; j < 2; j++) {
        let x = 295 + j * 47;
        box(x, 297, 6, 36, '#493248');
        box(x, 296, 6, 3, pale);
        glint(x, 296, 13, '#fdd684bb');
      }
    }
    for (let i = 0; i < 49; i++) {
      let x = r() * 386,
        y = 342 + x * 0.23 + r() * 50;
      line(x, y, x + 16, y + 66, '#74765d', 2);
      shrub(x, y, 15, 14, ['#b37ea1', '#f5beac', '#d79fb6', '#846796', '#f2ccc7'], 40);
    }
    shape('M-5 381 Q67 282 53 184 Q40 41 339 -8 H-5Z', '#35293fd9');
    shape('M-20 220 Q112 50 338 71 Q172 46 87 108 Q219 42 419 19 L0 -8Z', '#392c47');
    for (let i = 0; i < 69; i++) {
      const x = r() * 430,
        y = 103 - 0.28 * x + r() * 46;
      shrub(x, y - 50, 54, 52, foliage, 80);
    }
    for (let j = 0; j < 100; j++) {
      const x = r() * 421,
        y = 80 - x * 0.23 + r() * 61,
        len = (20 + r() * 110) * (1 - x / 575);
      const pigment = pick([
        ['#685189', '#936cb4', '#bf91c5', '#ddaacc'],
        ['#8d619d', '#b683b5', '#dea7c6', '#ffdbd9'],
        ['#634477', '#795293', '#9b77b7', '#c0a4d6'],
      ]);
      line(x, y - 29, x + 5, y + len, '#655575', 0.9);
      for (let k = 0; k < 56; k++) {
        const f = k / 56,
          b = (1 - f) * 9 + r() * 3;
        oval(
          x + (r() - 0.5) * b * 1.8 + f * 5,
          y + len * f - 14 * r(),
          1.4 + r() * 2.3,
          1.6 + r() * 3.5,
          pigment[Math.min(3, Math.floor(2.4 * f + r() * 1.8))],
          r() * 1.8 - 1
        );
      }
    }
    for (let j = 0; j < 45; j++) {
      let x = r() * 310,
        y = 119 + r() * 260;
      glint(x, y, 7, '#ffe99996');
      oval(x, y, 1, 1, '#fff3bb');
    }
    g.restore();
  }
  for (let j = 0; j < 85; j++) {
    let x = r() * 940 + 55,
      y = 169 + r() * 245;
    oval(x, y, 0.9 + r() * 2.4, 0.95, '#ffe7d6bc', r() * 3);
  }
  for (let i = 0; i < 28000; i++) {
    g.fillStyle = r() > 0.5 ? '#fff1ea12' : '#33173911';
    g.fillRect(r() * W, r() * H, r() * 1.7, r() * 1.5);
  }
}
export function specimen(canvas, id) {
  const { pigment, structure, stone } = gardenAppearance(id);
  const color = 'rgb(' + pigment.map((v) => Math.round(v * 255)).join(',') + ')';
  const c = canvas.getContext('2d');
  if (!c) return;
  c.scale(2, 2);
  c.translate(17, 16);
  if (stone) {
    c.fillStyle = color;
    c.beginPath();
    c.ellipse(1, 4, 14, 10, -0.38, 0, Math.PI * 2);
    c.fill();
    c.fillStyle = '#ffffff70';
    c.beginPath();
    c.ellipse(-3, 1, 7, 2, -0.5, 0, Math.PI * 2);
    c.fill();
    return;
  }
  c.fillStyle = '#74947a';
  c.strokeStyle = '#759073';
  c.lineWidth = 1.2;
  c.beginPath();
  c.moveTo(4, 25);
  c.quadraticCurveTo(-2, 10, 0, 0);
  c.stroke();
  function leaf(x, y, w, h, a) {
    c.beginPath();
    c.ellipse(x, y, w, h, a, 0, 2 * Math.PI);
    c.fill();
  }
  leaf(-3, 17, 2.25, 6, -0.83);
  leaf(6, 14, 2.6, 7, 0.75);
  const n = 7 + structure * 2;
  c.rotate(0.3);
  for (let i = 0; i < n; i++) {
    c.rotate((2 * Math.PI) / n);
    c.fillStyle = color;
    leaf(0, -7, 4, 7, 0.1);
    c.fillStyle = '#ffead679';
    leaf(-1, -8, 2, 5, -0.12);
  }
  c.fillStyle = '#925631';
  leaf(0, 0, 4, 4, 0);
  c.fillStyle = '#f1ba61';
  leaf(0.4, -0.7, 3, 3, 0);
}
