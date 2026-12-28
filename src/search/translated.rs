//! Offer leads when independent concepts survive translation in one sentence.
//! This path never supplies an answer. A semantic hit can still qualify via
//! its original, independent evidence check.
use super::{Query, Record, claims, dialogue::Support, question::whole_phrase};
use crate::lexical::spaceless;
use aho_corasick::AhoCorasick;
use std::{ops::Range, sync::LazyLock};

const MAX_TOPICS: usize = 8;
const MAX_BODY: usize = 4096;
const MAX_JOURNAL: usize = 32 * 1024;

fn whole_term(text: &str, span: &Range<usize>) -> bool {
    let boundary = |c: char| !c.is_alphanumeric() || spaceless(c);
    let term = &text[span.clone()];
    if !term.starts_with(spaceless) && !text[..span.start].chars().next_back().is_none_or(boundary)
    {
        return false;
    }
    let tail = &text[span.end..];
    term.ends_with(spaceless)
        || tail.chars().next().is_none_or(boundary)
        || tail.starts_with(|c| matches!(c, '가'..='힣'))
            && [
                "은", "는", "을", "를", "이", "가", "의", "에", "에서", "로", "와", "과",
            ]
            .iter()
            .any(|p| {
                tail.strip_prefix(p)
                    .is_some_and(|r| r.chars().next().is_none_or(boundary))
            })
}

pub(super) fn find(text: &str, term: &str) -> Option<Range<usize>> {
    text.match_indices(term)
        .map(|(start, s)| start..start + s.len())
        .find(|span| whole_term(text, span))
}

struct Glossary {
    matcher: AhoCorasick,
    labels: Vec<&'static str>,
}

static GLOSSARY: LazyLock<Option<Glossary>> = LazyLock::new(|| {
    let mut patterns = Vec::new();
    let mut labels = Vec::new();
    for row in include_str!("concepts.tsv")
        .lines()
        .chain(include_str!("lead_terms.tsv").lines())
    {
        let label = row.split(['\t', '|']).next()?;
        for term in row.split(['\t', '|']) {
            patterns.push(term);
            labels.push(label);
        }
    }
    Some(Glossary {
        matcher: AhoCorasick::new(patterns).ok()?,
        labels,
    })
});

pub(super) struct Topic {
    pub(super) label: &'static str,
    pub(super) span: Range<usize>,
}

pub(super) fn topics(text: &str) -> Vec<Topic> {
    let Some(glossary) = GLOSSARY.as_ref() else {
        return Vec::new();
    };
    let mut terms = glossary
        .matcher
        .find_overlapping_iter(text)
        .filter(|m| whole_term(text, &m.range()))
        .map(|m| Topic {
            label: glossary.labels[m.pattern().as_usize()],
            span: m.range(),
        })
        .collect::<Vec<_>>();
    // Match both sides left to right. A coffee shop is one concept and
    // must not count again as a generic shop.
    terms.sort_unstable_by_key(|t| (t.span.start, std::cmp::Reverse(t.span.end)));
    let mut end = 0;
    terms.retain(|t| {
        if t.span.start < end {
            return false;
        }
        end = t.span.end;
        true
    });
    terms
}

fn separate(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.end <= b.start || b.end <= a.start
}

/// Keep one complete capitalized phrase. A question opener or the term
/// being translated cannot also count as the independent name clue.
pub(super) fn shared_name<'a>(original: &'a str, lower: &str, topics: &[Topic]) -> Option<&'a str> {
    let text = original.trim_start_matches(|c: char| !c.is_alphanumeric());
    let mut name: Option<Range<usize>> = None;
    let separator = |c: char| {
        (!c.is_alphabetic() && !matches!(c, '-' | '\'' | '’'))
            || spaceless(c)
            || matches!(c, '가'..='힣')
    };
    for word in text.split(separator) {
        let token = word
            .strip_suffix("'s")
            .or_else(|| word.strip_suffix("’s"))
            .unwrap_or(word);
        if !token.starts_with(char::is_uppercase)
            || !token.contains(char::is_lowercase)
            || text.strip_prefix(token).is_some_and(|rest| {
                rest.starts_with(char::is_whitespace) && !rest.trim_start().starts_with(spaceless)
            })
        {
            continue;
        }
        let key = token.to_lowercase().replace('’', "'");
        if !claims::latin(&key) || matches!(key.as_str(), "what" | "where" | "when" | "who" | "how")
        {
            continue;
        }
        let check = find(lower, &key)?;
        if topics.iter().any(|t| !separate(&t.span, &check)) {
            continue;
        }
        let span = find(text, token)?;
        if let Some(prev) = &mut name {
            if text.get(prev.end..span.start) != Some(" ") {
                return None;
            }
            prev.end = span.end;
        } else {
            name = Some(span);
        }
    }
    let name = &text[name?];
    (3..=48).contains(&name.chars().count()).then_some(name)
}

fn exact_name(sentence: &str, name: &str) -> Option<Range<usize>> {
    let span = find(sentence, name)?;
    let tail = &sentence[span.end..];
    if sentence[..span.start].ends_with(['-', '\'', '’'])
        || tail.starts_with('-')
        || tail.starts_with(['\'', '’']) && !tail.starts_with("'s ") && !tail.starts_with("’s ")
    {
        return None;
    }
    // Topic positions use lowercase bytes, which can differ from the original.
    let start = sentence[..span.start].to_lowercase().len();
    Some(start..start + name.to_lowercase().len())
}

/// Only consider complete tokens or a name ending at a grammatical marker.
/// A transcription can offer a lead, never establish the actor in a claim.
fn transcribed_name(sentence: &str, name: &str) -> Option<Range<usize>> {
    let name = name.to_lowercase();
    let local = |c| matches!(c, '가'..='힣' | '一'..='鿿' | 'ア'..='ン');
    for (i, c) in sentence.char_indices() {
        if !local(c) || sentence[..i].ends_with(char::is_alphanumeric) {
            continue;
        }
        for (n, (j, c)) in sentence[i..].char_indices().take(6).enumerate() {
            if !local(c) {
                break;
            }
            let end = i + j + c.len_utf8();
            let tail = &sentence[end..];
            if n > 0
                && (tail.chars().next().is_none_or(|c| !c.is_alphanumeric())
                    || [
                        "의 ", "은 ", "는 ", "이 ", "가 ", "は", "が", "の", "的", "今天", "明天",
                        "昨天", "这周", "上周", "下周",
                    ]
                    .iter()
                    .any(|suffix| tail.starts_with(suffix)))
                && claims::transcription(&name, &sentence[i..end])
            {
                return Some(i..end);
            }
        }
    }
    None
}

struct Cue {
    label: &'static str,
    values: &'static str,
    categories: Option<&'static str>,
    query: Range<usize>,
}

impl Cue {
    fn new(question: &str, line: &'static str) -> Option<Self> {
        let mut parts = line.split('\t');
        let (label, asks, values) = (parts.next()?, parts.next()?, parts.next()?);
        let query = asks.split('|').find_map(|s| find(question, s))?;
        Some(Self {
            label,
            values,
            categories: parts.next(),
            query,
        })
    }

    fn describes(&self, anchor: &Topic, found: &[Topic]) -> bool {
        separate(&self.query, &anchor.span)
            && self.categories.is_some_and(|categories| {
                found.iter().any(|other| {
                    other.label != anchor.label && categories.split('|').any(|c| c == other.label)
                })
            })
    }

    fn present(&self, sentence: &str, anchor: &Topic, found: &Topic) -> bool {
        separate(&self.query, &anchor.span)
            && self
                .values
                .split('|')
                .any(|v| find(sentence, v).is_some_and(|span| separate(&span, &found.span)))
    }
}

struct Translation<'a> {
    question: &'a str,
    latin_owner: Option<&'a str>,
    shared_name: Option<&'a str>,
    topics: Vec<Topic>,
    cues: Vec<Cue>,
}

impl<'a> Translation<'a> {
    fn new(question: &'a str, original: &'a str) -> Option<Self> {
        let topics = topics(question);
        if topics.is_empty() || topics.len() > MAX_TOPICS {
            return None;
        }
        let cues = include_str!("translation_cues.tsv")
            .lines()
            .filter_map(|line| Cue::new(question, line))
            .collect::<Vec<_>>();
        let shared_name = shared_name(original, question, &topics);
        (topics.len() >= 2 || !cues.is_empty() || shared_name.is_some()).then_some(Self {
            question,
            shared_name,
            latin_owner: claims::requested_owner(question)
                .or_else(|| {
                    let name = question
                        .split_once("'s ")?
                        .0
                        .split_whitespace()
                        .next_back()?;
                    (!topics.iter().any(|t| &question[t.span.clone()] == name)).then_some(name)
                })
                .filter(|s| claims::latin(s)),
            topics,
            cues,
        })
    }

    fn related(&self, body: &str) -> Option<[&'static str; 2]> {
        if body.len() > MAX_JOURNAL || body.trim_start().starts_with(['{', '[']) {
            return None;
        }
        let journal = body.len() > MAX_BODY;
        if journal && self.shared_name.is_none() {
            return None;
        }
        let (_, story) = claims::narrative(body);
        if journal && !story.contains(self.shared_name?) {
            return None;
        }
        for sentence in story.split_inclusive(['.', '!', '?', '。', '！', '？', '\n', ';', '；'])
        {
            if sentence.len() > MAX_BODY || sentence.ends_with(['?', '？']) {
                continue;
            }
            let name = self.shared_name.and_then(|s| exact_name(sentence, s));
            if name.is_none()
                && (journal
                    || self.topics.len() == 1
                        && self.cues.is_empty()
                        && !sentence.contains(|c| spaceless(c) || matches!(c, '가'..='힣')))
            {
                continue;
            }
            let lower = sentence.to_lowercase();
            let sentence = lower.as_str();
            if let Some(name) = self.latin_owner
                && !sentence.contains(|c| spaceless(c) || matches!(c, '가'..='힣'))
                && !whole_phrase(sentence, name)
            {
                continue;
            }
            let found = topics(sentence);
            let transcription =
                std::cell::LazyCell::new(|| transcribed_name(sentence, self.shared_name?));
            for anchor in &self.topics {
                if found.iter().any(|t| t.label == anchor.label)
                    && let Some(cue) = self.cues.iter().find(|cue| cue.describes(anchor, &found))
                {
                    return Some([anchor.label, cue.label]);
                }
                for topic in &found {
                    if self.question[anchor.span.clone()] == sentence[topic.span.clone()] {
                        continue;
                    }
                    let same = anchor.label == topic.label;
                    if same
                        && let Some(other) = self.topics.iter().find(|q| {
                            q.label != anchor.label && found.iter().any(|o| o.label == q.label)
                        })
                    {
                        return Some([anchor.label, other.label]);
                    }
                    if same && self.shared_name.is_some() {
                        if name
                            .as_ref()
                            .is_some_and(|span| separate(span, &topic.span))
                        {
                            return Some([anchor.label, "shared_name"]);
                        }
                        if !journal
                            && name.is_none()
                            && transcription
                                .as_ref()
                                .is_some_and(|s| separate(s, &topic.span))
                        {
                            return Some([anchor.label, "transcription"]);
                        }
                    }
                    // A vendor may be described as a stall or shop. Only
                    // compare these broad terms for opening and closing times.
                    let vendor = |label| matches!(label, "shop" | "stall" | "kiosk");
                    if let Some(cue) = self.cues.iter().find(|cue| {
                        (same
                            || vendor(anchor.label)
                                && vendor(topic.label)
                                && matches!(cue.label, "opening" | "closing"))
                            && cue.present(sentence, anchor, topic)
                    }) {
                        return Some([if same { anchor.label } else { "retail" }, cue.label]);
                    }
                }
            }
        }
        None
    }
}

pub(super) fn include_translated_leads(query: &Query, records: &mut [Record], question: &str) {
    let Some(lookup) = Translation::new(question, super::dialogue::core_question(&query.text))
    else {
        return;
    };
    for r in records
        .iter_mut()
        .filter(|r| !r.literal && query.includes(r))
    {
        if r.value["kind"] != "memory" {
            continue;
        }
        let (missing_name, disputed) = match &r.support {
            Some(Support::Claim(claims::Claim::Review("missing_name"))) => (true, false),
            Some(Support::Claim(claims::Claim::Review("uncertain_account"))) => (false, true),
            Some(Support::Claim(_)) => continue,
            _ => (false, false),
        };
        let Some(body) = r.value["content"].as_str() else {
            continue;
        };
        if let Some(terms) = lookup.related(body) {
            r.literal = true;
            // Discover the same independent leads even when a later sentence
            // disputes the claim. Keep that veto for every evidence path.
            if disputed {
                continue;
            }
            r.support = Some(Support::Translated {
                terms,
                missing_name: missing_name || terms[1] == "transcription",
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lead_terms_are_distinct_from_answer_concepts() {
        let mut seen = std::collections::HashMap::new();
        for row in include_str!("concepts.tsv")
            .lines()
            .chain(include_str!("lead_terms.tsv").lines())
        {
            let label = row.split(['\t', '|']).next().unwrap();
            for term in row.split(['\t', '|']) {
                assert!(!term.is_empty());
                assert_eq!(seen.entry(term).or_insert(label), &label, "{term}");
            }
        }
    }

    #[test]
    fn a_transcribed_name_needs_a_boundary_and_a_separate_topic() {
        let q = "Did Lin Mei use a printer?";
        let lower = q.to_lowercase();
        let translation = Translation::new(&lower, q).unwrap();
        assert_eq!(
            translation.related("林梅今天买了打印机。"),
            Some(["printer", "transcription"])
        );
        for other in [
            "林梅花今天买了打印机。",
            "林梅今天买了电脑。",
            "林梅今天出门了。朋友买了打印机。",
        ] {
            assert!(translation.related(other).is_none(), "{other}");
        }
        assert!(transcribed_name("林梅花今天买了打印机。", "Lin Mei").is_none());
    }

    #[test]
    fn a_journal_needs_the_full_name_in_the_translated_sentence() {
        let original = "Did Luz María bring her camera to the library?";
        let lower = original.to_lowercase();
        let translation = Translation::new(&lower, original).unwrap();
        let padding = "Bitácora. ".repeat(500);
        let credit =
            format!("Ana trajo la cámara a la biblioteca.\n## Details\nLuz María {padding}");
        assert!(translation.related(&credit).is_none());
        assert!(
            translation
                .related(&format!("{padding}Luz María trajo la cámara."))
                .is_some()
        );
        for unrelated in [
            "Luz María llegó. Ana trajo la cámara a la biblioteca.",
            "Luz María-Pilar trajo la cámara a la biblioteca.",
            "¿Luz María trajo la cámara a la biblioteca?",
        ] {
            assert!(
                translation
                    .related(&format!("{padding}{unrelated}"))
                    .is_none()
            );
        }
        assert!(
            translation
                .related(&format!("{}Luz María trajo la cámara.", padding.repeat(7)))
                .is_none()
        );
    }

    #[test]
    fn names_are_independent_and_cannot_be_split_across_the_story() {
        let original = "Did Luz María bring the camera?";
        let lower = original.to_lowercase();
        let translation = Translation::new(&lower, original).unwrap();
        assert_eq!(
            translation.related("Luz María trajo la cámara."),
            Some(["camera", "shared_name"])
        );
        for text in [
            "Luz trajo la cámara.",
            "Luz habló con María sobre la cámara.",
            "María trajo la cámara.",
            "Luz María trajo el paraguas.",
            "Luz María-Pilar trajo la cámara.",
        ] {
            assert!(translation.related(text).is_none(), "{text}");
        }
        for (original, text) in [
            (
                "Did Van see the library?",
                "Vanesa y Pilar van a la biblioteca.",
            ),
            ("Did O'Neill see the library?", "Neill fue a la biblioteca."),
            ("Did Ruby see the library?", "Mary-Ruby vio la biblioteca."),
        ] {
            let lower = original.to_lowercase();
            assert!(
                Translation::new(&lower, original)
                    .unwrap()
                    .related(text)
                    .is_none(),
                "{original}"
            );
        }
        for original in [
            "What about the Camera?",
            "Did Yara and Sofia take the bus?",
            "Why the guitar?",
        ] {
            let lower = original.to_lowercase();
            assert!(
                shared_name(original, &lower, &topics(&lower)).is_none(),
                "{original}"
            );
        }
    }

    #[test]
    fn cues_are_complete_and_reference_known_concepts() {
        use std::collections::HashSet;
        let concepts = include_str!("concepts.tsv")
            .lines()
            .map(|r| r.split(['\t', '|']).next().unwrap())
            .collect::<HashSet<_>>();
        let mut labels = HashSet::new();
        for row in include_str!("translation_cues.tsv").lines() {
            let columns = row.split('\t').collect::<Vec<_>>();
            assert!(matches!(columns.len(), 3 | 4), "{row}");
            assert!(labels.insert(columns[0]), "{row}");
            for term in row.split(['\t', '|']) {
                assert!(!term.is_empty() && term.trim() == term, "{row}");
                assert_eq!(term, term.to_lowercase());
            }
            if let Some(categories) = columns.get(3) {
                for category in categories.split('|') {
                    assert!(concepts.contains(category), "{category}");
                }
            }
        }
    }

    #[test]
    fn everyday_questions_can_find_independent_clues_in_free_prose() {
        for (question, story) in [
            (
                "how did we get to the library?",
                "nós fomos à biblioteca de bicicleta.",
            ),
            (
                "which instrument did she play at the festival?",
                "tocó el piano en el festival.",
            ),
            (
                "which room did i leave my camera in?",
                "カメラを台所に置きました。",
            ),
            (
                "which animal did i meet at the park?",
                "im park sah ich einen hund.",
            ),
            (
                "what did i leave in the taxi?",
                "saya tertinggal kunci rumah di dalam teksi.",
            ),
            (
                "the brothers and the guitar",
                "mes frères ont joué de la guitare.",
            ),
            (
                "what did i read at grandma's house?",
                "casa de mi abuela, con dos libros.",
            ),
        ] {
            assert!(
                Translation::new(question, question)
                    .and_then(|q| q.related(story))
                    .is_some(),
                "{question}"
            );
        }
        for (question, story) in [
            (
                "which room did i leave the camera in?",
                "カメラを持っている。",
            ),
            (
                "which instrument did they play in school?",
                "la escuela tiene una biblioteca.",
            ),
            (
                "how did i get to the airport?",
                "el aeropuerto está cerrado.",
            ),
            (
                "which animal is in the garden?",
                "il y a un piano dans le jardin.",
            ),
        ] {
            assert!(
                Translation::new(question, question)
                    .and_then(|q| q.related(story))
                    .is_none(),
                "{question}"
            );
        }
    }
    #[test]
    fn a_specific_phrase_is_not_its_generic_part() {
        for (question, source) in [
            (
                "what time does the coffee shop open?",
                "la tienda abre a las nueve.",
            ),
            (
                "書店ではなくパン屋は何時に開きますか",
                "la tienda abre a las nueve.",
            ),
            ("面包店几点开门？", "the shop opens at 9:00."),
            (
                "where is the vegetable garden?",
                "el jardín está en madrid.",
            ),
            ("where is the train station?", "el tren está en madrid."),
            ("where is the book club?", "el club está en madrid."),
        ] {
            assert!(
                Translation::new(question, question)
                    .and_then(|q| q.related(source))
                    .is_none(),
                "{question}"
            );
        }
    }

    #[test]
    fn a_shared_place_word_can_only_supply_a_lead_for_a_relevant_activity() {
        for (q, body) in [
            (
                "what time does the flower stand open?",
                "ร้านเปิดเวลาแปดโมงเช้า",
            ),
            ("gerai kopi tutup pukul berapa?", "ปกติร้านปิดเวลา 19:00"),
            (
                "à quelle heure ouvre cet étal ?",
                "the shop opens at 11:00.",
            ),
        ] {
            assert!(
                Translation::new(q, q)
                    .and_then(|q| q.related(body))
                    .is_some(),
                "{q}"
            );
        }
        for (q, body) in [
            ("what is the stall named?", "the shop is called dawn."),
            (
                "what time does the kiosk close?",
                "the shop opens at 10:00.",
            ),
            ("what time does the pharmacy open?", "ร้านอาหารเปิดเวลาเจ็ดโมง"),
            (
                "which stall is next to the hotel?",
                "the shop is at the hotel.",
            ),
        ] {
            assert!(
                Translation::new(q, q)
                    .and_then(|q| q.related(body))
                    .is_none(),
                "{q}"
            );
        }
    }

    #[test]
    fn matched_clues_must_be_distinct_on_both_sides() {
        for (question, source) in [
            ("our community garden", "Fui al huerto comunitario."),
            ("music club", "클럽에서 만나요."),
            ("train station", "駅と電車についての話です。"),
            ("my class", "Revue de classe."),
            ("What is your cat called?", "猫の写真"),
            ("the book club", "Todos en el club de lectura."),
            ("music and coffee", "La musique est ici."),
        ] {
            assert!(
                Translation::new(question, question)
                    .and_then(|q| q.related(source))
                    .is_none(),
                "{question}"
            );
        }
    }
}
