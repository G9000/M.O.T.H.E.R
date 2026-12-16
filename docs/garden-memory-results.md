# Garden Today and memory checks

15 December 2026 · Windows · synthetic data only

For the next comparison across all three search profiles, see
[cross-language recall and evidence, 16 December](cross-language-recall.md).

## What changed for a reader

[Today](garden-explorer.md#today) offers another way into the same Garden.
The default walk and full records remain available. [Reflection](context-retrieval.md#reflecting-on-memories)
offers questions with source revisions. A prompt cannot establish a change of mind or an outstanding obligation.
Ask separates suggested sources from possible leads.

A crowded startup probe used 130 synthetic memories, a persona of about
8 KB and one 1,879-character pin. Both versions serialized the same
`mother_get_context` response under the 12 KiB limit.

| First page | Prior | Current |
| --- | ---: | ---: |
| Readable excerpts with default settings | 0 of 1 | 8 of 8 |
| Pin characters shown | 234 | 1,879 |
| Serialized bytes | 12,082 | 11,614 |
| Readable excerpts with persona and pins excluded | 5 of 19 | 12 of 12 |

This trades some record count for readable previews on repeat reads.
In this example the full persona moved out of the default response.
Retrieve it through `mother_read_original` with `{"source":"persona"}`.
Only a designated [owner overview](context-retrieval.md) can stand in for it.
A short persona can still fit. Page sizes vary with the actual content.

## Retrieval comparison

The baseline was `203dae1`. The intervening reader update `0d4f337` changed
the Garden presentation only. The [evaluation procedure](memory-evaluation.md)
used the same unmodified v3 fixtures and scorer for each pair, with four Rayon
threads. Development preceded a frozen `--splits dev,seen` comparison using
`--baseline` for each profile. No protected holdout or personal records were used.

These are first-pass hybrid results. Recall, reciprocal rank and nDCG use 112
ranked cases. The 108 answerable quality questions and 21 unsupported checks
have separate denominators. Precision counts source IDs selected as evidence.
Each pair reads from baseline to candidate.

| Configuration | Candidate Recall@5 | Evidence Recall@5 | Candidate MRR@5 | Candidate nDCG@5 | Relevant / selected IDs |
| --- | --- | --- | --- | --- | --- |
| No local model | 58.93% → 58.93% | 58.93% → 58.93% | 0.580 → 0.585 | 0.583 → 0.586 | 68/81 → 68/80 |
| MiniLM, default | 69.64% → 70.54% | 64.29% → 65.18% | 0.654 → 0.683 | 0.665 → 0.689 | 74/87 → 75/87 |
| Multilingual E5, opt-in | 95.54% → 95.54% | 66.07% → 66.96% | 0.844 → 0.857 | 0.871 → 0.881 | 76/81 → 77/82 |

- In that order the relevant evidence counts were 62 → 62, 68 → 69 and
  70 → 71 out of 108. Extra evidence IDs were 13 → 12, 13 → 12 and 5 → 5.
  All three candidates selected no evidence on all 21 unsupported checks.
- E5 found a relevant candidate on 27 of 30 cross-language questions and
  selected relevant evidence on 6. Mixed-language evidence rose from 9 to 10
  of 12. MiniLM cross-language evidence rose from 4 to 5 of 30.
  Long-record evidence stayed at 6 of 10 across all configurations.
- Each comparison covered 844 retrieval and graph observations plus 53
  capture observations. All hard and regression checks passed. An independent
  per-row comparison found no decline in candidate recall, reciprocal rank,
  precision or nDCG and no loss of previously relevant evidence IDs.
- Strict quality remains **below target**. Across modes and passes, failed
  observations were 312 → 312, 354 → 350 and 212 → 210. The standalone
  `--require-quality` criterion is unmet. These counts include repeated
  questions and raw lead lists. They do not count unique failed answers.
  The [85% evidence goal](memory-recall-project.md) remains open.
- First-pass hybrid p95 was 0.45 ms, 13.34 ms and 20.39 ms respectively on
  this machine. The timings include local scheduling variation. The gains
  came from development stories. The open splits cannot establish accuracy
  on new stories or justify switching the default model.

## Follow-up on answer evidence

On 15 December, we compared the merged privacy and Today build (`18202ff`)
with the [new checks for short questions](semantic-search.md#answer-evidence-on-a-hybrid-page).
The baseline used the identical tree from `274e184`. We used the procedure
above, with the same development executable for the subsequent open run in
each profile. MiniLM remains the default.

| Profile | Candidate Recall@5 | Evidence Recall@5 | Candidate MRR@5 | Candidate nDCG@5 | Relevant / selected IDs |
| --- | --- | --- | --- | --- | --- |
| No local model | 58.93% → 59.82% | 58.93% → 59.82% | 0.585 → 0.594 | 0.586 → 0.595 | 68/80 → 69/74 |
| MiniLM | 70.54% → 71.43% | 65.18% → 66.07% | 0.683 → 0.692 | 0.689 → 0.698 | 75/87 → 76/81 |
| Multilingual E5 | 95.54% → 95.54% | 66.96% → 66.96% | 0.857 → 0.857 | 0.881 → 0.881 | 77/82 → 77/82 |

MiniLM selected a relevant source on **70 of 108** answerable quality
questions, up from 69. It selected 5 unrelated IDs, down from 12.
Precision rose from 86.21% to 93.83%. Without a model, coverage went
from 62 to 63 questions and unrelated IDs fell from 12 to 5. E5 stayed
at 71 questions and 5 extra IDs. Each profile returned no evidence for
all 21 unsupported questions. The one additional answer came from the
development set. These figures cannot establish accuracy on unseen stories.

Each comparison passed all hard checks and reported zero regressions over
897 observations. No individual question lost an earlier relevant evidence
ID or declined in recall, precision, reciprocal rank or nDCG. Across the
112 ranked cases, complete evidence coverage went from 66 to 67 without
a model, 73 to 74 with MiniLM and stayed at 75 with E5. First-pass hybrid
p95 on this machine was 0.46, 12.08 and 17.65 ms respectively. Other
local builds ran during the comparison, so timing differences are noisy.

**Strict quality remains below target.** Failed observations went from
312 to 310, 350 to 348 and 210 to 210. MiniLM still selected a relevant
source on just 5 of 30 cross-language questions. E5 found candidates on
27 of 30 but selected evidence on only 6. All three covered 6 of 10 long
records. The final holdout stayed sealed.

An isolated Garden with invented stories also checked the reading path.
Asking in English and Chinese displayed the same complete Spanish sentence
after a Japanese introduction. Opening the result showed the full account.
Grant and keepsake tests verified that only visible sources affect the
comparison. Today, privacy filters and the offline sample were exercised
at widths between 320 and 1,260 pixels.

## End-to-end checks

- The [repository checks](validation.md#repository-checks), release build
  and documentation build passed. The locked Rust suite passed 643 tests
  with 10 ignored. Both pinned model tests and both demo fixtures passed
  separately. The web check passed 217 tests and reproduced the embedded assets.
- Native stdio with verified E5 selected an English source for a Chinese
  question. In six local MiniLM examples `mother_query` ranked the intended
  source first six times and `mother_search_context` five times.
- Offline `tool_use_eval --require-quality` passed 46 of 46 expected
  workflows and classified all 49 deliberately altered workflows correctly.
- Chromium 148, Firefox 146 and WebKit 26 exercised an isolated running
  Windows owner with 12 synthetic records. Checks covered Today, source
  navigation, hidden keepsakes, changing an event date, Tend, Ask evidence
  and abstention, and widths from 320 to 1,360 pixels. The owner persisted
  the event date and preserved all 12 originals and revisions. No proposal
  was submitted. The browsers reported no outbound, script or HTTP errors.
- All three browsers showed “Did we choose local backups?” as a possible
  lead when asked about the decision using an approved project alias. No
  source was suggested. Separate search tests checked a later answer in a
  completed step, real decisions among 24 unanswered questions and a
  source link with a query string.
- A separate 2,200-record release probe checked that a topic selected before
  the reflection limit found both the oldest and newest account. The general
  query reported 200 omitted records. Across 20 in-process calls each, p95
  was 18.68 ms for Today, 17.16 ms for reflection and 11.87 ms for reflection
  on a specific topic. These timings exclude transport and rendering.

These runs used temporary stores and local processes. No production install,
host adoption test, live-model harness run or model download was performed.
