import { Data3DTexture, LinearFilter, Mesh, Vector4 } from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';

export function decodeField(buffer) {
  if (buffer.byteLength<16) throw Error('Invalid Garden lighting volume');
  const header = new DataView(buffer);
  const n = header.getUint16(4,true), layers = header.getUint16(6,true);
  const step = header.getFloat32(8,true), base = header.getFloat32(12,true);
  const rgb = new Uint8Array(buffer,16);
  if (header.getUint32(0)!==0x47493031 || n<2 || !layers ||
      !Number.isFinite(step) || step<=0 || !Number.isFinite(base) || rgb.length !== n*n*layers*6*3)
    throw Error('Invalid Garden lighting volume');
  const rgba = new Uint8Array(n*n*layers*6*4);
  for (let i=0, j=0; i<rgb.length; i+=3, j+=4) {
    rgba[j]=rgb[i]; rgba[j+1]=rgb[i+1]; rgba[j+2]=rgb[i+2]; rgba[j+3]=255;
  }
  const volume = new Data3DTexture(rgba,n,n,layers*6);
  volume.minFilter = volume.magFilter = LinearFilter;
  volume.needsUpdate = true;
  return { volume, grid: new Vector4(n,layers,step,base) };
}

export async function decodeScene(bytes) {
  const {scene,parser} = await new GLTFLoader().parseAsync(bytes,'');
  const {json,associations}=parser;
  scene.traverse(mesh => {
    if (!(mesh instanceof Mesh)) return;
    const index = associations.get(mesh)?.nodes;
    if (index === undefined) throw Error('Missing Garden mesh association');
    const node = json.nodes[index];
    mesh.name = json.meshes[node.mesh].name;
    mesh.userData.surface = mesh.name.split('_')[0];
  });
  return scene;
}
