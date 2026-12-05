# Verify a local connection

Run `mother garden connection-check --config <host-service-config.json>` with the same service credential as the host. The report includes the check time, the stage reached, whether the owner authenticated, the result of a one-record probe and a next step. A failed probe exits nonzero. The report omits record contents, credentials and private paths.

The report's `relationships` distinguishes tools not enabled for the connection,
permission denied, service unavailable, unknown availability, and a successful
query with or without matches. An enabled tool is not proof that a relationship
query ran. A context-only credential reports “Relationship tools are not enabled
for this connection. Memory reading remains available.” This is not an empty or
broken graph; any change to access remains an explicit owner action.

`memoryUpdates` describes accessible memory records under the exact query filters.
It never labels the personal archive stale. `coverage.counts` describes the query
aggregate, while `coverage.details` says whether another page is needed to inspect
all matching records. Neither establishes coverage beyond the current grant and
selected context. A checkpoint-only query does not check memory updates. An empty
date-filtered result means only that no matching accessible records were updated
in that range; actor attribution is not personal/work classification.

Experience dates, record save times (`createdAt`), and revision times (`updatedAt`)
have different meanings. Source sync and capture outcomes remain unknown unless
separately supported by authorized source or proposal/receipt evidence. Inspect a
known pending proposal or failed save before attributing missing records to either;
do not infer the cause from absence. `indexing` reports the observed semantic-index
coverage and failures separately: index completion is not proof of source sync or
successful memory capture. Partial and unembeddable records remain explicit.

Status timestamps are RFC3339 instants for clients to render in the user's
configured timezone, not the server's timezone. Date-only experience dates remain
calendar dates. Do not hard-code a report's previous date window or substitute an
update timestamp for an experience date. These checks never scan host chat history,
create capture drafts, change grants, or write memories.

`hostActivity` reports observations for that credential since the owner service started. Tool discovery and tool calls update `lastHostRequestAt`. A supported host-requested context, record, project or graph read updates `lastRead` with its time and outcome. `lastRecordReadAt` records the last time the bridge prepared a successful record-bearing reply. An empty query or a command-line probe does not set that timestamp. Delivery beyond the bridge and model use require evidence from the host. Give each host its own credential for distinct observations. The live Garden's **Agent trust** page shows the request and successful record-read timestamps for each granted app.

The former `mother doctor` command and terminal health screen were removed. Use the intended harness's MCP connection inspection with the native stdio bridge configured as described in [setup](setup.md) and [service operation](garden-service.md).

Check the executable path, its identity, the selected private service config, running owner service and expected workspace/generation. Discover all tool pages by following `nextCursor`, then perform an authorized context or graph read. Native discovery is permission-aware; a listed contract does not confer its scope. Never publish credentials, private record content or raw private config files as diagnostic output.

Successful initialization and discovery show that a local protocol session reached the executable. An actual authorized read establishes that session's read path. A real host/model using the result, a selected proposal, explicit owner approval and cross-host recall each need their own evidence. Missing, denied, unsupported and inconclusive outcomes must remain explicit.

Use the original operation UUID and exact request to reconcile uncertain writes through their receipt/proposal tools. Reconnecting never authorizes automatic replay. [Validation](validation.md) separates source, synthetic protocol, platform and actual-host coverage; no legacy diagnostic command is required by the native workflow.
