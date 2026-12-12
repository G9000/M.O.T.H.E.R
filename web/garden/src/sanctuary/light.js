import * as T from 'three';
import { SHORE } from './plan.js';
import { TAU, random, vec } from './shapes.js';

const WEATHER = {
  Morning: { high: '#6ca6cd', middle: '#b2d8e3', low: '#ffedcb', sun: '#fffdee', haze: '#b5c2c7',
    ambient: '#fff6e9', light: '#fff1ce', power: 1.75, direction: [-.48,.45,-1] },
  Dusk: { high: '#57508f', middle: '#cf9dbe', low: '#ffce9f', sun: '#ffffd7', haze: '#bc9cb3',
    ambient: '#f4dcff', light: '#ffd195', power: 1.12, direction: [-.37,.22,-1] },
  Night: { high: '#100f40', middle: '#363e99', low: '#fd9f9b', sun: '#fffae7', haze: '#61559c',
    ambient: '#babffe', light: '#ffdaad', power: 1.04, direction: [-.269,.241,-1] },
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
  const ambient = new T.HemisphereLight(0xffffff, 0x8965a8, 1);
  const sun = new T.DirectionalLight(0xffffff, 1.5);
  scene.add(sun, ambient);
  const ridges = horizon(scene);
  const uniforms = {
    high: { value: new T.Color() }, middle: { value: new T.Color() },
    low: { value: new T.Color() }, star: { value: new T.Color() },
    toward: { value: vec(0, 1, 0) }, night: { value: 0 }, aurora: { value: 0 }, clock: { value: 0 },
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
      uniform float night, aurora, clock;
      float grain(vec2 p){
        vec3 p3=fract(vec3(p.xyx)*vec3(.1031,.103,.0973));
        p3+=dot(p3,p3.yzx+33.33);
        return fract((p3.x+p3.y)*p3.z);
      }
      float noise(vec2 p) {
        vec2 ij=floor(p), w=fract(p);
        w=w*w*(3.-2.*w);
        return mix(mix(grain(ij),grain(ij+vec2(1,0)),w.x),
                   mix(grain(ij+vec2(0,1)),grain(ij+1.),w.x),w.y);
      }
      float stars(vec2 uv, float cutoff) {
        float seed=grain(floor(uv));
        vec2 p=abs(fract(uv)-.5);
        float d=length(p);
        float flare=exp(-65.*min(p.x,p.y))*max(0.,.4-d);
        return step(cutoff,seed)*(.65+.35*sin(clock*1.6+seed*654.))*
          ((1.-smoothstep(.015,.108,d))+flare*1.9+exp(-9.*d)*.3);
      }
      void main(){
        vec3 ray=normalize(direction);
        float h=max(0.,ray.y);
        vec3 col=mix(low,middle,smoothstep(.025,.226,h));
        col=mix(col,high,smoothstep(.15,.45,h));
        vec2 plane=ray.xz/(h+.24);
        vec2 p=plane*vec2(3.6,6.4);
        float cloud=.53*noise(p)+.27*noise(p*2.21)+.14*noise(p*4.22)+.06*noise(p*10.);
        vec3 haze=mix(low,vec3(.265,.185,.55),night*smoothstep(.1,.35,h));
        col=mix(col,haze,smoothstep(.46,.82,cloud)*.57);
        col+=.15*low*smoothstep(.61,.64,cloud)*(1.-smoothstep(.64,.68,cloud));
        float d=length(toward-ray);
        vec2 sky=ray.xz/(h+1.);
        float shimmer=stars(sky*46.,.945)+stars(sky*110.,.924)*.5;
        col+=shimmer*night*smoothstep(.095,.25,h)*vec3(.8,.9,1.);
        float curve=h-.178-.048*sin(ray.x*10.+clock*.22+ray.z*8.)-.035*sin(ray.x*16.+clock*.35);
        col+=aurora*mix(vec3(.07,.85,.58),vec3(.5,.1,.9),smoothstep(.01,.21,curve))*
          smoothstep(-.02,.02,curve)*exp(-abs(curve)*8.)*(.4+1.1*noise(sky*vec2(126.,6.)+clock*.25));
        col+=star*(.17*exp(-d*5.)+.56*exp(-d*20.)+.8*exp(-d*36.));
        float r=mix(.042,.053,night);
        float luna=noise(ray.xy*72.)*.54+noise(ray.xy*146.)*.32+noise(ray.xy*270.)*.14;
        col=mix(col,star*(1.-.28*night*smoothstep(.45,.82,luna)),1.-smoothstep(r-.001,r+.001,d));
        col+=star*night*.09*(1.-smoothstep(0.,.0016,abs(d-r*1.34)));
        gl_FragColor=vec4(col,1.);
        #include <colorspace_fragment>
      }`,
  }));
  sky.frustumCulled = false;
  // Fill only pixels left visible behind the opaque landscape.
  sky.renderOrder = 2;
  sky.onBeforeRender = () => {
    uniforms.aurora.value = scene.userData.aurora || 0;
    uniforms.clock.value = scene.userData.time || 0;
  };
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
    scene.fog = new T.Fog(p.haze, 25, 90);
    ridges.forEach((ridge, i) => ridge.set(p.haze).multiplyScalar(.31).lerp(uniforms.low.value, i * .14));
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
        float band=lake.y*20.+.85*sin(lake.x*3.+time)+.32*sin(lake.x*6.+lake.y*7.+time);
        float wave=sin(band-time*1.3)+.56*cos(1.74*band+time*.7);
        uv.y=1.-uv.y+wave*.006;
        uv.x+=.0012*sin(lake.x*4.+time+band*.5);
        vec3 col=texture2D(reflection,uv).rgb;
        col=mix(col,vec3(.007,.16,.244),.31);
        float edge=smoothstep(10.6,12.,length(lake));
        col+=vec3(.0,.23,.29)*edge+vec3(.043,.145,.21)*smoothstep(1.29,1.56,wave);
        col+=vec3(.45,.65,.75)*smoothstep(1.49,1.56,wave)*max(0.,sin(lake.x*7.+band*.12));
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
