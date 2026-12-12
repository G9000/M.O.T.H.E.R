# Memory evaluation · 12 December 2026

The new evidence check recovered **8 of 14** relevant sources previously
left out of the answer. On 108 answerable questions, hybrid search with
MiniLM found a relevant candidate for 74 and kept supporting evidence for
**68**, up from **60**. All 21 unsupported questions had empty answer
evidence. Extraction passed all 53 synthetic previews.

**Overall retrieval quality still falls short.** These are Windows CPU
measurements on the open `dev` and previously seen `seen` splits of
[Memory v3](../evals/memory-v3). Neither holdout was opened for this change.
The results measure local source selection. They do not establish live
assistant accuracy, accuracy on unseen data, or a public benchmark score.

## What changed

Compare [e6fe913](https://github.com/G9000/M.O.T.H.E.R/commit/e6fe913970c67e2299908e3f22bc6bc2e67e5728)
with [8053d27](https://github.com/G9000/M.O.T.H.E.R/commit/8053d275c6e2f3d6315d45e17c61fc045c3024ad).
The capture challenge was also run against the earlier extractor with
the new fixture and scorer. The original 31 cases and retrieval labels stayed fixed.

| Synthetic preview | Passing cases | Correct / proposed | Precision | Recall | Exclusion failures | Ungrounded drafts |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Original, both versions | 31/31 | 15/15 | 100% | 100% | 0 | 0 |
| Challenge, before | 8/22 | 6/18 | 33.3% | 46.2% | 2 | 0 |
| Challenge, after | 22/22 | 13/13 | 100% | 100% | 0 | 0 |

The [challenge cases](../evals/capture-v1/challenge.json) include named
people, explicit working notes, lists, conditional preferences, quotes,
withdrawals and private material. Previews preserve source offsets. Saving
and approval remain separate steps. See [memory spaces and MCP](memory-spaces.md).

Graph and backup audits now check that each receipt item matches its mutation,
historical revision, payload, lifecycle and attribution. Corruption tests reject
swapped IDs and forged direct-write contributors or approvers even when
checksums match. No data migration or store generation change was needed.

## Retrieval and answer evidence

Ranking uses 112 answerable searches, including four contract checks.
Recall@5 averages the fraction of each question's required sources found.
MRR@5 uses the rank of the first relevant hit. The evidence columns score the
narrower list of IDs a caller can inspect for an answer. Each pass gave the
same ranking scores.

| Mode | Passed per 139 | Recall@5 | MRR@5 | nDCG@5 | Evidence Recall@5 | Evidence MRR@5 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Literal | 87 | .5893 | .5804 | .5827 | — | — |
| Hybrid, no model | 87 | .5893 | .5804 | .5827 | .5714 → .5893 | .5625 → .5804 |
| Hybrid, MiniLM | 82 | .6964 | .6540 | .6650 | .5714 → .6429 | .5625 → .6339 |
| Semantic, MiniLM | 69 → 71 | .6098 → .6116 | .5192 | .5411 → .5430 | — | — |

| Hybrid, MiniLM | Answerable | Evidence Recall@5 | Evidence MRR@5 | Unsupported with empty evidence |
| --- | ---: | ---: | ---: | ---: |
| dev | 68 | .5588 → .6618 | .5441 → .6471 | 14/14 |
| seen | 44 | .5909 → .6136 | .5909 → .6136 | 7/7 |

On the 108 answerable quality questions, relevant IDs made up 74 of 87
MiniLM evidence IDs, up from 66 of 81. Eleven lists still include an extra
irrelevant ID. Lists containing only irrelevant IDs fell from two to zero.
**34** questions had no relevant candidate and **6** more had a relevant
candidate excluded from evidence. All 21 unsupported questions still
returned raw MiniLM leads. Check `answerEvidence.ids` before using a result
and verify the source, subject and revision.

Without model assets, both hybrid and semantic requests used literal fallback.
Hybrid found and kept relevant evidence for 62/108, up from 60 kept.
Of 21 unsupported questions, 15 returned no records and the check excluded
all candidates for the other six. Hybrid candidate IDs and order stayed
identical across all 136 search requests on each pass in both configurations.

### Fourteen previously excluded sources

Each cell shows **evidence recall / reciprocal rank** before and after.
The columns marked Δ show the change in first-pass search time in milliseconds
for each question. A negative value means a faster observed call. These are
single observations with variable system load. They include the whole search
and cannot isolate the cost of the additional check.

| Case | MiniLM | Δ ms | No model | Δ ms |
| --- | ---: | ---: | ---: | ---: |
| bakery-paraphrase | 0/0 → 1/1 | -6.93 | 0/0 → 0/0 | -0.01 |
| bookclub-mixed | 0/0 → 0/0 | -8.01 | 0/0 → 0/0 | 0.00 |
| food-mixed | 0/0 → 0/0 | -2.18 | 0/0 → 0/0 | -0.05 |
| garden-mixed | 0/0 → 1/1 | -2.95 | 0/0 → 0/0 | -0.03 |
| garden-paraphrase | 0/0 → 1/1 | -3.69 | 0/0 → 0/0 | -0.04 |
| hike-paraphrase | 0/0 → 0/0 | -11.69 | 0/0 → 0/0 | -0.10 |
| marathon-paraphrase | 0/0 → 0/0 | -8.17 | 0/0 → 0/0 | -0.01 |
| move-cross-en | 0/0 → 1/1 | -1.74 | 0/0 → 1/1 | 0.04 |
| move-paraphrase | 0/0 → 1/1 | -2.83 | 0/0 → 0/0 | 0.00 |
| parking-distractor | 0/0 → 1/1 | 0.22 | 0/0 → 0/0 | 0.05 |
| shedkey-distractor | 0/0 → 0/0 | -0.48 | 0/0 → 0/0 | 0.05 |
| tea-cross-en | 0/0 → 0/0 | -0.22 | 0/0 → 0/0 | -0.02 |
| tea-paraphrase | 0/0 → 1/1 | -3.86 | 0/0 → 0/0 | -0.02 |
| velo-cross-en | 0/0 → 1/1 | -10.43 | 0/0 → 1/1 | 0.02 |

The check reads at most 2,048 bytes of a candidate's content and looks
for a matching subject and detail. It exposes UTF-8 byte offsets in
`recallReason.corroboration`. Language patterns are limited. A shared
name, nearby date or embedding similarity can still be misleading.

### Identifier and page checks

Both passes gave the following results. Numbers stand for the numbered
`budget_*` records in page order. The pending proposal itself stayed hidden
throughout. The previous semantic hit was an unrelated authorized record.

| Assets | Mode | `pending-not-recallable` | `bounded-hit-page` |
| --- | --- | --- | --- |
| Absent | Literal | Empty | 6, 5, 4, 3, 2 |
| Absent | Hybrid | Empty | 6, 5, 4, 3, 2 |
| Absent | Semantic | Empty | 6, 5, 4, 3, 2 |
| MiniLM | Literal | Empty | 6, 5, 4, 3, 2 |
| MiniLM | Hybrid | Empty | 6, 5, 4, 3, 2 |
| MiniLM | Semantic | `project` → empty | 2, 1, 5, 3, 6 → 6, 5, 4, 3, 2 |

The [cursor test](../src/search/tests.rs) also follows the first page through
the last eligible hit and checks exact codes, misleading prefixes and suffixes,
weak matches and strong alternatives.

### Timing and gates

| Search, ms | First p50 | First p95 | Repeat p50 | Repeat p95 |
| --- | ---: | ---: | ---: | ---: |
| Hybrid, MiniLM | 16.82 → 13.19 | 32.77 → 19.40 | 14.32 → 13.67 | 44.95 → 19.73 |
| Semantic, MiniLM | 11.81 → 14.37 | 18.82 → 20.27 | 10.97 → 14.11 | 17.13 → 18.62 |
| Hybrid, no model | 0.33 → 0.31 | 0.84 → 0.52 | 0.36 → 0.31 | 0.61 → 0.41 |

Search timings exclude fixture setup and full-record verification. Semantic
latency increased in this run. These measurements do not establish a stable
speedup. See also the [separate 1,000-record timing test](memory-evaluation.md#windows-timing-check-12-december-2026).

- Both configurations passed all 70 contract and safety observations including
  the ten graph checks. MiniLM had four hard failures before. Both comparisons
  reported zero regressions and zero unexpected errors.
- **Strict quality failed** in both configurations. MiniLM missed 354 of 844
  observations, down from 358. Fallback missed 312 of 844, unchanged.
  Totals include three requested modes and two passes over the same questions.
  The strict gate scores raw retrieval, including unwanted leads.
- The [MCP replay](tool-use-evaluation.md) passed 46/46 reference workflows
  with 134 schema-valid calls and caught 49/49 deliberately faulty workflows.
  The five expected call errors covered conflicts, forbidden requests and a
  missing record. These scripted checks do not measure model tool selection.
- On Windows, 510 Rust tests passed, 8 were ignored and none failed. Formatting,
  Clippy with warnings denied, the locked release build, documentation build
  and the normal/build dependency audit passed. No installed owner, private
  workspace or external provider was tested.

## Reproduce

Use the [evaluation setup](memory-evaluation.md) and a private temporary
directory. Run once per revision with fresh output names. To compare revisions,
add `--baseline <earlier-report.json>` after the example's `--` using the
matching asset configuration. The model run uses preverified
`sentence-transformers/all-MiniLM-L6-v2` at
`1110a243fdf4706b3f48f1d95db1a4f5529b4d41` on CPU.

```powershell
cargo build --release --locked
cargo run --locked --release --example tool_use_eval -- --require-quality --output target/tools.json
Remove-Item Env:MOTHER_EVAL_MODEL_DIR -ErrorAction SilentlyContinue
cargo run --locked --release --example memory_eval -- --output target/fallback.json
$env:MOTHER_EVAL_MODEL_DIR = '<verified local MiniLM directory>'
cargo run --locked --release --example memory_eval -- --output target/minilm.json
```

Inspect `gates`, `comparison.changes`, `lanes.captureQuality` and individual
`results` in each memory report. Add `--require-quality` to make the remaining
quality misses fail the command. Leave the default split selection in place.
