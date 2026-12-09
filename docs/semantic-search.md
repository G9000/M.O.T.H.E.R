# Local semantic search

M.O.T.H.E.R retrieves selected context; harnesses choose what to remember, interpret results and perform final ranking. Canonical graph/v1 records and immutable receipts live in redb. Optional local vector caches are disposable redb data. Pending proposals never enter canonical recall or indexes. No AnimaOS runtime, remote model provider or automatic transcript ingestion is required.

## Supported surfaces and model availability

V1 MCP `mother_search_context` accepts `hybrid` (default), `semantic` and `literal` modes. `mother_get_context` remains the context/navigation operation. Graph queries expose separate lexical/vector component scores and coverage for the consuming harness to combine; they do not use v1 hybrid ranking.

The current executable has no `model install` or general owner `search` command. It can load already installed, verified pinned local Candle assets. Startup, search and graph preparation never download a model. There is no built-in installation workflow in this release; absent or invalid assets produce an explicit literal fallback instead of a hidden download or provider call.

`MOTHER_MODEL_DIR` selects an absolute model directory. Existing verified all-MiniLM-L6-v2 assets can remain usable; the loader checks the pinned files/profile rather than trusting arbitrary model content. Model absence, corruption or an invalid path setting leaves ordinary context reads/writes and literal search available. The English model's relevance and multilingual quality require their own evaluation.

Selected graph preparation remains an explicit owner command:

```powershell
mother garden index --config "C:\private-data\mother\graph.native.json" --objects "C:\private-data\mother\selected-objects.json"
```

The objects file is a bounded JSON array of typed `{kind,id}` references. Stop the owner service first: this command opens the database directly and requires a direct `garden_redb` credential, not a service config. It checks the selected objects' current graph authority and never downloads assets. Restart the service afterward. See [graph query semantics](garden-queries.md), [native compatibility](garden-compatibility.md#optional-local-search) and [service operation](garden-service.md).

## Results and freshness

Literal search ranks by shared words. A question is split into pieces: words in scripts with spaces (common function words of English, Spanish, French, German and Portuguese dropped, single ASCII letters ignored), two-character groups in Chinese and Japanese (cut at Hiragana and a few common function characters), and three-character groups in Thai, Lao, Myanmar and Khmer. A record qualifies when it contains the whole question as a phrase (ignoring case), matches a registered project name, or matches at least two separate pieces of the question. Neighbouring character groups of one Chinese, Japanese or Thai word that also run on unbroken in the record count as one piece, so a long name alone does not qualify a record. A one-piece question needs that piece; a question that is entirely one such run qualifies a record holding all of it. Literal results are ordered:

1. Records containing the whole question as a phrase.
2. Records matching more of the question's pieces.
3. BM25 score (`bm25-v2`; title words count twice), computed only over records the caller can read.
4. Newest update, then record ID.

Search keeps each record's words in memory, together with the record's text, its lowercased text for the phrase test and its digest; nothing is written to disk. An entry is reused only while the record's revision is unchanged and its stored text is byte-equal to the current text, so a stale entry cannot be used. `mother_get_context` with a `query` uses the same entries when it runs through the owner service. The cache is limited to an estimated 256 MiB, twice the vector cache's budget, because each entry holds two copies of the text. It is dropped all at once when the next record would pass the limit. Ten thousand English records of about 2,000 characters fit without eviction, but far fewer Chinese or Japanese ones, because every pair of characters is a separate word. Records past the budget are still searched, just without the saved words. Word statistics are counted on every search, only for the question's words, from the caller's records alone. The first search after a start reads every record's words: about 1.5 seconds at 10,000 records of 2,000 characters. Later searches at that size take under 250 ms at p95. See [term cache and long-record latency](memory-evaluation.md#term-cache-and-long-record-latency-9-december-2026).

With a usable local index, hybrid search fuses two lists by reciprocal rank (`rrf-v1`):

- The **word list** holds every literal hit in the literal order above.
- The **meaning list** holds every record whose best passage reaches the similarity floor, ordered by similarity, then newest update, then record ID.

Each record scores `1 / (60 + rank)` from each list it is in, with ranks counted from 1, and the scores are added. Records containing the whole question as a phrase still come first; the rest follow by fused score, then newest update, then record ID. A record that both shares words with the question and matches its meaning outranks one found by only one of them, and a strong meaning match is no longer pushed below every weak word match.

The similarity floor (0.35 cosine for the installed model) is a relevance heuristic, not a truth probability or quality guarantee. Semantic mode with a usable index orders by similarity alone; there `lexicalRanking` and `minimumMatchedUnits` are `null`. Literal mode never loads or invokes an encoder. Exact identifiers remain available through hybrid/literal search. Each hit's `recallReason.lexical` is `"query phrase"`, `{"projectName": ...}`, `{"queryWords": [...]}` or `null` for a meaning-only match.

Search metadata reports:

- `stages`: `["words"]` for literal results and every fallback, `["words","meaning"]` for hybrid with semantics, and `["meaning"]` for semantic mode.
- `fusion`: `{"method":"rrf","k":60}` in hybrid with semantics, otherwise `null`.
- `similarityFloor` whenever semantics took part.

Cursors issued before fusion return `CURSOR_STALE`. Remaining limits:

- Fusion only reorders records that one of the lists found. A question with no answer in memory still returns its nearest meaning matches above the floor.
- Phrase matches always come first, even when they answer nothing.

A record found only through a former project name (`{"projectName": ...}`) counts as matching no pieces, so in search it ranks after records that share words with the question. `mother_get_context` labels reasons in a different precedence, so the two tools can give one record different reasons: search reports phrase, then shared words, then project name; context reports phrase, then a different registered project name, then shared words.

Limits of word matching:

- Without a model, one shared word out of several returns nothing. "Kai's passport number" does not find a record that mentions Kai but no passport. The same now holds in Spanish, French, German and Portuguese, whose function words are dropped. The cost: a question that shares only one content word with its answer, plus function words, no longer finds it. "A que horas parte o barco para Tamarão?" does not find the ferry note that names Tamarão.
- Function words are dropped for English, Spanish, French, German and Portuguese only; in other languages they still count as pieces. Words that are also English words or common abbreviations stay searchable in every language (for example `die`, `war`, `son`, `car`, `sin`, `no`). `LA`, `UN`, `EST`, `DES` and `AM` are dropped as function words, so they no longer count as pieces.
- A long word in a spaceless script counts once when the record holds it unbroken: "森下健太の血液型は何型ですか？" no longer returns the violin records on the name 森下健太 alone. A Chinese or Japanese compound of four or more characters also counts once, the same as a name. Spans follow the question's character order, so the same characters split differently in the record count as separate pieces.
- There is no stemming: `move` does not match `moved`.
- Korean words match only with the same particle or ending: `지우는` does not match `지우가`.
- In Japanese, a single shared kanji (for example `泊` in `泊まります`) counts as a matching piece.
- Full-width Latin letters are not folded to ASCII.
- Lowercasing is Unicode lowercasing, not full case folding. A Greek word with a final `Σ` inside a longer uppercase word, the dotted `İ`, and decomposed accents (NFD `é`) do not match their other forms.
- A question in a different language from the memory needs a model.
- Two words of one name in Latin script still pass the floor on their own: "Tomasz Wrenfield's passport number" finds Tomasz's bakery note. Counting capitalized neighbouring words once was measured and rejected, because it lost real answers that share only a name and one other word with the question (see [floor results](memory-evaluation.md#floor-results-9-december-2026)).

`mother_search_context` cursors issued before a ranking change (now `bm25-v2`) return `CURSOR_STALE`; start the search again. `mother_get_context` cursors keep paging under the new matching rules.

With a model loaded, a question that has no answer in memory usually still returns its nearest records: in the [MiniLM evaluation](memory-evaluation.md#word-ranking-results-4-december-2026) hybrid search returned something for 12 of 12 no-evidence questions. Harnesses should read `recallReason` and never treat a returned record as evidence by itself.

Responses report requested/effective mode, whether semantics participated, fallback/partial reason, model/profile and coverage. `semanticUsed: false` must not be described as semantic retrieval. Omitted candidates, unindexed records, partial coverage and zero-token records are distinct outcomes. A prepared vector is not evidence of actual host recall.

Semantic passage previews include byte offsets into the exact `title + "\n" + content` string and explicit truncation. Contextual preview offsets and exact scored embedding offsets remain separate. Fetch the current full record before editing or acting; a vector score or excerpt is navigation, not proof of the claim.

## Background indexing

The running owner service keeps the v1 semantic index current on its own, so coverage no longer depends on clients repeating searches. Earlier, each search embedded at most eight records or 32 passages. One long record could use the whole allowance, and each client kept a separate cache, so coverage crept up by one or two records per search.

- The indexer runs as one low-priority thread in `mother garden service`. It embeds one record at a time, newest first, and releases the model between records so searches can use it. When work is pending it pauses 100 ms between records. When idle it checks every 10 seconds.
- Vectors live in one derived table shared by all clients, `garden_v1_vectors_v3`, keyed by embedding profile and record ID. Each row is binary: the record's revision and text digest, then each passage's byte span and little-endian `f32` values. Each vector is valid only for the exact revision and text digest it was computed from. A vector is published only if the record is unchanged when the write commits. Visibility is still decided per caller by the authorized snapshot; the cache never selects records. The first indexing pass, `--repair` and a reset delete the earlier JSON rows in `garden_v1_vectors_v2`.
- The search service also keeps vectors it has read or written in memory, for the same revision and digest only. A later search reads a row from disk only for a record whose vectors memory lacks, so a damaged row affects only a search that reads it; that search falls back with `cache_unavailable`, and the indexer's prune removes the row. A search with nothing new to publish rechecks the snapshot in a read transaction and opens no write transaction. The memory and the table are each bounded by the profile's limits: 32,000 passages and `32,000 × (dimensions × 4 + 64)` bytes (about 51 MiB at 384 dimensions), with one record's row at most a sixty-fourth of that. Running totals are kept beside the indexing state, so publishing does not rescan every row. `mother_get_capabilities` reports `searchWriteTransactions` in `semanticIndex`.
- Revised records are re-embedded. Vectors for retracted, superseded or deleted records, and for other embedding profiles, are pruned.
- Progress and per-record failures are stored in the database, so a restart resumes where indexing stopped. A failed record is retried when it changes, or after six hours.
- With no verified local model installed, the indexer stays idle and literal search covers every authorized record. Mother never downloads a model or sends memory text anywhere. Set `MOTHER_SEMANTIC_INDEX=off` for the service to disable background indexing.

`mother_get_capabilities` reports `semanticIndex` for the caller's authorized records: eligible, indexed, partially indexed, unembeddable, pending and failed counts, progress, model and profile, model state, whether background indexing is running, and the last run, success and error. Searches still embed up to eight missing records inline when the background indexer hasn't reached them yet.

With the service stopped, the owner can inspect or repair the derived index directly:

```powershell
mother garden semantic-index --db "$env:LOCALAPPDATA\MOTHER\garden.redb"
mother garden semantic-index --db "$env:LOCALAPPDATA\MOTHER\garden.redb" --build
mother garden semantic-index --db "$env:LOCALAPPDATA\MOTHER\garden.redb" --repair
```

`--build` indexes every pending record now with the installed model. `--repair` discards all derived vectors and indexing state, including the older per-client cache, so the service rebuilds them. Canonical records are never modified.

The shared index is bounded by the number of recallable records, at most 32 passages each. Canonical native storage has no legacy 10,000-record lifetime cap; that does not promise bounded v1 snapshot-search latency at every scale.

Before publishing derived data or returning candidates, search rechecks the current canonical snapshot and grant. A changed workspace yields fresh literal fallback; revocation fails closed. Missing/busy models, corrupt caches and unavailable infrastructure report their fallback honestly. Cache capacity does not evict/re-index indefinitely. Writes and full restore do not depend on embeddings; backups exclude rebuildable vectors.

## Verification

Ordinary tests use synthetic records and offline synthetic or missing-model fixtures. Real-model acceptance requires separately supplied verified local assets and an explicit opt-in test; no model was installed merely by building or running ordinary checks. Follow the current test inventory and [qualification report](validation.md) for runnable checks. Historical SQLite model installer, CLI and sidecar instructions are retired.

Storage/protocol tests, synthetic encoder tests, real-model retrieval quality and actual host use are separate evidence. Process interruption does not establish physical power-loss behavior, and a successful selected indexing batch does not establish complete semantic coverage.
