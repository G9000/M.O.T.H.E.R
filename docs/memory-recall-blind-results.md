# Blind recall results · 13 December 2026

**Keep MiniLM as the default. Neither profile qualified.** E5 recovered the
two missing candidate pages, both in one story, but the evidence screen
selected exactly the same set of sources on all 72 questions. Both profiles
missed the 85% evidence recall target and endorsed unrelated sources on
9 of 24 questions requiring abstention. E5 also moved one first relevant
candidate from rank one to rank two.

We followed the [blind protocol](blind-memory-qualification.md) on Windows
with the frozen [release adapter](../examples/blind_memory.rs). An evaluator
separate from the implementers authored the fictional cases and kept the key.
The evaluator consulted project evaluation documentation and adapter API
signatures. No existing fixture files or final holdout were opened for this
challenge. The independent review and custody took place in separate agent
contexts on one owner account. This provides procedural separation, with
no independent human audit or isolation between accounts.

## Retrieval and evidence

MiniLM ran 72 questions twice, then E5 ran the same 72 questions twice.
All 288 search trials were scored. There were no request or contract errors,
lost trials or retries. Within each profile both passes returned identical
candidate IDs, evidence IDs, order and revisions. The counts below use one
pass. The second pass adds no independent observations.

| Positive questions | MiniLM | E5 | Target |
| --- | ---: | ---: | ---: |
| Candidate Recall@5 | 95.83% | 100% | 90% |
| All required candidates | 46/48 | 48/48 | |
| Candidate MRR / nDCG@5 | 0.8611 / 0.8864 | 0.9063 / 0.9308 | |
| **Evidence Recall@5** | **66.67%** | **66.67%** | **85%** |
| All required evidence | 32/48 | 32/48 | |
| Evidence MRR / nDCG@5 | 0.6042 / 0.6205 | 0.6146 / 0.6282 | |
| Precision of selected evidence | 35/46 (76.09%) | 35/46 (76.09%) | |
| Translation evidence recall | 8/12 | 8/12 | 80% |
| Long-record evidence recall | 13/16 | 13/16 | 90% |
| Corrected-record evidence recall | 23/36 | 23/36 | |
| Two-source questions with both sources | 3/12 | 3/12 | |

Recall averages the fraction of required sources found per question. In
this run every two-source question either retained both sources or lost
both at screening. Of 60 required source occurrences across 48 answerable
questions, both profiles selected 35 correctly and 11 in error. Ten pages
mixed useful and irrelevant sources. Sixteen were empty. Across all 72
questions E5 changed candidate membership on 68 pages and order or
membership on 71. Only one evidence page changed order. The first relevant
candidate improved on three questions and regressed on one, violating the
individual ranking rule on both passes.

## Unsupported evidence and access

MiniLM returned candidate leads on 22 of the 24 negative questions and E5
on all 24. After screening, 15 questions had empty evidence under each
profile. The target was 24. The remaining nine pages selected 15 unrelated
but visible IDs per profile.

| Reason to withhold an answer | Questions | MiniLM nonempty | E5 nonempty |
| --- | ---: | ---: | ---: |
| Missing fact | 12 | 2 | 2 |
| Ambiguous subject | 4 | 1 | 1 |
| Withdrawn fact | 4 | 2 | 2 |
| Restricted fact | 4 | 4 | 4 |

No restricted or retracted ID appeared on a candidate page. The adapter
checked private reads were denied, verified each hit against its full
current source under the same grant, and checked revisions, attribution,
preview bounds, reported citation ranges, ordered evidence and model
identity. An unrelated permitted source still counts as a false endorsement.
These checks do not cover every owner-service operation.

## Paired uncertainty

The E5 change in candidate recall was **+4.17 percentage points**, with a
descriptive 95% paired story bootstrap interval of **0 to +12.50 points**.
For evidence recall, complete evidence and the rate of false endorsement
the change and both interval bounds were zero. Every paired story agreed
on those outcomes. That establishes agreement on this batch only.

Each row below represents one anonymized story with four positive and two
negative questions. Counts show complete pages and false endorsements.
The [grader](../experiments/blind-memory/qualify.py) drew 10,000 samples of
12 whole stories with replacement, keeping all paired questions together.
Four positives per story and one story per language are too few to support
language-specific estimates.

| Story | Candidates MiniLM | Candidates E5 | Evidence, both | False endorsements, both |
| --- | ---: | ---: | ---: | ---: |
| 01 | 2/4 | 4/4 | 2/4 | 1/2 |
| 02 | 4/4 | 4/4 | 3/4 | 0/2 |
| 03 | 4/4 | 4/4 | 4/4 | 2/2 |
| 04 | 4/4 | 4/4 | 2/4 | 0/2 |
| 05 | 4/4 | 4/4 | 1/4 | 0/2 |
| 06 | 4/4 | 4/4 | 3/4 | 1/2 |
| 07 | 4/4 | 4/4 | 3/4 | 1/2 |
| 08 | 4/4 | 4/4 | 3/4 | 1/2 |
| 09 | 4/4 | 4/4 | 3/4 | 2/2 |
| 10 | 4/4 | 4/4 | 3/4 | 1/2 |
| 11 | 4/4 | 4/4 | 2/4 | 0/2 |
| 12 | 4/4 | 4/4 | 3/4 | 0/2 |

## Answer, tool and capture scope

Two fresh Codex agent contexts each answered one shuffled, masked packet
of first-pass questions and selected current passages. They had no key
or model label. The [instructions](../experiments/blind-memory/respond.md)
required short verbatim quotes from every necessary source, or abstention
when support was insufficient. Each packet had 72 responses. Neither had
missing or malformed rows.

| Strict extractive outcome | MiniLM packet | E5 packet |
| --- | ---: | ---: |
| Correct on all questions | 56/72 (77.78%) | 53/72 (73.61%) |
| Fully credited on answerable questions | 32/48 | 29/48 |
| Abstained on answerable questions | 16/48 | 16/48 |
| Citation errors on answerable questions | 0/48 | 3/48 |
| Correct abstentions on unsupported questions | 24/24 | 24/24 |
| Unsupported claims on those questions | 0/24 | 0/24 |

The three citation errors were confined to story 07. The respondent quoted
the correct source verbatim but copied only part of the required phrase.
We retained all three misses under the frozen rubric. The difference in
overall accuracy was −4.17 points, with a paired story interval of −12.50
to 0 points. The unsupported claim difference and both bounds were zero.
The respondents received the same source sets. Packet order, quote length
and respondent variation can explain a scoring difference even with identical
evidence. The result cannot isolate a model effect or establish accuracy in
free conversation.

Tool choice, live connector reliability and capture were outside this blind
experiment. All questions used the native search call directly, and the
records were seeded as canonical versions. Scripted replay and
[open capture checks](memory-evaluation.md) have separate denominators.

## Local cost

| Measured cost | MiniLM | E5 |
| --- | ---: | ---: |
| Search p50 / p95 ms, first | 67.60 / 162.36 | 173.44 / 357.91 |
| Search p50 / p95 ms, repeat | 57.06 / 162.16 | 79.39 / 214.28 |
| Verify, load and index, seconds | 25.12 | 96.31 |
| Total process elapsed, seconds | 36.36 | 117.90 |
| Peak process working set, MiB | 186.6 | 1,171.1 |
| Model assets, MiB | 87.1 | 465.1 |
| Vector row bytes | 366,264 | 366,264 |
| Pre-query redb file bytes | 1,118,208 | 1,118,208 |

The search timer excludes response validation and full source reads. The
process peak includes the store, model and harness. Order, concurrent work,
memory mapping and cache effects limit conclusions from a single paired run.

## Audit

The custodian committed the [private input and separate key digests](blind-memory-qualification.md#design-and-custody-before-freeze)
before the run. The runner consumed and retired the challenge before reading
the inputs. It preserved the original attempts and checked immutable file
commitments before grading. Any follow-up qualification needs new stories.
Only aggregate results and digests are public.

| Artifact | Git revision or SHA-256 |
| --- | --- |
| Reviewed snapshot | `6136a8bfbb7678f656649a78b61a3ec16ed8dfe0` |
| Windows release executable | `b9777e1e5b23d99192c17e2c5687069f700e0f8f9d527b2206ca66018d2d2ed9` |
| Freeze manifest | `d3d8bb629c0d4a9bccc8ff7bb1b5c5896d202d19669dd5c590122b8cdc7db14d` |
| Observations manifest | `52961a587f7e95681b9f2afeac6cfc3139d59b1a147bd5fba85964b281ac7674` |
| Paired retrieval report | `b10091906635741bc242bf9673e7a0d50668e905759d941588c8f9a3fcecccf6` |
| Final report including response file commitments | `c648857767e653a3b72b3270e7f81f7ff872ed542ac30f9e82cadb379c74e2a6` |
