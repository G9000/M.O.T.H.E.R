# Life Chapters Implementation Plan

Implement the owner-approved portable-file design for MOT-15 in g9000/mot-15-life-chapters.

## Chapter model and editor

- [x] Add web/garden/test/chapters.test.mjs. Verify event ordering independent of recording dates, explicit undated selection, source attribution, missing references, linked media, portable round trips and rejected malformed files. Run the new tests and observe missing functionality.
- [x] Add web/garden/src/garden/chapters.js with file validation, record date extraction and a native DOM chapter editor. Reuse attachmentBlob and the current full-record reader. Render user text through textContent.
- [x] Mount and refresh the panel in web/garden/src/garden/path.js, preserving curated walks. Add responsive styles to the existing stylesheet.
- [x] Run node --test web/garden/test/*.test.mjs and inspect the behavior in the browser with synthetic records and media.

## Publication

- [x] Update docs/garden-explorer.md with the chapter workflow and file contract, then rebuild embedded assets with web/garden/build.mjs.
- [x] Run cargo fmt --all -- --check, cargo test --locked, cargo build --release --locked, cargo clippy --locked --all-targets --all-features -- -D warnings and the normal/build SQLite dependency audit using the established private Windows test root.
- [ ] Obtain code review, fix findings, commit and push the feature branch. Open a pull request and check its status.
- [ ] Mark MOT-15 Done only after implementation and verification, confirm the persisted Linear status and save a technical checkpoint.

Validation: 12 Garden JavaScript tests and 368 Cargo tests passed (8 ignored). Format, release build, Clippy and dependency audit passed. A synthetic native Garden browser session verified dated and undated accounts, approved photo provenance, and saving/reopening a downloaded chapter after reload. Code review findings were fixed and rechecked. Publication steps below are followed through in GitHub, Linear and the continuation checkpoint.
