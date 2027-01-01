import { attachmentBlob } from './session.js';
import { mediaElement } from './media.js';
import { matchesPrivacy } from './privacy.js';
import { esc, icon } from './reading-nav.js';

const isImage = a => Boolean(a?.mediaType?.startsWith('image/'));

/** Approved media under a story. Pictures open as they come into view. Recordings wait for a click. */
export function createAttachments() {
  const urls = new Set();
  const blobs = new Map();
  /** @type {IntersectionObserver | null} */
  let observer = null;
  let owner = null;

  function clear() {
    observer?.disconnect();
    observer = null;
    for (const url of urls) URL.revokeObjectURL(url);
    urls.clear();
  }
  function forget() {
    clear();
    blobs.clear();
    owner = null;
  }
  function html(r, { sources = false, heading = '' } = {}) {
    if (!r.attachments?.length && !r.mediaWithheld) return '';
    const media = (r.attachments ?? []).map((a, i) => {
      const name = esc(a.acquisition?.originalFilename || a.mediaType);
      const details = sources
        ? `<dl class="rfacts"><dt>Original SHA-256</dt><dd><code>${esc(a.originalSha256)}</code></dd><dt>Evidence</dt><dd>${esc(a.link.evidenceId)}</dd><dt>Source</dt><dd>${esc(a.acquisition?.source || 'Owner-selected file')}</dd><dt>Approved</dt><dd>${esc(a.link.approvedAt)}</dd><dt>Event date</dt><dd>${esc(a.acquisition?.eventTime?.at || 'Unknown')}</dd></dl>` : '';
      return `<figure><button data-attachment="${i}">${icon(isImage(a) ? 'photo' : 'play')}<span>Open ${name}</span></button><figcaption>${esc(a.variant)} · ${a.sample ? 'Sample' : 'Owner-approved'}</figcaption>${details}</figure>`;
    }).join('');
    return `<section class="rmedia" aria-label="Moments captured">${heading ? `<h3>${esc(heading)}</h3>` : ''}${media}${r.mediaWithheld ? '<p>Media not available in this view.</p>' : ''}</section>`;
  }
  async function open(button, r, focus = true) {
    const a = r?.attachments?.[Number(button.dataset.attachment)];
    if (!a) return;
    button.disabled = true;
    try {
      const blob = a.blob ?? blobs.get(a.sha256) ?? await attachmentBlob(a.sha256);
      if (!button.isConnected) return;
      if (!blob) throw Error();
      if (isImage(a) && owner === r.recordId) blobs.set(a.sha256, blob);
      const url = URL.createObjectURL(blob);
      urls.add(url);
      const media = mediaElement(a.mediaType.split('/')[0], a.acquisition?.originalFilename || 'Attached image', url);
      media.style.maxWidth = '100%';
      media.style.maxHeight = '70vh';
      button.after(media);
      button.hidden = true;
      if (focus) {
        media.tabIndex = 0;
        media.focus();
      }
    } catch {
      if (button.isConnected) { button.disabled = false; button.textContent = 'Media unavailable. Retry'; }
    }
  }
  /** Sensitive memories keep their pictures closed until asked. */
  function reveal(root, r) {
    if (owner !== r.recordId) blobs.clear();
    owner = r.recordId;
    if (!globalThis.IntersectionObserver || matchesPrivacy(r, { sensitivity: 'sensitive' })) return;
    const buttons = [...root.querySelectorAll('[data-attachment]')]
      .filter(b => isImage(r.attachments[Number(b.dataset.attachment)]));
    if (!buttons.length) return;
    observer = new IntersectionObserver(entries => {
      for (const { target, isIntersecting } of entries) {
        if (!isIntersecting || !(target instanceof HTMLButtonElement)) continue;
        observer?.unobserve(target);
        if (!target.disabled && !target.hidden) void open(target, r, false);
      }
    }, { rootMargin: '200px' });
    for (const button of buttons) observer.observe(button);
  }
  return { html, open, reveal, clear, forget };
}
