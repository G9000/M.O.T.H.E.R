import { FreeCamera } from '@babylonjs/core/Cameras/freeCamera.js';
import { Vector3 } from '@babylonjs/core/Maths/math.vector.js';
import { RenderTargetTexture } from '@babylonjs/core/Materials/Textures/renderTargetTexture.js';
import { clay } from './clay.js';
import { makeMaterial } from './sun.js';

const level=-.29;
export function pond(scene,camera) {
  // Reflect the eye across the water and sample its reversed vertical view.
  // Cache this pass while stationary. Ripples run on the main pass only.
  const mirror=new FreeCamera('Pond reflection',Vector3.Zero(),scene);
  mirror.minZ=.04;
  mirror.maxZ=camera.maxZ;
  const reflection=new RenderTargetTexture('Reflected shore',512,scene,false,true);
  reflection.activeCamera=mirror;
  reflection.renderList=scene.meshes.filter(m=>!m.hasThinInstances && m.name!=='Garden paths' && m.name!=='Shade beneath the boughs');
  reflection.refreshRate=0;
  scene.customRenderTargets.push(reflection);
  const mat=makeMaterial(scene,'Pond surface',`
    varying vec3 vPoint;
    uniform mat4 viewProjection;
    uniform sampler2D reflections;
    uniform float seconds;
    void main(){
      vec2 p=vPoint.xz;
      float r=length(p/vec2(14.,6.15));
      float t=seconds*.33;
      vec2 q=p*vec2(1.6,5.);
      float wave=noise(q+t)-.5;
      wave+=.46*(noise(q*2.04-vec2(.35,t))-.5);
      wave+=.16*sin(p.y*36.+t*5.+wave*4.);
      vec4 screen=viewProjection*vec4(vPoint,1.);
      vec2 uv=screen.xy/screen.w*vec2(.5,-.5)+.5;
      uv+=vec2(wave*.005,wave*.023);
      vec3 reflection=texture2D(reflections,clamp(uv,.001,.999)).rgb;
      vec3 V=normalize(eye-vPoint);
      float fresnel=pow(1.-max(0.,V.y),3.);
      float shadow=1.-smoothstep(1.1,1.94,abs(p.x-.55));
      vec3 base=mix(vec3(.076,.281,.285),vec3(.298,.53,.441),smoothstep(.55,1.,r));
      base+=vec3(.035,.068,.062)*wave;
      base*=1.-.52*shadow;
      vec3 col=mix(tint(base),reflection*vec3(.86,.96,.95),.32+.57*fresnel);
      float glint=smoothstep(.52,.71,wave)*smoothstep(.1,.55,fresnel);
      col+=tint(vec3(.54,.58,.48))*glint;
      gl_FragColor=vec4(col,1.);
    }`,{uniforms:['world','worldViewProjection','viewProjection','hour','eye','seconds'],samplers:['reflections']});
  mat.setTexture('reflections',reflection);
  const b=clay();
  b.quad(0xffffff,[-14.4,level,-6.6],[-14.4,level,6.6],[14.4,level,6.6],[14.4,level,-6.6]);
  b.finish('Pond',scene,mat);
  return (t,hour,dirty)=>{
    if(dirty) {
      const {x,y,z}=camera.position,aim=camera.getTarget();
      mirror.fov=camera.fov;
      mirror.position.set(x,2*level-y,z);
      mirror.setTarget(new Vector3(aim.x,2*level-aim.y,aim.z));
      reflection.resetRefreshCounter();
    }
    mat.setVector3('eye',camera.position).setFloat('hour',hour).setFloat('seconds',t);
  };
}
