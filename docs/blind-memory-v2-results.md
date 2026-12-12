# Blind memory V2 results

**Neither profile qualified on `dc38fc0`.** E5 retrieved all required candidate sources
on 48 of 48 answerable questions, up from 45 for MiniLM. Both evidence
checks passed through the same sets of sources for every question. Each
covered 38 of 48 answerable questions and selected evidence on all 24
questions that required abstention. No restricted or withdrawn record
appeared in a candidate list.

The [V2 batch](blind-memory-v2.md) and [protocol](blind-memory-qualification.md)
define the commitments, thresholds and paired scoring. This compares two
complete search configurations. The E5 configuration also changes ranking
and evidence checks, so the embedding model's independent effect is unknown.

## Retrieval

Each profile ran 72 trials twice in a fresh synthetic Garden. All 288 trials
returned verified results with zero request or contract errors. Within each
profile, candidate IDs, ordering, revisions, evidence and error status
matched on every repeated trial. The figures below apply to each pass
separately. The first pass is primary.

| Outcome on 48 answerable questions | MiniLM | E5 |
| --- | ---: | ---: |
| Candidate Recall@5 | 93.75% | 100% |
| Candidate reciprocal rank | 0.8142 | 0.8889 |
| Candidate nDCG@5 | 0.8388 | 0.9160 |
| All required candidates | 45/48 | 48/48 |
| Required candidate IDs found | 57/60 | 60/60 |
| **Evidence Recall@5** | **79.17%** | **79.17%** |
| Evidence reciprocal rank | 0.7465 | 0.7500 |
| Evidence nDCG@5 | 0.7515 | 0.7592 |
| All required evidence | 38/48 | 38/48 |
| Precision of selected IDs | 50/116 (43.10%) | 50/116 (43.10%) |
| Extra selected IDs | 66 | 66 |
| Pages with correct and extra IDs | 36/48 | 36/48 |
| Empty evidence pages | 10/48 | 10/48 |
| Pages missing all required evidence | 10/48 | 10/48 |

Recall averages each question's required-source fraction. Here, every
two-source question had both sources, so recall equals complete coverage.
The last two subsets below overlap the others.

| Complete coverage | MiniLM candidates | E5 candidates | Evidence for either |
| --- | ---: | ---: | ---: |
| Direct | 12/12 | 12/12 | 12/12 |
| Paraphrase | 12/12 | 12/12 | 11/12 |
| Translation | 9/12 | 12/12 | 3/12 |
| Two sources | 12/12 | 12/12 | 12/12 |
| Changed fact | 34/36 | 36/36 | 27/36 |
| Long passage | 15/16 | 16/16 | 11/16 |

Both cleared the 90% candidate recall threshold. Both missed the 85%
evidence threshold, the 80% translation target and the 90% long-passage
target. Each also failed the zero unsupported selections rule.

| Negative class | Nonempty pages per profile | Selected IDs per profile |
| --- | ---: | ---: |
| Absent | 12/12 | 37 |
| Ambiguous | 4/4 | 14 |
| Withdrawn | 4/4 | 10 |
| Denied | 4/4 | 12 |
| **Total** | **24/24** | **73** |

These 73 selections were readable current records that could not establish
the requested fact. Authorization checks passed. The failure was endorsing
insufficient evidence. The paired grader found zero individual retrieval
metric regressions on either pass. Across profiles, 64 candidate sets
differed, and two more differed only in order. Eleven evidence lists
differed only in order. Readers saw independently shuffled selections.

## Independent readers

| First-pass extractive task | MiniLM | E5 |
| --- | ---: | ---: |
| All correct | 62/72 (86.11%) | 62/72 (86.11%) |
| Correct on supported questions | 38/48 (79.17%) | 38/48 (79.17%) |
| Correct abstentions on negatives | 24/24 | 24/24 |
| Unsupported claims on negatives | 0/24 | 0/24 |
| Citation errors | 0/72 | 0/72 |
| Missing or malformed responses | 0/72 | 0/72 |

Both independent readers answered once. Each supplied the required verbatim
quotes on all 38 questions with complete evidence and abstained on all ten
empty positive pages. Both declined all 24 negative questions despite the
selected sources. The reader's judgment prevented unsupported answers in
this task. The evidence screen still failed. These results concern quoted
answers from supplied passages. They cannot establish open conversation,
capture, autonomous tool selection or live connector performance.

## Paired changes

E5 minus MiniLM, in percentage points. The descriptive 95% limits come
from 10,000 paired whole-story bootstrap draws with the protocol seed.
All 12 stories contributed to each metric. Question counts include one
pass only. The second pass gave identical retrieval changes.

| Metric | Questions | Change | 95% limits | Distribution of story mean changes |
| --- | ---: | ---: | ---: | --- |
| Candidate Recall@5 | 48 | +6.25 | [0, +12.50] | 3 at +25, 9 at 0 |
| Evidence Recall@5 | 48 | 0 | [0, 0] | 12 at 0 |
| Complete evidence | 48 | 0 | [0, 0] | 12 at 0 |
| Negative pages with selections | 24 | 0 | [0, 0] | 12 at 0 |
| Correct answers | 72 | 0 | [0, 0] | 12 at 0 |
| Unsupported claims | 24 | 0 | [0, 0] | 12 at 0 |

The grader recorded no per-question answer losses. The zero-width intervals
reflect identical outcomes in this sample. The experiment has only 12
settings and one reader per profile. A different reader, passage order or
story mix could change the result.

## Resource measurements

| Windows measurement | MiniLM | E5 |
| --- | ---: | ---: |
| Pass 1 search median / p95, ms | 32.20 / 51.68 | 45.23 / 77.76 |
| Pass 2 search median / p95, ms | 24.99 / 51.12 | 43.23 / 108.54 |
| Model load and indexing, seconds | 20.19 | 43.67 |
| Full process wall time, seconds | 25.06 | 51.31 |
| Peak working set, bytes | 195,325,952 | 1,228,193,792 |
| Verified model assets, bytes | 91,335,235 | 487,724,985 |
| Vector payload, bytes | 403,508 | 403,508 |
| Pre-query redb length, bytes | 1,118,208 | 1,118,208 |

MiniLM ran first. Both adapter processes used the frozen harness's default
environment and thread selection. No thread-count override reached either
child. Search timing excludes indexing and packet preparation. Load and
indexing share one timer. Each process ran once, so cache state, memory
mapping and concurrent machine load limit comparisons.

## Audit

The public configuration reviewer was `codex-review-v2-public-01`. The
final release reviewer was `Codex /root`. The custodian ran the approved
Windows release binary with CPython 3.14.7. The pinned Git revision was
`dc38fc086e10c58cdf50e8c245cfb0572dd96891`. One launch per profile
retired this batch. Keep it closed to future blind assessments.

| Commitment | SHA-256 |
| --- | --- |
| V2 protocol | `abd2abc8149118f902f9e3c561add6432ef0f75e9d6d1c3ffe69dcd9a8081f6b` |
| Executable | `e6966eff517b41b1803254b73af2fa77885b272c137603a995ef7dd52237de54` |
| Freeze | `72e7c1959295c449f9bf2989144507d8a1ab45535a924ef858342a86c4c67a4b` |
| Observations | `93cb98c7354334fe37d8d3506642e4f28c199c80fde529e36f4b95c553461b2a` |
| Private retrieval report | `0203eb2c7004b4657d039a820b1d4e80a342afbd24272c98a225bb9aa84d48b7` |
| MiniLM responses (`/root/reader_east`) | `39b026a93289c165efe1f77cd49e0d4686988a0b50e821822f60723eb44dc31a` |
| E5 responses (`/root/reader_west`) | `f91be4f6d73c14bc58cf9d29c14bebe2749f0d42bbd6648d4cf6031b49c18a9d` |
| Private final report | `de7c50b5347740870378feb60b466e5a62d09693c12b558406692269cc3624c3` |

The reviewer independently checked the input, key and audit commitments,
the freeze before launch, and both response hashes before final scoring.
The shared Windows account provides procedural separation between agents.
All raw records, questions, labels, trial rows, mappings and responses stay
private. **V2 is retired.** These results apply only to the stated snapshot.
Any revision that changes or removes experimental ranking logic requires a
fresh batch for a new blind claim.
