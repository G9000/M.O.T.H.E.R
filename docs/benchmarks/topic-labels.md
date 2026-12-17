# Multilingual topic labels

17 December 2026 · [Search behavior](../semantic-search.md#questions-in-another-language)

Garden uses a [local vocabulary](../../src/search/claims/topic_labels.tsv)
for complete activities, lesson subjects and merchandise in questions
about a business. “Fencing” and “escrime” can identify the same activity.
That leaves the participant, role and requested detail to verify separately.
A mention in a title or a match on the word “fence” cannot supply evidence.

The table contains 45,683 forms across 6,593 public items. Search reads
it lazily. It never queries a public service or loads a new encoder.
The item number on each line records provenance and stays out of matching.

## Public input

The source is [Wikidata structured data](https://www.wikidata.org/wiki/Wikidata:Licensing)
under CC0. Queries used only public classes, item IDs and language codes.
No Garden content, questions, evaluation labels or user names were sent.
The table covers sports, musical instruments, food and dishes, drinks,
fruit, vegetables, ingredients, cuisines, clothing, tools and toys.
These are broad graph neighborhoods. A class can include unexpected
descendants, and even a unique label can have other meanings.

The [offline compiler](../../experiments/multilingual-recall/build_topic_labels.py)
uses these rules.

1. Normalize text to lowercase NFC. Keep 2–48 characters and up to six
   words. Keep letters and combining marks in the expected scripts,
   spaces, apostrophes and hyphens. Require three letters for Latin forms.
   Group simplified and traditional Chinese with Chinese.
2. Reserve every term in the [existing vocabulary](../../src/search/concepts.tsv).
   For example, “Mutter” can refer to a parent or a fastener. A new sense
   must never override an existing one. Remove any form shared across
   multiple public items in the combined inputs, including article titles.
3. Accept a primary label or an attested alternative that also matches
   the same item's Wikipedia title in that language. A multiword alternative
   also qualifies if it is a complete prefix or suffix of the primary label,
   or vice versa, at word boundaries. Never invent a truncated form.
4. Require retained forms in at least six languages and at least three
   distinct spellings. Sort numerically by item and lexicographically by form.
   Write one UTF-8 line per item with LF endings.

This vocabulary covers a subset of the ten question languages. An absent
form can still occur in an ordinary search. It cannot gain an automatic
cross-language equivalence here.

## Why the compiler requires attested labels

An offline diagnostic checked whether embeddings alone could identify an
item from one translated label. Start with 7,454 items with primary labels
in six or more languages. There were 37,982 non-English primary labels
that belonged to one item, differed from its labels in all other languages
and had an English counterpart. The test queried each label and checked
the nearest item by cosine similarity.

| Encoder | English labels only | Average of primary label vectors excluding the query language |
| --- | ---: | ---: |
| [Multilingual E5 small](https://huggingface.co/intfloat/multilingual-e5-small) | 14,131 | 17,934 |
| [LaBSE](https://huggingface.co/sentence-transformers/LaBSE/tree/836121a0533e5664b21c7aacc5d22951f2b8b25b) | 18,806 | 20,529 |

Use the normalized mean of non-padding token states for E5 with the
`query: ` prefix on both sides. For LaBSE, use the first token, the
provided dense layer and tanh, then normalize. Normalize each item mean
before comparison. These counts describe nearest-label matching on
public data. Even the strongest combination missed 17,453 labels.
No model-generated aliases were included.

## Reproducing the inputs

Use the [Wikidata Query Service](https://query.wikidata.org/) or a local
snapshot. The live graph changes. For the recorded build, take the union
of three `SELECT DISTINCT` queries. Run this first query as written,
then add one `/wdt:P279` edge after the parenthesized path, then two
edges. Raise the minimum sitelinks to 10 in the third query only.

```sparql
SELECT DISTINCT ?item WHERE {
  VALUES ?kind {
    wd:Q746549 wd:Q2095 wd:Q40050 wd:Q34379 wd:Q11460 wd:Q349
    wd:Q11422 wd:Q1364 wd:Q11004 wd:Q25403900 wd:Q39546 wd:Q1778821
  }
  ?item (wdt:P31|wdt:P279) ?kind.
  ?item wikibase:sitelinks ?n.
  FILTER(?n >= 5)
}
```

The three queries returned 4,497, 9,012 and 7,811 items, with 14,959
distinct IDs in the union. Sort the union by the numeric part of the
ID. Use batches of about 190 IDs in the `VALUES` clauses below.
Replace the example IDs with each complete batch. Save results as
SPARQL JSON in a fresh private directory outside Git.

For `public-main-*.json` use the first query. For `public-list-*.json`
use the same query replacing `rdfs:label` with `(rdfs:label|skos:altLabel)`.

```sparql
SELECT ?item ?word WHERE {
  VALUES ?item { wd:Q718 wd:Q7291 }
  ?item rdfs:label ?word.
  FILTER(lang(?word) IN ("en","es","fr","de","pt","ja","zh","zh-hans","zh-hant","ko","ms","th"))
}
```

For `public-wiki-*.json` use article titles stored as sitelinks in Wikidata.

```sparql
SELECT ?item ?word ?lang WHERE {
  VALUES ?item { wd:Q718 wd:Q7291 }
  ?page schema:about ?item; schema:name ?word;
        schema:inLanguage ?lang; schema:isPartOf ?site.
  FILTER(REGEX(STR(?site), "^https://(en|es|fr|de|pt|ja|zh|ko|ms|th)[.]wikipedia[.]org/"))
  FILTER(?lang IN ("en","es","fr","de","pt","ja","zh","zh-hans","zh-hant","ko","ms","th"))
}
```

## Verify and rebuild

Use Python 3.13 from the repository root. Set `SCRATCH` to the private
input directory. The compiler refuses to overwrite the output.

```sh
python experiments/multilingual-recall/build_topic_labels.py "$SCRATCH" "$SCRATCH/topics.tsv"
```

The compiler checks the three input hashes before accepting the snapshot.
The hashes cover 93,289 primary, 169,247 label-or-alias and 73,803 article
triples. Triple order, repeated results and page boundaries do not affect
the hash. No raw snapshots are distributed. For a new public snapshot
use `--refresh` with a fresh output, check coverage, inspect changed
meanings and rerun the paired searches before updating any hashes.

The recorded output is 767,469 bytes with SHA-256
`9a857f40574a0fcb39ec05ca0b6a79e7f1c060dd4f55a957edea5dca1ab2864c`.
Recompiling the saved inputs reproduced those bytes exactly.
