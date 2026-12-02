# Unsaved Journal Implementation Plan

> Execute with the executing-plans skill; review the spec before implementation.

**Goal:** Prevent accidental loss of portable weekly journal drafts (MOT-26).

**Architecture:** The existing editor owns a saved text baseline and conditional
page-exit listener. Replacement validates first, confirms discard, then commits
the new in-memory draft. Existing request versions guard asynchronous reads.

**Tech Stack:** Vanilla JavaScript DOM, Node test runner, Rust embedded assets.

## Steps

- [x] Extend `web/garden/test/journal-editor.test.mjs` with realistic remounts,
  confirm responses and beforeunload dispatch. Add tests for canceled/accepted
  replacement/load, invalid/read failure, download failure and successful export,
  reopened edited-file baseline, reverted text, hidden-editor warnings, stale
  reads and new week selection during reading. Run Node tests and record RED.
- [x] Update `web/garden/src/garden/journal-editor.js`: saved title/body baseline,
  conditional listener, separate unsaved indicator, validated discard confirmation,
  immediate file-input clearing and week-selection request invalidation. Run tests.
- [x] Update `docs/garden-explorer.md` with download and browser-warning semantics.
  Run all `node --test web/garden/test/*.test.mjs` files and `node web/garden/build.mjs`.
- [x] Run required fmt, locked Rust tests/release/clippy and normal/build SQLite
  dependency exclusion in an owner-private synthetic temporary root.
- [x] Verify candidate browser replacement Cancel/OK, export and reopen, edits,
  Reading Path close/reopen and reload cancellation. Use only synthetic records.
- [ ] Review diff, commit, push a separate branch, open PR and mark MOT-26 Done
  with exact evidence. Do not merge or update the installed app in this ticket.

## Validation evidence

Six new regression tests failed before implementation; all eleven editor tests
now pass. Full frontend suite: 38 passed. Rust: 372 passed, 8 intentionally
ignored; formatting, locked release build, clippy and dependency exclusion passed.
Independent spec, plan and implementation review found no actionable issues.

Synthetic browser acceptance verified native replacement Cancel/OK, actual file
download and reopening with identical title/body and three source references,
clean state after opening, renewed unsaved state after editing, and retention
through Reading Path close/reopen. All five canonical fixture records remained
unchanged. Reload and navigation attempts retained the draft in the in-app browser,
but its native leave-page dialog was not exposed for inspection. Listener behavior
is covered by deterministic tests; browser warning limitations are documented.
