# Memory Garden

The Garden opens at the rose arch. Select a flower to read its memory, press **C** to explore a connection, or press **Q** to ask a question. Choose **Today** in the toolbar for a daily selection or the open book for the **Reading room**. Only the walk needs WebGL 2.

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

Use each launch link once. You can refresh an open Garden while its session is valid. Opening a new link in that tab replaces the earlier session. If the link has expired, get a fresh one from the running owner. A refused live reading replaces the preview with a message and discards attachments still loading for the expired session.

### Offline snapshot

With the owner stopped, run `mother garden explore --db <garden.redb>`. The command reads the snapshot, releases the database and serves the page until you press Ctrl+C. Open the printed link once or add `--open`. Repeat the command for a new snapshot. Use `--limit <1-2000>` to change the default 500-record limit.

Both modes require an existing native v1 view. Graph-only objects, inbox proposals, the persona and credentials stay outside the view. See [Garden service](garden-service.md) and [Living Memory Graph](living-memory-graph.md).

## Choose what to read

The Garden shows saved memories and reflections. Working notes, handoffs, tasks, actions, standalone decisions and artifacts stay outside the walk, Today, the timeline, the Reading room and Ask. The same rule applies to offline snapshots. Connected assistants can still [recall working memory](memory-spaces.md#recall-by-purpose) with the appropriate grant.

Use **Visibility** and **Sensitivity** separately or together to narrow the Garden, Today, Reading room and questions to matching memories. Today applies the filters before looking for connections or choosing a story. These are owner browsing filters. They do not create a safe export. A linked reflection has its own labels. Open it to change its settings.

In **Memory settings**, select **Private**, **Shared** or **Public** and **Sensitive**, **Non-sensitive** or **Unclassified**. **Save privacy** records the owner's decision for the current revision without editing the original. A new revision returns to Private and needs a fresh review, except when you approve a change that only touches [tags](memory-tags.md). Then your decision stays in place. A sensitive flag always carries forward. The reader recognizes older standalone `Privacy: PRIVATE, SENSITIVE.` headings and retains the original in **Sources**.

Saving Private, Sensitive or Unclassified blocks shared readers. Only Shared or Public paired with Non-sensitive permits a separately granted shared reader to read that revision. Public never publishes a link. Owner and companion permissions remain separate. For compatibility, unmarked memories display Private and Unclassified by default and still honor explicit record grants until a privacy choice is saved. Review those grants before sharing.

**Area** filters memories by context. In the Reading room and on small screens, open **Filters** to see these choices. A story about the first printed proofs arriving can appear under **Work**. A reminder to pack oranges for the ferry stays outside the Garden even when it belongs to **Personal**. The owner service applies the [memory space](memory-spaces.md) filter before counting, paging or choosing pinned records. It also omits earlier working notes from the revision excerpts. The originals remain in the store.

### Living memories, archives and consolidation

The live **Reading room** starts in **Living Memory Garden**. Use the collection picker below the search box to open **Historical Archive** or **Consolidated records**. Existing area, privacy and keepsake filters still apply. The consolidated view includes restored records that retain a primary link. The snapshot history checkbox only applies to the living view.

Open the full record and choose **••• → Memory settings → Archive memory**. Give a reason and optionally select a primary memory from the current view. Review the consequences and choose **Confirm archive**. The record leaves the walk, Today and ordinary recall. Open it in **Historical Archive** to see the reason, follow **Consolidated into**, or choose **Restore memory** in the same settings and confirm. Restoring keeps any primary link. Neither action edits the story, original dates, revisions or approved attachments.

**Sources** shows the original wording and revisions of the record you opened. **Historical Archive** finds records deliberately set aside. Read [Memory archival](memory-archive.md) for the MCP operations, owner review and backup rules.

## Today

See the sample Garden on [desktop](garden-today-desktop.png) and [mobile](garden-today-mobile.png). The [verification notes](garden-memory-results.md) describe the synthetic walkthrough and the limits of the suggestions.

Select **Today** in the walk toolbar (the calendar on small screens), use the main navigation, or open `?view=today`. Choose **Explore** to look back on a person, project or `#tag` using up to 120 characters. **Clear topic** returns to the daily selection. **Area** and **Include keepsakes** apply throughout.

- **On this day** appears when an account's event date falls on today's month and day in an earlier year. It shows up to three, most recent year first. An event on 29 February returns on 28 February in years without a leap day. Save dates and assistant interpretations never count.
- **Rediscover** offers a story for the local calendar day, favoring dated accounts, episodes, preferences and possible commitments. It skips the stories already shown in **On this day**. The page remembers up to 50 recently opened record IDs in this tab to give other stories a turn. Reloading forgets that list. Reflection uses a different account from Rediscover when one is available.
- **Connections** brings related accounts together. Try **Over time** to compare accounts on different event dates. **Recurring themes** and **Commitments** offer other ways to explore when evidence is available. Select an account and use **Previous** or **Next** in the reader to compare the originals.
- **Reflection** offers a question and its sources. A suggested connection or an open task alone cannot establish how you felt, what changed or whether you made a promise. The labels distinguish your account, saved sources and assistant interpretations. **Saved** marks a recording date.
- **Tend** offers records to review in **Sources**. In the live Garden, expand **Request an inbox proposal** on a suggestion with one or two sources to copy a request with its source IDs and revisions. You decide whether to give it to a connected assistant. [Review the proposal](living-memory.md) before approving anything. When memories in the view have no tags, Tend lists up to six of them with a request for topic tags. Each suggestion arrives in your inbox separately, and the next six appear once you approve some. Today never submits proposals or rewrites records.

If you leave Today open overnight, it checks the local date each minute and when you return to the tab. It keeps your topic, filters and unfinished search text. It waits while you read a story, focus a suggestion or keep a review request open.

The live Garden sends the topic, date, filters and visible recent IDs to the running owner in an authenticated `POST /api/garden/today`. Each source must match the revision visible in this snapshot. If it changed, reload before reviewing. Offline and sample Gardens use a smaller set of local rules on the available previews, tags, links and event dates. Some sections may be absent in a short or filtered selection.

## Ask your Garden

Choose **Ask** or press **Q**. In the walk, **/** works too. The walk pauses while the panel is open. **Recent memories** shows up to 24 eligible records in the current view, newest save first. **Try a question** offers examples.

For a live hybrid search, Ask counts **Suggested sources** across the pages you have loaded. **Possible lead** explains what is missing, such as a name, time or exact code. If the page offers only leads, open a likely original or try a different question before relying on it. A suggested source that only shares words with your question says so. It may not hold the answer.

Try “What colour is my bike and how much did I pay for it?” For some two-part questions, a suggested source can show which part it covers. If two distinct passages come from one memory, Ask numbers them in question order, even if they appear in reverse order or late in the story.

When **Ask separately** appears, open it and choose either question to search with the same filters. You can switch to the other part or choose **Both questions** to run your original search again.

If nothing matches, **Try a word** offers up to four words from your question. For instance, choose **bike** to find accounts that use different phrasing. The search keeps your filters. You can return to the original question. Ask only runs a follow-up when you choose it.

**Check the original** flags possible mismatches. A timetable might describe the outbound journey when you asked about the return, or a note might mention a date without a clear amount. These warnings leave the suggested sources in place. A missing warning does not establish that a source answers the question.

Ask flags conflicting or tentative details and assistant interpretations. If several visible accounts give the detail, compare the originals. Changing **Area** or a privacy filter also changes which accounts take part in the comparison.

Enter a question or phrase and press **Enter**. Select a passage to read its account and sources. Close the reader to return to your results, or choose **Visit in the Garden** next to a result to go directly to its flower. **Escape** closes filters first, then the panel. Use `?view=ask` for a direct link to the panel or `?view=read` for the Reading room.

- Change **All areas** to narrow the search. Ask always excludes keepsakes. Under **Filters**, use **My accounts** for the owner's perspective when searching memories. **Words only** turns off local similarity matching.
- Under **Filters**, change **Any time** to **Date range** or **Compare periods**. The displayed start and end dates are inclusive. A record needs an event date to appear in either window. Ask checks each date against its column and keeps the counts consistent across pages. The date it was saved cannot establish when an event happened.
- **Show more** continues the current ranking. If the connection drops, **Try loading more** retries the same page and keeps earlier results visible. Search again if you change filters or the Garden changes between pages. If access expires, Ask clears the results and recent titles. Open a fresh link.

The [question engine](memory-query.md) finds relevant accounts. A match alone cannot establish a fact or explain what changed. Questions go to the running owner through an authenticated, same-origin `POST /api/garden/query`. They stay out of the address bar. Offline snapshots and the standalone sample search the available preview text for matching words in this tab. They may miss passages outside the snapshot.

## Find a moment

In the [desktop Reading room](garden-room-desktop.png), the memory list and story scroll separately. On a [phone](garden-room-mobile.png), tap the list icon or the search field to browse. Choosing a memory closes the list and brings the story into view.

The row below search shows the result count and the source. A checkmark appears beside the open memory. If you see **50 of 83**, choose **Show more records** to load the next page.

Press **/** to focus search. Enter distinctive words, move through the results with the arrow keys and press **Enter** on a result to focus the story. The Reading room shows the whole story, up to the first 24,000 characters. Matched words are marked in the title and story. If the first one is below the fold, choose **Show in story**. Use the left and right arrow keys, or **Previous** and **Next** below the story, to move through the results. Choose **Open full record** for memory settings, sources and the larger reader.

Open **Filters** to choose an area, visibility, sensitivity, keepsakes, writer or snapshot history. Switching snapshot history on or off keeps the current memory and reading tab when that memory appears in the refreshed results. **Reset filters** keeps your search words and tags.

- **Live Garden** reads eligible current titles and full content from the owner. It applies the selected area, keepsakes and record filters before pagination. Each meaningful clue word must match. Regular English endings count, so “ferries” finds “ferry”, but the spelling you typed ranks first. Capital letters make no difference. Exact phrases, words in titles, pins and recency affect order. A blank clue browses all eligible records. A clue made only of ignored words returns no matches.
- Search requests use an authenticated, same-origin `POST /api/garden/search` with a JSON body up to 4,096 bytes. Clues are limited to 320 UTF-8 bytes. The UI loads 50 results at a time. Each page reads the current store. Concurrent changes can shift page boundaries. Repeating the search refreshes the results.
- **Show snapshot history** includes retired and review-needed rows in the selected snapshot. History and offline search use the same whole words, English endings and phrase ordering as the live reader. They search the available previews, which can omit a passage or a whole record. An incomplete conversation can still match by title. Older revision bodies stay out of search. Errors are labeled separately from empty results.
- When a clue matches text that is not in the story on screen, **Matched** quotes the passage. Browsers without the CSS Custom Highlight API still list the matched words and offer **Show in story**.
- Each snapshot holds up to 500 pinned and recent records by default, the first 4,000 UTF-16 units of each account and up to 20 revisions. The timeline, library, letters and preservation views describe that selection. The walk can also include loaded search hits. The reader fetches the full saved reading and up to 100 revisions by ID. The offline snapshot has a 64 MiB budget for full readings. Missing readings fall back to an explicitly partial preview.
- The visible reading room and walk check the live snapshot about every five seconds. Open questions, readers, media and editors keep their place. Save your files before reloading to pick up other changes.

Assistant retrieval is evaluated separately. See the [ranking experiment](garden-ranking-check.md) for the measurements behind keeping the existing similarity floor.

## Browse personal and work records

The Garden leaves recognizable engineering logs out of the walk, timeline, reader links, Reading room and Ask. This applies to old and new entries before paging. Compiler fix reports, pull request merges and MCP bridge restarts can stay in project history without crowding out an account of celebrating a first release. The original records, links, revisions, assignments and grants remain intact.

The filter looks for English operational wording and project handoff details. It can miss a report or mistake an experience for one. A technical word or an agent name alone does not exclude a memory. An explicit **Personal** or **Mixed** classification on the current revision keeps it visible, subject to the usual access, area and keepsake rules. Use the owner's classification controls to restore a misidentified story. Authorized agents can still find project records by ID, through a targeted project search or by requesting checkpoints explicitly.

**Area** follows the owner's explicit classification for the current record revision. Choose Personal, Work, Mixed or Unclassified. An absent or outdated classification stays unclassified. The page never guesses an area from the text. **Include keepsakes** starts off. The owner can enable it to inspect set-aside accounts.

The owner service checks references and record IDs in source addresses, including indirect dependencies beyond the current snapshot. Selected areas exclude records that depend on a different area or an unavailable current source. Hiding keepsakes also hides their dependent accounts. Linked readings, reflections and media follow the selection. Unlinked media has no area and appears only in All areas.

These are browsing controls within an owner-authorized page. They do not change the store, create separate workspaces or grant access to a harness. The owner snapshot can contain records outside the selected area. Keep the page private. In the Reading room, use **Tools and settings → Agent trust** for app permissions.

## Reading a memory

The [Garden memory format](memory-format.md) keeps the story first. In the full reader, open **••• → Source & timing** for the reported period, time zone, source, copyable addresses and save time when available. A **Dated** label comes from the writing or an older title. Only explicit event dates affect the calendar. The **Sources** view keeps the original wording.

In **Reading room**, type `#` for tag suggestions from the visible snapshot. Combine tags and words, such as `#workshop #community lantern`. Each result must match both tags and the word. Click a tag below a title to search for it. The **Sources** view shows alternate names. See [Memory tags](memory-tags.md) for saving and reviewing them through an agent.

- **My Memories** shows the stored account with its capture basis and writer. An owner statement may be paraphrased. Saved conversation excerpts show the recorded speakers, with any corrections first.
- **Mother's Eyes** shows saved interpretations that reference the account, or the reflection itself. It names the writer when recorded. Review status refers to the particular revision. An empty lens means the view has no such reflection.
- **Sources** shows the saved title, original text, provenance, links in this view, revisions, gaps and the original record ID. Source addresses can be copied and are never opened automatically.

Reading titles leave off familiar catalog labels such as `Owner preference |`. The reader keeps your paragraph breaks and adds space between sentences in long blocks of prose. **Original reflection & sources** shows the stored wording, including the full title and any older dateline. Partial readings label the excerpt. Opening a memory never rewrites it. To revise a reflection with your agent, use the [re-gardening prompt](regarden.md).

A shaded row with a checkmark shows the current memory in both the sidebar and the full reader’s list of nearby titles. A date marked **Saved** gives the save date when no event date is known. Links below the text tell you which record mentions the other. Follow a link and choose **Back to** to return to your place, including any open source notes.

The Reading room starts with light text on black. Use the half-circle button to switch between light and dark. Choose **Aa** in the Reading room or the full reader to change text size, serif or sans serif type, and line spacing. Both views share those settings. The browser remembers your choices when local storage is available.

In the full reader, choose the current perspective at the top to switch between **My Memories**, **Mother’s Eyes** and **Sources**. With a perspective focused, use the arrow keys, Home or End. Use the expand button for full-screen reading. It hides the date, location and any open 3D view. Press it again to restore them without losing your place. **•••** opens memory settings, tags and available source details.

Longer stories show a reading time beside the date and a thin progress line at the top. If you leave one partway, **Continue where you left off** takes you back to the same paragraph in either view. This tab remembers up to 50 places and forgets them when you reload. Reaching the end clears the place. The width of a line follows the text size.

Approved pictures open below the story as you reach them. Recordings and videos wait for a click, and so do pictures on a memory marked **Sensitive**.

The end of the story names the previous and next memories. Choose the page count to browse nearby titles. Escape dismisses an open menu first. Choose the back arrow or press Escape again to leave the reader. The Garden session stays in tab storage when available.

## Walking

The walk is the default. From the Reading room, choose **Garden walk** to return. A link can also include `?view=walk` before its fragment. The 3D code loads on demand. If WebGL is unavailable the page returns to the reading room. Use `?view=walk&nowebgl` to exercise the fallback.

Walk beneath the rose-covered arches with **WASD**, or click a spot on the path. The garden finds a route around the columns, planted borders and statue. Press **Escape** to stop, or take over with the keyboard. Drag or use the arrow keys to look around. Scroll to zoom, hold **Shift** to walk faster, and press **Home** to return to the entrance.

Choose **Endless paths** or press **P** to stroll out through the roses. Press **P** again to stop, or drag and walk to take a different turn. With reduced motion, each press moves to the next stretch of path. The house button returns you to the entrance.

Open **Beyond the gates** in the garden menu to visit the rose meadows, orchard, bluebell wood, sunlit fields or lily pool. Wind your way back to find the same landmarks. These outer paths are scenery. Your memory flowers stay in the original garden, and **L** opens the book wherever you are.

Click the six-winged M.O.T.H.E.R statue under the trees to walk to her, or choose **Statue court** from the garden menu. Face her from the front. When the prompt appears, hold **E** or press and hold the statue or the prompt for 0.8 seconds. The pearl lights up and the glow spreads across the wings. Release early or walk away to cancel. This greeting stays in the walk. It opens no conversation and saves nothing.

Open **Controls** or press **?** to change walking speed and look sensitivity, invert vertical drag, or turn off click-to-walk and memory markers. The browser remembers these settings, the light and your choice of titles or markers when local storage is available. **Reset controls** restores the controls. The walk still starts in silence. On a touchscreen, slide the thumbstick to move and swipe the view to look around. **Escape** closes a panel or opens the garden menu, where you can change the light, jump to a bed, or open the reading room and gallery.

Choose **Scenery only** in the menu or press **F** for an unobstructed view. The memory plants and controls disappear while you look around. You can still walk with **WASD**, turn and zoom. Tap the view or press **F** or **Escape** to bring the memories back.

### Sound

The walk starts in silence. Open **Garden menu** and choose **Play piano** to hear *The Long Way Home*, a two-minute piano piece that repeats. **Pause piano** holds your place. You can turn on **Garden sounds** independently. Each has its own volume slider. In browsers without Web Audio, only the piano controls appear.

Walk to hear soft footsteps, visit the lily pool for water or greet the statue for a chime. Birds give way to crickets as the light changes. Opening a memory or hiding the tab pauses the sound. The walk resumes it when you return. Leaving the walk ends playback.

The recordings and synthesized sounds stay on your device. The Garden loads the piano from its own bundle when you press play. The standalone sample includes the same music.

### Follow the butterfly

At the entrance, select the blue butterfly or press **G** for a walk through up to three memories. You can also start from the garden menu, or select an eligible memory and press **G** to begin there. The guide follows the current filters across pages. It skips keepsakes, including when you have enabled them for manual browsing.

The first stop favors a pin. Later stops favor saved links. If the connection is a tag, date or other shared detail, the caption names it and the earlier memory. An independent stop is marked **A different memory**. Choose **Read** to linger or **Next stop** to move on. Use the left and right arrow keys to move between stops or **G** to advance. Press **Space** or choose **Skip ahead** to land immediately. Reduced motion skips travel automatically. Press **Escape**, drag or start walking to leave the guide.

Choose **Finish walk** to see the flowers and stones together in a temporary planter. Point at a flower or focus its title to move the butterfly. Select either to revisit that memory. **Another walk** favors a new starting point. The trail lasts only in the current Garden view and changes no saved records.

### Finding memories

Nearby titles start visible. A thin line points from each title to its flower. A star marks a pinned memory. Use **Hide titles** in the garden menu or press **H** to switch between titles and small markers. Select the location at the top left to see what grows in each bed and how many memories are there on the current page.

Look toward a memory flower or its companion to light its petals and see drifting pollen. A pointer over a plant or keyboard focus on its marker takes priority. **E** chooses the glowing pair. The light works with markers turned off. You can select a plant directly even when nearby flowers crowd out its label.

Selecting a flower shows its title and the opening words of the story. Memories marked **Sensitive** show only the title. Choose **Read** to open the story. Choose **View in 3D** above the title to see the selected flower, then **Hide 3D view** to return to the text. The arrows below the story follow the walk's filtered order, including across pages. Press left and right while reading to move between them. Linked accounts outside the filters open in the regular reader. **Escape** returns to the last selected plant.

Hover over the flower, tap it or focus it with the keyboard to reveal its controls. Drag across the flower to turn the camera. Use the controls in the frame to zoom, reset the camera or pause and resume motion. For keyboard control, focus the flower, turn with the arrow keys, zoom with **+** or **−**, and press **Home** to reset the angle and distance. The light button cycles between daylight, sunset and moonrise without closing the reader. Your walking position stays put.

See the same sample memory in the [desktop reader](garden-reader-desktop.png) and the [narrow reader](garden-reader-mobile.png).

Butterflies visit the entrance and circle the statue by day. Fireflies appear among the roses at dusk. Wildlife stays out of the reading view. The system's reduced motion setting keeps the plants, light and wildlife still.

Up to two cuttings grow at the entrance from the current page, with pinned memories first. Each opens the same record as its original plant. Closing a selection restores your view. Starting to walk from a selection continues from that plant. Away from the statue prompt, **E** visits a nearby memory or opens the book when none is in view. Once selected, use left and right arrows to browse, **Enter** to read, or **Inspect** to rotate a close-up. Choose **Companion** to see its partner.

The book button or **L** opens Memories. Search titles and `#tags` within the current selection. Rose walk holds pinned accounts, East arbor holds saved reflections, and Sun court holds stories about work. Fern walk holds visible keepsakes. Other memories grow in North grove. The same ID keeps its appearance across visits. Filter by area, keepsakes, location, pin or month. You can order by recorded or event date and browse up to 96 records per page.

### Following connections

A link count on a marker shows how many other eligible memories connect to it in the current walk. Select the plant and choose its path count or press **C**. Two plants appear together. The first is the current memory. The second is the candidate, with a short explanation of the link.

- **Saved link** uses a gold trail for a reference in either direction. The description identifies a reflection, its source or a direct reference when possible.
- **In common** uses a sparser blue trail for a shared tag, an explicit person, place, topic or subject label, or the same event date. A common detail alone cannot establish that two accounts describe the same event.

Use the left and right arrows to compare other connections. **Visit memory** follows one, even onto another page of the filtered walk. **Back to** retraces the path. **Escape** closes the comparison. Changing filters removes unavailable steps. The walk keeps this history in the open view and never writes a relationship to the store.

## Timeline

The timeline groups active memories by year. An event date places a memory first, and an owner-set date takes precedence over a preserved selected conversation's date. Without one, the memory goes under the first date written in its story and says **Written in the story**. The rest stay under **Undated**.

A written date can be a full day, a month or a year, such as “14 March 2024”, “June 2025” or “since 2023”. The **When** line in [Details](memory-format.md) comes first, then a dated title, then the story. The timeline reads English month names, ISO dates and Chinese or Japanese dates. It leaves out assistant interpretations, saved conversations and dates later than the last save. The first date in a story can belong to a side remark, so open the memory to check. A written date never counts as an event date in Ask, **On this day** or comparisons.

Filter by year, chapter file, linked media, saved reflections or labels supplied in the source. The page recognizes explicit Person, Place, Subject and Topic lines and named conversation speakers. It does not infer relationships. Open an account to check the exact source.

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

In a live memory open **•••** and choose **Memory settings**. **Mark as keepsake** sets an account aside from ordinary recall. **Release keepsake** makes it eligible again. A newly hidden account leaves the current selection. Enable **Include keepsakes** to find it again. Save or clear an event date separately. If the story contains full dates and has no event date, **Written in this story** offers up to three of them. Choosing one fills the field. Nothing changes until you select **Save event date**. Clearing an override leaves a source conversation's date intact.

These owner settings preserve the original text, authorship, revision and timestamps. A stale save requires review of the current state. After a lost response, **Check save** resends the identical operation for its immutable receipt. Browser session storage is required for edits. A backup carries the settings. Restore starts fresh counters in a new generation. Offline snapshots remain read-only.

## Check connected apps

Under **More → Agent trust**, check the owner's version, build identifier and executable checksum where available. A build may include local changes beyond its source commit. Refresh to see each app's last request and successful record read during this service run. Use **Recall preview** to inspect results under a grant and profile without changing observed activity. This page also manages attachment trust. **More → Attachment review** opens the separate owner review surface. These controls require the running owner with attachment support.

## Local access

The embedded server listens on loopback, checks Host and Origin and enforces a local content policy. The launch fragment is exchanged for a browser session and removed from the address bar. An offline launch link is single use. The live link works until the service exits. Protect it like any other private owner credential.

For a read-only preview against a compatible running owner, `node web/garden/preview-live.mjs` serves the bundled page on loopback port 49568. It proxies the session exchange, reads and full-search requests only. Older owners may lack search and classification fields. The Windows defaults use the installed paths. Custom installs take endpoint and executable paths in that order. Close the preview when finished.

## Trying it without real data

Use the Node version in `web/garden/.node-version`. From `web/garden`, run `npm ci --ignore-scripts` and `npm run dev` for invented records. Add `?records=12` for a smaller set. Press **Q**, try **blue ticket**, then choose **Visit in the Garden**.

Run `npm run sample -- <new-file.html> --read` to create an offline Reading room with 12 invented records, including one keepsake. Use `--walk` instead to start at the entrance with 14 sample records. Select **The last ferry** and follow its link to **A little longer on the pier**. Choose the **Work** area to find **The first field notebook**. Omit both flags or add `?records=420` to try a larger garden. Production builds exclude the demo.

For synthetic native fixtures, set `MOTHER_EXPLORER_DEMO` to a new file in an owner-private temporary directory and run `cargo test --locked --test garden_explorer demo -- --ignored` at the repository root. Set `MOTHER_EXPLORER_DEMO_RECORDS` to choose the count. The reader fixture uses `MOTHER_READER_DEMO` and `--test garden_reader`. Keep fixtures and backup bundles outside Git.

## What is ours and what is borrowed

The walk builds its connections in `src/eden/paths.js` and draws their trails in `src/eden/pollen-path.js`. The first-person walk in `src/eden/` loads Three.js and the Blender scene on demand. Cycles supplies baked indirect light. The browser renders the scene, shadows, mist and individual memory plants locally. See [Making the rose garden](garden-art.md) for the editable source and [Garden credits](../web/garden/GARDEN-CREDITS.md) for the CC0 figure, foliage and textures. No model or texture requests leave the device.

The historical Sanctuary and Painted Valley renderers remain in source with attribution. The walk reuses stable appearance seeds, date rules, record filters, the ambience synthesizer and five grass footsteps. The optional Painted Valley field recordings stay outside the bundle.

## Rebuilding the page

From `web/garden`, run `npm run build` after editing the page. The build validates the bundle in a temporary directory and updates only changed files in `assets/garden-explorer/`. Unchanged files keep their timestamps so Cargo can reuse the previous build. Keep runtime file names in sync with the allowlist in `src/explorer.rs`.

Run `npm run check` to test the frontend and verify the embedded files. If the files are stale, the check refreshes them, lists the differences and exits with an error. Review the changes, rerun the check and commit the generated files alongside the source. The executable embeds the page and needs only Cargo to build. See the [rose garden checks](garden-art.md#recheck-a-change) for the current walk. The [earlier verification report](garden-reborn-verification.md) covers the preceding version.
