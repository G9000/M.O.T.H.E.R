import { errorMessage } from '../../public/errors.js';
import {
  buildCollection, timeline, placed, preservation, composeLetter, letterSources, letterText, collectionState, maxSources,
} from './collection-data.js';
import { compareBackup, inspectBundle } from './collection-backup.js';
import { attachmentBlob } from './session.js';
import { describe } from './media.js';
import { parseChapter } from './chapters.js';
import { readingTitle } from './identity.js';
import { preview as opening } from './prose.js';
import { storyPreview } from './story.js';

const dateFormat = new Intl.DateTimeFormat(undefined, {dateStyle: 'medium'});
const eventFormat = new Intl.DateTimeFormat(undefined, {day: 'numeric', month: 'short', timeZone: 'UTC'});
const monthFormat = new Intl.DateTimeFormat(undefined, {month: 'long', timeZone: 'UTC'});
const saved = record => Number.isFinite(Date.parse(record.createdAt)) ? dateFormat.format(new Date(record.createdAt)) : 'date unknown';
const number = n => n.toLocaleString();
const count = (n, singular, plural = singular + 's') => number(n) + ' ' + (n === 1 ? singular : plural);

function el(tag, text, className) {
  const node = document.createElement(tag);
  if (text != null) node.textContent = text;
  if (className) node.className = className;
  return node;
}

function button(text, onclick, style = 'minor') {
  const node = el('button', text, 'gc-' + style);
  node.type = 'button';
  node.onclick = () => onclick(node);
  return node;
}

function label(name, input) {
  const field = el('label', name, 'gc-field');
  field.append(input);
  return field;
}

function status() {
  const output = el('p', '', 'gc-meta');
  output.setAttribute('role', 'status');
  return output;
}

function select(name, items, value, change) {
  const input = el('select');
  for (const [key, text] of items) input.add(new Option(text, key));
  input.value = value ?? '';
  if (input.selectedIndex < 0) input.selectedIndex = 0;
  input.onchange = () => change(input.value);
  return label(name, input);
}

function search(value, change) {
  const input = el('input');
  input.type = 'search';
  input.autocomplete = 'off';
  input.spellcheck = false;
  input.value = value ?? '';
  input.placeholder = 'Name, place or phrase';
  input.oninput = () => change(input.value);
  return label('Find in these accounts', input);
}

function openRecord(read, record, order) {
  return button(readingTitle(record), node => read(record.id, node, order), 'record');
}

function connections(read, entry) {
  const {incoming, outgoing, unavailable} = entry;
  const details = el('details', null, 'gc-links');
  const links = incoming.length + outgoing.length;
  details.append(el('summary', count(links, 'connection') + (unavailable ? ' · ' + unavailable + ' unavailable' : '')));
  for (const [name, accounts] of [['Cites', outgoing], ['Cited by', incoming]]) {
    if (!accounts.length) continue;
    const order = accounts.map(a => a.id);
    details.append(el('p', name, 'gc-meta'));
    for (const account of accounts) details.append(openRecord(read, account, order));
  }
  if (unavailable) details.append(el('p', 'Some references are outside this view or no longer current.', 'gc-meta'));
  return details;
}

function preview(entry) {
  const sample = opening(storyPreview(entry.record, entry.text).replace(/\s+/g, ' '), 210);
  const shortened = entry.record.truncated && !sample.endsWith('…');
  return el('p', sample ? sample + (shortened ? '…' : '') : 'Open the full record to inspect its text.', 'gc-excerpt');
}

function attachment(item, active, urls) {
  const {title, kind} = describe(item);
  const box = el('figure');
  const show = button('Show ' + (kind === 'image' ? 'photo' : kind) + ' · ' + title, async node => {
    node.disabled = true;
    try {
      const blob = item.blob ?? await attachmentBlob(item.sha256);
      if (!active()) return;
      if (!blob) throw Error();
      const tag = kind === 'audio' || kind === 'video' ? kind : 'img';
      const media = el(tag);
      const url = URL.createObjectURL(blob);
      urls.push(url);
      media.src = url;
      if (tag === 'img') media.alt = title;
      else media.controls = true;
      box.replaceChildren(media, el('figcaption', title + ' · ' +
        (item.variant === 'derivative' ? 'Stripped copy' : 'Original'), 'gc-meta'));
    } catch {
      if (active()) box.replaceChildren(el('p', 'This attachment could not be opened. The account is still available.'));
    }
  }, 'text');
  box.append(show);
  return box;
}

function dateMark({date, written}) {
  const marker = el('div', null, 'gc-mark');
  const value = date?.value ?? written?.value ?? '';
  const precise = value.length > 4;
  if (precise) {
    const time = el('time', (value.length > 7 ? eventFormat : monthFormat).format(new Date(value)));
    time.dateTime = value;
    marker.append(time);
  }
  let origin = 'Event date unknown';
  if (date) origin = date.source === 'owner' ? 'Owner date' : 'Conversation date';
  else if (value) origin = precise ? 'Written in the story' : 'Year written in the story';
  marker.append(el('small', origin));
  return marker;
}

function showTimeline(root, data, filter, {read, workspaceId, generation}) {
  const tools = el('div', null, 'gc-tools');
  const list = el('div', null, 'gc-events');
  const note = status();
  const chapterNote = status();
  const more = button('Show more', () => render(limit + 24));
  const urls = [];
  let version = 0, limit = 24, request = 0;
  function release() {
    version++;
    for (const url of urls) URL.revokeObjectURL(url);
    urls.length = 0;
  }
  function render(n = 24) {
    limit = n;
    release();
    const current = version;
    const entries = timeline(data, filter);
    const order = entries.map(entry => entry.record.id);
    const dated = entries.filter(entry => entry.date).length;
    const written = entries.filter(entry => entry.written).length;
    const chapter = filter.chapter;
    clearChapter.hidden = !chapter;
    if (chapter) {
      const outside = chapter.records.filter(id => !data.entries.has(id)).length;
      chapterNote.textContent = chapter.name + (outside ? ' · ' + outside + ' unavailable in this view' : '');
    } else chapterNote.textContent = '';
    note.textContent = entries.length ? count(entries.length, 'account') + ' · ' +
      dated + ' dated · ' + (written ? written + ' placed by the story · ' : '') +
      (entries.length - dated - written) + ' undated' :
      'No matching accounts in this view. Check the year or search another phrase.';
    list.replaceChildren();
    let previous;
    for (const entry of entries.slice(0, limit)) {
      const {record} = entry;
      const year = placed(entry).slice(0, 4) || 'Undated';
      if (year !== previous) list.append(el('h3', year));
      previous = year;
      const row = el('article', null, 'gc-event');
      const card = el('div', null, 'gc-description');
      card.append(openRecord(read, record, order),
        el('p', 'Saved ' + saved(record) + ' · ' + (record.actor || 'Unknown recorder') +
          ' · ' + entry.credit + (record.keepsake ? ' · Keepsake' : ''), 'gc-meta'), preview(entry));
      for (const item of entry.media) card.append(attachment(item, () => version === current, urls));
      if (entry.outgoing.length || entry.incoming.length || entry.unavailable) card.append(connections(read, entry));
      row.append(dateMark(entry), card);
      list.append(row);
    }
    more.hidden = entries.length <= limit;
  }
  const years = [...new Set([...data.entries.values()].map(e => placed(e).slice(0, 4)).filter(Boolean))].sort().reverse();
  if (!years.includes(filter.year) && filter.year !== 'unknown') filter.year = '';
  const update = key => value => {request++; filter[key] = value; render();};
  tools.append(search(filter.q, update('q')), select('Year',
    [['', 'All years'], ...years.map(y => [y, y]), ['unknown', 'Undated']], filter.year, update('year')),
    select('Show', [['', 'All accounts'], ['media', 'With media'], ['linked', 'Connected accounts'],
      ['reflections', 'Saved reflections']], filter.kind, update('kind')));
  const labels = [...new Set([...data.entries.values()].flatMap(entry => [...entry.labels]))].sort();
  if (!labels.includes(filter.label)) filter.label = '';
  if (labels.length) tools.append(select('Labels as written',
    [['', 'All labels'], ...labels.map(value => [value, value])], filter.label, update('label')));
  const chapterFile = el('input');
  chapterFile.type = 'file';
  chapterFile.accept = '.json,application/json';
  chapterFile.hidden = true;
  const clearChapter = button('Clear chapter', () => {request++; delete filter.chapter; render();}, 'text');
  const selection = el('div', null, 'gc-row');
  chapterFile.onchange = async () => {
    const file = chapterFile.files[0];
    if (!file) return;
    chapterFile.value = '';
    const own = ++request;
    try {
      if (file.size > 16384) throw Error('Choose a chapter file up to 16 KiB.');
      const chapter = parseChapter(await file.text(), workspaceId, generation ?? null);
      if (own !== request) return;
      filter.chapter = chapter;
      render();
    } catch (error) {
      if (own === request) chapterNote.textContent = (filter.chapter ? filter.chapter.name + ' · ' : '') +
        (error instanceof SyntaxError || error instanceof DOMException ? 'Could not read this chapter file.' : errorMessage(error));
    }
  };
  selection.append(button('Open a chapter file', () => chapterFile.click(), 'text'), chapterFile, chapterNote, clearChapter);
  root.append(tools, selection, note, list, more);
  render();
  return () => {request++; release();};
}

function protect(state, dirty) {
  state.warn ??= event => {event.preventDefault(); event.returnValue = true;};
  if (dirty()) window.addEventListener('beforeunload', state.warn);
  else window.removeEventListener('beforeunload', state.warn);
}

function showLetters(root, data, local, read, changed) {
  const {selection, letters} = local;
  for (const id of selection) if (!data.entries.get(id)?.text) selection.delete(id);
  const spread = el('div', null, 'gc-spread');
  const shelf = el('div', null, 'gc-shelf');
  const paper = el('div', null, 'gc-paper');
  const list = el('div');
  const choices = el('div', null, 'gc-tools');
  const message = status();
  const prompt = status();
  const more = button('More accounts', () => renderChoices(limit + 8));
  let limit = 8;

  function selected() {
    prompt.textContent = selection.size ? count(selection.size, 'source') + ' selected · up to ' + maxSources :
      'Choose accounts in the order you want them to appear.';
    compose.disabled = !selection.size;
    clear.hidden = !selection.size;
  }

  function renderChoices(n = 8) {
    limit = n;
    const matches = timeline(data, letters).filter(e => letters.kind !== 'selected' || selection.has(e.record.id));
    const order = matches.map(e => e.record.id);
    list.replaceChildren();
    if (!matches.length) list.append(el('p', 'No matching sources in this view.', 'gc-meta'));
    for (const entry of matches.slice(0, limit)) {
      const {record} = entry;
      const row = el('div', null, 'gc-choice');
      const box = el('input');
      box.type = 'checkbox';
      box.checked = selection.has(record.id);
      box.disabled = !entry.text;
      box.setAttribute('aria-label', 'Choose ' + readingTitle(record));
      box.onchange = () => {
        if (box.checked && selection.size >= maxSources) {
          box.checked = false;
          prompt.textContent = 'Choose up to ' + maxSources + ' sources. Clear one to make room.';
          return;
        }
        if (box.checked) selection.add(record.id);
        else selection.delete(record.id);
        selected();
        if (letters.kind === 'selected') renderChoices(limit);
      };
      const source = el('div');
      source.append(openRecord(read, record, order),
        el('p', entry.credit + ' · ' + (record.actor || 'Unknown recorder') + ' · ' + saved(record), 'gc-meta'));
      if (!entry.text) source.append(el('p', 'Cannot draft from an incomplete source.', 'gc-meta'));
      if (entry.incoming.length || entry.outgoing.length || entry.unavailable) source.append(connections(read, entry));
      row.append(box, source);
      list.append(row);
    }
    more.hidden = matches.length <= limit;
  }

  function mayReplace() {
    return !local.draft?.dirty || window.confirm('Discard the unsaved letter? Cancel to keep it.');
  }
  function showDraft() {
    changed();
    selected();
    const draft = local.draft;
    compose.textContent = draft ? 'Replace draft' : 'Compose a letter';
    paper.replaceChildren();
    if (!draft) {
      const witness = timeline(data, {kind: 'reflections'})[0];
      if (witness) {
        paper.append(el('p', 'From the saved reflections', 'gc-kicker'), openRecord(read, witness.record, [witness.record.id]),
          preview(witness), el('p', 'Recorded by ' + (witness.record.actor || 'unknown') + ' · ' + saved(witness.record), 'gc-meta'));
        if (witness.incoming.length || witness.outgoing.length || witness.unavailable) paper.append(connections(read, witness));
      } else {
        paper.append(el('h3', 'A page for your words'),
          el('p', 'There are no saved reflections in this view. You can start with an account and add your own words.', 'gc-excerpt'));
      }
      paper.append(el('p', 'Each draft uses labeled excerpts. Edits stay in this tab until you download a private copy. Your original records stay unchanged.', 'gc-meta'));
      return;
    }
    const clearDraft = button('Discard draft', () => {
      if (!mayReplace()) return;
      local.draft = null;
      message.textContent = 'Letter discarded.';
      showDraft();
    }, 'text');
    const sources = letterSources(draft, data);
    if (sources.some(s => s.state === 'unavailable')) {
      paper.append(el('h3', 'Draft set aside'),
        el('p', 'A source is no longer visible. This draft stays in memory until all its sources are available again or you discard it.'),
        clearDraft);
      return;
    }
    const body = el('textarea');
    body.rows = 14;
    body.maxLength = 64000;
    body.value = draft.body;
    body.autocomplete = 'off';
    body.spellcheck = false;
    const warning = status();
    const savedCopy = button('I saved this copy', () => {
      draft.dirty = false;
      savedCopy.hidden = true;
      dirtyNotice();
    }, 'text');
    savedCopy.hidden = true;
    function dirtyNotice() {
      warning.textContent = (draft.edited ? 'Owner-edited letter' : 'Local composition') +
        (draft.dirty ? ' · Unsaved. Download before leaving.' : ' · You marked this copy as saved.');
      changed();
    }
    body.oninput = () => {
      draft.body = body.value;
      draft.edited = draft.dirty = true;
      savedCopy.hidden = true;
      message.textContent = '';
      dirtyNotice();
    };
    const save = button('Download letter', () => {
      try {
        const text = letterText(draft, data);
        const url = URL.createObjectURL(new Blob([text], {type: 'text/plain;charset=utf-8'}));
        try {
          const link = el('a');
          link.href = url;
          link.download = 'garden-letter.txt';
          link.click();
        } finally {setTimeout(() => URL.revokeObjectURL(url), 1000);}
        message.textContent = 'Download requested. Check your private copy before marking it saved.';
        savedCopy.hidden = !draft.dirty;
      } catch (error) {message.textContent = errorMessage(error);}
    }, 'primary');
    const actions = el('div', null, 'gc-row');
    actions.append(save, savedCopy, clearDraft);
    const evidence = el('ol', null, 'gc-evidence');
    const order = sources.map(s => s.id);
    for (const source of sources) {
      const item = el('li');
      item.append(openRecord(read, source.record, order), el('p', 'Draft source · revision ' + source.revision +
        (source.state === 'revised' ? ' · revised since drafting, now ' + source.record.revision : ''), 'gc-meta'));
      evidence.append(item);
    }
    paper.append(label('Letter draft', body), warning, actions, message, el('h3', 'Supporting accounts'), evidence);
    dirtyNotice();
  }
  const compose = button('Compose a letter', () => {
    if (!mayReplace()) return;
    try {
      local.draft = composeLetter(data, [...selection]);
      message.textContent = '';
      showDraft();
      paper.querySelector('textarea').focus();
    } catch (error) {prompt.textContent = errorMessage(error);}
  }, 'primary');
  const clear = button('Clear selection', () => {selection.clear(); selected(); renderChoices();}, 'text');
  const controls = el('div', null, 'gc-row');
  controls.append(compose, clear);
  const update = key => value => {letters[key] = value; renderChoices();};
  choices.append(search(letters.q, update('q')), select('Sources',
    [['', 'All accounts'], ['reflections', 'Saved reflections'], ['selected', 'Selected only']], letters.kind, update('kind')));
  shelf.append(choices, prompt, controls, list, more);
  spread.append(shelf, paper);
  root.append(spread);
  renderChoices();
  showDraft();
}

function backupCheck(root, {workspaceId, generation}) {
  let request = 0;
  const section = el('section', null, 'gc-backup');
  section.append(el('p', 'Backup status unknown', 'gc-kicker'), el('h3', 'Check a private copy'),
    el('p', 'The Garden cannot see when a backup was made. For the full check, run the native verifier on your private backup folder.'),
    el('code', 'mother garden verify --backup "<bundle folder>"'));
  root.append(section);
  if (!workspaceId || !generation) {
    section.append(el('p', 'Open a Garden with a workspace and generation to compare a report.', 'gc-meta'));
    return;
  }
  const summary = counts => [count(counts.rows, 'row'), count(counts.chunks, 'chunk'), count(counts.bytes, 'byte')].join(' · ');
  const picker = el('input');
  if ('webkitdirectory' in picker && globalThis.crypto?.subtle) {
    const output = status();
    picker.type = 'file';
    picker.multiple = true;
    picker.webkitdirectory = true;
    picker.hidden = true;
    const cancel = button('Cancel check', () => {
      request++;
      output.textContent = 'Check cancelled.';
      cancel.hidden = true;
    }, 'text');
    cancel.hidden = true;
    const choose = button('Check folder locally', () => picker.click());
    const controls = el('div', null, 'gc-row');
    controls.append(choose, cancel);
    picker.onchange = async () => {
      const files = picker.files;
      if (!files.length) return;
      const version = ++request;
      const cancelled = () => version !== request;
      output.textContent = 'Reading manifest…';
      cancel.hidden = false;
      try {
        const checking = inspectBundle(files, workspaceId, generation, cancelled, (done, total) => {
          if (!cancelled()) output.textContent = 'Checked ' + done + ' of ' + total + ' chunks.';
        });
        picker.value = '';
        const counts = await checking;
        if (!cancelled()) output.textContent = 'The selected files match this Garden identity, inventory and checksums. ' +
          summary(counts) + '. Freshness and restore readiness remain unknown.';
      } catch (error) {
        if (!cancelled()) output.textContent = error instanceof DOMException ?
          'Could not read the selected files. Try the native verifier.' : errorMessage(error);
      } finally {
        if (!cancelled()) cancel.hidden = true;
      }
    };
    section.append(el('p', 'Compare the manifest, file sizes, row counts and SHA-256 checksums on this device. No files are uploaded. Up to 2 GiB and 4,096 chunks.', 'gc-meta'),
      picker, controls, output);
  }
  const compare = el('details', null, 'gc-links');
  const report = el('textarea');
  report.rows = 3;
  report.maxLength = 2048;
  report.spellcheck = false;
  report.autocomplete = 'off';
  const message = status();
  report.oninput = () => {message.textContent = '';};
  compare.append(el('summary', 'Compare a verification report'),
    label('Paste only the JSON result from the verifier', report),
    button('Compare garden identity', () => {
      try {
        const counts = compareBackup(report.value, workspaceId, generation);
        message.textContent = 'The reported workspace and generation match. ' + summary(counts) +
          '. Pasted counts cannot establish freshness or verify the files.';
        report.value = '';
      } catch (error) {message.textContent = errorMessage(error);}
    }), message);
  section.append(compare);
  return () => {request++;};
}

function showPreservation(root, data, options) {
  const audit = preservation(data);
  const layout = el('div', null, 'gc-spread');
  const checks = el('section', null, 'gc-checks');
  layout.append(checks);
  root.append(layout);
  checks.append(el('h3', 'Records to inspect'),
    el('p', 'Checks use this view only. No item is merged, edited or deleted.', 'gc-meta'));
  if (!Array.isArray(data.listing.images))
    checks.append(el('p', 'Media inventory unavailable. Some attachment checks may be missing.', 'gc-meta'));
  else if (data.listing.truncated)
    checks.append(el('p', 'The media inventory reached the size limit. Some files are outside this view.', 'gc-meta'));
  const groups = [
    ['review', 'Source review needed', 'Open Sources and compare the referenced revisions before using these accounts.'],
    ['duplicates', 'Possible duplicate groups', 'These complete records have matching text. Compare who saved them and when before deciding whether they describe the same moment.'],
    ['incomplete', 'Incomplete account text', 'The text is empty or a structured conversation cannot be read from the preview. Inspect the full account before drawing a conclusion.'],
    ['unavailable', 'References unavailable here', 'A link points outside this selection or to an account that is no longer current. Check its archive and the selected space.'],
    ['unlinked', 'Reflections without source links', 'Review the original context before relying on these interpretations.'],
    ['withheld', 'Unavailable media', 'Some media are withheld or outside the gallery limit. Open the supporting account to inspect available copies.'],
    ['previews', 'Shortened previews', 'Open a record to read the full account where available. Short previews do not imply lost data.'],
    ['history', 'Earlier revisions omitted', 'The page includes only recent revisions. Inspect the full history through your authorized client.'],
    ['undated', 'Accounts without an event date', options.live ?
      'Open a record and add a date only if you know when it happened.' : 'The event date is unknown in this snapshot. The live Garden supports owner dates.'],
  ];
  for (const [key, title, note] of groups) {
    const items = audit[key];
    const panel = el('details');
    const summary = el('summary', title);
    summary.append(el('span', number(items.length)));
    panel.append(summary);
    panel.ontoggle = () => {
      if (!panel.open || panel.childElementCount > 1) return;
      panel.append(el('p', items.length ? note : 'None found among the loaded records.', 'gc-meta'));
      const order = items.flat().map(r => r.id);
      for (const item of items) {
        const row = el('div', null, 'gc-inspect');
        for (const record of Array.isArray(item) ? item : [item]) {
          row.append(openRecord(options.read, record, order),
            el('p', 'Saved ' + saved(record) + ' · ' + (record.actor || 'Unknown recorder') +
              ' · revision ' + record.revision + (key === 'history' ? ' · ' + record.historyOmitted + ' omitted' : ''), 'gc-meta'));
        }
        panel.append(row);
      }
    };
    checks.append(panel);
  }
  return backupCheck(layout, options);
}

/** Supply one long-lived state object across mounts. Drafts stay in the current tab. */
export function mountCollection(root, options) {
  const {view, records, read, listing, total, state = {}} = options;
  const local = collectionState(state, options);
  const dirty = () => [...state.scopes.values()].some(scope => scope.draft?.dirty);
  const host = el('section', null, 'gd-collection');
  const titles = {timeline: 'Living timeline', letters: 'Mother’s letters', preservation: 'Memory preservation'};
  const partial = total > records.length;
  const scope = options.area && options.area !== 'all' ? options.area : 'All areas';
  const coverage = count(records.length, 'record') + ' in this view' +
    (partial ? ' · Other records are filtered or outside the snapshot.' : '');
  host.append(el('p', scope + (options.includeKeepsakes ? ' · Including keepsakes' : ''), 'gc-kicker'),
    el('h2', titles[view]), el('p', coverage, 'gc-meta'));
  const data = buildCollection(records, listing);
  let release;
  if (view === 'timeline') release = showTimeline(host, data, local.timeline, options);
  if (view === 'letters') showLetters(host, data, local, read, () => protect(state, dirty));
  if (view === 'preservation') release = showPreservation(host, data, options);
  root.replaceChildren(host);
  return {
    dirty,
    destroy() {
      release?.();
      host.remove();
      // Keep the unload warning while an unsaved draft is held on another page.
      if (!dirty() && state.warn) window.removeEventListener('beforeunload', state.warn);
    },
  };
}
