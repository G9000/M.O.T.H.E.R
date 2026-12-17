//! Fit the background on training fragments. Estimate collisions with
//! different public spellings before adding any cross-script readings.
use super::{
    Sample,
    pivot::{END, Profile, agreement, transitions},
};
use std::{
    collections::BTreeMap,
    io::{self, Write},
};

#[derive(Default)]
pub(super) struct Trainer {
    counts: [[u32; END + 1]; END + 1],
    profiles: BTreeMap<&'static str, Profile<String>>,
    calibration: Vec<Label>,
    validation: Vec<Label>,
}

struct Label {
    script: &'static str,
    native: String,
    latin: String,
}

impl Trainer {
    pub(super) fn add(
        &mut self,
        group: &'static str,
        profile: Profile<String>,
        pairs: &[Sample],
        reserved: &[&Sample],
    ) {
        self.profiles.insert(group, profile);
        for (_, _, latin) in pairs
            .iter()
            .filter(|(hash, ..)| hash % 20 != 0)
            .take(super::SAMPLE_LIMIT)
        {
            if !latin.contains(' ') {
                for (i, j) in transitions(latin) {
                    self.counts[i][j] += 1;
                }
            }
        }
        let split = reserved.len().min(5000);
        for (i, (hash, native, latin)) in reserved.iter().enumerate() {
            if native.chars().count() < 3 || latin.len() < 6 || latin.contains(' ') {
                continue;
            }
            let pool = if i < split {
                &mut self.calibration
            } else if *hash != reserved[split - 1].0 {
                &mut self.validation
            } else {
                continue;
            };
            pool.push(Label {
                script: group,
                native: native.clone(),
                latin: latin.clone(),
            });
        }
    }

    pub(super) fn emit(&self, out: &mut impl Write) -> io::Result<()> {
        let background = self.counts.map(|row| {
            let total = f64::from(row.iter().sum::<u32>()) + (END + 1) as f64;
            row.map(|n| (-10.0 * (f64::from(n + 1) / total).log2()).round_ties_even() as u16)
        });
        let measure = |labels: &[Label]| {
            let score = |a: &Label, b: &Label| {
                agreement(
                    &background,
                    (&a.native, &self.profiles[a.script]),
                    (&b.native, &self.profiles[b.script]),
                )
                .unwrap_or(0)
            };
            sample(labels, score)
        };
        let mut fit = measure(&self.calibration);
        if fit.edits.len() < 1000 || fit.rotated.len() < 1000 {
            return Err(io::Error::other("Insufficient comparison labels"));
        }
        fit.edits.sort_unstable_by(|x, y| y.cmp(x));
        let max_rotation = fit.rotated.iter().max().copied().unwrap_or(0);
        let threshold = max_rotation.max(fit.edits[fit.edits.len() / 200]) + 1;
        fit.report("calibration", threshold);
        measure(&self.validation).report("validation", threshold);
        writeln!(out, "{threshold}")?;
        for row in background {
            for (i, value) in row.iter().enumerate() {
                if i != 0 {
                    write!(out, "\t")?;
                }
                write!(out, "{value}")?;
            }
            writeln!(out)?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct Comparisons {
    shared: Vec<u32>,
    rotated: Vec<u32>,
    edits: Vec<u32>,
}

impl Comparisons {
    fn report(&self, partition: &str, threshold: u32) {
        for (kind, values) in [
            ("shared", &self.shared),
            ("rotated", &self.rotated),
            ("edits", &self.edits),
        ] {
            let n = values.len();
            let hit = values.iter().filter(|&&s| s >= threshold).count();
            eprintln!("pivot\t{partition}\t{kind}\t{threshold}\t{n}\t{hit}");
        }
    }
}

fn sample(labels: &[Label], score: impl Fn(&Label, &Label) -> u32) -> Comparisons {
    let mut by_key = BTreeMap::<&str, Vec<usize>>::new();
    let mut by_mask = BTreeMap::<String, Vec<usize>>::new();
    let mut result = Comparisons::default();
    let same_script =
        |a: &str, b: &str| a == b || matches!((a, b), ("Han", "Kanji") | ("Kanji", "Han"));
    for (i, a) in labels.iter().enumerate() {
        let same = by_key.entry(&a.latin).or_default();
        for &j in same.iter() {
            let b = &labels[j];
            if same_script(a.script, b.script) {
                continue;
            }
            result.shared.push(score(a, b));
            let other = &labels[(j + 101) % labels.len()];
            if !same_script(a.script, other.script) && a.latin != other.latin {
                result.rotated.push(score(a, other));
            }
        }
        same.push(i);
        for pos in 0..a.latin.len() {
            let mut mask = a.latin.clone();
            mask.replace_range(pos..=pos, "?");
            let near = by_mask.entry(mask).or_default();
            for &j in near.iter() {
                let b = &labels[j];
                if !same_script(a.script, b.script) && a.latin != b.latin {
                    result.edits.push(score(a, b));
                }
            }
            near.push(i);
        }
    }
    result
}
