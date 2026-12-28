# Checking citations MiniLM already accepts

29 December 2026 · Windows x64 CPU · Local synthetic evaluation

**Keep the audit opt-in.** On 84 fresh questions the audit removed 41 incorrect citations and one correct citation. It failed the independent requirement to preserve every correct citation. Default MiniLM still scores 94/112 (83.93%) on the original evidence benchmark. The 85% target needs 96/112. A check that can only remove citations cannot close that gap.

## Independent check

We froze the adapters, scorer and input hashes before a single run on 12 new synthetic stories in 12 languages. The packet had 72 records, 96 revisions, 48 answerable questions and 36 controls where the correct behaviour was to abstain. We used only aggregate scores. The packet is retired and the project's final holdout remains sealed.

| First pass | MiniLM | With audit |
| --- | ---: | ---: |
| Required sources cited | 42/60 | 41/60 |
| Questions with any correct source | 33/48 | 32/48 |
| Questions with all required sources | 30/48 | 30/48 |
| Mean evidence recall | 65.63% | 64.58% |
| Incorrect citations on answerable questions | 67 | 51 |
| Incorrect citations on controls | 100 | 75 |
| Controls with any incorrect citation | 33/36 | 31/36 |

The two builds found the same candidates. The audit removed the only correct citation on a partially supported question. The number of fully supported questions stayed the same. Mean recall gives each question equal weight. A two-source question with one correct citation earns half credit. The paired 95% interval for the change in mean recall was −3.13 to 0 percentage points, resampling by story.

Of the 36 controls, the audit still cited a source for 15 of 18 missing or mismatched details, all six ambiguous requests, five of six withdrawn-answer cases and five of six denied-answer cases. These are citations of other visible records. The [adapter](../../examples/blind_memory.rs) checked returned IDs and full reads against the active grant and revision. Neither build returned a denied or withdrawn record.

## Development results

The [new questions](../../experiments/multilingual-recall/citation-questions.json) exercise overlaps between people, events and requested details in 12 languages. The first prototype lost eight correct citations. We revised it using development data, including questions that required more than one record. No correct citations were lost in the final development run.

Each arrow shows MiniLM followed by MiniLM with the audit. The correct column gives sources cited out of required sources. Extras count incorrect citations on answerable questions. A control can receive several incorrect citations.

| Set | Questions | Correct in both | Extras | Citations on controls | Controls with citations |
| --- | ---: | ---: | ---: | ---: | ---: |
| New citation questions | 96 | 49/84 | 70 → 52 | 25 → 20 | 12 → 10 of 24 |
| Compact reader questions | 96 | 43/84 | 42 → 26 | 18 → 5 | 9 → 4 of 24 |
| Translated events | 96 | 52/84 | 52 → 32 | 18 → 8 | 9 → 4 of 24 |
| Competing roles | 72 | 51/60 | 49 → 45 | 46 → 35 | 19 → 17 of 24 |
| Two sources | 72 | 42/60 | 42 → 31 | 22 → 20 | 12 → 11 of 24 |
| Passages | 72 | 44/60 | 48 → 40 | 41 → 31 | 16 → 14 of 24 |
| Everyday questions | 120 | 39/80 | 31 → 18 | 9 → 7 | 6 → 5 of 40 |
| Everyday answers hidden | 120 | — | — | 34 → 32 | 34 → 32 of 120 |
| Total | 744 | 320/512 | 334 → 244 | 213 → 158 | 117 → 97 of 304 |

The audit removed 145 of 547 incorrect citations (26.5%). The everyday and hidden-answer runs reuse stories with different access. The combined totals count test coverage. Use the independent result to judge whether the audit generalizes.

## Original benchmark

For the [original evaluation](../memory-evaluation.md) we used 68 development questions and reserved the 44 previously seen questions for regression checks. The ordinary and audited MiniLM runs both scored 67/68 on development and 27/44 on regression. Both achieved 100/112 for retrieval and 94/112 for cited evidence. Both still had four extra citations on answerable queries.

| Profile | Hybrid evidence recall at five | Failed quality checks | Per-case regressions |
| --- | ---: | ---: | ---: |
| No encoder | 91/112 | 256 | 0 |
| Default MiniLM | 94/112 | 306 | 0 |
| MiniLM with audit | 94/112 | 306 | 0 |
| MiniLM with compact reader | 94/112 | 306 | 0 |

All four passed hard checks. Each comparison covered 897 paired observations against the previous corresponding profile. The audit used the previous ordinary MiniLM baseline. All four exited with code 1 under `--require-quality`. That check includes multiple search modes and passes. The separate independent check failed because a correct source was lost.

## Method

The [compact reader](compact-reader.md) examines leads on unanswered questions. This experiment instead checks ordinary citations already accepted for a hybrid question. Enable it with `NativeSearch::new(model_dir).with_citation_audit()`. It needs no additional model. A rejected record keeps its position and gets a `leadOnly` reason. Only the accepted IDs support an answer.

The [audit](../../src/search/attribute/audit.rs) skips recognized compound questions, exact phrases, aliases and verified spans. For eligible short memories it checks the requested attribute, conflicting times of day and explicit participants in certain transfers. For instance, a clock reading in a ticket purchase cannot establish the ticket price. An already accepted sentence in the first five results can also show that a competing citation is less specific if it includes every shared term and at least two more. The window stays fixed across pages. These lexical checks can misread a paraphrase or a question requiring several sources.

The [paired scorer](../../experiments/blind-memory/citation_audit.py) supplies records and questions without answer keys, checks model fingerprints, compares ordered IDs and revisions, and rejects any new citation. Each build makes two passes. The scorer checks repeatability and grades the first pass. One lost correct ID fails the comparison, even if the total number of incorrect citations falls.

## Reproduce on development data

Use [owner-private scratch space](../garden-service.md#build-and-private-paths) outside Git and a fresh output path for each run. Build the examples with `cargo build --release --locked --example blind_memory --example memory_eval`. Use absolute paths to the previous and current adapters, the evaluator, the pinned MiniLM directory and the matching baseline report. To isolate just the flag, use the current adapter for both arms.

```powershell
$runner = 'experiments/blind-memory/citation_audit.py'
foreach ($set in 'citation-cases','reader-cases','translated','roles','sources','passages','everyday','hidden') {
    python -B $runner $before $after $model "$private/$set" "--$set"
}
$env:MOTHER_EVAL_MODEL_DIR = $model
& $evaluator --audit-citations --splits dev --baseline $miniDevBaseline --require-quality --output "$private/audit-dev.json"
```

Use `--splits dev,seen` with its corresponding baseline only for the frozen regression check. The independent runner requires a new packet with precommitted input and key hashes. It records the start before launching either adapter and refuses a second attempt.

## Frozen comparison

| Artifact | SHA-256 |
| --- | --- |
| Previous adapter | `e6dbf64e913924796f6caaaeae52ea52d9f86752bed4f3a58122655c0ef1060b` |
| Candidate adapter | `f062eaec08abd8d5cb9c224fe7ac84b5baf4d08395b50dc0387c932783ab79bc` |
| Candidate evaluator | `0f0662c8e3cf6696ac35550f3405e8a91764923a6b0afdf94a1ad444c1b91d71` |
| Paired scorer | `4d9b6b9c0d60608f0cfec50d15d290adb337fe007f333534d798deaaeeb07dca` |
| Independent inputs | `fb9bdc7a3f4cdc5bc2602bda503f7a11bcec0e241516ef1a9b4d61e0956ba088` |
| Independent key | `92522ba1b2b46ed767231e71b4aa2dd8ee1fd5a543d92b00e2dcab59391d4af0` |
