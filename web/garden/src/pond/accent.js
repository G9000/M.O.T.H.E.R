import { Mesh } from '@babylonjs/core/Meshes/mesh.js';
import { VertexData } from '@babylonjs/core/Meshes/mesh.vertexData.js';
import { ShaderMaterial } from '@babylonjs/core/Materials/shaderMaterial.js';

// A single translucent wash on the earth. Keep the depth test so leaves,
// stems and stones naturally interrupt the line as the viewer moves around.
export function accent(scene) {
  const mesh = new Mesh('Light at the roots', scene);
  mesh.isPickable = false;
  mesh.setEnabled(false);
  const data = new VertexData();
  data.positions = [-1.45,0,-1.45, -1.45,0,1.45, 1.45,0,1.45, 1.45,0,-1.45];
  data.indices = [0,1,2, 0,2,3];
  data.applyToMesh(mesh);

  // Filter in screen pixels, including across the foreshortened axis.
  // WebGL 1 gets a soft fixed width without requiring an extension.
  const pixel = scene.getEngine().version >= 2
    ? 'clamp(length(vec2(dFdx(radius), dFdy(radius))), .002, .19)'
    : '.026';
  const material = new ShaderMaterial('Gilded edge', scene, {
    vertexSource: `
      precision highp float;
      attribute vec3 position;
      uniform mat4 worldViewProjection;
      varying vec2 point;
      void main() {
        point = position.xz;
        gl_Position = worldViewProjection * vec4(position, 1.);
      }`,
    fragmentSource: `
      precision highp float;
      varying vec2 point;
      uniform float selected;
      void main() {
        float radius = length(point);
        float gap = abs(radius - 1.);
        float pixel = ${pixel};
        float stroke = max(.009, pixel * mix(.49, .72, selected));
        float edge = 1. - smoothstep(stroke - .48*pixel, stroke + .52*pixel, gap);
        float wash = .24*exp(-gap*15.) + .066*(1. - smoothstep(.63, 1.28, radius));
        float gleam = smoothstep(-1., 1., dot(point, vec2(-.6,.8)));
        vec3 amber = vec3(.99, .63, .18);
        vec3 gold = mix(vec3(1.,.76,.31), vec3(1.,.94,.68), gleam);
        float alpha = mix(.67,.95,selected) * mix(wash, 1., edge);
        gl_FragColor = vec4(mix(amber, gold, edge), alpha);
      }`,
  }, {attributes:['position'], uniforms:['worldViewProjection','selected'], needAlphaBlending:true});
  material.backFaceCulling = false;
  material.disableDepthWrite = true;
  mesh.material = material;

  function show(stop, strength = 'hover') {
    if (!stop) {
      mesh.setEnabled(false);
      return;
    }
    const [x,,z] = stop.center;
    const dx = stop.partner[0] - x, dz = stop.partner[2] - z;
    const span = Math.hypot(dx,dz);
    // Shift towards the primary when it is a broad stone. Both ends of the
    // ellipse clear the footprints without extending into the next bed.
    const primary = stop.appearance?.stone ? .276*(stop.appearance.width ?? 1) + .06 : .2;
    const companion = .167;
    const along = span ? (span + companion - primary)/(2*span) : 0;
    mesh.position.set(x + along*dx, stop.y + .009, z + along*dz);
    mesh.rotation.y = -Math.atan2(dz,dx);
    mesh.scaling.set((span + primary + companion)/2, 1, Math.max(.217, primary*.94));
    material.setFloat('selected', strength === 'selected' ? 1 : 0);
    mesh.setEnabled(true);
  }

  function dispose() {
    mesh.dispose();
    material.dispose();
  }
  return {show,dispose};
}
