"""Compare two unmodified blind_memory adapters on synthetic source contrasts."""

import argparse
import hashlib
import json
from pathlib import Path
import random
import subprocess
import unicodedata


def profile_checks(table):
    """Exercise the path from the table to the returned IDs, without scoring language quality."""
    groups = {}
    for row in table.splitlines():
        key, values = row.split("\t")
        if key.startswith("@"):
            group, limit = key[1:], int(values)
            groups[group] = []
        else:
            fragment, cost = values.split()[0].split(":")
            if key.isalpha() and int(cost) <= limit * len(fragment):
                groups[group].append((key, fragment))
    rng = random.Random(121791)
    spellings = []
    used = set()
    for group, choices in groups.items():
        for _ in range(4):
            for _ in range(1000):
                local, latin = ("".join(s) for s in zip(*rng.choices(choices, k=4)))
                if (unicodedata.is_normalized("NFC", local) and not local.startswith("ー")
                        and 5 <= len(latin) <= 18 and latin not in used):
                    used.add(latin)
                    spellings.append((group, local, latin))
                    break
            else:
                raise ValueError(f"Could not construct a test spelling for {group}")
    for i, (group, local, latin) in enumerate(spellings):
        other = spellings[(i + 1) % len(spellings)][1]
        # A Japanese heading selects the Japanese readings of Han characters.
        if group == "Kanji":
            title, pattern = f"{local}の犬", "{}の犬の名前はリーフです。"
        else:
            title, pattern = f"{local}'s dog", "{}'s dog is called Flint."
        yield group, f"What is {latin}'s dog called?", title, pattern.format(local), pattern.format(other)


def run(adapter, model, cases, distractors_only):
    records = []
    for _, _, title, positive, distractor in cases:
        records.extend([
            dict(title=title, versions=[distractor, positive], shared=not distractors_only, withdrawn=False),
            dict(title=title, versions=[distractor], shared=True, withdrawn=False),
            dict(title=title, versions=[positive], shared=True, withdrawn=True),
        ])
    payload = dict(records=records, questions=[row[1] for row in cases])
    result = subprocess.run(
        [adapter.resolve(strict=True), *model],
        input=json.dumps(payload, ensure_ascii=False).encode("utf-8"),
        stdout=subprocess.PIPE, check=True,
    )
    rows = json.loads(result.stdout)["rows"]
    n = len(cases)
    if len(rows) != 2 * n:
        raise ValueError("Incomplete response")
    scores = []
    for i, (first, repeat) in enumerate(zip(rows[:n], rows[n:])):
        for expected_pass, row in enumerate((first, repeat), 1):
            if row["i"] != i or row["pass"] != expected_pass or "error" in row:
                raise ValueError(f"Adapter failure on row {i + 1}, pass {expected_pass}")
        if any(first[key] != repeat[key] for key in ("candidates", "evidence", "revisions")):
            raise ValueError(f"Different repeat result for row {i + 1}")
        ids = first["candidates"]
        selected = first["evidence"]
        target = None if distractors_only else i * 3
        reciprocal = 1 / (1 + ids.index(target)) if target in ids else 0
        scores.append(dict(
            found=int(target in ids),
            first=int(reciprocal == 1),
            reciprocal=reciprocal,
            supported=int(target in selected),
            extra=sum(value != target for value in selected),
            wrong_pages=int(any(value != target for value in selected)),
        ))
    return scores


def summarize(rows):
    return {key: sum(row[key] for row in rows) for key in rows[0] if key != "reciprocal"}


def compare(baseline, candidate):
    # Each row is a distinct scenario. Keep paired outcomes together.
    changes = [b["supported"] - a["supported"] for a, b in zip(baseline, candidate)]
    rng = random.Random(1729)
    boot = sorted(sum(rng.choices(changes, k=len(changes))) for _ in range(10_000))
    return dict(
        support_gains=changes.count(1),
        support_losses=changes.count(-1),
        lower_ranks=sum(b["reciprocal"] < a["reciprocal"] for a, b in zip(baseline, candidate)),
        support_change_interval=[boot[249], boot[9749]],
    )


def main():
    arg = argparse.ArgumentParser(description=__doc__)
    arg.add_argument("baseline", type=Path, nargs="?", help="omit for the profile check")
    arg.add_argument("candidate", type=Path)
    arg.add_argument(
        "--set", default="contrasts",
        choices=["development", "contrasts", "profiles", "reverse", "narratives", "journals", "routines"],
    )
    arg.add_argument("--model", choices=["mini", "e5"])
    arg.add_argument("--model-dir", type=Path)
    args = arg.parse_args()
    if args.set == "profiles" and args.baseline:
        arg.error("the profile check takes only the candidate adapter")
    if args.set != "profiles" and not args.baseline:
        arg.error("comparison requires baseline and candidate adapters")
    if bool(args.model) != bool(args.model_dir):
        arg.error("supply --model and --model-dir together")
    model = [args.model, args.model_dir.resolve(strict=True)] if args.model else []
    if args.set in {"profiles", "reverse"}:
        filename = "readings.tsv" if args.set == "profiles" else "reverse_readings.tsv"
        path = Path(__file__).resolve().parents[2] / "src/search/claims" / filename
        cases = list(profile_checks(path.read_text(encoding="utf-8")))
    else:
        path = Path(__file__).with_name(f"reading-{args.set}.tsv")
        cases = [row.split("\t") for row in path.read_text(encoding="utf-8").splitlines()]
    if not cases or any(len(row) != 5 or not all(row) or row[3] == row[4] for row in cases):
        raise ValueError("Expected category, question, title and two distinct statements")
    if args.set == "profiles":
        after = run(args.candidate, model, cases, False)
        hidden = run(args.candidate, model, cases, True)
        groups = {case[0] for case in cases}
        missed = sorted({case[0] for case, row in zip(cases, after) if not row["supported"]})
        extra = sum(row["extra"] for row in after + hidden)
        print(json.dumps(dict(profiles=len(groups), constructed=len(cases),
                              incomplete_profiles=missed, extra_ids=extra)))
        if len(groups) < 23 or missed or extra:
            raise SystemExit(1)
        return
    before, after = [run(exe, model, cases, False) for exe in (args.baseline, args.candidate)]
    controls = [run(exe, model, cases, True) for exe in (args.baseline, args.candidate)]
    outcomes = compare(before, after)
    print(json.dumps(dict(
        input_sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
        model=args.model or "none", questions=len(cases),
        baseline=summarize(before), candidate=summarize(after),
        baseline_controls=summarize(controls[0]), candidate_controls=summarize(controls[1]),
        paired=outcomes,
    ), indent=2))
    if args.set == "reverse" and any(not row["supported"] for row in after):
        raise SystemExit(1)
    if (outcomes["support_losses"] or outcomes["lower_ranks"]
            or any(row["extra"] for scores in (after, controls[1]) for row in scores)):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
