# Can Garden point to the sentence that answers a question?

17 December 2026 · Windows x64 · CPU · Synthetic Gardens

**MiniLM selected the required source for 18 of 30 cross-language
questions, up from 16.** The right source appeared in the top five for
the same 21 questions. The two gains came from checking a dated move and a
teaching location in development stories. Previously seen questions
stayed at 1 of 12. The [project target](../memory-recall-project.md)
is 24 of 30. Keep MiniLM as the default.

## What changed

- [Event checks](../../src/search/claims/dates.rs) connect a participant
  and an event to a valid date, clock time or weekday. A reader asking
  for the date needs the calendar value. “When?” can also accept a clock
  time or weekday. A direct sentence can stand under a journal title.
- [Place checks](../../src/search/claims/places.rs) distinguish teaching,
  learning and practicing. Named audiences and skills must agree.
  [Business hours](../../src/search/claims/retail.rs) need the same
  seller, business type and product. Garden can recognize a spoken
  opening interval in the language of the source.
- The [passage check](../../src/search/claims/account.rs) cites the
  original UTF-8 bytes. A second sentence may refer back to an event
  or business that the immediately preceding sentence establishes
  under a matching heading. A later qualification can disqualify the
  passage. Independent translated clues can still surface it for review.
- [Name readings](character-readings.md#additional-reading-checks)
  and [topic labels](topic-labels.md) run locally. An inferred name
  match needs the local participant in both heading and statement.
  The new tables need no additional encoder or network calls. Stored
  records, permissions, indexing and the working-memory filter stay the same.

The [search guide](../semantic-search.md#questions-in-another-language)
explains the checks and their limits. The rules handle a subset of
English, Spanish, French, German, Portuguese, Japanese, Chinese, Korean,
Malay and Thai. They can reject a true statement or miss a later
correction. The spelling diagnostics also saw more one-letter variants
accepted. An attributed passage should still be read in context.

## Original 30 questions

Each question has one required record. **Found** means that record was
among the first five authorized hybrid results. **First** counts hits at
rank one. **Supported** means the required record was selected in
`search.answerEvidence.ids`. That measures source selection. It cannot
establish whether a generated answer is accurate or complete.

| Configuration | Found /30 | First /30 | Supported /30 | Dev supported /18 | Seen supported /12 |
| --- | ---: | ---: | ---: | ---: | ---: |
| No encoder | 20 | 20 | 16 → 18 | 15 → 17 | 1 |
| MiniLM | 21 | 20 | 16 → 18 | 15 → 17 | 1 |
| E5 | 29 | 23 | 16 → 18 | 15 → 17 | 1 |
| MiniLM with reader | 21 | 20 | 17 → 18 | 16 → 17 | 1 |
| E5 with reader | 29 | 23 | 18 → 19 | 16 → 17 | 2 |

First and repeat passes agreed. No profile selected an extra ID on
these 30 questions. Complete evidence coverage, evidence MRR@5 and
evidence nDCG@5 therefore equal evidence Recall@5. MiniLM candidate
MRR@5 and nDCG@5 stayed at 0.6833 and 0.6877. Of the 12 questions
MiniLM left unanswered, nine lacked the source in the top five. Three
had a source that Garden could not substantiate. E5 found eight more
sources than MiniLM but left eleven of its 29 leads unconfirmed.

The 30 questions come from 19 stories. Sampling paired stories with
replacement 10,000 times gave a central 95% range for the MiniLM gain
of **0 to 17.2 percentage points**. With the reader the range was 0 to
11.1 points. We grouped stories by first appearance, then drew 19 per
sample with `random.Random(12345).choices`, keeping all questions in
each story. We divided the change in supported questions by the number
of sampled questions, then took sorted draws 250 and 9,750. These
ranges include zero. All gains came from development stories and do
not establish performance on new stories.

### Wider regression checks

The 112 answerable hybrid searches include four contract checks.
ID precision counts the 108 quality questions only. Every configuration
had five extra IDs outside the cross-language questions. MiniLM went
from 26 empty selections to 24 on answerable searches, with no
irrelevant-only pages. It withheld evidence on all 21 unsupported
questions, as did every other configuration.

| Configuration | Found /112 | Supported /112 | Relevant / selected IDs | Strict misses across modes and passes |
| --- | ---: | ---: | ---: | ---: |
| No encoder | 85 | 80 → 82 | 82/87 → 84/89 | 274 |
| MiniLM | 96 | 86 → 88 | 88/93 → 90/95 | 316 |
| E5 | 109 | 86 → 88 | 88/93 → 90/95 | 206 |
| MiniLM with reader | 96 | 88 → 89 | 90/95 → 91/96 | 316 |
| E5 with reader | 109 | 89 → 90 | 91/96 → 92/97 | 206 |

MiniLM candidate recall stayed at 85.71% against a 90% target. Evidence
recall rose from 76.79% to 78.57% against an 85% target. ID precision
rose from 94.62% to 94.74%. Support on long records stayed at 6 of 10
against a goal of 9. **All five strict quality runs still failed.**
The strict checks also score candidate ranking. Their failure counts
were unchanged.

Each pair covered 844 retrieval observations and 53 capture previews.
Across 4,485 comparisons there were no individual regressions, hard
failures or request errors. Offline tool replay accepted all 46 expected
workflows and rejected all 49 altered ones. This evaluation used
synthetic data and did not exercise live clients.

## Additional development checks

The two author-written sets each contain 40 questions. The question
and source languages vary independently. Both sets informed the
implementation.

Each story has a corrected current source, a plausible alternative and a
withdrawn copy. In a second run the reader cannot see the correct source.
The [adapter](../../examples/blind_memory.rs) checks returned permissions,
revisions and passage offsets. It also repeats every question.

| Set | Profile | Found /40 | First /40 | Supported /40 | Extra IDs | IDs with correct sources hidden |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| [Narratives](../../experiments/multilingual-recall/reading-narratives.tsv) | No encoder | 27 → 39 | 2 → 39 | 2 → 39 | 4 → 0 | 3 → 0 |
| Narratives | MiniLM | 29 → 39 | 3 → 39 | 2 → 39 | 4 → 0 | 3 → 0 |
| Narratives | E5 | 37 → 40 | 2 → 39 | 2 → 39 | 4 → 0 | 3 → 0 |
| [Journals](../../experiments/multilingual-recall/reading-journals.tsv) | No encoder | 32 → 38 | 3 → 37 | 2 → 37 | 0 | 0 |
| Journals | MiniLM | 35 → 40 | 8 → 38 | 3 → 37 | 0 | 0 |
| Journals | E5 | 38 → 40 | 5 → 38 | 2 → 37 | 0 | 0 |

An intermediate build selected **ten wrong sources** in the first
journal run with the right sources hidden. In one story, a sentence
gave a date and the next one cast doubt on it without repeating the
person's name. Rejecting the entire record also lost a relevant search
result. Garden now keeps a disputed record available for review while
withholding it from evidence. No individual question lost rank or support
in the final comparison. A harmless reference to a time and unrecognized
vocabulary still caused misses.

With all **240 records in one Garden**, support rose from 4 to 76 of
80 in all three configurations. MiniLM found 79 of 80. The earlier
build picked eight extra IDs on five pages and five IDs with the
correct records hidden. The new build selected zero extra IDs in both
conditions. Pooling the stories changes which distractors compete,
so the pooled counts differ from the sum of the two separate runs.

The [earlier 36 questions](../../experiments/multilingual-recall/reading-development.tsv)
and [40 contrasts](../../experiments/multilingual-recall/reading-contrasts.tsv)
also had zero rank or support losses, with zero extra selections in either
condition. The [constructed spelling checks](character-readings.md#can-search-use-each-profile)
covered 92 forward and 52 reverse examples with each encoder and with no
encoder. These tests exercise the implementation. **None of the added
questions constitutes independent qualification.**

### Do the same checks work in both directions?

After freezing both binaries we paired the [ten versions of a lesson](../../experiments/multilingual-recall/lesson-directions.tsv)
with one another. Each question asks where a person teaches violin.
The competing account says the same person learns violin at home.
The 100 generated names share many letters. Each question and its
correct source share the exact name. All 300 records compete in one Garden.

Without an encoder, with MiniLM and with E5, the new build returned the
right record first and selected it alone for all 90 cross-language
directions and 10 same-language controls. It selected nothing when
the current sources were hidden. In each corresponding reference run,
only the 10 same-language questions had the correct evidence. The
reference also selected 57 extra IDs with sources visible and nine
when hidden across the 100 questions. These are combinations of one
teaching pattern. They measure coverage of that pattern and say little
about different wording or cross-script names.

## Search time

We ran the 40 journal questions on 120 synthetic records four times
per release build and profile, alternating which build ran first.
Each new process used four Rayon threads and two passes in file order.
Each cell shows the median or nearest-rank 95th percentile in milliseconds
over 160 search calls per build. Timing excludes index construction,
transport and response validation. All 1,920 calls reproduced their
respective ordered results, evidence IDs and revisions.

| Configuration | First median | First p95 | Repeat median | Repeat p95 |
| --- | ---: | ---: | ---: | ---: |
| No encoder | 0.90 → 1.34 | 1.41 → 3.35 | 0.81 → 1.26 | 1.30 → 1.97 |
| MiniLM | 10.67 → 11.52 | 14.19 → 14.72 | 10.19 → 11.32 | 12.89 → 14.08 |
| E5 | 18.53 → 20.80 | 21.91 → 24.00 | 18.29 → 20.31 | 21.84 → 22.81 |

The MiniLM median increased by about a millisecond. The Windows
evaluation adapter grew by 1,085,952 bytes. Larger Gardens and other
machines may behave differently. The [optional reader](../multilingual-handoffs.md)
was excluded from this timing experiment. In the separate full regression
run, first-pass hybrid p95 with the reader was 2.33 seconds for MiniLM
and 1.91 seconds for E5. Keep it off by default.

## Reproduction

1. In the [reference](https://github.com/G9000/M.O.T.H.E.R/commit/39f5d69c96a91c0a065754ddcba987d2ef820820)
   and candidate checkouts use [private scratch directories](../garden-service.md#build-and-private-paths).
   Build each with `cargo build --release --locked --example memory_eval --example blind_memory`.
   Put reports in separate new files. Keep model assets outside Git.
2. Follow the [evaluation guide](../memory-evaluation.md) with matching
   [encoder and reader settings](../multilingual-handoffs.md#reproducing-the-experiment)
   per pair. Use `--splits dev --require-quality --output <new-file>`
   first. Freeze code, data and settings before the regression comparison
   with `--splits dev,seen`. Add `--baseline <corresponding-reference-report>`
   to each candidate run. Read the report even on exit 1. Both protected
   holdouts stayed sealed. The [fixture digests](../memory-recall-project.md#evaluation-rules--mot-43),
   relevance labels, scorer, access checks and top five stayed fixed.
3. Point `REFERENCE_ADAPTER` and `CANDIDATE_ADAPTER` at the two
   `blind_memory` binaries. Run the [additional checks](../../experiments/multilingual-recall/verify_readings.py)
   from the candidate checkout. Replace `journals` with `narratives` for the
   other set. Omit both model arguments for the fallback. Use `--model e5`
   with the corresponding assets for E5.

```sh
python experiments/multilingual-recall/verify_readings.py "$REFERENCE_ADAPTER" "$CANDIDATE_ADAPTER" --set journals --model mini --model-dir "$MOTHER_EVAL_MODEL_DIR"
```

To pool the two sets, concatenate parsed `narratives` rows followed by
`journals` rows before calling `run`. Keep the three records per story,
question order and matching model arguments. Run both adapters once
with `distractors_only=False` and once with `True` and compare each
pair with `compare`. Never supply the relevance labels to the search.

For the direction check, export the adapter paths above. Leave
`DIRECTION_PROFILE` unset for the fallback or use `mini` or `e5`
with its corresponding `MOTHER_EVAL_MODEL_DIR`. Run from the root.

```python
from pathlib import Path
import os
import sys

directory = Path("experiments/multilingual-recall")
sys.path.insert(0, str(directory))
from verify_readings import run, summarize

lines = (directory / "lesson-directions.tsv").read_text("utf-8").splitlines()
rows = [line.split("\t") for line in lines]
assert len(rows) == len({r[0] for r in rows}) == 10
starts = "Ba Ce Di Fa Gi Ha Ke Lo Mu Ve".split()
ends = "la ra na ri lo mi li ne no ta".split()
cases = []
for i, (src, question, *_) in enumerate(rows):
    for j, (dst, _, title, fact, other) in enumerate(rows):
        name = starts[(i + 3 * j) % 10] + ends[(i + 4 * j) % 10]
        cases.append((src + "-" + dst, question.format(name=name), title,
                      fact.format(name=name), other.format(name=name)))
assert len({row[1] for row in cases}) == 100
profile = os.environ.get("DIRECTION_PROFILE")
model = [profile, Path(os.environ["MOTHER_EVAL_MODEL_DIR"])] if profile else []
for hidden in (False, True):
    for arg in ("REFERENCE_ADAPTER", "CANDIDATE_ADAPTER"):
        scores = run(Path(os.environ[arg]), model, cases, hidden)
        print(arg, hidden, summarize(scores))
        print("cross", summarize([r for i, r in enumerate(scores) if i % 11]))
        print("same", summarize(scores[::11]))
```

### SHA-256 of the measured files

| File | SHA-256 |
| --- | --- |
| Reference memory_eval | `d978e38dd23e12cbbcc0875e6fc969aca620e9bb13754212fb6136ad804e7075` |
| Candidate memory_eval | `f38564ef0333e7e469bc840e59d92c015f24c6dbec356d3e8fa8fc1eb300ffe3` |
| Reference blind_memory | `75ec298710701b527eb9ab0c531a57b1a2749c20d8f80217a8b1b520698090a8` |
| Candidate blind_memory | `7895286574c0499c5219ea517638166963a3fab2540979ca6b683f86f7ee74b7` |
| Narratives, LF | `dca84cb8a1284d1f8afe6f3f86dfeb5bc50389df00be526d7262d026c0becdb1` |
| Journals, LF | `48aaf4caa811171d475281c76d89ede85669b20b9f1f7d8ebba26c23358aa83a` |
| Lesson directions, LF | `25ccaf1bd55331017376ec64a892ab50a1e0ff65ffb33ae02a2e9a7268742550` |
