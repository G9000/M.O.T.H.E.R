import test from 'node:test';
import assert from 'node:assert/strict';
import { floorAt, locationName, PLACES, statueView, walker } from '../src/eden/navigation.js';
import { route } from '../src/eden/route.js';
import { greeting, withinReach } from '../src/eden/statue.js';
import layout from '../src/eden/layout.json' with { type: 'json' };

test('one deliberate hold lights the pearl once, even when the release arrives between frames', () => {
  let count = 0;
  const g = greeting(() => count++);
  assert.ok(g.begin('e', 0));
  assert.equal(g.begin('e', 10), false);
  assert.equal(g.begin(12, 100), false);
  g.end(12, 300);
  assert.equal(g.frame(400).held, .5);
  assert.equal(g.frame(799).response, 1);
  assert.equal(count, 0);
  assert.deepEqual(g.frame(800), {held:0, response:0});
  assert.equal(g.begin(1, 801), false);
  assert.equal(g.frame(1950).response, .5);
  assert.equal(g.frame(3100).response, 1);
  g.end('e', 3200);
  assert.equal(count, 1);
  assert.ok(g.begin(0, 3400));
  g.end(0, 4200);
  assert.equal(g.frame(4210).held, 0);
  assert.equal(count, 2);
});

test('releasing early, dragging or leaving the court cancels a pending gesture', () => {
  const g = greeting(() => assert.fail('unexpected greeting'));
  g.begin(42, 50);
  g.end(42, 849);
  assert.deepEqual(g.frame(1000), {held:0, response:1});
  assert.ok(g.begin('e', 1200));
  assert.equal(g.frame(1199).held, 0);
  g.cancel();
  g.end('e', 3800);
  assert.deepEqual(g.frame(4000), {held:0, response:1});
});

test('the court is reachable from the entrance and all five beds in either orientation', () => {
  const {p, go} = walker();
  for (const aspect of [390/844, .75, 1, 1.6, 2.3]) {
    const view = statueView(aspect);
    go('court', aspect);
    assert.deepEqual(p, view);
    assert.equal(locationName(p), 'Statue court');
    assert.ok(withinReach(p, aspect));
    for (const key of ['start', ...Object.keys(PLACES)]) {
      go(key, aspect);
      assert.equal(withinReach(p, aspect), false);
      const target = {x:view.x, z:view.z};
      assert.deepEqual(route(p, target).at(-1), target, key);
    }
  }
});

test('the greeting requires a clear view from the front and the low feathers block walking', () => {
  const view = statueView(1.6);
  for (const patch of [{yaw:Math.PI}, {pitch:1.3}, {pitch:-1}, {z:-5, yaw:Math.PI}, {z:5}]) {
    assert.equal(withinReach({...view, ...patch}, 1.6), false);
  }
  const [x,z] = layout.statue;
  for (const side of [-1,1]) {
    assert.equal(floorAt(x+side*1.56, z-.5), null);
    assert.equal(floorAt(x+side*2.37, z-.5), 0);
  }
});
