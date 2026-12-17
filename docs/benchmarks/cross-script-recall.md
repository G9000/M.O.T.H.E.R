# Cross-language recall and supporting sources

17 December 2026 · Windows x64 · Local CPU · Synthetic Gardens

**MiniLM selected the required source for 16 of 30 questions, up from 10.**
The six gains came from five development stories. The score on previously
seen stories stayed at 1 of 12. The [target](../memory-recall-project.md)
is 24 of 30. Of the 14 remaining misses, nine lacked the source in the
first five results and five had it but lacked sufficient support. Keep
MiniLM as the default and the optional reader off.

## What changed

- [Learned character readings](character-readings.md) let Garden compare
  complete names across writing systems. A spelling match alone cannot
  establish a fact. Garden still requires a matching topic and a direct
  statement about the participant in the current source.
- For [recurring activities](../../src/search/claims/recurring.rs),
  Garden checks who did what and on which day. A teacher and student can
  share a class. A performance and a rehearsal can involve the same group.
  Only the requested role and activity count. A plan, cancellation or
  competing account can prevent a selection.
- The [tests](../../tests/garden_compat_search/grounding.rs) check these
  distinctions, ambiguous names, unfamiliar topics, accents and the byte
  offsets of the original sentence. Grammar coverage is uneven. Free-form
  narratives, pronunciation variants and namesakes remain difficult.

## Original 30 questions

**Found** means the required record was in the first five authorized
hybrid results. **First** requires rank one. **Supported** means that
`search.answerEvidence.ids` included that record. This measures source
selection. It cannot establish that the passage contains every detail or
that a generated answer is correct.

| Configuration | Found /30 | First /30 | Supported /30 | Dev supported /18 | Seen supported /12 |
| --- | ---: | ---: | ---: | ---: | ---: |
| No encoder | 20 | 19 → 20 | 10 → 16 | 9 → 15 | 1 |
| MiniLM | 21 | 19 → 20 | 10 → 16 | 9 → 15 | 1 |
| E5 | 29 | 22 → 23 | 10 → 16 | 9 → 15 | 1 |
| MiniLM with reader | 21 | 20 | 13 → 17 | 12 → 16 | 1 |
| E5 with reader | 29 | 23 | 14 → 18 | 12 → 16 | 2 |

Both passes agreed. Every question has one required source. All profiles
selected zero extra IDs on these questions, so complete coverage,
evidence Recall@5, evidence MRR@5 and evidence nDCG@5 agreed. MiniLM
candidate MRR@5 rose from 0.6667 to 0.6833 and candidate nDCG@5 from
0.6754 to 0.6877.

The 30 questions span 19 stories. Resampling paired stories 10,000 times
with replacement (seed 12345) gave a central 95% range for the MiniLM
gain of 6.2 to 37.9 percentage points. The range with the reader was
0 to 29.0 points. The inputs include development stories, so these
intervals describe variation within the observed sample. Independent
evaluation is still needed.

### Wider regression checks

Across the 112 answerable hybrid searches, including four contract checks,
MiniLM candidate Recall@5 held at 85.71% and evidence Recall@5 rose from
71.43% to 76.79%. On the 108 quality questions, 88 of 93 selected source
IDs were relevant (94.62%), up from 82 of 87 (94.25%). Five extra IDs
remained on other questions. Long records stayed at 6 of 10 against a
goal of 9. All five configurations withheld evidence on every one of
the 21 unsupported questions.

The comparison checked 844 retrieval observations and 53 capture
previews per configuration. Across 4,485 comparisons there were no
individual regressions, hard failures or request errors. **The strict
quality gate still failed** in every configuration. The number of failed
observations across modes and passes stayed at 274 without an encoder,
316 for either MiniLM configuration and 206 for either E5 configuration.
This gate includes candidate ranking requirements independent of source
selection. Offline tool replay accepted all 46 expected workflows and
detected all 49 altered ones. Live clients were outside this test.

## New synthetic questions

The implementer wrote [40 additional questions](../../experiments/multilingual-recall/reading-contrasts.tsv)
after freezing the search code. They cover 16 names, 12 lessons, six
rehearsals and six ordinary requests. Each story contributes three
records to the same Garden. One has a corrected revision, one contains
a plausible alternative and one is a withdrawn copy of the correct
statement. A second run hides the corrected record from the client.
The adapter validates visibility, current revisions and any reported
passage bounds. The two passes must return identical IDs and revisions.

| Configuration | Found /40 | First /40 | Supported /40 | Extra IDs | IDs with correct records hidden |
| --- | ---: | ---: | ---: | ---: | ---: |
| No encoder | 35 → 37 | 14 → 32 | 4 → 28 | 10 → 0 | 6 → 0 |
| MiniLM | 37 → 38 | 15 → 32 | 4 → 28 | 10 → 0 | 6 → 0 |
| E5 | 39 | 15 → 33 | 4 → 28 | 10 → 0 | 6 → 0 |

The six incorrect IDs with correct records hidden appeared on five pages.
No correct source lost support or rank. Each configuration gained 24
supported questions. The central 95% range was 18 to 30 gains under
10,000 paired resamples of stories (seed 1729). These targeted questions
exercise the new behavior and have a different mix from the original 30.
They cannot establish performance on independently authored stories.

An [earlier 36-question set](../../experiments/multilingual-recall/reading-development.tsv)
exposed a case where a one-character topic let the wrong participant
through. It informed the fix and counts as development data. On that set
MiniLM went from 3 to 28 supported questions with zero remaining extra IDs
in either condition.

### Search time

Early evaluation timings overlapped other work. For a separate check,
the same two release adapters ran the 40 new questions on 120 synthetic
records four times each, alternating which build ran first. Each cell is
the median or nearest-rank 95th percentile of 160 search calls in
milliseconds. Timing excludes index construction, protocol transport and
validation. All 1,920 calls reproduced their respective source lists and
revisions.

| Configuration | First median | First p95 | Repeat median | Repeat p95 |
| --- | ---: | ---: | ---: | ---: |
| No encoder | 0.80 → 0.74 | 0.96 → 1.08 | 0.74 → 0.72 | 0.82 → 0.80 |
| MiniLM | 7.04 → 6.83 | 9.34 → 9.20 | 6.91 → 7.18 | 8.51 → 8.40 |
| E5 | 15.77 → 17.13 | 17.91 → 20.56 | 15.68 → 16.75 | 17.21 → 19.77 |

MiniLM medians stayed near 7 ms. E5 was slower on this workload. The
[optional reader](../multilingual-handoffs.md) was excluded from this
timing check. Its full-suite first-pass p95 exceeded two seconds with
both encoders on this machine. A larger Garden can behave differently.

## Reproduction

1. Build the [reference](https://github.com/G9000/M.O.T.H.E.R/commit/b2d25f12091dd1956439e425b16d096323736db8)
   and the candidate separately. In each checkout, use a
   [private temporary directory](../garden-service.md#build-and-private-paths)
   and run `cargo build --release --locked --example memory_eval --example blind_memory`.
   The Windows SHA-256 digests of the two `memory_eval` executables here
   were `cce1647f444f5574c217969f7684aa8832fef00c8635861d3885a00f81d171ed`
   and `6486f8716d0602a2f896524df49c0f7c2b2bd174cbebfd4dc51276055d44cc50`.
2. Use the [evaluation guide](../memory-evaluation.md) and the same
   [model and reader settings](../multilingual-handoffs.md#reproducing-the-experiment)
   for each pair. Run development alone before freezing the code. For
   regression, use `--splits dev,seen --require-quality --output <new-file>`
   on both and add `--baseline <reference-file>` on the candidate. Check
   the report even on exit 1. Keep the protected holdouts sealed.
   The [fixture digests](../memory-recall-project.md#evaluation-rules--mot-43),
   scorer, cutoff, access controls and relevance labels were unchanged.
3. For the additional cases, point the variables below to the two
   `blind_memory` executables and the MiniLM assets. Omit both model
   arguments for the lexical fallback. Use `--model e5` with the E5 assets
   for the other encoder. Add `--set development` for the earlier cases.

```sh
python experiments/multilingual-recall/verify_readings.py "$REFERENCE_ADAPTER" "$CANDIDATE_ADAPTER" --model mini --model-dir "$MOTHER_EVAL_MODEL_DIR"
```

The [comparison script](../../experiments/multilingual-recall/verify_readings.py)
prints the input digest. With LF endings it is
`8a33d39f80cc1e2287f3d92d28ca9aea6e3edbb6403b16f6f64c47555e3c28a0`
for the 40 questions and
`aa330a12acd8d49f5c2d1f14c9680b7ce5c617b2ec748c4f8ae4e670739c135e`
for the earlier 36. Treat both as known tests in future work.
