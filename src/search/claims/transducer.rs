//! Shared by offline calibration and local search. Find the lowest cost
//! complete path. Each arc consumes one or two native characters and at
//! least one Latin letter. There are no insertions or deletions.
use std::collections::BTreeMap;

pub(super) const MAX_LETTERS: usize = 32;
pub(super) type Table<T> = BTreeMap<(char, Option<char>), Vec<(u16, T)>>;

pub(super) fn cost<T: AsRef<str>>(native: &str, latin: &str, table: &Table<T>) -> Option<u16> {
    trace(native.chars(), latin, table, |_, _, _, _| {})
}

/// Training traces complete paths through exactly the arcs used in search.
/// Search needs no backpointers and only keeps the three active rows.
pub(super) fn trace<T: AsRef<str>>(
    native: impl Iterator<Item = char>,
    latin: &str,
    table: &Table<T>,
    mut remember: impl FnMut(usize, usize, usize, usize),
) -> Option<u16> {
    if !latin.is_ascii() || latin.len() > MAX_LETTERS || latin.is_empty() {
        return None;
    }
    let mut current = [u16::MAX; MAX_LETTERS + 1];
    let mut next = [u16::MAX; MAX_LETTERS + 1];
    current[0] = 0;
    let mut chars = native.peekable();
    let mut row = 0;
    while let Some(c) = chars.next() {
        let mut second = [u16::MAX; MAX_LETTERS + 1];
        let mut advance = |following: Option<char>, dest: &mut [u16]| {
            let Some(choices) = table.get(&(c, following)) else {
                return;
            };
            for (i, &base) in current[..latin.len()].iter().enumerate() {
                if base == u16::MAX {
                    continue;
                }
                for (weight, part) in choices {
                    let s = part.as_ref();
                    if latin[i..].starts_with(s) {
                        let slot = &mut dest[i + s.len()];
                        let score = base.saturating_add(*weight);
                        if score < *slot {
                            *slot = score;
                            remember(
                                row,
                                i,
                                row + 1 + usize::from(following.is_some()),
                                i + s.len(),
                            );
                        }
                    }
                }
            }
        };
        advance(None, &mut next);
        if let Some(&following) = chars.peek() {
            advance(Some(following), &mut second);
        }
        current = next;
        next = second;
        row += 1;
    }
    let score = current[latin.len()];
    (score != u16::MAX).then_some(score)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjacent_arcs_must_form_one_non_overlapping_path() {
        let table = Table::from([
            (('α', None), vec![(8, "a")]),
            (('α', Some('β')), vec![(4, "ab")]),
            (('β', Some('γ')), vec![(2, "bc")]),
            (('γ', None), vec![(3, "c")]),
        ]);
        assert_eq!(cost("αβγ", "abc", &table), Some(7));
        assert_eq!(cost("αβγ", "abbc", &table), None);
        assert_eq!(cost("αβγ", "ac", &table), None);
        assert_eq!(cost("αβγ", "ab", &table), None);
        assert_eq!(cost("αβ", "ab", &table), Some(4));
        assert_eq!(cost("αβγ", "αbc", &table), None);
        assert_eq!(cost("αβγ", "abcq", &table), None);
    }
}
