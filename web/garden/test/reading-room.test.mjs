import test from 'node:test';
import assert from 'node:assert/strict';
import { createAttachments } from '../src/garden/attachments.js';
import { wordRanges } from '../src/garden/match-marks.js';
import { openingLine, readingTime } from '../src/garden/prose.js';
import { leavePlace, placeIn, placeKey } from '../src/garden/reading-place.js';
import { walkSettings } from '../src/eden/settings.js';

const memory = content => ({ id:'a', recordId:'a', revision:1, kind:'memory', basis:'owner_statement', content });

test('search marks whole matched words in the original spelling and position', () => {
  const marked = (text, words) => wordRanges(text, words).map(([a, b]) => text.slice(a, b));
  assert.deepEqual(marked('Ferry. The FERRY left, but ferryman stayed.', ['ferry']), ['Ferry', 'FERRY']);
  assert.deepEqual(marked('İstanbul, then the pier', ['pier']), ['pier']);
  assert.deepEqual(marked('昨日は雨の港で待った。雨', ['雨']), ['雨', '雨']);
  assert.deepEqual(marked('Nothing here', []), []);
});

test('a flower caption quotes the story, not its labels, source details or a sensitive account', () => {
  const text = 'Place: North orchard\nTopic: Field guide\nWe counted eleven trees.\n\n## Details\n- When: March';
  assert.equal(openingLine(memory(text)), 'We counted eleven trees.');
  assert.equal(openingLine({ ...memory(text), privacy:{ visibility:'private', sensitivity:'sensitive' } }), '');
  assert.equal(openingLine(memory('Privacy: PRIVATE, SENSITIVE.\nA secret.')), '');
  assert.equal(openingLine(memory('{"format":"unrelated"}')), '');
  assert.equal(openingLine({ ...memory('A task.'), kind:'task' }), '');
  const talk = JSON.stringify({ format:'mother.selected-conversation.v1', originals:[
    { speaker:'assistant', text:'How was it?' }, { speaker:'user', text:'We missed the ferry.' }] });
  assert.equal(openingLine(memory(talk)), 'We missed the ferry.');
  const long = openingLine(memory('We sat on the pier and shared oranges. '.repeat(20)));
  assert.ok(long.length <= 150 && long.endsWith('oranges.'));
});

test('only longer stories carry a reading time, counted by characters in unspaced scripts', () => {
  assert.equal(readingTime('A short note.'), '');
  assert.equal(readingTime('word '.repeat(1100)), '5 min read');
  assert.equal(readingTime('雨'.repeat(1350)), '3 min read');
});

test('a place survives within a story, stays put at the top and clears at the end', () => {
  const key = placeKey(memory(''), 'owner');
  const page = scroll => ({ querySelectorAll: () => Array.from({ length:10 }, (_, i) => ({
    getBoundingClientRect: () => ({ top:i * 100 - scroll, bottom:i * 100 + 90 - scroll }),
  })) });
  const leave = scroll => leavePlace(key, page(scroll), 0, 300);
  leave(-20);
  assert.equal(placeIn(key), undefined);
  leave(420);
  assert.equal(placeIn(key), 4);
  leave(-20);
  assert.equal(placeIn(key), 4);
  leave(700);
  assert.equal(placeIn(key), undefined);
  assert.notEqual(key, placeKey({ ...memory(''), revision:2 }, 'owner'));
});

test('saved walk settings restore known values and ignore anything else', () => {
  const lights = ['Daylight', 'Moonrise'];
  const saved = { light:'Moonrise', pace:125, turn:80, tap:false, marks:true, reverse:true, named:false };
  assert.deepEqual(walkSettings(JSON.stringify(saved), lights), saved);
  assert.deepEqual(walkSettings(JSON.stringify({ light:'Noon', pace:900, turn:'80', tap:'yes', extra:1 }), lights), {});
  for (const text of ['', '{', 'null', '7']) assert.deepEqual(walkSettings(text, lights), {});
});

test('pictures open in view, while recordings and sensitive memories wait for a click', t => {
  const watched = [];
  const previous = globalThis.IntersectionObserver;
  globalThis.IntersectionObserver = class {
    observe(el) { watched.push(el.dataset.attachment); }
    disconnect() {}
  };
  t.after(() => { globalThis.IntersectionObserver = previous; });
  const root = { querySelectorAll: () => ['0', '1'].map(attachment => ({ dataset:{ attachment } })) };
  const reading = { ...memory(''), attachments:[{ mediaType:'image/png' }, { mediaType:'video/mp4' }] };
  const media = createAttachments();
  media.reveal(root, reading);
  assert.deepEqual(watched, ['0']);
  media.reveal(root, { ...reading, privacy:{ visibility:'private', sensitivity:'sensitive' } });
  assert.deepEqual(watched, ['0']);
  media.forget();
});
