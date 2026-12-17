//! Whole nouns in a parsed relation only. No token expansion, substring
//! matching, or person lookup. See docs/benchmarks/topic-labels.md.
use std::{collections::HashMap, sync::LazyLock};

const TOPICS: &str = include_str!("topic_labels.tsv");
type Index = HashMap<&'static str, &'static str>;

fn index(data: &'static str) -> Option<Index> {
    let mut terms = Index::new();
    for row in data.lines() {
        // Keep public item IDs for provenance, outside the matching vocabulary.
        let (_, names) = row.split_once('\t')?;
        for word in names.split('|') {
            if word.is_empty() || terms.insert(word, names).is_some() {
                return None;
            }
        }
    }
    Some(terms)
}

pub(super) fn lookup(term: &str) -> Option<&'static str> {
    static TERMS: LazyLock<Option<Index>> = LazyLock::new(|| index(TOPICS));
    TERMS.as_ref()?.get(term).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::claims::{TERMS, check};

    #[test]
    fn whole_labels_cannot_override_existing_senses() {
        assert!(index("Q1\ta|b\nQ2\tb|c").is_none());
        assert!(index("Q1\tb||c").is_none());
        let labels = index(TOPICS).unwrap();
        for word in TERMS.split(['\t', '|', '\n']) {
            assert!(!labels.contains_key(word), "{word}");
        }
        for row in TOPICS.lines() {
            let (key, names) = row.split_once('\t').unwrap();
            assert!(key.strip_prefix('Q').unwrap().parse::<u32>().is_ok());
            assert!(!labels.contains_key(key));
            assert!(names.split('|').count() >= 3);
        }
        assert_eq!(lookup("mutter"), None);
        assert_eq!(lookup("fenc"), None);
        assert!(lookup("fencing").is_some());
        assert_eq!(lookup("fencing"), lookup("escrime"));
    }

    #[test]
    fn expanded_topics_still_require_the_same_subject_and_role() {
        let query = "Where does Nico teach fencing?";
        let title = "Nicoのフェンシング教室";
        let text = "Nicoは学校でフェンシングを教えています。";
        assert_eq!(
            check(TERMS, query, title, text),
            Some((0, text.len(), "activity_location"))
        );
        for other in [
            "Where does Nico learn fencing?",
            "Where does Nico teach badminton?",
            "Where does Niko teach fencing?",
        ] {
            assert_eq!(check(TERMS, other, title, text), None);
        }
        let q = "What day does Nico take archery lessons?";
        let fact = "Nico toma clases de tiro con arco los martes.";
        assert_eq!(
            check(TERMS, q, "Clases de tiro con arco de Nico", fact),
            Some((0, fact.len(), "weekday"))
        );
    }
}
