# Checking the passage before citing a memory

28 December 2026 · Windows x64 · Local CPU · Synthetic data

MiniLM remains the default. The [previous release build](competing-evidence.md) is the baseline. Both builds used the same five-result limit, model files, grants, correction history and scorer. The [project evaluation rules](../memory-recall-project.md#evaluation-rules--mot-43) reserve 44 questions for regression checks. Only development data informed the implementation. The final holdout stayed sealed.

## What changed

A local rule-based verifier now checks selected questions before a matching record can support an answer. It uses the original text after removing source credits and trailing details. It requires no extra model, network call or change to the store.

- For a recognised pattern, a direct colour statement needs the named owner, correct item, tense and colour together. The unit tests cross nine question languages with nine source languages.
- A direct payment needs the payer, the purchase and an amount in one affirmative sentence. The checks target wrong payers, unrelated quantities and incidental times. Conflicting direct answers remain leads.
- The [passage checks](../../src/search/attribute/verifier.rs) can withhold ordinary matches when the claimed detail belongs to an unrelated sentence. They can accept a reference to the immediately preceding subject. They preserve the original byte range for direct claims.
- The rules cover a subset of languages and sentence forms. An unfamiliar expression, an indirect answer, a long journal or a multi-part request may still need the existing search and reading paths. The checks do not establish that every selected source is correct.

## Original benchmark

The first hybrid pass still returns **94/112 (83.93%)** with all the required evidence under MiniLM. The target of at least 85% needs 96. The first five candidates include the right records for 100/112. The 68 development questions account for 67 complete answers, the 44 regression questions for 27. Fixing the single remaining development miss alone would reach only 95/112.

| Configuration | Candidates before → after | Complete evidence before → after | Strict failures |
| --- | ---: | ---: | ---: |
| MiniLM | 100 → 100 | 94 → 94 | 306 |
| No model | 92 → 92 | 91 → 91 | 256 |
| E5 with local reader | 110 → 110 | 96 → 96 | 202 |

MiniLM returned 97 relevant IDs out of 101 selected on the 108 quality questions. Four contract checks count towards the 112. Both builds selected zero evidence on the 21 unanswerable questions. On the quality questions, 96 had at least one relevant candidate and 90 retained a relevant ID. Four pages mixed correct and unrelated IDs. Candidate MRR@5 was 0.8750, candidate nDCG@5 was 0.8797 and evidence MRR@5 was 0.8348 before and after. Median / p95 query times were 66.4 / 119.2 ms before and 34.5 / 119.3 ms after. These runs had different concurrent workloads, so the times do not establish a speed improvement.

Each configuration passed all hard checks with zero regressions in 897 paired observations. All three exited with status 1 under `--require-quality`. The last column counts failed checks across modes and passes, including repeated failures for the same question.

Five earlier versions lost a previously supported answer in both the MiniLM and no-model regression runs. We rejected all five. Development checks also exposed a compound question that needed two sources and a winner statement that had been treated as a negation. The retained version limits sentence checks to weak matches, respects separate sources for compound requests and distinguishes “won” from “won’t”.

## Development with MiniLM

The new [passage set](../../experiments/multilingual-recall/passage-questions.json) spans 12 synthetic stories in ten languages. Each story includes two corrected sources, a related distraction and withdrawn or inaccessible copies. Each of the 48 answerable questions needs one or two sources. The other 24 ask about unavailable information.

| Development set | Complete answers | Extra IDs on answerable questions | Unsupported answers | IDs on unsupported answers |
| --- | ---: | ---: | ---: | ---: |
| New passages | 31 → 32 of 48 | 48 → 48 | 19 → 16 of 24 | 48 → 41 |
| Competing people and events | 39 → 39 of 48 | 49 → 49 | 19 → 19 of 24 | 46 → 46 |
| Two-source stories | 31 → 31 of 48 | 42 → 42 | 13 → 12 of 24 | 23 → 22 |
| Everyday questions | 39 → 39 of 80 | 31 → 31 | 6 → 6 of 40 | 9 → 9 |
| Everyday answers hidden | — | — | 34 → 34 of 120 | 34 → 34 |

A complete answer contains all required sources. It can also include a wrong citation. Evidence recall gives each question partial credit for the fraction of required sources present. On the new set it rose from 67.71% to 68.75%. Citation precision on answerable questions went from 42/90 to 43/91. The paired 95% interval for the recall change spans 0 to +3.13 percentage points. For unsupported answers it spans −25 to 0 points. Both include zero.

The five language exercises improved from **188/204 to 189/204**. The contrasts set rose from 31 to 32 of 40. Development stayed at 30/36, narratives at 40/40, journals at 39/40 and routines at 48/48. No previously supported answer was lost and no correct rank fell. There were no extra IDs in these five exercises or in their hidden-answer controls. These exercises and the development stories above inform the implementation and cannot estimate accuracy on unseen questions.

## Independent comparison

A separate author prepared 12 fictional stories in 12 languages without access to the implementation, earlier trials or original evaluation data. The packet has 48 records, nine corrections and four passages beyond 3,000 UTF-8 bytes. It includes 24 same-language, 12 translated and 12 two-source questions plus 24 controls. The author supplied the digests before comparison. The separation is procedural on a shared Windows account.

Both builds use the same pinned MiniLM files, two passes and the first five results. The scorer checks access, current versions and agreement across passes. We compare recall, completeness, precision, incorrect citations, rank, latency, indexing time and store size. The targets remain 90% candidate recall, 85% evidence recall, zero unsupported answers and no individual regressions. We inspected only the aggregate report and retired this packet after one comparison. The final holdout is separate.

| MiniLM on independent stories | Before | Verifier |
| --- | ---: | ---: |
| Candidate Recall@5 | 85.42% | 85.42% |
| All required candidates | 41/48 | 41/48 |
| Evidence Recall@5 | 65.63% | 65.63% |
| All required evidence | 30/48 | 30/48 |
| Same-language evidence recall | 87.50% | 87.50% |
| Translated evidence recall | 0/12 | 0/12 |
| Two-source evidence recall | 87.50% | 87.50% |
| Long-record evidence recall | 70.00% | 70.00% |
| Relevant IDs on answerable questions | 42/59 | 42/59 |
| Controls with unsupported evidence | 21/24 | 21/24 |
| IDs on controls | 31 | 31 |
| Median / p95 per query | 23.6 / 35.5 ms | 23.9 / 33.4 ms |
| Indexing | 12.49 s | 11.75 s |
| Store bytes | 1,118,208 | 1,118,208 |

Seven questions lacked required candidates. Eleven more had the candidates but lacked complete evidence. Both builds returned an empty selection for 12 answerable questions. Fifteen had no correct citation at all. Fourteen pages mixed correct and irrelevant IDs. Precision was 71.19%. Candidate MRR / nDCG were 0.7361 / 0.7669 and evidence MRR / nDCG were 0.6354 / 0.6249.

Both builds cited visible distractors for 11/12 missing details, 4/4 ambiguous subjects, 3/4 withdrawals and 3/4 denied answers. The scorer verified that results respected access and revision checks. The problem here is treating a visible record as proof of something it does not say.

No question regressed. Paired changes and their 95% story bootstrap intervals were zero for both recall measures, complete evidence and false support. This measures the difference on these stories. It gives no assurance that a new story will be answered correctly.

**The new checks did not improve independent recall or abstention.** The development gains support keeping the narrow fixes, but MiniLM has not qualified. This is a local synthetic evaluation. Live host behavior and personal memory accuracy remain unmeasured.

The next experiment should measure where translated questions lose their sources on fresh development stories. Record candidate rank before screening and the reason each citation survives or fails. Compare a multilingual semantic reader that can abstain against the current rules, using the same MiniLM candidates first. Test candidate retrieval separately. Use a fresh independent set for any subsequent comparison.

## Frozen artifacts

| Artifact | SHA-256 |
| --- | --- |
| Baseline search adapter | `7d04d738d765c169e335e6d159233c4ee00fc292063cce18ab99ab686118ef4e` |
| Candidate search adapter | `e885e871fa94bd014a686c58745b66fedfe1021ea7d38318552b04126a413e03` |
| Baseline memory evaluator | `cf1a5e3bba640e6c90250fc81a3f88046a91298750b412db322ea80eb2834ff3` |
| Candidate memory evaluator | `51b6d2e6fc6d5ddf12976d4f4deed1051885461eee4207254d0408bce0f44b75` |
| New development questions | `0cd5dc9768fa27e08aac00919864933473310a7cc63edd077ef88a8f5c4d8e06` |
| Independent inputs | `5161052683f07a50c05045f542c736b104b2299b81e8f32d7da264dd5f50b2b2` |
| Independent key | `2a1ed800717c7170828a128083743404b66e42f921ae04b6a41caae48ac0ab06` |
| Runner | `7cc4457e87e3c928e2c464c5a5507907a4ea345d843a477e22f5d8e824ce0b13` |
| Scorer | `1e909124f826267a96ff18f728b0c141ed07adc735ee6e1c85e8d5ff8329e708` |

## Development reproduction

Use separate [private scratch directories](../garden-service.md#build-and-private-paths) outside Git. Preserve the release versions of `blind_memory` from both builds in `$before` and `$after`. Set `$model` to the pinned MiniLM directory and `$private` to a new private directory.

```powershell
$compare = 'experiments/blind-memory/compare_search.py'
python -B $compare $before $after $model "$private/passages" --passages
python -B $compare $before $after $model "$private/roles" --roles
python -B $compare $before $after $model "$private/sources" --sources
python -B $compare $before $after $model "$private/everyday"
python -B $compare $before $after $model "$private/hidden" --hide-answers
foreach ($set in 'development','contrasts','narratives','journals','routines') {
    python -B experiments/multilingual-recall/verify_readings.py --set $set --model mini --model-dir $model $before $after
}
```

The [comparison runner](../../experiments/blind-memory/compare_search.py) separates labels from input and records file digests. The [scorer](../../experiments/blind-memory/qualify.py) checks current versions, access and repeatability and resamples paired stories 10,000 times. For the original benchmark use [memory v3](../memory-evaluation.md), `--splits dev,seen`, matching `--baseline` reports, new output files and `--require-quality`. No private packet is needed for development.
