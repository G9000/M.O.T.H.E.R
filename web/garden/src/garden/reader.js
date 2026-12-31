import { errorMessage, hasStatus } from '../../public/errors.js';
import { companionAppearance, gardenAppearance } from './seed.js';
import { attachmentBlob, saveCuration } from './session.js';
import { archived, inMemoryView } from './browse.js';
import { archiveChange, archiveControls, archiveNotice } from './archival.js';
import { createCuration } from './curation.js';
import { chapterEventDate } from './chapters.js';
import { areaName, kindName, letterTitle, readingDate, readingTitle, recordDate, reflection, titlePeriod } from './identity.js';
import { storyHtml } from './prose.js';
import { story } from './story.js';
import { storyDays } from './story-dates.js';
import { connections, esc, fitChoices, icon, navigation } from './reading-nav.js';
import { keep, readingStyle, recall } from './reading-style.js';
import { conversation, conversationHtml } from './conversation.js';
import { mediaElement } from './media.js';

import { narrative, privacyFields, privacyPills } from './privacy.js';

const OWNER_REVIEW = '@owner-review';
const LENSES = [
  ['owner', 'My Memories'],
  ['mother', "Mother's Eyes"],
  ['archive', 'Sources'],
];
const RETIRED = { retracted: 'Retracted', superseded: 'Superseded', cancelled: 'Cancelled' };
const BASIS = {
  owner_statement: 'something the owner said, written down by the writer',
  source: 'a source the writer read',
  model_inference: "the writer's own interpretation",
};

const utcDay = new Intl.DateTimeFormat('en-GB', { day:'numeric', month:'short', year:'numeric', timeZone:'UTC' });
function stamp(t) {
  const d = new Date(t);
  if (!t || Number.isNaN(d.getTime())) return 'Not recorded';
  return utcDay.format(d) + (String(t).includes('T') ? ', ' + d.toISOString().slice(11, 16) + ' UTC' : '');
}
const writer = (w) => (w ? (w === 'chatgpt' ? 'ChatGPT' : esc(w)) : 'a writer not recorded here');

export { readingTitle };

/** Offer full dates from the story. Choosing one fills the field. Saving stays a separate step. */
export function dateChoices(r, disabled = '') {
  const days = chapterEventDate(r) ? [] : storyDays(r);
  if (!days.length) return '';
  return `<div class="rdates" role="group" aria-label="Dates written in this story">
        <p>Written in this story. Choose the day it happened, then save.</p>
        ${days.map(value => `<button type="button" data-story-date="${value}" ${disabled}>${utcDay.format(new Date(value))}</button>`).join('')}
      </div>`;
}

// Older letters sometimes carry this exact dateline in the body. Keep its privacy
// marking visible and preserve the literal text in the source disclosure.
export function letter({text = '', truncated, privacy = undefined}) {
  const heading = text.match(/^HIGHLY PRIVATE, RETROSPECTIVE ASSISTANT REFLECTION, WRITTEN \d{4}-\d{2}-\d{2}\.(?=\s)/)?.[0];
  const body = heading ? text.slice(heading.length).trimStart() : text;
  return { heading, note:story(narrative({kind:'memory', content:body, truncated, privacy})) };
}

const copy = (value, what) => '<button class="rcopy" data-copy="' + esc(value) + '" aria-label="Copy ' + what + '">Copy</button>';

function sourceInfo(record, note) {
  const attribution = record.account?.attribution ?? record.attribution;
  const facts = [
    ['Period in title', titlePeriod(record.title)],
    ['When', note.when],
    ['Time zone', note.zone],
    ['Source', note.source],
    ['Attribution', attribution !== note.source && attribution],
  ];
  const lines = facts.filter(([,value]) => value).map(([key,value]) => '<dt>' + key + '</dt><dd>' + esc(value) + '</dd>');
  for (const {label, uri} of record.sources ?? []) {
    lines.push('<dt>Source link</dt><dd>' + esc(label) + '<br><code>' + esc(uri) + '</code> ' + copy(uri, 'source address') + '</dd>');
  }
  if (record.createdAt) lines.push('<dt>Saved</dt><dd>' + stamp(record.createdAt) + '</dd>');
  if (record.updatedAt && record.updatedAt !== record.createdAt) lines.push('<dt>Revised</dt><dd>' + stamp(record.updatedAt) + '</dd>');
  if (record.writtenAt) lines.push('<dt>Written</dt><dd>' + stamp(record.writtenAt) + '</dd>');
  if (!lines.length) return '';
  return '<details class="rcontext"><summary>' + icon('link') + ' Source &amp; timing</summary><dl class="rfacts">' +
    lines.join('') + '</dl></details>';
}

function formOf(r) {
  return { owner_statement: 'captured_paraphrase', source: 'source_summary', model_inference: 'interpretation' }[r.basis] ?? 'unlabelled';
}

/**
 * The same reading built from the snapshot alone, for when the full record cannot be fetched: the preview text, the
 * links inside the snapshot and the reflections among its records. Marked partial, so the page says so.
 * @param src a record as the snapshot carries it; @param all every record of the snapshot
 */
export function fromSnapshot(src, all) {
  const known = new Map(all.map((r) => [r.id, r]));
  const brief = (r) => ({ id: r.id, privacy:r.privacy, kind: r.kind, title: r.title, status: r.status, updatedAt: r.updatedAt, basis: r.basis, memorySpace: r.memorySpace, area: r.area, sourceReview: r.sourceReview });
  const reviewed = src.actor === OWNER_REVIEW;
  const witnessOf = (r, relation) => ({
    recordId: r.id,
    privacy: r.privacy, privacyDefault:r.privacyDefault,
    revision: r.revision,
    title: r.title,
    text: r.content,
    truncated: r.truncated,
    relation,
    writer: r.actor === OWNER_REVIEW ? null : r.actor,
    attribution: null,
    writtenAt: r.updatedAt,
    reviewStatus: r.actor === OWNER_REVIEW ? 'reviewed' : 'unknown',
    status: r.status,
    references: r.references ?? [],
    sources: r.sources ?? [],
  });
  const naming = all.filter((r) => r.id !== src.id && (r.references ?? []).includes(src.id)).sort((a, b) => String(b.updatedAt).localeCompare(String(a.updatedAt)));
  const witnesses = [...(reflection(src) ? [witnessOf(src, 'self')] : []), ...naming.filter((r) => reflection(r) && r.status === 'active' && !archived(r) && !r.sourceReview).map((r) => witnessOf(r, 'references'))];
  return {
    recordId: src.id,
    lifecycle: src.lifecycle,
    privacy: src.privacy, privacyDefault:src.privacyDefault,
    kind: src.kind,
    memorySpace: src.memorySpace,
    area: src.area,
    pinned: src.pinned,
    capturedEventDate: src.capturedEventDate,
    status: src.status,
    title: src.title,
    tags: src.tags,
    tagAliases: src.tagAliases,
    revision: src.revision,
    actor: src.actor,
    basis: src.basis ?? null,
    createdAt: src.createdAt,
    updatedAt: src.updatedAt,
    eventDate: src.eventDate ?? null,
    sourceReview: src.sourceReview ?? null,
    keepsake: src.keepsake === true,
    content: src.content,
    truncated: src.truncated,
    length: null,
    sources: src.sources ?? [],
    account: { form: formOf(src), ownerWords: false, writer: reviewed ? null : src.actor, attribution: null, reviewStatus: reviewed ? 'reviewed' : 'unknown' },
    witnessAccounts: witnesses,
    witnessOmitted: 0,
    references: (src.references ?? []).map((id) => (known.has(id) ? brief(known.get(id)) : { id, available: false })),
    referencedBy: naming.map(brief),
    referencedByOmitted: 0,
    history: src.history ?? [],
    historyOmitted: src.historyOmitted ?? 0,
    defaultLens: witnesses.length ? 'mother' : 'owner',
    partial: true,
  };
}

/**
 * @param root the dialog element
 * @param fetchReading (id) => Promise of the full reading, or null when it cannot be had
 * @param snapshotOf (id) => the snapshot's record, or undefined
 * @param all () => every snapshot record, for the fallback
 * @param order () => record IDs in reading order, newest first; one open may bring its own order instead
 * @param walk (id) => stands the walker beside that record's flower; left out where there is no garden to walk
 */
export function createReader(root, { fetchReading, snapshotOf, all, order, walk, signal = undefined, onClose, onCurate, onDisplay, onRender, onTag, typography = readingStyle(root.ownerDocument?.documentElement) }) {
  /** @typedef {{mediaType: string, sha256: string, blob?: Blob, acquisition?: {originalFilename?: string}}} Attachment */
  /** @type {(ReturnType<typeof fromSnapshot> & {loading?: boolean, attachments?: Attachment[]}) | null} */
  let current = null;
  const curation = createCuration({ send: saveCuration });
  let curationNotice = '';
  let lens = recall('garden-reader-lens', '');
  let focused = false;
  const trail = [];
  /** @type {Element | null} */
  let opener = null;
  let sequence = null;
  let asked = 0;
  let shown = 'owner';
  let pickedFor = null;
  root.setAttribute('role', 'dialog');
  root.setAttribute('aria-modal', 'true');
  root.setAttribute('aria-labelledby', 'reader-title');

  function lensFor(reading) {
    if (lens === 'archive' || lens === 'owner') return lens;
    if (lens === 'mother' && reading.witnessAccounts.length) return 'mother';
    return reading.defaultLens;
  }

  function metadata(r, note) {
    const retired = RETIRED[r.status];
    const snapshot = snapshotOf(r.recordId);
    const day = shown === 'archive' ? recordDate(r, true) : readingDate(r, note);
    const area = areaName({ area: r.area ?? snapshot?.area });
    const showArea = area !== 'Unclassified' || shown === 'archive';
    const kind = shown === 'archive' || reflection(r) ? 'Memory' : kindName(r);
    const pinned = r.pinned ?? snapshot?.pinned;
    return `
        <p class="rkind"><span>${showArea ? esc(area) + ' · ' : ''}${esc(kind)}${r.keepsake ? ' · Keepsake' : ''}${pinned ? ' · Pinned' : ''}${day ? ` · ${esc(day)}` : ''}${retired ? ` · <span class="rretired">${retired}, kept as history</span>` : ''}</span></p>
        ${r.kind === 'memory' ? privacyPills(r) : ''}
        ${curationForm(r)}
        ${details(r,note)}`;
  }

  function header(r, note) {
    const day = shown === 'archive' ? recordDate(r,true) : readingDate(r,note);
    const view = root.hasAttribute?.('data-flower')
      ? `<button data-portrait aria-controls="reader-portrait" aria-expanded="${root.hasAttribute('data-portrait')}">${portraitLabel()} ${icon('down')}</button>`
      : '';
    return `<header class="rhead">
      <div class="rcaption"><span class="rplace">${esc(kindName(r))}</span>${view}<span>${esc(day || '')}</span></div>
      <h2 id="reader-title" tabindex="-1">${esc(shown === 'archive' ? r.title : readingTitle(r))}</h2>
      ${archiveNotice(r, stamp)}
      ${RETIRED[r.status] ? `<p class="rnote">${RETIRED[r.status]}, kept as history</p>` : ''}
      ${r.sourceReview?.state === 'needs_review' ? '<p class="rnote">Source review needed. This account is set aside from current recall until its references are verified.</p>' : ''}
    </header>`;
  }

  function details(r, note) {
    const context = r.kind === 'memory' && shown === (reflection(r) ? 'mother' : 'owner') ? sourceInfo(r, note) : '';
    return `<div class="rbyline">${context}</div>
        ${r.tags?.length ? `<div class="memory-tags" role="group" aria-label="Memory tags">${r.tags.map(tag =>
          onTag ? `<button data-tag="${esc(tag)}">#${esc(tag)}</button>` : `<span>#${esc(tag)}</span>`).join('')}</div>` : ''}
    `;
  }

  function curationForm(r) {
    const message = curationNotice || (curation.pending ? 'A previous save needs checking before another edit.' : '');
    const notice = message ? `<p class="rnote" role="status">${esc(message)}</p>` : '';
    if (!r.curation?.editable || r.loading || r.partial) return notice;
    const disabled = curation.busy || curation.pending ? 'disabled' : '';
    return `<details class="rcuration" ${message ? 'open' : ''}>
      <summary>${icon('pen')} ${r.kind === 'memory' ? 'Memory settings' : 'Keepsake &amp; event date'}</summary>
      <div class="rcuration-fields">
      ${archiveControls(r, all(), disabled)}
      ${r.kind === 'memory' ? `<div class="rreview">
        ${privacyFields(r, disabled)}
        <p>${r.privacyDefault ? 'No privacy choice saved yet. Explicit grants still apply. ' : ''}Saving Private, Sensitive or Unclassified blocks shared readers. Other choices still require a grant. Nothing is published. Your own assistants keep their permissions.</p>
        <button data-curate="privacy" ${disabled}>Save privacy</button>
      </div>` : ''}
      <p class="rmeta">${archived(r) ? 'Archived · Excluded from ordinary recall' : r.keepsake ? 'Keepsake · Set aside from ordinary recall' : 'No keepsake restriction'}</p>
      <button data-curate="keepsake" ${disabled}>${r.keepsake ? 'Release keepsake' : 'Mark as keepsake'}</button>
      <label>Event date <input type="date" data-curation-date value="${esc(r.eventDate?.value || '')}" ${disabled}></label>
      ${dateChoices(r, disabled)}
      <button data-curate="date" ${disabled}>Save event date</button>
      <button data-curate="clear" ${disabled || (!r.eventDate?.value ? 'disabled' : '')}>Clear event date</button>
      ${curation.pending ? `<button data-curate="check" ${curation.busy ? 'disabled' : ''}>Check save</button>` : ''}
      ${notice}
      </div>
    </details>`;
  }

  async function curate(action) {
    const r = current, ask = asked;
    if (!r) return;
    const input = root.querySelector('[data-curation-date]');
    if (action === 'date' && (!input?.value || !input.checkValidity())) {
      curationNotice = 'Choose a valid event date.'; render(); return;
    }
    let changes;
    if (action === 'archive') changes = archiveChange(root);
    else if (action === 'restore') changes = {action};
    else if (action === 'privacy') changes = {privacy:{
      visibility:root.querySelector('[data-visibility]').value,
      sensitivity:root.querySelector('[data-sensitivity]').value,
    }};
    else if (action === 'keepsake') changes = { keepsake: !r.keepsake };
    else changes = { eventDate: action === 'clear' ? null : input?.value };
    if (!changes) return;
    const operation = action === 'check' ? curation.check() : curation.save(r, changes);
    curationNotice = 'Saving owner curation…';
    render();
    try {
      const receipt = await operation;
      onCurate?.();
      const message = receipt.lifecycle?.action === 'archive' ? 'Archived. Find this memory in the Historical Archive.'
        : receipt.lifecycle?.action === 'restore' ? 'Restored. Existing privacy and recall settings still apply.'
        : 'Owner curation saved. Original account and recorded time are unchanged.';
      if (ask === asked && !root.hidden) await load(receipt.recordId, message);
    } catch (error) {
      if (ask !== asked || root.hidden) return;
      if (hasStatus(error, 409)) await load(r.recordId, 'Curation changed elsewhere. Review the current settings and choose again.');
      else { curationNotice = errorMessage(error); render(); }
    } finally {
      if (ask !== asked && !root.hidden) {
        const controls = root.querySelector('.rcuration');
        if (controls) controls.outerHTML = curationForm(current);
      }
    }
  }

  function tabs(active, count) {
    return `<details class="rlens"><summary>${LENSES.find(([k])=>k===active)?.[1]} ${icon('down')}</summary>
      <div class="rtabs" role="tablist" aria-label="Ways of reading this memory">${LENSES.map(
      ([key, name]) => `<button role="tab" id="lens-${key}" aria-controls="reader-panel" aria-selected="${key === active}" tabindex="${key === active ? 0 : -1}" data-lens="${key}"${key === 'archive' ? ' title="Sources and revisions"' : ''}>${name}${key === 'mother' && count ? `<span class="rnumber" aria-label="${count} reflection${count === 1 ? '' : 's'}">${count}</span>` : ''}${key === active ? icon('check') : ''}</button>`,
    ).join('')}</div></details>`;
  }

  const prose = (text) => `<div class="rtext">${esc(text)}</div>`;
  function completeness(r) {
    if (r.partial && r.truncated) return '<p class="rnote">Only the beginning of this record is in the garden right now. Its full text could not be read.</p>';
    if (r.truncated) return `<p class="rnote">This record is very long: the first ${(24000).toLocaleString('en-GB')} characters are shown.</p>`;
    return '';
  }
  const cite = (ids) => {
    const found = ids.map((id) => [id, snapshotOf(id)]);
    if (!found.length) return '';
    return `<div class="rcites"><span>Cites</span>${found.map(([id, s]) => (s ? `<button class="chip" data-read="${esc(id)}">${esc(s.title)}</button>` : '<span class="chip off">a record not in this garden view</span>')).join('')}</div>`;
  };

  function mother(r) {
    if (!r.witnessAccounts.length)
      return `
        <div class="rempty">
          <p><b>No witness reflection has been recorded for this memory yet.</b></p>
          <p>Mother doesn't write one on her own when you open a memory. If you ask for a Witness Journal letter about it and approve it in your review inbox, it will appear here.</p>
        </div>`;
    return (
      r.witnessAccounts
        .map((w) => {
          const { heading, note } = letter(w);
          return `
        <article class="rwitness">
          ${w.relation === 'self' ? '' : `<h3>${esc(letterTitle(w.title))}</h3>`}
          <p class="rlabel">${icon('pen')}<span>${heading ? '<span class="rprivate">Highly private</span> ' : ''}${w.relation === 'self' ? 'A reflection' : 'A linked reflection'} by ${writer(w.writer)}</span></p>
          ${w.relation !== 'self' ? `<div class="rwitness-info">${privacyPills(w)}
            <button data-read="${esc(w.recordId)}">Open reflection ${icon('forward')}</button></div>` : ''}
          <div class="rtext rletter">${storyHtml(note)}</div>
          ${w.truncated ? '<p class="rnote">Only the beginning of this reflection is shown.</p>' : ''}
          <p class="rmeta">Written ${stamp(w.writtenAt)} · ${w.reviewStatus === 'reviewed' ? '<span class="rok">Owner-reviewed</span>' : 'Review status unavailable'}</p>
          ${w.relation === 'self' ? '' : sourceInfo(w, note)}
          <details class="roriginal">
            <summary>${w.truncated ? 'Original excerpt' : 'Original reflection'} &amp; sources</summary>
            <h3>${esc(w.title)}</h3>
            ${prose(w.text)}
            ${w.attribution ? `<p class="rmeta">Source given: ${esc(w.attribution)}</p>` : ''}
            ${w.relation === 'self' ? '' : '<p class="rmeta">This reflection cites the memory you opened.</p>'}
            ${cite(w.references.filter((id) => id !== r.recordId))}
            ${w.sources?.length ? `<ul class="rlist">${w.sources.map(s => `<li>${esc(s.label)} · <code>${esc(s.uri)}</code></li>`).join('')}</ul>` : ''}
          </details>
        </article>`;
        })
        .join('') + (r.witnessOmitted ? `<p class="rnote">${r.witnessOmitted} more ${r.witnessOmitted === 1 ? 'reflection names' : 'reflections name'} this memory. They are listed in Sources.</p>` : '')
    );
  }

  function owner(r, note) {
    const a = r.account;
    const approved = a.reviewStatus === 'reviewed' ? ' · Owner-reviewed' : '';
    const lines = {
      captured_paraphrase: 'Paraphrased from your conversation',
      source_summary: 'Summary recorded from a source',
      unlabelled: 'Capture method unknown',
    };
    if (a.form === 'interpretation')
      return `
        <div class="rempty">
          <p><b>No account in your own words is recorded for this.</b></p>
          <p>This record is an interpretation written by ${writer(a.writer)}. Read it under Mother's Eyes, or see what it cites in Sources.</p>
        </div>`;
    const capture = conversation(r);
    const label = capture ? 'Selected conversation' : lines[a.form];
    return `
      ${capture ? conversationHtml(capture) : `<div class="rtext raccount">${storyHtml(note)}</div>`}
      ${completeness(r)}
      <p class="rmeta">${label} · Recorded by ${writer(a.writer)}${approved}</p>`;
  }

  function archive(r) {
    const appearance = gardenAppearance(r.recordId);
    const row = (k, v) => `<dt>${k}</dt><dd>${v}</dd>`;
    const perspective = basis => ({owner_statement:'Your account',model_inference:'Assistant reflection',source:'Source summary'})[basis];
    const link = (b) =>
      b.available === false
        ? `<li><code>${esc(b.id)}</code> ${copy(b.id, 'record ID')}<br><span class="rgap">Not available here. This is a gap in what can be shown, not proof that it never existed.</span></li>`
        : `<li><button class="rrecord" data-read="${esc(b.id)}"><span>${esc(readingTitle(b))}<small>${esc(perspective(b.basis) || kindName(b))}${archived(b) ? ' · Archived' : b.status !== 'active' ? ' · ' + esc(b.status) : ''}${b.sourceReview ? ' · Source review needed' : ''}</small></span>${icon('forward')}</button></li>`;
    const length = r.length == null ? (r.truncated ? 'Only the first 4,000 characters are in this snapshot' : 'As in the snapshot') : `${r.length.toLocaleString('en-GB')} characters${r.truncated ? ', cut short for reading' : ', complete'}`;
    return `
      <h3 id="provenance" tabindex="-1">This record</h3>
      <dl class="rfacts">
        ${row('Record ID', `<code>${esc(r.recordId)}</code> ${copy(r.recordId, 'record ID')}`)}
        ${row('Kind', esc(r.kind))}
        ${r.tagAliases?.length ? row('Tag aliases', r.tagAliases.map(({alias, tag}) => `#${esc(alias)} → #${esc(tag)}`).join('<br>')) : ''}
        ${row('Garden appearance', `${esc(appearance.form)} with ${esc(companionAppearance(appearance.seed).form)} · Seed <code>${appearance.seed}</code> ${copy(appearance.seed, 'garden seed')}`)}
        ${row('Status', esc(r.lifecycle?.state ?? r.status))}
        ${archived(r) && r.lifecycle.archivedBy ? row('Archived by', esc(r.lifecycle.archivedBy)) : ''}
        ${row('Revision', esc(r.revision))}
        ${row('Last written by', writer(r.actor))}
        ${row('Perspective', r.basis ? `${esc(perspective(r.basis) || r.basis)} <span class="rmeta">(${esc(BASIS[r.basis] ?? 'meaning not known')})</span>` : 'Not recorded for this kind of record')}
        ${row('Owner review', r.account.reviewStatus === 'reviewed' ? 'Approved in the review inbox' : 'No review is recorded for this revision')}
        ${r.account.attribution ? row('Source given', esc(r.account.attribution)) : ''}
        ${row('Event date', r.eventDate?.value ? esc(r.eventDate.value) : 'Not recorded in this record')}
        ${row('First recorded', stamp(r.createdAt))}
        ${row('Last revised', stamp(r.updatedAt))}
        ${row('Text', length)}
      </dl>
      <details class="roriginal"><summary>${conversation(r) ? 'Saved conversation data' : 'Original text'}${r.truncated ? ' (excerpt)' : ''}</summary>${prose(r.content)}</details>
      ${r.sources.length ? `<h3>Sources</h3><ul class="rlist">${r.sources.map((s) => `<li>${esc(s.label)}<br><code>${esc(s.uri)}</code> ${copy(s.uri, 'source address')}</li>`).join('')}</ul><p class="rmeta">Source addresses are stored, not opened: the garden has not checked what they lead to.</p>` : ''}
      ${r.references.length ? `<h3>References</h3><ul class="rrecords">${r.references.map(link).join('')}</ul>` : ''}
      ${r.referencedBy.length ? `<h3>Mentioned by</h3><ul class="rrecords">${r.referencedBy.map(link).join('')}</ul>` : ''}
      ${r.referencedByOmitted ? `<p class="rmeta">And ${r.referencedByOmitted} more.</p>` : ''}
      <h3>Revisions</h3>
      ${r.historyOmitted ? `<p class="rmeta">${r.historyOmitted} earlier ${r.historyOmitted === 1 ? 'revision is' : 'revisions are'} not shown.</p>` : ''}
      <ol class="rhist">${[...r.history]
        .reverse()
        .map((e) => `<li><details><summary>Revision ${esc(e.revision)} · ${writer(e.actor)} · ${stamp(e.at)}</summary>
          ${e.changed?.length ? `<p class="rmeta">Changed ${esc(e.changed.join(', '))}</p>` : ''}
          ${e.excerpt ? `<div class="rtext raccount">${storyHtml({text:e.excerpt, markdown:r.kind==='memory'})}</div>` : ''}
          ${e.truncated ? '<p class="rmeta">Excerpt only</p>' : ''}</details></li>`)
        .join('')}</ol>`;
  }

  const objectUrls = new Set();
  function clearMedia() {
    for (const url of objectUrls) URL.revokeObjectURL(url);
    objectUrls.clear();
  }
  function attachments(r) {
    if (!r.attachments?.length && !r.mediaWithheld) return '';
    const media = (r.attachments ?? []).map((a, i) => {
      const name = esc(a.acquisition?.originalFilename || a.mediaType);
      const details = shown === 'archive'
        ? `<dl class="rfacts"><dt>Original SHA-256</dt><dd><code>${esc(a.originalSha256)}</code></dd><dt>Evidence</dt><dd>${esc(a.link.evidenceId)}</dd><dt>Source</dt><dd>${esc(a.acquisition?.source || 'Owner-selected file')}</dd><dt>Approved</dt><dd>${esc(a.link.approvedAt)}</dd><dt>Event date</dt><dd>${esc(a.acquisition?.eventTime?.at || 'Unknown')}</dd></dl>` : '';
      return `<figure><button data-attachment="${i}">${icon(a.mediaType?.startsWith('image/') ? 'photo' : 'play')}<span>Open ${name}</span></button><figcaption>${esc(a.variant)} · ${a.sample ? 'Sample' : 'Owner-approved'}</figcaption>${details}</figure>`;
    }).join('');
    return `<section class="rmedia" aria-label="Moments captured">${shown === 'mother' && !reflection(r) ? `<h3>Attached to ${esc(readingTitle(r))}</h3>` : ''}${media}${r.mediaWithheld ? '<p>Media not available in this view.</p>' : ''}</section>`;
  }
  async function openAttachment(button) {
    const a = current?.attachments?.[Number(button.dataset.attachment)];
    if (!a) return;
    button.disabled = true;
    try {
      const blob = a.blob ?? await attachmentBlob(a.sha256);
      if (!button.isConnected) return;
      if (!blob) throw Error();
      const kind = a.mediaType.split('/')[0];
      const url = URL.createObjectURL(blob);
      objectUrls.add(url);
      const media = mediaElement(kind, a.acquisition?.originalFilename || 'Attached image', url);
      media.style.maxWidth = '100%';
      media.style.maxHeight = '70vh';
      button.after(media);
      button.hidden = true;
      media.tabIndex = 0;
      media.focus();
    } catch {
      if (button.isConnected) { button.disabled = false; button.textContent = 'Media unavailable. Retry'; }
    }
  }

  const scroll = () => root.querySelector('.rscroll');
  const expandLabel = () => focused ? 'Restore reading view' : 'Expand text to full screen';
  const portraitLabel = () => root.hasAttribute('data-portrait') ? 'Hide 3D view' : 'View in 3D';

  function keepPlace(change) {
    const pane = scroll();
    if (!pane.scrollTop) return change();
    const offset = el => el.getBoundingClientRect().top - pane.getBoundingClientRect().top;
    const top = pane.getBoundingClientRect().top;
    const blocks = pane.querySelectorAll('.rhead, .rpanel :is(p,h3,li,blockquote,figure,dd), .rpages');
    const anchor = [...blocks].find(el => el.getBoundingClientRect().bottom > top);
    if (!anchor) return change();
    const before = offset(anchor);
    change();
    pane.scrollTop += offset(anchor) - before;
  }

  function render(focusTab = false) {
    const r = current;
    if (!r) return;
    const offset = scroll()?.scrollTop || 0;
    clearMedia();
    const active = shown;
    const ids = sequence ?? order();
    const at = ids.indexOf(r.recordId);
    const pages = navigation(ids, at, snapshotOf, trail);
    const note = reflection(r) ? letter({text:r.content, truncated:r.truncated, privacy:r.privacy}).note : story(r.kind === 'memory' ? narrative(r) : r);
    const links = active === 'archive' ? '' : connections(r);
    const body = { mother, owner, archive }[active](r, note);
    root.innerHTML = `
      <div class="sheet">
        <div class="rbar">
          <button class="rgarden" data-close aria-label="Close reader and return to Garden" title="Return to Garden (Esc)">
            ${icon('back')}<span>Garden</span></button>
          ${tabs(active, r.witnessAccounts.length)}
          ${typography.controls()}
          <button data-expand title="${expandLabel()}" aria-label="${expandLabel()}">${icon(focused ? 'shrink' : 'expand')}</button>
          <details class="rmore" ${curationNotice || curation.pending ? 'open' : ''}>
          <summary aria-label="Reading options and memory settings" title="Reading options">•••</summary>
          <div class="rtools">
            ${walk && !archived(r) && !root.hasAttribute?.('data-flower') ? `<button data-walk ${snapshotOf(r.recordId) ? '' : 'disabled'}>${icon('walk')} Walk there</button>` : ''}
            ${metadata(r,note)}
          </div></details>
        </div>
        <div class="rscroll">
          <article class="rpage">
            ${pages.previous}
            ${header(r, note)}
            ${r.loading ? '<p class="rnote" role="status">Reading the full record…</p>' : r.partial ? '<p class="rnote" role="status">Showing what this garden snapshot holds. The full record could not be read just now.</p>' : ''}
            <div class="rpanel" id="reader-panel" role="tabpanel" aria-labelledby="lens-${active}" tabindex="0">${body}${attachments(r)}</div>
            ${links ? `<details class="rfoot"><summary>Linked records ${icon('down')}</summary>${links}</details>` : ''}
            <div class="rpages" role="group" aria-label="Browse memories">
              ${pages.position}
              ${active !== 'mother' && r.witnessAccounts.length ? `<button data-perspective="mother">Read Mother’s Eyes ↗</button>` :
                active !== 'owner' && !reflection(r) ? '<button data-perspective="owner">My Memories ↗</button>' : ''}
              ${pages.steps ? `<div class="rsteps">${pages.steps}</div>` : ''}
            </div>
          </article>
        </div>
      </div>`;
    const pane = scroll();
    onRender?.(root);
    pane.scrollTop = focusTab ? 0 : offset;
    if (focusTab) root.querySelector('.rlens summary')?.focus({preventScroll:true});
  }

  function pick(key) {
    lens = shown = key;
    pickedFor = current?.recordId ?? null;
    keep('garden-reader-lens', lens);
  }

  function show(reading, restore) {
    const changed = reading.recordId !== current?.recordId;
    if (changed) onDisplay?.(reading.recordId);
    if (pickedFor !== reading.recordId) {
      shown = root.hasAttribute?.('data-flower') ? (reflection(reading) ? 'mother' : 'owner') : lensFor(reading);
      pickedFor = null;
    }
    const tab = !changed && !!document.activeElement?.closest?.('.rlens');
    const optionsOpen = !changed && root.querySelector('.rmore')?.open;
    const type = changed ? null : root.querySelector('.rtype');
    const control = type?.open ? type.querySelector(':focus') : null;
    current = reading;
    render(tab);
    if (optionsOpen) root.querySelector('.rmore').open = true;
    if (type?.open) {
      root.querySelector('.rtype').replaceWith(type);
      control?.focus({ preventScroll: true });
    }
    if (restore) {
      for (const [index, detail] of [...(root.querySelectorAll?.('.roriginal,.rcontext') ?? [])].entries()) {
        detail.open = restore.expanded.includes(index);
      }
    }
    if (changed || restore) scroll().scrollTop = restore?.offset || 0;
    if (!tab && (changed || !root.contains?.(document.activeElement))) {
      root.querySelector('#reader-title')?.focus({ preventScroll: true });
    }

  }

  async function load(id, notice = '', restore) {
    curationNotice = notice;
    const ask = ++asked;
    const preview = snapshotOf(id);
    const src = preview && inMemoryView(preview) ? preview : null;
    if (src) show({ ...fromSnapshot(src, all()), loading: true }, restore);
    const full = await fetchReading(id).catch(() => null);
    if (ask !== asked || root.hidden) return;
    if (full?.expired || full?.filtered || (full && !inMemoryView(full)) || (!full && !src)) {
      onDisplay?.(null);
      clearMedia();
      current = null;
      const back = navigation([], -1, snapshotOf, trail).previous;
      const message = full?.expired ? 'This session expired. Open a fresh Garden link.' :
        full?.filtered ? 'This account is outside the current selection. Check the area, privacy and keepsake filters.' :
        'This record could not be read.';
      root.innerHTML = `<div class="sheet"><div class="rbar">${back || '<span></span>'}<button data-close aria-label="Close the reader">${icon('close')}</button></div>
        <div class="rscroll"><div class="rpage"><h2 id="reader-title">Memory unavailable</h2><p role="status">${message}</p></div></div></div>`;
      root.querySelector('[data-close]').focus();
    } else show(full || fromSnapshot(src, all()), restore);
  }

  function follow(id) {
    if (!current || id === current.recordId) return;
    trail.push({
      id: current.recordId, title: readingTitle(current), lens: shown,
      offset: scroll()?.scrollTop || 0,
      expanded: [...(root.querySelectorAll?.('.roriginal,.rcontext') ?? [])].flatMap((el, i) => el.open ? [i] : []),
    });
    load(id);
  }

  function turn(step, index) {
    if (!current) return;
    const ids = sequence ?? order();
    const at = ids.indexOf(current.recordId);
    const next = ids[index ?? at + step];
    if (at < 0 || !next || next === current.recordId) return;
    trail.length = 0;
    load(next);
  }

  /** @param ids optional order for the Previous and Next controls */
  function open(id, from = document.activeElement, ids = null, perspective) {
    if (root.hidden) {
      opener = from;
      sequence = ids;
    }
    if (document.pointerLockElement) document.exitPointerLock();
    if (LENSES.some(([key]) => key === perspective)) {
      shown = perspective;
      pickedFor = id;
    }
    root.hidden = false;
    load(id);
  }
  function close() {
    if (root.hidden) return;
    asked++;
    clearMedia();
    root.hidden = true;
    root.innerHTML = '';
    current = null;
    sequence = null;
    trail.length = 0;
    pickedFor = null;
    focused = false;
    root.toggleAttribute?.('data-focus', false);
    root.toggleAttribute?.('data-portrait', false);
    const back = opener;
    opener = null;
    onClose?.();
    if (back?.isConnected && 'focus' in back && typeof back.focus === 'function') back.focus();
  }

  const on = (event, handler) => root.addEventListener(event, handler, { signal });
  root.addEventListener('toggle', e => {
    if (e.target.matches('.rindex[open]')) fitChoices(e.target, scroll());
  }, { capture: true, signal });
  root.ownerDocument?.defaultView?.addEventListener('resize', () => {
    const index = root.querySelector('.rindex[open]');
    if (index) fitChoices(index, scroll());
  }, { signal });
  on('click', (e) => {
    if (e.target === root) return close();
    const index = root.querySelector('.rindex[open],.rlens[open],.rmore[open],.rtype[open]');
    if (index?.open && !index.contains(e.target)) index.open = false;
    if (index?.classList?.contains('rmore') && !curation.pending) curationNotice = '';
    const t = e.target.closest('button');
    if (!t || t.disabled) return;
    if (t.dataset.tag && onTag) {
      close();
      onTag(t.dataset.tag);
    } else if (t.dataset.openRestore !== undefined) {
      for (const panel of root.querySelectorAll('.rmore, .rcuration, .rarchive-controls')) panel.open = true;
      root.querySelector('.rarchive-controls summary')?.focus();
    } else if (t.dataset.cancelArchive !== undefined) {
      const controls = t.closest('details');
      controls.open = false;
      controls.querySelector('summary').focus();
    } else if (t.dataset.storyDate) {
      root.querySelector('[data-curation-date]').value = t.dataset.storyDate;
      root.querySelector('[data-curate="date"]').focus();
    } else if (t.dataset.curate) void curate(t.dataset.curate);
    else if (t.dataset.attachment !== undefined) void openAttachment(t);
    else if (t.dataset.close !== undefined) close();
    else if (t.dataset.lens || t.dataset.perspective) {
      pick(t.dataset.lens || t.dataset.perspective);
      render(true);
    } else if (t.dataset.read) follow(t.dataset.read);
    else if (t.dataset.return !== undefined) {
      const previous = trail.pop();
      if (!previous) return;
      pickedFor = previous.id;
      shown = previous.lens;
      load(previous.id, '', previous);
    } else if (t.dataset.step) turn(Number(t.dataset.step));
    else if (t.dataset.jump !== undefined) turn(0, Number(t.dataset.jump));
    else if (t.dataset.portrait !== undefined) {
      const visible = root.toggleAttribute('data-portrait');
      t.setAttribute('aria-expanded', String(visible));
      t.innerHTML = portraitLabel() + ' ' + icon('down');
    } else if (t.dataset.expand !== undefined) {
      focused = !focused;
      keepPlace(() => root.toggleAttribute('data-focus', focused));
      t.title = expandLabel();
      t.setAttribute('aria-label', t.title);
      t.innerHTML = icon(focused ? 'shrink' : 'expand');
    } else if (t.closest?.('.rtype')) {
      keepPlace(() => typography.change(t));
    } else if (t.dataset.walk !== undefined && current) {
      const id = current.recordId;
      opener = null;
      close();
      walk(id);
    } else if (t.dataset.copy) {
      const done = (text) => {
        t.textContent = text;
        setTimeout(() => t.isConnected && (t.textContent = 'Copy'), 1500);
      };
      if (navigator.clipboard) {
        navigator.clipboard.writeText(t.dataset.copy).then(() => done('Copied'), () => done('Copy failed'));
      } else done('Copy failed');
    }
  });
  // WebKit can leave focus on the body after a click inside the dialog.
  const keyboard = root.ownerDocument ?? root;
  keyboard.addEventListener('keydown', (e) => {
    if (root.hidden) return;
    e.stopPropagation();
    if (e.key === 'Escape') {
      e.preventDefault();
      const index = root.querySelector('.rindex[open],.rlens[open],.rmore[open],.rtype[open]');
      if (index?.open) {
        index.open = false;
        return index.querySelector('summary').focus();
      }
      return close();
    }
    const tab = e.target.closest?.('[role="tab"]');
    if (tab && ['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(e.key)) {
      e.preventDefault();
      const at = LENSES.findIndex(([k]) => k === tab.dataset.lens);
      const to = e.key === 'Home' ? 0 : e.key === 'End' ? LENSES.length - 1 : (at + (e.key === 'ArrowRight' ? 1 : -1) + LENSES.length) % LENSES.length;
      pick(LENSES[to][0]);
      render(true);
      root.querySelector('.rlens').open = true;
      root.querySelector('#lens-' + shown)?.focus();
      return;
    }
    if (!e.defaultPrevented && !e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey &&
        (e.key === 'ArrowLeft' || e.key === 'ArrowRight') &&
        !e.target.closest?.('input,textarea,select,audio,video,.sg-portrait')) {
      e.preventDefault();
      if (!e.repeat) turn(e.key === 'ArrowLeft' ? -1 : 1);
      return;
    }
    if (e.key === 'Tab') {
      const stops = [...root.querySelectorAll('summary, button:not([disabled]), input:not([disabled]), select:not([disabled]), [tabindex="0"], [href]')].filter((el) => el.offsetParent !== null);
      if (!stops.length) return;
      const first = stops[0];
      const last = stops[stops.length - 1];
      if (!root.contains(document.activeElement)) {
        e.preventDefault();
        (e.shiftKey ? last : first).focus();
      } else if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
    }
  }, { signal });

  return {
    open,
    close,
    get isOpen() {
      return !root.hidden;
    },
    /** The record on screen, while open. */
    get recordId() {
      return current?.recordId ?? null;
    },
  };
}
