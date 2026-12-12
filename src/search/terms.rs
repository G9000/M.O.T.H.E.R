//! Word terms of records, shared by both search tools: derived, in memory, never
//! persisted, and reused only for the exact revision and text they were built from.

use crate::{contracts, lexical};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

/// Estimated memory the term cache may hold. Each entry keeps its terms, the record's
/// text for the exactness check and its lowercased text for the phrase test, so the
/// budget is twice the vector cache's. The size of one record's terms varies about
/// fifteenfold with its script (every character pair of Chinese or Japanese text is a
/// term), so the bound counts bytes, not records.
pub(crate) const MAX_TERM_BYTES: usize = 256 * 1024 * 1024;

/// Word terms of records, keyed by record ID. An entry is reused only when its revision
/// and title length match and its stored text is byte-equal to the current text, so a
/// stale entry is impossible. Emptied rather than grown past its byte budget. It holds
/// no statistics: those are counted per search from the records the caller can read,
/// so records one client cannot read never shape its ranking.
pub(crate) struct Terms {
    budget: usize,
    cache: Mutex<TermCache>,
    /// Documents built since creation, cached or not.
    built: AtomicU64,
}
#[derive(Default)]
struct TermCache {
    entries: HashMap<String, CachedTerms>,
    /// Estimated bytes of every entry, kept in step with `entries`.
    bytes: usize,
}
struct CachedTerms {
    revision: u64,
    title_len: usize,
    text: Box<str>,
    bytes: usize,
    prepared: Prepared,
}
/// One record as `Terms::prepare` sees it: `text` is `title + "\n" + content`, and
/// `title_len` is the title's length in bytes.
pub(crate) struct TermKey<'a> {
    pub id: &'a str,
    pub revision: u64,
    pub text: &'a str,
    pub title_len: usize,
}
/// What search needs from one record's text, built once and shared.
#[derive(Clone)]
pub(crate) struct Prepared {
    pub document: Arc<lexical::Document>,
    /// `contracts::hash` of the text.
    pub digest: Arc<str>,
    /// Lowercased `title + " " + content`, for the phrase test.
    pub lowered: Arc<str>,
}
impl Prepared {
    fn build(key: &TermKey<'_>) -> Self {
        let (title, content) = split(key);
        let content = crate::capture::search_content(content);
        Self {
            document: Arc::new(lexical::Document::new(title, &content)),
            digest: contracts::hash(key.text).into(),
            lowered: format!("{title} {content}").to_lowercase().into(),
        }
    }
}
/// The title and content of a key's text.
fn split<'a>(key: &TermKey<'a>) -> (&'a str, &'a str) {
    let title = key.text.get(..key.title_len).unwrap_or(key.text);
    let content = key.text.get(key.title_len + 1..).unwrap_or("");
    (title, content)
}
impl Default for Terms {
    fn default() -> Self {
        Self::with_budget(MAX_TERM_BYTES)
    }
}
impl std::fmt::Debug for Terms {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (records, bytes) = self
            .cache
            .lock()
            .map_or((0, 0), |cache| (cache.entries.len(), cache.bytes));
        f.debug_struct("Terms")
            .field("records", &records)
            .field("bytes", &bytes)
            .field("built", &self.built.load(Ordering::Relaxed))
            .finish()
    }
}
impl Terms {
    pub(crate) fn with_budget(budget: usize) -> Self {
        Self {
            budget,
            cache: Mutex::new(TermCache::default()),
            built: AtomicU64::new(0),
        }
    }
    /// Records held, and documents built since creation.
    pub(crate) fn stats(&self) -> (usize, u64) {
        let records = self
            .cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entries
            .len();
        (records, self.built.load(Ordering::Relaxed))
    }
    /// Each record's terms, digest and lowercased text, reusing cached entries that
    /// still match exactly and building the rest.
    pub(crate) fn prepare(&self, keys: &[TermKey<'_>]) -> Vec<Prepared> {
        let mut found: Vec<Option<Prepared>> = {
            let cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            keys.iter()
                .map(|key| {
                    cache
                        .entries
                        .get(key.id)
                        .filter(|cached| {
                            cached.revision == key.revision
                                && cached.title_len == key.title_len
                                && *cached.text == *key.text
                        })
                        .map(|cached| cached.prepared.clone())
                })
                .collect()
        };
        let mut built = Vec::new();
        for (slot, key) in found.iter_mut().zip(keys) {
            if slot.is_none() {
                let prepared = Prepared::build(key);
                built.push((key, prepared.clone()));
                *slot = Some(prepared);
            }
        }
        self.built.fetch_add(built.len() as u64, Ordering::Relaxed);
        if !built.is_empty() {
            // Sized outside the lock; only the bookkeeping happens under it.
            let sized: Vec<_> = built
                .into_iter()
                .map(|(key, prepared)| {
                    let bytes = entry_bytes(key, &prepared);
                    (key, prepared, bytes)
                })
                .collect();
            // Entries dropped to stay in budget are freed after the lock is released.
            let (mut replaced, mut cleared) = (Vec::new(), Vec::new());
            let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            for (key, prepared, bytes) in sized {
                if let Some(old) = cache.entries.remove(key.id) {
                    cache.bytes -= old.bytes;
                    replaced.push(old);
                }
                if bytes > self.budget {
                    // Too large to keep at all; this search still uses it.
                    continue;
                }
                if cache.bytes + bytes > self.budget {
                    cleared.push(std::mem::take(&mut cache.entries));
                    cache.bytes = 0;
                }
                cache.bytes += bytes;
                cache.entries.insert(
                    key.id.to_owned(),
                    CachedTerms {
                        revision: key.revision,
                        title_len: key.title_len,
                        text: key.text.into(),
                        bytes,
                        prepared,
                    },
                );
            }
            drop(cache);
            drop((replaced, cleared));
        }
        found.into_iter().flatten().collect()
    }
}
/// Estimated bytes one cache entry holds: its terms, its ID, text, lowercased text and
/// digest, the entry itself in the table, and the shared allocations around them.
fn entry_bytes(key: &TermKey<'_>, prepared: &Prepared) -> usize {
    prepared.document.heap_bytes()
        + key.id.len().max(16)
        + key.text.len()
        + prepared.lowered.len()
        + prepared.digest.len()
        + std::mem::size_of::<(String, CachedTerms)>()
        + 1
        + std::mem::size_of::<lexical::Document>()
        + 3 * 2 * std::mem::size_of::<usize>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_is_reused_only_for_the_same_revision_and_byte_identical_text() {
        let terms = Terms::with_budget(MAX_TERM_BYTES);
        let key = |revision, text| TermKey {
            id: "a",
            revision,
            text,
            title_len: 1,
        };
        let first = terms.prepare(&[key(1, "t\nharbor ferry")]);
        assert!(Arc::ptr_eq(
            &first[0].document,
            &terms.prepare(&[key(1, "t\nharbor ferry")])[0].document
        ));
        for changed in [
            key(2, "t\nharbor ferry"),
            key(1, "t\nHarbor ferry"),
            key(1, "t\nharbor ferrz"),
        ] {
            assert!(!Arc::ptr_eq(
                &first[0].document,
                &terms.prepare(&[changed])[0].document
            ));
        }
        // The same text split differently between title and content is a different record.
        let split = terms.prepare(&[TermKey {
            id: "b",
            revision: 1,
            text: "a\nb\nc",
            title_len: 1,
        }]);
        let resplit = terms.prepare(&[TermKey {
            id: "b",
            revision: 1,
            text: "a\nb\nc",
            title_len: 3,
        }]);
        assert!(!Arc::ptr_eq(&split[0].document, &resplit[0].document));
        assert_eq!(&*first[0].digest, crate::contracts::hash("t\nharbor ferry"));
        assert_eq!(&*first[0].lowered, "t harbor ferry");
    }

    fn held(terms: &Terms) -> (usize, usize) {
        let cache = terms.cache.lock().unwrap();
        let sum = cache
            .entries
            .values()
            .map(|entry| entry.bytes)
            .sum::<usize>();
        assert_eq!(cache.bytes, sum, "the running total matches the entries");
        (cache.entries.len(), cache.bytes)
    }

    #[test]
    fn the_term_cache_counts_bytes_and_never_outgrows_its_budget() {
        // Chinese text yields far more terms per character than English, so the same
        // number of records costs far more memory; the budget must see that.
        let english = format!(
            "ferry\n{}",
            "the harbour ferry leaves early on sunday morning ".repeat(40)
        );
        let chinese = format!(
            "渡轮\n{}",
            (0..2_000)
                .map(|n| char::from_u32(0x4E00 + (n * 7919) % 20_000).unwrap())
                .collect::<String>()
        );
        let sized = |text: &str, title_len: usize| {
            let key = TermKey {
                id: "x",
                revision: 1,
                text,
                title_len,
            };
            entry_bytes(&key, &Prepared::build(&key))
        };
        let english_bytes = sized(&english, "ferry".len());
        let chinese_bytes = sized(&chinese, "渡轮".len());
        assert!(
            chinese_bytes > 10 * english_bytes,
            "{chinese_bytes} vs {english_bytes}"
        );
        // Text bytes count too: the stored text and its lowercased copy.
        assert!(english_bytes > 2 * english.len(), "{english_bytes}");

        // A budget that fits three Chinese records.
        let budget = chinese_bytes * 3 + chinese_bytes / 2;
        let terms = Terms::with_budget(budget);
        let ids: Vec<String> = (0..10).map(|n| format!("r{n}")).collect();
        let keys: Vec<TermKey<'_>> = ids
            .iter()
            .map(|id| TermKey {
                id,
                revision: 1,
                text: &chinese,
                title_len: "渡轮".len(),
            })
            .collect();
        for key in &keys {
            assert_eq!(terms.prepare(std::slice::from_ref(key)).len(), 1);
            let (records, bytes) = held(&terms);
            assert!(bytes <= budget, "{bytes} > {budget}");
            assert!((1..=3).contains(&records), "{records}");
        }
        // Many records in one search: every one is answered, the cache stays in budget.
        let fresh = Terms::with_budget(budget);
        assert_eq!(fresh.prepare(&keys).len(), keys.len());
        assert!(held(&fresh).1 <= budget);
        assert_eq!(fresh.stats().1, keys.len() as u64);

        // Revising a record replaces its entry rather than adding to the total.
        let small = Terms::with_budget(budget);
        small.prepare(&keys[..1]);
        let before = held(&small);
        small.prepare(&[TermKey {
            revision: 2,
            ..keys[0]
        }]);
        assert_eq!(held(&small), before);

        // A record larger than the whole budget is answered but never kept.
        let tiny = Terms::with_budget(english_bytes / 2);
        let big = TermKey {
            id: "big",
            revision: 1,
            text: &english,
            title_len: "ferry".len(),
        };
        assert_eq!(tiny.prepare(&[big]).len(), 1);
        assert_eq!(held(&tiny), (0, 0));
    }
}
