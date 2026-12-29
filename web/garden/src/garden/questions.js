import { chapterEventDate } from './chapters.js';
import { eligible, inArea, inMemoryView } from './browse.js';
import { clueWords, matchWindow, rankMoments } from './moments.js';
import { accountText } from './conversation-data.js';
import { storyPreview } from './story.js';

const questionWords = new Set('what which why who how have has had were our your their its there did does would should about could tell some any us they she he'.split(' '));
const inside = (date, range) => date >= range.since && date < range.before;

const interrogative = /^¿?(?:what|who|when|where|which|why|how|cuánto|qué|quién|cómo|dónde|cuándo|qui|où|quel|quelle|combien|comment|de quelle|wie|wo|wer|welche|quanto|de que|onde|quem|como|apa|siapa|di mana)(?:\s|$)/iu;
const startsQuestion = part => interrogative.test(part) && /\s+\S/u.test(part);
const conjunction = /,?\s+(?:and|y|et|und|e|dan)\s+/iu;

export function shorterQueries(text) {
  if (!/\s/u.test(text) || /[@/:_#\d]/u.test(text)) return [];
  const terms = new Set(clueWords(text));
  const choices = [];
  for (const word of text.match(/[\p{L}\p{M}]+/gu) ?? []) {
    const lower = word.toLowerCase();
    if (!terms.delete(lower) || questionWords.has(lower) || word.length < 3 || word.length > 32 ||
        interrogative.test(lower) || ['much', 'many'].includes(lower)) continue;
    choices.push(word);
    if (choices.length === 4) break;
  }
  return choices;
}

// Offer explicit follow-ups. Keep the submitted question intact for returning to both parts.
export function separateQuestions(text) {
  const question = text.trim();
  if (question.length > 200 || question.includes('://')) return [];
  const pair = question.match(/^([^?？]+[?？])\s*([^?？]+[?？])$/u);
  let first, second;
  if (pair) {
    [, first, second] = pair;
    if ([first, second].some(q => q.split(conjunction).slice(1).some(startsQuestion))) return [];
  } else {
    const parts = question.replace(/[?？]$/u, '').split(conjunction);
    if (parts.length !== 2 || parts.some(part => /[?？]/u.test(part) || !startsQuestion(part))) return [];
    first = parts[0] + '?';
    second = parts[1].replace(/^./u, c => c.toUpperCase()) + '?';
    if (first.startsWith('¿') && !second.startsWith('¿')) second = '¿' + second;
  }
  const item = first.match(/^what colou?r is (my [a-z-]+(?: [a-z-]+)?)\?$/iu)?.[1];
  if (item && /^how much did i (?:pay for|spend on) it\?$/iu.test(second))
    second = second.replace(/it\?$/iu, item + '?');
  else if (/\b(?:it|its|him|them|they|he|she|there|that|these|those)\b/iu.test(second)) return [];
  return first === second ? [] : [first, second];
}

function quote(bytes, clipped, {startByte, endByte}, passage) {
  if (!Number.isSafeInteger(startByte) || !Number.isSafeInteger(endByte) || startByte < 0 || endByte <= startByte) return '';
  if (endByte > bytes.length) {
    if (clipped && passage?.text && passage.source === 'content' &&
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

function supportingSentence(record) {
  const clue = record.recallReason?.corroboration;
  if (record.leadOnly || !record.excerpt || clue?.source !== 'content') return '';
  const bytes = new TextEncoder().encode(record.excerpt);
  if (clue.kind !== 'multiple_properties' || !Array.isArray(clue.parts))
    return quote(bytes, record.truncated, clue, record.passage);
  if (clue.parts.length !== 2) return '';
  const passages = Array.isArray(record.passages) ? record.passages : [];
  return clue.parts.map((part, i) => {
    if (part?.questionPart !== i + 1 || part.startByte < clue.startByte || part.endByte > clue.endByte) return '';
    const matching = passages.find(p => p?.questionPart === part.questionPart);
    const text = quote(bytes, record.truncated, part, matching);
    return text ? (i + 1) + '. ' + text : '';
  }).filter(Boolean).join('\n');
}

export function questionPassage(record) {
  if ((record.kind || record.memorySpace) && !inMemoryView(record)) return '';
  const selection = accountText({content:record.excerpt, truncated:record.truncated});
  if (selection !== null) return selection;
  const sentence = supportingSentence(record);
  if (sentence) return sentence;
  const match = record.leadOnly || !record.recallReason?.corroboration ? record.match : null;
  if (match?.startByte > 0 && match.text) return '…' + match.text + (match.truncated ? '…' : '');
  return record.excerpt ? storyPreview(record, record.excerpt) + (record.truncated ? '…' : '') : '';
}

export function snapshotQuestion(records, args, offset = 0) {
  const words = clueWords(args.question).filter(w => !questionWords.has(w)).join(' ');
  const person = args.person?.toLowerCase();
  const dates = args.compare || args.eventSince;
  const comparison = args.compare ? { earlier: 0, later: 0 } : null;
  let undated = 0;
  const selected = [];
  for (const r of inArea(records, { area: args.area, privacy: args.privacy, includeKeepsakes: false })) {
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
  const page = ranked.slice(offset, offset + args.limit).map(({ record, at }) => {
    const { excerpt, truncated } = matchWindow(record.content, at, limit);
    return { ...record, excerpt, truncated: record.truncated || truncated,
      recallReason: { lexical: true }, eventDate: record.event };
  });
  return { records: page, comparison, dateCoverage: { undated },
    pagination: { matchingRecords: ranked.length, hasMore: offset + page.length < ranked.length } };
}
