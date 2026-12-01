# Reader curation implementation plan

**Goal:** Complete MOT-12 owner curation directly in the reader.
**Architecture:** Atomic native settings writer and owner-only HTTP route, with a small shared reader editor; no MCP mutation added.
**Tech stack:** Rust/redb, native loopback HTTP, DOM JavaScript.

- [x] Add failing store/HTTP tests for persistence, immutable originals, retries, stale/foreign requests and offline authorization.
- [x] Implement generation-local curation revision/receipts and strict same-origin route. Share revisions with CLI.
- [x] Add failing frontend behavior tests, then reader controls, recorded timestamp, uncertainty retention and stale-response handling.
- [x] Run synthetic browser acceptance for mark/release and date set/clear across reloads; audit canonical originals.
- [x] Update explorer and context docs; regenerate bundled assets.
- [x] Run frontend suite, cargo fmt --all -- --check, cargo test --locked, cargo build --release --locked, cargo clippy --locked --all-targets --all-features -- -D warnings; audit normal/build dependencies for SQLite.
- [x] Review final diff, commit and push feature branch/PR, record concrete evidence in Linear, set Done and reread status.

Validation: 371 Rust tests passed, 8 intentional ignores; 29 frontend tests passed. Required fmt, locked release build, strict all-target/all-feature Clippy and SQLite dependency audit passed. Native Edge acceptance verified mark/release and date set/clear across reloads, with recorded time unchanged; canonical audit verified all 5 synthetic records. Independent review approved. Layout contrast/focus checked against final embedded assets.

Publication: signed implementation commit `8d5e7d330e7dbcffe1900abb0a1abe590ee393d0` pushed to `g9000/mot-12-reader-curation`; [PR #54](https://github.com/G9000/M.O.T.H.E.R/pull/54) opened against main. MOT-12 was marked Done with the verification record, and its persisted status was confirmed after reload on 1 December 2026. Merge and installed-app upgrade are outside this publication step.
