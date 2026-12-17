//! Offline, reproducible transliteration training. Expects the ParaNames
//! TSV on stdin and emits only aggregate character readings on stdout.
//! See docs/benchmarks/character-readings.md for the input digest and limits.

#[path = "fit_readings/align.rs"]
mod align;
#[path = "fit_readings/calibrate.rs"]
mod calibrate;
#[path = "../src/search/claims/pivot.rs"]
mod pivot;
#[path = "fit_readings/pivots.rs"]
mod pivots;
#[path = "fit_readings/reverse.rs"]
mod reverse;
#[path = "../src/search/claims/transducer.rs"]
mod transducer;

use align::{MAX_FRAGMENT, Word};
use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
use unicode_script::{Script, UnicodeScript};

const MIN_SAMPLES: usize = 5_000;
const SAMPLE_LIMIT: usize = 360_000;
type Sample = (u64, String, String);

fn latin(text: &str) -> Option<String> {
    let mut key = String::new();
    for c in text.nfd() {
        if is_combining_mark(c) {
            continue;
        }
        if c.is_ascii_alphabetic() {
            key.push(c.to_ascii_lowercase());
        } else if matches!(c, ' ' | '-' | '’' | '\'') {
            if !key.ends_with(' ') {
                key.push(' ');
            }
        } else {
            return None;
        }
    }
    ((3..=30).contains(&key.len()) && key.split_ascii_whitespace().count() <= 4).then_some(key)
}

fn native(text: &str, language: &str) -> Option<(&'static str, String)> {
    let mut key = String::new();
    let mut alphabet = None;
    for c in text.nfc().flat_map(char::to_lowercase) {
        if matches!(
            c,
            ' ' | '-' | '\'' | '’' | '・' | '·' | '‧' | '‐' | '‑' | '　'
        ) {
            if !key.ends_with(' ') {
                key.push(' ');
            }
            continue;
        }
        if c == 'ー' && alphabet == Some(Script::Katakana) {
            key.push(c);
            continue;
        }
        if !c.is_alphabetic() && !is_combining_mark(c) {
            return None;
        }
        let script = c.script();
        if script != Script::Inherited {
            if matches!(script, Script::Latin | Script::Unknown | Script::Common)
                || alphabet.is_some_and(|a| a != script)
            {
                return None;
            }
            alphabet = Some(script);
        }
        key.push(c);
    }
    let group = match alphabet? {
        Script::Han if language == "ja" => "Kanji",
        Script::Han if !language.starts_with("zh") => return None,
        a => a.full_name(),
    };
    (key.chars().count() <= 24).then_some((group, key))
}

/// Stable FNV-1a with a SplitMix64 finalizer. Every occurrence of the
/// same native spelling stays on one side of the calibration split.
fn sample_key(s: &str) -> u64 {
    let mut hash = s.bytes().fold(0xcbf29ce484222325, |acc, b| {
        (acc ^ u64::from(b)).wrapping_mul(0x100000001b3)
    });
    hash = (hash ^ (hash >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    hash = (hash ^ (hash >> 27)).wrapping_mul(0x94d049bb133111eb);
    hash ^ (hash >> 31)
}

fn collect(line: &str, pools: &mut BTreeMap<&'static str, Vec<Sample>>) {
    let mut row = line.trim_end().split('\t').skip(1);
    let (Some(eng), Some(label), Some(language), Some("PER" | "LOC")) =
        (row.next(), row.next(), row.next(), row.next())
    else {
        return;
    };
    if label.is_ascii() || eng.len() > 72 || label.len() > 96 {
        return;
    }
    let Some((group, local)) = native(label, language) else {
        return;
    };
    let Some(roman) = latin(eng) else { return };
    let length = local.chars().count();
    if roman.len() > MAX_FRAGMENT * length || length > roman.len() * 2 {
        return;
    }
    let pool = pools.entry(group).or_default();
    let mut add = |a: &str, b: &str| {
        let n = a.chars().count();
        if (2..=20).contains(&n) && (3..32).contains(&b.len()) && b.len() <= MAX_FRAGMENT * n {
            pool.push((sample_key(a), a.to_owned(), b.to_owned()));
        }
    };
    let (local, roman) = (local.trim(), roman.trim());
    if local.split(' ').count() == roman.split(' ').count() {
        for (a, b) in local.split(' ').zip(roman.split(' ')) {
            add(a, b);
        }
    } else if !local.contains(' ') && roman.split(' ').count() <= 3 {
        add(local, roman);
    }
}

fn main() -> io::Result<()> {
    let (reverse, mut pivots) = match &std::env::args().skip(1).collect::<Vec<_>>()[..] {
        [] => (false, None),
        [flag] if flag == "--reverse" => (true, None),
        [flag] if flag == "--pivot" => (false, Some(pivots::Trainer::default())),
        _ => return Err(io::Error::other("Usage: fit_readings [--reverse|--pivot]")),
    };
    let mut input = io::stdin().lock();
    let mut output = io::BufWriter::new(io::stdout().lock());
    let mut line = String::new();
    input.read_line(&mut line)?;
    if line.trim_end() != "wikidata_id\teng\tlabel\tlanguage\ttype" {
        return Err(io::Error::other("Expected a ParaNames TSV header"));
    }
    let mut pools = BTreeMap::new();
    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            break;
        }
        collect(&line, &mut pools);
    }
    for (group, mut pairs) in pools {
        if pairs.len() < MIN_SAMPLES {
            continue;
        }
        pairs.sort_unstable();
        pairs.dedup();
        let words: Vec<_> = pairs
            .iter()
            .filter(|(hash, ..)| hash % 20 != 0)
            .take(SAMPLE_LIMIT)
            .map(|(_, a, b)| Word::new(a, b))
            .collect();
        let table = align::train(&words);
        let calibration: Vec<_> = pairs.iter().filter(|(hash, ..)| hash % 20 == 0).collect();
        let Some(budget) = calibrate::limit(
            group,
            &table,
            &calibration,
            None,
            !reverse && pivots.is_none(),
        ) else {
            return Err(io::Error::other(format!("Cannot calibrate {group}")));
        };
        if let Some(trainer) = &mut pivots {
            trainer.add(
                group,
                pivot::Profile {
                    limit: budget,
                    entries: table,
                },
                &pairs,
                &calibration,
            );
            continue;
        }
        let (table, budget) = if reverse {
            let inverse = reverse::train(&words, &table);
            let primary = Some((&table, budget));
            let Some(extra) = calibrate::limit(group, &inverse, &calibration, primary, true) else {
                return Err(io::Error::other(format!("Cannot verify {group}")));
            };
            if extra == 0 {
                continue;
            }
            (inverse, extra)
        } else {
            (table, budget)
        };
        writeln!(output, "@{group}\t{budget}")?;
        for ((letter, next), readings) in table {
            write!(output, "{letter}")?;
            if let Some(second) = next {
                write!(output, "{second}")?;
            }
            write!(output, "\t")?;
            for (i, (cost, part)) in readings.into_iter().enumerate() {
                let separator = if i == 0 { "" } else { " " };
                write!(output, "{separator}{part}:{cost}")?;
            }
            writeln!(output)?;
        }
    }
    if let Some(trainer) = pivots {
        trainer.emit(&mut output)?;
    }
    output.flush()
}
