// Regular English endings for offline clues. Keep these rules in step with
// src/word_forms.rs. Both read contracts/word-forms.json in their tests.
const separate = new Set('earring earrings evening evenings herring herrings lens news outing outings stocking stockings united wicked'.split(' '));
const vowel = c => 'aeiou'.includes(c);
const hisses = word => /(?:[sxz]|ch|sh)$/.test(word);
const syllables = word => (word.replace(/^y/, '-').match(/[aeiouy]+/g) ?? []).length;
const shortClose = word => /[^aeiou][aeiou][^aeiouwxy]$/.test(word);

function verbBases(stem) {
  if (!stem) return [];
  const last = stem.slice(-1);
  if (stem.length > 2 && stem.at(-2) === last && !vowel(last)) {
    const single = !'lszf'.includes(last) || (last === 'l' && syllables(stem) > 1);
    return single ? [stem, stem.slice(0, -1)] : [stem];
  }
  if (shortClose(stem) && syllables(stem) === 1) return [stem + 'e'];
  return (!vowel(last) && last !== 'y') || last === 'u' ? [stem, stem + 'e'] : [stem];
}

function bases(word) {
  let out = [];
  if (word.endsWith('ies')) out = [word.slice(0, -1), word.slice(0, -3) + 'y'];
  else if (/[^sui]s$/.test(word)) {
    const stem = word.slice(0, -1), short = stem.slice(0, -1);
    out = stem.endsWith('e') && (hisses(short) || short.endsWith('o')) ? [stem, short] : [stem];
  } else if (word.endsWith('ied')) out = [word.slice(0, -3) + 'y'];
  else if (/(?:^|[^e])ed$/.test(word)) out = verbBases(word.slice(0, -2));
  else if (word.endsWith('ing')) out = verbBases(word.slice(0, -3));
  return out.filter(s => s.length > 2 && syllables(s) && !s.endsWith('yy'));
}

function plural(word) {
  if (/[^aeiou]y$/.test(word)) return [word.slice(0, -1) + 'ies'];
  if (hisses(word)) return [word + 'es'];
  return word.endsWith('o') ? [word + 's', word + 'es'] : [word + 's'];
}

function endings(word) {
  const out = plural(word);
  if (word.endsWith('ee')) return [...out, word + 'ing'];
  if (word.endsWith('e')) return [...out, word + 'd', (/[oy]e$/.test(word) ? word : word.slice(0, -1)) + 'ing'];
  if (/[^aeiou]y$/.test(word)) return [...out, word.slice(0, -1) + 'ied', word + 'ing'];
  const short = shortClose(word), last = word.slice(-1);
  if (short) out.push(word + last + 'ed', word + last + 'ing');
  if (!short || syllables(word) > 1) out.push(word + 'ed', word + 'ing');
  return out;
}

export function variants(word) {
  if (!/^[a-z]{3,}$/.test(word) || !syllables(word)) return [];
  const own = separate.has(word);
  const found = bases(word).filter(s => separate.has(s) === own);
  const extra = !found.length ? endings(word) : word.endsWith('ing') ? plural(word) : [];
  const all = [...found, ...extra, ...found.flatMap(endings)];
  return [...new Set(all)].filter(s => s !== word && separate.has(s) === own).sort();
}
