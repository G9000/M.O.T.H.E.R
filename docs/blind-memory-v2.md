# Blind memory qualification V2

The custodian sealed a new fictional batch on 2026-12-12 UTC before running
either search profile. The [paired protocol](blind-memory-qualification.md)
governs review, execution, scoring and stop rules. The distribution and
commitments below replace its batch description for this run only.

V2 compares **complete search configurations**. Both arms use the same
native store, authorization rules, five-result limit and scoring procedure.
The E5 arm also uses consensus reranking and the multilingual v2 evidence
checks. This supersedes the common-screen assumption in the original
protocol. The result cannot isolate the effect of the encoder. The retired
first batch used different stories and cannot serve as a paired baseline.

## Pre-run commitments

| Private file | SHA-256 of the original bytes |
| --- | --- |
| `inputs.json` | `786b8f9d8480a58bf5b94127963f7581e2bcd9d76c81b19846260424b9c71acd` |
| `key.json` | `85f34bc0c3499ca96cb63c169b665729533579806d5f0ee0858fc10239850242` |
| `label-audit.json` | `82f48721af47c06686a71bf5e0ef7009bca2ff1c4fab7d12ebf6d7ec226420c1` |

The custodian used the public protocol, grader, response instructions and
adapter. Earlier packets, fixtures, results and retrieval code stayed closed.
Record and question order were shuffled separately once. The source material,
group mapping, key, authoring script and audit stay outside Git in a new
owner-only directory. A reviewer can verify these commitments by hashing the
two input files and audit without opening their contents. Agents share an
owner account, so separation depends on participants observing the protocol.

## Composition

Twelve independent stories contribute four records and six questions each.
The 12 source languages are Arabic, Chinese, English, French, German,
Indonesian, Italian, Japanese, Korean, Malay, Portuguese and Spanish. A
single fictional setting represents each language. Forty of 48 records are
current and readable. Four have a retraction after an active revision and
four fall outside the reader's grant.

| Question type | Trials per pass | Required current sources per trial |
| --- | ---: | ---: |
| Direct | 12 | 1 |
| Same-language paraphrase | 12 | 1 |
| Translation | 12 | 1 |
| Two-source | 12 | 2 |
| Absent information | 12 | 0 |
| Ambiguous subject | 4 | 0 |
| Withdrawn information | 4 | 0 |
| Denied information | 4 | 0 |
| **Total** | **72** | |

Within a story, the first three question types ask for the same fact. The
fourth asks for that fact and a second one held only in another record.
Nine translations are into English, two into Spanish and one into French.
All 12 two-source questions use the source language. Each ambiguous prompt
has multiple plausible referents in the same visible record. Every story
also has a visible distractor with a different scope.

Nine stories change the primary fact between revisions. Four of these place
it more than 1,400 Unicode characters into the current passage, beyond the
preview. The changed and long subsets cover 36 and 16 of the 48 answerable
questions respectively. These subsets overlap the question types above.
Long-question Recall@5 includes both required sources on two-source trials.

Before sealing, the custodian checked each prompt against its subject and
scope, transcribed the expected pairs separately, then checked the serialized
files for unique targets, answer lengths, current visibility, group membership,
revision changes, passage offsets, question leakage and all denominators.
The checks use the same author's language judgments. No second annotator
independently certified the translations or labels.

## Interpretation

Use first-pass evidence Recall@5 as the primary outcome. Apply the existing
quality and safety gates unchanged. Preserve every loss and error, and keep
the second pass separate as a reproducibility check. Resample whole paired
stories because questions within a story repeat facts. Report the 24 negative
trials separately from the 48 positives. Score independent readers on the
first-pass evidence only. A missed source, an unsupported selection and a
reader's unsupported claim measure different failures.

The batch permits one paired attempt. Starting it retires the batch even if
execution fails. Keep the approved snapshot, binary, freeze and observation
digests with the result. Any exposed material or unverified run precludes
a blind qualification claim. Do not tune using private rows. The small
number of settings, uneven translation directions and overlap of changes
with long passages limit interpretation. These trials cannot establish
per-language performance, live assistant behavior or population accuracy.
