# Repeated observations and reversible review

**MOT-48 recommendation.** Keep grouping optional and local to a single authorized read. A repeated statement can make a list easier to scan. Repetition alone never establishes truth, independence or higher confidence. No canonical merge, deletion, indexing change, background job or new grant is needed. This proposal has a [synthetic test model](../tests/linked_temporal_recall/consolidation.rs) only. The runtime continues to return individual citations.

## What a group means

Consider three fictional observations of a person’s current employer.

| Original | Speaker and account | Treatment |
| --- | --- | --- |
| A at revision 1 | Uma says Ren works at Maple. Confidence is unknown. | Keep Uma's wording and source. |
| B at revision 1 | Uma repeats that account in another passage. The source records confidence 0.62. | Show both observations under the same fact if their subject, object, speaker and time bindings agree. Keep each confidence separately. |
| C at revision 1 | Lee says Ren's only employer is Ash over the same interval. | Show a separate, conflicting account. Preserve Lee's attribution and the exclusivity claim even if A has many copies. |

1. Start from a **complete authorized result** at one workspace, generation, policy, grant, graph watermark, valid time and knowledge cutoff. Apply the [linked read](linked-temporal-recall.md) checks first. Never group hidden, stale, withdrawn or unverified passages. Unknown access or incomplete traversal leaves the presentation ungrouped and explicitly incomplete. Never fall back to unfiltered originals.
2. Require verified subject and object IDs, the same directed predicate, compatible qualifiers including negation and exclusivity, a verified speaker identity, and equal validity interval, precision and timezone. A missing speaker ID or ambiguous time means keep the rows separate. A matching name, embedding, contributor account or shared device cannot establish speaker identity. If different sources use the same name for unrelated people, keep their accounts separate. If a passage contains a quotation, retain its speaker and reporting author separately.
3. A group holds pointers to original rows in their initial order. Each member keeps the record ID and revision, exact passage and locator, speaker, original actor, evidence and assertion IDs and revisions, contributor, confidence with basis, and source observation, event and commit dates. Keep unknown values unknown. Preserve uncertainty, qualifiers and dissent verbatim. Repeated delivery of the identical source revision and passage is a transport duplicate. It earns no additional corroboration. Distinct passages stay individually inspectable even when text is identical.
4. Show each group at its first member's position, with the label “Repeated observations” and the authorized member list. Expansion restores the original rows in their original order. The number of visible rows is neither an independent-source count nor a vote. Never change search scores, source coverage, the evidence budget, underlying order or canonical IDs. A published answer must retain the citations for each part even if the display groups them.
5. Revalidate the complete dependency set and permissions immediately before disclosure. Drop the in-memory grouping when the request ends or the owner disables it. Do not persist a grouping cache, identifier or summary in recall, vectors, backups, logs or proposals.

## Changes, disagreements and withdrawal

| Change during or after review | Required handling on the next authorized read |
| --- | --- |
| A is corrected to Elm, while B still says Maple | Invalidate A's earlier binding immediately. Use the replacement only after its supporting relationship is verified. Keep B independently attributed if still valid. Show conflicting claims together with their sources. |
| B is a copy of A, then A is corrected | Invalidate dependent copies with A. Never use a copy to resurrect stale evidence. Unknown provenance cannot certify an independent source. |
| A new interval begins | Split the intervals. Select the account valid at the requested instant, with a separately labeled historical cutoff only when requested and permitted. |
| A source is retracted, unavailable, deleted, made a keepsake or moved outside the grant | Drop every dependent group and rebuild from current authorized rows. Do not expose omitted counts, stale excerpts, old labels, IDs, historical hints or reasons. An explicit historical query still needs current authorization. |
| A client loses either grant or the workspace generation changes | Discard the entire buffered view. Do not deliver an old response or retry with a broader reader. |
| Two authorized speakers disagree or the speaker cannot be resolved | Preserve the separate accounts without a majority rule. Ask for clarification when ambiguity changes the answer. |

A read model cannot undo data already shown to a person. Revocation must prevent future disclosure and discard buffered results. Simulate deletion by making a dependency unavailable during testing. There is no deletion operation in this proposal.

## Before-and-after rollback test plan

Use a fresh synthetic store and fixed clock for each trial. Run the baseline and candidate with the same credentials. Include a restricted second client, similar names, same-name distinct IDs, reversed relations, unknown speakers, confidence differences, contradictory accounts, corrected revisions and exact duplicates.

1. **Before** grouping, capture current canonical records, graph and v1 revision history, permissions, receipts, proposal state and ordered ordinary recall with source revisions. Compare logical payloads and stable hashes after excluding only transport cursors and observation timestamps. Keep all artifacts in the test's private temporary root.
2. **During** grouping, compare every member back to its exact original and ensure no additional sources, missing members, reordered evidence or raised confidence. Repeat with matching text at different dates and different speakers. Exercise empty, partial and conflicting answers. Inject a grant change just before response, then repeat with a withdrawal, inaccessible source, generation change and a failed read. Require no buffered result to escape.
3. **After** dropping the view or restarting the reader, repeat the ordinary reads. Without intervening edits the original state and ordered results must match the baseline exactly. With an intentional edit, take a fresh baseline after the edit and before teardown. Teardown must preserve that new state. A previous revision remains available only through authorized history. A revoked reader must still fail. Never restore an old database to roll back a display.
4. **Reject** any implementation that changes a canonical row, receipt, revision, grant, inbox, index, citation, confidence, source order, history selection, or visibility. Disable the presentation path and discard transient groups. Investigate using synthetic evidence before enabling it again.

The two executable probes compare current graph responses, visible v1 history and original revisions, and ordinary recall before and after dropping the test projection. They also cover distinct speaker IDs supplied by the fixture, unknown speakers, same-name subjects, dates, dissent, correction, historical lookup, retraction and revocation. The probes require exactly matching passages for grouping and never infer speaker identity or qualifiers from prose. A production UI, persistent restart, deletion simulation, independent provenance detection, full receipt/index audit and crash injection remain proposal-stage tests.
