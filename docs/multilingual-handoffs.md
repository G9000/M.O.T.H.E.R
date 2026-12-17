# Multilingual search for memories and handoffs

16 December 2026 · Windows x64 · Synthetic records

The [journal comparison](benchmarks/narrative-recall.md) checks dates,
times and activity locations. The [earlier follow-up](benchmarks/cross-script-recall.md)
covers name readings and recurring activities. The measurements below
describe the original handoff and reader experiment.

**Keep the reader off by default.** In the [measured comparison](benchmarks/multilingual-handoffs.md),
adding it to E5 raised the number of cross-language questions with a
supporting source from 10 to 14 out of 30. The target is 24. A separate
test still confused a discussion about sending a report with a completed
delivery. Completed steps are searchable even with the reader disabled.

Ask in the language you use. Keep project names and ticket numbers as written.
For example, if the completed step says “Die Berichte für Aster-18 wurden im
Ordner Grün archiviert”, you can ask “Where did we archive the Aster-18
reports?” A match on Aster-18 can find the handoff. Before answering, open
the source and check that the report, location and action all agree.

## Where to look

| What you want | Garden | `mother_query` |
| --- | --- | --- |
| Personal stories | Memories | Default or `kind: "memory"` |
| Progress on a project | Working memory | `kind: "checkpoint"` |
| A decision | Working memory | `kind: "decision"` |

The Garden filter selects a space. An MCP kind selects one record type.
The usual access, status, date, tag and relationship filters still apply.
Search reads the current authorized revision. No stored text is translated
or rewritten. See [local search](semantic-search.md) for mode and model settings.

- Hybrid search can find a complete name in a handoff, even when the words
  around it use a different script. It uses [Unicode case folding](https://github.com/unicode-org/icu4x/blob/main/components/casemap/src/casemapper.rs)
  and canonical normalization, preserves accents and checks the entire
  identifier. For example, `Fjord-17` and `Fjord-170` remain distinct.
  Dotted initials can match the same sequence written without dots.
- A completed step can also qualify on its own by matching at least two
  independent lexical units. Two different steps cannot contribute half
  a match each. A capitalized common word elsewhere in the question does
  not turn off this check. The input to semantic indexing now appends
  completed steps to the title and summary. Old checkpoint vectors with
  a different text digest become ineligible and can be rebuilt locally.
- Future plans and open questions stay out of these new matches. Open
  the full checkpoint to review what remains. A keepsake stays in its
  selected space. A personal story about work can stay in Memories.
- Check `search.answerEvidence.ids` before answering. A record with
  `leadOnly` is worth opening. A shared project, a heading and a high
  similarity score can all be misleading. If necessary, retry with the
  original wording. When a detail remains unclear, say what is missing.

A result can show the summary in `excerpt` and the matched field in
`passage`. The latter identifies `content` or a zero-based
`completedIndex` in `completed`. Offsets are half-open UTF-8 byte ranges
in that original field, even when the displayed excerpt is shortened.
For a verified extract, `recallReason.corroboration` also contains
`answerStartByte` and `answerEndByte` inside the cited sentence.
Read the same revision using `mother_get_record` to check the full
sentence, speaker and context before quoting it. Never use offsets
from a previous revision or index a JavaScript string by byte number.

## Experimental local reader

**Off by default.** MiniLM remains the default encoder. This experiment
adds a separate CPU reader to hybrid questions. It can check leads across
languages without a new vocabulary entry for each subject. It runs after
the existing screen and leaves already supported results alone. It also
leaves literal searches, semantic-only searches and direct ID lookups alone.

1. Within the authorized results, inspect up to five ranked records.
   If there are fewer than five, a whole name in the story can supply
   additional leads. Only active source or owner-statement memories and
   active checkpoint content or completed steps can supply a new extract.
   The reader inspects at most ten eligible fields. It omits headings,
   structured envelopes, pending steps and questions. Fields over 2,048
   UTF-8 bytes and queries over 512 bytes bypass this path.
2. [Qwen3 Reranker](https://huggingface.co/Qwen/Qwen3-Reranker-0.6B)
   scores the original question and passage using a fixed instruction.
   Only the difference between the yes and no logits is used. The minimum
   is 8, or 5 when the existing translation check finds two cues and the
   passage repeats a heading token. This second route uses the existing
   limited vocabulary. The other route works without it. Neither score
   is a probability. Inside those five positions, the ranker can reorder
   completed steps with the same project name. It compares purely semantic
   checkpoint leads separately. Each record gets at most one position,
   even if it contains several relevant steps. A stronger summary keeps
   its existing position. A suggested `recallReason.readerStep` can
   point to a useful completed field while the record remains a lead.
3. [XLM-R large](https://huggingface.co/deepset/xlm-roberta-large-squad2)
   must locate a nonempty answer of at most 32 tokens in the original
   field. Start and end logits together must beat the no-answer score by
   at least 3. The untruncated pair has to fit 256 reader tokens and the
   complete ranking prompt has to fit 384 tokens.
4. The reader hides the proposed answer in a temporary copy. If a different
   intact answer still beats the no-answer score, it hides that alternative
   in a second copy. The original answer must survive at the same original
   bytes and pass both checks alone. The alternative alone must fail the
   ranking threshold. Modified text is never returned as evidence.
5. Use [Unicode sentence boundaries](https://www.unicode.org/reports/tr29/)
   to locate the cited sentence. The original name, speaker and qualification
   checks still apply. A multi-sentence completed step stays available for
   review as a whole. Two qualifying extracts cause abstention. After
   inference the service rechecks visibility and revision state. When
   the workspace changed, it reruns the ordinary fallback on current data.

When the reader runs, `search.reader` reports its profile, field count
and outcome. The profile is `multilingual-extractive-v1`. Treat
`unavailable`, `limit`, `ambiguous`, `abstained` and `no_candidates`
as no new support. A result marked `already_supported` came from earlier
checks. The reader cannot verify an assistant's interpretation of a passage.

### Reproducing the experiment

Use an [owner-private directory](garden-service.md#build-and-private-paths)
outside the checkout. These six files total 3,451,727,633 bytes. See the
[asset checks](../src/search/reader/models.rs) for each file size and SHA-256.
Model weights stay outside Git. The service has no download path.

| Relative path | Pinned source |
| --- | --- |
| `large/config.json`, `large/model.safetensors` | [deepset, XLM-RoBERTa large SQuAD2](https://huggingface.co/deepset/xlm-roberta-large-squad2/tree/dafe59921a75cdffc06ed3ad6e45c581b22b85cc) · [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| `large/tokenizer.json` | [Facebook AI, XLM-RoBERTa base](https://huggingface.co/FacebookAI/xlm-roberta-base/tree/e73636d4f797dec63c3081bb6ed5c7b0bb3f2089) · same SentencePiece vocabulary as the reader |
| `qwen/config.json`, `qwen/model.safetensors`, `qwen/tokenizer.json` | [Qwen team, Qwen3-Reranker-0.6B](https://huggingface.co/Qwen/Qwen3-Reranker-0.6B/tree/e61197ed45024b0ed8a2d74b80b4d909f1255473) · [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0) |

The evaluator uses its own environment variables. In a fresh PowerShell
session, replace the example paths with private directories. Start with
a fresh output path and the development split. Use the same profile for
the baseline and candidate. The reader checks its assets before evaluation.

```powershell
$env:MOTHER_EVAL_MODEL_DIR = "C:\private-data\models\multilingual-e5-small"
$env:MOTHER_EVAL_READER_DIR = "C:\private-data\models\reader"
cargo build --locked --release --example memory_eval
$eval = ".\target\release\examples\memory_eval.exe"
& $eval --e5 --splits dev --output "C:\private-data\dev-e5.json"
& $eval --e5 --reader --splits dev --baseline "C:\private-data\dev-e5.json" --output "C:\private-data\dev-reader.json" --require-quality
cargo test --release --locked --test garden_compat_search -- --ignored --nocapture --test-threads=1
```

For MiniLM, omit `--e5` and point the model directory at its pinned files.
For a release comparison, use the same inputs and baseline executable from
the reference revision. The reader accepts only `dev` or the combined
`dev,seen` regression run. A failed quality gate exits nonzero even when
the report was successfully written. Keep the final holdout sealed.

For a separate local trial, the opt-in is `MOTHER_READER_DIR` in the
owner or direct stdio process before startup. Set it to the absolute parent
of `large` and `qwen`. Unset it and restart that process to disable it.
The encoder setting is independent. Missing or invalid reader assets
cannot promote a lead. Neither clients nor saved records can enable a model.
