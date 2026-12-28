"""Measure the compact reader on exactly the same ranked MiniLM development results."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

import compare_search as search
import qualify as q


PROFILE = "multilingual-compact-v1"
SETS = {"translated": "translated", "roles": "role", "sources": "source",
        "passages": "passage", "reader-cases": "reader"}


def development(name):
    if name in ("everyday", "hidden"):
        return search.development(name == "hidden")
    return search.sources(f"{SETS[name]}-questions.json")


def checked(report, data, reader):
    q.check_profile(report, "mini")
    if report["assets"].get("reader") != reader:
        raise ValueError("Unexpected or missing reader profile")
    rows = q.checked_rows(report, data)
    q.check(not q.consistency(rows) and not any("error" in row for row in rows))
    for row in rows:
        q.check(all(type(i) is int for i in row["revisions"] + row["evidence"]))
    return rows


def summarize(report, rows, key):
    summary, scores = q.compare(rows, key)
    translations = search.translation_breakdown(rows, key)
    pairs = [(row, label) for row, label in zip(rows, key, strict=True)
             if "translation" in label["tags"] and label["gold"]]
    if pairs:
        subset, labels = zip(*pairs)
        metrics, _ = q.compare(subset, labels)
        translations.update(counts=metrics["counts"], precision=metrics["precision"],
                            latencyMs=metrics["latencyMs"])
    summary.update(indexMs=report["indexMs"], storeBytes=report["storeBytes"],
                   translations=translations, readerProfile=report["assets"].get("reader"))
    return summary, scores


def grade_extractions(data, key, before, after, regressions):
    """The right record alone does not establish that the cited text answers the question."""
    n = len(key)
    count = sentences = overlapping = exact = 0
    for i, label in enumerate(key):
        spans = after[i]["extractions"]
        q.check(spans == after[i + n]["extractions"])
        gained = set(after[i]["evidence"]) - set(before[i]["evidence"])
        q.check(len(spans) == len(gained) and {s[0] for s in spans} == gained)
        for source, start, end, a, b in spans:
            raw = data["records"][source]["versions"][-1].encode()
            q.check(0 <= start <= a < b <= end <= len(raw))
            sentence, answer = raw[start:end].decode(), raw[a:b].decode()
            q.check(sentence.strip() and answer.strip())
            count += 1
            gold = label["gold"].get(str(source))
            if gold and gold in sentence:
                sentences += 1
                at = raw.index(gold.encode(), start, end)
                if a < at + len(gold.encode()) and at < b:
                    overlapping += 1
                    exact += int(gold == answer)
                    continue
            regressions.add(i)
    return dict(added=count, sentenceContainsAnswer=sentences, spanOverlapsAnswer=overlapping,
                spanMatchesAnswer=exact)


def score(data, key, baseline, candidate):
    q.validate(data, key)
    before = checked(baseline, data, None)
    after = checked(candidate, data, PROFILE)
    q.check(baseline["assets"]["fingerprint"] == candidate["assets"]["fingerprint"])
    for a, b in zip(before, after, strict=True):
        if a["candidates"] != b["candidates"] or a["revisions"] != b["revisions"]:
            raise ValueError("Fixed comparison requires identical ordered candidates and revisions")

    n = len(key)
    base, left = summarize(baseline, before[:n], key)
    trial, right = summarize(candidate, after[:n], key)
    paired = q.paired(left, right)
    changes = paired["paired"]
    for change in changes.values():
        change.pop("byStory")
    regressions = {i for i, _ in paired["regressions"]}
    gains = losses = outside = withheld = 0
    translated = set()
    for i, label in enumerate(key):
        a, b = before[i], after[i]
        if not label["gold"]:
            if len(b["evidence"]) > len(a["evidence"]):
                regressions.add(i)
            continue
        if "translation" not in label["tags"]:
            continue
        translated.add(i)
        required = set(map(int, label["gold"]))
        old = required.intersection(a["evidence"])
        new = required.intersection(b["evidence"])
        gains += len(new - old)
        losses += len(old - new)
        outside += len(required.difference(b["candidates"]))
        withheld += len(required.intersection(b["candidates"]) - new)
        if old - new:
            regressions.add(i)
    spans = grade_extractions(data, key, before, after, regressions)
    return dict(arms=dict(baseline=base, candidate=trial), changes=changes, extractions=spans,
                fixedQuestions=n, regressedQuestions=len(regressions),
                translated=dict(questions=len(translated), gainedSources=gains, lostSources=losses,
                                outsideTopFive=outside, retrievedButUncited=withheld,
                                regressedQuestions=len(regressions & translated)))


def run(args):
    output = args.output.resolve()
    q.check(not output.is_relative_to(q.ROOT))
    model = args.model.resolve(strict=True)
    reader = args.reader.resolve(strict=True)
    builds = {"baseline": args.baseline.resolve(strict=True),
              "candidate": args.candidate.resolve(strict=True)}
    if args.independent:
        packet = args.independent.resolve(strict=True)
        q.check(not packet.is_relative_to(q.ROOT) and args.sha256)
        q.check(not (packet / "started.json").exists())
        inputs, labels = packet / "inputs.json", packet / "key.json"
        raw = [inputs.read_bytes(), labels.read_bytes()]
        q.check([hashlib.sha256(b).hexdigest() for b in raw] == args.sha256)
        data, key = map(json.loads, raw)
        q.validate(data, key)
    else:
        q.check(not args.sha256)
        data, key = development(args.dataset)
    payload = search.encoded(data)
    manifest = dict(dataset=args.dataset or "independent", committed=args.sha256, model=q.MODELS["mini"], reader=PROFILE, top=5, passes=2,
                    builds={arm: q.digest(exe) for arm, exe in builds.items()},
                    runner=q.digest(Path(__file__)), adapter=q.digest(q.ADAPTER),
                    fixtures=q.digest(Path(search.__file__)), grader=q.digest(Path(q.__file__)),
                    inputs=hashlib.sha256(payload).hexdigest(),
                    labels=hashlib.sha256(search.encoded(key)).hexdigest())
    output.mkdir()
    q.save(output / "manifest.json", manifest)
    if args.independent:
        q.save(packet / "started.json", manifest)
    reports = {}
    for arm, exe in builds.items():
        q.check(q.digest(exe) == manifest["builds"][arm])
        command = [exe, "mini", model]
        if arm == "candidate":
            command.extend(["--fixed-reader", reader])
        result = subprocess.run(command, input=payload, cwd=output, stdout=subprocess.PIPE,
                                check=True, timeout=900)
        reports[arm] = json.loads(result.stdout)
        q.save(output / f"{arm}.json", reports[arm])
    report = score(data, key, **reports)
    q.save(output / "aggregate.json", report)
    print(json.dumps(report, indent=2))
    if report["regressedQuestions"]:
        raise SystemExit(1)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("baseline", "candidate", "model", "output"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--reader", required=True, type=Path)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--independent", type=Path)
    parser.add_argument("--sha256", nargs=2, metavar=("INPUT", "KEY"))
    for name in (*SETS, "everyday", "hidden"):
        group.add_argument(f"--{name}", action="store_const", const=name, dest="dataset")
    run(parser.parse_args())
