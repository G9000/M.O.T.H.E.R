import { Mesh } from '@babylonjs/core/Meshes/mesh.js';
import { VertexData } from '@babylonjs/core/Meshes/mesh.vertexData.js';
import { ShaderMaterial } from '@babylonjs/core/Materials/shaderMaterial.js';
import { DynamicTexture } from '@babylonjs/core/Materials/Textures/dynamicTexture.js';
import { random, TAU } from './clay.js';
import { atmosphere } from './sun.js';

const { sin,cos,max,min } = Math;
const plus = (p,v,s=1) => [p[0]+v[0]*s,p[1]+v[1]*s,p[2]+v[2]*s];
const cross = (a,b) => [a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
const unit = p => {
  const d = Math.hypot(...p) || 1;
  return p.map(x=>x/d);
};

// The branching stems start at the base of each swatch. Their outermost
// shoots taper to individual flowers and seven-lobed Japanese maple leaves.
// One atlas covers the near sprays, the smaller leaves in the distance,
// cedar boughs and a soft shadow for the ground beneath the large trees.
function paint(scene) {
  if (typeof document==='undefined' && typeof OffscreenCanvas==='undefined') return null;
  const texture = new DynamicTexture('Shidare-zakura and maple',2048,scene,true);
  const g = texture.getContext(), rnd = random(10171);
  const choose = colors => colors[Math.floor(rnd()*colors.length)];
  function begin(n) {
    g.save();
    g.translate(n%4*512+12,Math.floor(n/4)*512+12);
    g.beginPath(); g.rect(0,0,488,488); g.clip();
  }
  function vein(x,y,u,v,width,color) {
    g.strokeStyle=color;
    g.lineWidth=width;
    g.beginPath(); g.moveTo(x,y); g.lineTo(u,v); g.stroke();
  }
  function dab(x,y,w,h,angle,c) {
    g.fillStyle=c;
    g.beginPath(); g.ellipse(x,y,w,h,angle,0,TAU); g.fill();
  }
  const pink = ['#964960','#b65c78','#dc8198','#faa4b9','#ffc7d1','#ffdce0','#fff0ee','#fffaf3'];
  const foliage = ['#182e26','#24462f','#35603b','#4e773b','#759141','#8ba744','#a8c34c','#c9d566'];
  function blossom(x,y,r,c) {
    const a = rnd()*TAU;
    const tilt = .39+rnd()*.61;
    for (let k=0;k<5;k++) {
      const b=a+k*TAU/5, u=x+cos(b)*r*.56, v=y+sin(b)*r*.56*tilt;
      const i=min(7,c+(v<y ? 1 : 0)+(rnd()<.5 ? 0 : 1));
      dab(u,v,r*.57,r*.409*tilt,b,pink[i]);
      if (r>8) dab(u+r*.18*cos(b),v+r*.18*sin(b)*tilt,r*.3,r*.14,b+.15,pink[min(7,i+1)]);
    }
    dab(x,y,r*.25,r*.2*tilt,0,'#d24e72');
    if (r>6) {
      for (let k=0;k<4;k++) {
        const b=a+k*1.57;
        dab(x+cos(b)*r*.23,y+sin(b)*r*.19*tilt,r*.061,r*.086,a,'#ffe1a6');
      }
    }
  }
  function maple(x,y,r,a,ink) {
    g.fillStyle=ink; g.beginPath(); g.moveTo(x,y);
    for (let k=-3;k<=3;k++) {
      const t=a+k*.58, d=r*(1-.142*Math.abs(k));
      g.lineTo(x+cos(t-.24)*d*.35,y+sin(t-.24)*d*.35);
      g.lineTo(x+cos(t-.23)*d*.55,y+sin(t-.23)*d*.55);
      g.lineTo(x+cos(t)*d,y+sin(t)*d);
      g.lineTo(x+cos(t+.19)*d*.57,y+sin(t+.19)*d*.57);
    }
    g.closePath(); g.fill();
    if (r>17) vein(x,y,x+cos(a)*r*.78,y+sin(a)*r*.78,.79,'#abc868');
  }
  for (let tile=0;tile<13;tile++) {
    begin(tile);
    const flowers = tile<3 || (tile>=8 && tile<=10);
    const close = tile<6, runs = close ? 16 : 25;
    const bend = (rnd()-.5)*120;
    const sprig = f => [244+bend*f*f+sin(7*f)*18,491-437*f];
    for (let n=0;n<runs;n++) {
      const f=n/runs, hand=n%2 ? -1 : 1;
      const [x,y]=sprig(f);
      vein(x,y,...sprig(f+1/runs),2+8*(1-f),'#65403b');
      const reach = (1.03-f)**.42*(.49+rnd()*.5);
      const tip = x+hand*reach*(hand>0 ? 419-x : x-69);
      const top = max(74+26*sin(n*3.41)**2,y-54-rnd()*121);
      const twig = t => [x+(tip-x)*t,y+(top-y)*t+sin(t*Math.PI)*17];
      const knots = close ? 6 : 10;
      const light = 1+Math.floor(rnd()*2.7+f*1.44);
      for (let j=0;j<knots;j++) {
        const t=j/knots, side=j%2 ? -1 : 1;
        const [u,v]=twig(t+1/knots);
        vein(...twig(t),u,v,1.2+(1-t)*2.8,'#693e38');
        const b=u+side*(7+rnd()*23), d=v-12-rnd()*17;
        vein(u,v,b,d,1.27,flowers ? '#883b4a' : '#5a6637');
        if (flowers) {
          const size = close ? 7+rnd()*10 : 4+rnd()*7;
          if (rnd()<.47) dab(u,v,4,11,side*.65,choose(['#76834a','#955445','#71834b']));
          for (let k=0;k<4;k++) {
            const a=rnd()*TAU, span=rnd()*size*1.59;
            const p=b+cos(a)*span, q=d+sin(a)*span;
            const tint=min(5,light+Math.floor(rnd()*3));
            if (rnd()<.14) dab(p,q,size*.29,size*.59,a,pink[tint-1]);
            else blossom(p,q,size*(.44+rnd()*.68),tint);
          }
        } else {
          for (let k=0;k<(close ? 4 : 5);k++) {
            const a=k*2.4+rnd()*.28, shade=min(7,light+Math.floor(rnd()*2)+(sin(a)<0 ? 1 : 0));
            const p=b+cos(a)*rnd()*17, q=d+sin(a)*rnd()*17;
            if (close) maple(p,q,12+rnd()*19,a,foliage[shade]);
            else dab(p,q,3+rnd()*5,5+rnd()*10,a,foliage[shade]);
          }
        }
      }
    }
    g.restore();
  }
  for (let tile=13;tile<=14;tile++) {
    begin(tile);
    const needles = ['#132927','#1b3530','#274e3f','#315440','#4c7050','#749359'];
    vein(244,510,254,27,8,'#423a2d');
    for (let n=0;n<79;n++) {
      const t=n/79, hand=n%2 ? -1 : 1;
      const x=244+10*t,y=465-411*t;
      const u=x+hand*(31+181*(1-t)**.58)*(.44+rnd()*.53), v=y-21-rnd()*27;
      const c=choose(needles);
      vein(x,y,u,v,6,c);
      for (let j=0;j<38;j++) {
        const b=x+(u-x)*j/38,d=y+(v-y)*j/38;
        const h=27+rnd()*36;
        dab(b,d,2+rnd()*5,h*.36,hand*.48,c);
        vein(b,d,b+hand*11,d-h*.71,2.2,choose(needles));
      }
    }
    g.restore();
  }
  begin(15);
  const shadow=g.createRadialGradient(244,244,0,244,244,242);
  shadow.addColorStop(0,'rgba(30,31,28,.84)');
  shadow.addColorStop(.52,'rgba(32,41,34,.5)');
  shadow.addColorStop(1,'rgba(39,41,34,0)');
  g.fillStyle=shadow; g.fillRect(0,0,488,488); g.restore();
  texture.update(false);
  return texture;
}

function leafMaterial(scene,texture,shadow=false) {
  const vertexSource = `
    precision highp float;
    ${atmosphere}
    attribute vec3 position;
    attribute vec2 uv;
    attribute vec4 color;
    uniform mat4 worldViewProjection;
    uniform float seconds;
    varying vec2 coord;
    varying vec3 light,point;
    void main() {
      coord=uv;
      point=position;
      float phase=dot(position,vec3(.79,.53,1.16));
      float wind=.59*sin(phase+seconds*1.69)+.23*sin(phase*.52+seconds*2.5);
      point+=color.a*vec3(wind,-.19*wind*wind,.41*cos(seconds*1.71+phase));
      light=color.rgb;
      #ifndef GROUND_SHADE
        float sun=patches(point);
        float rim=pow(max(0.,dot(normalize(point-eye),normalize(vec3(-.39,.33,-1.)))),12.);
        light*=mix(vec3(.63,.67,.80),vec3(1.14,1.07,.98),sun);
        light+=vec3(.11,.075,.036)*rim*sun;
      #endif
      gl_Position=worldViewProjection*vec4(point,1.);
    }`;
  const fragmentSource = `
    precision highp float;
    ${atmosphere}
    uniform sampler2D leaves;
    varying vec2 coord;
    varying vec3 light,point;
    void main() {
      vec4 ink=texture2D(leaves,coord);
      float d=distance(point,eye);
      float fog=.92*smoothstep(14.,63.,d);
      #ifdef GROUND_SHADE
        gl_FragColor=vec4(ink.rgb,ink.a*light.r*(1.-fog));
      #else
        if(ink.a < .39 || d < .26) discard;
        vec3 col=ink.rgb*light*(1.+.53*(1.-ink.a));
        gl_FragColor=vec4(mix(tint(col),mist(),fog),1.);
      #endif
    }`;
  const shader=new ShaderMaterial(shadow ? 'Tree shadows' : 'Morning light in the branches',
    scene,{vertexSource,fragmentSource},{
      attributes:['position','color','uv'],
      uniforms:['worldViewProjection','seconds','hour','eye'],
      samplers:['leaves'],
      needAlphaBlending:shadow,
      defines:shadow ? ['#define GROUND_SHADE'] : [],
    });
  shader.backFaceCulling=false;
  shader.disableDepthWrite=shadow;
  if (texture) shader.setTexture('leaves',texture);
  return shader;
}

function batch(wood=false) {
  const positions=[],indices=[],colors=[],normals=[],uvs=[];
  function finish(name,scene,material) {
    const mesh=new Mesh(name,scene), data=new VertexData();
    Object.assign(data,{positions,indices,colors},wood ? {normals} : {uvs});
    data.applyToMesh(mesh);
    mesh.material=material; mesh.isPickable=false;
    return mesh;
  }
  return {positions,indices,colors,normals,uvs,finish};
}

// Sweep uneven bark ridges along a cubic spine. Transport the previous
// section's axes instead of resetting the bark orientation at every bend.
function limb(buffer,knots,sides,rnd) {
  const {positions,indices,colors,normals}=buffer;
  const steps=sides>=12 ? 4 : sides>=7 ? 2 : 1;
  const ridges=Array.from({length:sides},()=>rnd());
  const end=knots.length-1;
  function spine(i) {
    const v=max(0,min(end,i/steps)), j=min(end-1,Math.floor(v)), t=v-j;
    const a=knots[max(0,j-1)], b=knots[j], c=knots[j+1], d=knots[min(end,j+2)];
    return b.map((x,k)=>x+.5*t*(c[k]-a[k]+t*(2*a[k]-5*x+4*c[k]-d[k]+
      t*(3*x-3*c[k]+d[k]-a[k]))));
  }
  let ref=[0,0,1];
  for (let i=0;i<=end*steps;i++) {
    const n=positions.length/3, p=spine(i);
    const axis=unit(plus(spine(i+.24),spine(i-.24),-1));
    if (Math.abs(axis[2])>.97 && !i) ref=[1,0,0];
    const u=unit(cross(ref,axis));
    ref=unit(cross(axis,u));
    for (let j=0;j<sides;j++) {
      const a=j*TAU/sides+.029*i;
      const normal=unit(plus(u.map(v=>v*cos(a)),ref,sin(a)));
      const ridge=ridges[j];
      const radius=max(.003,p[3])*(.89+.163*ridge+.045*sin(a*4+i*.33));
      positions.push(...plus(p,normal,radius));
      normals.push(...normal);
      const k=.67+ridge*.38+.13*rnd();
      colors.push(.338*k,.232*k,.187*k,1);
      if (i) {
        const l=n+j,r=n+(j+1)%sides;
        indices.push(l-sides,r-sides,l,r-sides,r,l);
      }
    }
  }
}

// Each spray fans out and curves from a real twig. The third dimension
// separates the tips from the stem as the viewer moves underneath.
function frond(buffer,tile,root,heading,width,length,roll,glow,rnd) {
  const {positions,indices,colors,uvs}=buffer;
  const f=unit(heading);
  const side=unit(cross(f,Math.abs(f[1])>.93 ? [0,0,1] : [0,1,0]));
  const v=unit(cross(f,side));
  const right=plus(side.map(x=>x*cos(roll)),v,sin(roll));
  const out=cross(right,f);
  const u0=(tile%4+.024)/4,v0=(Math.floor(tile/4)+.024)/4;
  const detail=tile<6, rows=detail ? 3 : 2;
  const bend=(rnd()-.41)*.43, flutter=detail ? .088 : .073;
  for (let j=0;j<=rows;j++) {
    const n=positions.length/3,t=j/rows;
    const point=plus(plus(root,f,length*t),out,bend*length*t*t);
    const sun=glow*(.66+.38*t);
    for (let k=-1;k<=1;k++) {
      const offset=k*width*(.31+.19*t);
      const p=plus(plus(point,right,offset),out,k*k*width*.09);
      positions.push(...p);
      uvs.push(u0+.119*(1+k),v0+.238*(1-t));
      colors.push(sun*(.98-.038*k),sun,sun*(1.045-.105*t),flutter*t*t);
      if (j && k<1) {
        const l=n+k+1;
        indices.push(l-3,l-2,l,l,l-2,l+1);
      }
    }
  }
}

function groundShade(buffer,x,z,w,d,opacity) {
  const {positions,indices,colors,uvs}=buffer;
  const j=positions.length/3;
  for (const [u,v] of [[0,0],[1,0],[1,1],[0,1]]) {
    positions.push(x+(u-.5)*w,.018,z+(v-.5)*d);
    colors.push(opacity,opacity,opacity,0);
    uvs.push(.756+.238*u,.756+.238*v);
  }
  indices.push(j,j+1,j+2,j,j+2,j+3);
}

export function canopy(scene,material) {
  const rnd=random(397238), pick = a => a[Math.floor(rnd()*a.length)];
  const texture=paint(scene);
  const leaves=leafMaterial(scene,texture), shade=leafMaterial(scene,texture,true);
  const wood=batch(true), near=batch(), distant=batch(), shadows=batch();
  const branch=(knots,sides=7)=>limb(wood,knots,sides,rnd);
  const shadow=(x,z,w,d,opacity)=>groundShade(shadows,x,z,w,d,opacity);
  function tuft(buffer,origin,r,cherry,light,detailed=false) {
    const n=detailed ? 10 : 6;
    for (let j=0;j<n;j++) {
      const a=j*2.39996+rnd()*.42;
      const rise=-.21+j/n*1.28;
      const tile=cherry ? pick([8,9,10]) : detailed ? pick([3,4,5,6]) : pick([6,7,11,12]);
      const direction=[cos(a),rise,sin(a)];
      const span=r*(.91+rnd()*.34);
      const energy=light*(.9+.16*rise-.115*cos(a)+.12*rnd());
      frond(buffer,tile,origin,direction,span*1.53,span,(rnd()-.5)*2.94,energy,rnd);
    }
  }
  function roots(x,z,r,count) {
    for (let j=0;j<count;j++) {
      const a=j*TAU/count;
      const offset=(radius,y,width)=>[x+r*cos(a)*radius,y*r,z+r*sin(a)*radius,width*r];
      branch([offset(.13,.81,.14),offset(.43,.17,.193),
        offset(.82,.046,.089),offset(1.39,-.029,.011)],8);
    }
  }

  function cherry(side) {
    // The two old cherries turn inwards over the pond, framing the
    // bridge with low, drooping twigs. Keep a window through the middle.
    const p=(x,y,z,r)=>[side*x,y+(side>0 ? .083*y : 0),z,r];
    const foot=p(5.6,-.05,7.6,.62), crotch=p(5.52,1.97,7.34,.338);
    const leader=p(5.84,3.11,7.09,.26), fork=p(5.42,4.33,6.81,.17);
    const tip=p(5.94,5.62,6.61,.045);
    branch([foot,p(5.81,.86,7.48,.427),crotch,leader,fork,tip],23);
    roots(foot[0],foot[2],1.1,8);
    // The path texture already includes contact shade at both trunks.
    shadow(foot[0]+.2,foot[2]+.64,6.9,3.86,.21);
    const boughs=[
      [crotch,p(4.77,2.82,6.88,.161),p(3.72,3.57,6.77,.097),p(2.56,4.15,5.81,.032)],
      [leader,p(5.12,3.51,6.08,.155),p(4.83,4.12,4.96,.087),p(3.34,4.42,4.23,.03)],
      [leader,p(6.43,3.46,5.73,.154),p(6.84,4.25,4.58,.094),p(6.3,4.6,3.32,.026)],
      [crotch,p(6.39,2.86,7.26,.167),p(7.84,3.37,7.32,.105),p(9.29,3.58,6.81,.036)],
      [leader,p(6.13,3.74,8.32,.168),p(7.04,4.09,9.1,.113),p(7.53,4.49,10.41,.031)],
      [leader,p(5.33,3.64,8.24,.154),p(4.44,4.36,8.84,.094),p(3.91,4.66,9.47,.027)],
      [fork,p(4.41,4.95,6.66,.123),p(3.38,5.39,6.47,.08),p(2.13,5.54,5.4,.026)],
      [fork,p(6.63,5.08,6.71,.112),p(7.41,5.45,6.08,.08),p(8.18,5.65,5.21,.021)],
    ];
    tuft(near,tip,2.24,true,1.13,true);
    for (const [index,[start,joint,bud,end]] of boughs.entries()) {
      const close=index<3;
      const apex=plus(end,[(rnd()-.5)*.34,(rnd()-.5)*.34,(rnd()-.5)*.5]);
      branch([[...start.slice(0,3),joint[3]*1.39],joint,bud,[...apex,.025]],13);
      tuft(near,apex,1.51,true,1.11,true);
      tuft(near,bud,1.21,true,.96);
      const heading=Math.atan2(end[2]-joint[2],end[0]-joint[0]);
      for (let k=0;k<5;k++) {
        const a=heading+(k%2 ? 1 : -1)*(.43+rnd()*.94);
        const root=k<2 ? joint : k===2 ? bud : apex;
        const len=.72+rnd()*.65;
        const spray=plus(root,[cos(a)*len,.24+rnd()*.49,sin(a)*len]);
        spray[0]=side*max(2.3,Math.abs(spray[0]));
        const elbow=plus(root,[cos(a)*len*.47,.24,sin(a)*len*.47]);
        branch([[...root.slice(0,3),k<3 ? .082 : .043],[...elbow,.04],[...spray,.012]],6);
        tuft(near,spray,.71+rnd()*.47,true,.97+rnd()*.23);
        const pendants=close ? 6 : 3;
        for (let j=0;j<pendants;j++) {
          const b=a+j*2.4, spread=.36+rnd()*.5;
          const anchor=plus(spray,[spread*cos(b),.14-rnd()*.46,spread*sin(b)]);
          anchor[0]=side*max(2.08,Math.abs(anchor[0]));
          const h=min(.59+rnd()*1.24,max(.46,anchor[1]-2.34));
          const down=[.24*cos(b),-1,.25*sin(b)];
          const roll=(rnd()-.5)*1.81;
          frond(near,pick([0,1,2]),anchor,down,.82+rnd()*.44,h,roll,1+rnd()*.19,rnd);
          if (close && j%2===1) {
            frond(near,pick([0,1]),anchor,[.41*cos(b),-.86,.61*sin(b)],
              .73,h*.88,roll+1.57,.95+rnd()*.24,rnd);
          }
        }
      }
    }
  }
  cherry(-1);
  cherry(1);

  function maple(x,z,height,width,flower=false) {
    const yaw=rnd()*TAU, dx=sin(yaw), dz=cos(yaw);
    const foot=[x,-.09,z,.067*height];
    const fork=[x+.18*dx,.33*height,z+.19*dz,.035*height];
    const middle=[x-.39*dx,.52*height,z-.46*dz,.027*height];
    const top=[x+.59*dx,.83*height,z+.68*dz,.016];
    branch([foot,[x-.21*dx,.17*height,z-.21*dz,.043*height],fork,middle,top],14);
    roots(x,z,height*.119,6);
    shadow(x,z,.32*height,.27*height,1);
    shadow(x+.42,z-.23,width*2.25,width*1.84,.55);
    tuft(near,top,width*.65,flower,1.21,true);
    for (let k=0;k<7;k++) {
      const a=k*2.4+yaw, r=width*(.39+.43*rnd());
      const rise=height*(.47+.29*k/7+rnd()*.157);
      const base=k<3 ? fork : middle;
      const joint=[x+cos(a)*r*.6,rise-.82,z+sin(a)*r*.6,.083];
      const tip=[x+cos(a)*r,rise,z+sin(a)*r,.018];
      branch([[...base.slice(0,3),.127],joint,tip],7);
      tuft(near,tip,width*(.37+rnd()*.22),flower,.88+.29*k/7,true);
      for (const d of [-.69,.67]) {
        const sprig=[x+cos(a+d)*r*.97,rise-.36+rnd()*.38,z+sin(a+d)*r*.93];
        branch([[...joint.slice(0,3),.062],[...sprig,.013]],5);
        tuft(near,sprig,width*.37,flower,.91+rnd()*.21);
      }
    }
  }
  // Set the second row well outside the elliptical lakeside walk.
  for (const tree of [
    [-11.64,9.6,8.2,4.4],[11.7,9.93,8.6,4.46],[-18.2,2.93,10.6,5.23],
    [18.82,.46,9.76,4.89],[-15.55,-7.1,8.94,4.78],[14.85,-7.63,8.46,4.4],
    [-9.78,-11.13,6.46,4.02,true],[10.57,-10.64,7.24,4.04,true],
    [-8.45,-14.2,9.69,4.39],[8.79,-15.48,9.6,4.27],
    [-6.93,15.7,8.69,4.38],[5.27,16.12,7.79,4.57],
  ]) {
    const [x,z,h,w,flowers]=tree;
    const scale=1/Math.hypot(x/23.83,z/17.85);
    maple(x*scale,z*scale,h*1.09,w*1.19,flowers);
  }

  // Beyond the garden, vary the treeline using overlapping layers of
  // cedar and deciduous trees, with lower crowns through the bridge vista.
  for (let j=0;j<66;j++) {
    const a=j*2.39996,r=25+rnd()*19;
    const x=sin(a)*r,z=cos(a)*r;
    const opening=z<0 && Math.abs(x)<8;
    const h=(9+rnd()*12)*(opening ? .44 : .93);
    const lean=(rnd()-.5)*2.64;
    const trunk=t=>[x+t*lean,h*t,z+sin(t*6)*.25];
    branch([[x,-.44,z,.57],[...trunk(.33),.35],[...trunk(.65),.18],[...trunk(.95),.032]],6);
    if (j%3===0) {
      for (let n=0;n<22;n++) {
        const t=n/22, b=n*2.4;
        const w=(.22-.179*t)*h;
        frond(distant,pick([13,14]),trunk(.22+.74*t),[sin(b),t-.3,cos(b)],
          w*1.37,w,(rnd()-.5)*1.45,.62+.43*t,rnd);
      }
    } else {
      for (let k=0;k<3;k++) {
        const b=a+2.4*k;
        const origin=trunk(.31+.12*k);
        const end=plus(trunk(.55+.11*k),[2.58*cos(b),0,2.58*sin(b)]);
        branch([[...origin,.183],[...end,.042]],5);
        tuft(distant,end,2.65+rnd()*2.58,false,.51+k*.146);
      }
      tuft(distant,trunk(.87),3.6+rnd()*2.71,false,.94);
    }
    tuft(distant,trunk(.137),3.16+rnd()*2,false,.61);
  }
  const meshes=[
    wood.finish('Twisted trunks',scene,material),
    near.finish('Weeping cherries and Japanese maples',scene,leaves),
    distant.finish('Forest beyond the pond',scene,leaves),
    shadows.finish('Shade beneath the boughs',scene,shade),
  ];
  function tick(seconds,hour=0) {
    leaves.setFloat('seconds',seconds);
    leaves.setFloat('hour',hour);
    if (scene.activeCamera) {
      leaves.setVector3('eye',scene.activeCamera.position);
      shade.setVector3('eye',scene.activeCamera.position);
    }
  }
  tick(0);
  return {
    tick,
    dispose() {
      for (const mesh of meshes) mesh.dispose();
      leaves.dispose();
      shade.dispose();
      texture?.dispose();
    },
  };
}
