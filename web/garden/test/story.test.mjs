import assert from 'node:assert/strict';
import test from 'node:test';
import { story, storyText } from '../src/garden/story.js';
import { storyHtml } from '../src/garden/prose.js';
import { accountPreview, chapterEventDate, preservedText } from '../src/garden/chapters.js';
import { questionPassage } from '../src/garden/questions.js';

const memory = content => ({ kind:'memory', content, title:'A picnic', basis:'owner_statement' });

test('Ask shows the cited step and keeps summary, lead and step coordinates separate', () => {
  const step = '実験は成功した。';
  const passage = {source:'completed',completedIndex:2,startByte:0,endByte:Buffer.byteLength(step),
    text:step,truncated:false};
  const row = {kind:'checkpoint',excerpt:'Weekly lab notes.',passage,
    recallReason:{corroboration:{kind:'extractive_passage',source:'completed',completedIndex:2,
      startByte:0,endByte:passage.endByte}}};
  assert.equal(questionPassage(row),step);
  assert.equal(questionPassage({...row,passage:{...passage,completedIndex:1}}),row.excerpt);
  const mismatch = {source:'completed',completedIndex:1,startByte:0,text:'Another task.'};
  assert.equal(questionPassage({...row,passage:undefined,match:mismatch}),row.excerpt);
  assert.equal(questionPassage({...row,passage:{...passage,text:'実験',truncated:true}}),'実験…');
  const lead = {...row,leadOnly:'working_context',recallReason:{lexical:{completedIndex:2}}};
  assert.equal(questionPassage(lead),step);
  assert.equal(questionPassage({...lead,passage:{...passage,completedIndex:3}}),row.excerpt);
});
const block = '## Details\n- Source: A handwritten note\n- When: 29 February 2024';

test('Ask shows the supported passage in UTF-8 without slicing a character or guessing clipped text', () => {
  const prefix = 'Arrivée 🪴。';
  const quote = 'La biblioteca de Zoé está en Lima.';
  const excerpt = prefix + quote + '\n\n' + block;
  const startByte = Buffer.byteLength(prefix), endByte = startByte + Buffer.byteLength(quote);
  const corroboration = {source:'content', startByte, endByte, kind:'location'};
  const row = {excerpt,...memory(excerpt),recallReason:{corroboration}};
  assert.equal(questionPassage(row), quote);
  assert.equal(questionPassage({...row,leadOnly:'multiple_accounts'}), prefix + quote);
  for (const changed of [{startByte:startByte-1}, {endByte:startByte}, {source:'title'}, {startByte:-1}]) {
    assert.equal(questionPassage({...row,recallReason:{corroboration:{...corroboration,...changed}}}), prefix + quote);
  }
  assert.equal(questionPassage({...row,excerpt:prefix,truncated:true}), prefix+'…');
  const clipped = {...row,excerpt:prefix,truncated:true,passage:{source:'content',startByte,endByte,text:quote}};
  assert.equal(questionPassage(clipped), quote);
  assert.equal(questionPassage({...clipped,leadOnly:'meaning_only'}), prefix+'…');
  assert.equal(questionPassage({...clipped,passage:{...clipped.passage,startByte:0}}), prefix+'…');
});

test('short previews keep the story while original passages and calendar dates stay unchanged', () => {
  const content = 'We packed pears.\n\n## At the park\n\n- Two blankets\n- A basket\n\n' + block;
  const record = memory(content);
  const text = 'We packed pears.\n\nAt the park\n\n• Two blankets\n• A basket';
  assert.equal(storyText(story(record)),text);
  assert.equal(accountPreview(record),text);
  assert.equal(questionPassage({...record,excerpt:content}),text);
  assert.equal(preservedText(record),content);
  assert.equal(chapterEventDate(record),null);
  assert.equal(story(record).zone,'');
  assert.equal(story(record).source,'A handwritten note');
});

test('the details block is optional, order independent and conservative about incomplete text', () => {
  assert.equal(story(memory('Apples.\r\n\r\n## Details\r\n\r\n- When: Last summer')).when,'Last summer');
  for (const tail of ['- Extra: a note','- Source: a different note','- When:','This belongs in the account.']) {
    const record = memory('Oranges.\n\n' + block + '\n' + tail);
    assert.equal(story(record).text,record.content);
    assert.equal(story(record).when,'');
  }
  const clipped = {...memory('We sat by the river.\n\n' + block),truncated:true};
  assert.equal(story(clipped).source,'');
  assert.equal(story(clipped).text,clipped.content);
  assert.equal(story(memory(block)).text,block);
});

test('ambiguous source prose, private markings and unsupported syntax remain visible', () => {
  for (const content of ['Source: My notes. I sat down.', 'Source: Dr. Lee. The page was blank.\n\nMore.',
    'Source: HIGHLY PRIVATE\n\nMy notes.', 'Source: This is everything.', 'Source: Notes, Europe/London.',
    '[Open](https://example.test) and **literal**', '## Project\nA draft with no blank line']) {
    assert.equal(story(memory(content)).text,content);
    assert.equal(story(memory(content)).source,'');
  }
  const legacy = story(memory('Source: The notebook\n\nLook at the margin.'));
  assert.equal(legacy.source,'The notebook');
  assert.equal(legacy.text,'Look at the margin.');
  assert.equal(storyHtml(story(memory('> Alex: <img>\n> <a>'))),'<blockquote>Alex: &lt;img&gt;\n&lt;a&gt;</blockquote>');
});

test('selected words and matched evidence keep literal markers even when they look like formatting', () => {
  const content = 'Source: A postcard\n\n## Home\n\n> Mira: See you there.\n\n' + block;
  const record = memory(JSON.stringify({format:'mother.selected-conversation.v1',
    originals:[{speaker:'user', author:'Mira', text:content}]}));
  assert.ok(accountPreview(record).includes(content));
  assert.ok(questionPassage({...record, excerpt:record.content}).includes(content));
  assert.equal(questionPassage({...memory(content), excerpt:content, match:{startByte:12,text:'## Home'}}),'…## Home');
});

test('Ask distinguishes the suggested working step from an answer and can show a full matching chunk', () => {
  const row = {kind:'checkpoint',leadOnly:'meaning_only',excerpt:'Progress.',
    recallReason:{readerStep:1},passage:{source:'completed',completedIndex:1,text:'入力を確認した。'}};
  assert.equal(questionPassage(row),row.passage.text);
  assert.equal(questionPassage({...row,recallReason:{readerStep:0}}),row.excerpt);
  const match = {source:'title+newline+content+completed',text:'Progress.\nTest finished.',startByte:0};
  assert.equal(questionPassage({...row,passage:undefined,match}),match.text);
  assert.equal(questionPassage({...row,kind:'memory',match}),row.excerpt);
});
