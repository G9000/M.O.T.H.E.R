import * as T from 'three';
import { atelier, halos, random, TAU } from './shapes.js';

const dark = '#252341', bronze = '#965239', amber = '#ffb54f', gold = '#ffdf8d', pearl = '#ffefb8';
const stone = '#9996bb', molding = '#d3b3ac', shadow = '#484061';
const sin = Math.sin, cos = Math.cos;

// Curved slate, gilding and stained glass share one static surface. The vertex
// tints bake in the light reflected by the windows instead of adding point lights.
function enamel() {
  const positions = [], colors = [], palette = new Map();
  function tint(hex) {
    if (!palette.has(hex)) palette.set(hex, new T.Color(hex).toArray());
    return palette.get(hex);
  }
  function quad(a, b, c, d, bottom, top = bottom, shade = 1) {
    positions.push(...a, ...b, ...c, ...a, ...c, ...d);
    const lo = tint(bottom), hi = tint(top);
    for (const color of [lo, lo, hi, lo, hi, hi]) {
      colors.push(color[0] * shade, color[1] * shade, color[2] * shade);
    }
  }
  function mesh() {
    const geometry = new T.BufferGeometry();
    geometry.setAttribute('position', new T.Float32BufferAttribute(positions, 3));
    geometry.setAttribute('color', new T.Float32BufferAttribute(colors, 3));
    return new T.Mesh(geometry, new T.MeshBasicMaterial({ vertexColors: true, side: T.DoubleSide }));
  }
  return { quad, mesh };
}

export function glasshouse() {
  const { put, rod, finish } = atelier(), { quad, mesh } = enamel();
  const rand = random(538), glow = [], stars = [];
  const jewel = (x, y, z, radius, color = pearl) =>
    put('round', color, x, y, z, radius, radius, radius, 0, false);
  const disc = (x, y, z, r, h, color) => put('disc', color, x, y, z, r, h, r);
  const rim = (x, y, z, r, h, color) => put('disc', color, x, y, z, r, h, r, 0, false);
  const line = (a, b, width, color) => rod(a, b, width, color, 'post', false);

  // A lancet window sits in its own tangent plane. Layered reveals and glazing
  // bars remain readable when viewed from the other bank of the lake.
  function lancet(x, y, z, a, width, h, portal = false) {
    const p = (u, v, d = 0) => [x + cos(a)*u + sin(a)*d, y+v, z - sin(a)*u + cos(a)*d];
    const rect = (u, v, w, height, d, color, top) =>
      quad(p(u,v,d), p(u+w,v,d), p(u+w,v+height,d), p(u,v+height,d), color, top);
    const spring = h - width*.59, radius = width/2;
    const pane = ['#ff9d41','#ffde85','#f77e43','#ffc15e','#ffcb6e'][Math.floor(rand()*5)];
    function arch(r, d, base, crown, bottom) {
      rect(-r, bottom, r*2, spring-bottom, d, base, crown);
      let last = r, prev = spring;
      for (let i = 1; i <= 7; i++) {
        const f = i/7, b = r*(1-Math.pow(f, 2.15)), v = spring + r*1.18*f;
        quad(p(-last,prev,d), p(last,prev,d), p(b,v,d), p(-b,v,d), crown);
        last = b; prev = v;
      }
    }
    arch(radius*1.29, 0, dark, bronze, -width*.095);
    arch(radius*1.16, .023, bronze, amber, -width*.052);
    arch(radius*1.07, .04, dark, dark, -.02);
    arch(radius, .052, portal ? '#bf542d' : '#ca6029', portal ? pearl : pane, 0);
    rect(-radius*1.34, -width*.12, width*1.34, width*.087, .07, '#885443', '#e6ae70');
    const bar = width*.052;
    for (const u of portal ? [-.32,0,.32] : [0]) {
      rect(u*width-bar/2, 0, bar, spring, .08, dark);
    }
    rect(-radius, spring-.025, width, bar, .082, dark);
    for (const sign of [-1,1]) {
      line(p(0,spring,.088), p(sign*radius*.73,spring+radius*.58,.088), bar*.33, dark);
    }
    if (portal) {
      for (const v of [.26, spring*.74]) rect(-radius, v, width, .09, .087, dark);
      for (const sign of [-1, 1]) {
        put('box', molding, ...p(sign*width*.665, spring*.5), .25, spring+.26, .38);
        for (const v of [0,spring]) put('box', bronze, ...p(sign*width*.665,v), .42,.19,.52);
        jewel(...p(sign*.16, 1.22,.18), .072);
      }
      jewel(...p(0, spring+radius*.58, .1), .17, amber);
    }
    glow.push([...p(0, h*.62, .23), width*2.9]);
  }

  // A surface of revolution with a flared edge. The ribs follow the curve and
  // thin as they converge, so there are no overlapping poles at the tips.
  function canopy(x, y, z, r, h, profile, ribs) {
    const n = ribs*3;
    const at = (i, row, bias = 0) => {
      const a = i*TAU/n, radius = row[0]*r + bias;
      return [x + sin(a)*radius, y + row[1]*h, z + cos(a)*radius];
    };
    for (let i = 0; i < n; i++) {
      const a = (i+.5)*TAU/n;
      const shade = (.73 + .24*cos(a+.9)) * (.91 + rand()*.16);
      for (let j = 1; j < profile.length; j++) {
        const lo = profile[j-1], hi = profile[j];
        quad(at(i,lo),at(i+1,lo),at(i+1,hi),at(i,hi),lo[2],hi[2],shade);
        if (i%3 === 0)
          quad(at(i-.04,lo,.012),at(i+.04,lo,.012),at(i+.04,hi,.012),at(i-.04,hi,.012),
            '#da9953', '#5fb3ae', shade);
      }
    }
  }

  function spire(x,y,z,r,h) {
    canopy(x,y,z,r,h,[
      [1,0,'#192240'], [1,.019,'#f6ac50'], [.92,.038,'#3598a8'],
      [.69,.16,'#255573'], [.5,.36,'#222c58'], [.55,.365,'#b38760'],
      [.41,.44,'#33658f'], [.23,.67,'#2d345f'], [.115,.87,'#285075'],
      [.032,1,'#54b8c7'],
    ], 10);
    rim(x,y+h*.92,z,r*.113,.087,amber);
    line([x,y+h*.91,z], [x,y+h+.66,z], .025, '#d39755');
    jewel(x, y+h+.18,z,.099,amber);
    jewel(x, y+h+.68,z,.054);
    stars.push([x,y+h+.18,z,1.2]);
  }

  function tower(x,z,r,h,peak) {
    disc(x,h*.5,z,r,h,stone);
    disc(x,.5,z,r*1.065,.98,shadow);
    const floors = Math.max(1, Math.floor(h/2.84));
    const step = (h-1.2)/floors;
    const columns = r > 1.5 ? 10 : 8;
    for (let j=0;j<floors;j++) {
      const y = 1 + j*step;
      disc(x,y,z,r*1.067,.21,molding);
      rim(x,y+.07,z,r*1.076,.042,'#cf8649');
      for (let i=0;i<columns;i++) {
        const a = i*TAU/columns;
        lancet(x+r*sin(a), y+.34, z+r*cos(a), a, r*3.61/columns, step*.75);
        const mid = a+Math.PI/columns;
        put('box',molding,x+r*sin(mid),y+step*.53,z+r*cos(mid),.115,step,.12,mid);
      }
    }
    for (const [dy, size, color] of [[-.4,1.04,shadow],[-.22,1.09,molding],[-.06,1.13,shadow]])
      disc(x,h+dy,z,r*size,.174,color);
    for(let i=0;i<columns;i++) {
      const a = (i+.5)*TAU/columns;
      jewel(x+sin(a)*r*1.12,h-.25,z+cos(a)*r*1.12,.067);
      if (cos(a)<.25) continue;
      const length = .48 + ((i+2*floors)%3)*.42;
      const u = x+sin(a)*r*1.12, v = z+cos(a)*r*1.12;
      line([u,h-.25,v],[u,h-length,v],.015,'#cb8a4c');
      jewel(u,h-length,v,.075,amber);
      stars.push([u,h-length,v,1.14]);
    }
    spire(x,h,z,r*1.22,peak-h);
  }

  // Concentric brass rails enclose a twelve-petalled astrolabe. The dial
  // faces south across the lake, with the hands set to the evening hour.
  function astrolabe() {
    const cy = 6.83, z = 4.27;
    const point = (a,r,d=0) => [sin(a)*r,cy+cos(a)*r,z+d];
    const radial = (radius, depth, color, lit=false) =>
      put('disc',color,0,cy,z+depth,radius,.08,radius,[Math.PI/2,0,0],lit);
    put('disc',shadow,0,cy,3.65,2.25,1.2,2.25,[Math.PI/2,0,0]);
    radial(2.19,0,bronze,true);
    radial(2.04,.065,amber);
    radial(1.95,.122,'#291c3d');
    radial(1.71,.175,'#ffca65');
    radial(1.61,.22,'#743852');
    radial(1.51,.27,'#1f3659');
    for(let i=0;i<60;i++) {
      const a = TAU*i/60;
      line(point(a,i%5 ? 1.84 : 1.745,.2),point(a,1.925,.2),i%5 ? .018:.043,pearl);
      if (i%5) continue;
      const tip = point(a,1.51,.335);
      for (const sign of [-1,1]) {
        const p = point(a+sign*.21,1.06,.335);
        const q = point(a+sign*.18,.69,.335);
        quad(point(a,.38,.33),q,p,tip,'#bb4d2c','#ffc859');
        line(tip,p,.027,pearl);
        line(p,q,.027,gold);
        line(q,point(a,.38,.33),.027,amber);
      }
      jewel(...point(a,2.11,.135), .095, gold);
      jewel(...point(a+Math.PI/12,1.385,.33),.057,pearl);
    }
    radial(.54,.355,amber);
    radial(.435,.399,'#fff3b1');
    for (const [angle,r] of [[-1.04,1.02],[.74,1.51]]) {
      line(point(angle,-.23,.49),point(angle,r,.49),.07,dark);
      line(point(angle,-.23,.56),point(angle,r-.06,.56),.023,pearl);
    }
    jewel(...point(0,0,.61),.146,'#6a3350');
    glow.push([0,cy,z+.4,6.74]);
  }

  // Stepped side galleries, their tall spires staggered behind smaller turrets.
  for (const sign of [-1,1]) {
    const center = sign*6.42;
    put('box',stone,center,2.43,-.42,7.04,4.87,4.37);
    put('box',shadow,center,.44,-.41,7.19,.85,4.6);
    for (const s of [-1,1]) {
      put('box','#42688c',center,5.41,-.42+s*1.2,7.35,.2,2.88,[s*.49,0,0]);
      put('box',bronze,center,4.76,-.42+s*2.51,7.28,.21,.21);
      for (let i=0;i<7;i++) {
        const x = center + i-3;
        lancet(x,1.06,-.42+s*2.2,s<0 ? Math.PI : 0,.64,3.13);
        line([x,4.84,-.42+s*2.54],[x,6.21,-.42],.029,'#7b958e');
      }
    }
    for (const y of [.77, 4.55]) put('box',molding,center,y,1.82,7.11,.22,.32);
    for (let i=0;i<38;i++) {
      const f = i/37, x = sign*(4.18+4.63*f);
      const y = 4.66 - Math.abs(sin(2*Math.PI*f))*.84;
      jewel(x,y,2.21,.048+(i%9===0 ? .067:0), i%2 ? amber:pearl);
      if (i%5===0) stars.push([x,y,2.26,1.4]);
    }
  }
  tower(-5.89,-.61,1.58,8.85,14.46);
  tower(5.29,-1.36,1.61,9.6,15.49);
  tower(-9.38,.21,1.28,5.24,8.71);
  tower(9.16,.14,1.41,6.33,10.64);
  tower(-3.42,2.47,1.19,6.14,10.34);
  tower(3.54,2.46,1.28,7.03,11.52);

  // The round winter garden with its central lantern, turquoise glass cupola,
  // arched entrance and botanical reliefs beside the door.
  disc(0,4.58,0,4.1,9.16,stone);
  for (const [y,r,h,c] of [[.41,4.33,.82,shadow],[.84,4.21,.12,molding],
    [4.45,4.19,.21,shadow],[8.87,4.26,.26,molding],[9.06,4.38,.16,shadow]]) disc(0,y,0,r,h,c);
  for (let i=0;i<24;i++) {
    const a = i*TAU/24;
    if (i>=3 && i<=21) {
      for(const y of [1.15,4.96]) lancet(4.11*sin(a),y,4.11*cos(a),a,.71,3.12);
    }
    jewel(4.3*sin(a),8.87,4.3*cos(a),.092);
  }
  canopy(0,9.1,0,4.58,3.62,[
    [1,0,'#ecab5e'],[.99,.029,'#5bbdb8'],[.92,.09,'#263956'],
    [.91,.25,'#427c96'],[.88,.43,'#488891'],[.81,.61,'#224464'],
    [.72,.74,'#2a5673'],[.59,.86,'#308492'],[.41,.955,'#54bdb7'],[.23,1,'#e5a968'],
  ],24);
  for (const [y,r] of [[9.99,4.19],[11.32,3.72],[12.19,2.74]]) rim(0,y,0,r,.047,'#ba8d5e');
  disc(0,13.26,0,1.05,1.22,shadow);
  for (let i=0;i<10;i++) {
    const a = i*TAU/10;
    lancet(1.07*sin(a),12.8,1.07*cos(a),a,.38,.94);
  }
  spire(0,13.9,0,1.46,2.85);
  for(const sign of [-1,1]) {
    // Spiralling leafwork hugging the piers.
    for (let i=0;i<19;i++) {
      const f=i/18, x=sign*(2.2+sin(f*9)*.17), y=.68+f*5.22;
      put('round',i%2 ? '#458980':'#336465',x,y,3.86,.12,.31,.085,[0,0,i%2 ? -.74:.74]);
      if(i%3===0) jewel(x+sign*.13,y,3.96,.064,amber);
    }
    put('box',bronze,sign*2.12,2.54,4.1,.5,.11,.57);
    jewel(sign*2.12,2.87,4.19,.245);
    glow.push([sign*2.12,2.91,4.38,3.57]);
  }
  for(let i=0;i<4;i++) put('box',molding,0,.11+i*.13,4.79-i*.23,4.66-.26*i,.22,1.06);
  put('box',shadow,0,2.39,3.77,3.76,4.08,1.02);
  lancet(0,.59,4.32,0,2.74,3.78,true);
  astrolabe();
  const group = finish('Glasshouse');
  group.add(mesh(), halos(glow,'#ff842d',.37), halos(stars,'#ffc750',.81));
  group.position.z = -27.4;
  return group;
}
