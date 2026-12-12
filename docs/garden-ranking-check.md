# Can a higher similarity floor fix false matches?

**Keep the current 0.35 floor.** In the original synthetic memory-v3 hybrid search, six
of the 21 questions without evidence return a word match. [Hybrid search](../src/search.rs)
retains those hits at any similarity floor. At most **15 of 21** could return
nothing, short of the [90% target](memory-evaluation.md). A
[subsequent run](memory-evaluation.md#capture-and-hybrid-search-12-december-2026)
flagged all six cases for name-only matches. Two relevant results were also
flagged, so readers still need to verify the requested detail.

This check covers the optional MiniLM harness search. The Garden owner's full
text search uses a separate [word matcher](../src/garden/compat_view.rs).
This original threshold experiment left production ranking and model settings unchanged.

## Results from 12 December 2026

The release evaluator ran on Windows x86-64 from a checkout based on
`8010d5680ca0ea991e1229e47f174ce18babd9f1`. The report identifies the
lexical ranking as `bm25-v2` and the similarity floor as 0.35. Later ranking
changes need a fresh evaluation.

The run used a verified scratch copy of
`sentence-transformers/all-MiniLM-L6-v2` at revision
`1110a243fdf4706b3f48f1d95db1a4f5529b4d41`. All three files matched the
[pinned sizes and SHA-256 digests](../src/embedding.rs). The experiment used
synthetic records, `dev` and `seen` only. Neither holdout ran.

Recall@5 is the mean fraction of relevant records returned for 68 scored
`dev` cases and 44 scored `seen` cases. Empty counts include only quality
cases where no evidence exists. These are first-pass hybrid results.

| Floor | dev Recall@5 | dev empty / 14 | seen Recall@5 | seen empty / 7 |
| --- | ---: | ---: | ---: | ---: |
| 0.35 measured | 0.688 | 0 | 0.705 | 0 |
| 0.38 replay | 0.688 | 0 | 0.705 | 0 |
| 0.40 replay | 0.688 | 0 | 0.682 | 0 |
| 0.50 replay | 0.688 | 0 | 0.659 | 0 |
| 0.60 replay | 0.644 | 4 | 0.659 | 1 |
| 0.70 replay | 0.585 | 6 | 0.659 | 1 |
| 0.80 replay | 0.556 | 9 | 0.591 | 4 |
| 0.94 replay | 0.556 | 10 | 0.591 | 5 |

For `tea-cross-en`, the relevant record scored 0.388. The same record scored
0.939 on `tea-shared-name`, which asks about a missing fact. A higher cutoff
can drop the answer while retaining the misleading match.

The evaluator exited with code 2 and zero unexpected errors. It reproduced
[eight known hard failures](memory-evaluation.md) across hybrid and semantic
search and both passes. In `pending-not-recallable`, the unrelated synthetic
record `project` scored 0.371. The proposed record stayed outside recall.
At 0.38 the replay removes this unrelated result. For `bounded-hit-page`,
`budget_one` displaced `budget_four` among five word hits.

**Limitations.** A separate probe reproduced every first-pass hybrid result ID
in order and recorded its match reason and similarity. Replay filters those
five hits in place. It cannot recover an item beyond the page or reproduce
changed tie breaking when a word hit loses its similarity score. The higher
floors are estimates. Confirm any proposed change by running the complete
evaluator on these same splits before considering a default change.

## Reproduce on synthetic data

Use a disposable copy of `8010d56` for the same ranking and an owner-private
temporary root as described in [Garden service](garden-service.md).
Set `MOTHER_EVAL_MODEL_DIR` for this process to a verified scratch model folder.
Choose a new output path outside the repository. The evaluator never overwrites it.

```sh
cargo run --locked --release --example memory_eval -- --splits dev,seen --output /absolute/private/baseline.json
```

The [current evaluator](memory-evaluation.md#compare-a-change) includes per-hit
scores in `observation`. For a current run, pass its report directly to the
replay script below. The following instrumentation applies only to the
historical build at `8010d56`, which omitted scores. In that disposable copy,
add the following immediately before
`let mut actual: Vec<String> = Vec::new();` in
[runner.rs](../examples/memory_eval/runner.rs). It only records fields already
present in the response. Run the same command with a new `scores.json` output.
Check the IDs against the original report and verify the model and gates.
The instrumented repeat matched all 139 first-pass hybrid rows and reproduced
the table above.

```rust
if input.operation == "search" {
    row.observation = Some(Value::Array(records.iter().map(|r| json!({
        "word": !r["recallReason"]["lexical"].is_null(),
        "score": r["match"]["similarity"]
    })).collect()));
}
```

Save the following as `replay.cjs` beside the reports, then run
`node replay.cjs /absolute/private/scores.json`. Node is only used for this
optional report calculation. Each row prints the floor, split, recall and
number of empty responses.

```js
const report = require(process.argv[2]);
const rows = report.results.filter(r => r.mode === "hybrid" && r.pass === "first_pass");
function keep(row, floor) {
  return row.actual.filter((id, i) => {
    const hit = row.observation[i];
    return hit.word || hit.score >= floor;
  });
}
for (const floor of [0.35, 0.38, 0.40, 0.50, 0.60, 0.70, 0.80, 0.94]) {
  for (const split of ["dev", "seen"]) {
    const cases = rows.filter(r => r.split === split);
    const scored = cases.filter(r => r.ranking);
    const empty = cases.filter(r => r.gate === "quality" && r.expected.empty);
    const recall = scored.map(r => {
      const relevant = Object.keys(r.expected.relevant);
      const hits = keep(r, floor);
      return relevant.filter(id => hits.includes(id)).length / relevant.length;
    });
    const mean = recall.reduce((a,b) => a + b, 0) / scored.length;
    console.log(floor, split, mean.toFixed(3), empty.filter(r => !keep(r, floor).length).length);
  }
}
```
