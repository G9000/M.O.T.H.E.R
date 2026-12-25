import { variants } from './word-forms.js';

const ignored = new Set('a an and are at by can day did do find for from i in it me moment my of on please recall remember show that the this to was we when where with you'.split(' '));
const words = (s) => String(s ?? '').toLowerCase().match(/[\p{L}\p{N}][\p{L}\p{N}\p{M}]*/gu) ?? [];

export const clueWords = clue => [...new Set(words(clue).filter(word => !ignored.has(word)))];

const unspaced = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}ー\p{Script=Thai}\p{Script=Lao}\p{Script=Khmer}\p{Script=Myanmar}]/u;
const particles = /[\p{Script=Hiragana}的了是在和与也都就而及或吗呢吧啊我你他她它们这那个之什么怎哪]+/u;

// Chinese and Japanese clues arrive as one unbroken run. Look for the parts between particles.
function clueParts(clue) {
  return [...new Set(clueWords(clue).flatMap(word => {
    const parts = unspaced.test(word) ? word.split(particles).filter(part => [...part].length > 1) : [];
    return parts.length ? parts : [word];
  }))];
}

// The spelling in the clue wins over another form of the word.
function finder(record) {
  const text = [record.title, record.content].map(s => String(s ?? '').toLowerCase());
  const [title, content] = text.map(s => new Set(words(s)));
  return ({ word, forms }) => {
    if (unspaced.test(word)) return text.some(s => s.includes(word)) && { word, exact:true, inTitle:text[0].includes(word) };
    const inTitle = title.has(word) || forms.some(form => title.has(form));
    if (title.has(word) || content.has(word)) return { word, exact:true, inTitle };
    const form = forms.find(f => title.has(f)) ?? forms.find(f => content.has(f));
    return form && { word:form, exact:false, inTitle };
  };
}

export function rankMoments(records, clue, includeKeepsakes = false, parts = clueParts(clue)) {
  const terms = parts.map(word => ({ word, forms:variants(word) }));
  return records.filter((r) => !r.sourceReview && (includeKeepsakes || !r.keepsake) && !['retracted', 'superseded', 'cancelled'].includes(r.status)).map((record) => {
    const hits = terms.map(finder(record)).filter(Boolean);
    return {record, matched: hits.map(h => h.word), exact: hits.filter(h => h.exact).length,
      titleMatches: hits.filter(h => h.inTitle).length};
  }).filter((hit) => hit.matched.length).sort((a, b) =>
    b.matched.length - a.matched.length || b.exact - a.exact || b.titleMatches - a.titleMatches ||
    String(b.record.updatedAt ?? '').localeCompare(String(a.record.updatedAt ?? '')) || String(a.record.id).localeCompare(String(b.record.id)));
}
