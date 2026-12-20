import { errorMessage } from '../../public/errors.js';
import { archived, eligible, filterCount, resultCount, searchPages, snapshotPage, splitClue, tagSuggestions } from './browse.js';
import { searchGarden } from './session.js';
import { areaName, kindName, letterTitle, readingDate, readingLabel, recordDate, reflection as isReflection } from './identity.js';
import { connections, icon, memoryLabel, revealCurrent } from './reading-nav.js';
import { conversation, conversationHtml } from './conversation.js';
import { fromSnapshot, letter, readingTitle } from './reader.js';
import { matchNote, paragraphs, preview, storyHtml } from './prose.js';
import { narrative, privacyPills } from './privacy.js';
import { story, storyText } from './story.js';

export function readingRoom({ snapshot, records, scope, read, walk, getFull, changed, resetScope, typography }) {
  const $ = (selector) => document.querySelector(selector);
  const results = $('#matches'),
    collection = $('#memory-collection'),
    search = $('#clue'),
    article = $('#room article');
  const shelf = $('#room aside'), browse = $('#browse');
  const narrow = matchMedia('(max-width: 760px)');
  function browseList(open) {
    browse.setAttribute('aria-expanded', String(open));
    if (open) revealCurrent(results);
  }
  function startStory(focus = false) {
    $('.letter').scrollTop = 0;
    if (focus || narrow.matches) $('#name').focus({ preventScroll:true });
    if (narrow.matches) {
      browseList(false);
      article.scrollIntoView({ block: 'start' });
    }
  }
  browse.onclick = () => browseList(browse.getAttribute('aria-expanded') !== 'true');
  search.onfocus = () => {
    $('#filters').open = $('#room-type .rtype').open = false;
    if (narrow.matches) browseList(true);
  };
  $('#room-type').innerHTML = typography.controls();
  $('#room-type').onclick = e => typography.change(e.target.closest('button'));
  document.addEventListener('click', e => {
    if (!(e.target instanceof Element)) return;
    if (!e.target.closest('#room-type')) $('#room-type .rtype').open = false;
    if (!shelf.contains(e.target) && document.activeElement !== search) browseList(false);
  });
  const pages = searchPages(searchGarden);
  /** @type {ReturnType<typeof fromSnapshot> | null} */
  let reading = null;
  let rows = [],
    nextOffset = null,
    selected = null,
    lens = 'owner',
    timer,
    version = 0,
    queryVersion = 0;
  const byId = (id) => rows.find((r) => r.id === id);
  const ids = () => rows.map((r) => r.id);
  const live = () => Boolean(snapshot().liveRevision && !$('#history').checked);
  collection.hidden = !snapshot().liveRevision;
  collection.value = 'living';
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
    const note = story(data.kind === 'memory' ? narrative(data) : data);
    const capture = lens === 'owner' && !isReflection(row) ? conversation(data) : null;
    const witness = lens === 'mother' ? data.witnessAccounts[0] : null;
    const reflection = witness && letter(witness);
    article.hidden = false;
    $('#empty').hidden = true;
    $('#category').textContent = [
      reflection?.heading ? 'Highly private' : null,
      lens === 'archive' ? areaName(row) + ' · ' + kindName(row) : readingLabel(row),
      row.keepsake ? 'Keepsake' : null,
      row.pinned ? 'Pinned' : null,
      archived(data) ? 'Archived' : !eligible(row) ? (row.sourceReview ? 'Source review needed' : row.status) : null,
      data.lifecycle?.consolidatedInto ? 'Consolidated' : null,
    ].filter(Boolean).join(' · ');
    $('#room-privacy').innerHTML = row.kind === 'memory' ? privacyPills(lens === 'mother' && witness ? witness : data) : '';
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
    $('#dates').textContent = (lens === 'archive' ? recordDate(data, true) : readingDate(data, note)) || recordDate(row, true);
    $('#room-letters').hidden = !data.witnessAccounts.length;
    $('#room-letters').textContent = String(data.witnessAccounts.length);
    const linked = witness && witness.relation !== 'self';
    $('#room-letter').hidden = !linked;
    $('#room-letter').textContent = linked ? letterTitle(witness.title) : '';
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
        ? preview(paragraphs(storyText(reflection.note)).join('\n\n'))
        : data.partial
          ? 'No reflection in this preview.'
          : 'No saved reflection for this account.';
      source = witness
        ? (linked ? 'Linked reflection by ' : 'Reflection by ') +
          (witness.writer || 'Writer unknown') +
          (data.witnessAccounts.length > 1 ? ' · ' + data.witnessAccounts.length + ' reflections in full record' : '')
        : 'Reflections appear only when explicitly linked to this account.';
    } else if (isReflection(row)) {
      text = 'This record contains a saved interpretation. Read it under Mother’s eyes.';
      source = 'No owner account is stored in this record.';
    } else {
      const label = capture ? 'Selected conversation' :
        row.basis === 'owner_statement' ? 'Paraphrased from your conversation' :
        row.basis === 'source' ? 'Summary from a source' : kindName(row);
      text = capture ? '' : preview(paragraphs(storyText(note)).join('\n\n'));
      source = label + ' · Recorded by ' + (data.account.writer || 'an unknown writer');
    }
    const displayed = lens === 'owner' && !isReflection(row) ? note : reflection?.note;
    if (capture) $('#passage').innerHTML = conversationHtml(capture, true);
    else if (displayed?.markdown) {
      const excerpt = storyHtml({...displayed, text:preview(displayed.text)});
      $('#passage').innerHTML = '<div class="rtext raccount">' + excerpt + '</div>';
    } else $('#passage').textContent = text;
    $('#source').textContent = source + (data.partial && row.truncated ? ' · Preview only' : '');
    const reason = matchNote(row, !capture && (lens === 'owner' || witness?.relation === 'self') ? text : null);
    $('#why').hidden = !reason;
    $('#why').textContent = reason;
    $('#visit').hidden = !eligible(data);
    $('#next').hidden = rows.length < 2;
    const next = rows[(rows.indexOf(row) + 1) % rows.length];
    $('#next-name').textContent = readingTitle(next);
    $('#next').title = 'Next · ' + readingTitle(next);
    $('#open').innerHTML = icon('book') + (lens === 'archive' ? 'Sources &amp; revisions' : 'Open full record');
    const links = connections(data, id => !data.partial || byId(id) || records().some(r => r.id === id), 3);
    $('#room-links').hidden = !links;
    $('#room-links').innerHTML = links;
  }
  function clear(message) {
    version++;
    reading = null;
    article.hidden = true;
    $('#empty').hidden = false;
    $('#empty').textContent = message;
    for (const field of ['category', 'name', 'dates', 'room-tags', 'room-privacy', 'room-letter', 'room-letters', 'room-links', 'passage', 'source', 'why', 'next-name']) $('#' + field).replaceChildren();
  }
  async function choose(id) {
    const row = byId(id);
    if (!row) return;
    const ticket = ++version;
    if (selected !== id) {
      $('.letter').scrollTop = 0;
      selected = id;
      lens = isReflection(row) ? 'mother' : 'owner';
    }
    for (const b of results.children) {
      const picked = b.dataset.id === id;
      b.setAttribute('aria-pressed', String(picked));
      b.tabIndex = picked ? 0 : -1;
    }
    reading = fromSnapshot(row, records());
    detail();
    revealCurrent(results);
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
    const b = document.createElement('button');
    b.type = 'button';
    b.dataset.id = row.id;
    b.tabIndex = -1;
    b.setAttribute('aria-pressed', String(selected === row.id));
    b.innerHTML = memoryLabel(row);
    b.onclick = (event) => {
      void choose(row.id);
      startStory(event.detail === 0);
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
      collection: collection.value,
      ...splitClue(search.value),
      actor: $('#actor').value.trim(),
      history: $('#history').checked,
      offset: append ? nextOffset : 0,
      limit: 50,
    };
    const filters = filterCount(params);
    $('#filter-label').textContent = filters ? 'Filters (' + filters + ')' : 'Filters';
    $('#filters').toggleAttribute('data-active', filters > 0);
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
      const filtered = Boolean(params.clue || params.tags.length || filters);
      $('#count').textContent = resultCount(rows.length, page.total, filtered);
      $('#more').hidden = nextOffset === null;
      $('#more').textContent = 'Show more records';
      if (!rows.length) {
        selected = null;
        if (!filtered && params.collection === 'archived')
          clear('No archived memories in this view. Archiving a memory preserves its story and removes it from ordinary recall.');
        else if (!filtered && params.collection === 'consolidated')
          clear('No consolidated records in this view. Only explicit links to a primary memory appear here.');
        else clear(live()
          ? 'No matches in this view. Try another word or change what you’re showing.'
          : 'No matches in these snapshot previews. The live Garden can search complete records.');
        return;
      }
      if (!append) void choose(byId(keepId) ? keepId : rows[0].id);
      else {
        results.children[rows.length - additions.length]?.focus();
        detail();
      }
    } catch (error) {
      if (ticket !== queryVersion) return;
      $('#count').textContent = 'Search unavailable';
      if (!append)
        clear(
          errorMessage(error, 'Search unavailable.') +
            (live() && collection.value === 'living' ? ' Use Filters to browse snapshot history instead.' : '')
        );
      $('#more').hidden = false;
      $('#more').textContent = 'Retry search';
    } finally {
      if (ticket === queryVersion) $('#more').disabled = false;
    }
  }
  function debounce() {
    if (narrow.matches && document.activeElement === search) browseList(true);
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
  collection.onchange = () => {
    $('#history').checked = false;
    $('#history').disabled = collection.value !== 'living';
    changed();
    if (narrow.matches) browseList(true);
    void query(false, null);
  };
  $('#history').onchange = () => {
    changed();
    void query();
  };
  $('#clearFilters').onclick = () => {
    $('#actor').value = '';
    $('#history').checked = false;
    $('#filters').open = false;
    $('#filters summary').focus();
    resetScope();
  };
  $('#more').onclick = () => query(nextOffset !== null);
  $('#room-links').onclick = e => {
    const button = e.target.closest('[data-read]');
    if (!button) return;
    const id = button.dataset.read;
    const record = byId(id) || records().find(r => r.id === id);
    if (record || !reading?.partial) read(id, button, ids(), record && isReflection(record) ? 'mother' : 'owner', true);
  };
  $('#visit').innerHTML = icon('walk') + 'Walk there';
  $('#next').innerHTML = '<span>Next</span><b id="next-name"></b>' + icon('forward');
  $('#next').onclick = () => {
    void choose(rows[(ids().indexOf(selected) + 1) % rows.length].id);
    startStory();
  };
  $('#open').onclick = (e) => read(selected, e.currentTarget, ids(), lens);
  $('#visit').onclick = () => walk(selected);
  for (const b of article.querySelectorAll('[data-lens]'))
    b.onclick = () => {
      lens = b.dataset.lens;
      detail();
    };
  $('#room').addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      const menu = $('#room details[open]');
      if (menu) {
        e.preventDefault();
        menu.open = false;
        menu.querySelector('summary').focus();
      } else if (browse.getAttribute('aria-expanded') === 'true') {
        e.preventDefault();
        browseList(false);
        browse.focus();
      }
      return;
    }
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
    collection.value = 'living';
    $('#history').disabled = false;
    $('#actor').value = '';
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
