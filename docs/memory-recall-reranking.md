# Testing a second ranking pass with multilingual E5

13 December 2026 · [MOT-40 and MOT-45](memory-recall-project.md)
· [Integrated results, costs and regression checks](memory-recall-followup.md)

The [first E5 trial](memory-recall-native.md) improved multilingual candidate
coverage. It left most new matches in the list of leads. These experiments
separate the effect of rearranging candidates from screening their text.
MiniLM and literal fallback retain their previous behavior.

## Candidate order

The [development depth check](memory-recall-native.md#development-failures-and-checks)
found all required candidates for 58 of 64 answerable questions at five,
63 at twenty and 64 at fifty. We fixed a budget of 20 for the second pass.
Only the first five earn credit. No candidate enters from the tail.

The [second pass](../src/search/rerank.rs) runs on the original authorized
ranking before pagination. It leaves standalone identifier lookups alone.
In semantic mode, records containing the whole query as a complete phrase
move to the front within the pool, retaining their relative order. In hybrid
mode, all existing lexical slots stay fixed. The highest remaining semantic
hit also keeps its place.

For each remaining slot, let `q` be its original best query vector, `p` its
winning passage vector, and `c` the mean of the winning passages in the pool.
Each record with a qualifying vector contributes once. Sort by
`2 × dot(q, p) − dot(c, p)`, preserving earlier order on ties. A passage
similar to many other results receives a smaller advantage from raw cosine.
The returned similarity and citation remain those of the original passage.
The policy and pool counts travel in `search.reranking`. A cursor made with
the old policy must restart. No extra model call or index row is required.

This was exploratory work on development questions. The preliminary
offline comparison also tried using the corpus mean, normalizing centered
vectors, and allowing the highest semantic result to move. Those variants
lost individual ranks. The earlier [restricted fusion](../experiments/multilingual-recall/fusion.md)
remains rejected. The results below come from native searches.

| Development measure, first pass | Original E5 | Second ranking pass |
| --- | ---: | ---: |
| Hybrid candidate Recall@5 | 91.91% | 95.59% |
| Hybrid candidate MRR@5 | 0.8326 | 0.8473 |
| Hybrid candidate nDCG@5 | 0.8507 | 0.8738 |
| Semantic candidate Recall@5 | 90.44% | 95.59% |
| Semantic candidate MRR@5 | 0.8547 | 0.8841 |
| Semantic candidate nDCG@5 | 0.8631 | 0.9009 |
| Hybrid complete candidate sets, quality only | 58/64 | 61/64 |
| Extra candidate IDs on answerable quality questions | 258 | 255 |
| Raw candidate IDs on unsupported questions | 70 | 70 |
| Evidence Recall@5 | 67.65% | 67.65% |
| Relevant / selected evidence IDs | 45/55 | 45/55 |
| Evidence precision | 81.82% | 81.82% |
| Unsupported questions with empty evidence | 14/14 | 14/14 |
| Indexed records / passages | 79 / 588 | 79 / 588 |
| Vector payload in bytes | 911,585 | 911,585 |

The averages include four answerable contract checks alongside 64 quality
questions. Precision and complete sets count only quality questions.
Both passes recovered three missing sources in hybrid and four in semantic
search. The previously lost literal phrase returned to the first semantic
position. All 591 baseline comparisons passed with no hard failures or
unexpected errors. Strict quality still failed, with 136 misses across all
modes and passes, down from 150.

The ranking-only development run measured 71.02 ms hybrid p95 on its
first pass. The original development run measured 188.11 ms under
different load. Neither demonstrates a speedup. Use the
[separate cost comparison](memory-recall-followup.md) to compare CPU
time and latency. Vector payload excludes database overhead.

## Evidence screening

Only the experimental hybrid path reports `search.evidencePolicy` set to
`multilingual-v1`. The page and candidate scores stay intact. A
`fragment_only` lead can contain a name and a fact in separate statements
about different people, or character fragments starting with dependent
marks. The possessive check applies to short records where the named
owner is absent from the title. The Japanese topic and weekday checks
require the full opening subject and an actual weekday when requested.
These are conservative language heuristics. A translation, abbreviation
or multi-sentence answer may still need a full read.

For a name-only or meaning-only lead, the event check looks for a direct
predicate and screens common uncertainty markers and conflicting matching
sentences. An immediately following sentence can still supply a detail.
A simple clock question can qualify a direct statement in another
language when it names the subject, uses the corresponding event and
gives a valid hour and minute. It cites the original content bytes.
The [synthetic controls](../src/search/tests.rs) include competing times,
wrong subjects, wrong events, cancellation, questions and structured
metadata. They do not establish general translation or entailment.
Always read the source. A separate correction or a different subject in
an adjacent sentence can still change the interpretation.

We tested the text screen separately against the fixed second ranking
pass. An intermediate development run reduced extra evidence IDs from
ten to six. We then added the possessive and direct clock checks and
limited the new policy to E5. No ordered candidate list changed in either
pass of the final comparison. All 591 paired checks passed, with zero
unexpected errors. Strict quality still failed with 136 misses.

| Development measure, each pass | Ranking only | With experimental screen |
| --- | ---: | ---: |
| Evidence Recall@5 | 67.65% | 67.65% |
| Evidence MRR@5 | 0.6618 | 0.6691 |
| Relevant / selected evidence IDs | 45/55 | 45/49 |
| Evidence precision | 81.82% | 91.84% |
| Extra evidence IDs / mixed pages | 10/8 | 4/4 |
| Unsupported questions with empty evidence | 14/14 | 14/14 |

All 42 quality questions with relevant evidence retained it. Of 64
answerable questions, three still lacked a relevant candidate and 19
had a relevant lead without selected support. This is a precision gain.
The direct clock check helped in a synthetic unit test and recovered
no further development sources. These results cannot establish
generalization or justify making E5 the default.

## Reproduction

Follow the [native profile procedure](memory-evaluation.md#comparing-the-two-pinned-local-profiles)
with the same verified E5 files, `--splits dev --e5 --require-quality`,
four Rayon workers and an unused output path. Supply the control report
with `--baseline` for each paired comparison. In a disposable source copy,
omitting the call assigning `metadata["reranking"]` disables the second
pass. Omitting the assignment to `metadata["evidencePolicy"]` independently
disables the experimental evidence screen. Neither change affects the
scorer, eligibility, relevance grades or cutoff.

The reference development executable SHA-256 was
`72282290cca424da2f29410215316efa9b38ea3a5359dc164a2c3cbfcb8d9be7`.
The ranking-only executable SHA-256 was
`342826ff2efb9c5744948e33c186cde523699b46fce9bdd5e8e47bfd7657bec1`.
The development build with both changes had executable SHA-256
`8323db5f7a17ed21596f300d560742d9171a71640c7bd6f3187ac3f95bcbf7a1`.
The ranking-only build used the prior isolated source tree. The final
screen build used the primary checkout during concurrent development.
The separate integrated report checks the published source set.
Use development for exploration and reserve previously seen cases for
regression checks of a frozen candidate. The final holdout stayed closed.
