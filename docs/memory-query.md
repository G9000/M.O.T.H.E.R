# Asking questions about memory

In the [live Memory Garden](garden-explorer.md#ask-your-garden), choose **Ask** or press **Q**, type a question and press **Enter**. Select a result to read the original record or use **Visit in the Garden** to see its flower. Choose **Filters** to look for a specific person or perspective. **Compare periods** groups dated accounts by period. In this form, each **Through** date includes the whole day.

## Ask through an assistant

`mother_query` returns evidence for a question. The connected assistant reads the relevant records, cites them and explains what they support. Use the tool when `mother_get_capabilities` reports `v1.memoryQuery = 1`. Follow every page of tool discovery. An older owner needs an upgrade and the client needs to reconnect before the tool appears.

## Find a memory

“What did I want H.A.R.B.O.R to preserve?” could refer to a field diary or to an unrelated note about preserving fruit. Start with the owner's account.

```json
{
  "question": "What did I want H.A.R.B.O.R to preserve?",
  "basis": "owner_statement"
}
```

The planner keeps the original question and tries a shorter wording, here `H.A.R.B.O.R preserve`. A dotted name must appear in a record for that record to earn the focused word match. The original wording can still find other candidates. Inspect `plan.focus` and each card's `recallReason` to see why it appeared. The rewrite uses a small set of English question words. Dates, names as strict filters, and the speaker's perspective must be supplied explicitly.

Read `mother_get_record` with each useful ID, check its revision and inspect its sources. An owner statement can be a paraphrase. Quote only verified original wording. Label assistant interpretations separately. If the evidence disagrees or doesn't answer the question, say so.

## Compare periods

“How did my ideas about the community garden change between 2024 and 2025?”

```json
{
  "question": "community garden",
  "basis": "owner_statement",
  "compare": {
    "earlier": { "since": "2024-01-01", "before": "2025-01-01" },
    "later": { "since": "2025-01-01", "before": "2026-01-01" }
  },
  "order": "earliest"
}
```

The two windows must be ordered and disjoint. Each includes its start and excludes its end. The engine labels each hit with `period` and alternates between windows before pagination. Within each window it follows the selected order. `comparison.earlier` and `comparison.later` count matches across all pages. A period with zero matches supplies no evidence of change.

An event date set by the owner takes precedence over a date supplied with a selected passage. The tool never substitutes a save or edit time. Event windows exclude undated accounts. `dateCoverage` counts records inside, outside and without dates **before text matching**, after the other filters. For a single period use `eventSince` and/or `eventBefore` in place of `compare`. Without event bounds, chronological order puts undated accounts last.

These comparisons use the current authorized accounts of past events. For what was known at a particular time, consult [graph history](garden-queries.md) with a separate graph grant or [record history](context-retrieval.md) for a specific record.

For hybrid queries, start with `search.answerEvidence.ids` on each page. Records marked `leadOnly` can help refine the search. Check the [evidence rules](semantic-search.md#answer-evidence-on-a-hybrid-page) and verify the original sources before drawing conclusions. Most listed sources only share words with the question. If none states the requested detail, say it is not recorded.

For two-part questions, look for `recallReason.corroboration.questionPart` on each suggested source. A value of 1 or 2 identifies the matching part. For `kind: "multiple_properties"`, the optional `parts` array gives the two original UTF-8 byte ranges in question order. If only one part has support, say which part remains open or ask it separately.

Check `recallReason.caution` for a possible mismatch in the journey, time or amount. These hints leave the evidence list unchanged. Read the cited revision before quoting it.

## Narrow and verify results

| Input | Use |
| --- | --- |
| `question` | Required, up to 200 UTF-16 units. Phrases and plain questions work. |
| `kind`, `basis`, `actor`, `status` | Defaults to memory. Specify another kind for decisions, checkpoints, tasks, artifacts or actions. The actor is the writing client. A memory's basis distinguishes owner statements, sources and model inferences. |
| `space`, `person` | Use a [memory space](memory-spaces.md) or a person's name. A mention alone cannot establish identity or a relationship. |
| `relatedTo` | Use a visible v1 record ID to restrict results to incoming or outgoing references one step away. Excludes the starting record. |
| `updatedSince`, `updatedBefore` | Filter edit timestamps, with the same bounds as [context search](context-retrieval.md). |
| `order` | `relevance` by default, or `earliest` / `latest` by event date. |
| `limit`, `cursor`, `previewMaxChars` | Request 1–20 cards, default 6. Use 0–2000 UTF-16 units for the excerpt. Continue with unchanged filters and `pagination.nextCursor` while `hasMore` is true. Restart on a stale cursor. |
| `conversationId` | Supply the bound conversation when required by [memory controls](memory-controls.md). |

The tool uses the current read grant and conversation policy on every page. Keepsakes, pending review proposals and inactive records stay out of ordinary recall. The query leaves the archive unchanged. It requires no network access, new database or model download.

The default `hybrid` mode combines ranked word matches with the best local passage similarity across the question and its alternate wording. Each record appears once. The engine can compute up to eight missing records and 32 passages temporarily per request. `search.temporaryRecords` counts those computations. `search.indexedRecords` includes records scored using temporary vectors. Check `search.effectiveMode`, `reason`, `partialRecords` and `unindexedRecords` before interpreting gaps. Use `mode: "literal"` for word matching alone. An unavailable local model also falls back to word matching.

## Verification and next steps

- [x] Reproduce a misleading word match on synthetic records, then compare question rankings with ordinary search.
- [x] Check conversation restrictions, shared grants, event-date precedence, paging and both native and owner-service discovery.
- [x] Verify the live Ask form, full reader, pagination and a known source through a fresh local MCP bridge. Keep private examples outside this repository.
- [ ] Verify discovery in each connected host after it refreshes its tool list. A local connection check only verifies the service credential.
- [ ] Evaluate additional languages, ambiguous names and unanswered questions before expanding automatic rewrites.
- [ ] Evaluate separately authorized native graph paths for questions that need more than one reference. Preserve evidence revisions and distinguish event time from knowledge time.

Run `cargo test --locked --test memory_query` for deterministic cases. With the verified local MiniLM assets available, run `cargo test --release --locked --test memory_query compare_question_ranks_with_local_minilm -- --ignored --nocapture`. Both use fresh synthetic records. The six-question comparison is a regression check, too small to estimate general accuracy.

On 12 December 2026 the Windows release test used six synthetic memories with the local MiniLM model. The field diary moved from second place in `mother_search_context` to first in `mother_query`. Both tools ranked the intended record first for the other five questions. This check used the built code against a temporary Garden. A separate live check confirmed that the Garden and a fresh bridge returned the same match count for one question with the same perspective filter.
