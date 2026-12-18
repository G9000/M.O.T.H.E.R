import { DataTexture, LinearFilter, RepeatWrapping } from 'three';
import { randomFor } from './trails.js';

// Four circular height profiles: a broken mountain skyline, foothills and two tree lines.
export function skyline() {
  const width=4096,rand=randomFor(5,17);
  const data=new Uint8Array(width*4);
  function profile(channel,base,layers) {
    const heights=new Float32Array(width).fill(base);
    for(const [count,amplitude] of layers){
      const samples=Array.from({length:count},()=>rand()-.5);
      for(let i=0;i<width;i++){
        const p=i*count/width,j=Math.floor(p);
        const value=samples[j]+(samples[(j+1)%count]-samples[j])*(p-j);
        heights[i]+=amplitude*value;
      }
    }
    for(let i=0;i<width;i++)data[i*4+channel]=Math.min(255,Math.max(0,heights[i]*510));
  }
  profile(0,.233,[[12,.22],[37,.115],[94,.068],[195,.034],[511,.019],[1360,.008]]);
  profile(1,.154,[[14,.125],[58,.061],[151,.027],[825,.011]]);
  profile(2,.103,[[21,.068],[98,.033],[560,.028],[1890,.016]]);
  profile(3,.072,[[44,.056],[112,.029],[410,.043],[1013,.018],[2597,.013]]);
  const texture=new DataTexture(data,width,1);
  texture.wrapS=RepeatWrapping;
  texture.minFilter=texture.magFilter=LinearFilter;
  texture.needsUpdate=true;
  return texture;
}

export const horizon=`
  uniform sampler2D skyline, clouds, woodland;
  vec3 horizon(vec3 r) {
    bool day=hour<.5, night=hour>1.5;
    vec3 low=day?vec3(.76,.91,1.):night?vec3(.072,.128,.277):vec3(1.07,.48,.23);
    vec3 high=day?vec3(.122,.37,.68):night?vec3(.006,.013,.05):vec3(.27,.16,.36);
    vec3 sky=mix(low,high,smoothstep(-.06,.54,r.y));
    float u=atan(r.z,-r.x)*.159155+.5;
    vec4 ridge=textureLod(skyline,vec2(u,.5),0.)*.5-.045;
    if(r.y>ridge.x-.01){
      vec2 p=r.xz/(r.y+.51);
      float mist=textureLod(clouds,p*.13,1.).r+.37*textureLod(clouds,p*.31,1.).r;
      sky=mix(sky,low,smoothstep(.23,.55,mist)*.61);
      float glow=max(0.,dot(sun,r));
      if(night){
        vec2 st=vec2(u*771.,r.y*130.);
        float star=step(.991,hash(floor(st)))*(1.-smoothstep(0.,.14,length(fract(st)-.5)));
        sky+=star*vec3(.93,.88,.81);
      }
      sky+=radiance*(.21*pow(glow,14.)+3.*smoothstep(.9988,.9997,glow));
    }
    vec3 mountains=day?vec3(.245,.392,.47):night?vec3(.032,.067,.139):vec3(.425,.215,.242);
    float snow=smoothstep(.224,.271,ridge.x)*smoothstep(ridge.x-.055,ridge.x-.008,r.y);
    mountains=mix(mountains,low,.35+.37*snow);
    sky=mix(sky,mountains,1.-smoothstep(ridge.x-.002,ridge.x+.002,r.y));
    sky=mix(sky,mix(mountains,low,.1),1.-smoothstep(ridge.y-.002,ridge.y+.003,r.y));
    vec3 valley=day?vec3(.10,.153,.096):night?vec3(.01,.027,.045):vec3(.195,.102,.081);
    vec3 leaves=textureLod(woodland,vec2(3.*u,.52+2.1*r.y),.5).rgb;
    float detail=clamp(leaves.g*2.7,0.,1.);
    sky=mix(sky,mix(valley,mountains,.48+detail*.19),1.-smoothstep(ridge.z-.008,ridge.z+.006,r.y));
    valley=mix(valley*(.57+detail*.71),mountains,.29*smoothstep(-.076,.04,r.y));
    return mix(sky,valley,1.-smoothstep(ridge.w-.014,ridge.w+.005,r.y));
  }
`;
