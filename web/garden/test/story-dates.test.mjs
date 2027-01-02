import assert from 'node:assert/strict';
import test from 'node:test';
import { storyDates, storyDays } from '../src/garden/story-dates.js';
import { buildCollection, preservation, timeline } from '../src/garden/collection-data.js';
import { chapterEventDate } from '../src/garden/chapters.js';
import { dateChoices } from '../src/garden/reader.js';
import { todayPages } from '../src/garden/today.js';

const memory = (content, extra = {}) => ({ id:'kiln', kind:'memory', basis:'owner_statement', status:'active', revision:1,
  title:'The kiln', content, createdAt:'2026-05-01T00:00:00Z', updatedAt:'2026-05-02T00:00:00Z', ...extra });
const values = (content, extra) => storyDates(memory(content, extra)).map(entry => entry.value);

test('dates are read as written, in order, with the precision the writer gave', () => {
  assert.deepEqual(values('We met on 14 March 2024. The kiln arrived in June 2025, and since 2023 we had saved for it.'),
    ['2024-03-14', '2025-06', '2023']);
  for (const [text, value] of [['On March 14th, 2024 it rained.', '2024-03-14'], ['Dated 2024-03-14.', '2024-03-14'],
    ['Feb. 2, 2024 was cold.', '2024-02-02'], ['Late 2022 was quiet.', '2022'], ['The summer of 2021.', '2021'],
    ['我们在2024年3月14日见面。', '2024-03-14'], ['2024年3月に会いました。', '2024-03'], ['2024年的春天', '2024']])
    assert.deepEqual(values(text), [value], text);
});

test('numbers, impossible days, links and plans are not dates in a story', () => {
  for (const text of ['We counted 2024 tiles.', 'In 2000% glaze.', 'From 2,024 bricks.', 'On 31 February 2024 nothing happened.',
    'See https://example.test/2024-03-14/kiln.', 'Version 2024-03-14-2.', 'By 2030 I want a studio.', 'In 2027 I will open one.',
    'On 3 June 2026 the show opens.', 'It rained in March.']) assert.deepEqual(values(text), [], text);
  assert.deepEqual(values('Finished on 3 May 2026.'), ['2026-05-03'], 'a writer can be a day ahead of UTC');
});

test('a reported period leads, and only the writer of an account can date it', () => {
  const details = 'I first saw it in 2019.\n\n## Details\n- When: 8 September 2023, 16:30';
  assert.deepEqual(values(details), ['2023-09-08', '2019']);
  assert.deepEqual(values('It was cold.', { title:'February 27–28, 2024 | The kiln' }), ['2024-02-27']);
  for (const extra of [{ basis:'model_inference' }, { kind:'checkpoint' }, { memorySpace:'working' }])
    assert.deepEqual(values(details, extra), []);
  assert.deepEqual(values(JSON.stringify({ format:'mother.selected-conversation.v1', originals:[{ speaker:'user', text:'In 2019.' }] })), []);
});

test('the timeline places a story by its written date without giving it an event date', () => {
  const dated = memory('We moved it in 2019.', { id:'dated', eventDate:{ value:'2024-08-01' } });
  const written = memory('It arrived in June 2025.', { id:'written' });
  const yearOnly = memory('In 2024 we saved for it.', { id:'year' });
  const undated = memory('It hummed.', { id:'undated' });
  const data = buildCollection([undated, yearOnly, dated, written]);
  const ids = filters => timeline(data, filters).map(entry => entry.record.id);
  assert.deepEqual(ids(), ['written', 'dated', 'year', 'undated']);
  assert.deepEqual(ids({ year:'2024' }), ['dated', 'year']);
  assert.deepEqual(ids({ year:'2019' }), []);
  assert.deepEqual(ids({ year:'unknown' }), ['undated']);
  assert.equal(data.entries.get('written').date, null);
  assert.equal(chapterEventDate(written), null);
  assert.equal(preservation(data).undated.length, 3);
});

test('settings suggest full days only, and never when an event date is already known', () => {
  const text = 'On 14 March 2024 it came. In June 2025 it broke. We rested on 1–3 July 2025.';
  assert.deepEqual(storyDays(memory(text)), ['2024-03-14']);
  const html = dateChoices(memory(text));
  assert.match(html, /data-story-date="2024-03-14" >14 Mar 2024</);
  assert.doesNotMatch(html, /2025|data-curate/);
  assert.match(dateChoices(memory(text), 'disabled'), /data-story-date="2024-03-14" disabled/);
  assert.equal(dateChoices(memory(text, { eventDate:{ value:'2020-01-01' } })), '');
  assert.equal(dateChoices(memory(text, { capturedEventDate:'2020-01-01' })), '');
  assert.equal(dateChoices(memory('It hummed.')), '');
});

test('Tend offers one tagging request for up to six memories and asks for review', () => {
  const sources = Array.from({ length:6 }, (_, i) => memory('It hummed.', { id:'kiln-' + i }));
  const card = { kind:'tags', title:'Memories without tags', reason:'9 memories here have no tags.', sources };
  const page = todayPages([card], { live:true });
  assert.match(page, /<h2>Tend<\/h2>[\s\S]*Memories without tags/);
  assert.match(page, /kiln-5 \(revision 1\)/);
  assert.match(page, /mother_list_tags[\s\S]*mother_tag_record[\s\S]*committed changes separately from pending review/);
  assert.doesNotMatch(page, /linked annotation/);
  assert.doesNotMatch(todayPages([card], { live:false }), /mother_tag_record/);
  assert.match(todayPages([{ ...card, kind:'tend', sources:sources.slice(0, 2) }], { live:true }), /linked annotation/);
  assert.doesNotMatch(todayPages([{ ...card, kind:'tend' }], { live:true }), /Review request/);
});
