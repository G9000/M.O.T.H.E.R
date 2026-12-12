# Connector recovery and memory visibility

13 December 2026 · MOT-49

The [outage test](../tests/garden_service_mcp/connector_recall.rs) keeps a
real stdio bridge open against a temporary Garden. It stops its own owner
process immediately before the second request in each series, starts a new
owner on the same database, then repeats the identical read once. The
synthetic reader has read access only. No service, client configuration or
grant outside the fixture is involved.

| Literal search, one result per page | First reads | First successes | Unavailable | Successful retries | Full records verified |
| --- | ---: | ---: | ---: | ---: | ---: |
| All matching project records | 4 | 3 | 1 | 1/1 | 4 |
| Same query restricted to memories | 2 | 1 | 1 | 1/1 | 2 |
| Unrelated term | 1 | 1 | 0 | 0/0 | 0 |

The two memories both resolve to revision 2. Only the broad search also
returns the decision and task at revision 1. The test checks the complete
ID sets, unique pages, totals, continuation flags and exact full-record
revisions. The six follow-up record reads are separate from the seven
scheduled searches. The unrelated term yields an empty list and a zero
match count. Each interrupted read returns `STORE_UNAVAILABLE` without a
record list or a new cursor. The retry belongs to the test client.

Use a project search for a handoff across kinds. A memory-only view can
legitimately omit decisions and tasks. Keep the caller's scope and filters
when continuing a read. Resume only with a valid cursor. If the query,
authorized set or relevant records change, discard the partial ranking and
start over. The [context tests](../tests/context_retrieval.rs) check cursor
invalidation and grant boundaries. These read checks confer no permission
to repeat a write with an uncertain outcome.

Run from the repository root with a private temporary directory.

```sh
cargo test --locked --test garden_service_mcp connector_recall
cargo test --locked --test context_retrieval
```

The failure rate is deliberately controlled. This experiment does not
estimate a hosted failure rate, identify the cause of an earlier intermittent
disconnect, or measure a model's ability to select tools.
