# Reader curation implementation plan

**Goal:** Complete MOT-12 owner curation directly in the reader.
**Architecture:** Atomic native settings writer and owner-only HTTP route, with a small shared reader editor; no MCP mutation added.
**Tech stack:** Rust/redb, native loopback HTTP, DOM JavaScript.

- [ ] Add failing store/HTTP tests for persistence, immutable originals, retries, stale/foreign requests and offline authorization.
- [ ] Implement generation-local curation revision/receipts and strict same-origin route. Share revisions with CLI.
- [ ] Add failing frontend behavior tests, then reader controls, recorded timestamp, uncertainty retention and stale-response handling.
- [ ] Run synthetic browser acceptance for mark/release and date set/clear across reloads; audit canonical originals.
- [ ] Update explorer and context docs; regenerate bundled assets.
- [ ] Run frontend suite, cargo fmt --all -- --check, cargo test --locked, cargo build --release --locked, cargo clippy --locked --all-targets --all-features -- -D warnings; audit normal/build dependencies for SQLite.
- [ ] Review final diff, commit and push feature branch/PR, record concrete evidence in Linear, set Done and reread status.
