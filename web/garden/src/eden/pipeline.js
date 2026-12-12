import {
  BackSide, DepthTexture, HalfFloatType, Matrix4, Mesh, OrthographicCamera, PerspectiveCamera,
  PlaneGeometry, Scene, ShaderMaterial, SphereGeometry, UnsignedByteType, UnsignedIntType,
  Vector2, Vector3, WebGLRenderer, WebGLRenderTarget,
} from 'three';
import { batches } from './batches.js';
import { lighting } from './lighting.js';

const quad = `
  varying vec2 coord;
  void main() {
    coord=uv;
    gl_Position=vec4(position.xy,0.,1.);
  }
`;

const buffers = `
  varying vec2 coord;
  uniform sampler2D colorBuffer, zBuffer;
  uniform float hour;
  uniform vec2 pixel;
  uniform vec2 clipRange;
  float depthAt(vec2 uv) {
    float z=texture2D(zBuffer,uv).x;
    return clipRange.x*clipRange.y/mix(clipRange.y,clipRange.x,z);
  }
  float hash(vec2 p) {
    return fract(52.982*.999*fract(dot(p,vec2(.06711056,.00583715))));
  }
`;

// Quarter-resolution single scattering. Step through the actual light-space
// depth map instead of painting fixed sunbeams on the camera.
const scatter = buffers+`
  uniform mat4 screenToSun;
  uniform vec3 lightEye;
  uniform highp sampler2D sunDepth;
  void main() {
    float depth=texture2D(zBuffer,coord).x;
    float limit=min(1.,29./depthAt(coord));
    vec4 q=screenToSun*vec4(vec3(coord,depth)*2.-1.,1.);
    vec3 delta=(q.xyz/q.w*.5+.5-lightEye)*limit;
    float phase=hash(gl_FragCoord.xy);
    float beams=0.;
    for (int i=0; i<28; i++) {
      vec3 p=lightEye+delta*((float(i)+phase)/28.);
      if(max(abs(p.x-.5),abs(p.y-.5))<.5)
        beams+=step(p.z,textureLod(sunDepth,p.xy,0.).r);
    }
    vec3 b=vec3(0.);
    for(int i=0; i<4; i++){
      vec2 shift=vec2(float(i%2),float(i/2))-.5;
      vec3 sampleColor=texture2D(colorBuffer,coord+pixel*shift*2.).rgb;
      b+=max(vec3(0.),sampleColor-.76);
    }
    gl_FragColor=vec4(b*.25,beams/28.);
  }
`;

const finish = buffers+`
  uniform sampler2D haze;
  uniform float focus;
  uniform float fidelity;
  uniform vec3 radiance;
  vec3 shoulder(vec3 x) {
    // Filmic shoulder with separate bright roll-off for pale limestone.
    x=max(vec3(0.),x-.008);
    return clamp(x*(2.1*x+.18)/(x*(2.04*x+.71)+.18),0.,1.);
  }
  void main() {
    float d=depthAt(coord);
    vec3 c=texture2D(colorBuffer,coord).rgb;
    float rnd=hash(gl_FragCoord.xy);
    float blur=focus>0. ? smoothstep(.17,.92,abs(d-focus)/max(.5,focus)) : 0.;
    float ao=0.;
    vec4 fog=texture2D(haze,coord)*3.;
    float footprint=clamp(.09/max(d,.1),.0025,.046);
    float scale=1./max(pixel.y,.00001);
    vec2 slope=vec2(dFdx(d),dFdy(d));
    if(fidelity>.4 || blur>0.){
      vec3 defocus=vec3(0.);
      float weight=0.;
      for(int j=0; j<12; j++) {
        float a=float(j)*2.399963+rnd*.82;
        float r=sqrt((float(j)+.5)/12.);
        vec2 unit=vec2(cos(a),sin(a))*r;
        vec2 sampleOffset=unit*footprint*scale;
        float z=depthAt(coord+sampleOffset*pixel);
        float h=d-z+clamp(dot(slope,sampleOffset),-.14,.14);
        ao+=smoothstep(.008,.052,h)*(1.-smoothstep(.07,.51,abs(z-d)));
        fog+=texture2D(haze,coord+unit*pixel*min(29.,scale*.023));
        if(blur>0.) {
          vec2 uv=coord+unit*pixel*min(12.,scale*.013)*blur;
          float w=.04+smoothstep(.06,.39,abs(depthAt(uv)-focus));
          defocus+=texture2D(colorBuffer,uv).rgb*w;
          weight+=w;
        }
      }
      fog/=15.;
      if(blur>0.) c=mix(c,defocus/weight,blur);
    } else fog/=3.;
    c*=1.-.69*ao/12.;
    vec3 air=hour<.5?vec3(.17,.24,.25):hour<1.5?vec3(.37,.18,.145):vec3(.058,.094,.194);
    float density=1.-exp(-.012*min(d,31.)*smoothstep(1.,12.,d));
    vec3 shafts=vec3(1.,1.01,.92)*radiance*(.133*fog.a+.27*fog.a*fog.a);
    c=mix(c,air+shafts,density);
    c+=.068*fog.rgb;
    float edge=dot(coord-.5,coord-.5);
    c*=1.05-.85*edge;
    c=shoulder(c*(hour<.5?.98:1.12));
    c=mix(vec3(dot(c,vec3(.23,.69,.08))),c,.94);
    gl_FragColor=vec4(c,1.);
    #include <colorspace_fragment>
    gl_FragColor.rgb+=(rnd-.5)/255.;
  }
`;

function sky(texture, uniforms) {
  const mesh = new Mesh(new SphereGeometry(64,36,24), new ShaderMaterial({
    uniforms: { hour:uniforms.hour, forest:{value:texture} },
    side:BackSide, depthWrite:false,
    vertexShader:`
      varying vec2 uv0;
      void main(){
        uv0=uv;
        vec4 p=projectionMatrix*modelViewMatrix*vec4(position,1.);
        gl_Position=p.xyww;
      }
    `,
    fragmentShader:`
      varying vec2 uv0;
      uniform sampler2D forest;
      uniform float hour;
      void main(){
        vec3 tint=hour<.5 ? vec3(.31,.41,.35) : hour<1.5 ? vec3(.68,.39,.23) : vec3(.06,.12,.26);
        gl_FragColor=vec4(texture2D(forest,uv0).rgb*tint,1.);
      }
    `,
  }));
  mesh.renderOrder=10;
  return mesh;
}

export function pipeline(canvas,garden) {
  const renderer=new WebGLRenderer({canvas,alpha:false,powerPreference:'high-performance'});
  renderer.debug.onShaderError=()=>{ throw Error('Cannot compile Garden shaders'); };
  const compact=renderer.capabilities.maxTextureSize<=8192 || matchMedia('(pointer: coarse)').matches;
  const camera=new PerspectiveCamera(57,1,.035,82);
  const scene=new Scene();
  const view=batches(garden.root);
  const light=lighting(renderer,garden,compact);
  const dome=sky(garden.textures.Sky,light.uniforms);
  scene.add(dome,garden.root);
  const hdr=renderer.extensions.has('EXT_color_buffer_float');
  const type=hdr ? HalfFloatType : UnsignedByteType;
  const color=new WebGLRenderTarget(1,1,{
    type,depthTexture:new DepthTexture(1,1,UnsignedIntType),
    samples:compact ? 0 : 2,
  });
  const haze=new WebGLRenderTarget(1,1,{type,depthBuffer:false});
  const postCamera=new OrthographicCamera(-1,1,1,-1,0,1);
  const rectangle=new PlaneGeometry(2,2);
  const uniforms={
    ...light.uniforms, colorBuffer:{value:color.texture}, zBuffer:{value:color.depthTexture},
    haze:{value:haze.texture}, lightEye:{value:new Vector3()},
    clipRange:{value:new Vector2(camera.near,camera.far)}, screenToSun:{value:new Matrix4()},
    pixel:{value:new Vector2()}, fidelity:{value:1},
  };
  function pass(fragmentShader) {
    const sheet=new Mesh(rectangle,new ShaderMaterial({
      uniforms,vertexShader:quad,fragmentShader,depthTest:false,depthWrite:false,
    }));
    sheet.frustumCulled=false;
    return sheet;
  }
  const scattering=pass(scatter), grade=pass(finish);
  let needsShadow=true, caster=null;
  return {
    scene,camera,compact,uniforms:light.uniforms,
    resize(width,height,quality) {
      renderer.setSize(width,height,false);
      color.setSize(width,height);
      haze.setSize(Math.ceil(width/4),Math.ceil(height/4));
      uniforms.pixel.value.set(1/width,1/height);
      uniforms.fidelity.value=quality;
    },
    restore() { needsShadow=true; },
    draw(t,hour,focus,moved,plants) {
      light.update(t,hour);
      // On small GPUs keep the static depth map across every page change.
      if(compact)plants=null;
      if (needsShadow || plants!==caster) {
        light.bakeShadow(view,plants);
        caster=plants;
        needsShadow=false;
        moved=true;
      }
      if (moved) view.update(camera,uniforms.fidelity.value);
      dome.position.copy(camera.position);
      const sunClip=uniforms.sunClip.value;
      uniforms.focus.value=focus;
      uniforms.lightEye.value.copy(camera.position).applyMatrix4(sunClip).multiplyScalar(.5).addScalar(.5);
      uniforms.screenToSun.value.multiplyMatrices(sunClip,camera.matrixWorld).multiply(camera.projectionMatrixInverse);
      renderer.setRenderTarget(color);
      renderer.render(scene,camera);
      renderer.setRenderTarget(haze);
      renderer.render(scattering,postCamera);
      renderer.setRenderTarget(null);
      renderer.render(grade,postCamera);
    },
    dispose(){
      for (const item of [dome.geometry,dome.material,rectangle,scattering.material,grade.material,
                           color,haze,view,light,renderer])item.dispose();
    },
  };
}
