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

export function accountText(record) {
  const value = conversation(record);
  if (!value) return null;
  if (value.incomplete) return '';
  return value.notes.map(n => [n.label, n.author, n.text].filter(Boolean).join(' · ')).join('\n');
}
