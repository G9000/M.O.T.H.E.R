import { ShaderMaterial } from '@babylonjs/core/Materials/shaderMaterial.js';
import { Texture } from '@babylonjs/core/Materials/Textures/texture.js';
import panorama from './models/garden.webp?inline';
import { clay } from './clay.js';

export const LIGHTS=['Daylight','Sunset','Moonrise'];
export const atmosphere=`
uniform float hour;
uniform vec3 eye;
vec3 tint(vec3 col){
  vec3 late=col*vec3(1.06,.77,.69)+vec3(.03,.005,.03);
  vec3 evening=col*vec3(.46,.52,.73)+vec3(.04,.045,.125);
  return mix(mix(col,late,step(.5,hour)),evening,step(1.5,hour));
}
vec3 mist(){
  return hour<.5?vec3(.81,.908,.93):hour<1.5?vec3(1.,.687,.54):vec3(.334,.37,.68);
}
float hash(vec2 p){
  vec3 u=fract(vec3(p.xyx)*vec3(.1031,.1030,.0973));
  u+=dot(u,u.yzx+33.33);
  return fract((u.x+u.y)*u.z);
}
float noise(vec2 p){
  vec2 i=floor(p),f=fract(p);
  f=f*f*(3.-2.*f);
  return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+1.),f.x),f.y);
}
float patches(vec3 p) {
  vec2 uv=p.xz+vec2(.43,.39)*p.y;
  float sun=.48*noise(uv*.72)+.29*noise(uv*1.74)+.15*noise(uv*4.1)+.08*noise(uv*9.5);
  return mix(.14,1.08,smoothstep(.37,.56,sun+.17*(1.-smoothstep(2.,9.,length(p.xz)))));
}`;

const vertex=`
attribute vec3 position,normal;
attribute vec4 color;
uniform mat4 world,worldViewProjection;
varying vec3 vColor,vPoint,vNormal;
void main(){
  gl_Position=worldViewProjection*vec4(position,1.);
  vColor=color.rgb;
  vPoint=(world*vec4(position,1.)).xyz;
  vNormal=mat3(world)*normal;
}`;
const input={attributes:['position','normal','color'],uniforms:['world','worldViewProjection','hour','eye','seconds']};
export function makeMaterial(scene,name,fragment,options={}) {
  const material=new ShaderMaterial(name,scene,{vertexSource:vertex,fragmentSource:atmosphere+fragment},{...input,...options});
  material.backFaceCulling=false;
  return material;
}

export function sunlight(scene) {
  const solid=makeMaterial(scene,'Sunlit pigment',`
    varying vec3 vColor,vPoint,vNormal;
    void main(){
      vec3 N=normalize(vNormal);
      vec3 V=normalize(eye-vPoint);
      if(dot(V,N)<0.) N=-N;
      float diffuse=dot(N,normalize(vec3(-.43,.87,-.39)));
      vec3 shade=mix(vec3(.59,.62,.79),vec3(1.12,1.055,.947),smoothstep(-.28,.67,diffuse));
      vec3 col=vColor*shade;
      col*=.71+.29*patches(vPoint);
      col+=vec3(.11,.075,.021)*smoothstep(.58,1.,diffuse);
      col+=vec3(.034,.042,.041)*pow(1.-max(0.,dot(V,N)),3.);
      col*=.95+.075*noise(vPoint.xz*4.+vPoint.yy*5.);
      if(abs(vPoint.x)<1.26 && abs(vPoint.z)<6.51 && vPoint.y>0.) {
        // Dark grain runs along the width of each cedar plank.
        float grain=noise(vPoint.xz*vec2(2.1,94.)+3.*noise(vPoint.xz*vec2(.26,4.)));
        col*=.86+.19*grain;
        float edge=smoothstep(.74,1.22,abs(vPoint.x));
        float deck=.92*(1.-pow(abs(vPoint.z)/6.5,2.));
        if(vPoint.y<deck+.022)col*=1.-.28*edge;
      }
      float fog=smoothstep(14.,72.,length(vPoint-eye));
      gl_FragColor=vec4(mix(tint(col),mist(),fog*.92),1.);
    }`);
  const skyMat=makeMaterial(scene,'Garden sky',`
    varying vec3 vPoint;
    uniform sampler2D sky;
    void main(){
      vec3 d=normalize(vPoint-eye);
      vec2 uv=vec2(.39+atan(d.x,-d.z)/6.283185, .344-.215*asin(d.y));
      vec3 col=texture2D(sky,uv).rgb;
      float glow=pow(max(0.,dot(d,normalize(vec3(-.39,.33,-1.)))),9.);
      col+=vec3(.21,.147,.065)*glow;
      col=mix(mist(),col,smoothstep(.015,.35,d.y));
      if(hour>1.5) col*=.61;
      gl_FragColor=vec4(tint(col),1.);
    }`,{samplers:['sky']});
  skyMat.setTexture('sky',new Texture(panorama,scene,false,false));
  const b=clay();
  b.box(0xffffff,0,0,0,370,370,370);
  const sky=b.finish('Distant garden',scene,skyMat);
  sky.alwaysSelectAsActiveMesh=true;
  return {
    solid,
    update(camera,t,hour) {
      sky.position.copyFrom(camera.position);
      for(const mat of [solid,skyMat]) {
        mat.setVector3('eye',camera.position);
        mat.setFloat('seconds',t);
        mat.setFloat('hour',hour);
      }
    },
  };
}
