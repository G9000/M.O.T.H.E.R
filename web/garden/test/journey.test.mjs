import test from 'node:test';
import assert from 'node:assert/strict';
import { journey, landmarks, bearing } from '../src/sanctuary/journey.js';
import { walkable } from '../src/sanctuary/plan.js';

const move = (q, keys, frames = 60) => {
  for (let i = 0; i < frames; i++) {
    q.step(1 / 60, new Set(keys));
    assert.ok(walkable(q.player.x, q.player.z));
  }
};

test('first light is in reach, each other destination has a playable approach, each light counts once', () => {
  const q = journey();
  assert.equal(q.awaken().key, 'lake');
  assert.equal(q.awaken(), undefined);
  for (const key of landmarks.slice(1)) {
    q.go(key);
    assert.equal(q.awaken(), undefined);
    move(q, ['w'], 36);
    assert.equal(q.awaken().key, key);
    assert.equal(q.awaken(), undefined);
  }
  assert.equal(q.lit.size, 5);
  assert.equal(q.next(), undefined);
  assert.equal(journey().lit.size, 0);
});

test('the compass can lead a walker from every lantern to every other without crossing water', () => {
  for (const from of landmarks) {
    for (const target of journey().posts) {
      if (from === target.key) continue;
      const q = journey();
      q.go(from);
      const distance = () => Math.hypot(target.x - q.player.x, target.z - q.player.z);
      for (let i = 0; i < 400 && distance() > 2; i++) {
        q.player.yaw = -bearing(q.player, target);
        move(q, ['w'], 3);
      }
      assert.ok(distance() <= 2, from + ' to ' + target.key);
    }
  }
});

test('sprinting, diagonal movement and jumping stay within the shore and perimeter', () => {
  const walk = journey(), sprint = journey(), diagonal = journey();
  move(walk, ['s']);
  move(sprint, ['s','shift']);
  move(diagonal, ['s','d']);
  assert.ok(sprint.player.z > walk.player.z);
  assert.ok(Math.abs(Math.hypot(diagonal.player.x, diagonal.player.z - 15) - (walk.player.z - 15)) < .001);
  sprint.jump();
  move(sprint, ['w'], 17);
  assert.ok(sprint.player.height > .8);
  const v = sprint.player.velocity;
  sprint.jump();
  assert.equal(sprint.player.velocity, v);
  move(sprint, ['w','shift'], 230);
  assert.equal(sprint.player.height, 0);
  assert.ok(sprint.player.z < 12.5);
  move(sprint, ['s','shift'], 390);
  assert.ok(sprint.player.z > 34.9);
});
