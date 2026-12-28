# Cross-language retrieval and evidence with MiniLM

29 December 2026 · Local Windows x64 CPU · Synthetic data

We compared the [previous verification build](passage-verification.md) with a local candidate using the same pinned MiniLM files and five-result limit. The default path still uses one encoder. No model or live store changed. Only development data informed the changes. The original 44 previously seen questions remained regression checks. The final holdout stayed sealed.

## Where translated questions lose their answers

The [new development set](../../experiments/multilingual-recall/translated-questions.json) covers 12 stories in 12 source languages. Each story has two local questions, three translations about the same facts, one question requiring both sources and two unsupported controls. The 84 records include corrected sources, withdrawn copies, inaccessible copies and distractions.

The [adapter](../../examples/blind_memory.rs) checks access, versions and original byte spans. It records the reason a returned source remained a lead. The [runner](../../experiments/blind-memory/compare_search.py) keeps expected answers out of search, checks repeatability and counts each required translated source at its returned rank or outside the first five. Neither the scorer nor the relevance labels changed. The returned rank includes the effect of screening. A missing source may have ranked lower or never entered retrieval.

Before changes, 17 of the 36 translated questions had no correct source in the first five. Of the other 19, seven were withheld as translated terms, five as semantic similarity alone, and one for a missing name. Six retained their evidence. The same build supported 22/24 local questions about these facts.

## What changed

- Added multilingual terms for everyday objects, food, transport and sports. A name and a translated topic in one sentence can identify a lead. A name alone cannot establish a fact.
- Added [event checks](../../src/search/claims/events.rs) for an explicit actor or named group, a matching action and a day, clock time, location, count or route number. They check the original sentence, preserve the citation range, and defer to existing specialised checks. An English clock question no longer asks this parser to find a team just because Portuguese uses the word “time” for a team.
- Extended location checks to compound verbs and distinguished paying for work on an item from buying it. A second conflicting direct account withholds both citations.

The first development version added leads on names alone and accepted a revised schedule. Existing tests caught both problems. It also selected an unrelated return trip and lowered one correct rank on development stories. We removed name-only expansion, preserved the existing subject checks and required the requested direction and time of day for route evidence.

These rules only cover a subset of constructions. They need a shared name and identifiable topics. They do not resolve arbitrary pronouns, translate free text or guarantee a correct answer. The comparison below measures which records qualify for citation. It does not score generated replies.

## Default MiniLM on development stories

Each row below counts only single-source translated questions. “Found” means the expected current source appeared in the first five, “First” means it ranked first, and “Cited” means it was among the selected evidence IDs. Some pages also contain extra citations.

| Set | Questions | Found before → after | First before → after | Cited before → after |
| --- | ---: | ---: | ---: | ---: |
| New set | 36 | 19 → 28 | 8 → 17 | 6 → 9 |
| Everyday | 40 | 24 → 25 | 8 → 10 | 4 → 4 |
| Competing events | 12 | 11 → 11 | 6 → 6 | 5 → 5 |
| Passages | 12 | 5 → 6 | 1 → 3 | 2 → 3 |
| Two-source stories | 12 | 10 → 10 | 5 → 5 | 2 → 2 |
| All translated development questions | 112 | 69 → 80 | 28 → 41 | 19 → 23 |

These 112 translated development questions are separate from the original 112-question evaluation. On the new set the candidate still lacked a correct source in eight of the top fives. The 19 retrieved but uncited sources were withheld for translated terms alone (14), semantic similarity alone (4) or a missing name (1).

For all 72 answerable questions in the new set, complete evidence rose from 37 to 40. Evidence Recall@5 credits each required source equally within its question. It rose from 53.47% to 57.64%. The paired 95% interval for that gain spans 0 to 11.11 percentage points. Candidate recall rose from 76.39% to 88.89%, with a paired interval for the gain of 2.78 to 23.61 points. We resampled whole stories 10,000 times. These development intervals describe sensitivity to the chosen stories and cannot establish generalisation.

On the 72 questions, 49 of 103 selected IDs were correct before and 52 of 104 after. Nine of 24 controls still produced unsupported evidence, with 18 wrong citations. Query median / p95 went from 17.5 / 24.6 ms to 27.9 / 41.6 ms. Other local work ran concurrently, so the timing is indicative only.

No paired question regressed on those five sets or on the all-hidden everyday run. On that last run 34/120 controls still received false support. The five separate language exercises stayed at 189/204, with no support losses, lower correct ranks or extra IDs, including when correct sources were hidden.

### Changing the encoder alone

Using the same candidate code on the same development set, [multilingual E5](../semantic-search.md) found all 36 translated sources and ranked 26 first. It still cited only 9/36. The other 27 were rejected for similarity alone (12), translated clues alone (12) or a missing name (3). All 72 answerable questions retained the same 52 correct and 52 extra IDs in total. The same nine controls received unsupported evidence. The reader was disabled in both arms. This separates a gain in retrieval from a gain in supported answers.

## Separate optional reader experiment

On the unchanged baseline we ran the existing opt-in local multilingual reader. It can supplement a short candidate list with names before checking passages. The encoder, store, records, questions and page limit stayed fixed. We counted newly supported sources separately according to whether they had been in the baseline top five.

| Translated development questions | Baseline | With reader | New support on existing candidates | New support outside baseline top five |
| --- | ---: | ---: | ---: | ---: |
| New set | 6/36 | 15/36 | 6 | 3 |
| Everyday | 4/40 | 15/40 | 9 | 2 |
| Competing events | 5/12 | 5/12 | 0 | 0 |
| Passages | 2/12 | 4/12 | 1 | 1 |
| Two-source stories | 2/12 | 2/12 | 0 | 0 |

On the new set, p95 query time rose from 22 ms to 2,201 ms. On everyday controls the reader produced one additional unsupported answer. On two competing-event questions it added wrong IDs and lowered correct ranks. MiniLM with this reader on the original open evaluation reached 95/112, still below 85%. The hard checks passed and the strict quality check failed. We kept the reader optional. No reader was used for the independent comparison.

On the revised search, enabling the reader on the new development set raised translated sources found from 28 to 31 of 36 and citations from 9 to 19 of 36. Across all 72 positives, complete answers increased from 40 to 50 without an individual regression. The number of extra IDs remained 52 and the same 9/24 controls still had unsupported evidence. In this comparison p95 query latency rose from 23.6 ms to 2,241 ms. This was a separate development experiment and has no independent result.

The most useful next test is a smaller passage reader that can reject weak matches. Measure the effect on a fixed candidate list first, including competing subjects and hidden answers. Compare the full pipeline separately on new stories. Keep the existing reader optional given the observed costs and false support.

## Original open evaluation

MiniLM remains at **94/112 (83.93%)**. The 85% threshold requires 96 complete answers. There were 67/68 development successes and 27/44 on regression checks. The cross-language portion remained at 19/30, with 21/30 relevant candidates. The 21 unanswerable questions returned zero evidence IDs. Of 101 selected IDs on the 108 answerable quality questions, 97 were relevant. Four contract checks also contribute to the 112.

| Hybrid profile | Sources found before → after | Complete evidence before → after | Strict failures |
| --- | ---: | ---: | ---: |
| Default MiniLM | 100 → 100 | 94 → 94 | 306 |
| No model | 92 → 92 | 91 → 91 | 256 |
| MiniLM with reader | 100 → 100 | 95 → 95 | 306 |
| E5 with reader | 110 → 110 | 96 → 96 | 202 |

Each profile passed the hard checks and recorded zero per-question regressions in 897 paired observations. All four exited with status 1 under `--require-quality`. The last column counts failures across modes and passes. For default MiniLM, candidate MRR@5 was 0.8750, nDCG@5 was 0.8797 and evidence MRR@5 was 0.8348 in both builds. Median / p95 latency went from 34.5 / 119.3 ms to 42.3 / 104.5 ms.

## Independent comparison

A separate author prepared 12 stories in 12 source languages without access to the search implementation or previous trials. The two input hashes were supplied before evaluation. Each arm searched the same 48 synthetic records for 12 local, 24 translated and 12 two-source questions, plus 24 controls. Nine questions involved late passages in three stories. We froze both binaries, the scoring procedure and the [project targets](../memory-recall-project.md#evaluation-rules--mot-43) before one paired run. We reviewed aggregate results only and retired the packet. Custody was procedural under a shared Windows account.

**Neither build generalised well.** Both retrieved 10/24 required translated sources and cited 1/24. None of those sources ranked first. Six ranked second, one third, two fourth and one fifth. Of the nine retrieved but uncited sources, six had similarity alone, two had only translated clues and one lacked a matching name. Fourteen did not appear on the page.

| Independent measure | Before | Revised search |
| --- | ---: | ---: |
| Candidate Recall@5 | 60.42% | 60.42% |
| Complete candidate sets | 29/48 | 29/48 |
| Evidence Recall@5 | 38.54% | 38.54% |
| Complete evidence | 18/48 | 18/48 |
| Same-language evidence | 11/12 | 11/12 |
| Two-source evidence recall | 54.17% | 54.17% |
| Relevant IDs on answerable questions | 25/36 | 25/36 |
| Controls with unsupported evidence | 13/24 | 13/24 |
| Wrong IDs on controls | 21 | 21 |
| Median / p95 query time | 38.2 / 55.7 ms | 45.5 / 88.8 ms |
| Indexing time | 17.57 s | 20.14 s |
| Store bytes | 1,118,208 | 1,118,208 |

Both arms left 28 answerable pages empty. Ten pages mixed accurate and unrelated citations. Precision on answerable questions was 69.44%. Candidate MRR / nDCG were 0.4694 / 0.5034 and evidence MRR / nDCG were 0.3750 / 0.3724. Seven of 12 absent facts and two of four each for ambiguous, withdrawn and denied facts received false support. Current versions and access checks passed. Visible distractions could still be cited incorrectly.

Zero individual questions regressed. Paired changes and 95% story bootstrap intervals were zero on both recall measures, complete coverage and false support. This small trial showed no independent improvement. The builds ran under varying concurrent load. Timing and scores on different independent story sets should not be compared as if they were paired.

The default has not reached the 90% candidate, 85% evidence and zero unsupported-answer goals. The 80% cross-language evidence target also remains open. No personal data, installed owner, live harness or final holdout was tested.

## Frozen inputs and builds

| Artifact | SHA-256 |
| --- | --- |
| Baseline comparison adapter | `a86d76517d074d6c596c71703e16a44cc158107d0813c80d577fb69b4fa90484` |
| Candidate comparison adapter | `b0852c5386d7c88be521cbaf814a10c59bd0e9ea8697a4f591d2f82456c6e4c6` |
| Baseline memory evaluator | `51b6d2e6fc6d5ddf12976d4f4deed1051885461eee4207254d0408bce0f44b75` |
| Candidate memory evaluator | `55a5e5c931d695efab620942a7938a2762cc14c4fd8951d30c76f4da3d6704df` |
| New development stories | `12cf33251b79c69ae2d5aa17589d12cd904db6fb264fbbf4789b9982b3e19263` |
| Comparison runner | `5f08aa729f8aee975968e1591aa521e5509e4db4cc45321b416379f6187cb86b` |
| Scorer | `1e909124f826267a96ff18f728b0c141ed07adc735ee6e1c85e8d5ff8329e708` |
| Independent inputs | `36afdc0c48be99aba76902c3f921067af8b9f89c951dc90337c88a764239832c` |
| Independent answer key | `feeb3dbc5fdfeff1728ceb1edfabcfa985785a5ace8148fc59e5db503af5ffe1` |

The baseline comparison adapter was built with the new diagnostic fields before changing search. Across both passes on 336 existing development questions, all candidate IDs, evidence IDs and revisions matched the previous adapter. Scores are based on the first pass. The second pass checks consistency.

## Reproduce the development comparison

Use [private scratch directories](../garden-service.md#build-and-private-paths) outside Git, separate output paths for each run and the same pinned model files. Keep the release `blind_memory` binaries from the two builds as `$before` and `$after`. Each optional reader run compares a binary against itself with the reader enabled only on the second arm. It requires the two previously provisioned offline reader models.

```powershell
$runner = 'experiments/blind-memory/compare_search.py'
foreach ($set in 'translated','roles','passages','sources') {
    python -B $runner $before $after $model "$private/$set" "--$set"
}
python -B $runner $before $after $model "$private/everyday"
python -B $runner $before $after $model "$private/hidden" --hide-answers
python -B $runner $before $before $model "$private/reader" --translated --reader $reader
python -B $runner $after $after $model "$private/updated-reader" --translated --reader $reader
foreach ($set in 'development','contrasts','narratives','journals','routines') {
    python -B experiments/multilingual-recall/verify_readings.py --set $set --model mini --model-dir $model $before $after
}
```

For the original suite follow the [evaluation guide](../memory-evaluation.md). Compare the frozen builds with matching `--baseline` profiles, `--splits dev,seen`, new output paths and `--require-quality`. The independent inputs are retired and are unnecessary for development.
