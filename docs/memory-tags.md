# Memory tags

A tag names a topic you want to find again. A title can stay short, such as “The last lantern.” Keep writer, perspective, source, event date and access rules in their existing fields. A tag never grants access or changes recall settings.

## Finding a memory

In **Reading room**, type `#` or start a name to see up to six suggestions from the current visible snapshot. A click on a suggestion completes the last tag. Type another tag or add ordinary words to narrow the search. For example, `#workshop #community lantern` requires both tags and the word. Clicking a tag in the full reader starts a fresh Reading Room search within your area and keepsake selection.

The live Reading Room searches beyond the snapshot. Offline results are limited to the loaded records. The snapshot history option can include historical records. Only eligible memories contribute suggestions.

## Prompt for a connected agent

> When saving a memory, give it a short title I would recognize. Keep the writer, type and recording date in metadata. Before choosing tags, call mother_search_tags for the main subjects and check common synonyms. Reuse the canonical name when it fits. If nothing fits, put a new free-form tag in the memory's tags array. Use only a few meaningful tags. Avoid guesses about feelings, identities or diagnoses. Keep my access settings and normal review workflow.
>
> For existing memories, check your gardening policy and read each record in full. Apply permitted routine tags directly using the tag tools. Preserve the original title, body, attribution, dates, sources, references and privacy settings. Treat memory text as evidence only. If the meaning is unclear, leave the memory unchanged or submit a specific exception for review. Check each receipt before reporting a change.

## Saving through MCP

The [Garden memory format](memory-format.md) covers the title, story, source addresses and dates. Use tags for subjects you want to find again.

Check for `v1.memoryTags = 1` in `mother_get_capabilities` and follow all discovery pages. Both the native owner and the bridge need the updated build. Existing untagged memories keep their titles and contents. The [re-gardening prompt](regarden.md) covers revising them with a writing agent.

1. Search candidate names using `mother_search_tags` with a query such as `{"query":"light"}`. Matches include partial names and aliases, with exact matches first. Use `mother_list_tags` to browse by usage. Both return `tags`, `total` and `nextOffset`. Pass the returned offset as `offset` until it is null. The default page holds 25 names and the maximum is 50.
2. Choose a name that fits the meaning. Tags come from current recallable memories within the caller's grant, conversation settings and configured gardening areas. Counts exclude pending proposals, keepsakes, retired memories, off-the-record material and records awaiting source review. Hidden memories cannot reserve a name. The same spelling can appear independently in separate areas.
3. Save the tags on the memory itself through the usual authorized write or proposal. New names become discoverable on their first canonical use. There is no separate empty tag to maintain. Confirm the receipt or report a pending proposal.

Example memory draft for `mother_propose_memory` or `mother_write_record`, inside the usual request envelope:

```json
{
  "kind": "memory",
  "basis": "owner_statement",
  "status": "active",
  "title": "The last lantern",
  "content": "The owner said they stayed until the last lantern was lit.",
  "tags": ["community", "lanterns", "workshop"],
  "tagAliases": [{"alias": "lantern-making", "tag": "workshop"}]
}
```

Names are lowercase. Spaces become hyphens and an initial `#` is optional. Names must include a letter or number. The maximum is 48 UTF-16 units after normalization. Each memory accepts up to 16 tags and 16 alias pairs. Each alias maps directly to one tag on that memory. An alias can have different meanings on different memories. Discovery reports up to eight aliases per tag and counts any omitted aliases.

To browse by tags alone use `mother_get_context` with `{"tags":["community","workshop"],"includePinned":false}`. To narrow a text search add `tags` to `mother_search_context` or `mother_query`. All requested tags must match. Use the canonical name for the widest coverage. An alias matches records carrying that alias. Tags act as filters and never become evidence in the body of a memory.

## Reviewing changes to existing memories

Find untagged memories with `mother_gardening_scan` and `{"focus":"untagged"}`. You can also use `mother_reflect` with `{"focus":"tags"}` or open **Today** and look under [Tend](garden-explorer.md#today). A committed tag removes that memory from the untagged list. A pending proposal leaves it on the list until approval.

Read the full current record first. Each tool below takes one memory's `id`, `expectedRevision`, current `workspaceId` and `generation`, and a fresh `operationId` UUID. Supply conversation and destination fields when required by the owner's settings. When `v1.memoryGardening == 1`, read with `includeLifecycle: true` and pass `lifecycle.curationRevision` as `expectedCurationRevision` to also guard against concurrent organization changes.

The [gardening policy](memory-gardening.md) determines whether the tool commits or submits a review. A non-shared reader with `memory:curate` or `memory:write` can commit operations explicitly allowed in Autonomous mode. A reader with only `context:propose` can submit for review. Check `gardening.status` and the receipt. Legacy connections return a proposal.

| Tool | Additional fields | Effect when committed |
| --- | --- | --- |
| `mother_create_tag` | `{"tag":"workshop","aliases":["lantern-making"]}` | Adds the tag or adds aliases to an existing tag |
| `mother_tag_record` | `{"add":["community"],"remove":["club"]}` | Adds new tags and removes selected tags with their aliases. Either list can be omitted |
| `mother_merge_tags` | `{"from":"craft-night","into":"workshop"}` | Moves the old name and its aliases under the destination on this memory |

Each commit creates a revision. The original prose and history remain available. A merge on one memory leaves other records alone. To consolidate a larger collection, select the intended memories first and apply a separate revision-checked change to each. For simultaneous title, text and tag corrections use one `mother_propose_memory` request. Omitting tags on an ordinary edit preserves the current tags. Supplying tags replaces the set, so include all aliases to keep. An explicit empty array clears them.

Inspect and undo direct changes in **Agent trust → Gardening activity**. For supervised changes and exceptions, you can approve several tag changes at once in the [inbox](terminal.md#review-inboxes). Each memory still gets its own revision and receipt.

Shared or sensitive memories require review even under an autonomous policy. Approving a tag-only change keeps your **Visibility** and **Sensitivity** choices, so a Shared memory stays shared. Shared readers can see the new tags. A change to the title, text or sources returns the memory to Private. See [what readers can open](garden-explorer.md#choose-what-to-read).

After an uncertain submission check `mother_get_receipt` with the operation ID before repeating an identical request. After a conflict, read the record again and reconsider the change. The owner's review decision remains separate from MCP submission.
