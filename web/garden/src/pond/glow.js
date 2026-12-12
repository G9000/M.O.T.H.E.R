import { Constants } from '@babylonjs/core/Engines/constants.js';
import { ShaderMaterial } from '@babylonjs/core/Materials/shaderMaterial.js';
import { Vector2, Vector3, Vector4 } from '@babylonjs/core/Maths/math.vector.js';
import { Mesh } from '@babylonjs/core/Meshes/mesh.js';
import { VertexData } from '@babylonjs/core/Meshes/mesh.vertexData.js';

const intensity = {none:0, gaze:.78, hover:.88, selected:1, reading:.96};

function pigment(scene, atmosphere) {
  const material = new ShaderMaterial('Light in the petals', scene, {
    vertexSource: `
      precision highp float;
      attribute vec3 position, normal;
      attribute vec4 color;
      attribute vec2 uv, uv2;
      uniform mat4 world, worldViewProjection;
      uniform vec2 litSlots, breeze;
      varying vec3 dye, point, surfaceNormal;
      varying vec4 petal;
      void main() {
        vec3 posed=position;
        // Flex the blade tips only. The attachment points, centres of
        // flowers, pollen disks and stone surfaces stay exactly in place.
        if(uv.y<2.5 && uv2.y>0.){
          float phase=sin(dot(position,vec3(2.3,5.9,3.1))+uv.x*.73);
          float bend=uv2.y*uv2.y*(uv.y<.5 ? .0065 : .00175);
          posed+=bend*vec3(breeze.x+.28*breeze.y*phase,
                          breeze.y*(.51+.23*phase),breeze.y-.2*phase*breeze.x);
        }
        point = (world * vec4(posed,1.)).xyz;
        surfaceNormal = mat3(world)*normal;
        dye = color.rgb;
        vec2 delta = abs(litSlots - uv.x);
        float lit = 1.-step(.25,min(delta.x,delta.y));
        petal = vec4(uv2,uv.y,lit);
        gl_Position = worldViewProjection*vec4(posed,1.);
      }`,
    fragmentSource: `
      precision highp float;
      ` + atmosphere + `
      varying vec3 dye, point, surfaceNormal;
      varying vec4 petal;
      uniform float pulse, focusRange;
      void main() {
        // In a crowded bed the previous row can stand between the
        // visitor and the selected flower. Leave the far rows intact.
        if(focusRange>0. && petal.w<.5 && distance(eye.xz,point.xz)<focusRange)discard;
        vec3 N=normalize(surfaceNormal), V=normalize(eye-point);
        if(dot(V,N)<0.) N=-N;
        vec3 sun=normalize(vec3(-.43,.87,-.39));
        float diffuse=dot(N,sun);
        float rim=pow(1.-clamp(dot(V,N),0.,1.),2.55);
        vec3 shade=mix(vec3(.59,.62,.79),vec3(1.12,1.055,.947),smoothstep(-.28,.67,diffuse));
        vec3 col=dye*shade*(.71+.29*patches(point));
        col+=vec3(.11,.075,.021)*smoothstep(.58,1.,diffuse)+vec3(.032,.042,.041)*rim;
        col=tint(col);
        // Light is emitted after ambient tint and shadow. It retains the
        // cultivar's pigment even on the shaded side of a flower at night.
        float kind=petal.z, power=petal.w*pulse;
        vec3 honey=vec3(1.,.64,.203);
        if(kind>.5 && kind<3.5){
          // Only open petals have two side margins. Closed tubes use the
          // flared lip, never the seam where angular coordinates wrap.
          float margin=kind<1.5 ? max(abs(2.*petal.x-1.),petal.y) : petal.y;
          float edge=smoothstep(.78,1.,margin);
          // Petal fibres fan out from the throat. Fade the finer detail
          // when walking away so narrow veins do not shimmer at a distance.
          float closeUp=1.-smoothstep(1.3,3.,length(eye-point));
          if(kind<1.5 && closeUp>0.){
            float s=petal.x*2.-1., v=petal.y;
            float line=s*(2.92+.62*v)+.093*sin(s*6.+v*4.);
            float ribs=1.-smoothstep(.012,.136,abs(fract(line+.5)-.5));
            float ridge=1.-smoothstep(.006,.051,abs(s));
            float fibre=cos(6.283185*line)*.026-ribs*.071+ridge*.078;
            float weight=closeUp*smoothstep(.04,.29,v)*(1.-.78*edge);
            col+=weight*(fibre*dye-.091*(1.-v)*vec3(.42,1.,.81));
            // Thin folded margins catch warm light on the back of a petal.
            col+=closeUp*max(0.,-diffuse)*(.044+.12*edge)*dye*vec3(1.,.72,.43);
          }
          float heat=kind>2.5 ? .18+.38*dye.g : .09;
          float light=max(rim,edge);
          col+=dye*(.069+.06*step(1.5,hour));
          col+=power*(dye*(.254+.23*step(.5,hour))+
                      honey*(heat+.33*light)+vec3(.15,.16,.12)*light*light);
          col=mix(vec3(dot(col,vec3(.299,.587,.114))),col,1.+.19*closeUp*(1.-edge));
          // A soft shoulder on highlights retains the folds of pale petals.
          vec3 bright=max(col-.78,vec3(0.));
          col+=power*(bright/(1.+3.5*bright)-bright);
        }else if(kind>3.5){
          col+=honey*(.064+.49*rim)*power;
        }else{
          col+=vec3(.10,.079,.022)*power*(.37+.63*rim);
        }
        gl_FragColor=vec4(mix(col,mist(),smoothstep(14.,72.,length(eye-point))),1.);
      }`,
  }, {attributes:['position','normal','color','uv','uv2'],
    uniforms:['world','worldViewProjection','hour','eye','pulse','litSlots','focusRange','breeze']});
  material.backFaceCulling=false;
  return material;
}

// Two soft pools of light and a handful of pollen grains share a single
// depth-tested draw. World-space offsets keep pollen in place during orbit.
function pollen(scene) {
  const mesh=new Mesh('Sunlit pollen',scene);
  const positions=[],indices=[];
  for(let plant=0;plant<2;plant++){
    for(let i=0;i<7;i++){
      const n=positions.length/3, id=plant*7+i;
      positions.push(-1,-1,id, 1,-1,id, 1,1,id, -1,1,id);
      indices.push(n,n+1,n+2,n,n+2,n+3);
    }
  }
  const data=new VertexData();
  Object.assign(data,{positions,indices});
  data.applyToMesh(mesh);
  const material=new ShaderMaterial('Light through air',scene,{
    vertexSource: `
      precision highp float;
      attribute vec3 position;
      uniform mat4 view, projection;
      uniform vec4 firstHead, secondHead;
      uniform float seconds, pulse, viewportHeight;
      uniform vec2 invitation;
      varying vec2 offset, shine;
      void main(){
        float id=position.z;
        vec4 head=id<7. ? firstHead : secondHead;
        offset=position.xy;
        vec4 p=view*vec4(head.xyz,1.);
        float i=mod(id,7.), r=abs(head.w);
        float size=2.56*r;
        float strength=pulse+(id<7. ? invitation.x : invitation.y);
        shine=vec2(0.,strength);
        if(i<.5){
          // Push the wash a little behind the centre of the bloom so
          // the petals interrupt the light and keep their fine markings.
          p.z-=.31*r;
          if(head.w<0.) shine.y*=.43;
        }else{
          float phase=2.39996*id, t=seconds*(.67+.29*fract(phase));
          vec3 drift=vec3(cos(phase)*1.14+.19*sin(t+phase),
            -.14+.296*i+.19*sin(t*.71+id),sin(phase)+.22*cos(t+id));
          p+=view*vec4(drift*r,0.);
          float pixel=2.*abs(p.z)/(projection[1][1]*viewportHeight);
          size=clamp(r*(.096+.024*cos(id)),3.4*pixel,9.*pixel);
          shine=vec2(1.,strength*(.75+.25*sin(t+phase)));
        }
        if(head.w==0. || (head.w<0. && i>.5))size=0.;
        p.xy+=offset*size;
        gl_Position=projection*p;
      }`,
    fragmentSource: `
      precision highp float;
      varying vec2 offset, shine;
      void main(){
        float d=dot(offset,offset);
        float core=shine.x*exp(-d*23.);
        float mist=(.49+.12*shine.x)*exp(-d*4.5);
        vec3 tint=mix(vec3(1.,.59,.135),vec3(1.,.975,.74),core);
        gl_FragColor=vec4(tint,(mist+core)*shine.y*(1.-smoothstep(.62,1.,d)));
      }`,
  },{attributes:['position'],uniforms:['view','projection','firstHead','secondHead',
    'seconds','pulse','viewportHeight','invitation'],needAlphaBlending:true});
  material.backFaceCulling=false;
  material.disableDepthWrite=true;
  material.alphaMode=Constants.ALPHA_ADD;
  mesh.material=material;
  mesh.isPickable=false;
  mesh.alwaysSelectAsActiveMesh=true;
  mesh.setEnabled(false);
  return mesh;
}

export function bloomLight(scene,atmosphere) {
  const material=pigment(scene,atmosphere);
  const air=pollen(scene);
  const point=new Vector3();
  const slots=new Vector2(-1,-1), primary=new Vector4(), companion=new Vector4();
  const invitation=new Vector2(), breeze=new Vector2();
  function head(target,crown,mesh) {
    if(!crown)return target.set(0,0,0,0);
    point.set(...crown.center);
    if(mesh) Vector3.TransformCoordinatesToRef(point,mesh.computeWorldMatrix(true),point);
    const radius=Math.max(.1,crown.radius);
    return target.set(point.x,point.y,point.z,crown.stone ? -radius : radius);
  }
  function update(camera,t,hour,stop,mode,lens,visible=[]) {
    const power=stop ? intensity[mode] || 0 : 0;
    let first=power && (lens ? lens.mesh.metadata?.crown : stop.crowns?.[0]);
    let second=first && !lens ? stop.crowns[1] : null;
    const pulse=power*(.945+.055*Math.sin(t*1.68));
    const range=mode==='selected' && !lens && first ?
      Math.hypot(camera.position.x-stop.x,camera.position.z-stop.z)+.14 : 0;
    breeze.set(.73*Math.sin(1.13*t)+.27*Math.sin(2.41*t),Math.sin(1.74*t));
    material.setVector3('eye',camera.position).setFloat('hour',hour).setVector2('breeze',breeze)
      .setFloat('focusRange',range)
      .setVector2('litSlots',slots.set(first?.slot ?? -1,second?.slot ?? -1)).setFloat('pulse',pulse);
    // Reuse the same two pools for a soft glimmer on nearby flowers.
    // A real focus takes both pools and illuminates just that pair.
    invitation.set(0,0);
    if(!power){
      for(const {stop:candidate,distance} of visible){
        if(distance>=8)break;
        const crown=candidate.crowns[candidate.appearance.stone?1:0];
        const amount=Math.min(1,(8-distance)/3)*(.39+.074*Math.sin(1.45*t+crown.slot));
        if(!first){first=crown;invitation.x=amount;}
        else {second=crown;invitation.y=amount;break;}
      }
    }
    air.setEnabled(!!first);
    if(!first)return;
    air.material.setVector4('firstHead',head(primary,first,lens?.mesh))
      .setVector4('secondHead',head(companion,second))
      .setVector2('invitation',invitation)
      .setFloat('pulse',pulse).setFloat('seconds',t)
      .setFloat('viewportHeight',Math.max(1,scene.getEngine().getRenderHeight()));
  }
  function dispose(){
    air.material.dispose();
    air.dispose();
    material.dispose();
  }
  return {material,update,dispose};
}
