//! Local semantic retrieval over authorized canonical records, with truthful literal fallback.
mod attribute;
pub(crate) mod cache;
mod claims;
mod evidence;
pub(crate) mod question;
mod rerank;
pub(crate) mod terms;
use crate::{
    contracts::{self, Kind},
    embedding::EmbeddingProfile,
    error::{Result, invalid},
};
use cache::Entry;
use serde_json::{Value, json};
use std::collections::HashMap;
const MIN_SIMILARITY: f32 = 0.35;
// Standalone codes have little context. Require stronger similarity when the
// identifier itself is absent, while still allowing semantic alternatives.
const IDENTIFIER_ALTERNATIVE_FLOOR: f32 = 0.5;
const RRF_K: usize = 60;
const WORD_WEIGHT: usize = 2;

/// Describe the optional local candidate space without changing v1 search defaults.
pub fn embedding_profile() -> crate::embedding::EmbeddingProfile {
    crate::embedding::profile()
}
/// Shared cache identity for callers keeping separate rebuildable derived indexes.
pub fn embedding_profile_fingerprint() -> String {
    cache::profile_fingerprint()
}

pub(crate) fn model_id(profile: &EmbeddingProfile) -> &str {
    if *profile == crate::embedding::profile() {
        crate::embedding::MODEL_ID
    } else if *profile == crate::embedding::e5_profile() {
        crate::embedding::E5_ID
    } else {
        &profile.model
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Hybrid,
    Semantic,
    Literal,
}
impl Mode {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Hybrid => "hybrid",
            Self::Semantic => "semantic",
            Self::Literal => "literal",
        }
    }
}
#[derive(Debug)]
pub(crate) struct Query {
    pub(crate) plan: Option<question::Plan>,
    pub(crate) text: String,
    pub(crate) kind: Option<String>,
    pub(crate) limit: usize,
    pub(crate) mode: Mode,
    pub(crate) updated_since: Option<String>,
    pub(crate) updated_before: Option<String>,
    pub(crate) filters: crate::pagination::Filters,
    pub(crate) view: crate::pagination::View,
    /// The request, kept to validate its optional cursor against the final ranking.
    pub(crate) args: Value,
}
impl Query {
    pub(crate) fn parse(v: Value) -> Result<Self> {
        contracts::strict(
            &v,
            &[
                "query",
                "kind",
                "limit",
                "mode",
                "updatedSince",
                "updatedBefore",
                "actor",
                "status",
                "tags",
                "basis",
                "cursor",
                "includePersona",
                "includePinned",
                "previewMaxChars",
                "maxResponseBytes",
            ],
        )?;
        let filters = crate::pagination::Filters::parse(&v)?;
        let view = crate::pagination::View::parse(&v)?;
        crate::pagination::response_budget(&v)?;
        let (updated_since, updated_before) = contracts::time_window(&v)?;
        let text = contracts::normalize_search_query(contracts::string(&v, "query")?)?;
        let kind = v
            .get("kind")
            .map(|_| contracts::string(&v, "kind").map(str::to_owned))
            .transpose()?;
        if let Some(k) = &kind {
            Kind::parse(k)?;
        }
        let limit = if v.get("limit").is_some() {
            contracts::integer(&v, "limit", 1, 100)? as usize
        } else {
            20
        };
        let mode = match v
            .get("mode")
            .map(|_| contracts::string(&v, "mode"))
            .transpose()?
            .unwrap_or("hybrid")
        {
            "hybrid" => Mode::Hybrid,
            "semantic" => Mode::Semantic,
            "literal" => Mode::Literal,
            _ => return Err(invalid("Unknown search mode")),
        };
        Ok(Self {
            plan: None,
            text,
            kind,
            limit,
            mode,
            updated_since,
            updated_before,
            filters,
            view,
            args: v,
        })
    }
    fn is_identifier(&self) -> bool {
        self.text.contains(['-', '_'])
            && self.text.split(['-', '_']).all(|part| {
                !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
            })
    }
    pub(crate) fn includes(&self, r: &Record) -> bool {
        self.includes_value(&r.value)
    }
    pub(crate) fn includes_value(&self, value: &Value) -> bool {
        // Stored and bound times share one fixed-width UTC form, so text order is time order.
        let updated = value["updatedAt"].as_str().unwrap_or_default();
        self.kind
            .as_ref()
            .is_none_or(|k| value["kind"].as_str() == Some(k))
            && self.filters.matches(value)
            && self
                .updated_since
                .as_deref()
                .is_none_or(|since| updated >= since)
            && self
                .updated_before
                .as_deref()
                .is_none_or(|before| updated < before)
    }
}
#[derive(Debug)]
pub(crate) struct Record {
    pub(crate) id: String,
    pub(crate) revision: u64,
    pub(crate) digest: std::sync::Arc<str>,
    pub(crate) text: String,
    pub(crate) value: Value,
    /// Qualifies by phrase, words or project alias.
    pub(crate) literal: bool,
    /// Contains the whole query as text.
    pub(crate) phrase: bool,
    pub(crate) focused: bool,
    pub(crate) lexical: Option<crate::lexical::Match>,
    pub(crate) alias: Option<String>,
}
#[derive(Debug)]
pub(crate) struct Snapshot {
    pub(crate) access_binding: Value,
    pub(crate) records: Vec<Record>,
    pub(crate) base: Value,
    pub(crate) fingerprint: String,
}
impl Record {
    // An exact code in the searchable projection is stronger than a prefix
    // of another code. Keep source-envelope fields out of this decision.
    fn contains_identifier(&self, code: &str) -> bool {
        let contains = |text: &str| {
            text.split(|c: char| !c.is_alphanumeric() && !matches!(c, '-' | '_'))
                .any(|token| token.eq_ignore_ascii_case(code))
        };
        self.phrase
            && (contains(self.value["title"].as_str().unwrap_or_default())
                || contains(&crate::capture::search_content(
                    self.value["content"].as_str().unwrap_or_default(),
                )))
    }
}
impl Snapshot {
    pub(crate) fn literal_response(self, query: &Query, reason: Option<&str>) -> Result<Value> {
        let eligible = self.records.iter().filter(|r| query.includes(r)).count();
        let mut hits: Vec<_> = self
            .records
            .iter()
            .enumerate()
            .filter(|(_, r)| query.includes(r) && r.literal)
            .map(|(ordinal, _)| Hit {
                ordinal,
                exact_identifier: false,
                similarity: None,
                span: None,
            })
            .collect();
        self.rank(&mut hits, Mode::Literal);
        let metadata = json!({"requestedMode":query.mode.name(),"effectiveMode":"literal","semanticUsed":false,"reason":reason,"model":null,"eligibleRecords":eligible,"indexedRecords":0,"unindexedRecords":eligible,"partialRecords":0,"newlyIndexedRecords":0,"lexicalRanking":crate::lexical::RANKING,"minimumMatchedUnits":crate::lexical::MINIMUM_UNITS});
        self.response(query, hits, metadata)
    }
    fn rank(&self, hits: &mut [Hit], mode: Mode) {
        let recent = |a: &Hit, b: &Hit| {
            let ra = &self.records[a.ordinal];
            let rb = &self.records[b.ordinal];
            rb.value["updatedAt"]
                .as_str()
                .cmp(&ra.value["updatedAt"].as_str())
                .then_with(|| ra.id.cmp(&rb.id))
        };
        let meaning = |a: &Hit, b: &Hit| {
            b.similarity
                .unwrap_or(f32::NEG_INFINITY)
                .total_cmp(&a.similarity.unwrap_or(f32::NEG_INFINITY))
                .then_with(|| recent(a, b))
        };
        if mode == Mode::Semantic {
            hits.sort_unstable_by(|a, b| match (a.exact_identifier, b.exact_identifier) {
                (true, true) => recent(a, b),
                (false, false) => meaning(a, b),
                _ => b.exact_identifier.cmp(&a.exact_identifier),
            });
            return;
        }
        let words = |a: &Hit, b: &Hit| {
            let ra = &self.records[a.ordinal];
            let rb = &self.records[b.ordinal];
            let lexical = |r: &Record| {
                r.lexical
                    .as_ref()
                    .map_or((0, f32::NEG_INFINITY), |m| (m.words.len(), m.score))
            };
            let (la, lb) = (lexical(ra), lexical(rb));
            rb.phrase
                .cmp(&ra.phrase)
                .then_with(|| rb.focused.cmp(&ra.focused))
                .then_with(|| rb.literal.cmp(&ra.literal))
                .then_with(|| lb.0.cmp(&la.0))
                .then_with(|| lb.1.total_cmp(&la.1))
                .then_with(|| recent(a, b))
        };
        hits.sort_unstable_by(words);
        if mode == Mode::Literal {
            return;
        }
        // Rank the complete eligible lists before pagination. A one-sided hit
        // contributes only to the list it actually qualified for.
        let mut scores = vec![0.0_f64; self.records.len()];
        let mut accumulate = |hit: &Hit, rank: usize, weight: usize| {
            scores[hit.ordinal] += weight as f64 / (RRF_K + rank + 1) as f64;
        };
        for (rank, hit) in hits
            .iter()
            .filter(|h| self.records[h.ordinal].literal)
            .enumerate()
        {
            accumulate(hit, rank, WORD_WEIGHT);
        }
        hits.sort_unstable_by(meaning);
        // The encoder can produce identical scores for different inputs,
        // especially outside its vocabulary. Give ties the same contribution.
        let mut previous = None;
        let mut rank = 0;
        for (index, hit) in hits.iter().filter(|h| h.similarity.is_some()).enumerate() {
            if hit.similarity != previous {
                rank = index;
                previous = hit.similarity;
            }
            accumulate(hit, rank, 1);
        }
        hits.sort_unstable_by(|a, b| {
            // Exact lookups keep the literal order even on a partially indexed
            // store. Capture relies on a contiguous prefix of phrase hits.
            if self.records[a.ordinal].phrase || self.records[b.ordinal].phrase {
                return words(a, b);
            }
            scores[b.ordinal]
                .total_cmp(&scores[a.ordinal])
                .then_with(|| words(a, b))
        });
    }
    fn response(mut self, query: &Query, mut hits: Vec<Hit>, mut metadata: Value) -> Result<Value> {
        let mode = if metadata["effectiveMode"] == "literal" {
            Mode::Literal
        } else {
            query.mode
        };
        let words = mode != Mode::Semantic;
        metadata["stages"] = match mode {
            Mode::Literal => json!(["words"]),
            Mode::Semantic => {
                metadata["lexicalRanking"] = Value::Null;
                metadata["minimumMatchedUnits"] = Value::Null;
                if query.is_identifier() {
                    json!(["meaning", "identifier"])
                } else {
                    json!(["meaning"])
                }
            }
            Mode::Hybrid => {
                metadata["fusion"] =
                    json!({"method":"rrf","k":RRF_K,"wordWeight":WORD_WEIGHT,"meaningWeight":1});
                // For a single code-like lookup, require at least the usual
                // word match. Semantic alternatives depend on the profile.
                if query.is_identifier() {
                    metadata["identifierRequiresText"] = json!(true);
                }
                json!(["words", "meaning"])
            }
        };
        if let Some(reranking) = metadata.get("reranking") {
            // Old offsets refer to the unmodified ranking even when the
            // model, coverage and corpus are unchanged.
            self.fingerprint.push_str(&reranking.to_string());
            metadata["stages"]
                .as_array_mut()
                .unwrap()
                .push(json!("rerank"));
        }
        let multilingual = metadata.get("evidencePolicy").is_some();
        if multilingual {
            self.fingerprint.push_str(evidence::MULTILINGUAL);
        }
        if let Some(plan) = &query.plan {
            plan.arrange(&mut self, &mut hits);
            self.base["plan"]["kind"] = json!(query.kind);
            self.base["plan"]["filters"] = query.filters.describe();
        }
        // Pages are offsets into one ranking; the stamp changes with records, grant,
        // index coverage and effective mode, and an outdated cursor is refused.
        let mut binding = crate::pagination::binding(&json!([
            self.base["workspace"]["generation"],
            self.access_binding,
            query.text,
            query.kind,
            query.filters.describe(),
            query.updated_since,
            query.updated_before,
            query.mode.name()
        ]));
        if let Some(plan) = &query.plan {
            binding = crate::pagination::binding(&json!(["mother_query-v1", binding, plan]));
        }
        let stamp = crate::contracts::hash(&format!(
            "{}|{}|{}|{}|{}|{}",
            self.fingerprint,
            metadata["effectiveMode"],
            metadata["indexedRecords"],
            metadata["partialRecords"],
            crate::lexical::RANKING,
            metadata
                .get("identifierPolicy")
                .unwrap_or(&metadata["fusion"])
        ))[..32]
            .to_owned();
        let start = crate::pagination::search_offset(&query.args, &binding, &stamp)?;
        let total = hits.len();
        let preview = query.view.preview_chars;
        let asks_when = query.mode == Mode::Hybrid && time_question(&query.text);
        let records = hits
            .into_iter()
            .skip(start)
            .take(query.limit)
            .map(|h| {
                let r = &self.records[h.ordinal];
                let mut p = h.preview(r, preview, words, query.plan.as_ref());
                if h.exact_identifier {
                    p["recallReason"]["exactIdentifier"] = json!(true);
                }
                if query.mode == Mode::Hybrid
                    && let Some(reason) = r.lead_only(&query.text, asks_when, multilingual, h.span)
                {
                    let clue = match reason {
                        "meaning_only" | "name_only" => {
                            evidence::corroboration(r, &query.text, h.span, multilingual).or_else(
                                || {
                                    multilingual
                                        .then(|| claims::corroborate(r, &query.text))
                                        .flatten()
                                },
                            )
                        }
                        "missing_name"
                            if multilingual
                                && !r.lexical.as_ref().is_some_and(|m| m.missing_name) =>
                        {
                            claims::corroborate(r, &query.text)
                        }
                        _ => None,
                    };
                    if let Some(clue) = clue {
                        p["recallReason"]["corroboration"] = clue;
                    } else {
                        p["leadOnly"] = json!(reason);
                    }
                }
                p
            })
            .collect::<Vec<_>>();
        let end = (start + records.len()).min(total);
        if query.mode == Mode::Hybrid {
            metadata["answerEvidence"] = page_evidence(&records);
        }
        let omitted = total - records.len();
        let has_more = end < total;
        self.base["pagination"] = json!({"order":"ranked","matchingRecords":total,"offset":start,
            "returnedRecords":records.len(),"remainingAfterPage":total-end,"hasMore":has_more,
            "nextCursor":crate::pagination::search_cursor(&binding,&stamp,end),
            "consistency":"ranking_snapshot"});
        self.base["records"] = json!(records);
        self.base["omitted"] = json!(omitted);
        self.base["search"] = metadata;
        self.base["search"]["updatedSince"] = json!(query.updated_since);
        self.base["search"]["updatedBefore"] = json!(query.updated_before);
        if self.base["access"]["mode"] == "shared" {
            self.base["search"]["scope"] = json!("granted_records");
        }
        Ok(self.base)
    }
}
impl Record {
    // Similarity can be very high for a shared subject alone. Never let it
    // override a missing subject or turn a name into support for a detail.
    fn lead_only(
        &self,
        question: &str,
        asks_when: bool,
        multilingual: bool,
        span: Option<(usize, usize)>,
    ) -> Option<&'static str> {
        if !self.phrase && self.alias.is_none() {
            if let Some(reason) = evidence::incomplete_match(self, question, multilingual) {
                return Some(reason);
            }
            if multilingual && attribute::unsupported(self, question, span) {
                return Some("missing_attribute");
            }
            match &self.lexical {
                None => return Some("meaning_only"),
                Some(m) if m.possible_name_only => return Some("name_only"),
                Some(m) if m.missing_name => return Some("missing_name"),
                Some(_) => {}
            }
        }
        // Don't use the record's update time or a selection's capture timestamp
        // as the event date. A time clue alone never promotes a weak match.
        (asks_when
            && !time_clue(self.value["title"].as_str().unwrap_or_default())
            && !time_clue(&crate::capture::search_content(
                self.value["content"].as_str().unwrap_or_default(),
            )))
        .then_some("missing_time")
    }
}

// A narrow check for direct English timing questions. Multi-part questions
// can legitimately need a separate record for the other part.
fn time_question(text: &str) -> bool {
    let text = text.to_lowercase();
    [
        "when ",
        "what time ",
        "what date ",
        "which day ",
        "what day ",
    ]
    .iter()
    .any(|prefix| text.starts_with(prefix))
        && !text.contains(" and ")
}

fn time_clue(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.as_bytes().windows(3).any(|w| {
        w[0].is_ascii_digit() && matches!(w[1], b':' | b'/' | b'-') && w[2].is_ascii_digit()
    }) || lower.split(|c: char| !c.is_alphanumeric()).any(|word| {
        matches!(
            word,
            "monday"
                | "tuesday"
                | "wednesday"
                | "thursday"
                | "friday"
                | "saturday"
                | "sunday"
                | "january"
                | "february"
                | "march"
                | "april"
                | "may"
                | "june"
                | "july"
                | "august"
                | "september"
                | "october"
                | "november"
                | "december"
                | "today"
                | "tomorrow"
                | "yesterday"
                | "tonight"
                | "morning"
                | "afternoon"
                | "evening"
                | "noon"
                | "midnight"
                | "week"
                | "month"
                | "year"
                | "weekend"
        ) || matches!(word.parse::<u16>(), Ok(1000..=2999))
            || word
                .strip_suffix("am")
                .or_else(|| word.strip_suffix("pm"))
                .is_some_and(|hour| matches!(hour.parse::<u8>(), Ok(1..=12)))
    })
}

/// Hybrid sources to verify on this page. Recompute after MCP byte limits
/// shorten a page so omitted or inaccessible IDs cannot travel in the header.
pub fn page_evidence(records: &[Value]) -> Value {
    let ids: Vec<_> = records
        .iter()
        .filter(|r| r.get("leadOnly").is_none())
        .map(|r| &r["id"])
        .collect();
    let abstained_at = ids.is_empty().then_some(if records.is_empty() {
        "retrieval"
    } else {
        "evidence_check"
    });
    json!({"ids":ids, "abstainedAt":abstained_at})
}

// A short matched sentence may depend on its neighbour. Include whole adjacent
// sentences only when the resulting navigation excerpt still fits its UTF-16 budget.
fn context_span(text: &str, start: usize, end: usize) -> (usize, usize) {
    // A run of terminators (".\n", "?!", "...") ends one sentence. A segment
    // without any word would otherwise stand in for the neighbouring sentence.
    let mut boundaries = vec![0];
    let mut close = |at: usize| {
        let last = boundaries.len() - 1;
        if text[boundaries[last]..at]
            .chars()
            .any(char::is_alphanumeric)
        {
            boundaries.push(at);
        } else if last > 0 {
            boundaries[last] = at;
        }
    };
    for (i, c) in text.char_indices() {
        if matches!(c, '.' | '!' | '?' | '\n' | '\r' | '。' | '！' | '？') {
            close(i + c.len_utf8());
        }
    }
    close(text.len());
    if boundaries.last().copied() != Some(text.len()) {
        boundaries.push(text.len());
    }
    let first = boundaries
        .partition_point(|b| *b <= start)
        .saturating_sub(1);
    let last = boundaries
        .partition_point(|b| *b < end)
        .min(boundaries.len() - 1);
    let proposed_start = boundaries[first.saturating_sub(1)];
    let expanded_start = if text[proposed_start..end].encode_utf16().count() <= 400 {
        proposed_start
    } else {
        start
    };
    let proposed_end = boundaries[(last + 1).min(boundaries.len() - 1)];
    let expanded_end = if text[expanded_start..proposed_end].encode_utf16().count() <= 400 {
        proposed_end
    } else {
        end
    };
    let span = &text[expanded_start..expanded_end];
    let trimmed = span.trim();
    let offset = span.len() - span.trim_start().len();
    (
        expanded_start + offset,
        expanded_start + offset + trimmed.len(),
    )
}
#[derive(Debug, Clone, Copy)]
struct Hit {
    ordinal: usize,
    exact_identifier: bool,
    similarity: Option<f32>,
    span: Option<(usize, usize)>,
}
impl Hit {
    fn preview(
        &self,
        r: &Record,
        limit: usize,
        words: bool,
        plan: Option<&question::Plan>,
    ) -> Value {
        let v = &r.value;
        let raw = v["content"].as_str().unwrap_or_default();
        let selected = plan.and_then(|_| crate::capture::saved(raw));
        let projected = selected.is_some();
        let content = crate::capture::projection(raw, selected);
        let lexical = if !words || !r.literal {
            Value::Null
        } else if r.phrase {
            json!("query phrase")
        } else if let Some(name) = &r.alias {
            json!({"projectName":name})
        } else if let Some(m) = &r.lexical {
            json!({"queryWords":m.words})
        } else {
            json!("focused phrase")
        };
        let mut card = json!({
            "id":r.id,"kind":v["kind"],"title":v["title"],"status":v["status"],
            "revision":r.revision,"actor":v["actor"],"createdAt":v["createdAt"],"updatedAt":v["updatedAt"],
            "excerpt":crate::pagination::excerpt(&content,limit),"truncated":content.encode_utf16().count()>limit,
            "recallReason":{"lexical":lexical,"semantic":self.span.is_some()}
        });
        if words && !r.phrase && r.lexical.as_ref().is_some_and(|m| m.possible_name_only) {
            card["recallReason"]["possibleNameOnly"] = json!(true);
        }
        crate::tags::copy(v, &mut card);
        if let Some(basis) = v.get("basis") {
            card["basis"] = basis.clone();
        }
        if plan.is_some() {
            card["eventDate"] = v["eventDate"].clone();
            card["memorySpace"] = v["memorySpace"].clone();
            if let Some(period) = v.get("period") {
                card["period"] = period.clone();
            }
            card["recallReason"]["focused"] = json!(r.focused);
        }
        if let Some((embedding_start, embedding_end)) = self.span {
            // The encoder's byte offsets refer to the stored JSON. Never apply
            // them to projected conversation text or show the JSON as evidence.
            let (span, start, end, source) = if projected {
                (
                    content.as_ref(),
                    0,
                    content.len(),
                    "selected-conversation-preview",
                )
            } else {
                let (start, end) = context_span(&r.text, embedding_start, embedding_end);
                (&r.text[start..end], start, end, "title+newline+content")
            };
            let max = if plan.is_some() { limit.min(400) } else { 400 };
            card["match"] = json!({
                "text":crate::pagination::excerpt(span,max),"startByte":start,"endByte":end,
                "embeddingStartByte":embedding_start,"embeddingEndByte":embedding_end,
                "source":source,"similarity":self.similarity,
                "truncated":span.encode_utf16().count()>max
            });
            if projected {
                card["match"]["embeddingSource"] = json!("title+newline+content");
            }
        }
        card
    }
}
#[derive(Debug, Default)]
pub(crate) struct Progress {
    pub(crate) new_records: usize,
    pub(crate) new_passages: usize,
    pub(crate) capacity: bool,
}
pub(crate) fn semantic_response_validated(
    snapshot: Snapshot,
    query: &Query,
    cached: &HashMap<String, std::sync::Arc<Entry>>,
    query_vectors: &[Vec<f32>],
    progress: &Progress,
    profile: &EmbeddingProfile,
) -> Result<Value> {
    let mut hits = vec![];
    let mut eligible = 0;
    let mut indexed = 0;
    let mut partial = 0;
    let mut unembeddable = 0;
    let identifier = query.mode == Mode::Semantic && query.is_identifier();
    // A stand-alone code is an identity lookup. MiniLM's similarity threshold
    // for alternatives cannot be transferred to E5's much narrower score range.
    let exact_only = identifier && *profile == crate::embedding::e5_profile();
    for (ordinal, r) in snapshot
        .records
        .iter()
        .enumerate()
        .filter(|(_, r)| query.includes(r))
    {
        eligible += 1;
        let mut best = None;
        if let Some(e) = cached.get(&r.id) {
            if e.vectors.is_empty() {
                unembeddable += 1;
            } else {
                indexed += 1;
            }
            if e.partial {
                partial += 1;
            }
            for v in &e.vectors {
                for vector in query_vectors {
                    let score: f32 = v.values.iter().zip(vector).map(|(a, b)| a * b).sum();
                    if best.as_ref().is_none_or(|(s, _, _)| score > *s) {
                        best = Some((score, v.start, v.end));
                    }
                }
            }
        }
        let semantic = best.filter(|(score, _, _)| *score >= MIN_SIMILARITY);
        if semantic.is_some() || (query.mode == Mode::Hybrid && r.literal) {
            let exact_identifier = identifier && r.contains_identifier(&query.text);
            if identifier
                && !exact_identifier
                && (exact_only
                    || semantic.is_some_and(|(score, _, _)| score < IDENTIFIER_ALTERNATIVE_FLOOR))
            {
                continue;
            }
            hits.push(Hit {
                ordinal,
                exact_identifier,
                similarity: semantic.map(|(s, _, _)| s),
                span: semantic.map(|(_, start, end)| (start, end)),
            });
        }
    }
    // With no eligible records there is nothing left to index, so the empty
    // result below is complete rather than a fallback.
    if indexed == 0 && eligible > 0 {
        let reason = if progress.capacity {
            "index_capacity"
        } else if unembeddable > 0 {
            "unembeddable_records"
        } else {
            "index_incomplete"
        };
        let mut result = snapshot.literal_response(query, Some(reason))?;
        result["search"]["unembeddableRecords"] = json!(unembeddable);
        result["search"]["newlyIndexedRecords"] = json!(progress.new_records);
        return Ok(result);
    }
    let reason = if progress.capacity {
        Some("index_capacity")
    } else if indexed < eligible || partial > 0 {
        Some("index_incomplete")
    } else {
        None
    };
    let mut metadata = json!({"requestedMode":query.mode.name(),"effectiveMode":query.mode.name(),"semanticUsed":true,"reason":reason,"model":model_id(profile),"profile":profile.profile,"similarityFloor":0.35,"eligibleRecords":eligible,"indexedRecords":indexed,"unindexedRecords":eligible-indexed,"partialRecords":partial,"unembeddableRecords":unembeddable,"newlyIndexedRecords":progress.new_records,"newlyIndexedPassages":progress.new_passages,"lexicalRanking":crate::lexical::RANKING,"minimumMatchedUnits":crate::lexical::MINIMUM_UNITS});
    if identifier {
        metadata["identifierPolicy"] = if exact_only {
            json!({"exactMatchesFirst":true, "exactOrder":"updated_desc","exactOnly":true})
        } else {
            json!({"exactMatchesFirst":true, "exactOrder":"updated_desc",
                "alternativeSimilarityFloor":IDENTIFIER_ALTERNATIVE_FLOOR})
        };
    }
    if query.mode == Mode::Hybrid && query.is_identifier() {
        hits.retain(|hit| snapshot.records[hit.ordinal].literal);
    }
    snapshot.rank(&mut hits, query.mode);
    if *profile == crate::embedding::e5_profile() {
        if !query.is_identifier() {
            metadata["reranking"] = rerank::apply(&snapshot, query, &mut hits, cached);
        }
        if query.mode == Mode::Hybrid {
            metadata["evidencePolicy"] = json!(evidence::MULTILINGUAL);
        }
    }
    snapshot.response(query, hits, metadata)
}
#[cfg(test)]
mod tests;
