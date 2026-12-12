import * as T from 'three';
import { TAU, halos, random } from './shapes.js';
import { sprays } from './grove-brushes.js';
import { gap, masonry, plantLawn, trail } from './grove-earth.js';

export { lawn } from './grove-earth.js';

const palette = {
  Spring: {
    grass: '#275e59', shadow: '#101832', leaf: '#145366', tip: '#79dbc0',
    bloom: ['#cb58a6','#ffc5dd','#ffa7cd','#ffeda5'], festoons: ['#9f56c4','#ffd8ff'],
  },
  Summer: {
    grass: '#1c4856', shadow: '#0b1229', leaf: '#123c55', tip: '#44cfa8',
    bloom: ['#9450de','#efc0ff','#ff93c4','#ffe98c'], festoons: ['#7640c8','#f1c4ff'],
  },
  Autumn: {
    grass: '#664754', shadow: '#200f2d', leaf: '#78334e', tip: '#ef9756',
    bloom: ['#da3847','#ffe28b','#ffc9ad','#f99d60'], festoons: ['#a93e7e','#ffceb1'],
  },
  Winter: {
    grass: '#a6bedb', shadow: '#111837', leaf: '#365679', tip: '#d6f7ff',
    bloom: ['#5877da','#dedfff','#ffffff','#a0eaff'], festoons: ['#605ec7','#efffff'],
  },
};
export const SEASONS = Object.keys(palette);

export function grove(ground, season) {
  const p = palette[season] || palette.Summer;
  plantLawn(ground, p);
  const leaves = sprays(p), wood = masonry();
  const { spray } = leaves, { branch, rock } = wood;
  const rnd = random(61355), pick = list => list[Math.floor(rnd()*list.length)];
  const purple = [], gold = [];
  function clump(tile,x,z,w,h,light = 1) {
    const yaw = rnd() * Math.PI;
    spray(tile,x,.095,z,w,h,yaw,light);
    spray(tile,x,.095,z,w*.93,h*.92,yaw+1.57,light*.82);
  }

  function crown(x,y,z,size,flowering,light) {
    for (let j = 0; j < 4; j++) {
      const a = j * 1.66 + rnd()*.3;
      const dx = Math.cos(a)*size*.18, dz = Math.sin(a)*size*.18;
      spray(flowering ? 13 : pick([10,11,12]),x+dx,y-size*(.4-rnd()*.19),z+dz,
        size*(.85+rnd()*.47),size*(.52+rnd()*.29),a,light*(.69+rnd()*.48));
    }
  }
  function cascade(x,y,z,w,h,yaw) {
    spray(pick([8,9]),x,y-h,z,w,h,yaw,.74+rnd()*.52,(rnd()-.5)*.28);
    if (rnd() < .34) purple.push([x,y-h*.73,z,w*1.53]);
  }

  // Six principal limbs, each splitting into smaller falling boughs.
  function wisteria() {
    const x = -25;
    branch([[x,0,0],[x+.4,2.2,-.35],[x-.4,4.7,.23],[x+.2,7.6,.1],[x,10,0]],1.63,.38);
    for (let i=0;i<6;i++) {
      const a=i*TAU/6+.15, u=Math.cos(a), v=Math.sin(a), y=7.7+rnd()*1.9;
      branch([[x+u*4,0,v*4],[x+u*1.6,.77,v*1.7],[x+u*.79,2.6,v*.86],
        [x+u,4.6,v*.9],[x+u*3.7,5.95,v*3.7],[x+u*5.9,y,v*6]],.14,.13);
      branch([[x+u*.53,2.3,v*.56],[x+u,4.6,v*.9],[x+u*3.7,5.95,v*3.7],
        [x+u*5.9,y,v*6],[x+u*7.4,y-.19,v*7.4]],.69,.08);
      branch([[x+u*.4,2.6,v*.32],[x+u*1.6,.77,v*1.7],[x+u*4,0,v*4]],.6);
      for (let j=-1;j<=1;j++) {
        const b=a+j*.26, r=j===0?7.4:6;
        const X=x+Math.cos(b)*r, Z=Math.sin(b)*r, Y=y+.38-rnd()*.95;
        branch([[x+u*3.7,5.95,v*3.7],[X*.9+x*.1,Y-.52,Z*.9],[X,Y,Z]],.29);
        crown(X,Y+.37,Z,5,true,1.21);
        for (let k=0;k<13;k++) {
          const c=(k/13)*TAU, s=1.1+rnd()*.8;
          cascade(X+s*Math.cos(c),Y+.17,Z+s*Math.sin(c),1.28+rnd()*.72,
            1.8+rnd()*2.93,c+1.57);
        }
      }
    }
    crown(x,9.8,0,10,true,1.32);
  }
  wisteria();

  // Two old trees reaching in from the banks, leaving a window over
  // the water. Shorter sprays close to the path frame the distant spires.
  for (const side of [-1,1]) {
    // Keep roots on a stone shelf inside the shore, clear of the
    // innermost flower bed and its viewing positions at radius 12.75.
    const x=side*5.5, z=10.07;
    rock(x,z,1.42,1.48,.39,.3,'#504158');
    branch([[x,-.1,z],[x+side*.35,2,z],[x,4.1,z],[x-side*1.5,6.4,z-.55],
      [x+side*.33,9,z-1],[x+side,11,z-1.8]],.93,.19);
    for (let i=0;i<7;i++) {
      const a=TAU*i/7;
      branch([[x,1.6,z],[x+Math.cos(a),.42,z+Math.sin(a)],
        [x+Math.cos(a)*2.25,0,z+Math.sin(a)*2.25]],.42);
    }
    for (let j=0;j<5;j++) {
      const X=side*(2.12+j*.97), Z=11.8+Math.sin(j*4)*1.14, Y=6.25+j*.16+rnd()*.52;
      branch([[x,3.8,z],[x-side*.8,5.2,z-.35],[X+side*.6,Y-.25,Z-.23],[X,Y,Z]],.33);
      crown(X,Y+.38,Z,3.38+j*.53,j%2===0,.92);
      for (let k=0;k<5;k++) {
        cascade(X+side*rnd()*.73,Y+.12,Z+(.38+rnd()*.84),.83+rnd()*.68,
          (j === 0 ? .74 : 1.51)+rnd()*1.37,rnd()*.78-.39);
      }
    }
    crown(x,9.8,z,9,false,.84);
  }

  for (let i=0;i<214;i++) {
    const a=i*2.4,r=34+rnd()*28;
    const x=Math.sin(a)*r,z=Math.cos(a)*r;
    const h=(10+rnd()*19)*(z < 0 && Math.abs(x) < 34 ? .31 : .89);
    spray(i%2?14:15,x,0,z,h*(.42+rnd()*.29),h,-a,.35+rnd()*.64);
  }
  for (let i=0;i<52;i++) {
    const a=i*2.4, r=24+rnd()*12, x=Math.sin(a)*r,z=Math.cos(a)*r;
    if (Math.min(Math.abs(x),Math.abs(z))<8) continue;
    const h=(6+rnd()*8)*(z < 0 && Math.abs(x) < 22 ? .41 : 1), X=x+(rnd()-.5)*3;
    branch([[x,0,z],[x+.65,h*.32,z+.6],[X,h*.76,z-.33],[X,h,z]],.62,.12);
    crown(X,h,z,7+rnd()*4,i%6===0,.49+rnd()*.42);
    for (let j of [-1,1]) {
      branch([[x+.65,h*.32,z+.6],[x+j*1.6,h*.58,z],[x+j*3.6,h*.73,z+j]],.29);
      crown(x+j*3.6,h*.74,z+j,5.8,false,.47+rnd()*.54);
    }
    crown(x,1.18,z,5,false,.64);
  }

  // Weathered flagstones on the landing. Deliberately offset joins and
  // hand-sized fragments let the grassy edge show through.
  const stones = ['#dfae91','#daaa93','#bb8e88','#edc5a3','#bc918c'];
  for (let z=12.25;z<28;z+=.67+rnd()*.24) {
    const x=trail(z), join=(rnd()-.5)*.94;
    for (const side of [-1,1]) {
      const w=.73-side*join*.46;
      rock(x+join+side*w,z,w,.38+rnd()*.12,.172+rnd()*.039,rnd()*.23-.14,pick(stones));
      for (let i=0;i<5;i++) {
        const u=x+side*(1.29+rnd()*.46), v=z+rnd()*.77;
        rock(u,v,.04+rnd()*.19,.044+rnd()*.16,.157+rnd()*.041,rnd()*3,pick(stones));
        clump(0,u,v,.26+rnd()*.29,.13+rnd()*.19,.92);
      }
    }
  }
  const bank = ['#42415b','#3b4457','#53506d','#424f69'];
  for (let i=0;i<202;i++) {
    const a=i*TAU/202,x=Math.sin(a)*12,z=Math.cos(a)*12;
    if (z>10 && Math.abs(x)<1.75) continue;
    rock(x,z,.22+rnd()*.34,.21+rnd()*.31,.21+rnd()*.38,rnd()*3,pick(bank));
    if (rnd()<.54) clump(1,x*1.023,z*1.023,1.24,.48+rnd()*.58,.75);
    if (rnd()<.34) clump(7,x*1.026,z*1.026,.77,.32+rnd()*.72,1.19);
  }
  for (let i=0;i<6200;i++) {
    const a=i*2.4,r=12+rnd()*25,x=Math.sin(a)*r,z=Math.cos(a)*r;
    if (gap(x,z)<.62 || (z>11 && Math.abs(x)<2)) continue;
    const h=(.17+rnd()*.26)*(r>20?1.9:1);
    const size=.49+rnd()*.83;
    clump(pick([0,0,0,1,2]),x,z,size,h,.38+rnd()*.52);
    if (rnd()<.18) clump(pick([4,5,6,7]),x,z,size*.64,h*1.36,.93+rnd()*.53);
  }

  // Build patches in layers from the soil up. The small warm blooms
  // trace the path, with luminous taller drifts under the trees.
  for (const side of [-1,1]) {
    for (let i=0;i<490;i++) {
      const x=side*(1.83+rnd()*5.85),z=11.98+rnd()*9.62, s=.36+rnd()*.7;
      const h=.24+rnd()*.39;
      clump(0,x,z,s,h,.51+rnd()*.68);
      if (i%3===0) clump(pick([1,1,2]),x,z,s*1.28,h*1.4,.8);
    }
    for (let i=0;i<27;i++) {
      const z=12.3+i*.31, x=(2.37+.43*Math.sin(z*1.9)+rnd()*1.44)*side;
      const tile=pick([4,4,5,6,7]);
      const h=(.49+rnd()*.45+(tile === 5 ? .67 : 0))*(Math.hypot(x,z) < 13.37 ? 1 : .59);
      for (let j=0;j<3;j++) {
        const u=x+side*rnd()*.76, v=z+rnd()*.62;
        clump(tile,u,v,.51+rnd()*.39,h*(.67+rnd()*.46),1.34);
        clump(1,u,v,.88+rnd()*.49,h*.64,1.04);
      }
      (tile===6?gold:purple).push([x,.1+h*.68,z+.4,.88+rnd()*.83]);
      if (i%3===0) {
        const u=side*(4.17+rnd()*1.42);
        crown(u,.28,z,1.33,false,.55);
        clump(1,u-side*.56,z,1.63,.76,.92);
        rock(u-side*.63,z+.3,.6,.32,.24+rnd()*.28,rnd(),pick(bank));
      }
    }
    for (let j=0;j<36;j++) {
      const z=12.4+rnd()*7.4, x=trail(z)*.56+side*(1.74+rnd()*.41);
      clump(pick([4,6,7]),x,z,.29+rnd()*.44,.22+rnd()*.38,1.52);
      gold.push([x,.39,z,.49]);
    }
  }
  // Keep the palace reflection unobstructed down the middle of the lake.
  for (const bearing of [-2.36,-1.73,-1.19,-.33,.4,.94,1.72,2.65]) {
    for (let j = 0; j < 14; j++) {
      const a = bearing + (rnd()-.5)*.24, r = 9.65 + rnd()*2.17;
      const x = Math.sin(a)*r, z = Math.cos(a)*r, w = .17 + rnd()*.6;
      spray(3,x,.024 + j*.001,z,w,w*.84,rnd()*TAU,.51);
      if (j%5 === 1) {
        spray(6,x,.032,z,w*.46,w*.39,-a,1.5);
        gold.push([x,.13,z,w]);
      }
    }
  }
  const group = new T.Group();
  group.add(wood.finish(), leaves.finish(), halos(purple,'#bd81ff',.39), halos(gold,'#ffd494',.5));
  return group;
}
