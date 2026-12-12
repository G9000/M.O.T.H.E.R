import { attachmentBlob } from './session.js';
import { describe } from './media.js';
import { eligible } from './browse.js';

const MAX_RECORDS = 100;
const validId = /^[a-zA-Z0-9-]{1,80}$/;

function validDate(value) {
  return typeof value === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(value) &&
    Number.isFinite(Date.parse(value)) && new Date(value).toISOString().slice(0, 10) === value;
}

function validPeriod(from, through) {
  return (!from || validDate(from)) && (!through || validDate(through)) &&
    (!from || !through || from <= through);
}

/** Use an explicitly recorded event date, keeping recording time separate. */
export function chapterEventDate(record) {
  if (validDate(record.eventDate?.value)) return {value: record.eventDate.value, source: 'owner'};
  if (validDate(record.capturedEventDate)) return {value: record.capturedEventDate, source: 'selected conversation'};
  try {
    const source = JSON.parse(record.content);
    if (source?.format === 'mother.selected-conversation.v1' && validDate(source.eventDate))
      return {value: source.eventDate, source: 'selected conversation'};
  } catch {
    // A prose account or an incomplete snapshot supplies no structured event date.
  }
  return null;
}

/** Portable files carry selection and identity only. All accounts resolve in the current view. */
export function parseChapter(text, workspace, generation) {
  if (new TextEncoder().encode(text).length > 16384) throw Error('Choose a chapter file smaller than 16 KiB.');
  const chapter = JSON.parse(text);
  if (chapter?.format !== 'mother-chapter-v1' || chapter.workspace !== workspace || chapter.generation !== generation)
    throw Error('Choose a chapter saved from this Garden generation.');
  if (typeof chapter.name !== 'string' || !chapter.name.trim() || chapter.name.length > 80 ||
      typeof chapter.from !== 'string' || typeof chapter.through !== 'string' || !validPeriod(chapter.from, chapter.through) ||
      !Array.isArray(chapter.records) || !chapter.records.length || chapter.records.length > MAX_RECORDS ||
      !chapter.records.every(id => typeof id === 'string' && validId.test(id)) ||
      new Set(chapter.records).size !== chapter.records.length)
    throw Error('This chapter has an invalid name, period or account selection.');
  return {format: 'mother-chapter-v1', workspace, generation, name: chapter.name.trim(),
    from: chapter.from, through: chapter.through, records: [...chapter.records]};
}

export function chapterEntries(chapter, records, media) {
  const accounts = new Map(records.map(record => [record.id, record]));
  return chapter.records.map(id => {
    const record = accounts.get(id);
    return {id, record, event: record ? chapterEventDate(record) : null,
      media: record ? media.filter(item => item.memoryLinks?.some(link => link.memoryId === id)) : []};
  }).sort((left, right) => {
    const group = entry => entry.event ? 0 : entry.record ? 1 : 2;
    return group(left) - group(right) || (left.event?.value ?? '').localeCompare(right.event?.value ?? '');
  });
}

/** Never present a partial capture's JSON as an account or journal passage. */
export function preservedText(record) {
  try {
    const source = JSON.parse(record.content);
    if (source?.format === 'mother.selected-conversation.v1' && Array.isArray(source.originals))
      return source.originals.filter(p => typeof p?.text === 'string').map(p =>
        (typeof p.speaker === 'string' ? p.speaker : 'Unattributed role') +
        (typeof p.author === 'string' ? ' · ' + p.author : '') +
        ':\n' + p.text).join('\n\n');
  } catch {
    if (record.truncated && String(record.content).trimStart().startsWith('{')) return null;
  }
  return record.content ?? '';
}

export function accountPreview(record) {
  return preservedText(record) ?? 'Open the full account to read this conversation.';
}

const element = (tag, text) => {
  const node = document.createElement(tag);
  node.textContent = text;
  return node;
};

export function createChapters(snapshot, read) {
  let chapter = {format: 'mother-chapter-v1', workspace: snapshot.workspaceId,
    generation: snapshot.generation ?? null, name: '', from: '', through: '', records: []};
  let records = [];
  let media = [];
  let panel = null;
  let expanded = false;
  let fileRequest = 0;
  let includeUndated = false;
  let renderVersion = 0;
  let renderedEntries = '';
  let urls = [];
  const field = name => panel.querySelector('[data-' + name + ']');
  const status = message => {panel.querySelector('[role=status]').textContent = message;};

  function release() {
    renderVersion++;
    for (const url of urls) URL.revokeObjectURL(url);
    urls = [];
  }

  function openAccount(id, button, version) {
    if (!panel || version !== renderVersion) return;
    read(id, button, chapterEntries(chapter, records, media).filter(entry => entry.record).map(entry => entry.id));
  }

  function mediaCard(item, id) {
    const version = renderVersion;
    const description = describe(item);
    const figure = document.createElement('figure');
    figure.append(element('figcaption', description.title));
    const source = element('button', 'Open supporting account');
    source.type = 'button';
    source.onclick = () => openAccount(id, source, version);
    figure.append(source);
    const preview = element('button', 'Show ' + (description.kind === 'image' ? 'photo' : description.kind));
    preview.type = 'button';
    preview.onclick = async () => {
      if (version !== renderVersion || !panel) return;
      preview.disabled = true;
      try {
        const blob = item.blob ?? await attachmentBlob(item.sha256);
        if (version !== renderVersion || !panel) return;
        if (!blob) throw Error('Unavailable media');
        const url = URL.createObjectURL(blob);
        urls.push(url);
        const content = document.createElement(description.kind === 'image' ? 'img' : description.kind);
        content.src = url;
        if (description.kind === 'image') content.alt = description.title;
        else content.controls = true;
        figure.append(content);
        preview.hidden = true;
      } catch {
        if (version === renderVersion && panel) {
          preview.disabled = false;
          status('This media item could not be opened. Its supporting account is still available.');
        }
      }
    };
    figure.append(preview);
    return figure;
  }

  function renderPicker() {
    const selected = new Set(chapter.records);
    const picker = field('pick');
    const prior = picker.value;
    picker.replaceChildren(new Option('Choose an account or letter', ''));
    for (const record of records) {
      if (!selected.has(record.id)) picker.add(new Option(record.title, record.id));
    }
    picker.value = !selected.has(prior) && records.some(record => record.id === prior) ? prior : '';
  }

  function render() {
    if (!panel) return;
    renderPicker();
    const entries = chapterEntries(chapter, records, media);
    const signature = JSON.stringify(entries);
    if (signature === renderedEntries) return;
    renderedEntries = signature;
    release();
    const version = renderVersion;
    let previousGroup;
    field('entries').replaceChildren(...entries.map(entry => {
      const card = document.createElement('article');
      const group = entry.event ? 'Dated accounts' : entry.record ? 'Undated accounts' : 'Unavailable accounts';
      if (group !== previousGroup) card.append(element('h2', group));
      previousGroup = group;
      card.append(element('h3', entry.record?.title ?? 'Unavailable in this Garden view'));
      if (entry.record) {
        const recorded = entry.record.createdAt?.slice(0, 10) ?? 'unknown';
        card.append(element('p', entry.event ? 'Event ' + entry.event.value + ' · ' + entry.event.source : 'Event date unknown'));
        card.append(element('p', 'Recorded ' + recorded + ' · ' + (entry.record.actor ?? 'Unknown author')));
        const excerpt = element('p', accountPreview(entry.record));
        excerpt.className = 'chapter-excerpt';
        card.append(excerpt);
        const open = element('button', 'Open full account');
        open.type = 'button';
        open.onclick = () => openAccount(entry.id, open, version);
        card.append(open);
        for (const item of entry.media) card.append(mediaCard(item, entry.id));
      } else {
        card.append(element('p', 'The saved reference stays in this chapter. Reopen a view containing this account to read it.'));
      }
      const remove = element('button', 'Remove from chapter');
      remove.type = 'button';
      remove.onclick = () => {
        if (!panel || version !== renderVersion) return;
        fileRequest++;
        chapter.records = chapter.records.filter(id => id !== entry.id);
        render();
      };
      card.append(remove);
      return card;
    }));
    field('count').textContent = entries.length + (entries.length === 1 ? ' account' : ' accounts') + ' · event dates first, undated accounts last';
    field('save').disabled = !entries.length;
  }

  function period() {
    const from = field('from').value;
    const through = field('through').value;
    if (!validPeriod(from, through)) throw Error('Choose a valid period with its start on or before its end.');
    return {from, through};
  }

  function mount(root) {
    if (panel) unmount();
    panel = root;
    panel.open = expanded;
    renderedEntries = '';
    panel.innerHTML = `<summary>Life Chapters</summary>
      <div class="chapter-layout"><div class="chapter-editor">
        <label>Chapter name<input data-name maxlength="80" placeholder="Name your chapter"></label>
        <label>From event date<input data-from type="date"></label>
        <label>Through event date<input data-through type="date"></label>
        <label class="chapter-check"><input data-undated type="checkbox"> Include undated accounts</label>
        <button type="button" data-gather>Add accounts in period</button>
        <label>Add an account<select data-pick></select></label>
        <button type="button" data-add>Add account</button>
        <button type="button" data-save>Save chapter file</button>
        <button type="button" data-load>Open chapter file</button>
        <input data-file hidden type="file" accept="application/json,.json">
        <p role="status" aria-live="polite"></p>
      </div><section class="chapter-accounts" aria-label="Chapter accounts">
        <p data-count></p><div data-entries></div>
      </section></div>`;
    field('name').value = chapter.name;
    field('from').value = chapter.from;
    field('through').value = chapter.through;
    field('undated').checked = includeUndated;
    for (const name of ['name', 'from', 'through']) field(name).oninput = event => {
      fileRequest++;
      chapter[name] = event.target.value;
    };
    field('undated').oninput = event => {fileRequest++; includeUndated = event.target.checked;};
    field('file').onchange = async event => {
      const file = event.target.files[0];
      if (!file) return;
      const request = ++fileRequest;
      // Clear at selection time so the same file can be picked again. An older
      // completion must never reset an input now owned by a newer selection.
      event.target.value = '';
      try {
        if (file.size > 16384) throw Error('Choose a chapter file smaller than 16 KiB.');
        const loaded = parseChapter(await file.text(), chapter.workspace, chapter.generation);
        if (panel !== root || request !== fileRequest) return;
        chapter = loaded;
        includeUndated = false;
        field('name').value = chapter.name;
        field('from').value = chapter.from;
        field('through').value = chapter.through;
        field('undated').checked = includeUndated;
        render();
        status('Opened ' + chapter.name + '.');
      } catch (error) {
        if (panel === root && request === fileRequest) status(error instanceof SyntaxError ? 'Invalid chapter file.' : error.message);
      }
    };
    panel.onclick = event => {
      const button = event.target.closest('button');
      if (!button || button.disabled) return;
      const action = Object.keys(button.dataset)[0];
      if (!action) return;
      status('');
      try {
        if (action === 'load') return field('file').click();
        if (action === 'add') {
          const id = field('pick').value;
          if (!records.some(record => record.id === id)) throw Error('Choose an account first.');
          if (chapter.records.length >= MAX_RECORDS) throw Error('A chapter holds up to 100 accounts.');
          if (!chapter.records.includes(id)) {fileRequest++; chapter.records.push(id);}
        } else if (action === 'gather') {
          const range = period();
          const included = records.filter(record => {
            const event = chapterEventDate(record);
            return event ? (!range.from || event.value >= range.from) && (!range.through || event.value <= range.through) : field('undated').checked;
          }).map(record => record.id);
          const ids = [...new Set([...chapter.records, ...included])];
          if (ids.length > MAX_RECORDS) throw Error('This selection exceeds 100 accounts. Choose a shorter period or add accounts individually.');
          fileRequest++;
          chapter = {...chapter, ...range, records: ids};
        } else if (action === 'save') {
          const candidate = {...chapter, ...period()};
          chapter = parseChapter(JSON.stringify(candidate), chapter.workspace, chapter.generation);
          const url = URL.createObjectURL(new Blob([JSON.stringify(chapter)], {type: 'application/json'}));
          const link = document.createElement('a');
          link.href = url;
          link.download = (chapter.name.replace(/[^\p{L}\p{N} -]/gu, '').trim() || 'garden') + '.chapter.json';
          try {link.click();}
          finally {setTimeout(() => URL.revokeObjectURL(url), 1000);}
          return status('Chapter file ready to download.');
        } else return;
        render();
      } catch (error) {status(error.message);}
    };
    render();
  }

  function unmount() {
    if (!panel) return;
    expanded = panel.open;
    fileRequest++;
    release();
    renderedEntries = '';
    panel.onclick = null;
    for (const name of ['name', 'from', 'through', 'undated']) field(name).oninput = null;
    field('file').onchange = null;
    panel.innerHTML = '';
    panel = null;
  }
  return {mount, unmount,
    update(nextRecords, nextMedia) {records = nextRecords.filter(eligible); media = nextMedia; render();},
  };
}
