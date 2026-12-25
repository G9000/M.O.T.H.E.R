import { BufferAttribute, BufferGeometry, CanvasTexture, Mesh, SRGBColorSpace, Vector3 } from 'three';

// Two clean leaves in the bundled Shrub 01 map: x, y, width and height as fractions of the picture.
const cuttings=[[.200,.405,.275,.400],[.708,.390,.220,.385]];
// Where each leaf leaves the stem, its turn from the stem, and its length. x runs along the sprig.
const layout=[
  [.05,-1.05,.47],[.11,.98,.49],[.27,-.86,.52],[.34,.83,.50],[.48,-.66,.47],[.55,.61,.45],[.60,-.04,.41],
];

function sprig(image) {
  const canvas=document.createElement('canvas');
  const w=canvas.width=512,h=canvas.height=384;
  const g=canvas.getContext('2d');
  if(!g)throw Error('Cannot draw the Garden leaves');
  g.strokeStyle='#5d5a3a';
  g.lineWidth=5;
  g.beginPath();
  g.moveTo(0,h/2);
  g.quadraticCurveTo(w*.4,h*.54,w*.72,h/2);
  g.stroke();
  for(const [i,[at,turn,length]] of layout.entries()) {
    const [x,y,cw,ch]=cuttings[i%2];
    const L=length*h*.98,W=L*cw/ch;
    g.save();
    g.translate(at*w,h*(.5+.03*Math.sin(at*4)));
    g.rotate(turn+Math.PI/2);
    g.drawImage(image,x*image.width,y*image.height,cw*image.width,ch*image.height,-W/2,-L*.97,W,L);
    g.restore();
  }
  const map=new CanvasTexture(canvas);
  map.colorSpace=SRGBColorSpace;
  return map;
}

const LEAF=6;
/**
 * The crowns are modelled as loose six-sided leaves. Give each leaf a sprig of photographed ones,
 * on a quad with half the triangles. Leaves near the outside catch light like a rounded crown.
 * @param {BufferGeometry} source
 */
export function sprigs(source) {
  const {position,color}=source.attributes;
  const n=position.count/LEAF;
  const points=new Float32Array(n*12),normals=new Float32Array(n*12),uv=new Float32Array(n*8);
  const colors=new Float32Array(n*12),index=new Uint16Array(n*6);
  const at=k=>new Vector3().fromBufferAttribute(position,k);
  for(let i=0;i<n;i++) {
    const k=i*LEAF;
    const middle=at(k+1).lerp(at(k+5),.5);
    const along=at(k+3).sub(middle),across=at(k+5).sub(middle);
    const flat=new Vector3().crossVectors(along,across).normalize();
    const round=middle.clone().setY(middle.y+.2).normalize();
    if(flat.dot(round)<0)flat.negate();
    flat.lerp(round,.55).normalize();
    for(let j=0;j<4;j++) {
      const s=j>>1,t=j&1,v=i*4+j;
      middle.clone().addScaledVector(along,-.72+2.05*s).addScaledVector(across,-1.62+3.24*t).toArray(points,v*3);
      flat.toArray(normals,v*3);
      uv.set([s,t],v*2);
      colors.set([color.getX(k),color.getY(k),color.getZ(k)],v*3);
    }
    index.set([0,2,1,1,2,3].map(v=>i*4+v),i*6);
  }
  const geometry=new BufferGeometry();
  geometry.setAttribute('position',new BufferAttribute(points,3));
  geometry.setAttribute('normal',new BufferAttribute(normals,3));
  geometry.setAttribute('uv',new BufferAttribute(uv,2));
  geometry.setAttribute('color',new BufferAttribute(colors,3));
  geometry.setIndex(new BufferAttribute(index,1));
  return geometry;
}

// The meadow's blades are pairs of points from root to tip. Turf fills the gaps, so they can be slender.
function slim({position}) {
  for(let i=0;i<position.count;i+=2) {
    const a=new Vector3().fromBufferAttribute(position,i),b=new Vector3().fromBufferAttribute(position,i+1);
    const middle=a.clone().lerp(b,.5);
    position.setXYZ(i,...a.lerp(middle,.5).toArray());
    position.setXYZ(i+1,...b.lerp(middle,.5).toArray());
  }
  position.needsUpdate=true;
}

export function dressCanopy(garden) {
  /** @type {{dispose():void}[]} */
  const owned=[garden.textures.Canopy=sprig(garden.textures.Leaf.image)];
  garden.root.traverse(mesh=>{
    if(!(mesh instanceof Mesh))return;
    if(mesh.name==='Grove_Meadow')slim(mesh.geometry.attributes);
    if(!mesh.name.startsWith('Grove_Crown'))return;
    const source=mesh.geometry;
    owned.push(mesh.geometry=sprigs(source));
    source.dispose();
    mesh.userData.surface='Canopy';
  });
  return {dispose(){for(const item of owned)item.dispose();}};
}
