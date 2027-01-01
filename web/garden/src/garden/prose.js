import { esc } from './reading-nav.js';
import { story, storyBlocks, storyText } from './story.js';
import { conversation } from './conversation-data.js';
import { unspaced } from './moments.js';
import { matchesPrivacy, narrative } from './privacy.js';

const sentences = Intl.Segmenter && new Intl.Segmenter(undefined, { granularity: 'sentence' });

// Keep authored lines together. Only add breaks between intact sentences in dense prose.
function paragraphs(text) {
  return text.split(/\r?\n(?:[ \t]*\r?\n)+/).flatMap(body => {
    if (!sentences || body.length <= 420 || /[\r\n]/.test(body)) return [body];
    const blocks = [];
    let block = '';
    for (const { segment } of sentences.segment(body)) {
      if (segment !== '…' && block && (block.length >= 180 || block.length + segment.length > 320)) {
        blocks.push(block);
        block = '';
      }
      block += segment;
    }
    if (block) blocks.push(block);
    return blocks;
  });
}

export const accountHtml = text => paragraphs(text).map(p => '<p>' + esc(p) + '</p>').join('');

export function storyHtml(note) {
  return storyBlocks(note).map(({ tag, text }) => {
    if (tag === 'ul') return '<ul>' + text.split('\n').map(line => '<li>' + esc(line) + '</li>').join('') + '</ul>';
    if (tag === 'blockquote') return '<blockquote>' + esc(text) + '</blockquote>';
    if (tag === 'h3') return '<h3>' + esc(text) + '</h3>';
    return accountHtml(text);
  }).join('');
}

/** The first words of a memory for a caption. Sensitive memories keep theirs for the reader. */
export function openingLine(record, limit = 150) {
  if (record.kind !== 'memory' || matchesPrivacy(record, { sensitivity:'sensitive' })) return '';
  const notes = conversation(record)?.notes ?? [];
  const text = (notes.find(n => n.label === 'User') ?? notes[0])?.text ??
    (record.content?.trimStart().startsWith('{') ? '' : storyText(story(narrative(record))));
  const plain = text.split('\n').filter(line => !/^(?:Person|Place|Subject|Topic)\s*:/i.test(line)).join(' ');
  return preview(plain.replace(/\s+/gu, ' ').trim(), limit).replace(/([.!?。！？])…$/u, '$1');
}

/** A reading time for stories long enough to plan for. Scripts without spaces count characters. */
export function readingTime(text) {
  let characters = 0;
  const spaced = text.replace(/\p{L}/gu, letter => {
    if (!unspaced.test(letter)) return letter;
    characters++;
    return ' ';
  });
  const minutes = Math.round((spaced.match(/\S+/gu) ?? []).length / 220 + characters / 450);
  return minutes >= 2 ? minutes + ' min read' : '';
}

export function matchNote(row, passage) {
  if (!row.matchedWords?.length) return '';
  const reason = 'Matched ' + row.matchedWords.map(word => '“' + word + '”').join(' · ');
  if (!passage || !row.matchExcerpt) return reason;
  const plain = text => text.replace(/\s+/gu, ' ').trim();
  const snippet = plain(row.matchExcerpt.replace(/^…|…$/gu, ''));
  return plain(passage).includes(snippet) ? reason : reason + '\n' + row.matchExcerpt;
}

export function preview(text, limit = 660) {
  if (text.length <= limit) return text;
  let end = 0;
  if (sentences) {
    for (const { segment } of sentences.segment(text)) {
      if (end + segment.length > limit) break;
      end += segment.length;
    }
  }
  if (end < limit / 2) {
    const prefix = text.slice(0, limit).replace(/[\uD800-\uDBFF]$/, '');
    const word = prefix.replace(/\s+\S*$/u, '');
    end = word.length >= limit / 2 ? word.length : prefix.length;
  }
  return text.slice(0, end).trimEnd() + '…';
}
