import { PLACES, SHORE, walkable } from './plan.js';

// Each landing has a clear line of sight to its lantern. The little quest
// belongs solely to this visit. It works even in an empty Garden.
export const LANTERNS = {
  lake: [1.27, 12.85], books: [19.65, 1.6], glass: [1.65, -19.65],
  tree: [-19.65, -1.55], lights: [-1.1, 20.6],
};
export const landmarks = Object.keys(LANTERNS);
export const reach = 3.25;
export function closest(player, list, range) {
  let found;
  for (const item of list) {
    const distance = Math.hypot(item.x - player.x, item.z - player.z);
    if (distance <= range) {
      range = distance;
      found = item;
    }
  }
  return found;
}

// A direct bearing to a far lantern can send the keeper into the lake.
// Follow the shorter arc around the bank until the path to it is clear.
export function bearing(player, target) {
  if (!target) return 0;
  const { x, z } = player;
  const dx = target.x - x, dz = target.z - z;
  const t = -(x * dx + z * dz) / (dx * dx + dz * dz || 1);
  const shore = SHORE + .68;
  if (t > 0 && t < 1 && Math.hypot(x + t * dx, z + t * dz) < shore) {
    const side = z * dx >= x * dz ? 1 : -1;
    return Math.atan2(-x, z) + side * Math.asin(Math.min(1, shore / Math.hypot(x, z)));
  }
  return Math.atan2(dx, -dz);
}

export function journey() {
  const lit = new Set();
  const player = { x: 0, z: 0, yaw: 0, angle: 0, height: 0, velocity: 0, speed: 0 };
  const posts = landmarks.map(key => ({ key, x: LANTERNS[key][0], z: LANTERNS[key][1] }));
  function arrive([x, , z], aim) {
    const yaw = Math.atan2(x - aim[0], z - aim[2]);
    Object.assign(player, { x, z, yaw, angle: yaw, height: 0, velocity: 0, speed: 0 });
  }
  function go(key) {
    const place = PLACES[key];
    arrive(place.eye, place.aim);
  }
  go('lake');
  function step(dt, keys) {
    const held = k => Number(keys.has(k));
    player.yaw += (held('left') - held('right')) * dt * 1.86;
    const forward = held('w') - held('s'), side = held('d') - held('a');
    const target = (forward || side) ? (held('shift') ? 7.8 : 4.45) : 0;
    player.speed += (target - player.speed) * (1 - Math.exp(-dt * 17));
    if (target) {
      const heading = player.yaw + Math.atan2(-side, forward);
      const delta = heading - player.angle;
      player.angle += Math.atan2(Math.sin(delta), Math.cos(delta)) * (1 - Math.exp(-dt * 16));
      // Slide along the shore, including on a low frame rate renderer.
      const n = Math.ceil(player.speed * dt / .09) || 1;
      const dx = -Math.sin(heading) * player.speed * dt / n;
      const dz = -Math.cos(heading) * player.speed * dt / n;
      for (let i = 0; i < n; i++) {
        if (walkable(player.x + dx, player.z)) player.x += dx;
        if (walkable(player.x, player.z + dz)) player.z += dz;
      }
    } else if (player.speed < .02) player.speed = 0;
    if (player.height || player.velocity) {
      player.height = Math.max(0, player.height + player.velocity * dt - 9 * dt * dt);
      player.velocity = player.height ? player.velocity - 18 * dt : 0;
    }
  }
  function next() {
    return closest(player, posts.filter(p => !lit.has(p.key)), Infinity);
  }
  function nearby() {
    return closest(player, posts.filter(p => !lit.has(p.key)), reach);
  }
  return {
    go, player, step, arrive, lit, next, nearby, posts,
    jump() { if (!player.height && !player.velocity) player.velocity = 5.9; },
    awaken() {
      const post = nearby();
      if (post) lit.add(post.key);
      return post;
    },
  };
}
