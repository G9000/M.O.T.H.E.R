import { markerDetail, readingTitle } from './identity.js';

export const esc = s => String(s ?? '').replace(/[&<>"]/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'})[c]);
const paths = {
  check: 'm5 12 4 4L19 6',
  back: 'm14 6-6 6 6 6',
  forward: 'm10 6 6 6-6 6',
  down: 'm6 9 6 6 6-6',
  close: 'm6 6 12 12M6 18 18 6',
  book: 'M12 6Q7 3 2 4v15q5-1 10 1 5-2 10-1V4q-5-1-10 2v14M5 8q2-.2 4 .6M15 8.6q2-.8 4-.6',
  expand: 'M9 4H4v5M15 4h5v5M4 15v5h5m6 0h5v-5',
  shrink: 'M4 9h5V4m6 0v5h5M9 20v-5H4m16 0h-5v5',
  pen: 'm4 16 12-12a2 2 0 0 1 4 4L8 20l-5 1 1-5Zm10-10 4 4',
  link: 'M9 15l6-6M7 11l-2 2a4 4 0 1 0 6 6l2-2M11 7l2-2a4 4 0 1 1 6 6l-2 2',
  photo: 'M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2Zm-2 12 5-5 4 4 3-3 6 6M16 9h.5',
  play: 'M7 4v16l12-8L7 4Z',
  walk: 'M5 21c-1-4 7-4 7-7S5 9 6 5m9 4c0 3 3.5 6 3.5 6S22 12 22 9a3.5 3.5 0 0 0-7 0ZM8 4a2 2 0 1 1-4 0 2 2 0 0 1 4 0Z',
};
export const icon = name => `<svg class="ricon" aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round"><path d="${paths[name]}"/></svg>`;

export function memoryLabel(record, detail = markerDetail(record)) {
  const meta = (record.lifecycle?.state === 'archived' ? 'Archived · ' : '') +
    (record.lifecycle?.consolidatedInto ? 'Consolidated · ' : '') +
    (record.pinned ? '★ ' : '') + (record.keepsake ? 'Keepsake · ' : '') + detail;
  return `<span><b>${esc(readingTitle(record))}</b><small>${esc(meta)}</small></span>${icon('check')}`;
}

export function revealCurrent(list) {
  if (!list.clientHeight || list.scrollHeight <= list.clientHeight) return;
  const row = list.querySelector('[aria-current], [aria-pressed="true"]');
  if (!row) return;
  const bounds = list.getBoundingClientRect();
  const item = row.getBoundingClientRect();
  if (item.top < bounds.top || item.height > list.clientHeight) list.scrollTop += item.top - bounds.top;
  else if (item.bottom > bounds.bottom) list.scrollTop += item.bottom - bounds.bottom;
}

export function fitChoices(index, pane) {
  const list = index.querySelector('.rchoices');
  const current = list.querySelector('[aria-current]');
  const bounds = pane.getBoundingClientRect();
  const trigger = index.getBoundingClientRect();
  const above = trigger.top - bounds.top;
  const below = bounds.bottom - trigger.bottom;
  list.toggleAttribute('data-below', below > above);
  list.style.setProperty('--available', Math.max(above, below) + 'px');
  if (current) list.scrollTop = current.offsetTop - (list.clientHeight - current.offsetHeight) / 2;
}

export function connections(r, available = (_id) => true, limit = Infinity) {
  const links = new Map();
  function add(record, direction) {
    if (record.available === false || !record.id || record.id === r.recordId || !available(record.id)) return;
    const item = links.get(record.id) || { record };
    item[direction] = true;
    links.set(record.id, item);
  }
  if (r.primaryMemory) add(r.primaryMemory, 'primary');
  for (const record of r.references) add(record, 'outgoing');
  for (const record of r.referencedBy) add(record, 'incoming');
  for (const record of r.relatedMemories ?? []) add(record, 'related');
  if (!links.size) return '';
  const letters = new Set(r.witnessAccounts.filter(w => w.relation !== 'self').map(w => w.recordId));
  const link = ({ record: b, incoming, outgoing, primary, related }) => {
    const relation = primary ? 'Consolidated into' : incoming && outgoing ? 'Linked both ways' : outgoing ? 'References' :
      letters.has(b.id) ? 'Reflection on this memory' : related && !incoming ? 'Related memory' : 'Mentioned by';
    const retired = ['retracted', 'superseded', 'cancelled'].includes(b.status);
    const flag = b.lifecycle?.state === 'archived' ? ' · Archived' : b.sourceReview ? ' · Source review needed' : retired ? ` · ${b.status}` : '';
    return `<button data-read="${esc(b.id)}">
      <span><small>${esc(relation + flag)}</small><b>${esc(readingTitle(b))}</b></span>${icon('forward')}</button>`;
  };
  const more = links.size > limit ? `<small>Showing ${limit} of ${links.size} · Open the full record to see all links</small>` : '';
  return `<div class="rlinks" role="group" aria-label="Linked records">${[...links.values()].slice(0,limit).map(link).join('')}</div>${more}`;
}

export function pageWindow(length,at,count=5) {
  if(at<0 || at>=length)return [];
  const start=Math.max(0,Math.min(length-count,at-Math.floor(count/2)));
  return Array.from({length:Math.min(count,length)},(_,n)=>start+n);
}

// Keep the walk order, including across a page of 96 plants. A link can
// leave that order. Only show names from the current authorized selection.
export function navigation(ids, at, snapshotOf, trail) {
  const back = trail.at(-1);
  const entry = index => {
    const id = ids[index];
    const record = id && snapshotOf(id);
    return record?.id === id ? record : null;
  };
  const steps = [-1, 1].map(step => {
    const i = at + step;
    if (at < 0 || i < 0 || i >= ids.length) return '';
    const record = entry(i);
    const label = step === -1 ? 'Previous' : 'Next';
    const edge = icon(step === -1 ? 'back' : 'forward');
    const title = record && readingTitle(record);
    return `<button data-step="${step}" title="${esc(title || label)}">
      ${edge}
      <span><small>${label}</small> <b>${esc(title || 'Memory')}</b></span>
    </button>`;
  }).join('');
  const jump = pageWindow(ids.length, at).map(i => {
    const record = entry(i);
    if (!record) return '';
    return `<button ${i === at ? 'aria-current="page" disabled' : `data-jump="${i}"`}>${memoryLabel(record)}</button>`;
  }).join('');
  const count = `<span class="sg-count">${at + 1} of ${ids.length}</span>`;
  const position = at < 0 ? '' : ids.length > 1 && jump ?
    `<details class="rindex"><summary aria-label="Browse nearby memories, ${at + 1} of ${ids.length}">${icon('book')}${count}${icon('down')}</summary>
      <div class="rchoices memory-list">${jump}</div></details>` : `<div class="rposition">${icon('book')}${count}</div>`;
  const previous = back ? `<button class="rreturn" data-return title="Back to ${esc(back.title)}">${icon('back')}<span>Back to ${esc(back.title)}</span></button>` : '';
  return {
    position,
    previous,
    steps,
  };
}
