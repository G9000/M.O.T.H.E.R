# Local semantic search

M.O.T.H.E.R retrieves selected context; harnesses choose what to remember, interpret results and perform final ranking. Canonical graph/v1 records and immutable receipts live in redb. Optional local vector caches are disposable redb data. Pending proposals never enter canonical recall or indexes. No AnimaOS runtime, remote model provider or automatic transcript ingestion is required.

## Supported surfaces and model availability

V1 MCP `mother_search_context` accepts `hybrid` (default), `semantic` and `literal` modes. `mother_get_context` remains the context/navigation operation. Graph queries expose separate lexical/vector component scores and coverage for the consuming harness to combine; they do not use v1 hybrid ranking.

The current executable has no `model install` or general owner `search` command. It can load already installed, verified pinned local Candle assets. Startup, search and graph preparation never download a model. There is no built-in installation workflow in this release; absent or invalid assets produce an explicit literal fallback instead of a hidden download or provider call.

`MOTHER_MODEL_DIR` selects an absolute model directory. Existing verified all-MiniLM-L6-v2 assets can remain usable; the loader checks the pinned files/profile rather than trusting arbitrary model content. Model absence, corruption or an invalid path setting leaves ordinary context reads/writes and literal search available. The English model's relevance and multilingual quality require their own evaluation.

The native v1 search process defaults to MiniLM. To try multilingual E5 small,
set `MOTHER_SEARCH_PROFILE=multilingual-e5-small` and point `MOTHER_MODEL_DIR`
at an absolute directory containing the pinned E5 assets **in the owner process**
before it starts. For direct stdio, set both on that process. Unset the profile
or choose `minilm` and restore the MiniLM directory to return to the default.
Unknown profile names and unavailable assets fall back to literal search.
Clients cannot select a model with an MCP argument. Search never downloads one.
Use the [synthetic evaluator](memory-evaluation.md#comparing-the-two-pinned-local-profiles)
to compare both profiles before opting in. E5 remains experimental.
E5 uses the pinned tokenizer with different query and passage prefixes.
Passage offsets still describe the original text. Cursors, vector keys,
storage accounting and failed-index retries distinguish profiles, even
when dimensions and coverage match. The default process and graph
preparation continue to use MiniLM.

Selected graph preparation remains an explicit owner command:

```powershell
mother garden index --config "C:\private-data\mother\graph.native.json" --objects "C:\private-data\mother\selected-objects.json"
```

The objects file is a bounded JSON array of typed `{kind,id}` references. Stop the owner service first: this command opens the database directly and requires a direct `garden_redb` credential, not a service config. It checks the selected objects' current graph authority and never downloads assets. Restart the service afterward. See [graph query semantics](garden-queries.md), [native compatibility](garden-compatibility.md#optional-local-search) and [service operation](garden-service.md).

## Results and freshness

Literal search ranks by shared words. A question is split into pieces: words in scripts with spaces (common function words of English, Spanish, French, German and Portuguese dropped, single ASCII letters ignored), two-character groups in Chinese and Japanese (cut at Hiragana and a few common function characters), and three-character groups in Thai, Lao, Myanmar and Khmer. A record qualifies when it contains the whole question as a phrase (ignoring case), matches a registered project name, or matches at least two separate pieces of the question. Neighbouring character groups of one Chinese, Japanese or Thai word that also run on unbroken in the record count as one piece, so a long name alone does not qualify a record. A one-piece question needs that piece; a question that is entirely one such run qualifies a record holding all of it. Records are then ordered:

1. Records containing the whole question as a phrase.
2. Records matching more of the question's pieces.
3. BM25 score (`bm25-v6`, title words count twice), computed only over records the caller can read.
4. Newest update, then record ID.

In `mother_search_context`, explicit literal mode retains substring lookup for compatibility. For example, `art` finds `start`. Hybrid mode checks word boundaries even when the model is unavailable. It keeps a substring-only hit as a `fragment_only` lead and gives it no word score in rank fusion. A match on a regular ending such as `ticket` in `tickets` gets the more specific `word_form` reason. `mother_query` requires whole phrases and skips substring-only hits. Chinese, Japanese and Thai phrases can still occur within a longer run. Standalone codes follow the separate identifier policy below.

For recognized `mother.selected-conversation.v1` records, word search uses the speakers' names, original words, summary, human explanation, event date and non-generated source label. This keeps JSON keys, adapter explanations and capture timestamps out of word matches. The same rule applies to context queries, Garden search and moment clues. Unrecognized content remains searchable as plain text. Full reads, content hashes and semantic passage offsets still use the original record. A semantic candidate may still reflect the serialized envelope.

Search keeps each record's words in memory, together with the record's text, its lowercased text for the phrase test and its digest; nothing is written to disk. An entry is reused only while the record's revision is unchanged and its stored text is byte-equal to the current text, so a stale entry cannot be used. `mother_get_context` with a `query` uses the same entries when it runs through the owner service. The cache is limited to an estimated 256 MiB, twice the vector cache's budget, because each entry holds two copies of the text. It is dropped all at once when the next record would pass the limit. Ten thousand English records of about 2,000 characters fit without eviction, but far fewer Chinese or Japanese ones, because every pair of characters is a separate word. Records past the budget are still searched, just without the saved words. Word statistics are counted on every search, only for the question's words, from the caller's records alone. The first search after a start reads every record's words: about 1.5 seconds at 10,000 records of 2,000 characters. Later searches at that size take under 250 ms at p95. See [term cache and long-record latency](memory-evaluation.md#term-cache-and-long-record-latency-9-december-2026).

With an available model, hybrid preserves the literal order of whole-phrase matches at the front. It ranks the other candidates by [reciprocal rank fusion](https://research.google/pubs/reciprocal-rank-fusion-outperforms-condorcet-and-individual-rank-learning-methods/). The local weighting is `2 / (60 + word rank) + 1 / (60 + meaning rank)`. Ranks start at one across the full lists before paging. An absent candidate contributes zero for that list. Equal similarity scores share a rank. The word ordering breaks ties. We chose the extra word weight after equal weights demoted correct results in two multilingual development questions.

Hybrid treats a single string of ASCII letters or digits separated by hyphens or underscores as a code lookup. It requires a qualifying literal match and, with a model, reports `search.identifierRequiresText`. Whole tokens come first. For example, a search for `DOC-8` can still turn up `DOC-80` as a lead, but only a complete `DOC-8` can supply evidence. This rule also applies to codes containing both letters and digits in natural questions. It ignores case and preserves internal separators. Use a full question for a paraphrase of a standalone hyphenated word. Literal mode never invokes a model.

With a usable index, semantic mode ordinarily ranks by similarity at a 0.35 cosine floor. For a standalone code MiniLM first returns eligible whole-token matches in descending update order, then alternatives scoring at least 0.50 in similarity order. The stricter alternative floor limits weak matches when a code carries little context. Both thresholds are heuristics. Even exact codes need a qualifying vector. See `search.identifierPolicy`, `search.stages` and `recallReason.exactIdentifier`. Restart a stale cursor after a policy change.

When explicitly testing E5, a standalone ASCII code with hyphens or
underscores requires a case-insensitive whole-token match in semantic mode.
`search.identifierPolicy.exactOnly` records that decision. E5 assigned high
scores to unrelated codes in development. Its general semantic scores are
also uncalibrated. Questions containing a code and other words continue
to use ordinary semantic search.

Read `search.stages` for the active methods and `search.fusion` for hybrid weights. A meaning-only search reports null `lexicalRanking` and `minimumMatchedUnits`. Each hit's `recallReason.lexical` can identify a phrase, project name, query words or related terms. It is null for a meaning-only match. When the only matched words are an adjacent sequence capitalized in the question or the source, `recallReason.possibleNameOnly` warns that another detail needs verification. Capitalization can mislead in either direction.

### Conversational questions

The hybrid path in both `mother_search_context` and `mother_query` can recognize
questions such as “What did we decide about recordings for Orchid?” If the owner
registered Orchid as an earlier name for Moon Gate, a record headed “Moon Gate”
that describes the recording decision can surface even without a model.
The extra project expansion applies to one unambiguous registered project with
up to 32 names for non-shared readers. Personal names must match complete words.

This optional English pass recognizes common question openings, some word
forms, dotted initials, a small set of phrases and single-word alternatives
in the [existing glossary](../src/search/concepts.tsv). A match needs the topics
in the question and any recognized subject. Where the subject is absent from
the title, the pass checks the name and topics together in a clause.
The normalized terms appear under `recallReason.lexical.relatedTerms`. The extra
pass covers up to eight distinct topics and short records of up to 4,096 UTF-8
bytes after lowercasing. Longer records and selected conversations retain
their usual word and passage searches.

For a checkpoint, the same check can match the title and **one** completed
item at a time, with an additional 8,192-byte scan budget. A zero-based
`recallReason.lexical.completedIndex` points into `completed` on the current
full record. Open questions and planned next steps do not qualify. The excerpt
and any embedding offsets keep their original sources. Existing permissions,
kind and area selections still apply. To ask about handoffs in `mother_query`,
select `kind: "checkpoint"` explicitly.

The [multilingual handoff search and passage reader](multilingual-handoffs.md)
also check project names embedded in other scripts and the words in each
completed step. A working match can show a short `passage` alongside the
summary. `working_context` and `completed_terms` are leads. The optional
reader can recommend a source with the original field and UTF-8 byte range.
It requires a separate local opt-in. MiniLM remains the default encoder.

Hybrid questions keep whole phrases first, followed by complete topic matches
supported by statements. When the topics come only from a question marked
with `?`, `？` or `؟`, the result remains a lead. For example, “Did we choose local
backups?” cannot establish a decision. “We chose local backups” in the same
record or a completed checkpoint step can supply that evidence.
For questions, Garden checks the first 20 candidates. If all are leads
and no reader is active, it checks up to 20 more. It preserves exact
phrases and puts supported results ahead of leads. For short memories
about the same name, a single sentence covering the shared terms and
at least two additional details can move an answer higher. This step
changes order only. The ranking pass applies to questions ending in
`?`, `？` or `؟` as well as recognized English openings. It runs before
pagination, date order and period comparison.
`search.questionRanking` reports how many candidates it checked. Changing the
relevant project aliases or the ranking policy invalidates old cursors.

### Answer evidence on a hybrid page

Every request for hybrid search, including a fallback to literal retrieval, returns the original ranked `records` and a narrower `search.answerEvidence.ids` list in the same order. Resolve each listed ID with `mother_get_record` and verify the detail against its current revision. The check uses local text clues. It cannot establish truth, identity or entailment.

**A listed ID may not contain the answer.** Most are listed because they share words with the question. On [144 separately written questions](benchmarks/evidence-signals.md), 69 of 132 listed sources were wrong, and 36 of 48 questions with no recorded answer still had one. Read the full record. If it does not state the requested detail, say it is not recorded.

An empty list carries `abstainedAt` equal to `retrieval` for an empty page or `evidence_check` when every hit is a lead. Otherwise the field is null. Pagination and MCP byte limits apply to both lists. A later page can still have evidence. Explicit literal and semantic requests return ordinary search results without the extra check.

| `records[].leadOnly` | Why the source needs a follow-up |
| --- | --- |
| `meaning_only` | Similarity alone can be high for an unrelated fact. |
| `word_form` | A different spelling supplied a missing word, such as `tickets` for `ticket`. Open the original to check the detail. |
| `name_only` | Only a possible name matched in a longer question. |
| `missing_name` | A likely name was missing or only a fragment of a capitalized pair or a leading katakana possessive matched. |
| `missing_time` | A timing question matched the subject without a recognized time clue. Save times, recognized source credits and time zone labels alone cannot date the event. |
| `missing_attribute` | A shared topic lacked the requested property, place, count, date, time of day or action in a supporting clause. |
| `missing_identifier` | A code was missing or matched only part of a token. |
| `missing_topic` | A subject matched without an important topic, or the detail belonged to a separate statement. |
| `question_only` | The content repeats the question or the topic match depends on a question. A later statement or completed step can supply the answer. |
| `fragment_only` | The query matched inside a longer word, the matching words belong to separate statements or the character match is incomplete. |
| `multiple_accounts` | Several visible accounts give the requested detail. Compare them, even if only one fits on the page. |
| `uncertain_account` | The account qualifies, questions or revises the detail. |
| `inferred_account` | An assistant inferred the detail. Look for a firsthand account or an original source. |
| `unverified_speaker` | A first-person statement comes from a source whose speaker may be someone else. |
| `translated_terms` | The story has two matching clues. Check the original for the person and detail. |

### Questions in another language

Hybrid search checks short questions about names, places, dates, times,
opening and closing hours, weekdays and some everyday activities. This
works with either local encoder and when no encoder is available. For
example, “Siapa nama anjing milik Yurika?” can find “ユリカの犬の名前はモモ。”
under the heading “ユリカの犬”. “What’s my dog’s name?” can find
“Mi perro se llama Chispa.” under “Mi perro” when its basis is
`owner_statement`. Quoted sources can use “my” for someone else.

Garden can also match some translated questions about a named person's
activities. For example, “Where does Rina sell soap?” can match “Rina
vende jabón en el mercado.” The same sentence must identify the actor,
action, subject and requested detail. A question about a route number
can require a matching direction and time of day. A translated topic
alone remains a lead. See the [cross-language comparison](benchmarks/translated-events.md)
for coverage and limitations.

The [compact reader experiment](benchmarks/compact-reader.md) checks
the first five results after ranking. It can cite a sentence with an
answer span or leave the lead unverified. It runs only through an
explicit `NativeSearch::with_compact_reader` call or an evaluation flag.
No additional model is required for default MiniLM search.

The optional [citation audit](benchmarks/citation-audit.md) checks ordinary
citations after hybrid ranking. Enable it in Rust with
`NativeSearch::new(model_dir).with_citation_audit()`. It uses the existing
question and visible memories. Where the audit runs,
`search.citationPolicy` is `citation-audit-v1`. An entry can remain in
the same position with a `leadOnly` reason of `missing_attribute`,
`missing_time`, `participant_mismatch` or `less_specific`. For example,
a record that says Maya lent Leo a stand reverses the roles in a
question about what Maya borrowed from Leo. The audit can remove IDs
from `search.answerEvidence.ids`. It cannot add an ID or recover a
missing search result. Use the same policy when following a cursor.

For simple loans and transfers, Garden checks the item and who gave
or received it. “Luis borrowed the bike from Ana” can answer “Who lent
the bike to Luis?” Sending an item alone cannot confirm receipt. For
travel questions in English and Spanish, one statement needs to give
the person, travel mode and destination. A conflicting weekday or day
part can rule out a short memory. A clock reading cannot supply a price.

For a short question about a journey, a time or an amount,
`recallReason.caution` can flag a possible mismatch in a suggested
source. These hints leave the ranking, evidence IDs and lead reasons
unchanged. They apply to short, plain-text accounts and can miss unusual
phrasing. Open the original to check.

| Hint | What to check |
| --- | --- |
| `different_direction` | Does the account give the other direction or a departure instead of an arrival? |
| `missing_time` | Does the account describe a different time of day? |
| `missing_amount` | Does the account give a price or amount for the requested item? |

For some questions about a colour or a payment, Garden checks that the
person, item and answer appear together in the original statement.
For example, if Ana chose a bicycle and Tom paid €30 for a helmet, the
amount alone cannot establish what Ana paid for the bicycle. A short
note can also lose support when a duration or a winner belongs to a
different event. A rejected match can still appear as a lead.
The [passage comparison](benchmarks/passage-verification.md) describes
which questions these local checks cover and where they still fail.

Garden normally checks the subject in both the heading and the statement.
For a journal entry with a general title, a single sentence can establish
a pet's name, a location, an event schedule or an activity. It must give
the participant's exact name, the topic and the answer together. A different
spelling still needs a matching heading. The [topic vocabulary](benchmarks/topic-labels.md)
helps compare whole lesson subjects and products across languages.

“How far does Nils run?” can use “Nils jogs 10 km every morning.”
The same sentence also answers how often he runs. His speed and the
duration of each run remain unknown. A question about a usual order
requires a habit. A single purchase leaves that question open. The
preference checks recognize a limited set of foods, drinks and colours.
For other values, ordinary search checks can still apply.

“When is Jayla's conference?” can use “Jayla tiene una conferencia el
5 de agosto.” If a sentence gives both a calendar date and a clock
time, Garden checks both values before citing the original sentence.

“Where does Sofia teach guitar?” can use “Sofia enseña guitarra en la
escuela.” A lesson Sofia attends leaves the teaching question unanswered.
If the question specifies who she teaches or what she helps them make,
those details must also match.

“When is Vera's move?” can use “Vera se muda a León. La mudanza será el
14 de julio.” under “Mudanza de Vera”. The first sentence identifies the
participant and event. The next one repeats the event and supplies the
date. Garden quotes both. A question specifically asking for a date
requires a calendar date. A clock time alone cannot supply one. A missing
year stays unspecified. Ambiguous numeric dates such as `3/4/2028` are
left for review.

For an opening or closing time, Garden also checks the business type,
seller and product when the question names them. The schedule must
describe that business. A market's own opening time cannot establish
when an individual stand opens. Spoken hours remain as written.

“What date was Lin's meeting moved to?” requires a replacement date.
A cancellation can accompany it if the original and replacement calendar
days are different. An ordinary meeting date alone cannot establish that
it changed. For a storage question such as “Where does Leslie keep the
camera?”, the same statement must identify the person, the item, the
action and the place. A first-person answer requires an owner statement.

For a question about an event time and a bus or train, check both
citations. The departure time cannot stand in for the event time. If the
route names a venue instead of the event, Garden requires that venue
in the event account. Competing routes stay open for review. Each
accepted passage keeps its own record ID and original byte offsets.

Some questions about finished work and expenses search longer journals.
The selected material or paint colour must belong to the requested part
of the project. An approved repair charge must include the requested unit
and the amount together. A total estimate cannot answer a question about
what each household owes. The checks cover a limited set of decisions
and phrases. They can miss indirect wording and uncertain follow-ups.

A later correction, cancellation or unresolved reference to the same
time or place can keep a claim out of the evidence list. An independently
related passage may still appear as a lead marked `uncertain_account`.
These checks recognize common phrasings and can miss indirect speech,
regional expressions and implied corrections. A harmless reference back
to a date can also trigger review.

The result cites the original passage with an inclusive `startByte` and
exclusive `endByte` in the current revision's UTF-8 content. If the
supporting text extends beyond the excerpt, a separate `passage` can
show the original words. Its text is limited to the smaller of
`previewMaxChars` and 400 UTF-16 units. A zero preview omits it.
When `passage.truncated` is true the offsets still describe the full
span. Read that revision before quoting it.

For a recurring activity, check the participant's role. “Which day does
Inés take dance lessons?” can use “Inés aprende danza cada viernes.”
under “La clase de danza de Inés”. A sentence about Inés teaching the
class or considering it leaves the student's schedule open. A group
performing on a Friday also leaves its rehearsal day open. The day and
the asserted activity must occur together. A later cancellation can
invalidate an earlier statement.

`recallReason.lexical.nameMatch` explains how two spellings were linked.
`transcription`, `character_variant`, `hanja_reading` and `heading_alias`
use a transcription, a character variant, a Hanja reading or an explicit
alias. `learned_reading` and `shared_reading` use [local character
frequencies](benchmarks/character-readings.md). The latter compares two
non-Latin scripts through a shared Latin spelling. `double_consonant`
marks a cross-script reading that passed after reducing a single doubled
consonant between vowels in the Latin name. Two different Latin spellings
cannot match through this rule. `matching_title`
retains a family or professional title. `heading_component` marks a
first name in an event question when the heading and account give the
same longer name. A shorter heading can also supply a boundary when
the statement gives the full participant. Names can have
several readings and different people can share a spelling. Check the
identity in the original. When the question leaves several supporting
accounts, each is a lead even if only one fits on the current page.

### Checking the parts of a question

For two explicit questions such as “What is Emilia's dog called and
where is Arun's bicycle?”, Garden checks each named property separately.
If two records disagree about the dog, the bicycle location can still
be cited. When one record supports both answers, `multiple_properties`
marks the span covering both statements. Check each part of the question
against the returned evidence. A single citation may answer only one part.

Some other combinations can receive labels **after** the existing
search and evidence checks. For example, ask “What colour is Inés's
umbrella and how much did Émile pay for the bicycle?” The labels can
also identify a name, location, transfer or trip. They do not promote a
lead, add sources or remove competing suggestions.

A part needs a direct statement in one eligible account. If two accounts
give a price, neither gets the new price label. The colour can still have
one. Give the person and item in each part. In “What colour is my bike
and how much did I pay for it?”, the first part supplies the item. A
first-person colour, payment or storage label requires an owner
statement. A single Han character in a possessive name needs an exact
match. The check skips structured captures, source credits and Details.
It considers titles and questions up to 512 UTF-8 bytes, plain-text
memories up to 32 KiB and sentences up to 2,048 bytes. Some properties
require a shorter account.

When a source matches one part, `recallReason.corroboration.questionPart`
is 1 or 2 in question order. When one record matches both,
`kind: "multiple_properties"` marks the span covering both statements.
For distinct spans, `parts` gives each part's number and byte offsets
in question order. The second answer can appear first in the original.
Use those individual ranges to avoid quoting unrelated text between them.
The card can include `passages` for the ranges outside the excerpt.
Together they share the same additional allowance as one `passage`,
at most 400 UTF-16 units and never more than `previewMaxChars`. With
a zero preview the coordinates remain available without the text.

### Checking values and longer accounts

For some questions about price, count or clock time, Garden also checks
whether a short narrative contains a plausible value. A note that someone
bought a ticket can help locate the story while leaving the price open.
Source credits and the Details section cannot supply the value. A number
elsewhere in the story can still cause a false match, and unusual ways of
expressing a quantity can be missed.

This extra search considers only current, eligible memories. It checks up
to 512 UTF-8 bytes each for the question and heading. The plain-text
account must fit in 2,048 bytes for ordinary claims. In journals of up
to 32 KiB, search can verify the decisions described above and look for
an explicit statement naming a participant, a known subject and a detail.
It checks the full narrative for competing statements or retractions.
An owner statement or
sourced account can supply a passage. The comparison runs after access
and query filters, before pagination. It never picks a winner by save
date. Other searches can still find longer accounts.

When the direct check finds no source, search can also suggest a passage
to inspect in a plain-text memory of up to 4,096 bytes. A query such as
“bicycle museum” can find “Fuimos al museo en bicicleta.” A question
about how someone got to the museum can find that story too. The
destination matches, and a bicycle is a means of transport. Both clues
must occur in one sentence, outside source credits and the final Details
section. A single phrase such as “book club” counts once.

A complete capitalized name written the same way in both languages can
also pair with a translated topic. For example, “What happened with Inés
and the camera?” can find “Inés arregló la cámara.” The result reports
`["camera", "shared_name"]` in `recallReason.lexical.translatedTerms`.
Other matches list two concepts or a concept and a category. This match
alone cannot select evidence. An independent check can still support an
existing semantic match.

The [additional search terms](../src/search/lead_terms.tsv) cover objects
such as tickets, clothes and equipment. They can help locate a candidate.
For short records, a transcribed name next to a translated topic is a
lead with an unverified identity. For journals over 4,096 bytes and up to
32 KiB, the full name must appear as written in the question, in the same
sentence as the topic. Search skips sentences over 4,096 bytes on this
path. Restart older hybrid search cursors after upgrading.

The vocabulary covers common terms in English, Spanish, French, German,
Portuguese, Japanese, Chinese, Korean, Malay and Thai. Grammar coverage
varies by language. Code lookups, literal searches and explicit semantic
searches keep their existing behavior. No network translation, rewritten
accounts or new index is required. See the
[journal comparison](benchmarks/narrative-recall.md) and the
[earlier name comparison](benchmarks/cross-script-recall.md) for measured limits.

In a story's final `## Details` block, the `When` field may supply a time
clue. A date in the `Source` field or a UTC offset in `Time zone` cannot.
The same distinction applies to recognizable older leading source credits.

The experimental E5 configuration reports `search.evidencePolicy` as
`multilingual-v3`. It checks some direct property and timing questions in
the same clause, and limits when one sentence can carry a subject into
the next. The direct checks above run across all hybrid profiles.
If a cursor predates a policy change, restart the search.

For example, a potluck note that only names the host remains a lead when asked when it happened. A weekday in the note gives the reader a clue to verify. Time expressions in other languages, relative dates and ambiguous words can fool this check. Paraphrases and translations often stay in the leads list. Read promising leads and retry with the original wording before concluding that a fact is unknown.

For name-only and meaning-only leads the local check inspects up to 2,048 UTF-8 bytes of plain content. It can recognize a matching subject with a dated event, opening hours, a German deadline or shared Chinese details outside the subject. It skips structured capture envelopes. These language rules are deliberately limited and require no further model call. When a lead qualifies, `recallReason.corroboration` identifies the cue and a half-open UTF-8 byte range in that revision's `content`. Read the full record before quoting it. The name warning can remain visible because it describes the original word match.

When the winning embedding extends past the first 2,048 bytes of content,
the check uses up to 64 bytes for the original header and up to 1,984 bytes
around that match. It considers complete sentences overlapping the match,
keeps citation offsets relative to the original content, and skips a header
that cannot rule out structured metadata. A late named event needs an
explicit subject. Competing matching event sentences in the window keep
the result as a lead. Clipped sentences and indirect phrasing may still be
missed. This check cannot find a record missing from the candidate list
or resolve contradictions elsewhere in a long source.

Regular English endings also match, so “tickets” can find “ticket” and “moving” can find “moved”. This applies only to records the exact words would miss. They rank after every other word match, add nothing to hybrid rank fusion and never supply answer evidence, because “named” can resemble a question about a name while describing someone else. `queryWords` gives the spelling found in the record. Capitalized words after the first keep their spelling, irregular forms such as “went” are not covered, and other languages match exactly as before. `mother_get_context` and `mother_recall_memories` queries accept the same endings.

A record found only through a former project name (`{"projectName": ...}`) counts as matching no pieces, so in search it ranks after records that share words with the question. `mother_get_context` labels reasons in a different precedence, so the two tools can give one record different reasons: search reports phrase, then shared words, then project name; context reports phrase, then a different registered project name, then shared words.

### Limits of ordinary literal word matching

- Without a model, one shared word out of several returns nothing. "Kai's passport number" does not find a record that mentions Kai but no passport. The same now holds in Spanish, French, German and Portuguese, whose function words are dropped. The cost: a question that shares only one content word with its answer, plus function words, no longer finds it. "A que horas parte o barco para Tamarão?" does not find the ferry note that names Tamarão.
- Function words are dropped for English, Spanish, French, German and Portuguese only; in other languages they still count as pieces. Words that are also English words or common abbreviations stay searchable in every language (for example `die`, `war`, `son`, `car`, `sin`, `no`). `LA`, `UN`, `EST`, `DES` and `AM` are dropped as function words, so they no longer count as pieces.
- A long word in a spaceless script counts once when the record holds it unbroken: "森下健太の血液型は何型ですか？" no longer returns the violin records on the name 森下健太 alone. A Chinese or Japanese compound of four or more characters also counts once, the same as a name. Spans follow the question's character order, so the same characters split differently in the record count as separate pieces.
- Regular endings work in both directions. For example, `move` can find `moved` as a lead. The spelling rules can miss unusual forms or suggest unrelated words.
- In multi-piece queries, Korean words written in precomposed Hangul can match across common particles. A two-syllable name or noun can match the end of a longer name or compound. For example, `수진이 버스는` can find `박수진은 통근버스를`. The short and long forms of the same match count once. A standalone word keeps literal matching. Unrelated words can share an ending, so this heuristic still needs a second clue. See the [measured results](memory-evaluation.md#korean-word-matching-12-december-2026).
- In Japanese, a single shared kanji (for example `泊` in `泊まります`) counts as a matching piece.
- Full-width Latin letters are not folded to ASCII.
- Lowercasing is Unicode lowercasing, not full case folding. A Greek word with a final `Σ` inside a longer uppercase word, the dotted `İ`, and decomposed accents (NFD `é`) do not match their other forms.
- Literal word matching cannot translate a question. Hybrid search can recognize [some questions in another language](#questions-in-another-language) even without a model.
- Two words of one name in Latin script still pass the floor on their own: "Tomasz Wrenfield's passport number" finds Tomasz's bakery note. Counting capitalized neighbouring words once was measured and rejected, because it lost real answers that share only a name and one other word with the question (see [floor results](memory-evaluation.md#floor-results-9-december-2026)).

`mother_search_context` cursors use the word ranking version (`bm25-v6`) and, for hybrid mode, the evidence rules (`direct-properties-v9`). If an older cursor returns `CURSOR_STALE`, start the search again. `mother_get_context` cursors keep paging under the new matching rules.

With a model loaded, a question that has no answer in memory usually still returns its nearest records: in the [MiniLM evaluation](memory-evaluation.md#word-ranking-results-4-december-2026) hybrid search returned something for 12 of 12 no-evidence questions. Harnesses should read `recallReason` and never treat a returned record as evidence by itself.

Responses report requested/effective mode, whether semantics participated, fallback/partial reason, model/profile and coverage. `semanticUsed: false` must not be described as semantic retrieval. Omitted candidates, unindexed records, partial coverage and zero-token records are distinct outcomes. A prepared vector is not evidence of actual host recall.

The encoder sees `title + "\n" + content`, followed on checkpoints by each
`"\n" + completed[i]` in order. The embedding offsets reference this exact
input. Preview and citation offsets refer to the field named in `source`.
Use `completedIndex` for a single step. Fetch the current full record before
editing or acting. A vector score or excerpt can help locate a passage.

## Background indexing

The running owner service keeps the v1 semantic index current on its own, so coverage no longer depends on clients repeating searches. Earlier, each search embedded at most eight records or 32 passages. One long record could use the whole allowance, and each client kept a separate cache, so coverage crept up by one or two records per search.

- The indexer runs as one low-priority thread in `mother garden service`. It embeds one record at a time, newest first, and releases the model between records so searches can use it. When work is pending it pauses 100 ms between records. When idle it checks every 10 seconds, reading row headers only. An idle check writes nothing unless its recorded run time is at least 10 minutes old.
- The owner loads the model once at startup to verify it, then frees it and the vectors held in memory after five minutes without a search or new record. `model.state` then reads `not_loaded`. The next hybrid or semantic search loads the same verified files again. With background indexing off, the model stays loaded after its first use.
- Vectors live in one derived table shared by all clients, `garden_v1_vectors_v3`, keyed by embedding profile and record ID. Each row is binary: the record's revision and text digest, then each passage's byte span and little-endian `f32` values. Each vector is valid only for the exact revision and text digest it was computed from. A vector is published only if the record is unchanged when the write commits. Visibility is still decided per caller by the authorized snapshot; the cache never selects records. The first indexing pass, [`garden compact`](garden-service.md#memory-and-disk-use) and `--repair` delete the superseded `garden_v1_vectors_v1` and `garden_v1_vectors_v2` tables.
- The search service also keeps vectors it has read or written in memory, for the same revision and digest only. A later search reads a row from disk only for a record whose vectors memory lacks, so a damaged row affects only a search that reads it; that search falls back with `cache_unavailable`, and the indexer's prune removes the row. A search with nothing new to publish rechecks the snapshot in a read transaction and opens no write transaction. The memory and the table are each bounded by the profile's limits: 32,000 passages and `32,000 × (dimensions × 4 + 64)` bytes (about 51 MiB at 384 dimensions), with one record's row at most a sixty-fourth of that. Running totals are kept beside the indexing state, so publishing does not rescan every row. `mother_get_capabilities` reports `searchWriteTransactions` in `semanticIndex`.
- Each indexing pass prunes stale vectors in its own profile. A revision or retraction immediately makes the old vector ineligible for search. When several profiles share a store, the next pass for each profile clears its own obsolete rows. An explicit owner reset clears all profiles.
- Progress, retries and pagination are scoped to the embedding profile. A failed record is retried when it changes, or after six hours. Restricted readers see failure codes for accessible records only. Full diagnostics and storage totals are owner-only.
- With no verified local model installed, the indexer stays idle and literal search covers every authorized record. Mother never downloads a model or sends memory text anywhere. Set `MOTHER_SEMANTIC_INDEX=off` for the service to disable background indexing.

`mother_get_capabilities` reports `semanticIndex` for the caller's authorized records: eligible, indexed, partially indexed, unembeddable, pending and failed counts, progress, model and profile, model state, whether background indexing is running, and the last run, success and error. Searches still embed up to eight missing records inline when the background indexer hasn't reached them yet.

With the service stopped, the owner can inspect or repair the derived index directly:

```powershell
mother garden semantic-index --db "$env:LOCALAPPDATA\MOTHER\garden.redb"
mother garden semantic-index --db "$env:LOCALAPPDATA\MOTHER\garden.redb" --build
mother garden semantic-index --db "$env:LOCALAPPDATA\MOTHER\garden.redb" --repair
```

`--build` indexes every pending record now with the installed model. `--repair` discards all derived vectors and indexing state, including the older per-client cache, so the service rebuilds them. Canonical records are never modified.

The shared index is bounded by the number of recallable records, at most 32 passages each. Canonical native storage has no legacy 10,000-record lifetime cap; that does not promise bounded v1 snapshot-search latency at every scale.

Before publishing derived data or returning candidates, search rechecks the current canonical snapshot and grant. A changed workspace yields fresh literal fallback; revocation fails closed. Missing/busy models, corrupt caches and unavailable infrastructure report their fallback honestly. Cache capacity does not evict/re-index indefinitely. Writes and full restore do not depend on embeddings; backups exclude rebuildable vectors.

## Verification

Ordinary tests use synthetic records and offline synthetic or missing-model fixtures. Real-model acceptance requires separately supplied verified local assets and an explicit opt-in test; no model was installed merely by building or running ordinary checks. Follow the current test inventory and [qualification report](validation.md) for runnable checks. Historical SQLite model installer, CLI and sidecar instructions are retired.

Storage/protocol tests, synthetic encoder tests, real-model retrieval quality and actual host use are separate evidence. Process interruption does not establish physical power-loss behavior, and a successful selected indexing batch does not establish complete semantic coverage.
