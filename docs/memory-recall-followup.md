# Memory recall decision · 13 December 2026

**Keep MiniLM as the default.** Multilingual E5 found more relevant records
in the first five. The main limit was deciding which passages actually
supported the answer. On [new, independently held stories](memory-recall-blind-results.md)
the models selected identical evidence sets. Both endorsed unrelated evidence
on 9 of 24 negative questions. E5 also lost individual ranks and required
substantially more memory. Neither profile met the qualification standard.

The [reviewed source](https://github.com/G9000/M.O.T.H.E.R/commit/6136a8bfbb7678f656649a78b61a3ec16ed8dfe0)
was frozen before evaluation. We preserved the scorer, top five, judgment
files, authorization checks, fallback and original final holdout. The
independent batch was used once and retired. No installed service was changed.

## Open comparison against MiniLM · MOT-40

The [per-question comparison](../experiments/multilingual-recall/frozen-open.csv)
contains 417 rows, one per question and search mode. The exporter checked
the complete diagnostic rows for agreement across passes, including source
order, revisions and evidence. Numbers below use the first hybrid pass.
Macro metrics cover 108 answerable questions and four contract checks.
The counts and selected-source precision exclude the four checks.

| Measure | MiniLM | Frozen E5 |
| --- | ---: | ---: |
| Candidate Recall@5 | 69.64% | 95.54% |
| Candidate MRR@5 | 0.6540 | 0.8436 |
| Candidate nDCG@5 | 0.6650 | 0.8712 |
| Questions with any relevant candidate | 74/108 | 103/108 |
| **Evidence Recall@5** | **64.29%** | **65.18%** |
| Evidence MRR@5 | 0.6339 | 0.6473 |
| Questions with relevant evidence | 68/108 | 69/108 |
| Precision among selected evidence IDs | 74/87 (85.06%) | 75/82 (91.46%) |
| Extra evidence IDs on mixed pages | 13 on 11 | 7 on 7 |
| Unsupported questions with empty evidence | 21/21 | 21/21 |
| Cross-language evidence Recall@5 | 13.33% | 16.67% |
| Long-record evidence Recall@5 | 60% | 60% |
| Multi-source evidence Recall@5 | 66.67% | 66.67% |

Of the **34** original hybrid misses, 29 gained a source. Only
`bakery-cross-es` gained usable evidence. The other 28 gained leads only.
Five remained missing, including one multi-source question. All 68 existing
evidence hits remained. All six earlier screening exclusions stayed excluded.

| Earlier lead without evidence | Frozen result |
| --- | --- |
| `food-mixed` | Candidate only |
| `bookclub-mixed` | Candidate only |
| `hike-paraphrase` | Candidate only |
| `tea-cross-en` | Candidate only, first relevant rank 2 → 5 |
| `marathon-paraphrase` | Candidate only |
| `shedkey-distractor` | Candidate only |

No MiniLM pass became a failure in any mode. The demotion of
`tea-cross-en` in both hybrid and semantic search still violates the
stricter ranking rule. Across 112 ranked hybrid pages, unrelated raw IDs
rose from 364 to 437. On the 21 unsupported questions raw leads rose from
94 to 105. None became evidence in this open set. The independent negative
questions show why this is insufficient for release.

### Regression against the earlier E5 build

We also compared each profile against its **own** previous executable.
The [earlier E5](memory-recall-native.md) had 234 strict misses. The new
one had 212. Its regression check failed on 16 of 897 observations.
Four previously seen questions each declined in two modes and two passes.
The affected first-page changes were loss of a relevant source for
`conference-multi-en`, lower first relevant ranks for `food-cross-en`
and `tea-cross-en`, and a lower discounted gain for `trip-cross-ja`.
We did not tune the implementation on these results.

MiniLM and no-model fallback had zero regressions in 897 checks each.
All three passed hard checks with zero unexpected errors. All exited 1
under `--require-quality` because strict misses remained. The counts were
354 for MiniLM, 312 for fallback and 212 for E5 across 844 observations.
Neither a passing build nor better averages override those failures.

## Separate development experiments · MOT-45

The [second-stage experiment](memory-recall-reranking.md) fixed the pool
at 20 authorized records after a depth check. The first five alone earned
credit. The ranking-only step and the evidence screen each passed 591
same-profile development comparisons without a regression. The screen
preserved all 45 relevant evidence IDs and cut extra IDs from ten to four.
It did not improve evidence recall. The open regressions above appeared
after freeze.

| Development first pass | Candidate Recall@5 | MRR@5 | Evidence precision | p50 / p95 ms | Whole-run CPU s | Peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| MiniLM | 69.12% | 0.6360 | 81.48% | 9.01 / 12.91 | 58.94 | 202.5 |
| E5 before reranking | 91.91% | 0.8326 | 81.82% | 22.97 / 188.11 | 126.00 | 1,186.9 |
| E5 ranking only | 95.59% | 0.8473 | 81.82% | 23.19 / 42.58 | 143.05 | 1,186.8 |

All three indexed 79 records, 588 passages and 911,585 bytes of vector rows.
The ranking-only timing used the same frozen executable as its development
comparison. Process costs cover the entire evaluator, including three
independent indexes, two passes and other checks. Latency covers hybrid search.

| Frozen open Windows run | MiniLM | E5 |
| --- | ---: | ---: |
| Hybrid p50 / p95 ms, first | 35.85 / 111.05 | 81.25 / 276.25 |
| Hybrid p50 / p95 ms, repeat | 24.21 / 87.81 | 106.83 / 280.12 |
| Hybrid load and index seconds | 60.69 | 67.62 |
| Whole-run wall / sampled CPU seconds | 127.99 / 73.97 | 229.98 / 134.70 |
| Peak working set, MiB | 205.2 | 1,189.5 |
| Vector row bytes | 911,585 | 911,585 |
| Verified model files, MiB | 87.1 | 465.1 |

Optimized runs used four Rayon workers. The new runs sampled process CPU
and peak working set every 150 ms. Other builds and tests overlapped.
Load, cache state and model order differ between runs. No latency gain
can be inferred. The evaluation executable SHA-256 was
`b1bdabb5502452a522863ec331a756d8bd6deca10135b61ca0f9e1216f881225`.
Use the [reproduction commands](memory-evaluation.md) with
`--splits dev,seen` on frozen builds and `-OpenRegression` for comparison.
Run [export-comparison.ps1](../experiments/multilingual-recall/export-comparison.ps1)
with `-Comparison` pointing to the diagnostic and `-Output` to a new CSV.

## Independent checks

- [Linked evidence and temporal correction](linked-temporal-recall.md)
  returned complete sources on 5/5 structured questions and no false
  employer claims on 3/3 negatives. The API needs a verified anchor and a
  typed question. General conversation remains unmeasured.
- [Reversible grouping](consolidation-review.md) is a design with two
  test projections. No canonical records are merged or deleted.
- [Connector recovery](connector-recall.md) preserved revisions across two
  outages. A separate read through the connected ChatGPT app found three
  current project tasks. All three full records matched their previews on
  the first call. This small check cannot estimate reliability.
- The frozen evaluator passed 31 ordinary and 22 challenge capture previews.
  The scripted MCP replay passed all 46 reference trajectories and caught
  all 49 deliberately incorrect trajectories. Neither measures a live
  assistant's tool choices or the quality of saved personal memories.
- The [blind answer exercise](memory-recall-blind-results.md) used separate
  agent contexts and private packets. Both readers correctly withheld
  answers on 24/24 negatives. The evidence screen alone had already
  endorsed unrelated records on nine of those questions.

The next improvement should check whether a passage supports the precise
requested detail for the right person at the right time. Require independent
support for each part of multi-source questions. Validate on new stories
before reconsidering a model change.
