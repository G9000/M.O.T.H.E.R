// Places stay in this tab's memory. They name records, so they never reach browser storage.
const LIMIT = 50;
const places = new Map();

export const placeKey = (record, lens) => [record.recordId, record.revision, lens].join(' ');
export const placeIn = key => places.get(key);
const blocksOf = root => [...root.querySelectorAll('.rtext :is(p,h3,li,blockquote)')];

/** Remember the paragraph at the top of the view. Reading to the end forgets it. */
export function leavePlace(key, root, top, bottom) {
  const blocks = blocksOf(root);
  const last = blocks.at(-1);
  if (!last || blocks[0].getBoundingClientRect().top >= top) return;
  if (last.getBoundingClientRect().bottom <= bottom) {
    places.delete(key);
    return;
  }
  const at = blocks.findIndex(el => el.getBoundingClientRect().bottom > top + 8);
  if (at < 2) return;
  places.delete(key);
  places.set(key, at);
  if (places.size > LIMIT) places.delete(places.keys().next().value);
}

export function returnToPlace(key, root) {
  const block = blocksOf(root)[places.get(key) ?? -1];
  if (!block) return;
  block.tabIndex = -1;
  block.focus({ preventScroll: true });
  block.scrollIntoView({ block: 'start' });
}
