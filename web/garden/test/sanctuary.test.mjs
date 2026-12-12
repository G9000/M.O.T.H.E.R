import test from 'node:test';
import assert from 'node:assert/strict';
import * as T from 'three';
import { demoSnapshot } from '../src/garden/demo.js';
import { gardenAppearance } from '../src/garden/seed.js';
import { BATCH, beds, eventOn, filtered, locationOf, PLACES, walkable } from '../src/sanctuary/plan.js';
import { specimens, pointerHit } from '../src/sanctuary/specimens.js';
import { buildings } from '../src/sanctuary/buildings.js';
import { atmosphere, lake, LIGHTS } from '../src/sanctuary/light.js';
import { lawn, grove, SEASONS } from '../src/sanctuary/grove.js';
import { disposeTree } from '../src/sanctuary/shapes.js';

test('landmarks distinguish explicit pin, saved reflection, work, and keepsake', () => {
  const memory = { kind: 'memory', area: 'personal' };
  assert.equal(locationOf(memory), 'glass');
  assert.equal(locationOf({ ...memory, area: 'work' }), 'books');
  assert.equal(locationOf({ ...memory, basis: 'model_inference' }), 'lake');
  assert.equal(locationOf({ ...memory, keepsake: true }), 'tree');
  assert.equal(locationOf({ ...memory, pinned: {} }), 'lights');
  for (const { eye: [x, , z] } of Object.values(PLACES)) assert.ok(walkable(x, z));
  assert.equal(walkable(0, 0), false);
  assert.equal(walkable(-25, 0), false);
  assert.equal(walkable(0, -27), false);
  assert.equal(walkable(26, 0), false);
  assert.equal(walkable(46, 0), false);
});

test('event and recorded month stay distinct and a changed filter does not mutate records', () => {
  const records = [
    { id: 'a', kind: 'memory', eventDate: { value: '2020-11-12' }, createdAt: '2026-12-04', pinned: {} },
    { id: 'b', kind: 'decision', createdAt: '2026-12-05' },
    { id: 'c', kind: 'memory', capturedEventDate: '2018-09-18', createdAt: '2026-12-02' },
  ];
  assert.equal(eventOn(records[2]), '2018-09-18');
  assert.deepEqual(filtered(records, { date: '2020-11' }).map(r => r.id), ['a']);
  assert.deepEqual(filtered(records, { date: '2026-12', basis: 'recorded' }).map(r => r.id), ['b', 'a', 'c']);
  assert.deepEqual(filtered(records, { pinned: true, kind: 'memory' }).map(r => r.id), ['a']);
  assert.deepEqual(filtered(records, { place: 'books', date: 'undated' }).map(r => r.id), ['b']);
  assert.deepEqual(records.map(r => r.id), ['a', 'b', 'c']);
});

test('even a whole bed of one kind has distinct, accessible stops and bounded draw calls', () => {
  const { records } = demoSnapshot(2000);
  for (const attrs of [{ kind: 'memory' }, { kind: 'task' }, { kind: 'artifact' }, { basis: 'model_inference' }, { pinned: {} }]) {
    const entries = beds(records.map(({ id }) => ({ id, ...attrs })));
    assert.equal(entries.length, BATCH);
    assert.equal(new Set(entries.map(({ x, z }) => [x, z].join(','))).size, BATCH);
    for (const { eye: [x, , z] } of entries) assert.ok(walkable(x, z));
  }
  const { group, stops } = specimens(records);
  assert.ok(group.children.length < 10);
  const picked = stops[0];
  assert.deepEqual(picked.appearance, gardenAppearance(picked.record.id));
  const camera = new T.PerspectiveCamera(56, 1.5, .05, 228);
  camera.position.set(...picked.eye);
  camera.lookAt(picked.center);
  camera.updateMatrixWorld();
  assert.equal(pointerHit(stops, camera, 300, 200, 600, 400), picked);
  assert.equal(pointerHit([], camera, 300, 200, 600, 400), null);
  disposeTree(group);
});

test('scenery is finite through each season and all shared resources are released', () => {
  const scene = new T.Scene(), ground = lawn();
  buildings(scene);
  scene.add(ground);
  const light = atmosphere(scene);
  for (const t of LIGHTS) light(t);
  const water = lake(scene, ground);
  for (const season of SEASONS) {
    const plants = grove(ground, season);
    scene.add(plants);
    let draws = 0, released = 0;
    scene.traverse(o => {
      if (!o.geometry) return;
      draws++;
      if (o.isInstancedMesh) assert.ok(Number.isFinite(o.boundingSphere.radius));
    });
    assert.ok(draws < 50);
    plants.traverse(o => o.geometry?.addEventListener('dispose', () => released++));
    disposeTree(plants);
    assert.equal(released, plants.children.length);
    assert.equal(plants.parent, null);
  }
  water.dispose();
  disposeTree(scene);
})
