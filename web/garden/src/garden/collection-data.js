// Everything here operates on the records already selected by the owner.
// An absent reference may be outside this view. Never try to fetch it by guessing IDs.
import { chapterEventDate } from './chapters.js';
import { describe } from './media.js';
import { eligible as current } from './browse.js';

const review = record => record.sourceReview?.state === 'needs_review';
const account = record => ['memory', 'artifact'].includes(record.kind) && record.status === 'active' && current(record);
const reflection = record => record.basis === 'model_inference';
const words = value => String(value ?? '').normalize('NFC').toLowerCase();
const saved = record => record.createdAt || 'unknown';
const credit = record => reflection(record) ? 'Saved assistant reflection' :
  record.basis === 'owner_statement' ? 'Captured account, possibly paraphrased' :
    record.basis === 'source' ? 'Source account' : 'Saved text';

function passage(record, labels) {
  const content = record.content?.trim() ?? '';
  if (!content.startsWith('{')) {
    // Index explicit labels as written. Do not guess names or locations from free prose.
    if (!reflection(record)) {
      const lines = content.split(/\r?\n/);
      if (record.truncated) lines.pop();
      for (const line of lines) {
        const label = line.trim().match(/^(Person|Place|Subject|Topic)\s*:\s*(.{1,80})$/i);
        if (label) labels.add(label[1].toLowerCase() + ' · ' + label[2]);
      }
    }
    return content;
  }
  // A clipped JSON object cannot preserve the attribution for each passage.
  if (record.truncated) return '';
  let data;
  try { data = JSON.parse(content); }
  catch { return content.includes('mother.selected-conversation.v1') ? '' : content; }
  if (data.format !== 'mother.selected-conversation.v1') return content;
  if (!Array.isArray(data.originals) || !data.originals.every(p =>
    p && ['user', 'assistant', 'other'].includes(p.speaker) && typeof p.text === 'string' &&
    p.text.trim() && (p.author === undefined || typeof p.author === 'string'))) return '';
  for (const p of data.originals) if (p.author) labels.add('speaker · ' + p.author);
  return data.originals.map(p => [p.speaker, p.author].filter(Boolean).join(' · ') + '\n' + p.text).join('\n\n');
}

export function buildCollection(records, listing = {}) {
  const byId = new Map(records.map(record => [record.id, record]));
  const entries = new Map();
  for (const record of records.filter(account)) {
    const date = chapterEventDate(record) ?? (record.capturedEventDate &&
      chapterEventDate({eventDate: {value: record.capturedEventDate}}) ?
      {value: record.capturedEventDate, source: 'selected conversation'} : null);
    const labels = new Set();
    entries.set(record.id, {
      record, date, media: [], labels, text: passage(record, labels),
      incoming: [], outgoing: [], unavailable: 0, credit: credit(record),
    });
  }
  for (const entry of entries.values()) {
    for (const id of new Set(entry.record.references ?? [])) {
      if (id === entry.record.id) continue;
      const other = byId.get(id);
      if (!other || !current(other)) {entry.unavailable++; continue;}
      entry.outgoing.push(other);
      entries.get(id)?.incoming.push(entry.record);
    }
  }
  for (const item of listing.images ?? []) {
    for (const id of new Set(item.memoryLinks?.map(link => link.memoryId))) entries.get(id)?.media.push(item);
  }
  for (const entry of entries.values()) {
    const {record, text, media} = entry;
    entry.search = words([record.title, text, record.actor, ...(record.sources ?? []).map(s => s.label),
      ...media.map(item => describe(item).text)].join('\n'));
  }
  return {records, entries, byId, listing};
}

/** Saved timestamps order ties within a day or the undated group.
 * @param {ReturnType<typeof buildCollection>} data
 * @param {{q?: string, year?: string, kind?: string, label?: string, chapter?: {records: string[]} | null}} filters
 */
export function timeline({entries}, filters = {}) {
  const {q, year, kind, label, chapter} = filters;
  const terms = words(q).split(/\s+/).filter(Boolean);
  const chapterIds = chapter && new Set(chapter.records);
  return [...entries.values()].filter(entry => {
    if (chapterIds && !chapterIds.has(entry.record.id)) return false;
    if (label && !entry.labels.has(label)) return false;
    if (year && year !== (entry.date?.value.slice(0, 4) ?? 'unknown')) return false;
    if (kind === 'media' && !entry.media.length) return false;
    if (kind === 'linked' && !entry.incoming.length && !entry.outgoing.length) return false;
    if (kind === 'reflections' && !reflection(entry.record)) return false;
    return terms.every(term => entry.search.includes(term));
  }).sort((a, b) => (b.date?.value ?? '').localeCompare(a.date?.value ?? '') ||
    (b.record.createdAt ?? '').localeCompare(a.record.createdAt ?? '') || a.record.id.localeCompare(b.record.id));
}

/** These are inspection candidates. No match proves that two distinct accounts should be merged. */
export function preservation({records, byId, entries, listing}) {
  const active = records.filter(current);
  const same = new Map();
  const incomplete = [], undated = [], unlinked = [];
  for (const {record, text, date} of entries.values()) {
    if (!date) undated.push(record);
    if (!text) incomplete.push(record);
    if (reflection(record) && !record.references?.length && !record.sources?.length) unlinked.push(record);
    if (!record.truncated && text) {
      const group = same.get(record.content.trim()) ?? [];
      group.push(record);
      same.set(record.content.trim(), group);
    }
  }
  const withheldIds = new Set(listing.unavailableMemories ?? []);
  return {
    review: records.filter(review),
    duplicates: [...same.values()].filter(group => group.length > 1),
    unavailable: active.filter(record => record.references?.some(id => !byId.has(id) || !current(byId.get(id)))),
    withheld: active.filter(record => withheldIds.has(record.id)),
    previews: active.filter(record => record.truncated),
    history: active.filter(record => record.historyOmitted > 0),
    unlinked, incomplete, undated,
  };
}

export const maxSources = 12;

/** Local composition. Source text is labeled by its actual basis, never written back or sent to a model. */
export function composeLetter({entries}, ids) {
  if (!ids.length || ids.length > maxSources || new Set(ids).size !== ids.length)
    throw Error('Choose between 1 and 12 different sources.');
  const lines = ['Dear future me,', ''];
  const sources = ids.map((id, index) => {
    const entry = entries.get(id);
    if (!entry?.text || !Number.isSafeInteger(entry.record.revision) || entry.record.revision <= 0)
      throw Error('One source is incomplete or unavailable. Review the selection first.');
    const {record, text, date, credit} = entry;
    const excerpt = Array.from(text).slice(0, 1200).join('');
    const origin = credit + ' · recorded by ' + (record.actor || 'unknown');
    const when = (date ? 'Event ' + date.value : 'Event date unknown') + ' · saved ' + saved(record);
    lines.push('[' + (index + 1) + '] ' + record.title, origin, when, '', excerpt,
      ...(record.truncated || excerpt.length < text.length ? ['[Excerpt ends here]'] : []), '');
    return {id, revision: record.revision, title: record.title, origin, when};
  });
  return {sources, body: lines.join('\n'), edited: false, dirty: true};
}

export function letterSources(draft, {entries}) {
  return draft.sources.map(source => {
    const record = entries.get(source.id)?.record;
    return {...source, record, state: !record ? 'unavailable' :
      record.revision === source.revision ? 'current' : 'revised'};
  });
}

export function letterText(draft, data) {
  if (!draft.body.trim()) throw Error('Enter some letter text first.');
  const sources = letterSources(draft, data);
  if (sources.some(s => s.state === 'unavailable')) throw Error('A source is no longer available in this view.');
  const lines = [draft.edited ? 'Owner-edited letter' : 'Local letter draft', '', draft.body, '', 'Supporting accounts'];
  sources.forEach((s, i) => lines.push('', '[' + (i + 1) + '] ' + s.title, s.origin, s.when,
    'Record ' + s.id + ' · revision ' + s.revision +
      (s.state === 'revised' ? ' · revised since drafting' : '')));
  return lines.join('\n');
}

/** Session memory only. A scoped page must not render a draft assembled in another view. */
export function collectionState(state, {workspaceId, generation, area, includeKeepsakes}) {
  const key = JSON.stringify([workspaceId, generation, area ?? 'all', !!includeKeepsakes]);
  state.scopes ??= new Map();
  if (!state.scopes.has(key)) state.scopes.set(key, {selection: new Set(), timeline: {}, letters: {}});
  return state.scopes.get(key);
}
