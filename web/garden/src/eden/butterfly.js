import {
  AdditiveBlending, BufferGeometry, DoubleSide, Float32BufferAttribute, Points, ShaderMaterial, Vector3,
} from 'three';
import { butterfly } from './wildlife.js';
import { floorAt } from './navigation.js';

const { cos, sin, PI } = Math;
const count = 54;

function scales() {
  return new ShaderMaterial({
    name:'Swallowtail iridescence', side:DoubleSide,
    uniforms:{fold:{value:0}, hour:{value:0}},
    vertexShader:`
      attribute vec4 color;
      uniform float fold;
      varying vec2 st;
      varying vec4 tint;
      varying float sheen;
      void main(){
        vec3 p=position;
        st=uv;
        tint=color;
        sheen=0.;
        if(abs(color.w)>.5){
          float hinge=fold*(color.w<0.?.86:1.)-.16*uv.x*uv.x;
          float r=abs(p.x)-.002;
          p.x=sign(p.x)*(.002+r*cos(hinge));
          p.y+=r*sin(hinge);
          vec3 n=vec3(-sign(p.x)*sin(hinge),cos(hinge),0.);
          sheen=abs(normalize(normalMatrix*n).z);
        }
        gl_Position=projectionMatrix*modelViewMatrix*vec4(p,1.);
      }`,
    fragmentShader:`
      uniform float hour;
      varying vec2 st;
      varying vec4 tint;
      varying float sheen;
      void main(){
        if(abs(tint.w)<.5){gl_FragColor=vec4(tint.rgb*.37,1.);return;}
        bool fore=tint.w>0.;
        vec3 ink=vec3(.007,.013,.034);
        vec3 gold=vec3(2.1,1.04,.24);
        float r=st.x;
        float veins=(st.y+.026*sin(3.14159*r+st.y*4.))*(fore?9.:7.);
        float v=abs(fract(veins)-.5);
        vec3 blue=mix(vec3(.068,.094,.71),vec3(.014,1.34,1.8),sheen);
        vec3 col=mix(ink,blue,smoothstep(.065,.48,r));
        col=mix(col,ink,.88*smoothstep(.435,.5,v));
        float edge=(fore?.76:.69)+.085*cos(6.28318*v);
        col=mix(col,ink,smoothstep(edge-.09,edge,r));
        float dot1=length(vec2((r-.878)*1.2,v*.17));
        col=mix(col,vec3(1.32,1.46,1.18),1.-smoothstep(.02,.038,dot1));
        if(!fore){
          float eye=length(vec2(r-.67,(st.y-.43)*1.46));
          col=mix(col,gold,1.-smoothstep(.102,.121,eye));
          col=mix(col,ink,1.-smoothstep(.059,.082,eye));
          col=mix(col,blue,1.-smoothstep(.012,.038,eye));
        }
        col+=gold*smoothstep(.973,1.,r)*.76;
        col*=mix(.89,1.21,sheen)*(1.+hour*.11);
        gl_FragColor=vec4(col,1.);
      }`,
  });
}

function dust(scene) {
  const data = new BufferGeometry();
  const positions = new Float32BufferAttribute(new Float32Array(count*3),3);
  data.setAttribute('position',positions);
  const material = new ShaderMaterial({
    name:'Butterfly dust',transparent:true,depthWrite:false,blending:AdditiveBlending,
    uniforms:{time:{value:0}, size:{value:1}},
    vertexShader:`
      uniform float time,size;
      varying float alpha,warm;
      void main(){
        float i=float(gl_VertexID);
        float a=i/54.;
        float t=time*3.+i*13.913;
        float spread=.015+.18*a;
        vec3 drift=vec3(cos(i*3.51),sin(i*6.83),sin(i*4.2))*spread;
        drift.y+=.04*sin(t)-a*.18;
        vec4 eye=modelViewMatrix*vec4(position+drift,1.);
        alpha=(1.-a)*(.7+.3*cos(t));
        warm=step(.17,fract(i*.612));
        gl_Position=projectionMatrix*eye;
        gl_PointSize=clamp(size*(.9+.44*cos(t))/max(1.,-eye.z),2.,32.);
      }`,
    fragmentShader:`
      varying float alpha,warm;
      void main(){
        vec2 v=gl_PointCoord*2.-1.;
        float r=dot(v,v);
        vec3 color=mix(vec3(.17,1.,1.6),vec3(1.9,1.2,.38),warm);
        gl_FragColor=vec4(color,alpha*(.39*exp(-r*4.)+1.9*exp(-r*54.)));
      }`,
  });
  const points = new Points(data,material);
  points.name='A dusting of light';
  points.frustumCulled=false;
  scene.add(points);
  let last=-1;
  return {
    points,
    update(pos,time,height) {
      const reset=last<0 || time-last>.17 || time<last;
      const stride=reset ? count : Math.min(count,Math.floor((time-last)*56));
      if(stride>0){
        positions.array.copyWithin(3*stride,0);
        for(let i=0;i<stride;i++)positions.setXYZ(i,pos.x,pos.y,pos.z);
        positions.needsUpdate=true;
        last=reset?time:last+stride/56;
      }
      material.uniforms.time.value=time;
      material.uniforms.size.value=height*.042;
    },
    reset(){last=-1;},
  };
}

export function perch(crown,bearing=0) {
  const [x,,z]=crown.center;
  const edge=Math.min(.105,crown.radius*(crown.stone ? .23 : .51));
  const inset=crown.stone ? 0 : Math.min(.076,crown.radius*.53);
  return new Vector3(x-edge*cos(bearing)-inset*sin(bearing),crown.top+.055,z+edge*sin(bearing)-inset*cos(bearing));
}

// Small stone and bellflower targets still have a full finger-sized hit area.
export function pickCutting(crowns,camera,w,h,x,y) {
  camera.updateMatrixWorld();
  let hit=-1,nearest=Infinity;
  for(const [i,crown] of crowns.entries()){
    const center=new Vector3().fromArray(crown.center);
    const edge=center.clone();
    edge.x+=crown.radius;
    center.project(camera);
    if(Math.abs(center.z)>1)continue;
    edge.project(camera);
    const reach=Math.max(24,Math.abs(edge.x-center.x)*w*.5+6);
    const distance=Math.hypot((center.x+1)*w*.5-x,(1-center.y)*h*.5-y);
    if(distance<=reach && distance<nearest){hit=i;nearest=distance;}
  }
  return hit;
}

export function butterflyGuide(scene,camera) {
  const wing=scales(), body=butterfly(scene,wing,4,0x42e6ed), light=dust(scene);
  const point=new Vector3(), screen=new Vector3();
  body.name='The blue swallowtail';
  let inviting=false, departure=-1;
  const origin=new Vector3();

  function hit(x,y,w,h) {
    if(!inviting || !body.visible)return false;
    screen.copy(body.position).project(camera);
    const dx=(screen.x+1)*w/2-x,dy=(1-screen.y)*h/2-y;
    const size=Math.max(30,body.scale.x*.078*h/(2*Math.tan(camera.fov*PI/360)*camera.position.distanceTo(body.position)));
    return Math.hypot(dx,dy)<size+9;
  }
  function hide(){
    departure=-1;
    body.visible=light.points.visible=inviting=false;
    light.reset();
  }
  function update(time,hour,height,p,flight,rest) {
    const t=time, idle=!flight && !rest;
    const landing=flight?.landing ?? (rest?1:0);
    const takeoff=flight?.takeoff ?? 1;
    const yaw=p.yaw;
    const reach=idle ? 1.93 : 1.89+.15*sin(t*1.77);
    const side=(idle ? .2 : .24)*sin(2.26*t)+.045*cos(4.8*t);
    const forwardX=sin(yaw), forwardZ=-cos(yaw);
    let radius=reach;
    if (flight) {
      for(let d=.47;d<reach;d+=.18){
        if(floorAt(p.x+d*forwardX,p.z+d*forwardZ)===null){radius=d;break;}
      }
    }
    const y=idle?1.39:1.58;
    point.set(p.x+radius*forwardX-side*forwardZ,y+.072*sin(t*2.32)+.029*cos(t*5.1),p.z+radius*forwardZ+side*forwardX);
    if(flight?.origin)point.lerp(flight.origin,1-takeoff);
    if(rest)point.lerp(rest,landing);
    let hop=0;
    if(departure>=0){
      const progress=(t-departure)/.48;
      if(!rest || flight || progress<0 || progress>=1)departure=-1;
      else{
        hop=sin(progress*PI);
        point.lerp(origin,1-progress*progress*(3-2*progress));
        point.y+=.16*hop;
      }
    }
    point.y+=.006*sin(t*3.5)*landing;
    body.visible=true;
    inviting=idle;
    body.position.copy(point);
    const flying=hop || takeoff*(1-landing);
    const glide=Math.max(0,sin(t*1.73))**4;
    const beat=.36+.82*sin(t*24.5+.14*sin(t*5.7))*(1-glide);
    const folded=.42+.24*cos(t*2.31);
    wing.uniforms.fold.value=folded+(beat-folded)*flying;
    wing.uniforms.hour.value=hour;
    body.scale.setScalar((1.95-.82*landing)*Math.min(1,radius/1.4));
    body.rotation.set(-.75-.13*cos(2.33*t)+.22*landing,PI-yaw+.27*sin(2.1*t)+.33*landing,.27*cos(t*2.3)*flying,'YXZ');
    light.points.visible=flying>.1 && time>0;
    if (light.points.visible) light.update(point,time,height);
    else light.reset();
  }
  hide();
  return {
    update, hide, hit,
    hop(time){origin.copy(body.position);departure=time;},
    dispose(){
      for(const mesh of [body,light.points]){
        mesh.removeFromParent();
        mesh.geometry.dispose();
        mesh.material.dispose();
      }
    },
  };
}
