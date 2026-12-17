# How Garden compares names across scripts

17 December 2026 · [Search results and limits](narrative-recall.md)

The [reader](../../src/search/claims/readings.rs) uses local character
tables. A pronunciation can help compare spellings. Check the original
name and sentence before inferring identity. The first comparison below
describes the original table. The [two additional checks](#additional-reading-checks)
use the same public data.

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
| [reverse_readings.tsv](../../src/search/claims/reverse_readings.tsv) | 183,466 | `40804cd7f32f7d7644845ecc52a91e9b75d76318f39cac71fd937d63dc338a43` |
| [reading_background.tsv](../../src/search/claims/reading_background.tsv) | 2,282 | `8b8e3bd8e6415a029cb5596b6c0a6a494e5b57abb22d2c1d5716a88c31d593df` |

The forward table has 6,299 one-character keys and 8,998 adjacent pairs, with 25,308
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

## Additional reading checks

### Estimating a spelling in the other direction

Some characters have several common Latin readings. A particular Latin
fragment can still strongly favor one original spelling. The
[reverse estimator](../../examples/fit_readings/reverse.rs) traces
complete minimum-cost paths through the original table. For each Latin
fragment, it counts how often each original character or pair supplied it.
It retains transitions with at least 12 observations and assigns the
rounded cost `−10 log₂(count / (total + 3))`. The runtime tries this
direction for a whole component only if the forward check failed, with
at least two native characters and four Latin letters. Both directions
report `learned_reading`.

Choose a second limit on the combined acceptances, keeping the original
limit fixed. Require at least 1,000 eligible examples, more accepted
parallel labels, no rotated matches and at most one in 200 mutations.
Thirteen profiles qualified. The remaining profiles keep their original
behavior. The following totals include all profiles with examples in
each partition.

| Partition | Pairs | Accepted before → after | Changed letter before → after | Rotated before → after |
| --- | ---: | ---: | ---: | ---: |
| Calibration | 72,862 | 30,428 → 31,478 | 295 → 321 | 0 → 0 |
| Further validation | 193,840 | 79,987 → 82,442 | 843 → 944 | 0 → 0 |

The extra 2,455 validation matches came with 101 more altered spellings
accepted. Arabic (272/47,400), Hebrew (11/1,928) and Katakana (57/8,599)
exceeded 0.5% on the second sample. Hebrew had already exceeded it and
kept the original table. The calibration budget provides no per-language
guarantee. A second person with a similar name remains a real risk.

### Comparing two non-Latin scripts

The [shared-reading check](../../src/search/claims/pivot.rs) compares
single components of at least three characters in different scripts.
Each side can propose its unique cheapest complete Latin spelling with
at least six letters. Both forward profiles must independently accept
the same spelling. Two competing valid proposals cause an abstention.
Garden reports a match as `shared_reading`. Matching names still need
the participant in the heading and in a supporting sentence.

The [trainer](../../examples/fit_readings/pivots.rs) learns Latin letter
transition frequencies with start and end markers and add-one smoothing
on the training partition. It subtracts both spelling costs from the
background cost of the shared spelling. This discounts common short
sequences. Calibration chose a minimum difference of 282 tenths of a
bit under the same rotation and mutation budgets. Here the difficult
pairs are **observed public labels** whose Latin spellings differ by
one letter. The two labels can still be variants of a single name.

| Partition | Same Latin spelling | One letter apart | Unrelated rotation |
| --- | ---: | ---: | ---: |
| Calibration | 441 / 16,858 | 51 / 10,201 | 0 / 16,717 |
| Further validation | 702 / 93,786 | 111 / 30,244 | 0 / 93,388 |

These partitions test spelling compatibility only. Different people can
share a spelling, and the same person can have multiple spellings. The
coverage on this task is low. No change to access, alias registration,
record contents or source attribution follows from a pronunciation.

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

The reverse check uses the same generator on four constructed names per
enabled reverse profile. Compare both adapters against the same strings.
Without a model the original adapter supported 38 of 52 and the new one
supported all 52. Neither selected an extra source in either condition.
Because the generator uses its own table, treat these as integration tests.

```sh
python experiments/multilingual-recall/verify_readings.py "$REFERENCE_ADAPTER" "$CANDIDATE_ADAPTER" --set reverse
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
exe = Path("target/release/examples/fit_readings" + (".exe" if os.name == "nt" else ""))
with archive.open("rb") as data:
    digest = hashlib.file_digest(data, "sha256").hexdigest()
if digest != "9ea3c64d3e320a1b914e09dad5d249747453f471dbb58b02428131936821a970":
    raise ValueError("Unexpected ParaNames archive")
for filename, flags in [
    ("readings.tsv", []),
    ("reverse_readings.tsv", ["--reverse"]),
    ("reading_background.tsv", ["--pivot"]),
]:
    output = scratch / filename
    with gzip.open(archive, "rb") as data, output.open("xb") as out:
        with subprocess.Popen([exe, *flags], stdin=subprocess.PIPE, stdout=out) as proc:
            with proc.stdin:
                shutil.copyfileobj(data, proc.stdin, 1024 * 1024)
            if proc.wait():
                raise RuntimeError("Trainer failed")
    if output.read_bytes() != (Path("src/search/claims") / filename).read_bytes():
        raise ValueError(f"Different output for {filename}")
```

The Windows x64 verification reproduced all three files byte for byte.
Changes to the archive, toolchain or
alignment algorithm warrant a new comparison before replacing the table.
