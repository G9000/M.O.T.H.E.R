# Native multilingual memory trial

13 December 2026 · [MOT-40](https://linear.app/mo-t-h-e-r/issue/MOT-40/find-relevant-sources-for-multilingual-questions-that-miss-the-top)
· [Per-question comparison](../experiments/multilingual-recall/native-open.csv)
· [Reproduction](memory-evaluation.md#comparing-the-two-pinned-local-profiles)

**Keep E5 experimental.** It retrieved a relevant source for 26 of the 34
questions MiniLM missed. Screening accepted a newly retrieved source on
only one question. The model also introduced a ranking loss in hybrid
search and a previously passing failure in semantic search.

## Results on development and previously seen stories

Both models used the same local v1 authorization, indexing, pagination and
evidence paths on synthetic Gardens. The first and repeat passes had the
same per-question rankings, selected sources and outcomes. Each column
below describes one pass. We did not combine the passes.

| Measure | MiniLM | Multilingual E5 small |
| --- | ---: | ---: |
| Hybrid candidate Recall@5 | 69.64% | 91.96% |
| Hybrid candidate MRR@5 | 0.6540 | 0.8329 |
| Hybrid candidate nDCG@5 | 0.6650 | 0.8520 |
| **Evidence Recall@5** | **64.29%** | **65.18%** |
| Evidence MRR@5 | 0.6339 | 0.6429 |
| Questions with any relevant candidate | 74/108 | 100/108 |
| Questions with all required candidates | 74/108 | 98/108 |
| Questions with any relevant evidence | 68/108 | 69/108 |
| Relevant / selected evidence IDs | 74/87 | 75/88 |
| Evidence precision | 85.06% | 85.23% |
| Extra evidence IDs on mixed pages | 13 on 11 pages | 13 on 11 pages |
| Unsupported questions with empty evidence | 21/21 | 21/21 |
| Strict misses across modes and both passes | 354/844 | 234/844 |

The macro rankings include 108 answerable quality cases and four contract
checks. Question counts and selected evidence precision exclude the contract
checks. Raw hybrid lists grew noisier. Across the 112 ranked cases the
number of extra candidate IDs rose from 364 to 441. On the 21 unsupported
searches, 94 raw IDs became 105. None passed evidence screening.

The paired changes were +22.32 percentage points for candidate recall and
+0.89 points for evidence recall. Descriptive 95% bootstrap intervals were
+15.49 to +28.81 and 0 to +2.91 points respectively. We used the
[recorded resampling method](memory-recall-project.md#encoder-and-ordering--mot-40-and-mot-45)
with 34 draws of whole scenarios for each replicate, across the 112 ranked
questions. These open cases do not establish an improvement on unseen stories.

## Where support was lost

| Quality group | MiniLM candidates | E5 candidates | MiniLM evidence | E5 evidence |
| --- | ---: | ---: | ---: | ---: |
| Cross-language Recall@5 | 16.67% | 80.00% | 13.33% | 16.67% |
| Long-record Recall@5 | 60.00% | 80.00% | 60.00% | 60.00% |
| Multi-source Recall@5 | 66.67% | 88.89% | 66.67% | 66.67% |

- The 68 questions with existing evidence retained it. Of the 34 earlier
  misses, eight still had no source and 25 gained a lead only. The new
  evidence hit was `bakery-cross-es`.
- The six earlier screening exclusions all remained leads. These were
  `food-mixed`, `bookclub-mixed`, `hike-paraphrase`, `tea-cross-en`,
  `marathon-paraphrase` and `shedkey-distractor`.
- Across the 31 questions with a relevant candidate and no selected support,
  30 relevant source occurrences were marked `meaning_only` and two
  `missing_name`. A topic or name alone cannot verify the requested detail.
- `tea-cross-en` dropped from second to fourth in hybrid and semantic search.
  In semantic mode `velo-literal` fell from second to outside the top five.
  Literal results were unchanged. No previous hybrid pass failed.

The [CSV](../experiments/multilingual-recall/native-open.csv) contains all
139 v1 cases in each of the three modes. The two passes were checked for
equality before exporting one copy. Lists use a vertical bar in rank order.
Only hybrid has an evidence list. A loss in `candidates.extraIds` means
more distractors, even if the expected sources and their ranks survived.

## Development, failures and checks

The first development run carried MiniLM's code-alternative threshold over
to E5. On both passes the semantic search returned unrelated records for
three standalone codes that should have returned nothing. A fourth check
failed when short, unrelated results accompanied the required long preview.
The evaluator exited 2. No forbidden target appeared. We stopped that
candidate before the seen regression run.

We changed E5 semantic lookups of standalone ASCII codes to require an
exact whole token in searchable text. This removes approximate alternatives
for these queries. The rule uses the existing identifier parser. It has no
access to scenario names, IDs or expected answers. We left ordinary questions,
the five-result limit, fixture labels and evidence checks unchanged.

After that change, development hybrid coverage went from 43 to 59 of 64
answerable quality questions. Evidence coverage went from 41 to 42.
The E5 [depth diagnostic](memory-evaluation.md#diagnostic-runs) found every
required candidate for 58/64 at five, 63/64 at twenty and 64/64 at fifty.
All 204 traces completed without errors. All 228 target ranks agreed with
the first page on membership and position. Deeper pages earned no credit.

The fixed revision then ran on `dev,seen`. Each model passed the hard
checks with zero unexpected errors. Both strict runs exited 1 because
quality misses remain. MiniLM and no-model fallback each matched all 897
same-configuration baseline comparisons. The independent cross-model
comparison exposed the regressions above. The final memory holdout stayed
closed. The linked-memory [structured tests](linked-temporal-recall.md)
are separate from these scores.

## Cost and provenance

| Windows CPU measurement | MiniLM | E5 |
| --- | ---: | ---: |
| Hybrid p50 / p95 first pass | 10.74 / 16.20 ms | 20.42 / 28.03 ms |
| Hybrid p50 / p95 repeat pass | 10.71 / 15.77 ms | 20.58 / 25.26 ms |
| Load plus indexing for hybrid | 10.37 s | 20.61 s |
| Whole open run wall time | 43.87 s | 78.19 s |
| Sampled process CPU time | 78.06 s | 147.34 s |
| Sampled peak working set | 205 MiB | 1,190 MiB |
| Verified model files | 87.1 MiB | 465.1 MiB |
| Vector payload | 911,585 bytes | 911,585 bytes |
| Indexed records / passages | 79 / 588 | 79 / 588 |

Optimized Windows builds used four Rayon workers. CPU and peak working set
were sampled every 150 ms. Tests and the depth diagnostic overlapped part
of the runs. These are single-run observations under load. The timings
exclude any hosted assistant or connector round trip. Both indexes had
zero partial or unembeddable records. The payload excludes database overhead.

The isolated build used the [reference fixture](memory-recall-project.md)
plus the scoped changes to the local encoder, native search and evaluator.
Both reports have executable SHA-256
`72282290cca424da2f29410215316efa9b38ea3a5359dc164a2c3cbfcb8d9be7`.
The [encoder pins](../src/embedding.rs) and [comparison diagnostic](../experiments/multilingual-recall/compare-dev.ps1)
identify the assets and comparison rules. No owner database, service
configuration or installed model was changed.
