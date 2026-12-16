//! Compare complete subject spellings without guessing a translation.
//! Only the question and the heading may use different scripts. The statement
//! must use the spelling from its own heading.
use hanconv::TextDictionary;
use std::{collections::HashMap, sync::LazyLock};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Script {
    Latin,
    Han,
    Kana,
    Hangul,
}

fn script(c: char) -> Option<Script> {
    match c {
        'a'..='z' | ' ' | '-' => Some(Script::Latin),
        '一'..='鿿' => Some(Script::Han),
        'ア'..='ン' => Some(Script::Kana),
        '가'..='힣' => Some(Script::Hangul),
        _ => None,
    }
}

fn roman(text: &str) -> Option<(Script, String)> {
    let alphabet = script(text.chars().next()?)?;
    let mut key = String::new();
    for c in text.chars() {
        if script(c)? != alphabet {
            return None;
        }
        if matches!(c, ' ' | '-') {
            continue;
        }
        // Preserve the existing basic katakana readings. Small kana and
        // prolonged sounds require context and do not give an exact key.
        let syllable = match c {
            'シ' => "shi",
            'チ' => "chi",
            'ツ' => "tsu",
            'フ' => "fu",
            'ジ' => "ji",
            'ィ' | 'ゥ' | 'ェ' | 'ォ' | 'ッ' | 'ャ' | 'ュ' | 'ョ' | 'ヮ' | 'ヂ' | 'ヅ' | 'ヲ' =>
            {
                return None;
            }
            _ => deunicode::deunicode_char(c)?.trim(),
        };
        if syllable.is_empty() || !syllable.bytes().all(|b| b.is_ascii_alphabetic()) {
            return None;
        }
        key.push_str(syllable);
    }
    key.make_ascii_lowercase();
    (key.len() >= 4).then_some((alphabet, key))
}

pub(super) fn letter(c: char) -> bool {
    c.is_alphabetic() || matches!(c, 'ั' | 'ิ'..='ฺ' | '็'..='๎')
}

fn valid(text: &str) -> bool {
    (2..=48).contains(&text.chars().count())
        && text.split([' ', '-']).count() <= 4
        && text
            .split([' ', '-', '\'', '’'])
            .all(|part| part.starts_with(char::is_alphabetic) && part.chars().all(letter))
}

fn character(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let first = chars.next()?;
    chars.next().is_none().then_some(first)
}

/// A many-to-one simplification can conflate distinct names. Only fold
/// character pairs with an unambiguous reverse mapping.
fn variants() -> HashMap<char, char> {
    let pairs = |d: TextDictionary| {
        d.lines().filter_map(|line| {
            let mut fields = line.split_ascii_whitespace();
            let from = character(fields.next()?)?;
            let to = character(fields.next()?)?;
            fields.next().is_none().then_some((from, to))
        })
    };
    let traditional: HashMap<_, _> = pairs(TextDictionary::TSCharacters).collect();
    let mut keys: HashMap<_, _> = pairs(TextDictionary::STCharacters)
        .filter(|(small, full)| traditional.get(full) == Some(small))
        .collect();
    let mut japanese = HashMap::new();
    for (old, new) in pairs(TextDictionary::JPVariants) {
        japanese
            .entry(new)
            .and_modify(|value| *value = None)
            .or_insert(Some(old));
    }
    for (new, old) in japanese {
        let Some(old) = old else { continue };
        if keys.get(&new).is_none_or(|k| *k == old) {
            keys.insert(new, old);
        }
    }
    keys
}

fn variant(a: &str, b: &str) -> bool {
    static KEYS: LazyLock<HashMap<char, char>> = LazyLock::new(variants);
    let key = |c| KEYS.get(&c).copied().unwrap_or(c);
    a.chars().map(key).eq(b.chars().map(key))
}

fn korean(han: &str, hangul: &str) -> bool {
    if !(3..=6).contains(&han.chars().count()) || han.chars().count() != hangul.chars().count() {
        return false;
    }
    let readings = hanja_hangul::Converter::global().readings(han, true, 2);
    matches!(&readings[..], [only] if only==hangul)
}

/// English spellings can use oo for the ㅜ or ㅠ vowel. Apply it to
/// complete Hangul syllables only, with no edits to other sounds.
fn korean_latin(hangul: &str, mut latin: &str) -> bool {
    for c in hangul.chars() {
        let Some(sound) = deunicode::deunicode_char(c) else {
            return false;
        };
        let vowel = (c as u32 - '가' as u32) / 28 % 21;
        let Some(tail) = latin.strip_prefix(sound).or_else(|| {
            if !matches!(vowel, 13 | 17) {
                return None;
            }
            let replacement = if sound == "u" { "woo" } else { "oo" };
            latin.strip_prefix(&sound.replacen('u', replacement, 1))
        }) else {
            return false;
        };
        latin = tail;
    }
    latin.is_empty()
}

pub(in crate::search) fn latin(s: &str) -> bool {
    s.chars()
        .all(|c| matches!(c,'a'..='z'|'à'..='ö'|'ø'..='ɏ'|' '|'-'|'\''|'’'))
}

fn alias(text: &str) -> Option<(&str, &str)> {
    let (name, other) = text
        .strip_suffix(')')
        .and_then(|s| s.split_once('('))
        .or_else(|| text.strip_suffix('）')?.split_once('（'))?;
    let name = name.trim_end();
    let other_script = |s: &str| {
        s.chars()
            .all(|c| matches!(script(c), Some(Script::Kana | Script::Han | Script::Hangul)))
    };
    (valid(name)
        && valid(other)
        && ((latin(name) && other_script(other)) || (latin(other) && other_script(name))))
    .then_some((name, other))
}

pub(super) struct Spelling<'a> {
    pub(super) owner: &'a str,
    pub(super) reason: Option<&'static str>,
}

pub(super) struct Subject<'a> {
    text: &'a str,
    reading: Option<(Script, String)>,
}

impl<'a> Subject<'a> {
    pub(super) fn uses_different_script(&self, other: &str) -> bool {
        valid(other) && latin(self.text) != latin(other)
    }

    pub(super) fn new(text: &'a str) -> Option<Self> {
        valid(text).then(|| Self {
            text,
            reading: roman(text),
        })
    }

    pub(super) fn align<'s>(&self, source: &'s str) -> Option<Spelling<'s>> {
        let (owner, also) =
            alias(source).map_or((source, None), |(name, alias)| (name, Some(alias)));
        let reason = if owner == self.text {
            None
        } else if also == Some(self.text) {
            Some("heading_alias")
        } else {
            if !valid(owner) {
                return None;
            }
            let (script, key) = self.reading.as_ref()?;
            let (other, spelling) = roman(owner)?;
            Some(match (*script, other) {
                (Script::Han, Script::Han) if variant(self.text, owner) => "character_variant",
                (Script::Hangul, Script::Han) if korean(owner, self.text) => "hanja_reading",
                (Script::Han, Script::Hangul) if korean(self.text, owner) => "hanja_reading",
                (Script::Hangul, Script::Latin) if korean_latin(self.text, &spelling) => {
                    "transcription"
                }
                (Script::Latin, Script::Hangul) if korean_latin(owner, key) => "transcription",
                (a, b) if (a == Script::Latin) != (b == Script::Latin) && *key == spelling => {
                    "transcription"
                }
                _ => return None,
            })
        };
        Some(Spelling { owner, reason })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reading_is_never_an_alias_between_names_in_the_same_script() {
        for (left, right) in [
            ("林小雨", "林小宇"),
            ("まき", "マキ"),
            ("lin xiao", "linxiao"),
            ("mai", "マイ"),
            ("marina", "マリナコ"),
            ("mika", "ミka"),
            ("han jimin", "민지한"),
            ("anna", "ana"),
            ("luis", "luís"),
        ] {
            assert!(
                Subject::new(left).unwrap().align(right).is_none(),
                "{left} vs {right}"
            );
        }
        for (left, right) in [
            ("シオリ", "shiori"),
            ("han ji-min", "한지민"),
            ("张明", "zhang ming"),
        ] {
            assert!(Subject::new(left).unwrap().align(right).is_some(), "{left}");
            assert!(
                Subject::new(right).unwrap().align(left).is_some(),
                "{right}"
            );
        }
    }
}
