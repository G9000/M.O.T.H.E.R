//! Local semantic retrieval over authorized canonical records, with truthful literal fallback.
mod attribute;
pub(crate) const CITATION_POLICY: &str = "citation-audit-v1";
pub(crate) mod cache;
mod claims;
pub(crate) use claims::include_cross_language;
pub(crate) mod dialogue;
mod evidence;
pub(crate) mod question;
pub(crate) mod reader;
mod rerank;
pub(crate) mod terms;
mod translated;
pub(crate) mod working;
use crate::{
    contracts::{self, Kind},
    embedding::EmbeddingProfile,
    error::{Result, invalid},
};
use cache::Entry;
use serde_json::{Value, json};
use std::collections::HashMap;
const MIN_SIMILARITY: f32 = 0.35;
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
    pub(crate) audit_citations: bool,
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
                "includeArchived",
                "previewMaxChars",
                "maxResponseBytes",
            ],
        )?;
        if v.get("includeArchived")
            .is_some_and(|flag| !flag.is_boolean())
        {
            return Err(invalid("includeArchived must be a boolean."));
        }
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
            audit_citations: false,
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
        identifier(&self.text)
    }
    pub(crate) fn includes(&self, r: &Record) -> bool {
        self.includes_value(&r.value)
    }
    pub(crate) fn includes_value(&self, value: &Value) -> bool {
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
fn identifier(text: &str) -> bool {
    text.contains(['-', '_'])
        && text
            .split(['-', '_'])
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_alphanumeric()))
}

fn tokens(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric() && !matches!(c, '-' | '_'))
}

/// A navigation hit with no independent word match. Never use it as answer evidence.
#[derive(Debug)]
pub(crate) enum WordLead {
    Form(crate::lexical::Match),
    Fragment,
}

#[derive(Debug)]
pub(crate) struct Record {
    pub(crate) id: String,
    pub(crate) revision: u64,
    pub(crate) digest: std::sync::Arc<str>,
    pub(crate) text: String,
    pub(crate) value: Value,
    /// Qualifies by phrase, words, project alias or normalized question topics.
    pub(crate) literal: bool,
    /// Contains the whole query as text.
    pub(crate) phrase: bool,
    pub(crate) focused: bool,
    pub(crate) lexical: Option<crate::lexical::Match>,
    pub(crate) word_lead: Option<WordLead>,
    pub(crate) alias: Option<String>,
    pub(crate) support: Option<dialogue::Support>,
}
#[derive(Debug)]
pub(crate) struct Snapshot {
    pub(crate) access_binding: Value,
    pub(crate) records: Vec<Record>,
    pub(crate) base: Value,
    pub(crate) fingerprint: String,
}
impl Record {
    fn word_match(&self) -> Option<&crate::lexical::Match> {
        self.lexical.as_ref().or(match &self.word_lead {
            Some(WordLead::Form(m)) => Some(m),
            _ => None,
        })
    }

    fn matched_completion(&self) -> Option<&str> {
        let index = self.support.as_ref()?.completion()?;
        self.value["completed"].get(index)?.as_str()
    }

    fn contains_identifier(&self, code: &str) -> bool {
        let contains = |text: &str| tokens(text).any(|token| token.eq_ignore_ascii_case(code));
        contains(self.value["title"].as_str().unwrap_or_default())
            || contains(&crate::capture::search_content(
                self.matched_completion()
                    .or_else(|| self.value["content"].as_str())
                    .unwrap_or_default(),
            ))
    }
}
impl Snapshot {
    pub(crate) fn literal_response(self, query: &Query, reason: Option<&str>) -> Result<Value> {
        self.literal_with_reader(query, reason, None)
    }
    pub(crate) fn literal_with_reader(
        self,
        query: &Query,
        reason: Option<&str>,
        reader: Option<&reader::Reader>,
    ) -> Result<Value> {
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
                reader_step: None,
            })
            .collect();
        self.rank(&mut hits, Mode::Literal);
        let metadata = json!({"requestedMode":query.mode.name(),"effectiveMode":"literal","semanticUsed":false,"reason":reason,"model":null,"eligibleRecords":eligible,"indexedRecords":0,"unindexedRecords":eligible,"partialRecords":0,"newlyIndexedRecords":0,"lexicalRanking":crate::lexical::RANKING,"minimumMatchedUnits":crate::lexical::MINIMUM_UNITS});
        self.response(query, hits, metadata, reader)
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
                r.word_match()
                    .map_or((0, f32::NEG_INFINITY), |m| (m.words.len(), m.score))
            };
            let (la, lb) = (lexical(ra), lexical(rb));
            rb.phrase
                .cmp(&ra.phrase)
                .then_with(|| rb.focused.cmp(&ra.focused))
                .then_with(|| rb.literal.cmp(&ra.literal))
                .then_with(|| ra.word_lead.is_some().cmp(&rb.word_lead.is_some()))
                .then_with(|| lb.0.cmp(&la.0))
                .then_with(|| lb.1.total_cmp(&la.1))
                .then_with(|| recent(a, b))
        };
        hits.sort_unstable_by(words);
        if mode == Mode::Literal {
            return;
        }
        let mut scores = vec![0.0_f64; self.records.len()];
        let mut accumulate = |hit: &Hit, rank: usize, weight: usize| {
            scores[hit.ordinal] += weight as f64 / (RRF_K + rank + 1) as f64;
        };
        for (rank, hit) in hits
            .iter()
            .filter(|h| {
                let r = &self.records[h.ordinal];
                r.literal && r.word_lead.is_none()
            })
            .enumerate()
        {
            accumulate(hit, rank, WORD_WEIGHT);
        }
        hits.sort_unstable_by(meaning);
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
            if self.records[a.ordinal].phrase || self.records[b.ordinal].phrase {
                return words(a, b);
            }
            scores[b.ordinal]
                .total_cmp(&scores[a.ordinal])
                .then_with(|| words(a, b))
        });
    }
    fn response(
        mut self,
        query: &Query,
        mut hits: Vec<Hit>,
        mut metadata: Value,
        reader: Option<&reader::Reader>,
    ) -> Result<Value> {
        let mode = if metadata["effectiveMode"] == "literal" {
            Mode::Literal
        } else {
            query.mode
        };
        let words = mode != Mode::Semantic;
        let mut stages = match mode {
            Mode::Literal => vec!["words"],
            Mode::Semantic => {
                metadata["lexicalRanking"] = Value::Null;
                metadata["minimumMatchedUnits"] = Value::Null;
                if query.is_identifier() {
                    vec!["meaning", "identifier"]
                } else {
                    vec!["meaning"]
                }
            }
            Mode::Hybrid => {
                metadata["fusion"] =
                    json!({"method":"rrf","k":RRF_K,"wordWeight":WORD_WEIGHT,"meaningWeight":1});
                if query.is_identifier() {
                    metadata["identifierRequiresText"] = json!(true);
                }
                vec!["words", "meaning"]
            }
        };
        if let Some(reranking) = metadata.get("reranking") {
            self.fingerprint.push_str(&reranking.to_string());
            stages.push("rerank");
        }
        let multilingual = metadata.get("evidencePolicy").is_some();
        if query.mode == Mode::Hybrid {
            self.fingerprint.push_str("direct-properties-v9");
            self.fingerprint.push_str("translated-terms-v4");
            self.fingerprint.push_str("working-fields-v1");
        }
        if multilingual {
            self.fingerprint.push_str(evidence::MULTILINGUAL);
        }
        let asks_when =
            query.mode == Mode::Hybrid && time_question(dialogue::core_question(&query.text));
        let needs_claim = claims::requirement(query);
        let standalone = query.mode == Mode::Hybrid && query.is_identifier();
        let question_ranking = query.mode == Mode::Hybrid
            && (dialogue::question(&query.text)
                || hits.iter().any(|h| {
                    matches!(
                        self.records[h.ordinal].support,
                        Some(dialogue::Support::Claim(_))
                    )
                }));
        // A missing optional model must not introduce a ranking pass or
        // change a cursor for an ordinary keyword query.
        let compact = reader.filter(|r| r.is_compact());
        let reader = reader.filter(|r| !r.is_compact()).filter(|r| {
            if question_ranking || r.available() {
                return true;
            }
            metadata["reader"] = r.summary("unavailable", 0);
            false
        });
        let mut screened = HashMap::new();
        let mut codes = Vec::new();
        if standalone {
            for h in &mut hits {
                let r = &self.records[h.ordinal];
                h.exact_identifier = r.phrase && r.contains_identifier(&query.text);
            }
            hits.sort_by_key(|h| !h.exact_identifier);
            self.fingerprint.push_str("exact-code-evidence-v1");
            metadata["identifierPolicy"] =
                json!({"exactMatchesFirst":true,"exactEvidenceOnly":true});
        } else if question_ranking || reader.is_some() {
            codes.extend(tokens(&query.text).filter(|s| {
                identifier(s)
                    && s.bytes().any(|b| b.is_ascii_digit())
                    && s.bytes().any(|b| b.is_ascii_alphabetic())
            }));
            hits.sort_by_key(|h| {
                let r = &self.records[h.ordinal];
                (
                    !r.phrase,
                    !r.support.as_ref().is_some_and(dialogue::Support::answered),
                )
            });
            let assess = |records: &[Record], hit: &Hit| {
                let verdict = records[hit.ordinal].screen(
                    &query.text,
                    &codes,
                    asks_when,
                    needs_claim,
                    multilingual,
                    hit.span,
                );
                (hit.ordinal, verdict)
            };
            screened.extend(hits.iter().take(20).map(|h| assess(&self.records, h)));
            if let Some(reader) = reader
                && !screened.values().any(std::result::Result::is_ok)
            {
                let previous = hits.len();
                reader.prepare(&mut self, query, &mut hits);
                screened.extend(
                    hits.iter()
                        .take(20)
                        .skip(previous)
                        .map(|h| assess(&self.records, h)),
                );
            }
            // If the entire first window consists of leads, inspect one more
            // bounded window. Keep the optional reader's own budget unchanged.
            let mut count = hits.len().min(20);
            if reader.is_none() && screened.values().all(std::result::Result::is_err) {
                let end = hits.len().min(40);
                screened.extend(hits[count..end].iter().map(|h| assess(&self.records, h)));
                count = end;
            }
            let head = &mut hits[..count];
            stages.push("question");
            if let Some(reader) = reader {
                let status = reader.screen(query, &self.records, head, &mut screened);
                self.fingerprint.push_str(&status.to_string());
                for h in head.iter() {
                    self.fingerprint.push_str(&self.records[h.ordinal].id);
                    if let Some(i) = h.reader_step {
                        self.fingerprint.push_str(&format!("|reader-step:{i}|"));
                    }
                    if let Some(Ok(Some(proof))) = screened.get(&h.ordinal) {
                        self.fingerprint.push_str(&proof.to_string());
                    }
                }
                metadata["reader"] = status;
                stages.push("reader");
            }
            head.sort_by_key(|h| {
                !self.records[h.ordinal].phrase
                    && screened
                        .get(&h.ordinal)
                        .is_some_and(std::result::Result::is_err)
            });
            evidence::prefer_specific(&query.text, &self.records, head, &screened);
            metadata["questionRanking"] = json!({"method":"supported-first-v2","candidates":count});
            self.fingerprint.push_str("supported-first-v2");
        }
        if let Some(plan) = &query.plan {
            plan.arrange(&mut self, &mut hits);
            self.base["plan"]["kind"] = json!(query.kind);
            self.base["plan"]["filters"] = query.filters.describe();
        }
        // The compact reader sees only the final ordered candidates. Its
        // verdict may change evidence and the cursor, never membership or rank.
        if let Some(reader) = compact.filter(|_| question_ranking) {
            let status = reader.screen(query, &self.records, &mut hits, &mut screened);
            self.fingerprint.push_str(&status.to_string());
            for h in hits.iter().take(reader::MAX_RECORDS) {
                if let Some(Ok(Some(proof))) = screened.get(&h.ordinal) {
                    self.fingerprint.push_str(&self.records[h.ordinal].id);
                    self.fingerprint.push_str(&proof.to_string());
                }
            }
            metadata["reader"] = status;
            stages.push("reader");
        }
        // Evaluate only ordinary positive verdicts, after every ranking stage.
        // The same authorized window anchors the check on every cursor page.
        let audit = if query.audit_citations && question_ranking && !standalone {
            attribute::Audit::new(query, &hits, &self.records, &screened)
        } else {
            None
        };
        if audit.is_some() {
            self.fingerprint.push_str(CITATION_POLICY);
            metadata["citationPolicy"] = json!(CITATION_POLICY);
            stages.push("citation_audit");
        }
        metadata["stages"] = stages.into();
        let mut binding = crate::pagination::binding(&json!([
            self.base["workspace"]["generation"],
            self.access_binding,
            query.text,
            query.kind,
            query.filters.describe(),
            query.updated_since,
            query.updated_before,
            query.mode.name(),
            query.args["includeArchived"] == true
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
        let parts = std::cell::OnceCell::new();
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
                if standalone && !h.exact_identifier {
                    p["leadOnly"] = json!("missing_identifier");
                } else if query.mode == Mode::Hybrid {
                    match screened.remove(&h.ordinal).unwrap_or_else(|| {
                        r.screen(
                            &query.text,
                            &codes,
                            asks_when,
                            needs_claim,
                            multilingual,
                            h.span,
                        )
                    }) {
                        Ok(Some(clue)) => p["recallReason"]["corroboration"] = clue,
                        Err(reason) => p["leadOnly"] = json!(reason),
                        Ok(None) => {
                            if let Some(reason) = audit.as_ref().and_then(|a| a.reject(r)) {
                                p["leadOnly"] = json!(reason);
                            }
                        }
                    }
                    let spans = if p.get("leadOnly").is_none() {
                        if let Some(warning) =
                            attribute::caution(r, dialogue::core_question(&query.text))
                        {
                            p["recallReason"]["caution"] = json!(warning);
                        }
                        parts
                            .get_or_init(|| claims::Parts::resolve(query, &self.records))
                            .as_ref()
                            .and_then(|parts| parts.annotate(h.ordinal, &mut p["recallReason"]))
                    } else {
                        None
                    };
                    r.preview_passage(&mut p, preview, spans);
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
fn preview_parts(card: &mut Value, body: &str, spans: &[std::ops::Range<usize>; 2], limit: usize) {
    let prefix = card["excerpt"].as_str().unwrap_or_default().len();
    let late = spans.each_ref().map(|span| {
        if span.end <= prefix {
            ""
        } else {
            body.get(span.clone()).unwrap_or_default()
        }
    });
    let mut remaining = limit.min(400);
    // Reserve half for the second quote and reuse any space it cannot fill.
    let reserve = late[1].encode_utf16().take(remaining / 2).count();
    let mut quotes = Vec::new();
    for (i, text) in late.into_iter().enumerate() {
        let budget = if i == 0 {
            remaining - reserve
        } else {
            remaining
        };
        let quote = crate::pagination::excerpt(text, budget);
        if !quote.is_empty() {
            remaining -= quote.encode_utf16().count();
            quotes.push(json!({"source":"content","questionPart":i + 1,
                "startByte":spans[i].start,"endByte":spans[i].end,
                "text":quote,"truncated":quote.len() < text.len()}));
        }
    }
    if !quotes.is_empty() {
        card["passages"] = Value::Array(quotes);
    }
}

impl Record {
    /// A quoted sentence has its own original field, independent of the
    /// embedding match. Keep the summary and its truncation marker intact.
    fn preview_passage(
        &self,
        card: &mut Value,
        limit: usize,
        spans: Option<[std::ops::Range<usize>; 2]>,
    ) {
        if limit == 0 {
            return;
        }
        let reason = &card["recallReason"];
        let proof = &reason["corroboration"];
        let (source, field, index) = if proof["source"] == "content" {
            let Some(body) = self.value["content"].as_str() else {
                return;
            };
            if body.trim_start().starts_with(['{', '[']) {
                return;
            }
            if let Some(parts) = spans {
                preview_parts(card, body, &parts, limit);
                return;
            }
            ("content", body, None)
        } else {
            if self.value["kind"] != "checkpoint"
                || (!proof.is_null() && proof["source"] != "completed")
            {
                return;
            }
            let index = if proof.is_null() {
                reason["lexical"]["completedIndex"]
                    .as_u64()
                    .or_else(|| reason["readerStep"].as_u64())
            } else {
                proof["completedIndex"].as_u64()
            };
            let Some(i) = index.and_then(|i| usize::try_from(i).ok()) else {
                return;
            };
            let Some(step) = self.value["completed"].get(i).and_then(Value::as_str) else {
                return;
            };
            ("completed", step, Some(i))
        };
        let (start, end) = if proof.is_null() {
            (0, field.len())
        } else {
            let (Some(start), Some(end)) = (proof["startByte"].as_u64(), proof["endByte"].as_u64())
            else {
                return;
            };
            (start as usize, end as usize)
        };
        if index.is_none() && end <= card["excerpt"].as_str().unwrap_or_default().len() {
            return;
        }
        let Some(text) = field.get(start..end) else {
            return;
        };
        let max = limit.min(400);
        card["passage"] = json!({"source":source,
            "startByte":start,"endByte":end,"text":crate::pagination::excerpt(text,max),
            "truncated":text.encode_utf16().count()>max});
        if let Some(i) = index {
            card["passage"]["completedIndex"] = json!(i);
        }
    }
    fn screen(
        &self,
        question: &str,
        codes: &[&str],
        asks_when: bool,
        needs_claim: claims::Requirement,
        multilingual: bool,
        span: Option<(usize, usize)>,
    ) -> std::result::Result<Option<Value>, &'static str> {
        if !codes.iter().all(|code| self.contains_identifier(code)) {
            return Err("missing_identifier");
        }
        if matches!(self.support, Some(dialogue::Support::Work { .. })) {
            return Err("working_context");
        }
        if matches!(self.support, Some(dialogue::Support::Step { .. })) {
            return Err("completed_terms");
        }
        if matches!(self.support, Some(dialogue::Support::Subject(_))) {
            return Err("name_only");
        }
        if self.support.is_none()
            && let Some(lead) = &self.word_lead
        {
            return Err(match lead {
                WordLead::Form(_) => "word_form",
                WordLead::Fragment => "fragment_only",
            });
        }
        let span = span.filter(|&(_, end)| end <= working::summary_end(&self.value));
        if let Some(dialogue::Support::Claim(account)) = &self.support {
            return account.citation().map(Some);
        }
        if matches!(
            self.support,
            Some(dialogue::Support::Translated {
                missing_name: true,
                ..
            })
        ) {
            return Err("missing_name");
        }
        let translated = matches!(self.support, Some(dialogue::Support::Translated { .. }));
        if translated && span.is_none() {
            return Err("translated_terms");
        }
        if matches!(
            self.support,
            Some(dialogue::Support::Related {
                question_only: true,
                ..
            })
        ) || self.phrase
            && self.matched_completion().is_none()
            && question.ends_with(dialogue::QUESTION_MARKS)
            && self.value["content"].as_str().is_some_and(|raw| {
                crate::capture::search_content(raw).trim().to_lowercase() == question.to_lowercase()
            })
        {
            return Err("question_only");
        }
        let question = dialogue::core_question(question);
        if needs_claim.applies(self) || attribute::missing_value(self, question) {
            return Err("missing_attribute");
        }
        let Some(reason) = self.lead_only(question, asks_when, multilingual, span) else {
            return Ok(None);
        };
        let clue = match reason {
            "meaning_only" | "name_only" => {
                evidence::corroboration(self, question, span, multilingual).or_else(|| {
                    multilingual
                        .then(|| claims::corroborate(self, question))
                        .flatten()
                })
            }
            "missing_name"
                if multilingual && !self.lexical.as_ref().is_some_and(|m| m.missing_name) =>
            {
                claims::corroborate(self, question)
            }
            _ => None,
        };
        clue.map(Some)
            .ok_or(if translated && reason == "meaning_only" {
                "translated_terms"
            } else {
                reason
            })
    }

    fn lead_only(
        &self,
        question: &str,
        asks_when: bool,
        multilingual: bool,
        span: Option<(usize, usize)>,
    ) -> Option<&'static str> {
        if (!self.phrase && self.alias.is_none()) || self.matched_completion().is_some() {
            if let Some(reason) = evidence::incomplete_match(self, question) {
                return Some(reason);
            }
            if attribute::unsupported(self, question, span, multilingual) {
                return Some("missing_attribute");
            }
            if !matches!(self.support, Some(dialogue::Support::Related { .. })) {
                match &self.lexical {
                    None => return Some("meaning_only"),
                    Some(m) if m.possible_name_only => return Some("name_only"),
                    Some(m) if m.missing_name => return Some("missing_name"),
                    Some(_) => {}
                }
                match &self.support {
                    Some(dialogue::Support::MissingSubject) => return Some("missing_name"),
                    Some(dialogue::Support::MissingTopic) => return Some("missing_topic"),
                    _ => {}
                }
            }
        }
        (asks_when
            && !time_clue(self.value["title"].as_str().unwrap_or_default())
            && !time_clue(&crate::capture::search_content(
                self.matched_completion()
                    .or_else(|| self.value["content"].as_str())
                    .unwrap_or_default(),
            )))
        .then_some("missing_time")
    }
}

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
    let text = without_source_credit(text);
    if let Some((story, details)) = text
        .rsplit_once("\n\n## Details\n")
        .or_else(|| text.rsplit_once("\r\n\r\n## Details\r\n"))
    {
        return has_time(story)
            || details
                .lines()
                .filter(|line| !line.starts_with("- Source:") && !line.starts_with("- Time zone:"))
                .any(has_time);
    }
    has_time(text)
}

fn without_source_credit(text: &str) -> &str {
    let Some(credit) = text.strip_prefix("Source: ") else {
        return text;
    };
    let (first, rest) = credit.split_once('\n').unwrap_or((credit, ""));
    if let Some((source, story)) = first.split_once(". ") {
        // Historic inline credits ended with an Area/Location time zone.
        if let Some((_, zone)) = source.rsplit_once(", ")
            && let Some((area, city)) = zone.split_once('/')
            && matches!(
                area,
                "Africa"
                    | "America"
                    | "Antarctica"
                    | "Arctic"
                    | "Asia"
                    | "Atlantic"
                    | "Australia"
                    | "Europe"
                    | "Indian"
                    | "Pacific"
                    | "Etc"
            )
            && !city.is_empty()
            && city
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'/' | b'+' | b'-'))
        {
            return &credit[first.len() - story.len()..];
        }
        return text;
    }
    rest
}

fn has_time(text: &str) -> bool {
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

fn context_span(text: &str, start: usize, end: usize) -> (usize, usize) {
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
    reader_step: Option<usize>,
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
        } else if r.phrase && r.matched_completion().is_none() {
            json!("query phrase")
        } else if let Some(name) = &r.alias {
            json!({"projectName":name})
        } else if let Some(reason) = r.support.as_ref().and_then(dialogue::Support::reason) {
            reason
        } else if let Some(m) = r.word_match() {
            json!({"queryWords":m.words})
        } else if matches!(r.word_lead, Some(WordLead::Fragment)) {
            json!("query fragment")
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
        if let Some(lifecycle) = v.get("lifecycle") {
            card["lifecycle"] = lifecycle.clone();
        }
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
        if let Some(index) = self.reader_step {
            card["recallReason"]["readerStep"] = json!(index);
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
            } else if let Some((index, _, note)) =
                working::step_ranges(v).find(|(_, start, note)| {
                    *start <= embedding_start && embedding_end <= *start + note.len()
                })
            {
                card["recallReason"]["completedIndex"] = json!(index);
                (note, 0, note.len(), "completed")
            } else {
                let boundary = working::summary_end(v);
                let (text, source) = if embedding_end <= boundary {
                    (
                        r.text.get(..boundary).unwrap_or(&r.text),
                        "title+newline+content",
                    )
                } else {
                    (r.text.as_str(), "title+newline+content+completed")
                };
                let (start, end) = context_span(text, embedding_start, embedding_end);
                (&text[start..end], start, end, source)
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
            } else if r.text.len() > working::summary_end(v) {
                card["match"]["embeddingSource"] = json!("title+newline+content+completed");
                if source == "completed" {
                    card["match"]["completedIndex"] =
                        card["recallReason"]["completedIndex"].clone();
                }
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
    reader: Option<&reader::Reader>,
) -> Result<Value> {
    let mut hits = vec![];
    let mut eligible = 0;
    let mut indexed = 0;
    let mut partial = 0;
    let mut unembeddable = 0;
    let identifier = query.mode == Mode::Semantic && query.is_identifier();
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
            let exact_identifier = identifier && r.phrase && r.contains_identifier(&query.text);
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
                reader_step: None,
            });
        }
    }
    if indexed == 0 && eligible > 0 {
        let reason = if progress.capacity {
            "index_capacity"
        } else if unembeddable > 0 {
            "unembeddable_records"
        } else {
            "index_incomplete"
        };
        let mut result = snapshot.literal_with_reader(query, Some(reason), reader)?;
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
    snapshot.response(query, hits, metadata, reader)
}
#[cfg(test)]
mod tests;
