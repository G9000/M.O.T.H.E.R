# Multilingual candidate recall on the development split

E5 retrieved all required sources in the first five results for **57 of 64**
answerable development questions. MiniLM did so for **38 of 64**. This is
an offline comparison of two encoders on synthetic data. The comparison
does not install a model, select the service's default or score the native
hybrid search policy.

## Results

The [first run](dev-results.json) includes every scored dev ID, ranks of
required sources, metrics, input digests and timings. A second process
produced identical per-question rows for both models, including top scores.

| Measure | MiniLM | Multilingual E5 small |
| --- | ---: | ---: |
| Mean Recall@5 | 0.6016 | 0.8984 |
| MRR@5 | 0.4594 | 0.8456 |
| nDCG@5 | 0.4957 | 0.8546 |
| At least one required source | 39/64 | 58/64 |
| All required sources | 38/64 | 57/64 |
| All sources on cross-language searches | 4/18 | 14/18 |
| All sources on mixed-language searches | 4/7 | 7/7 |
| All sources on long-record searches | 3/6 | 5/6 |
| All sources on multi-evidence searches | 2/4 | 3/4 |

Recall rose on 21 questions, stayed level on 42 and fell on one.
The required source for `velo-literal` moved from rank 2 to 6. E5 missed
at least one source on seven questions. Their missing sources ranked
6, 6, 7, 8, 10, 12 and 32. The cutoff stayed at five.

### Candidate coverage at 20 (MOT-45)

The saved `requiredRanks` arrays show how much a reranker could recover
from a fixed pool of 20. For each question, divide the count of required
ranks at or below 20 by the number of required ranks, then average over
the 64 questions. Every question has at most two required sources, so a
perfect ordering could put every available source into the first five.

| Development diagnostic | MiniLM | Multilingual E5 small |
| --- | ---: | ---: |
| Mean fraction of required sources in top 20 | 0.7891 | 0.9844 |
| Maximum additional mean Recall@5 | +0.1875 | +0.0859 |
| Questions with every required source in top 20 | 50/64 | 63/64 |
| Cross-language questions with every source in top 20 | 9/18 | 17/18 |
| Required source occurrences at ranks 1–5 | 41/68 | 61/68 |
| Additional occurrences at ranks 6–20 | 13/68 | 6/68 |
| Occurrences below rank 20 | 14/68 | 1/68 |

For E5, six of seven incomplete questions have all their sources within
20. The remaining cross-language source at rank 32 is unreachable with
that pool. These upper bounds come from the original rankings. The
[separate fixed reranking comparison](fusion.md) used the same questions
and retained the scored cutoff of five.

### Cost

Two optimized Windows CPU runs on an AMD Ryzen 9 9900X, Rust 1.93.0,
Candle 0.9.2, four Rayon workers. Each process ran MiniLM then E5, dropping
each model before loading the next. A pair of numbers gives run 1 and run 2.

| Measure | MiniLM | Multilingual E5 small |
| --- | ---: | ---: |
| Three model assets | 87.1 MiB | 465.1 MiB |
| Verification and load | 144 / 84 ms | 1,311 / 970 ms |
| Encode 79 records | 13.049 / 10.111 s | 19.737 / 17.208 s |
| Query and rank p50 | 8.843 / 6.246 ms | 14.765 / 19.106 ms |
| Query and rank p95 | 15.032 / 10.688 ms | 19.217 / 33.115 ms |

Peak working set sampled for the whole process was about 1.13 GiB on both
runs. These small samples include contention from other work. Query time
includes tokenization, embedding and ranking an in-memory index. Service
traffic, disk cache operations and evidence checks were outside the timed path.

## Scope and method

- The shared [Memory v3 fixture](../../evals/memory-v3) stores splits together.
  The runner selects `dev` before validation and executes only answerable
  `quality` searches. All 64 use the synthetic owner with no filters.
  It executes no seen or holdout question. The 79 current active records
  from the complete corpus remain eligible as distractors. Historical
  revisions and the retracted record are excluded.
- Both models use the same full question and the same `title + "\n" + content`
  text. The [probe wrapper](e5.rs) delegates to the two pinned loaders in
  [the encoder](../../src/embedding.rs). Each tokenizer produces its own
  token spans. The planner uses 192-token windows with 32-token overlap,
  short sentences up to 96 tokens and adjacent pairs up to 192, with at
  most 32 distinct passages per record. Both runs produced 588 passages
  per model and zero records with incomplete window coverage.
- Both use unpadded CPU float32 BERT, mean pooling and L2 normalization
  in 384 dimensions. MiniLM uses its existing inputs. E5 uses `query: `
  and `passage: ` in all languages, as specified by the
  [publisher](https://huggingface.co/intfloat/multilingual-e5-small/blob/614241f622f53c4eeff9890bdc4f31cfecc418b3/README.md).
  E5 wraps each original span in its own special tokens and prepends
  the tokenized passage prefix. The probe checks this against full-string
  tokenization and original offsets on short multilingual samples. A window starting inside
  a word can differ from retokenizing a substring in isolation.
- The [ranker](probe.rs) receives only the document vectors, their keys,
  fixture update order and the question vector. It takes each record's
  highest cosine similarity, breaking ties by newest revision. Only then
  does the [unchanged scorer](../../examples/memory_eval/metrics.rs)
  compare those results with judgments. Recall is the per-question
  fraction of required sources retrieved, averaged over questions.

This compares raw semantic ranking. It skips similarity floors, identifier
rules, query rewriting, lexical fusion, evidence screening and abstention.
E5's highest similarity per query ranged from 0.770 to 0.926 here. Reusing
MiniLM thresholds would need independent calibration. The experiment does
not test unsupported questions, access enforcement, installed service behavior,
answer accuracy or generalization. The small development set includes related
questions about the same scenarios. Before any rollout, check per-question
regressions, evidence precision and abstention under the complete search policy,
then compare a fixed candidate on independent data. Equal dimensions do not
make the caches compatible. A different model and prompt policy would need a
distinct embedding profile and an index rebuild.

## Reproduction

Run from the current repository root with PowerShell 7 on Windows,
the Rust toolchain and a populated locked Cargo cache. The original probe
extended the MiniLM implementation at
`74c1eda7a1692a2dc173ec38c5df14370c22b96c` with a separate E5 loader.
The current wrapper uses the opt-in E5 loader from the checkout alongside
MiniLM. Both paths reproduced all 64 recorded rows per model, including
the top scores. The original report retains the first run's timings.

The [build script](build.ps1) places the wrapper beside the private encoder
helpers in an ignored scratch copy. It compiles against locked release
dependencies and runs the probe and encoder unit tests. Generated files
stay under `target/`. Supply absolute model paths to the executable.

```powershell
./experiments/multilingual-recall/build.ps1
```

If the assets are absent, this optional network step downloads the three
public files per model under ignored scratch space. Remove a model from
`$pins` if you already have its files. The probe itself performs no downloads.

```powershell
$pins = @{
    minilm = 'sentence-transformers/all-MiniLM-L6-v2/resolve/1110a243fdf4706b3f48f1d95db1a4f5529b4d41'
    e5     = 'intfloat/multilingual-e5-small/resolve/614241f622f53c4eeff9890bdc4f31cfecc418b3'
}
foreach ($key in $pins.Keys) {
    $dir = "target/multilingual-recall/$key"
    New-Item -ItemType Directory -Path $dir -ErrorAction Stop | Out-Null
    foreach ($file in 'config.json', 'tokenizer.json', 'model.safetensors') {
        curl.exe -fsSL --proto '=https' --max-filesize 470641600 --max-time 450 -o "$dir/$file" "https://huggingface.co/$($pins[$key])/$file"
        if ($LASTEXITCODE -ne 0) { throw "Download failed for $key/$file" }
    }
}
```

The [MiniLM and E5 pins](../../src/embedding.rs) bind exact
file sizes and SHA-256 digests. The
[E5 revision metadata](https://huggingface.co/api/models/intfloat/multilingual-e5-small/revision/614241f622f53c4eeff9890bdc4f31cfecc418b3?blobs=true)
supplies LFS hashes for weights and tokenizer. The downloaded config matched
the published Git blob ID `60a2a84020f1d74cc53ea9e8c4e91cf4af6c2b68`.
The loader parses only verified bytes in memory. A same-length corrupt E5
config caused a nonzero exit and no report. No downloaded code or pickle is used.

Use these scratch paths or substitute the paths of your existing verified
model directories. The executable takes two positional arguments. The
separate native evaluator's environment variable does not configure this probe.

```powershell
$env:RAYON_NUM_THREADS = '4'
$mini = (Resolve-Path target/multilingual-recall/minilm).Path
$e5 = (Resolve-Path target/multilingual-recall/e5).Path
$report = & ./target/multilingual-recall/probe.exe $mini $e5
if ($LASTEXITCODE -ne 0) { throw 'Incomplete comparison' }
$report | Out-File -Encoding utf8 -NoClobber target/multilingual-recall/comparison.json
```
