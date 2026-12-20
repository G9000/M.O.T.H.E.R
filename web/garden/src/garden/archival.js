import { archived, eligible } from './browse.js';
import { esc, icon } from './reading-nav.js';
import { readingTitle } from './identity.js';

export function archiveNotice(record, stamp) {
  const state = record.lifecycle;
  const primary = record.primaryMemory;
  const lines = [];
  if (archived(record)) {
    lines.push(`<strong>Historical Archive</strong> · ${stamp(state.archivedAt)}`);
    if (state.reason) lines.push(esc(state.reason));
  }
  if (primary) {
    const label = archived(primary) ? ' · Archived' : primary.status === 'retracted' ? ' · Retracted' : '';
    lines.push(`<button data-read="${esc(primary.id)}">Consolidated into ${esc(readingTitle(primary))}${label} ${icon('forward')}</button>`);
  } else if (state?.consolidatedInto) {
    lines.push('Consolidated · Primary memory outside this view');
  }
  if (archived(record) && record.curation?.editable && !record.partial && !record.loading)
    lines.push('<button data-open-restore>Restore memory…</button>');
  return lines.length ? `<div class="rarchive">${lines.map(line => `<p>${line}</p>`).join('')}</div>` : '';
}

export function archiveControls(record, records, disabled) {
  if (record.kind !== 'memory' || record.status !== 'active') return '';
  const restore = archived(record);
  const linked = record.lifecycle?.consolidatedInto;
  const choices = restore || linked ? [] : records.filter(r => r.kind === 'memory' && r.id !== record.recordId &&
    r.status === 'active' && !r.lifecycle?.consolidatedInto && eligible(r));
  const consequence = restore
    ? 'Return this memory to the Living Memory Garden. Ordinary recall follows its existing privacy, keepsake and source review settings.'
    : 'Move this memory to the Historical Archive. It will leave ordinary recall and the Garden walk. Its text, revisions, links and media stay intact. You can restore it later.';
  return `<details class="rarchive-controls">
    <summary>${restore ? 'Restore memory' : 'Archive memory'}</summary>
    <p>${consequence}${linked ? ' The link to its primary memory will stay in place.' : ''}</p>
    ${restore ? '' : `<label>Reason for archiving
      <input data-archive-reason required maxlength="500" autocomplete="off" ${disabled}>
    </label>`}
    ${choices.length ? `<label>Consolidated into (optional)
      <select data-primary ${disabled}><option value="">No primary memory</option>
      ${choices.map(r => `<option value="${esc(r.id)}" data-revision="${esc(r.revision)}">${esc(readingTitle(r))} · ${esc(r.id)}</option>`).join('')}
      </select></label>` : ''}
    <button data-curate="${restore ? 'restore' : 'archive'}" ${disabled}>Confirm ${restore ? 'restore' : 'archive'}</button>
    <button data-cancel-archive ${disabled}>Cancel</button>
  </details>`;
}

export function archiveChange(root) {
  const input = root.querySelector('[data-archive-reason]');
  const reason = input.value.trim();
  input.setCustomValidity(reason ? '' : 'Give a reason for archiving this memory.');
  if (!input.reportValidity()) return null;
  const primary = root.querySelector('[data-primary]')?.selectedOptions[0];
  const link = primary?.value ? {
    consolidatedInto: { id: primary.value, expectedRevision: Number(primary.dataset.revision) },
  } : {};
  return { action: 'archive', reason, ...link };
}
