import test from 'node:test';
import assert from 'node:assert/strict';
import { createReader, fromSnapshot } from '../src/garden/reader.js';

const heading = 'HIGHLY PRIVATE, RETROSPECTIVE ASSISTANT REFLECTION, WRITTEN 2026-01-01.';
const base = {
  id: 'letter', title: 'Witness | The workshop', kind: 'memory', status: 'active',
  actor: 'Finch', basis: 'model_inference', revision: 1, updatedAt: '2026-01-01',
};

async function open(t, record, linked = [], overrides = {}) {
  const records = [record, ...linked];
  const reading = { ...fromSnapshot(record, records), partial: false, curation: { editable: true }, ...overrides };
  const previous = globalThis.document;
  globalThis.document = {};
  t.after(() => { globalThis.document = previous; });
  const handlers = {};
  const root = {
    hidden: true, setAttribute() {}, addEventListener(name, fn) { handlers[name] = fn; },
    querySelector() { return { focus() {} }; },
  };
  createReader(root, {
    fetchReading: async () => reading,
    snapshotOf: id => records.find(s => s.id === id), all: () => records, order: () => [record.id],
  }).open(record.id, null);
  await new Promise(resolve => setImmediate(resolve));
  return {
    html: () => root.innerHTML,
    pick: lens => handlers.click({ target: { closest: () => ({ dataset: { lens } }) } }),
  };
}

test('reading headings use plain text and the archive keeps the complete title', async t => {
  const view = await open(t, { ...base, title: 'Witness | A & B <雨>', content: 'A test.' });
  assert.match(view.html(), /<h2[^>]*>A &amp; B &lt;雨&gt;<\/h2>/);
  view.pick('archive');
  assert.match(view.html(), /<h2[^>]*>Witness \| A &amp; B &lt;雨&gt;<\/h2>/);
});

test('a dense reflection keeps every sentence, its visible privacy label and its original version', async t => {
  const body = 'You told me you stayed until the last lantern was lit. '.repeat(10) + 'I may be mistaken.';
  const content = heading + ' ' + body;
  const view = await open(t, { ...base, content, keepsake: true, references: ['missing'] });
  const [page, source] = view.html().split('<details class="roriginal">');
  assert.match(page, /<h2[^>]*>The workshop<\/h2>/);
  assert.match(page, /Highly private/);
  assert.match(page, /A reflection by Finch/);
  assert.match(page, /Review status unavailable/);
  assert.match(page, /Memory · Keepsake/);
  assert.match(page, /<details class="rcuration"\s*>/);
  assert.doesNotMatch(page, /RETROSPECTIVE/);
  const paragraphs = page.match(/class="rtext rletter">([\s\S]+?)<\/div>/)[1].split('</p><p>');
  assert.ok(paragraphs.length > 1);
  assert.equal(paragraphs.join('').slice(3, -4), body);
  assert.ok(source.includes(content));
  assert.match(source, /a record not in this garden view/);
  view.pick('archive');
  assert.match(view.html(), /Witness \| The workshop/);
  assert.match(view.html(), /Record ID/);
});

test('authored breaks and evidence stay distinct across linked reflections and owner accounts', async t => {
  const owner = { ...base, id: 'owner', basis: 'owner_statement', content: heading + ' Her account.' };
  const linked = { ...base, references: [owner.id], truncated: true,
    sources: [{ label: '<img>', uri: 'https://example.org' }],
    content: 'A line.\nAnother line.\r\n\r\n<script> & a note.' };
  const view = await open(t, owner, [linked]);
  assert.match(view.html(), /A linked reflection by Finch/);
  assert.match(view.html(), /<p>A line\.\nAnother line\.<\/p><p>&lt;script&gt; &amp; a note\.<\/p>/);
  assert.match(view.html(), /Original excerpt/);
  assert.doesNotMatch(view.html(), /<script>|<img>|rprivate/);
  view.pick('owner');
  assert.match(view.html(), /Paraphrased from your conversation/);
  assert.ok(view.html().includes(owner.content));
  assert.doesNotMatch(view.html(), /rletter|A linked reflection/);
});

test('partial reflections keep warnings visible and cannot be curated', async t => {
  const view = await open(t, { ...base, truncated: true, content: 'HIGHLY PRIVATE, other wording.',
    sourceReview: { state: 'needs_review' } }, [], { partial: true });
  assert.match(view.html(), /Source review needed/);
  assert.match(view.html(), /Only the beginning/);
  assert.match(view.html(), /<p>HIGHLY PRIVATE, other wording\.<\/p>/);
  assert.doesNotMatch(view.html(), /data-curate/);
});

test('a dense saved account has reading breaks, a quiet title, attribution and an exact original', async t => {
  const title = 'Owner history | Waiting for the ferry';
  const content = 'We shared two oranges while the boats came in. '.repeat(14) + 'I saved the ticket.';
  const view = await open(t, { ...base, title, basis:'owner_statement', content });
  assert.match(view.html(),/<h2[^>]*>Waiting for the ferry<\/h2>/);
  assert.doesNotMatch(view.html(),/Owner history|Unclassified · Memory/);
  assert.match(view.html(),/Private<.*Unclassified/);
  assert.match(view.html(),/Paraphrased from your conversation · Recorded by Finch/);
  const body = view.html().match(/class="rtext raccount">([\s\S]+?)<\/div>/)[1];
  assert.match(body,/<\/p><p>/);
  assert.equal(body.replace(/<\/?p>/g,''),content);
  view.pick('archive');
  assert.ok(view.html().includes(title));
  assert.ok(view.html().includes(content));
});


test('an expired live reading replaces the cached preview with a fresh link prompt', async t => {
  const view = await open(t, {...base,content:'Cached personal passage.'}, [], {expired:true});
  assert.match(view.html(), /fresh Garden link/);
  assert.doesNotMatch(view.html(), /Cached personal passage|The workshop/);
});

test('the reader refuses handoffs and working notes even from a stale snapshot', async t => {
  for (const change of [{kind:'checkpoint'}, {memorySpace:'working'}]) {
    const view = await open(t, {...base,...change,content:'The frame is ready.', nextStep:'Add paper.'});
    assert.match(view.html(), /Memory unavailable/);
    assert.doesNotMatch(view.html(), /The frame is ready|Add paper|Next step/);
  }
});

test('long selected passages keep the speaker and corrections while breaking into paragraphs', async t => {
  const content = JSON.stringify({format:'mother.selected-conversation.v1',
    originals:[{speaker:'user',author:'Alex',text:'The boy waved from the pier. '.repeat(20)+'<boats>'}],
    corrections:[{author:'Alex',text:'That was on Friday.'}]});
  const view = await open(t,{...base,title:'Friday',basis:'owner_statement',content});
  const html = view.html();
  assert.ok(html.indexOf('That was on Friday.') < html.indexOf('User · Alex'));
  assert.match(html,/waved from the pier\. <\/p><p>/);
  assert.match(html,/&lt;boats&gt;/);
  assert.doesNotMatch(html,/<boats>/);
});

const story = {
  ...base, title: 'The spare chair', basis: 'owner_statement', pinned: true,
  createdAt: '2026-04-21T23:48:05.000Z', updatedAt: '2026-04-22T00:01:28.000Z',
};
const details = '## Details\n- When: 12–13 March 2024\n- Time zone: Asia/Tokyo\n- Source: A conversation with Finch';

test('the reader separates a dated catalogue title and a leading source sentence from the story', async t => {
  const title = 'March 12–13, 2024 | The spare chair';
  const source = 'Conversation with Finch on Mar 12–13, 2024, Asia/Tokyo.';
  const body = 'Ari put out a chair by the window. Then it started raining.';
  const content = 'Source: ' + source + ' ' + body;
  const view = await open(t, { ...story, title, content });
  const page = view.html();
  assert.match(page, /<h2[^>]*>The spare chair<\/h2>/);
  assert.match(page, /Memory · Pinned · Dated March 12–13, 2024/);
  assert.match(page, /Source &amp; timing/);
  assert.match(page, /Period in title<\/dt><dd>March 12–13, 2024/);
  assert.match(page, /Source<\/dt><dd>Conversation with Finch on Mar 12–13, 2024/);
  assert.match(page, /Time zone<\/dt><dd>Asia\/Tokyo/);
  assert.match(page, /21 Apr 2026, 23:48 UTC/);
  assert.ok(page.includes('<div class="rtext raccount"><p>' + body + '</p></div>'));
  assert.match(page, /data-curation-date value=""/);
  view.pick('archive');
  assert.ok(view.html().includes(title));
  assert.ok(view.html().includes(content));
});

test('Markdown stories show an attributed quotation, a section and a list with separate sources and times', async t => {
  const content = 'Ari saved a seat.\n\n> Ari: Only until noon.\n\n## The next day\n\n- It rained.\n- We stayed.\n\n' + details;
  const uri = 'https://example.test/visit?one=1&two=2';
  const view = await open(t, { ...story, content, sources: [{label:'Visit notes', uri}], eventDate:{value:'2024-03-13'} });
  const html = view.html();
  assert.match(html, /<p>Ari saved a seat\.<\/p><blockquote>Ari: Only until noon\.<\/blockquote>/);
  assert.match(html, /<h3>The next day<\/h3><ul><li>It rained\.<\/li><li>We stayed\.<\/li><\/ul>/);
  assert.match(html, /When<\/dt><dd>12–13 March 2024/);
  assert.match(html, /Time zone<\/dt><dd>Asia\/Tokyo/);
  assert.match(html, /Source<\/dt><dd>A conversation with Finch/);
  assert.match(html, /13 March 2024/);
  assert.match(html, /Memory · Pinned · 13 March 2024/);
  assert.match(html, /data-curation-date value="2024-03-13"/);
  assert.match(html, /Visit notes/);
  assert.match(html, /data-copy="https:\/\/example\.test\/visit\?one=1&amp;two=2"/);
  assert.doesNotMatch(html, /<a |## Details|Source: A conversation/);
  view.pick('archive');
  assert.ok(view.html().includes(content.replace('>', '&gt;')));
});

test('a heading directly above prose renders in the reader and stays literal in the archive', async t => {
  const content = 'We walked.\n\n## At the pier\nThe tide was low.\nThe boats were still.\n\n' + details;
  const view = await open(t, { ...story, content });
  assert.ok(view.html().includes('<p>We walked.</p><h3>At the pier</h3><p>The tide was low.\nThe boats were still.</p>'));
  assert.doesNotMatch(view.html(), /## At the pier|## Details/);
  view.pick('archive');
  assert.ok(view.html().includes(content));
});

test('markup stays inert and a linked reflection has its own provenance', async t => {
  const content = heading + ' I wonder.\n\n## <img src=x>\n\n> Alex: <script>\n\n' +
    details.replace('Finch', '<a href="x">');
  const view = await open(t, { ...story, id: 'story', content:'We walked.' },
    [{ ...base, content, references:['story'] }]);
  const [letter] = view.html().split('<details class="roriginal">');
  assert.match(letter, /Highly private/);
  assert.match(letter, /A linked reflection by Finch/);
  assert.match(letter, /<h3>&lt;img src=x&gt;<\/h3>/);
  assert.match(letter, /<blockquote>Alex: &lt;script&gt;<\/blockquote>/);
  assert.match(letter, /Source<\/dt><dd>A conversation with &lt;a href=&quot;x&quot;&gt;/);
  assert.doesNotMatch(view.html(), /<img|<script|<a |RETROSPECTIVE.*<\/blockquote>/);
  view.pick('owner');
  assert.doesNotMatch(view.html(), /Asia\/Tokyo|Highly private|<blockquote>/);
});

test('captured turns keep literal Markdown and source lines', async t => {
  const text = 'Source: Handwritten\n\n## Room\n> A line\n\n' + details;
  const content = JSON.stringify({format:'mother.selected-conversation.v1', originals:[{speaker:'user', text}]});
  const view = await open(t, {...story, content});
  assert.match(view.html(), /Source: Handwritten/);
  assert.match(view.html(), /## Room/);
  assert.match(view.html(), /## Details/);
  assert.doesNotMatch(view.html(), /<blockquote>|Time zone<\/dt>/);
});

test('the dateline displays the reported period while curation and the archive keep their own dates', async t => {
  const view = await open(t, {...story,content:'The room was empty.\n\n' + details});
  assert.match(view.html(), /Memory · Pinned · Dated 12–13 March 2024/);
  assert.match(view.html(), /data-curation-date value=""/);
  assert.match(view.html(), /<dt>Revised<\/dt><dd>22 Apr 2026, 00:01 UTC/);
  view.pick('archive');
  assert.match(view.html(), /Saved 21 April 2026/);
  assert.match(view.html(), /<dt>Event date<\/dt><dd>Not recorded in this record/);
});

test('a private self-reflection keeps the source following its old privacy line', async t => {
  const content = heading + ' Source: Workshop log, Asia/Tokyo. I remember that detail.';
  const view = await open(t, { ...base, content });
  assert.match(view.html(), /Highly private/);
  assert.match(view.html(), /<dt>Source<\/dt><dd>Workshop log<\/dd>/);
  assert.match(view.html(), /<dt>Time zone<\/dt><dd>Asia\/Tokyo<\/dd>/);
  assert.match(view.html(), /<p>I remember that detail\.<\/p>/);
  assert.ok(view.html().includes(content));
});

test('privacy pills belong to each account and never rewrite the original reflection', async t => {
  const record = {...base,id:'source',basis:'owner_statement',title:'Float',content:'On the river.',
    privacy:{visibility:'public', sensitivity:'non_sensitive'}};
  const content = 'Privacy: PRIVATE, SENSITIVE.\n\nAt the bend.';
  const view = await open(t, record, [{...base,content,references:['source']}]);
  view.pick('mother');
  const [page, original] = view.html().split('<details class="roriginal">');
  assert.match(page, /Public<.*Non-sensitive/);
  assert.match(page, /Private<.*Sensitive/);
  assert.match(page, /<p>At the bend\.<\/p>/);
  assert.doesNotMatch(page, /Privacy: PRIVATE/);
  assert.match(original, /Privacy: PRIVATE, SENSITIVE\./);
  assert.match(page, /data-curate="privacy"/);
  view.pick('archive');
  assert.doesNotMatch(view.html(), /No source links|owner_statement|model_inference/);
  assert.match(view.html(), /Assistant reflection/);
});

test('legacy warnings inside a sentence remain part of the story', async t => {
  const view = await open(t, {...base,content:'Privacy: PRIVATE, SENSITIVE. That was the entire sign.'});
  assert.match(view.html(), /<p>Privacy: PRIVATE, SENSITIVE\. That was the entire sign\.<\/p>/);
});

test('the reading page keeps controls behind disclosures and the index after the story',async t=>{
  const view=await open(t,{...base,basis:'owner_statement',title:'A <quiet> evening',content:'A little rain.'});
  const [bar,page]=view.html().split('<div class="rscroll">');
  assert.match(bar,/<details class="rlens"><summary>My Memories/);
  assert.match(bar,/<details class="rmore"[^>]*>[\s\S]*data-curate="privacy"/);
  assert.doesNotMatch(page,/data-curate|class="rprivacy"/);
  assert.match(page,/A &lt;quiet&gt; evening/);
  assert.match(page,/A little rain\.[\s\S]*class="rpages"/);
});
