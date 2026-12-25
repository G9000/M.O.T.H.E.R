import { BufferGeometry, Float32BufferAttribute } from 'three';
import { randomFor } from './trails.js';

const palettes=[
  [[.96,.12,.25],[1.,.46,.49],[.85,.032,.083]],
  [[1.,.84,.54],[1.,.57,.35],[.93,.77,.84]],
  [[.26,.21,.98],[.56,.3,.91],[.61,.74,1.]],
  [[1.,.64,.03],[.94,.25,.02],[.99,.85,.30]],
];

const {sin,cos,PI}=Math;

// Each clump shares one mesh. The stems, leaves and cups respond to the same wind as the roses.
// The fine version rounds the petals and blades of the same clump for a close look.
export function wildflowers(kind,fine=false) {
  const rand=randomFor(23,kind);
  const positions=[],colors=[],indices=[];
  function vertex(x,y,z,color) {
    const id=positions.length/3;
    positions.push(x,y,z);
    colors.push(...color);
    return id;
  }
  function blade(x,z,w,h,lean,angle) {
    const dx=cos(angle),dz=sin(angle);
    const c=[.024,.067,.008],d=[.073,.147,.021],tip=[.174,.236,.052];
    if(fine){
      const rows=5,first=positions.length/3;
      for(let j=0;j<=rows;j++){
        const t=j/rows,half=.62*w*(1-t**2.4)*(.72+.6*Math.sqrt(t));
        const reach=lean*t*t,y=-.09+(h+.09)*(1.22*t-.22*t*t);
        const color=c.map((v,k)=>t<.63 ? v+(d[k]-v)*t/.63 : d[k]+(tip[k]-d[k])*(t-.63)/.37);
        vertex(x+dx*reach+half*dz,y,z+dz*reach-half*dx,color);
        if(j<rows)vertex(x+dx*reach-half*dz,y,z+dz*reach+half*dx,color);
        const k=first+2*j;
        if(j<rows-1)indices.push(k,k+1,k+2,k+2,k+1,k+3);
        else if(j<rows)indices.push(k,k+1,k+2);
      }
      return;
    }
    const a=vertex(x+w*dz,-.09,z-w*dx,c);
    vertex(x-w*dz,-.09,z+w*dx,c);
    vertex(x+.26*dx*lean+w*dz,.63*h,z+.26*dz*lean-w*dx,d);
    vertex(x+.26*dx*lean-w*dz,.63*h,z+.26*dz*lean+w*dx,d);
    vertex(x+dx*lean,h,z+dz*lean,tip);
    indices.push(a,a+1,a+2,a+2,a+1,a+3,a+2,a+3,a+4);
  }
  for(let i=0;i<45;i++){
    const angle=rand()*2*PI,r=.65*Math.sqrt(rand());
    blade(r*cos(angle),r*sin(angle),.008+rand()*.019,.08+.31*rand(),rand()*.26,rand()*2*PI);
  }
  function flower(x,y,z,angle,size,petals,color) {
    const r=size*.24,bias=.44*sin(angle);
    const a=vertex(x,y+r,z,[1.,.61,.036]);
    const base=color.map(v=>v*.58),edge=color.map(v=>v*1.07+.025);
    if(fine){
      const eye=[.78,.36,.02];
      for(let k=0;k<7;k++){
        const u=angle+k*.8976;
        vertex(x+.72*r*cos(u),y+.55*r,z+.72*r*sin(u),eye);
        indices.push(a,a+1+(k+1)%7,a+1+k);
      }
      const rows=6;
      for(let k=0;k<petals;k++){
        const v=angle+(2*k+1)*PI/petals,cv=cos(v),sv=sin(v);
        const rise=bias*cv+.15*sin(7*v),spread=size*Math.tan(PI/petals);
        const first=positions.length/3;
        for(let j=0;j<=rows;j++){
          const s=j/rows,out=size*(.16+.95*s);
          const round=s<.62 ? 1 : Math.sqrt(Math.max(0,1-((s-.62)/.38)**2));
          const half=spread*(.2+.74*sin(PI*Math.min(.5,.12+.62*s)))*round*(petals>4 ? .94 : .82);
          const lift=y+size*(.58*sin(1.9*s)+rise*s);
          const shade=s<.5 ? base.map((c,i)=>c+(color[i]-c)*s*2) : color.map((c,i)=>c+(edge[i]-c)*(s-.5)*2);
          const fold=.09*size*sin(PI*s);
          vertex(x+out*cv,lift-fold,z+out*sv,shade.map(c=>c*.86));
          if(j===rows)continue;
          vertex(x+out*cv+half*sv,lift+fold,z+out*sv-half*cv,shade);
          vertex(x+out*cv-half*sv,lift+fold,z+out*sv+half*cv,shade);
          const q=first+3*j;
          if(j<rows-1)indices.push(q,q+3,q+1,q+1,q+3,q+4,q,q+2,q+3,q+3,q+2,q+5);
          else indices.push(q,q+3,q+1,q,q+2,q+3);
        }
      }
      return;
    }
    for(let k=0;k<petals;k++){
      const u=angle+k*2*PI/petals,v=u+PI/petals;
      const w=PI/petals;
      const rise=bias*cos(v)+.15*sin(7*v);
      const b=vertex(x+r*cos(u),y,z+r*sin(u),base);
      vertex(x+r*cos(u+2*w),y,z+r*sin(u+2*w),base);
      for(const side of [-1,1]){
        const q=v+side*w;
        vertex(x+.68*size*cos(q),y+size*(.39+.6*rise),z+.68*size*sin(q),color);
      }
      for(const side of [-1,1]){
        const q=v+side*w*.67;
        vertex(x+size*cos(q),y+size*(.53+rise),z+size*sin(q),edge);
      }
      vertex(x+size*1.09*cos(v),y+size*(.48+rise),z+size*1.09*sin(v),edge);
      indices.push(a,b,b+1,b,b+1,b+2,b+2,b+1,b+3,b+2,b+3,b+4,b+4,b+3,b+5,b+4,b+5,b+6);
    }
  }
  for(let i=0;i<12;i++){
    const angle=rand()*2*PI,r=.51*Math.sqrt(rand());
    const x=r*cos(angle),z=r*sin(angle);
    const h=.27+rand()*.28+(kind===2?.1:0);
    const a=rand()*PI*2;
    const u=x+.12*cos(a),v=z+.12*sin(a);
    const stem=[.105,.23,.024];
    const b=vertex(x-.008,-.07,z,stem);
    vertex(x+.008,-.07,z,stem);
    vertex(x,-.07,z+.014,stem);
    vertex(u-.006,h,v,stem);
    vertex(u+.006,h,v,stem);
    vertex(u,h,v+.01,stem);
    indices.push(b,b+1,b+3,b+1,b+4,b+3,b,b+2,b+3,b+2,b+5,b+3);
    blade(x,z,.031,h*.54,.26,a-1.2);
    const color=palettes[kind][Math.floor(3*rand())];
    if(kind===2){
      for(let k=0;k<4;k++){
        const t=1-k*.074/h;
        flower(x+t*(u-x),h*t,z+t*(v-z),a+k,(.035+k*.007),4,color);
      }
    } else flower(u,h,v,a,.054+rand()*.044,kind===3?7:5,color);
  }
  const geometry=new BufferGeometry();
  geometry.setAttribute('position',new Float32BufferAttribute(positions,3));
  geometry.setAttribute('color',new Float32BufferAttribute(colors,3));
  geometry.setIndex(indices);
  geometry.computeVertexNormals();
  return geometry;
}

export function lilyPads() {
  const positions=[],colors=[],indices=[],rand=randomFor(54,83);
  for(let i=0;i<7;i++){
    const x=rand()-.5,z=rand()-.5,r=.089+.135*rand(),angle=rand()*PI*2;
    const y=.009+i*.002,base=positions.length/3;
    positions.push(x,y,z);
    colors.push(.05,.14,.045);
    for(let j=0;j<=12;j++){
      const u=angle+j*.484;
      positions.push(x+r*cos(u),y+.008*rand(),z+r*sin(u));
      colors.push(.118,.24,.075);
      if(j)indices.push(base,base+j+1,base+j);
    }
  }
  const geometry=new BufferGeometry();
  geometry.setAttribute('position',new Float32BufferAttribute(positions,3));
  geometry.setAttribute('color',new Float32BufferAttribute(colors,3));
  geometry.setIndex(indices);
  geometry.computeVertexNormals();
  return geometry;
}

// Short turf between the flower clumps. The ground shader carries the same greens to the horizon.
export function turf(fine=false) {
  const positions=[],colors=[],indices=[],rand=randomFor(87,12);
  for(let i=0;i<(fine ? 300 : 90);i++){
    const angle=rand()*2*PI,r=.86*Math.sqrt(rand());
    const x=r*cos(angle),z=r*sin(angle),turn=rand()*2*PI;
    const dx=cos(turn),dz=sin(turn);
    const h=.045+.085*rand()*rand()+.02*rand(),lean=.02+.07*rand(),w=(.0032+.0035*rand())*(fine ? 1 : 1.9);
    const warm=rand(),root=[.016,.043,.007],tip=[.075+.085*warm,.165+.05*warm,.028];
    const middle=root.map((v,k)=>v+(tip[k]-v)*.55);
    const k=positions.length/3;
    positions.push(
      x+w*dz,-.03,z-w*dx, x-w*dz,-.03,z+w*dx,
      x+.34*lean*dx+.8*w*dz,.6*h,z+.34*lean*dz-.8*w*dx, x+.34*lean*dx-.8*w*dz,.6*h,z+.34*lean*dz+.8*w*dx,
      x+lean*dx,h,z+lean*dz);
    colors.push(...root,...root,...middle,...middle,...tip);
    indices.push(k,k+1,k+2,k+2,k+1,k+3,k+2,k+3,k+4);
  }
  const geometry=new BufferGeometry();
  geometry.setAttribute('position',new Float32BufferAttribute(positions,3));
  geometry.setAttribute('color',new Float32BufferAttribute(colors,3));
  geometry.setIndex(indices);
  geometry.computeVertexNormals();
  // Lean the shading towards the sky, like the soft top of a lawn.
  const normal=geometry.attributes.normal;
  for(let i=0;i<normal.count;i++){
    const nx=normal.getX(i)*.35,nz=normal.getZ(i)*.35,l=Math.hypot(nx,1,nz);
    normal.setXYZ(i,nx/l,1/l,nz/l);
  }
  return geometry;
}
