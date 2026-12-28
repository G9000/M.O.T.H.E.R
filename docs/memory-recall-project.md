# Memory recall and evidence quality

13 December 2026 · [Project board](https://linear.app/mo-t-h-e-r/project/memory-recall-and-evidence-quality-9f71f8e35a0c/issues)

The [citation audit](benchmarks/citation-audit.md) removed 145 incorrect
citations and kept all 320 correct ones in development. On 84 independent
questions it removed 41 incorrect citations and one correct citation.
It failed the independent regression check and remains opt-in. Both
versions scored 94/112 on the original MiniLM evidence benchmark.

The [compact reader experiment](benchmarks/compact-reader.md)
added six correct citations across seven development sets and one on a
separate 72-question check. It added no incorrect citations. Both builds
still gave unsupported evidence on 10 of 24 independent controls.
MiniLM stayed at 94/112 with or without the compact reader. The 85% target
remains open and the reader is opt-in for evaluation.

The [29 December cross-language comparison](benchmarks/translated-events.md)
raised MiniLM retrieval from 19 to 28 of 36 translated development
questions. Supported answers rose from six to nine. On fresh independent
stories both builds found 10 of 24 translated sources and cited one.
Original MiniLM evidence recall remains 94/112 (83.93%). The final
holdout is sealed. See the comparison for the encoder and reader results.

The [multilingual passage verifier](benchmarks/passage-verification.md)
kept MiniLM at 94/112 (83.93%) and raised the language exercises from
188/204 to 189/204. On new development stories, unsupported answers fell
from 19/24 to 16/24. On separate independent stories both builds reached
65.63% evidence recall, missed all 12 translated questions and cited
unsupported evidence on 21/24 controls. The 85% goal remains open.
The 44 regression questions stayed separate and the final holdout is sealed.

The [competing evidence comparison](benchmarks/competing-evidence.md)
raised multilingual development results from 180/204 to 188/204.
The original MiniLM benchmark stayed at 94/112. On a new one-use set,
both builds reached 67.71% evidence recall and selected unsupported
evidence on 19 of 24 controls. The final holdout remains sealed.

The [source recovery comparison](benchmarks/source-recovery.md) found
three more complete candidate sets in development. The independent run
held at 69.79% evidence recall, with false support on 23 of 24 controls.
Default MiniLM remains two complete answers short of 85% on the original
112 questions.

The [28 December follow-up](benchmarks/everyday-recall.md) adds 120
development questions and a separate one-use test of MiniLM. The
44 previously seen questions remain reserved for regression checks.

On 27 December the [open evidence comparison](benchmarks/evidence-recall.md)
reached 96 of 112 with E5 and the optional reader. MiniLM alone reached
94 of 112. Independent qualification is still pending.

**Keep MiniLM as the default.** The [journal and event comparison](benchmarks/narrative-recall.md)
raised cross-language source selection from 16 to 18 of 30. The same
21 questions had a relevant record in the first five. Both gains came
from development stories. Previously seen stories remain at 1 of 12.
The target is 24 of 30. The [earlier spelling and schedule comparison](benchmarks/cross-script-recall.md)
raised support from 10 to 16.
The [multilingual handoff experiment](multilingual-handoffs.md)
checks completed work and an optional local passage reader.
The [16 December comparison](cross-language-recall.md)
checks multilingual recall and supporting passages with each profile.
The [13 December comparison](memory-recall-gap.md) tested earlier
evidence checks in the experimental E5 path. We rejected a
ranking change that lost two previously passing questions. On the
[second independent batch](blind-memory-v2-results.md), both tested
configurations selected unrelated sources for every unsupported question.
Neither qualified. The [previous comparison](memory-recall-followup.md)
and [first independent batch](memory-recall-blind-results.md) remain
available. The original baseline and diagnostics follow.

## Evaluation rules · MOT-43

Use the [memory v3 procedure](memory-evaluation.md) and reference revision
`74c1eda7a1692a2dc173ec38c5df14370c22b96c`. The scorer, relevance grades,
top five, access checks, correction history and fallback stay fixed. Use
fresh synthetic stores. The SHA-256 digests below identify the fixture bytes
in the Windows reference run. The encoder experiment also reports digests
after normalizing line endings to LF.

| Input | SHA-256 |
| --- | --- |
| `evals/memory-v3/cases.json` | `1ba039b9016ec43e75955830ae8e074610734784617b8f3f627f14ee7c6ea9ca` |
| `evals/memory-v3/corpus.json` | `5e52cd58eda1c5f5661e961b4308d68860b8a43065a1d05996e5295039658831` |

- Tune on development stories only. Use previously seen scenarios and live
  examples solely for regression checks. Keep all translations, revisions
  and paraphrases of a story in one split. Keep labels outside retrieval.
  Never add special cases for a known question, name, language pair or ID.
- The primary outcome is hybrid **evidence Recall@5** after screening.
  Report candidate Recall@5, first relevant rank, nDCG, complete coverage,
  extra evidence IDs, empty selections and unsupported answers separately.
  Compare each question in each mode and pass. Preserve failures and retries.
- Aim for 90% candidate recall and 85% evidence recall overall. The evidence
  recall targets are 80% on cross-language questions and 90% on long records.
  Require every unsupported question to return no evidence and every hard
  check to pass.
  Reject individual ranking regressions and increases in unsupported
  evidence. Report costs, precision and uncertainty alongside gains.
- Before qualification, freeze the candidate, thresholds, costs to measure,
  scoring code and independent scenario set. Compare it once with the
  baseline on the same unseen stories. Resample paired **stories** for
  uncertainty. If results guide further edits, retire that set and use
  fresh stories. The final memory holdout remains sealed.

## What the current system returns

The ordinary open run covers development and seen cases. The hybrid
ranking denominator is 112 answerable searches including four contract
checks. The evidence ID counts below use only the 108 answerable quality
questions. Both passes returned the same counts.

| Mode | Candidate Recall@5 | Evidence Recall@5 | Relevant / selected IDs | Evidence precision | Strict misses across modes and passes |
| --- | ---: | ---: | ---: | ---: | ---: |
| Literal fallback | 58.93% | 58.93% | 68 / 81 | 83.95% | 312 / 844 |
| MiniLM hybrid | 69.64% | 64.29% | 74 / 87 | 85.06% | 354 / 844 |

MiniLM found at least one source for 74 of 108 questions. After screening,
68 retained at least one. In both configurations, 11 pages included a
correct source **and** one or more distractions, for 13 extra IDs in total.
Each required source earns credit once per question. This precision divides
by actual selections and is distinct from the existing fixed Precision@5.
Both configurations endorsed zero IDs on 21 unsupported questions. The
21 empty selections measure evidence screening only. An assistant could
still use a lead incorrectly.

### Comparison with the reference

The candidate combined the late-passage change with the evaluation
diagnostics in an isolated Windows copy of the reference revision. For
each configuration we compared the ordered result IDs, evidence IDs and
revisions in all 844 observations across modes and passes. None changed.
The standard comparison included 53 additional capture previews, for
897 observations per configuration and zero regressions. Both configurations
passed every hard check. Both strict quality runs exited 1 because the misses
above remain. In a separate scripted tool replay, 46 valid trajectories
passed and all 49 deliberately incorrect trajectories failed as expected.
The replay does not measure autonomous tool choice by ChatGPT.

| Hybrid p95 in milliseconds | Reference first / repeat | Candidate first / repeat |
| --- | ---: | ---: |
| Literal fallback | 1.070 / 4.068 | 1.471 / 1.247 |
| MiniLM | 19.964 / 21.906 | 13.855 / 14.950 |

These single-run timings vary with load. An earlier overlapping MiniLM
run measured 32.741 / 17.049 ms. During overlapping jobs Windows locked
an executable and a service test timed out. Sequential verification
passed the release build and the full suite with 550 passed and 9 ignored.
No speedup is established.

### Depth and long records · MOT-41 and MOT-42

The development diagnostic follows the authorized list in five-result
pages. Each source must be readable by the same client at the same active
revision. Counts are questions with **any** required source among 64
answerable quality searches. The four contract checks stay separate.

| MiniLM search | First 5 | First 20 | First 50 |
| --- | ---: | ---: | ---: |
| Literal | 36 | 36 | 36 |
| Semantic | 38 | 45 | 46 |
| Hybrid | 43 | 46 | 46 |

Only three additional hybrid questions had a source deeper in the list,
at ranks 6, 14 and 17. The other 18 exhausted the returned list without a
source. This cannot identify why each source was missing upstream. Without
model assets all three modes used literal fallback and stayed at 36.
For each configuration the diagnostic completed 204 traces with zero
errors. All 228 required source ranks agreed with the official first
page on whether a source appeared and, if present, its exact position.

The [late-passage check](semantic-search.md) uses the winning span when
it extends beyond the prefix. It keeps the 2,048-byte budget and original
UTF-8 citation offsets. Focused tests exercise matching and rejection with
synthetic spans. No open-suite recall gain was observed. In particular, a
passage check cannot rescue a source that search never returned.

### Encoder and ordering · MOT-40 and MOT-45

The [offline comparison](../experiments/multilingual-recall/README.md)
ranked the same 79 active synthetic records for both encoders by raw
cosine similarity. On 64 development questions MiniLM retrieved all
required sources for 38 and multilingual E5 small for 57. Cross-language
coverage rose from 4/18 to 14/18. Mean Recall@5 rose from 60.16% to
89.84%. One literal query lost its source. Model files grew from 87.1
to 465.1 MiB and query p95 increased in both runs.

The paired difference was +29.7 percentage points. The descriptive 95%
bootstrap interval was +18.3 to +39.3 points across these 20 synthetic
stories. We drew 20 stories with replacement 10,000 times, retaining all
their questions and recalculating the question mean each time. To reproduce,
number stories from zero in first appearance order in the hybrid first pass.
Start at `x = 20261213`, update `x = (1664525*x + 1013904223) mod 2^32`
before each draw and use `floor(20*x / 2^32)`. Take the 250th and 9,750th
sorted differences. This interval describes sensitivity to the mix of
development stories.
The experiment bypasses production thresholds and evidence screening.
It cannot estimate unseen accuracy or justify changing the installed model.

**Reject the [tested reranker](../experiments/multilingual-recall/fusion.md).**
Reordering the first 20 E5 records recovered one missing source but moved
five others from first to second. Recall@5 rose to 91.41% while MRR@5 fell
from 0.846 to 0.822 and nDCG@5 fell from 0.855 to 0.841. The experiment
leaves end-to-end evidence precision, index size and service costs open.

## Project outcomes

| Issue | Evidence and decision |
| --- | --- |
| MOT-40 | [Native comparison](memory-recall-followup.md) recovered 29 missing candidates with no lost MiniLM passes. Individual rank losses block promotion. |
| MOT-44 | [Blind protocol](blind-memory-qualification.md) and independent custody for 12 fictional stories. |
| MOT-45 | [Second pass](memory-recall-reranking.md) improved development ranking. Regressions against the prior E5 build block release. |
| MOT-46 and MOT-47 | [Native structured reads](linked-temporal-recall.md) include bounded traversal and current revision checks. No free-form or hosted answer claim. |
| MOT-48 | [Reversible grouping design](consolidation-review.md) with two rollback probes. No automatic merge. |
| MOT-49 | [Connector recovery verified](connector-recall.md). Both injected interruptions recovered at the correct page. Hosted reliability and autonomous tool choice are separate measurements. |
| MOT-50 | [288 blind traces and 144 independent responses](memory-recall-blind-results.md). Neither model qualified. The challenge was retired. |
