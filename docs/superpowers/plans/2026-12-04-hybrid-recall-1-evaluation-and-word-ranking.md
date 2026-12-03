# Hybrid Recall Plan 1: Evaluation v2 and Word Ranking

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make `mother_search_context` find memories from natural-language questions with no model installed, and prove it on a larger evaluation set written before any tuning.

**Architecture:** A new pure module, `src/lexical.rs`, turns text into terms, scores records with BM25 and applies a qualification floor. `src/garden/compat_search.rs` builds those scores into the snapshot it already loads for every search, and `src/search.rs` sorts by them. `mother_get_context` reuses the same matcher as a filter. The evaluation example gains a version 2 dataset, an opt-in real-model lane and a scale lane.

**Tech Stack:** Rust 2024, redb, serde_json, the existing `examples/memory_eval` harness. No new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-04-hybrid-recall-design.md` (sections 1, 2, 9 and 10). This is the first of six plans. Later plans cover service readiness, model profiles and install, the Qwen3 loader, GPU devices, and fusion with the reranker. Each is written after the measurements it depends on exist.

## Global Constraints

- Tool input schemas in `contracts/mcp-tools.json` do not change. Modes keep the names `literal`, `hybrid` and `semantic`.
- No new crates. `Cargo.toml` and `Cargo.lock` are untouched by this plan.
- `cargo fmt --all -- --check`, `cargo test --locked`, `cargo build --release --locked` and `cargo clippy --locked --all-targets --all-features -- -D warnings` pass at the end of every task.
- Tests use synthetic data in owned temporary directories and never load a real model. `cargo test --locked` never touches the network.
- A record containing the whole query as a phrase ranks ahead of every other record.
- For a query of two or more distinctive units, a record must match at least two of them, or the exact phrase. A one-unit query needs that unit.
- Ranking statistics are computed only from records the caller can read.
- A hard gate (`safety` or `contract`) that passed before a task and fails after it is a defect in the ranking code. Stop and report it; never change the gold or loosen the assertion. The new rules were checked against the 29 version 1 search cases with a throwaway script: none of them gains a forbidden or excess result.
- Constants are tuned on the `dev` split only. The `holdout` split is run once, in Task 7. Gold answers are never edited to make a case pass.
- Targets (reported, not gates): no-model Recall@5 on answerable same-language cases at least 0.85; every no-evidence case returns nothing; p95 search at 10,000 records at most 250 ms.
- `README.md` is not edited. The files under `evals/memory-v1/` are archival and are not edited.
- Work happens on branch `feat/hybrid-recall-word-ranking`. Commits are local; nothing is pushed and no pull request is opened without the owner asking.
- No command in this plan opens the default data directory. Never run `cargo garden`, `mother garden open` or an owner service outside a temporary root.

## Review Focus

Inputs the spec implies but does not spell out. Each has a test in the task named.

1. **A query of only stop words or punctuation** (`the`, `?`, `什么`). Expected: no error, and only records containing that exact text are returned (so `the` still finds `weather`), never every record. (Task 4, Task 5)
2. **An identifier with punctuation** (`glass-orchid`, `noise_budget`, a UUID). Expected: the record containing it ranks first even when others share both of its words. (Task 5)
3. **Non-ASCII letter case** (`ÉCOLE` against `école`). Expected: it matches. Full-width Latin letters are not folded; that limit is documented. (Task 4)
4. **Hidden records and ranking statistics.** Expected: adding a record a shared client cannot read does not change that client's results or their order. (Task 5)
5. **Thai and Korean.** Expected: a question sharing two words, or two separate groups of characters, with a record finds it, and a question sharing only a name does not. (Task 4)

## File Structure

| File | Responsibility |
| --- | --- |
| `evals/memory-v2/corpus.json`, `cases.json` | New. The version 2 dataset. |
| `evals/memory-v2/*.json` reports | New. Recorded baselines and results. |
| `examples/memory_eval/dataset.rs` | Modify. Load and validate version 2. |
| `examples/memory_eval/fixture.rs` | Modify. Optional real-model directory. |
| `examples/memory_eval/scale.rs` | New. Latency at a given record count. |
| `examples/memory_eval/mod.rs`, `examples/memory_eval.rs` | Modify. Lanes and CLI flags. |
| `tests/memory_eval.rs` | Modify. Dataset composition and lane tests. |
| `src/lexical.rs` | New. Terms, units, phrase test, BM25, floor. No I/O. |
| `src/lib.rs` | Modify. `pub(crate) mod lexical;` |
| `src/search.rs` | Modify. `Record` fields, sort order, `recallReason`, metadata, cursor stamp. |
| `src/garden/compat_search.rs` | Modify. Build lexical matches in `capture_in`. |
| `src/garden/compat.rs` | Modify. Context query filter at lines 1685–1700 and reason at 1782–1787. |
| `src/capture/submission.rs` | Modify. Exact-title check at lines 300–321. |
| `tests/garden_compat_search.rs`, `tests/context_retrieval.rs` | Modify. Behaviour tests. |
| `docs/memory-evaluation.md`, `docs/semantic-search.md`, `docs/context-retrieval.md`, `docs/validation.md`, `docs/CHANGELOG.md` | Modify. |

## Before You Start

- [ ] Confirm `git status` shows the five bug fixes and the spec uncommitted on `fix/stale-live-garden-and-dev-alias`. With the owner's go-ahead, commit them there as two commits: `fix: stale live Garden address, tied-cursor paging, read codes over IPC, dev alias, persona error` and `docs: hybrid recall design and first plan` (the spec and this plan file).
- [ ] Create `feat/hybrid-recall-word-ranking` from that branch.

---

### Task 1: Evaluation dataset version 2

**Files:**
- Create: `evals/memory-v2/corpus.json`, `evals/memory-v2/cases.json`
- Modify: `examples/memory_eval/dataset.rs:5-6` (paths), `:118-121` (version check)
- Test: `tests/memory_eval.rs`

**Interfaces:**
- Produces: `dataset::load()` returns the version 2 corpus and suite. `Corpus.version == 2`, `Suite.version == 2`, `Suite.k == 5`. Case and seed shapes are unchanged.

Authoring rules, which the composition test below enforces where it can:

- Carry over all 19 version 1 seeds and all 41 version 1 cases unchanged, including the 10 graph cases.
- Add fictional scenarios until the minimums in the test are met. Every person, place and code is invented. No real names, no text from any conversation.
- Languages: `en`, `zh`, `ja`, `es`, `ko`, and `mixed` (two languages in one query).
- New category `no_evidence_shared_name`: the query names an entity that exists in the corpus and asks for a fact the corpus does not hold. It sets `expectEmpty: true`.
- New category `long_record`: the scenario name starts with `long_`, the seed's content is at least 3,000 characters, and the answer sentence starts after character 1,500.
- Every translation of one scenario stays in one split. At least 40% of scenarios are `holdout`.
- New cases keep the default `quality` gate. Only the carried-over cases have `safety` or `contract` gates.
- Write the gold from the corpus text alone. Do not run any search while authoring.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn suite_v2_meets_its_composition_floor() {
    let (corpus, suite) = evaluation::dataset::load().unwrap();
    assert_eq!((corpus.version, suite.version, suite.k), (2, 2, 5));
    let v1: Vec<_> = suite.cases.iter().filter(|c| !c.graph()).collect();
    assert!(v1.len() >= 70, "{}", v1.len());
    assert_eq!(suite.cases.iter().filter(|c| c.graph()).count(), 10);
    let count = |f: &dyn Fn(&&evaluation::dataset::Case) -> bool| v1.iter().copied().filter(f).count();
    for (language, minimum) in [("en", 16), ("zh", 12), ("ja", 12), ("es", 6), ("ko", 6), ("mixed", 8)] {
        assert!(count(&|c| c.language == language) >= minimum, "{language}");
    }
    for (category, minimum) in [
        ("literal", 8), ("paraphrase", 12), ("cross_language", 10), ("mixed_language", 8),
        ("multi_evidence", 6), ("distractor", 6), ("no_evidence", 5),
        ("no_evidence_shared_name", 5), ("long_record", 4), ("correction", 2),
    ] {
        assert!(count(&|c| c.category == category) >= minimum, "{category}");
    }
    let scenarios: std::collections::BTreeMap<_, _> =
        suite.cases.iter().map(|c| (c.scenario.as_str(), c.split.as_str())).collect();
    let holdout = scenarios.values().filter(|s| **s == "holdout").count();
    assert!(holdout * 10 >= scenarios.len() * 4, "{holdout}/{}", scenarios.len());
    for seed in corpus.records.iter().filter(|s| s.scenario.starts_with("long_")) {
        let content = seed.revisions.last().unwrap()["content"].as_str().unwrap();
        assert!(content.chars().count() >= 3000, "{}", seed.key);
    }
}
```

- [ ] **Step 2: Run it and confirm it fails**

Run: `cargo test --locked --test memory_eval suite_v2`
Expected: FAIL on `(1, 1, 5) != (2, 2, 5)`.

- [ ] **Step 3: Point the loader at version 2**

In `dataset.rs`, change both `include_str!` paths to `evals/memory-v2/`, and require `corpus.version == 2 && suite.version == 2` in `validate`.

- [ ] **Step 4: Author `corpus.json` and `cases.json`** to the rules above. Use `"version": 2` and ids `mother-memory-v2-corpus` and `mother-memory-v2-cases`.

- [ ] **Step 5: Run the evaluation tests**

Run: `cargo test --locked --test memory_eval`
Expected: PASS. `fixture_validation_rejects_contamination_contradictions_and_unknown_ids` still passes because `cases[0]` and `cases[1]` are the carried-over `pet` cases.

- [ ] **Step 6: Commit.** This commit must contain no change under `src/`.

```bash
git add evals/memory-v2 examples/memory_eval/dataset.rs tests/memory_eval.rs
git commit -m "eval: memory suite v2 gold, authored before ranking changes"
```

---

### Task 2: Real-model lane and scale lane

**Files:**
- Create: `examples/memory_eval/scale.rs`
- Modify: `examples/memory_eval/fixture.rs:51` and `:188`, `examples/memory_eval/mod.rs`, `examples/memory_eval.rs`
- Test: `tests/memory_eval.rs`

**Interfaces:**
- Produces:
  - `Fixture::new(corpus: &Corpus, model_dir: Option<&Path>) -> EvalResult<Self>`
  - `evaluation::run_with(model_dir: Option<&Path>) -> EvalResult<Value>`; `evaluation::run()` stays and calls `run_with(None)`.
  - `evaluation::scale::measure(records: usize) -> EvalResult<Value>` returning `{"records", "queries", "p50Ms", "p95Ms"}` for literal-mode search.
  - CLI: `--scale <N>[,<N>...]`, and the environment variable `MOTHER_EVAL_MODEL_DIR` read only in `examples/memory_eval.rs`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn a_named_model_directory_that_cannot_load_is_an_error_not_a_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let error = evaluation::run_with(Some(&dir.path().join("absent"))).unwrap_err();
    assert!(error.to_string().contains("model"), "{error}");
}

#[test]
fn scale_lane_measures_a_small_synthetic_garden() {
    let report = evaluation::scale::measure(40).unwrap();
    assert_eq!(report["records"], 40);
    assert!(report["queries"].as_u64().unwrap() >= 10);
    assert!(report["p95Ms"].as_f64().unwrap() >= report["p50Ms"].as_f64().unwrap());
}
```

- [ ] **Step 2: Run them and confirm they fail to compile** (`run_with` and `scale` do not exist).

Run: `cargo test --locked --test memory_eval`

- [ ] **Step 3: Implement the model lane**

`Fixture::new` uses `NativeSearch::new(model_dir)` when a directory is given and the absent path it uses today otherwise. With a directory, call `mother::embedding::status(dir)` and return an error naming the model when `ready` is not `true`. Then call `fixture.search.index_next(&fixture.store)` until it returns `Ok(None)`, so every record is indexed before the first query. `run_with` sets `lanes.learnedRetrieval` to `{"status":"completed","model":MODEL_ID,"revision":MODEL_REVISION,"profile":PROFILE,"device":"cpu"}` when a directory was given, and `configuration.modelAssets` to the directory's verified status. Without one, both stay as they are.

- [ ] **Step 4: Implement the scale lane**

`scale::measure` creates a fresh store the way `Fixture::new` does, writes `records` synthetic memories through `v1_call("mother_write_record")` with text built from a fixed word list in English, Chinese and Japanese chosen by a counter (no randomness), then times 20 fixed literal-mode queries and returns the percentiles using the same percentile rule as `summarize` in `mod.rs`. `--scale` adds a `scale` array to the report.

- [ ] **Step 5: Run the tests**

Run: `cargo test --locked --test memory_eval`
Expected: PASS.

- [ ] **Step 6: Commit**

```bash
git add examples/memory_eval examples/memory_eval.rs tests/memory_eval.rs
git commit -m "eval: opt-in real-model lane and scale latency lane"
```

---

### Task 3: Record baselines for unchanged ranking

**Files:**
- Create: `evals/memory-v2/baseline-no-model.json`, `evals/memory-v2/baseline-minilm.json`
- Modify: `docs/memory-evaluation.md`

No code changes. These reports are the "before" every later claim is compared with.

- [ ] **Step 1: Record the no-model baseline, with scale**

Run: `cargo run --locked --release --example memory_eval -- --scale 1000,10000 --output evals/memory-v2/baseline-no-model.json`
Expected: exit 0, `gates.hardGatesPass` is `true`, `gates.qualityPass` is `false`.

- [ ] **Step 2: Fetch the legacy English model to a scratch directory outside the repository**

This is a download of about 91 MB from huggingface.co and needs the owner's explicit yes. Without it, skip steps 2 and 3, leave `baseline-minilm.json` out, and say so in the document in step 4.

The three files and their SHA-256 digests are pinned in `src/embedding.rs:74-90`. Download each from `https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2/resolve/1110a243fdf4706b3f48f1d95db1a4f5529b4d41/<name>` with `curl -L`, into a new empty directory. Do not place it under the repository or under any Mother data directory.

- [ ] **Step 3: Record the MiniLM baseline**

Run: `MOTHER_EVAL_MODEL_DIR=<scratch dir> cargo run --locked --release --example memory_eval -- --output evals/memory-v2/baseline-minilm.json`
Expected: exit 0, `lanes.learnedRetrieval.status` is `completed`, and hybrid results report `semanticUsed: true`.

- [ ] **Step 4: Document.** In `docs/memory-evaluation.md` add a section "Suite version 2, 4 December 2026": what the suite adds, how to run each lane, and a table of Recall@5, MRR@5 and nDCG@5 by language and category for both baselines, plus the two scale rows. Say plainly that version 1 results are archival and not comparable.

- [ ] **Step 5: Commit**

```bash
git add evals/memory-v2/baseline-no-model.json evals/memory-v2/baseline-minilm.json docs/memory-evaluation.md
git commit -m "eval: record v2 baselines for phrase matching, with and without MiniLM"
```

---

### Task 4: The lexical module

**Files:**
- Create: `src/lexical.rs`
- Modify: `src/lib.rs` (add `pub(crate) mod lexical;`)
- Test: unit tests inside `src/lexical.rs`

**Interfaces:**
- Produces:

```rust
pub(crate) const RANKING: &str = "bm25-v1";
pub(crate) const MINIMUM_UNITS: usize = 2;

/// True when lowercased `title + " " + content` contains the lowercased query.
pub(crate) fn contains_phrase(title: &str, content: &str, query: &str) -> bool;

pub(crate) struct Document { /* term counts, length */ }
impl Document { pub(crate) fn new(title: &str, content: &str) -> Self; }

pub(crate) struct Query { /* word terms and segments, in query order */ }
impl Query {
    pub(crate) fn new(text: &str) -> Self;
    /// The most units any document could match.
    pub(crate) fn units(&self) -> usize;
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Match { pub score: f32, pub words: Vec<String> }

pub(crate) struct Statistics { /* document count, average length, document frequency */ }
impl Statistics {
    pub(crate) fn new<'a>(documents: impl IntoIterator<Item = &'a Document>) -> Self;
    /// `None` when the document does not reach the floor.
    pub(crate) fn score(&self, document: &Document, query: &Query) -> Option<Match>;
}

/// The floor alone, with no statistics: the matched query terms, or `None`.
pub(crate) fn qualifies(document: &Document, query: &Query) -> Option<Vec<String>>;
```

**Rules.** These were run against every example in the tests below with a throwaway script before this plan was written. If a test and a rule disagree, the rule is right: fix the test and say so in the commit message.

*Splitting text.* Lowercase with `str::to_lowercase`, then split into runs of three kinds:

- **Word run:** consecutive alphanumeric characters that are not in a spaceless script. Hangul is a word script.
- **CJK run:** consecutive Han, Hiragana or Katakana characters (U+3040–30FF, U+31F0–31FF, U+3400–4DBF, U+4E00–9FFF, U+F900–FAFF, U+20000–3134F, and `々`).
- **Other spaceless run:** consecutive Thai, Lao, Khmer or Myanmar characters (U+0E00–0EFF, U+1000–109F, U+1780–17FF).

Everything else separates runs.

*Document terms.* A word run is one term, unless it is a single ASCII letter or one of the stop words `a an and are as at be by can did do does for from how i in is it its me my of on or our so that the their them then there these they this to was we were what when where which who why will with you your`. A CJK run gives every overlapping pair of characters, plus every single Han character. Another spaceless run gives every overlapping group of three characters, or itself when shorter. Title terms are counted twice.

*Query terms and units.* A word run is treated as in a document; each distinct word is one unit. A CJK run is first cut at every *weak* character: any Hiragana, or one of `的了是在和与也都就而及或吗呢吧啊我你他她它们这那个之什么怎哪`. Each remaining *segment* of one character is a single term and one unit. A longer segment gives its overlapping pairs. Another spaceless run is one segment and gives its overlapping groups of three.

- A segment's **matched units** are the largest number of non-overlapping grams found in the document, counted greedily from the left.
- A segment's **possible units** are `max(1, length / gram size)`, rounded down.
- `Query::units` is the distinct words plus every segment's possible units.

*The floor.* A document qualifies when `Query::units() > 0` and its matched units are at least `min(MINIMUM_UNITS, Query::units())`.

*Score.* BM25 over every distinct query term the document contains: `idf = ln(1 + (N − df + 0.5) / (df + 0.5))`, `k1 = 1.2`, `b = 0.75`, document length in terms with title terms counted twice.

*`Match.words` and `qualifies`* return the terms that counted toward units, in query order, without repeats.

- [ ] **Step 1: Write the failing tests**

```rust
#[cfg(test)]
mod tests {
    use super::*;

    fn matched(title: &str, content: &str, query: &str) -> Option<Vec<String>> {
        qualifies(&Document::new(title, content), &Query::new(query))
    }
    const KAI: &str = "Kai moved to Lisbon in March and adopted a grey cat.";

    #[test]
    fn words_in_any_order_find_a_record_and_one_shared_name_does_not() {
        assert_eq!(matched("Trip plans", KAI, "Kai Lisbon").unwrap(), ["kai", "lisbon"]);
        assert!(matched("Trip plans", KAI, "Where did Kai move to Lisbon?").is_some());
        assert!(matched("Trip plans", KAI, "Kai's passport number").is_none());
        assert!(matched("Trip plans", KAI, "lisbon").is_some());
        assert_eq!(matched("Note", "The codeword is glass-orchid.", "glass-orchid").unwrap(), ["glass", "orchid"]);
    }

    #[test]
    fn stop_words_and_punctuation_alone_match_nothing() {
        for query in ["the", "?", "what is it", "什么", "の"] {
            assert_eq!(Query::new(query).units(), 0, "{query}");
            assert!(matched("Trip plans", KAI, query).is_none(), "{query}");
        }
    }

    #[test]
    fn case_folds_beyond_ascii_and_phrases_are_found() {
        assert!(matched("École", "Inscription à l'école primaire de Lyon.", "ÉCOLE LYON").is_some());
        assert!(contains_phrase("Trip plans", KAI, "MOVED TO LISBON"));
        assert!(contains_phrase("École", "", "école"));
        assert!(!contains_phrase("Trip plans", KAI, "Kai Lisbon"));
    }

    #[test]
    fn chinese_and_japanese_need_two_separate_pieces_not_one_shared_name() {
        let food = ("林岚的饮食偏好", "林岚喜欢茉莉花茶，不喝咖啡。她的午餐偏好是素食面条。");
        assert_eq!(matched(food.0, food.1, "林岚平常喜欢喝什么？").unwrap(), ["林岚", "喜欢"]);
        assert_eq!(matched(food.0, food.1, "林岚午餐吃什么").unwrap(), ["林岚", "午餐"]);
        assert!(matched(food.0, food.1, "林岚的护照号码").is_none());
        assert!(matched(food.0, food.1, "林岚护照号码").is_none());
        let snow = ("葵の冬の予定", "葵は二月に白馬でスノーボードをする予定です。宿泊先は青い森ロッジです。");
        assert_eq!(matched(snow.0, snow.1, "葵は冬にどこへ行きますか？").unwrap(), ["葵", "冬"]);
        assert_eq!(matched(snow.0, snow.1, "葵はどこに泊まりますか").unwrap(), ["葵", "泊"]);
        assert!(matched(snow.0, snow.1, "葵のパスポート番号").is_none());
        assert!(matched(snow.0, snow.1, "ミラの宇宙船の登録番号").is_none());
    }

    #[test]
    fn thai_and_korean_questions_match_on_two_shared_pieces() {
        let thai = ("บันทึก", "มาลีจะไปเชียงใหม่ในเดือนมีนาคม");
        assert!(matched(thai.0, thai.1, "มาลีไปเชียงใหม่เมื่อไหร่").is_some());
        assert!(matched(thai.0, thai.1, "มาลีชอบกินอะไร").is_none());
        let korean = ("여행 계획", "지호는 3월에 부산으로 이사했다.");
        assert_eq!(matched(korean.0, korean.1, "지호는 부산으로 언제 갔나요").unwrap(), ["지호는", "부산으로"]);
        assert!(matched(korean.0, korean.1, "지호는 여권 번호").is_none());
    }

    #[test]
    fn rarer_words_and_title_words_score_higher() {
        let documents = [
            Document::new("Harbor notes", "The tide table hangs by the amber door."),
            Document::new("Tide table", "A notes page about the harbor and the door."),
            Document::new("Garden notes", "The door to the garden sticks in winter."),
        ];
        let statistics = Statistics::new(&documents);
        let score = |i: usize, q: &str| statistics.score(&documents[i], &Query::new(q)).map(|m| m.score);
        // "amber" is in one record and "door" in all three.
        assert!(score(0, "amber").unwrap() > score(0, "door").unwrap());
        // The same two words: in the title of one record, in the content of the other.
        assert!(score(1, "tide table").unwrap() > score(0, "tide table").unwrap());
        assert_eq!(score(2, "tide table"), None);
        assert!(score(0, "door").unwrap() > 0.0 && score(0, "amber").unwrap().is_finite());
    }
}
```

- [ ] **Step 2: Run them and confirm they fail to compile.**

Run: `cargo test --locked --lib lexical`

- [ ] **Step 3: Implement `src/lexical.rs`** to the interface and rules above. Classify scripts by `char` ranges; add no crate. Nothing outside the tests calls this module until Task 5, so start the file with `#![allow(dead_code)]`; Task 6 removes it.

- [ ] **Step 4: Run the tests and clippy**

Run: `cargo test --locked --lib lexical`
Expected: PASS, 6 tests.

Run: `cargo clippy --locked --all-targets --all-features -- -D warnings`
Expected: no warnings.

- [ ] **Step 5: Commit**

```bash
git add src/lexical.rs src/lib.rs
git commit -m "feat: lexical terms, BM25 scoring and qualification floor"
```

---

### Task 5: Word ranking in `mother_search_context`

**Files:**
- Modify: `src/search.rs:130-138` (`Record`), `:147-162` (`literal_response`), `:163-204` (`response` sort and stamp), `:211-212` (`recallReason`), `:305-365` (`semantic_response_validated` metadata)
- Modify: `src/garden/compat_search.rs:265-312` (`capture_in`)
- Test: `tests/garden_compat_search.rs`

**Interfaces:**
- Consumes: `lexical::{Document, Query, Statistics, Match, contains_phrase, RANKING, MINIMUM_UNITS}`.
- Produces: `search::Record` gains `pub(crate) phrase: bool` and `pub(crate) lexical: Option<lexical::Match>`. `Record.literal` now means "qualifies by phrase, words or project alias". Reply changes:
  - `recallReason.lexical` is `"query phrase"` for a phrase hit, else `{"projectName": name}` for an alias hit, else `{"queryWords": [...]}` for a word hit.
  - `search.lexicalRanking` is `"bm25-v1"` and `search.minimumMatchedUnits` is `2`.

Sort order in `response`:

1. `phrase`, true first.
2. In `hybrid` only: `literal`, true first (as today).
3. Lexical score, higher first; records with no lexical match last.
4. Similarity, higher first (as today).
5. `updatedAt`, newer first; then `id` (as today).

Step 2 now puts every word match ahead of every meaning-only match in `hybrid`. That is an interim order: the fusion plan replaces steps 2–4. The MiniLM report in Task 7 shows what it costs or gains meanwhile.

- [ ] **Step 1: Write the failing tests** in `tests/garden_compat_search.rs`

```rust
fn write(store: &GardenStore, auth: &Auth, template: &Value, title: &str, content: &str) -> String {
    let mut request = template.clone();
    request["operationId"] = json!(Uuid::new_v4().to_string());
    request["record"]["title"] = json!(title);
    request["record"]["content"] = json!(content);
    store.v1_call(auth, "mother_write_record", request).unwrap()["record"]["id"]
        .as_str().unwrap().to_owned()
}
fn found(search: &NativeSearch, store: &GardenStore, auth: &Auth, query: &str, mode: &str) -> Value {
    search.search(store, auth, json!({"query":query,"mode":mode})).unwrap()
}
fn ids(reply: &Value) -> Vec<String> {
    reply["records"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn questions_rank_by_shared_words_and_unrelated_questions_stay_empty() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("missing-local-model"));
    let trip = write(&store, &auth, &template, "Trip plans", "Kai moved to Lisbon in March and adopted a grey cat.");
    write(&store, &auth, &template, "Kai's bike", "Kai repaired the bike chain.");
    write(&store, &auth, &template, "Lisbon weather", "Lisbon is mild in March.");
    write(&store, &auth, &template, "Photo task", "Resize the cat photo.");
    let literal = |query: &str| found(&search, &store, &auth, query, "literal");

    assert_eq!(ids(&literal("moved to Lisbon")), [trip.clone()]);
    assert_eq!(ids(&literal("Where did Kai move in Lisbon?")), [trip.clone()]);
    assert_eq!(ids(&literal("Kai Lisbon March"))[0], trip);
    assert_eq!(literal("Kai Lisbon March")["pagination"]["matchingRecords"], 2);
    assert!(ids(&literal("Kai's passport number")).is_empty());
    assert!(ids(&literal("what is it")).is_empty());
    // A stop word still finds records that contain it as text, and only as a phrase.
    let stop = literal("the");
    assert_eq!(stop["pagination"]["matchingRecords"], 3);
    assert!(stop["records"].as_array().unwrap().iter().all(|r| r["recallReason"]["lexical"] == "query phrase"));

    let words = literal("Kai Lisbon");
    assert_eq!(words["records"][0]["recallReason"], json!({"lexical":{"queryWords":["kai","lisbon"]},"semantic":false}));
    assert_eq!(words["search"]["lexicalRanking"], "bm25-v1");
    assert_eq!(words["search"]["minimumMatchedUnits"], 2);
    assert_eq!(literal("moved to Lisbon")["records"][0]["recallReason"]["lexical"], "query phrase");
    // With no model, hybrid falls back to the same word ranking.
    let hybrid = found(&search, &store, &auth, "Kai Lisbon", "hybrid");
    assert_eq!(hybrid["search"]["effectiveMode"], "literal");
    assert_eq!(ids(&hybrid), [trip]);
}

#[test]
fn an_identifier_ranks_first_even_when_other_records_share_its_words() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("missing-local-model"));
    let code = write(&store, &auth, &template, "Note", "The codeword is glass-orchid, kept in a long sentence about nothing else at all.");
    write(&store, &auth, &template, "Glass orchid shelf", "A glass orchid sits on the glass shelf beside another orchid.");
    let setting = write(&store, &auth, &template, "Settings", "Set noise_budget to 3 before the long evening rehearsal begins.");
    write(&store, &auth, &template, "Budget noise", "The budget meeting had a lot of noise about the budget.");
    for (query, first) in [("glass-orchid", &code), ("noise_budget", &setting)] {
        let reply = found(&search, &store, &auth, query, "literal");
        assert_eq!(&ids(&reply)[0], first, "{query}");
        assert_eq!(reply["pagination"]["matchingRecords"], 2, "{query}");
        assert_eq!(reply["records"][0]["recallReason"]["lexical"], "query phrase");
    }
}

#[test]
fn records_a_client_cannot_read_never_change_its_ranking() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("missing-local-model"));
    // "amber" and "winter" are equally rare among these two; the title use of "amber" decides.
    let lamp = write(&store, &auth, &template, "Amber lamp", "The lamp stands beside the door.");
    let garden = write(&store, &auth, &template, "Garden lamp", "The door sticks every winter morning.");
    let shared = store.v1_grant("shared", &["read".into()], &ClientAccess {
        mode: mother::access::AccessMode::Shared,
        subject: Some("synthetic-shared".into()),
        records: vec![lamp.clone(), garden.clone()],
    }, None).unwrap();
    let before = found(&search, &store, &shared, "amber door winter", "literal");
    assert_eq!(ids(&before), [lamp.clone(), garden.clone()]);
    // Counting these would make "amber" common and put the garden record first.
    for n in 0..10 {
        write(&store, &auth, &template, &format!("Amber bead {n}"), "An amber bead sits on the shelf by the door.");
    }
    let after = found(&search, &store, &shared, "amber door winter", "literal");
    assert_eq!(ids(&after), [lamp, garden]);
    assert_eq!(after["pagination"]["matchingRecords"], 2);
}
```

- [ ] **Step 2: Run them and confirm they fail.**

Run: `cargo test --locked --test garden_compat_search -- questions_rank an_identifier records_a_client`
Expected: FAIL; `Where did Kai move in Lisbon?` returns nothing today.

- [ ] **Step 3: Build lexical matches in `capture_in`**

Parse `lexical::Query::new(&query.text)` once. Build a `lexical::Document` from the title and content of every visible recallable record, compute `Statistics` over all of them, then set `phrase` with `contains_phrase` and `lexical` with `Statistics::score`. Set `literal = phrase || lexical.is_some() || alias.is_some()`; keep computing `alias` only when the record has no phrase or word match. Remove the `to_ascii_lowercase` matcher at lines 292–298.

- [ ] **Step 4: Sort, label and stamp in `search.rs`**

Apply the sort order above in `response`. Produce the three `recallReason.lexical` forms under the existing mode condition at line 211. Add `lexicalRanking` and `minimumMatchedUnits` to the metadata built in `literal_response` and in `semantic_response_validated`. Append `lexical::RANKING` to the string hashed into `stamp` at line 197, so a cursor issued before this change is refused as `CURSOR_STALE`.

- [ ] **Step 5: Run the new tests, then the whole suite**

Run: `cargo test --locked --test garden_compat_search`
Expected: PASS.

Run: `cargo test --locked`
Expected: any remaining failure asserts the old rule. Change an existing test only where it asserted that a multi-word, non-phrase query returns nothing, or that `matchingRecords` equals the phrase count. Keep every assertion about access, retraction, proposals, cursors and bounds. `tests/garden_service_mcp.rs:942` keeps `"query phrase"`: its query is a phrase of the record. `tests/memory_eval.rs` may now fail `qualityPass == false` or the identical-runs check; fix only the former, by asserting the gate value the report now gives.

- [ ] **Step 6: Commit**

```bash
git add src/search.rs src/garden/compat_search.rs tests
git commit -m "feat: rank search by shared words with a two-unit floor"
```

---

### Task 6: Context filter and capture's exact-title check

**Files:**
- Modify: `src/garden/compat.rs:1685-1700` (query filter), `:1782-1787` (`recallReason`)
- Modify: `src/capture/submission.rs:300-321`
- Test: `tests/context_retrieval.rs`, unit tests in `src/capture/submission.rs`

**Interfaces:**
- Consumes: `lexical::{Document, Query, qualifies, contains_phrase}`.
- Produces:
  - `mother_get_context` with `query` keeps its orders, cursors and counts, and includes a record when it contains the phrase, passes `qualifies`, or matches a project alias. Its `recallReason` is `"query phrase"`, `{"projectName": name}` or `{"queryWords": [...]}`.
  - In `submission.rs`: `fn exact_title_may_be_hidden(existing: &Value) -> bool`.

- [ ] **Step 1: Write the failing tests**

In `tests/context_retrieval.rs` (its `write` helper stores `"<title> happened in a synthetic story."` as content):

```rust
#[test]
fn a_context_query_filters_by_shared_words_without_ranking() {
    let f = Fixture::new();
    let moved = f.write(&f.chatgpt, "Kai moved to Lisbon in March", "owner_statement");
    let weather = f.write(&f.chatgpt, "Lisbon is mild in March", "owner_statement");
    f.write(&f.chatgpt, "Kai repaired the bike chain", "owner_statement");
    let reason = |page: &Value, record: &Value| {
        page["records"].as_array().unwrap().iter()
            .find(|r| r["id"] == record["id"]).unwrap()["recallReason"].clone()
    };

    let page = f.context(&f.chatgpt, json!({"query":"Kai Lisbon March","order":"recent"})).unwrap();
    let mut got = ids(&page);
    got.sort();
    let mut want = vec![moved["id"].as_str().unwrap().to_owned(), weather["id"].as_str().unwrap().to_owned()];
    want.sort();
    assert_eq!(got, want);
    assert_eq!(page["pagination"]["order"], "recent");
    assert_eq!(reason(&page, &moved), json!({"queryWords":["kai","lisbon","march"]}));
    assert_eq!(reason(&page, &weather), json!({"queryWords":["lisbon","march"]}));

    let phrase = f.context(&f.chatgpt, json!({"query":"moved to Lisbon"})).unwrap();
    assert_eq!(ids(&phrase), [moved["id"].as_str().unwrap()]);
    assert_eq!(reason(&phrase, &moved), "query phrase");
    assert!(ids(&f.context(&f.chatgpt, json!({"query":"Kai's passport number"})).unwrap()).is_empty());
}
```

In the `tests` module of `src/capture/submission.rs`:

```rust
#[test]
fn a_cut_search_page_hides_exact_titles_only_while_it_ends_on_a_phrase_hit() {
    let page = |omitted: u64, last: Value| json!({"omitted":omitted,"records":[
        {"title":"Blue cover","recallReason":{"lexical":"query phrase","semantic":false}},
        {"title":"Cover notes","recallReason":{"lexical":last,"semantic":false}}]});
    // Phrase hits sort first, so a page that ends on a word hit already holds every exact title.
    assert!(!exact_title_may_be_hidden(&page(40, json!({"queryWords":["blue","cover"]}))));
    assert!(exact_title_may_be_hidden(&page(40, json!("query phrase"))));
    assert!(!exact_title_may_be_hidden(&page(0, json!("query phrase"))));
    assert!(!exact_title_may_be_hidden(&json!({"omitted":0,"records":[]})));
}
```

- [ ] **Step 2: Run them and confirm they fail.**

Run: `cargo test --locked --test context_retrieval a_context_query`
Run: `cargo test --locked --lib a_cut_search_page`

- [ ] **Step 3: Replace the context matcher**

Build one `lexical::Query` from `q`. In the filter, replace the `to_ascii_lowercase().contains` test with `contains_phrase(title, content, q) || qualifies(&Document::new(title, content), &query).is_some() || alias_match(r).is_some()`. In the card, choose the reason in this order: phrase; alias whose name differs from the query name, as today; words.

- [ ] **Step 4: Keep capture exact**

Implement `exact_title_may_be_hidden`: true when `omitted` is above zero and the last returned record's `recallReason.lexical` is `"query phrase"`. Replace the `omitted != 0` test at line 320 with it. Keep the `eq_ignore_ascii_case` title filter and everything after it.

- [ ] **Step 5: Remove `#![allow(dead_code)]` from `src/lexical.rs` and run everything**

Run: `cargo test --locked && cargo clippy --locked --all-targets --all-features -- -D warnings`
Expected: PASS with no warnings, including the existing correction flow in `tests/conversation_capture.rs`. Delete any item clippy now reports as unused.

- [ ] **Step 6: Commit**

```bash
git add src/lexical.rs src/garden/compat.rs src/capture/submission.rs tests/context_retrieval.rs
git commit -m "feat: context query filters by shared words; capture keeps exact titles"
```

---

### Task 7: Tune on dev, check holdout once, document

**Files:**
- Modify: `src/lexical.rs` (constants, stop words and weak characters only)
- Create: `evals/memory-v2/word-ranking-no-model.json`, `evals/memory-v2/word-ranking-minilm.json`
- Modify: `docs/memory-evaluation.md`, `docs/semantic-search.md`, `docs/context-retrieval.md`, `docs/validation.md`, `docs/CHANGELOG.md`

- [ ] **Step 1: Measure the dev split.** Run the evaluation to a scratch file and read the `split == "dev"` summaries and failing dev cases only. Do not open holdout results yet.

Run: `cargo run --locked --release --example memory_eval -- --output <scratch>/dev-1.json`

- [ ] **Step 2: Tune, at most three rounds.** Adjust only `k1`, `b`, the title weight, the stop words and the weak-character list in `src/lexical.rs`. `MINIMUM_UNITS` stays 2. Every Task 4 test must still pass. Stop when a round does not improve dev Recall@5 without breaking a dev no-evidence case.

- [ ] **Step 3: Record the final reports, holdout included, once**

Run: `cargo run --locked --release --example memory_eval -- --scale 1000,10000 --output evals/memory-v2/word-ranking-no-model.json`
Run: `MOTHER_EVAL_MODEL_DIR=<scratch dir> cargo run --locked --release --example memory_eval -- --output evals/memory-v2/word-ranking-minilm.json`
Expected: both exit 0 with `gates.hardGatesPass` `true`. Do not change code after reading holdout numbers; a miss is reported as a miss.

- [ ] **Step 4: Document**

- `docs/memory-evaluation.md`: before-and-after table for both lanes by language and category, the three targets with the measured values, each named failing case that remains, and the scale rows against the 250 ms target. If p95 at 10,000 records exceeds 250 ms, say so and note that the term cache belongs to the service-readiness plan.
- `docs/semantic-search.md`: replace the description of literal matching with word ranking, the floor, the precedence of phrase hits, and the limits: one shared word out of several returns nothing without a model; there is no stemming, so `move` does not match `moved`; Korean words match only with the same ending; a single shared kanji counts as a match in Japanese; full-width Latin is not folded; a question in a different language from the memory needs a model.
- `docs/context-retrieval.md`: `query` on `mother_get_context` filters and does not rank; use `mother_search_context` for questions; the new `recallReason` form; cursors from before the upgrade return `CURSOR_STALE`.
- `docs/validation.md`: what was run, on which machine, and what was not (Linux and Windows, any real host).
- `docs/CHANGELOG.md`: one dated entry.

- [ ] **Step 5: Run the required checks**

Run: `cargo fmt --all -- --check && cargo test --locked && cargo clippy --locked --all-targets --all-features -- -D warnings && cargo build --release --locked`
Run: `cargo tree --locked -e normal,build | grep -c "rusqlite\|libsqlite3-sys"`
Expected: all succeed; the last prints `0`.

- [ ] **Step 6: Commit**

```bash
git add src/lexical.rs evals/memory-v2 docs
git commit -m "eval: word ranking results on suite v2; document the new search behaviour"
```
