import {
  badge, button, byId as $, copy, date, displayKey, el, filterChoices, formatNumber as num,
  graph, icon, inventoryPage, records, tableLabel, tables, toast, typeLabel, words,
} from './ui.js';
import { details, heading, historyPanel, rawJson } from './details.js';

const wide = matchMedia('(min-width: 1180px)');
const narrow = matchMedia('(max-width: 870px)');
const catalogId = 'catalog';
const defaults = table => ({
  table, kind: '', actor: '', status: '', search: '', offset: 0, limit: Number($('size').value),
  sort: table === catalogId ? 'name' : 'updated', descending: table !== catalogId,
});
const columns = [
  ['title', 'Title'], ['kind', 'Type'], ['status', 'Status'], ['actor', 'Writer'],
  ['updated', 'Updated'], ['revision', 'Rev.'],
];
const tableColumns = [['name', 'Table name'], ['rows', 'Rows'], ['access', 'Inspection']];
const stack = [];
let query;
let catalog;
let page;
let selected;
let detail;
let tab = 'Details';
let panelOpen = wide.matches;
let session;
let expiry;
let idleMs;
let deadline;
let searchTimer;
let listController;
let rowController;
const counts = new Map();

for (const node of document.querySelectorAll('[data-icon]')) node.prepend(icon(node.getAttribute('data-icon')));

function focusButton(parent, selector) {
  const node = parent.querySelector(selector);
  if (node instanceof HTMLButtonElement) node.focus({ preventScroll: true });
}

const filterFields = /** @type {const} */ ([['actor', 'writer'], ['status', 'status']]);

function gate(title, message) {
  $('gate').replaceChildren(icon('lock'), el('h1', '', title), el('p', '', message), el('code', '', 'mother db'));
  $('gate').hidden = false;
  $('tools').hidden = $('menu').hidden = $('app').hidden = true;
}

function lock(reason = 'Viewer locked') {
  const bearer = session;
  session = null;
  clearTimeout(expiry);
  clearTimeout(searchTimer);
  listController?.abort();
  rowController?.abort();
  $('shortcuts').close();
  gate(reason, 'Run this command in a terminal to open a new private session.');
  $('app').replaceChildren();
  query = catalog = page = selected = detail = null;
  stack.length = 0;
  counts.clear();
  if (bearer) {
    fetch('/api/lock', { method: 'POST', headers: { Authorization: 'Bearer ' + bearer }, keepalive: true }).catch(() => {});
  }
}

function resetExpiry() {
  clearTimeout(expiry);
  deadline = Date.now() + idleMs;
  expiry = setTimeout(() => lock('Session expired'), idleMs);
}

async function post(path, token, value, signal) {
  const response = await fetch('/api/' + path, {
    method: 'POST', cache: 'no-store', credentials: 'omit', referrerPolicy: 'no-referrer', signal,
    headers: { Authorization: 'Bearer ' + token, 'Content-Type': 'application/json' },
    body: value ? JSON.stringify(value) : undefined,
  });
  if (!response.ok) {
    if (response.status === 401 && session) lock('Session expired');
    throw new Error(await response.text());
  }
  return response.json();
}

async function read(value, signal) {
  if (!session) throw new Error('Viewer is locked.');
  const result = await post('inspect', session, value, signal);
  signal.throwIfAborted();
  if (session) resetExpiry();
  return result;
}

function connection(label, state) {
  $('connection').dataset.state = state;
  $('connection').textContent = label;
}

function message(error) {
  return error instanceof Error && !(error instanceof TypeError)
    ? error.message : 'The local owner is unreachable. Check the service and refresh.';
}

function feedback(error) {
  if (!session || error.name === 'AbortError') return;
  connection('Check connection', 'error');
  $('warning').hidden = false;
  $('warning').textContent = message(error);
}

function overlays() {
  const nav = narrow.matches && $('sidebar').classList.contains('open');
  const modal = !wide.matches && !$('inspector').hidden;
  $('scrim').hidden = !(nav || modal);
  $('menu').setAttribute('aria-expanded', String(nav));
  $('main').inert = nav || modal;
  $('sidebar').inert = modal;
  $('inspector').inert = nav;
  $('panel').setAttribute('aria-expanded', String(!$('inspector').hidden));
}

function closeMenu() {
  $('sidebar').classList.remove('open');
  overlays();
}

function clearPanel() {
  rowController?.abort();
  $('record-heading').replaceChildren();
  $('body').replaceChildren();
  $('tabs').replaceChildren();
  detail = null;
}

function closePanel(focus = false) {
  clearPanel();
  $('inspector').hidden = true;
  overlays();
  if (focus) focusButton($('rows'), '.selected button');
}

function dismissPanel() {
  panelOpen = false;
  closePanel(document.activeElement !== $('search'));
  markSelected();
}

function navigation() {
  const container = $('navigation');
  const scroll = container.scrollTop;
  const active = container.contains(document.activeElement) ? document.activeElement?.getAttribute('data-nav') : null;
  container.replaceChildren();
  const group = name => {
    const node = el('div', 'nav-group');
    node.append(el('h2', 'nav-title', name));
    container.append(node);
    return node;
  };
  function item(parent, table, kind, label, glyph, count) {
    const b = button(label, 'nav-item', () => navigate(table, kind), glyph);
    b.dataset.nav = table + '/' + kind;
    if ((query.raw ? catalogId : query.table) === table && query.kind === kind) b.setAttribute('aria-current', 'true');
    if (count != null) b.append(el('span', 'num', num(count)));
    parent.append(b);
    if (b.dataset.nav === active) b.focus({ preventScroll: true });
  }
  let other;
  for (const t of tables) {
    const inventory = catalog.tables.find(v => v.name === t.table && v.browse);
    if (!inventory) continue;
    const parent = t.kinds ? group(t.table === records ? 'Records' : 'Knowledge graph') : (other ??= group('Organization'));
    const known = counts.get(t.table);
    const total = known ? Object.values(known).reduce((a, b) => a + b, 0) : inventory.rows;
    item(parent, t.table, '', t.label, t.icon, total);
    for (const [kind, label] of t.kinds ?? []) {
      item(parent, t.table, kind, label, kind, known ? known[kind] ?? 0 : null);
    }
  }
  const storage = $('storage');
  storage.replaceChildren();
  item(storage, catalogId, '', 'Tables', 'table', catalog.tables.length);
  container.scrollTop = scroll;
}

function workspace() {
  const line = el('div', 'key-line');
  const id = el('code', '', catalog.workspace.id);
  id.title = catalog.workspace.id;
  line.append(id, copy(catalog.workspace.id, 'workspace ID'));
  $('workspace').replaceChildren(el('div', 'workspace-title', 'Workspace'), line);
}

function filters(open) {
  $('filter-box').hidden = !open;
  $('filters').setAttribute('aria-expanded', String(open));
}

function updateControls() {
  const inventory = query.table === catalogId;
  $('title').textContent = query.raw ? 'Table entries' : tableLabel(query.table, query.kind);
  $('table-name').replaceChildren(icon(inventory ? 'database' : 'table'),
    inventory ? 'redb · physical tables' : query.table);
  $('count').textContent = num(page.total);
  $('search').placeholder = inventory ? 'Find a table' : query.raw ? 'Search keys' : 'Search titles, text or IDs';
  $('search').setAttribute('aria-label', inventory ? 'Find a table' : query.raw ? 'Search keys' : 'Search rows');
  $('filters').hidden = inventory || !!query.raw;
  $('panel').hidden = inventory;
  $('panel').disabled = !page.rows.length;
  $('filters').classList.toggle('active', !!(query.actor || query.status));
  $('back').hidden = $('inspector-back').hidden = !stack.length;
  $('chips').replaceChildren();
  for (const [key, label] of filterFields) {
    const choices = filterChoices(page, key, query[key]);
    const options = choices.map(v => new Option(key === 'status' ? words(v) : v, v));
    $(key).replaceChildren(new Option(label === 'writer' ? 'All writers' : 'All statuses', ''), ...options);
    $(key).value = query[key];
    if (query[key]) chip(words(label) + ' · ' + query[key], () => change({ [key]: '' }));
  }
  for (const [key, label] of [['id', 'Row'], ['relatedTo', 'References']]) {
    if (query[key]) chip(label + ' · ' + query[key].slice(0, 8), () => change({ [key]: undefined }));
  }
  $('size').value = String(query.limit);
  $('prev').disabled = page.offset === 0;
  $('next').disabled = page.offset + page.rows.length >= page.total;
  $('range').textContent = page.total ? num(page.offset + 1) + '–' + num(page.offset + page.rows.length) + ' of ' + num(page.total) : '0 results';
}

function chip(label, remove) {
  const c = button(label, 'chip', remove, null, 'Remove ' + label);
  c.append(icon('close'));
  $('chips').append(c);
}

function sortBy(key) {
  const descending = query.sort === key ? !query.descending : ['updated', 'rows', 'revision'].includes(key);
  change({ sort: key, descending });
}

function renderColumns(inventory) {
  const header = el('tr');
  const headers = query.raw ? [['key', 'Key'], ['preview', 'Value preview']] : inventory ? tableColumns : columns;
  for (const [key, label] of headers) {
    const cell = el('th');
    cell.scope = 'col';
    cell.dataset.col = key;
    const sort = button(label, '', () => sortBy(key));
    if (query.sort === key) {
      cell.setAttribute('aria-sort', query.descending ? 'descending' : 'ascending');
      sort.append(icon(query.descending ? 'desc' : 'asc'));
    }
    cell.append(key === 'preview' ? label : sort);
    header.append(cell);
  }
  $('columns').replaceChildren(header);
}

function cell(tr, col, value) {
  const td = el('td');
  td.dataset.col = col;
  td.append(value);
  tr.append(td);
  return td;
}

function tableRow(row) {
  const tr = el('tr');
  const name = el('code', '', row.name);
  cell(tr, 'name', name);
  cell(tr, 'rows', num(row.rows));
  if (row.entries) {
    const keys = () => navigate(row.name, '', { raw: true, sort: 'key', descending: false }, true);
    const open = row.browse ? () => navigate(row.name, '', {}, true) : keys;
    const actions = el('span', 'storage-actions');
    if (row.browse) actions.append(button('Rows', 'link', open, null, 'Browse ' + row.name));
    actions.append(button('Keys', 'link', keys, null, 'Inspect keys in ' + row.name));
    cell(tr, 'access', actions);
    tr.addEventListener('click', event => { if (!event.target.closest('button')) open(); });
  } else {
    cell(tr, 'access', el('span', 'muted', 'Count only'));
  }
  return tr;
}

function dataRow(row) {
  const tr = el('tr');
  tr.dataset.id = row.id;
  const choose = () => select(row.id, true);
  if (query.raw) {
    const display = row.label ? row.label + '…' : displayKey(row.id);
    cell(tr, 'key', button(display, 'row-title mono', choose, null, display));
    cell(tr, 'preview', el('code', '', row.preview + (row.truncated ? '…' : '')));
    tr.addEventListener('click', e => { if (!e.target.closest('button') && !window.getSelection()?.toString()) choose(); });
    return tr;
  }
  const title = button(row.title, 'row-title', choose, null, row.title);
  const label = cell(tr, 'title', title);
  const id = el('code', 'row-key', row.id.slice(0, 8));
  id.title = row.id;
  label.append(id);
  cell(tr, 'kind', typeLabel(row.kind));
  cell(tr, 'status', badge(row.status));
  cell(tr, 'actor', row.actor || '—').title = row.actor;
  cell(tr, 'updated', date(row.updatedAt)).title = date(row.updatedAt, true);
  cell(tr, 'revision', row.revision == null ? '—' : num(row.revision));
  tr.addEventListener('click', e => {
    if (!e.target.closest('button') && !window.getSelection()?.toString()) choose();
  });
  return tr;
}

function renderTable(resetScroll) {
  const inventory = query.table === catalogId;
  renderColumns(inventory);
  $('rows').replaceChildren(...page.rows.map(inventory ? tableRow : dataRow));
  $('results').setAttribute('aria-label', inventory ? 'Storage tables' : $('title').textContent);
  if (resetScroll) $('scroll').scrollTop = 0;
  if (page.rows.length) {
    $('empty').hidden = true;
    return;
  }
  const filtered = !!(query.search || query.status || query.actor || query.id || query.relatedTo);
  const emptyTitle = query.relatedTo && !query.search ? 'No rows reference this one' : filtered ? 'No matches' : 'No rows yet';
  $('empty').hidden = false;
  $('empty').replaceChildren(icon(filtered ? 'search' : 'table'), el('h2', '', emptyTitle));
  if (filtered) $('empty').append(button('Clear filters', 'link', () => {
    $('search').value = '';
    $('search').setCustomValidity('');
    change({ search: '', status: '', actor: '', id: undefined, relatedTo: undefined });
  }));
}

async function loadCounts(signal) {
  for (const table of [records, graph]) {
    if (counts.has(table) || !catalog.tables.some(t => t.name === table)) continue;
    const summary = await read({ op: 'rows', table, limit: 1 }, signal);
    if (signal.aborted) return;
    counts.set(table, summary.kinds);
    navigation();
  }
}

function currentRow() {
  if (!selected) return null;
  return {
    id: selected, open: !$('inspector').hidden, tab,
    revision: detail?.historical ? detail.summary.revision : undefined,
    bodyTop: $('body').scrollTop, panelTop: $('inspector').scrollTop,
  };
}

/** @typedef {ReturnType<typeof currentRow>} RowView */
/** @param {{refresh?:boolean, restore?:RowView, open?:boolean, resetScroll?:boolean, position?:number}} [options] */
async function load({ refresh = false, restore = null, open = false, resetScroll = true, position = -1 } = {}) {
  const pending = searchTimer === undefined ? undefined : takeSearch();
  if (query && pending !== undefined && pending !== query.search) {
    query = { ...query, search: pending, offset: 0 };
    position = -1;
    restore = null;
    resetScroll = true;
  }
  listController?.abort();
  listController = new AbortController();
  const { signal } = listController;
  const stepping = position >= 0;
  const focusRow = stepping && $('rows').contains(document.activeElement);
  page = selected = null;
  $('panel').disabled = $('prev').disabled = $('next').disabled = true;
  if (stepping) {
    clearPanel();
    $('up').disabled = $('down').disabled = true;
    $('position').textContent = 'Reading row…';
  } else {
    closePanel();
  }
  $('warning').hidden = true;
  $('main').setAttribute('aria-busy', 'true');
  $('rows').inert = true;
  try {
    if (!catalog || refresh) {
      catalog = await read({ op: 'catalog' }, signal);
      if (signal.aborted) return;
      counts.clear();
      workspace();
      if (!query) query = defaults(catalog.tables.some(t => t.name === records) ? records : graph);
    }
    const inventory = query.table === catalogId;
    const { table, search, limit, offset, descending } = query;
    const request = query.raw ? { op: 'entries', table, search, limit, offset, descending } : { op: 'rows', ...query };
    const newPage = inventory ? inventoryPage(catalog, query) : await read(request, signal);
    if (signal.aborted) return;
    page = newPage;
    query.offset = page.offset;
    if (page.kinds) counts.set(table, page.kinds);
    connection('Live', 'live');
    navigation();
    updateControls();
    renderTable(resetScroll);
    const row = stepping ? page.rows[Math.min(position - page.offset, page.rows.length - 1)]
      : restore ? page.rows.find(r => r.id === restore.id) : page.rows[0];
    selected = inventory ? null : row?.id;
    if (restore && !row) {
      $('warning').textContent = 'The previous row is no longer on this page. Select a row to inspect it.';
      $('warning').hidden = false;
      $('panel').disabled = true;
      markSelected();
    } else if (selected && (restore ? restore.open : open || (panelOpen && (wide.matches || stepping)))) {
      if (restore) tab = restore.tab;
      select(selected, open, restore?.revision, restore);
    } else {
      if (stepping) closePanel();
      markSelected();
    }
    if (refresh) toast('Data refreshed');
    loadCounts(signal).catch(() => {
      if (signal.aborted || !session) return;
      $('warning').textContent = 'Some collection counts are unavailable. Refresh to try again.';
      $('warning').hidden = false;
    });
  } catch (error) {
    if (signal.aborted) return;
    feedback(error);
    if (session) {
      closePanel();
      selected = null;
      page = null;
      $('rows').replaceChildren();
      $('count').textContent = '—';
      $('range').textContent = 'Unavailable';
      $('panel').disabled = $('prev').disabled = $('next').disabled = true;
      $('empty').hidden = true;
    }
  } finally {
    if (!signal.aborted && session) {
      $('main').setAttribute('aria-busy', 'false');
      $('rows').inert = false;
      if (stepping && selected) revealRow(focusRow && document.activeElement === document.body);
    }
  }
}

function change(updates) {
  if (!query) return;
  query = { ...query, offset: 0, ...updates };
  load();
}

function navigate(table, kind = '', options = {}, remember = false) {
  const pending = searchTimer === undefined ? undefined : takeSearch();
  if (remember) {
    const edited = pending !== undefined && pending !== query.search;
    stack.push({
      query: edited ? { ...query, search: pending, offset: 0 } : { ...query },
      row: edited ? null : currentRow(), panelOpen,
      scroll: edited ? 0 : $('scroll').scrollTop, left: $('scroll').scrollLeft,
    });
    if (stack.length > 40) stack.shift();
  } else {
    stack.length = 0;
  }
  closeMenu();
  filters(false);
  query = { ...defaults(table), kind, ...options };
  tab = 'Details';
  $('search').value = '';
  $('search').setCustomValidity('');
  load({ open: !!options.id });
}

async function goBack() {
  const previous = stack.pop();
  if (!previous) return;
  clearTimeout(searchTimer);
  searchTimer = undefined;
  query = previous.query;
  tab = 'Details';
  panelOpen = previous.panelOpen;
  $('search').value = query.search;
  $('search').setCustomValidity('');
  await load({ restore: previous.row });
  if (session && query === previous.query) {
    $('scroll').scrollTop = previous.scroll;
    $('scroll').scrollLeft = previous.left;
  }
}

function markSelected() {
  for (const row of $('rows').children) {
    const active = row.getAttribute('data-id') === selected && !$('inspector').hidden;
    row.classList.toggle('selected', active);
    row.querySelector('.row-title')?.setAttribute('aria-expanded', String(active));
  }
  const index = page?.rows.findIndex(row => row.id === selected) ?? -1;
  const position = index < 0 ? -1 : page.offset + index;
  $('up').disabled = position <= 0;
  $('down').disabled = position < 0 || position + 1 >= page.total;
  if (position >= 0) $('position').textContent = 'Row ' + num(position + 1) + ' of ' + num(page.total);
}

/** @param {RowView} restore */
function restorePosition(restore) {
  if (!restore) return;
  $('body').scrollTop = restore.bodyTop;
  $('inspector').scrollTop = restore.panelTop;
}

/** @param {RowView} [restore] */
async function select(id, reveal = false, revision = undefined, restore = null) {
  if (!page || !id) return;
  if (reveal) panelOpen = true;
  $('panel').disabled = false;
  selected = id;
  clearPanel();
  rowController = new AbortController();
  const { signal } = rowController;
  const opening = $('inspector').hidden;
  $('inspector').hidden = false;
  $('inspector').scrollTop = 0;
  overlays();
  if (opening && !wide.matches) $('close').focus();
  markSelected();
  $('body').replaceChildren(el('p', 'muted', 'Reading row…'));
  try {
    if (query.raw) {
      const entry = await read({ op: 'entries', table: query.table, key: id }, signal);
      if (signal.aborted) return;
      const key = displayKey(entry.keyJson);
      const line = el('div', 'raw-head');
      line.append('Key', copy(key, 'key', true));
      $('record-heading').replaceChildren(line, el('code', 'raw-key', key));
      $('body').replaceChildren();
      $('body').scrollTop = 0;
      rawJson($('body'), entry.valueJson);
      restorePosition(restore);
      return;
    }
    const result = await read({ op: 'row', table: query.table, id, revision }, signal);
    if (signal.aborted) return;
    detail = result;
    heading(detail, () => select(id));
    renderDetail(restore);
  } catch (error) {
    if (signal.aborted || !session) return;
    $('body').replaceChildren(el('p', 'warning', message(error)), button(revision ? 'Return to current row' : 'Try again', 'link', () => select(id)));
  }
}

/** @param {RowView} [restore] */
async function renderDetail(restore = null) {
  rowController?.abort();
  rowController = new AbortController();
  const { signal } = rowController;
  const table = query.table;
  const available = table === graph || table === records ? ['Details', 'JSON', 'History'] : ['Details', 'JSON'];
  if (!available.includes(tab)) tab = 'Details';
  const switchTab = value => {
    tab = value;
    renderDetail();
    focusButton($('tabs'), '[aria-pressed=true]');
  };
  const revision = n => {
    if (n === null) return switchTab('History');
    tab = 'Details';
    select(selected, false, n);
  };
  $('tabs').replaceChildren(...available.map(value => {
    const b = button(value, '', () => switchTab(value), { Details: 'row', JSON: 'code', History: 'time' }[value]);
    b.setAttribute('aria-pressed', String(value === tab));
    return b;
  }));
  if (tab === 'History') {
    $('body').replaceChildren(el('p', 'muted', 'Reading revisions…'));
    try {
      const data = await read({ op: 'history', table, id: selected }, signal);
      if (!signal.aborted) historyPanel(data, detail, revision);
    } catch (error) {
      if (!signal.aborted && session) $('body').replaceChildren(el('p', 'warning', message(error)));
    }
  } else {
    details({ detail, table, tab, revision,
      follow: link => navigate(link.table, '', { id: link.id }, true),
      related: () => navigate(table, '', { relatedTo: selected }, true),
    });
  }
  if (!signal.aborted && session) restorePosition(restore);
}

function move(direction) {
  if (!page || query.table === catalogId || !page.rows.length) return;
  const current = page.rows.findIndex(r => r.id === selected);
  const next = $('inspector').hidden ? Math.max(0, current) : current + direction;
  const position = page.offset + next;
  if (position < 0 || position >= page.total) return;
  if (!page.rows[next]) {
    query = { ...query, offset: Math.floor(position / query.limit) * query.limit };
    load({ position });
    return;
  }
  select(page.rows[next].id, true);
  revealRow($('rows').contains(document.activeElement));
}

function revealRow(focus) {
  const active = $('rows').querySelector('.selected');
  active?.scrollIntoView({ block: 'nearest' });
  if (active && wide.matches && focus) focusButton(active, 'button');
}

function takeSearch() {
  clearTimeout(searchTimer);
  searchTimer = undefined;
  const value = $('search').value;
  if (new TextEncoder().encode(value).length > 320) {
    $('search').setCustomValidity('Search must be at most 320 UTF-8 bytes.');
    $('search').reportValidity();
    return;
  }
  $('search').setCustomValidity('');
  return value;
}

function search() {
  const value = takeSearch();
  if (value !== undefined) change({ search: value });
}

function refresh() {
  if (session) load({ refresh: true, restore: currentRow(), resetScroll: false });
}

$('search').addEventListener('input', event => {
  clearTimeout(searchTimer);
  searchTimer = event.isComposing ? undefined : setTimeout(search, 200);
});
$('search').addEventListener('keydown', event => {
  if (event.key === 'Enter' && !event.isComposing) search();
});
$('size').onchange = () => change({ limit: Number($('size').value) });
$('prev').onclick = () => change({ offset: Math.max(0, page.offset - query.limit) });
$('next').onclick = () => change({ offset: page.offset + query.limit });
$('refresh').onclick = refresh;
$('back').onclick = $('inspector-back').onclick = goBack;
$('up').onclick = () => move(-1);
$('down').onclick = () => move(1);
$('panel').onclick = () => $('inspector').hidden ? select(selected, true) : dismissPanel();
$('close').onclick = dismissPanel;
$('lock').onclick = () => lock();
$('keys').onclick = () => $('shortcuts').showModal();
$('menu').onclick = () => {
  if (!wide.matches && !$('inspector').hidden) dismissPanel();
  $('sidebar').classList.toggle('open');
  overlays();
};
$('scrim').onclick = () => $('sidebar').classList.contains('open') ? closeMenu() : dismissPanel();
$('filters').onclick = () => filters($('filter-box').hidden);
for (const [key] of filterFields) $(key).onchange = () => change({ [key]: $(key).value });
$('reset-filters').onclick = () => change({ status: '', actor: '' });
document.addEventListener('click', event => {
  if (session && event.target instanceof Element && !event.target.closest('#filters, #filter-box')) filters(false);
});
document.addEventListener('keydown', event => {
  if (!session || !(event.target instanceof Element) || $('shortcuts').open || event.altKey || event.ctrlKey || event.metaKey || event.isComposing) return;
  if (event.key === 'Escape') {
    if (!$('filter-box').hidden) filters(false);
    else if ($('sidebar').classList.contains('open')) closeMenu();
    else if (!$('inspector').hidden && event.target !== $('search')) dismissPanel();
    return;
  }
  if (event.target.closest('input, select, textarea')) return;
  if (event.key === '/') {
    event.preventDefault();
    if (!wide.matches && !$('inspector').hidden) dismissPanel();
    closeMenu();
    $('search').focus();
    $('search').select();
  } else if (event.key === '?') $('shortcuts').showModal();
  else if (event.key.toLowerCase() === 'r') refresh();
  else if (['ArrowUp', 'ArrowDown'].includes(event.key) && !$('sidebar').classList.contains('open')) {
    event.preventDefault();
    move(event.key === 'ArrowUp' ? -1 : 1);
  } else if (event.key === 'Enter' && !event.target.closest('button') && selected) select(selected, true);
});
wide.addEventListener('change', () => {
  if (!session) return;
  if (!wide.matches && document.activeElement === $('search')) return dismissPanel();
  closeMenu();
  if (wide.matches) {
    if (panelOpen && selected && $('inspector').hidden) select(selected);
  } else if (!$('inspector').hidden && !$('inspector').contains(document.activeElement)) {
    $('close').focus({ preventScroll: true });
  }
});
narrow.addEventListener('change', () => { if (session) closeMenu(); });
document.addEventListener('visibilitychange', () => {
  if (session && Date.now() >= deadline) lock('Session expired');
});
window.addEventListener('pagehide', () => { if (session) lock(); });
window.addEventListener('hashchange', () => { if (location.hash) location.reload(); });

async function start() {
  const ticket = location.hash.slice(1);
  history.replaceState(null, '', '/');
  if (!ticket) {
    gate('Private database viewer', 'Run this command in a terminal to open a new private session.');
    return;
  }
  try {
    const auth = await post('session', ticket);
    session = auth.session;
    idleMs = auth.idleSeconds * 1000;
    resetExpiry();
    $('filename').textContent = auth.filename;
    $('filename').title = auth.filename;
    $('gate').hidden = true;
    $('tools').hidden = $('menu').hidden = $('app').hidden = false;
    await load();
  } catch {
    gate('This link is unavailable', 'Links expire after two minutes and work once. Open a new one from your terminal.');
  }
}

start();
