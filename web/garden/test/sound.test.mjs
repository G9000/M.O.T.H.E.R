import test from 'node:test';
import assert from 'node:assert/strict';
import { poolLevel, walkSound } from '../src/eden/sound.js';
import { features, TILE, viewpoint } from '../src/eden/trails.js';

function fixture(t, url = '/test-piano.mp3', webAudio = true) {
  const controller = new AbortController();
  t.after(() => controller.abort());
  const elements = {};
  const ui = name => elements[name] ??= new EventTarget();
  const song = Object.assign(ui('score'), {
    paused: true,
    hasAttribute() { return !!this.src; },
    removeAttribute() { this.src = ''; },
    load() { this.paused = true; },
    async play() { this.paused = false; },
    pause() { this.paused = true; },
  });
  ui('piano').toggleAttribute = (_, value) => { ui('piano').playing = value; };
  ui('pianoLevel').value = '65';
  ui('natureLevel').value = '25';
  const contexts = [];
  class AudioContext {
    constructor() { contexts.push(this); }
    async resume() { this.state = 'running'; }
    async suspend() { this.state = 'suspended'; }
    async close() { this.state = 'closed'; }
    createGain() {
      const gain = {
        setValueAtTime(v) { this.value = v; },
        setTargetAtTime(v) { this.value = v; },
      };
      this.gain = gain;
      return {gain, connect: dest => dest};
    }
    createMediaElementSource(element) {
      assert.equal(element, song);
      assert.ok(!this.attached);
      this.attached = true;
      return {connect: dest => dest};
    }
  }
  ui('nature').parentElement = {};
  const host = { AudioContext: webAudio ? AudioContext : undefined, document: new EventTarget() };
  const sound = walkSound(ui, controller.signal, url, [], host);
  const toggle = () => ui('piano').dispatchEvent(new Event('click'));
  const hide = hidden => {
    host.document.hidden = hidden;
    host.document.dispatchEvent(new Event('visibilitychange'));
  };
  return {ui, song, toggle, contexts, controller, sound, hide, host};
}

test('the walk starts silent, streams on demand, and releases the source on exit', t => {
  const {contexts, controller, toggle, hide, song, ui} = fixture(t);
  hide(true);
  hide(false);
  assert.equal(contexts.length, 0);
  assert.ok(!song.src);
  toggle();
  assert.equal(song.src, '/test-piano.mp3');
  assert.equal(song.paused, false);
  assert.equal(contexts[0].gain.value, .65);
  ui('pianoLevel').value = '0';
  ui('pianoLevel').dispatchEvent(new Event('input'));
  assert.equal(contexts[0].gain.value, 0);
  toggle();
  hide(true);
  hide(false);
  assert.equal(contexts[0].state, 'suspended');
  assert.equal(song.paused, true);
  toggle();
  assert.equal(contexts.length, 1);
  controller.abort();
  toggle();
  assert.equal(contexts[0].state, 'closed');
  assert.ok(!song.src && song.paused);
});

test('reading fades the music, and a quick return cancels the pending pause', t => {
  t.mock.timers.enable({apis: ['setTimeout']});
  const {sound, song, contexts, toggle, hide} = fixture(t);
  toggle();
  sound.reading(true);
  assert.equal(contexts[0].gain.value, 0);
  sound.reading(false);
  t.mock.timers.tick(300);
  assert.equal(song.paused, false);
  assert.equal(contexts[0].gain.value, .65);
  sound.reading(true);
  t.mock.timers.tick(300);
  assert.equal(song.paused, true);
  hide(true);
  sound.reading(false);
  assert.equal(song.paused, true);
  hide(false);
  assert.equal(song.paused, false);
  hide(true);
  assert.equal(contexts[0].state, 'suspended');
});

test('a rejected start is retryable and a stale rejection cannot stop a newer start', async t => {
  const {ui, song, toggle} = fixture(t);
  const play = song.play;
  song.play = () => Promise.reject(Error('blocked'));
  toggle();
  await Promise.resolve();
  assert.equal(ui('piano').playing, false);
  assert.equal(ui('soundError').hidden, false);
  assert.equal(song.src, '');
  const pending = Promise.withResolvers();
  song.play = () => pending.promise;
  toggle();
  toggle();
  song.play = play;
  toggle();
  pending.reject(Error('outdated'));
  await Promise.resolve();
  assert.equal(ui('soundError').hidden, true);
  assert.equal(song.paused, false);
  song.dispatchEvent(new Event('error'));
  assert.equal(ui('piano').playing, false);
  assert.equal(ui('soundError').hidden, false);
});

test('the piano still plays through the media element without Web Audio', t => {
  const {ui, song, sound, contexts, toggle, hide} = fixture(t, '/music.mp3', false);
  assert.equal(ui('nature').parentElement.hidden, true);
  assert.equal(ui('natureLevel').hidden, true);
  toggle();
  assert.equal(contexts.length, 0);
  assert.equal(song.paused, false);
  assert.equal(song.volume, .65);
  ui('pianoLevel').value = '0';
  ui('pianoLevel').dispatchEvent(new Event('input'));
  assert.equal(song.volume, 0);
  sound.reading(true);
  assert.equal(song.paused, true);
  sound.reading(false);
  assert.equal(song.paused, false);
  hide(true);
  assert.equal(song.paused, true);
  hide(false);
  assert.equal(song.paused, false);
  toggle();
  assert.equal(song.paused, true);
});

test('a failed start leaves the rest of the walk usable', t => {
  const {ui, host, toggle, song} = fixture(t);
  host.AudioContext = class { constructor() { throw Error('device unavailable'); } };
  toggle();
  assert.ok(!song.src && song.paused);
  assert.equal(ui('piano').playing, false);
  assert.equal(ui('soundError').hidden, false);
});

test('water falls silent before the tile edge and is audible at the lily pool', () => {
  const {x, z} = viewpoint(4);
  const pond = features(1, 3).pond;
  assert.equal(poolLevel(0, 0), 0);
  assert.equal(poolLevel(x, pond.z - TILE / 2), 0);
  assert.ok(poolLevel(x,z) > 0);
  assert.ok(poolLevel(x,z) < poolLevel(x, pond.z - pond.r));
});
