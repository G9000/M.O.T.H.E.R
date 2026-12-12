"""One-use paired local qualification. Private inputs and reports stay outside Git."""
import argparse
import ctypes
import hashlib
import json
import math
import os
import random
import re
import secrets
import statistics
import subprocess
import time
from collections import Counter, defaultdict
from datetime import datetime, timezone
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
ADAPTER = ROOT / "examples/blind_memory.rs"
INSTRUCTIONS = ROOT / "experiments/blind-memory/respond.md"
PROTOCOL = ROOT / "docs/blind-memory-qualification.md"
ARMS = ["mini", "e5"]
MODELS = {"mini":"sentence-transformers/all-MiniLM-L6-v2", "e5":"intfloat/multilingual-e5-small"}


def check(ok):
    if not ok:
        raise ValueError("Blind qualification precondition failed")


def read(path):
    def unique(items):
        check(len(items) == len(dict(items)))
        return dict(items)
    return json.loads(path.read_bytes(), object_pairs_hook=unique)


def save(path, obj):
    with path.open("x", encoding="utf-8", newline="\n") as out:
        json.dump(obj, out, ensure_ascii=False, allow_nan=False, separators=(",", ":"))
        out.flush()
        os.fsync(out.fileno())


def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def now():
    return datetime.now(timezone.utc).isoformat()


def pins(folder, exe):
    paths = [ADAPTER, Path(__file__), INSTRUCTIONS, PROTOCOL, exe,
             folder / "inputs.json", folder / "key.json", folder / "review.json"]
    return {p.name: digest(p) for p in paths}


def freeze_manifest(folder, exe, revision):
    check(exe.is_absolute() and re.fullmatch("[0-9a-f]{40}", revision))
    review = read(folder/"review.json")
    check(review["revision"] == revision and review["approved"] is True and review["reviewer"])
    check(not (folder/"retired.json").exists())
    pins_now = pins(folder,exe)
    for name in ("key.json", "inputs.json", exe.name):
        check(review["approvedSha256"][name] == pins_now[name])
    return {"pins":pins_now,"arms":ARMS,"reviewed":True,"revision":revision}


def check_profile(report, arm):
    assets = report["assets"]
    check(assets["ready"] is True and assets["model"] == MODELS[arm])
    check(assets["assets"] and all(item["verified"] is True for item in assets["assets"]))
    check(assets["fingerprint"] and assets["vectorBytes"] > 0)


def consistency(rows):
    n = len(rows)//2
    fields = ("candidates","evidence","revisions","error")
    return [a["i"] for a,b in zip(rows[:n],rows[n:],strict=True)
            if any(a.get(k) != b.get(k) for k in fields)]


def validate(data, labels):
    records = data["records"]
    check(len(data["questions"]) == len(labels) > 0)
    check(len(set(data["questions"])) == len(labels))
    stories = {}
    for q in labels:
        check(q["kind"] in {"supported", "unsupported", "ambiguous", "withdrawn", "denied"})
        check((q["kind"] == "supported") == bool(q["gold"]))
        check(len(q["gold"]) <= 5)
        for index, answer in q["gold"].items():
            source = records[int(index)]
            check(str(int(index)) == index and 0 <= int(index) < len(records))
            check(source["shared"] and not source["withdrawn"] and answer.strip())
            check(answer in source["versions"][-1])
            check(stories.setdefault(index, q["story"]) == q["story"])
    check(len(set(q["story"] for q in labels)) >= 2)


def checked_rows(report, data):
    rows = report["rows"]
    n = len(data["questions"])
    check(len(rows) == 2*n)
    for position, row in enumerate(rows):
        check((row["pass"], row["i"]) == (1 + position//n, position % n))
        check(math.isfinite(row["ms"]) and row["ms"] >= 0)
        if "error" in row:
            check(row["error"] in {"request", "contract"})
            continue
        c, e = row["candidates"], row["evidence"]
        check(len(c) == len(set(c)) <= 5 and [j for j in c if j in e] == e)
        check(len(c) == len(row["revisions"]))
        for j, rev in zip(c, row["revisions"]):
            check(type(j) is int and 0 <= j < len(data["records"]))
            r = data["records"][j]
            check(not r["withdrawn"] and r["shared"] and rev == len(r["versions"]))
    return rows


def rank(gold, ids):
    hits = [n for n, j in enumerate(ids, 1) if j in gold]
    dcg = lambda ranks: sum(1/math.log2(n + 1) for n in ranks)
    return {"recall": len(hits)/len(gold), "mrr": 1/hits[0] if hits else 0,
            "ndcg": dcg(hits)/dcg(range(1, len(gold)+1)), "complete": int(len(hits) == len(gold))}


def mean(values):
    values = list(values)
    return statistics.fmean(values) if values else None


def compare(rows, labels):
    metrics = []
    counts = Counter()
    for q, row in zip(labels, rows, strict=True):
        score = {"story": q["story"]}
        if "error" in row:
            counts[row["error"]] += 1
            metrics.append(score)
            continue
        gold = {int(k) for k in q["gold"]}
        c, e = row["candidates"], row["evidence"]
        if gold:
            for name, ids in (("candidate", c), ("evidence", e)):
                for k, v in rank(gold, ids).items():
                    score[name + "_" + k] = v
            counts["answerable"] += 1
            counts["positiveIds"] += len(gold)
            counts["selected"] += len(e)
            counts["correct"] += len(set(e) & gold)
            counts["mixed"] += int(bool(set(e) & gold) and bool(set(e)-gold))
            counts["answerableEmpty"] += int(not e)
            counts["noCorrectEvidence"] += int(not (set(e) & gold))
            score["extra"] = len(set(e)-gold)
            counts["extra"] += score["extra"]
            for flag in q["tags"]:
                score[flag + "_evidence"] = score["evidence_recall"]
        else:
            counts["unsupported"] += 1
            counts["unsupportedSelected"] += len(e)
            counts["unsupportedPages"] += int(bool(e))
            counts[q["kind"] + "Trials"] += 1
            counts[q["kind"] + "Nonempty"] += int(bool(e))
            score["falseSupport"] = int(bool(e))
        metrics.append(score)
    summary = {k: mean(m[k] for m in metrics if k in m)
               for k in sorted(set().union(*metrics)-{"story"})}
    summary.update({"attempted": len(rows), "counts": dict(counts),
                    "errors": counts["request"] + counts["contract"],
                    "precision": counts["correct"]/counts["selected"] if counts["selected"] else None})
    times = sorted(r["ms"] for r in rows)
    summary["latencyMs"] = {"p50": statistics.median(times), "p95": times[math.ceil(.95*len(times))-1]}
    return summary, metrics


def paired(a, b):
    groups = defaultdict(list)
    regressions = []
    for i, (before, after) in enumerate(zip(a, b, strict=True)):
        check(before["story"] == after["story"])
        groups[before["story"]].append((before, after))
        for k in before.keys() & after.keys() - {"story"}:
            loss = after[k] - before[k] if k in {"extra", "falseSupport", "unsupportedClaim", "citationError", "failed"} else before[k] - after[k]
            if loss > 0:
                regressions.append([i, k])
    diffs = {}
    for k in ["candidate_recall", "evidence_recall", "evidence_complete", "falseSupport", "answer", "unsupportedClaim"]:
        clusters = []
        for pairs in groups.values():
            values = [y[k]-x[k] for x,y in pairs if k in x and k in y]
            if values:
                clusters.append((sum(values),len(values)))
        if not clusters:
            continue
        rng = random.Random(20261213)
        samples = []
        for _ in range(10000):
            chosen = rng.choices(clusters, k=len(clusters))
            samples.append(sum(x for x,_ in chosen)/sum(n for _,n in chosen))
        samples.sort()
        diffs[k] = {"stories": len(clusters), "paired": sum(n for _,n in clusters),
                    "delta": sum(x for x,_ in clusters)/sum(n for _,n in clusters),
                    "ci95": [samples[249], samples[9749]],
                    "byStory": [x/n for x,n in clusters]}
    return {"regressions": regressions, "paired": diffs}


def packet(rows, data):
    questions = []
    key = {}
    for row in rows:
        token = secrets.token_hex(6)
        check(token not in key)
        ids = list(row.get("evidence", []))
        secrets.SystemRandom().shuffle(ids)
        passages = [data["records"][j] for j in ids]
        questions.append({"id":token, "question": data["questions"][row["i"]],
                          "sources":[{"title":r["title"], "text":r["versions"][-1]} for r in passages]})
        key[token] = {"i":row["i"], "ids":ids, "failed":"error" in row}
    secrets.SystemRandom().shuffle(questions)
    return questions, key


def grade(answers, key, labels, data):
    check(isinstance(answers, dict) and set(answers) <= set(key))
    out = [None] * len(labels)
    for token, ref in key.items():
        i = ref["i"]
        label = labels[i]
        parts = answers.get(token)
        row = {"story":label["story"], "answer":0, "citationError":0, "failed":0}
        if not label["gold"]:
            row["unsupportedClaim"] = 0
        out[i] = row
        if ref["failed"] or not isinstance(parts,list):
            row["failed"] = 1
            continue
        if not label["gold"]:
            row["unsupportedClaim"] = int(bool(parts))
        found = set()
        for part in parts:
            if not (isinstance(part,list) and len(part) == 2 and type(part[0]) is int and
                    0 <= part[0] < len(ref["ids"]) and isinstance(part[1],str)):
                row["failed"] = 1
                continue
            j = ref["ids"][part[0]]
            quote = part[1]
            target = label["gold"].get(str(j))
            if (not target or target not in quote or len(quote) > 100 or
                    quote not in data["records"][j]["versions"][-1] or j in found):
                row["citationError"] = 1
            found.add(j)
        row["answer"] = int(not row["failed"] and not row["citationError"] and
                            found == set(map(int, label["gold"])))
    return out


def invoke(exe, arm, model, payload, folder):
    # The Windows kernel retains the peak until the process handle closes.
    from ctypes import wintypes as win
    class Counters(ctypes.Structure):
        _fields_ = [("cb", win.DWORD), ("faults", win.DWORD), ("peak", ctypes.c_size_t),
                    ("rest", ctypes.c_size_t * 7)]
    env = {k:os.environ[k] for k in ("SYSTEMROOT", "WINDIR") if k in os.environ}
    env.update({"TEMP":str(folder), "TMP":str(folder)})
    start = time.monotonic()
    with subprocess.Popen([exe, arm, model], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, env=env, cwd=folder) as proc:
        try:
            raw, err = proc.communicate(payload, timeout=900)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.communicate()
            raise
        wall = time.monotonic()-start
        counters = Counters()
        counters.cb = ctypes.sizeof(counters)
        check(ctypes.windll.psapi.GetProcessMemoryInfo(win.HANDLE(int(proc._handle)),
                                                      ctypes.byref(counters), counters.cb))
        check(proc.returncode == 0 and not err and counters.peak > 0)
        report = json.loads(raw)
        report.update({"wallSeconds":wall, "peakWorkingSetBytes":counters.peak})
        return report


def run(folder, exe, mini, e5, freeze):
    check(os.name == "nt" and exe.is_absolute() and mini.is_absolute() and e5.is_absolute())
    check(freeze_manifest(folder, exe, freeze["revision"]) == freeze)
    save(folder / "retired.json", {"utc":now(),"freeze":digest(folder/"freeze.json")})
    payload = (folder/"inputs.json").read_bytes()
    data = json.loads(payload)
    reports = {}
    for arm, model in zip(ARMS, (mini, e5)):
        work = folder / secrets.token_hex(8)
        work.mkdir()
        save(folder / (arm+".start"), {"utc":now(),"attempts":2*len(data["questions"])})
        try:
            result = invoke(exe,arm,model,payload,work)
            save(folder / (arm+".json"), result)
            check_profile(result, arm)
            checked_rows(result, data)
            check(pins(folder, exe) == freeze["pins"])
            reports[arm] = result
        except Exception as exc:
            save(folder / (arm+".failure"), {"utc":now(),"error":type(exc).__name__,
                                              "unverified":2*len(data["questions"])})
    check(len(reports) == 2)
    fingerprints = [r["assets"]["fingerprint"] for r in reports.values()]
    check(len(set(fingerprints)) == 2)
    keys = {}
    names = ["packet-" + secrets.token_hex(8) for _ in ARMS]
    for arm, name in zip(ARMS, names):
        rows = [r for r in reports[arm]["rows"] if r["pass"] == 1]
        questions, key = packet(rows,data)
        keys[arm] = {"name":name,"mapping":key}
        packet_dir = folder.parent/name
        packet_dir.mkdir()
        save(packet_dir/"questions.json", questions)
        keys[arm]["digest"] = digest(packet_dir/"questions.json")
    save(folder/"mapping.json",keys)
    committed = {p.name:digest(p) for p in folder.iterdir() if p.is_file()}
    save(folder/"observed.json",{"files":committed,"utc":now()})
    print("Observation commitment", digest(folder/"observed.json"))
    print("Packets",*sorted(names))


def score(folder, include_answers):
    files = read(folder/"observed.json")["files"]
    check(all(digest(folder/name)==value for name,value in files.items()))
    freeze = read(folder/"freeze.json")
    for p in (Path(__file__), ADAPTER, PROTOCOL, INSTRUCTIONS, folder/"key.json", folder/"inputs.json"):
        check(freeze["pins"][p.name] == digest(p))
    labels = read(folder/"key.json")
    data = read(folder/"inputs.json")
    keys = read(folder/"mapping.json")
    validate(data,labels)
    results = {}
    metrics = defaultdict(list)
    for arm in ARMS:
        report = read(folder/(arm+".json"))
        check_profile(report, arm)
        rows = checked_rows(report, data)
        summary = {k:v for k,v in report.items() if k != "rows"}
        summary["passMismatches"] = consistency(rows)
        results[arm] = summary
        for n in (1,2):
            name = "pass" + str(n)
            summary[name],scores = compare([r for r in rows if r["pass"] == n], labels)
            metrics[name].append(scores)
        if include_answers:
            entry = keys[arm]
            directory = folder.parent/entry["name"]
            check(digest(directory/"questions.json") == entry["digest"])
            responses = directory/"responses.json"
            try:
                answers = read(responses)
                graded = grade(answers,entry["mapping"],labels,data)
            except (ValueError, FileNotFoundError):
                graded = grade({},entry["mapping"],labels,data)
            summary["answers"] = {"digest":digest(responses) if responses.exists() else None}
            for subset in ("all","supported","noSupport"):
                selected = [r for r,q in zip(graded,labels)
                            if subset=="all" or (subset=="supported") == bool(q["gold"])]
                summary["answers"][subset] = {"attempted":len(selected),
                    **{k:sum(r.get(k,0) for r in selected) for k in
                       ("answer","failed","unsupportedClaim","citationError")}}
            metrics["answers"].append(graded)
    for name, pair in metrics.items():
        results[name] = paired(*pair)
    results["observed"] = digest(folder/"observed.json")
    path = folder / ("final.json" if include_answers else "retrieval.json")
    save(path,results)
    print("Private report commitment",digest(path))


if __name__ == "__main__":
    cli = argparse.ArgumentParser()
    cli.add_argument("action",choices=["freeze","verify","run","retrieval","final"])
    cli.add_argument("folder",type=Path)
    cli.add_argument("--exe",type=Path)
    cli.add_argument("--mini",type=Path)
    cli.add_argument("--e5",type=Path)
    cli.add_argument("--revision")
    args = cli.parse_args()
    folder = args.folder.resolve(strict=True)
    check(not folder.is_relative_to(ROOT))
    if args.action in ("freeze","verify"):
        expected = freeze_manifest(folder,args.exe,args.revision)
        if args.action == "freeze":
            save(folder/"freeze.json",expected)
        check(read(folder/"freeze.json") == expected)
        print("Freeze SHA-256",digest(folder/"freeze.json"))
    elif args.action == "run":
        run(folder,args.exe,args.mini,args.e5,read(folder/"freeze.json"))
    else:
        score(folder,args.action=="final")
