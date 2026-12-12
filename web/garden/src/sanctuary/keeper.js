import * as T from 'three';
import { halos, TAU, vec } from './shapes.js';

const { sin, cos, PI } = Math;
const ink = 0x12203c, midnight = 0x123159, teal = 0x116783, sea = 0x21a8ae;
const gilt = 0xffbe48, brass = 0x9f512a, silk = 0xffedb5, fur = 0xffd690;
const scarlet = 0xf53428, wine = 0x982039, leather = 0x532c39;

// One indexed surface batch per moving joint. The two extra coordinates are
// cloth freedom (negative for the scarf) and light emitted through the glass.
function tailor() {
  const positions = [], colors = [], response = [], indices = [];
  const color = new T.Color();
  function surface(columns, rows, sample, wrap = true) {
    const base = positions.length / 3, stride = columns + (wrap ? 0 : 1);
    for (let j = 0; j <= rows; j++) {
      for (let i = 0; i < stride; i++) {
        const [x, y, z, tint, flex = 0, glow = 0] = sample(i / columns, j / rows, i, j);
        positions.push(x, y, z);
        color.set(tint);
        colors.push(color.r, color.g, color.b);
        response.push(flex, glow);
        if (!j || i === columns) continue;
        const a = base + (j - 1) * stride + i;
        const b = i + 1 === stride ? a + 1 - stride : a + 1;
        indices.push(a, b, b + stride, a, b + stride, a + stride);
      }
    }
  }
  // Cross sections are [height, half-width, half-depth, tint, x, z, light].
  function loft(rings, sides = 18) {
    surface(sides, rings.length - 1, (u, v, i, j) => {
      const [y, w, d, tint, x = 0, z = 0, glow = 0] = rings[j];
      return [x + w * sin(TAU * u), y, z + d * cos(TAU * u), tint, 0, glow];
    });
  }
  function oval(x, y, z, w, h, d, tint, sides = 12, light = 0) {
    surface(sides, Math.ceil(sides / 1.6), (u, v) => {
      const r = sin(v * PI);
      return [x + w * r * sin(TAU * u), y - h * cos(v * PI), z + d * r * cos(TAU * u), tint, 0, light];
    });
  }
  // Sweep a taper along a cord, whisker, fringe or tuft.
  function cord(points, radius, tint, segments = 12, sides = 6) {
    const curve = new T.CatmullRomCurve3(points.map(p => vec(...p)));
    const frames = curve.computeFrenetFrames(segments, false);
    const path = curve.getSpacedPoints(segments);
    surface(sides, segments, (u, v, i, j) => {
      const r = typeof radius === 'function' ? radius(v) : radius;
      const p = path[j].clone().addScaledVector(frames.normals[j], r * cos(TAU*u))
        .addScaledVector(frames.binormals[j], r * sin(TAU*u));
      return [p.x, p.y, p.z, tint];
    });
  }
  function sew(parent, material, name, x = 0, y = 0, z = 0) {
    const geo = new T.BufferGeometry();
    geo.setAttribute('position', new T.Float32BufferAttribute(positions, 3));
    geo.setAttribute('color', new T.Float32BufferAttribute(colors, 3));
    geo.setAttribute('response', new T.Float32BufferAttribute(response, 2));
    geo.setIndex(indices);
    geo.computeVertexNormals();
    const part = new T.Mesh(geo, material);
    part.name = name;
    part.position.set(x, y, z);
    parent.add(part);
    return part;
  }
  return { surface, loft, oval, cord, sew };
}

// A camera-side fill keeps the embroidered edges readable in moonlight.
// Deform the hem and its embroidery together so they never slide apart.
function velvet() {
  return new T.ShaderMaterial({
    side: T.DoubleSide, vertexColors: true,
    uniforms: {clock:{value:0}, stride:{value:0}, lamp:{value:vec()}},
    vertexShader: `
      attribute vec2 response;
      uniform float clock, stride;
      uniform vec3 lamp;
      varying vec3 pigment, n, viewPoint;
      varying vec2 shine;
      void main(){
        vec3 p=position;
        float f=response.x;
        if(f<0.){
          float wave=clock*3.6+f*7.;
          p.y-=f*(.063*sin(wave)+stride*.12);
          p.z-=f*(.052*cos(wave)+stride*.18);
          p.x+=.095*f*stride;
        }else if(f>0.){
          p.z+=f*(.022*sin(clock*2.7+p.x*8.)+.135*stride);
          p.x+=f*.024*sin(clock*3.+p.z*8.);
        }
        vec4 world=modelMatrix*vec4(p,1.);
        vec4 mv=viewMatrix*world;
        viewPoint=-mv.xyz;
        n=normalMatrix*normal;
        pigment=color;
        vec3 delta=lamp-world.xyz;
        shine=vec2(response.y,1./(1.+14.*dot(delta,delta)));
        gl_Position=projectionMatrix*mv;
      }`,
    fragmentShader: `
      varying vec3 pigment, n, viewPoint;
      varying vec2 shine;
      void main(){
        vec3 N=normalize(n)*(gl_FrontFacing?1.:-1.);
        float edge=pow(1.-clamp(dot(N,normalize(viewPoint)),0.,1.),3.);
        float diffuse=dot(N,vec3(-.46,.75,.46));
        vec3 light=mix(vec3(.4,.47,.68),vec3(1.28,1.15,1.),smoothstep(-.38,.84,diffuse));
        vec3 lit=pigment*light+edge*mix(vec3(.095,.4,.48),vec3(1.,.57,.18),smoothstep(-.5,.5,N.x));
        lit+=shine.y*vec3(1.,.38,.08)*(pigment+.09);
        gl_FragColor=vec4(mix(lit,pigment*1.55,shine.x),1.);
        #include <colorspace_fragment>
      }`,
  });
}

function mantle(c) {
  // Cutaway front, scalloped back, and bias folds which fan out at the hem.
  function panel(a, h, offset, tint) {
    const flare = 1-h;
    const fold = cos(10*a) * flare * flare;
    const width = .257 + .133*flare + .028*sin(PI*h) + .021*fold + offset;
    const depth = .164 + .105*flare + .022*fold + offset;
    const hem = .272 + .11*(1-cos(a)) - .024*fold;
    return [sin(a)*width, hem*flare + .913*h, cos(a)*depth+.083*flare, tint, flare*flare];
  }
  const bands = [[0,brass],[.014,silk],[.034,gilt],[.045,midnight],[.088,teal],
    [.097,gilt],[.106,midnight],[.19,midnight],[.37,0x124878],[.62,teal],[.83,sea],[1,midnight]];
  c.surface(80,bands.length-1,(u,v,i,j)=>panel((u-.5)*5.5,bands[j][0],0,bands[j][1]),false);
  for (const sign of [-1,1]) {
    c.surface(1,18,(u,v)=>panel(sign*(2.69+u*.062),v,.003,gilt),false);
    c.surface(1,18,(u,v)=>panel(sign*(1.73+u*.027),v,.003,sea),false);
  }
  // Embroider the moth directly onto the curved fabric in pattern space.
  function stitch(a,h,w,l,tint,offset=.008) {
    c.surface(2,14,(u,v)=>{
      const spread = sin(PI*v)**.76 * (u-.5)*2;
      return panel(a(v)+w*spread,h(v)+l*spread,offset,tint);
    },false);
  }
  for (let i=-8;i<=8;i++) {
    stitch(()=>i*.31,v=>.118+v*(i%2?.05:.083),.046,0,i%2?sea:gilt);
  }
  for (const s of [-1,1]) {
    c.surface(1,36,(u,v)=>{
      const a=v*PI;
      return panel(s*(.586+.031*u)*sin(a),.5+(.305+.016*u)*cos(a),.005,gilt);
    },false);
    stitch(v=>s*(.034+v*.505),v=>.5+.179*v,.081*s,-.085,gilt);
    stitch(v=>s*(.082+v*.335),v=>.515+.105*v,.038*s,-.042,silk,.014);
    stitch(v=>s*(.075+.32*v),v=>.49+.027*v,.022*s,-.047,gilt);
    stitch(v=>s*(.043+.274*v),v=>.493-.188*v,.101*s,.018,gilt);
    stitch(v=>s*(.093+.176*v),v=>.449-.1*v,.048*s,.02,sea,.016);
    stitch(v=>s*(.018+.124*v*v),v=>.548+.11*v,.014,0,silk);
    stitch(v=>s*.205,v=>.71+.048*v,.033,0,silk);
  }
  stitch(()=>0,v=>.352+v*.222,.059,0,silk,.018);
  stitch(()=>0,v=>.65+.222*v,.067,0,gilt,.014);
  stitch(()=>0,v=>.737+.048*v,.15,0,silk,.018);
  stitch(()=>0,v=>.162+.158*v,.043,0,silk,.014);
}

function scarf(c) {
  c.loft([[.832,.19,.154,wine],[.87,.271,.243,scarlet],[.899,.287,.25,0xff6935],
    [.925,.282,.251,wine],[.97,.288,.248,scarlet],[.997,.264,.236,0xff8752]],32);
  c.oval(-.235,.9,.162,.098,.076,.089,scarlet);
  for (const tail of [0,1]) {
    // A narrow selvedge, gold ribbon ends, and a shallow swallowtail cut.
    const edge = [0,.045,.085,.29,.58,.86,.915,.958,1];
    c.surface(edge.length-1,42,(u,t,i,j)=>{
      const r=edge[i]-.5;
      const v=t*(1-(.5-Math.abs(r))*.19*t**4);
      const wave=v*7+tail*1.3;
      const width=(.147-.033*tail)*(.77+.23*sin(PI*v));
      const x=-.232-(.71-.146*tail)*v+.028*cos(wave)+r*v*.049;
      const y=.896-(.32+.206*tail)*v+.082*sin(wave)+r*width*cos(wave*.46);
      const z=.177+(.516-.107*tail)*v+.057*sin(4*v)+r*width*sin(wave*.46);
      const tint = j===36 || j===38 || i===1 || i===7 ? gilt :
        i===0 || i===8 || tail ? 0xcb2334 : i===4 ? 0xff642c : scarlet;
      return [x,y,z,tint,-v];
    },false);
  }
}

function hood(c) {
  // The rim wraps around the face in the XY plane. Gather the crown into a
  // soft point at the nape and run twin seams from brow to the back clasp.
  const cut = [
    [-.255,.253,.203,midnight],[-.295,.274,.226,silk],[-.316,.29,.243,fur],
    [-.31,.305,.258,silk],[-.296,.311,.266,brass],[-.285,.318,.274,gilt],
    [-.264,.321,.279,silk],[-.254,.321,.277,midnight],[-.218,.33,.284,teal],
    [-.113,.361,.31,sea],[.004,.37,.322,0x189599],[.152,.335,.298,teal],
    [.246,.279,.251,0x145d7e],[.323,.181,.173,0x13547a],[.367,.084,.09,midnight],
    [.373,.005,.003,midnight],
  ];
  const dome=(a,j,offset,tint)=>{
    const [z,w,h,dye]=cut[j];
    const gather=.013*sin(a*7)*Math.max(0,1-j/10)+.012*cos(a*6)*Math.max(0,(j-9)/6);
    return [(w+offset)*sin(a), .19+(h+offset)*cos(a)-.066*Math.max(0,(j-10)/5)**2,
      z+gather-.048*cos(a)*Math.max(0,1-j/9)+offset,tint??dye];
  };
  c.surface(56,cut.length-1,(u,v,i,j)=>dome(u*TAU,j,0));
  for(const s of [-1,1]){
    c.surface(1,8,(u,v,i,j)=>dome(s*(.46+.021*u+.17*sin(v*PI)),7+j,.004,0x48b7b0),false);
    const chain = [.59,.66,.78,.94,1.22].map((a,i)=>dome(a*s,10+i,.01).slice(0,3));
    c.cord([...chain,[0,.163,.382]],.006,gilt,18);
    c.cord(chain.map(([x,y,z])=>[x*1.12,y-.028,z]).concat([[0,.163,.38]]),.004,0xdb973b,18);
    for (const [x,y,z] of chain.slice(2)) c.oval(x,y,z,.012,.017,.012,silk,8);
    c.cord([[s*.016,.218,.374],[s*.049,.236,.365],[s*.085,.283,.34]],t=>.013*sin(t*PI),gilt,9);
  }
  c.cord([[0,.219,.38],[0,.31,.342],[0,.423,.264]],t=>.018*sin(t*PI),silk,12);
  c.cord([[-.058,.312,.331],[0,.312,.34],[.058,.312,.331]],t=>.011*sin(t*PI),silk,8);
  c.oval(0,.157,.379,.037,.049,.015,gilt);
  c.oval(0,.157,.39,.023,.032,.014,sea);
  c.oval(-.006,.17,.401,.009,.008,.004,silk,8,.4);
  c.cord([[0,.13,.386],[0,.103,.384],[0,.073,.379]],t=>.015*sin(t*PI),silk,7);
  // A russet mask and two pale cheek fans frame the eyes.
  c.oval(0,.182,-.219,.279,.227,.144,0xe38541,28);
  for(const s of [-1,1]){
    c.oval(s*.103,.122,-.299,.135,.104,.066,fur,16);
    c.oval(s*.099,.095,-.325,.109,.073,.05,0xffefcb,16);
    for(let i=0;i<3;i++) c.cord([
      [s*.115,.126-i*.028,-.32],[s*(.189-.016*i),.13-i*.026,-.321],
      [s*(.269-.021*i),.18-i*.049,-.283]], t=>.038*(1-t**2),i===0?fur:silk,7);
    c.oval(s*.12,.202,-.339,.048,.062,.023,leather,16);
    c.oval(s*.12,.202,-.346,.041,.055,.023,ink,16);
    c.oval(s*.12,.179,-.366,.026,.015,.007,0xed9229,10);
    c.oval(s*.12-.011,.222,-.369,.013,.016,.005,0xffffff,10,1);
    c.oval(s*.12+.016,.19,-.37,.006,.006,.005,silk,8,1);
    c.cord([[s*.074,.274,-.343],[s*.11,.301,-.325],[s*.154,.307,-.305]],
      t=>.017*sin(t*PI),silk,9);
    c.oval(s*.169,.127,-.356,.038,.015,.009,0xf39163);
    c.cord([[0,.1,-.416],[s*.024,.085,-.413],[s*.046,.093,-.408]],.004,leather,9);
  }
  c.oval(0,.121,-.368,.086,.066,.046,silk,16);
  c.oval(0,.136,-.413,.033,.024,.018,ink);
  c.oval(-.009,.144,-.429,.009,.004,.004,0xdad5be);
  c.cord([[0,.254,-.352],[0,.317,-.336],[0,.383,-.285]],t=>.022*sin(PI*t),silk,9);
}

function ear(c,s) {
  // Sweep the ears up and out. Dark tips and stepped cream guard hairs
  // separate their silhouettes, even seen from the rear at a distance.
  const bands=[
    [0,.081,.075,brass],[.061,.107,.084,0xe78830],[.128,.101,.075,0xffb34d],
    [.202,.086,.061,fur],[.253,.067,.048,silk],[.266,.062,.047,leather],
    [.324,.039,.028,ink],[.397,0,0,0x51263d],
  ];
  function axis(y){return s*(.51*y-.033*sin(7*y));}
  c.loft(bands.map(([y,w,d,tint])=>[y,w,d,tint,axis(y),.073*sin(y*6)]));
  const inner=[[.045,.035],[.09,.079],[.16,.067],[.245,.038],[.344,0]];
  c.surface(8,inner.length-1,(u,v,i,j)=>{
    const [y,w]=inner[j];
    return [axis(y)+(u-.5)*w*2,y,.073*sin(y*6)-(.105-.221*y)+.014*(2*u-1)**2,
      i===0||i===8?fur:j===1?wine:0xef7862];
  },false);
  for(const face of [-1,1]) for(let i=0;i<3;i++){
    const x=s*(.003+i*.046);
    c.cord([[x,.047,face*.039],[x+s*.03,.115,.05+face*.052],
      [x+s*(.044+.019*i),.211-.026*i,.07+face*.063]],t=>.034*(1-t*t),i===0?fur:silk,7);
  }
  // One gilded ear cuff and a hanging seed.
  if(s===1){
    const ring=Array.from({length:15},(_,i)=>[.181+.04*cos(TAU*i/14),.14+.049*sin(TAU*i/14),.069]);
    c.cord(ring,.008,gilt,20);
    c.cord([[.194,.102,.069],[.194,.067,.069],[.194,.036,.069]],t=>.02*sin(t*PI),silk,8);
  }
}

function boot(c) {
  c.loft([[-.311,.07,.067,leather],[-.24,.076,.072,ink],
    [-.126,.086,.081,0x514577],[0,.092,.084,midnight]],12);
  c.loft([[-.44,.078,.11,ink,0,-.027],[-.433,.091,.139,ink,0,-.046],
    [-.404,.096,.141,brass,0,-.045],[-.399,.097,.14,gilt,0,-.043],
    [-.39,.098,.14,leather,0,-.043],[-.353,.094,.132,0x8d4434,0,-.037],
    [-.321,.082,.09,leather,0,-.01],[-.284,.086,.086,0x793838],
    [-.262,.099,.098,brass],[-.246,.104,.102,gilt],[-.24,.104,.102,silk],
    [-.228,.094,.09,fur],[-.226,.07,.066,brass]],16);
  for(const z of [-.092,.089])c.oval(0,-.298,z,.022,.027,.009,gilt,8);
}

function sleeve(c,s) {
  c.loft([[-.176,.077,.079,midnight,s*.209],[-.16,.089,.091,gilt,s*.198],
    [-.147,.097,.098,silk,s*.18],[-.122,.102,.104,midnight,s*.156],
    [-.061,.093,.102,teal,s*.088],[0,.086,.086,sea],[.045,.004,.004,teal]],14);
  c.oval(s*.235,-.195,0,.064,.064,.064,leather);
  c.oval(s*.235,-.198,-.04,.035,.035,.043,brass);
}

function lantern(c) {
  c.cord([[-.099,-.168,0],[-.079,-.054,0],[0,0,0],[.079,-.054,0],[.099,-.168,0]],.009,gilt,22);
  c.loft([[-.439,0,0,gilt],[-.409,.027,.027,brass],[-.388,.015,.015,gilt],
    [-.372,.078,.078,brass],[-.361,.104,.104,gilt],[-.345,.107,.107,silk],
    [-.335,.094,.094,brass],[-.326,.083,.083,0xff8e14,0,0,1],
    [-.228,.095,.095,0xffec71,0,0,1],[-.185,.087,.087,0xffffc4,0,0,1],
    [-.174,.096,.096,brass],[-.165,.119,.119,gilt],[-.155,.12,.12,silk],
    [-.143,.094,.094,brass],[-.113,.051,.051,0xb85b21],
    [-.09,.029,.029,gilt],[-.078,0,0,silk]],8);
  for(let i=0;i<8;i++){
    const a=TAU*i/8;
    const rail=(r,y)=>[sin(a)*r,y,cos(a)*r];
    c.cord([rail(.094,-.34),rail(.098,-.235),rail(.097,-.16)],.007,brass,6);
    c.cord([rail(.11,-.152),rail(.059,-.118),rail(.029,-.096)],.005,gilt,6);
    c.oval(...rail(.094,-.285),.013,.025,.013,gilt,8);
  }
}

function contactShadow() {
  const material = new T.ShaderMaterial({
    transparent:true, depthWrite:false, uniforms:{strength:{value:.65}},
    vertexShader:`
      varying vec2 offset;
      void main(){
        offset=uv*2.-1.;
        gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.);
      }`,
    fragmentShader:`
      varying vec2 offset;
      uniform float strength;
      void main(){
        float falloff=1.-smoothstep(0.,1.,dot(offset,offset));
        gl_FragColor=vec4(.022,.018,.061,strength*falloff*falloff);
      }`,
  });
  const mesh = new T.Mesh(new T.PlaneGeometry(1.28,1.03),material);
  mesh.name = 'Contact shadow';
  mesh.rotation.x = -PI/2;
  return mesh;
}

/** Feet at the origin, looking down -Z. The caller owns position and yaw. */
export function createKeeper() {
  const group = new T.Group(), body = new T.Group();
  const cloth = velvet(), shadow = contactShadow();
  group.name = 'Keeper of lanterns';
  group.add(body,shadow);
  function piece(parent,name,make,x,y,z) {
    const kit = tailor();
    make(kit);
    return kit.sew(parent,cloth,name,x,y,z);
  }
  piece(body,'Embroidered mantle', c=>{
    c.loft([[.316,.096,.09,ink],[.355,.211,.17,midnight],[.374,.227,.177,gilt],
      [.387,.219,.177,teal],[.527,.183,.156,teal],[.566,.192,.164,brass],
      [.62,.192,.165,leather],[.636,.183,.156,gilt],[.785,.23,.18,teal],
      [.862,.208,.161,sea],[.919,.15,.131,midnight]]);
    c.oval(0,.594,-.168,.046,.044,.018,gilt);
    c.oval(0,.595,-.178,.028,.027,.014,teal);
    mantle(c);
    scarf(c);
  });
  const head = piece(body,'Hood and mask',hood,0,.944,0);
  const limbs = [-1,1].map(s=>({
    s,
    ear:piece(head,'Tufted ear',c=>ear(c,s),s*.153,.322,-.074),
    foot:piece(group,'Travelling boot',boot,s*.113,.44,0),
    arm:piece(body,'Velvet sleeve',c=>sleeve(c,s),s*.255,.837,-.012),
  }));
  const lamp = piece(limbs[1].arm,'Heirloom lantern',lantern,.235,-.195,0);
  lamp.add(halos([[0,-.248,0,.92]],0xff9a16,.82));
  let phase = 0;
  function tick(time, speed, dt, reduced, jumpHeight = 0) {
    const t = reduced ? 0 : time;
    const pace = reduced ? 0 : T.MathUtils.clamp(speed,0,1);
    const air = T.MathUtils.smoothstep(jumpHeight,0,.6);
    phase = (phase + Math.min(dt,.1)*pace*12.8) % TAU;
    const step = pace*sin(phase);
    body.position.y = .008*sin(2.3*t) + pace*.027*cos(2*phase);
    body.rotation.set(-.075*pace, -.077*step, .033*step+.008*sin(1.7*t));
    head.rotation.set(.029*cos(2.3*t)+.06*pace,.095*sin(t*1.28)+.053*step,-.028*step);
    for(const {s,ear,foot,arm} of limbs){
      ear.rotation.z = s*(.045*sin(t*2.9+s) + .127*pace*cos(phase*2+s)
        + .195*Math.max(0,sin(1.84*t+s))**18);
      ear.rotation.x = .064*sin(3*t+s)+.23*pace;
      arm.rotation.x = -.78*step*s + .047*sin(2*t+s);
      arm.rotation.z = s*(.033*sin(t*1.8)+air*.62);
      // Opposite feet swing forward on alternate half-cycles. Contact follows
      // the heel/toe profile as the boot rolls over its leather sole.
      const angle = .43*s*step + air*(s*.42-.22);
      const roll = Math.abs(sin(angle));
      const sole = Math.max(.44*cos(angle)+roll*(angle>0 ? .083 : .137),
        .433*cos(angle)+roll*(angle>0 ? .093 : .185));
      foot.rotation.set(angle,-s*.077,0);
      foot.position.y = sole + .103*pace*Math.max(0,s*cos(phase))**2 + air*.09;
    }
    lamp.rotation.x = -.74*limbs[1].arm.rotation.x + .14*pace*cos(phase);
    lamp.rotation.z = .067*sin(2.65*t) - .84*limbs[1].arm.rotation.z;
    cloth.uniforms.clock.value = t;
    cloth.uniforms.stride.value = pace+.39*air;
    lamp.localToWorld(cloth.uniforms.lamp.value.set(0,-.25,0));
    shadow.position.y = .012-jumpHeight;
    shadow.material.uniforms.strength.value = .65-.35*air;
    shadow.scale.setScalar(1+.27*air);
  }
  tick(0,0,0,false);
  return {group,tick};
}
