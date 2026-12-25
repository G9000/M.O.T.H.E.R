import { DynamicDrawUsage, Frustum, InstancedMesh, Matrix4, Sphere } from 'three';

// Keep a dense draw list. When an instance leaves, only the last visible matrix moves.
function drawList(mesh, source, slots) {
  const buffer = mesh.instanceMatrix.setUsage(DynamicDrawUsage);
  const ids = new Uint32Array(mesh.count);
  let count=0, first=Infinity, end=0;
  mesh.frustumCulled=false;

  function put(slot,id) {
    slots[id]=slot;
    ids[slot]=id;
    for(let j=0;j<16;j++) buffer.array[slot*16+j]=source[id*16+j];
    first=Math.min(first,slot);
    end=Math.max(end,slot+1);
  }
  return {
    add(id) { put(count++,id); },
    remove(id) {
      const slot=slots[id];
      count--;
      if(slot<count) put(slot,ids[count]);
    },
    flush() {
      mesh.count=count;
      mesh.visible=count>0;
      if(first<count) {
        buffer.addUpdateRange(first*16,(Math.min(count,end)-first)*16);
        buffer.needsUpdate=true;
      }
      first=Infinity;
      end=0;
    },
  };
}

export function batches(root) {
  const lod = new Map(), originals = [];
  root.traverse(mesh => {
    if (mesh.isMesh && mesh.name.endsWith('_LOD')) lod.set(mesh.name.slice(0,-4),mesh);
    else if (mesh.isInstancedMesh) originals.push(mesh);
  });
  for (const mesh of lod.values()) mesh.removeFromParent();

  const transform = new Matrix4(), clip = new Matrix4();
  const frustum = new Frustum(), sphere = new Sphere();
  const sets = originals.map(mesh => {
    const { surface } = mesh.userData;
    const source = mesh.instanceMatrix.array.slice();
    const bounds = new Float32Array(mesh.count*4);
    mesh.geometry.computeBoundingSphere();
    for (let i=0; i<mesh.count; i++) {
      mesh.getMatrixAt(i,transform);
      sphere.copy(mesh.geometry.boundingSphere).applyMatrix4(transform);
      sphere.center.toArray(bounds,i*4);
      bounds[i*4+3]=sphere.radius+.08;
    }
    const proxy = lod.get(mesh.name);
    let far;
    if (proxy) {
      far = new InstancedMesh(proxy.geometry,mesh.material,mesh.count);
      far.name = proxy.name;
      far.userData.surface = surface;
      mesh.parent.add(far);
    }
    const slots=new Uint32Array(mesh.count), current=Array(mesh.count).fill(null);
    const nearList=drawList(mesh,source,slots), farList=far && drawList(far,source,slots);
    const meadow=mesh.name==='Grove_Meadow';
    const range = meadow ? 18 : ({ Grass:16, Fern:20, Leaf:26, Rose:26 }[surface] ?? Infinity);
    const stride=surface==='Canopy' ? 6 : meadow||mesh.name.startsWith('Grove_Crown') ? 12 : 0;
    const groundcover=meadow || surface==='Grass' || surface==='Fern';
    return { mesh, far, nearList, farList, current, bounds, range, stride, groundcover };
  });

  function update(camera, quality=1, shadows=false) {
    camera.updateMatrixWorld();
    frustum.setFromProjectionMatrix(clip.multiplyMatrices(camera.projectionMatrix,camera.matrixWorldInverse));
    const detail2 = shadows ? 0 : (7.8*quality)**2;
    const sparse=quality<.8;
    for (const { mesh, far, nearList, farList, current, bounds, range, stride, groundcover } of sets) {
      if(stride) {
        const count=mesh.geometry.index.count;
        const leaves=Math.ceil(count*quality*quality/stride);
        mesh.geometry.setDrawRange(0,sparse ? Math.min(count,leaves*stride) : count);
      }
      const limit2 = shadows ? Infinity : (range*Math.max(.56,quality))**2;
      if(shadows && sparse && groundcover){
        mesh.visible=false;
        if(far)far.visible=false;
        continue;
      }
      for (let i=0; i<bounds.length; i+=4) {
        sphere.center.fromArray(bounds,i);
        sphere.radius=bounds[i+3];
        const id=i/4;
        /** @type {ReturnType<typeof drawList> | null} */
        let next=null;
        if(frustum.intersectsSphere(sphere)){
          const d2=sphere.center.distanceToSquared(camera.position);
          const skip=sparse && i%8!==0 && ((groundcover && d2>16) || (far && d2>121));
          if(d2<=limit2 && !skip) next=farList && d2>detail2 ? farList : nearList;
        }
        if(current[id]===next)continue;
        current[id]?.remove(id);
        next?.add(id);
        current[id]=next;
      }
      nearList.flush();
      farList?.flush();
    }
  }
  return { update, dispose() { for (const {far} of sets) far?.dispose(); } };
}
