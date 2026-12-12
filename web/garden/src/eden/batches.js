import { DynamicDrawUsage, Frustum, InstancedMesh, Matrix4, Sphere } from 'three';

// One frustum test per plant, never per leaf. Original transforms are immutable
// so the shadow view and the walking camera can share the same instance buffers.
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
    for (const batch of [mesh,far]) if (batch) {
      batch.instanceMatrix.setUsage(DynamicDrawUsage);
      batch.frustumCulled=false;
    }
    const meadow=mesh.name==='Grove_Meadow';
    const range = meadow ? 18 : ({ Grass:16, Fern:20, Leaf:26, Rose:26 }[surface] ?? Infinity);
    // These two meshes consist of independent blades or leaves in a
    // shuffled order. End a shortened draw on a complete leaf.
    const stride=meadow||mesh.name.startsWith('Grove_Crown') ? 12 : 0;
    const groundcover=meadow || surface==='Grass' || surface==='Fern';
    return { mesh, far, source, bounds, range, stride, groundcover };
  });

  function update(camera, quality=1, shadows=false) {
    camera.updateMatrixWorld();
    frustum.setFromProjectionMatrix(clip.multiplyMatrices(camera.projectionMatrix,camera.matrixWorldInverse));
    const detail = shadows ? 0 : 7.8*quality;
    const sparse=quality<.8;
    for (const { mesh, far, source, bounds, range, stride, groundcover } of sets) {
      mesh.count=0;
      if (far) far.count=0;
      if(stride) {
        const count=mesh.geometry.index.count;
        const leaves=Math.ceil(count*quality*quality/stride);
        mesh.geometry.setDrawRange(0,sparse ? Math.min(count,leaves*stride) : count);
      }
      const limit = shadows ? Infinity : range*Math.max(.56,quality);
      if(shadows && sparse && groundcover){
        mesh.visible=false;
        continue;
      }
      for (let i=0; i<bounds.length; i+=4) {
        sphere.center.fromArray(bounds,i);
        sphere.radius=bounds[i+3];
        if (!frustum.intersectsSphere(sphere)) continue;
        const d2=sphere.center.distanceToSquared(camera.position);
        if (d2>limit*limit) continue;
        if(sparse && i%8!==0 && ((groundcover && d2>16) || (far && d2>121)))continue;
        const batch = far && d2>detail*detail ? far : mesh;
        const start = i*4, offset = batch.count++*16;
        const target = batch.instanceMatrix.array;
        for (let j=0; j<16; j++) target[offset+j]=source[start+j];
      }
      for (const b of [mesh,far]) if (b) {
        b.visible = b.count>0;
        if (b.visible) b.instanceMatrix.needsUpdate=true;
      }
    }
  }
  return { update, dispose() { for (const {far} of sets) far?.dispose(); } };
}
