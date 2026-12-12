import * as T from 'three';

export const TAU = Math.PI * 2;
export const vec = (x, y, z) => new T.Vector3(x, y, z);
export function random(seed) {
  return () => ((seed = Math.imul(seed, 1664525) + 1013904223 >>> 0) / 4294967296);
}

export function disposeTree(root) {
  const materials = new Set(), geometries = new Set();
  root.traverse(object => {
    if (object.isInstancedMesh) object.dispose();
    if (object.material) materials.add(object.material);
    if (object.geometry) geometries.add(object.geometry);
  });
  for (const geometry of geometries) geometry.dispose();
  for (const material of materials) material.dispose();
  root.removeFromParent();
}

const up = vec(0, 1, 0);
const shapes = {
  box: () => new T.BoxGeometry(),
  post: () => new T.CylinderGeometry(1, 1, 1, 7),
  limb: () => new T.CylinderGeometry(.7, 1, 1, 9),
  spire: () => new T.ConeGeometry(1, 1, 8),
  leaf: () => new T.OctahedronGeometry(1),
  clump: () => new T.IcosahedronGeometry(1),
  round: () => new T.SphereGeometry(1, 9, 6),
  disc: () => new T.CylinderGeometry(1, 1, 1, 32),
};

// One draw per primitive and lighting response, independent of how many
// leaves, panes or flower stems the artist places.
export function atelier() {
  const collections = new Map(), transform = new T.Object3D();
  function put(type, color, x, y, z, width, height, depth, rotation, lit = true) {
    const key = type + (lit ? '' : 'Light');
    if (!collections.has(key)) collections.set(key, { type, lit, items: [] });
    transform.position.set(x, y, z);
    transform.scale.set(width, height, depth);
    if (rotation?.isQuaternion) transform.quaternion.copy(rotation);
    else if (Array.isArray(rotation)) transform.rotation.set(...rotation);
    else transform.rotation.set(0, rotation || 0, 0);
    transform.updateMatrix();
    collections.get(key).items.push([transform.matrix.clone(), new T.Color(color)]);
  }
  function rod(a, b, radius, color, type = 'post', lit = true) {
    const axis = vec(...b).sub(vec(...a)), length = axis.length();
    if (length < 1e-6) return;
    const midpoint = vec(...a).addScaledVector(axis, .5);
    const q = new T.Quaternion().setFromUnitVectors(up, axis.normalize());
    put(type, color, ...midpoint, radius, length, radius, q, lit);
  }
  function finish(name) {
    const group = new T.Group();
    group.name = name;
    for (const { type, lit, items } of collections.values()) {
      const material = lit ? new T.MeshLambertMaterial() : new T.MeshBasicMaterial();
      const mesh = new T.InstancedMesh(shapes[type](), material, items.length);
      mesh.name = type;
      items.forEach(([matrix, color], i) => {
        mesh.setMatrixAt(i, matrix);
        mesh.setColorAt(i, color);
      });
      mesh.computeBoundingSphere();
      group.add(mesh);
    }
    collections.clear();
    return group;
  }
  return { put, rod, finish };
}

// Camera-facing halos with a constant size in world space. These use
// custom falloff instead of a billboard texture or individual lights.
export function halos(sources, color, opacity) {
  const geometry = new T.BufferGeometry();
  geometry.setAttribute('position', new T.Float32BufferAttribute(sources.flatMap(s => s.slice(0, 3)), 3));
  geometry.setAttribute('radius', new T.Float32BufferAttribute(sources.map(s => s[3]), 1));
  const material = new T.ShaderMaterial({
    uniforms: { tint: { value: new T.Color(color) }, strength: { value: opacity }, viewport: { value: 700 } },
    transparent: true, depthWrite: false, blending: T.AdditiveBlending,
    vertexShader: `
      attribute float radius;
      uniform float viewport;
      void main(){
        gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.);
        gl_PointSize=clamp(radius*viewport/max(0.01,gl_Position.w),1.,190.);
      }`,
    fragmentShader: `
      uniform vec3 tint;
      uniform float strength;
      void main(){
        float d=length(gl_PointCoord-.5)*2.;
        float glow=max(0.,1.-d);
        gl_FragColor=vec4(tint,glow*glow*glow*strength);
        #include <colorspace_fragment>
      }`,
  });
  const points = new T.Points(geometry, material);
  points.onBeforeRender = (renderer) => {
    material.uniforms.viewport.value = renderer.getRenderTarget()?.height ?? renderer.domElement.height;
  };
  return points;
}
