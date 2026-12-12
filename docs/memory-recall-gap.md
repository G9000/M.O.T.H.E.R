# Memory evidence and ranking decision · 13 December 2026

**Keep MiniLM as the default. Keep MOT-40 open.** The
[retained change](https://github.com/G9000/M.O.T.H.E.R/commit/e3cd336ba5ed2a2076630c46228b0b333a58d2fd)
gave the experimental E5 configuration one more supported question and
removed two irrelevant selections. The gain came entirely from development
examples. We saw no improvement on previously seen questions. A proposed
ranking change lost two passing questions, so we restored the previous
ranker. No installed service or live model changed.

The [second blind trial](blind-memory-v2-results.md) tested the proposed
combination before the rollback. Both configurations selected evidence on
**24 of 24 unsupported questions**. The selected records were authorized
but insufficient. Both independent readers correctly declined all 24.
This result blocks release. These were synthetic source-selection and
quotation tasks. No private conversation was imported.

## Retained configuration · e3cd336

[All 417 paired comparisons](../experiments/multilingual-recall/evidence-open.csv)
include source order, judgments, extra evidence IDs and status for all
three modes. The exporter required exact repeat agreement. Macro ranking
metrics below include four contract checks alongside 108 answerable quality
questions. Question and source counts exclude the contract checks. Results
are from the first hybrid pass.

| Measure | MiniLM | [Previous E5](memory-recall-followup.md) | Retained E5 |
| --- | ---: | ---: | ---: |
| Candidate Recall@5 | 69.64% | 95.54% | 95.54% |
| Candidate MRR@5 | 0.6540 | 0.8436 | 0.8436 |
| Candidate nDCG@5 | 0.6650 | 0.8712 | 0.8712 |
| Questions with a relevant candidate | 74/108 | 103/108 | 103/108 |
| **Evidence Recall@5** | **64.29%** | **65.18%** | **66.07%** |
| Evidence MRR@5 | 0.6339 | 0.6473 | 0.6563 |
| Questions with relevant evidence | 68/108 | 69/108 | 70/108 |
| Precision among selected IDs | 74/87 (85.06%) | 75/82 (91.46%) | 76/81 (93.83%) |
| Extra IDs on mixed pages | 13 on 11 | 7 on 7 | 5 on 5 |
| Unsupported questions with empty evidence | 21/21 | 21/21 | 21/21 |
| Cross-language evidence Recall@5 | 13.33% | 16.67% | 20.00% |
| Long-record evidence Recall@5 | 60% | 60% | 60% |
| Multi-source evidence Recall@5 | 66.67% | 66.67% | 66.67% |

E5 still recovered **29 of 34** missing MiniLM candidates. Only two gained
evidence, `bakery-cross-es` and now `pet-cross-ja`. All 68 MiniLM evidence
hits survived. Five questions still have no relevant candidate. Another
33 have a relevant candidate but no relevant evidence. A relevant first
hit on `tea-cross-en` still moved from second to fifth against MiniLM in
hybrid and semantic search. All 240 passing MiniLM comparisons stayed
passing, but the individual rank rule still fails.

### Six earlier evidence exclusions

| Question | Retained E5 outcome |
| --- | --- |
| `food-mixed` | Candidate only |
| `bookclub-mixed` | Candidate only |
| `hike-paraphrase` | Candidate only |
| `tea-cross-en` | Candidate only, first relevant rank 5 |
| `marathon-paraphrase` | Candidate only |
| `shedkey-distractor` | Candidate only |

### Comparison with each configuration's prior build

No candidate ID, order or returned revision changed in the retained E5
comparison. In addition to the one gained source, two pages lost an extra
selection, `violin-distractor` and `somtam-paraphrase`. First-pass
development coverage rose from 42 to 43 of 64 answerable questions.
Previously seen coverage stayed at 27 of 44. The paired evidence gain
over previous E5 was 0.89 percentage points, with a descriptive 95%
story-bootstrap interval of 0 to 2.68 points. Against MiniLM the
evidence gain was 1.79 points, interval 0 to 4.35. The candidate gain
against MiniLM was 25.89 points, interval 18.92 to 32.23. We used the
[project resampling procedure](memory-recall-project.md) with 34 draws
from 34 whole scenarios in each of 10,000 replicates. These are open
results and cannot establish generalization.

All three configurations had zero regressions in 897 same-configuration
checks, passed hard gates and had zero unexpected errors. All exited 1
under `--require-quality`. The 844 observations span modes and passes.
Strict misses were 354 for MiniLM, 312 for literal fallback and 212 for
retained E5. All 31 ordinary and 22 challenge capture previews passed.
Scripted replay passed 46 reference traces and caught 49 deliberately
incorrect traces. Neither evaluation measures a live assistant's choices.

### Costs on Windows

| Configuration | p50 / p95 search ms | Peak MiB | Whole-run CPU s | Vector payload bytes |
| --- | ---: | ---: | ---: | ---: |
| Literal fallback | 0.53 / 1.08 | 34.46 | 5.72 | 0 |
| MiniLM | 57.75 / 236.65 | 203.92 | 72.48 | 911,585 |
| Retained E5 | 68.95 / 180.16 | 1,188.91 | 139.67 | 911,585 |

Both encoders indexed 79 records and 588 passages in each hybrid index.
Payload excludes database overhead and model files. Peak working set and
CPU cover the evaluator process across modes, indexing and passes.
Search latency excludes indexing. Open runs used four Rayon threads.
Other builds and tests ran concurrently. The variation between runs is
large enough that the percentiles cannot establish a speed advantage.

Reproduce with the [evaluation procedure](memory-evaluation.md) on the
specified revision. Use `--splits dev,seen`, the pinned model directories
and a clean synthetic Garden for each run. Use the previous report for
the same configuration as `--baseline`. Run
[compare-dev.ps1](../experiments/multilingual-recall/compare-dev.ps1)
with `-OpenRegression`, then
[export-comparison.ps1](../experiments/multilingual-recall/export-comparison.ps1).
The Windows retained evaluator SHA-256 was
`f9f87bc672356ccd261945e42c940e8100caf6224ce7f5e9c9ef5f2956ba8466`.

## Rejected ranking experiment · dc38fc0

We froze the [tested configuration](https://github.com/G9000/M.O.T.H.E.R/commit/dc38fc086e10c58cdf50e8c245cfb0572dd96891)
before opening the regression results. The
[open comparison](../experiments/multilingual-recall/consensus-open.csv)
has 417 rows covering three modes and 139 questions. Both passes agreed.

| First hybrid pass | MiniLM | Trial E5 |
| --- | ---: | ---: |
| Candidate Recall@5 | 69.64% | 94.20% |
| Candidate MRR / nDCG@5 | 0.6540 / 0.6650 | 0.8448 / 0.8680 |
| Questions with a relevant candidate | 74/108 | 102/108 |
| Evidence Recall@5 | 64.29% | 66.07% |
| Questions with relevant evidence | 68/108 | 70/108 |
| Precision among selected evidence IDs | 74/87 | 76/81 |
| p50 / p95 milliseconds | 11.64 / 22.65 | 37.11 / 65.58 |
| Peak MiB / total CPU seconds | 204.8 / 81.08 | 1190.0 / 147.89 |

Compared with the last E5 run, two previously passing questions lost their
only relevant candidate at five. The losses on `pottery-cross-es` and
`survey-long-ja` occurred in both hybrid and semantic modes on each pass,
for **8 regressions in 897 checks**. The candidate recovered a source for
one previously missed question and improved four first relevant ranks
in hybrid search. Strict misses rose from 212 to 220 of 844. Against
MiniLM, `tea-cross-en` dropped from second to fourth. No change in
averages can waive the individual regression rule.

We rejected this ranking change as a whole. We restored the previous
ranker byte for byte, retained the independently tested evidence checks,
and reran the open suite. No rule or threshold was tuned on a previously
seen question. The 12 new stories are retired. The
[blind results](blind-memory-v2-results.md) apply only to `dc38fc0`.
The retained combination has no separate blind qualification.

In development, the first subject-continuation rule also rejected a
legitimate French opening-hours statement. We fixed that before the
freeze by requiring a repeated establishment noun in both heading and
preceding statement before a copula can introduce the opening predicate.
The new tests cover a different place and a change of owner.

## What we tested

Only the opt-in E5 path changed. The default MiniLM profile, literal
fallback, candidate limit, question splits, relevance judgments, grading
rules and sealed final holdout stayed fixed. We used development stories
and invented counterexamples to make design decisions. Previously seen
questions were reserved for the frozen comparison.

### Trial ranking logic

The [trial ranker](https://github.com/G9000/M.O.T.H.E.R/blob/dc38fc086e10c58cdf50e8c245cfb0572dd96891/src/search/rerank.rs) examined at most 20
authorized winning passages. It protects lexical slots in hybrid search,
complete phrases in semantic search and the strongest remaining meaning
match. A candidate must beat each passage it crosses under two estimates
of how much similarity its neighbours share. Both subtract a background
score from twice the original cosine similarity. One uses median similarity
to other passages. The other uses the mean of the nearest peers, taking
the square root of the number of peers and rounding up. Ties block a move.

The ranker makes at most one such insertion, preferring the largest gain
in reciprocal rank. This limits displacement in the remaining slots.
It cannot guarantee preservation of a relevant source near the cutoff.
No new encoder call, stored vector, privileged lookup or larger page is
required. The ranking and evidence policy versions invalidate old cursors.

### Retained evidence checks

The [attribute check](../src/search/attribute.rs) can withhold a lexical
match when a direct question needs an attribute or a clock reading absent
from the same claim. In one regression test a courier's arrival date
previously counted as a person's arrival date. The event check now rejects
that change of subject. A shared object alone can also miss an explicitly
requested Japanese action. Thai and Lao dependent vowel signs cannot
begin a qualifying trigram.

For [short direct claims](../src/search/claims.rs), the question and the
source must agree on the owner, the complete object and a naming or
location predicate. The owner must occur in both title and body. Basic
katakana can match an exact Latin transcription. The source needs one
affirmative value with traceable content offsets. This remains a limited
text check. It cannot generally establish identity, resolve homonyms,
interpret free-form corrections or assemble an answer across records.

A separate agent supplied [117 everyday concepts](../src/search/concepts.tsv)
in eight languages without access to project examples or evaluation data.
The glossary was checked for shape and conflicting entries. Its translations
were not independently certified. It provides object equivalence only.
The parser covers fewer languages and constructions than the glossary.

We also tried embedding a subject and its remaining question separately
on development data. Unrelated or merely similar words sometimes had
high scores. We rejected this as a way to endorse a source.

### Live connection

Three exact project ticket lookups through the connected ChatGPT app
returned the expected task first, included it in evidence, and resolved to
the same full revision on the first attempt. Those searches used the
installed MiniLM profile. This is a narrow connectivity and revision check.
The experiment did not install E5, modify a grant, import conversations
or measure spontaneous ChatGPT tool use.
