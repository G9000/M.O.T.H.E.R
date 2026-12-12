import {
  BufferGeometry, DoubleSide, Float32BufferAttribute, Mesh, ShaderMaterial,
} from 'three';
import { irradiance, shadows } from './lighting.js';
import layout from './layout.json' with { type:'json' };

// A single draw for curled rose petals. Each one starts along a real
// archivolt, tumbles at a different rate and settles onto the flagstones.
export function petalFall(scene, uniforms) {
  const positions=[], seeds=[], indices=[];
  function petal(x,z,id) {
    const first=positions.length/3;
    for(let j=0;j<=4;j++) for(let i=0;i<=4;i++) {
      const u=i/2-1, v=j/4;
      positions.push(.024*u*(.14+.85*Math.sin(Math.PI*v**.72)),
        .009*(u*u+.36*Math.cos(5*v+id)),.052*(v-.5));
      seeds.push(x,z,id);
      if(i && j) {
        const a=first+j*5+i;
        indices.push(a-6,a-1,a,a-6,a,a-5);
      }
    }
  }
  for(let i=0;i<48;i++) {
    const s=Math.sin(2.39996*i);
    if(i<28)petal(s*7.94,layout.crossing+.54*Math.cos(i),i);
    else petal(layout.wings[i%2]+.4*Math.sin(i),1.6+s*5.18,i);
  }
  const geometry=new BufferGeometry();
  geometry.setAttribute('position',new Float32BufferAttribute(positions,3));
  geometry.setAttribute('seed',new Float32BufferAttribute(seeds,3));
  geometry.setIndex(indices);
  const material=new ShaderMaterial({
    name:'Rose petals', uniforms, side:DoubleSide,
    vertexShader:`
      attribute vec3 seed;
      uniform float seconds;
      varying vec3 point, blush;
      mat2 turn(float a){return mat2(cos(a),-sin(a),sin(a),cos(a));}
      void main() {
        float id=seed.z;
        float phase=fract(.618*id+seconds*(.057+.012*sin(id)));
        float h=max(0.,1.-phase*1.29);
        float t=phase*16.+mod(2.43*id,6.2831853);
        float flying=smoothstep(0.,.11,h);
        float size=smoothstep(0.,.04,phase)*(1.-smoothstep(.81,.98,phase));
        vec3 p=position*size*(.93+.27*cos(id));
        p.yz=turn(flying*(.44+1.38*sin(t*3.46)))*p.yz;
        p.xy=turn(flying*1.24*cos(t*2.86))*p.xy;
        p.xz=turn(id+t*1.5)*p.xz;
        vec2 shift=vec2(.45*sin(1.74*t),.61*cos(1.27*t))*(1.-h)*flying;
        p.xz+=seed.xy+shift+vec2(1.06,.57)*(1.-h);
        p.y+=.013+4.94*h+flying*.061*sin(4.52*t);
        point=p;
        blush=mix(vec3(.73,.153,.2),vec3(.99,.67,.69),.46+.31*sin(id)+position.z*7.);
        gl_Position=projectionMatrix*viewMatrix*vec4(p,1.);
      }`,
    fragmentShader:`
      varying vec3 point, blush;
      ${irradiance}
      ${shadows}
      void main() {
        vec3 n=normalize(cross(dFdx(point),dFdy(point)));
        vec3 light=ambient(point,n)+indirect*.16;
        light+=radiance*sunlightAt(point,n)*(.33+.64*abs(dot(n,sun)));
        gl_FragColor=vec4(blush*light,1.);
      }`,
  });
  const mesh=new Mesh(geometry,material);
  mesh.frustumCulled=false;
  mesh.name='Falling petals';
  scene.add(mesh);
  return {
    mesh,
    dispose(){mesh.removeFromParent(); geometry.dispose(); material.dispose();},
  };
}
