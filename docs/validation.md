# Current Garden qualification

## Repository checks

Run the native checks from the repository root. They use the locked Cargo workspace and synthetic data. On Windows, point `TMP` and `TEMP` at an [owner-private directory](garden-service.md#build-and-private-paths) if a shared temp directory fails validation.

```sh
cargo fmt --all -- --check
cargo typecheck
cargo lint
cargo test --workspace --locked
cargo build --release --locked
```

`cargo typecheck` covers all workspace targets and features. `cargo lint` runs Clippy with warnings as errors. Runtime code must handle failed lookups and use `GardenStore::open_active`. The few raw opens for recovery and backup validation have local, reasoned lint expectations. The tests check the resolved dependency tree and the HTTP client boundary.

The [Windows supervisor](windows-supervisor.md) is built into the Windows `mother` binary. The workspace tests check real owner recovery in temporary Gardens, startup settings in a simulated registry and tunnel recovery using a stand-in client. The closed Windows fixture also exercises a brief stall and a sustained freeze with a live process and an available service pipe. Allow about two minutes for this test. Run it separately with `cargo test --locked -p mother-supervisor --test recovery -- --freeze`. Verify a real sign-in and ChatGPT read separately. On Windows, `cargo build --release --locked -p mother-supervisor --bins` builds the standalone helpers.

For Garden changes, use the Node version in `web/garden/.node-version` and run these commands from `web/garden`.

```sh
npm ci --ignore-scripts
npm run check
```

The Garden check runs Oxlint, Knip, TypeScript, Node tests and the [embedded asset check](garden-explorer.md). Knip checks for unused files, exports and dependencies. It follows imports from the preview script and historical renderers so it can recognize shared helpers. If the asset check refreshes stale files, review the generated changes and rerun the check. Node is only needed for frontend development.

TypeScript checks the active browser JavaScript and build scripts without emitting files. Both check nulls and caught errors. Browser code still allows implicit `any`. The retained artwork sources listed in the Garden configs are outside these checks.

The [database viewer](database-viewer.md) embeds its own HTML, JavaScript and CSS directly in the native executable. After installing the locked frontend tools above, run these checks from the repository root.

```sh
web/garden/node_modules/.bin/oxlint --config web/garden/.oxlintrc.json --deny-warnings web/database
web/garden/node_modules/.bin/tsc -p web/database/tsconfig.json
node --test web/database/test/*.test.mjs
cargo test --locked --test database_viewer --test garden_open
```

The native tests use private synthetic stores. They verify table access, preserved record history, one-use launch links, isolation from the Garden and visibility of new writes made through a connected service client.

The Rust source test and Garden lint limit ordinary comments to three consecutive lines and 200 characters per block. API documentation, type annotations and license headers in documentation blocks are exempt. Keep the reason near the code and put longer procedures in `docs/`.

## Qualification evidence

Current removal qualification: [native-only runtime](benchmarks/native-only-runtime.md).

Memory context/privacy changes have separate [Windows, MCP bridge and browser verification](memory-controls-validation.md), including the remaining live deployment and hosted-catalogue acceptance steps.

Memory quality now has a separate [synthetic evaluation baseline](memory-evaluation.md#recorded-baseline-17-november-2026): 196 observations, honest no-model fallback, temporal/access hard gates, and retained quality failures. This is separate from storage/protocol qualification and real AnimaOS answer/host acceptance. The eval slice passes the four required Windows checks on its frozen source plus the dependency audit; concurrent checkout edits are excluded explicitly in that report.

The sole current runtime is the native redb Garden, including its v1 compatibility view. The SQLite runtime, feature and converter are removed. Current qualification must use this source and its native command/dependency boundary. The [G9 acceptance report](benchmarks/garden-acceptance.md) preserves source/build identity, commands, engine measurements, platform coverage, workflow results and unresolved gates for its recorded source; it is not proof of qualification after removal. The entries below preserve historical milestone evidence and do not establish current platform, scale or host acceptance. G8 source was integrated and pushed at `df6c6eb07337ab28a153f5c9decf27d63b34d8d1`; a source merge is separate from installation, migration or release publication.

The native implementation includes G7 v1 compatibility alongside graph storage, plus the local owner service and historical G8 cutover fences/journal recovery. New SQLite conversion and source activation are unavailable. See [G7 evidence](garden-compatibility.md#g7-qualification-2026-11-15), [G8 evidence](garden-cutover-validation.md), the [engine prototype measurements](benchmarks/2026-11-14-garden-engine.md), and the [G9 plan](superpowers/plans/2026-11-15-garden-release-qualification.md). Prototype results are not completed-engine measurements. Read failed, unavailable and truncated outcomes in the current report before drawing release conclusions.

Qualification keeps these boundaries separate:

| Gate | Required evidence |
| --- | --- |
| Native build | The [native checks](#repository-checks) run on Linux, macOS and Windows. |
| Runtime dependencies | `cargo test --locked --test native_only` checks the manifest and the resolved normal and build dependencies for SQLite. |
| Shared knowledge workflow | Selected proposal, explicit owner approval, preserved canonical ID/provenance in another authorized client, unselected noise absent, exact uncertain retries and restart. |
| Graph/recovery | Temporal evidence and contradictions, extension preservation, current access/retraction/index checks, full backup and fresh-generation restore. |
| Release A | Actual additive AnimaOS provider and retained native memory, including offline/revoked behavior and agent isolation. Separate-worktree focused tests do not prove AnimaOS main integration or host adoption. |
| Releases B/C | Native graph/v1 storage, service/IPC, retained historical journal recovery and measured scale. Record storage cost separately from service cost, and process interruption separately from physical power loss. |
| Platforms and hosts | Report each real runtime, CI and host/model check explicitly; cross-compilation and MCP subprocesses do not establish another platform or real host adoption. |

Proposal admission, owner approval, indexing and actual recall are independent observations. Persona adoption remains optional. Tests and benchmarks use synthetic stores and do not authorize model downloads, live migration, installed binary replacement or harness setting changes.

## Historical milestone archive

All entries below preserve the behavior, source identities and measurements of earlier releases. Legacy SQLite, conversion, setup dashboard, app/tunnel, model installer and removed general CLI examples are historical, not current runnable instructions. Native owner inbox review remains supported; its current entry points are documented in [setup](setup.md).

---

# Word ranking for memory search — 4 December 2026

On branch `feat/hybrid-recall-word-ranking`, not merged. No MCP tool schema, dependency or `README.md` change. Search ranks by shared words; `mother_get_context` `query` filters by the same rules. Results are in [memory evaluation](memory-evaluation.md#word-ranking-results-4-december-2026).

Run on an Apple M3 Pro, macOS 26.6, Rust 1.94.0, CPU only:

- `cargo fmt --all -- --check`, `cargo test --locked` (**386 passed**, seven existing ignores), `cargo clippy --locked --all-targets --all-features -- -D warnings` and `cargo build --release --locked`: all pass.
- `cargo tree --locked -e normal,build | grep -c "rusqlite\|libsqlite3-sys"` prints `0`.
- `cargo run --locked --release --example memory_eval -- --scale 1000,10000 --output evals/memory-v2/word-ranking-no-model.json`: exit 0, every hard gate passes.
- `MOTHER_EVAL_MODEL_DIR=<model dir> cargo run --locked --release --example memory_eval -- --output evals/memory-v2/word-ranking-minilm.json` with verified pinned all-MiniLM-L6-v2 files: exit 2 with only the two known model-mode hard failures, as in the baseline.

Not run: Linux and Windows (local or CI), any real host or harness, any real workspace, and GPU inference. The evaluation is synthetic and small; it does not measure the owner's own recall.

---

# Owner tending in the terminal — 12 November 2026

Committed directly to main from `ef373a3`, at the owner's request. Still version 0.5.0. No MCP tool, schema, record-shape or grant change; README title, poem and artwork unchanged.

- New owner commands that need no grant: `mother records` (list with pin and handoff state, optional kind, query and limit), `mother pins`, `mother pin`, `mother unpin`, `mother handoffs`, `mother assign --to <harness> | --clear` and `mother history`. They share the harness code paths and rules (pin limit, kinds, open tasks, current receiving grant) and record `@owner` as the actor.
- New terminal screen, **p** at home or `mother tend`: tabs for Pinned, Memories, Decisions and Tasks; `p` pins or unpins; `a` opens a chooser to hand an open task to a harness or to nobody; record text is stripped of control characters before display.
- The pin and history internals were split so harness and owner entry points share one implementation; the existing pin, history and handoff tests pass unchanged.
- `tests/tend.rs` (seven store tests), `tests/tend_cli.rs` (four CLI tests) and six screen tests in `src/tui/tend/tests.rs` failed first. They cover owner pins and their limits, handoffs and closed handoffs, record listing and filters, history without a grant, export and restore with `@owner` entries, each command, and the screen's tabs, pin toggle, chooser, refusals and sanitizing.
- The real screen was driven in a pseudo-terminal against a synthetic workspace: it opened, switched tabs, pinned a record with `p`, returned home and exited cleanly, and `mother pins` then listed the new pin.
- Full locked suite on macOS with Rust 1.94.0 and 1.99.1: **272 passed**, two existing optional model tests ignored. Formatting and strict Clippy passed on both.

Not exercised: the screen on Windows outside CI's unit tests, and on a real workspace. Owner commands print record text to the terminal. The screen lists at most 500 records and has no search of its own; use `mother records --query`. (Correction, 4 December 2026: `mother records` was later retired. Search memories through a connected harness with `mother_search_context`, or in the browser Garden from `mother garden explore`.)

---
# The hearth, stage 1: owner-triggered launches — 11 November 2026

Committed directly to main from `d485ebb`, at the owner's request after reviewing the proposal. Still version 0.5.0. No MCP tool, schema, record-shape or grant change; README title, poem and artwork unchanged. This deliberately relaxes the original "runs nothing" rule for the owner CLI only, recorded in the design notes and contributor guide.

- `mother launch <task> --launcher <name>` runs only launchers declared in the private `hearth/launchers.json`: absolute command, fixed arguments with `{prompt}` and `{task}`, optional working folder, timeout (default 1,800 s, at most 86,400), no shell. `mother launch --list` reports each launcher's readiness and problem.
- A launch checks the task is open, refuses while an earlier launch of it is pending or unknown (unless `--retry-unknown`), hands the task to the launcher's harness through the same checks as `mother_assign_task`, records a pending `action` by `@owner-launch` referencing the task, runs the command with output to a private log under `hearth/runs/`, and records `succeeded`, `failed` or `unknown` (stopped at its timeout) as the action's next revision. The prompt is fixed text naming the task ID only.
- The assignment checks were moved into `handoffs::set` so the tool and launches share them; the handoff tests are unchanged and pass.
- `tests/launch.rs` (six tests, two Unix-only) failed first. They cover a successful launch with its action, assignment and log; a failing command; a timeout recorded as unknown that blocks a blind relaunch until `--retry-unknown`; a prompt that carries the task ID and not a hostile task title; refusals that record and run nothing (missing file, unknown or relative launcher, unknown harness, closed task, bad ID); and the readiness list. The first Windows CI run failed the readiness test because it used `/no/such/program`, which is not an absolute path on Windows; it now uses a missing file in its own temporary folder.
- With synthetic data, a declared launcher started the real executable as a stand-in harness; the run succeeded, its log held that harness's briefing, and the runs folder was created owner-only.
- Full locked suite on macOS with Rust 1.94.0 and 1.99.1: **255 passed**, two existing optional model tests ignored. Formatting and strict Clippy passed on both.

Not exercised: launching a real Claude Code, Codex, Hermes or OpenClaw run, and Windows launches outside CI. The example launcher arguments in docs/hearth.md (`claude -p`, `codex exec`) should be checked against each harness's current CLI. Output logs are not size-limited.

---
# Addressed handoffs — 11 November 2026

Committed directly to main from `e425fdb`, at the owner's request. Still version 0.5.0. No change to the v1 record, receipt or core SQLite tables; README title, poem and artwork unchanged.

- New MCP tool `mother_assign_task` (and `Store::assign`) hands an open task to a harness named by its grant, moves it, or clears it with `null`. It requires `task:write`, an open task and a current receiving grant that can read the task; repeats report `changed: false`.
- Every context read includes `assignedToYou` (open tasks handed to the caller, up to ten, with who assigned them and when) and `assignedToYouSummary`; non-shared clients also receive `harnesses`, the active grant names. `mother brief` gains a "Waiting for you" section and the harness list. Done and cancelled tasks leave `assignedToYou`. Nothing is executed.
- Assignments live in an additive `assignments` table. Exports carry an optional `assignments` array validated against the bundle's task records; bundles without it still restore.
- `tests/handoffs.rs` (ten tests) and a two-process stdio test failed first. The pinned tool count in the soul-update stdio test moved from 10 to 11.
- With synthetic data, a `planner` MCP process handed a task to `hermes`; a separate `hermes` process saw it under `assignedToYou`, its brief listed it under "Waiting for you", and the real 0.4.0 executable still read the same workspace's context without error.
- Full locked suite on macOS with Rust 1.94.0 and 1.99.1: **249 passed**, two existing optional model tests ignored. Formatting and strict Clippy passed on both.

Not exercised: a real model choosing to hand work to another harness in conversation. A receiving harness only finds its work when it next starts or reads context; nothing wakes it.

---
# Harness setup and session briefing — 11 November 2026

Committed directly to main from `d9df9c6`, at the owner's request. Still version 0.5.0. No store, schema, tool or grant change; README title, poem and artwork unchanged (one link added to the link row).

- `mother brief --config <file>` prints a plain-text session briefing: read-context instruction, persona, pinned core, latest checkpoint and next step, unsettled tasks and actions, and category counts. Saved records are framed as data. It stays under 9,000 characters (Claude Code caps hook output at 10,000), trimming the persona and long pins first and saying so. An unreadable workspace prints a short note with the error code and no private content, and exits successfully.
- `mother connection --format` gains `claude-code` (a `claude mcp add --scope user` command plus a SessionStart hook running `mother brief`), `hermes` (`mcp_servers` YAML), `openclaw` (`openclaw mcp set` JSON) and `mcp-servers` (generic `mcpServers` JSON). Paths are canonicalized, with Windows verbatim prefixes removed; paths with quotes, `$`, backticks or `%` are refused for shell-command formats. Existing `json` and `codex` output is unchanged. Nothing edits a harness's own settings.
- Setup shapes come from each harness's documentation: Claude Code hooks and MCP pages, the Hermes Agent MCP guide (`mcp_servers` with `command` and `args`, `/reload-mcp`) and the OpenClaw MCP registry page (`openclaw mcp set <name> <json>`, Gateway stopped, `openclaw mcp doctor --probe`).
- `tests/harness_setup.rs` (seven tests) failed first. They cover briefing content, the size bound with a 30,800-character persona and twelve 5,000-character pins, revoked and shared clients, each setup format parsed back to the same command and arguments, and refusal of a config path containing `$`. The first Windows CI run failed three of these tests because they built expected paths with Windows' `\\?\` prefix (which the output correctly removes) and used a quote, which Windows file names cannot contain; the tests were corrected.
- The generated SessionStart command, run with `/bin/sh` in an empty environment from another directory, exited 0 and printed a 1,270-character briefing containing the pinned synthetic memory.
- Full locked suite on macOS with Rust 1.94.0 and 1.99.1: **238 passed**, two existing optional model tests ignored. Formatting and strict Clippy passed on both.

Not exercised: Claude Code loading the hook in a real session (the local `claude` CLI was not signed in), and any real Hermes, OpenClaw or Codex installation. The Codex global AGENTS.md location in the guide is from memory and should be checked against Codex's own docs.

---
# Pinned core memories — 11 November 2026

Committed directly to main from `dc8a816`, at the owner's request. Still version 0.5.0. No change to the v1 record, receipt or SQLite core tables; README title, poem and artwork unchanged.

- New MCP tool `mother_pin_record` (and `Store::pin`) pins or unpins a memory or decision. Every `mother_get_context` response includes `pinned` (visible, still-active pinned records with content up to 2,000 UTF-16 units, who pinned them and when) and `pinnedSummary`, independent of query, kind, time window and preview limit. At most 12 pins; the 13th is `RESOURCE_LIMIT`.
- Pins live in an additive `pins` table created on first pin. An executable without pin support opens the workspace unchanged, since the record payloads carry no new field. Exports include an optional `pins` array validated against the bundle's records; bundles without it still restore.
- Pinning requires the record kind's write scope; shared-access clients see only granted pins and cannot pin. Checkpoints and other kinds, retracted records and unknown IDs are rejected. Repeated requests report `changed: false`.
- Server instructions, the tool description and harness session instructions say to treat pinned records as the owner's core context and to pin only what the owner asks to be always remembered.
- `tests/pins.rs` (ten tests) and a two-process stdio test failed first. The pinned tool count in the soul-update stdio test moved from 9 to 10.
- Full locked suite on macOS with Rust 1.94.0 and 1.99.1: **231 passed**, two existing optional model tests ignored. Formatting and strict Clippy passed on both.

- Checked against the real 0.4.0 executable built from `031a2e6`: after 0.5.0 pinned a synthetic memory, 0.4.0 read context, wrote a record and exported the same workspace without error, and 0.5.0 still showed the pin afterwards. An export made by 0.4.0 does not contain pins.

Not exercised: no model in a connected harness has pinned a memory in a real conversation, and the owner terminal does not yet show or manage pins.

---
# Version 0.5.0 — 11 November 2026

Version bumped from 0.4.0 to 0.5.0 in `Cargo.toml` and its own `Cargo.lock` entry; no dependency changed. 0.5.0 contains the review fixes, CI, balanced context previews, lock release, checkpoint supersession, record history and time windows recorded below. `mother --version`, the MCP `serverInfo` version and `mother doctor`'s `serverVersion` report 0.5.0, so a doctor check now distinguishes an installed 0.4.0 executable from this build. A 0.4.0 executable rejects `supersedes`, `updatedSince` and `updatedBefore` as unknown fields and lacks `mother_get_record_history`, so every installed copy should be replaced together.

---
# Time windows for context and search — 11 November 2026

Committed directly to main from `7806e90`, at the owner's request. No SQLite schema, grant, stored-record, receipt or export change; README title, poem and artwork unchanged.

- `mother_get_context` and `mother_search_context` accept optional `updatedSince` (inclusive) and `updatedBefore` (exclusive). Each takes RFC 3339 with an offset or a `YYYY-MM-DD` date (midnight UTC). Bounds are normalized to UTC whole milliseconds, rounding extra precision up so comparisons against stored times stay exact, and echoed in `selection` or `search`. An unparseable value, a time without an offset, or a since that is not before the before is `INVALID_INPUT`.
- A window narrows previews and search candidates only; inventory and unsettled work stay workspace-wide. Any window makes context order `recent`, like a query or kind.
- `tests/time_window.rs` (five tests) and a search unit test failed first. They cover inclusive and exclusive bounds, combination with kind and query, normalization of dates, offsets and sub-millisecond input, empty windows, and malformed input. The exact-shape selection test gained the two new keys.
- Full locked suite on macOS with Rust 1.94.0 and 1.99.1: **220 passed**, two existing optional model tests ignored. Formatting and strict Clippy passed on both.

Not exercised: no model in a connected harness has used a window in a real conversation. The `mother search` and `mother context` CLI commands do not take window flags. An executable older than this change rejects either field as unknown.

---
# Record history — 11 November 2026

Committed directly to main from `ceb74a7`, at the owner's request. No SQLite schema, grant, stored-record, receipt or export change; README title, poem and artwork unchanged.

- New read-only MCP tool `mother_get_record_history` (and `Store::history`). It lists a record's revisions newest first with actor, commit time, status, excerpt and the client-chosen fields changed from the revision before, or returns one earlier revision in full. Revisions are read from the receipts every write already stores.
- Requires the read scope; shared-access clients receive `FORBIDDEN`, since earlier revisions may hold text outside their grant. Revocation is checked on every call. Revisions from before a restore are marked `currentGeneration: false`. A revision with no retained receipt is listed in `missingRevisions` and never reconstructed.
- `tests/history.rs` (nine tests) and a stdio test in `tests/mcp.rs` failed first. They cover cross-client attribution, full reads of an earlier revision, bounded lists, records that only reference the target, superseded checkpoints, a deleted receipt, restore across generations, shared and revoked clients, and malformed requests. The pinned tool count in the soul-update stdio test moved from 8 to 9.
- The AnimaOS adapter's required-tool list is unchanged, so connecting through an older executable still works; the new tool is simply available where present.
- Full locked suite on macOS with Rust 1.94.0 and 1.99.1: **214 passed**, two existing optional model tests ignored. Formatting and strict Clippy passed on both.

Each call scans the receipts table with a text prefilter. Against a synthetic table at the 100,000-receipt capacity limit (147 MB), the query took about 145 ms on an Apple Silicon Mac, so no index was added.

Not exercised: no model in a connected harness has called the tool in a real conversation.

---
# Checkpoint supersession — 11 November 2026

Committed directly to main from `8d3d842`, at the owner's request. No SQLite schema, grant, stored-record or receipt-shape change; README title, poem and artwork unchanged.

- `mother_checkpoint` and `mother_write_record` accept an optional `supersedes` object with the ID and expected revision of an earlier active checkpoint. Saving the new checkpoint and retiring the earlier one commit in one transaction. The retirement is a normal revision attributed to the writing client, with its own receipt under a server-generated operation ID. The advertised tool schemas, descriptions, server instructions and harness session instructions state this.
- Rejected without writing anything: a stale target revision or an already superseded target (`CONFLICT`), a missing target (`NOT_FOUND`), a target that is not a checkpoint (`KIND_MISMATCH`), and `supersedes` on a non-checkpoint record, with malformed fields or naming the record being revised (`INVALID_INPUT`). A retry of the same operation returns the same receipt and retires nothing further; the same operation ID with a different target is `OPERATION_REUSED`.
- `tests/supersede.rs` covers each of those, plus export and restore of a workspace containing a retirement. The tests failed first.
- A synthetic stdio session against the built executable saved a checkpoint, saved a second one superseding it, and read context showing one recallable checkpoint and one retained historical record.
- Full locked suite on macOS with Rust 1.94.0 and 1.99.1: **204 passed**, two existing optional model tests ignored. Formatting and strict Clippy passed on both.

Not exercised: no model in a connected harness has chosen to pass `supersedes` in a real conversation. Checkpoints that are already active are not retired retroactively. An executable older than this change rejects a request containing `supersedes` as an unknown field, so update every installed copy before relying on it.

---
# Balanced context previews and lock release — 11 November 2026

Committed directly to main from `9369de0`, at the owner's request. No schema, grant, stored-record or tool-input change; README title, poem and artwork unchanged.

- **Balanced previews.** An unfiltered `mother_get_context` now lets record categories take turns for the preview limit instead of returning the newest records of any category. The live workspace had reached twelve recallable checkpoints and no recallable memories, and a newest-first list shows only checkpoints once they outnumber the limit. `selection.order`, `selection.returnedByKind` and `selection.omittedByKind` are additive. Requests with a query or kind, and `mother_search_context`, behave as before. The advertised tool description states the new order.
- **Regression tests** in `tests/balanced_context.rs` failed first: crowding by thirty checkpoints, newest-of-each-category selection with newest-first presentation, unsettled tasks/actions before settled ones, unchanged output within the limit, filtered requests staying newest-first, historical records never previewed, and shared clients balanced within granted records only.
- **Lock release.** `connection::lock_tests` and several AnimaOS setup tests failed about one run in three on macOS, including at `031a2e6`. An advisory lock was released only when its last descriptor closed, and a child process started by another thread holds a copy of that descriptor until it execs. Both locks now use one guard that unlocks explicitly on drop. A deterministic test holds a duplicate descriptor across the drop; it failed before the change. Twenty-five consecutive runs of the binary's unit tests then passed.
- Full locked suite on macOS with Rust 1.94.0 and 1.99.1: **197 passed**, two existing optional model tests ignored. Formatting and strict Clippy passed on both.

Not exercised: no connected harness has read the balanced previews in a real conversation, and installed MCP processes still run the previous executable until it is replaced and reconnected.

---
# Review fixes and continuous integration — 11 November 2026

Committed directly to main from `12af33c`. README title, poem and artwork unchanged. No schema, contract, grant or stored-record change.

- **Connect marker.** A `runtimes connect` that exits successfully and is then inspected as this connection's own running runtime now clears the reconciliation marker even when that runtime is not ready yet. Previously the marker stayed unless the immediate inspection was already ready, so once that runtime later stopped, every `mother connect chatgpt` (including the Windows sign-in launcher) was refused until an explicit disconnect. Timeouts, failed commands and stopped or unknown inspections still keep the marker.
- **Model directory.** `MOTHER_MODEL_DIR` is now preserved in the tunnel-client environment beside `MOTHER_HOME`, so the tunnelled MCP server finds a model installed outside the default directory.
- **Model download.** The one-minute limit was a total budget for each response body, which capped the 91 MB asset at roughly 12 Mbit/s. It is now a per-read stall limit; the documented five-minute deadline per download is unchanged.
- **Search.** A search with no eligible records no longer reports `index_incomplete`; it matches `mother index`, which already reported that state as complete. Neighbouring-sentence context now survives line breaks, CRLF and repeated punctuation instead of being replaced by an empty segment.
- **Docs.** The AnimaOS guide now states that `localhost` is accepted and rewritten to `127.0.0.1`, as the adapter already did.
- **CI.** `.github/workflows/ci.yml` runs formatting, the locked test suite, strict Clippy and the locked release build on Linux, macOS and Windows for pushes to main and pull requests.

Each code fix has a regression test that failed first. Full locked suite on macOS: **189 passed**, two existing optional model tests ignored. Formatting, strict Clippy and the locked release build passed there. A synthetic owner walk-through on macOS in a temporary `MOTHER_HOME` (init, grant, context, connection, doctor, export, restore) succeeded with owner-only file modes.

Not exercised: no tunnel-client was run and no model was downloaded, so the marker and download changes rest on their unit tests and the pinned ureq 3.5.1 timeout semantics. Windows and Linux results come only from CI. Open review notes, not changed here: the generated tunnel profile `<alias>.yaml` is checked with a JSON parser, which is only correct if tunnel-client writes JSON there; an interrupted model install can leave a `.mother-model-install-*` staging directory behind; tunnel-client paths are accepted without checking the execute bit on Unix.

---
# Connection health and installed rollout — 10 November 2026

Feature branch `g9000/connection-health`, based on main `2cee6df`. Independent M.O.T.H.E.R implementation; README poem and artwork unchanged. This section supersedes older deployment-pending notes below.

- Native home **t** selects an existing private grant and performs current-executable MCP initialization, discovery and an unfiltered context read. `mother doctor --config <private.json> --json` exposes the same redacted diagnostic. Ten-second deadline, 2 MiB/32-message limits and owned child/reader cleanup apply. Workspace identity and six-category totals are validated; unavailable inventory never becomes inferred zeros.
- Full locked release suite: **159 passed**, two existing optional model tests ignored. Formatting, strict release Clippy, release build and independent review passed. Coordinator reran the full suite, formatting and strict Clippy in the final tree. Regression coverage includes old/malformed counts, identity mismatch, revoked/invalid configs, timeout/cancellation, output limits, notification handling, read-only effects and replaced foreign-workspace configs.
- Installed the verified build at existing client executable paths with rollback backups, preserving configurations, grants, persona and running processes. Installed SHA-256: `ee76eef046f096022e0b8f0e02cdece5d36ad76747179c20a3dd9cf70a80b77c`. Each existing ChatGPT, Claude Desktop, Hermes, Codex and AnimaOS grant passed the installed local doctor check against the same workspace. Existing host processes are not assumed reloaded solely because the file changed.
- AnimaOS was reconnected through its versioned owner API and returned ready/automatic with eight discovered tools. ChatGPT's private tunnel was started and reported healthy. An actual ChatGPT conversation returned the updated category inventory, correctly separating an empty memory filter from nonempty checkpoint context.
- Synthetic live loop: a local MCP process using the existing AnimaOS proposal grant submitted a clearly labeled draft; normal recall excluded it while pending. The native owner inbox reviewed and saved it. Codex read revision 1. A second local MCP process submitted its correction with the current revision; native review showed before/after and saved it. Codex and an actual ChatGPT conversation read revision 2 with the corrected synthetic marker. Finally the test record was retracted and literal search returned no match. This was a local MCP proposal test, not a successful AnimaOS model-generated proposal.
- Native installed TUI smoke verified inbox save/correction, home **t**, actual verified-read report and Page Down access to all six categories. No private token, persona or record content appears in the diagnostic report.

Remaining host acceptance: two explicitly approved AnimaOS model prompts did not complete the workflow. The first failed discovery; the second found the context reader but ended before invoking it. No third provider prompt was sent. ChatGPT's current six-tool grant lacks proposal scope; it correctly stopped rather than writing a canonical record as a fallback. Actual Claude Desktop and Hermes conversations were not exercised. These host boundaries remain explicit; local doctor success does not establish them. Publication was authorized by the owner after this validation; consult Git history for the resulting commit.

---
# Context inventory response — 10 November 2026

Feature branch `g9000/context-counts`, based on main `4df847d`.

- Added workspace-wide canonical and recallable totals and counts for all six categories, separate query/kind/preview coverage, a plain-language summary and exact task/action unsettled-work totals. Legacy preview fields and limits remain compatible. Historical records remain excluded from recall; unreviewed proposals are not canonical records.
- New regression tests first failed on missing inventory. Coverage includes checkpoint-only and empty workspaces, every category, retained historical records, filters/limits, proposal exclusion, authorization and unsettled-work truncation. Actual stdio protocol assertions verify the additive fields.
- Full locked release suite: 146 passed, two existing optional model tests ignored. Formatting, strict Clippy, release build, docs-code-sync and diff checks passed. Independent read-only review approved after correcting Windows temporary-directory lifetime in tests. Verified owned synthetic scratch was cleaned.
- A read-only CLI check using the existing AnimaOS client grant and the updated binary returned 14 canonical records: 12 recallable checkpoints and two retained historical memory records. Recallable memory count was zero while total context remained clearly nonempty. No stored records or client credentials were changed by that check.

The built executable has the new response. Installed MCP processes have not been upgraded or reconnected for this feature; live model use of the new summary remains a separate deployment/acceptance step. No commit, merge or push performed for this branch.

---
# Live AnimaOS discovery compatibility fix — 10 November 2026

The live owner setup created and enabled its connection, but AnimaOS rejected tool index 0 with SchemaRejected. Root cause: the preserved v1 M.O.T.H.E.R catalog explicitly declares Draft-07, while AnimaOS normalizes and compiles only JSON Schema 2020-12. The catalog uses shared constraints, so the MCP adapter now projects only the root dialect marker to 2020-12; the v1 source contract and domain validation are unchanged.

- Added a real stdio catalog regression; confirmed failure for mother_get_context before the fix.
- Full locked release suite: 139 tests passed, two existing optional embedding-model tests ignored. Clippy and release build passed.
- Installed the fixed executable at the same existing private path, preserving a before-schema-fix backup. Source and installed SHA256 matched: 966b161148c11dd85c985f46fd39d545b57fcb4c0cb96c51399bd1cb0a17d22b.
- After the owner closed setup windows, one leftover setup process was identified and stopped; unrelated M.O.T.H.E.R clients were preserved.
- Read current live connection metadata (enabled, idle/degraded, version 2), verified its exact installed executable/agent identity, and made one versioned reconnect request. AnimaOS returned HTTP 200, state ready, automatic access and all eight M.O.T.H.E.R tools. No duplicate or replacement connection was created.
- This proves live discovery and AnimaOS policy availability. Actual conversational read/proposal acceptance remains a separate user check; no synthetic personal memory was written.

---

# AnimaOS TUI setup validation — 10 November 2026

Feature branch `g9000/animaos-tui`, based on local main `5af2959`. Independent optional HTTP adapter; no AnimaOS source changes.

- Full locked release suite: **138 passed**, two existing optional embedding-model tests ignored. Formatting, strict Clippy and release build passed. After strengthening the automatic-policy fixture to mirror real `needs_review` state, all 17 adapter/setup tests passed again.
- Synthetic HTTP tests cover separate owner/API-gate headers, loopback-only requests, no redirects, bounded responses, exact grant/workspace/generation/scope validation, locking, conflicting entries, versions, current tool discovery, automatic/review/denied permissions and lost or malformed create/enable/connect responses.
- Windows fake HTTP sockets were corrected to blocking mode; teardown preserves the original failure instead of panicking again. Tests pass in parallel.
- Native PTY smoke opened `mother connect animaos`, verified the setup screen and masked synthetic input, cancelled and exited. No HTTP connection or private workspace was created by that screen-only check.
- Independent read-only review approved the final implementation. No live credentials were read and no existing harness configuration was changed as a test.

Actual owner authentication, connection to a running AnimaOS agent, and conversational read/proposal acceptance remain user setup steps. Discovery alone does not prove a conversation used the tools. The tested build is not installed automatically.

---

# Living Memory validation — 9 November 2026

Independent feature worktree based on `1e9f709`, branch `g9000/living-memory`. Synthetic data only; no AnimaOS code or runtime dependency.

- Full `cargo test --release --locked`: **119 passed**, zero failures; two existing optional embedding-model tests ignored. Release mode was used because the existing debug executable was locked by the running app, which was left running.
- `cargo fmt --all -- --check`, `cargo build --release --locked` and `cargo clippy --locked --all-targets --all-features -- -D warnings`: passed. Commands reused the existing absolute M.O.T.H.E.R target directory.
- Real stdio subprocess test: submit a decision, verify it is absent from normal recall/search, approve locally, retrieve through a second process, submit/approve a correction, retrieve the same ID at revision 2 from the first process.
- Store tests cover isolated drafts, immutable attribution, edited approval, dismissal, exact deduplication, related-record warnings, grant/revocation checks, concurrent/stale approvals, cross-family operation collisions, capacity rollback, malformed export audit, clock rollback and restored-generation blocking.
- Native interactive terminal smoke: queued a synthetic proposal through MCP, opened `mother inbox`, inspected source/before/after, edited content, returned to review, explicitly confirmed Save, and quit cleanly. A subsequent export contained exactly one approved record with the edited content and `@owner-review` actor, plus the saved proposal and its portable receipt. The temporary workspace was removed afterward.
- TUI tests cover Unicode/multiline editing, cancellation, explicit confirmation, frozen operation retries, control-character handling, long-content scrolling, minimum-size focused-field visibility, literal cursor-marker text and multiline list titles.
- Independent specification and final code-quality reviews approved after reproduced regression fixes.

This proves the implementation and synthetic protocol/native terminal workflow. Installed ChatGPT, Claude, Hermes and Codex connections have not been upgraded or restarted for Living Memory. Their discovery of the new proposal tools and actual conversational capture remain live-host acceptance steps. The existing direct-write scopes remain capable of direct writes; use the proposal tool for review-first capture, or a separate `read,context:propose` grant for a proposal-only client.

---

# Validation — terminal connections v0.4.0, 9 November 2026

- `cargo test --locked --quiet`: 89 passed; two optional actual-model tests excluded. Existing CLI, storage and MCP suites passed.
- `cargo fmt --all -- --check`, `cargo build --release --locked`, `cargo clippy --locked --all-targets --all-features -- -D warnings`, and `cargo doc --no-deps --locked`: passed.
- Focused regression coverage includes non-terminal behavior, dashboard/setup rendering, masked credentials, failed-save draft retention, runtime identity and direct health verification, stopped-runtime recovery, bounded failures, uncertain effects without replay, crash-released operation locks, and startup ownership.
- An actual Windows terminal smoke test opened the dashboard and setup, cancelled without saving, and exited with terminal restoration. The installed release subsequently saved the existing non-secret connection details through the reviewed setup form and correctly reported `MissingCredential`, with sign-in startup off.
- The official tunnel-client v0.0.20 missing-alias response was checked locally and added as a regression fixture. Release installation was verified by hash and version; new terminals select 0.4.0. Existing Codex MCP configuration and processes were preserved.

The native credential write and Windows sign-in startup are covered by injected unit tests, not live acceptance. No runtime API key was entered, no tunnel was started, and ChatGPT discovery/read/save/readback remain pending. macOS/Linux behavior was not exercised on this Windows host. Two optional actual-model fixtures were not rerun because the retrieval implementation is unchanged. README artwork, poem, persona and canonical memory implementation are unchanged.

---

# Validation — private ChatGPT tunnel preparation, 9 November 2026

A private tunnel was created and its intended organization/workspace associations were verified. The official tunnel-client v0.0.20 archive matched its published SHA-256. A separate M.O.T.H.E.R grant limited to read, memory writes and checkpoint writes was created after a private backup; the installed CLI read the existing workspace through that grant. Profile initialization and the private PowerShell launcher syntax were checked.

Runtime-key entry, runtime health/polling, ChatGPT plugin discovery, and actual ChatGPT read/save/readback remain pending. The [private tunnel guide](chatgpt.md) documents the remaining acceptance steps. No private identifiers or credentials are included here.

---

# Validation — existing workspace SOUL updates v0.3.2, 9 November 2026

- `cargo test --locked`: 62 passed; 2 optional real-model tests excluded from this offline run.
- Both opt-in actual-model release fixtures passed separately.
- Formatting, all-target/all-feature Clippy with warnings denied, release build and Rust docs passed.
- Independent review found no substantive issue.

New regression tests cover explicit owner CLI inspection/update, mandatory expected hash, same-content no-op, stale retry rejection, blank/BOM-only/oversized drafts, direct Store validation, two concurrent owners (exactly one success), preserved workspace/records/receipts/grants, updated export/restore, already-connected MCP clients and in-flight search freshness.

The versioned 0.3.2 executable was installed after private backups. A synthetic temporary workspace was opened by an actual installed 0.3.0 MCP process, updated with the installed 0.3.2 CLI, and read again through the same process. It returned the new persona/hash without restart and preserved workspace identity. The owned temporary workspace was cleaned. The real workspace was only read: its persona and identity matched the previous installed CLI. No new personal persona text was supplied or imported. Codex configuration selects 0.3.2 on next start and new terminals select its CLI; the existing connected server remains usable.

---

# Validation — owner-supplied SOUL v0.3.1, 9 November 2026

The executable no longer embeds the maintainer's persona. New workspaces load an explicit `init --soul` path or SOUL.md beside the selected database; missing or invalid files do not fall back to a repository persona. Existing stored snapshots remain unchanged.

- `cargo test --locked`: 57 passed; 2 optional real-model tests excluded from this offline run.
- `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets --all-features -- -D warnings`, `cargo build --release --locked`, and `cargo doc --no-deps --locked`: passed.
- Both actual-model release fixtures passed again before integration: semantic retrieval acceptance and MCP restart/cache reuse.
- Regression checks cover explicit selection, database-relative selection, unrelated working-directory files, missing/invalid/oversized/blank/BOM-only text, snapshot stability, and persona export/restore.
- Review's BOM-only validation finding was reproduced, fixed and verified. No new retrieval algorithm changes were made.

Installed the verified 0.3.1 binary in a new private version directory after backing up state/configuration. Its bytes do not contain the old personal persona phrase; the personal SOUL.md file remains unchanged. Reads through the previous and new installed binaries returned equal context after excluding capture timestamps. User PATH selects 0.3.1 for new terminals and the Codex launcher selects it on the next server start. The current live chat continues using the verified 0.3.0 process; no second restart is required to preserve existing context because this correction changes initialization only.

---

# Validation — local semantic context v0.3.0, 9 November 2026

Environment: Windows, Rust 1.93.0, Candle 0.9.2, tokenizers 0.22.2, pinned all-MiniLM-L6-v2 CPU model. Exact dependencies are locked in Cargo.lock.

- `cargo fmt --all -- --check`: passed.
- `cargo test --locked`: 54 passed, 2 optional real-model tests ignored in this offline run.
- `cargo clippy --locked --all-targets --all-features -- -D warnings`: passed.
- `cargo build --release --locked`: passed.
- `cargo doc --no-deps --locked`: passed.
- Both opt-in release tests documented in [semantic search](semantic-search.md) passed using the actual verified local model, not injected vectors.

The real-model fixture retrieved all four expected records from paraphrased queries, including a clause after a long unrelated prefix with the relevant written-notice sentence in the returned contextual snippet. It also checked an irrelevant query, exact identifiers, source offsets, corrections/retractions, zero-token text, cache reuse, CLI access and revocation. The separate stdio fixture verified semantic MCP retrieval and persisted-cache reuse after restarting the process. In one local release run, preparing 28 passages took about 692 ms and cached queries took 12–13 ms; these small synthetic timings are not a general performance guarantee.

Offline tests additionally cover stale revisions and restore generations, concurrent cache profile changes, model unavailability/busy fallback, corrupt cache vectors/offsets, explicit capacity/partial coverage and existing writes/receipts/export behavior. Model download was explicit and verified against pinned hashes; no private context was sent to an embedding service. The README, artwork and SOUL.md remain unchanged.

These are functional acceptance fixtures, not a broad relevance benchmark. The initial model is English-focused; coverage and similarity limitations are documented. No third-party memory engine, automatic extraction or history import was added.

## Installed private instance

The verified 0.3.0 executable was installed in a versioned private directory alongside the running 0.2.0 binary. SQLite, client configuration, Codex configuration, prepared launcher and user PATH were backed up privately. Only the MOTHER command in Codex configuration changed; other settings and existing grants were preserved.

The installed CLI and a fresh installed MCP subprocess both retrieved the existing setup checkpoint semantically. The MCP process advertised all six tools and the optional search mode, reused the CLI-built cache, and read the unchanged current revision. Canonical exports before and after retrieval were equal after excluding the export timestamp; the client credential file was unchanged. These checks did not write synthetic records into the personal workspace.

A broad question about an assistant remembering work between sessions returned no hit at the unchanged 0.35 threshold. Two more specific questions about Codex setup retrieved the checkpoint. This is recorded as a recall limitation, not hidden by lowering the threshold. After the owner restarted the server, the current Codex chat advertised the new search modes and directly retrieved the setup checkpoint with `semanticUsed: true`. This verifies the live 0.3.0 chat connection separately from subprocess checks.

---

# Historical validation — Rust v0.2.0, 9 November 2026

Environment: Windows, rustc/cargo 1.93.0, rmcp 3.9.0, rusqlite 0.41.1 with bundled SQLite. Exact dependency versions are in Cargo.lock.

## Native checks

- `cargo test --locked`: 28 tests passed, zero failures. The process-crash helper is included in the count.
- `cargo clippy --locked --all-targets --all-features -- -D warnings`: passed.
- `cargo build --release --locked`: passed; standalone Windows executable built.
- `cargo fmt --all -- --check`: passed.
- `cargo doc --no-deps --locked`: passed.

The native suite maps every original test and exercises database persistence, corrections, retractions, grants/revocation, bounded context, references, safe retries, two-process revision/duplicate-operation races, interrupted restore, clock rollback, portable capacity, exclusive file creation and owner CLI workflows. Extra coverage handles numeric normalization, Unicode search, UUID validation and malformed tool inputs.

## Cross-runtime evidence

Before removal, the TypeScript baseline at 6f6e0cc passed all 21 tests. Its original three MCP tests then passed against the Rust server through the official TypeScript SDK. No raw transcript or live personal context was used.

The synthetic v1 SQL fixture preserves the exact original grant hash, workspace identity, records and operation receipts. Rust opened it without migration and replayed all seven original requests, including a request whose record had subsequently been corrected. In a separate differential check, TypeScript replayed a Rust-created operation and both runtimes produced semantically equal exports. The fixture is retained for native regression testing.

## Existing private instance

A private SQLite recovery backup and client/launcher copies were made outside Git before installation. The tested Rust release executable was installed in the existing private M.O.T.H.E.R data folder. A real stdio client used the existing credential file to initialize MCP, list all six tools and retrieve context. A credential-free continuity export was also saved privately.

Logical hashes over every row of metadata, clients, records and operations, plus user_version, were identical before and after the read-only checks. The client JSON file's hash was unchanged. The prepared Codex connection entry now launches the Rust executable. No workspace or grant was recreated and no personal facts were imported.

## Limits

This proves local protocol and storage compatibility. It does not prove a conversation in a live Codex/Claude/AnimaOS host. No existing M.O.T.H.E.R entry was present in the inspected Codex configuration, and no live harness settings were changed. Remote HTTP/OAuth deployment, web ChatGPT integration, cross-machine synchronization and full transcript ingestion remain unsupported. The historical compatibility checks above record the runtime differences tested at that stage.
