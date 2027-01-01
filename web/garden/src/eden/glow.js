import {
  AdditiveBlending, BufferGeometry, DoubleSide, Float32BufferAttribute, Mesh,
  ShaderMaterial, Vector2, Vector3, Vector4,
} from 'three';
import { irradiance, shadows } from './lighting.js';

const intensity = {none:0, gaze:.78, hover:.88, selected:1, visiting:.53, comparison:.56, reading:.96};

function pigment(lighting) {
  return new ShaderMaterial({
    name:'Memory blooms', side:DoubleSide,
    uniforms:{
      ...lighting, pulse:{value:0}, focusRange:{value:0}, fade:{value:0},
      litSlots:{value:new Vector2(-1,-1)}, heldSlots:{value:new Vector2(-1,-1)}, breeze:{value:new Vector2()},
    },
    vertexShader:`
      attribute vec4 color;
      attribute vec2 petal;
      uniform vec2 litSlots,heldSlots,breeze;
      varying vec3 dye,point,surfaceNormal;
      varying vec4 detail;
      void main(){
        vec3 p=position;
        if(uv.y<2.5 && petal.y>0.){
          float flex=petal.y*petal.y*(uv.y<.5 ? .0065 : .00175);
          p+=flex*vec3(breeze.x,.54*breeze.y,breeze.y-.2*breeze.x);
        }
        point=(modelMatrix*vec4(p,1.)).xyz;
        surfaceNormal=mat3(modelMatrix)*normal;
        dye=pow(color.rgb,vec3(2.2));
        vec2 delta=abs(litSlots-uv.x);
        detail=vec4(petal,uv.y,1.-step(.25,min(delta.x,delta.y)));
        gl_Position=projectionMatrix*viewMatrix*vec4(point,1.);
        vec2 held=abs(heldSlots-uv.x);
        if(min(held.x,held.y)<.25)gl_Position=vec4(0.,0.,2.,1.);
      }
    `,
    fragmentShader:`
      varying vec3 dye,point,surfaceNormal;
      varying vec4 detail;
      uniform float pulse,focusRange,hour,fade;
      ${irradiance}
      ${shadows}
      void main(){
        if(fade>0. && detail.w<.5){
          float grain=fract(52.982*fract(dot(gl_FragCoord.xy,vec2(.06711,.00584))));
          if(grain<fade)discard;
        }
        if(focusRange>0. && detail.w<.5 && distance(cameraPosition.xz,point.xz)<focusRange)discard;
        vec3 v=normalize(cameraPosition-point);
        vec3 n=normalize(surfaceNormal);
        if(dot(v,n)<0.)n=-n;
        float facing=dot(n,sun);
        float edge=1.-clamp(dot(v,n),0.,1.);
        float rim=pow(edge,2.3);
        float light=detail.w*pulse;
        float kind=detail.z;
        vec3 direct=radiance*sunlightAt(point,n);
        vec3 c=dye*(ambient(point,n)+direct*max(0.,facing));
        if(kind>.5 && kind<3.5){
          float s=detail.x*2.-1., u=detail.y;
          float margin=kind<1.5 ? max(abs(s),u) : u;
          float glow=max(rim,smoothstep(.73,1.,margin));
          float through=max(0.,-facing);
          c+=dye*(.19+(.32+.37*glow)*through*direct);
          if(kind<1.5){
            float line=s*(3.28+1.42*u)+.16*sin(s*6.+u*4.);
            float rib=1.-smoothstep(.014,.118,abs(fract(line+.5)-.5));
            float fibre=sin(26.*line+2.*cos(11.*u+s*3.));
            float vein=cos(6.283185*line)*.05-rib*.119+.093*exp(-abs(s)*36.)+.035*fibre;
            float close=1.-smoothstep(1.45,3.2,length(cameraPosition-point));
            c*=mix(vec3(.78,.56,.69),vec3(1.),smoothstep(.13,.89,u));
            c+=dye*direct*(.115*edge*edge+.043*glow);
            c*=1.+vein*close;
          }
          c+=light*(dye*.46+vec3(1.,.55,.22)*(.061+.34*glow)+.19*glow*glow);
        }else if(kind>3.5){
          c+=dye*.12+vec3(1.,.59,.18)*(.09+.59*rim)*light;
        }else{
          c+=dye*(.22+.29*max(0.,-facing)*direct)+vec3(.083,.045,.014)*light;
        }
        gl_FragColor=vec4(c,1.);
      }
    `,
  });
}

function pollen(scene) {
  const positions=[],indices=[];
  for(let plant=0;plant<2;plant++){
    for(let i=0;i<7;i++){
      const n=positions.length/3, id=plant*7+i;
      positions.push(-1,-1,id, 1,-1,id, 1,1,id, -1,1,id);
      indices.push(n,n+1,n+2,n,n+2,n+3);
    }
  }
  const data=new BufferGeometry();
  data.setAttribute('position',new Float32BufferAttribute(positions,3));
  data.setIndex(indices);
  const material=new ShaderMaterial({
    uniforms:{
      firstHead:{value:new Vector4()}, secondHead:{value:new Vector4()},
      seconds:{value:0}, pulse:{value:0}, viewportHeight:{value:1}, invitation:{value:new Vector2()},
    },
    transparent:true, depthWrite:false, side:DoubleSide, blending:AdditiveBlending,
    vertexShader: `
      precision highp float;
      uniform vec4 firstHead, secondHead;
      uniform float seconds, pulse, viewportHeight;
      uniform vec2 invitation;
      varying vec2 offset, shine;
      void main(){
        float id=position.z;
        vec4 head=id<7. ? firstHead : secondHead;
        offset=position.xy;
        vec4 p=viewMatrix*vec4(head.xyz,1.);
        float i=mod(id,7.), r=abs(head.w);
        float size=2.56*r;
        float strength=pulse+(id<7. ? invitation.x : invitation.y);
        shine=vec2(0.,strength);
        if(i<.5){
          p.z-=.31*r;
          if(head.w<0.) shine.y*=.43;
        }else{
          float phase=2.39996*id, t=seconds*(.67+.29*fract(phase));
          vec3 drift=vec3(cos(phase)*1.14+.19*sin(t+phase),
            -.14+.296*i+.19*sin(t*.71+id),sin(phase)+.22*cos(t+id));
          p+=viewMatrix*vec4(drift*r,0.);
          float pixel=2.*abs(p.z)/(projectionMatrix[1][1]*viewportHeight);
          size=clamp(r*(.096+.024*cos(id)),3.4*pixel,9.*pixel);
          shine=vec2(1.,strength*(.75+.25*sin(t+phase)));
        }
        if(head.w==0. || (head.w<0. && i>.5))size=0.;
        p.xy+=offset*size;
        gl_Position=projectionMatrix*p;
      }`,
    fragmentShader: `
      precision highp float;
      varying vec2 offset, shine;
      void main(){
        float d=dot(offset,offset);
        float core=shine.x*exp(-d*23.);
        float mist=(.31+.24*shine.x)*exp(-d*5.4);
        vec3 tint=mix(vec3(1.,.59,.135),vec3(1.,.975,.74),core);
        gl_FragColor=vec4(tint,(mist+core)*shine.y*(1.-smoothstep(.62,1.,d)));
      }`,
  });
  const mesh=new Mesh(data,material);
  mesh.name='Sunlit pollen';
  mesh.frustumCulled=false;
  mesh.visible=false;
  scene.add(mesh);
  return mesh;
}

export function bloomLight(scene,lighting) {
  const material=pigment(lighting);
  const air=pollen(scene);
  const point=new Vector3();
  const u=material.uniforms, a=air.material.uniforms;
  function head(target,crown,mesh) {
    if(!crown)return target.set(0,0,0,0);
    point.fromArray(crown.center);
    if(mesh)mesh.localToWorld(point);
    const radius=Math.max(.1,crown.radius);
    return target.set(point.x,point.y,point.z,crown.stone ? -radius : radius);
  }
  function update(camera,t,stop,mode,lens,visible=[],height=1,amount=1) {
    const power=stop ? intensity[mode] || 0 : 0;
    let first=power && (lens ? lens.mesh.userData.crown : stop.crowns?.[0]);
    let second=first && !lens ? stop.crowns[1] : null;
    u.fade.value=mode==='visiting' ? amount : 0;
    const pulse=power*amount*(.945+.055*Math.sin(t*1.68));
    u.focusRange.value=mode==='selected' && !lens && first ?
      Math.hypot(camera.position.x-stop.x,camera.position.z-stop.z)+.14 : 0;
    u.breeze.value.set(.73*Math.sin(1.13*t)+.27*Math.sin(2.41*t),Math.sin(1.74*t));
    u.litSlots.value.set(first?.slot ?? -1,second?.slot ?? -1);
    u.pulse.value=pulse;
    const invitation=a.invitation.value.set(0,0);
    if(!power){
      for(const {stop:candidate,distance} of visible){
        if(distance>=8)break;
        const crown=candidate.crowns[candidate.appearance.stone?1:0];
        const amount=Math.min(1,(8-distance)/3)*(.39+.074*Math.sin(1.45*t+crown.slot));
        if(!first){first=crown;invitation.x=amount;}
        else {second=crown;invitation.y=amount;break;}
      }
    }
    air.visible=!!first;
    if(!first)return;
    head(a.firstHead.value,first,lens?.mesh);
    head(a.secondHead.value,second);
    a.pulse.value=pulse;
    a.seconds.value=t;
    a.viewportHeight.value=Math.max(1,height);
  }
  // Every flower mesh shares this material. Hide the coarse pair only while the bed itself draws.
  function standIn(bed,close){
    const hold=(a,b)=>()=>{
      u.heldSlots.value.set(a,b);
      material.uniformsNeedUpdate=true;
    };
    const [a,b]=close ? close.crowns.map(c=>c.slot) : [-1,-1];
    bed.onBeforeRender=hold(a,b);
    bed.onAfterRender=hold(-1,-1);
  }
  function dispose(){
    air.removeFromParent();
    air.geometry.dispose();
    air.material.dispose();
    material.dispose();
  }
  return {material,update,standIn,dispose};
}
