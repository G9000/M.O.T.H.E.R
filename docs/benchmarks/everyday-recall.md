# MiniLM on everyday memory questions

28 December 2026 · Windows x64 · CPU · Synthetic Gardens

**Keep the previous MiniLM search path.** The experimental changes
improved development scores but failed the independent comparison.
We removed them from the default build and saved the
[candidate patch](../../experiments/multilingual-recall/named-activity.patch)
for review. The tables compare the previous build with this rejected
candidate. The original 85% evidence goal remains open.

## Independent results

| First hybrid pass | Before | Candidate |
| --- | ---: | ---: |
| Candidate Recall@5 | 77.08% | 77.08% |
| Evidence Recall@5 | 57.29% | 55.21% |
| All required sources selected | 27/48 | 26/48 |
| Correct IDs among selected IDs on supported questions | 35/74 | 34/70 |
| Unrelated IDs on supported questions | 39 | 36 |
| False support on negative controls | 24/24 | 23/24 |

Two questions regressed under the paired checks. The estimated change in
evidence recall was −2.08 percentage points, with a 95% interval of
−6.25 to 0 points. The sample is small. It provides no evidence of a
gain on new stories. Even perfect selection among the returned candidates
would have fallen short of 85%. Both builds often cited accessible but
unrelated sources when an answer was unavailable. Both passed the
visibility, revision and repeatability checks.

Further work should measure candidate retrieval and evidence selection
separately on new development stories. Include questions requiring two
sources, ambiguous participants and plausible alternatives when the
answer is missing. Use a new independent set after the next freeze.

## Development results

| First hybrid pass | Before | Candidate |
| --- | ---: | ---: |
| Required source in first five candidates | 63/80 | 78/80 |
| Required source selected as evidence | 38/80 (47.50%) | 78/80 (97.50%) |
| Same-language evidence | 34/40 | 40/40 |
| Translated question evidence | 4/40 | 38/40 |
| Correct IDs among selected IDs on supported questions | 38/74 | 78/80 |
| Pages with an extra source | 36/80 | 2/80 |
| False support for a missing detail | 8/40 | 0/40 |
| False support with the corrected records hidden | 42/120 | 5/120 |

Evidence recall gained 50 percentage points on the development questions.
The paired 95% interval for the change was +42.5 to +57.5 points.
Neither comparison found a question that regressed. Both remaining
misses were translated questions for which the correct record never
entered the first five. Five hidden-source controls still cited a
visible distractor. No restricted or withdrawn record was returned.

## Original evaluation

The [previous MiniLM build](evidence-recall.md#default-minilm-follow-up)
found all the required candidates for 100/112 questions. The experimental
build found them for 101/112 (90.18%). Evidence stayed at **94/112
(83.93%)** on both passes. That leaves 11 questions without the full
set of candidates and seven where screening did not select all the
needed evidence. Reaching 85% requires two more complete answers.

The split remained 67/68 development and 27/44 regression. The experimental
MiniLM configuration withheld evidence on all 21 unsupported questions.
It selected 97 relevant IDs and four extra IDs on supported questions.
Without a model, evidence stayed at 91/112. Both profiles passed the
hard checks with zero regressions across 897 paired observations each.
The strict gate still failed with 304 misses for MiniLM and 254 without
a model across all modes and passes. The release evaluator's SHA-256
was `cbfe03804fec32a91b6dcf0cb42c0b553f7f55d2dbaa76c52b430d39b53c5ae8`.

The optional E5 profile with a reader retained 96/112 (85.71%) with
no regression across 897 comparisons and 202 strict misses. It was
excluded from the one-use MiniLM comparison.

After removing the candidate, we rebuilt and compared the default
and no-model paths against their original baselines. Both matched the
recorded results, rankings and evidence selections on all 844 result
rows per profile. The restored default has 100/112 candidate coverage,
94/112 evidence coverage and 306 strict misses. Both profiles passed
the hard checks and all 897 regression comparisons.

Offline tool replay accepted all 46 expected workflows and detected
all 49 deliberate errors. Builds and evaluations ran concurrently, so
latency from these runs is unsuitable for a speed comparison.

Across the five earlier multilingual development sets, the candidate
gained one correct answer, retained all previously supported answers
and had no rank losses. All 204 hidden-source controls in those sets
remained empty.

## Design

Both builds use the same verified all-MiniLM-L6-v2 assets with the
optional reader off. The candidate added a second check for short
accounts to [hybrid search](../semantic-search.md#questions-in-another-language).
It matched names, actions and the requested kind of detail in one
sentence, using multilingual vocabulary for travel and activities.
It treated tied accounts as leads and returned the byte range of the
best supported statement when there was a single winner. The score
is first-pass evidence Recall@5. Each supported question contributes the
fraction of its required current sources selected as evidence. Full
coverage requires every source. A candidate that appears only as a lead
gets no evidence credit.

The development target is 90% and the independent target is 85%.
Both comparisons check for regressions question by question. Keep
these results separate from the original 112 questions. The 44
previously seen questions are for regression checks only.

Two separate agents wrote 20 stories apiece for
[set A](../../experiments/multilingual-recall/everyday-a.tsv) and
[set B](../../experiments/multilingual-recall/everyday-b.tsv).
The 40 stories cover nine source languages. Each has a corrected answer,
a related distractor, a restricted copy and a withdrawn copy. We asked
one question in the source language, one in another language and one
about a missing detail. We used these examples during development.

An additional control keeps the same questions and distractors but
removes access to the corrected records. It measures how often an
accessible distractor is cited when the intended source is unavailable.
That is separate from an access violation. The adapter checks every
returned ID and revision against the caller's grant.

## Separate evaluation

A third agent wrote 12 new stories in isolation from development.
They contributed 48 supported questions, including 12 that require
two records, and 24 negative controls. The author supplied SHA-256
commitments before the comparison. The runner verifies the input
and key, records the executable and scorer hashes, and creates a
one-use marker before either build runs. The implementer receives
aggregate results. The inputs, answer key and individual results
stay outside Git. The packet is retired after that run.

This comparison tests retrieval with fixed MiniLM assets. The authors
shared a local account and the builds came from a working tree. The
[formal qualification protocol](../blind-memory-qualification.md) also
requires an independently reviewed snapshot. No live memories or
connected clients were tested. The final holdout stayed sealed.

### Frozen inputs and builds

| Artifact | SHA-256 |
| --- | --- |
| Independent input | `03d59c2929710111e23437ba28f9736c72f19d720ac3d10450a69020bc6a4e8c` |
| Independent key | `a0fc8c5f300acf50e4abc833c8117d596e16d3055c4935eb5329c15e682e361e` |
| Baseline adapter | `7c760f190d8e318a71917a9fe17a6e4a123d1318f985d49647558757583f8231` |
| Candidate adapter | `32350df33a50819cac6ec88aaeb2e3eaf222564fbf228361ccc5d1ea39813786` |
| Comparison runner | `f9b0b9562e5c251fec6abd17f9b89db63c26e84e964d7aa1675dfd3f8e2b7c72` |
| Grader | `1e909124f826267a96ff18f728b0c141ed07adc735ee6e1c85e8d5ff8329e708` |

## Reproducing the development comparison

Use a [private temporary directory](../garden-service.md#build-and-private-paths)
outside the checkout. The patch is relative to the working tree that
already contains the 27 December changes. In a disposable copy of that
tree, save a release build of the `blind_memory` example before and after
applying the patch. Set `$before` and `$after` to those executable paths,
`$model` to the pinned MiniLM directory and `$private` to the private
parent directory. Each output directory must be new.

```powershell
$compare = 'experiments/blind-memory/compare_search.py'
python -B $compare $before $after $model "$private/development"
python -B $compare $before $after $model "$private/hidden" --hide-answers
python -B -m unittest discover -s experiments/blind-memory -p "test_*.py"
```

The [runner](../../experiments/blind-memory/compare_search.py) sends
only records and questions to each executable. It uses the existing
[grader](../../experiments/blind-memory/qualify.py), checks that two
passes agree on IDs, ordering and revisions, and saves aggregate results.
It exits with status 1 if any paired question loses recall, rank quality
or complete coverage, adds an extra source or gains false support.
The intervals use 10,000 paired bootstrap samples grouped by story.
