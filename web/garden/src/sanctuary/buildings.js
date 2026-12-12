import { TAU, atelier, halos, random } from './shapes.js';
import { glasshouse } from './building-observatory.js';

const brass = '#b78655', edge = '#473145', ivory = '#ffdfa0', slate = '#405a7a';
const pick = (a, rand) => a[Math.floor(rand() * a.length)];

function library() {
  const { put, rod, finish } = atelier(), rand = random(172);
  const books = ['#ca7466', '#789998', '#9a6777', '#db9d55', '#afc5aa', '#75618e', '#ac504e'];
  put('box', '#65445a', 0, 3.18, 0, 14, 6.3, 5);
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
  put('box', '#edaa55', 0, 2.55, 2.79, 2.18, 4.3, .2, 0, false);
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
  group.add(halos([[0, 5.91, 4, 5], [0, 2.47, 3.27, 4.75],
    ...[-5.94,-4.1,-2.2,2.2,4.1,5.94].map(x => [x,5.21,3.28,3.9])], '#ffb551', .35));
  group.position.x = 26.5;
  group.rotation.y = -Math.PI / 2;
  return group;
}

function lamps() {
  const { put, rod, finish } = atelier(), glow = [];
  const lamp = (x, z, height, scale = 1) => {
    const ring = (y, radius, depth, color, lit=true) =>
      put('post',color,x,y,z,radius*scale,depth*scale,radius*scale,0,lit);
    const metal = '#284058';
    ring(.2,.255,.22,metal);
    ring(.34,.215,.055,brass);
    put('limb',metal,x,.51,z,.158*scale,.42,.158*scale);
    put('post',metal,x,height/2,z,.065*scale,height,.065*scale);
    for (const y of [.7, height-.55*scale, height-.42*scale]) ring(y,.09,.046,brass);
    ring(height-.36*scale,.244,.105,metal);
    ring(height-.319*scale,.23,.037,'#d4984d',false);
    put('disc','#ffb349',x,height,z,.178*scale,.604*scale,.178*scale,0,false);
    put('round','#fff0ad',x,height,z,.202*scale,.29*scale,.202*scale,0,false);
    const side = (a,y,r) => [x + Math.sin(a)*r*scale,height+y*scale,z + Math.cos(a)*r*scale];
    for(let i=0;i<6;i++) {
      const a = (i+.5)*TAU/6;
      rod(side(a,-.32,.179),side(a,.34,.255),.024*scale,brass);
      rod(side(a,.31,.25),side(a,.58,.025),.016*scale,brass);
    }
    ring(height+.327*scale,.279,.083,metal);
    ring(height+.306*scale,.28,.024,brass);
    put('spire',metal,x,height+.5*scale,z,.3*scale,.295*scale,.3*scale);
    put('post',brass,x,height+.664*scale,z,.028,.25*scale,.028);
    put('round',brass,x,height+.762*scale,z,.052,.081,.052);
    glow.push([x,height,z,2.58*scale]);
  };
  for (let i = 0; i < 16; i++) {
    const a = (i+.5)/16*TAU + (i===0 ? .096 : i===15 ? -.096 : 0);
    lamp(Math.sin(a)*12.22,Math.cos(a)*12.22,1.38,.71);
  }
  for (const sign of [-1,1]) {
    const x = sign*2.1;
    lamp(x,13.5,2.16,.86);
    lamp(x,16.8,2.39,.88);
    for(let i=1;i<=5;i++) lamp(x,16.8+i*2.8,2.39+i*.15);
    // Strings begin behind the entrance view to keep a clear path to the lake.
    let previous = [x, 2.68, 16.8];
    for (let i = 1; i <= 25; i++) {
      const p = [x, 2.68 + i*.03 - Math.abs(Math.sin(i*Math.PI/5))*.45, 16.8 + i*.56];
      rod(previous,p,.016,edge);
      previous = p;
      if (i%5) {
        put('round',ivory,...p,.069,.126,.069,0,false);
        glow.push([...p,.79]);
      }
    }
  }
  const group = finish('Lanterns');
  group.add(halos(glow,'#ff992e',.83));
  return group;
}

export function buildings(scene) {
  scene.add(glasshouse(), library(), lamps());
}
