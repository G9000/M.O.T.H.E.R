# MiniLM evidence for competing people and events

28 December 2026 · Windows x64 · CPU · Synthetic data

The original [evaluation](../memory-recall-project.md#evaluation-rules--mot-43) still gives default MiniLM **94/112 complete answers (83.93%)**. The target is 96. Candidates cover 100/112 (89.29%), one short of 90%. Twelve questions lack a required record in the first five. Six more have the record available but lack complete evidence.

## What the candidate checks

- Loans, transfers and directions need a named participant, the right action and the same item. An inverse borrowing statement can establish a loan. A dispatch alone cannot establish receipt.
- A trip needs an explicit travel mode, the requested actor, tense and destination. Lesson and market questions can match additional wordings in other languages. The original quotation and its byte offsets remain the citation.
- An explicit conflicting weekday or day part can rule out a short note. An incidental clock reading cannot establish a price. A translated possessive must remain explicit for a personal item.
- If every one of the first 20 candidates is a lead and the optional reader is inactive, search checks up to 20 more before pagination. It returns the same requested page size. Within the screened set, a single sentence about the same named subject can outrank an answer with fewer details. Ranking alone cannot promote a rejected lead to evidence.

The [integration tests](../../tests/garden_compat_search/evidence_selection.rs) include reversed loans, conflicting accounts, the wrong performance, incidental clocks, a correct answer behind 24 leads and misleading titles. The [role questions](../../experiments/multilingual-recall/role-questions.json) are synthetic development data.

## Original benchmark

Only the 68 development questions informed changes. The 44 previously seen questions served only as a regression check. **The final holdout stayed sealed.** The baseline is the previous [source recovery build](source-recovery.md). Both arms used the same approved snapshots, access rules and top five.

| First hybrid pass | Candidates before → after | Complete evidence before → after | Strict misses |
| --- | ---: | ---: | ---: |
| MiniLM | 100 → 100 | 94 → 94 | 306 |
| No model | 92 → 92 | 91 → 91 | 256 |
| E5 with reader | 110 → 110 | 96 → 96 | 202 |

MiniLM stayed at 67/68 on development and 27/44 on regression. It produced zero evidence IDs on the 21 unanswerable checks. On the 108 quality questions, 97 of 101 selected IDs were relevant. Four contract checks also contribute to the 112-question denominator.

All three configurations passed hard checks and recorded zero regressions in 897 paired observations each. All three still exited with status 1 under `--require-quality`. The final column counts failures across modes and passes and stayed unchanged. These are synthetic protocol results. No live harness acceptance or personal accuracy was measured.

## Development checks with MiniLM

The language exercises use one answer per question. They also run with the correct record hidden. These small, targeted sets measure behavior during development and cannot establish accuracy on unseen stories.

| Language set | Before | Candidate |
| --- | ---: | ---: |
| Development | 28/36 | 30/36 |
| Contrasts | 28/40 | 31/40 |
| Narratives | 39/40 | 40/40 |
| Journals | 37/40 | 39/40 |
| Routines | 48/48 | 48/48 |
| Total | 180/204 | 188/204 |

No previously supported answer was lost, no correct rank fell and no extra IDs appeared in the language exercises or their controls.

In the harder sets below, a positive question can require multiple sources. Complete evidence means that every required source is present. Extra IDs are counted separately, so complete answers can still contain distracting citations.

| Development set | Complete evidence, both builds | Extra IDs on positives | Controls with false support | IDs cited on controls |
| --- | ---: | ---: | ---: | ---: |
| Competing people and events | 39/48 | 55 → 49 | 22 → 19 of 24 | 56 → 46 |
| Two-source stories | 31/48 | 42 → 42 | 14 → 13 of 24 | 24 → 23 |
| Everyday questions | 39/80 | 36 → 31 | 6 → 6 of 40 | 11 → 9 |
| Everyday answers hidden | — | — | 41 → 34 of 120 | 41 → 34 |

## One-use independent comparison

A separate author prepared 12 fictional stories in 12 languages without reading the implementation, earlier trials or benchmark fixtures. The packet included nine corrections and four late passages beyond 3,000 UTF-8 bytes. The author supplied the two hashes before evaluation. Both builds and the scorer were frozen before the paired run. Only aggregate results were reviewed. Custody was procedural under a shared Windows account. These stories are now retired. The separate final holdout was never opened.

| MiniLM on new stories | Before | Candidate |
| --- | ---: | ---: |
| Candidate Recall@5 | 84.38% | 84.38% |
| All required candidates | 40/48 | 40/48 |
| Evidence Recall@5 | 67.71% | 67.71% |
| All required evidence | 32/48 | 32/48 |
| Evidence on 24 same-language questions | 91.67% | 91.67% |
| Evidence on 12 translated questions | 16.67% | 16.67% |
| Evidence on 12 two-source questions | 70.83% | 70.83% |
| Relevant IDs on answerable questions | 41/91 | 41/91 |
| Controls with unsupported evidence | 19/24 | 19/24 |
| IDs cited on controls | 51 | 50 |
| Median / p95 query time | 18.4 / 26.7 ms | 18.1 / 24.9 ms |

Recall averages the fraction of required IDs found per question. Complete evidence requires all of them. Eight questions lacked a required candidate, and eight more had the right candidates but incomplete evidence. Only 45.05% of selected IDs on answerable questions were relevant.

The candidate reduced the number of wrong citations on controls by one. Both builds still selected evidence on 9/12 missing details, 4/4 ambiguous subjects, 3/4 withdrawn answers and 3/4 denied answers. The grader checked that results came from accessible, current records. A visible distractor can still be an incorrect citation.

There were zero question-level regressions. Paired changes and their 95% story bootstrap intervals were zero for both recall metrics, complete evidence and false support. This small trial found **no independent recall gain**. It cannot establish personal accuracy or estimate performance in each language.

Keep the targeted fixes. MiniLM has not qualified for the 85% evidence, 90% candidate and zero false-support targets. The next experiment should test a multilingual evidence reader against newly authored development stories, especially cases where several visible notes mention the same people. Compare each answer against a particular passage and retain the option to return no evidence. Use fresh independent stories for the next frozen build.

## Frozen inputs and binaries

| Artifact | SHA-256 |
| --- | --- |
| Baseline search adapter | `083c706301c4946e025771591b6c928928543ee8fc62b0b8fc788cb7fb3b3f51` |
| Candidate search adapter | `7d04d738d765c169e335e6d159233c4ee00fc292063cce18ab99ab686118ef4e` |
| Baseline memory evaluator | `8d98511a41b489d911b27d0887463642df5dac555bdc75c535d85c85baeeb89c` |
| Candidate memory evaluator | `cf1a5e3bba640e6c90250fc81a3f88046a91298750b412db322ea80eb2834ff3` |
| Role development cases | `4a586dbc065f96d9ad411ee89d6e5afd1f000fb8cb21451cd1a4a1e2279a0774` |
| Independent questions and records | `5c6a1d9aaa8e8492f4008f87962ebeb6956d2693ab23b44649b68426fa29368e` |
| Independent scoring key | `a9f07acbeba5f8bb906d213808ffd14435990a8b3492637199f671a58cbd7140` |
| Runner | `595bed734c52fd9cf64ecbdbdfc61b47623775cb97272e0436139556d3286d02` |
| Grader | `1e909124f826267a96ff18f728b0c141ed07adc735ee6e1c85e8d5ff8329e708` |

## Reproducing the development runs

Use [owner-private scratch space](../garden-service.md#build-and-private-paths) outside Git. Preserve the release builds of `blind_memory` from before and after the changes as `$before` and `$after`. Set `$model` to the pinned MiniLM directory and `$private` to a new scratch directory. These comparisons never require the retired packet.

```powershell
$compare = 'experiments/blind-memory/compare_search.py'
python -B $compare $before $after $model "$private/roles" --roles
python -B $compare $before $after $model "$private/sources" --sources
python -B $compare $before $after $model "$private/everyday"
python -B $compare $before $after $model "$private/hidden" --hide-answers
foreach ($set in 'development','contrasts','narratives','journals','routines') {
    python -B experiments/multilingual-recall/verify_readings.py --set $set --model mini --model-dir $model $before $after
}
```

The [paired runner](../../experiments/blind-memory/compare_search.py) records the input, executable and scorer hashes. The [grader](../../experiments/blind-memory/qualify.py) checks access, current versions, response consistency, question-level regressions and paired 95% intervals with 10,000 story resamples. The one-use packet and all question-level results stay outside the repository.
