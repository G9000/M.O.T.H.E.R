# Multilingual handoffs and answer evidence

16 December 2026 · Synthetic Windows x64 comparison · [Reader guide](../multilingual-handoffs.md)

**Keep MiniLM and leave the reader off by default.** Searching completed
steps made a much larger difference to finding work than to answering
questions automatically. On 30 cross-language questions the best profile
found 29 correct sources but supported only 14. The goal is 24. In a
separate test the reader mistook a discussion about sending a report for
a completed delivery. Use the original step to check what happened.

## What the two numbers mean

- **Found** counts a question when the required source appears in the
  first five authorized results. **First** requires it at rank one.
- **Supported** counts a question when the required source also appears
  in `search.answerEvidence.ids`. The score can count an inadequate
  passage if the right ID is present. Generated answers need separate checks.
- An incorrect selection in a Garden containing only the distractor is counted separately.
  A handoff about the same project can still fail to answer the question.

## Open cross-language comparison

Every question here needs one source. The reference is
[`c9f61ad`](https://github.com/G9000/M.O.T.H.E.R/commit/c9f61ad0c28653336fcad1becdd356706fb131dd).
Each row uses the same encoder before and after. The experimental reader
is enabled only where named. The three configurations without the reader
kept their previous scores on this slice.

| Configuration | Found /30 | First /30 | Supported /30 | Development /18 | Previously seen /12 |
| --- | ---: | ---: | ---: | ---: | ---: |
| No encoder | 20 | 19 | 10 | 9 | 1 |
| MiniLM | 21 | 19 | 10 | 9 | 1 |
| E5 | 29 | 22 | 10 | 9 | 1 |
| MiniLM with reader | 21 | 19 → 20 | 10 → 13 | 9 → 12 | 1 → 1 |
| E5 with reader | 29 | 22 → 23 | 10 → 14 | 9 → 12 | 1 → 2 |

The two rightmost columns count supported questions. No configuration
added an extra evidence ID on these 30. Three of the four gains with E5
were on development stories. The previously seen split supplied one
additional supported question. All configurations still missed the
long-record target, selecting support for 6 of 10 against a goal of 9.

## Working memory

The [development pairs](../../tests/garden_compat_search/multilingual_pairs.tsv)
include 41 personal questions and 40 working questions. For the competing
handoff test, the 40 correct steps share one synthetic Garden with 40
plausible distractors. Every record has the same title and summary. Before
this change, embeddings included only the shared title and summary. Tied candidates
in that baseline can land in the top five by chance.

| Search across 80 handoffs | Found /40 | First /40 | Supported /40 | Wrongly supported |
| --- | ---: | ---: | ---: | ---: |
| No encoder | 0 → 38 | 0 → 4 | 0 | 0 |
| MiniLM | 0 → 39 | 0 → 9 | 0 | 0 |
| E5 | 2 → 40 | 0 → 11 | 0 | 0 |
| MiniLM with reader | 0 → 39 | 0 → 30 | 0 → 10 | 0 |
| E5 with reader | 2 → 40 | 0 → 30 | 0 → 10 | 0 |

With E5 and the reader, the isolated positive checks selected 11/41
personal sources and 10/40 working sources. All 81 isolated distractors
were rejected. Without the reader, the stricter checks traded one previous
positive for the rejection of three previous false positives, including
the distractor paired with that same positive. No model-free answer gain
is claimed.

### Unfamiliar wording

The [supplemental questions](multilingual-handoffs.tsv) use new subjects.
The `varied` group has 16 personal questions and 16 work questions. Its
questions were written after freezing the evidence rules. Test each side
alone to expose false positives. With both sides present an ambiguity can
mask a wrong selection.

| Isolated varied question | Found /32 | Supported /32 | False positives /32 | Working subset found /16 |
| --- | ---: | ---: | ---: | ---: |
| No encoder | 8 → 24 | 2 → 1 | 2 → 1 | 0 → 16 |
| MiniLM | 14 → 28 | 2 → 1 | 2 → 1 | 2 → 16 |
| E5 | 32 → 32 | 2 → 1 | 2 → 1 | 16 → 16 |
| MiniLM with reader | 14 → 32 | 2 → 18 | 2 → 2 | 2 → 16 |
| E5 with reader | 32 → 32 | 2 → 18 | 2 → 2 | 16 → 16 |

The two errors with the reader had different causes. Ordinary word
matching accepted a concert attendee as a performer. In the Arabic step,
the models confused talking about a report with having sent it. One other
baseline error disappeared. The unchanged total masks the new error.
For working questions alone the reader selected 10/16 correct sources
and 1/16 wrong sources. With both sides in a common Garden of 32 work
records, MiniLM with the reader placed 13/16 correct steps first, supported
9/16 and selected no wrong sources. These checks are synthetic and were
written by the implementer. They have no independent human grading.

### Questions without a shared identifier

Each of the following groups has a separate Garden of 40 checkpoints.
All 20 questions use a different language from their intended step.
None shares a project name, ticket number or complete word with that
step. The check for common words used case-folded Unicode word runs.
We retired the first group to development when it informed a ranking change.
The second was written after that change was frozen.


| Question group and configuration | Found /20 | First /20 | Supported /20 | Wrongly supported |
| --- | ---: | ---: | ---: | ---: |
| Development, MiniLM with or without reader | 0 | 0 | 0 | 0 |
| Development, original E5 | 2 | 0 | 0 | 0 |
| Development, E5 with completed steps | 18 | 6 | 0 | 0 |
| Development, E5 with completed steps and reader | 18 | 15 | 0 | 0 |
| Fresh, MiniLM with or without reader | 0 | 0 | 0 | 0 |
| Fresh, original E5 | 2 | 0 | 0 | 0 |
| Fresh, E5 with completed steps | 13 | 5 | 0 | 0 |
| Fresh, E5 with completed steps and reader | 13 | 7 | 1 | 0 |

In the fresh group, E5 with the earlier reader placed six results first.
The final change reused the existing ranker's scores for semantic steps.
It moved four relevant results up, left fifteen unchanged and moved one
down. Mean reciprocal rank went from 0.443 to 0.500. The change did not
expand the first five or make any additional answer eligible. MiniLM's
zero applies to these competing records. Its 39/40 on named handoffs
does not establish coverage when languages share no name or identifier.

**These profiles do not qualify for promotion.** Individual rank losses
and a new false selection on the supplemental checks matter even when
overall retrieval improves. A larger, independently written test with
native speakers should cover indirect statements, relationships, changes
of plan, pronouns, transliterated names and different kinds of work.

## Overall open results

These scores cover 112 answerable hybrid questions, including four contract
checks. MRR measures the reciprocal rank of the first relevant result.
nDCG also rewards the order of other relevant sources. All displayed values
are percentages. Complete candidate coverage equals candidate recall on
these inputs.

| Configuration | Candidate recall@5 | MRR@5 | nDCG@5 | Evidence recall@5 | Evidence MRR@5 |
| --- | ---: | ---: | ---: | ---: | ---: |
| No encoder | 75.89 | 75.00 | 75.23 | 66.07 | 65.62 |
| MiniLM | 85.71 | 83.48 | 84.07 | 71.43 | 70.98 |
| E5 | 97.32 | 91.40 | 92.83 | 71.43 | 70.98 |
| MiniLM with reader | 85.71 | 83.93 | 84.40 | 75.00 | 74.55 |
| E5 with reader | 97.32 | 91.85 | 93.16 | 75.89 | 75.45 |

On the 108 answerable quality questions, a question counts once even if it
needs multiple sources. Precision counts relevant IDs divided by all
selected IDs. The five extra IDs were already present in each baseline.

| Configuration | Found | All required sources selected | Empty selections | Relevant / selected IDs | Precision |
| --- | ---: | ---: | ---: | ---: | ---: |
| No encoder | 81 | 70 | 38 | 76/81 | 93.83% |
| MiniLM | 92 | 76 | 32 | 82/87 | 94.25% |
| E5 | 105 | 76 | 32 | 82/87 | 94.25% |
| MiniLM with reader | 92 | 80 | 28 | 86/91 | 94.51% |
| E5 with reader | 105 | 81 | 27 | 87/92 | 94.57% |

All 21 unsupported quality questions and three safety controls returned
empty evidence in both passes. The ordinary configurations kept the
reference ranking and evidence scores. Across 897 observations per
configuration, the evaluator reported no individual regressions, unexpected
errors or hard-gate failures. The strict quality check still exited 1.
Across modes and passes, strict miss counts were 274 without an encoder,
316 with MiniLM and 206 with E5, unchanged with the reader. The goals
remain 90% candidate recall and 85% evidence recall.

### Uncertainty

Paired resampling keeps each story's languages, revisions and paraphrases
together. We used the [previous procedure](../cross-language-recall.md#uncertainty-and-cost)
on 34 stories and 10,000 samples. The descriptive 95% intervals for the
change in evidence recall were +0.83 to +7.21 percentage points for MiniLM
with the reader and +0.93 to +8.53 for E5 with the reader. Candidate recall
was unchanged. These intervals describe this open suite. It includes
development examples used to design the reader.

### Local cost

These are hybrid query times in milliseconds on a Windows x64 Ryzen 9
9900X with four Rayon threads. Load and indexing are separate. The
benchmark ran alongside other checks and compilation. Treat these as
observations under load. In particular, the median mixes fast paths
with questions that triggered the extra models. The E5 reader process
reached a peak working set of 6.91 GB. Both encoders indexed 79 eligible
records and 588 passages, using 911,585 bytes of vector rows per profile.

| Configuration | First p50 | First p95 | Repeat p50 | Repeat p95 |
| --- | ---: | ---: | ---: | ---: |
| No encoder | 0.39 → 0.86 | 0.86 → 2.19 | 0.40 → 0.81 | 0.87 → 1.80 |
| MiniLM | 12.48 → 13.39 | 18.54 → 19.04 | 12.01 → 12.18 | 17.24 → 16.86 |
| E5 | 18.50 → 30.95 | 23.51 → 41.40 | 18.55 → 32.37 | 22.69 → 40.37 |
| MiniLM with reader | 12.48 → 16.61 | 18.54 → 3,092.91 | 12.01 → 15.10 | 17.24 → 2,665.73 |
| E5 with reader | 18.50 → 22.11 | 23.51 → 2,283.31 | 18.55 → 22.68 | 22.69 → 2,122.10 |

### Reproduction and limits

- The reference executable SHA-256 is
  `c26f8f75c20e2eafe8e8cafab49f4f1d2678afffb370866bf9d73493445d3010`.
  The final executable SHA-256 is
  `d4d7e29476375f5516a91fe095c1e71bda2adebbcca775a32256da83f77e03c6`.
  The same executable handled all five candidate configurations.
  [The v3 cases and corpus](../memory-recall-project.md)
  kept their published digests. The scorer, relevance labels, top five and
  per-question comparison logic were unchanged.
- Follow the [reader setup](../multilingual-handoffs.md#reproducing-the-experiment).
  Compare each profile against the same encoder on the reference revision.
  Development comprised 591 observations per profile. After each freeze,
  run the open comparison with `--splits dev,seen` solely for regression.
  The final ranking change reused scores on working leads. The original
  language comparison and the final regression agreed on source selection.
  The protected holdout stayed sealed.
- [The checked-in test](../../tests/garden_compat_search/pairs.rs) exercises
  the development pairs. For [the additional cases](multilingual-handoffs.tsv),
  read the tab-separated fields as UTF-8. The file's SHA-256 with LF endings is
  `360000ea5a535cf5170eeac18b71a3371b85e46a8cf1400e6d3c386fbfa1dbb6`.
  Use a new private synthetic Garden per side for isolated checks. In a
  competing test insert the positive, then the distractor, for every
  checkpoint in that group, in file order. Save only the source text and
  title. Use active owner statements for memories. For checkpoints put
  each passage in its own one-element `completed` array, with summary
  “Handoff for the team.”, no open questions and next step “Read the notes.”
  Never give the question or label to the indexer. With an encoder, index
  the competing records before querying. Use hybrid `mother_query`, the
  row's kind and limit five. Score the IDs against the original insertions.
- During development an early reader selected four distractors from a
  group of 41. We discarded that design. Further development groups of 32
  and 24 questions exposed ticket numbers standing in for quantities,
  future work, heading-only detail and reversed roles. They informed the
  checks, so they cannot measure generalization. One earlier approach left
  too many questions unanswered by discarding any competing answer.
- All experiments used synthetic records on the local CPU. No personal
  records were used for evaluation. Native stdio and offline tool replay
  exercise the protocol. Replay passed all 46 reference workflows and
  detected all 49 altered workflows. The release-mode search suite passed
  nine opt-in tests. Real ChatGPT answers, the live owner and a
  population of independently authored multilingual stories require
  separate verification.
