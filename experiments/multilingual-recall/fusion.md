# MOT-45 · One fixed reranking experiment

## Protocol fixed before the run

Use the [model-only experiment](README.md) unchanged as the control.
Repeat only its E5 encoder on the same 64 answerable dev searches and
the same 79 active records. Require the saved ranks of all required
sources, top score and top-five metrics to reproduce for each question.

1. Freeze the first 20 distinct E5 records for each question. Preserve
   their original order and top five in the report.
2. Fetch every page of the current native literal search with a fresh
   synthetic owner and the original question. Retain only literal hits
   in the frozen pool, then number those hits from one in their existing
   order. Leave corpus statistics and eligibility unchanged.
3. Follow [the repository's fusion rule](../../src/search.rs). Give each
   record `1 / (60 + E5 rank)` and add `2 / (60 + word rank)` for literal
   hits. Equal E5 scores share a rank. Exact phrases lead in literal order.
   Break other score ties by restricted word order, then recency.
4. Compare the first five before and after with the unchanged scorer.
   Retain all 64 results, including regressions. Use no other strategy,
   labels in ranking, score threshold, special query rules or tuned weights.
   The experiment measures only ordering within the fixed pool.

## Decision and results

**Reject this ordering for promotion.** It recovered one missed source,
but demoted the first relevant source on five other questions. All six
changes appear below. The remaining 58 questions kept the same metrics.
Thirteen of the 64 ordered top-five lists changed.

| Measure | E5 alone | E5 then restricted fusion | Improved | Worse |
| --- | ---: | ---: | ---: | ---: |
| Mean Recall@5 | 0.898438 | 0.914063 | 1 | 0 |
| MRR@5 | 0.845573 | 0.822135 | 1 | 5 |
| nDCG@5 | 0.854571 | 0.841362 | 1 | 5 |
| All sources retrieved | 57/64 | 58/64 | 1 | 0 |

| Dev question | Required rank | Recall@5 | Reciprocal rank@5 | nDCG@5 |
| --- | ---: | ---: | ---: | ---: |
| velo-literal | 6 → 1 | 0 → 1 | 0 → 1 | 0 → 1 |
| project-literal | 1 → 2 | 1 → 1 | 1 → 0.5 | 1 → 0.631 |
| bakery-cross-es | 1 → 2 | 1 → 1 | 1 → 0.5 | 1 → 0.631 |
| bookclub-cross-en | 1 → 2 | 1 → 1 | 1 → 0.5 | 1 → 0.631 |
| shedkey-distractor | 1 → 2 | 1 → 1 | 1 → 0.5 | 1 → 0.631 |
| parking-distractor | 1 → 2 | 1 → 1 | 1 → 0.5 | 1 → 0.631 |

Of the six missing source occurrences at ranks 6–20, only one reached
the first five. Cross-language recall stayed at 14/18. This is a dev-only
ordering test. The restricted list cannot add a literal match outside the
E5 pool. Production hybrid search uses a broader candidate list, additional
eligibility rules, and evidence screening. Unsupported questions, abstention,
service behavior and generalization remain untested.

## Audit and reproduction

[The report](fusion-dev.jsonl) contains a summary followed by all 64 questions.
Document numbers are one-based positions in the v3 synthetic corpus.
`pool` is E5 order. Each position in `tiedWithPrevious` shares the preceding
position's score. `literal` gives restricted word order, with its first
`phrases` entries receiving phrase priority. `before` and `after` give the
two top fives. Arrays `e5` and `rrf` contain recall, reciprocal rank and nDCG
at five. Replaying the saved pool, ties and literal positions independently
reproduced every top five and the per-case recall and reciprocal rank.
The prior [model-only results](dev-results.json) are unchanged.

The run used the same locked release build as the control, with
[the official fixture](../../examples/memory_eval/fixture.rs) for native
literal retrieval. At comparison time, the working tree contained independent
changes to hybrid evidence and memory-kind filtering. The unfiltered literal
operation used neither code path. Git blob IDs were `5b7be0cc` for
`src/search.rs`, `83deac9d` for `src/garden/compat_search.rs` and
`68b79082` for `src/lexical.rs`. The protocol above had LF SHA-256
`d8bfde398e4d7269e883890b266db2ae2a87158f79749b9b9c25054cddfc1a8f`
before the results were appended. No further strategy was run.

After [the offline build and asset checks](README.md#reproduction), run
the following from the repository root in PowerShell 7. The fixture creates
a temporary synthetic Garden and drops it after use.

```powershell
./experiments/multilingual-recall/build.ps1
$env:RAYON_NUM_THREADS = '4'
$e5 = (Resolve-Path target/multilingual-recall/e5).Path
$rows = & ./target/multilingual-recall/probe.exe --fusion $e5
if ($LASTEXITCODE -ne 0 -or $rows.Count -ne 65) { throw 'Incomplete comparison' }
$rows | Out-File -Encoding utf8 -NoClobber target/multilingual-recall/fusion-repeat.jsonl
```
