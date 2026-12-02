# MOT-26: protect unsaved weekly journals

The owner asked to continue implementing the next reviewed ticket. MOT-26 is
independent of the open MOT-25 PR. Scope is the weekly journal editor, its tests,
documentation and rebuilt embedded assets.

## Design

Keep unsaved state in the editor instance, separate from the exported `edited`
attribution flag. Generated journals are unsaved. A validated opened file is a
saved baseline, even when its exported `edited` flag is true. Title/body edits
are compared with that baseline; returning to the original text clears the
warning. Changing the prospective week alone does not change the artifact.

Validate a replacement first, then ask with a native confirm dialog before
discarding unsaved work. Cancel retains the draft, title, body, selected week,
sources and unsaved state. Invalid files never prompt or discard. Only the latest
file request may prompt or apply; editing, week selection, replacement and
unmount invalidate outstanding reads. Reset the file input when reading begins,
not from stale completions. A successful load establishes the new baseline.

Register a `beforeunload` listener only while unsaved work exists. Prevent the
event and set `returnValue` for older browsers. Keep protection when Reading Path
is closed because its draft remains in memory. Reopening restores the same
draft and indicator, without duplicate listeners. Browser warnings require
interaction and cannot guarantee protection from crashes, forced shutdown or
mobile termination; document this plainly.

Downloading a file does not prove persistence. Keep the warning after export,
explain that the owner can reopen the downloaded file to establish its saved
baseline, and preserve protection on validation/export failures. Show a separate
unsaved indicator so operation/error messages do not hide the state.

Alternatives: automatic browser storage introduces unrequested persistence of
private writing; File System Access save handles add permissions and browser
restrictions. Native confirm plus conservative download state fits the existing
portable-file design without either expansion. No canonical writes, new formats,
dependencies, model calls or installation changes.

## Acceptance

- Cancel replacement and valid-file opening preserve all draft content/references.
- Confirm permits replacement; opened files start clean; generated drafts do not.
- Invalid/failed/stale loads never erase edits or change unsaved protection.
- Downloads (including failure) do not clear protection; opening saved bytes does.
- Editing after opening/export and close/reopen retain correct warnings.
- No warning before a draft or for unchanged opened content; source refresh does
  not dirty it. The warning remains while the draft is hidden.
- Deterministic regression tests, real-browser confirm/cancel/reload behavior,
  frontend suite and required Rust checks pass against synthetic context.

Reference: MDN Window beforeunload documentation, retrieved through Context7.
