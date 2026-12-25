import {
  Color, DepthTexture, DoubleSide, Matrix4, OrthographicCamera, ShaderMaterial,
  RedFormat, UnsignedIntType, Vector2, Vector3, WebGLRenderTarget,
} from 'three';
import layout from './layout.json' with { type: 'json' };

const skies = [
  { name:'Daylight', direction:layout.sun, direct:[3.14,2.49,1.76], bounce:[1.21,1.24,1.28] },
  { name:'Sunset', direction:[-.54,.52,.72], direct:[4.75,2.04,.65], bounce:[.95,.72,.86] },
  { name:'Moonrise', direction:[.30,.96,.03], direct:[.24,.37,.71], bounce:[.2,.31,.58] },
];
export const LIGHTS = skies.map(sky=>sky.name);

export const irradiance = `
  uniform highp sampler3D ambientCube;
  uniform vec4 grid;
  uniform vec3 indirect;
  vec3 probe(vec3 uvw,float face) {
    vec3 c = texture(ambientCube,vec3(uvw.xy,(uvw.z+face)/6.)).rgb;
    return 4.*c*c;
  }
  vec3 ambient(vec3 point,vec3 n) {
    float outdoors=smoothstep(14.,22.,length(point.xz));
    vec3 sky=vec3(.32,.36,.43)*(.72+.28*n.y);
    if(outdoors>=1.)return sky*indirect;
    vec3 p=point+.18*n;
    vec2 uv=clamp(.5+p.xz/(grid.x*grid.z),.5/grid.x,1.-.5/grid.x);
    float y=clamp((p.y-grid.w)/grid.z+.5,.5,grid.y-.5)/grid.y;
    vec3 coord=vec3(uv,y);
    vec3 w=n*n;
    vec3 flux=w.x*probe(coord,step(n.x,0.))+
              w.y*probe(coord,2.+step(n.y,0.))+
              w.z*probe(coord,4.+step(n.z,0.));
    return mix(flux+vec3(.042,.055,.067)*(.86+.29*n.y),sky,outdoors)*indirect;
  }
`;

export const shadows = `
  uniform highp sampler2D sunDepth;
  uniform mat4 sunClip;
  uniform vec3 sun, radiance;
  uniform float shadowStep;
  uniform int taps;
  float sunlightAt(vec3 p,vec3 n) {
    float facing=dot(n,sun);
    float slope=1.-abs(facing);
    vec3 offset=n*sign(facing)*(.003+.013*slope);
    vec3 q=(sunClip*vec4(p+offset,1.)).xyz*.5+.5;
    if (any(greaterThan(abs(q.xy-.5),vec2(.499)))) return 1.;
    float z=q.z-.00012-.00017*slope;
    float gap=0., sum=0.;
    // Turn the samples at each pixel, so texel edges dissolve into a soft edge.
    float angle=6.2831853*fract(52.9829*fract(dot(gl_FragCoord.xy,vec2(.06711056,.00583715))));
    vec2 spoke=vec2(cos(angle),sin(angle));
    mat2 turn=mat2(spoke,-spoke.y,spoke.x);
    for(int i=0;i<4;i++){
      vec2 uv=q.xy+turn*(vec2(i%2,i/2)-.5)*shadowStep*1.6;
      float blocker=textureLod(sunDepth,uv,0.).r;
      gap+=max(0.,z-blocker);
      sum+=step(z,blocker);
    }
    float edge=max(abs(q.x-.5),abs(q.y-.5));
    float fade=smoothstep(.37,.5,edge);
    // Nothing overhead: open sun needs no more samples.
    if(sum>3.5)return 1.;
    spoke*=shadowStep*1.42+min(.0012,.0045*gap);
    for (int i=4; i<taps; i++) {
      vec2 st=q.xy+spoke*sqrt((float(i)-3.5)/float(taps-4));
      spoke=mat2(-.737369,.67549,-.67549,-.737369)*spoke;
      sum+=step(z,textureLod(sunDepth,st,0.).r);
    }
    return mix(sum/float(taps),1.,fade);
  }
`;

const vertex = `
  attribute vec4 color;
  attribute float groundCover;
  varying vec2 leafUV;
  varying vec3 point, surfaceNormal, dye;
  uniform float seconds, patchRange;
  void main() {
    mat4 m=modelMatrix;
    #ifdef USE_INSTANCING
      m=m*instanceMatrix;
    #endif
    point=(m*vec4(position,1.)).xyz;
    if(groundCover>.5) {
      float distanceToPatch=distance(cameraPosition.xz,m[3].xz);
      point.y-=1.36*smoothstep(patchRange-5.,patchRange,distanceToPatch);
    }
    mat3 basis=mat3(m);
    vec3 scale2=vec3(dot(basis[0],basis[0]),dot(basis[1],basis[1]),dot(basis[2],basis[2]));
    surfaceNormal=normalize(basis*(normal/max(scale2,vec3(.000001))));
    leafUV=uv;
    dye=color.rgb;
    #ifdef USE_INSTANCING_COLOR
      dye*=instanceColor;
    #endif
    #ifdef MARBLE
      dye*=.73;
    #endif
    #if defined(LEAF) || defined(GROVE) || defined(CANOPY) || defined(GRASS) || defined(FERN) || defined(ROSE)
      vec3 root=m[3].xyz;
      float variation=fract(dot(root,vec3(19.3125,7.13,41.2734375)));
      dye*=mix(vec3(.84,.91,.92),vec3(1.16,1.08,.93),variation);
      float t=seconds;
      float wind=sin(1.34*t+.9817477*point.x+.7853982*point.z)+.36*sin(2.73*t+2.5*point.y);
      float bend=min(length(point-root),1.);
      #ifdef ROSE
        bend*=smoothstep(.08,.46,point.y);
      #endif
      point+=wind*bend*vec3(.012,.003,.009);
    #endif
    gl_Position=projectionMatrix*viewMatrix*vec4(point,1.);
  }
`;

const fragment = `
  varying vec2 leafUV;
  varying vec3 point, surfaceNormal, dye;
  uniform sampler2D pigment;
  uniform float hour, focus, detail;
  uniform vec2 greeting;
  uniform vec3 pearl;
  ${irradiance}
  ${shadows}

  vec3 stone(vec3 p,vec3 n) {
    vec3 w=pow(abs(n),vec3(5.));
    w/=max(.0001,dot(w,vec3(1.)));
    return w.x*texture2D(pigment,p.zy).rgb+w.y*texture2D(pigment,p.xz).rgb+
           w.z*texture2D(pigment,p.xy).rgb;
  }
  void main() {
    #if defined(LEAF) || defined(GROVE) || defined(CANOPY) || defined(FERN) || defined(GRASS) || defined(ROSE) || defined(WOOD)
      if(focus>0. && distance(point,cameraPosition)<focus+.29)discard;
    #endif
    vec3 n=normalize(surfaceNormal);
    vec3 v=normalize(cameraPosition-point);
    if (dot(n,v)<0.) n=-n;
    vec3 albedo=dye;
    float spec=.045;
    float coverage=1.;
    #if defined(LEAF) || defined(FERN) || defined(GRASS) || defined(CANOPY)
      vec4 texel=texture2D(pigment,leafUV);
      #ifdef ALPHA_TO_COVERAGE
        float edge=clamp(.5*fwidth(texel.a),.01,.45);
        coverage=smoothstep(.46-edge,.46+edge,texel.a);
        if(coverage==0.)discard;
      #else
        if(texel.a<.46)discard;
      #endif
      #ifdef CANOPY
        // The crown keeps its own colour. The photograph supplies light, veins and stem.
        float tone=dot(texel.rgb,vec3(.3,.6,.1))/.135;
        albedo*=.35+.65*min(2.2,tone);
      #else
        albedo*=texel.rgb;
      #endif
      spec=.082;
      #ifdef LEAF
        albedo*=vec3(.71,.74,.68);
      #endif
    #elif defined(LIME)
      vec3 textureColor=stone(point*.703125,n);
      albedo*=mix(vec3(1.),textureColor,.62);
      float damp=(1.-smoothstep(.04,.92,point.y))*(1.-smoothstep(.21,.56,textureColor.g));
      albedo*=mix(vec3(1.),vec3(.39,.49,.27),damp*.81);
    #elif defined(PAVING)
      vec3 grain=texture2D(pigment,point.xz*.34).rgb;
      albedo*=mix(vec3(1.),grain,.67);
      spec=.074;
    #elif defined(EARTH)
      albedo*=texture2D(pigment,point.xz*.42).rgb*vec3(.87,1.18,.76);
    #elif defined(MARBLE)
      albedo*=mix(vec3(1.),stone(point*.36,n),.34);
      spec=.12;
    #elif defined(WOOD)
      albedo*=stone(point*vec3(.703125,.39,.703125),n)*1.44;
      #ifdef FINE
        float close=detail*(1.-smoothstep(3.,9.,distance(point,cameraPosition)));
        if(close>0.)albedo*=mix(1.,min(2.1,.25+.75*dot(stone(point*vec3(2.8125,1.17,2.8125),n),vec3(.3,.6,.1))/.055),close);
      #endif
    #endif
    #if defined(LIME) || defined(PAVING) || defined(WOOD)
      vec3 px=dFdx(point), py=dFdy(point);
      vec3 r1=cross(py,n), r2=cross(n,px);
      float det=dot(px,r1);
      float h=dot(albedo,vec3(.25,.63,.12))*.009;
      vec3 gradient=(dFdx(h)*r1+dFdy(h)*r2)*sign(det);
      n=normalize(max(abs(det),.0000001)*n-gradient);
    #endif
    float facing=dot(n,sun);
    float diffuse=max(0.,facing);
    float shade=sunlightAt(point,n);
    vec3 indirectLight=ambient(point,n);
    vec3 direct=radiance*shade;
    #ifdef LIME
      indirectLight+=indirect*vec3(.05,.053,.053);
    #endif
    #if defined(LEAF) || defined(GROVE) || defined(CANOPY) || defined(FERN) || defined(GRASS) || defined(ROSE)
      float through=max(0.,-facing);
      float backlight=pow(max(0.,dot(-v,sun)),4.);
      diffuse+=through*(.44+.48*backlight);
      indirectLight+=indirect*vec3(.054,.069,.056);
      #ifdef ROSE
        indirectLight+=indirect*vec3(.151,.108,.117);
        direct*=mix(vec3(1.),vec3(1.34,.87,.78),through);
      #else
        direct*=mix(vec3(1.),vec3(1.11,1.26,.69),through);
        indirectLight*=.58+.42*smoothstep(.015,.37,point.y);
      #endif
    #endif
    vec3 result=albedo*(indirectLight+diffuse*direct);
    vec3 halfVector=normalize(sun+v);
    float sheen=pow(max(0.,dot(n,halfVector)),24.);
    result+=direct*spec*sheen*(.22+.78*diffuse);
    #ifdef MARBLE
      result+=vec3(.024,.032,.055)*indirect+vec3(.11,.08,.058)*direct*pow(1.-clamp(dot(n,v),0.,1.),3.);
    #endif
    #ifdef PEARL
      float rim=pow(1.-clamp(dot(n,v),0.,1.),1.7);
      result=.38*result+mix(vec3(1.07,.75,.57),vec3(.54,.46,.90),rim);
      result+=vec3(1.,.97,.92)*pow(max(0.,dot(n,halfVector)),75.)*2.5;
      result+=vec3(7.,3.35,1.6)*greeting.x;
    #endif
    #if defined(MARBLE) || defined(LIME)
      if(greeting.x>0. || hour>1.5) {
        vec3 delta=pearl-point;
        float d=length(delta);
        float lamp=(.18+.82*max(0.,dot(n,delta/max(.01,d))))/(.09+d*d);
        result+=albedo*vec3(1.,.60,.32)*lamp*(greeting.x+.14*step(1.5,hour));
        #ifdef MARBLE
          float ring=1.-smoothstep(0.,.56,abs(d-greeting.y*3.55));
          result+=vec3(1.15,.67,.34)*ring*greeting.x;
        #endif
      }
    #endif
    gl_FragColor=vec4(result,coverage);
  }
`;

const casterVertex = `
  varying vec2 texUV;
  void main(){
    vec4 p=vec4(position,1.);
    #ifdef USE_INSTANCING
      p=instanceMatrix*p;
    #endif
    texUV=uv;
    gl_Position=projectionMatrix*modelViewMatrix*p;
  }
`;
const casterFragment = `
  varying vec2 texUV;
  uniform sampler2D pigment;
  void main(){
    #ifdef CUTOUT
      if(texture2D(pigment,texUV).a<.46)discard;
    #endif
    gl_FragColor=vec4(1.);
  }
`;

export function lighting(renderer, garden, compact) {
  const { volume, grid, textures, root } = garden;
  const size = Math.min(renderer.capabilities.maxTextureSize,compact ? 2048 : 4096);
  const atlas = new WebGLRenderTarget(size,size,{
    format:RedFormat,
    depthTexture:new DepthTexture(size,size,UnsignedIntType),
  });
  const sun = new Vector3();
  const anchor=new Vector3();
  const camera = new OrthographicCamera(-17,17,17,-17,.1,58);
  const uniforms = {
    pearl:{value:root.getObjectByName('Pearl_Heart').getWorldPosition(new Vector3())},
    greeting:{value:new Vector2(0,-1)},
    sun:{value:sun}, sunClip:{value:new Matrix4()},
    sunDepth:{value:atlas.depthTexture}, shadowStep:{value:1/size}, taps:{value:12},
    ambientCube:{value:volume}, grid:{value:grid},patchRange:{value:23},detail:{value:0},
    radiance:{value:new Color()}, indirect:{value:new Color()}, seconds:{value:0}, hour:{value:-1}, focus:{value:0},
  };
  const materials=new Map(), casters=new Map();
  root.traverse(mesh=>{
    if(!mesh.isMesh)return;
    const kind=mesh.userData.surface;
    const cutout=['Leaf','Grass','Fern','Canopy'].includes(kind);
    const key=cutout ? kind : 'opaque';
    const pigment={value:textures[kind] || textures.Lime};
    if(!materials.has(kind)){
      const surface=new ShaderMaterial({
        name:kind, uniforms:{...uniforms,pigment}, defines:{[kind.toUpperCase()]:1,...(compact ? {} : {FINE:1})},
        vertexShader:vertex,fragmentShader:fragment,side:DoubleSide,alphaToCoverage:cutout && !compact,
      });
      Object.assign(surface.defaultAttributeValues,{groundCover:[0]});
      materials.set(kind,surface);
    }
    if(!casters.has(key))casters.set(key,new ShaderMaterial({
      name:'Shadow · '+key, uniforms:{pigment}, defines:cutout?{CUTOUT:1}:{},
      colorWrite:false, side:DoubleSide, vertexShader:casterVertex, fragmentShader:casterFragment,
    }));
    mesh.material=materials.get(kind);
    mesh.userData.caster=casters.get(key);
  });
  function bakeShadow(view,plants,land) {
    if(root.visible)view.update(camera,compact ? .65 : 1,true);
    land.update(camera,1,true);
    const original=plants?.material;
    const objects=[root,land.woods];
    try {
      for(const group of objects)group.traverse(m=>{ if(m.isMesh) m.material=m.userData.caster; });
      renderer.setRenderTarget(atlas);
      renderer.render(root,camera);
      renderer.autoClear=false;
      renderer.render(land.woods,camera);
      if(plants) {
        plants.material=casters.get('opaque');
        renderer.render(plants,camera);
      }
    } finally {
      if(plants) plants.material=original;
      renderer.autoClear=true;
      renderer.setRenderTarget(null);
      for(const group of objects)group.traverse(m=>{ if(m.isMesh) m.material=materials.get(m.userData.surface); });
    }
  }
  return {
    uniforms, bakeShadow,
    /** Hand every shadow shader to the compiler without drawing. */
    compile(submit,land) {
      const objects=[root,land.woods];
      for(const group of objects)group.traverse(m=>{ if(m.isMesh) m.material=m.userData.caster; });
      try {
        for(const group of objects)submit(atlas,camera,group);
      } finally {
        for(const group of objects)group.traverse(m=>{ if(m.isMesh) m.material=materials.get(m.userData.surface); });
      }
    },
    update(t,hour,eye=anchor) {
      uniforms.seconds.value=t;
      const outer=eye.x**2+eye.z**2>14.5**2;
      const x=outer ? Math.round(eye.x/8)*8 : 0,z=outer ? Math.round(eye.z/8)*8 : 0;
      if(uniforms.hour.value===hour && anchor.x===x && anchor.z===z)return false;
      anchor.set(x,0,z);
      const sky=skies[hour];
      uniforms.hour.value=hour;
      uniforms.radiance.value.fromArray(sky.direct);
      uniforms.indirect.value.fromArray(sky.bounce);
      sun.fromArray(sky.direction).normalize();
      camera.position.copy(sun).multiplyScalar(29).add(anchor);
      camera.lookAt(anchor);
      camera.updateMatrixWorld();
      uniforms.sunClip.value.multiplyMatrices(camera.projectionMatrix,camera.matrixWorldInverse);
      return true;
    },
    dispose() {
      for(const mat of [...materials.values(),...casters.values()])mat.dispose();
      atlas.dispose();
    },
  };
}
