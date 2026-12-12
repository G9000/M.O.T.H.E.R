# Visual memory

[Attach an exported photo or recording to an existing v1 memory](memory-attachments.md).
Use [memory spaces](memory-spaces.md#photos-video-and-audio) to find visible photos, videos and audio by person or related memory through MCP.

Mother keeps images, audio and video as evidence alongside graph memories. The original bytes are stored unchanged and verified by SHA-256. Captions, descriptions, OCR and transcripts are separate, attributed claims about the media. They never replace it. The design and its decisions are in [the visual memory spec](superpowers/specs/2026-11-22-visual-memory-design.md).

Everything here works on the native redb Garden's v2 graph. The v1 `artifact` record type and its text-only media types are unchanged.

## What is stored

- **Asset.** One row per unique SHA-256, holding the media type, pixel dimensions and any embedded metadata found. The type comes from the bytes themselves, never from a declared value. Accepted image formats are JPEG, PNG, WebP, GIF, HEIC/HEIF and AVIF. Accepted video formats are MP4, QuickTime, WebM, Matroska and AVI, and accepted audio formats are MP3, M4A, WAV, Ogg and FLAC. The bytes live in the existing content-addressed blob tables, inside the same database transaction as everything else.
- **Acquisition.** An append-only record written every time the owner adds a file. It holds the original filename, when it was added, an optional event time and its precision, a source note, and the origin: `captured`, `uploaded`, `imported`, `screenshot` or `ai_generated`. Adding the same bytes twice reuses the asset and appends a second acquisition. Neither record is overwritten.
- **Derivative.** An optional copy with location, device, timestamp, XMP, IPTC and comment metadata removed, linked to its original. The original's hash never changes. Derivatives are supported for JPEG, PNG, WebP and GIF. Removing EXIF also removes JPEG orientation. HEIC, HEIF, AVIF and all recordings are never rewritten: their metadata is reported, and asking to strip it stores the original unchanged with `derivativeUnsupported: true` in the report.
- **Use.** An evidence record whose source is the asset. It is linked to an assertion by giving that assertion a new revision. Many assertions can cite one asset without copying it. Per-use context is in the `mother.media:use` extension.

The default ingest cap is 64 MiB per file; `--max-bytes` changes it. Recordings are streamed into the store rather than read into memory. Their metadata comes from the first and last 4 MiB of the file: location (`gps`), `device`, `tags`, `id3`, `xmp`, `text` and `picture`. An MP4 or QuickTime file whose movie header lies outside both ends is reported as `unscanned`, so nothing about it is ruled out. A file that changes while it is being read is rejected.

Recordings larger than 64 MiB (`--stage-above` changes the threshold) are staged. Mother hashes the file first, then writes its chunks under that hash in transactions of 16 MiB each. One final transaction publishes the stored bytes together with the asset, its acquisition and, for `attach` or an attachment review, the evidence link. Until that commit, nothing refers to the staged chunks, and a failed publish discards them. To store a long recording, raise `--max-bytes` as well.

If a staged ingest is interrupted, run the same `add`, `attach` or `complete` command again with the same file to resume it. Mother compares every chunk the interrupted stage already wrote with the file. It continues only if they all match, and reports the reused count as `resumedChunks`; otherwise it discards the stage and starts over. Until it resumes, `garden media verify` reports the stage as `interrupted_stage`, and backups refuse. To discard the stage instead, run:

```powershell
mother garden media cleanup --db "C:\private-data\garden.redb"
```

Cleanup removes only unpublished stages. Bytes that belong to a stored recording are never removed.

## Owner commands

Stop the owner service before direct database commands, as described in [the local service guide](garden-service.md).

```powershell
mother garden media add --db "C:\private-data\garden.redb" --file "C:\private-photos\beach.jpg" --origin captured --event-time 2026-07-04T18:30:00Z --event-precision minute --strip-metadata
```

```powershell
mother garden media attach --db "C:\private-data\garden.redb" --file "C:\private-photos\beach.jpg" --to <assertion-id> --expected-revision 3 --note "The day we arrived"
```

```powershell
mother garden media attach --db "C:\private-data\garden.redb" --sha256 <sha256> --to <assertion-id> --expected-revision 1
```

```powershell
mother garden media list --db "C:\private-data\garden.redb" --record <assertion-id>
```

```powershell
mother garden media verify --db "C:\private-data\garden.redb"
```

```powershell
mother garden media export --db "C:\private-data\garden.redb" --sha256 <sha256> --out "C:\private-photos\copy.jpg"
```

To move images between Gardens without a full backup:

```powershell
mother garden media export-all --db "C:\private-data\garden.redb" --out "C:\private-exports\garden-media"
```

```powershell
mother garden media import --db "C:\private-data\other.redb" --dir "C:\private-exports\garden-media"
```

`export-all` writes a new private directory with one `<sha256>.<ext>` file per stored image and a `manifest.json` holding each asset's metadata, acquisitions, derivative links and citing evidence IDs. Images whose bytes can't be read, and evidence citing bytes that aren't stored, go in the manifest's `missing` list rather than failing the export. `import` checks every file's digest, size and type against the manifest. It then adds assets, acquisitions (copied unchanged) and derivative links in one transaction. Graph evidence is not imported, so attach the images to memories in the new Garden yourself. Repeating an import adds nothing, and any mismatch commits nothing.

`attach` ingests the file (or reuses a stored asset), creates the evidence and revises the assertion in one transaction. A stale `--expected-revision`, a missing target or invalid bytes commit nothing. `export` refuses to overwrite and verifies the digest first. `verify` re-hashes every stored image and reports missing, corrupt or dangling media without changing anything.

To browse attached images locally:

```powershell
mother garden explore --db "C:\private-data\garden.redb" --media
```

The same media also stands in the [memory garden](garden-explorer.md)'s photo grove whenever you open `garden explore` without `--media`.

The gallery uses the same single-use loopback link as the explorer, and it never calls out. Click an item to open it large, with its readings and provenance; the arrow keys step through them. It shows stripped derivatives where they exist and plays audio and video. Originals that carry embedded metadata are withheld unless you add `--originals`, which works for the garden too. A snapshot holds at most 256 MiB, and larger recordings are left out of it.

## Attaching a photo from a conversation

For a narrative memory, the [shared media bridge](media-bridge.md) accepts a selected file from an authorized harness and verifies the stored link after owner approval. For a graph assertion, a harness can propose pending evidence and the owner can select the original file during review.

1. The harness calls `mother_garden_propose` with one evidence item whose source is `{"type":"uri","uri":"urn:mother:media:pending"}`. Its `mother.media:pending` extension (schema version 1) carries the target `{"kind":"assertion","id":...}`, the target's `expectedRevision`, an optional `description` and an optional `eventTime`. The target must be visible to the proposer. The proposal carries no path and no bytes.
2. The harness tells you to finish in Mother. It must not say the photo is saved.
3. Open `mother garden inbox`, select the proposal and press `f`. Paste the path of the original, choose whether to store a stripped copy (`s`) and whether to keep the harness's description (`x`), then press Enter.
4. One transaction ingests the bytes, writes the acquisition, replaces the pending item with real evidence, revises the target and closes the proposal with its receipt. If anything fails, nothing is stored and the proposal stays pending.

The same step without the terminal UI:

```powershell
mother garden media complete --db "C:\private-data\garden.redb" --proposal <proposal-id> --file "C:\private-photos\beach.jpg" --strip-metadata --accept-description
```

Ordinary approval of a pending attachment is refused without blocking the proposal. Dismissing it stores nothing. A pending marker can never be written directly with `mother_garden_apply`.

## Interpretations

A caption, description, OCR result or transcript is an assertion with predicate `mother.media:caption`, `mother.media:description`, `mother.media:ocr_text` or `mother.media:transcript`. It holds a string value, and its evidence must be media evidence. It needs the `mother.media:interpretation` extension (schema version 1):

```json
{"producer":{"kind":"model","name":"<model or person>"},"method":"caption","producedAt":"2026-11-22T10:00:00Z"}
```

For a model producer, confidence, when present, must use `model_inference`. Interpretations go through proposals and owner review like any other graph content. Several can coexist for one image, and retracting one leaves the image and the others untouched. Graph text queries find interpretation text; the media itself is never indexed. `media_list`, `garden media list` and the `--media` gallery show each item's active interpretations with their attribution. The subject is the subject of the assertion the image supports. Mother never sends an image to an AI service on its own.

## MCP access

Two tools are catalogued in `contracts/media-tools.json`. They are advertised only to credentials holding their scopes. Owners grant the scopes with `mother garden grant --scopes ...`.

| Tool | Scope | Returns |
| --- | --- | --- |
| `mother_garden_media_list` | `media:meta` (needs `garden:read`) | Paged metadata, acquisitions, derivatives, visible uses and visible interpretations. No bytes. |
| `mother_garden_media_get` | `media:bytes` (needs `media:meta`) | One image or audio recording of at most 2 MiB, as MCP image or audio content. Video is never returned. |

- Only assets cited by evidence the credential can currently see are disclosed. Hidden assets are absent from listings and counts.
- `media_get` serves the stripped derivative by default. Without a derivative, it serves an original only when no embedded metadata was found. Otherwise the original requires `variant: "original"` and the additional `media:originals` scope.
- Images over the bound are refused, never truncated.
- Shared clients cannot receive `media:bytes` or `media:originals`.
- Returning an image discloses it to the host and usually its model provider. Hosts differ in how they handle image results, and a protocol test does not prove a host shows or forwards them.

## Harness skill

The [visual-memory skill](../skills/visual-memory/SKILL.md) teaches a harness this whole flow: proposing a pending attachment instead of claiming the media is saved, reading media metadata, fetching only what a task needs, and proposing attributed captions, descriptions, OCR text and transcripts. Install it the same way as the [Witness Journal skill](witness-journal.md), copying the `skills/visual-memory` folder into your harness's skills directory. The MCP server's own instructions also describe the pending-attachment flow to every connected harness.

## Backups

Full backups include assets, acquisitions and derivative links, and restore validates them with the rest of the bundle. Bundles written before media support restore unchanged. See [garden backups](garden-backups.md). Keep photos, bundles and databases outside Git.
