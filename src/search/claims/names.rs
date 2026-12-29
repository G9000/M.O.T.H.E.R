//! Compare subject spellings across scripts. The statement must repeat the
//! local name from its heading. Dated events may supply a longer full name.
use super::readings;
use hanconv::TextDictionary;
use std::{collections::HashMap, sync::LazyLock};
use unicode_normalization::char::is_combining_mark;

// Preserve kinship and occupational titles on both sides. A bare name
// cannot stand in for a relative or a different professional role.
fn titled(text: &str) -> Option<(usize, &str)> {
    const FORMS: &[(&str, &str)] = &[
        (
            "aunt |auntie |aunty |tía |tante |tia |mak cik |makcik |ป้า",
            "阿姨|おばさん| 이모| 고모",
        ),
        (
            "uncle |tío |oncle |onkel |tio |pak cik |pakcik |ลุง",
            "叔叔|おじさん| 삼촌",
        ),
        (
            "grandmother |grandma |abuela |grand-mère |oma |avó |nenek |ย่า|ยาย",
            "奶奶|外婆|おばあさん| 할머니",
        ),
        (
            "grandfather |grandpa |abuelo |grand-père |opa |avô |datuk |ปู่|ตา",
            "爷爷|爺爺|外公|おじいさん| 할아버지",
        ),
        ("doctor |doctora |docteur |doktor |หมอ", "医生|醫生| 의사"),
        (
            "teacher |maestro |maestra |professeur |lehrer |lehrerin |professor |professora |cikgu |ครู",
            "老师|老師|先生| 선생님",
        ),
    ];
    FORMS.iter().enumerate().find_map(|(index, (first, last))| {
        super::phrasing::prefix(text, first)
            .or_else(|| super::phrasing::suffix(text, last))
            .filter(|s| valid(s))
            .map(|name| (index, name))
    })
}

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
        && text.split(readings::SEPARATORS).count() <= 4
        && text.split(readings::SEPARATORS).all(|part| {
            part.starts_with(char::is_alphabetic)
                && part.chars().all(|c| letter(c) || is_combining_mark(c))
        })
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
    pub(super) fn literal(&self) -> &'a str {
        self.text
    }

    /// Use a learned reading only in a claim that must independently repeat
    /// the local subject in its body. Never use it to expand aliases.
    pub(super) fn in_claim<'s>(&self, label: &'s str, title: &str) -> Option<Spelling<'s>> {
        if character(self.text).is_some() {
            return (label == self.text).then_some(Spelling {
                owner: label,
                reason: None,
            });
        }
        self.align(label).or_else(|| {
            if !valid(label) {
                return None;
            }
            let reason = if readings::matches(self.text, label, title) {
                "learned_reading"
            } else if readings::shared(self.text, label, title) {
                "shared_reading"
            } else if readings::doubled(self.text, label, title) {
                "double_consonant"
            } else {
                return None;
            };
            Some(Spelling {
                owner: label,
                reason: Some(reason),
            })
        })
    }

    pub(super) fn with_title<'s>(&self, label: &'s str, title: &str) -> Option<Spelling<'s>> {
        match (titled(self.text), titled(label)) {
            (None, None) => self.in_claim(label, title),
            (Some((a, request)), Some((b, local))) if a == b => {
                let matched = Subject::new(request)?.in_claim(local, title)?;
                Some(Spelling {
                    owner: label,
                    reason: matched.reason.or(Some("matching_title")),
                })
            }
            _ => None,
        }
    }

    /// A literal first component can refer to a fully spelled out participant
    /// in a dated account. The caller still has to prove the entire local name.
    pub(super) fn first_component<'s>(&self, label: &'s str, title: &str) -> Option<Spelling<'s>> {
        let (first, _) = label.split_once(' ')?;
        if first != self.text || !valid(label) {
            return None;
        }
        let (super::Owner::Named(raw), _) = super::heading(title)? else {
            return None;
        };
        (super::canonical(raw) == label
            && raw.split(' ').all(|s| {
                s.starts_with(char::is_uppercase) && s.chars().count() >= 2 && s.chars().all(letter)
            }))
        .then_some(Spelling {
            owner: label,
            reason: Some("heading_component"),
        })
    }

    pub(super) fn participant<'s>(
        &self,
        full: &'s str,
        label: &str,
        title: &str,
    ) -> Option<Spelling<'s>> {
        if label == full {
            return self.in_claim(full, title);
        }
        // A name divider can separate the given name in a foreign spelling.
        // Spaces and apostrophes could introduce a relative or another actor.
        if self.text == label
            && valid(full)
            && full
                .split_once(['・', '·'])
                .is_some_and(|(first, last)| first == label && last.chars().all(letter))
        {
            return Some(Spelling {
                owner: full,
                reason: None,
            });
        }
        // Validate the full name. A single Han character may mark its
        // boundary in the heading but cannot identify a person on its own.
        (valid(full) && readings::full_name(self.text, full, label, title)).then_some(Spelling {
            owner: full,
            reason: (self.text != full).then_some("learned_reading"),
        })
    }

    pub(super) fn uses_different_script(&self, other: &str) -> bool {
        valid(other) && latin(self.text) != latin(other)
    }

    pub(super) fn new(text: &'a str) -> Option<Self> {
        valid(text).then(|| Self {
            text,
            reading: roman(text),
        })
    }

    /// In a possessive phrase a single Han name can be repeated exactly.
    /// Keep initials, pronouns and inferred readings out of this exception.
    pub(super) fn possessive(text: &'a str) -> Option<Self> {
        Self::new(text).or_else(|| {
            let c = character(text)?;
            (script(c) == Some(Script::Han)
                && !"我私僕俺你您妳他她它牠彼君誰谁何吾咱此其這这那".contains(c))
            .then_some(Self {
                text,
                reading: None,
            })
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
    fn a_single_han_possessive_is_literal_only() {
        let name = Subject::possessive("雪").unwrap();
        assert!(name.in_claim("雪", "雪の猫").is_some());
        for other in ["小雪", "雪子", "ゆき", "yuki", "xue"] {
            assert!(name.in_claim(other, "雪の猫").is_none());
        }
        for invalid in ["", "A", "私", "我", "他", "她", "彼", "誰", "你"] {
            assert!(Subject::possessive(invalid).is_none());
        }
        assert!(Subject::new("雪").is_none());
    }

    #[test]
    fn a_short_heading_needs_the_rest_of_the_name_in_the_sentence() {
        let name = Subject::new("yuki yamada").unwrap();
        assert!(name.participant("山田雪", "雪", "雪の歌").is_some());
        for (actor, label) in [
            ("雪", "雪"),
            ("田雪", "雪"),
            ("高橋雪", "雪"),
            ("山田雪", "冬"),
        ] {
            assert!(name.participant(actor, label, "雪の歌").is_none());
        }
        assert!(
            Subject::new("yuki")
                .unwrap()
                .participant("山田雪", "雪", "雪の歌")
                .is_none()
        );
    }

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
