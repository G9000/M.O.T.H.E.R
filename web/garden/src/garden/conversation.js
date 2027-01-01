import { esc } from './reading-nav.js';
import { accountHtml } from './prose.js';

export { conversation } from './conversation-data.js';

export function conversationHtml(capture) {
  if (capture.incomplete) return '<p class="rnote">The speaker labels could not be verified. Open Sources to see the available text.</p>';
  const parts = capture.notes.map(n => {
    const byline = [n.label, n.author, n.spokenAt].filter(Boolean).join(' · ');
    return `<section class="rturn"><h3>${esc(byline)}</h3><div class="rtext raccount">${accountHtml(n.text)}</div></section>`;
  });
  if (capture.source) parts.push(`<p class="rmeta">Saved source · ${esc(capture.source)}</p>`);
  return `<div class="rconversation">${parts.join('')}</div>`;
}
