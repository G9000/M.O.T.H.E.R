# Memory Garden

Open the **Reading room** to look for an account. Choose **Walk there** to find its flower or stone beside the lake. Both views use the same record ID. Only the walk needs WebGL 2.

## Open it

From the repository root, `cargo garden` opens the configured Garden. It reuses a running Explorer or starts the owner for a configured, stopped Garden. When supplying both paths to the launcher, use the matching database and endpoint. The running owner verifies the pair.

To include the Explorer when starting the owner, use your existing paths.

```powershell
mother garden service --db <garden.redb> --endpoint <service.json> --explore --open
```

To reopen the running owner's Garden, use the existing endpoint.

```powershell
mother garden explore --endpoint <service.json> --open
```

Omit `--open` to print the private link. Use it on the same machine. The browser gets the frontend embedded in the running executable. Rebuilding the checkout leaves a running service unchanged.

### Offline snapshot

With the owner stopped, run `mother garden explore --db <garden.redb>`. The command reads the snapshot, releases the database and serves the page until you press Ctrl+C. Open the printed link once or add `--open`. Repeat the command for a new snapshot. Use `--limit <1-2000>` to change the default 500-record limit.

Both modes require an existing native v1 view. Graph-only objects, inbox proposals, the persona and credentials stay outside the view. See [Garden service](garden-service.md) and [Living Memory Graph](living-memory-graph.md).

## Find a moment

Press **/** to focus the clue field. Enter distinctive words, move through the results with the arrow keys, and choose **Open full record**. The active record shows the matching words and, for live clues, a passage from the account. Use **Filters** to choose a kind or an exact writer ID. Reset filters to search across record kinds.

- **Live Garden** reads eligible current titles and full content from the owner. It applies the selected area, keepsakes and record filters before pagination. Each meaningful clue word must match. Exact phrases, words in titles, pins and recency affect order. A blank clue browses all eligible records. A clue made only of ignored words returns no matches.
- Search requests use an authenticated, same-origin `POST /api/garden/search` with a JSON body up to 4,096 bytes. Clues are limited to 320 UTF-8 bytes. The UI loads 50 results at a time. Each page reads the current store. Concurrent changes can shift page boundaries. Repeating the search refreshes the results.
- **Show snapshot history** includes retired and review-needed rows in the selected snapshot. The clue searches the preview text, never old revision bodies. This mode and offline search may miss records and passages found by the live search. Errors are labeled separately from empty results.
- The working snapshot holds up to 500 pinned and recent records by default, the first 4,000 UTF-16 units of each account and up to 20 revisions. The timeline, library, letters and preservation views describe that selection. The walk can also include loaded search hits. The reader fetches the full saved reading and up to 100 revisions by ID. The offline reading cache is capped at 64 MiB. Missing readings fall back to an explicitly partial preview.
- The visible reading room and walk check the live snapshot about every five seconds. Open readers, media and editors keep their place. Save your files before reloading to pick up other changes.

Assistant retrieval is evaluated separately. See the [ranking experiment](garden-ranking-check.md) for the measurements behind keeping the existing similarity floor.

## Browse personal and work records

**Browse** follows the owner's explicit classification for the current record revision. Choose Personal, Work, Mixed or Unclassified. An absent or outdated classification stays unclassified. The page never guesses a category from the text. **Include keepsakes** starts off. The owner can enable it to inspect set-aside accounts.

The owner service checks references and record IDs in source addresses, including indirect dependencies beyond the current snapshot. Selected areas exclude records that depend on a different area or an unavailable current source. Hiding keepsakes also hides their dependent accounts. Linked readings, reflections and media follow the selection. Unlinked media has no area and appears only in All areas.

These are browsing controls within an owner-authorized page. They do not change the store, create separate workspaces or grant access to a harness. The owner snapshot can contain records outside the selected area. Keep the page private. Use **More → Agent trust** for app permissions.

## Reading a memory

- **My memories** shows the stored account with its capture basis and writer. An owner statement may be paraphrased. The saving time and event date are separate.
- **Mother’s eyes** shows saved interpretations that reference the account, or the reflection itself. It names the writer when recorded. Review status refers to the particular revision. An empty lens means the view has no such reflection.
- **The archive** shows provenance, exact links, revisions, gaps, and the original record ID. Source addresses can be copied and are never opened automatically.

Use **A−** and **A+** for text size. Use the arrow keys, Home and End on reader tabs. Escape returns to the opener. The browser remembers reader preferences. It keeps the Garden session in tab storage when available.

## Walking

Choose **Garden walk** or add `?view=walk` before the link's fragment. The 3D code loads on demand. If WebGL is unavailable the page returns to the reading room. Use `?view=walk&nowebgl` to exercise the fallback.

The lantern path holds pins. Saved reflections sit by Reflection lake. The library gathers working records, the wisteria shelters artifacts and visible keepsakes, and the glasshouse holds other memories. A record's ID determines its appearance across visits. Changing the season or light leaves the account unchanged.

In **The Lantern Keeper**, follow the compass needle to five floating lights around Reflection Lake. Light each one with **E** or the on-screen action to reveal the northern lights. **M** opens the travel map. Each location has a short approach after arrival. **Escape** closes the current panel or opens the game menu. Use it to change seasons, choose a time of day, turn on synthesized chimes, or go back to the reading room. After the fifth light you can also return to the lake to view the aurora or play again.

The quest is optional and lasts for the current visit. Leaving the walk or reloading resets it. It works with an empty Garden and makes no changes to memories, pins or other owner data.

Move with WASD, arrow keys or the touch pad. Drag to look, scroll to zoom, hold **Shift** to sprint and press **Space** to jump. Select a flower or stone, or press **E** beside one. **Enter** reads it. **Inspect** and **Companion** show the plant close up. Use **L** or the book button for the keyboard-accessible **Memory beds** list, with up to 96 records per page, area and keepsake controls, filters for landmark, month, kind and pins, and separate event and recorded dates.

## Timeline

The timeline groups active memories and artifacts by explicit event date. An owner-set date takes precedence over a preserved selected conversation's date. Undated records stay in their own group. Filter by year, chapter file, linked media, saved reflections or labels supplied in the source. The page recognizes explicit Person, Place, Subject and Topic lines and named conversation speakers. It does not infer relationships. Open an account to check the exact source.

## Letters

Choose one to twelve accounts or stored reflections in the order you want, then select **Compose a letter**. The draft contains attributed excerpts, dates and supporting account references. Edit it locally and download a private text copy. Check the copy before marking it saved. No model is called and no letter is sent or written into recall. A revised source is flagged on reopening the view. A missing source sets the draft aside.

## Library

Use **Library** to reopen or create portable files from this Garden generation. Drafts and open sections stay in this tab, separately for each area and keepsake setting. Save a copy before leaving. Chapter and walk files resolve their references in the current selection. Missing stops keep their position. Stale file loads cannot replace a newer edit.

### Life Chapters

Choose an inclusive range and **Add accounts in period**, optionally including undated accounts. Add or remove individual records. Dated accounts precede undated and unavailable ones. **Save chapter file** downloads a `.chapter.json` with a name, range, workspace, generation and up to 100 record IDs. Open the same file from the timeline to focus on that chapter.

### Weekly journal

Choose a starting day and generate a draft for that day and the following six. The draft separates saved reflections, dated accounts and undated accounts saved during the week. It labels incomplete material, sources and the browser time zone. Edit the title and body and save a private `.journal.json`. The limits are 256 KiB, 64,000 body characters and 30 sources.

Open the downloaded file to check the save. The unsaved journal warning stays active until the copy is reopened. Browser warnings cannot protect against every crash or forced shutdown. If a source leaves the view, the journal hides its text and retains edits in memory. An extra confirmation allows recovery to a private file.

### Curated walks

Name the walk and choose **Add stop** to include an account or media item. Adjust the order, then **Start walk**. **Save walk file** downloads a `.walk.json`. **Open walk file** resolves its ordered references in this workspace and generation.

## Photos and recordings

Choose **More → Photos & recordings** to search available filenames, captions and transcripts. Use the arrow keys to move between items and Escape to close the viewer. Gallery thumbnails load as needed. The gallery prefers stripped copies and has a 256 MiB ceiling. The offline `--originals` option may reveal location or device metadata. See [Visual memory](visual-memory.md).

## Preservation

Inspect review flags, missing references, withheld media, incomplete previews, missing dates and groups of identical complete text. Counts cover the selected snapshot. Review candidates individually. The page never merges, deletes or restores data.

Backup status starts unknown. Where the browser supports folder selection and Web Crypto, **Check folder locally** compares a selected bundle's workspace, generation, manifest, inventory, section counts, byte lengths, line counts and SHA-256 digests. It reads up to 4,096 chunks and 2 GiB on this device. No files are uploaded. Pasting the native verifier's short JSON report only compares identity and reported counts. Neither check establishes freshness, authenticity or a successful restore. Use [Garden backups](garden-backups.md) for native verification and recovery.

## Curate an account while reading

In a live reading, **Mark as keepsake** sets an account aside from ordinary recall. **Release keepsake** makes it eligible again. A newly hidden account leaves the current selection. Enable **Include keepsakes** to find it again. Save or clear an event date separately. Clearing an override leaves a source conversation's date intact.

These owner settings preserve the original text, authorship, revision and timestamps. A stale save requires review of the current state. After a lost response, **Check save** resends the identical operation for its immutable receipt. Browser session storage is required for edits. A backup carries the settings. Restore starts fresh counters in a new generation. Offline snapshots remain read-only.

## Check connected apps

Under **More → Agent trust**, check the owner's version, build identifier and executable checksum where available. A build may include local changes beyond its source commit. Refresh to see each app's last request and successful record read during this service run. Use **Recall preview** to inspect results under a grant and profile without changing observed activity. This page also manages attachment trust. **More → Attachment review** opens the separate owner review surface. These controls require the running owner with attachment support.

## Local access

The embedded server listens on loopback, checks Host and Origin and enforces a local content policy. The launch fragment is exchanged for a browser session and removed from the address bar. An offline launch link is single use. The live link works until the service exits. Protect it like any other private owner credential.

For a read-only preview against a compatible running owner, `node web/garden/preview-live.mjs` serves the bundled page on loopback port 49568. It proxies the session exchange, reads and full-search requests only. Older owners may lack search and classification fields. The Windows defaults use the installed paths. Custom installs take endpoint and executable paths in that order. Close the preview when finished.

## Trying it without real data

Use the Node version in `web/garden/.node-version`. From `web/garden`, run `npm ci --ignore-scripts` and `npm run dev` for invented records. Add `?records=12` for a smaller set. Try **blue ticket**, open the saved reflection, then choose **Walk there**. Run `npm run sample -- <new-file.html>` to create a standalone file with the same invented data and network requests disabled. Production builds exclude the demo.

For synthetic native fixtures, set `MOTHER_EXPLORER_DEMO` to a new file in an owner-private temporary directory and run `cargo test --locked --test garden_explorer demo -- --ignored` at the repository root. Set `MOTHER_EXPLORER_DEMO_RECORDS` to choose the count. The reader fixture uses `MOTHER_READER_DEMO` and `--test garden_reader`. Keep fixtures and backup bundles outside Git.

## What is ours and what is borrowed

The illustration in `src/garden/lake.js` and generated landscape in `src/sanctuary/` are original Garden art. The walk uses three.js and the existing Garden appearance seeds. The previous Painted Valley implementation by @blendi on Patch remains historical source with its attribution. Its drawing code, worker, models, textures and recordings are excluded from the embedded app and standalone sample. The new walk has no recorded soundscape.

## Rebuilding the page

From `web/garden`, run `npm run build` then `npm run check`. The check tests the frontend, rebuilds the assets and fails on missing, added or changed output. Commit the rebuilt `assets/garden-explorer/` files alongside the source. Keep runtime file names in sync with the allowlist in `src/explorer.rs`. The executable embeds the page and needs only Cargo to build. See [Garden verification](garden-reborn-verification.md) for the acceptance evidence.
