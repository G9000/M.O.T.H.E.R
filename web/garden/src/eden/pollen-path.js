import {
  BufferGeometry, Points, QuadraticBezierCurve3, ShaderMaterial, Vector3,
} from 'three';

export function pollenPath(scene, crowns, direct) {
  const [a, b] = crowns.map(c => new Vector3().fromArray(c.center));
  const arch = a.clone().lerp(b, .5);
  arch.y = Math.max(a.y, b.y) + .58;
  const curve = new QuadraticBezierCurve3(a, arch, b);
  const count = direct ? 36 : 14;
  const geometry = new BufferGeometry().setFromPoints(curve.getPoints(count));
  const uniforms = {
    time: {value:0}, count: {value:count},
    tint: {value:direct ? new Vector3(1.7,.75,.08) : new Vector3(.12,.76,1.8)},
  };
  const material = new ShaderMaterial({
    // Write the specks at flower depth so the background defocus leaves the path sharp.
    transparent:true, uniforms,
    vertexShader:`
      uniform float count, time;
      varying float brightness;
      void main() {
        float t=float(gl_VertexID)/count;
        float pulse=pow(.5+.5*cos(6.283185*(t-.5-time*.34)),9.);
        vec3 p=position;
        p.y+=sin(time*2.4+71.*t)*.006;
        brightness=.78+.22*pulse;
        gl_PointSize=6.+pulse*5.;
        gl_Position=projectionMatrix*modelViewMatrix*vec4(p,1.);
      }`,
    fragmentShader:`
      uniform vec3 tint;
      varying float brightness;
      void main() {
        vec2 xy=gl_PointCoord*2.-1.;
        float r=dot(xy,xy);
        if (r>1.) discard;
        vec3 color=mix(tint+vec3(exp(-r*15.)),tint*.035,smoothstep(.15,.57,r));
        gl_FragColor=vec4(color,brightness*(1.-smoothstep(.2,1.,r)));
      }`,
  });
  const points = new Points(geometry,material);
  scene.add(points);
  return {
    update(t) { uniforms.time.value = t; },
    dispose() {
      points.removeFromParent();
      geometry.dispose();
      material.dispose();
    },
  };
}
