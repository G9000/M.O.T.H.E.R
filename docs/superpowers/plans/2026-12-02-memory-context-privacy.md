# Memory context and capture controls implementation plan

Goal: preserve personal originals while independently controlling recall and capture.

Architecture: extend the native owner store and authenticated client boundary. Classification is owner-reviewed metadata beside canonical records, not inferred from actor or kind. Conversation controls intersect existing grants, apply before reads, and are rechecked in the write transaction. Existing grants and records retain their explicit choices until the owner configures controls. Unclassified and mixed records never enter work-only recall. Scoped graph paths fail closed where graph classification is unavailable.

- [x] Add typed personal/work classification, persistent owner preferences and conversation controls, with revision checks and operation receipts.
- [x] Intersect all v1 retrieval paths, pins, persona, history, summaries and derived references with effective context; bind cursors and caches to scope.
- [x] Enforce save off and destination/approval requirements at canonical writes, proposal admission and review; recheck capture retries before retaining drafts.
- [x] Expose owner setup and conversation controls in existing Garden trust UI and tool contracts.
- [x] Verify actor/pagination through static and actual bridge discovery; fix found defects.
- [x] Report scoped record-update coverage, source/index evidence and graph availability without invented causes.
- [x] Run synthetic cross-boundary tests, frontend checks, required Rust checks and dependency audit; assess the actual connected build separately.

No archive reclassification is automatic. No live preferences, grants, archive content or installed binaries are changed as a test. Each client credential has one owner-selected active conversation; simultaneous independent conversations require separate owner-issued connections. Private configuration can bind its conversation identifier. A missing/unknown/inactive conversation fails closed.

Implementation and local verification are complete. Live deployment and refreshed hosted tool discovery remain separate acceptance steps. See [verification evidence and exact remaining steps](../../memory-controls-validation.md).
