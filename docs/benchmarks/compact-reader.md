# A single multilingual reader on fixed MiniLM results

29 December 2026 · Windows x64 CPU · Local synthetic evaluation

**Keep the compact reader experimental.** Original MiniLM evidence recall stayed at 94/112 (83.93%) with the reader enabled. The target is 96 correct answers. The default encoder, search settings and installed software are unchanged.

## Development results

The [new questions](../../experiments/multilingual-recall/reader-questions.json) cover 12 source languages. The first compact prototype scored highly even when a passage described the right person doing a different activity. On the 120 hidden-answer controls it raised the number of false answers from 34 to 50. After adding sentence checks and a higher confidence threshold, that count returned to 34.

Every row below used identical ordered candidates and revisions on both passes. Each translated question has one required source. The two citation columns count only correct sources. In the last column the counts are the same in both arms.

| Development set | Translated sources found | Cited by MiniLM | Cited with compact reader | Controls with false evidence |
| --- | ---: | ---: | ---: | ---: |
| New reader questions | 18/36 | 4 | 6 | 9/24 |
| Translated events | 28/36 | 9 | 11 | 9/24 |
| Everyday questions | 25/40 | 4 | 6 | 6/40 |
| Competing roles | 11/12 | 5 | 5 | 19/24 |
| Passages | 6/12 | 3 | 3 | 16/24 |
| Two sources | 10/12 | 2 | 2 | 12/24 |
| Everyday answers hidden | — | — | — | 34/120 |
| Total | 98/148 | 27 | 33 | 105/280 |

Across 648 questions, correct citations rose from 271 to 277 of 428 required sources. The six added sentences contained the reference answers. Five extracted spans matched exactly and one included extra words. Neither arm fixed the existing 264 extra citations on answerable questions or the 188 incorrect citations on controls. The hidden and everyday sets deliberately reuse stories. These pooled counts describe development coverage and cannot estimate generalization.

On the translated events set, the first-pass 95th percentile for search was 21 ms with MiniLM and 115 ms with the compact reader after the other evaluations finished. Median latency was 15.9 ms and 18.9 ms respectively. During concurrent checks, p95 was 24 ms and 278 ms on the same inputs and binaries. Both runs produced the same scores. The [earlier two-model run](translated-events.md) on identical inputs reached 19/36 citations and 2,241 ms. It could add candidates and found 31/36 sources. The compact reader kept the original 28/36. The earlier timing comes from a separate run. Local concurrent work can affect latency. These timings exclude index setup and the explicit model verification performed before the adapter starts querying.

## One-use independent check

We froze the binaries and runner before scoring a separate synthetic packet of 12 stories, 48 records, 60 revisions and 72 questions. Only aggregate outcomes informed this report. The packet is retired. The project's final holdout remains sealed.

| First-pass metric | MiniLM | MiniLM with compact reader |
| --- | ---: | ---: |
| Correct sources across 48 answerable questions | 32/60 | 33/60 |
| Mean evidence recall across those questions | 46.88% | 48.96% |
| Translated sources retrieved | 10/24 | 10/24 |
| Translated sources cited correctly | 1/24 | 2/24 |
| Extra citations on answerable questions | 18 | 18 |
| Controls with false evidence | 10/24 | 10/24 |
| Query p95 | 40 ms | 135 ms |

The one additional citation matched the expected text exactly. The 95% story-bootstrap interval for the improvement in mean evidence recall was 0 to 6.25 percentage points. This small sample remains compatible with no improvement. Both builds missed 14 translated sources in the first five results. Neither the compact reader nor a different answer threshold can recover a missing candidate. The compact reader also skips questions already marked supported, so it leaves existing false citations in place.

The denied and withdrawn controls scored whether the system cited **any** record where it should abstain. The adapter checked every returned ID, revision and full read against the active grant. It detected no disclosure of a denied or withdrawn record.

## Original benchmark

For the [original regression check](../memory-evaluation.md), 68 development questions and 44 previously seen questions stayed separate. The compact and ordinary MiniLM configurations each supported 67/68 development and 27/44 regression questions. We used only the aggregate regression results. Both returned a required candidate in the first five on 100/112 questions.

| Local profile | Hybrid evidence recall at five | Failed quality checks | Per-case regressions |
| --- | ---: | ---: | ---: |
| No encoder | 91/112 | 256 | 0 |
| Default MiniLM | 94/112 | 306 | 0 |
| MiniLM and compact reader | 94/112 | 306 | 0 |
| MiniLM and two-model reader | 95/112 | 306 | 0 |
| Multilingual E5 and two-model reader | 96/112 | 202 | 0 |

All five passed the hard checks. Each comparison covered 897 paired observations. The compact profile used the previous MiniLM baseline. Each other profile used its corresponding previous baseline. All five exited with code 1 under `--require-quality`. The failed checks cover multiple modes and passes. E5 with the larger reader reaches the requested recall threshold, but it uses a different encoder and still fails the full quality requirement.

## What the compact reader checks

The [single extractive model](https://huggingface.co/deepset/xlm-roberta-base-squad2-distilled/tree/c1bbfe57bc3335c37960a48c5628ba26d7e9e3b7) uses 1.11 GB of weights. The [two-model reader](translated-events.md) uses 3.43 GB. These numbers describe model files on disk. The encoder, tokenizers, temporary buffers and runtime memory are separate.

The `multilingual-compact-v1` experiment runs after ordinary hybrid question ranking, only when the existing checks found no support. It examines at most five authorized hits and ten eligible fields. It cannot add leads, reorder results or alter stored records. Each field gets at most one CPU model pass, capped at 256 input tokens and a 32-token answer. Missing or invalid files leave the ordinary verdict intact.

The [sentence checks](../../src/search/reader/grounding.rs) require the recognized topics and time qualifiers together. They reject competing named actors. A spelling in parentheses can identify an actor only when the name reading agrees and the cited sentence uses the supplied local spelling. Without a recognized name the checker requires two distinct topics. Unknown terms and ambiguous wording remain limitations.

The model compares the best passage span with its own no-answer score. A margin of 3 can block another citation as ambiguous. Support requires a unique span with a margin of at least 13. These are logit differences chosen on development data. They have no probability interpretation. The ordinary eligibility, attribution, speaker, uncertainty and withdrawal checks still apply. The response refers to the original sentence and answer by UTF-8 byte offsets.

## How to run the development comparison

Use [owner-private scratch space](../garden-service.md#build-and-private-paths) outside Git. Supply the exact `config.json`, `tokenizer.json` and `model.safetensors` from the linked revision in one directory. The [asset checks](../../src/search/reader/models.rs) verify sizes and SHA-256 before loading. Tests and search never download these files.

Build the two examples with `cargo build --release --locked --example blind_memory --example memory_eval`. Use absolute paths for the previous and current release adapters, the pinned MiniLM directory, the compact reader and fresh output directories. Using the same current adapter twice isolates the opt-in switch.

```powershell
$runner = 'experiments/blind-memory/fixed_candidates.py'
foreach ($set in 'reader-cases','translated','roles','passages','sources','everyday','hidden') {
    python -B $runner $before $after $model "$private/$set" --reader $compact "--$set"
}
$env:MOTHER_EVAL_MODEL_DIR = $model
$env:MOTHER_EVAL_COMPACT_READER_DIR = $compact
& $evaluator --compact-reader --splits dev,seen --baseline $miniBaseline --require-quality --output "$private/compact.json"
```

The [paired scorer](../../experiments/blind-memory/fixed_candidates.py) checks the encoder fingerprint, ordered IDs and current authorized revisions for every question on both passes. Only unlabelled records and questions reach the adapter. It scores the first pass and verifies the second. A new citation must identify a correct record and a sentence containing the reference answer. The extracted span must overlap the reference. The report also counts exact span matches separately. A lost result, new false citation or incorrect span fails the paired check.

The two comparison commands have different gates. The [original evaluation](../memory-evaluation.md) additionally requires the project's full quality targets when run with `--require-quality`. The compact evaluator accepts only `dev` or `dev,seen`. The independent packet is retired after its first attempt.

## Frozen comparison

The comparison used local release builds. SHA-256 values identify the artifacts used for this run.

| Artifact | SHA-256 |
| --- | --- |
| Previous adapter | `b0852c5386d7c88be521cbaf814a10c59bd0e9ea8697a4f591d2f82456c6e4c6` |
| Candidate adapter | `e6dbf64e913924796f6caaaeae52ea52d9f86752bed4f3a58122655c0ef1060b` |
| Candidate evaluator | `b78ef34f2f479be33750c314883c42eebdd1afddba05a3cb03b1d92b35ecc00d` |
| Paired scorer | `f0c652ba5a39a6ade748130149001aa0d40976d814ac913e55d004b77a9b55f9` |
| Independent inputs | `a4c78c14da6a08284b7e84339e70ae73882587db6ffbbe6c76c50e46117e8fa3` |
| Independent key | `fa21a4baa9da887326b827ce4c59ab99476c0eac6c64a88ecc69d62f59037a68` |
