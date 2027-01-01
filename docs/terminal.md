# Native terminal tools

The native executable exposes `mother inbox`, `mother db`, `mother garden ...` and `mother mcp --config ...`. Bare `mother` prints help. The former setup dashboard, tending screens, app discovery, connection repair and tunnel manager were removed with the SQLite runtime. Native owner inbox review remains available.

## Database viewer

Run `mother db` to open the separate [read-only database viewer](database-viewer.md) on an owner started with `--viewer`. It shows working records, the graph, revisions and physical tables. Run `mother db --help` for custom endpoints and private links.

## Agent connections

Run `mother garden connections` while the owner service is running. It checks the existing `*.service.json` files in the private `native-runtime` directory. For another layout use `--dir <private-folder>` or repeat `--config <file>`. Nothing is installed or started. A pipe or `--json` returns a one-time [status report](health.md).

The **Local** column shows the result of a local read. **Host read** shows the most recent read the bridge handled for that credential since the owner started. A green local result beside **No request** means the credential works but the bridge has seen no requests. **Request only** means a request arrived without an observed read. Times are local. Select a row for its last record reply, recovery advice and indexing status.

| Key | Action |
| --- | --- |
| ↑ / ↓ or k / j | Select a connection |
| Home / End | Jump to the first or last connection |
| r | Check the same files again |
| a | Toggle refresh every 15 seconds after a check finishes |
| Esc or q | Close the view |

## Review inboxes

Run `mother inbox`, or choose **Review memories** in the [Windows tray](windows-supervisor.md#windows-notification-area). M.O.T.H.E.R keeps running while you review, and proposals your assistants send appear in the list within a few seconds. If the service is stopped, the same command opens the database directly. A custom layout needs both `--db <garden.redb>` and `--endpoint <service.json>`.

| Key | In the list |
| --- | --- |
| ↑ / ↓, Page Up / Page Down, Home / End | Select a proposal |
| Enter | Read it in full |
| Space | Mark or unmark a tag change |
| a | Mark every tag change, or none |
| s | Show the marked tag changes for approval |
| v | Reopen the last save receipt |
| r | Refresh |
| Esc or q | Close |

A window at least 110 columns wide shows the selected proposal beside the list. While reading, **n** and **p** move to the next and previous proposal. After a save, **n** opens the next one.

Only changes that touch nothing but tags can be approved together. The approval page lists every one in full and needs a final **Enter**. Each is saved as its own operation with its own receipt. If one is refused, for example because the memory changed, the rest continue and the refused one stays in the list. If a result is uncertain, **Enter** checks that same operation before going on.

The running owner accepts inbox requests only on this computer, through the same private owner session as the [live Garden](garden-explorer.md). It must have been started with `--explore`, as the tray and `mother garden open` do. MCP tools and harness credentials cannot reach it or approve anything.

`mother garden v1-inbox --db <garden.redb>` still opens a database whose service is stopped. Graph proposals use `mother garden inbox --db <garden.redb>`, which also needs the service stopped. Piped invocations of all three list proposals as JSON. Read original attribution, sources, expected revisions and reviewed content before explicitly approving or dismissing a proposal. Editing a candidate is not approval. Conflicts or uncertain writes must retain their original request rather than silently rebase or replay.

The border shows shortcuts for the current step. Status messages stay visible as the text scrolls. In graph review, check the image privacy choices for each proposal before confirming. A new proposal starts with fresh choices.

A separately reviewed JSON request can use `mother garden review --db <garden.redb> --request <review.json>`, adding `--graph` for a graph batch. MCP cannot approve proposals. See [Living Memory](living-memory.md) and [graph proposals](garden-proposals.md).

Context reads, history, pins and handoffs remain available through authorized native v1 MCP tools. The former general owner record, pin, handoff, briefing, persona-update and launch commands have no current CLI replacements. [Historical validation](validation.md) preserves earlier terminal evidence without claiming those interfaces still exist.
