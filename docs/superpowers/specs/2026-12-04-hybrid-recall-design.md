# Hybrid recall: word ranking, multilingual models, reranking, CPU and GPU

Status: draft for owner approval, 4 December 2026. Nothing here is built.

## Why

The owner wants memories to be easy to reach. Today `mother_search_context` and
`mother_get_context` with a `query` find a record only when the whole query appears
in it as one phrase (`src/garden/compat_search.rs:292`). On a synthetic record
"Kai moved to Lisbon in March and adopted a grey cat", `moved to Lisbon` matches
and `Kai Lisbon`, `lisbon cat` and `Where did Kai move?` return nothing.

Meaning-based search exists but is off unless the owner has placed model files by
hand: the current build has no install command. The supported model,
all-MiniLM-L6-v2, is English-only and its retrieval quality has never been
measured (the evaluation lane is `not_run`).

The recorded no-model baseline (`evals/memory-v1/baseline-no-model.json`) shows the
effect: Recall@5 is 0.43 overall, 0.25 for Chinese and Japanese, 0 for mixed
language. Every natural-language question fails; only short exact keywords pass.

The owner's direction, in their words: the most correct approach regardless of
the current one; multilingual, not one language; the best available models; and
support for machines with and without a GPU. This design follows that, and
revises documented rules where they stand in the way. Those revisions are listed
under "Owner decisions".

## Goals

1. A natural-language question finds the right memory with no model installed,
   when the question and the memory share a language.
2. With a model installed, a question finds the right memory across languages and
   across paraphrases that share no words with the memory.
3. A question about something Mother does not hold still returns nothing, with or
   without a model installed.
4. Mother runs the strongest model the machine can carry: a small multilingual
   model on CPU, a large one plus a reranker where a supported GPU is present.
5. Models are swappable. A newer model replaces an older one on measured results.
6. The owner installs a model with one command and can see which model and
   device are active.
7. Every claim above is measured by `memory_eval`, before and after, on cases
   written before any tuning.

## Non-goals

- Query rewriting or any generative answer model.
- Automatic capture or extraction. Harnesses still choose what to save.
- A stored inverted index or an approximate vector index. Scoring stays exact.
- Changing graph query ranking, "Find a moment", or the browser Garden's search box.
- GPUs that Candle cannot drive. AMD and Intel GPUs on Windows and Linux use the
  CPU path in this version.
- Models of 27B parameters. The current leaderboard top needs about 54 GB of GPU
  memory and is out of reach for a personal machine.

## Anti-goals

These would make the work a failure even if scores rise:

- A download the owner did not start, or memory text leaving the machine.
- Passing the evaluation by editing gold answers, adding keyword or translation
  tables, or tuning on holdout cases.
- A reply that says semantics or reranking were used when they were not.
- Losing exact identifier lookup, widening what a grant can read, or letting
  pending proposals, retracted records or keepsakes into results.
- A default build that needs a GPU, a GPU toolkit or a network to compile or run.
- Search that hangs. A slow or busy model must degrade to the stage below it and
  say so.

## Constraints

- AGENTS.md invariants hold: one redb authority, access rechecked per call,
  derived data disposable, no SQLite, `unsafe_code = "forbid"` in this crate.
- Tool input schemas in `contracts/mcp-tools.json` do not change. Modes keep the
  names `literal`, `hybrid` and `semantic`.
- The default CPU build passes the four required commands and the SQLite
  dependency audit on Linux, macOS and Windows. Ordinary tests use synthetic data
  and no real model.
- Canonical records are never modified by search or indexing.
- The local IPC domain-response deadline is thirty seconds; a search must finish
  well inside it.

## Approaches considered

**Ranking**

1. *All query words must appear, any order.* Rejected: "What is Mira's cat
   called?" fails because the record says "named".
2. *Word ranking alone.* Fixes same-language questions with no model. A throwaway
   simulation on the current cases passed about 17 of 23 retrieval cases against
   10 today. It cannot answer across languages.
3. *A model alone.* Rejected: recall would depend on an optional multi-gigabyte
   download, and embeddings are weak on exact names, codes and identifiers.
4. *Word ranking, a model, and a reranker, fused (chosen).* Each stage is used
   when available and the reply says which ran.

**Inference runtime**

1. *Candle (chosen).* Already in the repository, pure Rust, and its pinned version
   includes the BERT, Qwen3 and Gemma3 architectures the candidate models use. It
   runs on CPU everywhere, on Metal for Apple silicon and on CUDA for NVIDIA.
2. *ONNX Runtime.* Reaches more GPUs (DirectML, CoreML) but ships a native
   runtime library beside the executable and needs every model converted. Kept as
   the fallback if Candle's speed or GPU coverage proves inadequate.

## Design

### 1. Evaluation first

No ranking code changes until this lane exists.

- Grow `evals/memory-v1` into a new version with roughly 60 or more v1 cases:
  more scenarios per language, more no-evidence questions (including ones that
  share a name with a real record), more distractors, and long records where the
  answer sits past the first passage. Keep scenario-level dev and holdout splits.
  Author and review the gold before tuning anything.
- Add a learned-retrieval lane that runs against real verified model assets. It is
  opt-in through an environment variable, is never part of `cargo test --locked`,
  and records the model, revision, profile and device it used.
- Record a baseline for unchanged code on the new suite.
- Report p50 and p95 search latency at 1,000 and 10,000 synthetic records, per
  stage and per device.

### 2. Word ranking (always on)

- **Terms.** Split text on Unicode word boundaries and lowercase with full Unicode
  rules (today's ASCII-only lowercasing is a defect). Runs of Han, Hiragana or
  Katakana become overlapping character pairs, plus single Han characters. Drop a
  small English stop-word list and single Latin letters.
- **Score.** BM25 over title and content, with the title weighted higher.
- **Exact phrase.** A record containing the whole query as a phrase is flagged and
  ranks ahead of every other record, as today. This keeps identifier lookup.
- **Floor.** For a query of two or more distinctive terms, a record must match at
  least two of them, or the exact phrase. A one-term query needs that term.
- **Scope.** `mother_search_context` ranks with it in every mode.
  `mother_get_context` with a `query` uses the same terms and floor as a filter
  only: it keeps its `recent` and `created` orders and keyset cursors, whose
  contract is frozen. Its separate matcher (`src/garden/compat.rs:1691`) is
  replaced by the shared one. Ranked recall is the search tool's job, and the
  docs will say so. Project-name aliases keep working in both.
- **Capture.** `src/capture/submission.rs:303` uses a literal search to find
  records with an exact title and abandons a correction when results were
  omitted. That check keeps exact-title semantics and its existing tests, through
  an exact lookup that does not depend on ranked results.
- **Where.** Scoring runs at query time over the snapshot the search already
  loads, so nothing new can go stale.

### 3. Model profiles

A profile is one supported model: its identifier, pinned revision, file names,
sizes and SHA-256 digests, architecture, vector width, pooling, special tokens
and any required prompt text. Exactly one embedding profile is active at a time.

Today the profile is a compile-time constant (`src/embedding.rs:51`) and stale
vectors are pruned only inside the active scope (`compat_search.rs:729`). This
work makes the active profile a runtime choice stored with the Garden's derived
state. Switching profile discards vectors of every other profile, resets the
cache limits to the new vector width, and lets the background indexer rebuild.

| Tier | Intended for | Leading candidate | Alternatives to measure |
| --- | --- | --- | --- |
| Small | CPU-only machines | `intfloat/multilingual-e5-small` (MIT, BERT, 384 wide) | `microsoft/harrier-oss-v1-270m` (MIT, Gemma3 text, 640 wide), see below |
| Large | Machines with a supported GPU; allowed on CPU | `microsoft/harrier-oss-v1-0.6b` (MIT, Qwen3, 1024 wide) | `Qwen/Qwen3-Embedding-0.6B` (Apache-2.0, Qwen3) |
| Extra large | 16 GB or more of GPU memory | `Qwen/Qwen3-Embedding-8B` (Apache-2.0) | added only if it beats Large on this suite |

- The winner in each tier is chosen on the dev split and confirmed on holdout.
- e5-small leads the Small tier because the existing BERT loader runs it. Candle
  0.9.2's Gemma3 module returns only vocabulary logits (`gemma3.rs:503`), so
  harrier-270m is measured only if a newer Candle release exposes hidden states.
  No modified copy of a Candle model is kept in this crate for it.
- Pinned revisions, file sizes and SHA-256 digests are recorded from the files
  actually downloaded for measurement, when each profile is added.
- The Qwen3 loader is written once and is size-agnostic, so the Large reranker
  and the Extra large tier reuse it.
- Each profile has a parity test against reference vectors produced once by the
  upstream Python implementation: a few short synthetic texts and their vectors,
  stored as a small JSON fixture under `tests/fixtures/`. The test is opt-in with
  real assets. Pooling and prompt handling are reimplemented here, so parity is
  the proof they are right.
- Existing verified all-MiniLM-L6-v2 assets keep working as a legacy profile.
- The fixed 0.35 similarity floor becomes a per-profile floor calibrated on the
  dev split. The reply reports the floor in use.

### 4. Reranker

- After fusion, the top candidates are re-scored against the query by
  `Qwen/Qwen3-Reranker-0.6B` (Apache-2.0), with `BAAI/bge-reranker-v2-m3`
  (Apache-2.0) measured as the alternative.
- It is on by default when a GPU is active. On CPU it is off by default and can
  be enabled by the owner.
- It works to a time budget. It re-scores as many candidates as fit, best first,
  and leaves the rest in fused order. The reply reports how many were re-scored.
- It reorders and may drop candidates below its own calibrated floor. It never
  adds a record the earlier stages did not return.

### 5. Service readiness

Larger models make two existing weaknesses unacceptable, so they are fixed first.

- **One slow search must not stall every harness.** The owner service handles
  each connection inline on its accept loop (`src/service/local.rs:719`), and a
  client that waits two seconds for the owner's proof is told `UNAUTHORIZED`
  (`local.rs:338`). Reads move to a small fixed pool of workers, writes stay
  serialised through the one transaction authority, and a proof timeout is
  reported as the owner being busy, not as a bad credential.
- **Vectors must be cheap to read.** They are stored as JSON and parsed again for
  every record on every search (`compat_search.rs:405`). They move to a compact
  binary form, and the owner service keeps the active profile's vectors in
  memory, keyed by record revision and text digest. The cache limits (today 128
  MiB and 32,000 passages) are restated per profile so 1024-wide vectors fit.

### 6. Devices

- The default build is CPU-only and stays portable.
- GPU support is compiled in by Cargo features on this crate: one for Metal
  (macOS) and one for CUDA (Windows and Linux with the NVIDIA toolkit). The owner
  builds a GPU variant from source with that feature; there is no release
  workflow and this design adds none.
- Metal is built and tested on macOS. CUDA is compile-checked in CI inside an
  NVIDIA development container if that proves workable on hosted runners. No
  hosted runner has an NVIDIA GPU, so running on CUDA is qualified by the owner
  on their own machine with a documented check command, and recorded as such.
- At start the owner service picks the best available device and reports it.
  The owner can force CPU. A GPU that fails to initialise falls back to CPU with
  a stated reason.
- Vectors are a property of the profile, not the device, so an index built on GPU
  is valid on CPU and the reverse.
- Half-precision weights are used on GPU where the model supports it.

### 7. Fusion and stages

In `hybrid` mode, each stage runs when it is available:

1. Word ranking produces a ranked list.
2. If the index is usable, the semantic ranking produces a second list.
3. The lists are combined by reciprocal rank fusion. A record qualifies if it
   passes the word floor or the similarity floor.
4. If the reranker is active, it reorders the top of the fused list.
5. Exact-phrase records are placed first. Ties fall back to `updatedAt`, then `id`.

`literal` uses word ranking only and never loads a model. `semantic` uses the
semantic ranking and the reranker. When a stage is missing, busy or over budget,
the reply names the stage that ran and the reason, as fallback reasons do today.

### 8. Installing and inspecting models

- `mother garden model install <profile>` fetches the pinned files over HTTPS from
  the model host, checks size and SHA-256, stages them and publishes the
  directory in one rename. It can resume an interrupted download.
- `--from <directory>` installs from local files with no network use.
- `mother garden model status` lists installed and verified profiles, the active
  profile, the device, and which tier this machine is suited to.
- `mother garden model use <profile>` selects the active profile.
- The service, search and indexer never download.

### 9. What callers see

- Each tool keeps its existing `recallReason` shape (`recallReason.lexical` in
  search, a bare value in context). An exact phrase still reads `"query phrase"`;
  a word match gains a form listing the matched query words. `search` gains the
  stages that ran, the device, the floors in use and the number of candidates
  re-scored.
- `mother_get_capabilities` reports the active profile, device and reranker state.
- `matchingRecords` will be larger than before for the same query, and page
  cursors issued before an upgrade will be refused as stale.

### 10. Targets

Measured on the expanded suite. These are targets to report against, not gates
to be met by adjusting the gold.

| Lane | Measure | Target |
| --- | --- | --- |
| No model | Recall@5, answerable same-language cases | at least 0.85 |
| No model | No-evidence cases returning nothing | all |
| Any model | No-evidence cases returning nothing | at least 9 in 10 |
| Small model | Recall@5, all answerable cases | at least 0.85 |
| Large model | Recall@5, all answerable cases | at least 0.92 |
| Large model | Recall@5, cross-language and mixed cases | at least 0.85 |
| Large + reranker | MRR@5, all answerable cases | higher than Large alone |
| All | Hard gates (access, retraction, proposals, bounds) | all pass |
| No model | p95 search at 10,000 records | at most 250 ms |
| Model on CPU | p95 search, reranker off | at most 1.5 s |
| Model on GPU | p95 search, reranker on | at most 1.5 s |

Latency targets apply at 10,000 records and 32,000 indexed passages. If the
no-model target is missed, add an in-memory term cache in the owner service keyed
by record revision and text digest. It is not persisted.

The similarity and reranker floors are calibrated so dev no-evidence questions
return nothing. Thresholds cannot make this perfect with a model, which is why
that row is not "all"; final judgement of relevance stays with the harness.

## Owner decisions

Approving this document approves these changes to current rules:

1. **Mother gains a model install command that uses the network.** Today the docs
   say there is no install workflow and that Mother never downloads a model. The
   new rule: only an explicit owner command downloads, only pinned and verified
   files, and no memory content is ever sent.
2. **Default search behaviour changes for every connected harness.** Queries that
   returned nothing will return ranked records.
3. **The two-term floor.** With no model installed, some questions that share one
   word with a memory return nothing, in exchange for honest empty answers.
4. **The evaluation suite grows and gets a real-model lane** before ranking changes.
5. **Cargo features for GPU, and a change to the documented checks.** Clippy with
   `--all-features` cannot build CUDA on CI runners or Metal off macOS. The
   required commands and CI move to the default features plus each platform's
   buildable GPU feature. AGENTS.md is updated to say so.
6. **Bigger footprint.** The Large model and reranker are each over a gigabyte on
   disk and in memory. The Small tier and the no-model path remain for machines
   that cannot spare that.
7. **Downloading candidate models to measure them.** The builder downloads the
   candidate models (several gigabytes in total) to a scratch directory outside
   the repository on the development Mac, and runs the upstream Python tooling
   once per model to produce reference vectors. Nothing is installed into the
   owner's Garden, and only the small fixture files enter Git.
8. **CUDA is qualified by the owner.** Development happens on an Apple M3 Pro, so
   CPU and Metal are tested there. The CUDA build is run and checked by the owner
   on their NVIDIA machine before it is described as working.
9. **The owner service serves reads concurrently.** This changes the documented
   "no worker pool" behaviour to a small fixed pool.

## Order of work

Each step ships on its own and leaves the checks green.

1. Evaluation expansion and the real-model lane. No behaviour change.
2. Word ranking, with its documentation.
3. Service readiness: concurrent reads, the busy-owner error, binary vectors and
   the in-memory vector cache.
4. Runtime model profiles, the install, status and use commands, and the Small
   tier on CPU.
5. The Qwen3 loader and the Large tier on CPU, with parity tests.
6. GPU features, device selection and the changed checks.
7. Fusion and the reranker.
8. Final measurements; updates to `docs/semantic-search.md`,
   `docs/context-retrieval.md`, `docs/memory-evaluation.md`, `docs/setup.md`,
   `docs/garden-service.md`, `docs/validation.md`, AGENTS.md and the changelog.
9. Extra large tier, only if step 8 shows it would help.

## Left to the builder

- BM25 parameters, title weight, stop-word list, the fusion constant, all floors
  and the reranker time budget, chosen on the dev split and checked once on holdout.
- Module layout, the exact shape of new reply fields, and test design.
- The download host allowlist and redirect handling for the install command.
- Whether to move from Candle 0.9.2 to a newer release. A dependency change needs
  a regenerated lock file and the SQLite audit.
- Whether graph vector preparation (`garden index`) needs changes to follow the
  active profile.
- Early spikes, before the steps that depend on them are planned: each candidate
  `tokenizer.json` loads with the `tokenizers` features this crate enables; the
  Qwen3 loader produces upstream-matching vectors; and measured CPU and Metal
  speed of the Large tier.
- The size of the read worker pool and how writes stay serialised.

## Not verified

- Which candidate wins in each tier on this data, and any speed on the owner's
  machines. Leaderboard scores quoted to the owner came from third-party
  write-ups, not the official board.
- Architecture, licence and width for each model come from its public
  `config.json` and model page on 4 December 2026. Download sizes are not yet
  recorded.
- That Candle's Qwen3 module produces upstream-matching embeddings. A reviewer
  read the 0.9.2 sources: Qwen3 returns hidden states and both reranker
  candidates have usable heads, while Gemma3 does not expose hidden states.
  Nothing was run. The spikes above settle it; ONNX Runtime is the fallback.
- CUDA on any machine. It cannot be run in this development environment.
- Whether the owner's live Garden already has a model installed.
- The simulation figure in "Approaches considered" came from a simplified script,
  not from `memory_eval`.
