// All record text goes through textContent or text nodes.
const shapes = {
  menu: 'M3 6h18M3 12h18M3 18h18',
  database: 'M4 6c0-4.7 16-4.7 16 0s-16 4.7-16 0v12c0 4.7 16 4.7 16 0V6M4 12c0 4.7 16 4.7 16 0',
  table: 'M4 4h16a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1M3 9h18M3 14.5h18M9 9v11',
  records: 'M3 5h18v14H3zM3 10h18M3 14.5h18M8 5v14',
  graph: 'M6 9l4-3m4 0 4 3M5 15l5 3m4 0 5-3M9 5a3 3 0 1 0 6 0 3 3 0 1 0-6 0M1 12a3 3 0 1 0 6 0 3 3 0 1 0-6 0M17 12a3 3 0 1 0 6 0 3 3 0 1 0-6 0M9 19a3 3 0 1 0 6 0 3 3 0 1 0-6 0',
  memory: 'M12 21 3.5 12.2C-2 5 7 0 12 6.4 17 0 26 5 20.5 12.2Z',
  checkpoint: 'M5 21V4c5-4 9 4 15 0v10c-6 4-10-4-15 0',
  decision: 'm12 2 10 10-10 10L2 12zM8.5 12l2.2 2.2 4.8-4.8',
  task: 'M18 12v8H4V5h10m-6 6 4 4 9-10',
  action: 'm14 2-11 12h8l-1 8 11-12h-8z',
  artifact: 'M5 3h9l5 5v13H5zM13 3v6h6m-10 4h6m-6 4h4',
  entity: 'M12 2 3 7v10l9 5 9-5V7zM3 7l9 5 9-5m-9 5v10',
  assertion: 'M11 7 14 4a4.3 4.3 0 0 1 6 6l-4 4a4.3 4.3 0 0 1-6-1m3 4-3 3a4.3 4.3 0 0 1-6-6l4-4a4.3 4.3 0 0 1 6 1',
  evidence: 'M4 4h16v16H4zM8 9h2v4H8l1-4m5 0h2v4h-2l1-4',
  proposal: 'M4 4h10M4 9h6M4 14h4m1 6 1-4L20 6l3 3-10 10z',
  pin: 'm14 3 7 7-3 1-4 5v4L4 10h4l5-4zM3 21l6-6',
  assignment: 'M4 20v-2a5 5 0 0 1 5-5h2a5 5 0 0 1 5 5v2M6 7a4 4 0 1 0 8 0 4 4 0 1 0-8 0m10 4 2 2 4-4',
  shield: 'M12 2 4 5v6q0 7 8 11 8-4 8-11V5ZM8.5 11.8l2.3 2.4 4.8-5.2',
  refresh: 'M20 10a8.2 8.2 0 0 0-14-4L3 9m0-5v5h5m-4 5a8.2 8.2 0 0 0 14 4l3-3m0 5v-5h-5',
  keyboard: 'M2 5h20v14H2zM6 9h.1M10 9h.1M14 9h.1M18 9h.1M6 12h.1M10 12h.1M14 12h.1M18 12h.1M8 15.5h8',
  lock: 'M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0v3m-4 5v2',
  search: 'M17.5 10.5a7 7 0 1 1-14 0 7 7 0 1 1 14 0ZM16 16l5 5',
  filters: 'M3 7h4m4 0h10M3 17h10m4 0h4M7 7a2 2 0 1 0 4 0 2 2 0 1 0-4 0m6 10a2 2 0 1 0 4 0 2 2 0 1 0-4 0',
  row: 'M3 5h18v14H3zM3 10h18M3 14h18M5 12h14',
  back: 'M20 12H4m7-7-7 7 7 7',
  panel: 'M3 4h18v16H3zM14 4v16',
  close: 'm6 6 12 12M18 6 6 18',
  left: 'm15 5-7 7 7 7',
  right: 'm9 5 7 7-7 7',
  up: 'm5 15 7-7 7 7',
  down: 'm5 9 7 7 7-7',
  asc: 'M12 20V4m-6 6 6-6 6 6',
  desc: 'M12 4v16m-6-6 6 6 6-6',
  copy: 'M8 8h12v13H8zM4 16V3h12',
  time: 'M4 8a9 9 0 1 1-.5 7M3 4v5h5m4-2v5l3 2',
  code: 'm7 7-5 5 5 5M17 7l5 5-5 5M14 4l-4 16',
  open: 'M4 12h16m-6-6 6 6-6 6',
  check: 'm4 12 5 5L20 6',
};

/** @typedef {'actor' | 'status' | 'size'} SelectorId */
/** @typedef {'panel' | 'prev' | 'next' | 'up' | 'down'} ButtonId */
/** @template T
 * @typedef {T extends 'search' ? HTMLInputElement : T extends 'shortcuts' ? HTMLDialogElement : T extends SelectorId ? HTMLSelectElement : T extends ButtonId ? HTMLButtonElement : HTMLElement} Control
 */
/** @template {string} T
 * @param {T} id
 * @returns {Control<T>}
 */
export function byId(id) {
  const node = document.getElementById(id);
  if (!node) throw new Error('Missing element ' + id);
  return /** @type {Control<T>} */ (node);
}

export function icon(key) {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS(ns, 'path');
  path.setAttribute('d', Object.hasOwn(shapes, key) ? shapes[key] : shapes.artifact);
  svg.append(path);
  return svg;
}

export function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = text;
  return node;
}

export function button(label, className, action, glyph, title) {
  const b = el('button', className, label);
  b.type = 'button';
  if (glyph) b.prepend(icon(glyph));
  if (title) {
    b.title = title;
    if (!label) b.setAttribute('aria-label', title);
  }
  b.addEventListener('click', action);
  return b;
}

export const formatNumber = n => n.toLocaleString();
export const words = s => s ? s.charAt(0).toUpperCase() + s.slice(1).replaceAll('_', ' ') : '—';

const day = new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short', year: 'numeric' });
const stamp = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'medium' });
export function date(value, full = false) {
  const time = new Date(value);
  if (!value || Number.isNaN(time.getTime())) return '—';
  return (full ? stamp : day).format(time);
}

export function badge(status) {
  const s = el('span', 'badge', words(status));
  s.dataset.status = status;
  return s;
}

let toastTimeout;
export function toast(message) {
  const notice = byId('toast');
  notice.textContent = message;
  notice.hidden = false;
  clearTimeout(toastTimeout);
  toastTimeout = setTimeout(() => { notice.hidden = true; }, 2100);
}

export function copy(value, label = 'ID', showLabel = false) {
  return button(showLabel ? 'Copy ' + label : '', showLabel ? 'button small' : 'icon compact', async () => {
    try {
      await navigator.clipboard.writeText(value);
      toast(label + ' copied');
    } catch {
      toast('Clipboard unavailable. Select and copy the text manually.');
    }
  }, 'copy', 'Copy ' + label);
}

export function keyLine(id) {
  const line = el('div', 'key-line');
  line.append(el('code', '', id), copy(id));
  return line;
}

export function typeName(kind) {
  return kind === 'assertion' ? 'Relationship' : words(kind);
}

export function typeLabel(kind) {
  const label = el('span', 'type', typeName(kind));
  label.dataset.kind = kind;
  label.prepend(icon(kind));
  return label;
}

export function displayKey(encoded) {
  return encoded.startsWith('"') ? JSON.parse(encoded) : encoded;
}

export function filterChoices(page, field, current) {
  const values = (field === 'status' ? page.statuses : page.actors) ?? [];
  const choices = values.filter(Boolean);
  if (current && !choices.includes(current)) choices.push(current);
  return choices;
}

export function inventoryPage(catalog, query) {
  const needle = query.search.trim().toLowerCase();
  const rows = catalog.tables.filter(t => t.name.toLowerCase().includes(needle));
  const access = t => Number(t.browse) + Number(t.entries);
  rows.sort((a, b) => {
    const order = query.sort === 'rows' ? a.rows - b.rows :
      query.sort === 'access' ? access(b) - access(a) : a.name.localeCompare(b.name);
    return (query.descending ? -order : order) || a.name.localeCompare(b.name);
  });
  const offset = Math.min(query.offset, Math.max(0, Math.ceil(rows.length / query.limit) - 1) * query.limit);
  return { rows: rows.slice(offset, offset + query.limit), total: rows.length, offset };
}

export const records = 'garden_v1_records';
export const graph = 'garden_current';
export const tables = [
  { table: records, label: 'All records', icon: 'records', kinds: [
    ['memory', 'Memories'], ['checkpoint', 'Checkpoints'], ['decision', 'Decisions'],
    ['task', 'Tasks'], ['action', 'Actions'], ['artifact', 'Artifacts'],
  ] },
  { table: graph, label: 'All objects', icon: 'graph', kinds: [
    ['entity', 'Entities'], ['assertion', 'Relationships'], ['evidence', 'Evidence'],
  ] },
  { table: 'garden_v1_proposals', label: 'Proposals', icon: 'proposal' },
  { table: 'garden_v1_pins', label: 'Pins', icon: 'pin' },
  { table: 'garden_v1_assignments', label: 'Assignments', icon: 'assignment' },
];

export const tableLabel = (table, kind) => {
  const source = tables.find(info => info.table === table);
  return source?.kinds?.find(([id]) => kind === id)?.[1] ?? source?.label ?? 'Tables';
};
