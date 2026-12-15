//! Independent checks for short multilingual claims. Parse the question and
//! the statement separately. Only a matching owner, object and answer type
//! can corroborate a lead. A glossary entry by itself is never evidence.

use serde_json::{Value, json};

const TERMS: &str = include_str!("concepts.tsv");
const OWNER_FIRST: [&str; 5] = ["'s ", "’s ", "の", "的", "의 "];
const OBJECT_FIRST: [&str; 4] = [" de ", " do ", " da ", " von "];

fn without_article(text: &str) -> &str {
    [
        "el ", "la ", "le ", "l'", "l’", "o ", "a ", "der ", "die ", "das ",
    ]
    .iter()
    .find_map(|prefix| text.strip_prefix(prefix))
    .unwrap_or(text)
}

fn object_first(text: &str) -> Option<(&str, &str)> {
    OBJECT_FIRST
        .iter()
        .find_map(|word| without_article(text).rsplit_once(word))
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Field {
    Name,
    Location,
}

/// Exact basic katakana transliteration only. No fuzzy matches, inferred
/// long vowels, alternate spellings, initials or partial names.
fn latin(kana: &str) -> Option<String> {
    const ROWS: &[(&str, &str)] = &[
        ("アイウエオ", "a i u e o"),
        ("カキクケコ", "ka ki ku ke ko"),
        ("サシスセソ", "sa shi su se so"),
        ("タチツテト", "ta chi tsu te to"),
        ("ナニヌネノ", "na ni nu ne no"),
        ("ハヒフヘホ", "ha hi fu he ho"),
        ("マミムメモ", "ma mi mu me mo"),
        ("ヤユヨ", "ya yu yo"),
        ("ラリルレロ", "ra ri ru re ro"),
        ("ワン", "wa n"),
        ("ガギグゲゴ", "ga gi gu ge go"),
        ("ザジズゼゾ", "za ji zu ze zo"),
        ("ダデド", "da de do"),
        ("バビブベボ", "ba bi bu be bo"),
        ("パピプペポ", "pa pi pu pe po"),
    ];
    let mut out = String::new();
    for c in kana.chars() {
        let syllable = ROWS.iter().find_map(|(row, sounds)| {
            sounds
                .split_ascii_whitespace()
                .nth(row.chars().position(|x| x == c)?)
        })?;
        out.push_str(syllable);
    }
    (out.len() >= 4).then_some(out)
}

fn parse(q: &str) -> Option<(&str, &str, Field)> {
    let q = q
        .trim()
        .trim_start_matches('¿')
        .trim_end_matches(['?', '？'])
        .trim_end();
    for (prefix, suffix, field) in [
        ("what is ", " called", Field::Name),
        ("what is ", " named", Field::Name),
        ("what is the name of ", "", Field::Name),
        ("where is ", " located", Field::Location),
        ("where is ", "", Field::Location),
        ("cómo se llama ", "", Field::Name),
        ("comment s'appelle ", "", Field::Name),
        ("comment s’appelle ", "", Field::Name),
        ("como se chama ", "", Field::Name),
        ("wie heißt ", "", Field::Name),
        ("dónde está ", "", Field::Location),
        ("où est ", "", Field::Location),
        ("onde fica ", "", Field::Location),
        ("wo ist ", "", Field::Location),
        ("di mana ", "", Field::Location),
        ("siapa nama ", "", Field::Name),
        ("", "の名前は何ですか", Field::Name),
        ("", "の名前は", Field::Name),
        ("", "はどこですか", Field::Location),
        ("", "的名字是什么", Field::Name),
        ("", "叫什么", Field::Name),
        ("", "在哪里", Field::Location),
        ("", "在哪儿", Field::Location),
        ("", "의 이름은 뭐야", Field::Name),
        ("", "은 어디에 있어", Field::Location),
        ("", "는 어디에 있어", Field::Location),
        ("", "은 어디야", Field::Location),
        ("", "는 어디야", Field::Location),
    ] {
        // A question may switch languages for the property as well as the noun.
        let text = if suffix == "叫什么" {
            ["名字", "name", "名前", "이름"]
                .iter()
                .find_map(|s| q.strip_suffix(s))
                .map(str::trim_end)
                .unwrap_or(q)
        } else {
            q
        };
        if let Some(inner) = text
            .strip_prefix(prefix)
            .and_then(|s| s.strip_suffix(suffix))
        {
            let parts = OWNER_FIRST
                .into_iter()
                .find_map(|p| inner.split_once(p))
                .or_else(|| object_first(inner).map(|(object, owner)| (owner, object)))
                .or_else(|| {
                    suffix
                        .contains("어디")
                        .then(|| inner.split_once(' '))
                        .flatten()
                });
            if let Some((owner, object)) = parts {
                return Some((owner.trim(), object.trim(), field));
            }
        }
    }
    None
}

fn valid_name(value: &str) -> bool {
    let value = value.split(',').next().unwrap_or("").trim();
    !value.is_empty()
        && !matches!(
            value,
            "unknown"
                | "pending"
                | "undecided"
                | "tbd"
                | "unclear"
                | "inconnu"
                | "inconnue"
                | "desconocido"
                | "desconhecido"
                | "unbekannt"
                | "未定"
                | "未知"
                | "不明"
                | "미정"
        )
        && value.chars().all(char::is_alphabetic)
}

fn says(rest: &str, field: Field) -> bool {
    match field {
        Field::Name => [
            " is called ",
            " is named ",
            "'s name is ",
            " se llama ",
            " s'appelle ",
            " s’appelle ",
            " se chama ",
            " heißt ",
            "叫",
            "的名字是",
            "の名前は",
            "의 이름은 ",
        ]
        .iter()
        .filter_map(|s| rest.strip_prefix(s))
        .any(valid_name),
        Field::Location => {
            let korean = ["는 ", "은 "]
                .iter()
                .filter_map(|p| rest.strip_prefix(p))
                .any(|s| s.strip_suffix("에 있다").is_some_and(valid_name));
            let japanese = rest.strip_prefix('は').is_some_and(|s| {
                ["にある", "にあります"]
                    .iter()
                    .filter_map(|end| s.strip_suffix(end))
                    .any(valid_name)
            });
            korean
                || japanese
                || [
                    " is in ",
                    " is at ",
                    " is located in ",
                    " is located at ",
                    " está en ",
                    " est à ",
                    " fica em ",
                    " ist in ",
                    "在",
                ]
                .iter()
                .filter_map(|s| rest.strip_prefix(s))
                .any(valid_name)
        }
    }
}

fn detail<'a>(text: &'a str, owner: &str, entry: &str) -> Option<&'a str> {
    let longest = |text: &'a str| {
        entry
            .split(['\t', '|'])
            .filter_map(|word| text.strip_prefix(word))
            .min_by_key(|s| s.len())
    };
    if let Some(tail) = text.strip_prefix(owner) {
        return OWNER_FIRST
            .iter()
            .find_map(|p| tail.strip_prefix(p))
            .and_then(longest);
    }
    let (noun, rest) = object_first(text)?;
    if !entry.split(['\t', '|']).any(|word| word == noun) {
        return None;
    }
    rest.strip_prefix(owner).filter(|s| s.starts_with(' '))
}

fn check(
    terms: &str,
    query: &str,
    title: &str,
    body: &str,
) -> Option<(usize, usize, &'static str)> {
    let lower = query.to_lowercase();
    let (subject, object, field) = parse(&lower)?;
    if !(2..=48).contains(&subject.chars().count()) || !subject.chars().all(char::is_alphabetic) {
        return None;
    }
    let entry = terms
        .lines()
        .find(|row| row.split(['\t', '|']).any(|w| w == object))?;
    let title = title.to_lowercase();
    let titled = |owner: &str| {
        title
            .strip_prefix(owner)
            .is_some_and(|r| OWNER_FIRST.iter().any(|s| r.starts_with(s)))
            || object_first(&title).is_some_and(|(noun, name)| {
                name == owner && entry.split(['\t', '|']).any(|s| s == noun)
            })
    };
    let latin = latin(subject);
    let owner = if titled(subject) {
        subject
    } else {
        latin.as_deref().filter(|s| titled(s))?
    };
    let mut start = 0;
    let mut clue = None;
    for sentence in body.split_inclusive(['.', '!', '?', '。', '！', '？', '\n']) {
        let at = start;
        start += sentence.len();
        let statement = sentence
            .trim()
            .trim_end_matches(['.', '。', '!', '！'])
            .to_lowercase();
        let text = statement.strip_prefix("correction: ").unwrap_or(&statement);
        let Some(rest) = detail(text, owner, entry) else {
            continue;
        };
        if super::evidence::uncertain(text) {
            return None;
        }
        if says(rest, field) {
            if clue.is_some()
                || text.contains([';', '；'])
                || [
                    " but ",
                    " however ",
                    " actually ",
                    " or ",
                    " incorrect",
                    " mistaken",
                    " wrong",
                    " error",
                    " pero ",
                    " mais ",
                    " aber ",
                    " mas ",
                ]
                .iter()
                .any(|s| text.contains(s))
            {
                return None;
            }
            clue = Some((
                at,
                start,
                match field {
                    Field::Name => "name",
                    Field::Location => "location",
                },
            ));
        }
    }
    clue
}

pub(super) fn corroborate(record: &super::Record, q: &str) -> Option<Value> {
    let title = record.value["title"].as_str()?;
    let body = record.value["content"].as_str()?;
    if body.len() > 2048
        || title.len() > 512
        || q.len() > 512
        || body.trim_start().starts_with(['{', '['])
    {
        return None;
    }
    let (start, end, kind) = check(TERMS, q, title, body)?;
    Some(json!({"kind":kind,"source":"content","startByte":start,"endByte":end}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vocabulary_is_a_partition_of_complete_terms() {
        let mut seen = std::collections::HashMap::new();
        for (index, row) in super::TERMS.lines().enumerate() {
            assert_eq!(row.split('\t').count(), 8);
            for term in row.split(['\t', '|']) {
                assert!(!term.is_empty() && term.trim() == term);
                assert_eq!(term, term.to_lowercase());
                assert_eq!(*seen.entry(term).or_insert(index), index, "{term}");
            }
        }
    }

    const TERMS: &str = "boat\tbarco\tbateau\tboot\tbarco\t船\t船\t배\nshop\ttienda\tmagasin\tladen\tloja\t店\t商店\t가게";

    #[test]
    fn corroboration_requires_the_whole_relation() {
        let ask = |q, body| check(TERMS, q, "Sora's diary", body);
        let q = "ソラの船の名前は何ですか？";
        let claim = "Sora's boat is called Indigo.";
        assert_eq!(ask(q, claim), Some((0, claim.len(), "name")));
        assert_eq!(ask("Sora 的船叫什么名字？", claim), ask(q, claim));
        for text in [
            "Sora's shop is named Topaz.",
            "Sora's boat was expensive.",
            "Sora's boat is not named Indigo.",
            "Sora's boat is named Indigo?",
            "Sora's boat is named Indigo. Sora's boat is called Ruby.",
            "Sora likes sailing. Gina's boat is called Indigo.",
            "Sora's boat is named Indigo but that was an error.",
            "Sora's boat is named Indigo, but the entry was wrong.",
            "Sora's boat is named Unknown.",
            "Sora's boat is named.",
        ] {
            assert_eq!(ask(q, text), None, "{text}");
        }
        for question in [
            "ソラの店の名前は何ですか？",
            "ミキの船の名前は何ですか？",
            "ソラの船の色は何ですか？",
            "ソラの古い船の名前は何ですか？",
        ] {
            assert_eq!(ask(question, claim), None);
        }
    }

    #[test]
    fn property_words_and_subject_order_are_independent_of_the_answer_language() {
        let title = "El barco de Naoko";
        let body = "昨日。El barco de Naoko se llama Azul.";
        for question in [
            "What is Naoko's boat named?",
            "Naoko的船叫什么 이름？",
            "Comment s’appelle le bateau de Naoko ?",
            "¿Cómo se llama el barco de Naoko?",
        ] {
            assert_eq!(
                check(TERMS, question, title, body),
                Some(("昨日。".len(), body.len(), "name")),
                "{question}"
            );
        }
        for bad in [
            "El barco de Naoko no se llama Azul.",
            "El barco de Naokomi se llama Azul.",
            "La tienda de Naoko se llama Azul.",
            "El barco de Naoko se llama Azul. Naoko's boat is not called Azul.",
            "El barco de Naoko se llama Azul. Naoko's boat is called Amber.",
        ] {
            assert_eq!(
                check(TERMS, "What is Naoko's boat named?", title, bad),
                None,
                "{bad}"
            );
        }
        let location = "Naokoの店は東京にあります。";
        assert_eq!(
            check(TERMS, "Où est le magasin de Naoko ?", "Naokoの店", location),
            Some((0, location.len(), "location"))
        );
        assert_eq!(
            check(
                TERMS,
                "Where is Naoko's shop?",
                "Naokoの店",
                "Naokoの店は東京にありません。"
            ),
            None
        );
    }

    #[test]
    fn locations_require_a_direct_locative_and_matching_subject() {
        let query = "지민 shop은 어디에 있어?";
        let ask = |body| check(TERMS, query, "지민의 가게", body);
        let text = "지민의 가게는 서울에 있다.";
        assert_eq!(ask(text), Some((0, text.len(), "location")));
        assert!(ask("지민의 가게는 작다.").is_none());
        assert!(ask("지민의 배는 서울에 있다.").is_none());
        assert!(ask("정민의 가게는 서울에 있다.").is_none());
        assert!(ask("지민의 가게는 서울에 없다.").is_none());
    }
}
