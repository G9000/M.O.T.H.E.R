import {
  BackSide, DepthTexture, HalfFloatType, InstancedMesh, Matrix4, Mesh, OrthographicCamera, PerspectiveCamera,
  PlaneGeometry, Points, Scene, ShaderMaterial, SphereGeometry, UnsignedByteType, UnsignedIntType,
  Vector2, Vector3, WebGLRenderer, WebGLRenderTarget,
} from 'three';
import { batches } from './batches.js';
import { dressCanopy } from './canopy.js';
import { openGates } from './gates.js';
import { landscape } from './landscape.js';
import { horizon, skyline } from './horizon.js';
import { poolMirror } from './terrain.js';
import { lighting } from './lighting.js';
import { gpuTimer } from './quality.js';

const quad = `
  varying vec2 coord;
  void main() {
    coord=uv;
    gl_Position=vec4(position.xy,0.,1.);
  }
`;

const buffers = `
  varying vec2 coord;
  uniform highp sampler2D colorBuffer, zBuffer;
  uniform float hour;
  uniform int taps;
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

const scatter = buffers+`
  uniform mat4 screenToWorld, sunClip;
  uniform vec3 eye, lightEye, sun;
  uniform highp sampler2D sunDepth;
  void main() {
    float depth=texture2D(zBuffer,coord).x;
    vec4 q=screenToWorld*vec4(vec3(coord,depth)*2.-1.,1.);
    vec3 ray=q.xyz/q.w-eye;
    vec3 direction=normalize(ray);
    ray=direction*min(length(ray),32.);
    vec3 delta=.5*mat3(sunClip)*ray;
    float phase=hash(gl_FragCoord.xy);
    float beams=0.;
    int steps=2*taps+4;
    for (int i=0; i<steps; i++) {
      float t=(float(i)+phase)/float(steps);
      vec3 p=lightEye+delta*t;
      float mist=1.-.74*smoothstep(.6,6.5,eye.y+ray.y*t);
      if(max(abs(p.x-.5),abs(p.y-.5))<.5)
        beams+=mist*step(p.z,textureLod(sunDepth,p.xy,0.).r);
    }
    float forward=max(0.,dot(direction,sun));
    beams*=mix(.81,1.,forward*forward)/float(steps);
    vec3 b=vec3(0.);
    for(int i=0; i<4; i++){
      vec2 shift=vec2(float(i%2),float(i/2))-.5;
      vec3 c=texture2D(colorBuffer,coord+pixel*shift*2.).rgb;
      float peak=max(c.r,max(c.g,c.b));
      b+=c*smoothstep(.52,1.64,peak);
    }
    gl_FragColor=vec4(b*.25,beams);
  }
`;

// Diffuse the scattered light at quarter resolution, before it meets the sharp depth edges.
const soften = `
  varying vec2 coord;
  uniform sampler2D scatterBuffer;
  void main() {
    vec2 texel=1./vec2(textureSize(scatterBuffer,0));
    const float weight[5]=float[5](.092,.241,.334,.241,.092);
    vec4 sum=vec4(0.);
    for(int y=0;y<5;y++) for(int x=0;x<5;x++){
      vec2 offset=vec2(x-2,y-2)*1.85*texel;
      sum+=texture2D(scatterBuffer,coord+offset)*weight[x]*weight[y];
    }
    gl_FragColor=sum;
  }
`;

// Premultiply by defocus so a bright petal in the focal plane cannot bleed into the woods.
const lens = buffers+`
  uniform float focus;
  void main() {
    vec4 sum=vec4(0.);
    for(int i=0;i<4;i++){
      vec2 uv=coord+(vec2(i%2,i/2)-.5)*pixel;
      float w=smoothstep(.14,.5,abs(depthAt(uv)-focus)/max(.5,focus));
      sum+=vec4(texture2D(colorBuffer,uv).rgb,1.)*w;
    }
    gl_FragColor=sum*.25;
  }
`;

const finish = buffers+`
  uniform sampler2D haze, lensBuffer;
  uniform float focus, aperture;
  uniform vec3 radiance, eye, sun;
  uniform mat4 screenToWorld;
  ${horizon}
  vec3 shoulder(vec3 x) {
    x=max(vec3(0.),x-(hour>1.5?.002:.008));
    return clamp(x*(2.1*x+.18)/(x*(2.04*x+.71)+.18),0.,1.);
  }
  void main() {
    float d=depthAt(coord);
    vec3 c=texture2D(colorBuffer,coord).rgb;
    float rnd=hash(gl_FragCoord.xy);
    float blur=focus>0. ? aperture*smoothstep(.16,.85,abs(d-focus)/max(.5,focus)) : 0.;
    float ao=0.;
    vec4 fog=texture2D(haze,coord);
    float radius=clamp(.084/max(d,.1),.0025,.046)/pixel.y;
    float disc=min(max(17.,1.42*float(taps)),.016/pixel.y)*blur;
    vec2 slope=vec2(dFdx(d),dFdy(d));
    vec4 defocus=vec4(0.);
    vec2 spoke=vec2(cos(rnd*1.6),sin(rnd*1.6));
    for(int j=0;j<taps;j++) {
      vec2 unit=spoke*sqrt((float(j)+.5)/float(taps));
      spoke=mat2(-.737369,.67549,-.67549,-.737369)*spoke;
      if(blur<1.){
        vec2 sampleOffset=unit*radius;
        float z=depthAt(coord+sampleOffset*pixel);
        float h=d-z+clamp(dot(slope,sampleOffset),-.09,.09);
        ao+=smoothstep(.005,.046,h)*(1.-smoothstep(.07,.43,abs(z-d)));
      }
      if(blur>0.)defocus+=textureLod(lensBuffer,coord+unit*pixel*disc,0.);
    }
    c*=1.-.76*ao/float(taps);
    if(defocus.a>.001)c=mix(c,defocus.rgb/defocus.a,blur);
    vec3 air=hour<.5?vec3(.106,.181,.208):hour<1.5?vec3(.28,.124,.135):vec3(.041,.078,.181);
    float distanceToMist=mix(d,min(d,14.),blur);
    float density=1.-exp(-.014*min(distanceToMist,36.)*smoothstep(1.,14.,distanceToMist));
    float outside=smoothstep(11.,21.,length(eye.xz));
    vec3 shafts=vec3(1.,1.,.95)*radiance*fog.a*(.087+.92*fog.a);
    c=mix(c,air+shafts*(1.-outside*.63),density*(1.-outside*.52));
    if(outside>0. && d>10.){
      vec4 q=screenToWorld*vec4(vec3(coord,texture2D(zBuffer,coord).x)*2.-1.,1.);
      vec3 ray=q.xyz/q.w-eye;
      float mist=smoothstep(22.,39.,length(ray));
      if(mist>0.)c=mix(c,horizon(normalize(ray)),outside*mist);
    }
    c+=.064*fog.rgb;
    float edge=dot(coord-.5,coord-.5);
    c*=1.05-.85*edge;
    c=shoulder(c*(hour<.5?.98:1.12));
    c=mix(vec3(dot(c,vec3(.23,.69,.08))),c,.96);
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
  const local=new PerspectiveCamera();
  const scene=new Scene();
  openGates(garden.root);
  // Touch screens keep the modelled leaves. Cut-out sprigs need multisampling to look clean.
  const canopy=compact ? null : dressCanopy(garden);
  const timer=gpuTimer(compact ? null : renderer.getContext());
  const view=batches(garden.root);
  const light=lighting(renderer,garden,compact);
  const hdr=renderer.extensions.has('EXT_color_buffer_float');
  const type=hdr ? HalfFloatType : UnsignedByteType;
  const mirror=poolMirror(type);
  const land=landscape(garden,{...light.uniforms,...mirror.uniforms},!compact);
  const dome=sky(garden.textures.Sky,light.uniforms);
  scene.add(dome,garden.root,land.ground,land.woods);
  const color=new WebGLRenderTarget(1,1,{
    type,depthTexture:new DepthTexture(1,1,UnsignedIntType),
    samples:compact ? 0 : 2,
  });
  const surface=()=>new WebGLRenderTarget(1,1,{type,depthBuffer:false});
  const rays=surface(), haze=surface(), background=surface();
  const postCamera=new OrthographicCamera(-1,1,1,-1,0,1);
  const rectangle=new PlaneGeometry(2,2);
  const uniforms={
    ...light.uniforms, colorBuffer:{value:color.texture}, zBuffer:{value:color.depthTexture},
    scatterBuffer:{value:rays.texture}, haze:{value:haze.texture}, lensBuffer:{value:background.texture},
    eye:{value:local.position}, lightEye:{value:new Vector3()},
    skyline:{value:skyline()},clouds:{value:garden.textures.Earth},woodland:{value:garden.textures.Sky},
    clipRange:{value:new Vector2(camera.near,camera.far)}, screenToWorld:{value:new Matrix4()},
    pixel:{value:new Vector2()}, focus:{value:0}, aperture:{value:1},
  };
  function pass(fragmentShader) {
    const sheet=new Mesh(rectangle,new ShaderMaterial({
      uniforms,vertexShader:quad,fragmentShader,depthTest:false,depthWrite:false,
    }));
    sheet.frustumCulled=false;
    return sheet;
  }
  const scattering=pass(scatter), diffusion=pass(soften), defocus=pass(lens), grade=pass(finish);
  const passes=[rectangle,scattering.material,diffusion.material,defocus.material,grade.material,
                color,rays,haze,background,light,mirror,uniforms.skyline.value,...(canopy ? [canopy] : [])];
  let needsShadow=true, caster=null, fidelity=1;
  const filters=[];
  return {
    scene,camera,compact,uniforms:light.uniforms,
    get pending(){ return land.needsFrame; },
    cost:timer.read,
    // Compile every shader side by side while the page stays awake. The first frame then only draws.
    async prepare() {
      land.move(camera.position.x,camera.position.z);
      local.copy(camera,false);
      local.position.sub(land.origin);
      land.update(local,1);
      const jobs=[];
      // Three.js picks a program by its render target, so match the real passes.
      const submit=(target,view,object)=>{
        renderer.setRenderTarget(target);
        jobs.push(renderer.compileAsync(object,view,scene));
      };
      try {
        submit(color,local,scene);
        light.compile(submit,land);
        submit(rays,postCamera,scattering);
        submit(haze,postCamera,diffusion);
        submit(background,postCamera,defocus);
        submit(null,postCamera,grade);
      } finally {
        renderer.setRenderTarget(null);
      }
      await Promise.all(jobs);
    },
    resize(width,height,quality) {
      const samples=compact ? 0 : quality>1 ? 4 : 2;
      if(color.samples!==samples) {
        color.dispose();
        color.samples=samples;
      }
      if(canvas.width!==width || canvas.height!==height)renderer.setSize(width,height,false);
      color.setSize(width,height);
      rays.setSize(Math.ceil(width/4),Math.ceil(height/4));
      haze.setSize(Math.ceil(width/4),Math.ceil(height/4));
      background.setSize(Math.ceil(width/2),Math.ceil(height/2));
      uniforms.pixel.value.set(1/width,1/height);
      fidelity=quality;
      // Bark grain and sharper glancing textures wait for a GPU with time to spare.
      const rich=quality>1 ? 1 : 0;
      if(light.uniforms.detail.value!==rich) {
        light.uniforms.detail.value=rich;
        filters.splice(0,Infinity,...new Set(Object.values(garden.textures)));
      }
      uniforms.taps.value=compact ? Math.round(12*quality) : quality>1 ? 16 : Math.max(7,Math.round(10*quality));
    },
    loseContext() {
      // Detach disposal listeners for the old GL handles. Three can upload the same CPU data again.
      const resources=new Set([...passes,garden.volume,...Object.values(garden.textures)]);
      scene.traverse(item=>{
        if(item instanceof Mesh || item instanceof Points)resources.add(item.geometry);
        if(item instanceof InstancedMesh)resources.add(item);
      });
      for(const resource of resources)resource.dispose();
      timer.reset();
      needsShadow=true;
    },
    draw(t,hour,focus,moved,plants,aperture=1) {
      // A new filter uploads its picture again, so change one per frame.
      const map=filters.pop();
      if(map) {
        map.anisotropy=light.uniforms.detail.value ? Math.min(12,renderer.capabilities.getMaxAnisotropy()) : 4;
        map.needsUpdate=true;
      }
      const shifted=land.move(camera.position.x,camera.position.z);
      local.copy(camera,false);
      local.position.sub(land.origin);
      local.updateMatrixWorld();
      garden.root.visible=camera.position.x**2+camera.position.z**2<63**2;
      const lightChanged=light.update(t,hour,local.position);
      if(compact || !garden.root.visible)plants=null;
      if (needsShadow || lightChanged || plants!==caster) {
        light.bakeShadow(view,plants,land);
        caster=plants;
        needsShadow=false;
        moved=true;
      }
      if(moved && garden.root.visible)view.update(local,fidelity);
      if(moved || shifted)land.update(local,fidelity);
      dome.position.copy(local.position);
      const sunClip=uniforms.sunClip.value;
      // Ease the depth of field and move close foliage out of view as the guide lands.
      light.uniforms.focus.value=focus*aperture;
      if(moved || shifted)mirror.update(renderer,local,land,fidelity);
      uniforms.focus.value=focus;
      uniforms.aperture.value=aperture;
      uniforms.lightEye.value.copy(local.position).applyMatrix4(sunClip).multiplyScalar(.5).addScalar(.5);
      uniforms.screenToWorld.value.multiplyMatrices(local.matrixWorld,local.projectionMatrixInverse);
      timer.begin();
      renderer.setRenderTarget(color);
      renderer.render(scene,local);
      renderer.setRenderTarget(rays);
      renderer.render(scattering,postCamera);
      renderer.setRenderTarget(haze);
      renderer.render(diffusion,postCamera);
      if(focus>0 && aperture>0) {
        renderer.setRenderTarget(background);
        renderer.render(defocus,postCamera);
      }
      renderer.setRenderTarget(null);
      renderer.render(grade,postCamera);
      timer.end();
    },
    dispose(){
      for (const item of [...passes,dome.geometry,dome.material,view,land,renderer])item.dispose();
    },
  };
}
