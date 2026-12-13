import { eligible } from '../garden/browse.js';
import { chapterEventDate } from '../garden/chapters.js';
import { readingTitle, reflection } from '../garden/identity.js';
import { accountLabels } from '../garden/labels.js';

function cues(record) {
  const names = new Map();
  for (const tag of record.tags ?? []) {
    if (tag) names.set('tag:' + tag, 'Shared tag · #' + tag);
  }
  for (const label of accountLabels(record)) {
    const key = label.normalize('NFC').toLowerCase();
    names.set(key, label[0].toUpperCase() + label.slice(1));
  }
  const day = chapterEventDate(record)?.value;
  if (day) names.set('event:' + day, 'Same event date');
  return names;
}

export function pathIndex(records) {
  const rows = new Map(records.filter(eligible).map(r => [r.id, r]));
  const incoming = new Map(), attributes = new Map(), groups = new Map(), counts = new Map();
  function add(index, key, id) {
    if (!index.has(key)) index.set(key, new Set());
    index.get(key).add(id);
  }
  for (const r of rows.values()) {
    for (const ref of r.references ?? []) if (rows.has(ref)) add(incoming, ref, r.id);
    const names = cues(r);
    attributes.set(r.id, names);
    for (const key of names.keys()) add(groups, key, r.id);
  }
  function from(id, nameOrigin = false) {
    const record = rows.get(id);
    if (!record) return [];
    const origin = nameOrigin ? '“'+readingTitle(record)+'”' : 'this memory';
    const links = new Map();
    const include = (other, reason, direct) => {
      if (other !== id && rows.has(other) && !links.has(other))
        links.set(other, { record: rows.get(other), reason, direct });
    };
    for (const other of record.references ?? []) {
      const reciprocal = incoming.get(id)?.has(other);
      const reason = reciprocal ? (nameOrigin ? 'Linked both ways with '+origin : 'Linked both ways') :
        reflection(record) ? (nameOrigin ? 'Source for '+origin : 'Source of this reflection') :
        (nameOrigin ? 'Referenced by '+origin : 'Referenced here');
      include(other, reason, true);
    }
    for (const other of incoming.get(id) ?? [])
      include(other, (reflection(rows.get(other)) ? 'Reflection on ' : 'Mentions ') + origin, true);
    for (const [key, reason] of attributes.get(id)) {
      const clue = !nameOrigin ? reason : key.startsWith('tag:') ?
        '#'+key.slice(4)+' in common with '+origin : reason+' · '+origin;
      for (const other of groups.get(key)) include(other, clue, false);
    }
    counts.set(id, links.size);
    return [...links.values()];
  }
  return { from, count: id => counts.get(id) ?? from(id).length };
}

export function journey() {
  const steps = [];
  return {
    get previous() { return steps.at(-1); },
    follow(from, to) {
      if (from === to) return;
      const loop = steps.indexOf(to);
      if (loop >= 0) steps.length = loop;
      else steps.push(from);
    },
    back: () => steps.pop(),
    clear() { steps.length = 0; },
    prune(allowed) {
      for (let i = steps.length - 1; i >= 0; i--) {
        if (!allowed.has(steps[i])) {
          steps.splice(0, i + 1);
          break;
        }
      }
    },
  };
}
