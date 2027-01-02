import test from 'node:test';
import assert from 'node:assert/strict';
import { areaName, kindName, markerDetail, readingTitle, recordDate, readingLabel } from '../src/garden/identity.js';
import { connections, navigation } from '../src/garden/reading-nav.js';
import { conversation, conversationHtml } from '../src/garden/conversation.js';
import { matchNote } from '../src/garden/prose.js';

const entry = { id:'a', title:'A memory', kind:'memory', createdAt:'2024-02-28T23:00:00Z' };

test('search keeps the reason for a match without repeating an account or showing capture data', () => {
  const hit = {matchedWords:['photos'], matchExcerpt:'We found the photos.'};
  assert.equal(matchNote(hit, 'We found\n\nthe photos. Later that day…'), 'Matched “photos”');
  assert.equal(matchNote({...hit,matchExcerpt:'…found the photos.…'}, 'We found the photos. Later that day…'), 'Matched “photos”');
  assert.equal(matchNote(hit, 'Our first day…'), 'Matched “photos”\nWe found the photos.');
  assert.equal(matchNote({...hit, matchExcerpt:'{"originals":['}, null), 'Matched “photos”');
  assert.equal(matchNote({}, ''), '');
});
const capture = data => ({ content:JSON.stringify({ format:'mother.selected-conversation.v1', ...data }) });

test('a nameplate uses saved classifications and distinguishes an event from a save', () => {
  assert.equal(areaName({ ...entry, tags:['work'], actor:'Company' }), 'Unclassified');
  assert.equal(areaName({ area:'constructor' }), 'Unclassified');
  assert.equal(markerDetail(entry), 'Memory · Saved 28 Feb 2024');
  const dated = { ...entry, area:'work', capturedEventDate:'2021-03-14' };
  assert.equal(markerDetail(dated), 'Work · 14 Mar 2021');
  assert.equal(recordDate({ ...dated, eventDate:{value:'2022-05-04'} }, true), '4 May 2022');
  assert.equal(recordDate({ createdAt:'2023-02-29' }), '');
  assert.equal(recordDate(capture({ eventDate:'2017-01-01' })), '1 Jan 2017');
  const witness = { ...entry, title:'Witness | My walk', basis:'model_inference' };
  assert.equal(readingTitle(witness), 'My walk');
  assert.equal(kindName(witness), 'Reflection');
  assert.equal(readingTitle({ ...witness, basis:'owner_statement' }), witness.title);
});

test('known catalog labels leave the title without changing the saved words or guessing a work area', () => {
  const row = { ...entry, title:'Owner preference | Tea by the window',basis:'owner_statement' };
  assert.equal(readingTitle(row),'Tea by the window');
  assert.equal(row.title,'Owner preference | Tea by the window');
  assert.equal(readingTitle({ ...entry,title:'Project history | The first test passed' }), 'The first test passed');
  for (const title of ['Tea | Coffee', 'Owner detail | ', 'A plan | One day', 'Witness | A memory']) {
    assert.equal(readingTitle({...row,title}),title);
  }
  assert.equal(readingTitle({...row,kind:'task'}),row.title);
  assert.equal(kindName({...row,memorySpace:'working'}),'Working note');
  assert.equal(readingLabel({...row,kind:'checkpoint'}), 'Handoff');
  assert.equal(readingLabel({...row,area:'personal',memorySpace:'working'}), 'Personal · Working note');
  assert.equal(readingLabel({...row,area:'work',kind:'memory'}), 'Work · Memory');
  assert.match(markerDetail({...row,memorySpace:'working',area:'personal'}),/Working note/);
});

test('only clear dated headings are shortened and never used as an event date', () => {
  for (const date of ['March 12–13, 2024','March 12, 2024','2024-03-12']) {
    const record = {...entry, title: date + ' | Ferry ride'};
    assert.equal(readingTitle(record), 'Ferry ride');
    assert.equal(recordDate(record), 'Saved 28 Feb 2024');
    assert.equal(readingTitle({...record, kind:'task'}),record.title);
  }
  for (const title of ['March | May', '2023-02-29 | Dream', 'March 13–11, 2024 | Ferry ride',
    'March 31, 2024 | ', 'March 2024 | The calendar', 'The spring of 2024 | Third trip']) {
    assert.equal(readingTitle({...entry,title}), title);
  }
});

test('links keep their direction, review cues and visibility, even with duplicate references', () => {
  const related = {
    recordId:'a',
    references:[entry, {id:'b',title:'<b>&'}, {id:'c',title:'Mutual'}, {id:'d',title:'Hidden',available:false}],
    referencedBy:[{id:'c',title:'Mutual'}, {id:'e',title:'Letter'}, {id:'f',title:'Source',sourceReview:true},
      {id:'g',title:'Outside this selection'}],
    witnessAccounts:[{recordId:'e',relation:'incoming'}],
    relatedMemories:[{id:'b',title:'Also linked'}, {id:'h',title:'Same pottery class'}, {id:'g',title:'Outside this selection'}],
  };
  const html = connections(related, id => id !== 'g');
  assert.equal(html.match(/data-read=/g).length, 5);
  assert.match(html, /Related memory<\/small><b>Same pottery class/);
  assert.doesNotMatch(html, /Hidden|Outside this selection|A memory|<b><b>/);
  assert.match(html, /References<\/small><b>&lt;b&gt;&amp;/);
  assert.match(html, /Linked both ways<\/small><b>Mutual/);
  assert.match(html, /Reflection on this memory<\/small><b>Letter/);
  assert.match(html, /Mentioned by · Source review needed/);
  assert.equal(connections(related, () => false), '');
  assert.match(connections(related, undefined, 1), /Showing 1 of 6/);
});

test('the reader offers only adjacent authorized titles and remembers a link outside the sequence', () => {
  const ids = Array.from({length:101}, (_, i) => String(i));
  const lookup = id => id === '96' ? {id:'other',title:'Wrong record'} : {id,title:'Number <'+id+'>'};
  const page = navigation(ids, 95, lookup, []);
  assert.match(page.position, /96 of 101/);
  assert.doesNotMatch(page.position + page.steps, /Wrong record|<94>/);
  assert.match(page.steps, /Number &lt;94&gt;/);
  assert.match(page.steps, /data-step="1"/);
  assert.doesNotMatch(navigation(ids, 0, lookup, []).steps, /Previous/);
  assert.doesNotMatch(navigation(ids, 100, lookup, []).steps, /Next/);
  const linked = navigation(ids, -1, lookup, [{title:'Trip "A"'}]);
  assert.equal(linked.position + linked.steps, '');
  assert.match(linked.previous, /Back to Trip &quot;A&quot;/);
});

test('truncated JSON stays readable unless the snapshot identifies a saved conversation', () => {
  const preview = content => conversation({ content, truncated: true });
  assert.equal(preview('{"message":"The ferry was'), null);
  assert.equal(preview('{"format":"other","message":"The ferry was'), null);
  assert.equal(preview('{"note":"mother.selected-conversation.v1","message":'), null);
  assert.equal(preview('{"file":{"format":"mother.selected-conversation.v1"},"message":'), null);
  assert.equal(preview('{"files":[{"format":"mother.selected-conversation.v1","text":'), null);
  assert.equal(preview('{"format":"other"}'), null);
  const partial = preview('{"eventDate":"2021-03-14", "format" : "mother.selected-conversation.v1","originals":[');
  assert.deepEqual(partial, { incomplete: true });
  assert.match(conversationHtml(partial, true), /Open the full record/);
});

test('speaker, correction and summary labels come from the saved selection and render as text', () => {
  const record = capture({
    originals:[{speaker:'user',author:'<Traveler>',text:'Ships & trains'}, {speaker:'assistant',text:'A reply'}],
    corrections:[{author:'M',text:'First edit'}, {author:'M',text:'Latest edit'}],
    summary:{author:'S',text:'Summary text'}, whyItMattered:{author:'T',text:'Reason'},sourceRef:'<source>',
  });
  const saved = conversation(record);
  assert.deepEqual(saved.notes.map(n => n.label), ['Correction','Correction','User','Assistant','Summary','Why it mattered']);
  assert.equal(saved.notes[0].text, 'Latest edit');
  const html = conversationHtml(saved);
  assert.match(html, /User · &lt;Traveler&gt;/);
  assert.match(html, /Ships &amp; trains/);
  assert.doesNotMatch(html, /<Traveler>|<source>/);
  assert.match(conversationHtml(saved, true), /More in the full record/);
  assert.equal(conversation({ content:'Assistant: prose' }), null);
  assert.equal(conversation({ content:'{"format":"unrelated"}' }), null);
  for (const r of [{ ...record, truncated:true }, capture({originals:[{speaker:'constructor',text:'Unknown'}]})]) {
    const result = conversation(r);
    assert.equal(result.incomplete, true);
    assert.match(conversationHtml(result), /Sources/);
  }
});

test('conversation previews keep a complete thought and tell the reader there is more', () => {
  const phrase = 'We were still on the pier when the ferry came back. ';
  const source = capture({originals:[{speaker:'user',text:phrase.repeat(20)}]});
  const html = conversationHtml(conversation(source),true);
  assert.match(html,/came back\.…<\/p>/);
  assert.match(html,/More in the full record/);
  assert.ok(!html.includes(phrase.repeat(13)));
  const long = capture({originals:[{speaker:'user',text:'中'+'🪷'.repeat(410)}]});
  assert.ok(conversationHtml(conversation(long),true).isWellFormed());
});
