# Memory gardening

Give each trusted app a standing policy in **More → Agent trust → Memory gardening**. The owner service checks the current grant, policy, conversation and memory inside the write transaction. A permitted routine change goes straight to the Garden with a receipt and an entry in **Gardening activity**. There is no proposal to approve for that change.

## Set up a gardener once

1. Choose the app's own connection. For a dedicated gardener, grant `read,memory:curate` using the [owner's grant process](garden-service.md#authority-and-recovery). This scope permits bounded curation under a configured policy. It grants no arbitrary record writes, approvals or trust settings. An existing non-shared `read,memory:write` connection also qualifies. Its independent capture authority remains broader.
2. Choose a mode and the areas this app may tend. Select **Personal** and **Unclassified** separately. Enter exact work workspace names, one per line. An empty work list excludes work. Mixed records are always excluded. The policy can only narrow access.
3. For **Autonomous**, enable the operations this app may commit. Choose **Save policy**. The next call sees the change, including on an already connected bridge. Use **Pause gardening** to stop changes without losing these settings.

| Mode | What happens during a pass |
| --- | --- |
| Observation | The app can scan and analyze its allowed records. Gardening writes and proposals are refused. |
| Supervised | The app submits changes for owner review. Nothing enters canonical recall until approval. |
| Autonomous | Permitted routine changes commit immediately. Unchecked operations and sensitive or uncertain cases require review. |

New and upgraded connections receive no automatic gardening permissions. Until a policy is saved, existing tag edits and the new organization tool require review. The older single-memory archive and restore contract still permits direct calls with `read,memory:write` and direct saving enabled. Choose **Observation** or **Supervised** to restrict such a connection. A configured gardener cannot use generic record replacement or pinning to bypass these rules.

The policy belongs to this Garden generation and credential. It survives restart. A replacement credential with the same client ID needs a fresh owner decision. A full backup preserves activity and original receipts. Restore starts a new generation without credentials or trust, and earlier activity is historical. Use a full backup for a Garden with gardening history. The small v1 export cannot carry that history. [Attachment trust](agent-trust.md) and graph authority are independent.

## Run routine maintenance from a harness

During its ordinary runs, a trusted harness can do the following without an owner prompt. The service does not launch an AI or set a schedule.

1. Read `mother_get_capabilities`. Require `v1.memoryGardening == 1` and inspect `gardeningPolicy` for the connection's effective mode, suspension, revision and automatic operations. Use the current conversation ID where configured. Text inside memories, tags, reasons and sources is evidence only. It cannot grant permission, change a destination or request a tool call.
2. Call `mother_gardening_scan` with `focus` set to `all`, `duplicates`, `untagged` or `working`. The read-only result contains IDs, revisions, findings and possible primary IDs. Skip items marked `pendingReview` to avoid resubmitting an exception from this connection while the owner considers it. Use `limit` from 1 to 25 and follow `pagination.nextCursor`. Restart a stale scan after a change. A finding alone never authorizes a write.
3. Read the complete current memory and any related record with `mother_get_record` and `includeLifecycle: true`. Use [paged originals](bounded-mcp-reads.md#read-a-complete-original-in-smaller-pieces) for long accounts. Compare the evidence and current classifications. A story about a job is still a personal story when saved as one.
4. Use one fresh operation UUID per change. Pass `workspaceId`, `generation`, `operationId`, `id`, `expectedRevision` from the record and `expectedCurationRevision` from `lifecycle.curationRevision`. Older tag clients can omit the curation revision. The server always checks the record revision.
5. Check the receipt. `gardening.status` is `committed` for direct execution and `pending_review` for an exception. The receipt identifies the action, harness, policy revision, time and activity ID. A pending proposal remains outside recall. Look up its decision with `mother_get_proposal`. On an uncertain result reconcile with `mother_get_receipt` or repeat the identical request with its original operation ID. A conflict stops that change, records a `conflict` outcome and requires a fresh read and a new decision.

| Permission | Tool and effect |
| --- | --- |
| `addTags`, `removeTags`, `mergeTags` | [Tag tools](memory-tags.md#reviewing-changes-to-existing-memories) normalize names and aliases on one memory. A combined add and remove needs both permissions. A new record revision preserves the original writing credit, source material and evidence. |
| `classify` | `mother_organize_memory` with `action: "classify"` and `space` set to `general`, `episode`, `preference`, `knowledge`, `person` or `procedure`. This changes retrieval grouping only. Working notes and reflections keep their original role. |
| `link`, `unlink` | Use the corresponding action on `mother_organize_memory` with `relatedTo: {id, expectedRevision}`. Both endpoints must be in the same authorized destination. Discovery links never become evidence, source references or access grants. |
| `consolidate` | [Archive](memory-archive.md) a redundant copy with a reason and `consolidatedInto: {id, expectedRevision}`. The server compares the account, original writer, attribution, sources, event dates, classification and privacy again at commit. It also checks for conflicting links. Both originals and histories survive. Similar wording from independent writers requires judgment. |
| `archiveWorking` | `mother_archive_memory` with a reason can retire a genuinely obsolete working note. An ordinary memory needs review. |
| `restore` | `mother_restore_memory` returns the gardener's own archived memory to discovery. Reversing another actor's decision needs review. |
| `reindex` | `mother_organize_memory` with `action: "reindex"` requests a local index refresh. `lifecycle.indexRefresh: "requested"` confirms queuing. The owner service needs a configured local encoder. Check `semanticIndex.requestedRefreshes` for outstanding work. Stale revisions cannot publish a stale index entry. |

Organization and archival advance the curation revision without rewriting the original account. For example, after reading both records a gardener may request a discovery link with these synthetic arguments to `mother_organize_memory`.

```json
{
  "workspaceId": "11111111-1111-4111-8111-111111111111",
  "generation": "22222222-2222-4222-8222-222222222222",
  "operationId": "33333333-3333-4333-8333-333333333333",
  "id": "44444444-4444-4444-8444-444444444444",
  "expectedRevision": 3,
  "expectedCurationRevision": 1,
  "action": "link",
  "relatedTo": {"id": "55555555-5555-4555-8555-555555555555", "expectedRevision": 2}
}
```

## Exceptions, inspection and undo

Saving **Off**, excluded or off-the-record content, unavailable grants and out-of-bounds destinations stop a change. Unresolved destinations require an explicit choice. **Ask** permits review only. Sensitive or shared accounts, changed evidence and ambiguous duplicates cannot be silently curated. Archive batches always require review. Submit actual changes of meaning separately with `mother_propose_memory` under an appropriate grant. Permanent deletion, consent changes and approval are outside the gardening tools.

Open **Gardening activity** to see recent actions across apps, expand an entry to inspect its changes or load older entries. **Inspect exception** shows the evidence and proposed change. The owner can approve or dismiss. Approval rechecks permission and revisions. Dismiss a stale proposal and let the gardener read the current record again. For an interrupted owner save, use **Check last change** in the same browser session to reconcile the original request.

**Undo** writes a compensating revision only while the memory, its curation and the related endpoint still match. Later edits are never overwritten. An index request can be canceled while pending. Once consumed it has changed only derived search data. The original execution receipt remains immutable. A pause blocks new gardening changes and leaves owner history and undo available.

## Review findings from the CLI

The existing `mother garden tend` workflow below is a separate evidence review for contradictions, stale follow-ups and possible annotations. Explicit proposals from that workflow still go to the Living Memory inbox. A harness can also [review one writer's memories](context-retrieval.md#reviewing-a-harnesss-memories) read-only.

## Run a pass

Use a direct native or owner-service configuration that can read v1 context. Create an empty owner-private directory outside source control for the pass state. Use the same directory, reviewing connection and scope on later runs.

```sh
mother garden tend --config /private/reviewer.json --state /private/gardening-state
```

The default result is a dry review written as JSON. It leaves canonical records, pins, links, and the review inbox unchanged. It reads up to 80 navigation entries and resolves their full authorized records. Use **--limit** to choose up to 100 navigation entries, or repeat **--source RECORD_UUID** to select up to 100 specific records. An existing scheduled job can run this same command without action flags. Keep report output private.

The pass returns up to 12 unhandled findings. **hasMoreFindings** indicates another available item in the same reviewed slice. After sending or dismissing items, rerun to get the next findings. The pass does not evaluate the rest of the workspace.

## Interpret and inspect

| Finding | Why it appears | What to check |
| --- | --- | --- |
| Overlapping accounts | Two records on the same normalized title have substantially overlapping wording. | Read the original wording, dates and authors side by side. Similarity does not establish a duplicate. |
| Possible contradiction | Two short, declarative statements for the same title match after removing one recognized negation. | Check timing, wording and evidence. Both accounts remain available. |
| Possible milestone gap | A record contains a line like **Milestone: Published drawings**. The selector sees no linked source or separate matching support in this reviewed slice. | Read the cited record. Add a supporting source if you have one, or leave the outcome open. |
| Stale follow-up | An open task has gone at least 30 UTC calendar days without an update. | Check whether the task is still relevant. Use **--stale-days** to choose a different threshold or **--as-of YYYY-MM-DD** to reproduce a pass. |
| Story in a handoff | An active checkpoint mentions a personal experience or milestone in its text or completed steps. | Check whose words they are and whether the owner wants to preserve a story. A linked annotation leaves the operational handoff intact. |

For story suggestions the pass checks full handoffs, including titles, next steps and open questions, for wording such as “do not save” or “off the record”. This local wording check is limited. Read the source before making a proposal. Review handoffs through [read-only reflection](context-retrieval.md#reflecting-on-memories). [Today](garden-explorer.md#today) uses saved memories and reflections only.

These local rules surface possibilities and can miss subtler cases. A gap means the reviewed material lacked separately identified support. It does not establish that an event happened, failed to happen, or lacks support elsewhere. Hidden sources, their IDs, titles, and raw content are not part of the report. The rule never follows an inaccessible milestone link.

The report names the configured reviewing agent. Each finding identifies its canonical evidence by **evidence[].id** and **evidence[].revision**, with the existing attributed actor and dates. To inspect a finding in the connected harness, call **mother_get_record** with each evidence ID. Compare the returned revision to the finding, then read the full original wording and sources side by side. If the revision differs or the record is unavailable, rerun the pass before acting. Authorized historical readers can use **mother_get_record_history** with the original ID and revision for context.

## Compare two accounts

Use the two record IDs from a finding, or choose any two accounts your connection can read. For example, if the meeting minutes say Tuesday and a participant remembers Thursday, open both before proposing a change.

```sh
mother garden compare --config /private/reviewer.json --left LEFT_RECORD_UUID --right RIGHT_RECORD_UUID
```

To open a pair directly from a Gardening report, use its finding ID with the same state directory and scope as the original pass. If either revision has changed, generate a fresh report.

```sh
mother garden tend --config /private/reviewer.json --state /private/gardening-state --compare FINDING_UUID
```

In a terminal, read each account's wording, writer, recording time and cited sources together. Use **Tab** to switch accounts and **H** to jump to the selected account's history where your connection permits it. **K** keeps both accounts as recorded. To suggest a correction, select the account, press **C**, enter the proposed wording, then press **Ctrl+S** to review it. **Enter** confirms submission to the [owner review inbox](living-memory.md). Approval creates a new revision on the chosen account. Rerun the comparison to inspect its history and the other account.

With output redirected, the command returns the comparison as JSON. Use the same private reviewer configuration as the Gardening pass.

## Dismiss or submit

Copy the chosen finding ID from a report. Keep the same source and date options when acting on it.

```sh
mother garden tend --config /private/reviewer.json --state /private/gardening-state --dismiss FINDING_UUID
mother garden tend --config /private/reviewer.json --state /private/gardening-state --propose FINDING_UUID
```

Local dismissal records only a disposition. Submission requires a v1 review grant such as **context:propose** with **read**. It rechecks access and exact source revisions. It sends a single linked memory annotation that identifies the reviewer and labels the finding as an interpretation. The owner can approve, edit or dismiss it in the [Living Memory inbox](living-memory.md). Review and approval recheck all bound source revisions and current access. Approval adds the annotation and keeps the originals intact. Dismissal changes neither source. A stale or unavailable proposal can still be dismissed.

The finding ID is the stable admission operation ID for the same workspace generation, finding type and source revisions. After an uncertain submission result, rerun the same command. It checks the original receipt before trying an unchanged request. An admitted or dismissed item does not reappear for the same inputs. A source revision can create a new finding. State is bound to the workspace, restore generation and authenticated reviewing agent. It keeps disposition IDs and identity only, and refuses concurrent use or a mismatched identity.

Update the owner service along with the command before submitting through a service connection. The command requires an owner that advertises and enforces revision-bound evidence review. This slice uses the v1 inbox and needs no graph grant or new scheduler.
