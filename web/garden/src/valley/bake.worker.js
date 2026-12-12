import { bakeRows } from '../lib/bake.js';
import { paintFloor } from './floor.js';
import { configure, heightAt, paint } from './world.js';

self.onmessage = ({ data }) => {
  configure(data.world);
  if (data.job === 'ground') {
    const { extent, extentRes, centre } = data;
    const heights = new Float32Array(extentRes * extentRes);
    const map = new Uint8Array(extentRes * extentRes * 4);
    bakeRows({ heightAt, paint, extentMin: [centre[0] - extent / 2, centre[1] - extent / 2], texel: extent / extentRes, extentRes }, heights, map, 0, extentRes);
    self.postMessage({ heights, map }, [heights.buffer, map.buffer]);
  } else if (data.job === 'floor') {
    const pixels = paintFloor(data.size);
    self.postMessage({ pixels }, [pixels.buffer]);
  }
};
