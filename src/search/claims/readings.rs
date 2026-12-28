//! Align complete spellings with the character model from `fit_readings`.
//! No entity IDs or full-name lookup. See docs/benchmarks/character-readings.md.
use super::{
    pivot::{self, Background, agreement},
    transducer::{MAX_LETTERS, Table},
};
use std::{collections::HashMap, sync::LazyLock};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
use unicode_script::{Script, UnicodeScript};

pub(super) const SEPARATORS: [char; 6] = [' ', '-', '・', '·', '\'', '’'];

type Profile = pivot::Profile<&'static str>;

fn profiles(data: &'static str) -> Option<HashMap<&'static str, Profile>> {
    let mut tables = HashMap::new();
    let mut current = None;
    for row in data.lines() {
        let (key, values) = row.split_once('\t')?;
        if let Some(script) = key.strip_prefix('@') {
            let limit = values.parse().ok()?;
            if !(1..=10).contains(&limit)
                || tables
                    .insert(
                        script,
                        Profile {
                            limit,
                            entries: Table::new(),
                        },
                    )
                    .is_some()
            {
                return None;
            }
            current = Some(script);
            continue;
        }
        let mut letters = key.chars();
        let entry = (letters.next()?, letters.next());
        let choices = values
            .split_ascii_whitespace()
            .map(|entry| {
                let (spelling, cost) = entry.split_once(':')?;
                if spelling.is_empty() || !spelling.bytes().all(|c| c.is_ascii_lowercase()) {
                    return None;
                }
                Some((cost.parse().ok()?, spelling))
            })
            .collect::<Option<Vec<_>>>()?;
        let table = &mut tables.get_mut(current?)?.entries;
        if letters.next().is_some() || choices.is_empty() || table.insert(entry, choices).is_some()
        {
            return None;
        }
    }
    Some(tables)
}

fn group(script: Script, title: &str) -> &'static str {
    if script == Script::Han && title.chars().any(|c| c.script() == Script::Hiragana) {
        "Kanji"
    } else {
        script.full_name()
    }
}

fn profile(script: Script, title: &str) -> Option<&'static Profile> {
    static PROFILES: LazyLock<Option<HashMap<&'static str, Profile>>> =
        LazyLock::new(|| profiles(include_str!("readings.tsv")));
    PROFILES.as_ref()?.get(group(script, title))
}

fn inverse(script: Script, title: &str, native: &str, latin: &str) -> bool {
    static REVERSE: LazyLock<Option<HashMap<&'static str, Profile>>> =
        LazyLock::new(|| profiles(include_str!("reverse_readings.tsv")));
    latin.len() >= 4
        && native.chars().nth(1).is_some()
        && REVERSE
            .as_ref()
            .and_then(|models| models.get(group(script, title)))
            .is_some_and(|model| model.score(native, latin).is_some())
}

fn alphabet(s: &str) -> Option<Script> {
    let mut script = None;
    for c in s.chars().filter(|c| !SEPARATORS.contains(c)) {
        let current = c.script();
        if current == Script::Inherited && is_combining_mark(c) {
            continue;
        }
        if c == 'ー' && script == Some(Script::Katakana) {
            continue;
        }
        if matches!(
            current,
            Script::Common | Script::Inherited | Script::Unknown
        ) || script.is_some_and(|old| current != old)
        {
            return None;
        }
        script = Some(current);
    }
    script
}

fn latin_key(s: &str) -> String {
    s.nfd().filter(|&c| !is_combining_mark(c)).collect()
}

fn aligned(native: &str, latin: &str, script: Script, title: &str) -> bool {
    let Some(model) = profile(script, title) else {
        return false;
    };
    let native: String = native.nfc().collect();
    let latin = latin_key(latin);
    let mut components = native.split(SEPARATORS);
    let mut parts = latin.split(SEPARATORS);
    let mut letters = 0;
    loop {
        match (components.next(), parts.next()) {
            (None, None) => break,
            (Some(a), Some(b)) if !a.is_empty() && !b.is_empty() => {
                if model.score(a, b).is_none() && !inverse(script, title, a, b) {
                    return false;
                }
                letters += b.len();
            }
            _ => return false,
        }
    }
    (4..=MAX_LETTERS).contains(&letters)
}

pub(super) fn matches(requested: &str, local: &str, title: &str) -> bool {
    match (alphabet(requested), alphabet(local)) {
        (Some(Script::Latin), Some(Script::Latin)) => false,
        (Some(Script::Latin), Some(script)) => aligned(local, requested, script, title),
        (Some(script), Some(Script::Latin)) => aligned(requested, local, script, ""),
        _ => false,
    }
}

// A Latin spelling may double one consonant between vowels. Both complete
// names must still align across scripts after removing the extra letter.
pub(super) fn doubled(requested: &str, local: &str, title: &str) -> bool {
    let (native, latin, heading) = match (alphabet(requested), alphabet(local)) {
        (Some(Script::Latin), Some(other)) if other != Script::Latin => (local, requested, title),
        (Some(other), Some(Script::Latin)) if other != Script::Latin => (requested, local, ""),
        _ => return false,
    };
    if native.contains(SEPARATORS)
        || native.chars().nth(1).is_none()
        || !(5..=MAX_LETTERS).contains(&latin.len())
        || !latin.bytes().all(|b| b.is_ascii_lowercase())
    {
        return false;
    }
    let vowel = |b| b"aeiou".contains(&b);
    let mut doubles = latin
        .as_bytes()
        .windows(4)
        .enumerate()
        .filter(|(_, p)| p[1] == p[2] && !vowel(p[1]) && vowel(p[0]) && vowel(p[3]));
    let Some((i, _)) = doubles.next() else {
        return false;
    };
    if doubles.next().is_some() {
        return false;
    }
    let mut single = latin.to_owned();
    single.remove(i + 1);
    matches(&single, native, heading)
}

#[test]
fn double_consonant_readings_preserve_the_surrounding_sounds() {
    assert!(doubled("米拉", "mirra", ""));
    assert!(doubled("mirra", "米拉", ""));
    for other in [
        "mira",
        "mirraa",
        "miraa",
        "merrin",
        "mirrra",
        "mirra lee",
        "mirra-lee",
        "millae",
    ] {
        assert!(!doubled("米拉", other, ""), "{other}");
    }
    assert!(!doubled("mira", "mirra", ""));
}

fn background(data: &str) -> Option<(u32, Background)> {
    let mut fields = data.split_ascii_whitespace();
    let limit = fields.next()?.parse().ok()?;
    let mut table = Background::default();
    for row in &mut table {
        for entry in row {
            *entry = fields.next()?.parse().ok()?;
        }
    }
    (limit > 0 && fields.next().is_none()).then_some((limit, table))
}

pub(super) fn shared(requested: &str, local: &str, title: &str) -> bool {
    static MODEL: LazyLock<Option<(u32, Background)>> =
        LazyLock::new(|| background(include_str!("reading_background.tsv")));
    if requested.contains(SEPARATORS) || local.contains(SEPARATORS) {
        return false;
    }
    let (Some(a), Some(b)) = (alphabet(requested), alphabet(local)) else {
        return false;
    };
    if a == b || a == Script::Latin || b == Script::Latin {
        return false;
    }
    let (Some(left), Some(right), Some((min, table))) =
        (profile(a, ""), profile(b, title), MODEL.as_ref())
    else {
        return false;
    };
    agreement(table, (requested, left), (local, right)).is_some_and(|score| score >= *min)
}

/// Check complete, independently delimited names. If the local script has
/// no word spaces, the heading must supply a boundary. A shared reading
/// across two non-Latin scripts requires a unique best local pronunciation.
pub(super) fn full_name(requested: &str, local: &str, heading: &str, title: &str) -> bool {
    if local.contains(SEPARATORS) {
        return local.split(SEPARATORS).any(|s| s == heading)
            && (requested == local || matches(requested, local, title));
    }
    if alphabet(local) != Some(Script::Han) || local.chars().count() < 3 || heading.is_empty() {
        return false;
    }
    let Some(family) = local.strip_suffix(heading).filter(|s| !s.is_empty()) else {
        return false;
    };
    if requested == local {
        return true;
    }
    let segmented = format!("{family} {heading}");
    if alphabet(requested) == Some(Script::Latin) {
        return matches(requested, &segmented, title)
            || matches(requested, &format!("{heading} {family}"), title);
    }
    let Some(script) = alphabet(requested) else {
        return false;
    };
    if script == Script::Han || requested.split(SEPARATORS).count() != 2 {
        return false;
    }
    let Some(model) = profile(Script::Han, title) else {
        return false;
    };
    let mut primary = String::new();
    for c in segmented.chars() {
        if c == ' ' {
            primary.push(c);
            continue;
        }
        let Some([(cost, best), rest @ ..]) = model.entries.get(&(c, None)).map(Vec::as_slice)
        else {
            return false;
        };
        if rest.first().is_some_and(|(next, _)| next == cost) {
            return false;
        }
        primary.push_str(best);
    }
    aligned(&segmented, &primary, Script::Han, title) && aligned(requested, &primary, script, "")
}

#[cfg(test)]
mod tests {
    use super::{matches, profiles, shared};

    #[test]
    fn reverse_costs_use_only_previously_learned_arcs() {
        let original = profiles(include_str!("readings.tsv")).unwrap();
        let reverse = profiles(include_str!("reverse_readings.tsv")).unwrap();
        assert!(!reverse.is_empty());
        for (key, table) in reverse {
            for (letters, options) in table.entries {
                let previous = &original[key].entries[&letters];
                for (_, form) in options {
                    assert!(previous.iter().any(|&(_, prior)| prior == form));
                }
            }
        }
    }

    #[test]
    fn a_shared_reading_respects_script_and_word_boundaries() {
        assert!(shared("домалетра", "დომალეტრა", ""));
        assert!(shared("დომალეტრა", "домалетра", ""));
        for label in [
            "домалетра",
            "домалетро",
            "domaletra",
            "დომა ლეტრა",
            "დომалеტრა",
            "დომალეტრაა",
        ] {
            assert!(!shared("домалетра", label, ""), "{label}");
        }
    }

    #[test]
    fn explicit_script_boundaries_and_all_characters_are_required() {
        assert!(profiles(include_str!("readings.tsv")).is_some_and(|t| t.len() >= 20));
        assert!(matches("mikhail", "михаил", ""));
        assert!(matches("σοφι\u{301}α", "sofia", ""));
        for (a, b) in [
            ("mikhail", "mikhail"),
            ("mikhail", "mihail"),
            ("miхail", "михаил"),
            ("mikha", "михаил"),
            ("mikhail john", "михаил"),
            ("mikhail", "михаилов"),
            ("han ji", "지한"),
            ("миша", "миша"),
            ("", "миша"),
        ] {
            assert!(!matches(a, b, ""), "{a:?} vs {b:?}");
        }
    }
}
