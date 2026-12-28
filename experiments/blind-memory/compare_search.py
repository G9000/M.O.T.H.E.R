"""Compare two local MiniLM builds using the blind adapter and existing retrieval scorer."""
import argparse
from collections import Counter
import csv
import hashlib
import json
from pathlib import Path
import random
import subprocess

import qualify as q


def development(hide_answers=False):
    """Separate answer keys from the records sent to the adapter."""
    rows = []
    for group in ("a", "b"):
        path = q.ROOT / "experiments/multilingual-recall" / f"everyday-{group}.tsv"
        with path.open(encoding="utf-8", newline="") as stream:
            rows.extend(csv.reader(stream, delimiter="\t", quoting=csv.QUOTE_NONE))
    q.check(len(rows) == len({r[0] for r in rows}) == 40)
    rng = random.Random(27122026)
    records, questions = [], []
    for slug, lang, title, old, current, answer, distractor, local, other, absent in rows:
        q.check(answer in current and answer not in old and answer not in distractor)
        source = len(records)
        for versions, shared, withdrawn in [
            ([old, current], True, False), ([distractor], True, False),
            ([current], False, False), ([current], True, True),
        ]:
            records.append(dict(title=title, versions=versions, shared=shared, withdrawn=withdrawn))
        for tag, text in (("local", local), ("translation", other), ("negative", absent)):
            questions.append((slug, lang, source, answer, tag, text))
    order = list(range(len(records)))
    rng.shuffle(order)
    rng.shuffle(questions)
    positions = {index: i for i, index in enumerate(order)}
    data = dict(records=[records[i] for i in order], questions=[item[-1] for item in questions])
    key = [dict(story=slug, tags=[tag, lang],
                kind="unsupported" if tag == "negative" else "supported",
                gold={} if tag == "negative" else {str(positions[source]): answer})
           for slug, lang, source, answer, tag, _ in questions]
    q.validate(data, key)
    if hide_answers:
        for label in key:
            if label["gold"]:
                source, = label["gold"]
                data["records"][int(source)]["shared"] = False
                label.update(gold={}, kind="denied")
        q.validate(data, key)
    return data, key


def sources(filename="source-questions.json"):
    """Development cases with two independently updated sources per story."""
    stories = q.read(q.ROOT / "experiments/multilingual-recall" / filename)
    q.check(len(stories) == len({s["id"] for s in stories}) == 12)
    records, questions = [], []
    groups = (("local", (0,)), ("local", (1,)), ("translation", (0,)),
              ("multiple", (0, 1)), ("negative", ()), ("negative", ()))
    for story in stories:
        q.check(len(story["records"]) == 2)
        distractor, body = story["distractor"]
        sources = []
        for title, old, current, answer in story["records"]:
            q.check(current.count(answer) == 1 and answer not in old and answer not in body)
            sources.append((len(records), answer))
            for versions, shared, withdrawn in [
                ([old, current], True, False), ([current], False, False), ([current], True, True),
            ]:
                records.append(dict(title=title, versions=versions, shared=shared, withdrawn=withdrawn))
        records.append(dict(title=distractor, versions=[body], shared=True, withdrawn=False))
        for text, (tag, indices) in zip(story["questions"], groups, strict=True):
            questions.append((text, story["id"], [tag, story["lang"]], [sources[i] for i in indices]))
        if "translations" in story:
            for text, source in zip(story["translations"], sources, strict=True):
                questions.append((text, story["id"], ["translation", story["lang"]], [source]))
    rng = random.Random(28122026)
    order = list(range(len(records)))
    rng.shuffle(order)
    rng.shuffle(questions)
    positions = {index: str(i) for i, index in enumerate(order)}
    data = dict(records=[records[i] for i in order], questions=[item[0] for item in questions])
    key = [dict(story=slug, tags=tags, kind="supported" if gold else "unsupported",
                gold={positions[index]: answer for index, answer in gold})
           for _, slug, tags, gold in questions]
    q.validate(data, key)
    return data, key


def encoded(data):
    return json.dumps(data, ensure_ascii=False, separators=(",", ":")).encode()


def translation_breakdown(rows, key):
    """Count each required source once, using only the graded pass."""
    reasons, ranks, readers = Counter(), Counter(), Counter()
    for row, label in zip(rows, key, strict=True):
        if "translation" not in label["tags"] or not label["gold"]:
            continue
        candidates, evidence = row["candidates"], row["evidence"]
        withheld = row.get("leadReasons")
        if withheld is not None:
            q.check(len(candidates) == len(withheld))
            q.check([i for i, reason in zip(candidates, withheld) if reason is None] == evidence)
        if row.get("reader"):
            readers[row["reader"]["state"]] += 1
        for source in map(int, label["gold"]):
            if source not in candidates:
                reasons["outsideTopFive"] += 1
                continue
            index = candidates.index(source)
            ranks[str(index + 1)] += 1
            if source in evidence:
                reasons["supported"] += 1
            else:
                reasons[withheld[index] if withheld else "unspecified"] += 1
    return dict(required=sum(reasons.values()), ranks=dict(ranks), outcomes=dict(reasons),
                readerStates=dict(readers))


def evaluate(exe, model, data, key, folder, arm, reader=None):
    command = [exe, "mini", model]
    if reader:
        command.extend(["--reader", reader])
    result = subprocess.run(command, input=encoded(data), cwd=folder,
                            stdout=subprocess.PIPE, check=True, timeout=900)
    report = json.loads(result.stdout)
    q.save(folder / f"{arm}.json", report)
    q.check_profile(report, "mini")
    rows = q.checked_rows(report, data)
    q.check(not q.consistency(rows) and not any("error" in row for row in rows))
    summary, metrics = q.compare(rows[:len(key)], key)
    summary.update(indexMs=report["indexMs"], storeBytes=report["storeBytes"],
                   translations=translation_breakdown(rows[:len(key)], key))
    if reader:
        q.check(report["assets"].get("reader"))
        summary["readerProfile"] = report["assets"]["reader"]
    return summary, metrics


def run(args):
    out = args.output.resolve()
    q.check(not out.is_relative_to(q.ROOT))
    model = args.model.resolve(strict=True)
    arms = {"baseline": args.baseline.resolve(strict=True),
            "candidate": args.candidate.resolve(strict=True)}
    reader = args.reader.resolve(strict=True) if args.reader else None
    if args.independent:
        q.check(not args.hide_answers and not reader)
        folder = args.independent.resolve(strict=True)
        q.check(not folder.is_relative_to(q.ROOT) and args.sha256)
        inputs, labels = folder / "inputs.json", folder / "key.json"
        q.check([q.digest(inputs), q.digest(labels)] == args.sha256)
        data, key = q.read(inputs), q.read(labels)
        q.validate(data, key)
    else:
        q.check(not args.sha256)
        if args.translated:
            data, key = sources("translated-questions.json")
        elif args.passages:
            data, key = sources("passage-questions.json")
        elif args.roles:
            data, key = sources("role-questions.json")
        else:
            data, key = sources() if args.sources else development(args.hide_answers)
    freeze = dict(builds={a: q.digest(path) for a, path in arms.items()},
                  adapter=q.digest(q.ADAPTER), grader=q.digest(Path(q.__file__)),
                  runner=q.digest(Path(__file__)), committed=args.sha256,
                  inputs=hashlib.sha256(encoded(data)).hexdigest(),
                  labels=hashlib.sha256(encoded(key)).hexdigest(),
                  model=q.MODELS["mini"], top=5, passes=2, hiddenControls=args.hide_answers)
    freeze["candidateReader"] = bool(reader)
    out.mkdir()
    q.save(out / "manifest.json", freeze)
    if args.independent:
        q.save(folder / "started.json", freeze)
    summaries, results = {}, {}
    for arm, path in arms.items():
        q.check(q.digest(path) == freeze["builds"][arm])
        summaries[arm], results[arm] = evaluate(path, model, data, key, out, arm,
                                                reader if arm == "candidate" else None)
    paired = q.paired(results["baseline"], results["candidate"])
    for change in paired["paired"].values():
        change.pop("byStory")
    losses = len({i for i, _ in paired["regressions"]})
    report = dict(arms=summaries, changes=paired["paired"], regressedQuestions=losses)
    q.save(out / "aggregate.json", report)
    print(json.dumps(report, indent=2))
    if losses:
        raise SystemExit(1)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("baseline", "candidate", "model", "output"):
        parser.add_argument(arg, type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--independent", type=Path)
    mode.add_argument("--sources", action="store_true",
                      help="Run the two-source development stories")
    mode.add_argument("--roles", action="store_true",
                      help="Run the development stories with competing roles and events")
    mode.add_argument("--passages", action="store_true",
                      help="Run the multilingual passage verification development stories")
    mode.add_argument("--translated", action="store_true",
                      help="Run paired local and translated questions on the same development records")
    mode.add_argument("--hide-answers", action="store_true",
                      help="Withhold the current answers from the development search grant")
    parser.add_argument("--reader", type=Path,
                        help="Opt in to the pinned local reader on the candidate for development only")
    parser.add_argument("--sha256", nargs=2, metavar=("INPUT", "KEY"))
    run(parser.parse_args())
