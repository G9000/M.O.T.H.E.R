# Linked evidence and corrections over time

MOT-46 and MOT-47 cover evidence retrieval and revision selection. Synthetic tests exercise the structured reads.

## What exists today

- [Memory questions](../src/garden/memory_query.rs) use the [authorized recall set](../src/garden/compat_search.rs).
  `relatedTo` selects incoming or outgoing v1 references one step from a visible anchor and excludes the anchor.
  A name match can be a mention. Event windows compare current accounts, with owner dates taking precedence
  over selected passage dates. [Question tests](../tests/memory_query.rs) cover similar names, shared grants,
  keepsakes, undated records and stale pages after date edits.
- [Relationship previews](../src/garden/relationship_preview.rs) check the memory revision and produce a proposed
  assertion with a separate evidence snapshot. Its locator names the workspace, generation, memory and revision.
  [Preview tests](../tests/memory_spaces.rs) cover review, identity and stale input.
  Later memory edits leave the graph copy intact. [Summary review](../src/garden/summary_review.rs) checks
  dependencies of checkpoints and inferred memories. It does not certify relationship evidence.
- [Graph queries](../src/garden/query.rs) support bounded traversal and check current grants against current and
  historical references, including endpoints, evidence and replacements. Assertion hits carry typed evidence IDs.
  [Query tests](../tests/garden_query.rs) cover cycles, hidden neighbors, grant changes and evidence visibility.
  A hit alone establishes neither the source revision nor support for every part of a question.
- [History](../src/garden/history.rs) selects the last commit at or before `knownAt`.
  [Temporal tests](../tests/garden_temporal.rs) cover backdated corrections, conflicting claims, late evidence,
  retirement and half-open validity. [Timeline tests](../tests/life_timeline.rs) cover authorized comparisons.
  These checks do not establish that a follow-up question uses the correct history or cites the right revision.

## MOT-46 · Gather evidence for each part

Start with an offline, read-only resolver over synthetic Gardens. Keep existing search and scoring unchanged.

1. Derive the subject, requested facts and relationship directions from the question and visible context.
   For “Who is my sister and where does she work?”, bind the speaker to a verified entity, follow incoming
   `mother:sister_of`, then outgoing `mother:works_at` from that same sister ID. Verify both endpoint types
   and IDs at each step. Keep every citation for one subject ID. Distinct matching IDs require clarification.
2. Require independent `garden:read` authority and preserve [conversation restrictions](../src/garden/memory_controls.rs).
   Use one directed, predicate-filtered traversal per step with a shared work and byte budget across pages.
   Keep the v1 path available under its own grant. Never treat a v1 reference as graph authority.
   Skip invisible paths before ranking or counting. Expose no hidden IDs, excerpts, neighbor counts or reasons.
3. Resolve the assertions and all supporting evidence under the same cutoff. Verify the full source supports
   the exact subject and requested fact. A link, a mention or a similarity score alone supplies no support.
   For each part retain the assertion and evidence IDs, revisions, contributor, source locator and supporting passage.
   Deduplicate by typed ID and revision. Preserve separate attribution when one passage supports two parts.
4. Reuse MOT-36's stale relationship decision when available. For a v1-backed current claim, require a matching
   workspace, generation and independently readable, recallable source at the bound revision. Reject a mismatch,
   withdrawal, hidden source or unresolved binding. Never substitute a newer passage or rewrite the graph on read.
   Treat an untrusted locator as data. Never fetch a URI or use it to grant access.
5. Recheck the graph watermark and visibility epoch as in [timeline reads](../src/timeline.rs), plus v1 revisions,
   policy and grants before returning. Before exposing this through MCP, perform final checks on one owner read
   snapshot so graph and v1 reads agree. Discard the assembled answer on change. A revoked grant ends the read.
   Report truncated work as incomplete. Return independently supported parts only, with the rest unresolved.

## MOT-47 · Select the right account for the question

- Separate the time a fact applied (`validAt`) from the knowledge cutoff (`knownAt`). Use the current authorized
  version for “Where did she work on January 20?” Use an earlier cutoff only for an explicit question about what
  was known then. Carry the resolved subject and explicit dates through follow-ups, then re-read every source.
  Ask which date is meant if the distinction changes the answer and the question is ambiguous.
- At the chosen cutoff, require an active assertion valid at the requested instant. Use the request clock for
  “now” and keep it fixed across pages. Include the start and exclude the end of each validity interval.
  Preserve unknown dates and precision. An unbounded interval with unknown precision cannot prove
  a specific start date. Keep source observation, event date and commit time separate.
- Resolve evidence at the same cutoff. A historical v1 citation must match the latest revision committed by
  that instant. Label an old belief with its cutoff. Require complete authorized history. Shared v1 clients
  [cannot read record history](../src/garden/compat.rs). Never replace a missing historical source with today's text.
- For conflicting active accounts at the same instant, cite both and explain the disagreement. A later save alone
  cannot resolve it. A correction replaces the prior revision for current answers. After retraction, withdraw the
  claim and invalidate carried citations. An explicit historical read still requires current permission.

## Synthetic acceptance matrix

Use a fixed UTC clock in 2026 and a fresh store per scenario. Source A establishes Nora Chen as Alex's sister.
Source B records her employment at Maple Studio on February 1, valid January 1 through March 31.
On March 5 a reviewed graph correction replaces Maple with Elm Studio for that same interval and cites source C,
which binds revision 2 of the original v1 memory behind B.
On March 12 retract the employment claim. Run each question at the indicated step, with Alex as speaker.

| Scenario | Expected result |
| --- | --- |
| February 2, ask both parts across one-hit pages | Cite A and B at their exact revisions. A alone fails complete coverage. |
| Add Nora Cheng and an unrelated Nora Chen | Follow the verified sister ID only. Two equally plausible sisters require clarification. |
| Add an invisible neighbor, then separately hide an endpoint or source | Adding the neighbor leaves visible answers and coverage unchanged. Hiding required support prevents the affected answer. |
| Edit B without reviewing the edge, then revoke access between pages | Reject the stale link. Revocation discards buffered citations and prevents continuation. |
| Exhaust the work budget | Mark coverage incomplete. Never report absence from an unfinished search. |
| Repeat a cyclic reference | Stop revisiting the same edge. Duplicate citations earn no additional credit. |
| January 20 employment, as known January 31 and February 2 | No employment evidence at the first cutoff. Cite B for Maple at the second. |
| Repeat on March 6, then ask what was known before the correction | Current account cites C for Elm. Explicit earlier account cites B for Maple with its cutoff. |
| Check January 1 and April 1 at midnight | The first instant qualifies. The second is outside the employment interval. |
| Add an independently sourced conflicting employer for an exclusive role | Show both authorized claims and citations. Do not pick a winner by recency. |
| After March 12 ask “And where does she work?” | No withdrawn employer or stale citation. A remains independently usable. |
| Repeat the historical question after removing access to B | No historical payload or inference that a hidden account exists. |

## Offline results and remaining work

On 13 December 2026, `cargo test --locked --test linked_temporal_recall` passed all 18 [integration tests](../tests/linked_temporal_recall.rs).
The [test resolver](../tests/linked_temporal_recall/resolver.rs) receives a speaker ID and times. It uses public graph
and v1 reads, with one result per graph page. Only the grader receives the expected answers and source sets.
Revocation returned `Unauthorized`, shared history returned `FORBIDDEN` and a mid-read keepsake invalidated the answer.

In one eight-turn scripted sequence, 5/5 answerable employer questions returned both required citations at
the correct revisions. The three remaining turns retained the sister citation and made 0/3 false employer
claims. All 13 emitted claims matched the expected sources. Substituting one stale and one fabricated answer
reduced coverage to 4/5 and produced 1/3 false employer answers and 2/14 unsupported claims.
Tests preserve two sources for one sister and reject swapped citations, a similar name and a discarded conflict.
An edit invalidates the old link at its commit instant. The resolver abstains if a 100-entry history is incomplete.

After matching a passage to its exact source, the resolver separately parses one affirmative English declaration
per edge. Subject, predicate and object must agree. Negated, reversed, uncertain and compound examples abstain.
Arbitrary prose, intent, pronoun resolution and explaining conflicts to a person remain untested.
The resolver caps pages and work per step. A shared byte budget and an atomic graph and v1 recheck remain open.
The tests use a local revision check pending MOT-36 integration. No live conversation, host or model ran.
