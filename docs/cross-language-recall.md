# Cross-language recall and evidence

16 December 2026 · Windows x64 · synthetic Gardens

For the follow-up on completed steps and the optional passage reader, see
[multilingual search for memories and handoffs](multilingual-handoffs.md).

A reader can ask in one language and open the original memory in another.
The [search guide](semantic-search.md#questions-in-another-language) explains
which matches can supply a passage. For example, a story about cycling to a
museum can help with “How did we get to the museum?” even if the story
never uses the word “transport”. A shared destination and a bicycle give
the reader a lead. To suggest a source for a direct question, the new
checks also look for who the story is about and what it actually says.

## What changed in search

- The three hybrid configurations share the checks for short statements.
  They cover names, places, opening hours, meetings, lessons and a few
  everyday activities. Question wording and answer wording can differ.
  A first-person claim requires an owner statement.
- A spelling in another script can come from a limited transcription,
  a reversible character variant, a single Hanja reading or an explicit
  alias in the heading. The local spelling must also occur in the claim.
  Garden tells the reader when to check the name in the original.
- The search can also surface a story from two independent clues in a
  single sentence, such as a name in the same spelling and a topic in
  translation. These results remain leads unless another check
  independently supplies evidence. A source credit or a date in Details
  cannot provide the second clue.
- Searches use the current accessible revisions. Matching happens before
  pagination. Multiple supporting accounts stay available to compare.
  The change requires no record edits, re-embedding or network requests.
  MiniLM stays the default. E5 remains an explicitly selected experiment.

## Thirty cross-language questions

Each question needs one record. “Found” counts questions where the right
record appears among the first five. “Supported” counts questions where
the evidence list also includes it. The second check matters because a
related story may describe someone else or leave the time uncertain.

| Profile | Found out of 30 | First result correct | Supported out of 30 | Extra evidence IDs |
| --- | ---: | ---: | ---: | ---: |
| No model | 4 → 20 | 4 → 19 | 4 → 10 | 0 → 0 |
| MiniLM | 6 → 21 | 5 → 19 | 5 → 10 | 0 → 0 |
| E5 | 27 → 29 | 14 → 22 | 6 → 10 | 0 → 0 |

| Profile | Found on development /18 | Supported on development /18 | Found on seen /12 | Supported on seen /12 |
| --- | ---: | ---: | ---: | ---: |
| No model | 3 → 18 | 3 → 9 | 1 → 2 | 1 → 1 |
| MiniLM | 4 → 18 | 4 → 9 | 2 → 3 | 1 → 1 |
| E5 | 16 → 18 | 5 → 9 | 11 → 11 | 1 → 1 |

All new cross-language **evidence** came from development stories. The
previously seen split gained one candidate each without a model and with
MiniLM. The evidence rate on that split was still 1/12. These numbers
describe an open regression suite. They cannot estimate performance on
new memories. The final holdout stayed sealed.

E5 found a relevant record for eight more questions than MiniLM in this
slice. Both suggested the same number of usable sources. The project goal
is 24 supported questions. Each profile fell 14 short. The most useful
next test is to check whether a name or event is explicitly linked to
a passage in a longer, less structured story. A plausible pronunciation
alone cannot settle that question.

## All open searches

The ranking measures cover 112 answerable searches, including four contract
checks. Recall@5 averages each question's fraction of required records.
MRR and nDCG describe how early the right records appear. “Complete”
requires every expected source in the evidence list.

| Profile | Candidate recall | Evidence recall | Complete /112 | Strict misses /844 |
| --- | ---: | ---: | ---: | ---: |
| No model | 59.82% → 75.89% | 59.82% → 66.07% | 67 → 74 | 310 → 274 |
| MiniLM | 71.43% → 85.71% | 66.07% → 71.43% | 74 → 80 | 348 → 316 |
| E5 | 95.54% → 97.32% | 66.96% → 71.43% | 75 → 80 | 210 → 206 |

| Profile | Candidate MRR | Candidate nDCG | Evidence MRR | Evidence nDCG |
| --- | ---: | ---: | ---: | ---: |
| No model | 0.594 → 0.750 | 0.595 → 0.752 | 0.594 → 0.656 | 0.595 → 0.657 |
| MiniLM | 0.692 → 0.835 | 0.698 → 0.841 | 0.656 → 0.710 | 0.657 → 0.711 |
| E5 | 0.857 → 0.914 | 0.881 → 0.928 | 0.665 → 0.710 | 0.666 → 0.711 |

The next table uses only the 108 answerable quality questions. Precision
divides relevant selected IDs by all selected IDs. Each correct source
earns one credit per question.

| Profile | Found /108 | Supported /108 | Empty selections | Relevant / selected IDs | Source precision |
| --- | ---: | ---: | ---: | ---: | ---: |
| No model | 63 → 81 | 63 → 70 | 45 → 38 | 69/74 → 76/81 | 93.24% → 93.83% |
| MiniLM | 76 → 92 | 70 → 76 | 38 → 32 | 76/81 → 82/87 | 93.83% → 94.25% |
| E5 | 103 → 105 | 71 → 76 | 37 → 32 | 77/82 → 82/87 | 93.90% → 94.25% |

Each profile kept five extra IDs across the full quality set. All three
returned an empty evidence list on all 21 unsupported questions in both
passes. This measures the selection step. An assistant can still misread
a source. Long-record coverage stayed at 6/10 against a goal of 9/10.

**Strict quality still fails.** The goals are 90% candidate and 85%
evidence recall overall. Only E5 cleared the candidate goal. None met
the evidence goal. The strict miss count spans literal, semantic, hybrid
and graph checks in both passes. These counts include multiple observations
of individual questions.

### Uncertainty and cost

The intervals below are descriptive changes in percentage points across
the 112 ranked hybrid searches. The paired bootstrap keeps all
translations of each story together. It draws 34 stories
with replacement per replicate, divides by the resulting question count
and retains the 250th and 9,750th sorted changes from 10,000 draws.
Stories follow first appearance in the report. The 32-bit generator uses
seed 20261213, multiplier 1664525 and increment 1013904223.

| Profile | Candidate recall change, 95% interval | Evidence recall change, 95% interval |
| --- | ---: | ---: |
| No model | 8.82 to 23.20 | 0.92 to 12.78 |
| MiniLM | 8.08 to 20.17 | 0.00 to 11.82 |
| E5 | 0.00 to 4.46 | 0.00 to 11.11 |

Hybrid search times in milliseconds exclude model loading and indexing.
Builds, tests and a machine resume affected host load. The numbers below
are observations from the paired runs. They cannot establish a speed gain.

| Profile | First pass p50 | First pass p95 | Repeat pass p95 |
| --- | ---: | ---: | ---: |
| No model | 0.32 → 0.96 | 0.63 → 4.11 | 0.44 → 2.27 |
| MiniLM | 9.26 → 10.18 | 14.75 → 15.36 | 14.14 → 14.37 |
| E5 | 15.21 → 17.62 | 18.94 → 24.86 | 20.14 → 21.54 |

Each encoder indexed the same 79 eligible records and 588 passages. The
hybrid vector payload remained 911,585 bytes per profile, excluding model
files and database overhead.

### Additional timing checks

A separate no-model check used 1,000 invented notes averaging 488 characters.
The synthetic shared reader asked four direct questions, eight questions
intended to find a related story and four unsupported questions. Each set
ran five times per pass. The reader found all twelve intended records,
selected only the four direct sources and abstained on all four unsupported
questions. Candidate order, evidence and revisions repeated across all 160
requests. On the second pass, median / p95 search time was 8.70 / 11.30 ms
for direct questions, 10.31 / 12.37 ms for related stories and 10.27 /
14.03 ms for unsupported questions. This checks the translated path on
one synthetic mix of records.

We also ran the [standard scale test](memory-evaluation.md#term-cache-and-long-record-latency-9-december-2026)
three times at each size with each executable. It uses 20 fixed queries
per row and no model. These are general search timings. The questions
above target the new translation checks. The table gives the median of
the three warm p50s and the highest warm p95 for hybrid requests, in
milliseconds. The cold time comes from the updated run with that p95.

| Records | Characters per note | Median p50 | Worst p95 | First search after update |
| ---: | ---: | ---: | ---: | ---: |
| 1,000 | 102 | 3.68 → 3.86 | 7.38 → 5.16 | 11.72 |
| 1,000 | 2,029 | 7.92 → 8.46 | 16.65 → 12.70 | 153.75 |
| 10,000 | 105 | 69.40 → 70.37 | 124.20 → 83.55 | 162.27 |
| 10,000 | 2,032 | 112.60 → 111.35 | 160.14 → 151.84 | 1274.28 |

In every run, each note needed its terms built once. The trace with
10,000 long notes took over a second to fill a cold cache. Timing
varied between runs, especially while other builds were active.

## What we checked

The comparison used the same release executable for development and for
the open regression run in each version. The baseline was
`0b481885be907846446babaedbc6dd2a791f583c`. The following SHA-256
digests identify the Windows executables.

| Build | SHA-256 |
| --- | --- |
| Baseline | `2ae255a833b0b632ce56ebeec0222510795178d20e004e2f3e8889eebf759578` |
| Updated | `d4285fbef351f6ae5c409497c26da11e0f91e2e51952afdc44b9e2d7b261b68f` |

Use the [memory v3 procedure](memory-evaluation.md) and the unchanged
[project inputs and targets](memory-recall-project.md#evaluation-rules--mot-43).
Use a private temporary directory, four Rayon threads and a fresh synthetic
Garden per invocation. Build the evaluator with
`cargo build --release --locked --example memory_eval`. Run `--splits dev`
first and use `--splits dev,seen` for the open check. Set `--output` to a new file
and use `--require-quality` to retain misses. Pair each updated run with
the original report for the same profile and splits using `--baseline`.

Leave `MOTHER_EVAL_MODEL_DIR` unset for fallback. For each encoder, point
it at the corresponding verified local assets. Use
`sentence-transformers/all-MiniLM-L6-v2` for the default run and add
`--e5` for `intfloat/multilingual-e5-small`. The data, evaluator, metric
and comparison code were unchanged. Every profile produced exit status 1
for strict quality and zero unexpected errors.

Each comparison passed all hard checks and reported **zero regressions
in 897 observations**. These include 834 retrieval rows, 10 graph checks
and 53 capture checks. A separate comparison matched the 844 retrieval
and graph rows by lane, mode, pass and ID. No earlier pass was lost, no
previous relevant candidate or evidence ID disappeared, no new unrelated
evidence ID appeared, and no individual precision, recall, rank, nDCG or
complete coverage score fell. The two passes produced the same ordered
candidate and evidence IDs.

Two earlier designs vetoed evidence too broadly. The first lost one
previously supported question without an encoder and two with each
encoder. A narrower version still lost one question in every profile.
The retained check requires a conflicting statement before allowing a
mismatched heading to override an independent match. The seen cases
were used only for regression comparisons.

### Additional development checks

- Three batches of invented examples exercised the private synthetic
  adapter twice per configuration. All 50 direct questions selected only
  the intended source, all 16 free-form stories appeared as leads, and all
  50 unsupported questions had empty evidence. One early batch exposed
  11 false selections involving corrections, placeholders and relatives.
- Another 16 stories paired an unchanged name with a topic written in
  another language. The name check moved retrieval from 2 to 16 stories
  without an encoder and from 6 to 16 with MiniLM. E5 found all 16 both
  times. The two existing evidence selections stayed the same and
  12 unsupported questions stayed empty.
- These batches informed development and are excluded from v3 scoring.
  The [checked-in integration tests](../tests/garden_compat_search/multilingual.rs)
  also cross ten source languages with ten question languages for one
  pet-name pattern. They verify the original citation and repeat each
  question after hiding the correct record. This tests one phrasing per
  language with names kept in Latin script. Grammar coverage varies.

### Verification boundary

The [Windows repository checks](validation.md#repository-checks) passed,
including formatting, type checking, Clippy, the locked Rust suite
(695 passed, 11 ignored), release build and documentation build. The
Garden check passed 223 frontend tests and reproduced the embedded assets.
The three optional encoder checks and two synthetic demo fixtures also
passed separately. The remaining ignored tests include subprocess helpers
and external host integration.

Native MCP stdio checked both search tools with no model, MiniLM and E5.
The tests verified byte ranges after a multilingual introduction, a
nearby spelling that must receive no evidence, and original record
readback. With MiniLM, `mother_query` ranked the intended record first
in six of six additional examples and `mother_search_context` in five.
The strict offline tool replay passed 46 expected workflows and classified
all 49 altered workflows correctly. Live ChatGPT answers, a production
Garden and an independent set of unfamiliar stories remain unmeasured.

### Local vocabulary and reading tables

The [vocabulary](../src/search/concepts.tsv) has 151 concepts, one per
row, with columns for English,
Spanish, French, German, Portuguese, Japanese, Chinese, Korean, Malay
and Thai. Within each column, a vertical bar separates accepted forms.
The first English form identifies the concept in the [question cues](../src/search/translation_cues.tsv).
Tests check that no form belongs to two concepts. The scanner uses
[aho-corasick](https://github.com/BurntSushi/aho-corasick) and keeps the
longest match at a given position.

The pinned reading tables use [deunicode](https://github.com/kornelski/deunicode)
(BSD-3-Clause), [hanconv](https://github.com/fhluo/hanconv) (MIT) with
[OpenCC character data](https://github.com/BYVoid/OpenCC) (Apache-2.0) and
[hanja_hangul](https://github.com/p14jeffwest/hanja_hangul) (MIT) with
[Unicode Unihan data](https://www.unicode.org/license.txt) (Unicode
License v3, © Unicode, Inc.).
Default features are disabled on those three crates. Different readings and
homophones are possible. Never use a name match to merge people or records.
