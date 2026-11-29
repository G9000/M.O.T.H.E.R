import { draftJournal, journalSources, parseJournal } from './journal.js';

const node = (tag, text) => {
  const element = document.createElement(tag);
  element.textContent = text;
  return element;
};

export function createJournal(initial, read) {
  let snapshot = initial;
  let draft = null;
  let panel = null;
  let fileRequest = 0;
  let selectedWeek = '';
  const field = name => panel.querySelector('[data-journal-' + name + ']');
  const status = text => {field('status').textContent = text;};

  function sources() {
    if (!panel) return;
    const sameGarden = draft?.workspace === snapshot.workspaceId && draft?.generation === (snapshot.generation ?? null);
    const resolved = draft ? journalSources(draft, sameGarden ? snapshot.records ?? [] : []) : [];
    field('sources').replaceChildren(...resolved.map((source, index) => {
      const item = document.createElement('li');
      item.append(node('span', '[' + (index + 1) + '] ' + source.title + ' · saved revision ' + source.revision +
        (source.state === 'revised' ? ' · revised, current revision ' + source.record.revision :
          source.state === 'unavailable' ? ' · unavailable in this view' : ' · current')));
      if (source.state !== 'unavailable') {
        const open = node('button', 'Open source [' + (index + 1) + ']');
        open.type = 'button';
        open.onclick = () => read(source.id, open, resolved.filter(s => s.state !== 'unavailable').map(s => s.id));
        item.append(open);
      }
      return item;
    }));
  }

  function render() {
    if (!panel) return;
    field('title').value = draft?.title ?? '';
    field('body').value = draft?.body ?? '';
    field('title').disabled = !draft;
    field('body').disabled = !draft;
    field('save').disabled = !draft;
    field('generate').hidden = !!draft;
    field('replace').hidden = !draft;
    field('attribution').textContent = draft ? (draft.edited ?
      'Edited journal artifact. Its text is owner-controlled; source accounts remain unchanged.' :
      'Local composition from preserved accounts. Saved assistant reflections and their authors are labelled in the text.') +
      ' Recording calendar: ' + draft.timeZone + '.' : '';
    sources();
  }

  function generate() {
    const candidate = draftJournal(snapshot, field('week').value, Intl.DateTimeFormat().resolvedOptions().timeZone);
    draft = parseJournal(JSON.stringify(candidate), snapshot.workspaceId, snapshot.generation ?? null);
    fileRequest++;
    selectedWeek = draft.from;
    render();
    status('Weekly draft ready. Read its coverage notes, then edit and save your journal file.');
  }

  function mount(root) {
    panel = root;
    panel.innerHTML = '<summary>Weekly journal</summary>' +
      '<p>Create a local draft from accessible saved memories and letters. Nothing is added to or changed in the Garden.</p>' +
      '<div class="journal-controls"><label>Week starting<input data-journal-week type="date"></label>' +
      '<button type="button" data-journal-action="generate" data-journal-generate>Generate weekly draft</button>' +
      '<button type="button" data-journal-action="replace" data-journal-replace>Replace draft from selected week</button>' +
      '<button type="button" data-journal-action="load">Open journal file</button>' +
      '<input data-journal-file hidden type="file" accept="application/json,.json"></div>' +
      '<p>Generating a replacement or opening a file replaces the current draft. Save your edits first. Save before leaving or reloading this page.</p>' +
      '<label>Journal title<input data-journal-title maxlength="120"></label>' +
      '<p data-journal-attribution></p><label>Journal draft<textarea data-journal-body maxlength="64000" rows="24"></textarea></label>' +
      '<button type="button" data-journal-action="save" data-journal-save>Save journal file</button>' +
      '<p data-journal-status role="status" aria-live="polite"></p>' +
      '<section aria-label="Journal sources"><h2>Supporting accounts</h2><ol data-journal-sources></ol></section>';
    if (!selectedWeek) {
      const start = new Date(); start.setDate(start.getDate() - 6);
      selectedWeek = start.toLocaleDateString('en-CA');
    }
    field('week').value = selectedWeek;
    field('week').oninput = event => {selectedWeek = event.target.value;};
    for (const name of ['title', 'body']) field(name).oninput = event => {
      if (!draft) return;
      draft[name] = event.target.value;
      draft.edited = true;
      fileRequest++;
      field('attribution').textContent = 'Edited journal artifact. Its text is owner-controlled; source accounts remain unchanged. Recording calendar: ' + draft.timeZone + '.';
    };
    field('file').onchange = async event => {
      const file = event.target.files[0];
      if (!file) return;
      const request = ++fileRequest;
      try {
        if (file.size > 262144) throw Error('Choose a journal file smaller than 256 KiB.');
        const loaded = parseJournal(await file.text(), snapshot.workspaceId, snapshot.generation ?? null);
        if (panel !== root || request !== fileRequest) return;
        draft = loaded;
        selectedWeek = draft.from;
        field('week').value = selectedWeek;
        render();
        status('Opened ' + draft.title + '.');
      } catch (error) {
        if (panel === root && request === fileRequest) status(error instanceof SyntaxError ? 'Invalid journal file.' : error.message);
      }
      event.target.value = '';
    };
    panel.onclick = event => {
      const button = event.target.closest('button');
      if (!button || button.disabled) return;
      const action = button.dataset.journalAction;
      if (!action) return;
      try {
        if (action === 'generate' && draft) return status('Use Replace draft from selected week to replace this journal.');
        if (action === 'generate' || action === 'replace') return generate();
        if (action === 'load') return field('file').click();
        if (action !== 'save' || !draft) return;
        const saved = parseJournal(JSON.stringify(draft), snapshot.workspaceId, snapshot.generation ?? null);
        const url = URL.createObjectURL(new Blob([JSON.stringify(saved)], {type: 'application/json'}));
        const link = document.createElement('a');
        link.href = url;
        link.download = (saved.title.replace(/[^\p{L}\p{N} -]/gu, '').trim() || 'week') + '.journal.json';
        link.click();
        setTimeout(() => URL.revokeObjectURL(url), 1000);
        status('Journal file ready to download. This artifact includes your edited text; keep it private.');
      } catch (error) {status(error.message);}
    };
    render();
  }

  return {mount,
    update(next) {
      if (snapshot.workspaceId !== next.workspaceId || snapshot.generation !== next.generation) {
        fileRequest++;
        if (panel && draft) status('Garden identity changed. Your draft is retained, but its sources are unavailable here. Reopen the matching Garden before saving this journal.');
      }
      snapshot = next;
      sources();
    },
    unmount() {fileRequest++; panel = null;},
  };
}
