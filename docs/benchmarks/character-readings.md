# How Garden compares names across scripts

17 December 2026 · [Search results and limits](cross-script-recall.md)

The [reader](../../src/search/claims/readings.rs) uses a small, static table
of character readings. It runs locally. A pronunciation is a clue about
spelling, not proof of identity. Keep the original name and sentence
visible when answering. Garden labels these suggestions with
`nameMatch: "learned_reading"`.

## Data and scope

The [offline trainer](../../examples/fit_readings.rs) uses Jonne Sälevä and
Constantine Lignos's [ParaNames](https://github.com/bltlab/paranames)
parallel labels for people and places. The source is the
[May 2024 release](https://github.com/bltlab/paranames/releases/tag/v2024.05.07.0).
The authors describe the project and its MIT license in their repository.
The underlying [Wikidata structured data](https://www.wikidata.org/wiki/Wikidata:Licensing)
is available under CC0. Only the aggregate readings are embedded. The trainer
does not open a Garden, read retrieval questions or use evaluation outcomes.

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| [paranames.tsv.gz](https://github.com/bltlab/paranames/releases/download/v2024.05.07.0/paranames.tsv.gz) | 999,401,108 | `9ea3c64d3e320a1b914e09dad5d249747453f471dbb58b02428131936821a970` |
| [readings.tsv](../../src/search/claims/readings.tsv), UTF-8 with LF | 240,581 | `f56f45ecb7364eabfa26863953a4090c08a1c46afe16799992cda1f82b62f1b4` |

There are 6,299 one-character keys and 8,998 adjacent pairs, with 25,308
possible Latin spellings. The 23 profiles represent 22 writing systems.
Han has separate Chinese and Japanese readings. A Japanese heading with
hiragana selects the latter. A short heading without that signal can
therefore miss a match. Languages sharing a script can also differ in
how they pronounce a name.

### Fitting and calibration

1. Normalize the native spelling to NFC and lowercase. Keep one script at
   a time. Normalize Latin fragments to lowercase ASCII after removing
   combining marks. This last step applies only to cross-script readings.
   Separate the corresponding components of spaced labels. For an
   unsegmented native label, fitting can also compare the two possible
   orders of two Latin components.
2. Group by native spelling with a fixed hash. Reserve one partition in
   twenty for calibration and validation. Deduplicate pairs, sort by
   stable hash and spelling, and fit at most 360,000 pairs per profile.
   Profiles need at least 5,000 input samples before deduplication.
3. Use eight rounds of [monotonic alignment](../../examples/fit_readings/align.rs)
   to learn spelling frequencies. Reject increasingly unlikely alignments
   in later rounds. Keep a single-character fragment with at least 12
   observations and frequency 1.5% or higher. Two-character readings need
   at least 50 observations, a smoothed frequency of 20% and a lower cost
   than reading those letters separately. Pair training uses words longer
   than two characters. No whole-name list or entity identifier is shipped.
4. Measure costs in tenths of a bit. On up to 5,000 reserved pairs per
   profile, [choose the largest integer cost limit](../../examples/fit_readings/calibrate.rs)
   from 1 through 10 that accepts at most one in 200 one-letter mutations
   and no rotated labels. Cap the limit at 7 for fewer than 1,000 eligible
   samples. The training procedure stops if no limit qualifies.
5. Additional reserved labels, excluding any native spelling at the
   calibration boundary, supply a separate validation set. Both the
   trainer and search use the [same path scorer](../../src/search/claims/transducer.rs).
   Every transition consumes a complete native character or pair and a
   nonempty Latin fragment. Runtime requires 4–32 Latin letters in total,
   matching component boundaries and a passing cost for each component.

A shortened local heading can mark where a name splits in the full
sentence. An unspaced Han name must have at least three characters for
this expansion. A second non-Latin spelling must agree with the same
unambiguous highest-frequency reading of each local character, in order.
This rule can miss valid alternate readings. A name in the same script
does not get a fuzzy spelling match.

| Partition | Profiles | Pairs | Parallel labels accepted | One changed letter accepted | Rotated labels accepted |
| --- | ---: | ---: | ---: | ---: | ---: |
| Calibration | 23 | 72,862 | 30,428 | 295 | 0 |
| Further validation | 10 | 193,840 | 79,987 | 843 | 0 |

These are spelling diagnostics. Some parallel labels are translations,
and a modified spelling can still be a legitimate variant. The 0.43%
validation mutation rate is not a probability that a person was
identified incorrectly. Individual profiles can exceed the calibration
rate. Thirteen profiles lacked enough examples for a second sample.

### Can search use each profile?

The [adapter check](../../experiments/multilingual-recall/verify_readings.py)
constructs four spellings per profile from frequent character readings
and gives them to the normal search path. One record has the matching
subject in both its heading and its statement. In another, the statement
refers to someone else. A withdrawn copy of the correct statement is
also present. The second run hides all the correct records from the
reader. Search without an encoder, with MiniLM and with E5 returned all
92 intended selections and zero extra IDs across both runs in each
configuration. Because these spellings come from the table itself, this
only checks integration. It cannot measure real-world name accuracy.

Build the [candidate adapter](cross-script-recall.md#reproduction) and run
the following command in the same private temporary environment.

```sh
python experiments/multilingual-recall/verify_readings.py "$CANDIDATE_ADAPTER" --set profiles
```

## Reproduction

The shipped search needs neither the archive nor Python. To reproduce
the table, keep the compressed input and output in a private scratch
directory outside the checkout. Build from the repository root.

```sh
cargo build --release --locked --example fit_readings
```

The following Python 3.11+ snippet uses the directory in
`MOTHER_READING_SCRATCH`. Binary streams preserve UTF-8 on Windows.
It refuses to overwrite a prior output. Standard error shows profile,
partition, cutoff, sample count, accepted labels, accepted mutations
and accepted rotations.

```python
from pathlib import Path
import gzip
import hashlib
import os
import shutil
import subprocess

scratch = Path(os.environ["MOTHER_READING_SCRATCH"])
archive = scratch / "paranames.tsv.gz"
output = scratch / "readings.tsv"
exe = Path("target/release/examples/fit_readings" + (".exe" if os.name == "nt" else ""))
with archive.open("rb") as data:
    digest = hashlib.file_digest(data, "sha256").hexdigest()
if digest != "9ea3c64d3e320a1b914e09dad5d249747453f471dbb58b02428131936821a970":
    raise ValueError("Unexpected ParaNames archive")
with gzip.open(archive, "rb") as data, output.open("xb") as out:
    with subprocess.Popen([exe], stdin=subprocess.PIPE, stdout=out) as proc:
        with proc.stdin:
            shutil.copyfileobj(data, proc.stdin, 1024 * 1024)
        if proc.wait():
            raise RuntimeError("Trainer failed")
if output.read_bytes() != Path("src/search/claims/readings.tsv").read_bytes():
    raise ValueError("Different readings")
```

The Windows x64 verification rebuilt the table twice. Both output bytes
and calibration reports matched. Changes to the archive, toolchain or
alignment algorithm warrant a new comparison before replacing the table.
