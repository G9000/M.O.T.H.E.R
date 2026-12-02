# Memory controls verification — 2 December 2026

Scope: App Context & Privacy, Memory Capture, and Recall & Continuity. This change
extends native redb policy and the existing Garden trust UI. It does not migrate or
reclassify the owner's archive, modify live grants/configuration, or install a build.

## Local checks

Verified on Windows against the integrated change based on `e761b32`:

| Check | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `cargo test --locked` | 410 tests passed across 58 suite results; zero failures; 8 existing ignored entries |
| `cargo build --release --locked` | Passed |
| `cargo clippy --locked --all-targets --all-features -- -D warnings` | Passed |
| `cargo tree --locked --edges normal,build --prefix none` | No `rusqlite` or `libsqlite3-sys` |
| `npm run check` in `web/garden` | 59 tests passed; embedded assets match the source build |

Tests used synthetic stores in an owner-private temporary directory. The default
Windows temporary-directory permissions were unsuitable for the service's privacy
checks; setting both TEMP and TMP to the private test root retained those checks.
This is Windows evidence; Linux/macOS CI and physical crash durability are separate.
Ignored entries comprise six synthetic demo/child-process entry points and two
explicit opt-in Anima daemon integrations; this run does not establish Anima host
acceptance.

Focused coverage includes personal/work/mixed/unclassified separation, indirect
reference and source-link exclusion, all four recall/save combinations, grant
intersection, absent or switched conversation bindings, pins/persona exclusion,
revision-bound classification, scoped history and receipts, retries after owner
reclassification, and refusal to move an existing personal original through a
work-scoped update. Graph transaction and queued-approval tests verify that scoped
connections cannot bypass policy through legacy paths. Backup tests preserve the
privacy metadata and reject malformed consent metadata without exporting grants.
Final review regressions cover backup/restore after an unscoped edit invalidates a
work-extract classification, and atomic refusal of captures that would exceed the
policy metadata capacity. The former was reproduced failing at backup before the
fix; its edited text remains outside work-only recall after restore.

Capture tests cover unavailable consent, Off before draft retention or retry,
changed destinations, and a real LocalService request whose response is lost:
recovery finds the original proposal/accepted record, does not create duplicates,
and leaves no pending proposal after approval. Policy changes do not automatically
replay an uncertain request.

Actual subprocess MCP discovery and calls test actor filters, opaque cursors,
cross-client and changed-scope rejection, response budgets, and Work/None with
Automatic/Off through the owner service and stdio bridge. These exercise executable
client contracts, not only direct store methods.

## Browser evidence

Edge opened the candidate Garden's existing Agent trust page against an isolated
synthetic owner service. Continue without saving persisted. Personal Ask me with
work saving disabled persisted. A conversation selecting None for recall, Ask me
for saving, and Personal as destination retained those choices after reload. Its
recall preview returned zero record previews and zero pins. The synthetic owner
service was stopped afterward; the installed Garden was not replaced.

## Running connections and remaining acceptance

The configured local `mother` connection was inspected read-only. It exposes actor,
cursor and response-budget inputs, but its capabilities do not advertise the new
`v1.memoryControls` marker and its host catalogue has no
`mother_get_memory_controls`. The separate hosted M.O.T.H.E.R app still advertises
older read descriptors without actor/cursor/budget inputs. Neither observation is
proof of new controls being enforced on the live connection.

To complete live acceptance:

1. Deploy the reviewed owner and bridge builds through the normal owner-controlled
   update process, preserving the existing native store and generation.
2. Configure the intended connected source's explicit choices and active
   conversation; bind that identifier through its private configuration. Preserve
   its existing token and grants. Independent simultaneous conversations need
   separate owner-issued connections; automatic host chat lifecycle binding is
   not implemented.
3. Refresh/reconnect tool discovery in the intended host. Verify that its actual
   schema exposes actor, cursor, budget and conversation inputs, and that
   `mother_get_memory_controls` reports the selected policy. If hosted publication
   remains stale, update that bridge's published catalogue before calling it fixed.
4. Repeat a bounded authorized recall and explicitly selected save/recovery check
   through that host. Confirm None excludes pins/persona and Off creates no capture
   drafts or canonical memories. Do not broaden grants to make checks pass.

Scoped graph and attachment tools deliberately report unavailable until an
equivalent classification boundary exists. Scoped persona/history are withheld.
These are explicit implementation limits, not empty-graph or stale-archive claims.
