import { district, elevation, features, pathDistance, randomFor, TILE } from './trails.js';

const {PI,cos,sin,hypot}=Math;
const crown=[
  [[1.4,1.19,.92],[.82,1.0,.91],[1.2,1.13,.89]],
  [[6.3,1.56,4.9],[3.9,1.02,2.9],[.9,1.24,1.02]],
  [[.64,.82,1.22],[1.02,1.17,1.64],[.91,.89,1.2]],
  [[2.6,1.42,.52],[3.2,1.41,.59],[1.7,1.26,.6]],
];

// Kept in world coordinates on the CPU, translated to a nearby origin for the GPU.
export function grove(i,j) {
  const {trees,pond,arch}=features(i,j),rand=randomFor(i+441,j+813);
  const items=[],x=i*TILE,z=j*TILE;
  const spin=()=>rand()*2*PI;
  /** @param {number[]} [tint] */
  function add(name,x,y,z,size,yaw=spin(),tint,depth=size) {
    items.push({name,x,y,z,size,yaw,tint,depth});
  }
  for(const tree of trees){
    const {x,z,size}=tree,y=elevation(x,z);
    const kind=district(x,z);
    add('Wood_Oak'+Math.floor(rand()*3),x,y-.16,z,size);
    const tint=crown[kind][Math.floor(rand()*3)];
    for(let k=0;k<16;k++){
      const a=spin(),r=k<4?rand()*1.5:1.97+rand()*2.08;
      const h=8.74-.76*r+1.8*rand();
      add('Grove_Crown'+k%3,x+r*cos(a)*size,y+h*size,z+r*sin(a)*size,
        (2.21+rand()*.94)*size,spin(),tint);
    }
    for(let k=0;k<6;k++){
      const a=spin(),u=x+1.16*cos(a),v=z+1.16*sin(a);
      add('Fern_Bracken',u,elevation(u,v)-.05,v,1.65+1.3*rand());
    }
    for(let k=0;k<3;k++){
      const a=spin(),u=x+1.85*cos(a),v=z+1.85*sin(a);
      if(pathDistance(u,v)<2.47 || (pond && hypot(u-pond.x,v-pond.z)<pond.r))continue;
      const h=elevation(u,v),s=.83+rand()*.87;
      add('Grove_Crown0',u,h+.46*s,v,s,spin(),[.95,1.16,.88]);
      add('Grove_Crown1',u,h+.18*s,v,s*.88,spin(),[.92,1.03,.9]);
      if(kind===0 || kind===1)for(let n=0;n<10;n++){
        const turn=spin(),r=rand()*.71;
        const top=h+s*(1.05-.76*r*r);
        add('Rose_Rambler0_LOD',u+r*s*cos(turn),top,v+r*s*sin(turn),1.35);
      }
    }
  }
  if(arch) {
    const {x,z,size,yaw,posts,gate}=arch;
    const y=elevation(x,z);
    for(const name of ['Lime_Archivolt','Lime_Voussoirs'])add(name,x,y,z,size,yaw);
    for(const p of posts){
      for(const name of ['Lime_Dado','Lime_Acanthus','Lime_FlutedShaft'])add(name,p.x,y,p.z,size,yaw);
      for(let k=0;k<25;k++){
        const a=k*.59;
        const u=p.x+.4*size*cos(a),v=p.z+.4*size*sin(a);
        const h=y+size*(.35+.15*k);
        add('Leaf_Spray0_LOD',u,h,v,1.13,a);
        if(rand()<.52)add('Rose_Rambler0',u+.14*cos(a),h+.085,v+.14*sin(a),1.02);
      }
    }
    for(let k=0;k<68;k++){
      const a=PI*rand(),r=(1.81+rand()*.29)*size,side=(rand()-.5)*size*.68;
      const u=x+cos(yaw)*cos(a)*r+sin(yaw)*side,v=z-sin(yaw)*cos(a)*r+cos(yaw)*side;
      const h=y+3.88*size+r*sin(a)-.12*rand();
      add('Leaf_Spray0_LOD',u,h,v,1.27);
      if(rand()<.67)add('Rose_Rambler1',u,h+.16,v,1.36);
    }
    if(gate)for(let n=0;n<9;n++){
      const d=11.34+.863*n;
      add('Paving_Slab'+n%4,d*i,.022+.004*rand(),d*j,1.69,yaw+.03*(rand()-.5),undefined,.845);
    }
  }
  if(pond) {
    for(let k=0;k<22;k++){
      const a=spin(),r=(.32+rand()*.51)*pond.r;
      const u=x+cos(a)*r,v=z+sin(a)*r;
      add('Pads',u,pond.level,v,.76+rand()*.51,a);
      if(k%3===0)add('Rose_Rambler1',u,pond.level+.026,v,1.48);
    }
    for(let k=0;k<87;k++){
      const a=spin(),r=pond.r+.08+.54*rand();
      const u=x+cos(a)*r,v=z+sin(a)*r;
      add('Grass_Sedge',u,elevation(u,v)-.03,v,1.16+rand()*1.73);
    }
  }
  for(let k=0;k<137;k++){
    const u=x+TILE*(rand()-.5),v=z+TILE*(rand()-.5);
    const d=pathDistance(u,v);
    if(d<1.53 || hypot(u,v)<16.34 || (pond && hypot(u-x,v-z)<pond.r+.28))continue;
    const y=elevation(u,v)-.045;
    const density=.47+.25*sin(u*.71+cos(v*.67))+.23*cos(v*.57+u*.74);
    if(d<2.6 || rand()<density*.81){
      const kind=district(u,v);
      add('Flowers'+kind,u,y,v,(d<2.6 ? .73 : .93)+rand()*.67);
    }else{
      add('Grove_Meadow',u,y,v,1.3+rand()*.91);
    }
  }
  return items;
}
