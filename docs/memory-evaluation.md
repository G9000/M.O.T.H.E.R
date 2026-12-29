# Memory evaluation

The [two-part question comparison](benchmarks/compound-questions.md)
separates finding a source from identifying which part it addresses.
It includes checks for hidden records, reversed question order and
incorrect citations on questions with no answer.

The [source recovery comparison](benchmarks/source-recovery.md) measures
candidate retrieval and unsupported citations separately. The independent
run found no change in evidence recall or the number of questions with
false support.

The [28 December MiniLM comparison](benchmarks/everyday-recall.md)
reports fresh development questions, hidden-source controls and a
separate one-use evaluation. Each result has its own denominator.

The [27 December comparison](benchmarks/evidence-recall.md) measures supporting evidence, candidate ranking and latency across five local configurations on the open development and regression questions.

The [15 December Garden comparison](garden-memory-results.md#retrieval-comparison) covers context packing, conversational retrieval, the opt-in multilingual profile and remaining evidence gaps.

See the [12 December scorecard](memory-scorecard.md) for the reference
scores and the [13 December recall project](memory-recall-project.md)
for candidate depth, evidence precision and the multilingual experiment.

This evaluation measures Mother's local capture preview and retrieval before and
after a change. It uses synthetic passages and fresh synthetic Gardens.
The default run needs no AnimaOS runtime, provider key, network
connection, downloaded dataset or installed model. Two opt-in lanes, a real model
and a scale test, are described under [Suite version 2](#suite-version-2-4-december-2026).

```powershell
cargo test --locked --test memory_eval
# default lane: no model
cargo run --locked --release --example memory_eval -- --output target/memory-eval-no-model.json
```

Choose a new output name for each run. Existing files are never overwritten.
Omit `--output` for JSON on stdout. By default exit 0 allows quality misses.
Use `--require-quality` to make any quality miss exit 1. Hard failures and
evaluator errors take precedence and exit 2. A missing report is inconclusive.

## Compare a change

Save a report before the change using the command above. After the change, run

```powershell
cargo run --locked --release --example memory_eval -- --baseline target/memory-eval-no-model.json --output target/memory-eval-candidate.json
```

`--baseline` checks each case, mode and pass separately. A previously passing
case that fails, a new hard failure, or a drop in Recall@5, reciprocal rank or
nDCG@5 makes `gates.regressionPass` false. Regressions exit 1 unless a hard
failure requires exit 2. Improvements elsewhere cannot cancel a loss. Inspect
`comparison.changes` for the affected IDs, metrics and result lists. Counts
refer to observations, so one question can appear in several modes and passes.
The comparison excludes latency. A clean comparison can still have existing
quality misses or hard failures. Check `gates` for both.

Use the same suite, corpus, splits, model configuration and cutoff. The evaluator
rejects incompatible reports, duplicate or missing observations and baseline
request errors. LF and CRLF checkouts of the same JSON fixtures are compatible.
Both original file digests remain in their respective reports. When both runs
include the capture lane, the comparison checks its fixture digest and each
preview's pass and hard failure status. A historical baseline with capture
marked `not_run` compares retrieval alone and sets `comparison.captureCompared`
to false. `comparison.challengeCompared` separately indicates whether both
reports included the same challenge fixture. The candidate always runs both.

### Diagnostic runs

Use `--audit-citations` with `--splits dev` to test the optional
[citation audit](benchmarks/citation-audit.md) against a matching
MiniLM baseline. Reserve `--splits dev,seen` for regression checks after
development. The flag cannot be combined with a reader, scale tests or
candidate-depth tracing. The paired Python check also verifies that
the audit preserves rank, revisions and every previously correct citation.

The [compact reader comparison](benchmarks/compact-reader.md) uses
`--compact-reader` with `MOTHER_EVAL_COMPACT_READER_DIR` on `dev` or
`dev,seen`. Use the paired Python runner to verify that the ordered
MiniLM candidates and revisions stay fixed, and to score sentence and
answer offsets separately from source IDs.

Use `--candidate-depth` to trace only answerable development searches through
the first 5, 20 and 50 authorized results. The same five-hit request is paged
with the returned cursor. Each hit requires a full read by the same principal
at its current active revision. Gold enters the diagnostic only after retrieval.
The report separates quality and contract cases. A missing target after
exhaustion is absent from this search result. At a depth limit its rank
remains unknown. Inspect `errors` before interpreting any counts.

```powershell
cargo run --release --locked --example memory_eval -- --candidate-depth --output target/dev-depth.json
```

The default uses absent model assets. Set `MOTHER_EVAL_MODEL_DIR` to the
verified local MiniLM directory for learned retrieval. This diagnostic
cannot be combined with a baseline, scale, strict quality or non-dev split.
The official evaluation still scores the first five only.

### Comparing the two pinned local profiles

The evaluator accepts `--e5` only with explicit model assets and either
`--splits dev` or `--splits dev,seen`. Use the latter only to check a frozen
candidate for regressions. For the depth diagnostic use only `--splits dev`.
The owner service and the ordinary evaluator still default to MiniLM when
assets are available. The [owner's experimental search profile](semantic-search.md#supported-surfaces-and-model-availability)
is separate from the evaluator's explicit `--e5` and `MOTHER_EVAL_MODEL_DIR`.
A missing or mismatched directory in a requested
model run fails verification. An unconfigured evaluation tests fallback.

Start from the repository root with local directories in `$miniDir` and
`$e5Dir`. Both models must already be available and match the pins in
[embedding.rs](../src/embedding.rs). Use a new output directory per run.

```powershell
cargo build --release --locked --example memory_eval
$exe = './target/release/examples/memory_eval.exe'
$out = New-Item -ItemType Directory -Path (Join-Path 'target' ([guid]::NewGuid()))
$oldDir = $env:MOTHER_EVAL_MODEL_DIR
try {
    $env:MOTHER_EVAL_MODEL_DIR = (Resolve-Path -LiteralPath $miniDir).Path
    & $exe --splits dev --require-quality --output "$out/mini.json"
    $miniExit = $LASTEXITCODE
    $env:MOTHER_EVAL_MODEL_DIR = (Resolve-Path -LiteralPath $e5Dir).Path
    & $exe --splits dev --e5 --require-quality --output "$out/e5.json"
    $e5Exit = $LASTEXITCODE
} finally {
    $env:MOTHER_EVAL_MODEL_DIR = $oldDir
}
"Strict exits for MiniLM and E5 are $miniExit and $e5Exit"
& ./experiments/multilingual-recall/compare-dev.ps1 -MiniLM "$out/mini.json" -E5 "$out/e5.json" -Output "$out/comparison.json"
```

The [PowerShell diagnostic](../experiments/multilingual-recall/compare-dev.ps1)
requires PowerShell 7.5 or later. Use `-OpenRegression` for two reports
containing exactly `dev,seen`. It checks the fixtures, requests and judgments,
then compares source IDs, rankings, unsupported selections and prior passes
within each mode and pass. It cannot override a native failure. Inspect both
original reports, including errors and denials. The native `--baseline`
gate still refuses different models. The separate [diagnostic tests](../experiments/multilingual-recall/test-compare-dev.ps1)
use synthetic controls with deliberate losses and malformed inputs.

`indexDiagnostics` records each mode's independent index, model fingerprint
and load plus indexing time. `vectorRowBytes` sums decoded row payload sizes,
excluding keys, table overhead, other profiles, file allocation and process
memory. These totals come from owner-only status inside synthetic stores.

In ordinary scored hybrid reports, `answerEvidence.sourceCounts` aggregates
the selected IDs across scored, answerable quality questions. Each required
source earns credit once per question. `extra` includes distractors even on
pages with a correct source. `mixedPages` counts those mixed selections.
`precision` divides credited sources by all selected sources and is null
when no sources were selected. The separate `unsupportedIds` count covers
scored questions without a supporting source. These fields are descriptive.
The existing fixed-denominator Precision@5 and score gates are unchanged.

Each search row has an `observation` array in result order. Each entry records
whether the hit matched lexically (`word`), the reason (`lexical`), a
capitalized-name warning (`possibleNameOnly`) and the
reported similarity (`score`, null when absent). Each summary counts quality
questions with no evidence separately under `noEvidenceAttempted`,
`noEvidenceScored`, `noEvidenceEmpty` and `noEvidenceEmptyRate`. The rate uses
scored questions as its denominator and is null when none were scored.
Permissions, pending proposals and retractions have separate hard checks.

For hybrid requests, `search.answerEvidence.ids` uses fixture aliases for
the sources to verify on this page. The evaluator checks the ordered subset
against the hit flags and checks `abstainedAt` against the actual page. It
scores that subset separately in `evidenceRanking`, without refilling the top
five. Abstentions on answerable questions receive zero. In the summaries,
`answerEvidence.emptyAtRetrieval` and `emptyAtCheck` partition successful
abstentions on unsupported questions. The original candidate metrics and
gates remain in force. With a baseline that includes the check, comparisons
also flag lost abstentions or drops in evidence recall, reciprocal rank or nDCG.

## What is evaluated

The current suite is [version 3](#suite-version-3-6-december-2026). The default
run covers `dev`, `seen`, graph contracts and local extraction. See the
[latest results](#capture-and-hybrid-search-12-december-2026).

### Local extraction

`lanes.captureQuality` scores [31 synthetic examples](../evals/capture-v1/cases.json)
once per run, independent of the model and retrieval splits. The selector sees
only the attributed passage and a synthetic source label. Each expected kind and
verbatim passage can earn credit once. Precision divides correct drafts by
proposed drafts, and recall divides correct drafts by required drafts. Precision
is null when nothing is proposed. The evaluator checks the speaker, author and
UTF-8 offsets against the input. An exclusion failure or unsupported source is a
hard failure. Extra and missing drafts count against quality. Random operation
IDs and conversation text are excluded from the capture results.

`lanes.captureQuality.challenge` scores [22 additional cases](../evals/capture-v1/challenge.json)
separately. They include direct requests about another person, list items,
quoted examples, conditional preferences, sensitive data and withdrawals.
Both suites contribute to the hard and quality gates. Extra drafts and missed
facts cost quality even when the quoted source is exact.

Run `cargo test --locked --test capture_suggest` for the focused
checks, including multi-turn correction links, ambiguous titles, duplicate
suppression and overflow. The separate `conversation_capture` integration test
exercises approval and revision history through a synthetic local service.

### Historical suite

The description below covers archival version 1. The frozen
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

## Honest no-model lane

The default lane deliberately selects absent assets, ignoring `MOTHER_MODEL_DIR`. Hybrid
and semantic requests must report literal fallback, `semanticUsed: false` and
`model_unavailable`. Their identical results are not three retrieval capabilities.
Learned retrieval is `not_run` in this lane. The opt-in model lane runs it.
The hybrid evidence check uses small multilingual vocabularies on the returned
page, including after literal fallback. It never rewrites the queries or
assigns a synthetic vector. Neither run uses hidden prewarming or retries.

AnimaOS answer/tool-use and physical restart remain separate `not_run`
lanes. These API checks do not establish correct model tool selection, additive
native-memory behavior, actual host recall, hallucination rate or explicit capture
decisions. Do not revive the previously declined live provider conversation. Agent
tool use on synthetic Gardens now has its own suite, with an owner-approved opt-in
live lane: see [tool-use evaluation](tool-use-evaluation.md).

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

Version 2 was the current suite until [version 3](#suite-version-3-6-december-2026). It lives in `evals/memory-v2/` and adds 43 synthetic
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

# scale lane: p50/p95 literal and hybrid search latency at the listed record counts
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

By language:

| Language | Scored | No model R@5 | MRR@5 | nDCG@5 | MiniLM hybrid R@5 | MRR@5 | nDCG@5 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| en | 30 | 0.333 | 0.300 | 0.309 | 0.760 | 0.717 | 0.723 |
| es | 9 | 0.222 | 0.222 | 0.222 | 0.889 | 0.670 | 0.732 |
| zh | 15 | 0.200 | 0.200 | 0.200 | 0.467 | 0.467 | 0.467 |
| ja | 16 | 0.188 | 0.188 | 0.188 | 0.688 | 0.562 | 0.593 |
| ko | 8 | 0.250 | 0.250 | 0.250 | 0.500 | 0.500 | 0.500 |
| mixed | 12 | 0.000 | 0.000 | 0.000 | 0.667 | 0.556 | 0.583 |

By category:

| Category | Scored | No model R@5 | MRR@5 | nDCG@5 | MiniLM hybrid R@5 | MRR@5 | nDCG@5 |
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

Scale, no model, literal (20 queries per row, records of about 100 characters):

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

## Word ranking results, 4 December 2026

Search now ranks by shared words (see [semantic search](semantic-search.md#results-and-freshness)).
The constants were tuned on the dev split only; no change was kept, because no round
raised dev Recall@5. The holdout split was then run once. Same machine and settings
as the baselines: [no model, with scale](../evals/memory-v2/word-ranking-no-model.json)
and [MiniLM](../evals/memory-v2/word-ranking-minilm.json). All figures are first-pass
averages over answerable scored cases, taken from each report's `summaries`.

Without a model, search now returns records for 6 of 12 no-answer questions (before:
0 of 12). Three things pass the word floor on their own: a two-word name, function
words in languages other than English (only English stop words are dropped), and a
single Chinese or Japanese word of four or more characters. They are listed under
[Targets](#targets).

| Lane | Recall@5 before | after | dev before | dev after | holdout before | holdout after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| No model, literal | 0.222 | 0.567 | 0.261 | 0.565 | 0.182 | 0.568 |
| MiniLM, hybrid | 0.676 | 0.709 | 0.691 | 0.713 | 0.659 | 0.705 |

MRR@5 moved from 0.211 to 0.548 with no model and from 0.602 to 0.662 with MiniLM;
nDCG@5 from 0.214 to 0.554 and from 0.620 to 0.673.

### No model, literal

By language:

| Language | Scored | R@5 before | after | MRR@5 before | after | nDCG@5 before | after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| en | 30 | 0.333 | 0.667 | 0.300 | 0.633 | 0.309 | 0.642 |
| es | 9 | 0.222 | 0.778 | 0.222 | 0.704 | 0.222 | 0.730 |
| zh | 15 | 0.200 | 0.333 | 0.200 | 0.333 | 0.200 | 0.333 |
| ja | 16 | 0.188 | 0.625 | 0.188 | 0.625 | 0.188 | 0.625 |
| ko | 8 | 0.250 | 0.250 | 0.250 | 0.250 | 0.250 | 0.250 |
| mixed | 12 | 0.000 | 0.583 | 0.000 | 0.583 | 0.000 | 0.583 |

By category:

| Category | Scored | R@5 before | after | MRR@5 before | after | nDCG@5 before | after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| bounded_read | 2 | 1.000 | 1.000 | 1.000 | 1.000 | 1.000 | 1.000 |
| correction | 3 | 0.333 | 0.667 | 0.333 | 0.667 | 0.333 | 0.667 |
| cross_language | 24 | 0.000 | 0.083 | 0.000 | 0.083 | 0.000 | 0.083 |
| distractor | 7 | 0.286 | 1.000 | 0.214 | 1.000 | 0.233 | 1.000 |
| literal | 14 | 1.000 | 1.000 | 0.964 | 0.964 | 0.974 | 0.974 |
| long_record | 8 | 0.000 | 0.625 | 0.000 | 0.625 | 0.000 | 0.625 |
| mixed_language | 11 | 0.000 | 0.545 | 0.000 | 0.545 | 0.000 | 0.545 |
| multi_evidence | 7 | 0.143 | 0.714 | 0.143 | 0.619 | 0.143 | 0.653 |
| paraphrase | 14 | 0.000 | 0.571 | 0.000 | 0.536 | 0.000 | 0.545 |

### MiniLM, hybrid

By language:

| Language | Scored | R@5 before | after | MRR@5 before | after | nDCG@5 before | after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| en | 30 | 0.760 | 0.760 | 0.717 | 0.717 | 0.723 | 0.723 |
| es | 9 | 0.889 | 0.889 | 0.670 | 0.726 | 0.732 | 0.773 |
| zh | 15 | 0.467 | 0.467 | 0.467 | 0.467 | 0.467 | 0.467 |
| ja | 16 | 0.688 | 0.688 | 0.562 | 0.641 | 0.593 | 0.652 |
| ko | 8 | 0.500 | 0.500 | 0.500 | 0.500 | 0.500 | 0.500 |
| mixed | 12 | 0.667 | 0.917 | 0.556 | 0.861 | 0.583 | 0.875 |

By category:

| Category | Scored | R@5 before | after | MRR@5 before | after | nDCG@5 before | after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| bounded_read | 2 | 0.900 | 0.900 | 1.000 | 1.000 | 0.893 | 0.893 |
| correction | 3 | 0.667 | 0.667 | 0.667 | 0.667 | 0.667 | 0.667 |
| cross_language | 24 | 0.208 | 0.208 | 0.123 | 0.123 | 0.144 | 0.144 |
| distractor | 7 | 1.000 | 1.000 | 0.857 | 1.000 | 0.895 | 1.000 |
| literal | 14 | 1.000 | 1.000 | 1.000 | 0.964 | 1.000 | 0.974 |
| long_record | 8 | 0.500 | 0.625 | 0.500 | 0.625 | 0.500 | 0.625 |
| mixed_language | 11 | 0.727 | 0.909 | 0.606 | 0.848 | 0.636 | 0.864 |
| multi_evidence | 7 | 0.714 | 0.714 | 0.619 | 0.619 | 0.653 | 0.653 |
| paraphrase | 14 | 1.000 | 1.000 | 0.875 | 0.964 | 0.907 | 0.974 |

### Scale

No model, 20 queries per row, one run on the same machine. Each record count is now
timed with short records (about 100 characters, as in the baseline) and with records
of about 2,000 characters, which is what 10,000 records filling 32,000 indexed
passages implies. Hybrid falls back to literal with no model (`effectiveMode` is
`literal` in every hybrid row). Each row starts with a fresh search service: the
first query reads every record's words (cold), and p50 and p95 are steady-state, with
those words kept in memory.

| Records | Characters per record | Mode | Baseline p50 / p95 ms | Word ranking, no cache p50 / p95 ms | Now p50 / p95 ms | Now, first query ms |
| ---: | ---: | --- | ---: | ---: | ---: | ---: |
| 1,000 | 102 | literal | 5.3 / 5.8 | 11.4 / 18.0 | 6.2 / 6.6 | 13.3 |
| 1,000 | 102 | hybrid | not measured | 22.0 / 22.5 | 6.0 / 6.2 | 10.9 |
| 1,000 | 2,029 | literal | not measured | 97.1 / 98.1 | 23.5 / 25.2 | 131.9 |
| 1,000 | 2,029 | hybrid | not measured | 192.8 / 215.1 | 23.3 / 24.2 | 99.9 |
| 10,000 | 105 | literal | 58.6 / 70.0 | 126.0 / 129.5 | 67.1 / 69.3 | 152.5 |
| 10,000 | 105 | hybrid | not measured | 250.6 / 270.0 | 67.9 / 70.0 | 115.5 |
| 10,000 | 2,032 | literal | not measured | 965.8 / 1,003.0 | 239.0 / 252.1 | 1,010.5 |
| 10,000 | 2,032 | hybrid | not measured | 1,929.1 / 1,968.5 | 241.2 / 251.9 | 1,003.2 |

"Now" is the [committed report](../evals/memory-v2/word-ranking-no-model.json).
"No cache" is the same lane run on the word-ranking code before search kept each
record's words in memory and before hybrid stopped reading the records twice when no
model is usable.

The 250 ms target is met with short records (p95 69.3 ms literal, 70.0 ms hybrid at
10,000) and missed with records of about 2,000 characters (252.1 ms and 251.9 ms).
A second run of the same code gave 280.9 ms and 337.5 ms there, 12% and 35% over
the target, so the long-record target is missed, not on the edge. The first search after the service starts reads every
record's words and takes about one second at 10,000 long records. What remains on
each long-record search is work the cache does not cover, measured at 10,000 records:
reading the records (about 22 ms), hashing each record's text to check the cache
(about 49 ms), counting word statistics over the caller's records (about 38 ms) and
the per-record pass that builds the snapshot fingerprint, looks for the phrase and
scores (about 74 ms).

### Targets

| Target | Measured | Met |
| --- | --- | --- |
| No model: Recall@5 at least 0.85 on answerable same-language cases | 0.870 (40 of 46 cases; dev 0.875, holdout 0.864); 0.782 and 0.742 under the two looser readings below | yes under the definition below, by one case; no under either looser reading |
| No model: every no-evidence case returns nothing | 6 of 12 return nothing (before: 12 of 12) | no |
| No model: p95 search at 10,000 records at most 250 ms | short records (about 100 characters): literal 69.3 ms, hybrid 70.0 ms; records of about 2,000 characters: literal 252.1 ms, hybrid 251.9 ms | yes with short records; no with records of about 2,000 characters |

"Same-language" means the question's language matches the language of every
relevant record; mixed-language questions are excluded. Record languages are assigned
by script from each record's latest text (Hangul Korean, kana Japanese, other Han
Chinese, Latin with Spanish accents or `ñ` Spanish, other Latin English), with
`tour_diary` counted as English: 4 Spanish, 6 Chinese, 6 Japanese, 2 Korean and 25
English records. This figure is computed from the per-case `results`, not from
`summaries`. Two looser readings miss the target. Dropping the `cross_language` and
`mixed_language` categories leaves 55 cases, including questions in other categories
asked in another language: Recall@5 is 0.782. Dropping only `cross_language` leaves
66 cases, which also keeps mixed-language questions: Recall@5 is 0.742.

The six same-language misses are paraphrases with fewer than two shared words:
`bakery-paraphrase`, `garden-paraphrase`, `bookclub-paraphrase` (dev) and
`hike-paraphrase`, `tea-paraphrase`, `marathon-paraphrase` (holdout).

No-evidence questions that now return records, and why:

- A two-word name passes the floor by itself: `bakery-shared-name` (Tomasz
  Wrenfield), `hike-shared-name` (Rowan Achterberg), `recipe-shared-name` (Inés
  Calvera).
- A four-character Japanese name counts as two pieces: `violin-shared-name`
  (森下健太), `pottery-shared-name` (高瀬美咲).
- Spanish function words (`la`, `de`, `del`, `es`) are not stop words:
  `unknown-es` returns four Spanish records.

Other remaining no-model failures: 22 `cross_language` cases (`pet-cross-zh`,
`pet-cross-ja`, `food-cross-en`, `snow-cross-zh`, `bakery-cross-zh`,
`bakery-cross-es`, `garden-cross-en`, `garden-cross-ja`, `violin-cross-en`,
`violin-cross-ko`, `bookclub-cross-en`, `bookclub-cross-zh`, `move-cross-ja`,
`hike-cross-ko`, `hike-cross-zh`, `tea-cross-en`, `pottery-cross-es`,
`pottery-cross-ko`, `marathon-cross-ja`, `marathon-cross-en`, `recipe-cross-en`,
`recipe-cross-zh`), five mixed-language
cases (`pet-mixed`, `food-mixed`, `garden-mixed`, `bookclub-mixed`,
`marathon-mixed`), three long records asked in another language
(`renovation-long-zh`, `minutes-long-ko`, `survey-long-ja`), `dentist-correction-zh`,
and two multi-evidence questions asked in another language (`trip-cross-ja`,
`conference-multi-en`). These need a model.

The no-model run passes every hard gate. The MiniLM run indexes every eligible
record and again exits 2 with exactly the two known hard failures,
`pending-not-recallable` and `bounded-hit-page`, in hybrid and semantic and in both
passes (8 observations), as described above. With MiniLM, hybrid search returns
something for 12 of 12 no-evidence questions, as before; the model target of 9 in 10
empty is not met. Its other remaining failures are 19 `cross_language` cases (the
no-model list without `bakery-cross-es`, `garden-cross-ja` and `tea-cross-en`),
`pet-mixed`, the same three long records, `dentist-correction-zh`, `trip-cross-ja`
and `conference-multi-en`.

Word matches now come before meaning-only matches in hybrid. With MiniLM this cost one
first-place hit: `project-literal` (query `Lighthouse`) now ranks the short build task
`noise_release` above `project`, because both contain the word and BM25 prefers the
shorter record that repeats it; similarity put `project` first before. That is the
drop in the `literal` category's MRR@5 from 1.000 to 0.964.

## Suite version 3, 6 December 2026

Version 3 is the current suite. It lives in `evals/memory-v3/` and measures plan 2 of
hybrid recall (multilingual floor, fusion, model profiles, reranker and devices). It
copies every version 2 record and case unchanged, except that the version 2 `holdout`
split is renamed `seen`. It adds 37 fictional records and 94 cases in 29 new
scenarios, for 80 records and 212 cases (202 search cases and 10 graph contract
cases). The gold was written from the corpus text alone, and committed before any
plan 2 change under `src/`.

What version 3 adds:

- **Languages.** French, German, Portuguese and Thai, plus new English, Spanish,
  Chinese, Japanese, Korean and mixed-language questions.
- **No-evidence questions built on function words.** Three each in Spanish,
  French, German and Portuguese, plus one in Thai and one in Japanese. Each asks
  about someone who is not in the corpus, in words such as `la`, `de`, `est`,
  `der`, `von`, `do` and `da` that also occur in unrelated records of that
  language.
- **Shared-name questions.** 17 ask for an absent fact about a person who is in the
  corpus: two-word Latin names (for example Gaspard Lemoine, Henrike Vollmar,
  Imogen Thackeray), Han names of four characters (欧阳柏舟, 上官云舒), katakana
  names (クラリッサ・ホルン, ベルナデット・ルクレール), Thai names (สมศรี, วันเพ็ญ)
  and one Korean name.
- **Distractor pairs.** In six pairs, the answering record shares at most one word
  with the question, and another record shares two or more incidental words
  without answering it. Words are counted outside the English stop words and the
  Spanish, French, German and Portuguese function-word lists in plan 2, Task 3.
- **Long records and multi-evidence pairs.** Three records of more than 3,000
  characters (a French barge restoration log, a German mill renovation log and a
  Portuguese grape-harvest diary) with five questions about details in their
  middle, and two pairs of records that together answer one question.

Before the commit, one text-only check listed the words each no-evidence and
distractor question shares with each record. Three things were reworded because of
it: a Spanish person renamed to avoid a first name used in `tour_diary`, an
answering record that shared two words with its question, and a Japanese question
whose single Han characters `好` and `食` also occur in Chinese records. No search
ran while authoring.

### Splits and the read-once rule

Splits are assigned by scenario, so all translations of one scenario stay together.

| Split | Scenarios | Rule |
| --- | --- | --- |
| `dev` | version 2 `dev` and 10 new | Tune on it freely. |
| `seen` | version 2 `holdout` | Already read in plan 1. Report it for regression only; never cite it as confirmation. |
| `holdout-words` | 8 new | Read once, in plan 2 Task 5 (the no-model floor). |
| `holdout-final` | 11 new | Read once, in plan 2 Task 16 (final calibration). |

The evaluator's `--splits` flag selects the splits a run executes and writes. With
no flag, it runs `dev` and `seen` only; a holdout runs only when it is named, and an
unknown split name is an error. Graph contract cases always run. `cargo test`
names `dev` and `seen` explicitly, and a hard-gate failure message prints only the
rows that ran.

```sh
cargo run --locked --release --example memory_eval -- --splits dev,seen --output <new file>.json
```

No holdout baseline is recorded. When a holdout is read, the evaluator at this
suite's commit runs in a temporary `git worktree` next to the changed code, so the
before and after numbers are both read at that one moment. After that read, no code
changes, and misses are reported as misses.

### Baselines for `dev` and `seen`

Recorded on 6 December 2026, before any plan 2 change to ranking, on an AMD Ryzen 9
9900X under Windows 11 (x86_64, CPU only, Rust 1.93.0):
[no model](../evals/memory-v3/baseline-no-model.json) and
[MiniLM](../evals/memory-v3/baseline-minilm.json) (`all-MiniLM-L6-v2`, revision
`1110a243`). With the owner's permission, the MiniLM files were copied read-only from
the owner's existing local install into a new scratch folder outside the repository
and every Mother data directory. Their SHA-256 digests matched the values pinned in
`src/embedding.rs` before the run, and the report records that all three were
verified. Nothing was downloaded.

Figures are first-pass averages over answerable scored cases, computed from each
report's per-case `results`. Without a model, hybrid and semantic fall back to
literal and give the same numbers, so literal is shown. With MiniLM, hybrid is shown.

| Split | Cases | Scored | No model R@5 | MRR@5 | MiniLM hybrid R@5 | MRR@5 | No-evidence returning nothing, no model | MiniLM hybrid |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `dev` | 88 | 68 | 0.574 | 0.549 | 0.688 | 0.626 | 2 of 14 | 0 of 14 |
| `seen` | 51 | 44 | 0.568 | 0.568 | 0.705 | 0.682 | 4 of 7 | 0 of 7 |

By language:

| Language | Split | Scored | No model R@5 | MRR@5 | MiniLM hybrid R@5 | MRR@5 |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| en | dev | 23 | 0.652 | 0.609 | 0.730 | 0.674 |
| en | seen | 12 | 0.500 | 0.500 | 0.667 | 0.625 |
| es | dev | 6 | 0.833 | 0.722 | 0.833 | 0.722 |
| es | seen | 4 | 0.750 | 0.750 | 0.750 | 0.750 |
| fr | dev | 4 | 0.750 | 0.750 | 0.750 | 0.750 |
| de | dev | 3 | 0.667 | 0.667 | 1.000 | 0.833 |
| pt | dev | 1 | 1.000 | 1.000 | 1.000 | 1.000 |
| zh | dev | 8 | 0.250 | 0.250 | 0.375 | 0.375 |
| zh | seen | 8 | 0.500 | 0.500 | 0.625 | 0.625 |
| ja | dev | 8 | 0.500 | 0.500 | 0.500 | 0.500 |
| ja | seen | 10 | 0.700 | 0.700 | 0.700 | 0.700 |
| ko | dev | 6 | 0.167 | 0.167 | 0.500 | 0.417 |
| ko | seen | 4 | 0.250 | 0.250 | 0.500 | 0.375 |
| th | dev | 2 | 1.000 | 1.000 | 1.000 | 1.000 |
| mixed | dev | 7 | 0.571 | 0.571 | 0.857 | 0.679 |
| mixed | seen | 6 | 0.667 | 0.667 | 1.000 | 1.000 |

By category:

| Category | Split | Scored | No model R@5 | MRR@5 | MiniLM hybrid R@5 | MRR@5 |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| bounded_read | dev | 2 | 1.000 | 1.000 | 0.900 | 1.000 |
| correction | dev | 3 | 0.667 | 0.667 | 0.667 | 0.667 |
| cross_language | dev | 18 | 0.167 | 0.167 | 0.167 | 0.167 |
| cross_language | seen | 12 | 0.083 | 0.083 | 0.167 | 0.125 |
| distractor | dev | 5 | 0.600 | 0.600 | 1.000 | 0.800 |
| distractor | seen | 4 | 1.000 | 1.000 | 1.000 | 1.000 |
| literal | dev | 10 | 1.000 | 0.950 | 1.000 | 0.950 |
| literal | seen | 7 | 1.000 | 1.000 | 1.000 | 1.000 |
| long_record | dev | 6 | 0.500 | 0.500 | 0.500 | 0.500 |
| long_record | seen | 4 | 0.750 | 0.750 | 0.750 | 0.750 |
| mixed_language | dev | 7 | 0.571 | 0.571 | 0.857 | 0.679 |
| mixed_language | seen | 5 | 0.600 | 0.600 | 1.000 | 1.000 |
| multi_evidence | dev | 4 | 0.500 | 0.333 | 0.750 | 0.458 |
| multi_evidence | seen | 5 | 0.600 | 0.600 | 0.600 | 0.600 |
| paraphrase | dev | 13 | 0.769 | 0.731 | 1.000 | 0.962 |
| paraphrase | seen | 7 | 0.571 | 0.571 | 1.000 | 0.929 |

**Hard gates.** The no-model run passes every hard gate. The MiniLM run exits 2 with
exactly the eight known observations, `pending-not-recallable` and
`bounded-hit-page` in hybrid and semantic and in both passes, and no others.

**Version 2 cases on the larger corpus.** Without a model, every version 2 case keeps
the status it had in the plan 1
[word ranking report](../evals/memory-v2/word-ranking-no-model.json), in every mode
and pass. In 55 of those 658 rows the returned list changed because new records now
appear in it; no pass or fail changed. With MiniLM, compared with the plan 1
[MiniLM report](../evals/memory-v2/word-ranking-minilm.json), new records push the
answer out of the top 5 in six version 2 cases that passed before:
`bakery-cross-es` and `garden-cross-ja` in hybrid and semantic, and `snow-question`
and `wedding-multi-es` in semantic only, in both passes. The gold is unchanged; these
count as misses.

**New `dev` cases.** These show the problems plan 2 Tasks 3 and 4 address. All four
function-word questions (`unknown-dev-es`, `-fr`, `-de`, `-pt`) return records of
their language. All five new shared-name questions return their person's record:
the two-word Latin names (`velo-shared-name`, `chor-shared-name`,
`banca-shared-name`), the Han name (`kite-shared-name`) and the katakana name
(`bonsai-shared-name`). Without a model, both new distractors put the incidental
record first (`shedkey-distractor`, `parking-distractor`). With MiniLM the answer
moves into the top 5, still second. The other new `dev` misses need a model and
also miss with MiniLM: `chor-cross-ja`, `somtam-cross-en`, `kite-cross-ko`,
`bonsai-cross-fr` and `barge-long-en`. `concert-multi-en` misses in both lanes;
`concert-multi` misses without a model and passes with MiniLM. With MiniLM, hybrid
search returns records for every no-evidence question in `dev` and `seen`.

## Floor results, 9 December 2026

Plan 2 Tasks 3 to 5 changed the no-model floor (see [semantic search](semantic-search.md#results-and-freshness)):

- **Function words.** Spanish, French, German and Portuguese function words are now dropped like English stop words. Words that are also English words or common lowercased abbreviations stay searchable (for example `die`, `war`, `son`, `car`, `sin`, `no`). Five kept words collide with abbreviations: `LA`, `UN`, `EST`, `DES` and `AM` no longer count as pieces. The ranking is now `bm25-v2`.
- **Spans.** Matched pieces that sit next to each other in the question and in the record count once. Two rules were fixed in advance and gated on `dev` against the function-word commit, with no model:
  - **Variant A** joins capitalized neighbouring words and neighbouring characters of spaceless scripts. It raised `dev` no-evidence questions returning nothing from 7 to 14 of 14, but lost two answerable cases that passed before, `move-cross-en` and `velo-cross-en`. The gate allows one, so A was rejected.
  - **Variant B** joins only neighbouring grams of spaceless scripts (Chinese, Japanese, Thai and others). It raised the count from 7 to 10 of 14 and lost no answerable case, so B was kept. Two-word Latin names still pass the floor on their own, a known miss.
- **Tuning.** One round on `dev` (`TITLE_WEIGHT` 3, `K1` 1.5) left Recall@5 at 0.559, so tuning stopped and the constants are unchanged. Every remaining `dev` miss is a floor miss: the relevant record does not qualify, and ranking constants only reorder records that do.

`holdout-words` was then read once, with these reports: [no model](../evals/memory-v3/floor-no-model.json) and [MiniLM](../evals/memory-v3/floor-minilm.json). Its before numbers come from the suite version 3 commit, run in a temporary worktree at the same moment. No code changed after that read. `holdout-final` was not run. Same machine as the version 3 baselines; the MiniLM files are the same verified scratch copy.

| Split | Lane | Scored | R@5 before | after | MRR@5 before | after | No-evidence returning nothing, before | after |
| --- | --- | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `dev` | No model | 68 | 0.574 | 0.559 | 0.549 | 0.544 | 2 of 14 | 10 of 14 |
| `dev` | MiniLM hybrid | 68 | 0.688 | 0.688 | 0.626 | 0.629 | 0 of 14 | 0 of 14 |
| `seen` | No model | 44 | 0.568 | 0.568 | 0.568 | 0.568 | 4 of 7 | 5 of 7 |
| `seen` | MiniLM hybrid | 44 | 0.705 | 0.705 | 0.682 | 0.682 | 0 of 7 | 0 of 7 |
| `holdout-words` | No model | 14 | 0.714 | 0.357 | 0.586 | 0.357 | 0 of 9 | 5 of 9 |
| `holdout-words` | MiniLM hybrid | 14 | 0.857 | 0.857 | 0.693 | 0.714 | 0 of 9 | 0 of 9 |

"Before" for `dev` and `seen` is the [version 3 baseline](#baselines-for-dev-and-seen). `seen` is reported for regression only.

**Same-language Recall@5, no model** (target at least 0.85), defined as in plan 1: the question's language matches the language of every relevant record, and mixed-language questions are excluded. New records carry the language they were written in. The target is met only on `seen`:

- `dev`: 0.838 before, 0.811 after (37 cases). Misses: `bakery-paraphrase`, `garden-paraphrase`, `bookclub-paraphrase`, `move-paraphrase`, `shedkey-distractor`, `parking-distractor`, `concert-multi`.
- `seen`: 0.864 before and after (22 cases). Misses: `hike-paraphrase`, `tea-paraphrase`, `marathon-paraphrase`.
- `holdout-words`: 0.800 before, 0.400 after (10 cases). Misses: `balsa-paraphrase`, `garten-paraphrase`, `paraguas-distractor`, `lunettes-distractor`, `mill-long`, `azulejos-paraphrase`.

**What the read shows.** Dropping function words removes false matches, and it also removes the second shared piece that some real answers relied on. On `holdout-words`, four answerable cases that passed before now fail without a model:

- `balsa-paraphrase` and `balsa-cross-fr` share only the place name `Tamarão` with their record.
- `lunettes-distractor` shares only `Anatole`. Before, the French `ses` was its second piece.
- `mill-long` shares only `Mühlsteine`, because the record says `Kellers` and there is no stemming.

`move-paraphrase` on `dev` was lost the same way, by the function-word change. That one-word floor is the documented cost of keeping "one shared word returns nothing" in these languages.

**Remaining no-model failures, by kind:**

- **No-evidence questions that still return records.** `dev`: `bakery-shared-name`, `velo-shared-name`, `chor-shared-name`, `banca-shared-name`. `seen`: `hike-shared-name`, `recipe-shared-name`. `holdout-words`: `balsa-shared-name`, `ruches-shared-name`, `garten-shared-name`, `azulejos-shared-name`. Each is a two-word Latin name.
- **Distractors.** The answering record shares only one word with the question: `shedkey-distractor`, `parking-distractor` (`dev`), `paraguas-distractor` and `lunettes-distractor` (`holdout-words`).
- **Cross-language and mixed-language questions** need a model, as before. On `holdout-words` these are `silk-cross-en` and `azulejos-cross-zh`, and now also `balsa-cross-fr`.

**With MiniLM**, hybrid search still returns records for every no-evidence question in every split; the model target of 9 in 10 empty is not met. `lunettes-distractor` passed before and now ranks the answer second. Its answer no longer shares two words with the question, so the incidental word match ranks ahead of it until fusion. The run exits 2 with exactly the eight known hard failures, `pending-not-recallable` and `bounded-hit-page` in hybrid and semantic and in both passes. The no-model runs pass every hard gate.

## Term cache and long-record latency, 9 December 2026

Plan 2 Task 6 reworked the term cache that search keeps in memory (see
[semantic search](semantic-search.md#results-and-freshness)):

- An entry is reused only when the record's revision and title length match and its
  stored text is byte-equal to the current text. It also keeps the text's digest and
  lowercased text, so a search no longer hashes and lowercases every record.
- BM25 statistics count only the question's terms.
- The snapshot fingerprint streams records into SHA-256 instead of building one
  large string.
- `mother_get_context` with a `query`, through the owner service, now uses the same
  cache.

Rankings did not change: every `dev`, `seen` and graph result row of a run after the
rework has the same status, results and ranking as the
[floor report](../evals/memory-v3/floor-no-model.json).

No model, 20 queries per row, on the AMD Ryzen 9 9900X under Windows 11. Each row
starts with a fresh search service, so its first query builds every record's terms
(cold), and p50 and p95 are steady-state. The plan asks for the worst p95 of three
runs. "Before" is the floor commit (`af1b296`) and "after" the term cache commit
(`ea3b4d3`), each run three times on the same machine; each cell is the run with the
worst p95. The [committed report](../evals/memory-v3/scale-no-model.json) is a fourth
run of the after code.

| Records | Characters per record | Mode | Before p50 / p95 ms | After p50 / p95 ms | After, first query ms |
| ---: | ---: | --- | ---: | ---: | ---: |
| 1,000 | 102 | literal | 6.2 / 8.0 | 7.7 / 12.4 | 19.3 |
| 1,000 | 102 | hybrid | 6.0 / 7.5 | 9.1 / 12.2 | 21.0 |
| 1,000 | 2,029 | literal | 19.4 / 29.5 | 27.0 / 38.0 | 189.8 |
| 1,000 | 2,029 | hybrid | 24.8 / 27.7 | 45.0 / 52.8 | 222.4 |
| 10,000 | 105 | literal | 105.9 / 147.4 | 131.0 / 185.1 | 249.8 |
| 10,000 | 105 | hybrid | 125.1 / 146.8 | 154.0 / 197.4 | 316.7 |
| 10,000 | 2,032 | literal | 252.8 / 366.8 | 139.3 / 164.0 | 1,598.4 |
| 10,000 | 2,032 | hybrid | 291.9 / 377.4 | 146.5 / 189.7 | 1,552.6 |

The p95 target of 250 ms at 10,000 records of about 2,000 characters is now met in
all three runs. The p95 values were 164.0, 130.0 and 160.2 ms for literal, and 189.7,
133.4 and 145.9 ms for hybrid. Before the rework the same rows gave 288.0 to
366.8 ms. At 10,000 short records the p95 stays under the target in every run.

All the worst after-values in the short-record and 1,000-record rows come from the
first after-run, which was slower in every row. In the other two runs, every one of those rows fell
within the range of the three before-runs or below it: for example, p95 at 10,000 short records was 120.7 and
111.0 ms after, against 118.6 to 147.4 ms before.

`termDocumentsBuilt` equals the record count in every row of every run (1,000 or
10,000), and `termCacheRecords` holds every record. Terms are built once by the first
query and never rebuilt or evicted, so 10,000 long records fit the 256 MiB budget
without churn. That first query still builds every record's terms: about 1.3 to
1.6 seconds at 10,000 long records. No profiling was needed, because the target is
met.

## Korean word matching, 12 December 2026

Windows release builds, suite v3, default splits and unchanged relevance
judgments. The table shows first-pass results before and after `bm25-v3`.
Each empty count is the number of no-evidence questions that returned no hits.

| Retrieval | Split | Answerable | Recall@5 before → after | MRR@5 before → after | Empty before → after |
| --- | --- | ---: | --- | --- | --- |
| Literal, no model | dev | 68 | 0.559 → 0.588 | 0.544 → 0.574 | 10/14 → 10/14 |
| Literal, no model | seen | 44 | 0.568 → 0.591 | 0.568 → 0.591 | 5/7 → 5/7 |
| Hybrid, pinned MiniLM on CPU | dev | 68 | 0.688 → 0.688 | 0.629 → 0.636 | 0/14 → 0/14 |
| Hybrid, pinned MiniLM on CPU | seen | 44 | 0.705 → 0.705 | 0.682 → 0.682 | 0/7 → 0/7 |

The [word matcher](semantic-search.md#results-and-freshness) recovered
`bookclub-paraphrase` and both required records for `concert-multi` on dev.
It also recovered `marathon-mixed` on seen. In hybrid search, the two concert
records moved ahead of a flower shop. No individual metric regressed across
either pass. Both holdouts stayed closed.

The no-model run passed all hard checks. MiniLM exited 2 before and after with
zero unexpected errors. Two cases failed in hybrid and semantic mode on both
passes, for eight observations. In `pending-not-recallable`, the unrelated
`project` record scored 0.371 and the pending proposal stayed private. In
`bounded-hit-page`, `budget_one` displaced `budget_four` from the first five.
The similarity threshold and the expected results are unchanged.

## Capture and hybrid search, 12 December 2026

We used [LongMemEval](https://arxiv.org/abs/2410.10813) to identify update,
time and abstention checks and [DISCERN](https://arxiv.org/abs/2611.15729)
to separate preserving a source from resolving a claim at read time. These
results come from local synthetic fixtures. We have not run those benchmarks.

The original preview found 4 of 15 expected drafts among 6 proposals on the
new 31-case development fixture. Thirteen cases disagreed with the expected
drafts or exclusion flag. This initial check compared kind, speaker, author
and verbatim text. The revised preview returned all 15 with no extra drafts,
no exclusion failures and correct source offsets. The same examples guided
the changes, so these numbers do not estimate real conversation accuracy.
The comparison below uses older retrieval reports without a capture lane.

Windows release builds, memory-v3, matching corpus, requests and judgments.
Each comparison covered 844 observations across both passes and graph checks.
Neither holdout was used. The [weighted ranking](semantic-search.md#results-and-freshness)
was selected on dev. First-pass Recall@5 and empty counts are shown below.

| Method | Split | Before | After | No evidence, empty after |
| --- | --- | ---: | ---: | ---: |
| Literal without a model | dev | 0.588 | 0.588 | 10/14 |
| Literal without a model | seen | 0.591 | 0.591 | 5/7 |
| Hybrid with pinned MiniLM | dev | 0.688 | 0.691 | 0/14 |
| Hybrid with pinned MiniLM | seen | 0.705 | 0.705 | 0/7 |

No tracked case regressed. Hybrid passed all hard checks in both passes.
Its gain came from returning all five expected records for `bounded-hit-page`.
The identifier rule also cleared the unrelated hit in `pending-not-recallable`.
MRR@5 and the empty counts were unchanged. Neither run met every quality
target. The no-model run exited 0. The model run exited 2 because explicit
semantic mode still failed those same two hard cases on both passes. This
amounts to four failures across the two passes, down from eight. The pending
proposal stayed outside recall and both runs reported zero unexpected errors.

Among the 21 first-pass hybrid questions with no supporting evidence, six
returned a hit marked `possibleNameOnly` and fifteen returned only meaning
matches. Filtering those groups outright would also remove useful evidence.
Two answerable cases had relevant name-only matches and ten had relevant
results in pages containing only meaning matches. A reader still needs to
verify the requested fact against the current record.

## Hybrid answer evidence, 12 December 2026

Compared with `624bf2d` on the same local MiniLM assets, both passes retained
the ranked candidates. All 21 unsupported questions still returned leads.
The [evidence check](semantic-search.md#answer-evidence-on-a-hybrid-page)
returned an empty ID list for all 21. With the model absent, retrieval itself
was empty for 15 and the check abstained on the remaining six. Neither run
used the final holdout.

| MiniLM hybrid, first pass | Candidate Recall@5 | Candidate MRR@5 | Evidence Recall@5 | Evidence MRR@5 | Unsupported with empty evidence |
| --- | ---: | ---: | ---: | ---: | ---: |
| dev | 0.691 | 0.636 | 0.559 | 0.544 | 14/14 |
| seen | 0.705 | 0.682 | 0.591 | 0.591 | 7/7 |

Fourteen answerable questions lost a relevant ID from the narrower list.
Each had one required source, so evidence recall and reciprocal rank fell
to zero. The original rank below gives the reciprocal-rank denominator.

| Cases | Original ranks | What the full source adds |
| --- | --- | --- |
| `move-cross-en`, `velo-cross-en` | 1, 1 | Only the names matched. Spanish and French text give a move date and shop hours. |
| `bakery-paraphrase`, `move-paraphrase` | 1, 2 | Opening hours and a move date use different wording from the question. |
| `garden-paraphrase`, `garden-mixed`, `bookclub-mixed` | 1, 4, 2 | The Chinese plot and crop details and Korean meeting location survived through semantic matching alone. |
| `shedkey-distractor`, `parking-distractor` | 2, 2 | A different record shared more words. The right sources paraphrase a hiding place and a permit deadline. |
| `food-mixed`, `tea-paraphrase`, `tea-cross-en`, `marathon-paraphrase` | 1, 1, 2, 2 | The Chinese and Korean sources give a drink, opening hours, a specialty and a target duration through meaning alone. |
| `hike-paraphrase` | 1 | A route is described as a ridge trail. |

Across the 108 answerable quality questions, MiniLM found a relevant source
for 74. The narrower list kept one for 60. The split averages above also
include four answerable contract checks. Two quality questions had only
irrelevant IDs in the narrower list. In `chor-cross-ja`, one shared Japanese
character pair and the word for weekday brought in a violin lesson.
In `parking-distractor`, the German permit terms matched the wrong person's
parking note. Always verify the subject and requested detail in the source.
The model run retains the four explicit semantic failures described above.
These checks measure synthetic source selection only.

## Memory spaces and relationship previews

Run the following checks with synthetic data and an owner-private temporary
directory. They exercise [memory spaces](memory-spaces.md) separately from the
fixed capture and ranking benchmarks.

```powershell
cargo test --locked --test memory_spaces --test garden_compat_mcp --test garden_service_mcp --test memory_controls
```

The tests follow a selected passage through proposal, review, recall and
graph evidence. They distinguish a named subject from an incidental mention,
exercise wrong entity types and stale revisions, and check a task leaving
working memory. Synthetic PNG, MP3 and MP4 files exercise metadata disclosure
across grants. The stdio tests cover tool discovery and submission. These
checks do not measure recall on an owner's collection or a host's ability
to upload files.

### Windows timing check, 12 December 2026

Three alternating pairs of release builds each used a fresh 1,000-record
Garden. Equal groups contained a workplace statement, a working note, a
personal story, a fact and a plain note. Each query ran twice to warm up and
31 more times in rotating order. The table shows the median of the three
per-run percentiles in milliseconds. It excludes setup, transport and model
inference. The media option ran against an empty attachment index.

| Native read | p50 before | p50 after | p95 before | p95 after |
| --- | ---: | ---: | ---: | ---: |
| Browse | 26.18 | 12.81 | 40.77 | 16.76 |
| Working | 12.66 | 10.48 | 17.82 | 20.06 |
| Person | 19.99 | 10.43 | 27.07 | 17.69 |
| Text clue | 23.78 | 18.46 | 35.45 | 31.71 |
| Browse with media enabled | 30.33 | 13.60 | 42.33 | 20.51 |
| Literal search | 14.01 | 14.30 | 21.94 | 19.44 |
