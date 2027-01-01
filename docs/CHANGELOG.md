# Documentation changes

## 2 January 2027

- Approving a tag-only change keeps the [Visibility and Sensitivity](memory-tags.md#reviewing-changes-to-existing-memories) you chose for that memory. Earlier, it went back to Private. Changes to the words still do.

## 1 January 2027

- A Garden can be [encrypted under a passphrase](garden-encryption.md). `mother garden encrypt` makes a verified encrypted copy with the same workspace, generation and grants. Full backups of an encrypted Garden are encrypted too. You enter the passphrase once when the service starts. Automatic Windows recovery cannot unlock an encrypted Garden on its own. Unencrypted Gardens are unchanged.
- The owner service [uses less memory](garden-service.md#memory-and-disk-use). It caps its page cache, frees the search model after five idle minutes and no longer writes to disk on every idle check. `mother garden compact` shrinks the database file.
- `mother inbox` [reviews proposed memories](terminal.md#review-inboxes) without stopping M.O.T.H.E.R or typing a database path. The Windows tray opens it with **Review memories**. New proposals appear on their own, tag changes can be approved together, and **n** moves to the next proposal. MCP still cannot approve anything.
- The inbox wraps text between words, shows a preview on wide windows, lists the exact lines a correction changes and uses plain words for dates and certainty. The oldest proposals come first.
- The [Reading room](garden-explorer.md#find-a-moment) shows whole stories and saved conversations instead of the first 660 characters, marks matched words and moves between memories with the arrow keys. Long stories show a reading time and progress, and offer to continue where you left off.
- Approved [pictures](garden-explorer.md#reading-a-memory) appear under the story. Recordings, and pictures on sensitive memories, still wait for a click.
- In the [walk](garden-explorer.md#finding-memories), a selected flower gains its [close-up petals](garden-art.md#how-the-walk-stays-responsive) and quotes the opening of its story. The browser remembers the light and controls.
- The [Timeline](garden-explorer.md#timeline) places a memory without an event date under the first date written in its story, and labels it that way. Ask, On this day and comparisons still use event dates only.
- [Memory settings](garden-explorer.md#curate-an-account-while-reading) offers full dates found in the story when a memory has no event date. You still choose and save.
- Today's **Tend** and `mother_reflect` with `{"focus":"tags"}` list memories without [tags](memory-tags.md), so any connected assistant can propose some for your review. The default mix of suggestions is unchanged.

## 31 December 2026

- Tools now tell assistants to leave out `conversationId` unless the owner gave them one. If an assistant invents an ID, the [error](memory-controls.md) says to retry without it. An assistant had given up on memory after this refusal in a [live test](tool-use-evaluation.md#live-long-records-30-december-2026). With the new error it [recovered in 6 of 6 sessions](tool-use-evaluation.md#live-refused-conversation-id-31-december-2026), up from 0 of 6. Access rules are unchanged.

## 30 December 2026

- The [Windows tray](windows-supervisor.md#update-from-github) can check GitHub for a newer build, verify its published checksums and install it with the same rollback as a local build. Pushes to `main` publish the Windows programs after their checks pass.
- Commands that open a browser on Windows now start it. The earlier launch reported success without opening a page.
- Search tools and Ask now say when a suggested source may only share words with the question. Tool descriptions tell assistants to report a missing detail as not recorded. A [test on separate stories](benchmarks/evidence-signals.md) shows why stricter filtering was rejected. Search results are unchanged.
- The first [live assistant run](tool-use-evaluation.md#live-30-december-2026) is recorded. Claude Haiku 5.5 reported a missing detail correctly on 23 of 24 questions with both the old and new tool wording. A follow-up on long records found it opened the full record in 47 of 48 sessions with either wording.

## 29 December 2026

- [Two-part questions](benchmarks/compound-questions.md) can identify which part a suggested source addresses. Ask can show both passages from a long account, flag a possible mismatch and search either question separately with the same filters.
- [Garden](garden-explorer.md) checks dates and source IDs on each page, keeps earlier results during a temporary outage and clears expired access. A fresh launch link replaces the previous session in that tab.
- [Database viewer](database-viewer.md) navigation restores the selected revision, tab and scroll position. The detail panel also has a Back button on narrow screens.
- Agent trust, Attachment review, the `--media` gallery and the [database viewer](database-viewer.md) now share the Garden's black and white look, with a light and dark switch. Their colors come from one file, `web/garden/public/theme.css`. Agent trust no longer scrolls sideways on a phone.
- The [terminal screens](terminal.md) use the terminal's own text color, so they read on light and dark backgrounds. Green, yellow and red still mark connection results.

## 28 December 2026

- [Source recovery and evidence checks](benchmarks/source-recovery.md) cover long journals, separate properties in one question and absent values. Development coverage improved. The independent comparison showed no recall gain or paired regressions. Restart existing hybrid search cursors after upgrading.
- The [earlier MiniLM retrieval experiment](benchmarks/everyday-recall.md) added 120 development questions, a hidden-source comparison and a separate one-use test. That candidate failed the independent check and was removed.

## 27 December 2026

- [Default MiniLM follow-up](benchmarks/evidence-recall.md#default-minilm-follow-up) adds checks for preferences, activities and event schedules. Evidence Recall@5 stayed at 94/112 on the original questions. A separate set of 48 new development examples checks both a supported answer and withholding evidence when that answer is hidden.
- [Hybrid search](semantic-search.md#results-and-freshness) now checks word boundaries before treating a phrase as exact. Searching for `ticket` can still find `tickets` as a lead. Legacy literal lookup keeps its substring matches. Restart older search cursors after the change to `bm25-v6`.
- The [word boundary comparison](memory-evaluation.md#comparing-the-two-pinned-local-profiles) against `2bf5f22` found no changes in 897 observations per profile on `dev,seen`. First-pass hybrid evidence Recall@5 stayed at 73.2% without a model and 78.6% with either MiniLM or E5.
- [Follow-up evidence checks](benchmarks/evidence-recall.md) raised hybrid evidence Recall@5 to 83.93% with MiniLM and 85.71% with E5 and the optional reader. They cover longer journals, rescheduled events, routes, storage and multilingual questions. Older hybrid cursors need a fresh search. The default remains MiniLM. The strict quality gate remains open and the final holdout stays sealed.
- [Moment clues](context-retrieval.md) and [the reading room](garden-explorer.md) show matching passages from long accounts. Today checks for a new local day and avoids repeating anniversary stories in Rediscover.
- The [walk](garden-art.md#how-the-walk-stays-responsive) defers the outer terrain patches when it opens. The [database viewer](database-viewer.md) can step through row details across page boundaries.

## 26 December 2026

- Described the new leaves, turf and path detail in the desktop walk, the finer level for graphics cards with time to spare, and the parallel shader build at the start in [Making the rose garden](garden-art.md#how-the-walk-stays-responsive).
- Search now finds other regular forms of an English word when the exact words miss a record. Described the order and the limits in [semantic search](semantic-search.md#results-and-freshness). On the open v3 splits, with no model and with MiniLM, 897 paired checks had no regression and the evidence lists were unchanged. One question gained its source in literal search. Three literal pages gained an unrelated lead. At 10,000 synthetic records the median search took about 10 to 30 ms longer on a noisy Windows machine. The ranking is now `bm25-v5`, so older search cursors return `CURSOR_STALE`.
- Described **On this day** in [Today](garden-explorer.md#today) and the matching `anniversary` focus for [connected assistants](context-retrieval.md#reflecting-on-memories). Noted that Garden search, Today topics and `mother_find_moment` accept regular English word endings, and that offline Gardens and `mother_find_moment` match Chinese and Japanese clues by their parts.

## 6 December 2026

- Added [tool-use evaluation](tool-use-evaluation.md): 46 synthetic cases that grade an agent's use of the v1 MCP tools by the Garden's end state, a replay lane that runs authored gold and mutant trajectories over the real `mother mcp` stdio server, and an opt-in live lane that drives Claude Code headless. No live run is recorded yet.

## 4 December 2026

- Search keeps each record's words in memory, within an estimated 128 MiB, and hybrid or semantic search with no usable model no longer reads the records twice. In the scale lane, which now also times records of about 2,000 characters, p95 at 10,000 such records fell from about 1,000 ms (literal) and 1,970 ms (hybrid) to about 252 ms, which still misses the 250 ms target; short records stay well under it. The first search after a start takes about one second at that size. See [memory evaluation](memory-evaluation.md#scale) and [semantic search](semantic-search.md#results-and-freshness).
- Without a model, search now returns records for 6 of 12 no-answer questions in the evaluation (before: 0 of 12): a two-word name, function words in languages other than English, and a single Chinese or Japanese word of four or more characters each pass the word floor alone. [Semantic search](semantic-search.md#results-and-freshness) now says that one shared word returns nothing only in English, names both limits, notes that word matches lead hybrid only until rank fusion lands, and explains why search and context can give one record different reasons.
- Conversation capture now treats a cut search page as possibly hiding an exact title unless the page ends on a shared-words match, so an older owner service's reasons no longer let a correction through unchecked.
- Search now ranks by shared words, and `mother_get_context` `query` filters by the same rules. Described word ranking, its floor, phrase precedence and its limits in [semantic search](semantic-search.md), the new `query` filter and `recallReason` forms in [context retrieval](context-retrieval.md), and before-and-after results for both evaluation lanes, with the scale lane's new hybrid rows, in [memory evaluation](memory-evaluation.md#word-ranking-results-4-december-2026). Checked with synthetic records on macOS only; see [validation](validation.md).
- `garden explore --endpoint` now refuses with `STORE_UNAVAILABLE` when the owner behind the endpoint has stopped, instead of printing its old address as a live Garden.
- Context pagination without `maxResponseBytes` can cross more than 32 records that share the newest `updatedAt`. It previously reported unchanged records in `pagination.changed`, then returned `CURSOR_STALE` on every attempt.
- A service bridge now returns `CURSOR_STALE` and `READ_RESULT_TOO_LARGE` from the owner as themselves. They used to arrive as `STORE_UNAVAILABLE` with a message about reconciling a write.
- Removed the `cargo dev` shortcut, which ran the retired `mother tui` command. The missing-persona error now names `garden compat-init --soul`.

## 26 November 2026

- Added the [context retrieval guide](context-retrieval.md): server-side `actor`, `status` and `basis` filters, `order`, cursor pagination with explicit consistency rules, `includePersona`, `includePinned` and `previewMaxChars`, the new response-budget order, and a read-only workflow for reviewing a harness's memories. Updated [bounded MCP reads](bounded-mcp-reads.md) to match.
- Documented background semantic indexing, shared derived vectors, `semanticIndex` status in capabilities and the owner `garden semantic-index` command in [semantic search](semantic-search.md). Checked with synthetic records and encoders only.

## 22 November 2026

- Described the memory garden's synthesized ambience and its sound button in the [explorer guide](garden-explorer.md): wind, leaves, birds, water and crickets made in the page in place of the recordings that can't be shipped, a chime when a record or photo opens, and `M` to turn sound on and off (off by default).

- Added the memory garden's photo grove to the [explorer guide](garden-explorer.md): attached photos, recordings and videos on easels round the pool, a viewer for each, and search, map and list entries for them. Noted in the [visual memory guide](visual-memory.md) that the garden shows the same media, that `--originals` now works without `--media`, and that the restyled gallery opens items in a viewer. Checked with invented media only.

- Described the memory garden's new finding tools in the [explorer guide](garden-explorer.md): word search with lit flowers and beacons, threads between linked records, the beds legend and harness filter, the timeline and its replay, the map, and the clumps of companion blooms along the path. Checked with invented records in Chromium only.

- Documented resuming an interrupted staged ingest by re-running the same command, and the `resumedChunks` report field, in the [visual memory guide](visual-memory.md).

- Added the [visual-memory harness skill](../skills/visual-memory/SKILL.md) and described it in the [visual memory guide](visual-memory.md), along with interpretations shown in media listings and the gallery.

- Documented staged ingest of large recordings, `--stage-above`, interrupted-stage reports, the backup guard and `garden media cleanup` in the [visual memory guide](visual-memory.md).

- Extended the [visual memory guide](visual-memory.md) to audio and video: accepted formats, streamed ingest, metadata reports, transcripts, gallery playback and the MCP audio and video rules. Marked M10 implemented in the spec.

- Documented `garden media export-all` and `garden media import` in the [visual memory guide](visual-memory.md), and marked M11 implemented in the spec.

- Added the [visual memory guide](visual-memory.md): image provenance, owner attachment, stripped derivatives, verification, the `--media` explorer gallery, reviewed attach-from-conversation, attributed interpretations and the separately scoped media MCP tools. Linked it from the backup guide and marked the [visual memory spec](superpowers/specs/2026-11-22-visual-memory-design.md) implemented, noting where the build differs from the plan. Checked with synthetic images only.

## 16 November 2026

- Added the [memory garden explorer guide](garden-explorer.md) for the new read-only `mother garden explore` command, and noted in the memory garden design note that a first version now exists. Checked with synthetic gardens only; no real workspace was opened. The guide now describes the walkable painted valley (Patch's Painted valley, MIT code and CC0 art) that replaced the first meadow page, its source in `web/garden/` and how the embedded page is rebuilt. A later pass the next day made the place the garden's own: one hill whose spiral path is the timeline of records, first-person only, with the borrowed valley, village, wanderer and physics removed.

## 15 November 2026

- Reconciled current setup, harness, context, retrieval, review, recovery and contributor guides with complete removal of the SQLite runtime, converter and Cargo feature. Native redb is the default and sole runtime; v1 MCP compatibility and native owner inbox review remain supported.
- Retired instructions for removed setup/app/tunnel/launch/model and general owner CLI surfaces. Historical cutover journals/fences retain status, exact grant reissue and eligible rollback; source preparation/activation are unavailable. No live data, installs or harness settings are changed by this documentation update.
- Preserved source-specific benchmark, plan and validation evidence. Older dual-runtime commands and counts below describe their historical source, not current support or acceptance.

- Qualified full graph-tool admission in the separate additive AnimaOS worktree: exact schemas, bounded offline reference traversal and typed integer argument conversion. Added actual native graph executor and daemon HTTP coverage. Preserved G9 evidence, the intermittent legacy restart failure and all remaining release holds.

- Qualified native context-only AnimaOS admission through credential-bound discovery, preserving v1 schemas, graph contracts and host budgets. Replaced whole-store audit heap copies with exact streaming checks; a retained 100k graph copy now audits within the unchanged memory guard. Original G9 failure evidence remains available.

- Reconciled context, design, Living Memory, retrieval and harness guides with the collector/keeper boundary, additive sharing, optional persona and separate proposal, approval, indexing and host-recall states.
- Documented native graph/v1 compatibility, the SQLite-free feature build, retained default legacy runtime/converter, single owner service and stop-service requirements for direct database administration. Clarified native inbox/review and legacy-only CLI surfaces.
- Linked explicit migration, fresh generation, source fences, exact credential reissue and rollback refusal after canonical destination writes. Preserved earlier milestone evidence and linked the current G9 qualification report without treating historical results as current acceptance.
- Kept Release A's separate AnimaOS implementation evidence distinct from Releases B/C's native runtime and scale qualification.
- Recorded failed scale and native AnimaOS schema-admission gates. Documented bounded native discovery pages and the native build's isolation from the optional model downloader/TLS dependencies.

## 14 November 2026

- Added the "Connect your apps" guide for the new home screen, `mother apps`, `mother connect <app>` and `mother fix`, and the AnimaOS owner-key lookup and old-connection repair. Linked it first from the README.

## 12 November 2026

- Documented the owner's tend screen and the `records`, `pins`, `pin`, `unpin`, `handoffs`, `assign` and `history` commands in the terminal guide, with pointers from the shared-context guide and design notes.
- Added the memory garden design reference: a standalone mockup with invented data under docs/mockups and a short spec. It is not built into the executable.

## 11 November 2026

- Added the hearth guide for owner-declared launchers and `mother launch`, recorded the decision to allow owner-triggered launches in the design notes and contributor guide, and linked it from the harness guide.
- Documented addressed handoffs between harnesses in the shared-context guide, harness guide, setup tool table, session instructions and design notes.
- Added the harness guide covering `mother brief` and setup for Claude Code, Codex, Hermes, OpenClaw, ChatGPT, AnimaOS and other MCP clients, and linked it from the README and setup guide.
- Documented pinned core memories in the shared-context guide, setup tool table, session instructions and design notes.
- Version 0.5.0. Documented balanced context previews, checkpoint supersession, record history and `updatedSince`/`updatedBefore` windows in the shared-context guide, setup tool table, session instructions, search guide and design notes. The setup tool table now also lists the two proposal tools. The AnimaOS guide states that `localhost` is accepted. Validation entries record each change and what was not exercised.
- Described the artwork for screen readers, named the runtime in one line and linked the semantic search, client access, connection health, design, validation and changes guides from the README. Title, poem and artwork are unchanged.

## 10 November 2026

- Refined the poem's opening to echo its sheltering imagery and linked the shared-context guide from the README.

- Added workspace-wide context inventory/category counts, explicit selection coverage and task/action unsettled-work totals so zero memory-category records is not mistaken for an empty workspace.

- Refreshed the centered poem with the first mother's candle and cradle imagery, preserving the artwork and closing lines.
- Added brief local memory, SOUL, review inbox and setup links to the README.
- Removed the obsolete porting document and repaired its references.

## 9 November 2026

- Added Living Memory: explicit MCP proposals, owner TUI review through `mother inbox`, durable approval/dismissal receipts, stale-correction checks and portable inbox recovery.

- Added native `cargo dev` and `cargo release` shortcuts; no Bun or Node tooling is needed.

- Added the native terminal dashboard, connection wizard, secure OS credential storage, typed status, disconnect and optional Windows sign-in startup guide.
- Replaced the private PowerShell setup flow with native connection commands and specified ChatGPT's No authentication choice for the private stdio tunnel.

- Added the private ChatGPT tunnel setup, credential handling, runtime lifecycle and cross-harness read/save acceptance guide; recorded the current unverified steps.
- Linked the guide from setup and the README, replacing the separate-deployment wording.
- Added the centered M.O.T.H.E.R expansion: Memory · Ontology · Temporal · Hearth · Experience · Remembrance, preserving the poem and artwork.
- Clarified that downloaded model assets live in the private data directory, not the source checkout.
