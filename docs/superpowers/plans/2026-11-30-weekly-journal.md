# Weekly Journal Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans to implement the tasks with review checkpoints.

**Goal:** Draft, edit, save and reopen a source-grounded weekly journal without modifying saved memories.

**Architecture:** Pure bounded journal model and a native DOM editor in Reading Path beside Life Chapters. Reuse event-date selection and full-record navigation; preserve the read-only Garden and local file workflow.

**Tech Stack:** Existing JavaScript modules, Node test runner, Vite embedded assets, native Rust Garden service.

## Model and contract

- [x] Add web/garden/test/journal.test.mjs with synthetic week/source/portable-file tests. Run and observe missing feature failures.
- [x] Implement web/garden/src/garden/journal.js: weekPeriod, draftJournal, parseJournal and journalSources. Use explicit event-date precedence, preserve original wording and attribution, label excerpts and insufficient coverage, bound files/sources/body. Test input immutability and rejection of malformed, oversized or unrelated files.

## Editor and integration

- [x] Add web/garden/test/journal-editor.test.mjs for generation, edits, save/reopen, source navigation, updates and explicit replacement. Run red before implementation.
- [x] Implement web/garden/src/garden/journal-editor.js. Keep DOM text safe, validate before replacement, retain edits on refresh/unmount, ignore stale file reads, expose labelled source buttons and draft state.
- [x] Mount/update/unmount in web/garden/src/garden/path.js and add responsive styles in web/garden/index.html. Ensure keyboard shortcuts do not intercept typing in textarea/select.
- [x] Update docs/garden-explorer.md with week selection, coverage/attribution, local files and read-only semantics. Rebuild assets with node web/garden/build.mjs.

## Verification and publication

- [x] Run all frontend tests and synthetic native-service browser acceptance including actual save/edit/reopen, source links and unchanged source revisions.
- [x] Run cargo fmt --all -- --check; cargo test --locked; cargo build --release --locked; cargo clippy --locked --all-targets --all-features -- -D warnings. Audit cargo tree --locked --edges normal,build for SQLite dependencies. Use established private Windows test roots.
- [x] Obtain code review, fix findings, commit, push g9000/mot-23-weekly-journal and open a PR. Check publication state.
- [x] Mark MOT-23 Done in the M.O.T.H.E.R Linear workspace, verify persisted status and save a Mother checkpoint.

Validation: 26 frontend tests passed. Required Cargo qualification passed: 368 tests, 8 ignored; formatting, release build, Clippy and normal/build dependency audit passed. Review approved after speaker-role, stale file-read and generation-isolation fixes. Edge acceptance verified actual edited journal download/reopen, source navigation, insufficient material, and a native MCP audit confirmed all five synthetic source records retain their original revisions and wording.

Published as PR #53. MOT-23 Done was verified after a Linear reload. GitHub CI is running; merge and installed-runtime activation are outside this request.
