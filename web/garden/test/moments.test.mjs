import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { rankMoments } from '../src/garden/moments.js';
import { variants } from '../src/garden/word-forms.js';

test('clues rank matching words, showing keepsakes only when requested', () => {
  const records = [
    {id: 'a', title: 'Presented without a script'},
    {id: 'b', title: 'Script notes'},
    {id: 'c', title: 'Presented without a script', keepsake: true},
    {id: 'd', title: 'Presented without a script', status: 'retracted'},
    {id: 'e', title: 'Presented without a script', sourceReview: {state: 'needs_review'}},
  ];
  const clue = 'Show me the day I presented without a script';
  assert.deepEqual(rankMoments(records, clue).map((h) => h.record.id), ['a', 'b']);
  assert.deepEqual(rankMoments(records, clue)[0].matched, ['presented', 'without', 'script']);
  assert.deepEqual(rankMoments(records, clue, true).map((h) => h.record.id), ['a', 'c', 'b']);
  assert.deepEqual(rankMoments(records, 'show me the day'), []);
});

test('offline and live clues share the same word forms', () => {
  const examples = JSON.parse(readFileSync(new URL('../../../contracts/word-forms.json', import.meta.url), 'utf8'));
  for (const [a, b] of examples.same) for (const [clue, text] of [[a, b], [b, a]])
    assert.deepEqual(rankMoments([{id:'x', title:text}], clue).map(h => [h.matched, h.exact]), [[[text], 0]], clue + ' in ' + text);
  for (const [a, b] of examples.separate) for (const [clue, text] of [[a, b], [b, a]])
    assert.deepEqual(rankMoments([{id:'x', title:text}], clue), [], clue + ' in ' + text);
  for (const [word, expected] of examples.variants) assert.deepEqual(variants(word), expected, word);
});

test('exact spellings lead, and unspaced clues match the parts they share with a story', () => {
  const records = [
    {id:'one', title:'The pier', content:'We kept a ticket.', updatedAt:'2026-01-02'},
    {id:'two', title:'A drawer', content:'It holds two tickets.', updatedAt:'2026-01-01'},
    {id:'zh', title:'外婆的花园', content:'我们在外婆的花园里种了一棵柠檬树。'},
    {id:'ja', title:'祖母の庭', content:'祖母の庭でレモンの木を植えました。'},
    {id:'th', title:'สวน', content:'เราปลูกต้นมะนาวในสวน'},
  ];
  const find = clue => rankMoments(records, clue).map(h => h.record.id);
  assert.deepEqual(find('tickets'), ['two', 'one']);
  assert.deepEqual(find('ticket'), ['one', 'two']);
  for (const clue of ['柠檬树', '外婆的花园里种了什么？']) assert.deepEqual(find(clue), ['zh'], clue);
  assert.deepEqual(find('レモンの木'), ['ja']);
  assert.deepEqual(find('ต้นมะนาว'), ['th']);
  assert.deepEqual(find('ต้นไม้'), []);
});
