import { gardenAppearance, companionAppearance } from '../garden/seed.js';
import { beds } from './navigation.js';
import { BufferGeometry, Float32BufferAttribute, Mesh } from 'three';
import layout from './layout.json' with { type: 'json' };

const TAU = Math.PI*2;
function random(seed) {
  return () => ((seed = Math.imul(seed, 1664525) + 1013904223 >>> 0) / 4294967296);
}

const {sin,cos,PI}=Math;
const pigment=a=>a.pigment.reduce((n,c)=>256*n+Math.round(c*255),0);
const mix=(a,b,t)=>{
  const ch=n=>Math.round(((a>>n)&255)*(1-t)+((b>>n)&255)*t);
  return ch(16)*65536+ch(8)*256+ch(0);
};

// One indexed mesh covers an entire bed. The inspection view resamples
// these same curves at higher resolution, without changing the seed.
function garden(detail=false) {
  const positions=[],colors=[],indices=[],uvs=[],uvs2=[];
  let slot=0, region=0, low, high;
  function start(id=slot+1) {
    slot=id;
    region=0;
    low=[Infinity,Infinity,Infinity];
    high=[-Infinity,-Infinity,-Infinity];
  }
  function crown() {
    const center=low.map((v,i)=>(v+high[i])*.5);
    const radius=Math.max(...high.map((v,i)=>v-center[i]));
    return {slot,center,radius,stone:region===4};
  }
  function surface(w,h,sample,closed=false) {
    const start=positions.length/3, stride=closed?w:w+1;
    for(let j=0;j<=h;j++)for(let i=0;i<stride;i++){
      const [p,c]=sample(i/w,j/h,i,j);
      positions.push(...p);
      colors.push((c>>16)/255,((c>>8)&255)/255,(c&255)/255,1);
      // A cutting and its source record can share an ID. Select the actual
      // plant in this batch, including when neighbouring petals overlap.
      uvs.push(slot,region);
      // Pin woody supports and the calyx while leaf tips move freely.
      uvs2.push(i/w,region===0 && closed ? 0 : j/h);
      if(region) for(let k=0;k<3;k++){
        low[k]=Math.min(low[k],p[k]);
        high[k]=Math.max(high[k],p[k]);
      }
      if(!j||i===w)continue;
      const a=start+(j-1)*stride+i,b=a+(i===stride-1?1-stride:1);
      indices.push(a,b,b+stride,a,b+stride,a+stride);
    }
  }
  function finish(name,scene,material){
    const data=new BufferGeometry();
    data.setAttribute('position',new Float32BufferAttribute(positions,3));
    data.setAttribute('color',new Float32BufferAttribute(colors,4));
    data.setAttribute('uv',new Float32BufferAttribute(uvs,2));
    data.setAttribute('petal',new Float32BufferAttribute(uvs2,2));
    data.setIndex(indices);
    data.computeVertexNormals();
    const mesh=new Mesh(data,material);
    mesh.name=name;
    scene.add(mesh);
    return mesh;
  }
  // Regions are 0 foliage, 1 open petal, 2 tubular floret, 3 pollen, 4 mineral.
  return {surface,finish,detail,start,crown,set region(value){region=value;}};
}

// Local polar frame. Each petal rises and curls around its flower's tilted
// axis and each leaf bends around the tangent of the stem.
function frame(origin,bearing,tilt=0) {
  const [x,y,z]=origin;
  const a=sin(bearing),b=cos(bearing),s=sin(tilt),c=cos(tilt);
  return (angle,r,h,w=0)=>{
    const u=sin(angle)*r+cos(angle)*w, v=cos(angle)*r-sin(angle)*w;
    return [x+u*b+a*(v*c+h*s),y+h*c-v*s,z-u*a+b*(v*c+h*s)];
  };
}

function pebbles(b,x,y,z,a,rand) {
  const river=a.form==='river stone';
  const slabs=river?[[.263,.225]]:[[.276,.173],[.234,.136],[.154,.113],[.093,.084]];
  let base=y-.014;
  for(const [i,[width,height]] of slabs.entries()){
    const stone=mix([0x60625e,0x9b9991,0x535b60,0xa9aaa0][i],pigment(a),.37);
    const turn=a.turn+rand()*.94, drift=rand()*.076-.038;
    const point=frame([x+drift,base,z+sin(turn)*.025],turn,.075*rand()-.035);
    const phase=rand()*TAU;
    b.surface(b.detail?48:12,b.detail?18:5,(u,v)=>{
      const angle=u*TAU;
      const irregular=1+.106*sin(3*angle+phase+v*.8)+.049*cos(5*angle+a.phase)+.012*sin(9*angle+v*6);
      const r=(.0003+sin(v*PI)**(river ? .55 : .32))*width*irregular*a.width;
      const h=height*(v+.085*sin(angle+phase)*sin(v*PI));
      const band=v+.098*cos(angle+phase)+.042*sin(3*angle+v*4);
      const tint=mix(stone,0xe7ded0,.053*sin(7*angle+phase+v*17)**2+.26*Math.exp(-((band-.63)**2)*780));
      const p=point(angle,r,h,.043*v*width);
      p[2]=z+(p[2]-z)*(.71*a.depth);
      return [p,mix(0x353d3c,tint,.33+.67*v**.59)];
    },true);
    base+=height-.012;
  }
  return base+.079;
}

function foliage(b,a,scale,stem,rand) {
  const grass=['bearded iris','tulip','lavender'].includes(a.form);
  const green=mix(0x34684a,0x639332,.5+.36*sin(a.phase));
  const count=grass?6:5;
  for(let i=0;i<count;i++){
    const t=grass ? .048 +.084*i:.145+.122*i;
    const angle=a.turn+i*2.399+rand()*.21;
    const point=frame(stem(t),angle);
    const len=(.23+.127*rand())*scale*(1-.38*t);
    const width=len*(grass ? .158 : .308);
    const rise=(grass?1.78:.41)+rand()*.52;
    const tip=rand()*.62;
    b.surface(b.detail?8:2,b.detail?13:4,(u,v)=>{
      const side=2*u-1;
      const ripple=1+.063*sin(v*39+u*1.6);
      const w=side*width*(.014+sin(PI*v)**.78)*ripple;
      const h=len*(v*rise+.234*sin(PI*v)-tip*v**3)+Math.abs(w)*.34;
      const vein=Math.exp(-Math.abs(side)*27)*.238;
      const colour=mix(green,0xc6dc6e,.069+.27*v+vein+.043*cos(v*44-side*4));
      return [point(v*v*.31,len*v,h,w),colour];
    });
  }
}

// A tapered bell tube with a reflexed, scalloped lip. Small dark freckles
// deepen towards the throat of the foxglove.
function bell(b,point,r,hex,large) {
  b.region=2;
  b.surface(b.detail?36:large?20:7,b.detail?14:large?7:3,(u,v)=>{
    const angle=TAU*u, lobe=.5+.5*cos(5*angle);
    const width=r*(.135+.52*sin(v*PI*.95)**.7+.54*v**4+.14*lobe*v**5);
    const h=r*(1.71*v+.44*lobe*v**4);
    const spots=sin(7*angle+v*19)*sin(v*23);
    let colour=mix(0x54203c,hex,.33+.67*v);
    if(spots>.72&&v>.46)colour=mix(colour,0x600e39,.53);
    return [point(angle,width,h),mix(colour,0xffeee0,.43*v**6)];
  },true);
}

function clusters(b,a,stem,scale,hex) {
  b.region=2;
  const berry=a.form==='winterberry', fox=a.form==='foxglove';
  const count=berry?12:fox?9:15;
  for(let i=0;i<count;i++){
    const v=i/(count-1),angle=a.turn+2.4*i;
    const size=scale*(1-.45*v);
    const root=frame(stem(.587+v*.41),angle);
    if(fox){
      bell(b,frame(root(0,.009*size,0),angle,2.29-.92*v),.082*size,hex,false);
    }else{
      const point=frame(root(0,.005*size,0),angle,berry ? 1.04 : .71);
      const r=(berry ? .052 : .036)*size;
      b.surface(b.detail?14:6,b.detail?9:2,(u,t)=>{
        const width=r*(.018+sin(PI*t)**.63)*(berry?1:1+.14*sin(5*TAU*u));
        const high=berry?2.09:3.32;
        const colour=mix(berry?0x65222c:0x46245f,hex,Math.min(1,t*1.8));
        return [point(u*TAU,width,r*high*t),mix(colour,berry?0x6c3927:0xe6ceff,t**6*.7)];
      },true);
    }
  }
}

function florets(b,point,r,hex,rand) {
  // A dome of individual four-sepalled flowers.
  for(let i=0;i<12;i++){
    const a=2.399*i, d=Math.sqrt(i/12);
    const origin=point(a,d*r*.85,r*(.54-.39*d*d));
    const local=frame(origin,a,d*.61);
    b.region=0;
    if(b.detail) b.surface(4,3,(u,v)=>{
      const p=point(a,d*r*.85*v,r*(.54-.39*d*d)*v);
      return [frame(p,0)(TAU*u,r*.018,0),0x607539];
    },true);
    const tint=mix(hex,0xffefff,.29*rand());
    b.region=1;
    for(let j=0;j<4;j++){
      const angle=j*PI*.5+a;
      b.surface(b.detail?5:2,b.detail?5:2,(u,v)=>{
        const w=(2*u-1)*r*.19*(.014+sin(v*PI*.87));
        return [local(angle,r*.345*v,r*.099*v*v+.26*Math.abs(w),w),mix(0x513974,tint,.29+.71*Math.sqrt(v))];
      });
    }
    b.region=3;
    b.surface(b.detail?8:4,1,(u,v)=>[local(TAU*u,r*(.062-.059*v),r*.061*v),0xffdd9a],true);
  }
}

function disk(b,point,r,form) {
  b.region=3;
  const sunflower=form==='sunflower', dark=sunflower||form==='poppy';
  const size=r*(sunflower ? .411 :.268);
  const centre=sunflower?0x361120:dark?0x4c2426:0xa7530c;
  b.surface(b.detail?24:10,b.detail?7:2,(u,v)=>{
    const width=size*(.016+.93*cos(v*PI*.5));
    const colour=mix(centre,dark?0x996032:0xffcc33,sunflower ?
      .33+.26*cos(11*u*TAU+v*7)*sin(PI*v) : .52+.46*cos(8*u*TAU+v*7));
    return [point(TAU*u,width,size*(.21+(sunflower ? .27 : .62)*v)),colour];
  },true);
  const n=b.detail?52:9;
  for(let i=0;i<n;i++){
    const a=2.399*i, d=Math.sqrt((i+.5)/n);
    const h=size*(sunflower ? .68-.24*d*d+.036*sin(i*2) : .96-.45*d*d+.1*sin(i*2));
    const tint=sunflower ? mix(0x76331a,0xffbc24,d**6) : dark && d<.72?0x77391f:0xffbc23;
    const p=frame(point(a,size*d*.99,h*.59),a,d*(sunflower ? .18 : .45));
    b.surface(b.detail?5:3,b.detail?3:1,(u,v)=>{
      const cap=sunflower ? .49+.63*sin(v*PI)-.36*v : .124+sin(PI*(.64+v*.35));
      const w=size*(b.detail ? .103 :.168)*cap;
      return [p(TAU*u,w,v*h*.58),mix(centre,tint,.12+.88*v)];
    },true);
  }
}

function corolla(b,a,point,r,hex,rand) {
  b.region=1;
  const {form}=a;
  if(form==='hydrangea')return florets(b,point,r,hex,rand);
  if(form==='bellflower')return bell(b,point,r*.7,hex,true);
  const iris=form==='bearded iris';
  const rose=form==='rose'||form==='camellia';
  const ray=form==='daisy'||form==='sunflower';
  // count, radius, lift and half-width as fractions of the head radius.
  const tiers=iris ? [[3,.96,-.22,.44],[3,.51,1.19,.4]] :
    rose ? [[8,.9,.49,.43],[7,.67,.76,.387],[6,.434,.87,.31],[4,.24,.9,.241]] :
    form==='tulip' ? [[3,.64,1.05,.566],[3,.515,1.13,.489]] :
    form==='poppy' ? [[4,.96,.43,.759],[3,.81,.6,.735]] :
    [[form==='sunflower'?16:14,.972,.205,.166],[11,.813,.302,.154]];
  for(const [index,[count,length,rise,width]] of tiers.entries()){
    for(let i=0;i<count;i++){
      const angle=TAU*(i+.12*rand())/count+index*(rose ? .42 :1.11);
      const len=r*length*(.91+.17*rand());
      const up=r*rise*(.81+.36*rand());
      const dye=mix(hex,0xffebd2,.18*rand());
      const shade=mix(0x621637,hex,.33);
      const wave=rand()*TAU;
      b.surface(b.detail?8:ray||rose?2:4,b.detail?10:ray||rose?3:6,(u,v)=>{
        const s=2*u-1;
        const ripple=sin(9*u+wave+v*2)*v**4;
        if(rose){
          // Broad overlapping petals unfurl in a spiral. One shoulder tucks
          // inward while the opposite margin rolls out into the light.
          const arc=PI/count*(.64+.57*sin(PI*.79*v)-.22*v**6);
          const sweep=angle+.42*v+arc*s+.085*index+.044*sin(wave+v*3);
          const reach=len*v+r*(.045+.137*sin(PI*v)+(.059+.045*s-.094*s*s)*v**6+.013*ripple);
          const h=up*(.59*v+.41*v*v)-r*(.081*v**8+.112*s*s*v-.023*ripple);
          const blush=mix(0x9e3057,dye,.45+.41*v);
          const base=mix(shade,blush,.15+.85*Math.sqrt(v));
          const edge=mix(dye,0xffefd9,.23+.11*sin(wave));
          const tint=mix(base,edge,Math.min(1,v**3+.13*s*s));
          return [point(sweep,reach,h),tint];
        }
        const flare=.029+sin(PI*v*.944)**(ray ? .76 :.57);
        const w=s*r*width*flare;
        const twist=.13*v+sin(wave+v*3)*.08;
        const cup=r*(.074*s*s*flare+.022*sin(5*u+wave)*v+.018*ripple);
        const reach=len*v+r*(.032+.061*sin(PI*v)-.061*s*s*v**3+.012*ripple);
        const h=up*(.174*v+.826*v*v)+cup+r*(iris ? .31 :.12)*sin(v*PI);
        // Anthocyanin at the throat, paler margins and a narrow midrib.
        const band=ray?Math.exp(-((v-.343)**2)*93):0;
        let colour=mix(shade,dye,Math.min(1,.14+1.64*v));
        colour=mix(colour,0x5a1c30,.59*band*(1-.79*s*s));
        colour=mix(colour,0xfff6da,.205*v**3+.094*s*s+.074*cos(12*s+v));
        if(iris&&index===0&&Math.abs(s)<.18)colour=0xf6c135;
        return [point(angle+twist,reach,h,w),colour];
      });
    }
  }
  disk(b,point,r,form);
}

function bloom(b,x,y,z,a,scale=1) {
  const rand=random(Math.floor(a.phase*1e8));
  if(a.stone) {
    b.region=4;
    return pebbles(b,x,y,z,a,rand);
  }
  const height=a.height*scale, hex=pigment(a);
  const stem=t=>[x+sin(a.turn)*scale*a.curve*.171*sin(PI*t),y+t*height,
    z+cos(a.turn)*scale*.047*sin(PI*t)];
  b.surface(b.detail?10:5,b.detail?13:4,(u,v)=>{
    const [cx,cy,cz]=stem(v);
    const radius=scale*(.017-.008*v+.006*v**8);
    return [[cx+sin(TAU*u)*radius,cy,cz+cos(TAU*u)*radius],mix(0x345322,0x80a648,v)];
  },true);
  foliage(b,a,scale,stem,rand);
  if(['winterberry','foxglove','lavender'].includes(a.form)){
    clusters(b,a,stem,scale,hex);
  } else {
    const tilt=a.form==='bellflower'?2.31:a.form==='sunflower'?1.11:.37+.19*a.structure;
    const point=frame(stem(1),a.turn,tilt);
    const r=.226*a.width*scale;
    b.surface(7,2,(u,v)=>[point(TAU*u,r*(.06+.189*v),r*(v-.79)*.31),
      mix(0x31522e,0x7a984b,v)],true);
    corolla(b,a,point,r,hex,rand);
  }
  return y+height;
}

export function plant(scene,material,records) {
  const b=garden(),stops=beds(records);
  // Two cuttings from the visible page flank the entrance. Keep one
  // record per list entry and keep its original bed for place filters.
  const featured=stops.slice().sort((a,b)=>Number(!!b.record.pinned)-Number(!!a.record.pinned)).slice(0,2);
  const cuttings=featured.map((s,i)=>{
    const side=i?1:-1;
    const [x,z]=layout.cuttings[i];
    return {...s,cutting:true,x,y:.316,z,eye:[.65*side,1.46,z+1.58]};
  });
  for(const s of [...stops,...cuttings]){
    const {x,y,z,record}=s;
    // At the entrance visitors see a single pair up close on each side.
    b.detail=!!s.cutting;
    s.appearance=gardenAppearance(record.id);
    s.companion=companionAppearance(s.appearance.seed);
    if(s.cutting || ['sunflower','bellflower'].includes(s.appearance.form)) {
      const bearing=Math.atan2(s.eye[0]-x,s.eye[2]-z);
      s.appearance.turn=bearing;
      s.companion.turn=bearing;
    }
    b.start();
    s.center=[x,bloom(b,x,y,z,s.appearance,s.cutting ? 1.08 : record.pinned ? .97 : .78),z];
    s.crowns=[b.crown()];
    b.start();
    s.partner=[x+.27,bloom(b,x+.27,y,z+.16,s.companion,.59),z+.16];
    s.crowns.push(b.crown());
  }
  return {stops,cuttings,mesh:stops.length?b.finish('Memory plants',scene,material):null};
}

// Redraw only this pair at inspection detail, in its original bed. Keep
// its companion on the far side of the bloom regardless of the bed.
export function portrait(scene,material,stop) {
  const b=garden(true), {x,y,z,eye,appearance,companion}=stop;
  const bearing=Math.atan2(eye[0]-x,eye[2]-z);
  b.start(stop.crowns[0].slot);
  const height=bloom(b,x,y,z,{...appearance,turn:bearing},stop.cutting?1.08:1);
  const first=b.crown();
  b.start(stop.crowns[1].slot);
  const offset=appearance.stone ? .36 : .29;
  bloom(b,x+offset*cos(bearing)-.12*sin(bearing),y,z-offset*sin(bearing)-.12*cos(bearing),
    {...companion,turn:bearing},.62);
  const crowns=[first,b.crown()];
  return {mesh:b.finish('Reading pair',scene,material),crowns,height};
}

export function specimen(scene,material,stop,pair) {
  const b=garden(true),a=pair?stop.companion:stop.appearance;
  b.start(stop.crowns?.[pair?1:0]?.slot);
  const height=bloom(b,0,0,0,a);
  const mesh=b.finish('Inspected flower',scene,material);
  mesh.userData.crown=b.crown();
  return {height,mesh};
}
