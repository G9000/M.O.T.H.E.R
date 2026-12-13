import { chapterEventDate } from './chapters.js';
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
export const letterTitle = title => title?.replace(/^Witness(?: note| observation)?\s*\|\s*(?=\S)/i, '') || title;
const catalogLabel = /^(?:Owner(?: detail| preference| history| work history| experience| values| plan| concept| interests| career| work| skill| health)?|Project (?:history|ideas|concept))\s*\|\s*(?=\S)/i;
export function readingTitle(r) {
  if (!r.title) return 'Untitled record';
  if (reflection(r)) return letterTitle(r.title);
  return r.kind === 'memory' ? r.title.replace(catalogLabel, '') : r.title;
}

const formats = /** @type {const} */ (['short', 'long']).map(month =>
  new Intl.DateTimeFormat('en-GB', { day:'numeric', month, year:'numeric', timeZone:'UTC' }));
export function recordDate(r, long = false) {
  const event = chapterEventDate(r)?.value;
  for (const [value, saved] of [[event, false], [r.createdAt?.slice?.(0, 10), true]]) {
    if (!/^\d{4}-\d{2}-\d{2}$/.test(value)) continue;
    const day = new Date(value + 'T12:00:00Z');
    if (Number.isFinite(day.getTime()) && day.toISOString().startsWith(value)) {
      return (saved ? 'Saved ' : '') + formats[Number(long)].format(day);
    }
  }
  return '';
}

export function markerDetail(r) {
  const area = areaName(r);
  const group = area === 'Unclassified' || workingMemory(r) ? kindName(r) : area;
  return [group, recordDate(r)].filter(Boolean).join(' · ');
}
