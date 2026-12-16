//! Keep input and citation offsets tied to one canonical field. Headings,
//! attribution, unanswered questions and proposed steps are never passages.
use super::{Hit, Record, Support, claims, working};
use serde_json::{Value, json};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

const MAX_BYTES: usize = 2048;

pub(super) fn eligible(r: &Record, reason: &str) -> bool {
    if !matches!(
        reason,
        "name_only"
            | "meaning_only"
            | "translated_terms"
            | "working_context"
            | "completed_terms"
            | "missing_name"
    ) || matches!(
        r.support,
        Some(
            Support::Claim(_)
                | Support::Translated {
                    missing_name: true,
                    ..
                }
                | Support::Related {
                    question_only: true,
                    ..
                }
        )
    ) || r.lexical.as_ref().is_some_and(|m| m.missing_name)
        || r.value["status"] != "active"
    {
        return false;
    }
    match r.value["kind"].as_str() {
        Some("memory") => matches!(
            r.value["basis"].as_str(),
            Some("owner_statement" | "source")
        ),
        Some("checkpoint") => true,
        _ => false,
    }
}

pub(super) struct Field<'a> {
    pub(super) text: &'a str,
    offset: usize,
    pub(super) step: Option<usize>,
}
impl<'a> Field<'a> {
    fn new(raw: &'a str, step: Option<usize>) -> Option<Self> {
        if raw.len() > MAX_BYTES || raw.trim_start().starts_with(['{', '[', '>', '#', '\x60']) {
            return None;
        }
        let (offset, story) = claims::narrative(raw);
        let offset = offset + story.len() - story.trim_start().len();
        let text = story.trim();
        if text.is_empty()
            || text.contains(super::dialogue::QUESTION_MARKS)
            || text
                .split_sentence_bounds()
                .skip(1)
                .any(|s| claims::withdrawal(&s.trim().to_lowercase()))
        {
            return None;
        }
        Some(Self { text, offset, step })
    }

    /// When a name and the text use the same writing system, require the
    /// complete token. A translated question may use a different script.
    pub(super) fn matches(&self, names: &working::Anchors) -> bool {
        names.candidates().iter().all(|name| {
            let script = name.chars().find_map(working::alphabet);
            working::words(self.text).any(|w| working::key(w) == *name)
                || (self.step.is_none()
                    && !name.contains(char::is_numeric)
                    && !self
                        .text
                        .chars()
                        .filter_map(working::alphabet)
                        .any(|s| Some(s) == script))
        })
    }

    /// A shared topic can refer to several people. Require a second
    /// reference in the original heading before giving that clue weight.
    pub(super) fn anchored_topics(&self, record: &Record) -> bool {
        if !matches!(
            record.support,
            Some(Support::Translated {
                missing_name: false,
                ..
            })
        ) {
            return false;
        }
        let title = record.value["title"].as_str().unwrap_or_default();
        working::words(title).any(|word| {
            word.chars().count() >= 3
                && (word.starts_with(char::is_uppercase) || !word.contains(char::is_lowercase))
                && word.contains(char::is_alphabetic)
                && working::words(self.text).any(|term| term == word)
        })
    }

    pub(super) fn citation(
        &self,
        answer: Range<usize>,
        question: &str,
        names: &working::Anchors,
        record: &Record,
    ) -> Option<Value> {
        let (at, sentence) = self
            .text
            .split_sentence_bound_indices()
            .find(|(start, s)| *start <= answer.start && answer.end <= *start + s.len())?;
        let start = at + sentence.len() - sentence.trim_start().len();
        let end = at + sentence.trim_end().len();
        let sentence = sentence.trim();
        // A step is one unit of work. Another sentence can qualify the
        // result, so leave the entire step for review in that case.
        if self.step.is_some() && (start != 0 || end != self.text.len()) {
            return None;
        }
        let binds_name = |name: &str| working::words(sentence).any(|w| working::key(w) == name);
        if start > answer.start
            || end < answer.end
            || !self.text[start..answer.start].contains(char::is_alphanumeric)
                && !self.text[answer.end..end].contains(char::is_alphanumeric)
            || claims::qualified(&sentence.to_lowercase())
            || names.candidates().iter().any(|name| {
                !binds_name(name) && working::words(self.text).any(|w| working::key(w) == *name)
            })
            || !claims::compatible_speaker(
                question,
                sentence,
                record.value["basis"] == "owner_statement",
            )
            || matches!(
                &record.support,
                Some(Support::Work { name, .. } | Support::Subject(name)) if !binds_name(name)
            )
        {
            return None;
        }
        let mut citation = json!({
            "kind":"extractive_passage","source":"content",
            "startByte":self.offset+start,"endByte":self.offset+end,
            "answerStartByte":self.offset+answer.start,"answerEndByte":self.offset+answer.end
        });
        if let Some(i) = self.step {
            citation["source"] = json!("completed");
            citation["completedIndex"] = json!(i);
        }
        Some(citation)
    }
}

pub(super) fn fields<'a>(r: &'a Record, h: &Hit) -> impl Iterator<Item = Field<'a>> {
    let selected = r
        .support
        .as_ref()
        .and_then(Support::completion)
        .or_else(|| {
            h.span.and_then(|(from, to)| {
                working::step_ranges(&r.value)
                    .find_map(|(i, at, s)| (from < at + s.len() && to > at).then_some(i))
            })
        });
    let entries = || working::steps(&r.value);
    let priority = entries().filter(move |(i, _)| Some(*i) == selected);
    let others = entries().filter(move |(i, _)| Some(*i) != selected);
    priority
        .chain(others)
        .filter_map(|(i, s)| Field::new(s, Some(i)))
        .chain(
            r.value["content"]
                .as_str()
                .and_then(|s| Field::new(s, None)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bound_the_original_without_reading_question_text_or_withdrawn_evidence() {
        let note = "\n Source: Synthetic 🪴\n\n   Écrit à la main.\n\n## Details\n- Where: Osaka";
        let f = Field::new(note, None).unwrap();
        assert_eq!(f.text, "Écrit à la main.");
        assert_eq!(note.get(f.offset..f.offset + f.text.len()), Some(f.text));
        for omitted in [
            "Who arrived?",
            "متى نصل؟",
            "到着はいつ？",
            "A trip to Prague. That was incorrect.",
            "## Details\n- Published",
            "{\"text\":\"This is metadata.\"}",
            "   ",
        ] {
            assert!(Field::new(omitted, Some(1)).is_none(), "{omitted}");
        }
        assert!(Field::new(&"羊".repeat(MAX_BYTES / 3 + 1), None).is_none());
    }
}
