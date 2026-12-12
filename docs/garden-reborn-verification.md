# Garden verification on Windows, 12 December 2026

The checks used invented data. The native build started from `8010d56` plus the Garden changes and their embedded frontend. A concurrent ranking experiment in the same checkout was excluded. The only shared lexical change needed here exposes the existing character classification for scripts without word separators.

## What was exercised

| Linear issue | Evidence |
| --- | --- |
| MOT-28 · Full search | Native tests match a clue outside the initial 500 records and a different clue beyond 4,000 UTF-16 units, check paging, eligibility, same-origin authentication and no match. In the browser a temporary owner served 516 records with 455 eligible. The first page grew from 50 to 100, search located record 1, the Archive opened and the walk focused its flower. A missing clue produced an explicit empty state. See the [separate dev and seen ranking check](garden-ranking-check.md). |
| MOT-29 · Garden | The embedded page served the new JS and CSS and returned 404 for the removed model, image and worker. The browser exercised morning and dusk, full reader, walk, 3D selection, gallery navigation, a 360-pixel reading layout and the forced no-WebGL fallback. The walk was also tested independently at 320 pixels. A standalone HTML sample loaded the reader, gallery and walk with network connections disabled. |
| MOT-30 · Timeline | Tests separate saved and event times, undated records, explicit labels, chapter selection, linked accounts and media. A projected conversation date survives a truncated preview. A synthetic timeline opened in the browser. |
| MOT-31 · Letters | Tests cover attribution, missing evidence, revision changes, export and unsaved edits. A browser draft from “The last ferry” disappeared in Work and returned in its original scope. Leaving the page triggered the unsaved draft warning. |
| MOT-32 · Preservation | The native release executable backed up and verified the synthetic store. The browser inspection module, run under Node with File inputs from the same bundle, matched all 3,142 rows, seven chunks and 2,868,774 bytes. Tests reject tampering, mismatched identity and invalid inventories. No personal backup or restore was attempted. |
| MOT-33 · Personal and work | Native and browser tests cover explicit labels, unclassified and revision changes, indirect source references, keepsake handling and stale searches. On the synthetic running owner, marking a record as a keepsake removed it from the walk. Including keepsakes made it visible again and the release operation succeeded. |

## Reproduce

In `web/garden`, use the pinned Node version and `npm ci --ignore-scripts`. Run `npm run build` and `npm run check`. All 91 tests passed and the second build matched the embedded files. The committed runtime inventory changed from 25 files totaling 5,226,022 bytes to 11 files totaling 762,944 bytes. The 3D module loads only on entering the walk. This measures file size, without claiming a latency improvement.

At the repository root with an owner-private synthetic temporary directory, run the following checks.

```
cargo fmt --all -- --check
cargo test --locked
cargo build --release --locked
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo tree --locked --edges normal,build
```

The suite passed 487 tests with eight ignored. Formatting, release build and Clippy passed. Neither rusqlite nor libsqlite3-sys appeared in the normal or build dependencies. See [Memory Garden](garden-explorer.md#trying-it-without-real-data) for the synthetic fixtures.

These checks cover a local build on Windows. They do not establish macOS, Linux, physical phone, installed owner, real personal records, hosted CI or production acceptance. The optional assistant retrieval experiment did not run a holdout. Original upstream source and notices remain available for reference outside the runtime.
