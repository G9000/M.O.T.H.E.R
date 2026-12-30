# Memory context and privacy

M.O.T.H.E.R separates the context a conversation can read from whether it can save
new memories. Personal memory works without projects. Work context is optional and
has an explicit workspace, with an optional project inside it. These settings
control M.O.T.H.E.R memory; they do not control or delete the host app's chat history.

## Choose saving preferences

Open the live Garden, then **Agent trust → Memory context and privacy**. Select an
existing connected app. Its credential grant still limits what it may do; these
controls cannot add scopes or grant access to records.

Choose **Off**, **Ask me**, or **Automatic** for personal saving. Work saving has a
separate opt-in checkbox, then an Ask me/Automatic choice and the workspaces that
app may save into. **Continue without saving** sets both areas to Off. Existing
conversation choices and records remain in place. Saved preferences are displayed
on subsequent visits; upgrades do not reset them or silently opt in work saving.

Ask me creates only an owner-review proposal, not an accepted memory. Review uses
the existing native inbox and explicit owner approval. Automatic permits writes
only from the selected, already-authorized connection, within its existing grant
and configured destination. A capture adapter may still submit proposals under an
Automatic setting; the setting does not bypass that adapter's review workflow.

## Set a conversation's independent choices

Enter its configured conversation identifier and choose:

| Control | Choices | Effect |
| --- | --- | --- |
| Use saved context from | Personal, Work, Both, None | Narrows recall within the existing grant. Work/Both can select a workspace and project. |
| Save new memories | Ask me, Automatic, Off | Further restricts the app's saving preference. Off blocks capture even if the app default permits saving. |
| Save destination | Ask when saving, Personal, Work | Chooses the destination independently of recall. Work requires a destination workspace; its project is optional. |

Using Personal or Work with saving Off reads existing memories without retaining
new content. Using None with Ask me permits explicitly selected new information to
be proposed without recalling existing memories. Both does not mean save into two
areas. Select a destination before submitting mixed or uncertain information.
Missing/ambiguous destinations are refused rather than guessed.

**Save and select this conversation** explicitly makes it the active conversation
for this connected credential. Other stored conversation choices remain intact.
The model cannot select a different configured conversation to evade Off or a
narrower context selection. A legacy policy with exactly one conversation can
infer that active selection; multiple choices require an explicit active one.

Off is checked in canonical writes, proposal submission, owner approval and the
capture adapter's queue/retry paths. The adapter rechecks its local policy and
current server choices before retaining drafts or submitting queued work. A policy
change does not authorize a retry or delete already-saved memories. **Check save**
reconciles an uncertain owner-controls save using its original operation ID and
exact request; it does not silently issue a replacement.

## Bind the intended host conversation

The conversation identifier is a routing identifier, not a credential. It accepts
1–128 ASCII letters, digits, dots, colons, hyphens or underscores. Configure the
same identifier in the owner controls and in the intended host's private native or
service configuration using the optional `conversationId` property. Preserve all
other configuration fields and the existing credential; never put that credential
in tool arguments or publish the configuration.

Bind the private configuration to the same identifier the owner selected as active.
A tool argument naming a different conversation is refused. Every read, write,
receipt lookup and continuation page must remain on that binding. The tool's
`conversationId` input identifies the selected conversation; it cannot activate
another one. Simultaneous independent conversations require separate owner-issued
client connections. There is no automatic host chat lifecycle integration: Mother
does not detect which chat window is active. Do not rely on an assistant prompt
alone to enforce a host's automatic startup behavior. Once the app has
explicit controls, a missing, inactive or unknown conversation produces
`CONVERSATION_REQUIRED`; it never falls back to unrestricted context. Confirm the
effective values with `mother_get_memory_controls`.

An assistant should leave `conversationId` out unless the owner gave it the exact
ID. If an app has no saved controls, an invented ID is refused and the error says to
retry without it. That retry gets only what the app's grant already allows. If the
app has saved controls, leaving the ID out is refused too.

The current runtime advertises these envelope inputs through its tool catalogue.
An older owner cannot enforce them; the bridge rejects unsupported scoped requests
rather than silently stripping the restriction. The connected app may cache older
schemas. Update the intended owner and bridge through the normal owner-controlled
deployment process, reconnect or refresh tool discovery in that host, and inspect
its actual advertised inputs. A source change, local test, or new executable on
disk is not proof that the running host connection adopted it. Existing granted
apps and their private configuration are never edited by this feature.

## Classify without rewriting originals

Use **Classify an existing record** after reading its complete current wording.
Enter its ID and revision and choose Personal, Work, Mixed or Unclassified. The
classification is stored separately from the canonical record. It does not change
the original text, ID, author, sources, dates, corrections or revision history.
An unscoped edit of the original makes its previous classification inapplicable
until reviewed again. Scoped corrections retain the selected destination and any
work-extract protections. They cannot move a personal original into work: review
classification separately or create a new extract. Retrying an earlier save never
overwrites a later owner classification. A stale classification revision is refused.

Record kind and actor are independent of this classification: a ChatGPT memory can
be work context, and a personal reflection can describe a professional experience.
“The demo needs authentication” is work; “I felt proud presenting my first demo”
can be personal. Existing records are not automatically inferred or relabelled.
Unclassified and mixed records stay out of work-only recall. Both remains bounded
by the current grant.

A work extract must be separately reviewed as a work record and must contain only
the approved work account. It cannot retain source links or references to a private
original. Records depending on sources outside the selected context are excluded
from scoped recall, including indirect dependencies. Classification alone is not
redaction: do not classify a mixed original as Work to make it appear there.

## Read boundaries and status

Context cards, full records, search, pins, related records, derived accounts and
continuation cursors use the effective selection. None prevents automatic memory,
pin and persona injection. Scoped access does not expose the unclassified persona
snapshot or historical records through an alternate read path. Graph and attachment
paths without an equivalent classification boundary are unavailable to scoped
conversations; this is an explicit limitation, not evidence of an empty graph.
The service never broadens a grant to make those tools available.

Scoped mutation acknowledgements and recovery status contain identifiers and
request hashes, without replaying historical memory text into the conversation.
Current originals remain available through authorized record reads. Context
continuations restart when classification or effective visibility changes; ordinary
unscoped keyset pagination reports concurrent changes as described in
[context retrieval](context-retrieval.md).

Pin profiles are an additional, older selection mechanism for pinned records.
A profile named `work` does not classify records or establish work-only privacy.
Use the conversation controls for that boundary. An unavailable profile returns an
explicit error without a broader retry. See [recall profiles](contextual-recall-profiles.md).

**Recall preview** accepts the configured conversation identifier. It shows only
the app's current effective context and leaves host activity unchanged. Update-status
messages describe the accessible query and its date window, including pagination
limits. They distinguish record save/update times from experience dates; source
sync and capture failures remain unknown without separate evidence. Human dates
use the browser's configured timezone. See [connection status](health.md).

## Upgrade and verification boundaries

There is no destructive archive migration. Classification and owner choices are
separate native metadata; existing records retain their original identity and
history. An app with no explicit new preferences retains its established grant
behavior for compatibility. It is shown as unconfigured, not treated as fresh
consent. Selecting explicit preferences activates fail-closed conversation routing
for that app, so configure and bind its intended conversations before resuming it.

The legacy capture adapter's explicit enabled policy remains supported. A bound
conversation additionally requires the server's current policy; unknown controls,
changed destinations and Off do not create new queue content. No capture setting
loads real transcripts or starts backfill automatically. See [capture operation](claude-code-capture.md).

Synthetic tests cover scope isolation, retry policy, schema propagation, status
wording and UI state. Final validation must also inspect the intended running
owner/bridge and host's current catalogue and perform a bounded authorized read.
If the host still exposes old descriptors or cannot bind a conversation, report
that live limitation rather than claiming its privacy controls are active.
