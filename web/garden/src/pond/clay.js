import { Mesh } from '@babylonjs/core/Meshes/mesh.js';
import { VertexData } from '@babylonjs/core/Meshes/mesh.vertexData.js';

export const TAU = Math.PI * 2;
export function random(seed) {
  return () => ((seed = Math.imul(seed, 1664525) + 1013904223 >>> 0) / 4294967296);
}

const { sin, cos } = Math;
const cross = (a,b) => [a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
const diff = (a,b) => a.map((v,i) => v-b[i]);
const unit = a => {
  const len = Math.hypot(...a) || 1;
  return a.map(x => x / len);
};

function transform(x,y,z,rotation) {
  const [u,v,w] = Array.isArray(rotation) ? rotation : [0,rotation,0];
  const a = cos(u), b = sin(u), c = cos(v), d = sin(v), e = cos(w), f = sin(w);
  return (i,j,k) => {
    const h = j*a-k*b, l = j*b+k*a, m = i*c+l*d;
    return [x+m*e-h*f,y+m*f+h*e,z-i*d+l*c];
  };
}

// Indexed, vertex-coloured batches. Each independently moving part is a
// single Babylon mesh irrespective of the number of painted components.
export function clay() {
  const positions=[], normals=[], colors=[], indices=[];
  function vertex(color, p, n) {
    const hex = typeof color === 'number' ? color : parseInt(color.slice(1),16);
    positions.push(...p);
    normals.push(...n);
    colors.push((hex >> 16 & 255)/255,(hex >> 8 & 255)/255,(hex & 255)/255,1);
  }
  function face(color,...points) {
    const i=positions.length/3;
    const n=unit(cross(diff(points[1],points[0]),diff(points[2],points[0])));
    for (const p of points) vertex(color,p,n);
    indices.push(i,i+1,i+2);
    if (points.length===4) indices.push(i,i+2,i+3);
  }
  function box(color,x,y,z,width,height,depth,rotation=0) {
    const m=transform(x,y,z,rotation);
    const a=width/2,h=height/2,c=depth/2;
    const p=[m(-a,-h,c),m(a,-h,c),m(a,h,c),m(-a,h,c),m(-a,-h,-c),m(a,-h,-c),m(a,h,-c),m(-a,h,-c)];
    for (const side of [[0,1,2,3],[5,4,7,6],[1,5,6,2],[4,0,3,7],[3,2,6,7],[0,4,5,1]])
      face(color,...side.map(i=>p[i]));
  }
  function oval(color,x,y,z,rx,ry,rz,rotation=0,segments=10,rings=6) {
    const m=transform(x,y,z,rotation), normal=transform(0,0,0,rotation);
    const start=positions.length/3;
    for (let j=0;j<=rings;j++) {
      const theta=Math.PI*(j/rings-.5);
      for (let i=0;i<segments;i++) {
        const a=TAU*i/segments;
        const u=sin(a)*cos(theta),v=sin(theta),w=cos(a)*cos(theta);
        vertex(color,m(rx*u,ry*v,rz*w),unit(normal(u/(rx||1),v/(ry||1),w/(rz||1))));
        if (j) {
          const p=start+(j-1)*segments+i,q=start+(j-1)*segments+(i+1)%segments;
          if (j>1) indices.push(p,q,p+segments);
          if (j<rings) indices.push(q,q+segments,p+segments);
        }
      }
    }
  }
  function rod(color,a,b,r0,r1=r0,segments=7) {
    const n=unit(diff(b,a)), u=unit(cross(n,Math.abs(n[0])<.9?[1,0,0]:[0,0,1])), v=cross(n,u);
    function rim(point,r,i) {
      const t=TAU*i/segments;
      return point.map((c,j)=>c+r*(u[j]*cos(t)+v[j]*sin(t)));
    }
    let left=rim(a,r0,0),right=rim(b,r1,0);
    for (let i=1;i<=segments;i++) {
      const l=rim(a,r0,i),r=rim(b,r1,i);
      if (r0) face(color,a,l,left);
      if (r1) face(color,b,right,r);
      if (!r0) face(color,a,r,right);
      else if (!r1) face(color,left,l,b);
      else face(color,left,l,r,right);
      left=l; right=r;
    }
  }
  function tower(color,x,y,z,r0,r1,height,segments=12,rotation=0) {
    const m=transform(x,y,z,rotation);
    rod(color,m(0,-height/2,0),m(0,height/2,0),r0,r1,segments);
  }
  function finish(name,scene,material) {
    const mesh=new Mesh(name,scene);
    const data=new VertexData();
    Object.assign(data,{positions,normals,colors,indices});
    data.applyToMesh(mesh);
    mesh.material=material;
    mesh.isPickable=false;
    return mesh;
  }
  return {tri:face,quad:face,box,oval,tower,rod,finish};
}
