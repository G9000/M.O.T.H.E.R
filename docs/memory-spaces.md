# Memory spaces and relationship previews

Use `mother_get_capabilities` and follow every page of MCP tool discovery. A native
v1 connection with `v1.memorySpaces = 1` supports the extraction and recall tools
below. Check `v1.relationshipPreview` separately. All three calls are reads.
They work locally, using the current Garden, grants and [conversation policy](memory-controls.md).
Older owners need the updated binary before clients can use these tools.

## From a passage to a memory

Give `mother_extract_memories` only the passages the owner selected. For example,

```json
{
  "originals": [
    {"speaker":"user","author":"Alex","text":"Nora Chen is my sister. Nora Chen prefers jasmine tea."},
    {"speaker":"user","author":"Alex","text":"Working memory: Bring two mugs to the rehearsal."}
  ],
  "sourceRef":"synthetic-example"
}
```

This produces three suggestions in conversation order. The first describes a
person, the second attributes a preference to Nora, and the third is a working
note. Each suggestion includes its reason, UTF-8 evidence offsets and a
`proposal` for `mother_propose_memory`. The original quote and attribution live
in the proposal's selected-conversation content. The [same local selector](claude-code-capture.md)
accepts 1–40 passages, suggests up to 12 items and reports omissions. Check
exclusions, conditional statements, duplicate records and corrections yourself.
The patterns are conservative and can miss paraphrases and names.

Extraction needs `read`. Saving a chosen proposal requires the appropriate
proposal grant and policy. Pass the required `conversationId` on each call and
the permitted `destination` when submitting to a scoped connection. Preserve
the submitted request and its operation UUID for uncertain outcomes. A proposal
is pending until reviewed. Previewing again creates a new operation UUID.
For an amendment, read the full current record and use its ID and revision.

## Recall by purpose

Call `mother_recall_memories` with `{"space":"working"}` for current work,
`{"person":"Nora Chen","includeMedia":true}` for attributed memories with media
handles, or `{"mediaType":"video"}` for memories with visible clips.

| Space | What appears |
| --- | --- |
| `working` | Open tasks, active checkpoints, pending or unknown actions, selected working notes and open questions |
| `person` | Selected relationship statements |
| `preference` | Preferences attributed to the speaker or another named person |
| `episode` | Experiences and milestones |
| `knowledge` | Requested facts and ideas, with their original attribution |
| `procedure` | Explicit workflows and procedures |
| `decision` | Decisions and selected statements about decisions or corrections |
| `reflection` | Assistant reflections and inferred memory records |
| `general` | Remaining visible records, including older unlabeled notes |
| `media` | Any of the above with a visible linked image, recording or video |

Spaces organize the existing store. They change neither storage quotas nor
access rights. Completing a task removes it from working memory. A saved working
note persists until revised or retracted. No existing records are rewritten.

In the [Garden](garden-explorer.md#choose-what-to-read), choose **Working memory only**
to see current work or **Include working memory** to browse it alongside saved
accounts and other record kinds. The **Work** area is an independent filter.
This reading choice leaves MCP recall and grants unchanged.

Omit `space` to include every category. Combine filters to narrow results.

- `person` searches for a name, ignoring case. `personMatch` is `statement`
  for a recognized subject of a user statement and `mention` for a name in
  a selected user passage or plain memory text. The latter can find older
  stories and their attachments without treating a mention as a relationship.
  People can share names. Verify identities before combining accounts.
  Use `query` for a lexical clue in other notes or `mother_search_context`
  for ranked hybrid retrieval.
- `relatedTo` takes a v1 record UUID. It follows visible incoming and outgoing
  references one step. Use `mother_garden_query` for approved graph neighbors.
- Results are newest update first. `limit` defaults to 5 and accepts 1–10.
  Read `pagination.nextCursor` with the same filters and restart on
  `CURSOR_STALE`. Look up the full record and its sources before relying on a
  preview. An event date can differ from the update date.

## From a statement to a graph edge

`mother_prepare_relationship` requires v1 read, `garden:read` and
`garden:propose` on a connection without conversation restrictions.
Read a current, visible sourced memory first. It must contain one selected
user statement. Inferences, appended corrections and hidden or stale sources
are ineligible. Look up existing entities and verify both identities first.

| Quote | Subject | Object | Predicate |
| --- | --- | --- | --- |
| Nora Chen is my sister. | Nora Chen | Speaker | `mother:sister_of` |
| My brother is Devon Liu. | Devon Liu | Speaker | `mother:brother_of` |
| Nora Chen lives in Bayan Baru. | Nora Chen | Place | `mother:lives_in` |
| Nora Chen works at Maple Studio. | Nora Chen | Organization | `mother:works_at` |

Supply `memoryId` and `expectedRevision` from the current record. Pass
`personEntityId` for the named person or explicitly set `createPerson` to true.
Family and social links need an existing `speakerEntityId`. A named place or
organization needs `targetEntityId` or explicit `createTarget` set to true.
Existing endpoints must be active, visible and of the corresponding type.
Names or aliases must match the statement, including the speaker's author
label when available. A match alone cannot establish identity.

The preview contains a proposed batch with the quote, a locator for the
source revision, any new entities and a directed assertion. The speaker's
timestamp, when present, is the observation time. Validity dates remain
unknown. Check the source revision and graph audience again before submitting
the chosen `proposal` to `mother_garden_propose`. Owner approval is separate.
Graph evidence is a snapshot with its own permissions and lifecycle. Later
changes to a v1 memory do not automatically revise or retract a graph copy.

## Photos, video and audio

Start with a saved narrative memory. The [attachment bridge](media-bridge.md)
accepts a host-selected file via `mother_media_attachment_import` or a transfer
through `mother_media_attachment_prepare`, `mother_media_attachment_upload` and
`mother_media_attachment_submit`. Use the separate `media:attach` grant and
check `mother_media_attachment_status` for a verified receipt. A pending upload
stays outside recall. Do not manufacture a file ID or download URL.

`includeMedia` adds handles to matching text records. `mediaType` restricts
matches to `image`, `video` or `audio`. Both these options and the media space
require an accessible record, visible graph evidence and assertion, graph read
and `media:meta` for disclosure. `mother_find_moment` uses the same handles.
Each record can show three items per medium in `photos`, `videos` and `audio`.
Check `morePhotos`, `moreVideos` and `moreAudio` for overflow.

Check `mediaCoverage` before drawing conclusions. `unavailable` means the
connection lacks access, `partial` means the scan reached its 500-asset bound,
`no matches` means there were no candidate records and `not_requested` skips
the scan. Even a `complete` scan only covers authorized links. Handles contain
hashes, sizes, MIME types and evidence references. [Original media](visual-memory.md)
has separate access controls. These previews do not stream video, identify
faces or infer anything from the file contents.
