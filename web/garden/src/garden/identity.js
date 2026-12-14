import { chapterEventDate, validDate } from './chapters.js';
import { workingMemory } from './browse.js';

// Use only labels actually attached to this revision. A writer, tag or
// planting bed doesn't determine whether a memory is personal or work.
const areas = { personal: 'Personal', work: 'Work', mixed: 'Mixed' };
const kinds = { memory: 'Memory', decision: 'Decision', task: 'Task', checkpoint: 'Handoff', artifact: 'Artifact', action: 'Action' };
export const areaName = r => Object.hasOwn(areas, r.area) ? areas[r.area] : 'Unclassified';
export const reflection = r => r.kind === 'memory' && r.basis === 'model_inference';
export function kindName(r) {
  if (reflection(r)) return 'Reflection';
  if (r.kind === 'memory' && workingMemory(r)) return 'Working note';
  return Object.hasOwn(kinds, r.kind) ? kinds[r.kind] : 'Record';
}
export function readingLabel(r) {
  const area = areaName(r);
  return area === 'Unclassified' ? kindName(r) : area + ' · ' + kindName(r);
}
const months = 'January February March April May June July August September October November December'.split(' ');

// A dateline belongs to the writer. It never supplies a calendar event or changes the record.
export function titlePeriod(title) {
  const prefix = title?.match(/^([^|\n]+?)\s*\|\s*(?=\S)/)?.[1];
  if (!prefix || validDate(prefix)) return prefix || '';
  const parts = /^([A-Za-z]+) (\d{1,2})(?:[–-](\d{1,2}))?, (\d{4})$/.exec(prefix);
  if (!parts) return '';
  const [, month, first, last = first, year] = parts;
  const key = year + '-' + String(months.indexOf(month) + 1).padStart(2, '0') + '-';
  return Number(first) > 0 && Number(first) <= Number(last) && validDate(key + last.padStart(2, '0')) ? prefix : '';
}

const undated = title => titlePeriod(title) ? title.slice(title.indexOf('|') + 1).trimStart() : title;
export const letterTitle = title => undated(title)?.replace(/^Witness(?: note| observation)?\s*\|\s*(?=\S)/i, '') || title;
const catalogLabel = /^(?:Owner(?: detail| preference| history| work history| experience| values| plan| concept| interests| career| work| skill| health)?|Project (?:history|ideas|concept))\s*\|\s*(?=\S)/i;
export function readingTitle(r) {
  if (!r.title) return 'Untitled record';
  if (reflection(r)) return letterTitle(r.title);
  return r.kind === 'memory' ? (workingMemory(r) ? r.title : undated(r.title)).replace(catalogLabel, '') : r.title;
}

const formats = /** @type {const} */ (['short', 'long']).map(month =>
  new Intl.DateTimeFormat('en-GB', { day:'numeric', month, year:'numeric', timeZone:'UTC' }));
export function recordDate(r, long = false, report = '') {
  const event = chapterEventDate(r)?.value;
  const format = formats[Number(long)];
  if (event) return format.format(new Date(event));
  if (report) return 'Dated ' + report;
  const saved = r.createdAt?.slice?.(0, 10);
  return validDate(saved) ? 'Saved ' + format.format(new Date(saved)) : '';
}

export function readingDate(r, note) {
  const period = note.markdown && (note.when && note.when.length <= 80 ? note.when : titlePeriod(r.title));
  return recordDate(r, true, period || '');
}

export function markerDetail(r) {
  const area = areaName(r);
  const group = area === 'Unclassified' || workingMemory(r) ? kindName(r) : area;
  return [group, recordDate(r)].filter(Boolean).join(' · ');
}
