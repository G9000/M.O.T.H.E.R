# Which part of the question does a source answer?

29 December 2026 · Windows x64 · CPU · Synthetic Gardens

The new labels show whether a suggested source addresses the first part
of a question, the second part or both. They appear **after** search
selects a source. The search order and evidence decisions match the
reference build `8aa143d` on both passes over 816 development questions.

A part label identifies words to check in a particular revision. It does
not establish that the story is true. A missing label can mean the search
missed a source, found conflicting accounts or could not parse the wording.

## Can the reader find the right passage?

The [native test](../../tests/garden_compat_search/compound.rs) uses
12 [stories in eight languages](../../experiments/multilingual-recall/compound-questions.json).
Each story has two relevant records and one distractor. We asked the two
questions in each order, substituted a translation of the first question
in both orders and tried the combined wording. We showed both records,
hid each in turn as a keepsake, then hid both. That gives 240 searches
and 240 opportunities to find an eligible source per profile.
The original build had no question-part labels.

| Hybrid search | Eligible source occurrences | Selected by search | Correct part and byte range | Other suggestions | Wrong labels on 24 negative controls |
| --- | ---: | ---: | ---: | ---: | ---: |
| No model | 240 | 162 | 162/162 | 148 | 0 |
| MiniLM | 240 | 162 | 162/162 | 148 | 0 |
| Multilingual E5 | 240 | 154 | 154/154 | 136 | 0 |

For each profile, we also replayed the same question and visibility
combinations with a read-only shared grant on both builds. The ordered
source IDs, revisions, lead reasons and evidence IDs matched across
builds on both passes. Other suggestions count the times search also
suggested the distractor in this replay. It never got a part label.

The native test uses keepsakes to exercise the visibility changes.
It rejects labels on unrelated records or leads and fails if
any hidden record appears. These are repeated variations on the same
development stories. They do not estimate accuracy on new memories.

Separate [stdio tests](../../tests/garden_compat_mcp.rs) and Garden tests
check two passages in reverse order, Unicode offsets, clipping, zero text
previews and unchanged stored content. A synthetic owner query without
a model missed “What colour is my bike and how much did I pay for it?”
as well as both separate questions. Choosing **bike** from **Try a word**
found the journal, along with another matching note. The user still has
to check the original. The follow-up requires a click and preserves
the filters. No model or ranking policy changes automatically.

## Did the search results change?

The paired development runner uses the pinned MiniLM profile and a
five-record limit. Both builds returned the same candidates in the same
order, revisions, lead reasons and evidence IDs on 1,632 observations.
All nine comparisons had zero per-question regressions. The rows below
give the first-pass counts for **both** builds.

| Set | All candidates found | All required sources selected | Required IDs recovered | Extra IDs | Empty selections | False support |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Two-part questions | 48/48 | 43/48 | 54/60 | 14 | 2 | 16/24 |
| Two sources | 46/48 | 31/48 | 42/60 | 42 | 11 | 12/24 |
| Roles | 47/48 | 39/48 | 51/60 | 49 | 8 | 19/24 |
| Passages | 42/48 | 33/48 | 44/60 | 48 | 11 | 16/24 |
| Translations | 64/72 | 40/72 | 52/84 | 52 | 27 | 9/24 |
| Everyday | 65/80 | 39/80 | 39/80 | 31 | 41 | 6/40 |
| Answers hidden | — | — | — | — | — | 34/120 |
| Reader cases | 54/72 | 32/72 | 43/84 | 42 | 35 | 9/24 |
| Citation cases | 53/72 | 37/72 | 49/84 | 70 | 25 | 12/24 |

The first two columns count answerable questions. A two-source question
with one hit is incomplete. Extra IDs and empty selections also refer to
answerable questions. False support counts questions without an accessible
answer where a visible record was still suggested. Returning a restricted
or withdrawn record fails the run. The variants reuse some stories.

On the new 72-question set, the two builds recovered 54 of 60 required
IDs and had 91.67% mean evidence Recall@5. They still suggested a source
on 16 of 24 unsupported questions. A suggestion can survive the existing
screening even when the new check finds no matching part.

On this set, candidate MRR@5 and nDCG@5 were 0.948 and 0.961. The
evidence scores were 0.896 and 0.892. Precision was 54/68 (79.41%).
For evidence recall, complete coverage and false support, resampling the
12 paired stories yielded a 95% interval of [0, 0] for the difference.
The two builds made the same decisions in every story. That gives no
bound on the frequency of mistakes in new stories.

In the first comparison, median latency rose from 11.15 to 15.13 ms while
other checks ran. Four additional paired runs alternated which executable
went first. Across 288 first-pass queries per build, the reference median
was 12.83 ms and the updated median was 12.98 ms. The 95th percentiles were
20.07 ms and 19.01 ms. This small test includes 84 records. Labelling may
cost more in a large Garden because it checks other visible statements
for competing accounts.

A separate no-model probe used the first four development stories and
248 unrelated journal entries. The same eight paired questions returned
the same IDs. With roughly 1.8 KiB of prose per journal, the original
and updated median times were 4.03 and 4.01 ms. At 8.9 KiB they were 7.84
and 5.99 ms. Each size ran once per build. These are small diagnostic
samples, unsuitable for estimating production latency.

## Open regression benchmark

The [memory evaluation](../memory-evaluation.md) uses a separate corpus.
Development checks covered 591 observations per profile. After freezing
the comparison builds, the aggregate check on development and previously
seen scenarios covered 897 per profile across modes and passes. The two
counts overlap. The final holdout stayed sealed.

All three profiles passed the hard checks and had zero regression
observations. The first hybrid pass below is identical for the reference
and updated builds. MRR measures the reciprocal rank of the first relevant
result. nDCG also accounts for the positions of the other relevant results.

| Profile | Candidate Recall@5 | Evidence Recall@5 | MRR@5 | nDCG@5 | Evidence MRR@5 | Relevant / selected IDs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| No model | 92/112 | 91/112 | 0.8170 | 0.8181 | 0.8080 | 94/98 |
| MiniLM | 100/112 | 94/112 | 0.8750 | 0.8797 | 0.8348 | 97/101 |
| Multilingual E5 | 110/112 | 94/112 | 0.9274 | 0.9413 | 0.8348 | 97/101 |

Each profile recovered evidence on 19/30 cross-language questions and
9/10 long-record questions. Each left all 21 unsupported questions in
this corpus without evidence. MiniLM and E5 both reached 83.93% evidence
recall. The 85% target needs 96/112, two more than either model found.
Only E5 cleared the 90% candidate target. Cross-language evidence fell
short of 80%. Long-record evidence met the 90% target.

The strict `--require-quality` runs all exited 1. Across modes and passes,
the reference and updated builds had the same failed case counts. They
were 256 without a model, 306 with MiniLM and 202 with E5. Those are
repeated observations across the full evaluation, including modes beyond
the hybrid table. The optional passage reader was off.

| First-pass hybrid latency in ms | Original median | Updated median | Original p95 | Updated p95 |
| --- | ---: | ---: | ---: | ---: |
| No model | 1.3 | 1.2 | 3.5 | 3.6 |
| MiniLM | 22.5 | 19.2 | 42.7 | 34.2 |
| Multilingual E5 | 27.0 | 23.6 | 38.8 | 29.7 |

These runs shared the machine with other checks. Treat the timings as
local observations. They do not establish a speedup.

## Why the ranking experiments were rejected

Three alternatives changed which records counted as evidence. Each used
a different one-use synthetic packet created during this work. The
same author prepared the experiments and the packets. They cannot
establish independent qualification. Each row compares
an alternative to the original on its own set. Comparing scores between
rows would mix different stories.

| Retired questions | Complete evidence, original → trial | False support, original → trial | Questions that regressed in the packet | Open regression observations per profile |
| --- | ---: | ---: | ---: | ---: |
| 108 | 40/60 → 54/60 | 16/48 → 2/48 | 0 | 2 |
| 144 | 57/80 → 64/80 | 5/64 → 1/64 | 3 | 2 |
| 180 | 90/108 → 91/108 | 6/72 → 4/72 | 6 | 0 |

The first two trials lost evidence on a long record in the open check.
The third avoided those losses but still lost six previously correct
cases on its own packet. None of the three ranking changes is in this
build. Only aggregate results were used. All packets were retired and
must stay out of tuning and further evaluation.

## Reproduction

Use [owner-private scratch space](../garden-service.md#build-and-private-paths)
outside Git. Build the reference and the updated source separately and
keep both pairs of executables. Set `$before` and `$after` to the two
`blind_memory` executables, `$model` and `$e5` to the verified local
model directories and `$private` to a new private directory.

```powershell
cargo build --locked --release --example blind_memory --example memory_eval
cargo test --locked --release --test garden_compat_search source_order_and_visibility -- --nocapture
$previous = $env:MOTHER_EVAL_MODEL_DIR
try {
    $env:MOTHER_EVAL_MODEL_DIR = $model
    cargo test --locked --release --test garden_compat_search question_parts_with_minilm -- --ignored --nocapture
    $env:MOTHER_EVAL_MODEL_DIR = $e5
    cargo test --locked --release --test garden_compat_search question_parts_with_e5 -- --ignored --nocapture
} finally {
    $env:MOTHER_EVAL_MODEL_DIR = $previous
}
$compare = 'experiments/blind-memory/compare_search.py'
python -B $compare $before $after $model "$private/compound" --compound
python -B -m unittest discover -s experiments/blind-memory
```

Use a fresh output directory for each of `--sources`, `--roles`,
`--passages`, `--translated`, `--reader-cases`, `--citation-cases`,
`--hide-answers` and the default everyday run. The flags select datasets.
They leave the optional passage reader and citation policy off. To check
identity on both passes, compare the ordered `i`, `pass`, `candidates`,
`revisions`, `leadReasons`, `evidence` and `extractions` fields for
each row in the baseline and candidate files. Exclude elapsed times.

Follow the [model comparison procedure](../memory-evaluation.md#comparing-the-two-pinned-local-profiles)
for `memory_eval`. Use `--splits dev` during development and reserve
`--splits dev,seen` for regression checks on frozen builds. Keep
`--require-quality` enabled so the exit status records existing misses.

### Comparison fingerprints

These SHA-256 digests identify the measured Windows builds and input
bytes. The updated binaries are the evaluation examples frozen before
the open regression run. Changes to the Garden interface are tested
separately.

| Input | SHA-256 |
| --- | --- |
| Reference search | `2e86cd4403e90f0403f27e51014894e22c0cb074db52c9fe676b23d784ce7f04` |
| Updated search | `53762635d4cb3e31846fc8702d1cc5e77bedf89fb6fe975f52c51df91e88d1ab` |
| Reference memory evaluation | `f12180fd955a730c6817c789b92914818b46cb9ab7b906acd3d2bff87b3c05af` |
| Updated memory evaluation | `8aace71d98b918adeee77ff4e1e0fe23113acf995ff12f943e74779b27edf1d9` |
| Two-part fixture | `8da36a1028cb0e7d5fdb90d8b5f81fb55c43eac84af19b0c3f188958a42cff8b` |
| Runner | `7ec8e3ceefbaf1d2960bce03781e0283c417adc5db7500424a072e02d81c736c` |
| Grader | `1e909124f826267a96ff18f728b0c141ed07adc735ee6e1c85e8d5ff8329e708` |
