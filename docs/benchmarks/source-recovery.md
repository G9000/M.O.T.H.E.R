# Recovering sources and rejecting unsupported matches

28 December 2026 · Windows x64 · CPU · Synthetic Gardens

Default MiniLM still selects all required evidence on **94/112 questions
(83.93%)**. The 85% target requires 96. A result in the first five is
a candidate. It counts as evidence only if the search accepts it as
support for the answer.

## Independent comparison

**No measurable recall gain on new stories.** A separate author prepared
12 stories in 12 languages, with nine corrections and four stories with
required passages beyond 2 KiB. Both file hashes were committed before
testing. The baseline and frozen candidate ran once each, with two
passes per build. Only aggregate results were reviewed. The isolation
was procedural within one Windows account. This small synthetic test
cannot establish personal accuracy or language-specific performance.

| First hybrid pass | Before | Updated |
| --- | ---: | ---: |
| Candidate Recall@5 | 86.46% | 86.46% |
| All required candidates | 41/48 | 41/48 |
| Evidence Recall@5 | 69.79% | 69.79% |
| All required evidence | 33/48 | 33/48 |
| Candidate MRR / nDCG | .773 / .789 | .773 / .789 |
| Evidence MRR / nDCG | .688 / .681 | .688 / .681 |
| Relevant / selected IDs | 42/76 | 42/76 |
| Extra IDs on supported questions | 34 | 34 |
| Empty selections on supported questions | 13 | 13 |
| False support on negative controls | 23/24 | 23/24 |
| IDs cited on negative controls | 47 | 45 |
| Median / p95 latency | 17.1 / 27.3 ms | 18.8 / 28.5 ms |
| Indexing time | 8.86 s | 8.94 s |

Seven questions lacked a required candidate. On eight more, the right
records were available but screening missed at least one. A correct
source accounted for just 55.26% of selected IDs on answerable questions.
There were zero paired regressions. The paired changes and bootstrap
intervals for candidate recall, evidence recall, complete evidence and
false support were all zero on these stories.

Both builds selected evidence for 11 of 12 missing details and all four
questions in each of the ambiguous, withdrawn and restricted groups.
The citations came from visible records. Neither build returned a
restricted record, a withdrawn record or an obsolete revision. The
updated build cited two fewer wrong IDs without eliminating false
support on any additional question.

Keep the narrow fixes in the working tree. The result does not qualify
MiniLM for an 85% claim. The next evaluation should test whether a
statement actually answers the requested part of the question when
several accessible records discuss the same subject. Preserve the
same access, abstention and per-question regression checks.

## What changed

The [hybrid search](../semantic-search.md#questions-in-another-language)
checks each part of certain two-part questions separately. It can cite
a self-contained statement deep in a journal, or keep a translated
topic as a lead for inspection. For price, count and time questions,
it can reject a note that lacks a plausible value. A number elsewhere
in the note can still slip through. A storage claim needs a matching
person, item and location.

A development test exposed a missing conflict check for a short
record and a long journal. Both parts now use the same source checks
as single questions. One intermediate build accepted an incomplete
structured record. The final code retains the short limit for structured
properties and checks sentence lengths in longer journals.

## Original benchmark

The [evaluation rules](../memory-recall-project.md#evaluation-rules--mot-43)
and the top five stayed fixed. We used the 68 development questions for
development, checked only aggregate results on the 44 previously seen
questions and left the final holdout sealed.

| First hybrid pass | Before | Updated |
| --- | ---: | ---: |
| All required candidates | 100/112 | 100/112 |
| All required evidence | 94/112 | 94/112 |
| Evidence on development questions | 67/68 | 67/68 |
| Evidence on regression questions | 27/44 | 27/44 |
| Evidence across languages | 19/30 | 19/30 |
| Evidence on long records | 9/10 | 9/10 |
| Candidate MRR / nDCG | .875 / .880 | .875 / .880 |
| Evidence MRR | .835 | .835 |
| Relevant / selected IDs | 97/101 | 97/101 |
| False support on negative controls | 0/21 | 0/21 |

Twelve questions lacked a required candidate. Screening left six more
without complete evidence. The four extra IDs occurred on four otherwise
supported questions. The ID counts cover the 108 quality questions.
The 112-question denominator also includes four contract checks.

The MiniLM and no-model comparisons both passed hard checks with no
regressions in 897 paired observations per configuration. Evidence
without a model stayed at 91/112. The stricter `--require-quality`
command exited with status 1 in both runs. It still counted 306 misses
with MiniLM and 256 without a model across all modes and passes.

The opt-in E5 model with its reader stayed at 96/112 with zero
regressions in 897 paired observations. Its strict gate still counted
202 misses. We kept MiniLM as the default. Updated median / p95 times
were 20.0 / 32.7 ms with MiniLM, 1.2 / 4.3 ms without a model and
33.8 / 2,386.9 ms with E5 and the reader. These runs overlapped with
other local work. Treat the timings as observations under load.

Five additional source checks covered 204 development questions and
their hidden counterparts. The updated build supported 48/48 routine,
39/40 narrative, 37/40 journal, 28/40 contrast and 28/36 other
development questions. None lost support or rank, and the checks
found no extra IDs. These are separate development measurements.

## Development comparisons

The [new development stories](../../experiments/multilingual-recall/source-questions.json)
cover ten languages. Each of the 12 stories includes two revised facts,
a distractor, hidden and withdrawn copies, two local questions, a
translation, a question requiring both sources and two absent details.

| First hybrid pass | Before | Updated |
| --- | ---: | ---: |
| All required candidates | 43/48 | 46/48 |
| Candidate MRR / nDCG | .778 / .809 | .826 / .862 |
| Evidence Recall@5 | 67.71% | 67.71% |
| All required evidence | 31/48 | 31/48 |
| Evidence MRR / nDCG | .656 / .645 | .656 / .645 |
| Relevant / selected IDs | 42/84 | 42/84 |
| Empty selections on supported questions | 11/48 | 11/48 |
| False support on negative controls | 22/24 | 14/24 |
| IDs cited on negative controls | 48 | 24 |

The three additional candidate hits remained leads. The estimated
change in candidate recall was +6.25 percentage points (95% interval
0 to +12.5). False support fell by 33.33 points (−54.17 to −12.50).
The evidence recall metric gives partial credit when one of two
required sources is selected. Complete coverage requires both.

On the [earlier development set](everyday-recall.md), candidate
coverage rose from 63/80 to 64/80. Complete evidence rose from 38/80
to 39/80, a change of +1.25 points (0 to +3.75). Both runs selected
36 extra IDs. False support fell from 8/40 to 6/40 and from 42/120 to
41/120 when all correct sources were hidden. No question regressed in
these three comparisons.

## Frozen comparison

| SHA-256 | Digest |
| --- | --- |
| Independent inputs | `785eb219701c7856df5b71ee8b75a0f57cb28741aafa1ea01d8f1a85c256b367` |
| Independent labels | `37b624f35efe26c5dfd7ee15f5a085c8efe3a8498e97d9f025c9cdf2b9d36640` |
| Baseline adapter | `592e492ec017f8d7c1c8c8cca5cb8d4de512f5d692d5c54918644b3422db9bf2` |
| Updated adapter | `083c706301c4946e025771591b6c928928543ee8fc62b0b8fc788cb7fb3b3f51` |
| Updated memory evaluator | `8d98511a41b489d911b27d0887463642df5dac555bdc75c535d85c85baeeb89c` |
| Comparison runner | `ba8640451d4ed687969cfe648ef58d0428f67e866b1f453cef4109f45644911c` |
| Grader | `1e909124f826267a96ff18f728b0c141ed07adc735ee6e1c85e8d5ff8329e708` |

## Reproducing development results

Use [private scratch space](../garden-service.md#build-and-private-paths)
outside the checkout. Save the baseline and candidate release builds of
the `blind_memory` example separately. Set `$before` and `$after` to
those executable paths, `$model` to the pinned MiniLM directory and
`$private` to the private scratch directory. Use new output directories.

```powershell
$compare = 'experiments/blind-memory/compare_search.py'
python -B $compare $before $after $model "$private/sources" --sources
python -B $compare $before $after $model "$private/everyday"
python -B $compare $before $after $model "$private/hidden" --hide-answers
python -B -m unittest discover -s experiments/blind-memory -p "test_*.py"
```

The [runner](../../experiments/blind-memory/compare_search.py) sends
only records and questions to each adapter. The [scorer](../../experiments/blind-memory/qualify.py)
checks current revisions, access and repeatability. It compares matched
questions and estimates 95% intervals with 10,000 paired bootstrap samples
by story. The independent packet is retired. Future changes need new
stories before any further independent comparison.
