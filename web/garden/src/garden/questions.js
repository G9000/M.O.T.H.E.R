import { chapterEventDate } from './chapters.js';
import { eligible, inArea } from './browse.js';
import { clueWords, rankMoments } from './moments.js';
import { conversation } from './conversation.js';
import { storyPreview } from './story.js';

const questionWords = new Set('what which why who how have has had were our your their its there did does would should about could tell some any us they she he'.split(' '));
const inside = (date, range) => date >= range.since && date < range.before;

function accountText(record) {
  const value = conversation(record);
  if (!value) return null;
  if (value.incomplete) return '';
  return value.notes.map(n => [n.label, n.author, n.text].filter(Boolean).join(' · ')).join('\n');
}

function supportingSentence(record) {
  const clue = record.recallReason?.corroboration;
  const passage = record.passage;
  if (passage?.text && passage.source === 'completed' && record.kind === 'checkpoint') {
    const index = (record.leadOnly || !clue) ?
      (record.recallReason?.lexical?.completedIndex ?? record.recallReason?.readerStep) :
      (clue.source === 'completed' && clue.startByte === passage.startByte && clue.endByte === passage.endByte
        ? clue.completedIndex : undefined);
    if (Number.isSafeInteger(index) && index >= 0 && index === passage.completedIndex)
      return passage.text + (passage.truncated ? '…' : '');
  }
  if (record.leadOnly || !record.excerpt || clue?.source !== 'content') return '';
  const {startByte, endByte} = clue;
  if (!Number.isSafeInteger(startByte) || !Number.isSafeInteger(endByte) || startByte < 0 || endByte <= startByte) return '';
  const bytes = new TextEncoder().encode(record.excerpt);
  if (endByte > bytes.length) {
    if (record.truncated && passage?.text && passage.source === 'content' &&
        passage.startByte === startByte && passage.endByte === endByte)
      return passage.text + (passage.truncated ? '…' : '');
    return '';
  }
  try {
    return new TextDecoder('utf-8', {fatal:true}).decode(bytes.subarray(startByte, endByte)).trim();
  } catch {
    return '';
  }
}

export function questionPassage(record) {
  const selection = accountText({content:record.excerpt, truncated:record.truncated});
  if (selection !== null) return selection;
  const sentence = supportingSentence(record);
  if (sentence) return sentence;
  const match = record.leadOnly || !record.recallReason?.corroboration ? record.match : null;
  if (match?.source === 'completed' && match.text && record.kind === 'checkpoint')
    return match.text + (match.truncated ? '…' : '');
  if (match?.startByte > 0 && match.text) return '…' + match.text + (match.truncated ? '…' : '');
  if (match?.source === 'title+newline+content+completed' && match.text && record.kind === 'checkpoint')
    return match.text + (match.truncated ? '…' : '');
  return record.excerpt ? storyPreview(record, record.excerpt) + (record.truncated ? '…' : '') : '';
}

export function snapshotQuestion(records, args, offset = 0) {
  const words = clueWords(args.question).filter(w => !questionWords.has(w)).join(' ');
  const person = args.person?.toLowerCase();
  const dates = args.compare || args.eventSince;
  const comparison = args.compare ? { earlier: 0, later: 0 } : null;
  let undated = 0;
  const selected = [];
  for (const r of inArea(records, { area: args.area, privacy: args.privacy, memoryView: args.memoryView, includeKeepsakes: false })) {
    if (!eligible(r) || (args.kind && r.kind !== args.kind) || (args.basis && r.basis !== args.basis)) continue;
    const content = accountText(r) ?? r.content ?? '';
    if (person && !(r.title + '\n' + content).toLowerCase().includes(person)) continue;
    const event = chapterEventDate(r);
    if (dates && !event) { undated++; continue; }
    let period;
    if (event && args.compare) {
      if (inside(event.value, args.compare.earlier)) period = 'earlier';
      else if (inside(event.value, args.compare.later)) period = 'later';
      else continue;
    } else if (event && args.eventSince && (event.value < args.eventSince || event.value >= args.eventBefore)) continue;
    selected.push({ ...r, content, event, period });
  }
  const ranked = rankMoments(selected, words);
  if (args.order === 'earliest' || args.order === 'latest') {
    const direction = args.order === 'earliest' ? 1 : -1;
    ranked.sort(({record:a}, {record:b}) => a.event && b.event ?
      direction * a.event.value.localeCompare(b.event.value) : Number(!!b.event) - Number(!!a.event));
  }
  if (comparison) for (const { record } of ranked) comparison[record.period]++;
  const limit = args.previewMaxChars ?? 280;
  const page = ranked.slice(offset, offset + args.limit).map(({ record, matched }) => {
    const start = Math.max(0, record.content.toLowerCase().indexOf(matched[0]) - 64);
    return { ...record, excerpt: (start ? '…' : '') + record.content.slice(start, start + limit),
      truncated: record.truncated || record.content.length > start + limit,
      recallReason: { lexical: true }, eventDate: record.event };
  });
  return { records: page, comparison, dateCoverage: { undated },
    pagination: { matchingRecords: ranked.length, hasMore: offset + page.length < ranked.length } };
}
