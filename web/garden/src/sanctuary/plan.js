import { chapterEventDate } from '../garden/chapters.js';

// World coordinates are metres. The beds curve around the lake, inside
// the ring of buildings. Bearing zero is the pier on the southern bank.
export const SHORE = 12;
export const BATCH = 96;
export const PLACES = {
  lake: { name: 'Reflection Lake', eye: [0, 2.6, 15], aim: [0, 2.7, -20], angle: -.645 },
  glass: { name: 'Glasshouse', eye: [0, 2.3, -15.4], aim: [0, 5.2, -27], angle: Math.PI },
  books: { name: 'Library', eye: [15.4, 2, 0], aim: [25, 3.5, 0], angle: Math.PI / 2 },
  tree: { name: 'Wisteria Tree', eye: [-15.4, 1.8, 0], aim: [-25, 5, 0], angle: -Math.PI / 2 },
  lights: { name: 'Lantern Path', eye: [0, 1.85, 25], aim: [0, 1.2, 12], angle: .42 },
};

export function locationOf(r) {
  if (r.pinned) return 'lights';
  if (r.basis === 'model_inference') return 'lake';
  if (r.area === 'work' || ['decision', 'task', 'action', 'checkpoint'].includes(r.kind)) return 'books';
  if (r.keepsake || r.kind === 'artifact') return 'tree';
  return 'glass';
}

export const recordedOn = r => r.createdAt?.slice(0, 10) || '';
export const eventOn = r => chapterEventDate(r)?.value ||
  (r.capturedEventDate && chapterEventDate({ eventDate: { value: r.capturedEventDate } })?.value) || '';

export function filtered(records, { kind = '', place = '', pinned = false, date = '', basis = 'event' } = {}) {
  const dates = new Map(records.map(r => [r, basis === 'event' ? eventOn(r) : recordedOn(r)]));
  const when = r => dates.get(r);
  return records.filter(r =>
    (!kind || r.kind === kind) && (!place || locationOf(r) === place) &&
    (!pinned || r.pinned) && (!date || (date === 'undated' ? !when(r) : when(r).startsWith(date)))
  ).sort((a, b) => when(b).localeCompare(when(a)) || (b.createdAt || '').localeCompare(a.createdAt || ''));
}

// Page rather than overlap specimens in dense collections. Reserve the
// centre of each bed for the path. Within a row the viewing position lies
// in the clear space between the two rings.
export function beds(records) {
  const counts = new Map();
  return records.slice(0, BATCH).map(record => {
    const place = locationOf(record);
    const i = counts.get(place) || 0;
    counts.set(place, i + 1);
    const narrow = place === 'lake' || place === 'lights';
    const perRow = narrow ? 14 : 24;
    const row = Math.floor(i / perRow);
    const col = Math.floor((i % perRow) / 2);
    const angle = PLACES[place].angle + (i % 2 ? 1 : -1) * (col + (narrow ? .6 : 1.8)) * .044;
    const r = narrow ? [14, 15, 17.5, 18.5, 21, 22, 24.5][row] : [14, 15, 17.5, 18.5][row];
    const s = Math.sin(angle), c = Math.cos(angle);
    const stand = r + (row % 2 ? 1.25 : -1.25);
    return { record, place, x: s * r, z: c * r, eye: [s * stand, 1.64, c * stand] };
  });
}

// Keep the visitor on land, outside the solid trunk and buildings.
export function walkable(x, z) {
  const radius = Math.hypot(x, z);
  if (radius < SHORE + .35 || radius > 35) return false;
  if (z < -21.8 && Math.abs(x) < 11.4) return false;
  if (x > 21.7 && Math.abs(z) < 7.9) return false;
  if (Math.hypot(x + 25, z) < 2.15) return false;
  return true;
}
