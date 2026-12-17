//! Align complete spellings with the character model from `fit_readings`.
//! No entity IDs or full-name lookup. See docs/benchmarks/character-readings.md.
use super::transducer::{MAX_LETTERS, Table, cost};
use std::{collections::HashMap, sync::LazyLock};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
use unicode_script::{Script, UnicodeScript};

pub(super) const SEPARATORS: [char; 6] = [' ', '-', '・', '·', '\'', '’'];

struct Profile {
    limit: u16,
    entries: Table<&'static str>,
}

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

fn profile(script: Script, title: &str) -> Option<&'static Profile> {
    static PROFILES: LazyLock<Option<HashMap<&'static str, Profile>>> =
        LazyLock::new(|| profiles(include_str!("readings.tsv")));
    let group = if script == Script::Han && title.chars().any(|c| c.script() == Script::Hiragana) {
        "Kanji"
    } else {
        script.full_name()
    };
    PROFILES.as_ref()?.get(group)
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
                if cost(a, b, &model.entries)
                    .is_none_or(|score| usize::from(score) > b.len() * usize::from(model.limit))
                {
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
    use super::{matches, profiles};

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
