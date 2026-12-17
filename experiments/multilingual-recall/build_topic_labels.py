"""Compile complete topic labels for structured activity and business claims.

Reads saved Wikidata JSON results only. See docs/benchmarks/topic-labels.md
for the queries, partitions, provenance, limitations and reproduction steps.
"""
from __future__ import annotations

import argparse
from collections import defaultdict
import hashlib
import json
from pathlib import Path
import re
import unicodedata

LANGUAGES = {"en", "es", "de", "pt", "fr", "ms", "ja", "zh", "th", "ko"}
CONCEPTS = Path(__file__).resolve().parents[2] / "src/search/concepts.tsv"
ALPHABETS = {
    "ja": ("CJK UNIFIED", "KATAKANA", "HIRAGANA"),
    "zh": ("CJK UNIFIED",),
    "ko": ("HANGUL",),
    "th": ("THAI",),
}
# Hash distinct (item, original language code, raw text) triples. Query
# order, JSON formatting, duplicate rows and pagination may vary.
SNAPSHOT = {
    "main": "43ae41aead5bb2dc886126fc574ae032e672a83e101379f3e09dbb4a6a7023f4",
    "list": "e6b5358dbfe64fb4cb72c28ada1abdd27c72903d3825c4400a242ddb03e3eed7",
    "wiki": "6bd798df885b1e8ae25b255c271941c393bb4ee606c141b996fed28366c75a3c",
}


def clean(raw: str, lang: str) -> str | None:
    text = unicodedata.normalize("NFC", raw.lower())
    if not 2 <= len(text) <= 48 or len(text.split()) > 6:
        return None
    if not text[0].isalpha() or " ".join(text.split()) != text:
        return None
    scripts = ALPHABETS.get(lang, ("LATIN",))
    for letter in text:
        if letter in " -’'":
            continue
        if not (letter.isalpha() or unicodedata.category(letter) in {"Mn", "Mc"}):
            return None
        if not unicodedata.name(letter, "").startswith(scripts):
            return None
    if lang not in ALPHABETS and sum(c.isalpha() for c in text) < 3:
        return None
    return text


def labels(root: Path, kind: str, refresh: bool) -> dict[str, dict[str, set[str]]]:
    paths = sorted(root.glob(f"public-{kind}-*.json"))
    if not paths:
        raise ValueError(f"No {kind} input")
    entries = defaultdict(lambda: defaultdict(set))
    triples = set()
    for path in paths:
        for row in json.loads(path.read_bytes())["results"]["bindings"]:
            item = row["item"]["value"].rsplit("/", 1)[-1]
            word = row["word"]
            code = row["lang"]["value"] if kind == "wiki" else word["xml:lang"]
            triples.add((item, code, word["value"]))
            lang = code.split("-")[0]
            if not re.fullmatch(r"Q[1-9]\d*", item) or lang not in LANGUAGES:
                raise ValueError("Invalid item or language")
            text = clean(word["value"], lang)
            if text:
                entries[item][lang].add(text)
    digest = hashlib.sha256()
    for triple in sorted(triples):
        digest.update(("\t".join(triple) + "\n").encode())
    print(kind, len(triples), digest.hexdigest())
    if not refresh and digest.hexdigest() != SNAPSHOT[kind]:
        raise ValueError(f"Unexpected {kind} input. See docs/benchmarks/topic-labels.md")
    return entries


def compatible(alias: str, label: str) -> bool:
    if alias == label:
        return True
    # A multiword alternative must be an attested phrase at a word
    # boundary of the same-language label. Never manufacture a synonym.
    return " " in alias and (
        label.startswith(alias + " ") or label.endswith(" " + alias)
        or alias.startswith(label + " ") or alias.endswith(" " + label)
    )


def compile_rows(root: Path, refresh: bool) -> str:
    reserved = set(re.split(r"[\t|\n]", CONCEPTS.read_text(encoding="utf-8")))
    primary = labels(root, "main", refresh)
    forms = labels(root, "list", refresh)
    articles = labels(root, "wiki", refresh)
    uses = defaultdict(set)
    for dataset in (primary, forms, articles):
        for key, languages in dataset.items():
            for words in languages.values():
                for word in words:
                    uses[word].add(key)
    lines = []
    for key in sorted(primary, key=lambda k: int(k[1:])):
        retained = set()
        languages = set()
        for lang, names in primary[key].items():
            if not names.issubset(forms[key][lang]):
                raise ValueError("Inconsistent label and alias snapshots")
            for word in forms[key][lang]:
                if word in reserved or len(uses[word]) != 1:
                    continue
                if word in articles[key][lang] or any(compatible(word, name) for name in names):
                    retained.add(word)
                    languages.add(lang)
        if len(languages) >= 6 and len(retained) >= 3:
            lines.append(key + "\t" + "|".join(sorted(retained)))
    if not lines:
        raise ValueError("No multilingual rows")
    return "\n".join(lines) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("snapshots", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--refresh", action="store_true", help="evaluate a new public snapshot")
    args = parser.parse_args()
    data = compile_rows(args.snapshots, args.refresh).encode()
    with args.output.open("xb") as out:
        out.write(data)
    print(data.count(b"\n"), len(data), hashlib.sha256(data).hexdigest())


if __name__ == "__main__":
    main()
