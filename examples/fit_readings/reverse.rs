//! Estimate the native spelling given a Latin fragment. The original
//! channel models the opposite question. Both use complete, monotone paths.
use super::{
    Word,
    transducer::{MAX_LETTERS, Table, trace},
};
use std::collections::HashMap;

const SIDE: usize = MAX_LETTERS + 1;
type Trace = [[(u8, u8); SIDE]; SIDE];
type Counts<'a> = HashMap<&'a str, HashMap<(char, Option<char>), u32>>;

fn observe<'a>(counts: &mut Counts<'a>, word: &'a Word, table: &Table<String>) {
    let native = &word.native;
    if native.len() > MAX_LETTERS {
        return;
    }
    let mut path: Trace = [[(0, 0); SIDE]; SIDE];
    let mut latin = word.latin.as_str();
    let score = |s: &str, path: &mut Trace| {
        trace(native.iter().copied(), s, table, |i, j, x, y| {
            path[x][y] = (i as u8, j as u8);
        })
    };
    let cost = score(latin, &mut path);
    if let Some(other) = &word.reversed {
        let mut alternate = [[(0, 0); SIDE]; SIDE];
        if let Some(value) = score(other, &mut alternate)
            && cost.is_none_or(|old| value < old)
        {
            latin = other;
            path = alternate;
        } else if cost.is_none() {
            return;
        }
    } else if cost.is_none() {
        return;
    }
    let (mut x, mut y) = (native.len(), latin.len());
    while x != 0 {
        let (i, j) = path[x][y];
        let (i, j) = (usize::from(i), usize::from(j));
        let piece = &latin[j..y];
        let key = (native[i], (x - i == 2).then(|| native[i + 1]));
        *counts.entry(piece).or_default().entry(key).or_default() += 1;
        (x, y) = (i, j);
    }
}

pub(super) fn train(words: &[Word], table: &Table<String>) -> Table<String> {
    let mut counts = Counts::new();
    for word in words {
        observe(&mut counts, word, table);
    }
    let mut inverse = Table::new();
    for (part, choices) in counts {
        let total = choices.values().sum::<u32>();
        for (letters, n) in choices {
            if n < 12 {
                continue;
            }
            let p = f64::from(n) / f64::from(total + 3);
            let cost = (-p.log2() * 10.0).round_ties_even() as u16;
            inverse
                .entry(letters)
                .or_default()
                .push((cost, part.to_owned()));
        }
    }
    for row in inverse.values_mut() {
        row.sort_unstable();
    }
    inverse
}
