import * as T from 'three';
import { random, TAU, halos } from './shapes.js';

function motes(count, burst) {
  const seeds = [], rnd = random(913);
  const geometry = new T.BufferGeometry();
  for (let i = 0; i < count; i++) {
    const a = rnd() * TAU;
    const r = burst ? .5 + rnd() * 1.8 : 7 + rnd() * 31;
    seeds.push(Math.sin(a) * r, rnd(), Math.cos(a) * r);
  }
  geometry.setAttribute('position', new T.Float32BufferAttribute(seeds, 3));
  const material = new T.ShaderMaterial({
    uniforms: { time: { value: 0 }, burst: { value: burst }, height: { value: 0 } },
    transparent: true, depthWrite: false, blending: T.AdditiveBlending,
    vertexShader: `
      uniform float time,height;
      uniform bool burst;
      varying float intensity;
      void main(){
        vec3 p=position;
        float phase=position.y*72.;
        if(burst){
          p.y=p.y*4.-.6;
          p*=1.-pow(1.-time,3.);
          p.y-=time*time*1.9;
          intensity=1.-time;
        }else{
          p.x+=sin(phase+time*.6)*.38;
          p.z+=cos(phase+time*.5)*.56;
          p.y=.48+pow(p.y,3.)*4.2+sin(phase+time*.8)*.27;
          intensity=.28+.72*pow(.5+.5*cos(phase+time*1.8),2.);
        }
        gl_Position=projectionMatrix*modelViewMatrix*vec4(p,1.);
        gl_PointSize=clamp((.13+.13*intensity)*height/max(gl_Position.w,.3),3.,66.);
      }`,
    fragmentShader: `
      varying float intensity;
      void main(){
        float r=length(gl_PointCoord-.5);
        float core=1.-smoothstep(.035,.135,r);
        gl_FragColor=vec4(mix(vec3(1.,.34,.02),vec3(1.,.97,.58),core),
          (core+.5*pow(max(0.,1.-r*2.),3.))*intensity);
        #include <colorspace_fragment>
      }`,
  });
  const swarm = new T.Points(geometry, material);
  swarm.frustumCulled = false;
  swarm.onBeforeRender = renderer => {
    material.uniforms.height.value = renderer.getRenderTarget()?.height ?? renderer.domElement.height;
  };
  return swarm;
}

export function enchantment(scene, quest) {
  const group = new T.Group(), swarm = motes(870, false), burst = motes(90, true);
  const gold = new T.MeshBasicMaterial({ color: '#ffe193' });
  const sleeping = new T.MeshBasicMaterial({ color: '#82fff7' });
  const awake = new T.MeshBasicMaterial({ color: '#fff3ac' });
  const gem = new T.OctahedronGeometry(.155), hoop = new T.TorusGeometry(.32, .012, 5, 4);
  const lights = quest.posts.map(({ x, z }) => {
    const lamp = new T.Group(), flame = new T.Mesh(gem,sleeping), frame = new T.Mesh(hoop,gold);
    flame.scale.y = 1.53;
    frame.scale.y = 1.52;
    const aura = halos([[0,0,0,2.4]], '#27ffe5', .92);
    lamp.add(flame,frame,aura);
    lamp.position.set(x,1.37,z);
    group.add(lamp);
    return { lamp, flame, aura };
  });
  group.add(swarm, burst);
  scene.add(group);
  let start = -2;
  return {
    group,
    ignite(post, time) {
      burst.position.set(post.x, 1.23, post.z);
      start = time;
    },
    tick(time, camera, still) {
      const done = quest.lit.size === lights.length;
      scene.userData.time = time;
      scene.userData.aurora = done ? (still ? 1 : Math.min(1, time - start)) : 0;
      swarm.material.uniforms.time.value = time;
      burst.visible = !still && time - start < 1;
      if (burst.visible) burst.material.uniforms.time.value = time - start;
      for (const [i, { lamp, flame, aura }] of lights.entries()) {
        const isLit = quest.lit.has(quest.posts[i].key);
        lamp.position.y = (isLit ? 2.45 : 1.36) + Math.sin(time * 1.5 + i) * .085;
        lamp.quaternion.copy(camera.quaternion);
        flame.rotation.y = time * 2;
        flame.material = isLit ? awake : sleeping;
        aura.material.uniforms.tint.value.set(isLit ? '#ff9f20' : '#20ffe9');
      }
    },
    dispose() { sleeping.dispose(); awake.dispose(); },
  };
}
