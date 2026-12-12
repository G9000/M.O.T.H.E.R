import { chapterEventDate } from './chapters.js';

// Use only labels actually attached to this revision. A writer, tag or
// planting bed doesn't determine whether a memory is personal or work.
const areas = { personal: 'Personal', work: 'Work', mixed: 'Mixed' };
const kinds = { memory: 'Memory', decision: 'Decision', task: 'Task', checkpoint: 'Checkpoint', artifact: 'Artifact', action: 'Action' };
export const areaName = r => Object.hasOwn(areas, r.area) ? areas[r.area] : 'Unclassified';
export const reflection = r => r.kind === 'memory' && r.basis === 'model_inference';
export const kindName = r => reflection(r) ? 'Reflection' : Object.hasOwn(kinds, r.kind) ? kinds[r.kind] : 'Record';
export const letterTitle = title => title?.replace(/^Witness\s*\|\s*/i, '') || title;
export const readingTitle = r => (reflection(r) ? letterTitle(r.title) : r.title) || 'Untitled record';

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
  const group = area === 'Unclassified' ? kindName(r) : area;
  return [group, recordDate(r)].filter(Boolean).join(' · ');
}
