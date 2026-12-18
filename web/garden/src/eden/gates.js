import { Matrix4 } from 'three';

// The shipped Blender scene has a closed railing and a raised backdrop behind it.
export function openGates(root) {
  const transform=new Matrix4();
  root.traverse(mesh=>{
    if(!mesh.isMesh)return;
    if(mesh.name==='Earth_Subsoil')mesh.scale.set(.28,1,.28);
    if(mesh.name==='Wood_Canes'||mesh.name==='Earth_Beds'){
      const {geometry}=mesh;
      const points=geometry.attributes.position, soil=mesh.name==='Earth_Beds';
      const indices=geometry.index.array;
      let count=0;
      for(let i=0;i<indices.length;i+=3){
        const a=indices[i],x=points.getX(a),z=points.getZ(a),r=Math.hypot(x,z);
        if(soil ? r>15.48 : r>11 && Math.min(Math.abs(x),Math.abs(z))<1.04)continue;
        indices[count++]=a;
        indices[count++]=indices[i+1];
        indices[count++]=indices[i+2];
      }
      geometry.setDrawRange(0,count);
      if(soil)for(let i=0;i<points.count;i++){
        if(Math.hypot(points.getX(i),points.getZ(i))>15.3)points.setY(i,-.04);
      }
    }
    if(!mesh.isInstancedMesh)return;
    let count=0;
    for(let i=0;i<mesh.count;i++){
      mesh.getMatrixAt(i,transform);
      const [x,y,z]=transform.elements.slice(12,15);
      const gap=mesh.name.startsWith('Grove_Crown') ? 2.92 : mesh.name.startsWith('Wood_Oak') ? 1.9 : 1.03;
      if(y<3.8 && x*x+z*z>10.7**2 && Math.min(Math.abs(x),Math.abs(z))<gap)continue;
      if(count!==i)mesh.setMatrixAt(count,transform);
      count++;
    }
    mesh.count=count;
  });
}
