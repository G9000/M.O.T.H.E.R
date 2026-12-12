import { eligible, searchPages, snapshotPage, splitClue, tagSuggestions } from './browse.js';
import { searchGarden } from './session.js';
import { chapterEventDate } from './chapters.js';
import { specimen } from './lake.js';
import { fromSnapshot, letter, readingTitle } from './reader.js';

const day = new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short', year: 'numeric', timeZone: 'UTC' });
function event(record) {
  const date = chapterEventDate(record)?.value;
  return date && Number.isFinite(Date.parse(date)) ? day.format(new Date(date)) : null;
}
const saved = (record) =>
  new Date(record.createdAt).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' });
const preview = (text) => (text.length > 660 ? text.slice(0, 660).trimEnd() + '…' : text);
const kindName = {
  memory: 'Memory',
  action: 'Action',
  decision: 'Decision',
  checkpoint: 'Checkpoint',
  task: 'Task',
  artifact: 'Artifact',
};

export function readingRoom({ snapshot, records, scope, read, walk, getFull, changed }) {
  const $ = (selector) => document.querySelector(selector);
  const results = $('#matches'),
    search = $('#clue'),
    article = $('#room article');
  const pages = searchPages(searchGarden);
  let rows = [],
    nextOffset = null,
    selected = null,
    lens = 'owner',
    reading = null,
    timer,
    version = 0,
    queryVersion = 0;
  const byId = (id) => rows.find((r) => r.id === id);
  const ids = () => rows.map((r) => r.id);
  const live = () => Boolean(snapshot().liveRevision && !$('#history').checked);
  const authors = new Set();
  function suggest() {
    $('#tag-suggestions').replaceChildren(...tagSuggestions(records(), search.value).map(tag => {
      const button = document.createElement('button');
      button.textContent = '#' + tag;
      button.onclick = () => {
        search.value = search.value.slice(0, search.value.lastIndexOf('#')) + '#' + tag + ' ';
        search.focus();
        void query(false, null);
      };
      return button;
    }));
  }
  function authorsList() {
    const names = new Set(
      records()
        .map((r) => r.actor)
        .filter(Boolean)
    );
    if (names.size === authors.size && [...names].every((x) => authors.has(x))) return;
    authors.clear();
    $('#authors').replaceChildren(
      ...[...names].sort().map((name) => {
        authors.add(name);
        return new Option(name, name);
      })
    );
  }
  function detail() {
    const row = byId(selected);
    if (!row || !reading) return;
    const data = reading;
    const capture = event(row);
    const witness = lens === 'mother' ? data.witnessAccounts[0] : null;
    const reflection = witness && letter(witness.text);
    article.hidden = false;
    $('#empty').hidden = true;
    $('#category').textContent = [
      reflection?.heading ? 'Highly private' : null,
      row.keepsake ? 'Keepsake' : row.pinned ? 'Pinned' : null,
      kindName[row.kind],
      row.area || 'unclassified',
      !eligible(row) ? (row.sourceReview ? 'Source review needed' : row.status) : null,
    ]
      .filter(Boolean)
      .join('   /   ');
    $('#name').textContent = lens === 'archive' ? row.title : readingTitle(row);
    $('#room-tags').replaceChildren(...(data.tags ?? []).map(tag => {
      const button = document.createElement('button');
      button.textContent = '#' + tag;
      button.onclick = () => {
        search.value = '#' + tag;
        void query(false, null);
        search.focus();
      };
      return button;
    }));
    $('#dates').textContent = (capture ? 'Happened ' + capture : 'Event date unknown') + '   ·   Saved ' + saved(row);
    for (const b of article.querySelectorAll('[data-lens]'))
      b.setAttribute('aria-pressed', String(lens === b.dataset.lens));
    let text, source;
    if (lens === 'archive') {
      const sources = data.sources.map((s) => s.label + ' · ' + s.uri);
      text = sources.join('\n') || 'No source links are stored with this record.';
      source =
        'Revision ' +
        row.revision +
        ' · ' +
        row.actor +
        ' · ' +
        row.status +
        ' · ' +
        data.references.length +
        ' source references';
    } else if (lens === 'mother') {
      text = reflection
        ? preview(reflection.paragraphs.join('\n\n'))
        : data.partial
          ? 'No reflection in this preview.'
          : 'No saved reflection for this account.';
      source = witness
        ? 'Saved assistant interpretation · ' +
          (witness.writer || 'Writer unknown') +
          (data.witnessAccounts.length > 1 ? ' · ' + data.witnessAccounts.length + ' reflections in full record' : '')
        : 'Reflections appear only when explicitly linked to this account.';
    } else if (row.basis === 'model_inference') {
      text = 'This record contains a saved interpretation. Read it under Mother’s eyes.';
      source = 'No owner account is stored in this record.';
    } else {
      const label =
        row.basis === 'owner_statement'
          ? 'Captured account · may be paraphrased'
          : row.basis === 'source'
            ? 'Saved source summary'
            : kindName[row.kind];
      text = preview(data.content);
      source = label + ' · ' + row.actor;
    }
    $('#passage').classList.toggle('rletter', Boolean(reflection));
    $('#passage').textContent = text;
    $('#source').textContent = source + (data.partial && row.truncated ? ' · Preview only' : '');
    $('#why').hidden = !row.matchedWords?.length;
    $('#why').textContent = row.matchedWords?.length
      ? 'Matched ' +
        row.matchedWords.map((t) => '“' + t + '”').join(' · ') +
        (row.matchExcerpt ? '\n' + row.matchExcerpt : '')
      : '';
    $('#visit').hidden = !eligible(row);
    $('#next').hidden = rows.length < 2;
    $('#open').textContent = lens === 'archive' ? 'Sources & revisions' : 'Open full record';
  }
  function clear(message) {
    version++;
    reading = null;
    article.hidden = true;
    $('#empty').hidden = false;
    $('#empty').textContent = message;
    for (const field of ['category', 'name', 'dates', 'room-tags', 'passage', 'source', 'why']) $('#' + field).replaceChildren();
  }
  async function choose(id, move = false) {
    const row = byId(id);
    if (!row) return;
    const ticket = ++version;
    selected = id;
    lens = row.basis === 'model_inference' ? 'mother' : 'owner';
    let active;
    for (const b of results.children) {
      const picked = b.dataset.id === id;
      b.setAttribute('aria-pressed', String(picked));
      if (picked) active = b;
    }
    reading = fromSnapshot(row, records());
    detail();
    if (move) active?.scrollIntoView({ block: 'nearest' });
    const full = await getFull(id).catch(() => null);
    if (ticket !== version) return;
    if (full?.filtered) {
      clear('This record moved outside the current selection. Refresh the view.');
      return;
    }
    if (full) {
      reading = full;
      detail();
    }
  }
  function list(row) {
    const b = document.createElement('button'),
      icon = document.createElement('canvas'),
      line = document.createElement('span');
    b.type = 'button';
    b.dataset.id = row.id;
    b.setAttribute('aria-pressed', String(selected === row.id));
    icon.width = 72;
    icon.height = 84;
    icon.setAttribute('aria-hidden', 'true');
    specimen(icon, row.id);
    const title = document.createElement('b'),
      meta = document.createElement('small');
    title.textContent = readingTitle(row);
    meta.textContent = [
      row.keepsake ? 'Keepsake' : row.pinned ? 'Pinned' : kindName[row.kind],
      event(row) || 'Saved ' + saved(row),
    ].join(' · ');
    line.append(title, meta);
    b.append(icon, line);
    b.onclick = () => {
      void choose(row.id);
      if (matchMedia('(max-width:720px)').matches) article.scrollIntoView({ block: 'nearest' });
    };
    return b;
  }
  async function query(append = false, keepId = selected) {
    clearTimeout(timer);
    suggest();
    const ticket = ++queryVersion;
    pages.cancel();
    authorsList();
    const params = {
      ...scope(),
      ...splitClue(search.value),
      actor: $('#actor').value.trim(),
      kind: $('#kind').value,
      history: $('#history').checked,
      offset: append ? nextOffset : 0,
      limit: 50,
    };
    const filters = [params.kind, params.actor, params.history ? 'History' : ''].filter(Boolean);
    $('#filters summary').textContent = filters.length ? 'Filters (' + filters.length + ')' : 'Filters';
    $('#more').disabled = true;
    if (!append) {
      rows = [];
      results.replaceChildren();
      nextOffset = null;
      $('#more').hidden = true;
      clear('Searching…');
    }
    $('#count').textContent = 'Searching…';
    try {
      if (new TextEncoder().encode(params.clue).length > 320) throw Error('Shorten your clue to 320 bytes or less.');
      if (params.tags.length > 16 || params.tags.some(tag => tag.length > 48)) throw Error('Use up to 16 tags of 48 characters each.');
      const page = live() ? await pages.run(params, snapshot()) : snapshotPage(records(), params);
      if (!page || ticket !== queryVersion) return;
      const seen = new Set(ids());
      const additions = page.records.filter((r) => !seen.has(r.id));
      rows.push(...additions);
      nextOffset = page.nextOffset;
      results.append(...additions.map(list));
      $('#count').textContent = rows.length + ' of ' + page.total + ' · ' + (live() ? 'Full text' : 'Snapshot');
      $('#more').hidden = nextOffset === null;
      $('#more').textContent = 'Show more records';
      if (!rows.length) {
        selected = null;
        clear(
          live()
            ? 'No matching evidence. Try a distinctive word or check your filters.'
            : 'No matches in these snapshot previews. The live Garden can search complete records.'
        );
        return;
      }
      if (!append) void choose(byId(keepId) ? keepId : rows[0].id);
      else results.children[rows.length - additions.length]?.focus({ preventScroll: true });
    } catch (error) {
      if (ticket !== queryVersion) return;
      $('#count').textContent = 'Search unavailable';
      if (!append)
        clear(
          (error.message || 'Search unavailable.') +
            (live() ? ' Use Filters to browse snapshot history instead.' : '')
        );
      $('#more').hidden = false;
      $('#more').textContent = 'Retry search';
    } finally {
      if (ticket === queryVersion) $('#more').disabled = false;
    }
  }
  function debounce() {
    queryVersion++;
    pages.cancel();
    clearTimeout(timer);
    $('#tag-suggestions').replaceChildren();
    rows = [];
    results.replaceChildren();
    $('#more').hidden = true;
    clear('Searching…');
    $('#count').textContent = 'Searching…';
    timer = setTimeout(() => query(false, null), 220);
  }
  search.oninput = $('#actor').oninput = debounce;
  $('#kind').onchange = () => query(false, null);
  $('#history').onchange = () => {
    changed();
    void query(false, null);
  };
  $('#clearFilters').onclick = () => {
    $('#kind').value = $('#actor').value = '';
    $('#history').checked = false;
    $('#filters').open = false;
    changed();
    void query(false, null);
  };
  $('#more').onclick = () => query(nextOffset !== null);
  $('#next').onclick = () => choose(rows[(ids().indexOf(selected) + 1) % rows.length].id, true);
  $('#open').onclick = (e) => read(selected, e.currentTarget, ids(), lens);
  $('#visit').onclick = () => walk(selected);
  for (const b of article.querySelectorAll('[data-lens]'))
    b.onclick = () => {
      lens = b.dataset.lens;
      detail();
    };
  $('#room').addEventListener('keydown', (e) => {
    const button = e.target.closest('#matches button');
    const at = button ? ids().indexOf(button.dataset.id) : -1;
    if (e.target !== search && !button) return;
    if (e.key === 'Enter' && e.target === search) {
      e.preventDefault();
      results.firstElementChild?.focus();
      return;
    }
    const i =
      e.key === 'ArrowDown'
        ? at + 1
        : e.key === 'ArrowUp'
          ? at - 1
          : button && e.key === 'Home'
            ? 0
            : button && e.key === 'End'
              ? rows.length - 1
              : null;
    if (i === null) return;
    e.preventDefault();
    if (i < 0) search.focus();
    else if (results.children[i]) {
      results.children[i].focus();
      void choose(rows[i].id);
    }
  });
  function reset() {
    $('#actor').value = '';
    $('#kind').value = '';
    $('#history').checked = false;
    search.value = '';
    $('#tag-suggestions').replaceChildren();
    selected = null;
    pages.cancel();
    queryVersion++;
    clearTimeout(timer);
    rows = [];
    results.replaceChildren();
    $('#authors').replaceChildren();
    authors.clear();
    clear('');
  }
  return {
    query,
    byId,
    reset,
    get rows() {
      return rows;
    },
    get history() {
      return $('#history').checked;
    },
  };
}
