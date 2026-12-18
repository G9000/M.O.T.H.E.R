import test from 'node:test';
import assert from 'node:assert/strict';
import { floorAt, PLACES, walker } from '../src/eden/navigation.js';
import { groundPoint, route } from '../src/eden/route.js';

const point = (x, z) => ({ x, z });
const start = point(0, 11.5);

function checkPath(from, to) {
  const path = route(from, to);
  assert.ok(path.length);
  assert.notDeepEqual(path[0], from);
  assert.deepEqual(path.at(-1), to);
  let a = from;
  for (const b of path) {
    const steps = Math.ceil(Math.hypot(b.x - a.x, b.z - a.z) / .005);
    assert.ok(steps > 0);
    for (let i = 0; i <= steps; i++) {
      const f = i / steps;
      const x = a.x + f * (b.x - a.x), z = a.z + f * (b.z - a.z);
      assert.notEqual(floorAt(x, z), null, `Invalid crossing at ${x}, ${z}`);
    }
    a = b;
  }
  return path;
}

test('clear walks take one straight leg and keep the exact destination', () => {
  assert.equal(checkPath(start, point(.3, -1.943)).length, 1);
  assert.equal(checkPath(point(-.84, -1), point(.95, 6)).length, 1);
  assert.equal(checkPath(point(-.36, 14), point(4.38, 12.84)).length, 1);
});

test('walks detour around the statue, urns, columns and borders', () => {
  for (const [a, b] of [
    [point(-12, 0), point(12, 0)],
    [point(5.25, 9), point(5.25, -9)],
    [point(0, 1), point(0, -5.22)],
    [point(-6.5, 7.6), point(0, 7.6)],
    [point(1.75, 1), point(1.75, 5)],
    [point(-.95, -1), point(-12, -3.5)],
  ]) {
    const path = checkPath(a, b);
    assert.ok(path.length > 1 && path.length <= 12);
  }
});

test('every place can be reached from the entrance without a jump', () => {
  const { p, go } = walker();
  for (const key of Object.keys(PLACES)) {
    go(key);
    checkPath(start, point(p.x, p.z));
  }
});

test('invalid or already reached destinations have no walking route', () => {
  for (const invalid of [null, {}, point(NaN, 1), point(4, 15.4), point(0, -3.35),
    point(1.56, 6.48), point(5.25, 7), point(-7.8, 0), start]) {
    assert.deepEqual(route(start, invalid), []);
    assert.deepEqual(route(invalid, start), []);
  }
});

function expectHit(actual, x, z) {
  assert.ok(actual && Math.hypot(actual.x - x, actual.z - z) < 1e-7,
    `Expected ${x}, ${z}, got ${JSON.stringify(actual)}`);
}

test('CSS rays respect vertical field of view, aspect, yaw and pitch', () => {
  const eye = { ...start, yaw: 0, pitch: 0 };
  expectHit(groundPoint(eye, .55, .75, Math.PI / 2, 2), .656, 8.22);
  expectHit(groundPoint({ ...eye, yaw: Math.PI / 2 }, .5, .75, Math.PI / 2, 2), 3.28, 11.5);
  expectHit(groundPoint({ ...eye, pitch: -Math.PI / 4 }, .5, .5, 1.04, 1.5), 0, 9.86);
});

test('ignore sky, planted borders, off-canvas input and invalid lenses', () => {
  const p = { x: 0, z: 11, yaw: 0, pitch: -Math.atan(1.64 / 14.35) };
  for (const args of [[.5, .5, 1, 1], [.5, .1, 1, 1], [1.1, .9, 1, 1],
    [.5, -.2, 1, 1], [.5, .7, NaN, 1], [.5, .7, 1, 0]]) {
    assert.equal(groundPoint(p, ...args), null);
  }
  assert.equal(groundPoint(null, .5, .5, 1, 1), null);
  assert.equal(groundPoint({ ...p, z: Infinity }, .5, .8, 1, 1), null);
});
