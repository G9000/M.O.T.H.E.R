import { workingMemory } from './browse.js';

// Recognize only a complete final block. Ambiguous or clipped details stay in the story.
function footer(text) {
  const start = text.lastIndexOf('\n\n## Details\n');
  if (start <= 0) return null;
  const lines = text.slice(start + '\n\n## Details\n'.length).trim().split('\n');
  if (lines.length > 3) return null;
  const details = { when:'', zone:'', source:'' };
  for (const line of lines) {
    const match = /^- (When|Time zone|Source):[ \t]+(\S.*)$/.exec(line);
    if (!match) return null;
    const field = match[1] === 'When' ? 'when' : match[1] === 'Source' ? 'source' : 'zone';
    if (details[field]) return null;
    details[field] = match[2].trimEnd();
  }
  const body = text.slice(0, start).trimEnd();
  return body ? { text:body, ...details } : null;
}

// Older writers sometimes put the first sentence right after the source's time zone.
// An arbitrary period could belong to an abbreviation, a URL or the story.
function leadingSource(text) {
  if (!text.startsWith('Source:') || /^Source:[^\n]*\b(?:private|confidential|sensitive)\b/i.test(text)) return null;
  const match = /^Source:[ \t]+(.{1,300}?), ((?:Africa|America|Antarctica|Arctic|Asia|Atlantic|Australia|Europe|Indian|Pacific|Etc)\/[\w+-]+(?:\/[\w+-]+)?)\.\s+(?=\S)/.exec(text);
  if (match && !/[.!?]\s/.test(match[1])) {
    return { text:text.slice(match[0].length), source:match[1], zone:match[2], when:'' };
  }
  const line = /^Source:[ \t]+(\S.{0,299})\n\s*(?=\S)/.exec(text);
  if (line && !/[.!?]\s+\S/.test(line[1])) {
    return { text:text.slice(line[0].length), source:line[1].trimEnd(), zone:'', when:'' };
  }
  return null;
}

export function story(record) {
  const content = record.content ?? '';
  const literal = { text:content, when:'', zone:'', source:'', markdown:false };
  if (record.kind !== 'memory' || workingMemory(record) || content.trimStart().startsWith('{')) return literal;
  const text = content.replaceAll('\r\n', '\n');
  const parsed = (!record.truncated && footer(text)) || leadingSource(text);
  return { ...literal, ...(parsed || { text }), markdown:true };
}

// Headings occupy one line. Quotes and lists still require a whole block.
export function storyBlocks(note) {
  if (!note.markdown) return [{ tag:'p', text:note.text }];
  const blocks = [];
  let fence = '';
  function appendBody(lines, keepEmpty = false) {
    if (!lines.length) return;
    const tag = lines.every(line => /^> \S/.test(line)) ? 'blockquote'
      : lines.every(line => /^- \S/.test(line)) ? 'ul' : 'p';
    const text = (tag === 'p' ? lines : lines.map(line => line.slice(2))).join('\n');
    if (text || keepEmpty) blocks.push({ tag, text });
  }
  for (const text of note.text.split(/\n(?:[ \t]*\n)+/)) {
    let lines = [];
    for (const line of text.split('\n')) {
      const marker = /^ {0,3}(`{3,}|~{3,})(.*)$/.exec(line);
      if (marker && !fence) fence = marker[1];
      else if (marker && marker[1].startsWith(fence) && !marker[2].trim()) fence = '';
      if (!fence && /^## \S/.test(line)) {
        appendBody(lines);
        lines = [];
        blocks.push({ tag:'h3', text:line.slice(3) });
      } else lines.push(line);
    }
    appendBody(lines, !text);
  }
  return blocks;
}

export function storyText(note) {
  return storyBlocks(note).map(block => block.tag === 'ul' ? block.text.replace(/^/gm, '• ') : block.text).join('\n\n');
}

export function storyPreview(record, passage) {
  return record.kind === 'memory' && !record.content?.trimStart().startsWith('{')
    ? storyText(story({...record, content:passage})) : passage;
}
