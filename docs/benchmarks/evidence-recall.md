# Supporting evidence in the first five results

27 December 2026 · Windows x64 · CPU · Synthetic Gardens

**E5 with the optional reader reached 85.71% evidence Recall@5** on the
open questions. It selected every required record for 96 of 112 searches,
up from 90. MiniLM reached 94, two short of the target. Keep MiniLM as
the default. The reader took several seconds on some questions, and
every improvement came from development stories.

## What changed

The [hybrid search checks](../semantic-search.md#questions-in-another-language)
can now locate a final decision or an approved charge deep in a journal.
They distinguish a replacement date from a cancellation, connect an
event with a separate trip to its venue, and check who stored an item.
They also recognize more multilingual activity, name and seller clues.
Each qualifying passage retains its record ID and original UTF-8 offsets.
The rules cover limited wording and can miss corrections or ambiguity.

An earlier build lost a valid answer in a long diary on both passes.
A short-account check had rejected a record beyond its inspection limit.
The [regression test](../../tests/garden_compat_search/grounding.rs) now
checks that a late answer survives. The final comparison below uses the
corrected build.

## Matched comparisons

The [project metric](../memory-recall-project.md#evaluation-rules--mot-43)
measures which required records appear in `search.answerEvidence.ids`
after screening the first five hybrid results. Candidate recall measures
which records appeared before screening. Both use 112 ranked questions,
including four contract checks. For these runs, every selection on an
answerable question covered all required IDs or was empty. The repeat
pass matched the first pass on every question's evidence recall.

| Profile | Evidence before | Evidence after | Complete /112 | Empty | Candidate recall | Median / p95 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| No model | 73.21% | 81.25% | 91 | 21 | 82.14% | 1.1 / 5.6 |
| MiniLM | 78.57% | 83.93% | 94 | 18 | 89.29% | 15.3 / 24.0 |
| E5 | 78.57% | 83.93% | 94 | 18 | 98.21% | 45.7 / 113.3 |
| MiniLM with reader | 79.46% | 84.82% | 95 | 17 | 89.29% | 29.2 / 7,309.9 |
| E5 with reader | 80.36% | **85.71%** | **96** | 16 | 98.21% | 36.0 / 3,456.7 |

Times cover the first hybrid pass including unsupported queries. Other
evaluations and builds shared this CPU. These figures show the cost of
slow requests under load. They cannot establish a speedup between builds.

| Profile | Candidate MRR / nDCG | Evidence MRR / nDCG | Relevant / selected IDs | Precision | Strict misses before → after |
| --- | ---: | ---: | ---: | ---: | ---: |
| No model | .8170 / .8181 | .8080 / .8092 | 94 / 98 | 95.92% | 270 → 256 |
| MiniLM | .8750 / .8797 | .8348 / .8360 | 97 / 101 | 96.04% | 314 → 306 |
| E5 | .9274 / .9413 | .8348 / .8360 | 97 / 101 | 96.04% | 204 → 202 |
| MiniLM with reader | .8750 / .8797 | .8438 / .8449 | 98 / 102 | 96.08% | 314 → 306 |
| E5 with reader | .9274 / .9413 | .8527 / .8538 | 99 / 103 | 96.12% | 204 → 202 |

ID precision covers 108 quality questions. Each profile retained four
extra IDs on otherwise relevant pages. All five withheld evidence on
all 21 unanswerable questions. Each model still returned candidate
records on those 21 searches. **All five failed the strict quality gate**,
which also checks candidate lists across modes and passes. Every profile
passed the hard checks and the individual regression comparison. Across
4,485 paired observations (844 retrieval and 53 capture per profile) there
were no regressions or unexpected errors. Offline tool replay accepted
all 46 expected workflows and rejected all 49 deliberate errors.

## What remains uncertain

- All profiles went from 6 to 9 of 10 on long records. E5 with the reader
  reached 20 of 30 across languages. The other profiles reached 19.
  The cross-language target is 24.
- E5 with the reader rose from 61 to 67 of 68 on development questions.
  The previously seen questions stayed at 29 of 44. MiniLM also reached
  67 of 68 and stayed at 27 of 44. The previously seen questions served
  as regression checks. The final holdout stayed sealed.
- Resampling the 34 paired stories gave a central 95% range for the gain
  of 1.65 to 10.20 percentage points with a model, and 3.25 to 13.91
  without one. Draw 34 stories with replacement in first-appearance
  order, keeping every question together. Divide the sum of paired recall
  changes by the sampled question count. For 10,000 draws, take sorted
  values 250 and 9,750. The generator starts at 1984 and updates
  `s = (1664525 * s + 1013904223) mod 2^32` before each index
  `floor(34 * s / 2^32)`. These ranges describe this open set only.
- Independent stories and real host acceptance remain untested. This
  measures supporting sources. A generated answer can still be wrong.

## Reproduction

Use the [profile instructions](../memory-evaluation.md#comparing-the-two-pinned-local-profiles)
and [reader instructions](../multilingual-handoffs.md#reproducing-the-experiment)
in private temporary directories. Run the frozen reference and candidate
`memory_eval` release executables on `--splits dev,seen` with the same
profile, assets and reader setting. Supply the matching reference JSON
to the candidate with `--baseline`, a fresh `--output` path and
`--require-quality`. Exit 1 here reflects the strict misses above.
The model and reader assets were verified locally. No download, owner
configuration change or live memory access was part of the evaluation.

The reference included the earlier word-boundary changes on top of
`2bf5f22`. Both binaries used the same cases, corpus, scoring and top-five
limit. The only changed entry in the evaluator's partial compiled-input
manifest was `search`. A comment was shortened after the measured build.

| Measured executable | SHA-256 |
| --- | --- |
| Reference | `a1c55839d43e232749b3fb61fe3779bba437f09af6d6a05941699040af98bf3e` |
| Candidate | `8d8ac4fe2ac152743252167735dc18d75a581fc08e9ef6144a8debeb7b19d802` |

## Default MiniLM follow-up

**MiniLM stayed at 83.93% (94/112).** The 85% target requires 96
complete answers at the observed all-or-empty coverage. On 12 searches,
the required source was absent from the first five results. Six other
searches had the right candidate but no supporting evidence after
screening. A relevant candidate alone cannot establish an answer.

The default encoder ran without a passage reader against the preceding
candidate above. Both passes found all the evidence on 67/68 development
questions and 27/44 regression questions. A development question asks
for a padlock opener. The source identifies a shed key but never states
which lock it fits. The search still withholds evidence there. The 44
previously seen questions stayed reserved for regression checks, and
the final holdout stayed sealed.

| First hybrid pass | MiniLM | No model |
| --- | ---: | ---: |
| Complete evidence before and after | 94/112 | 91/112 |
| Candidate Recall@5 | 89.29% | 82.14% |
| Candidate MRR / nDCG | .8750 / .8797 | .8170 / .8181 |
| Evidence MRR / nDCG | .8348 / .8360 | .8080 / .8092 |
| Relevant IDs / selected IDs | 97/101 | 94/98 |
| Evidence precision | 96.04% | 95.92% |
| Empty selections on answerable questions | 18 | 21 |
| Cross-language / long-record coverage | 19/30 · 9/10 | 19/30 · 9/10 |
| Median / p95 under concurrent load | 18.4 / 37.7 ms | 1.1 / 3.1 ms |
| Strict misses across modes and passes | 306 | 256 |

Both configurations passed all hard checks and recorded zero regressions
in 897 comparisons each. They withheld evidence on all 21 unsupported
questions and retained four extra IDs on otherwise relevant pages.
Both still failed the strict quality gate. The measured release evaluator
had SHA-256 `7b3cf941054e7d29f339c4d8f4d705e08c3571b42d88ee783c1f9027a68fba47`.

The optional E5 profile with the reader retained 96/112 (85.71%) with
zero regressions and 202 strict misses. Offline tool replay still accepted
46 expected workflows and rejected 49 deliberate errors.

### Additional development cases

The [48 new examples](../../experiments/multilingual-recall/reading-routines.tsv)
exercise multilingual journal entries, preferences, activity units, timing,
locations and names. Each question has a corrected source, a distractor
and a withdrawn copy. A second run hides the corrected source. The
[comparison script](../../experiments/multilingual-recall/verify_readings.py)
checks the candidate IDs, order, revisions and evidence on repeat.

An intermediate build already included the first 32 examples' fixes.
It selected the right record on 37/48 questions, selected an extra record
on five and returned evidence on five hidden-answer controls. The final
build selected only the correct record first on 48/48 and withheld evidence
on all 48 controls. These examples guided development. Their results
do not enter the 112-question score or estimate accuracy on unseen data.

Against the same intermediate build, the existing `development` set
improved from 27 to 28 supported answers out of 36. The `contrasts`,
`narratives` and `journals` sets stayed at 28, 39 and 37 out of 40
respectively. No case lost a supported answer or dropped in rank, and
all 156 hidden-answer controls remained empty.

To compare two release builds, supply their `blind_memory` executables
and the local MiniLM asset directory in the same private environment.

```powershell
python experiments/multilingual-recall/verify_readings.py --set routines --model mini --model-dir $modelDir $baselineAdapter $candidateAdapter
```
