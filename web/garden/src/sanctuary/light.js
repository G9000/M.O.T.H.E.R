import * as T from 'three';
import { SHORE } from './plan.js';
import { TAU, random, vec } from './shapes.js';

const WEATHER = {
  Morning: { high: '#6ca6cd', middle: '#b2d8e3', low: '#ffedcb', sun: '#fffdee', haze: '#b5c2c7',
    ambient: '#fff6e9', light: '#fff1ce', power: 1.75, direction: [-.48,.45,-1] },
  Dusk: { high: '#57508f', middle: '#cf9dbe', low: '#ffce9f', sun: '#ffffd7', haze: '#bc9cb3',
    ambient: '#f4dcff', light: '#ffd195', power: 1.12, direction: [-.37,.22,-1] },
  Night: { high: '#141638', middle: '#45416f', low: '#8f7097', sun: '#ffecda', haze: '#554f79',
    ambient: '#bfbbff', light: '#b7c8ff', power: .55, direction: [.45,.34,-1] },
};
export const LIGHTS = Object.keys(WEATHER);

function horizon(scene) {
  const rng = random(713);
  const ridges = [];
  for (let layer = 0; layer < 3; layer++) {
    const vertices = [], indices = [], segments = 512;
    const radius = 77 + layer * 21;
    for (let i = 0; i <= segments; i++) {
      const a = (i % segments) / segments * TAU;
      const h = 6 + layer * 5.4 + Math.sin(a * 11 + layer * 2) * 3.6 +
        Math.cos(a * 21 + layer) * 1.9 + Math.sin(a * 49) * .9 + rng() * 1.1;
      const x = Math.sin(a) * radius, z = Math.cos(a) * radius;
      vertices.push(x, -12, z, x, h, z);
      const v = i * 2;
      if (i) indices.push(v - 2, v - 1, v, v, v - 1, v + 1);
    }
    const shape = new T.BufferGeometry();
    shape.setAttribute('position', new T.Float32BufferAttribute(vertices, 3));
    shape.setIndex(indices);
    const ridge = new T.Mesh(shape, new T.MeshBasicMaterial({ side: T.DoubleSide, fog: false }));
    scene.add(ridge);
    ridges.push(ridge.material.color);
  }
  return ridges;
}

export function atmosphere(scene) {
  const ambient = new T.HemisphereLight(0xffffff, 0xbd9498, 1);
  const sun = new T.DirectionalLight(0xffffff, 1.5);
  scene.add(sun, ambient);
  const ridges = horizon(scene);
  const uniforms = {
    high: { value: new T.Color() }, middle: { value: new T.Color() },
    low: { value: new T.Color() }, star: { value: new T.Color() },
    toward: { value: vec(0, 1, 0) }, night: { value: 0 },
  };
  const sky = new T.Mesh(new T.SphereGeometry(195, 36, 18), new T.ShaderMaterial({
    uniforms, side: T.BackSide, depthWrite: false,
    vertexShader: `
      varying vec3 direction;
      void main(){
        direction=position;
        gl_Position=projectionMatrix*vec4(mat3(viewMatrix)*position,1.);
      }`,
    fragmentShader: `
      varying vec3 direction;
      uniform vec3 high, middle, low, star, toward;
      uniform float night;
      float grain(vec2 p){
        return fract(sin(dot(p,vec2(12.9898,78.233)))*43758.5453);
      }
      void main(){
        vec3 ray=normalize(direction);
        float h=max(0.,ray.y);
        vec3 col=mix(low,middle,smoothstep(.06,.31,h));
        col=mix(col,high,smoothstep(.25,.72,h));
        float d=length(toward-ray);
        float streak=sin(h*145.+ray.x*4.+sin(ray.z*12.))*.54+sin(h*60.+ray.x*7.)*.3;
        col=mix(col,star,.18*(1.-night)*smoothstep(.20,.85,streak)*(1.-smoothstep(.17,.68,h)));
        vec2 uv=ray.xz/max(.001,h+.28)*125.;
        float speck=step(.991,grain(floor(uv)))*(1.-smoothstep(.0,.18,length(fract(uv)-.5)));
        col+=speck*night*.8;
        col+=star*(exp(-d*6.)*.49+exp(-d*25.)*.28);
        col=mix(col,star,1.-smoothstep(.045,.047,d));
        gl_FragColor=vec4(col,1.);
        #include <colorspace_fragment>
      }`,
  }));
  sky.frustumCulled = false;
  sky.renderOrder = -2;
  scene.add(sky);
  return function setLight(time) {
    const p = WEATHER[time];
    for (const key of ['high', 'middle', 'low']) uniforms[key].value.set(p[key]);
    uniforms.star.value.set(p.sun);
    uniforms.night.value = time === 'Night' ? 1 : 0;
    uniforms.toward.value.set(...p.direction).normalize();
    sun.position.set(-.55, .95, .58);
    sun.color.set(p.light);
    sun.intensity = p.power * 1.25;
    ambient.color.set(p.ambient);
    ambient.intensity = p.power * 1.5;
    scene.fog = new T.Fog(p.haze, 21, 73);
    ridges.forEach((ridge, i) => ridge.set(p.haze).multiplyScalar(.4).lerp(uniforms.low.value, i * .21));
  };
}

// A mirrored camera, rendered only when the view changes. All non-water
// scenery is above y=0. The solid ground is left out of the reflection.
export function lake(scene, ground) {
  const mirror = new T.PerspectiveCamera();
  const target = new T.WebGLRenderTarget(512, 320, { depthBuffer: true });
  const uniforms = { reflection: { value: target.texture }, time: { value: 0 } };
  const water = new T.Mesh(new T.CircleGeometry(SHORE + .1, 128), new T.ShaderMaterial({
    uniforms,
    vertexShader: `
      varying vec4 clip;
      varying vec2 lake;
      void main(){
        lake=position.xy;
        clip=projectionMatrix*modelViewMatrix*vec4(position,1.);
        gl_Position=clip;
      }`,
    fragmentShader: `
      uniform sampler2D reflection;
      uniform float time;
      varying vec4 clip;
      varying vec2 lake;
      void main(){
        vec2 uv=.5+.5*clip.xy/clip.w;
        float band=lake.y*12.+.4*sin(lake.x*3.+time);
        float wave=sin(band-time*1.3)+.56*cos(1.74*band+time*.7);
        uv.y=1.-uv.y+wave*.003;
        uv.x+=.0012*sin(lake.x*4.+time+band*.5);
        vec3 col=texture2D(reflection,uv).rgb;
        col=mix(col,vec3(.085,.147,.206),.25);
        col+=vec3(.21,.16,.10)*smoothstep(1.26,1.52,wave);
        gl_FragColor=vec4(col,1.);
        #include <colorspace_fragment>
      }`,
  }));
  water.rotation.x = -Math.PI / 2;
  scene.add(water);
  return {
    tick(t) { uniforms.time.value = t; },
    reflect(renderer, camera) {
      const width = Math.min(680, Math.ceil(renderer.domElement.width * .55));
      const height = Math.min(540, Math.ceil(renderer.domElement.height * .55));
      target.setSize(Math.max(1, width), Math.max(1, height));
      mirror.copy(camera);
      mirror.position.y *= -1;
      const d = camera.getWorldDirection(vec(0, 0, 0));
      d.y *= -1;
      mirror.lookAt(d.add(mirror.position));
      water.visible = ground.visible = false;
      try {
        renderer.setRenderTarget(target);
        renderer.render(scene, mirror);
      } finally {
        renderer.setRenderTarget(null);
        water.visible = ground.visible = true;
      }
    },
    dispose() { target.dispose(); },
  };
}
