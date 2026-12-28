import { esc } from './reading-nav.js';
import { accountHtml, preview as opening } from './prose.js';

export { conversation } from './conversation-data.js';

export function conversationHtml(capture, preview = false) {
  if (capture.incomplete) return `<p class="rnote">${preview ?
    'Open the full record to check the saved conversation.' :
    'The speaker labels could not be verified. Open Sources to see the available text.'}</p>`;
  let remaining = preview ? 660 : Infinity;
  const parts = [];
  for (const n of capture.notes) {
    if (remaining <= 0 || (preview && parts.length === 3)) {
      parts.push('<p class="rmeta">More in the full record</p>');
      break;
    }
    const excerpt = opening(n.text, remaining);
    remaining -= n.text.length;
    const byline = [n.label, n.author, n.spokenAt].filter(Boolean).join(' · ');
    parts.push(`<section class="rturn"><h3>${esc(byline)}</h3><div class="rtext raccount">${accountHtml(excerpt)}</div></section>`);
    if (remaining < 0) {
      parts.push('<p class="rmeta">More in the full record</p>');
      break;
    }
  }
  if (capture.source && !preview) parts.push(`<p class="rmeta">Saved source · ${esc(capture.source)}</p>`);
  return `<div class="rconversation">${parts.join('')}</div>`;
}
