//! Two non-Latin spellings can share a complete Latin reading. Both must
//! accept it independently. The background model discounts common spellings.
use super::transducer::{MAX_LETTERS, Table, cost};

pub(super) const END: usize = 26;
pub(super) type Background = [[u16; END + 1]; END + 1];

pub(super) fn transitions(key: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    key.bytes()
        .map(|b| usize::from(b - b'a'))
        .chain([END])
        .scan(END, |prev, next| {
            Some((std::mem::replace(prev, next), next))
        })
}

pub(super) struct Profile<T> {
    pub(super) limit: usize,
    pub(super) entries: Table<T>,
}

impl<T: AsRef<str>> Profile<T> {
    pub(super) fn score(&self, native: &str, latin: &str) -> Option<u16> {
        cost(native, latin, &self.entries)
            .filter(|&score| usize::from(score) <= latin.len() * self.limit)
    }
}

/// Return the unique most likely spelling over all complete paths. A tie
/// between two segmentations is harmless only when they spell the same word.
fn primary<T: AsRef<str>>(text: &str, table: &Table<T>) -> Option<String> {
    struct Reading {
        cost: u16,
        text: String,
        tied: bool,
    }
    let chars: Vec<_> = text.chars().collect();
    let mut best = Some(Reading {
        cost: 0,
        text: String::new(),
        tied: false,
    });
    let mut next = None;
    for (i, &c) in chars.iter().enumerate() {
        let mut pair = None;
        if let Some(base) = best {
            let advance = |following, target: &mut Option<Reading>| {
                let Some(choices) = table.get(&(c, following)) else {
                    return;
                };
                for (weight, part) in choices {
                    let cost = base.cost.saturating_add(*weight);
                    if target.as_ref().is_some_and(|old| old.cost < cost) {
                        continue;
                    }
                    let mut text = base.text.clone();
                    text.push_str(part.as_ref());
                    if let Some(old) = target
                        && cost == old.cost
                    {
                        old.tied |= base.tied || old.text != text;
                    } else {
                        *target = Some(Reading {
                            cost,
                            text,
                            tied: base.tied,
                        });
                    }
                }
            };
            advance(None, &mut next);
            if let Some(&following) = chars.get(i + 1) {
                advance(Some(following), &mut pair);
            }
        }
        best = next;
        next = pair;
    }
    let result = best?;
    (!result.tied && (6..=MAX_LETTERS).contains(&result.text.len())).then_some(result.text)
}

pub(super) fn agreement<T: AsRef<str>>(
    background: &Background,
    left: (&str, &Profile<T>),
    right: (&str, &Profile<T>),
) -> Option<u32> {
    if [left.0, right.0].iter().any(|s| s.chars().nth(2).is_none()) {
        return None;
    }
    let joint = |key: String| {
        let a = left.1.score(left.0, &key)?;
        let b = right.1.score(right.0, &key)?;
        let prior: u32 = transitions(&key)
            .map(|(i, j)| u32::from(background[i][j]))
            .sum();
        Some((key, prior.saturating_sub(u32::from(a) + u32::from(b))))
    };
    let one = primary(left.0, &left.1.entries).and_then(joint);
    let two = primary(right.0, &right.1.entries).and_then(joint);
    match (one, two) {
        (Some((a, _)), Some((b, _))) if a != b => None,
        (Some((_, score)), _) | (None, Some((_, score))) => Some(score),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambiguous_best_paths_and_conflicting_readings_cannot_establish_a_name() {
        let mut a = Profile {
            limit: 10,
            entries: Table::from([
                (('α', None), vec![(1, "la")]),
                (('β', None), vec![(1, "ne")]),
                (('γ', None), vec![(1, "ta")]),
                (('α', Some('β')), vec![(2, "lane")]),
            ]),
        };
        let b = Profile {
            limit: 10,
            entries: Table::from([
                (('л', None), vec![(1, "la")]),
                (('н', None), vec![(1, "ni"), (2, "ne")]),
                (('т', None), vec![(1, "ta")]),
            ]),
        };
        let background = [[30; END + 1]; END + 1];
        assert_eq!(primary("αβγ", &a.entries).as_deref(), Some("laneta"));
        assert_eq!(agreement(&background, ("αβγ", &a), ("лнт", &b)), Some(203));
        a.entries.insert(('β', None), vec![(1, "ne"), (2, "ni")]);
        assert_eq!(agreement(&background, ("αβγ", &a), ("лнт", &b)), None);
        a.entries.insert(('β', None), vec![(1, "ne"), (1, "ni")]);
        assert!(primary("αβγ", &a.entries).is_none());
    }
}
