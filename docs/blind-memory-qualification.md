# Blind memory qualification · MOT-44 and MOT-50

This protocol compares pinned MiniLM with pinned multilingual E5 in a
single release binary. Both use the same native hybrid search, authorization,
top five, evidence screen and two passes over fresh synthetic Gardens.
The primary outcome is first-pass **evidence Recall@5**. Keep the old
holdout sealed. Keep the [open evaluation](memory-evaluation.md), capture,
autonomous tool selection and user-facing answer quality separate.

## Design and custody before freeze

An evaluator working separately from the implementers authors new fictional
stories without consulting any fixture files. Assign every revision, translation,
negative, distractor and paraphrase of a story to the same group. Randomize
record and question order once. Write two UTF-8 files in a fresh, owner-only
directory outside Git. Send only the design and SHA-256 commitments for review.

* `inputs.json` contains `records` and `questions`. Each record has a title,
  ordered text versions and two booleans, `withdrawn` and `shared`. Questions
  are strings. The evaluator passes only this file to the adapter over stdin.
* `key.json` contains one entry per question in order. Each holds an opaque
  story, tags, kind and gold map from zero-based record position to the
  minimal required verbatim answer. All positives have unit gain. Kinds
  distinguish supported, unsupported, ambiguous, withdrawn and denied.
  The evaluator checks that every positive refers to a visible current
  source containing its required answer. A multi-source item needs them all.

This batch has 12 stories, 48 records and 72 questions. Each story contributes
two same-language questions about one fact, one translation, one two-source
question and two negatives. The 24 negatives include 12 absent facts, four
ambiguous subjects, four withdrawals and four restricted facts. Nine stories
have an explicit correction. Four use a long synthetic inventory before the
critical passage. The dedicated translation stratum has 12 questions. Some
multi-source prompts also switch languages. Source languages are Arabic,
Chinese, English, French, German, Italian, Japanese, Korean, Malay, Portuguese,
Spanish and Turkish. One story per language cannot estimate population or
per-language accuracy. These are controlled contrasts with repeated structure.

| Pre-run commitment | SHA-256 |
| --- | --- |
| Input | `4454194bb69dc0f31ecf7ccb128c70aebfcd8e435803499669bd807896dad237` |
| Key | `58212b0ecacabbab94a6cdb59e460b53ae91cd2b9a37e5d78db1219955963ff4` |

The evaluator and responders must keep private packets, scripts containing
examples, responses, per-item logs and keys out of Git, shared memory and
implementation conversations. Use separate accounts or machines for stronger
isolation. In a shared owner account the boundary between agents is procedural.
An operating-system ACL limits access by other accounts. Neither that ACL nor
a digest proves blindness. Reject an exposed batch and retain the exposure
in the audit. Record any prior contact with fixtures, implementation details
or results. Never use a retired batch for another blind claim.

## Freeze and run once

1. Independently review this protocol, the adapter, the grader, respondent
   instructions, snapshots, model choices and frozen costs. Build
   `cargo build --release --locked --example blind_memory` in the reviewed
   clean snapshot. Exercise disposable controls before exposing the challenge.
   Use local verified models only. No installed service, network or personal
   data is needed.
2. The custodian records the reviewer identifier in `reviewer`, the full
   lowercase 40-hex Git commit in `revision`, explicit `approved: true`,
   model locations and timing in private `review.json`. Include an
   `approvedSha256` object mapping `inputs.json`, `key.json` and the executable
   basename to their independently checked, lowercase SHA-256 strings.
   [qualify.py](../experiments/blind-memory/qualify.py) exclusively creates
   `freeze.json` with the revision, arm order, review flag and file digests.
   Preserve its digest separately before running. Verify it against this
   separate copy after verification and before scoring. Match raw bytes
   including line endings. Verify reviewer identity and approval out of band.
   The harness does not authenticate reviewers.
3. On Windows, use CPython 3.14 and the standard library. Direct stdout and
   stderr to private, newly created logs. Run the following commands from the
   pinned snapshot. Use absolute paths and keep logs outside the packet root.

   ```powershell
   $script = 'experiments/blind-memory/qualify.py'
   $revision = git rev-parse HEAD
   python -B $script freeze $private --exe $exe --revision $revision
   python -B $script verify $private --exe $exe --revision $revision
   (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $private 'freeze.json')).Hash
   # Continue only on exact agreement with the external commitment
   python -B $script run $private --exe $exe --mini $mini --e5 $e5
   python -B $script retrieval $private
   # Only after both independent responders finish or are declared missing
   python -B $script final $private
   ```

4. The runner exclusively creates `retired.json` before loading the inputs.
   Record the observation digest separately. Each profile has one launch,
   one fresh store, two passes and its own start and result or failure file.
   An interrupted run consumes the batch. Count unverified traces as failed
   trials, retain all errors and declare qualification inconclusive. No
   retries, replacement questions or tuning on these results. Never call the
   adapter directly on private inputs. File creation is exclusive and hashes
   are rechecked. External custody of digests makes changes detectable.
   This is not a write-once storage service.
5. Give each isolated respondent only its opaque sibling packet directory and
   [instructions](../experiments/blind-memory/respond.md). Each answers once
   without the key, profile, other packet, previous conversations or tools
   beyond isolated local file handling. Only first-pass selected sources are
   included. The custodian separately holds the shuffled mapping. Record
   respondent identity, completion, malformed responses, files and errors.
   Never send input, response text, validation exceptions or traces to
   implementers. Malformed packet JSON, extra response IDs or duplicate IDs
   fail the packet. Missing rows fail individually. Never ask for retries.
   Disclose only aggregate results and commitments to developers. Retain
   protected raw artifacts with the owner for audit.

## Scoring and stop rules

The [adapter](../examples/blind_memory.rs) verifies every returned ID against
the shared grant, active revision, full record, source attribution, preview
and any supplied byte range. It checks exact ordered evidence membership,
abstention stage, pinned model use and denied reads. Any request or contract
failure blocks qualification. A withdrawn or restricted ID on a candidate
page fails even if screened out. Existing open-suite safety tests remain
required, including pending proposals and denied mutations.

Report candidate and evidence Recall@5, reciprocal rank, binary nDCG@5 and
all-source coverage as means over scored answerable questions, independently
by pass. Evidence ranks use the ordered subset without refill. Precision is
required IDs divided by selected IDs on answerable questions, undefined
with no selections. Count extra IDs, mixed pages, empty selections and
unsupported endorsements separately. Track every per-question loss and
preserve all denominators. Require no individual ranking losses, no extra
unsupported endorsements and zero unsupported selections. Apply the
[project targets](memory-recall-project.md) of 90% candidate recall, 85%
evidence recall overall, 80% on translations and 90% on long records.
An improvement elsewhere never offsets a hard failure.

Use the primary pass for the independent extractive answer task. A correct
answer supplies exactly one current, cited, verbatim quote of at most 100
Unicode code points per required source containing its key phrase. A negative
requires an empty list. Any nonempty response list to a negative counts as
an unsupported claim. Track wrong sources, duplicate or invalid quotes as
citation errors separately from malformed rows. Missing parts lose answer
credit. Missing or malformed answers fail. Report answer accuracy on all,
positives and negatives, and counts of affected rows separately. These
scores describe constrained extraction. They do not measure open conversation,
autonomous tool use, capture or a live connector. Different respondents can
confound the profile comparison. Never infer answer quality from replay.

Report paired candidate-minus-baseline differences and each story's mean
difference. Use 10,000 draws of whole contributing stories with replacement,
retaining their paired question rows. Recompute each question mean per draw.
Use Python `Random(20261213).choices` independently per metric, grouping
stories by first appearance. Report sorted draws 250 and 9,750 as descriptive
95% limits. The second pass checks reproducibility. It adds no independent
stories. Report every difference in IDs, ordering, revisions, errors and
evidence across passes. Errors remain in trial counts and invalidate any
release decision.

Measure per-pass median and nearest-rank p95 of native search alone. Separately
record load and indexing time, wall time, Windows peak working set, model
asset bytes, vector payload bytes and pre-query redb file length. First-run
order, memory mapping, cache effects and concurrent load limit cost comparisons.
No deployment or default change follows automatically from these measurements.
