# Can search tell a shared topic from an answer?

30 December 2026 · Windows x64 · CPU · Synthetic Gardens · MiniLM

**Not reliably with the signals it has.** Search results, order and evidence
IDs are unchanged. The tool descriptions, session notes and Ask now say that
most suggested sources only share words with the question.

## Where false evidence comes from

On 816 development questions, sources with a passage confirmed by a specific
check, such as a price or a colour, were correct 60 of 60 times. Sources
accepted on shared words alone were correct 314 times and wrong 596 times.

## Separate stories

An agent wrote 24 stories in 12 languages without opening the code, fixtures
or results. Its session had loaded the project's general notes, so this is
not a fully blind test. There were 96 answerable questions needing 120
sources and 48 with no recorded answer. Only totals were reviewed.

| First hybrid pass | Correct sources | Wrong sources | Unanswerable questions with a source |
| --- | ---: | ---: | ---: |
| Current search | 63/120 | 69 | 36/48 |
| [Citation audit](citation-audit.md) | 62/120 | 63 | 34/48 |
| Learned rule, 1% development loss | 62/120 | 57 | 36/48 |
| Learned rule, 3% development loss | 61/120 | 52 | 36/48 |
| Learned rule, 5% development loss | 61/120 | 49 | 36/48 |
| Learned rule, 10% development loss | 52/120 | 26 | 18/48 |

The specific checks confirmed none of the 63 correct sources. Their perfect
development score does not carry over. We had planned to label checked
sources separately, but that label would have been empty here. The other rows
were scored after this first run, on the same stories.

The learned rule is a logistic regression fitted on development data. It uses
word rarity, coverage of the question, similarity, rank and overlap with other
sources on the page. Its cross-validated AUC was 0.807. Every version lost
correct sources. Only the strictest left more unanswerable questions without
a source, and it lost 11 of 63 correct ones.

## What to try next

Deciding whether a record states the requested detail needs a model that
reads both. The connected assistant can do this. In a
[small live run](../tool-use-evaluation.md#live-30-december-2026), Claude Haiku
5.5 handled 23 of 24 near misses correctly with either wording. The new wording
made no measurable difference. Other assistants have not been tested.
Do not add more word rules without a gain on new stories.

The stories are retired and stay outside Git. These are the SHA-256 digests
of the two files:

- `babb747fc0175495b440944047b07a0367494820f96b612b36de5236d718d6a2`
- `61dbfe20998a417218b08e75f2dc6222acc13af854baa044abd627f98cba1d27`
