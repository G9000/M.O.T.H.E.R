//! Calibrate on a fixed native-spelling partition. Parallel labels can be
//! translations, and substitutions can be legitimate variants. These are
//! stress tests for the channel, not identity labels.
use super::{
    Sample,
    transducer::{Table, cost},
};

const MAX: usize = 10;
const MIN_FOR_FULL_RANGE: usize = 1000;

#[derive(Default)]
struct Counts {
    labels: usize,
    modified: usize,
    rotated: usize,
}

fn score(table: &Table<String>, native: &str, latin: &str, change: Option<usize>) -> Option<usize> {
    let mut best = None;
    let mut test = |mut word: String| {
        if let Some(i) = change {
            let at = i % word.len();
            let replacement = b'a' + (word.as_bytes()[at] - b'a' + 1 + (i % 25) as u8) % 26;
            word.replace_range(at..=at, &char::from(replacement).to_string());
        }
        if let Some(value) = cost(native, &word, table) {
            let per_letter = usize::from(value).div_ceil(word.len());
            best = Some(best.map_or(per_letter, |old: usize| old.min(per_letter)));
        }
    };
    test(latin.replace(' ', ""));
    if let Some((first, last)) = latin.split_once(' ')
        && !last.contains(' ')
    {
        test(format!("{last}{first}"));
    }
    best
}

type Primary<'a> = (&'a Table<String>, usize);

fn measure(
    table: &Table<String>,
    samples: &[&Sample],
    primary: Option<Primary<'_>>,
) -> (usize, [Counts; MAX + 1]) {
    let mut counts: [Counts; MAX + 1] = Default::default();
    let mut n = 0;
    for (i, (_, native, latin)) in samples.iter().enumerate() {
        if latin.bytes().filter(|b| *b != b' ').count() < 4 {
            continue;
        }
        n += 1;
        // Budget zero is the forward-only result. Never mix directions
        // within a word or count the same accepted example twice.
        let required = |text: &str, change| {
            if primary.is_some_and(|(first, limit)| {
                score(first, native, text, change).is_some_and(|s| s <= limit)
            }) {
                Some(0)
            } else {
                score(table, native, text, change).map(|s| s.max(1))
            }
        };
        let real = required(latin, None);
        let modified = required(latin, Some(i));
        let other = &samples[(i + 101) % samples.len()].2;
        let rotated = required(other, None);
        for (budget, entry) in counts.iter_mut().enumerate() {
            entry.labels += usize::from(real.is_some_and(|s| s <= budget));
            entry.modified += usize::from(modified.is_some_and(|s| s <= budget));
            entry.rotated += usize::from(rotated.is_some_and(|s| s <= budget));
        }
    }
    (n, counts)
}

pub(super) fn limit(
    group: &str,
    table: &Table<String>,
    samples: &[&Sample],
    primary: Option<Primary<'_>>,
    report: bool,
) -> Option<usize> {
    let split = samples.len().min(5000);
    let (calibration, rest) = samples.split_at(split);
    let (n, counts) = measure(table, calibration, primary);
    let ceiling = if n < MIN_FOR_FULL_RANGE { 7 } else { MAX };
    let limit = (0..=ceiling).rev().find(|&budget| {
        let c = &counts[budget];
        let enough = primary.is_none()
            || budget == 0
            || (n >= MIN_FOR_FULL_RANGE && c.labels > counts[0].labels);
        enough && c.modified * 200 <= n && c.rotated == 0 && c.labels > 0
    })?;
    if !report {
        return Some(limit);
    }
    let report = |set: &str, n: usize, c: &Counts| {
        eprintln!(
            "{group}\t{set}\t{limit}\t{n}\t{}\t{}\t{}",
            c.labels, c.modified, c.rotated
        );
    };
    report("calibration", n, &counts[limit]);
    // Never evaluate another spelling of the native label at the boundary.
    let last = calibration.last()?.0;
    let start = rest.partition_point(|s| s.0 == last);
    if start < rest.len() {
        let (n, counts) = measure(table, &rest[start..], primary);
        report("validation", n, &counts[limit]);
    }
    Some(limit)
}
