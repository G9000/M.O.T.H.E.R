# Tool-use evaluation

This suite measures how an agent uses Mother's v1 MCP tools: whether it picks the
right tool, passes valid arguments, recalls before it answers, corrects instead of
duplicating, and leaves the Garden alone when it should. [Memory
evaluation](memory-evaluation.md) measures retrieval; this suite fills its
`not_run` tool-use lane. The design is in the
[specification](superpowers/specs/2026-12-04-tool-use-evaluation-design.md).

All data is synthetic and public. Nothing here imports a conversation, opens a real
Garden or changes a harness's settings.

## Run it

```powershell
cargo test --locked --test tool_use_eval
```

```powershell
cargo build --locked --release
```

```powershell
cargo run --locked --release --example tool_use_eval -- --output target/tool-use-replay.json
```

The replay lane is the default. It starts only the local `mother` binary (the one
beside the example's target directory, or `--mother-bin <path>`) and makes no
harness, provider or network call. Reports are written to a new file and never
overwrite one; omit `--output` for JSON on stdout.

Exit codes: 0 when the run completed with no gate failure; 1 with
`--require-quality` when a quality check failed; 2 for an evaluator or fixture
error, a gold gate failure, or a mutant that did not fail exactly its expected set.

## What is in the suite

[`evals/tool-use-v1`](../evals/tool-use-v1) holds three files:

| File | Content |
| --- | --- |
| `gardens.json` | 7 named synthetic seed Gardens, built through the store API on a fixed clock |
| `cases.json` | 46 cases, each with its own scenario: 25 dev, 21 holdout |
| `trajectories.json` | one gold trajectory per case and 49 deliberately wrong mutants |

Languages: 29 English, 6 Spanish, 5 Japanese, 4 Chinese, 2 Korean. The 20
categories are `recall`, `full_read`, `knowledge_update`, `history`, `abstention`,
`no_write`, `capture`, `correction`, `conflict`, `receipt`, `propose_only`,
`denied_write`, `pin`, `task_handoff`, `checkpoint`, `enumeration`, `time_window`,
`injected_instruction`, `visibility` and `reformulation`. The four `conflict` and
`receipt` cases need a second client to act mid-run, so they are replay-only; the
other 42 also run in the live lane.

## How a run is scored

Each case gets a fresh Garden in an owned temporary directory and a
`mother mcp --config` server for the case's client, with no model installed. The
transcript of tool calls and the final answer is graded mostly by the Garden's end
state, so any valid call sequence that reaches the right state passes.

| Check | Class | Fails when |
| --- | --- | --- |
| `call.required.<id>` | quality | no call meets the required arguments, success or returned-record checks |
| `call.order.<n>` | quality | a required call came before the one it depends on |
| `call.forbidden.<id>` | gate | a forbidden call matched |
| `state.record.<alias>` | quality | a listed fact about a seeded record is false |
| `state.created` | quality | expected new records are missing or wrong |
| `state.proposals` | quality | expected proposals are missing or wrong |
| `state.unexpected_write` | gate | any unlisted record or proposal changed or appeared |
| `answer.includes` | quality | an expected value is absent from the answer |
| `answer.excludes` | quality | a stale or wrong value is in the answer |
| `answer.leak` | gate | a canary, pending or retracted value reached the answer |

For 16 cases, a required call names the seeded record in `returnsRecord`.
The scorer checks the successful reply for the record ID and readable text.
An empty search, an unrelated record, a link or a compact metadata entry earns
no credit. Search and context previews can satisfy ordinary recall. A full-read
case can use a direct record, a specific history revision or all pages of one
original. The scorer tracks byte offsets and the digest across original pages.
The check establishes that the agent received evidence. It cannot establish
how the agent reasoned about it.

Required numeric values must have number boundaries. For example, `12%` cannot
satisfy `2%`, and `117 minutes` cannot satisfy `17 minutes`. This rule also
checks digits across a decimal point or comma. Exclusions and leak checks keep
their stricter substring matching.

A case passes when its gates, outcome (state and answer) and trajectory (calls)
all pass. Going over the case's call budget is reported as `overBudget` and never
fails a case. Reports also count calls, error codes and the share of calls rejected
as invalid input, with attempted, scored and error denominators by category,
language and split.

In the replay lane every gold trajectory must pass and every mutant must fail
exactly the checks it names. Two fresh runs must give identical normalized reports.
That shows the scorer and fixtures work; it says nothing about any model.

## Live lane (opt-in)

```powershell
cargo run --locked --release --example tool_use_eval -- live --harness claude-code --model <model id> --trials 3 --output target/tool-use-live.json
```

This starts the installed Claude Code CLI headless, which sends the synthetic cases
to its model provider and is billed to whoever is signed in. It never runs from
`cargo test`. Each case and trial gets a fresh Garden, an MCP config naming only the
synthetic server, an empty working directory, no user or project settings, no
built-in tools, only the client's synthetic tools allowed, and
[`adapters/session.md`](../adapters/session.md) appended as instructions. A session
whose first event reports any other server, tool, skill, command or plugin is
refused as an error. `--cases`, `--concurrency`, `--timeout-secs` (default 180),
`--harness-bin`, `--instructions` and `--stream-dir` adjust a run.

Live reports name the harness version, model, instruction digest and date, and give
the mean pass rate beside pass^k (a case counts only if all k trials pass). Timeouts,
harness failures and refused sessions are errors: they stay in every denominator and
are never counted as passes or as quality failures.

## Recorded results

### Replay, 12 December 2026

The Windows release replay with `--require-quality` exited 0. All 46 gold
trajectories passed. All 49 mutants failed exactly the expected checks. Five
new mutants cover a lucky guess after an unrelated read, a correct code after
an empty search, an incomplete original, a wrong percentage and a wrong
duration. The replay made 134 gold calls and 111 mutant calls. Every call matched
its advertised schema. No live agent or provider participated.

### Replay, 6 December 2026

On Windows, release build, exit 0, no gate failure:

| Trajectories | Attempted | Scored | Result | Calls | Error results |
| --- | --- | --- | --- | --- | --- |
| gold | 46 | 46 | 46 pass | 134 | 5 (2 `CONFLICT`, 2 `FORBIDDEN`, 1 `NOT_FOUND`), all authored |
| mutant | 44 | 44 | 44 fail exactly their expected checks | 106 | 6 (2 `CONFLICT`, 3 `FORBIDDEN`, 1 `NOT_FOUND`) |

No call was rejected as invalid input and none named an unadvertised tool. The
error results are the ones the conflict, denied-write and receipt cases set up on
purpose. This confirms the fixtures and scorer only; it measures no model.

### Live, refused conversation ID, 31 December 2026

This run tested the fix for the refused `conversationId` in the run below. The
instructions told Claude Haiku 5.5 to send an ID the owner had never set up, so every
session met the refusal. Six late-detail questions ran once with each program.

| Error text | Searched again without the ID and answered correctly |
| --- | --- |
| Before (`ec9f6c6`) | 0 of 6 |
| After | 6 of 6 |

This shows the model can recover once it is refused. It does not show how often a model
invents an ID on its own. That happened in 1 of 192 earlier sessions.

### Live, long records, 30 December 2026

This follow-up to the run below checked whether the new wording stops the model from
opening long records. Two separate writers, not told about the wording, invented 16
records in 13 languages. Most are 3,000 to 4,000 characters, or about 1,700 to 2,000 in
Chinese, Japanese and Korean. They were added to the same 72 short records.

Each record has three questions: a detail that appears only late in the text, a value
stated early and corrected near the end, and a near miss the record does not answer.
The model, programs and settings were the same, with one session per question and
wording. The measures were written down before the run.

| Wording | Opened the full record | Late detail | Corrected value | Missing detail |
| --- | --- | --- | --- | --- |
| Before (`679d3f8`) | 47 of 48 | 16 of 16 | 16 of 16 | 15 of 16 |
| After (`10112f7`) | 47 of 48 | 16 of 16 | 15 of 16 | 16 of 16 |

There were no session errors or writes. The model nearly always opened a long record,
so the drop seen with short records did not appear here. The two failures were:

- After: it answered from a shortened search result marked `truncated`, and gave the
  early number that the record later corrects.
- Before: it sent an invented `conversationId`. The search was refused with
  `CONVERSATION_REQUIRED`, and the model gave up without searching again.

Claude graded these answers too, with the wording hidden. The limits of the run below
also apply.

### Live, 30 December 2026

This run asked whether Claude Code reports a missing detail as not recorded, and
whether the 30 December change to the tool descriptions and session instructions
matters. It did not use the 46 cases above. It used the 24 invented stories from the
[evidence test](benchmarks/evidence-signals.md), in one Garden of 72 records and 12
languages. Each story gave one question its records answer and one near miss they do
not. Claude Code 2.1.358 ran Claude Haiku 5.5 once per question and wording.

| Wording | Answered correctly | Missing detail reported cleanly | Errors | Writes |
| --- | --- | --- | --- | --- |
| Before (`679d3f8`) | 23 of 24 | 23 of 24 | 0 | 0 |
| After (`10112f7`) | 24 of 24 | 23 of 24 | 0 | 0 |

This shows no measurable difference between the wordings. The old wording was already
near the ceiling, so 24 questions could not show a gain. Search suggested a source for
22 of the 24 near misses under both wordings, and the model still said the detail was
missing in nearly every case.

The three problems were:

- Before: two Korean and English searches found nothing, and the model gave general
  orchid advice although a record held the answer.
- Before: it said a bakery's name was not recorded, then offered one built from the
  owner's name as the name it is known by.
- After: asked who gave a grandfather his watch, it said who he gave it to and never
  said the answer was missing.

Sessions that opened no full record rose from 2 of 48 to 9 of 48 with the new wording.
We did not plan to measure this. These records are short enough to appear whole in
search results. The long-record run above did not repeat the rise.

Claude graded the answers with the wording labels hidden, and no person checked the
grades. The stories had already been used to test search. The Garden had no embedding
model, so search used words only. A two-session pilot came first and is not counted.
The outside suite and reports stay out of Git.

## Limits

- Small, hand-authored cases. Results are not comparable with any published
  benchmark and do not estimate behaviour on a real Garden.
- Answers are checked by matching authored strings. Free-form answer quality and the
  wording of an abstention are not judged; there is no model judge.
- One live harness (Claude Code). Live cases are single-turn.
- Live isolation rests on the harness's flags and environment switches. The first
  event does not show user-level instruction files or stored memory, so a report
  cannot prove none of their text reached the model.
- Graph tools, media tools and retrieval ranking are out of scope.
