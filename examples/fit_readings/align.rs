//! Monotonic Viterbi alignment of a native spelling to Latin fragments.
//! Empty arcs are allowed during fitting only. The shipped table omits them.
use super::transducer::{self, Table};
use std::collections::HashMap;

pub(super) const MAX_FRAGMENT: usize = 6;
const WIDTH: usize = 32;
const INF: f32 = 1.0e20;
const ROUNDS: usize = 8;

type Model = HashMap<char, HashMap<u32, f32>>;
type Counts = HashMap<char, HashMap<u32, u32>>;
type Boundaries = [u8; WIDTH];

/// Pack up to six lowercase ASCII letters into one allocation-free key.
fn encode(bytes: &[u8]) -> u32 {
    bytes
        .iter()
        .fold(0, |acc, &b| acc * 27 + u32::from(b - b'a' + 1))
}

fn decode(mut key: u32) -> String {
    let mut letters = Vec::new();
    while key != 0 {
        letters.push(char::from((key % 27) as u8 + b'a' - 1));
        key /= 27;
    }
    letters.into_iter().rev().collect()
}

pub(super) struct Word {
    pub(super) native: Vec<char>,
    pub(super) latin: String,
    pub(super) reversed: Option<String>,
}

impl Word {
    pub(super) fn new(native: &str, latin: &str) -> Self {
        let reversed = latin
            .split_once(' ')
            .and_then(|(a, b)| (!b.contains(' ')).then(|| format!("{b}{a}")));
        Self {
            native: native.chars().collect(),
            latin: latin.replace(' ', ""),
            reversed,
        }
    }

    fn align(&self, model: &Model, round: usize) -> (&str, Boundaries) {
        let (cost, ends) = path(&self.native, &self.latin, model, round);
        if let Some(reversed) = &self.reversed {
            let (alternative, other) = path(&self.native, reversed, model, round);
            if alternative + 0.01 < cost {
                return (reversed, other);
            }
        }
        (&self.latin, ends)
    }
}

fn path(native: &[char], latin: &str, model: &Model, round: usize) -> (f32, Boundaries) {
    let (m, n) = (native.len(), latin.len());
    let mut costs = [INF; WIDTH];
    costs[0] = 0.0;
    let mut back = [[0u8; WIDTH]; WIDTH];
    let ratio = n as f32 / m as f32;
    // Start close to the diagonal, then let observed frequencies dominate.
    let prior = match round {
        0 => 1.0,
        1 => 0.65,
        _ => 0.28,
    };
    for (i, c) in native.iter().enumerate() {
        let row = model.get(c);
        let mut next = [INF; WIDTH];
        let mid = (i + 1) as f32 * ratio;
        let lo = n
            .saturating_sub(MAX_FRAGMENT * (m - i - 1))
            .max((mid - 4.5).max(0.0).floor() as usize);
        let hi = n.min((mid + 4.5).ceil() as usize);
        for j in lo..=hi {
            let mut best = INF;
            let mut previous = 0;
            for (k, &base) in costs[..=j]
                .iter()
                .enumerate()
                .skip(j.saturating_sub(MAX_FRAGMENT))
            {
                if base >= best {
                    continue;
                }
                let size = (j - k) as f32;
                let shape = (size - ratio).abs() * 0.52
                    + (j as f32 - mid).abs() * 0.55
                    + if j == k { 1.2 } else { 0.0 };
                let cost = row.map_or(0.0, |entry| {
                    let piece = encode(&latin.as_bytes()[k..j]);
                    entry.get(&piece).copied().unwrap_or(5.0 + size * 0.94)
                });
                let score = base + cost + shape * prior;
                if score < best {
                    best = score;
                    previous = k;
                }
            }
            next[j] = best;
            back[i][j] = previous as u8;
        }
        costs = next;
    }
    let mut ends = [0u8; WIDTH];
    ends[m] = n as u8;
    for i in (0..m).rev() {
        ends[i] = back[i][ends[i + 1] as usize];
    }
    (costs[n], ends)
}

fn counts(
    words: &[Word],
    model: &Model,
    round: usize,
    mut adjacent: impl FnMut(char, char, &[u8]),
) -> Counts {
    let mut totals = Counts::new();
    for word in words {
        let (latin, ends) = word.align(model, round);
        let piece = |i: usize| encode(&latin.as_bytes()[ends[i] as usize..ends[i + 1] as usize]);
        // Parallel labels can be translations or unrelated aliases. Discard
        // implausible alignments once the common readings have stabilized.
        if round >= 4 {
            let rare = word
                .native
                .iter()
                .enumerate()
                .filter(|&(i, c)| {
                    model
                        .get(c)
                        .and_then(|row| row.get(&piece(i)))
                        .is_none_or(|cost| *cost > 5.25)
                })
                .count();
            if rare > 0 && (round >= 6 || rare * 3 > word.native.len()) {
                continue;
            }
        }
        if round == ROUNDS - 1 && word.native.len() > 2 {
            for (i, pair) in word.native.windows(2).enumerate() {
                adjacent(
                    pair[0],
                    pair[1],
                    &latin.as_bytes()[ends[i] as usize..ends[i + 2] as usize],
                );
            }
        }
        for (i, c) in word.native.iter().enumerate() {
            *totals.entry(*c).or_default().entry(piece(i)).or_default() += 1;
        }
    }
    totals
}

pub(super) fn train(words: &[Word]) -> Table<String> {
    let mut model = Model::new();
    for round in 0..ROUNDS - 1 {
        let totals = counts(words, &model, round, |_, _, _| {});
        model.clear();
        for (c, entries) in totals {
            let seen = entries.values().sum::<u32>();
            let row = entries
                .into_iter()
                .filter(|(_, n)| *n >= 2)
                .map(|(key, n)| (key, ((seen as f32 + 3.0) / n as f32).ln()))
                .collect();
            model.insert(c, row);
        }
    }
    let mut table = Table::new();
    let mut pairs = HashMap::<(char, char), HashMap<u32, u32>>::new();
    let singles = counts(words, &model, ROUNDS - 1, |a, b, piece| {
        let key = if piece.len() > MAX_FRAGMENT {
            0
        } else {
            encode(piece)
        };
        *pairs.entry((a, b)).or_default().entry(key).or_default() += 1;
    });
    for (c, entries) in singles {
        let seen = entries.values().sum::<u32>();
        let mut readings = Vec::new();
        for (key, n) in entries {
            let frequency = f64::from(n) / f64::from(seen);
            if key != 0 && n >= 12 && frequency >= 0.015 {
                let cost = (-frequency.log2() * 10.0).round_ties_even() as u16;
                readings.push((cost, decode(key)));
            }
        }
        if !readings.is_empty() {
            readings.sort_unstable();
            readings.truncate(10);
            table.insert((c, None), readings);
        }
    }
    // Keep a pair only if it adds information beyond the two individual
    // characters. The denominator includes silent and overlong fragments.
    for ((a, b), entries) in pairs {
        let seen = entries.values().sum::<u32>();
        let mut readings = Vec::new();
        let source = format!("{a}{b}");
        for (key, n) in entries {
            let frequency = f64::from(n) / f64::from(seen + 3);
            if key == 0 || n < 50 || frequency < 0.2 {
                continue;
            }
            let cost = (-frequency.log2() * 10.0).round_ties_even() as u16;
            let part = decode(key);
            if transducer::cost(&source, &part, &table).is_none_or(|old| cost < old) {
                readings.push((cost, part));
            }
        }
        if !readings.is_empty() {
            readings.sort_unstable();
            table.insert((a, Some(b)), readings);
        }
    }
    table
}
