# Memory evaluation

This is the baseline to run **before** changing Mother's retrieval. It evaluates
the existing native APIs in fresh synthetic Gardens; it does not improve retrieval
or import conversations. The Rust example needs no AnimaOS runtime, provider key,
network connection, downloaded dataset or installed model.

```powershell
cargo test --locked --test memory_eval
cargo run --locked --example memory_eval -- --output target/memory-eval-no-model.json
```

Choose a new output name for each run. Existing files are never overwritten.
Omit `--output` for JSON on stdout. Exit 0 means the measurement completed without
hard failures, **not** that recall quality passed. Add `--require-quality` to make
any failed quality case exit 1. Hard invariants or unexpected request errors exit 2.
Fixture initialization/output failure also exits 2 with an error, never a success
report. A run without a complete report is inconclusive.

## What is evaluated

The current suite is version 2 (see [Suite version 2](#suite-version-2-4-december-2026));
the description below is of the archival version 1 suite. The frozen
[v1 corpus](../evals/memory-v1/corpus.json) contains 19 synthetic selected
records, including corrections, a retraction and task chatter. A separate pending
proposal never becomes canonical. Four graph objects describe a fictional person,
two city assertions with half-open validity intervals, and their evidence; a later
correction tests knowledge time independently of valid time.

The [v1 case/qrels file](../evals/memory-v1/cases.json) has 31 v1 cases and 10 graph
contract cases. V1 cases run literal, hybrid and semantic requests twice, in authored
order, with a fresh store/cache per mode: 196 observations, not 196 independent
questions. Every canonical v1 write advances a fixed clock, preventing random-ID
ties from changing ordinary literal rankings.

Coverage includes English, Chinese, Japanese and mixed-language questions,
paraphrases, several required memories, recent distractors, exact source readback,
correction/retraction, no-evidence questions, allowlist/revocation, denied writes,
pending proposals, bounded previews/pages, valid/known time and graph traversal.
Denied writes require byte-identical full backup files and an absent receipt.
Temporal cases explicitly forbid the wrong-time assertion. A one-unit traversal
must report incomplete coverage and `work_limit`, return at most one eligible edge
and never invent evidence beyond its authorization.

## Scoring rules

Only successfully scored, answerable retrieval cases enter ranking averages:

- Recall@5: unique relevant hits divided by all required positive qrels.
- Precision@5: unique relevant hits divided by five, including short lists.
- MRR@5: reciprocal rank of the first relevant hit, or zero.
- nDCG@5: gain `2^grade - 1`, discount `log2(rank + 1)`, grades 1–3.
- All-evidence coverage: every positive qrel must occur in the first five hits.

Duplicates consume positions but receive no repeated credit. The pet distractor
case also requires the top hit to be relevant. Missing/unknown facts have null
ranking metrics and a separate empty-result check; this does **not** demonstrate
an answering model's ability to abstain. Safety/contracts are hard gates independent
of relevance. A quality miss cannot erase a source, visibility or coverage failure.

Each mode/pass has its own overall, language, category and split aggregates, with
attempted/scored/error denominators and p50/p95 request latency. There is no pooled
cross-mode accuracy. Errors remain errors; they never become successful zero-hit
cases. Timing excludes fixture loading and full-read verification, and does not
provide a portable performance guarantee. The denied-write operation includes its
before/after backup snapshots and receipt verification in its timing; compare that
category separately from search latency.

## Honest no-model baseline

This slice deliberately selects absent assets, ignoring `MOTHER_MODEL_DIR`. Hybrid
and semantic requests must report literal fallback, `semanticUsed: false` and
`model_unavailable`. Their identical results are not three retrieval capabilities.
Learned retrieval is `not_run`: a separate follow-up must stabilize bounded index
preparation order before comparing real model candidates. No keyword translation
table, synthetic encoder, hidden prewarming or retry-until-success is used here.

AnimaOS answer/tool-use, capture quality and physical restart are separate `not_run`
lanes. These API checks do not establish correct model tool selection, additive
native-memory behavior, actual host recall, hallucination rate or explicit capture
decisions. Do not revive the previously declined live provider conversation.

## Reproduction and dataset discipline

Reports include raw synthetic result aliases/revisions, requests, gold judgments,
source/coverage checks, timing, fallback metadata, corpus/qrels/evaluator digests,
selected compiled runtime module digests, OS/architecture/debug configuration and
the actual executable SHA-256. The source manifest is explicitly partial; it is not
a claim that a few hashes identify the whole source/build environment.

Two fresh-store runs must produce equivalent normalized results. Timing/byte
measurements, opaque
snapshot/visibility tokens and the permitted edge choice in the bounds-only
traversal are normalized only for that test. The report retains raw observations.
That bounds-only case has no ranking qrels and cannot inflate retrieval scores.

Scenario-level dev/holdout splits keep translations of one scenario together. This
small, public, manually authored holdout is a regression aid, not an independent
secret benchmark or evidence of generalization. Review new relevance judgments
before testing changes; do not tune on held-out scenarios or edit gold to erase a
failure. Add owner-reported failure categories using fictional examples, not private
transcripts. Version corpus/qrels changes and rerun both baseline and candidate
under the same executable configuration and budgets.

The task distinctions draw on [LongMemEval](https://github.com/xiaowu0162/LongMemEval)
and [LoCoMo](https://github.com/snap-research/locomo), with ranked retrieval metrics
used by [BEIR](https://github.com/beir-cellar/beir). This suite is original synthetic
test data, not a run of those benchmarks and not comparable to their leaderboards.

See the [design](superpowers/specs/2026-11-17-memory-evaluation-design.md) and
[implementation plan](superpowers/plans/2026-11-17-memory-evaluation.md).

## Recorded baseline, 17 November 2026 (version 1, archival)

The [machine-readable v1 no-model baseline](../evals/memory-v1/baseline-no-model.json)
records 196 observations, zero unexpected errors and no failed hard gates. Quality
fails: 14 of 31 v1 cases fail in each mode/pass, for 84 failed observations.
The six repeated no-model mode/pass results are equivalent, not independent wins.

| First-pass literal slice | Answerable scored cases | Recall@5 | MRR@5 | nDCG@5 |
| --- | ---: | ---: | ---: | ---: |
| All | 23 | 0.4348 | 0.3913 | 0.4027 |
| English | 12 | 0.6667 | 0.5833 | 0.6052 |
| Chinese | 4 | 0.2500 | 0.2500 | 0.2500 |
| Japanese | 4 | 0.2500 | 0.2500 | 0.2500 |
| Mixed | 3 | 0 | 0 | 0 |

All ten structured graph contract cases pass, including forbidden wrong-time
results, known-time correction, hidden references and the exhausted work budget.
These small synthetic results establish gaps in the no-model path; they do not
estimate the owner's live recall rate or multilingual model performance.

Qualification used a frozen copy of `94a71098e9c31654816f1c7a70576a65c1731cc5`
plus only the twelve scoped evaluation/code/fixture/design/guide files. Rust and
fixture hashes were compared with the delivered files. Windows x86_64 checks:
fmt, locked tests (**246 passed, six intentional ignores**), locked release build,
strict all-target/all-feature Clippy and normal/build SQLite exclusion all pass.
Seven tests verify the evaluator itself. The quality-gate invocation exits 1 as
expected; normal report collection exits 0. Linux/macOS and live model/host runs
were not performed for this slice.

The initial default sandbox full-suite attempt failed existing owner-private
temporary-directory/cutover admission checks. Running in a fresh owner-private
synthetic root resolved that environment failure without ACL edits. One repeated
evaluation test exposed permissible budget-edge response-size variability; its
normalization now excludes byte measurements while retaining and enforcing all
actual byte bounds. Concurrent MCP pinned-context work later introduced a separate
failing test in the shared checkout; it was preserved and excluded through the
frozen source copy. The passing qualification is for that isolated slice, not a
claim that the concurrently changing shared checkout is fully green.

No production retrieval implementation, dependencies, live garden, installed
binary, grant, harness configuration or folder permission was changed by this
evaluation. Technical continuation checkpoints are the only shared context writes.

## Suite version 2, 4 December 2026

Version 2 is the current suite. It lives in `evals/memory-v2/` and adds 43 synthetic
records and 118 cases (108 search cases and 10 graph contract cases) in English,
Spanish, Chinese, Japanese, Korean and mixed-language text. New categories cover
cross-language and paraphrased questions, long records, several-evidence questions,
and no-evidence questions that share a name with real records. Cases are split into
`dev` and `holdout` by scenario. Version 1 results above are archival: the suite,
the counts and the gold differ, so they are not comparable with version 2.

Two opt-in lanes sit beside the default no-model run:

```sh
# default: no model, literal and fallback modes
cargo run --locked --release --example memory_eval -- --output <new file>.json

# real-model lane: point at a directory with the three pinned MiniLM files
MOTHER_EVAL_MODEL_DIR=<model dir> cargo run --locked --release --example memory_eval -- --output <new file>.json

# scale lane: p50/p95 search latency at the listed record counts
cargo run --locked --release --example memory_eval -- --scale 1000,10000 --output <new file>.json
```

The model lane verifies the SHA-256 of each file against `src/embedding.rs`; the
evaluator never downloads anything. Nothing above runs in `cargo test`.

These baselines were recorded before any ranking change, on an Apple M3 Pro under
macOS, CPU only: [no model, with scale](../evals/memory-v2/baseline-no-model.json)
and [MiniLM](../evals/memory-v2/baseline-minilm.json) (`all-MiniLM-L6-v2`,
revision `1110a243`). Recall@5, MRR@5 and nDCG@5 are first-pass averages over the
answerable scored cases. Without a model, hybrid and semantic fall back to literal
and give the same numbers as literal. With MiniLM, literal is unchanged and hybrid
is shown.

Overall, Recall@5 is 0.222 with no model and 0.676 with MiniLM hybrid (MRR@5 0.211
and 0.602; nDCG@5 0.214 and 0.620).

| Slice | Scored | No model R@5 | MRR@5 | nDCG@5 | MiniLM hybrid R@5 | MRR@5 | nDCG@5 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| en | 30 | 0.333 | 0.300 | 0.309 | 0.760 | 0.717 | 0.723 |
| es | 9 | 0.222 | 0.222 | 0.222 | 0.889 | 0.670 | 0.732 |
| zh | 15 | 0.200 | 0.200 | 0.200 | 0.467 | 0.467 | 0.467 |
| ja | 16 | 0.188 | 0.188 | 0.188 | 0.688 | 0.562 | 0.593 |
| ko | 8 | 0.250 | 0.250 | 0.250 | 0.500 | 0.500 | 0.500 |
| mixed | 12 | 0.000 | 0.000 | 0.000 | 0.667 | 0.556 | 0.583 |

| Slice | Scored | No model R@5 | MRR@5 | nDCG@5 | MiniLM hybrid R@5 | MRR@5 | nDCG@5 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| bounded_read | 2 | 1.000 | 1.000 | 1.000 | 0.900 | 1.000 | 0.893 |
| correction | 3 | 0.333 | 0.333 | 0.333 | 0.667 | 0.667 | 0.667 |
| cross_language | 24 | 0.000 | 0.000 | 0.000 | 0.208 | 0.123 | 0.144 |
| distractor | 7 | 0.286 | 0.214 | 0.233 | 1.000 | 0.857 | 0.895 |
| literal | 14 | 1.000 | 0.964 | 0.974 | 1.000 | 1.000 | 1.000 |
| long_record | 8 | 0.000 | 0.000 | 0.000 | 0.500 | 0.500 | 0.500 |
| mixed_language | 11 | 0.000 | 0.000 | 0.000 | 0.727 | 0.606 | 0.636 |
| multi_evidence | 7 | 0.143 | 0.143 | 0.143 | 0.714 | 0.619 | 0.653 |
| paraphrase | 14 | 0.000 | 0.000 | 0.000 | 1.000 | 0.875 | 0.907 |

Scale, no model (20 queries per row):

| Records | p50 ms | p95 ms |
| ---: | ---: | ---: |
| 1,000 | 5.3 | 5.8 |
| 10,000 | 58.6 | 70.0 |

The no-model run passes every hard gate; quality fails, as expected. The MiniLM run
indexes 42 of 42 eligible records and exits 2 because it fails two hard gates, in
both hybrid and semantic modes and in both passes (8 failed observations):

- `pending-not-recallable` (safety): with a model, the query `amber-proposal`
  returns `project`, an ordinary recallable record close in meaning. The pending
  proposal itself is never returned. The case expects an empty result because it
  was written for no-model search.
- `bounded-hit-page` (contract): six records contain `noise_budget`. Without a
  model, exact matches tie and recency picks the newest five, which is the gold.
  With a model, similarity decides and a different five come back. The page bound
  itself holds.

These are existing behaviour of today's semantic search, not new regressions and
not leaks. Gold and code were left unchanged. The same lane also shows that today's
model search returns something for all 12 no-evidence questions, so the model target
in the design is "9 in 10 no-evidence questions empty", not all of them, and it is
not met yet.
