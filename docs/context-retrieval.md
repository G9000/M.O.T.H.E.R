# Context retrieval, pagination and review

`mother_get_context` and `mother_search_context` work the same way for every harness: ChatGPT, Codex, Claude Desktop, Hermes, AnimaOS and future clients. Nothing here is specific to one host. Every page re-applies the caller's current grant, so filters and cursors never widen what a credential can read.

Use [mother_query](memory-query.md) to ask a question about memories, follow a visible reference or compare evidence across two event periods. Check `v1.memoryQuery` before use.

The [Garden reading filter](garden-explorer.md#browse-personal-and-work-records) keeps likely engineering logs out of default and memory-only context previews, memory-only search, tag suggestions, moment lookup and ordinary memory recall. This includes the default memory questions in `mother_query`. In `mother_get_context`, the filter applies before paging. Inventory, eligible pins, assignments and unsettled work still cover all records visible under the existing access and profile rules.

For an intentional engineering handoff use `mother_project_resume`, a targeted `mother_search_context` without a memory-only filter, or `mother_get_context` with `{"kind":"checkpoint"}`. Direct record access and explicit working and decision spaces remain available under the existing rules.

## Historical recall

Ordinary recall omits archived memories before ranking, counting or filling the available slots. To search both living and archived memories use `mother_search_context` with `includeArchived: true`. To browse only the archive use `mother_list_archived_memories`. Check `v1.memoryArchive` in `mother_get_capabilities` before using these options.

Read an ID with `mother_get_record` and `includeLifecycle: true` to inspect its discovery state, curation revision and any authorized consolidation link. The original record status remains separate. See [Memory archival](memory-archive.md) for grants, review, retries and restoration.

## Reflecting on memories

Ask “How has my approach to ceramics changed?” or “What commitments did I make to myself?” When `mother_get_capabilities` advertises `v1.memoryReflection: 1`, a reader can call `mother_reflect`. These examples use synthetic topics.

| Question | Arguments |
| --- | --- |
| Which accounts could I compare over time? | `{"topic":"#ceramics","focus":"change"}` |
| What keeps coming up? | `{"focus":"theme","limit":3}` |
| Which commitments might I want to revisit? | `{"focus":"promise"}` |
| Which accounts are dated on this calendar day in earlier years? | `{"focus":"anniversary"}` |
| Which memories have no tags yet? | `{"focus":"tags"}` |
| Is there a personal story in an active handoff? | `{"focus":"tend","includeWorking":true}` |

All fields are optional. Choose a topic of up to 120 characters, a tag with `#`, or leave the topic out. An exact project name can include its registered aliases on a full-access connection. Shared clients use only the words and tag aliases in their granted records. The other focus options are `connection` and `reflection`. `anniversary` uses the owner service's current UTC date and appears only when you ask for it. `tags` also appears only on request. It returns up to six untagged memories in one suggestion, with the total in `reason`. Apply tags under the current [gardening policy](memory-gardening.md) with [`mother_tag_record`](memory-tags.md#reviewing-changes-to-existing-memories). Without a focus the service mixes the other categories, returning up to five prompts. Set `limit` from 1 to 6. It returns at most three per category.

Open each `sources[].id` with `mother_get_record`, check the revision and cite the original before answering. A direct link can point to an assistant interpretation. For comparisons, the service needs two different event dates on accounts attributed to the owner or confirmed decisions. Read both before saying anything changed. A promise prompt comes from selected first-person wording in an owner's account. It cannot determine whether a commitment is still open. Keep the distinction between the original account and your reading of it.

The service checks current read access, excludes keepsakes and their dependents, and selects matches before sampling at most 2,000 records. A positive `omitted` count means it used the oldest and newest matching updates. `matched` counts the accounts considered in the sample. Some produce no suggestion. An empty list does not rule out relevant records. Try [search](semantic-search.md) or [Today in the Garden](garden-explorer.md#today). Reflection never writes a record or submits a proposal.

## Resuming a project

Ask a connected harness “Where did we leave off on Nibs?” or “What changed on Nibs since my last visit?” Both use `mother_project_resume` with `{"project":"Nibs"}`. The service matches the project name as consecutive words in visible titles or text, ignoring case and punctuation. It returns the most recently updated confirmed decision, active checkpoint and open task. Each preview includes its record ID and revision for opening the original with `mother_get_record`. An empty slot means no matching record in the current grant.

The same reply includes up to three unseen or revised records, newest first. On a later visit the comparison starts at the acknowledged revision. For an unseen revised record it uses the immediately preceding revision if retained. For example, a task moving from blocked to done carries both statuses. Text corrections include a window around the first changed character. Shared readers receive current wording only. A previously seen record that no longer mentions the project is flagged.

After showing a page, call `mother_mark_project_seen` with its `project`, `workspaceId`, `generation` and a `seen` array of the displayed ID/revision pairs. If `remaining` is positive, read again. Repeating an acknowledgement or acknowledging an older revision cannot move the reading position backward. Positions are private to the project and credential, survive a service restart and are excluded from backups. Every harness with the relevant read grant can retrieve the shared project records.

## Filters

Both tools accept these optional fields. All filtering happens in the service, before the response budget is applied.

| Field | Meaning |
| --- | --- |
| `kind` | One record kind: `memory`, `decision`, `task`, `checkpoint`, `artifact` or `action`. |
| `actor` | Exact, case-sensitive match on the stored contributor client ID, for example `chatgpt`. This selects attribution, not personal/work classification or access. |
| `status` | One recallable status, such as `active`. Retracted, superseded and cancelled versions stay in `mother_get_record_history`. |
| `basis` | Memories only: `owner_statement`, `source` or `model_inference`. This keeps the owner's own words, verified sources and assistant interpretations apart. |
| `updatedSince`, `updatedBefore` | A window on the record's last update. |
| `limit` | Page size, 1–100 (default 20). |
| `previewMaxChars` | Excerpt length per record, 0–2000 (default 400). `0` returns compact metadata only. |
| `includePersona`, `includePinned` | Both default to `true`. Set them to `false` on repeated calls so the whole budget goes to records. `contextSections` says what was included. |
| `cursor` | The `pagination.nextCursor` from the previous page of the same query. |

`mother_get_context` also takes `order`:

- `balanced` is the default when no filter is given. It's a one-page overview where categories take turns. It has no cursor.
- `recent` is the default when any filter is given: newest `updatedAt` first.
- `created` is oldest `createdAt` first. A revision never moves a record, so this order suits complete reviews.

Example:

```json
{"kind": "memory", "actor": "chatgpt", "limit": 25, "includePersona": false, "includePinned": false, "previewMaxChars": 300}
```

## Pagination

Every `recent` or `created` page includes `pagination`:

- `matchingRecords`: total matches for the filters, across all pages.
- `returnedRecords`, `remainingAfterPage` and `hasMore`.
- `nextCursor`: keep calling with it until `hasMore` is `false`. Keeping the last cursor also lets a harness pick up records added later.
- `changed`: records revised or added behind the cursor since the previous page.
- `consistency`: `keyset_positions` for context pages (`ranking_snapshot` for search), naming the rules below.

How concurrent changes behave:

- A cursor is a record position, not an offset. Removing or retracting a record doesn't shift later pages.
- In `created` order, revisions don't move records and new records arrive at the end.
- In `recent` order, a revised record moves ahead of the cursor. It's reported once in `pagination.changed`, so nothing is skipped silently.
- If more than 10 records change between two pages, the next page returns `CURSOR_STALE`. Start again without a cursor.
- When more than 32 matching records share the newest `updatedAt`, the cursor carries a digest of that group instead of its IDs. A change inside the group then returns `CURSOR_STALE` rather than appearing in `changed`. Unchanged groups paginate normally, including without an explicit byte budget.
- A cursor is bound to its filters, client and workspace generation. Reusing it with other filters, from another credential or after a restore returns `INVALID_INPUT`.

Search pages are offsets into one ranking. When matching records, the grant or semantic index coverage changes, the cursor returns `CURSOR_STALE`. For a stable full enumeration, use `mother_get_context` with `order: "created"`.

Search continuations also belong to the authenticated client, even when two clients have identical grants and neither requests an explicit byte budget. Reusing a search cursor from another client returns `CURSOR_STALE`. Cursors only identify positions; every page still checks the current grant. Treat cursor strings as opaque and never construct or edit them.

## Check the actual connected tool contract

The current native source catalog advertises `actor`, `cursor`, `order` (context only), `includePersona`, `includePinned`, `previewMaxChars` and `maxResponseBytes`. Runtime discovery reads the checked-in contracts; the stdio bridge publishes the same supported fields. An older owner can omit explicit byte budgets without removing actor filtering or continuation inputs.

A hosted app connector can retain a different catalog from the local `mother` connection. Fields appearing in a response are not proof that the host exposes their matching inputs. Inspect the intended connection's actual `tools/list`, following discovery pages, and check its input schema before reporting the client fixed. The synthetic bridge test validates schema-compatible actor-filtered calls through a real owner process, but does not prove a hosted app has refreshed its catalog.

If a connected app does not expose these inputs, update its authorized server/bridge build and refresh or reconnect that same app so it discovers the current catalog. Then perform a read-only actor-filtered query and follow a returned cursor through that app. If catalog refresh is controlled by the host or connector publisher, report that exact missing step; do not switch credentials, broaden grants, or present checks through a different connection as acceptance.

## Response budget

The [default MCP limits](bounded-mcp-reads.md) allow 12 KiB of compact JSON for context, search and history lists. A crowded `mother_get_context` page aims to show at least three readable previews when available, and one per selected kind on the balanced overview. The adapter preserves identity, inventory, counts, pin attribution, assignments and unsettled work. It can return fewer previews, shorten pin text and excerpts, or defer the full persona. Extremely tight pages can still return navigation metadata with `compact: true` and an empty excerpt.

Check `responseBudget` for omitted items, shortened excerpts and compact records. Read the original with `mother_get_record` before using a preview. A pageable response resumes from the last record actually shown. When you already have the persona and pins, merge `responseBudget.repeatOptions` into the next request alongside the original filters and cursor. The options set `includePersona` and `includePinned` to `false`. They remain optional so a client can request the latest versions at any time.

### Optional owner-written overview

To supply a short introduction for crowded pages, start your own persona with the exact heading below, followed by one line of text and a blank line before the rest of the persona.

```markdown
## Context overview
I prefer a quiet tone. Ask before offering a personal interpretation.

The rest of my persona goes here.
```

When the full persona gives way, `contextSections.persona` says `omitted_budget`. The `persona` marker supplies its hash, size and recovery instructions. Its optional `overview` contains the owner's entire designated line when it fits within 768 bytes as a JSON string. Unmarked, multiline and oversized introductions are skipped. M.O.T.H.E.R never writes a summary into the original. Read the [full persona in pages](bounded-mcp-reads.md#read-a-complete-original-in-smaller-pieces) with `mother_read_original` and `{"source":"persona"}`. A shared reader remains unable to access the persona.

## Reviewing a harness's memories

Use this to garden a harness's memories without changing anything:

1. Enumerate: call `mother_get_context` with `{"actor": "<client>", "kind": "memory", "order": "created", "limit": 100, "includePersona": false, "includePinned": false, "previewMaxChars": 0}` and follow `nextCursor` until `hasMore` is `false`.
2. Fetch each record you need with `mother_get_record`. History comes from `mother_get_record_history`, where the grant allows it.
3. Compare duplicates, stale versions and contradictions within each `basis`. Keep owner statements, sources and model inferences distinct.
4. For routine maintenance, use the [gardening tools](memory-gardening.md) within the authorized policy. Submit changes of meaning for review through `mother_propose_memory` or `mother garden tend`. Reading and enumerating never change canonical memories. Stories, snapshots, media associations and Witness Journal reflections stay intact.

## Project names, keepsakes and event dates

The live [Garden reader](garden-explorer.md#curate-an-account-while-reading) lets the owner mark/release keepsakes and set/clear event dates without stopping the owner service. The owner commands below also register former project names. Run these commands with the owner service stopped. Replace the example arguments with the native database path and record ID.

```text
mother garden project-alias --db <database> --project <current-name> --alias <former-name>
mother garden keepsake --db <database> --record <record-id>
mother garden moment-date --db <database> --record <record-id> --date 2026-01-17
```

Use `--remove` on the same alias pair, `--release` on a keepsake, or `--clear` in place of the date to undo the setting. A full Garden backup carries these settings across restore.

Project briefs recognize all registered names and consult reading positions saved under each name. Searching for a whole registered name also finds records mentioning another name in that project. Co-occurrence alone never creates an alias. Each preview’s `recallReason` identifies the relevant selection rule, matching project name or semantic match.

`query` on `mother_get_context` filters; it does not rank. A record is kept when it contains the whole query as a phrase (ignoring case), mentions another registered name of the queried project, or shares at least two words or pieces with the query (a one-piece query needs that piece), by the same rules as [word ranking](semantic-search.md#results-and-freshness). Kept records stay in the chosen `order`. Each card's `recallReason` is `"query phrase"`, `{"projectName": "<other name>"}` or `{"queryWords": [...]}`; a phrase match is reported as `"query phrase"` even when a project name also matches. Use `mother_search_context` to rank records against a question. `mother_search_context` cursors issued before this matching change return `CURSOR_STALE`; start the search again. `mother_get_context` cursors issued before it keep paging, under the new matching rules.

Keepsakes stay available in the owner Garden, curated walks and authorized direct reads by ID. Ordinary context, pins, assignments, project briefs and search exclude them. Call `mother_find_moment` with a natural-language `clue` to find up to three accessible accounts by matching distinctive words. Set `includeKeepsakes` only for an explicit request.

Regular English endings also match, after exact spellings. Chinese and Japanese clues match the parts between particles. Combining marks stay with their letters, including Thai tone marks. Each hit includes the record ID, revision, saved time and any owner-supplied event date. `matchedWords` gives the spelling in the record. For a long account, the excerpt shows the first clue matched in the body, or the opening when only the title matches. Ellipses indicate omitted text. The excerpt fits within 180 UTF-16 units.

Follow linked record IDs with `mother_get_record`. Approved photos, audio and videos have digest handles when the client can see the graph relationship and has media metadata access. Reading original bytes requires separate permission. The response reports partial media coverage when it reaches the scan limit.

Use [memory spaces](memory-spaces.md) to browse working context, follow incoming or outgoing references, or find stories by a person's name. For example, `mother_recall_memories` with `{"person":"Nora Chen","mediaType":"video"}` finds visible memories mentioning that name with a linked clip. Check the narrative before drawing conclusions about who appears in the recording.

## Corrections to source records

Derived memories with `basis: model_inference` and checkpoints may cite other records through `references`. On a fresh read, the Garden follows those links, including links through other derived accounts. A revised or retired source can mark a summary `sourceReview.state = needs_review`. Such summaries stay available by ID and in the owner’s archive with their original wording, attribution and revision history. Ordinary current recall skips them. A client unable to verify a linked source receives a generic review flag without that source’s identity.

For summaries saved through Memory Gardening, review compares the exact source revisions accepted by the owner. Older plain references store only IDs. For those, a revision after the summary’s last update, or in the same timestamp interval, requires review. Independent accounts without a source link keep their own status.

`mother_get_record` includes the current review flag. `mother_read_original` returns the stored record and its stable digest. Reading a historical revision also returns the stored record as written.

## Harness compatibility

Unconfigured legacy calls keep their meaning: `{}` returns the balanced overview with authorized persona and pins. Once the owner configures conversation controls, every call must use its active binding and effective context selection; missing bindings fail closed. The fields `pagination`, `contextSections`, `createdAt`, `basis` and `compact` are additive. A harness should read `pagination.hasMore` before claiming it has seen every record. Scoped cursors are also bound to policy revision and effective record visibility, so a classification or policy change requires restarting pagination.
