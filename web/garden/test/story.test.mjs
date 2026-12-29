import assert from 'node:assert/strict';
import test from 'node:test';
import { story, storyText } from '../src/garden/story.js';
import { storyHtml } from '../src/garden/prose.js';
import { accountPreview, chapterEventDate, preservedText } from '../src/garden/chapters.js';
import { questionPassage } from '../src/garden/questions.js';

const memory = content => ({ kind:'memory', content, title:'A picnic', basis:'owner_statement' });

test('Ask withholds checkpoint passages even when a completed step was cited', () => {
  const passage = {source:'completed',completedIndex:2,text:'Finished the test.'};
  const row = {kind:'checkpoint',excerpt:'Weekly lab notes.',passage,
    recallReason:{corroboration:{kind:'extractive_passage',source:'completed',completedIndex:2}}};
  assert.equal(questionPassage(row),'');
  assert.equal(questionPassage({...row,kind:'memory',memorySpace:'working'}),'');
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

test('two quotes follow question order without unrelated text between them', () => {
  const second = 'Le chat dort à Lyon.';
  const intro = '☀️ Avant. ', gap = ' An unrelated story. ';
  const first = 'El paraguas es azul.';
  const start = Buffer.byteLength(intro);
  const a = {questionPart:1,startByte:Buffer.byteLength(intro+second+gap),endByte:Buffer.byteLength(intro+second+gap+first)};
  const b = {questionPart:2,startByte:start,endByte:start+Buffer.byteLength(second)};
  const corroboration = {source:'content',kind:'multiple_properties',parts:[a,b],startByte:start,endByte:a.endByte};
  const row = {kind:'memory',excerpt:intro+second+gap+first,recallReason:{corroboration}};
  const expected = '1. '+first+'\n2. '+second;
  assert.equal(questionPassage(row),expected);
  const one = {...a,source:'content',text:first};
  const two = {...b,source:'content',text:second};
  const clipped = {...row,truncated:true,excerpt:intro+second,passages:[one]};
  assert.equal(questionPassage(clipped),expected);
  assert.equal(questionPassage({...clipped,excerpt:intro,passages:[one,two]}),expected);
  assert.equal(questionPassage({...clipped,passages:[{...one,text:'El par',truncated:true}]}),'1. El par…\n2. '+second);
  for (const bad of [{...one,source:'completed'}, {...one,questionPart:2}, {...one,endByte:5000}]) {
    assert.doesNotMatch(questionPassage({...clipped,passages:[bad]}),/azul/);
  }
  assert.doesNotMatch(questionPassage({...clipped,leadOnly:'meaning_only'}),/azul/);
  assert.equal(questionPassage({...clipped,memorySpace:'working'}),'');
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

test('headings separate adjacent blocks in the reader and plain text previews', () => {
  const content = 'We packed.\r\n## Supplies\r\n- Pears\r\n- Tea\r\n## Notes\r\n> Ari: Bring cups.';
  const record = memory(content);
  const preview = 'We packed.\n\nSupplies\n\n• Pears\n• Tea\n\nNotes\n\nAri: Bring cups.';
  assert.equal(storyHtml(story(record)), '<p>We packed.</p><h3>Supplies</h3><ul><li>Pears</li><li>Tea</li></ul>' +
    '<h3>Notes</h3><blockquote>Ari: Bring cups.</blockquote>');
  assert.equal(accountPreview(record),preview);
  assert.equal(questionPassage({...record,excerpt:content}),preview);
  assert.equal(preservedText(record),content);
});

test('only supported heading lines split prose and their text is escaped', () => {
  const text = 'An inline ## label\n##no space\n### Later\n  ## Indented';
  const note = story(memory('## <sun>\n## Rain & wind\n' + text));
  assert.equal(storyHtml(note),'<h3>&lt;sun&gt;</h3><h3>Rain &amp; wind</h3><p>' + text + '</p>');
});

test('a heading leaves authored line breaks in surrounding prose intact', () => {
  const content = '\nFirst verse.\nSecond line.\n\n## Ending\nLast verse.\nFinal line.\n';
  assert.equal(storyHtml(story(memory(content))),
    '<p>\nFirst verse.\nSecond line.</p><h3>Ending</h3><p>Last verse.\nFinal line.\n</p>');
  assert.equal(storyHtml(story(memory('## Ending\n'))),'<h3>Ending</h3>');
  assert.equal(storyHtml(story(memory('\n## Start\nFirst line.'))),'<h3>Start</h3><p>First line.</p>');
});

test('heading examples inside a code fence stay literal', () => {
  const example = '```md\n## Example\nText.\n```';
  const note = story(memory(example + '\n## Back outside\nMore text.'));
  assert.equal(storyHtml(note),'<p>' + example + '</p><h3>Back outside</h3><p>More text.</p>');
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

test('Ask excludes working steps and matching chunks from legacy results', () => {
  const row = {kind:'checkpoint',leadOnly:'meaning_only',excerpt:'Progress.',
    recallReason:{readerStep:1},passage:{source:'completed',completedIndex:1,text:'入力を確認した。'}};
  assert.equal(questionPassage(row),'');
  assert.equal(questionPassage({...row,recallReason:{readerStep:0}}),'');
  const match = {source:'title+newline+content+completed',text:'Progress.\nTest finished.',startByte:0};
  assert.equal(questionPassage({...row,passage:undefined,match}),'');
  assert.equal(questionPassage({...row,kind:'memory',match}),row.excerpt);
});
