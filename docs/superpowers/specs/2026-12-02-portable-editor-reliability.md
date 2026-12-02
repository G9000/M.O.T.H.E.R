# Preserve portable editor work

## Review and priority

The 2 December review compared the completed Linear queue, closed GitHub roadmap,
current editor source and tests, and the installed chapter/journal acceptance run.
No open GitHub PR or issue covers these follow-ups.

1. MOT-25 (High): chapter and walk file reads can finish out of order or overwrite edits
   made while reading. Both only check the mounted panel after `file.text()`.
   Chapter period fields are not copied into state until gather/save, so closing
   and reopening the Reading Path loses uncommitted date choices.
2. MOT-26 (Medium): weekly journal replacement/open and page navigation need protection
   against accidental loss of unsaved edits. The existing warning paragraph is
   informational only. Keep this distinct from persistence or automatic capture.
3. MOT-27 (Medium): CI runs the four Rust checks but omits frontend tests and a reproducible
   check of the committed embedded Garden assets against their source.

## First change

Keep chapter/walk editors in memory with a monotonically increasing file request
version, following `journal-editor.js`. A new selection, successful local edit,
or unmount invalidates earlier reads. Check the mounted panel and request version
before applying either a result or an error. Clear the file input synchronously
when capturing a selection so the same file can be picked again. Asynchronous
callbacks never clear an input that could belong to a newer selection.

Capture chapter name, start date, end date and include-undated choice on input.
Restore them on mount. Keep validation at gather/save; an incomplete range must
remain editable rather than being silently replaced. A loaded chapter resets the
include-undated gathering option; its exact record references are authoritative.

Name and selection/order edits invalidate pending walk loads. Changing the active
stop or entering playback does not change the artifact. Starting another file
load supersedes the earlier one even if the newer file is invalid.

## Alternatives

Disabling the editor while a file loads prevents editing but blocks useful work
and does not address navigation lifecycle. Aborting reads would require a new
reader mechanism and still needs stale-result guards. Request versions fit the
existing journal pattern and keep the public file formats unchanged.

## Boundaries and acceptance

No localStorage, automatic disk persistence, canonical memory writes, new grants,
dependency changes or installed-app update. Files remain explicit portable exports.
Refreshes must keep drafts and original records unchanged. Tests use synthetic
records and deferred file promises to reproduce reversed completion, edit during
read, stale errors, unmount/remount and chapter date loss. Existing valid
save/reopen and source/media behavior must still pass. Rebuild embedded assets,
run the complete frontend suite and all required repository checks, then push a
focused branch and PR.
