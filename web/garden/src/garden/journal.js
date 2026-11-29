import { chapterEventDate } from './chapters.js';

const MAX_SOURCES = 30;
const validId = /^[a-zA-Z0-9-]{1,80}$/;
const validDate = value => typeof value === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(value) &&
  Number.isFinite(Date.parse(value)) && new Date(value).toISOString().slice(0, 10) === value;
const eligible = record => ['memory', 'artifact'].includes(record.kind) &&
  record.status === 'active' && record.sourceReview?.state !== 'needs_review';

export function weekPeriod(from) {
  if (!validDate(from)) throw Error('Choose a valid week starting date.');
  const end = new Date(from);
  end.setUTCDate(end.getUTCDate() + 6);
  const through = end.toISOString().slice(0, 10);
  if (!validDate(through)) throw Error('Choose a week within the calendar range.');
  return {from, through};
}

function calendar(timeZone) {
  return new Intl.DateTimeFormat('en-CA', {timeZone, year: 'numeric', month: '2-digit', day: '2-digit'});
}

function recordedDay(record, formatter) {
  const date = new Date(record.createdAt);
  return Number.isFinite(date.getTime()) ? formatter.format(date) : '';
}

function preservedText(record) {
  try {
    const source = JSON.parse(record.content);
    if (source?.format === 'mother.selected-conversation.v1' && Array.isArray(source.originals)) {
      return source.originals.filter(p => typeof p.text === 'string').map(p =>
        (typeof p.speaker === 'string' ? p.speaker : 'Unattributed role') +
        (typeof p.author === 'string' ? ' · ' + p.author : '') +
        ':\n' + p.text).join('\n\n');
    }
  } catch {
    if (record.truncated && String(record.content).trimStart().startsWith('{')) return null;
  }
  return record.content ?? '';
}

/** Compose only from the accessible view. The artifact never changes its inputs. */
export function draftJournal(snapshot, from, timeZone = 'UTC') {
  const period = weekPeriod(from);
  const formatter = calendar(timeZone);
  const within = day => day && day >= from && day <= period.through;
  const matching = (snapshot.records ?? []).filter(eligible).map(record => {
    const event = chapterEventDate(record);
    const saved = recordedDay(record, formatter);
    return {record, event, saved, text: preservedText(record), group: record.basis === 'model_inference' ? 2 : event ? 0 : 1};
  }).filter(entry => within(entry.event?.value ?? entry.saved))
    .sort((a, b) => a.group - b.group ||
      (a.event?.value ?? a.saved).localeCompare(b.event?.value ?? b.saved) || a.record.id.localeCompare(b.record.id));
  const readable = matching.filter(entry => entry.text?.trim());
  const kept = readable.slice(0, MAX_SOURCES);
  const dated = kept.filter(entry => entry.group === 0);
  const days = new Set(dated.map(entry => entry.event.value));
  const lines = ['A week remembered: ' + from + ' to ' + period.through, '',
    'This draft draws only on accessible saved accounts in the current Garden view. Recording dates use ' + timeZone + '.',
    kept.length ? 'Looking back, ' + kept.length + (kept.length === 1 ? ' preserved account offers' : ' preserved accounts offer') + ' a starting point for reflection. ' +
      dated.length + (dated.length === 1 ? ' dated account places' : ' dated accounts place') + ' experiences on ' + days.size + ' of the seven days.' :
      'There is insufficient saved material in this view to draft experiences for this week. Nothing has been invented to fill it.'];
  if (kept.length && days.size < 7) {
    lines.push('There is limited saved material for this week. A missing account does not mean nothing happened.');
    const absent = Array.from({length: 7}, (_, i) => {
      const date = new Date(from); date.setUTCDate(date.getUTCDate() + i);
      return date.toISOString().slice(0, 10);
    }).filter(day => !days.has(day));
    lines.push('No dated experience is represented for: ' + absent.join(', ') + '.');
  }
  if (snapshot.total > (snapshot.records ?? []).length)
    lines.push('This is a partial Garden view; other saved accounts may be outside it.');
  if (matching.length > readable.length)
    lines.push((matching.length - readable.length) + ' matching accounts were omitted because their text is empty or incomplete structured material; no missing wording or speaker was guessed.');
  if (readable.length > kept.length)
    lines.push((readable.length - kept.length) + ' further matching accounts are outside this draft’s 30-source limit.');
  const headings = ['Recorded experiences', 'Undated accounts saved this week', 'Saved assistant reflections'];
  let prior;
  kept.forEach((entry, index) => {
    const {record, event, saved, group, text} = entry;
    const continuing = group === prior;
    if (!continuing) lines.push('', headings[group], '');
    prior = group;
    const date = event ? (continuing ? 'Later in the preserved sequence, on ' : 'On ') + event.value :
      'Saved on ' + saved + ', event date unknown';
    const label = group === 2 ? 'an assistant reflection, not a recorded experience' :
      record.basis === 'owner_statement' ? 'a captured account, not asserted verbatim owner wording' : 'a preserved source account';
    const excerpted = record.truncated || text.length > 1600;
    lines.push(date + ', “' + record.title + '” contributes ' + label + ' [' + (index + 1) + '].',
      'Recorded by ' + (record.actor ?? 'an unknown author') + ' · saved ' + saved + '.',
      (excerpted ? 'Excerpt of preserved text' : 'Preserved text') + ':\n' + text.slice(0, 1600) +
        (excerpted ? '\n[Excerpt ends; open the supporting account for available context.]' : ''), '');
  });
  if (kept.length) lines.push('Taken together, these preserved accounts give a limited view of this week. Their words support this draft; they do not establish what happened on unrepresented days.', '');
  lines.push('Your reflection', '', 'You can edit this draft in your own words. Its supporting accounts remain separate and unchanged.');
  return {format: 'mother-journal-v1', workspace: snapshot.workspaceId, generation: snapshot.generation ?? null,
    title: 'Week of ' + from, ...period, timeZone, edited: false, body: lines.join('\n'),
    sources: kept.map(({record}) => ({id: record.id, revision: record.revision, title: record.title}))};
}

/** Validate the complete file before replacing an owner-edited draft. */
export function parseJournal(text, workspace, generation) {
  if (new TextEncoder().encode(text).length > 262144) throw Error('Choose a journal file smaller than 256 KiB.');
  const journal = JSON.parse(text);
  if (journal?.format !== 'mother-journal-v1' || journal.workspace !== workspace || journal.generation !== generation)
    throw Error('Choose a journal saved from this Garden generation.');
  if (typeof journal.title !== 'string' || !journal.title.trim() || journal.title.length > 120 ||
      typeof journal.body !== 'string' || !journal.body.trim() || journal.body.length > 64000 || typeof journal.edited !== 'boolean' ||
      !validDate(journal.from) || weekPeriod(journal.from).through !== journal.through ||
      typeof journal.timeZone !== 'string' || journal.timeZone.length > 100 ||
      !Array.isArray(journal.sources) || journal.sources.length > MAX_SOURCES ||
      !journal.sources.every(s => s && typeof s.id === 'string' && validId.test(s.id) &&
        Number.isSafeInteger(s.revision) && s.revision > 0 && typeof s.title === 'string' && s.title.length <= 240) ||
      new Set(journal.sources.map(s => s.id)).size !== journal.sources.length)
    throw Error('This journal has an invalid title, week, text or source list.');
  try { calendar(journal.timeZone); } catch { throw Error('This journal has an invalid time zone.'); }
  return {format: journal.format, workspace, generation, title: journal.title, from: journal.from,
    through: journal.through, timeZone: journal.timeZone, edited: journal.edited, body: journal.body,
    sources: journal.sources.map(({id, revision, title}) => ({id, revision, title}))};
}

export function journalSources(journal, records) {
  const current = new Map(records.map(record => [record.id, record]));
  return journal.sources.map(source => {
    const record = current.get(source.id);
    return {...source, state: !record || !eligible(record) ? 'unavailable' :
      source.revision === record.revision ? 'current' : 'revised', record};
  });
}
