# Local Garden owner service

One owner process holds the native Garden database open. Each harness connects through its own private service credential and an MCP stdio bridge. Bridges never open the database, start another owner or automatically retry a mutation. The service uses local Windows named pipes with remote clients rejected, or a Unix-domain socket. The optional `--explore` flag serves the [Garden reader](garden-explorer.md) and [owner attachment review](media-bridge.md) on a separate loopback listener. The independent `--viewer` flag enables `mother db` on its own loopback listener with a separate [read-only database viewer](database-viewer.md) session.

## Build and private paths

Build the native executable:

```powershell
cargo build --release --locked
```

The executable is `target/release/mother.exe` on Windows or `target/release/mother` elsewhere. The commands below assume it is available as `mother`. Every build uses the native redb Garden; the SQLite runtime and converter are removed. Old SQLite configs fail explicitly without creating or migrating a store. See [historical cutover recovery](garden-migration.md).

Keep the database, endpoint descriptor and credentials outside the repository in an owner-private local directory. The endpoint directory must already exist. Unix requires mode `0700`; ancestors must prevent untrusted replacement. Windows verifies directory ownership, DACLs and the parent chain. Symlinks, reparse boundaries and hard-linked database aliases cannot establish a serving endpoint. Create a dedicated private directory rather than weakening these checks.

On Windows, an AppContainer or capability SID is not trusted because of its
prefix, length or association with a sandbox. Only the current process user,
SYSTEM and Administrators receive the existing trusted-principal treatment.
An unknown principal's ancestor allow ACE is rejected when it grants child
deletion, directory deletion, DACL/owner changes, or generic write/full access.
Read, traverse and synchronize rights on an ancestor do not trigger that check.
The endpoint directory itself stays owner-only, including its future contents;
an untrusted read grant there is rejected even when it would be harmless on an
ancestor. Ancestor inherit-only ACEs and Creator Owner inheritance keep their
existing semantics. Deny ACEs are not used to excuse a dangerous allow ACE, and
unsupported ACE forms fail closed.

Admission errors retain `MIGRATION_FENCED`. For a rejected allow ACE they identify
the private-directory/ancestor relationship, ancestor depth and access mask,
without echoing private paths, identity SIDs, credentials or security descriptors.
Missing, null or unreadable DACLs also fail closed; a null DACL never becomes an
SDK panic. These checks inspect permissions and do not repair or rewrite ACLs.
They are conservative snapshot checks, not a complete Windows effective-access
calculator or a guarantee against every filesystem race. If a parent really
permits untrusted replacement, Mother refuses admission; safely supporting such
a parent requires a separate anchored-access design. A child exclusion or an
unknown-SID whitelist is not an equivalent protection.

## Provision and start

To keep the database unreadable when its disk, a snapshot or a copy is stolen, use an [encrypted Garden](garden-encryption.md).

For a new native workspace, supply your own persona and provision each harness before starting the owner. This example grants canonical reads and reviewed capture to one companion; graph authority remains independent.

```powershell
mother garden init --db "C:\private-data\mother\garden.redb"
mother garden compat-init --db "C:\private-data\mother\garden.redb" --soul "C:\private-data\mother\SOUL.md"
mother garden grant-v1 codex --db "C:\private-data\mother\garden.redb" --out "C:\private-data\mother\codex.native.json" --access companion --subject codex --scopes read,context:propose
mother garden service --db "C:\private-data\mother\garden.redb" --endpoint "C:\private-data\mother\service.json"
```

The service prints its public endpoint identity, then remains in the foreground. A second owner of the same database fails. Historical prepared cutover destinations remain fenced and cannot serve; the current executable has no source activation command. Inspect their existing journal rather than bypassing its fence. For an existing native workspace, reuse its database and owner-issued grants instead of running initialization again.

While the owner runs, use another terminal to create the bridge configuration:

```powershell
mother garden service-config --config "C:\private-data\mother\codex.native.json" --endpoint "C:\private-data\mother\service.json" --out "C:\private-data\mother\codex.service.json"
```

Configure that harness to launch:

```powershell
mother mcp --config "C:\private-data\mother\codex.service.json"
```

Repeat with a separate owner-issued grant and output file for each harness. `service-config` authenticates the running owner and writes a new file exclusively; it preserves the supplied grant and token. It neither creates additional authority nor edits harness settings. A previously activated cutover destination needs explicitly reissued native credentials first; reissue does not activate a prepared destination. Graph-only setup can omit v1 initialization and use the [graph provisioning commands](garden-proposals.md).

The service configuration requires `version: 3`, `backend: "garden_service"`, `endpointPath`, `workspaceId`, `generation`, `clientId` and `token`. Its optional `conversationId` binds this connection to the owner's active conversation and prevents tool arguments from selecting a different conversation. `service-config` preserves this binding from the direct native configuration. See [memory controls](memory-controls.md) before configuring it; unknown or inactive conversations never fall back to unrestricted context. Other unknown fields and formats fail closed. The endpoint descriptor contains public identity and address only. Keep both credential files private; debug formatting redacts their tokens.

### Startup and owner restarts

On Windows, [automatic recovery](windows-supervisor.md) is on by default for owners launched by `garden open` in the standard layout. An installed copy also registers sign-in unless you opt out. A direct `garden service` stays in the foreground under its own manager. Pause recovery before stopping a managed owner and stop the watcher before replacing its executable. Resume after verifying the upgraded owner.

When a host starts first, its stdio bridge gives the initial capability read a three-second retry window for a missing endpoint descriptor, an unavailable or busy owner, or an owner restart. In-flight IPC deadlines still apply. Invalid credentials, malformed descriptors and workspace or generation mismatches fail immediately.

A running bridge checks the owner identity before handling a request. If the owner has restarted in the same workspace and generation, the bridge authenticates again with the existing credential and rebuilds its tool list. A change during a request can still interrupt it. No host request is replayed. Reconcile uncertain writes with the original operation UUID. Refresh cached tools in the host after a catalog change. Use [connection checks](health.md) to compare local reads with observed host requests.

## Upgrade an existing owner and verify recall

1. Build the release executable while the existing owner is running. Identify the executable used by the owner and by each harness bridge, the existing database and endpoint, and the launch options you need to preserve. Keep the previous executable available until a connected host verifies the upgrade.
2. Stop the existing owner from its service manager or foreground terminal. Point its launcher at the release executable and start it with the same database, endpoint and options (including `--explore` if previously enabled). Reuse the existing service credentials. A binary upgrade needs neither initialization nor a new grant.
3. Restart each harness bridge with the release executable and its current service config. From the connected host, run `mother_get_capabilities`. For size-limited recall, verify that `v1.explicitReadBudget` and `v1.readOriginal` both equal `1`.
4. In that host, call `mother_get_context` with a known, authorized query, `limit: 1` and `maxResponseBytes: 4096`. Open a returned ID with `mother_read_original` at the same budget. Follow its cursor until the host has the original. Repeat from each host you intend to use. Record the host, result and time without copying the memory contents.

If capabilities still show an older version, check the executable paths used by the running owner and bridge, then refresh the host's tool catalog. See the [bounded recall examples](bounded-mcp-reads.md) and [connection diagnostics](health.md).

## Memory and disk use

The owner keeps at most 32 MiB of database pages in memory and [frees an idle search model](semantic-search.md#background-indexing). Each connected harness runs its own small bridge process, which exits when the harness closes it.

The database file reuses freed space but does not shrink by itself. To return that space to the disk, make a [backup](garden-backups.md), pause [automatic recovery](windows-supervisor.md) if it is on, stop the owner, then run:

```powershell
mother garden compact --db "C:\private-data\mother\garden.redb"
```

It reports the size before and after. Memories, history, receipts, grants and the workspace generation are unchanged. It also deletes search vectors in superseded formats, which nothing reads. The command is refused while the owner has the database open.

## Authority and recovery

Before sending a bearer token, the client sends a fresh challenge. The owner proves possession of that client's current stored key using HMAC-SHA256, bound to the challenge, client, service, address and workspace generation. The client verifies the proof in constant time. A redirected endpoint or replayed proof receives no bearer token. Current credentials, workspace generation and the actual tool's scope are checked again for each domain call; a successful transport handshake grants no additional scope.

Native discovery uses the current credential's surface. A credential with `read,media:attach` also receives the [attachment proposal tools](media-bridge.md). A credential with any explicit graph scope receives graph tools and, when initialized, the v1 tools. A credential with context scopes alone receives the v1 context tools, including capability discovery. `garden.available` and `availableTools` describe current graph authority. `definedTools` retains the graph definitions. Each call still checks its own current scope. Native search reuses the local search implementation. IPC exposes no grant, approval, import, backup restoration, migration, launch or shutdown operation. [Archiving and restoring individual memories](memory-archive.md) use the current v1 grant. Stop the service before separate owner CLI operations that need the database, then restart it afterward. Owner review remains explicit. Pending proposals stay outside canonical recall.

For a dedicated gardener, provision a separate non-shared companion with `--scopes read,memory:curate` through the same `grant-v1` and `service-config` flow. Then set its [gardening policy](memory-gardening.md) in the live Garden. Until configured, this narrow grant alone cannot change memories. An existing `read,memory:write` companion can also be configured. Check `v1.memoryGardening` and `gardeningPolicy` in the authenticated capability response. The policy applies on the next call. Only the signed-in owner can change it or undo a commit.

Native `tools/list` discovery uses pages with at most 48 KiB of serialized result
data, including the next cursor. The first page starts with `mother_get_capabilities`.
With v1 enabled, core recall tools, checkpointing and proposal tools appear before
the larger graph descriptors. Project briefs, moment lookup and paged originals
carry read-only hints. Marking a project as seen still requires a separate call.
Follow `nextCursor` until it is absent, even on a context-only connection.
The same pagination applies to direct native MCP. If discovery reports a stale
cursor after a catalog change, start again without a cursor and replace the cached
catalog only after collecting every page. Graph metadata includes explicit MCP
object roots while preserving canonical references and constraints. Native
context-only AnimaOS integration passes the actual executable fixture. The
separate additive AnimaOS worktree also admits all seven exact graph schemas
with separately bounded local-reference traversal, and exercises them through
its real tool executor and native bridge. Ordinary payload limits remain in
force, so use bounded batches and pages. This is synthetic local qualification,
as recorded in the [G9 assessment](benchmarks/garden-acceptance.md). Restart and
review the bridge after owner grant or catalog changes. Discovery never grants
permission or revives an earlier approval.

Each local IPC JSON frame is limited to 4 MiB; descriptor and configuration reads are limited to 16 KiB. Server frame and acknowledgement phases have fixed 500 ms deadlines, and peer handling uses no unbounded worker pool. Client connection waiting is limited to 500 ms, owner-proof waiting to two seconds and domain-response waiting to thirty seconds. These are phase deadlines, not a promise that an admitted operation is cancelled when a client stops waiting.

The owner serves requests concurrently on a small fixed pool (owner decision 9 of the [hybrid recall design](superpowers/specs/2026-12-04-hybrid-recall-design.md)). One thread accepts connections, reads each `Hello` and answers the owner proof, which is cheap. It then queues the authenticated connection for one of four workers, which read the request, run it and write the response. The queue holds eight connections. When it is full, the client's request gets an immediate `OWNER_BUSY` error. A client whose owner proof does not arrive within two seconds also gets `OWNER_BUSY` ("The owner service is busy; retry shortly."); an owner proof that arrives but is wrong is still `UNAUTHORIZED`. `OWNER_BUSY` means nothing ran, so the request can be retried. A client that stalls after the proof holds only its own worker, until the 500 ms request deadline. Writes need no extra lock: redb's single write transaction serializes them, and revision checks stay inside it, so two clients writing the same record at the same expected revision commit exactly one change.

Restart uses the same database and matching endpoint descriptor. The owner lease, retained database handle and an existing-owner probe prevent displacing a running owner. Descriptor publication is atomic and exclusive; unrelated files or another workspace generation are not overwritten. Clients reread the descriptor on subsequent calls and can reconnect to a replacement owner with the same workspace generation. Restart a bridge when owner configuration changes the advertised toolset.

A lost connection or deadline after submission can leave a write outcome uncertain. Reconnect and reconcile its original operation UUID through the appropriate receipt tool. An exact retry uses the same UUID and payload; a changed payload is rejected. The bridge never performs that retry automatically. Restore changes generation and requires new explicit credentials; editing an old configuration does not authorize the restored workspace.
