"""Compare MiniLM citations before and after a deletion-only audit on fixed results."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

import compare_search as search
import fixed_candidates as fixed
import qualify as q


POLICY = "citation-audit-v1"


def development(name):
    if name == "citation-cases":
        return search.sources("citation-questions.json")
    return fixed.development(name)


def checked(report, data, policy):
    rows = fixed.checked(report, data, reader=None)
    if report["assets"].get("citationPolicy") != policy:
        raise ValueError("Unexpected or missing citation policy")
    for row in rows:
        q.check(type(row["i"]) is int and type(row["pass"]) is int)
        q.check(row.get("reader") is None and not row.get("extractions"))
        q.check(row.get("leadReasons") == rows[row["i"]].get("leadReasons"))
        if "leadReasons" in row:
            selected = [j for j, reason in zip(row["candidates"], row["leadReasons"], strict=True)
                        if reason is None]
            q.check(selected == row["evidence"])
    return rows


def score(data, key, baseline, candidate):
    q.validate(data, key)
    before = checked(baseline, data, None)
    after = checked(candidate, data, POLICY)
    q.check(baseline["assets"]["fingerprint"] == candidate["assets"]["fingerprint"])
    for a, b in zip(before, after, strict=True):
        if a["candidates"] != b["candidates"] or a["revisions"] != b["revisions"]:
            raise ValueError("Audit requires identical ordered candidates and revisions")
        if not set(b["evidence"]) <= set(a["evidence"]):
            raise ValueError("Audit may only delete citations")

    n = len(key)
    base, left = fixed.summarize(baseline, before[:n], key)
    trial, right = fixed.summarize(candidate, after[:n], key)
    paired = q.paired(left, right)
    for change in paired["paired"].values():
        change.pop("byStory")
    regressions = {i for i, _ in paired["regressions"]}

    # With additions excluded, count differences measure deletions exactly.
    def removed(metric):
        return base["counts"].get(metric, 0) - trial["counts"].get(metric, 0)

    deletions = dict(correctIdsLost=removed("correct"),
                     unsupportedPagesFixed=removed("unsupportedPages"),
                     positiveExtrasRemoved=removed("extra"),
                     negativeIdsRemoved=removed("unsupportedSelected"),
                     answerableQuestionsLost=-removed("noCorrectEvidence"))
    return dict(arms=dict(baseline=base, candidate=trial), changes=paired["paired"],
                fixedQuestions=n, regressedQuestions=len(regressions), deletions=deletions)


def run(args):
    output = args.output.resolve()
    q.check(not output.is_relative_to(q.ROOT))
    model = args.model.resolve(strict=True)
    builds = {"baseline": args.baseline.resolve(strict=True),
              "candidate": args.candidate.resolve(strict=True)}
    if args.independent:
        packet = args.independent.resolve(strict=True)
        q.check(not packet.is_relative_to(q.ROOT) and args.sha256)
        q.check(not (packet / "started.json").exists())
        raw = [(packet / name).read_bytes() for name in ("inputs.json", "key.json")]
        q.check([hashlib.sha256(b).hexdigest() for b in raw] == args.sha256)
        data, key = map(json.loads, raw)
    else:
        q.check(not args.sha256)
        data, key = development(args.dataset)
    q.validate(data, key)
    q.check(set(data) == {"records", "questions"})
    q.check(all(set(r) == {"title", "versions", "shared", "withdrawn"} for r in data["records"]))
    payload = search.encoded(data)
    manifest = dict(dataset=args.dataset or "independent", committed=args.sha256,
                    model=q.MODELS["mini"], citationPolicy=POLICY, top=5, passes=2,
                    builds={arm: q.digest(exe) for arm, exe in builds.items()},
                    runner=q.digest(Path(__file__)), adapter=q.digest(q.ADAPTER),
                    fixtures=q.digest(Path(search.__file__)), grader=q.digest(Path(q.__file__)),
                    fixedCandidates=q.digest(Path(fixed.__file__)),
                    inputs=hashlib.sha256(payload).hexdigest(),
                    labels=hashlib.sha256(search.encoded(key)).hexdigest())
    output.mkdir(mode=0o700)
    q.save(output / "manifest.json", manifest)
    if args.independent:
        q.save(packet / "started.json", manifest)
    reports = {}
    for arm, exe in builds.items():
        q.check(q.digest(exe) == manifest["builds"][arm])
        command = [exe, "mini", model]
        if arm == "candidate":
            command.append("--audit-citations")
        result = subprocess.run(command, input=payload, cwd=output, capture_output=True,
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
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--independent", type=Path)
    parser.add_argument("--sha256", nargs=2, metavar=("INPUT", "KEY"))
    for name in (*fixed.SETS, "citation-cases", "everyday", "hidden"):
        group.add_argument(f"--{name}", action="store_const", const=name, dest="dataset")
    run(parser.parse_args())
