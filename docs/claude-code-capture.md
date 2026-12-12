# Opt-in Claude Code capture

This adapter uses Claude Code’s local JSONL transcripts. It reads one owner-selected project directory and sends selected candidates to the same [Living Memory inbox](living-memory.md) used by manual capture. Claude Code can invoke it at SessionEnd. You can use the same source for a date-window backfill.

## Setup and pause

For new setup, first choose the connected source's Personal and Work saving preferences in the owner's memory controls. Work saving is a separate opt-in with an explicitly selected workspace. Select a conversation's recall choice independently of its saving choice and destination. Personal saving needs no work project. These settings control M.O.T.H.E.R memories, separately from the host app's conversation history.

Create a new adapter policy with `mother capture --policy /absolute/private/capture.json init`, supplying its JSON on stdin. Setup never replaces an existing policy. To continue without saving, supply `{"enabled":false,"save_memories":"off"}`. For enabled setup, supply the paths below and `conversation_id` matching an owner-configured conversation. Setup checks the current destination consent before creating the policy.

```json
{
  "enabled": true,
  "conversation_id": "host:chosen-conversation",
  "save_memories": "ask",
  "state_dir": "/absolute/private/capture-state",
  "service_config": "/absolute/private/review-client.service.json"
}
```

`save_memories` is an optional additional local restriction: `off` prevents capture even if the owner's default permits it. The server's conversation and area restrictions always apply. The adapter preserves its proposal-only grant and reports `reviewRequired: true`, including when a broader owner preference permits Automatic. It never grants itself permission to accept a memory automatically. Use the selected destination returned in the report; mixed or uncertain content needs an explicit owner destination before capture.

The private client's `conversationId` is inherited when the adapter policy omits `conversation_id`; conflicting bindings fail. Capture reads current server controls before source text, before retaining a journal, and before sending or retrying. If the service cannot verify those controls, no new offline draft is queued, including for a previously unbound source. Changing saving to Off leaves previously retained memories and journals unchanged, but stops new source reads and sends. A queued request remains bound to its original conversation and destination.

Existing explicit `enabled` policies continue to work without being rewritten or re-prompted. Once their connected source has owner conversation controls, they must name the active configured conversation; missing or unknown bindings cannot fall back to broader permission. Older retained journals remain available for status and recovery after reconnection. They are not replayed while current saving permission is unavailable.

Build M.O.T.H.E.R and configure a [local owner service](garden-service.md) with the v1 compatibility view. Give the adapter a dedicated v1 client identity with only the read and context:propose scopes. Use its private service client configuration for both capture and backfill. The private state directory must already exist. Keep it, the capture policy and the service configuration outside source control in owner-private directories. On Unix these directories normally have mode 0700. On Windows they need the equivalent ACL.

Write a JSON policy with absolute paths. Missing or false enabled keeps capture off. Set it to true only for the source you intend to authorize.

```json
{
  "enabled": false,
  "transcript_dir": "/absolute/private/claude-project",
  "state_dir": "/absolute/private/capture-state",
  "service_config": "/absolute/private/review-client.service.json"
}
```

The transcript directory is one Claude Code project directory containing UUID-named session JSONL files. A hook that points elsewhere is rejected. The adapter never discovers other projects, reads nested agent logs, or reaches out to Anthropic. Use a different policy for each deliberately selected project and use the same service client and state directory whenever reprocessing its source items.

For an explicit end-of-session invocation:

```sh
mother capture --policy /absolute/private/capture.json session-end --session SESSION_UUID
```

To run automatically, add a SessionEnd command to your Claude Code settings. A project-specific, untracked local settings file is suitable when the project and transcript directory have the same scope. The command reads the documented SessionEnd JSON on standard input. Adjust the executable and policy paths, using your shell’s path quoting as needed.

```json
{
  "hooks": {
    "SessionEnd": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "/absolute/bin/mother capture --policy /absolute/private/capture.json session-end",
            "timeout": 30
          }
        ]
      }
    ]
  }
}
```

To pause, set enabled to false. Capture checks policy at startup and immediately before each send. A service request already sent can still complete. Claude Code writes its transcript asynchronously, so the hook can see an incomplete or lagging file. Backfill can pick up missed turns after they are written. [Claude Code hook reference](https://code.claude.com/docs/en/hooks#sessionend)

## What can be selected

### Suggest memories from a selected conversation

`mother capture suggest` reads a single JSON object from standard input. Copy or export the passages you want to consider and pass them in conversation order. The command has no capture policy or service configuration and does not open transcript files.

```json
{
  "sourceRef": "Rehearsal planning conversation",
  "originals": [
    {"speaker":"user","author":"Alex","text":"I remember hearing everyone sing together for the first time."},
    {"speaker":"user","author":"Alex","text":"What if we rehearse in the hall?"},
    {"speaker":"assistant","text":"Reflection: The room helped everyone hear each other."}
  ]
}
```

Supply one to forty passages. `sourceRef`, `eventDate`, and each passage's `author` and `spokenAt` follow the same format as explicit capture below. The local selector recognizes experiences, ideas, open questions, decisions, explicit corrections, preferences, explicit “remember that” statements and attributed assistant reflections. It can extract several sentences from one passage. Preference phrases include “I prefer”, “Prefiero”, “Saya lebih suka” and “我更喜欢”. These are local rules with limited language coverage. They can miss paraphrases or misunderstand context.

Each draft includes a verbatim selection and a reason to review it. `evidence` gives the zero-based `passageIndex` and UTF-8 byte range from `startByte` to just before `endByte`. Repeated text with identical speaker, author and time appears once. With more than twelve drafts, the preview favors corrections, then decisions, preferences, relationships and requested facts. Newer passages win within each priority. Results retain conversation order and `omitted` counts drafts beyond the limit.

The optional `memorySpace` label in a selection organizes future recall. Examples include “For this task, use the short draft”, “My workflow is to check both versions” and “Nora Chen works at Maple Studio”. See [memory spaces](memory-spaces.md) for the MCP preview, person filters and graph review.

A titled decision and a later explicit correction with the same title and author may point to each other's evidence through `possibleCorrection` and `possibleCorrectionOf`. Check both statements before choosing. These pointers refer only to the supplied passages. `capture select` proposes a new sourced memory. For a revision to a confirmed decision, use the correction workflow below.

The preview skips passages with recognized quotation, credential or withdrawal markers. A recognized memory exclusion anywhere withholds the entire preview, including phrases such as “do not remember”, “jangan simpan” and “不要记录”. Keep sensitive material out of the input and handle the output like the original conversation. The additional preview categories do not expand SessionEnd or backfill capture.

Review the suggestions and discard the ones you do not want. Copy only a chosen suggestion's `selection` object, edit it as needed while retaining its original attribution, and supply it to `capture select` as described below. Keep its operation ID for retry or reconciliation. The preview leaves the inbox and canonical memory untouched. Submitting a chosen draft creates a proposal that still needs owner review.

### Select a passage explicitly

`mother capture --policy /absolute/private/capture.json select` reads one JSON object on standard input. Supply only the passages you chose. This command requires an enabled policy with a private state directory and service configuration. It does not read the transcript directory. Use a fresh operation UUID for each selection and retain it to check the outcome or retry.

```json
{
  "operationId": "0c5393df-6284-4d29-aed8-9c65c681069d",
  "title": "Why we changed the rehearsal",
  "sourceRef": "Rehearsal planning conversation",
  "eventDate": "2026-09-05",
  "originals": [
    {"speaker":"user","author":"Alex","text":"We need a quieter room for the rehearsal.","spokenAt":"2026-09-03T19:01:00Z"},
    {"speaker":"assistant","text":"I'll note the room requirement."}
  ],
  "summary": {"author":"Assistant","text":"Alex asked for a quieter rehearsal room."},
  "whyItMattered": {"author":"Alex","text":"The rehearsal recordings need clear audio."}
}
```

Supply a title and one to forty passages in conversation order. Each passage needs the original text and a speaker role of `user`, `assistant` or `other`. The author, utterance time, source reference, event date, attributed summary and attributed reason are optional. Omit unknown dates. Capture adds its own time when it prepares the private journal. The canonical content limit is 12,000 UTF-16 units including attribution and JSON formatting. An oversized selection fails in full. For original images, audio or video, use the [attachment workflow](media-bridge.md) on the approved narrative memory.

The CLI prints submitted operation IDs. Approval produces the canonical memory ID and receipt. An authorized reader can open the full record with `mother_get_record`, or page its original through `mother_read_original` on a supporting owner. The record's `content` is JSON text identified by `format: "mother.selected-conversation.v1"`. The `originals` field retains the selected text including whitespace and line breaks. The notes have their own authors and do not replace those passages.

### Select recognized Claude Code turns

Capture uses a deliberately narrow local selector. Short, standalone first-person statements such as “I’ve decided to use the blue cover.” or “We finished the pilot today.” can be captured without a separate request. The selector derives a short title and attributed summary. Quoted or conditional proposals, tool results, generated metadata, sidechain turns, and unrecognized phrasing are skipped. It reads each eligible statement on its own, so an implicit reversal in a later turn may require a correction at review. Milestones reflect the owner’s report. An explicit assistant line in the form “Observation [Pilot pace]: The pilot seemed paced for beginners.” is labeled as an unverified agent observation.

Use “Decision correction [Exact current title]: Use the yellow cover instead.” for a new revision proposal. Capture searches first and reads a unique current confirmed match in full. It carries its record ID and expected revision forward with its existing source references. If the title is ambiguous or the revision changes, capture skips the correction. A fresh correction turn can be considered against the current record. The owner reviews both new items and corrections through the existing inbox.

A standalone turn beginning “Do not remember:” excludes that passage while allowing unrelated owner candidates from the session. Capture suppresses assistant observations in those sessions and checks for repeated wording in other candidates. “Do not remember this session.” or an ambiguous exclusion skips the whole session. These controls are applied to available source text before submission. Use the session-wide exclusion or keep sensitive sessions outside the opted-in source. The local filter rejects common credential markers and token shapes, but cannot identify an arbitrary secret embedded in ordinary prose or undo a proposal already sent before a later exclusion. Logs and coverage show counts and dates. They contain no turn text.

## Preview and resume a backfill

Choose an inclusive start and exclusive end date in UTC. Preview works with the policy enabled and verifies current saving choices with the configured service before reading source text. It makes no inbox writes.

```sh
mother capture --policy /absolute/private/capture.json backfill --from 2026-09-01 --before 2026-09-07
```

The report counts recognizable session files, unavailable or incomplete files, session-wide exclusions, skipped turns and selected items. It reports which requested UTC dates had readable, in-scope turns. Dates without readable turns can indicate no activity, expired or unavailable data, or a gap in the selected source. The adapter cannot inventory files that Claude Code did not retain. Preview reruns against current files and does not reserve a snapshot.

Add **--submit** to run. Resubmit the same window with the same policy, stable client identity and state directory after interruption. Each session/turn has a stable operation UUID shared by both capture paths. The adapter checks the original receipt before submitting. If a response is lost and the receipt remains unconfirmed, the run stops until it can reconcile the original operation. The private journal preserves the exact selected draft and expected revision for unchanged retry. Do not discard it during a run or use it with a different service identity or restore generation. The journal contains selected drafts and provenance, so protect it like the inbox.

A received proposal is counted as previously submitted on rerun, including when the owner has dismissed it. Only the owner can approve; proposals remain outside canonical search until approval. See [inbox review commands](living-memory.md).

The repository tests exercise the CLI, the SessionEnd input, and the authenticated local service with synthetic Claude Code JSONL files. They do not load the hook into an installed Claude Code client or read any real conversation.

## Recover an interrupted capture

Use the same private policy and operation UUID after a disconnect or client restart. Omit `--operation` from `status` to list the operations journaled for this client, workspace and generation.

```sh
mother capture --policy /absolute/private/capture.json status --operation <original-uuid>
mother capture --policy /absolute/private/capture.json retry --operation <original-uuid>
```

| Status | What to do |
| --- | --- |
| `queued` | The draft is on disk and the service has no visible receipt. Retry the original UUID to submit the journaled request. |
| `awaiting_review` | The service received the proposal. Open the owner inbox and save or dismiss it. |
| `saved` | Open the returned `recordId`. The result includes its saved revision and the owner's review operation ID. |
| `dismissed` | The owner closed this proposal. Its review operation ID identifies the decision. |
| `failed` | Inspect the error code and original draft. A changed correction target or reused UUID requires owner attention. |
| `unconfirmed` | Follow the reported recovery action. Reconnect the original service or ask the owner to check current access. |

`status` reads receipts even when the capture policy is paused. `retry` requires an enabled policy, checks the original receipt and submits the exact journaled request only when the operation is missing. Repeating it after approval resolves the original record and review operation ID. These commands return status and identifiers without printing the selected passages.
