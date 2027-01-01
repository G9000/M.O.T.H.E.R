import { variants } from './word-forms.js';
import { accountText } from './conversation-data.js';

const ignored = new Set('a an and are at by can day did do find for from i in it me moment my of on please recall remember show that the this to was we when where with you'.split(' '));
export const wordPattern = /[\p{L}\p{N}][\p{L}\p{N}\p{M}]*/gu;
const words = (s) => String(s ?? '').toLowerCase().match(wordPattern) ?? [];

export const clueWords = clue => [...new Set(words(clue).filter(word => !ignored.has(word)))];

export const unspaced = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}ー\p{Script=Thai}\p{Script=Lao}\p{Script=Khmer}\p{Script=Myanmar}]/u;
const particles = /[\p{Script=Hiragana}的了是在和与也都就而及或吗呢吧啊我你他她它们这那个之什么怎哪]+/u;

// Chinese and Japanese clues arrive as one unbroken run. Look for the parts between particles.
function clueParts(clue) {
  return [...new Set(clueWords(clue).flatMap(word => {
    const parts = unspaced.test(word) ? word.split(particles).filter(part => [...part].length > 1) : [];
    return parts.length ? parts : [word];
  }))];
}

function position(text, phrase) {
  if (unspaced.test(phrase)) return text.indexOf(phrase);
  for (let i = text.indexOf(phrase); i !== -1; i = text.indexOf(phrase, i + 1)) {
    if (!/[\p{L}\p{N}\p{M}]$/u.test(text.slice(0, i)) &&
        !/^[\p{L}\p{N}\p{M}]/u.test(text.slice(i + phrase.length))) return i;
  }
  return -1;
}

function wordPositions(text) {
  const starts = new Map();
  for (const {0: word, index} of text.matchAll(wordPattern))
    if (!starts.has(word)) starts.set(word, index);
  return starts;
}

// The spelling in the clue wins over another form of the word.
function finder(heading, body) {
  const title = wordPositions(heading), content = wordPositions(body);
  return ({ word, forms }) => {
    if (unspaced.test(word)) {
      const inTitle = heading.includes(word), at = body.indexOf(word);
      return (inTitle || at >= 0) && { word, exact:true, inTitle, at:inTitle ? undefined : at };
    }
    const inTitle = title.has(word) || forms.some(form => title.has(form));
    if (title.has(word) || content.has(word)) return { word, exact:true, inTitle, at:title.has(word) ? undefined : content.get(word) };
    const form = forms.find(f => title.has(f)) ?? forms.find(f => content.has(f));
    return form && { word:form, exact:false, inTitle, at:inTitle ? undefined : content.get(form) };
  };
}

// Lowercasing can expand a letter. Map the offset back before clipping the original.
export function matchWindow(text, at, limit) {
  if (text.length <= limit) return {excerpt:text, truncated:false};
  if (limit <= 0) return {excerpt:'', truncated:true};
  let lower = 0, original = 0;
  for (const ch of text) {
    if (lower >= at) break;
    lower += ch.toLowerCase().length;
    original += ch.length;
  }
  let start = Math.max(0, original - Math.min(52, Math.floor(limit / 3)));
  if (/[\uDC00-\uDFFF]/.test(text.charAt(start))) start--;
  const prefix = start ? '…' : '';
  const body = text.slice(start, start + limit - prefix.length).replace(/[\uD800-\uDBFF]$/, '');
  return {excerpt:prefix + body, truncated:start + body.length < text.length};
}

// Reading room searches require every word. Ask and the walk can show partial leads.
function ranked(records, parts, phrase = '') {
  if (!parts.length) return [];
  const requireAll = phrase.length > 0;
  const terms = parts.map(word => ({ word, forms:variants(word) }));
  const results = [];
  for (const record of records) {
    const title = (record.title ?? '').toLowerCase();
    const text = (requireAll ? accountText(record) : null) ?? record.content ?? '';
    const body = text.toLowerCase();
    const hits = terms.map(finder(title, body)).filter(Boolean);
    if (!hits.length || (requireAll && hits.length !== terms.length)) continue;
    const full = requireAll ? position(body, phrase) : -1;
    const at = full >= 0 ? full : hits.find(h => h.at !== undefined)?.at ?? 0;
    results.push({
      record, text, at, matched:hits.map(h => h.word),
      exactPhrase:Number(full >= 0 || (requireAll && position(title, phrase) >= 0)),
      exact:hits.filter(h => h.exact).length,
      titleMatches:hits.filter(h => h.inTitle).length,
      pinned:Number(requireAll && !!record.pinned),
    });
  }
  return results.sort((a, b) =>
    b.exactPhrase - a.exactPhrase || b.matched.length - a.matched.length ||
    b.exact - a.exact || b.titleMatches - a.titleMatches || b.pinned - a.pinned ||
    String(b.record.updatedAt ?? '').localeCompare(String(a.record.updatedAt ?? '')) || String(a.record.id).localeCompare(String(b.record.id)));
}

export function rankMoments(records, clue, includeKeepsakes = false) {
  const visible = records.filter(r => !r.sourceReview && (includeKeepsakes || !r.keepsake) &&
    !['retracted', 'superseded', 'cancelled'].includes(r.status));
  return ranked(visible, clueParts(clue));
}

export function previewMatches(records, clue, offset, limit) {
  const hits = ranked(records, clueWords(clue), clue.trim().toLowerCase());
  const page = hits.slice(offset, offset + limit).map(({record, matched, text, at}) => {
    const {excerpt, truncated} = matchWindow(text, at, 440);
    const matchExcerpt = truncated ? excerpt.slice(0,439).replace(/[\uD800-\uDBFF]$/, '') + '…' : excerpt;
    return {...record, matchedWords:matched, matchExcerpt};
  });
  return {records:page, total:hits.length, nextOffset: offset + limit < hits.length ? offset + limit : null};
}
