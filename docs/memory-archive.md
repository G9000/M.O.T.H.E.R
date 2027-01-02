# Memory archival

Archiving changes where a memory appears. The record and its evidence stay in the Garden. No installation, upgrade, search or proposal submission archives anything automatically.

## Choosing a state

| State | Ordinary discovery | Direct lookup under the current grant |
| --- | --- | --- |
| Active | Eligible for recall, subject to the usual filters | Current record and permitted history |
| Archived | Excluded from recall, recommendations, default browsing and the walk | Preserved record, archive information and permitted history |
| Retracted | Withdrawn from recall as invalid | Withdrawn record under existing history rules. Archive restoration cannot reactivate it. |

A keepsake is an independent owner preference. It survives archival and restoration. Historical search still excludes keepsakes. The explicit archive list includes authorized keepsakes. In the [Reading room](garden-explorer.md#living-memories-archives-and-consolidation), enable keepsakes to see them.

## MCP discovery and inspection

Check `mother_get_capabilities` for `v1.memoryArchive == 1`. Follow `tools/list` cursors to see the complete catalog. Every read requires the current `read` grant and the applicable conversation selection. Supply `conversationId` on connections that require it.

| Tool | Use |
| --- | --- |
| `mother_get_record` | Read by `id`. Include `includeLifecycle: true` before an edit to get both revision numbers, even for a never-archived record. |
| `mother_read_original` | If the full read exceeds the response budget, pass `source: "record"`, `id` and `includeLifecycle: true` on every [page](bounded-mcp-reads.md#read-a-complete-original-in-smaller-pieces). Reassemble the record and check both revisions before acting. |
| `mother_list_archived_memories` | Browse authorized archive entries in original creation order. The default limit is 10, with a maximum of 20. Follow `pagination.nextCursor` while `pagination.hasMore` is true. Restart without the cursor if it becomes stale. |
| `mother_search_context` | Set `includeArchived: true` for an explicit historical search. The same text, hybrid and semantic search rules and current access filters apply. The flag defaults to false. |
| `mother_archive_memory` | Archive one active memory with a reason and an optional primary record. |
| `mother_restore_memory` | Restore one archived memory. Omit the reason and primary fields. |
| `mother_propose_memory_archive` | Submit one action and a list of 1–50 changes for a single local owner decision. |

Archived records identify themselves on direct reads. Read `lifecycle.state` for discovery and `status` for the stored account's validity. The original `status` of an archived memory remains `active`. Ordinary active records without a consolidation link keep their existing response shape unless lifecycle details are requested. Large originals can still be read in pages with `mother_read_original`.

An owner or unrestricted companion can inspect `lifecycle.archivedAt`, `archivedBy` and `reason`. Shared and conversation-scoped readers receive no actor or reason for the archival decision. A primary link is shown only if that record is also authorized. An archived source can still substantiate a living account. Retraction, revision changes and loss of access continue to trigger the existing source checks.

Use `mother_recall_memories` with an explicit `relatedTo` ID to find living records linked to an accessible archived memory, including its primary. The usual space and keepsake filters still apply. Linked temporal recall requires an explicit knowledge cutoff for archived evidence and the existing historical permissions. Graph records and v1 memories keep their independent authorities.

## Single-memory change

Read the current workspace ID and generation from the owner. Resolve the selected memory and any primary in full. Each new operation gets a fresh UUID. The synthetic request below shows the arguments for `mother_archive_memory`.

```json
{
  "workspaceId": "11111111-1111-4111-8111-111111111111",
  "generation": "22222222-2222-4222-8222-222222222222",
  "operationId": "33333333-3333-4333-8333-333333333333",
  "id": "44444444-4444-4444-8444-444444444444",
  "expectedRevision": 3,
  "expectedCurationRevision": 0,
  "reason": "The complete account is in the harbor letters.",
  "consolidatedInto": {
    "id": "55555555-5555-4555-8555-555555555555",
    "expectedRevision": 2
  }
}
```

Use the memory's `revision` and `lifecycle.curationRevision`. A reason must contain non-whitespace text and fit 500 UTF-16 code units. Omit `consolidatedInto` for a standalone archive. A supplied primary must be a separate active memory at the stated revision, outside the batch. Chains and cycles are refused. A title match never creates a relationship. A saved link records the ID and revision selected at consolidation. The reader opens the current authorized record.

Without a configured [gardening policy](memory-gardening.md), direct changes require `read` and `memory:write` with direct saving permitted. With a policy, check `gardening.status` for a commit or proposal. Authorized autonomous gardeners with `read` and either `memory:curate` or `memory:write` may archive an obsolete working note, consolidate an exact duplicate or restore a memory they archived, subject to separate permissions. A different archivist, ambiguous accounts, protected memories and ordinary personal stories require review. Owner privacy, selected area and saving destination still apply. Saving off blocks proposals and direct changes. Ask mode requires review. Archiving cannot reclassify a record, move it across areas or grant access to its primary.

After success, inspect `lifecycle.items` in the receipt for the IDs, resulting states, unchanged content revisions and new curation revisions. To restore, read the archived memory again, then send `mother_restore_memory` with the workspace, generation, **new** operation ID, record ID and the two current revisions. Restoration retains any explicit primary link. A preserved pin becomes eligible again under the existing recall settings. Restore before editing the original text or retracting an archived record.

## Reviewed batches

Submit `mother_propose_memory_archive` with `read` and either `context:propose`, `memory:write` or a configured `memory:curate` grant. This explicit batch tool always requires owner review. The synthetic example is one indivisible review.

```json
{
  "workspaceId": "11111111-1111-4111-8111-111111111111",
  "generation": "22222222-2222-4222-8222-222222222222",
  "operationId": "66666666-6666-4666-8666-666666666666",
  "action": "archive",
  "items": [
    {
      "id": "44444444-4444-4444-8444-444444444444",
      "expectedRevision": 3,
      "expectedCurationRevision": 0,
      "reason": "Earlier copy of the harbor letter.",
      "consolidatedInto": {
        "id": "55555555-5555-4555-8555-555555555555",
        "expectedRevision": 2
      }
    },
    {
      "id": "77777777-7777-4777-8777-777777777777",
      "expectedRevision": 1,
      "expectedCurationRevision": 4,
      "reason": "Keep this original for occasional reference."
    }
  ]
}
```

For a reviewed restoration use `"action": "restore"` with just the ID and two revisions on each item. Duplicate target IDs are refused.

1. Save the submission receipt and its `proposal.id`. The memories have not changed.
2. The owner opens the [Memory Inbox](terminal.md#review-inboxes) with `mother inbox`. Inspect the entire list, reasons, IDs, revisions and any primary references. Press **s** and then **Enter** to confirm, or **Esc** to return to review. Dismiss and resubmit to change the selection.
3. The write transaction checks generation, proposer permissions, current privacy and destination, target states, both revisions and primary revisions. Any conflict leaves the whole batch unchanged. The owner can dismiss a stale proposal.
4. After the decision, use `mother_get_proposal` with the proposal ID to check the decision. The original submission receipt remains an acknowledgment of submission. Remote summaries avoid replaying all private reasons and titles. The local inbox holds the full review.

For an uncertain result use `mother_get_receipt` with the original operation ID on the same connection, or retry the identical request with that ID. The Garden reader retains an unresolved save in tab storage for **Check save**. A confirmed conflict requires a fresh read and decision. A new operation ID must never be used as a blind retry.

## Storage, upgrade and limits

The ordinary record writer creates a content revision and updates author and timestamps. Archival instead uses the existing native recall settings, per-record curation counters and operation receipt ledger. The archive entry contains the decision time, actor and reason. The consolidation link is stored independently of the archive entry. Restoring removes the current archive entry. The original record, content history, authorship, creation and update times, sensitivity and visibility, tags, source references, graph evidence and attachment links remain in place. Previous operations remain auditable.

This choice requires a separate curation revision and shares the existing 1 MiB serialized settings limit. A change exceeding that limit fails atomically. Filtering happens before ranking, pagination and walk limits. Stored vectors need no migration or model download. Archival is reversible and provides no erasure or additional secrecy.

Older native workspaces read missing archive fields as empty. No rewrite, candidate selection, generation change or automatic consolidation occurs. Upgrade the owner and MCP bridge together and reconnect clients to refresh discovery. The new bridge hides archive tools and refuses archive flags when connected to an older owner. Use an archival-aware build after the first change.

Use a **full native Garden backup** to retain archive settings, proposals and receipts. The small v1 portable export refuses state it cannot preserve, including lifecycle operations after restoration. A full backup restored into a fresh generation retains the decisions and history. Local curation counters start again in that generation. Re-read the workspace and records before proposing further changes. Old-generation approvals cannot be applied to the new generation.
