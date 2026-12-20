
import { esc } from './reading-nav.js';
import { accountHtml, preview as opening } from './prose.js';

const FORMAT = 'mother.selected-conversation.v1';
const speaker = { user: 'User', assistant: 'Assistant', other: 'Other speaker' };
const text = value => typeof value === 'string' && Boolean(value.trim());
const note = item => text(item?.author) && text(item.text);

// Never infer roles from prose or from a partially fetched JSON object.
// An incomplete selection can still be inspected verbatim under Sources.
export function conversation(record) {
  const raw = record.content;
  if (typeof raw !== 'string' || !raw.trimStart().startsWith('{')) return null;
  let data;
  try { data = JSON.parse(raw); }
  catch {
    const field = /[{,]\s*"format"\s*:\s*"[^"\\]*"/.exec(raw);
    if (!field) return null;
    try { data = JSON.parse(raw.slice(0, field.index + field[0].length) + '}'); }
    catch { return null; }
    return data.format === FORMAT ? { incomplete: true } : null;
  }
  if (data?.format !== FORMAT) return null;
  if (record.truncated || !Array.isArray(data.originals) || !data.originals.length ||
      !data.originals.every(p => text(p?.text) && Object.hasOwn(speaker, p.speaker) &&
        (p.author == null || text(p.author)) && (p.spokenAt == null || text(p.spokenAt))) ||
      !Array.isArray(data.corrections ?? []) || !(data.corrections ?? []).every(note) ||
      (data.summary != null && !note(data.summary)) ||
      (data.whyItMattered != null && !note(data.whyItMattered))) return { incomplete: true };
  const notes = (data.corrections ?? []).slice().reverse().map(n => ({ ...n, label: 'Correction' }));
  for (const p of data.originals) notes.push({ ...p, label: speaker[p.speaker] });
  if (data.summary) notes.push({ ...data.summary, label: 'Summary' });
  if (data.whyItMattered) notes.push({ ...data.whyItMattered, label: 'Why it mattered' });
  return { notes, source: text(data.sourceRef) ? data.sourceRef : '' };
}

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
