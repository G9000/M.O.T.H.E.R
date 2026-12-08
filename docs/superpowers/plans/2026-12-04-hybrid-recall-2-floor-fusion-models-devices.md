# Hybrid Recall Plan 2: Multilingual Floor, Fusion, Model Profiles, Reranker and Devices

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Finish hybrid recall as the spec describes it. Questions in Spanish, French, German, Portuguese, Chinese, Japanese and Thai should not pass the no-model floor on function words or one long name. Word and meaning results should be fused by reciprocal rank. Multilingual models should be installable, selectable and run on CPU, Metal or CUDA, with an optional reranker. Every claim should be measured on a fresh dev/holdout split.

**Architecture:** Seven phases. Each ends green and with a stop gate:

- **A. Cleanups.**
- **B. Evaluation suite v3**, committed before any tuning.
- **C. Floor and latency.** `src/lexical.rs` gains multilingual function words and span-counted units. A rebuilt in-memory term cache (`src/search/terms.rs`) serves both search tools.
- **D. Service readiness.** A read worker pool, an `OWNER_BUSY` error, binary vectors and an in-memory vector cache.
- **E. Fusion.** Reciprocal-rank fusion in `src/search.rs`, built against synthetic encoders.
- **F. Models.** Spikes, then a runtime profile registry (`src/embedding/profiles.rs`), the `mother garden model` commands, the Small tier, a Qwen3 loader and the Large tier, GPU features and the reranker (`src/rerank.rs`).
- **G. Calibration and documentation.** Calibrate on dev, read the final holdout once, and document.

**Tech Stack:** Rust 2024, redb, Candle 0.9.2 (`bert`, `qwen3`, `xlm_roberta` modules), `tokenizers` 0.22, `ureq` 3.5.1 (rustls) for the owner-run install command, `examples/memory_eval`.

**Spec:** `docs/superpowers/specs/2026-12-04-hybrid-recall-design.md`, all sections not delivered by plan 1. This plan covers spec order-of-work steps 3 to 8, plus what plan 1 left open (`docs/memory-evaluation.md`, "Word ranking results" and "Targets"). The Extra large tier (step 9) is not built here. Task 16 records whether the measurements justify it.

## Global Constraints

- Tool input schemas in `contracts/mcp-tools.json` do not change. Modes keep the names `literal`, `hybrid` and `semantic`. Descriptions may change.
- AGENTS.md invariants hold: one redb authority, access rechecked per call, derived data disposable, no SQLite, `unsafe_code = "forbid"` in this crate. Canonical records are never modified by search, indexing, install or profile switching.
- No new crates. `Cargo.lock` changes only through Candle's own `metal`/`cuda` features (Task 14) or a Candle upgrade that Task 10 shows is needed. After any lock change, `cargo tree --locked -e normal,build | grep -c "rusqlite\|libsqlite3-sys"` must print `0`.
- Checks at the end of every task until Task 14: `cargo fmt --all -- --check`, `cargo test --locked`, `cargo build --release --locked`, `cargo clippy --locked --all-targets --all-features -- -D warnings`. From Task 14 on, use the replacement set that Task 14 writes into AGENTS.md and `.github/workflows/ci.yml`.
- `cargo test --locked` uses synthetic data in owned temporary directories, never loads a real model and never touches the network. Real-model tests are `#[ignore]` and read an environment variable naming a directory.
- **Downloads.** Every download step names its host, files and approximate size, and waits for the owner's explicit yes in chat. Model or Python-tooling files go into a new, empty scratch directory outside the repository and outside every Mother data directory. Without a yes, take the step's skip path and say so in the docs. Digests and sizes are recorded from the downloaded files, never typed from memory. Search, the indexer and the service never download.
- **Splits.** Suite v3 uses four split values:
  - `dev`: tune on it freely.
  - `seen`: the v2 holdout, already read. Report it for regression only and never cite it as confirmation.
  - `holdout-words`: read once, in Task 5.
  - `holdout-final`: read once, in Task 16.

  The evaluator's `--splits` flag (Task 2) enforces this: a holdout is not run until its read-once task. Gold is never edited to make a case pass. Numbers that miss after a holdout read are reported as misses, and no code changes after that read.
- A record containing the whole query as a phrase ranks ahead of every other record in every mode where word matching applies. Capture's exact-title check (`src/capture/submission.rs`, `exact_title_may_be_hidden`) relies on this.
- Ranking statistics come only from records the caller can read. No cache holds statistics.
- A hard gate (`safety` or `contract`) that passed before a task and fails after it is a defect. Stop and report it. Model-lane hard failures that already fail are separate. They are `pending-not-recallable` and `bounded-hit-page`, in hybrid and semantic, in both passes: 8 observations. Each task that touches model ranking reports their status. They are never fixed by editing gold.
- Targets (reported, not gates), from the spec:

  | Lane | Measure | Target |
  | --- | --- | --- |
  | No model | Recall@5, answerable same-language cases | ≥ 0.85 |
  | No model | No-evidence cases returning nothing | all |
  | No model | p95 at 10,000 records of ~2,000 characters | ≤ 250 ms |
  | Any model | No-evidence cases returning nothing | ≥ 9 in 10 |
  | Small model | Recall@5, all answerable | ≥ 0.85 |
  | Large model | Recall@5, all answerable | ≥ 0.92 |
  | Large model | Recall@5, cross-language and mixed | ≥ 0.85 |
  | Large + reranker | MRR@5, all answerable | > Large alone |
  | Model on CPU | p95, reranker off | ≤ 1.5 s |
  | Model on GPU | p95, reranker on | ≤ 1.5 s |
- `README.md` is not edited. `evals/memory-v1/` and `evals/memory-v2/` are archival and are not edited.
- Work happens on `feat/hybrid-recall-2`, created from `main`. Commits are local. Nothing is pushed and no pull request is opened unless the owner asks.
- No command in this plan opens the default data directory or a live Garden. Do not run an owner service outside a temporary root. `mother garden model install` is run only with an explicit temporary `--models-dir` during development.
- CUDA is described as working only after the owner runs the Task 14 check on their NVIDIA machine.

## Review Focus

Inputs the spec implies but no task's main tests exercise. Each has a test in the named task.

1. **An English content word that is a function word elsewhere.** Examples: `die`, `war`, `man`, `son`, `car`, `sin`, `con`, `era`, `hat`, `bin`, `pour`, `plus`, `par`, `no`, `also`. Expected: each stays a searchable unit, so "Die Hard war film" still finds a film note. (Task 3)
2. **Switching embedding profile while the old width's vectors sit in memory and on disk.** Expected: vectors of different widths are never scored against each other. The old profile's vectors are discarded, and the next search falls back honestly until the index rebuilds. (Task 11)
3. **An interrupted or tampered install.** Cases: the download is killed mid-file, the server sends more bytes than pinned, a digest is wrong, or a redirect leads to a host off the allowlist. Expected: nothing is published under the profile's directory, the error names the file, and a rerun resumes or restarts. (Task 12)
4. **GPU initialisation failure, or a GPU error during a search.** Expected: startup falls back to CPU with a stated reason. A failed search falls back to the stage below with `embedding_failed` or `reranker_failed`, never a hang and never an error to the harness. (Task 14)
5. **The first search after start while the reranker is still loading.** Expected: the search does not wait for the load. It returns fused results with `reranker.reason` set to `reranker_loading`. (Task 15)

## File Structure

| File | Responsibility |
| --- | --- |
| `evals/memory-v3/corpus.json`, `cases.json`, reports | New. Suite v3: v2 carried over, plus new scenarios. |
| `examples/memory_eval/{dataset,mod,runner,fixture,scale}.rs`, `examples/memory_eval.rs` | Modify. v3 splits, deterministic `graph-budget` report, model profile and reranker lanes, model scale rows. |
| `tests/memory_eval.rs` | Modify. v3 composition, lanes. |
| `src/lexical.rs` | Modify. Function words, word adjacency, span units, query-term statistics, `bm25-v2`. |
| `src/search/terms.rs` | New. Term cache moved out of `compat_search.rs`: exact-text keys, cached digest and lowered text. |
| `src/search.rs`, `src/search/cache.rs` | Modify. Fusion, stages metadata, binary vector codec, per-profile limits. |
| `src/garden/compat_search.rs` | Modify. Use `terms.rs`, in-memory vector cache, `garden_v1_vectors_v3`, active profile, reranker. |
| `src/garden/compat.rs` | Modify. `mother_get_context` query filter uses the term cache when given. |
| `src/capture/submission.rs` | Modify. Missing `omitted` fails safe. |
| `src/service/local.rs` | Modify. Read worker pool, `OWNER_BUSY`. |
| `src/embedding.rs`, `src/embedding/{profiles,qwen3,device}.rs` | Modify/New. Profile registry, generalized BERT path, Qwen3 loader, device choice. |
| `src/rerank.rs` | New. Reranker trait, Qwen3 and XLM-RoBERTa rerankers, time-budgeted reordering. |
| `src/garden/model_settings.rs` | New. Active profile, reranker and device preference in a derived redb table. |
| `src/model_install.rs`, `src/garden_cli.rs` | New/Modify. `mother garden model install/status/use`. |
| `tests/fixtures/embedding-parity/*.json` | New. Reference vectors per profile. |
| `evals/tools/reference_vectors.py` | New. Script that produced the parity fixtures (owner-run, outside tests). |
| `tests/model_parity.rs`, `tests/model_install.rs` | New. Opt-in parity; synthetic install tests. |
| `tests/garden_compat_search.rs`, `tests/context_retrieval.rs`, `tests/garden_service.rs` | Modify. Behaviour tests. |
| `contracts/mcp-tools.json` | Modify. `mother_search_context` description only. |
| `Cargo.toml`, `.github/workflows/ci.yml`, `AGENTS.md` | Modify (Task 14). GPU features and the changed checks. |
| `docs/semantic-search.md`, `docs/context-retrieval.md`, `docs/memory-evaluation.md`, `docs/setup.md`, `docs/garden-service.md`, `docs/validation.md`, `docs/model-profiles.md` (new), `docs/CHANGELOG.md` | Modify. |

## Before You Start

- [ ] `git switch -c feat/hybrid-recall-2 main` and confirm `git status` is clean.
- [ ] Ask the owner whether the verified MiniLM files from plan 1 still exist in a scratch directory. If yes, note the path for Tasks 2, 5 and 9. If not, Task 2 step 6 asks for a fresh download.

---

## Phase A: Cleanups

### Task 1: Small fixes and the current search description

**Files:**
- Modify: `src/capture/submission.rs:350-356`, `examples/memory_eval/runner.rs` (report of the `graph-budget` case), `tests/memory_eval.rs:120-135`, `contracts/mcp-tools.json:132`, `docs/validation.md:57`
- Test: `src/capture/submission.rs` tests module, `tests/memory_eval.rs`

**Interfaces:**
- Produces: `exact_title_may_be_hidden(existing: &Value) -> bool` returns `true` when `omitted` is missing, not an unsigned integer, or above zero while the page does not end on a word match.

- [ ] **Step 1: Write the failing tests**

```rust
// src/capture/submission.rs, tests module
#[test]
fn a_page_without_a_valid_omitted_count_may_hide_an_exact_title() {
    let records = json!([{"title":"Blue cover","recallReason":{"lexical":"query phrase","semantic":false}}]);
    assert!(exact_title_may_be_hidden(&json!({"records":records})));
    assert!(exact_title_may_be_hidden(&json!({"omitted":"0","records":records})));
    assert!(exact_title_may_be_hidden(&json!({"omitted":-1,"records":records})));
    assert!(!exact_title_may_be_hidden(&json!({"omitted":0,"records":records})));
}
```

```rust
// tests/memory_eval.rs
#[test]
fn the_bounds_only_traversal_reports_the_same_value_in_every_run() {
    let report = evaluation::run().unwrap();
    let rows: Vec<_> = report["results"].as_array().unwrap().iter()
        .filter(|r| r["id"] == "graph-budget").collect();
    assert!(!rows.is_empty());
    for row in rows {
        assert_eq!(row["actual"], json!({"eligibleEdgeCount":1}));
        assert!(row["observation"]["chosenEdge"].is_string());
    }
}
```

- [ ] **Step 2: Reproduce the nondeterminism before changing anything.** Run `cargo run --locked --release --example memory_eval -- --output <scratch>/a.json` twice, then diff the `graph-budget` rows. Expected: only `actual` and `revisions` differ, between `old_city` and `new_city`. The traversal visits two equally eligible edges in random-UUID order (`src/garden/query.rs:455-500`). If anything else differs, stop and report it.

- [ ] **Step 3: Run the tests and confirm both fail.**

Run: `cargo test --locked --lib a_page_without && cargo test --locked --test memory_eval the_bounds_only`

- [ ] **Step 4: Fix.**
  - `exact_title_may_be_hidden`: `existing["omitted"].as_u64().is_none_or(|n| n > 0) && <the existing last-record test>`.
  - Runner: for a graph case with `maximumHits` and `allowedResults` but no ranking qrels (only `graph-budget` today), grade as now. Then write `{"eligibleEdgeCount": n}` into `actual` and `revisions`, and the chosen alias under `observation.chosenEdge`. Replace the special case in `remove_timings` with one that removes `observation.chosenEdge` from `graph-budget` rows. Reports keep which edge was chosen, but `independent_fresh_stores_produce_identical_baselines_and_do_not_hide_quality_misses` compares whole reports, and two fresh stores may choose different edges. Graph query code is not touched: changing graph ranking is a spec non-goal.
  - `contracts/mcp-tools.json`: replace the sentence "Hybrid puts exact substring matches first." with: "Records match on the whole query as a phrase, a registered project name, or at least two shared words or character groups; phrase matches rank first, then BM25 word ranking. Hybrid adds meaning-based matches from an installed local model."
  - `docs/validation.md:57`: keep the historical entry. Append "(Correction, 4 December 2026: `mother records` was later retired. Search memories through a connected harness with `mother_search_context`, or in the browser Garden from `mother garden explore`.)" Check both names against `cargo run --locked -- garden --help` first.

- [ ] **Step 5: Run the checks.** All four pass, including `tests/garden_compat_mcp.rs` and `tests/garden_service_mcp.rs`, which load the tool catalogue.

- [ ] **Step 6: Commit**

```bash
git add src/capture/submission.rs examples/memory_eval tests/memory_eval.rs contracts/mcp-tools.json docs/validation.md
git commit -m "fix: fail safe on a missing omitted count, deterministic graph-budget report, current search description"
```

---

## Phase B: Evaluation suite v3

### Task 2: Suite v3 with fresh dev and holdout splits

**Files:**
- Create: `evals/memory-v3/corpus.json`, `evals/memory-v3/cases.json`, `evals/memory-v3/baseline-no-model.json`, `evals/memory-v3/baseline-minilm.json`
- Modify: `examples/memory_eval/dataset.rs:5-6, 117-160`, `tests/memory_eval.rs`, `docs/memory-evaluation.md`

**Interfaces:**
- Produces:
  - `dataset::load()` returns version 3. `Corpus.version == 3`, `Suite.version == 3`. Valid splits are `dev`, `seen`, `holdout-words` and `holdout-final`. Scenario split leakage is still refused.
  - `evaluation::run_splits(model_dir: Option<&Path>, splits: &[&str]) -> EvalResult<Value>`. It runs and writes only cases in `splits`; graph cases always run. `run_with` (and so `run()`) calls it with `dev` and `seen` only: a holdout runs only when a caller names it. An unknown split name is an error.
  - Tests that call `evaluation::run()` or `run_with` today, including `independent_fresh_stores_produce_identical_baselines_and_do_not_hide_quality_misses` and Task 1's `the_bounds_only_traversal_reports_the_same_value_in_every_run`, switch to `run_splits` with `&["dev", "seen"]` in Step 1 of this task, before any v3 test runs. A test or command never reads a holdout before its read-once task, and a hard-gate failure message never prints holdout rows.
  - CLI `--splits <a,b,...>` passes through. Every command in this plan passes `--splits` explicitly. Until its read-once task, a split is never run, so no committed report or scratch file holds its rows.

Authoring rules:

- Copy every v2 seed and case unchanged. Then change only `split`: a v2 `holdout` scenario becomes `seen`, and v2 `dev` stays `dev`.
- Add new fictional scenarios, with invented people, places and codes only, until the test's minimums hold. New languages: `fr`, `de`, `pt`, `th`.
- `no_evidence` cases in Spanish, French, German and Portuguese ask about something absent, using function words that also occur in unrelated records of that language.
- `no_evidence_shared_name` cases include names of two Latin words, names of four or more Han or katakana characters, and one Thai name.
- `distractor` cases pair the answering record, which shares at most one word with the question, with a record that shares two or more incidental words but does not answer.
- Write gold from corpus text alone. Run no search while authoring. Commit the dataset before any `src/` change in this plan's later tasks.

- [ ] **Step 1: Write the failing test.** It replaces `suite_v2_meets_its_composition_floor`.

```rust
#[test]
fn suite_v3_keeps_v2_and_adds_fresh_multilingual_splits() {
    let (corpus, suite) = evaluation::dataset::load().unwrap();
    assert_eq!((corpus.version, suite.version, suite.k), (3, 3, 5));
    let v2: serde_json::Value = serde_json::from_str(include_str!("../evals/memory-v2/cases.json")).unwrap();
    let old: std::collections::BTreeSet<&str> =
        v2["cases"].as_array().unwrap().iter().map(|c| c["id"].as_str().unwrap()).collect();
    assert!(old.iter().all(|id| suite.cases.iter().any(|c| c.id == *id)));
    let new: Vec<_> = suite.cases.iter().filter(|c| !old.contains(c.id.as_str()) && !c.graph()).collect();
    let count = |f: &dyn Fn(&&evaluation::dataset::Case) -> bool| new.iter().copied().filter(f).count();
    for (language, minimum) in [("fr", 6), ("de", 6), ("pt", 6), ("th", 4), ("en", 6), ("zh", 4),
                                ("ja", 4), ("es", 4), ("ko", 3), ("mixed", 3)] {
        assert!(count(&|c| c.language == language) >= minimum, "{language}");
    }
    for (category, minimum) in [("no_evidence", 8), ("no_evidence_shared_name", 10), ("paraphrase", 8),
                                ("cross_language", 8), ("literal", 4), ("distractor", 6),
                                ("long_record", 3), ("multi_evidence", 3)] {
        assert!(count(&|c| c.category == category) >= minimum, "{category}");
    }
    for language in ["es", "fr", "de", "pt"] {
        assert!(count(&|c| c.category == "no_evidence" && c.language == language) >= 2, "{language}");
    }
    let scenarios: std::collections::BTreeMap<_, _> =
        new.iter().map(|c| (c.scenario.as_str(), c.split.as_str())).collect();
    let share = |split: &str| scenarios.values().filter(|s| **s == split).count() * 100 / scenarios.len();
    assert!(share("dev") >= 30 && share("holdout-words") >= 25 && share("holdout-final") >= 35);
    for split in ["dev", "holdout-words", "holdout-final"] {
        for category in ["no_evidence", "no_evidence_shared_name"] {
            assert!(count(&|c| c.split == split && c.category == category) >= 2, "{split} {category}");
        }
    }
    assert!(suite.cases.iter().filter(|c| old.contains(c.id.as_str()))
        .all(|c| c.split == "dev" || c.split == "seen"));
}

#[test]
fn a_split_filter_never_runs_or_writes_the_other_splits() {
    let report = evaluation::run_splits(None, &["dev"]).unwrap();
    let rows = report["results"].as_array().unwrap();
    assert!(rows.iter().all(|r| r["split"] == "dev" || r["operation"].as_str().is_some_and(|o| o.starts_with("graph"))));
    assert!(!report.to_string().contains("holdout-final"));
    assert!(evaluation::run_splits(None, &["holdout"]).is_err());
}
```

(Use the result rows' real field names for split and operation; read `ResultRow` in `runner.rs`.)

- [ ] **Step 2: Run it and confirm it fails** on `(2, 2, 5) != (3, 3, 5)`.

Run: `cargo test --locked --test memory_eval suite_v3`

- [ ] **Step 3: Point the loader at v3.** Change the `include_str!` paths to `evals/memory-v3/`, require version 3, and accept the four split values.

- [ ] **Step 4: Author `corpus.json` and `cases.json`** to the rules above. Ids: `mother-memory-v3-corpus`, `mother-memory-v3-cases`.

- [ ] **Step 5: Run `cargo test --locked --test memory_eval`.** Expected: PASS. Then commit. This commit contains no change under `src/`.

```bash
git add evals/memory-v3/corpus.json evals/memory-v3/cases.json examples/memory_eval examples/memory_eval.rs tests/memory_eval.rs
git commit -m "eval: memory suite v3 gold with fresh dev and holdout splits, authored before tuning"
```

- [ ] **Step 6: Record baselines for the current code.**

Run: `cargo run --locked --release --example memory_eval -- --splits dev,seen --output evals/memory-v3/baseline-no-model.json`

With the MiniLM directory from "Before You Start", run: `MOTHER_EVAL_MODEL_DIR=<dir> cargo run --locked --release --example memory_eval -- --splits dev,seen --output evals/memory-v3/baseline-minilm.json`

If no directory exists, the same download plan 1 Task 3 describes (about 91 MB from huggingface.co) needs the owner's yes. Without it, skip the MiniLM baseline and say so. Holdout baselines are not recorded here. Each holdout's single read, in Task 5 or Task 16, runs the baseline code (this task's commit, checked out in a temporary `git worktree`) and the final code together, so before and after are both read at that one moment.

- [ ] **Step 7: Document and commit.** Add a "Suite version 3" section to `docs/memory-evaluation.md`. Cover what v3 adds, the four splits and the read-once rule, and dev and `seen` baselines by language and category.

```bash
git add evals/memory-v3 docs/memory-evaluation.md
git commit -m "eval: record v3 baselines for word ranking, with and without MiniLM"
```

---

## Phase C: The no-model floor and long-record latency

### Task 3: Multilingual function words

**Files:**
- Modify: `src/lexical.rs` (`STOP_WORDS`, `RANKING`)
- Test: unit tests in `src/lexical.rs`

**Interfaces:**
- Produces: `RANKING == "bm25-v2"`. The bump also makes earlier search cursors stale through the stamp in `src/search.rs:220`.

Replace `STOP_WORDS` with the current English list plus these lists, unchanged. A word that is also an English content word is deliberately absent.

- Spanish: `al cual cuál cuando cuándo como cómo de del donde dónde el ella ellas ellos en es esa ese esta está este fue la las le les lo los mi mis más nos o para pero por que qué quien quién se su sus tu un una unos unas y ya`
- French: `au ces cet cette dans de des du elle elles en est et il ils je la le les leur leurs mes nous où ou pourquoi quand que quel quelle quels quelles qui quoi ses sont sur tes tu un une vous`
- German: `am auf aus bei das dass der des du ein eine einem einen einer es für ich ihr im ist mein meine nach nicht oder sie sind und von vor was wann warum welche welcher wer wie wir wo zu zum zur über`
- Portuguese: `ao aos as da das de do é ela elas ele eles em foi meu minha na nas não nos o para pela pelo por qual quais quando que quem são se seu sua seus suas um uma umas uns você`

Some words are deliberately absent because they are English words or common lowercased abbreviations:

- French: `son`, `car`, `pour`, `plus`, `par`, `ton`, `comment`, `aux`, `mon`, `ta`, `sa`, `ce`.
- German: `die`, `war`, `man`, `hat`, `bin`, `den`, `also`, `mit`, `er`, `dem`.
- Spanish and Portuguese: `sin`, `con`, `era`, `no`, `os`, `eu`, `dos`.

Five kept words collide with lowercased abbreviations: `la`, `un`, `est`, `des`, `am`. They are kept because the measured failures depend on them. The cost is that "LA", "UN", "EST", "DES" and "AM" stop counting as pieces; Task 5 documents this.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn function_words_of_four_more_languages_are_not_pieces() {
    for (query, units) in [
        ("¿Cuál es la contraseña del wifi de Dorotea?", 3),
        ("Quel est le mot de passe du wifi de Margaux ?", 4),
        ("Wie lautet das Passwort für das WLAN von Greta?", 4),
        ("Qual é a senha do wifi da Beatriz?", 3),
    ] {
        assert_eq!(Query::new(query).units(), units, "{query}");
    }
    assert!(matched("Receta", "La receta de la abuela es del pueblo.",
                    "¿Cuál es la contraseña del wifi de Dorotea?").is_none());
}

#[test]
fn english_content_words_that_are_function_words_elsewhere_stay_searchable() {
    for word in ["die", "war", "man", "son", "car", "sin", "con", "era", "hat", "bin",
                 "pour", "plus", "par", "ton", "den", "no", "also", "comment", "os", "eu",
                 "dos", "mit", "er", "aux", "mon", "ta", "sa", "dem", "ce"] {
        assert_eq!(Query::new(word).units(), 1, "{word}");
    }
    assert!(matched("Film night", "We watched Die Hard and an old war film.", "Die Hard war film").is_some());
}
```

- [ ] **Step 2: Run them and confirm they fail.** Run: `cargo test --locked --lib lexical`

- [ ] **Step 3: Replace the list and bump `RANKING`.**

- [ ] **Step 4: Run the lexical tests, then the whole suite.** Every existing lexical test still passes. In integration tests, only assertions on `"bm25-v1"` change, to `"bm25-v2"`.

- [ ] **Step 5: Commit**

```bash
git add src/lexical.rs tests
git commit -m "feat: drop Spanish, French, German and Portuguese function words, keep English content words"
```

---

### Task 4: A name counts once

**Files:**
- Modify: `src/lexical.rs` (`Document`, `Query`, `qualifies`)
- Test: unit tests in `src/lexical.rs`

**Interfaces:**
- Produces: `Document::adjacent(&self, left: &str, right: &str) -> bool`. `Document::heap_bytes` counts the new pair set. `qualifies` and `Statistics::score` keep their signatures, and `Match.words` keeps its meaning: the matched terms, in query order.

**Rule (variant A).** Matched units are grouped into *spans*:

- **Word runs.** Adjacency is defined on word runs, not on terms. A stop word or a single letter is still a run, so it breaks adjacency. In "Lisbon in March", `lisbon` and `march` are not adjacent.
- **Adjacent units.** Two matched units are adjacent in the query in two cases:
  - Word units from consecutive word runs, with only non-word characters between them, where **both words begin with an uppercase letter in the original query text**. This is name casing. `Query` keeps that flag per word unit, so it reads casing before lowercasing.
  - Grams of one segment at positions `i` and `i + size`. This applies in any spaceless script, with no casing condition.
- **Contiguous in the record.** Two word units are contiguous when the record holds the same two words as consecutive word runs, in any case. `Document` stores a `HashSet<u64>` of the `std::hash::DefaultHasher` hash of `left + "\u{1F}" + right`, for every pair of consecutive word runs that are both terms. Two grams are contiguous when the record contains every gram of that segment starting between `i` and `i + size`. Those are the overlapping grams, which `Document` already stores.
- **Spans.** Matched units that are adjacent in the query and contiguous in the record join one span.
- **Floor.** A record qualifies when one span covers every unit counted by `Query::units()`, or when it has at least `min(MINIMUM_UNITS, Query::units())` spans.

The casing condition keeps lowercase compounds separate: "How long is the bike chain?" still counts `bike` and `chain` as two pieces. A Chinese or Japanese compound of four or more characters does count once, the same as a name. Task 5's gate measures that cost.

Fallbacks, fixed now, are used in this order if Task 5's gate rejects A. Each is the same code with a part switched off by a constant (`SPAN_WORDS`, `SPAN_GRAMS`):

- **B.** Spans for spaceless grams only. Two-word Latin names are reported as a known miss.
- **C.** No spans. This is the Task 3 state, with names reported as a known miss.

Rejected alternative, for the record: a floor of more than half the query's units. It also fixes names, but drops paraphrase questions of five or more units that share two words.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn a_name_counts_once_however_many_words_or_characters_it_has() {
    let bakery = ("Bakery", "Tomasz Wrenfield opened a bakery on Elm Street.");
    assert!(matched(bakery.0, bakery.1, "Tomasz Wrenfield's passport number").is_none());
    assert!(matched(bakery.0, bakery.1, "Tomasz Wrenfield bakery").is_some());
    assert!(matched(bakery.0, bakery.1, "Tomasz Wrenfield").is_some());
    assert!(matched("Settings", "Set noise_budget to 3.", "noise budget").is_some());
    let violin = ("森下健太のバイオリン", "森下健太は毎週土曜日にバイオリンを習っています。");
    assert!(matched(violin.0, violin.1, "森下健太の血液型は何型ですか？").is_none());
    assert!(matched(violin.0, violin.1, "森下健太はいつバイオリンを習いますか").is_some());
    let thai = ("บันทึก", "มาลีจะไปเชียงใหม่ในเดือนมีนาคม");
    assert!(matched(thai.0, thai.1, "เชียงใหม่อากาศเป็นอย่างไร").is_none());
}

#[test]
fn lowercase_compounds_and_the_specs_own_question_still_match() {
    assert!(matched("Bike", "Kai repaired the bike chain.", "How long is the bike chain?").is_some());
    assert!(matched("Pets", "Mira adopted a cat named Pip.", "What is Mira's cat called?").is_some());
    assert!(matched("Trip plans", "Kai moved to Lisbon in March.", "Lisbon March").is_some());
}
```

- [ ] **Step 2: Run it and confirm it fails** on the first assertion. Run: `cargo test --locked --lib lexical`

- [ ] **Step 3: Implement the spans.** Every earlier lexical test must still pass unchanged. The rule was checked by hand against each of them: `Kai Lisbon`, `glass-orchid`, `林岚午餐吃什么`, `葵はどこに泊まりますか`, the Thai and Korean cases and `कृष्ण दिल्ली`. If one disagrees, the rule is wrong for that script. Stop and report it rather than editing the old test.

- [ ] **Step 4: Run all tests.** `tests/garden_compat_search.rs` and `tests/context_retrieval.rs` pass unchanged.

- [ ] **Step 5: Commit**

```bash
git add src/lexical.rs
git commit -m "feat: adjacent matched words or characters count as one piece toward the floor"
```

---

### Task 5: Tune the floor on dev, read holdout-words once

**Files:**
- Modify: `src/lexical.rs` (constants and lists only)
- Create: `evals/memory-v3/floor-no-model.json`, `evals/memory-v3/floor-minilm.json`
- Modify: `docs/memory-evaluation.md`, `docs/semantic-search.md`

- [ ] **Step 1: Measure dev.** Run the evaluation with `--splits dev,seen` to a scratch file, once at the Task 3 commit and once at the Task 4 commit. Read the summaries and the failing cases.

- [ ] **Step 2: Gate the span rule (fixed in advance).** Keep variant A if, on `dev` with no model, both hold:
  - It makes more no-evidence cases return nothing than the Task 3 commit does.
  - It loses at most one answerable case that passed at the Task 3 commit. Count case by case, not by average.

  Otherwise switch to B and apply the same test against Task 3. If B fails too, use C. Record the variant and the case lists in the commit message and in `docs/memory-evaluation.md`.

- [ ] **Step 3: Tune, at most three rounds.** Allowed changes: `K1`, `B`, `TITLE_WEIGHT`, the function-word lists (never adding an English content word) and `WEAK_HAN`. Every lexical test still passes. Stop when a round does not improve dev Recall@5 without making a dev no-evidence case return records.

- [ ] **Step 4: Record the final reports, once.**

Run: `cargo run --locked --release --example memory_eval -- --splits dev,seen,holdout-words --output evals/memory-v3/floor-no-model.json`

With the MiniLM directory, run: `MOTHER_EVAL_MODEL_DIR=<dir> cargo run --locked --release --example memory_eval -- --splits dev,seen,holdout-words --output evals/memory-v3/floor-minilm.json`

In a temporary `git worktree` of the Task 2 commit, run the same two commands with `--splits holdout-words` into the scratch directory. These are the before numbers. Now read `holdout-words`, before and after together. Do not change code after this. `holdout-final` was not run.

- [ ] **Step 5: Document.**
  - `docs/memory-evaluation.md`: "Floor results". Give before and after for `dev`, `holdout-words` and `seen`; no-evidence cases returning nothing, out of how many, per split; the same-language Recall@5 target, under plan 1's definition; and each remaining named failure.
  - `docs/semantic-search.md`: rewrite the "Limits of word matching" bullets that changed. Covered languages for function words; names and long spaceless words counting once; that adjacency is order-sensitive ("Wrenfield, Tomasz" is two pieces).

- [ ] **Step 6: Run the checks and commit**

```bash
git add src/lexical.rs evals/memory-v3 docs
git commit -m "eval: multilingual floor results on suite v3 dev and holdout-words"
```

---

### Task 6: One term cache for both tools, and long-record latency

**Files:**
- Create: `src/search/terms.rs` (moved from `src/garden/compat_search.rs:271-408`, then changed)
- Modify: `src/search.rs` (`mod terms;`, `Record.digest: Arc<str>`), `src/garden/compat_search.rs` (`capture_in`, fingerprint), `src/lexical.rs` (`Statistics::new`), `src/garden/compat.rs:1660-1700`, `src/garden/store.rs` or the module holding `v1_context`, `src/service/local.rs:944-947`, `examples/memory_eval/scale.rs`
- Test: unit tests in `src/search/terms.rs`, `tests/context_retrieval.rs`, `tests/memory_eval.rs`

**Interfaces:**
- Produces:

```rust
// src/search/terms.rs
pub(crate) const MAX_TERM_BYTES: usize = 256 * 1024 * 1024;
pub(crate) struct Terms { /* budget, Mutex<cache>, built: AtomicU64 */ }
pub(crate) struct TermKey<'a> { pub id: &'a str, pub revision: u64, pub text: &'a str, pub title_len: usize }
#[derive(Clone)]
pub(crate) struct Prepared {
    pub document: Arc<lexical::Document>,
    pub digest: Arc<str>,      // contracts::hash(text)
    pub lowered: Arc<str>,     // lowercase(title + " " + content)
}
impl Terms {
    pub(crate) fn with_budget(budget: usize) -> Self;
    pub(crate) fn prepare(&self, keys: &[TermKey<'_>]) -> Vec<Prepared>;
    pub(crate) fn stats(&self) -> (usize /* records held */, u64 /* documents built since creation */);
}
// src/lexical.rs
impl Statistics { pub(crate) fn new<'a>(documents: impl IntoIterator<Item = &'a Document>, query: &Query) -> Self; }
pub(crate) fn contains_lowered(lowered: &str, query: &str) -> bool; // lowered.contains(&query.to_lowercase())
// src/garden/compat_search.rs
impl NativeSearch {
    pub fn context(&self, store: &GardenStore, auth: &Auth, args: Value,
                   profiles: &crate::recall_profiles::RecallProfiles) -> Result<Value>;
    pub fn term_cache_stats(&self) -> (usize, u64);
}
```

Each design point, and what it removes from the measured 10,000 × 2,000-character search:

- **Cache key.** An entry is reused only when its revision and `title_len` match **and** its stored text is byte-equal to the current `title\ncontent`. A byte comparison costs a few milliseconds where SHA-256 cost about 49 ms, and exactness means a stale entry is impossible, not just unlikely. The entry keeps the digest, so `Record.digest` comes from the cache.
- **Statistics.** Count document frequency only for the query's terms, from the caller's records. This replaces the ~38 ms count over every term.
- **Phrase test.** Run the phrase test on the cached lowered text instead of formatting and lowercasing each record per search.
- **Fingerprint.** Feed `value` through `serde_json::to_writer` into a `Sha256` writer adapter instead of building one large string. The fingerprint changes value, so cursors issued before go stale once.
- **Budget.** Entries now hold two copies of the text, so the budget doubles to 256 MiB. Overflow still drops every entry at once. `stats().1` lets the scale lane show that 10,000 long records do not churn.
- **Context tool.** `mother_get_context` with `query` uses `Terms::prepare` when called through `NativeSearch::context`. The service dispatch at `local.rs:944` calls it. `GardenStore::v1_context` keeps working without a cache.

- [ ] **Step 1: Write the failing tests**

```rust
// src/search/terms.rs
#[test]
fn an_entry_is_reused_only_for_the_same_revision_and_byte_identical_text() {
    let terms = Terms::with_budget(MAX_TERM_BYTES);
    let key = |revision, text| TermKey { id: "a", revision, text, title_len: 1 };
    let first = terms.prepare(&[key(1, "t\nharbor ferry")]);
    assert!(Arc::ptr_eq(&first[0].document, &terms.prepare(&[key(1, "t\nharbor ferry")])[0].document));
    for changed in [key(2, "t\nharbor ferry"), key(1, "t\nHarbor ferry"), key(1, "t\nharbor ferrz")] {
        assert!(!Arc::ptr_eq(&first[0].document, &terms.prepare(&[changed])[0].document));
    }
    // The same text split differently between title and content is a different record.
    let split = terms.prepare(&[TermKey { id: "b", revision: 1, text: "a\nb\nc", title_len: 1 }]);
    let resplit = terms.prepare(&[TermKey { id: "b", revision: 1, text: "a\nb\nc", title_len: 3 }]);
    assert!(!Arc::ptr_eq(&split[0].document, &resplit[0].document));
    assert_eq!(&*first[0].digest, crate::contracts::hash("t\nharbor ferry"));
    assert_eq!(&*first[0].lowered, "t harbor ferry");
}
```

Keep the two byte-budget tests from `compat_search.rs`, updated so text bytes count too.

```rust
// tests/context_retrieval.rs
#[test]
fn a_context_query_through_the_search_service_reuses_cached_terms() {
    let f = Fixture::new();
    for n in 0..5 { f.write(&f.chatgpt, &format!("Kai moved to Lisbon {n}"), "owner_statement"); }
    let search = NativeSearch::new(f.dir().join("missing-local-model"));
    let args = json!({"query":"Kai Lisbon","order":"recent"});
    let first = search.context(&f.store, &f.chatgpt, args.clone(), &Default::default()).unwrap();
    let built = search.term_cache_stats().1;
    let second = search.context(&f.store, &f.chatgpt, args, &Default::default()).unwrap();
    assert_eq!(search.term_cache_stats().1, built);
    assert_eq!(ids(&first), ids(&second));
    assert_eq!(first["pagination"]["matchingRecords"], 5);
}
```

(Add `dir()` and `store` accessors to the fixture if it lacks them.)

- [ ] **Step 2: Run them and confirm they fail to compile.**

- [ ] **Step 3: Implement the interfaces above.** Move the cache, then change it. `Statistics::new` takes the query. Callers pass `&words`.

- [ ] **Step 4: Run all tests.** Every ranking assertion in `tests/garden_compat_search.rs` passes unchanged.

- [ ] **Step 5: Measure.** Add `termCacheRecords` and `termDocumentsBuilt` to each scale row. Run three times and keep the worst p95 of each row:

Run: `cargo run --locked --release --example memory_eval -- --splits dev,seen --scale 1000,10000 --output <scratch>/scale-<n>.json` (n = 1, 2, 3)

Expected: at 10,000 long records, `termDocumentsBuilt` stops rising after the first query. If the worst p95 is still above 250 ms, profile with `cargo build --release` and `samply`, or with timing prints removed before commit. Report the remaining parts as plan 1 did. Do not loosen exactness to meet the target.

- [ ] **Step 6: Commit** the code, then the report.

```bash
git add src tests
git commit -m "perf: exact-text term cache shared by both search tools; statistics for query terms only"
cargo run --locked --release --example memory_eval -- --splits dev,seen --scale 1000,10000 --output evals/memory-v3/scale-no-model.json
git add evals/memory-v3/scale-no-model.json docs/memory-evaluation.md
git commit -m "eval: long-record latency after the term cache rework (worst of three runs in the doc)"
```

---

## Phase D: Service readiness (spec §5)

### Task 7: Concurrent reads and a busy owner

**Files:**
- Modify: `src/service/local.rs:708-760` (`accept_until`, `handle`), `:338-345` (client proof read), the error-code list wherever `MODEL_UNAVAILABLE` is enumerated in docs and contracts
- Test: `tests/garden_service.rs`

**Interfaces:**
- Produces:
  - `const READ_WORKERS: usize = 4;`
  - The accept thread reads `Hello` and answers the owner proof itself, which is cheap. It then passes the connection to a bounded `std::sync::mpsc::sync_channel(READ_WORKERS * 2)` served by `READ_WORKERS` scoped threads. Each worker reads the request, dispatches and writes the response.
  - A full queue gets an immediate `Response` with error code `OWNER_BUSY`.
  - On the client, a timed-out proof read becomes `OWNER_BUSY` ("The owner service is busy; retry shortly"). A wrong proof stays `UNAUTHORIZED`.
  - Writes need no new lock. redb's single write transaction serializes them, and revision checks stay inside it.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn an_authenticated_client_that_stalls_does_not_block_another_client() {
    let fixture = Fixture::new();
    let _owner = fixture.start();
    // A raw peer completes Hello, reads the owner proof, then never sends its request.
    let mut peer = raw_connect(&fixture.endpoint);
    peer.write_all(&frame(&hello_for(&fixture))).unwrap();
    let _proof = read_frame_raw(&mut peer);
    let client = LocalClient::new(fixture.config.clone()).unwrap();
    let started = Instant::now();
    client.call("mother_get_capabilities", &json!({})).unwrap();
    assert!(started.elapsed() < Duration::from_secs(1), "{:?}", started.elapsed());
}

#[test]
fn an_owner_that_never_answers_the_proof_is_reported_busy_not_unauthorized() {
    // Same fake-endpoint pattern as redirected_fake_owner_never_receives_the_bearer_token:
    // a listener that accepts and sleeps.
    let error = fake_silent_owner_call();
    assert_eq!(error.code(), "OWNER_BUSY");
}

#[test]
fn concurrent_writes_with_one_expected_revision_commit_exactly_once() {
    // Two threads, two clients, the same record and expectedRevision: one Ok, one REVISION_CONFLICT.
}
```

`frame`, `hello_for` and `read_frame_raw` are small test helpers. Use a u32 big-endian length plus JSON bytes, as the oversized-peer test already writes. Field names come from `Hello` in `src/service/protocol.rs`. The third test names its assertions in its comment: exactly one `Ok`, and the other error's code is the store's revision-conflict code. Use the code the store already returns.

- [ ] **Step 2: Run them and confirm the first two fail.** Run: `cargo test --locked --test garden_service -- an_authenticated an_owner_that concurrent_writes`

- [ ] **Step 3: Implement.** Use `std::thread::scope`, so workers borrow `&self`. Stopping the service drops the sender, and workers exit when the channel closes.

- [ ] **Step 4: Run all tests and commit.** Update `docs/garden-service.md` (owner decision 9: a small fixed pool) in the same commit.

```bash
git add src/service/local.rs tests/garden_service.rs docs/garden-service.md
git commit -m "feat: owner service serves reads on a fixed worker pool and reports a busy owner"
```

---

### Task 8: Binary vectors and an in-memory vector cache

**Files:**
- Modify: `src/search/cache.rs`, `src/garden/compat_search.rs` (`VECTORS`, `load_cached`, `run` publication, `index_with`, `prune`, `cached_rows`, `index_status`, `reset_index`)
- Test: unit tests in `src/search/cache.rs`, `tests/garden_compat_search.rs`

**Interfaces:**
- Produces:

```rust
// src/search/cache.rs
pub(crate) const FORMAT: u8 = 1;
pub(crate) fn encode(revision: u64, digest: &str, entry: &Entry) -> Result<Vec<u8>>;
pub(crate) fn decode(bytes: &[u8], dimensions: usize) -> Result<(u64, String, Entry)>;
pub(crate) fn limits(dimensions: usize) -> Limits;
pub(crate) struct Limits { pub passages: usize /* 32_000 */, pub bytes: usize /* 32_000 * (dimensions * 4 + 64) */ }
```

The layout is little-endian:

- `b"MV"`, then `FORMAT`;
- `revision: u64`;
- `digest`: 32 raw bytes from the 64-hex SHA-256;
- `partial: u8`;
- `count: u8` (at most 32);
- `dimensions: u16`;
- for each vector: `start: u32`, `end: u32`, `dimensions × f32`.

`decode` rejects a wrong magic, format, length or width.

- New table `garden_v1_vectors_v3`. The first index pass, `reset_index` and `--repair` delete `garden_v1_vectors_v2` (derived). `reset_index` also lists v3.
- `NativeSearch` holds `vectors: Mutex<VectorCache>`, keyed by `(scope, record id)`. It stores `(revision, digest, Arc<Entry>)`, is bounded by `limits(dimensions).bytes` and empties when the scope changes. `load_cached` consults memory first, reads only missing rows from redb and inserts them.
- `MAX_CACHE_BYTES` and `MAX_CACHED_PASSAGES` are replaced by `limits(profile.dimensions)` in publication. The per-entry bound is `limits(..).bytes / 64`.
- **No write transaction without work.** Today `run` (`compat_search.rs:683-731`) opens a write transaction on every model search and parses every vector row to total usage. That serializes hybrid searches behind redb's single writer and would undo Task 7.
  - When nothing was staged, the recheck runs in a read transaction instead: `capture_in` over a fresh read, compared by fingerprint.
  - When rows were staged, publication keeps today's write transaction and fingerprint recheck.
- **Usage totals.** Totals are kept in `garden_v1_index_state` under key `usage:<scope>` as `{"bytes", "passages"}`. They are updated in the same write transaction as every insert, prune and discard. A missing or unparsable usage row is rebuilt by one scan inside that write transaction.
- **Corrupt rows.** A search reads a disk row only when memory lacks that record's entry. A row it reads that fails `decode` gives `cache_unavailable` for that search. Corrupt rows a search does not read affect nothing, and the indexer's prune removes them. The existing test `corrupt_unselected_derived_cache_row_falls_back_without_affecting_canonical_reads` changes accordingly:
  - It is renamed `a_corrupt_vector_row_falls_back_only_when_a_search_reads_it`.
  - It corrupts the searched record's own `garden_v1_vectors_v3` row and still expects `cache_unavailable` and intact canonical reads.
  - It adds that a corrupt row in another scope leaves semantic search working.

- [ ] **Step 1: Write the failing tests**

```rust
// src/search/cache.rs
#[test]
fn vectors_round_trip_and_damaged_rows_are_refused() {
    let entry = Entry { partial: true, vectors: vec![Vector { start: 0, end: 5, values: vec![0.6, 0.8] }] };
    let digest = "ab".repeat(32);
    let bytes = encode(7, &digest, &entry).unwrap();
    let (revision, back, decoded) = decode(&bytes, 2).unwrap();
    assert_eq!((revision, back.as_str(), decoded.partial, decoded.vectors[0].values.clone()), (7, digest.as_str(), true, vec![0.6, 0.8]));
    assert!(decode(&bytes, 3).is_err());
    assert!(decode(&bytes[..bytes.len() - 1], 2).is_err());
    let mut wrong = bytes.clone(); wrong[0] = b'X';
    assert!(decode(&wrong, 2).is_err());
    assert_eq!(limits(1024).bytes, 32_000 * (1024 * 4 + 64));
}
```

```rust
// tests/garden_compat_search.rs
#[test]
fn a_second_search_reads_no_vector_rows_from_disk() {
    // Index with Synthetic, search twice, then corrupt every garden_v1_vectors_v3 row in redb.
    // A third search on the same NativeSearch still uses semantics (served from memory), and a
    // fresh NativeSearch falls back with reason "cache_unavailable".
}

#[test]
fn a_search_with_nothing_to_index_takes_no_write_transaction() {
    // After a first search indexes everything, note search.write_transactions(); two more
    // hybrid searches return semanticUsed true and leave the count unchanged.
}
```

The comments are the assertions. Corrupt rows by reopening the database the way the existing corrupt-row test does. Add `pub fn write_transactions(&self) -> u64` on `NativeSearch`: a counter of the write transactions its search path opened. `index_status` also reports it as `searchWriteTransactions`.

- [ ] **Step 2: Run them and confirm they fail.**

- [ ] **Step 3: Implement.** Keep every recheck in `run`: the fingerprint comparison under the write transaction, and revision and digest equality before use.

- [ ] **Step 4: Run all tests and commit**

```bash
git add src/search/cache.rs src/garden/compat_search.rs tests/garden_compat_search.rs
git commit -m "perf: binary vector rows and an in-memory vector cache sized per vector width"
```

---

## Phase E: Fusion

### Task 9: Reciprocal-rank fusion in hybrid search

**Files:**
- Modify: `src/search.rs` (`Snapshot::response`, `semantic_response_validated`, metadata, stamp), `src/garden/compat_search.rs` (`Encoder` trait), `contracts/mcp-tools.json:132`, `docs/semantic-search.md`
- Test: `tests/garden_compat_search.rs`

**Interfaces:**
- Produces:
  - `pub(crate) const FUSION: &str = "rrf-v1"; pub(crate) const RRF_K: f32 = 60.0;`
  - `trait Encoder { … fn similarity_floor(&self) -> f32 { 0.35 } }`, a default method, so existing synthetic encoders compile unchanged.
  - **Hybrid with a usable index.** The word list is every literal hit, in literal order: phrase, matched pieces, BM25, `updatedAt`, `id`. The meaning list is every record at or above `similarity_floor()`, by similarity, then `updatedAt`, then `id`. Each record's fused score is the sum over the lists it is in of `1 / (RRF_K + rank)`, with rank counted from 1. Sort by phrase first, fused score, `updatedAt`, `id`.
  - **Metadata.** `search.fusion = {"method":"rrf","k":60}` in hybrid with semantics. `search.stages` is `["words"]`, `["words","meaning"]` or `["meaning"]`. `search.similarityFloor` reports the floor in use. In semantic mode with a usable index, `lexicalRanking` and `minimumMatchedUnits` are `null`.
  - The stamp hashes `FUSION` too.
  - The `recallReason` shapes do not change.

- [ ] **Step 1: Write the failing test**

```rust
struct Keyed;
impl Encoder for Keyed {
    fn profile(&self) -> EmbeddingProfile { EmbeddingProfile { version: 1, model: "test:keyed-v1".into(), profile: "test:keyed-v1".into(), dimensions: 2 } }
    fn query(&self, _: &str) -> Result<Vec<f32>> { Ok(vec![1., 0.]) }
    fn passages(&self, text: &str) -> Result<EncodedPassages> {
        let values = if text.contains("rented") { vec![1., 0.] }
                     else if text.contains("apartment") { vec![0.8, 0.6] } else { vec![0., 1.] };
        Ok(EncodedPassages { partial: false, passages: vec![EncodedPassage { start: 0, end: text.len(), values }] })
    }
}

#[test]
fn hybrid_fuses_word_and_meaning_ranks_and_keeps_phrases_first() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("missing-local-model"));
    let words_only = write(&store, &auth, &template, "Keys", "Kai keys: the Lisbon flat has two.");
    let both = write(&store, &auth, &template, "Move", "Kai rented a place in Lisbon.");
    let meaning_only = write(&store, &auth, &template, "Home", "The new apartment by the river.");
    let ask = |query: &str| search.search_with(&store, &auth, json!({"query":query,"mode":"hybrid"}), &Keyed).unwrap();
    let reply = ask("Kai Lisbon flat");
    assert_eq!(ids(&reply), [both.clone(), words_only, meaning_only]);
    assert_eq!(reply["search"]["fusion"], json!({"method":"rrf","k":60}));
    assert_eq!(reply["search"]["stages"], json!(["words","meaning"]));
    let phrase = write(&store, &auth, &template, "Note", "Kai Lisbon flat, unrelated.");
    assert_eq!(ids(&ask("Kai Lisbon flat"))[0], phrase);
    let semantic = search.search_with(&store, &auth, json!({"query":"Kai Lisbon flat","mode":"semantic"}), &Keyed).unwrap();
    assert_eq!(semantic["search"]["lexicalRanking"], Value::Null);
    assert_eq!(ids(&semantic)[0], both);
}
```

Today's order is `[words_only, both, meaning_only]`, so the first assertion fails.

- [ ] **Step 2: Run it and confirm it fails.**

- [ ] **Step 3: Implement.** Remove the interim `literal` comparison (`search.rs:179-183`). Keep the comment that capture relies on phrase-first. Change the `mother_search_context` description's last sentence to: "Hybrid fuses the word ranking with meaning-based matches from an installed local model by reciprocal rank; phrase matches still rank first."

- [ ] **Step 4: Run all tests.** An existing test that asserted the interim order changes only in the expected order. Keep every access, retraction, proposal, cursor and bound assertion.

- [ ] **Step 5: Measure with MiniLM on dev** (`--splits dev,seen`), if the directory exists. Report dev and `seen` hybrid Recall@5 and MRR@5 against `floor-minilm.json`, and the 8 known hard failures. Expected: `bounded-hit-page` still fails: the six records all contain the phrase, and fusion orders them. `pending-not-recallable` still fails: MiniLM keeps the 0.35 floor until Task 11. Remove the "interim" paragraphs from `docs/semantic-search.md`, and describe fusion and the limits that remain.

- [ ] **Step 6: Commit**

```bash
git add src tests contracts/mcp-tools.json docs/semantic-search.md
git commit -m "feat: reciprocal-rank fusion of word and meaning results in hybrid search"
```

---

## Phase F: Models and devices

### Task 10: Spikes (downloads gated)

No product code is committed in this task. Its outputs are `docs/model-profiles.md` and notes in the shared scratch directory.

- [ ] **Step 1: Ask the owner for the downloads.** List each one: host `huggingface.co` and repository, pinned revision (the current `main` commit, recorded at download time), files and approximate size.
  - `intfloat/multilingual-e5-small`: about 470 MB.
  - `microsoft/harrier-oss-v1-0.6b`: about 1.2 GB.
  - `Qwen/Qwen3-Embedding-0.6B`: about 1.2 GB.
  - `Qwen/Qwen3-Reranker-0.6B`: about 1.2 GB.
  - `BAAI/bge-reranker-v2-m3`: about 2.3 GB.
  - A Python virtual environment with `sentence-transformers` and `transformers` from pypi.org: about 1 GB.

  Each yes covers only the downloads named. With no yes, stop the plan after Task 9 and report.

- [ ] **Step 2: Tokenizers.** In a scratch crate outside the repository, using the same `tokenizers` features as `Cargo.toml`, load each `tokenizer.json` and encode three synthetic sentences in each v3 language. Record pass or fail per model. A failure means a features change in `Cargo.toml`, and that change needs a lock regeneration plus the SQLite audit.

- [ ] **Step 3: Reference vectors.** Write `evals/tools/reference_vectors.py`. It takes a model directory, a profile id and an output path. It embeds the six fixed synthetic texts in the script with the upstream reference implementation (`sentence-transformers`, with each model card's documented prompts) and writes `{"profile", "model", "revision", "texts", "vectors", "upstream": {"package", "version"}}`. Run it with `python3 -I` from the virtual environment, per embedding model. Rerankers get `{"pairs", "scores"}` using each model card's scoring recipe.

- [ ] **Step 4: Every loader against Candle.** In the scratch crate, run each candidate through the loader Tasks 11, 13 and 15 will use, and compare against its reference output.

  | Model | Candle path | Output |
  | --- | --- | --- |
  | `multilingual-e5-small` | `bert::BertModel` | mean pooling with `query: ` / `passage: `, L2 |
  | `harrier-oss-v1-0.6b` | `qwen3::Model` | its card's pooling and prompt |
  | `Qwen3-Embedding-0.6B` | `qwen3::Model` | last-token pooling after the end-of-text token, L2 |
  | `Qwen3-Reranker-0.6B` | `qwen3::ModelForCausalLM` | yes/no softmax at the last position |
  | `bge-reranker-v2-m3` | `xlm_roberta::XLMRobertaForSequenceClassification` | one label, sigmoid |

  - Embedding pass: cosine ≥ 0.999 on CPU F32 for every text, and ≥ 0.99 on Metal F16.
  - Reranker pass: scores within 0.01 on CPU, and within 0.02 on Metal.
  - Time 20 passages of 512 tokens on CPU and on Metal for each Large candidate and each reranker.
  - Check whether a Candle release newer than 0.9.2 exposes Gemma3 hidden states. If so, note harrier-270m as measurable.

- [ ] **Step 5: Stop gate.** A candidate that fails CPU parity is dropped from its tier. If a tier (Small, Large, reranker) has no passing candidate, stop and report to the owner. The spec's fallback is ONNX Runtime, which is a new dependency and a spec change. Otherwise write `docs/model-profiles.md`. Per model, give: repository, revision, file names, sizes and SHA-256 from the downloaded files; licence; architecture; width; pooling; prompts; tokenizer result; parity result; and measured speed. Commit it with the script.

```bash
git add docs/model-profiles.md evals/tools/reference_vectors.py
git commit -m "docs: model spike results, pinned revisions and digests from downloaded files"
```

---

### Task 11: Runtime profiles and the Small tier

**Files:**
- Create: `src/embedding/profiles.rs`, `src/garden/model_settings.rs`, `tests/fixtures/embedding-parity/minilm-l6-v2.json`, `tests/fixtures/embedding-parity/e5-small-v1.json`, `tests/model_parity.rs`
- Modify: `src/embedding.rs` (generalize `LocalEmbedder`), `src/garden/compat_search.rs` (`NativeSearch` construction, `scope`, prune), `src/service/local.rs:619` (construction), `src/garden/compat.rs` (capabilities `semanticIndex.model`)
- Test: unit tests in `src/embedding/profiles.rs`, `tests/garden_compat_search.rs`, `tests/model_parity.rs`

**Interfaces:**
- Produces:

```rust
// src/embedding/profiles.rs
pub enum Role { Embedding, Reranker }
pub enum Tier { Legacy, Small, Large, ExtraLarge }
pub enum Architecture { Bert, Qwen3, XlmRobertaClassifier, Qwen3Reranker }
pub enum Pooling { Mean, LastToken, None }
pub struct Asset { pub name: &'static str, pub size: u64, pub sha256: &'static str }
pub struct ModelProfile {
    pub id: &'static str, pub role: Role, pub tier: Tier,
    pub repository: &'static str, pub revision: &'static str, pub license: &'static str,
    pub architecture: Architecture, pub dimensions: usize, pub pooling: Pooling,
    pub query_prefix: &'static str, pub passage_prefix: &'static str,
    pub window_tokens: usize, pub window_overlap: usize, pub max_query_tokens: usize,
    pub similarity_floor: f32, pub assets: &'static [Asset],
}
pub fn profiles() -> &'static [ModelProfile];
pub fn find(id: &str) -> Option<&'static ModelProfile>;
impl ModelProfile { pub fn embedding_profile(&self) -> EmbeddingProfile; }
// src/garden/model_settings.rs (table "garden_model_settings_v1", key "active", JSON value)
pub struct ModelSettings { pub embedding: Option<String>, pub reranker: Option<String>,
                           pub reranker_on_cpu: bool, pub device: DevicePreference }
pub fn read(store: &GardenStore) -> Result<Option<ModelSettings>>;
pub fn write(store: &GardenStore, settings: &ModelSettings) -> Result<()>; // validates ids against profiles(), then calls:
pub fn discard_other_scopes(store: &GardenStore, keep_scope: &str) -> Result<usize>; // vector rows of other scopes + index state, one transaction
// src/garden/compat_search.rs
impl NativeSearch { pub fn for_store(store: &GardenStore, models_root: Option<PathBuf>) -> Self; }
```

- Profile `minilm-l6-v2` (`Tier::Legacy`) carries today's constants. Its `embedding_profile()` must equal today's `embedding::profile()` exactly, so installed MiniLM vectors stay valid.
- Profile `e5-small-v1` (`Tier::Small`, `Architecture::Bert`, mean pooling, width 384) uses `query_prefix "query: "` and `passage_prefix "passage: "`, with windows of 256 tokens and an overlap of 32. Its revision, assets and `similarity_floor` come from `docs/model-profiles.md` and step 5.
- **No stored settings.** This is every existing Garden: behaviour is exactly today's, MiniLM from `embedding::model_directory()`. Runtime upgrades change nothing.
- **Directories.** A profile's directory is `<models root>/<profile id>`. The root is `config::data_directory()/models` unless `MOTHER_MODELS_DIR` is set; `MOTHER_MODEL_DIR` still applies only to the legacy profile.
- **Loading.** `LocalEmbedder::load(dir, profile, device)` verifies the profile's own assets. The fixed `[CLS]` and `[SEP]` id checks become per-profile special tokens read from the tokenizer.
- **Switching.** `write` stores the new settings and deletes vector rows of every other scope plus `garden_v1_index_state` in one transaction. The service is stopped for this, as for `semantic-index`. A `NativeSearch` built for one profile never scores vectors of another, because the scope includes the profile fingerprint and its in-memory cache empties on scope change.
- **Capabilities.** `semanticIndex.model` gains `profileId` and `tier`.
- **Graph preparation.** Read `mother garden index` (`src/garden_cli.rs`, `Index`). If it embeds with the fixed MiniLM profile, make it use the stored active profile through the same `for_store` path. Otherwise record in `docs/model-profiles.md` why it needs no change.

- [ ] **Step 1: Write the failing tests**

```rust
// src/embedding/profiles.rs
#[test]
fn the_legacy_profile_keeps_existing_vectors_valid_and_every_profile_is_complete() {
    assert_eq!(find("minilm-l6-v2").unwrap().embedding_profile(), crate::embedding::profile());
    for p in profiles() {
        assert!(!p.assets.is_empty() && p.assets.iter().all(|a| a.size > 0 && a.sha256.len() == 64), "{}", p.id);
        assert_eq!(p.revision.len(), 40, "{}", p.id);
        assert!(matches!(p.role, Role::Reranker) || p.dimensions > 0, "{}", p.id);
    }
    assert!(find("e5-small-v1").is_some());
}
```

```rust
// tests/garden_compat_search.rs
#[test]
fn switching_profile_discards_other_vectors_and_never_mixes_widths() {
    // Index with Synthetic (width 2), search once so the in-memory cache holds width-2 vectors,
    // then call model_settings::discard_other_scopes with a width-3 synthetic encoder's scope.
    // The vector table holds no width-2 rows and index state is gone. A search on the same
    // NativeSearch through the width-3 encoder never scores a width-2 vector: it returns
    // semanticUsed false with reason "index_incomplete" before indexing, true after.
}
```

`write` validates ids against `profiles()`, so this test uses `discard_other_scopes` directly.

```rust
// tests/model_parity.rs
#[test]
#[ignore = "needs MOTHER_PARITY_MODEL_DIR and MOTHER_PARITY_PROFILE with verified real assets"]
fn installed_profile_matches_upstream_reference_vectors() {
    // Load the profile from the env directory and embed the fixture texts with the query and
    // passage paths the fixture names. Cosine against the fixture vector is >= 0.999 per text
    // on CPU. Report the minimum.
}
```

- [ ] **Step 2: Run them and confirm they fail.**

- [ ] **Step 3: Implement the interfaces.** Copy the e5-small digests and sizes from `docs/model-profiles.md`. Copy the parity fixtures produced in Task 10 into `tests/fixtures/embedding-parity/`.

- [ ] **Step 4: Run the opt-in parity test for both profiles.** Expected: PASS, with the minimum cosine printed.

Run: `MOTHER_PARITY_MODEL_DIR=<e5 dir> MOTHER_PARITY_PROFILE=e5-small-v1 cargo test --locked --test model_parity -- --ignored`

- [ ] **Step 5: Provisional floor.** Add `MOTHER_EVAL_PROFILE` to the eval model lane (`examples/memory_eval.rs`). It defaults to `minilm-l6-v2` and is recorded under `lanes.learnedRetrieval.profile`. Run the e5 lane with `--splits dev,seen`. Set `similarity_floor` to the smallest value at which every dev no-evidence case's best similarity falls below the floor, rounded up to 0.01. Do the same for `minilm-l6-v2`, replacing its 0.35, and report what that costs in dev Recall@5. Report the status of `pending-not-recallable`.

- [ ] **Step 6: Run all checks and commit**

```bash
git add src tests examples
git commit -m "feat: runtime embedding profiles, stored active choice, multilingual e5-small tier"
```

---

### Task 12: `mother garden model install | status | use`

**Files:**
- Create: `src/model_install.rs`, `tests/model_install.rs`
- Modify: `src/garden_cli.rs` (new `Model(ModelArgs)` subcommand, kept in its own struct like `SemanticIndexArgs`), `src/lib.rs`, `docs/setup.md`, `docs/semantic-search.md`

**Interfaces:**
- Produces:

```rust
// src/model_install.rs
pub trait Fetch { fn fetch(&self, url: &url::Url, offset: u64, sink: &mut dyn std::io::Write) -> Result<u64>; }
pub struct HttpsFetch; // ureq agent, redirects off, follows at most 5 by hand
pub const ALLOWED_HOSTS: &[&str] = &["huggingface.co"]; // plus any subdomain of huggingface.co or hf.co
pub enum Source<'a> { Remote(&'a dyn Fetch), Directory(&'a std::path::Path) }
pub fn install(profile: &ModelProfile, source: Source<'_>, root: &std::path::Path) -> Result<std::path::PathBuf>;
pub fn status(root: &std::path::Path, store: Option<&GardenStore>) -> Result<serde_json::Value>;
```

- **CLI.** The commands are:
  - `mother garden model install <profile> [--from <dir>] [--models-dir <dir>]`
  - `mother garden model status [--db <path>] [--models-dir <dir>]`
  - `mother garden model use <profile> --db <path> [--reranker <id> | --no-reranker] [--reranker-on-cpu] [--device auto|cpu]`

  `use` refuses a profile that is not installed and verified.
- **Install.**
  - URLs are `https://huggingface.co/<repository>/resolve/<revision>/<file>`.
  - Bytes go to `<root>/.staging-<profile>/<file>.part`. A rerun resumes with a `Range` request from the part's length, and a server that ignores the range starts over.
  - Bytes past the pinned size abort that file.
  - After every file passes size and SHA-256, rename the staging directory to `<root>/<profile id>` in one step. An existing verified destination is left as is and reported.
  - `--from` copies, then verifies, through the same staging path, with no network.
- **Redirects.** Only `https` hosts that are exactly `huggingface.co`, or end in `.huggingface.co` or `.hf.co`, are followed. Anything else is an error naming the host.
- **Status.** Report every profile, installed and verified or not, the active selection from the store when `--db` is given, the device that `device::select` reports (after Task 14; `"cpu"` before), and a suggested tier: Large when a GPU is available, else Small.

- [ ] **Step 1: Write the failing tests** with a synthetic `ModelProfile` of two small files and a fake `Fetch` that serves bytes from memory and can be told to fail mid-file, send extra bytes, redirect elsewhere or ignore ranges.

```rust
#[test] fn a_verified_install_publishes_the_directory_in_one_step() { /* files present only after success; no .staging left */ }
#[test] fn an_interrupted_download_resumes_and_a_wrong_digest_never_publishes() { /* first fetch fails at byte 3; second resumes with offset 3; tampered bytes give an error naming the file and no profile directory */ }
#[test] fn extra_bytes_and_off_list_redirects_are_refused() { /* error names the file or host */ }
#[test] fn install_from_a_directory_needs_no_network() { /* Source::Directory with a Fetch that panics if called */ }
#[test] fn use_refuses_an_uninstalled_profile_and_status_reports_the_active_one() { /* through the CLI binary, as tests/garden_cli.rs runs it, in a temp root */ }
```

The comment in each test body is its assertions.

- [ ] **Step 2: Run and confirm they fail.**

- [ ] **Step 3: Implement.** `HttpsFetch` is used only by the CLI. No test constructs it.

- [ ] **Step 4: Install e5-small for real** into a temporary `--models-dir`. Its download was already approved in Task 10, so reuse that yes only for those same files. Then check `status`.

- [ ] **Step 5: Document** in `docs/setup.md` and `docs/semantic-search.md`. Cover the commands; that only the install command touches the network; what is sent (file requests only, never memory text); and the replaced "no install workflow" text (owner decision 1).

- [ ] **Step 6: Run all checks and commit**

```bash
git add src tests docs
git commit -m "feat: owner model install, status and use commands with pinned, verified, resumable downloads"
```

---

### Task 13: Qwen3 loader and the Large tier

**Files:**
- Create: `src/embedding/qwen3.rs`, `tests/fixtures/embedding-parity/harrier-0.6b-v1.json`, `tests/fixtures/embedding-parity/qwen3-embedding-0.6b-v1.json`
- Modify: `src/embedding/profiles.rs`, `src/embedding.rs` (dispatch on `Architecture`)

**Interfaces:**
- Produces: `pub(crate) struct Qwen3Embedder` implementing `Encoder`. It holds `Mutex<candle_transformers::models::qwen3::Model>`, because `forward` takes `&mut self`. It clears the key-value cache before every forward. It appends the end-of-text token, pools the last token and L2-normalizes.
  - Query text is `profile.query_prefix + text`; the prefix is the exact instruction prompt from `docs/model-profiles.md`.
  - Passages use `passage_prefix`, with windows of 512 tokens and an overlap of 64, at most 32.
  - One loader serves any Qwen3 size; nothing in it names 0.6B.
  - Profiles `harrier-0.6b-v1` and `qwen3-embedding-0.6b-v1` (`Tier::Large`, width 1024) come from `docs/model-profiles.md`.

- [ ] **Step 1: Write the failing test.** Extend the profile completeness test to require both Large profiles, and add one unit test:

```rust
#[test]
fn qwen3_query_text_carries_the_profile_prompt_and_ends_with_end_of_text() {
    // Using a tokenizer built in-memory from a tiny synthetic vocabulary (tokenizers::models::wordlevel),
    // Qwen3Embedder::token_ids(profile, "where is kai") starts with the prompt's ids and ends with the
    // end-of-text id. No weights are loaded.
}
```

- [ ] **Step 2: Run and confirm it fails.**

- [ ] **Step 3: Implement.** Expose `token_ids` as `pub(crate)` for the test.

- [ ] **Step 4: Run the opt-in parity test** for both Large profiles on CPU. Expected: minimum cosine ≥ 0.999.

- [ ] **Step 5: Provisional floors and dev measurement.** Use the same rule as Task 11 step 5. Run both Large profiles with `--splits dev,seen`, and report dev Recall@5, cross-language and mixed Recall@5, and no-evidence counts.

- [ ] **Step 6: Run all checks and commit**

```bash
git add src tests
git commit -m "feat: Qwen3 embedding loader and the multilingual Large tier"
```

---

### Task 14: GPU features, device selection and the changed checks

**Files:**
- Modify: `Cargo.toml` (`[features]`), `Cargo.lock`, `src/embedding/device.rs` (new), `src/embedding.rs`, `src/embedding/qwen3.rs`, `src/garden/compat_search.rs`, `src/garden/compat.rs` (capabilities), `.github/workflows/ci.yml`, `AGENTS.md`, `docs/setup.md`, `docs/validation.md`

**Interfaces:**
- Produces:

```toml
[features]
default = []
metal = ["candle-core/metal", "candle-nn/metal", "candle-transformers/metal"]
cuda = ["candle-core/cuda", "candle-nn/cuda", "candle-transformers/cuda"]
```

```rust
// src/embedding/device.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DevicePreference { Auto, Cpu }
pub struct DeviceChoice { pub device: candle_core::Device, pub name: &'static str, pub fallback_reason: Option<String> }
pub fn select(preference: DevicePreference) -> DeviceChoice; // MOTHER_DEVICE=cpu also forces CPU
pub fn dtype(choice: &DeviceChoice, profile: &ModelProfile) -> candle_core::DType; // F16 on metal/cuda for Qwen3, else F32
```

- `select(Auto)` tries Metal under `feature = "metal"`, then CUDA under `feature = "cuda"`, then CPU. A failed initialisation returns CPU with `fallback_reason`.
- A device error inside `query`, `passages` or reranker scoring maps to `MODEL_UNAVAILABLE`, and the search falls back with `embedding_failed` or `reranker_failed`.
- Capabilities report `semanticIndex.device = {"name", "fallbackReason"}`. Search metadata reports `search.device` whenever a model ran.
- The vector scope stays a function of the profile alone, never the device, so an index built on Metal serves a CPU search and the reverse. A unit test asserts that `scope()` takes no device input: `scope(&profile)` is unchanged, and it is the only scope constructor.
- **New required checks** (owner decision 5). These replace the clippy line in AGENTS.md and `ci.yml`:
  - All OSes: `cargo clippy --locked --all-targets -- -D warnings`.
  - macOS only: `cargo clippy --locked --all-targets --features metal -- -D warnings` and `cargo build --release --locked --features metal`.
  - CUDA: a CI job in an `nvidia/cuda:*-devel` container running `CUDA_COMPUTE_CAP=80 cargo check --locked --features cuda`, if it builds on hosted runners. If it cannot, for reasons outside this code, remove the job, and record the CUDA compile check as owner-run in `docs/validation.md`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn forcing_cpu_and_a_failed_gpu_both_give_cpu_with_a_reason() {
    assert_eq!(select(DevicePreference::Cpu).name, "cpu");
    // Under neither GPU feature, Auto also gives "cpu" and a reason naming the missing feature.
    #[cfg(not(any(feature = "metal", feature = "cuda")))]
    assert!(select(DevicePreference::Auto).fallback_reason.unwrap().contains("feature"));
}
```

```rust
// tests/garden_compat_search.rs
#[test]
fn an_encoder_failing_mid_search_falls_back_without_an_error() {
    // An Encoder whose query() returns MODEL_UNAVAILABLE after indexing succeeded: hybrid
    // search returns Ok with effectiveMode "literal" and reason "embedding_failed".
}
```

- [ ] **Step 2: Run and confirm the first fails to compile.**

- [ ] **Step 3: Implement.** Update the lock with a single `cargo check --features metal`, without `--locked`. Cargo resolves the lock for every feature of this package, so the CUDA crates are added too. Do not run `cargo generate-lockfile` or `cargo update`: they re-resolve every caret dependency. `git diff Cargo.lock` must only add packages, with no version changes. Then run the SQLite audit, which must print `0`, for default features and for `--features metal`.

- [ ] **Step 4: Verify on this Mac.** Run the new checks, both Large parity tests and `e5-small-v1` with `MOTHER_DEVICE` unset on a `--features metal` build. Expected: minimum cosine ≥ 0.99 on Metal F16. Record CPU and Metal p50 for one query and for 32 passages.

- [ ] **Step 5: Write the owner's CUDA check** in `docs/validation.md`. Cover the build command, the parity test command and what to report back. Mark CUDA "not yet qualified".

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml Cargo.lock src .github/workflows/ci.yml AGENTS.md docs
git commit -m "feat: Metal and CUDA features with device selection and CPU fallback; checks per platform"
```

---

### Task 15: The reranker

**Files:**
- Create: `src/rerank.rs`, `tests/fixtures/embedding-parity/qwen3-reranker-0.6b-v1.json`, `tests/fixtures/embedding-parity/bge-reranker-v2-m3-v1.json`
- Modify: `src/embedding/profiles.rs`, `src/search.rs` (rerank step, metadata), `src/garden/compat_search.rs` (load and warm in the background, `search_with_reranker`), `src/garden/compat.rs` (capabilities)
- Test: unit tests in `src/rerank.rs`, `tests/garden_compat_search.rs`, `tests/model_parity.rs`

**Interfaces:**
- Produces:

```rust
// src/rerank.rs
pub trait Reranker: Send + Sync {
    fn id(&self) -> &str;
    fn floor(&self) -> f32;
    fn score(&self, query: &str, passage: &str) -> Result<f32>;
}
pub(crate) const RERANK_CANDIDATES: usize = 20;
pub(crate) const RERANK_BUDGET: std::time::Duration = std::time::Duration::from_millis(600);
pub(crate) struct Candidate { pub ordinal: usize, pub passage: String }
pub(crate) struct RerankReport { pub candidates: usize, pub rescored: usize, pub dropped: usize, pub reason: Option<&'static str> }
/// Re-scores candidates best-first until `deadline`, drops rescored ones below `floor()`,
/// and returns the new order: rescored by score, then the rest in their incoming order.
pub(crate) fn rerank(candidates: Vec<Candidate>, query: &str, reranker: &dyn Reranker,
                     deadline: std::time::Instant) -> (Vec<usize>, RerankReport);
impl NativeSearch {
    pub fn search_with_reranker(&self, store: &GardenStore, auth: &Auth, args: Value,
                                encoder: &dyn Encoder, reranker: &dyn Reranker) -> Result<Value>;
}
```

- The reranker sees the top `RERANK_CANDIDATES` non-phrase records of the fused list (or the semantic list in semantic mode). Each candidate's passage is its best semantic passage when it has one, else the title plus the first 2,000 bytes of content. Phrase records stay first and are not re-scored. The reranker never adds a record.
- **Qwen3 reranker.** `Qwen3-Reranker-0.6B` runs through `qwen3::ModelForCausalLM`, using the prompt template from `docs/model-profiles.md`. Its score is the softmax probability of "yes" over "yes" and "no" at the last position.
- **XLM-RoBERTa reranker.** `bge-reranker-v2-m3` runs through `xlm_roberta::XLMRobertaForSequenceClassification` with one label, and its score is the sigmoid of the logit.
- **Defaults.** On by default when the device is a GPU and a reranker is selected. On CPU it runs only when `reranker_on_cpu` is set.
- **Warm-up.** The service loads the reranker on a background thread at start. Until it is ready, searches skip it with reason `reranker_loading`. A scoring error skips it with `reranker_failed`, and a missed deadline sets `time_budget` on the report.
- **Metadata.** `search.reranker = {"profile", "candidates", "rescored", "dropped", "floor", "reason"}`, or `null` when none is selected. `search.stages` appends `"rerank"` only when `rescored > 0`. Capabilities report `semanticIndex.reranker = {"profile", "state", "onCpu"}`.
- **Pagination.** Cursors are offsets into one ranking, and a time budget or `reranker_loading` can make two page requests rerank differently. The stamp therefore also hashes the reranker profile, `rescored`, `dropped`, `reason` and the ids of the reranked top candidates in their new order. A continuation whose rerank came out differently gets `CURSOR_STALE`, never a page with duplicates or gaps.

- [ ] **Step 1: Write the failing tests**

```rust
// src/rerank.rs
struct ByLength;
impl Reranker for ByLength {
    fn id(&self) -> &str { "test:length" }
    fn floor(&self) -> f32 { 0.1 }
    fn score(&self, _: &str, passage: &str) -> Result<f32> { Ok(passage.len() as f32 / 100.0) }
}
#[test]
fn reranking_reorders_drops_below_floor_and_never_adds() {
    let c = |o, p: &str| Candidate { ordinal: o, passage: p.into() };
    let (order, report) = rerank(vec![c(0, "short"), c(1, &"long ".repeat(10)), c(2, "x")], "q", &ByLength,
                                 std::time::Instant::now() + std::time::Duration::from_secs(1));
    assert_eq!(order, [1]); // "short" scores 0.05 and "x" 0.01, both below 0.1
    assert_eq!((report.candidates, report.rescored, report.dropped), (3, 3, 2));
}
#[test]
fn an_expired_budget_leaves_the_rest_in_fused_order() {
    let c = |o| Candidate { ordinal: o, passage: "long enough passage text".into() };
    let (order, report) = rerank(vec![c(0), c(1), c(2)], "q", &ByLength, std::time::Instant::now());
    assert_eq!(order, [0, 1, 2]);
    assert_eq!((report.rescored, report.reason), (0, Some("time_budget")));
}
```

```rust
// tests/garden_compat_search.rs
#[test]
fn a_reranker_still_loading_is_skipped_with_a_reason() {
    // NativeSearch::for_store over settings selecting a reranker whose directory is a slow
    // synthetic loader (a test Reranker factory that blocks 2 s): the first hybrid search returns
    // within 1 s, search.reranker.reason == "reranker_loading", and stages has no "rerank".
}
#[test]
fn a_continuation_after_a_different_rerank_is_stale_not_shuffled() {
    // limit 2 over five fused records with a reranker that rescores all on the first call and
    // exceeds the budget on the second (an AtomicBool switches it to sleeping past the deadline):
    // the cursor from page 1 gives error code CURSOR_STALE. With the reranker unchanged, the same
    // cursor gives page 2 with no id from page 1.
}
#[test]
fn the_reranker_reorders_within_fused_results_and_phrases_stay_first() {
    // Keyed encoder plus ByLength-style reranker through search_with_reranker: the phrase record is
    // first; the others follow the reranker's order; matchingRecords never exceeds the fused count.
}
```

The comments are the assertions. For the loading test, add a `pub fn with_reranker_loader(self, loader: Box<dyn FnOnce() -> Result<Box<dyn Reranker>> + Send>) -> Self` on `NativeSearch`. The service uses it with the real loader; the test uses a slow one.

- [ ] **Step 2: Run and confirm they fail.**

- [ ] **Step 3: Implement.** Add both reranker profiles from `docs/model-profiles.md`.

- [ ] **Step 4: Opt-in reranker parity.** Scores must be within 0.01 of the reference for each fixture pair, on CPU and on Metal.

- [ ] **Step 5: Run all checks and commit**

```bash
git add src tests
git commit -m "feat: time-budgeted reranker over fused results, on by default with a GPU"
```

---

## Phase G: Calibration and documentation

### Task 16: Calibrate on dev, read holdout-final once, document

**Files:**
- Modify: `src/search.rs` (`RRF_K`), `src/rerank.rs` (`RERANK_BUDGET`, `RERANK_CANDIDATES`), `src/embedding/profiles.rs` (floors only)
- Modify: `examples/memory_eval/{mod,scale}.rs`, `examples/memory_eval.rs` (reranker lane, model scale rows)
- Create: `evals/memory-v3/final-*.json`
- Modify: `docs/semantic-search.md`, `docs/context-retrieval.md`, `docs/memory-evaluation.md`, `docs/setup.md`, `docs/garden-service.md`, `docs/validation.md`, `docs/model-profiles.md`, `AGENTS.md`, `docs/CHANGELOG.md`

- [ ] **Step 1: Eval lanes for the reranker and model scale.**
  - Reranker lane: add `MOTHER_EVAL_RERANKER_DIR`, `MOTHER_EVAL_RERANKER_PROFILE` and `MOTHER_EVAL_DEVICE`. The lane records the reranker profile, revision and device, and per-case `search.reranker`.
  - Model scale rows: with a model selected, `--scale` adds hybrid rows. The eval indexes the synthetic records through `index_with`, using an eval-only `Encoder` that returns deterministic unit vectors of the profile's width under the real profile's `EmbeddingProfile`. Indexing time is thus not the measure. It fills 32,000 passages at 10,000 records. Queries go through the real encoder, and through the reranker when selected.
  - Test: `scale::measure_with_model` is not unit-tested with a real model. Add a test that the eval-only encoder's vectors are unit length and deterministic.

- [ ] **Step 2: Calibrate on dev only.**
  - Per tier: pick the winner by dev Recall@5, with ties going to the smaller download.
  - `RRF_K` in {20, 60, 100}.
  - Similarity floors, by the Task 11 rule.
  - Reranker: pick by dev MRR@5. Its floor is the smallest value that keeps every dev no-evidence case empty. Pick `RERANK_BUDGET` in {300, 600, 1000} ms and `RERANK_CANDIDATES` in {10, 20, 30}, the smallest that keeps dev MRR@5 within 0.005 of the best.

- [ ] **Step 3: Record the final reports, once.** Run every lane with all four splits, and run the no-model and MiniLM lanes again at the Task 2 commit in a temporary `git worktree` for the before numbers. Read `holdout-final` now. Change no code afterwards. Lanes:
  - no model;
  - Small winner on CPU;
  - Large winner on CPU;
  - Large winner on Metal with the reranker;
  - the scale rows for each, three runs per row with the worst kept.

  Write the reports as `evals/memory-v3/final-<lane>.json`.

- [ ] **Step 4: Document.**
  - `docs/memory-evaluation.md`: every target in Global Constraints with its measured value per split, the 8 known hard failures' status, and named remaining failures.
  - `docs/semantic-search.md`: stages, fusion, profiles, floors, reranker, devices and limits.
  - `docs/context-retrieval.md`: get_context filtering with the shared floor.
  - `docs/setup.md`: install, choose and verify a model, and build with Metal or CUDA.
  - `docs/garden-service.md`: worker pool, `OWNER_BUSY` and reranker warm-up.
  - `docs/validation.md`: what ran, on which machine, and what did not (Linux, Windows, CUDA, real hosts).
  - `docs/model-profiles.md`: winners and measured speed.
  - AGENTS.md: model install rule and checks.
  - `docs/CHANGELOG.md`: one dated entry.
  - Whether the Extra large tier is worth building: compare Large to the targets and say so. Do not build it here.

- [ ] **Step 5: Run the required checks** (Task 14's set) and the SQLite audit.

- [ ] **Step 6: Commit**

```bash
git add src examples evals/memory-v3 docs AGENTS.md
git commit -m "eval: calibrate on dev and record final v3 results; document hybrid recall"
```
