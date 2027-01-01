import { unspaced, wordPattern } from './moments.js';

/** Where the matched words fall in the original text, as [start, end] pairs. */
export function wordRanges(text, words) {
  const wanted = new Set(words.map(word => word.toLowerCase()));
  const ranges = [];
  for (const { 0: word, index } of text.matchAll(wordPattern))
    if (wanted.has(word.toLowerCase())) ranges.push([index, index + word.length]);
  for (const word of wanted) {
    if (!unspaced.test(word)) continue;
    for (let at = text.indexOf(word); at !== -1; at = text.indexOf(word, at + word.length))
      if (!ranges.some(([start]) => start === at)) ranges.push([at, at + word.length]);
  }
  return ranges.sort((a, b) => a[0] - b[0]);
}

/** Mark words without touching the story's markup. Returns the first range in the last root. */
export function markWords(roots, words = []) {
  const highlights = globalThis.CSS?.highlights;
  highlights?.delete('clue');
  if (!words.length) return null;
  const found = [];
  /** @type {Range | null} */
  let first = null;
  for (const root of roots) {
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      for (const [start, end] of wordRanges(node.textContent ?? '', words)) {
        const range = new Range();
        range.setStart(node, start);
        range.setEnd(node, end);
        found.push(range);
        if (root === roots.at(-1)) first ??= range;
      }
    }
  }
  if (found.length && highlights) highlights.set('clue', new Highlight(...found));
  return first;
}
