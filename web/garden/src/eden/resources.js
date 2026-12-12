import { InstancedMesh, Mesh, RepeatWrapping, SRGBColorSpace, TextureLoader } from 'three';
import { decodeField, decodeScene } from './model.js';
import geometry from './art/eden.glb.gz?url&inline';
import probes from './art/sky.bin.gz?url&inline';
import limestone from './art/limestone.webp?inline';
import marble from './art/marble.webp?inline';
import earth from './art/moss.webp?inline';
import wood from './art/bark.webp?inline';
import forest from './art/forest.webp?inline';
import leaf from './art/leaf.webp?inline';
import fern from './art/fern.webp?inline';
import grass from './art/grass.webp?inline';

// Only Vite's embedded build inputs enter this path. In particular, the
// portable sample disallows even fetch(data:...) via its connect-src policy.
async function unpack(url) {
  const text = atob(url.slice(url.indexOf(',')+1));
  const bytes = new Uint8Array(text.length);
  for (let i=0; i<text.length; i++) bytes[i] = text.charCodeAt(i);
  const stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip'));
  return new Response(stream).arrayBuffer();
}

export async function loadGarden() {
  const owned = new Set();
  const dispose = () => {
    for (const item of owned) item.dispose();
    owned.clear();
  };
  const loader = new TextureLoader();
  const textures = {};
  const maps = { Lime:limestone, Paving:marble, Earth:earth, Wood:wood,
    Leaf:leaf, Grass:grass, Fern:fern, Sky:forest };
  try {
    const images = Object.entries(maps).map(async ([name,url]) => {
      const map = await loader.loadAsync(url);
      map.colorSpace = SRGBColorSpace;
      map.flipY = !['Leaf','Grass','Fern'].includes(name);
      map.wrapS = map.wrapT = RepeatWrapping;
      map.anisotropy = 4;
      textures[name] = map;
      owned.add(map);
    });
    const [root, field] = await Promise.all([
      unpack(geometry).then(decodeScene),
      unpack(probes).then(decodeField),
      ...images,
    ]);
    textures.Marble = textures.Paving;
    owned.add(field.volume);
    root.traverse(mesh => {
      if (!(mesh instanceof Mesh)) return;
      owned.add(mesh.geometry);
      owned.add(mesh.material);
      if (mesh instanceof InstancedMesh) owned.add(mesh);
    });
    return { root, ...field, textures, dispose };
  } catch (error) {
    dispose();
    throw error;
  }
}
