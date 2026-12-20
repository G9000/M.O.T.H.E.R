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
    uniforms:{fold:{value:0}, flex:{value:0}, hour:{value:0}},
    vertexShader:`
      attribute vec4 color;
      uniform float fold,flex;
      varying vec2 st,wing;
      varying float part,sheen;
      void main(){
        vec3 p=position;
        st=uv;
        part=color.w;
        wing=vec2(abs(p.x),p.z)*1000.;
        sheen=0.;
        if(abs(part)>.5){
          float hinge=fold*(part<0.?.91:1.)-(.11+flex)*uv.x*uv.x;
          float r=abs(p.x)-.002;
          p.x=sign(p.x)*(.002+r*cos(hinge));
          p.y+=r*sin(hinge);
          float tilt=hinge+.16-.3*uv.x;
          vec3 n=vec3(-sign(p.x)*sin(tilt),cos(tilt),.12*(.5-uv.y));
          sheen=abs(normalize(normalMatrix*n).z);
        }
        gl_Position=projectionMatrix*modelViewMatrix*vec4(p,1.);
      }`,
    fragmentShader:`
      uniform float hour;
      varying vec2 st,wing;
      varying float part,sheen;
      const vec3 ink=vec3(.006,.009,.024);
      const vec3 pearl=vec3(1.27,1.17,.83);
      float spot(float radius,float d){
        float aa=max(.001,fwidth(d)*.55);
        return 1.-smoothstep(radius-aa,radius+aa,d);
      }
      vec3 body(){
        float ridge=1.-smoothstep(.3,3.6,wing.x);
        float bands=.5+.5*cos(wing.y*1.52);
        vec3 color=ink+vec3(.016,.05,.088)*ridge*(.5+.5*bands);
        if(wing.y>18.)color=mix(ink,vec3(.65,.42,.15),smoothstep(40.,44.,wing.y));
        return color;
      }
      void main(){
        if(abs(part)<.5){gl_FragColor=vec4(body(),1.);return;}
        bool fore=part>0.;
        float r=st.x+.013*max(0.,-wing.y-46.);
        float ray=8.*st.y+.46*sin(3.14159*r)*sin(5.*st.y);
        float cell=abs(fract(ray)-.5);
        float width=max(.03,fwidth(ray));
        float vein=(1.-smoothstep(0.,width,.5-cell))*min(.9,.08/width);
        float wave=r-.26-.25*sheen+(fore?.125:-.08)*sin(st.y*5.);
        float flash=exp(-34.*wave*wave);
        vec3 blue=mix(vec3(.124,.034,.54),vec3(.023,.098,.82),sheen);
        vec3 sky=mix(vec3(.085,.39,1.17),vec3(.06,1.3,1.63),sheen);
        vec3 col=mix(blue,sky,flash)*(.81+.19*cos(6.28318*cell));
        float silk=cos(ray*41.+r*8.);
        col*=1.+.11*silk*(1.-smoothstep(.04,.1,width));
        col=mix(ink,col,smoothstep(.03,.32,r));
        col=mix(col,ink,vein*smoothstep(.16,.44,r));
        float edge=(fore?.78:.77)-.31*cell*cell-.16*smoothstep(.46,.84,st.y);
        col=mix(col,ink,smoothstep(edge-.13,edge,r));
        float band=length(vec2((r-edge-.023)*1.55,cell*.19));
        col+=mix(blue,sky,.46)*.65*spot(.048,band);
        float bead=length(vec2(r-.899+.021*sin(7.*st.y),cell*.12));
        float size=fore?.015+.023*smoothstep(.21,.57,st.y):.023;
        float row=smoothstep(.08,.18,st.y)*(1.-smoothstep(.63,.8,st.y));
        col=mix(col,pearl,spot(size,bead)*row);
        if(!fore){
          vec2 eye=wing-vec2(22.,-37.);
          float d=length(eye-vec2(.8,1.9));
          vec3 amber=mix(vec3(1.45,.19,.024),vec3(1.62,.76,.21),smoothstep(-5.,2.,eye.y));
          col=mix(col,ink,spot(7.3,length(eye)));
          col=mix(col,amber,spot(5.6,length(eye)));
          col=mix(col,ink,spot(4.7,d));
          col=mix(col,sky,spot(2.2,d));
        }
        col+=pearl*smoothstep(.976,1.,st.x)*(.13+.32*cell);
        col*=mix(.78,1.12,sheen)*(1.+hour*.09);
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
        alpha=smoothstep(0.,.2,a)*(1.-a)*(.58+.32*cos(t));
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
  body.geometry.computeBoundingSphere();
  const wingRadius=body.geometry.boundingSphere?.radius ?? 0;
  body.name='The blue swallowtail';
  let inviting=false, departure=-1;
  const origin=new Vector3();

  function hit(x,y,w,h) {
    if(!inviting || !body.visible)return false;
    screen.copy(body.position).project(camera);
    const dx=(screen.x+1)*w/2-x,dy=(1-screen.y)*h/2-y;
    const size=Math.max(30,body.scale.x*wingRadius*h/(2*Math.tan(camera.fov*PI/360)*camera.position.distanceTo(body.position)));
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
    const phase=t*21.5+.32*sin(t*5.7);
    const beat=.34+.8*sin(phase)*(1-glide);
    const folded=.42+.24*cos(t*2.31);
    wing.uniforms.fold.value=folded+(beat-folded)*flying;
    wing.uniforms.flex.value=.17*cos(phase)*(1-glide)*flying;
    wing.uniforms.hour.value=hour;
    body.scale.setScalar((1.95-.82*landing)*Math.min(1,radius/1.4));
    body.rotation.set(-.75-.13*cos(2.33*t)+.22*landing,PI-yaw+.27*sin(2.1*t)+.33*landing,.19*cos(t*2.3)*flying,'YXZ');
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
