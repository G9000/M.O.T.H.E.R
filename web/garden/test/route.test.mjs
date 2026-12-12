import test from 'node:test';
import assert from 'node:assert/strict';
import { floorAt, PLACES, walker } from '../src/pond/navigation.js';
import { groundPoint, route } from '../src/pond/route.js';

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
  assert.equal(checkPath(start, point(.3, -10.543)).length, 1);
  assert.equal(checkPath(point(-.84, -6), point(.95, 6)).length, 1);
  assert.equal(checkPath(point(-.36, 14), point(4.38, 12.84)).length, 1);
});

test('walks detour around water, benches, trunks and both rails', () => {
  for (const [a, b] of [
    [point(-16, 0), point(16, 0)],
    [point(10, 9), point(10, -9)],
    [point(8, 9), point(10, 9)],
    [point(-7, 7.6), point(-4, 7.6)],
    [point(1.059, 0), point(15.6, 0)],
    [point(-.95, -3), point(-17, -2.5)],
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
  for (const invalid of [null, {}, point(NaN, 1), point(0, 20), point(1.32, 0),
    point(9, 8.97), point(5.6, 7.6), point(-6, 0), start]) {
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
  expectHit(groundPoint(eye, .75, .75, Math.PI / 2, 2), 3.28, 8.22);
  expectHit(groundPoint({ ...eye, yaw: Math.PI / 2 }, .5, .75, Math.PI / 2, 2), 3.28, 11.5);
  expectHit(groundPoint({ ...eye, pitch: -Math.PI / 4 }, .5, .5, 1.04, 1.5), 0, 9.86);
});

test('the arch intercepts the ray before the far bank and raises the eye on deck', () => {
  const hit = groundPoint({ ...start, yaw: 0, pitch: -Math.atan(1.64 / 23) }, .5, .5, 1, 1);
  assert.ok(hit.z > 0 && hit.z < 6.5);
  assert.ok(Math.abs(floorAt(hit.x, hit.z) - 1.64 * (1 - (11.5 - hit.z) / 23)) < 1e-8);
  const eye = { x: 0, z: 0, yaw: 0, pitch: -Math.atan((2.56 - floorAt(0, -3)) / 3) };
  expectHit(groundPoint(eye, .5, .5, 1, 1), 0, -3);
  expectHit(groundPoint({ ...eye, yaw: Math.PI / 2, pitch: -Math.atan(1.64 / .6) },
    .5, .5, 1, 1), .6, 0);
});

test('ignore sky, water, off-canvas input, invalid lenses and rays over thirty metres', () => {
  const eye = { x: -16, z: 9, yaw: Math.PI / 2, pitch: -Math.atan(1.64 / 32) };
  assert.notEqual(floorAt(16, 9), null);
  assert.equal(groundPoint(eye, .5, .5, 1, 1), null);
  const p = { x: 4, z: 11, yaw: 0, pitch: -.2 };
  for (const args of [[.5, .5, 1, 1], [.5, .1, 1, 1], [1.1, .9, 1, 1],
    [.5, -.2, 1, 1], [.5, .7, NaN, 1], [.5, .7, 1, 0]]) {
    assert.equal(groundPoint(p, ...args), null);
  }
  assert.equal(groundPoint(null, .5, .5, 1, 1), null);
});
