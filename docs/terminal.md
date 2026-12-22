# Native terminal tools

The native executable exposes `mother db`, `mother garden ...` and `mother mcp --config ...`. Bare `mother` prints help. The former setup dashboard, tending screens, app discovery, connection repair and tunnel manager were removed with the SQLite runtime. Native owner inbox review remains available.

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

Follow [setup](setup.md) and [the local service guide](garden-service.md) to create a native store, provision separate harness credentials and start the owner service. Stop the service before direct owner database administration, then restart it afterward.

`mother garden v1-inbox --db <garden.redb>` opens v1 proposal review and `mother garden inbox --db <garden.redb>` opens graph review when both input and output are terminals. Piped invocations list proposals as JSON. Read original attribution, sources, expected revisions and reviewed content before explicitly approving or dismissing a proposal. Editing a candidate is not approval. Conflicts or uncertain writes must retain their original request rather than silently rebase or replay.

Use ↑ and ↓ to select a proposal and Enter to inspect it. Page Up and Page Down move by a visible page. Home and End jump to the beginning or end of the list or review. The border shows shortcuts for the current step. Status messages stay visible as the text scrolls. In graph review, check the image privacy choices for each proposal before confirming. A new proposal starts with fresh choices.

A separately reviewed JSON request can use `mother garden review --db <garden.redb> --request <review.json>`, adding `--graph` for a graph batch. MCP cannot approve proposals. See [Living Memory](living-memory.md) and [graph proposals](garden-proposals.md).

Context reads, history, pins and handoffs remain available through authorized native v1 MCP tools. The former general owner record, pin, handoff, briefing, persona-update and launch commands have no current CLI replacements. [Historical validation](validation.md) preserves earlier terminal evidence without claiming those interfaces still exist.
