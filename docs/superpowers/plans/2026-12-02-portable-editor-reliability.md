# Portable editor reliability implementation plan

> Execute inline using the executing-plans workflow; the owner authorized review,
> ticket creation, implementation, testing and push in this request.

**Goal:** Keep newer chapter/walk edits when a file finishes loading and preserve
chapter period controls across Reading Path close/reopen.

**Architecture:** Per-editor request versions guard asynchronous file completion.
All editable chapter controls are backed by the existing in-memory chapter state.
Use existing DOM event patterns, portable JSON formats and Node test runner.

## Tasks

- [x] Create three scoped Linear issues with acceptance criteria and priorities;
  move the first to In Progress.
- [x] Add editor regression tests in `web/garden/test/portable-editors.test.mjs`.
  Exercise deferred `file.text()` completions through actual editor handlers,
  input edits, structural edits and unmount/remount. Observe failures first with
  `node --test web/garden/test/portable-editors.test.mjs`.
- [x] Update `web/garden/src/garden/chapters.js` and `walks.js`: version pending
  reads; guard result/error/reset; invalidate on mutations/unmount; back chapter
  period and include-undated controls with in-memory state.
- [x] Run the focused regression and full `node --test web/garden/test/*.test.mjs`.
- [x] Update `docs/garden-explorer.md`, rebuild embedded assets with
  `node web/garden/build.mjs`, review generated changes and run browser acceptance
  with synthetic records. Do not replace the installed app as a test.
- [x] Run fmt, locked Rust tests, release build, clippy and dependency audit under
  owner-private synthetic test roots.
- [ ] Review the diff, commit only this scope,
  push a `g9000/` branch and open a PR; record evidence in Linear.

## Validation

Nine regression checks failed before the implementation; all eleven new checks
passed afterward. The complete frontend suite passed 43 tests. Required Rust
checks passed: 372 tests, eight intentional ignores, formatting, release build,
clippy and normal/build dependency exclusion of SQLite. Independent review found
no actionable issue. Edge acceptance against the rebuilt candidate executable
and a synthetic Garden verified chapter dates/undated choice before gather/save
survive closing and reopening the Reading Path; chapter gathering and download
then use that period. Walk name and reordered stops also survive close/reopen,
and playback follows the retained order. No personal Garden or installed binary
was changed. Async completion order is covered deterministically by the tests.
