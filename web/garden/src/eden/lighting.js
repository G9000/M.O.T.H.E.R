import {
  Color, DepthTexture, DoubleSide, Matrix4, OrthographicCamera, ShaderMaterial,
  RedFormat, UnsignedIntType, Vector2, Vector3, WebGLRenderTarget,
} from 'three';
import layout from './layout.json' with { type: 'json' };

export const LIGHTS = ['Daylight','Sunset','Moonrise'];
const sunlight = [
  [3.14, 2.49, 1.76], [2.34, 1.19, .55], [.16, .21, .35],
];
const bounce = [
  [1.21, 1.24, 1.28], [1.14, .82, .87], [.21, .33, .58],
];

// Clamp within each stacked volume so trilinear filtering cannot bleed across faces.
export const irradiance = `
  uniform highp sampler3D ambientCube;
  uniform vec4 grid;
  uniform vec3 indirect;
  vec3 probe(vec3 uvw,float face) {
    vec3 c = texture(ambientCube,vec3(uvw.xy,(uvw.z+face)/6.)).rgb;
    return 4.*c*c;
  }
  vec3 ambient(vec3 point,vec3 n) {
    vec3 p=point+.18*n;
    vec2 uv=clamp(.5+p.xz/(grid.x*grid.z),.5/grid.x,1.-.5/grid.x);
    float y=clamp((p.y-grid.w)/grid.z+.5,.5,grid.y-.5)/grid.y;
    vec3 coord=vec3(uv,y);
    vec3 w=n*n;
    vec3 flux=w.x*probe(coord,step(n.x,0.))+
              w.y*probe(coord,2.+step(n.y,0.))+
              w.z*probe(coord,4.+step(n.z,0.));
    return (flux+vec3(.042,.055,.067)*(.86+.29*n.y))*indirect;
  }
`;

export const shadows = `
  uniform highp sampler2D sunDepth;
  uniform mat4 sunClip;
  uniform vec3 sun, radiance;
  uniform float shadowStep;
  float sunlightAt(vec3 p,vec3 n) {
    float slope=1.-abs(dot(n,sun));
    vec3 q=(sunClip*vec4(p+n*(.005+.015*slope),1.)).xyz*.5+.5;
    if (any(greaterThan(abs(q.xy-.5),vec2(.499)))) return 1.;
    float z=q.z-.00018-.00013*slope;
    // Widen the penumbra when the occluder is high in the canopy. Use a
    // stable disk in shadow space so a still branch doesn't shimmer on turns.
    float dz=max(0.,z-textureLod(sunDepth,q.xy,0.).r);
    float size=shadowStep*(1.14+min(3.1,38.*dz));
    float sum=0.;
    for (int i=0; i<12; i++) {
      float a=float(i)*2.399963;
      vec2 st=q.xy+vec2(cos(a),sin(a))*size*sqrt((float(i)+.5)/12.);
      sum+=step(z,textureLod(sunDepth,st,0.).r);
    }
    return sum/12.;
  }
`;

const vertex = `
  attribute vec4 color;
  varying vec2 leafUV;
  varying vec3 point, surfaceNormal, dye;
  uniform float seconds;
  void main() {
    mat4 m=modelMatrix;
    #ifdef USE_INSTANCING
      m=m*instanceMatrix;
    #endif
    point=(m*vec4(position,1.)).xyz;
    surfaceNormal=normalize(mat3(m)*normal);
    leafUV=uv;
    dye=color.rgb;
    #ifdef MARBLE
      dye*=.79;
    #endif
    #if defined(LEAF) || defined(GROVE) || defined(GRASS) || defined(FERN) || defined(ROSE)
      vec3 root=m[3].xyz;
      float variation=fract(dot(root,vec3(19.31,7.13,41.27)));
      dye*=mix(vec3(.84,.91,.92),vec3(1.16,1.08,.93),variation);
      float t=seconds;
      float wind=sin(1.34*t+.97*point.x+.81*point.z)+.36*sin(2.73*t+2.5*point.y);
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
  uniform float hour, focus;
  uniform vec2 greeting;
  uniform vec3 pearl;
  ${irradiance}
  ${shadows}

  // Object-independent grain crosses instance boundaries without matching
  // seams. Raised cornices retain a finer scale than the walking surface.
  vec3 stone(vec3 p,vec3 n) {
    vec3 w=pow(abs(n),vec3(5.));
    w/=max(.0001,dot(w,vec3(1.)));
    return w.x*texture2D(pigment,p.zy).rgb+w.y*texture2D(pigment,p.xz).rgb+
           w.z*texture2D(pigment,p.xy).rgb;
  }
  void main() {
    // The lens may orbit into a shrub. Peel back the near side of the bed
    // only while framing a pair, leaving its ground and distant backdrop.
    #if defined(LEAF) || defined(GROVE) || defined(FERN) || defined(GRASS) || defined(ROSE) || defined(WOOD)
      if(focus>0. && distance(point,cameraPosition)<focus+.29)discard;
    #endif
    vec3 n=normalize(surfaceNormal);
    vec3 v=normalize(cameraPosition-point);
    if (dot(n,v)<0.) n=-n;
    vec3 albedo=dye;
    float spec=.045;
    #if defined(LEAF) || defined(FERN) || defined(GRASS)
      vec4 texel=texture2D(pigment,leafUV);
      if(texel.a<.46)discard;
      albedo*=texel.rgb;
      spec=.082;
      #ifdef LEAF
        albedo*=vec3(.71,.74,.68);
      #endif
    #elif defined(LIME)
      vec3 textureColor=stone(point*.7,n);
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
      albedo*=stone(point*vec3(.7,.39,.7),n)*1.44;
    #endif
    #if defined(LIME) || defined(PAVING) || defined(WOOD)
      // Derivative bump mapping in world space, without a tangent atlas.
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
    #if defined(LEAF) || defined(GROVE) || defined(FERN) || defined(GRASS) || defined(ROSE)
      diffuse+=.46*max(0.,-facing);
      indirectLight+=indirect*vec3(.052,.065,.043);
      #ifdef ROSE
        indirectLight+=indirect*.126;
      #else
        indirectLight*=.58+.42*smoothstep(.015,.37,point.y);
      #endif
    #endif
    vec3 result=albedo*(indirectLight+diffuse*direct);
    vec3 halfVector=normalize(sun+v);
    float sheen=pow(max(0.,dot(n,halfVector)),24.);
    result+=direct*spec*sheen*(.22+.78*diffuse);
    #ifdef MARBLE
      result+=.028*indirect+vec3(.091,.068,.044)*direct*pow(1.-abs(dot(n,v)),3.);
    #endif
    #ifdef PEARL
      float rim=pow(1.-clamp(dot(n,v),0.,1.),1.7);
      result=.38*result+mix(vec3(1.07,.75,.57),vec3(.54,.46,.90),rim);
      result+=vec3(1.,.97,.92)*pow(max(0.,dot(n,halfVector)),75.)*2.5;
      result+=vec3(7.,3.35,1.6)*greeting.x;
    #endif
    #if defined(MARBLE) || defined(LIME)
      if(greeting.x>0.) {
        vec3 delta=pearl-point;
        float d=length(delta);
        float lamp=(.18+.82*max(0.,dot(n,delta/max(.01,d))))/(.09+d*d);
        result+=albedo*vec3(1.,.60,.32)*lamp*greeting.x;
        #ifdef MARBLE
          float ring=1.-smoothstep(0.,.56,abs(d-greeting.y*3.55));
          result+=vec3(1.15,.67,.34)*ring*greeting.x;
        #endif
      }
    #endif
    gl_FragColor=vec4(result,1.);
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
  const sun = new Vector3(...layout.sun).normalize();
  const camera = new OrthographicCamera(-17,17,17,-17,.1,58);
  camera.position.copy(sun).multiplyScalar(29);
  camera.lookAt(0,0,0);
  camera.updateMatrixWorld();
  const uniforms = {
    pearl:{value:root.getObjectByName('Pearl_Heart').getWorldPosition(new Vector3())},
    greeting:{value:new Vector2(0,-1)},
    sun:{value:sun}, sunClip:{value:new Matrix4().multiplyMatrices(camera.projectionMatrix,camera.matrixWorldInverse)},
    sunDepth:{value:atlas.depthTexture}, shadowStep:{value:1/size}, ambientCube:{value:volume}, grid:{value:grid},
    radiance:{value:new Color()}, indirect:{value:new Color()}, seconds:{value:0}, hour:{value:0}, focus:{value:0},
  };
  const materials=new Map(), casters=new Map();
  root.traverse(mesh=>{
    if(!mesh.isMesh)return;
    const kind=mesh.userData.surface;
    const cutout=['Leaf','Grass','Fern'].includes(kind);
    const key=cutout ? kind : 'opaque';
    const pigment={value:textures[kind] || textures.Lime};
    if(!materials.has(kind))materials.set(kind,new ShaderMaterial({
      name:kind, uniforms:{...uniforms,pigment}, defines:{[kind.toUpperCase()]:1},
      vertexShader:vertex, fragmentShader:fragment, side:DoubleSide,
    }));
    if(!casters.has(key))casters.set(key,new ShaderMaterial({
      name:'Shadow · '+key, uniforms:{pigment}, defines:cutout?{CUTOUT:1}:{},
      colorWrite:false, side:DoubleSide, vertexShader:casterVertex, fragmentShader:casterFragment,
    }));
    mesh.material=materials.get(kind);
    mesh.userData.caster=casters.get(key);
  });
  function bakeShadow(view,plants) {
    view.update(camera,compact ? .65 : 1,true);
    const original=plants?.material;
    try {
      root.traverse(m=>{ if(m.isMesh) m.material=m.userData.caster; });
      renderer.setRenderTarget(atlas);
      renderer.render(root,camera);
      // The memory page changes independently of the static geometry.
      // Reuse the same depth attachment for the plants and their pots.
      if(plants) {
        renderer.autoClear=false;
        plants.material=casters.get('opaque');
        renderer.render(plants,camera);
      }
    } finally {
      if(plants) plants.material=original;
      renderer.autoClear=true;
      renderer.setRenderTarget(null);
      root.traverse(m=>{ if(m.isMesh) m.material=materials.get(m.userData.surface); });
    }
  }
  return {
    uniforms, bakeShadow,
    update(t,hour) {
      uniforms.hour.value=hour;
      uniforms.seconds.value=t;
      uniforms.radiance.value.fromArray(sunlight[hour]);
      uniforms.indirect.value.fromArray(bounce[hour]);
    },
    dispose() {
      for(const mat of [...materials.values(),...casters.values()])mat.dispose();
      atlas.dispose();
    },
  };
}
