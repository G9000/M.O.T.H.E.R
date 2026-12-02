# Memory garden explorer

A way to walk through what M.O.T.H.E.R holds, with explicit owner curation in the live reader. The place is one painted hill with a great tree on its crown. A footpath leaves the tree and winds down the hill in a spiral, and **the path is time**: the newest record stands where the walk begins, and every step along the path is a step further back, to the first record beside the pool at the path's end.

A wisteria arbor stands between the lantern ring and the first turn of the path. Above the ring, the old cherry spreads from eight buttress roots into a broad crown of flowering boughs. Five-petalled blossoms hang from the outer twigs. Choose **Blossom tree** beside **Walk the garden** for a view of the whole tree, or **Walk here** to stand under the branches. Select **Cherry blossoms** in the atlas to orbit the low, Blender-modeled branch at petal height. Water lilies float in the shallows beside the photo grove.

![The central cherry tree with its broad flowering crown, hanging twigs and exposed roots](garden-blossom-tree.jpg)

Choose **Bark close-up** in the atlas to examine the cherry's peeling grain, horizontal cork marks and lichen. Rotate the view or change the time of day to see the surface catch the light.

![The same trunk before and after the bark texture update](garden-bark-detail.jpg)

The cherry canopy carries clusters of five-petalled flowers on short spurs. In **Specimen lens**, look for a poppy's dark centre, feathered tulip petals, gold markings on irises and pale rings around foxglove spots. Seeds still determine individual colour variation.

![The same cherry canopy, tulip, iris and daisy before and after the flower texture update](garden-petal-textures.jpg)

A domed glasshouse rises from the pool. Its brass fanlights and tinted panes catch the daylight, and the glass takes on a warm glow at sunset. The pool reflects its dome and palms from the current viewing angle. The illustration on the loading screen and the Reading Path uses the same architectural model.

Each record has a numeric garden seed derived from its ID. The seed chooses a daisy, tulip, poppy, bellflower, sunflower, rose, river stone or slate cairn. It also determines colour, proportions, orientation and petal curvature or stone markings. Two memories can take different forms. Editing a record or pinning it preserves its seed. Pinned specimens stand beside a lantern near the entrance.

The same seed grows a companion beside each original specimen. Look for rounded heads of hydrangea, layered camellia blooms, winterberry branches, bearded irises, foxglove bells and lavender spikes. Each has three branching or flowering patterns and a seed-selected palette. Both plants lead to the same memory. The record card lets you inspect either one, and the reader's Archive shows both names and the seed. Map colours and filters indicate record kind.

![Seed-grown hydrangea, camellia and winterberry above bearded iris, foxglove and lavender](garden-companions.jpg)

Choose **Specimen lens** beside **Walk the garden** to inspect the actual plant or stone on the path. **Next** cycles through different families first. Use the rotation and time-of-day controls to see the petals and mineral grain under changing light. **Whole specimen** also shows the foliage and stem. The same lens opens from a record’s card.

![The same poppy and river stone before and after the material update](garden-materials.jpg)

![Six sample memory seeds rendered as two poppies, a bellflower, a river stone and two slate cairns](garden-seeds.png)

Each record's flower stands in a small clump of smaller blooms of its own kind, away from the path, so the path runs between full borders. A flower stands taller the more often its record has been revised. Retracted, superseded and cancelled records are grey and low; tasks in progress or blocked, and actions pending or unknown, slowly pulse. A wooden signpost beside the path marks where each month begins, and the month you are walking through is shown at the bottom left. The path is as long as the records need, so the hill grows with the garden. The garden opens in the gold light of a summer evening and stays there; the lanterns' windows glow, and fireflies come out over the flowers as the sun goes down.

## Open it

From the repository root, run `cargo garden` to open your existing Garden in the default browser. The command reuses a running Explorer or starts the owner for a configured, stopped Garden.

### Use explicit paths

When you pass both paths to `cargo garden`, the running owner must verify the pair. If an older owner cannot verify it, restart that owner with an updated `mother` binary or use the endpoint directly as shown below.

Add `--explore` to the owner service's startup command to keep the Garden open alongside your connected apps:

```powershell
mother garden service --db <garden.redb> --endpoint <service.json> --explore --open
```

Use your existing database and endpoint paths. The service prints its usual endpoint descriptor, then a separate JSON line with the Garden URL. Once it is running, open or reopen the Garden at any time:

```powershell
mother garden explore --endpoint <service.json> --open
```

Leave out `--open` to print the URL. The browser gets read-only snapshots from the owner's existing database handle. It checks for changes every five seconds while the tab is visible and you are walking or free from an open panel. If growth needs a longer path, the page repaints the hill after you stop walking and restores your position when session storage is available. The live Garden shows up to 500 records, following the usual pinned-first ordering.

To see newly built artwork with your live records while an older owner is running, run `node web/garden/preview-live.mjs` from the repository with Node 22 or later. It opens the browser on loopback port 49568 with the graphics in `assets/garden-explorer` and reads from the running owner's Explorer. Leave the terminal open while walking. On Windows it uses the standard installed paths. For a custom installation, pass the endpoint path and executable path as its first and second arguments.

The offline snapshot command is still available:

```
mother garden explore --db <path to the garden database>
```

The command prints one line of JSON with a `url`, then keeps running until you press Ctrl+C. Open the link in a browser on the same machine. Add `--open` to have the default browser opened for you, and `--limit <1-2000>` to change how many records are shown (default 500: pinned records first, then the most recently updated).

The offline command opens the database directly. Use it when the owner service is offline. It reads one snapshot and releases the file straight away. Run the command again to refresh an offline snapshot.

The database must have the v1 view enabled (`garden compat-init`). Other graph-only objects, proposals waiting in the inbox, the owner persona and credentials are not part of the snapshot.

Attached photos, recordings and videos from [visual memory](visual-memory.md) are shown in the photo grove. Stripped copies are preferred, and the gallery holds at most 256 MiB. To show originals with embedded location or device data, use the offline command with `--originals`. The offline command's JSON line reports `images` and `withheld`.

Use the [Living Memory Graph](living-memory-graph.md) to follow directed relationships and review source evidence for an authorized graph representation of a memory.

## Walking

- Choose **Walk the garden**, or click the picture, to begin. The mouse looks, `W A S D` move, Shift runs, Space jumps. Esc gives the mouse back.
- Look at a flower within a few steps and press `E`, or click, to open its card: text, status, handoff, next step and linked records. Linked records are buttons that take you to them. **Read this memory** on the card, or `R`, opens the reader (below).
- Type in **Search the garden**, or press `/` to focus the search box. Every word must appear in a record's title, text, status or kind. Found flowers are lit and a soft light hangs over each, the rest fade and shrink back into the meadow, and Enter stands you beside each found flower in turn (Shift+Enter goes back). Esc clears the search.
- A record's card shows the records it names and those that name it; threads of light run from its flower to theirs while the card is open.
- Open **Filters** below the title to see the flower legend and counts. Select a kind to set it aside or bring it back. The harness menu keeps only records that harness wrote or revised, and "Set aside retired records" does what it says. Set-aside flowers stay where they are, faded.
- The timeline at the bottom shows the garden as it stood on any day: later flowers are not yet grown. ▶ replays the garden growing to today.
- The map at the bottom right (larger while you hover it) shows the contours of the hill, the pool, the path, each record and the direction you face. Click a dot to walk to that record.
- **Garden atlas**, beneath the map, opens an aerial view sized to the current garden. Choose the arbor, blossom tree or glasshouse for a closer view. Rotate left or right, or select a time of day to change the garden light. **Walk here** moves you to the selected landmark, with the glasshouse viewed from the bank. **Back to walk** or Esc returns to your previous position.
- **The photo grove:** each attached photo, recording and video stands on a wooden easel in a ring round the pool at the path's end, its picture facing the water. A video shows a frame from its first seconds, and a recording a painted stand-in. Look at one and press E, or click, to open the viewer: the item large, its captions, descriptions, OCR text or transcripts with who wrote them, its date, file and source, which copy is shown, and how many memories cite it. Audio and video play there. The arrow keys step through the grove, and Esc closes it. Search finds photos by their words too, the map shows them as small white squares, and the list has them at the top.
- `L` opens the list of every record, grouped by kind; it follows the search. Choosing one stands you on the path beside its flower, and the **Read** button beside it opens the reader without moving you. The list works from the keyboard and needs no walking.
- The panels hide while you walk with the mouse captured; Esc brings them back. The record count appears beneath the garden title while paused.
- `T` and `1`–`4` change the time of day, `0` lets the evening pass on to sunset, and `,` and `.` nudge the hour; `P` turns the paint finish off and on.

## The Reading Path

The Reading Path lists every record of the snapshot as text, newest first, so you can read one after another without walking. Open it with **Reading Path** at the top right (the book icon on narrow screens). It covers the garden, which waits behind it; **Back to the garden** or Esc returns you where you were.

- Records are grouped by month, or by kind with **By kind**, with pinned records first under *Kept close*. Each entry shows its kind, the date it was recorded, how it was captured, how many reflections name it and whether it is retired, then the opening of its text.
- The search box finds records whose title, text, kind and status contain every word. The kind buttons set kinds aside, and **Set aside retired records** does what it says.
- Choosing an entry opens it in the reader (below). **Later** and **Earlier** in the reader then step through the Reading Path as it is filtered. **Walk there** puts the path away and stands you by the flower.
- From the keyboard: `/` goes to the search box, the down arrow goes from the search box to the first entry, up and down move between entries, Home and End go to the first and last, and Enter reads one. Closing the reader returns focus to the entry you opened. While the path is up, the garden behind it can't be reached and its walking keys do nothing.

When the browser doesn't offer WebGL 2, the page opens as the Reading Path alone and says why. To choose that page on purpose, add `?view=read` before the `#` in the Garden link, or to the address of an open Garden tab, then reload. The page then draws no 3D garden at all. On its own, the Reading Path of a live Garden checks for changes every five seconds while the page is visible and no record is open, keeping your search and place. Over the garden it shows the snapshot it opened with, and the garden waits to refresh until it is closed.

## Find a moment

In the Reading Path, select **Find a moment from a clue** and type words you remember. Results show the matching words and open in the reader with their accounts, explicit links and available media. The search covers records and text loaded in this view. Select **Include keepsakes** to search those as well. The reader shows an owner-supplied event date separately from the time the account was first saved.

## Curated walks

Open **Reading Path → Curated walks**. Enter a name, choose a record or photo, and select **Add stop**. The picker includes approved letters stored as records and available images from the media gallery. Select a stop in **Walking order** and use **Move up** or **Move down**. **Start walk** opens the first stop. Use **Next stop**, **Previous stop**, or **Open full record** while reading.

**Save walk file** downloads a named `.walk.json` file. Reopen it with **Open walk file**, including after an owner restart changes the browser address. The file contains the walk name, workspace and generation, and ordered references. The Garden resolves the contents each time. Missing stops keep their place and appear as unavailable. Save before reloading or leaving the page.

## Life Chapters

Open **Reading Path → Life Chapters** to gather accounts and letters into a named period. Set **From event date** and **Through event date**, then select **Add accounts in period**. Both dates are inclusive. **Include undated accounts** also gathers accounts whose event date is unknown. You can add any visible account individually or remove it from the chapter.

The chapter orders accounts by event date, keeping the recording date and author visible separately. An owner-supplied date takes precedence over an explicit event date in a preserved selected conversation. Prose dates are left as written. Undated accounts appear in their own section, followed by saved references unavailable in the current view. **Open full account** uses the existing record reader.

Approved photos, recordings and videos appear beside the accounts that cite them. **Open supporting account** returns to the evidence. Media loads when you choose to show it.

**Save chapter file** downloads a `.chapter.json` file. **Open chapter file** restores the name, date range and chosen account IDs in the same Garden workspace and generation. The file resolves current accounts and media when reopened. It contains references, with record contents and media kept in the Garden. Save the file before leaving or reloading the page. A chapter can hold up to 100 accounts.

## Weekly journal

Open **Reading Path → Weekly journal**, choose **Week starting**, and select **Generate weekly draft**. The selected calendar date and the following six days are included. Drafting happens locally and on demand, using active memories and letters in the current Garden view. It does not schedule work or send records to an external model.

The draft connects preserved accounts in event-date order with numbered source references. Explicit event dates follow Life Chapters precedence. Accounts without an event date are listed separately when saved during the week, using the browser time zone named in the draft. Saved assistant reflections have their own section; conversation passages retain both the speaker role and author. The draft identifies missing days, partial views, source limits and excerpts. Incomplete structured conversation text is omitted with an explanation. Sparse or empty weeks say when material is insufficient.

Edit **Journal title** and **Journal draft**, then **Save journal file** to download a separate .journal.json artifact. Files include edited text, the week, time zone, edit-state and source IDs/revisions. Keep them private. **Open journal file** restores a file from the same Garden workspace and generation. Files are limited to 256 KiB, 64,000 body characters and 30 sources. **Open source [n]** opens its supporting account; revised or unavailable sources are labelled. A reopened draft retains its saved text even if sources have since changed.

Edits survive Garden refreshes and closing/reopening Reading Path within the tab.
New drafts and changes to an opened file show **Unsaved journal**. Replacing them
with another week or a valid file asks for confirmation; Cancel keeps the current
draft. Invalid files leave it unchanged. Opening a saved file establishes a clean
baseline, even when that file contains earlier edits.

**Save journal file** initiates a download; the page cannot confirm that it reached
disk. Protection remains active until you reopen your downloaded copy. The page
requests a browser warning before reload or navigation while a journal is unsaved,
including when Reading Path is closed. These warnings require prior interaction
and cannot protect against every mobile termination, crash or forced shutdown.
Save and check your file before leaving. Journals are not automatically persisted
in browser storage. Editing and file operations never change the source memories
or write the journal into canonical recall.

## Reading a memory

The reader opens one record over the garden, which stays exactly where it was. It shows three lenses over the same stored record. Switching lenses fetches nothing new and writes nothing.

- **Mother's Eyes** shows reflections that already exist: memories with basis `model_inference`, either the record itself or active ones whose stored `references` name it. Each one shows who wrote it, when, and its review status. **Owner-reviewed** means that revision was approved in the owner inbox, and the writer shown is the proposer. Anything else reads **Review status unavailable**: `active` does not mean approved. A reflection is shown because it names the record, not because it was chosen as the record's story. When none exists, the lens says so. Nothing is generated.
- **My Memories** shows the record's own text, labelled by how it was captured. `owner_statement` reads **Account captured from a conversation**, credited to its writer. `source` reads as a summary from a source. Checkpoints, tasks and other working records read as **A working record, not a recollection**, with their next step, completed items and open questions. No stored field marks text as the owner's exact words, so nothing is presented as a quotation or a first-person diary. A reflection's own record says there is no account in the owner's words.
- **The Archive** shows the record ID, kind, status, revision, last writer, basis, owner review, created and revised times, text length and completeness, source addresses (copied, never opened), the records it names and those that name it, and up to 100 revisions. An owner event date appears separately from the original recorded time; when absent, the Archive says the event date is not recorded. A reference to a record that is not available is shown as a gap, not as evidence that it never existed.

**How do we know?** at the foot of a lens goes to the Archive. **Linked records** lists only exact stored links. **Later** and **Earlier** step through records in garden order. **A−** and **A+** change the text size, and **Walk there** closes the reader and stands you by the flower. Esc closes the reader and returns focus to where you opened it. While it is open, focus stays inside it and the garden's walking keys do nothing. The tabs work with the arrow keys, Home and End.

The browser remembers the last lens and text size. It never stores what a record says. The last lens is used again on opening, except Mother's Eyes when a record has no reflection: that record opens in My Memories.

The reader asks the server for `GET /api/garden/records/<id>` under the same session, host and origin checks as the snapshot. It returns the record's full text (the snapshot carries only 4,000 characters), its provenance and links. Unknown, malformed and outside-the-snapshot IDs all answer 404. The live Garden reads each record when it is opened. The offline command reads every shown record's reading with the snapshot, up to 64 MiB, before releasing the database. If a reading can't be fetched, the reader shows the snapshot's preview and says it is partial. The snapshot itself now also carries each record's `basis` and `sources`.

Owner event dates are stored in recall settings separately from account text. Attached media appears through verified memory links and the owner session.

To look at the reader with synthetic narrative fixtures:

```
MOTHER_READER_DEMO=<new file> cargo test --locked --test garden_reader demo -- --ignored
```

then run `garden explore --db` on that file.

Account text remains read-only in the Garden. The live reader provides explicit owner keepsake and event-date curation; pinning and handoffs stay with the existing owner tools.

## Check connected apps

Open **Agent trust** using the shield icon in the live Garden. The page shows the running owner service version, its source HEAD when available, and the SHA-256 checksum of the executable when available. The build can include local changes beyond that source commit. Copy the full checksum to compare it with another build.

Each granted app shows its last observed request and last successful record read. Use **Refresh** to check again. These timestamps cover the current service run. When the service has observed no requests from an app, the page says **No activity observed since the owner service started**. A grant shows what an app may do, and a timestamp shows an observed event.

Under **Recall preview**, choose an app to see its last successfully observed context profile and refresh time, and its current recall scope. Enter a sample query or leave it empty for an overview. Run the preview with the app's observed profile, another loaded profile, or **No profile**. The preview reads through the app's current grant and applies its chosen profile and the Garden's keepsake exclusions, just as a host context read does. It shows the returned record excerpts and pinned context. An unavailable profile returns an error. Running the preview makes no changes and does not update the app's observed activity.

The same page manages attachment trust and shows recent attachment activity. The activity timestamps above each app's trust controls are separate from the attachment activity history. Offline snapshots do not show app activity or trust controls.

## Safety

- The server listens on `127.0.0.1` only, on a random port, and serves files embedded in the executable. The page loads nothing from the network; a content security policy enforces that.
- The page exchanges the token after the `#` for a browser session and removes it from the address bar. An offline link works once. A live link works until the owner service exits and is stored alongside the owner-private descriptor, so you can reopen the Garden. Keep the live link private.
- Requests are refused unless they name the server's own local address, and requests from other origins are refused.
- The server answers `GET` for the page files, snapshots, single-record readings and gallery, and `POST` for the one token exchange.

## Limits

- The 3D garden needs WebGL 2 and a capable graphics card; without WebGL 2 the page opens as the Reading Path. It has been run on one machine only (an RTX 5090); its frame rate with the garden planted was not measured, and integrated graphics, phones, Safari and Firefox are untested. Adding `?quality=low` or `?quality=medium` to the address before the `#` draws less.
- The page is about 2.6 MB and takes several seconds to paint the land and sky on first load.
- Checked with a synthetic garden of 500 records. The record list, the card and standing beside a chosen flower were exercised; walking with the mouse captured was not driven by the automated check.
- Records are ordered by when they were first created. Threads are drawn for the open record only, not for the whole garden at once. "Similar in meaning" links are still not drawn.
- The card and snapshot show a long record's first 4,000 characters and its latest 20 revisions. The reader shows the whole record (up to 24,000 characters) and up to 100 revisions.
- Sound is off until you turn it on with the speaker button by the search, or `M`. Footsteps are recordings. The rest is synthesized in the page, because the original ambience recordings can't be shipped (see `web/garden/MISSING_ASSETS.md`): wind in the grass that rises with the gusts, leaves under the trees, birdsong by day, water lapping near the pool and crickets as the light goes, each louder or quieter by where you stand and the hour. A soft chime sounds when a record or a photo opens. The same button or key turns it off again, and this browser remembers which. It was only checked by measuring the rendered signal, not by ear on other machines.

## Trying it without real data

To work on the page itself, run `npm run dev` in `web/garden` and open the address it prints: in the development server only, the page fills itself with invented records (`?records=<n>` changes how many). The production build never contains them.


```
MOTHER_EXPLORER_DEMO=<new file> cargo test --locked --test garden_explorer demo -- --ignored
```

writes a synthetic garden to a new file (set `MOTHER_EXPLORER_DEMO_RECORDS` to change its size). Point `garden explore --db` at that file. Its records are all made within a second, so they share one month.

## What is ours and what is borrowed

The way the place is drawn is borrowed from [Painted valley](https://patch.gg/blendi/painted-valley) by @blendi on Patch, release 1.1.1 (code MIT, art CC0), on three.js (MIT): the painted meadow and ground, the paint finish over the frame, trees, stones, water, and the sky with its clouds and far mountains. Those files are in `web/garden/src/lib/` and `web/garden/src/valley/`, with the licence files beside them; the same notices are embedded and served with the page. `LICENCE-NOTES.md` and `CREDITS.md` there are the original project's and still list parts this garden no longer ships.

What that project was about is not here: its valley, village, farmland, river, wanderer and physics engine were removed. Ours are the land (`web/garden/src/valley/world.js`: the hill, the spiral path, the pool, the country round it), where trees, bushes and stones stand, the records and everything said about them (`web/garden/src/garden/garden.js`), the page (`web/garden/index.html`), and the hooks in `main.js`. The clouds and the mountain skyline are still the original project's shapes.

## Rebuilding the page

The built page in `assets/garden-explorer/` is committed, so building `mother` needs only Cargo. To change the page:

```
cd web/garden
npm ci --ignore-scripts
npm test
npm run build
```

then rebuild `mother`. Node is needed for that step only; the executable needs no Node. The file names in `assets/garden-explorer/` are fixed and listed in `src/explorer.rs`; a new file must be added there to be served. The snapshot is `GardenStore::v1_garden_view` in `src/garden/compat_view.rs`.

Use the exact Node version in `web/garden/.node-version`. The CI **Garden frontend**
job installs from the lockfile with scripts disabled, runs every frontend test,
and runs `npm run check:assets`. The existing Rust matrix remains independent;
ordinary Cargo builds require no Node or npm installation.

From `web/garden`, `npm run check` runs the same tests and asset check locally.
The asset check snapshots the current `assets/garden-explorer` files, rebuilds
them, and fails for changed, missing or added output. It leaves the rebuilt files
in place for review; commit them alongside source changes, then rerun the check.
CI compares against the committed assets from its clean checkout. Text CRLF/LF
differences are normalized; binary media must match byte for byte. No generated
asset is excluded from comparison.

For event dates, evidence and historical comparisons in native Garden records, use the [Life Timeline](life-timeline.md).

Chapter and walk drafts stay in memory when you close and reopen the Reading Path,
including a chapter's period and **Include undated accounts** choice. A file that
finishes loading after a newer selection, an edit, or closing the Reading Path
cannot replace that newer work. Opening a chapter uses its exact saved references
and resets **Include undated accounts**, which only controls the next gathering
of accounts. Save a portable file before reloading or leaving the page; these
drafts are not automatically written to disk or browser storage.

## Curate an account while reading

In the live owner Garden, open an account from the 3D Garden or Reading Path. **Mark as keepsake** sets it aside from ordinary recall; **Release keepsake** makes it eligible again. The owner can still read keepsakes here. Choose **Event date** and **Save event date**, or **Clear event date** to remove the owner-supplied date. Clearing an override does not edit a date preserved inside a source conversation. The header always shows the original **Recorded** date and time separately from any owner event date.

These controls save through the running owner service and survive reopening or reloading. Account text, authorship, sources, record revision and saved timestamps stay unchanged. Offline snapshots remain read-only. A stale account or curation revision is refused and refreshed before another choice. If the response is lost, use **Check save**: the browser retains and resends the exact operation, and the service returns its immutable receipt. Browser session storage must be available before sending an edit. Save receipts and curation revision counters are local to the current Garden generation; a backup carries the keepsake/date settings, and restore starts fresh counters under the new generation.

Verification for MOT-12 used synthetic records: all four changes survived page reload and reopening; full canonical readback remained identical. Transaction and HTTP tests cover stale/foreign requests, idempotency, source immutability, offline/session/origin barriers, bounded bodies and backup/restore.
