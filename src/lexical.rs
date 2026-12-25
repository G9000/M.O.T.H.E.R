//! Word-level matching for memory search: terms, a qualification floor and BM25 scores.

use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hasher},
    sync::LazyLock,
};

/// Name of the ranking that produced a search score.
pub(crate) const RANKING: &str = "bm25-v5";
/// Units a query of two or more units must match for a record to qualify.
pub(crate) const MINIMUM_UNITS: usize = 2;
/// Neighbouring grams of one spaceless segment that run on in the record join one span.
const SPAN_GRAMS: bool = true;

const ENGLISH: &[&str] = &[
    "a", "an", "and", "are", "as", "at", "be", "by", "can", "did", "do", "does", "for", "from",
    "how", "i", "in", "is", "it", "its", "me", "my", "of", "on", "or", "our", "so", "that", "the",
    "their", "them", "then", "there", "these", "they", "this", "to", "was", "we", "were", "what",
    "when", "where", "which", "who", "why", "will", "with", "you", "your",
];
const SPANISH: &[&str] = &[
    "al", "cual", "cuál", "cuando", "cuándo", "como", "cómo", "de", "del", "donde", "dónde", "el",
    "ella", "ellas", "ellos", "en", "es", "esa", "ese", "esta", "está", "este", "fue", "la", "las",
    "le", "les", "lo", "los", "mi", "mis", "más", "nos", "o", "para", "pero", "por", "que", "qué",
    "quien", "quién", "se", "su", "sus", "tu", "un", "una", "unos", "unas", "y", "ya",
];
const FRENCH: &[&str] = &[
    "au", "ces", "cet", "cette", "dans", "de", "des", "du", "elle", "elles", "en", "est", "et",
    "il", "ils", "je", "la", "le", "les", "leur", "leurs", "mes", "nous", "où", "ou", "pourquoi",
    "quand", "que", "quel", "quelle", "quels", "quelles", "qui", "quoi", "ses", "sont", "sur",
    "tes", "tu", "un", "une", "vous",
];
const GERMAN: &[&str] = &[
    "am", "auf", "aus", "bei", "das", "dass", "der", "des", "du", "ein", "eine", "einem", "einen",
    "einer", "es", "für", "ich", "ihr", "im", "ist", "mein", "meine", "nach", "nicht", "oder",
    "sie", "sind", "und", "von", "vor", "was", "wann", "warum", "welche", "welcher", "wer", "wie",
    "wir", "wo", "zu", "zum", "zur", "über",
];
const PORTUGUESE: &[&str] = &[
    "ao", "aos", "as", "da", "das", "de", "do", "é", "ela", "elas", "ele", "eles", "em", "foi",
    "meu", "minha", "na", "nas", "não", "nos", "o", "para", "pela", "pelo", "por", "qual", "quais",
    "quando", "que", "quem", "são", "se", "seu", "sua", "seus", "suas", "um", "uma", "umas", "uns",
    "você",
];
/// Function words of every covered language; none of them is a piece.
static STOP_WORDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    [ENGLISH, SPANISH, FRENCH, GERMAN, PORTUGUESE]
        .concat()
        .into_iter()
        .collect()
});
/// Han characters that cut a query segment, like Hiragana does.
const WEAK_HAN: &str = "的了是在和与也都就而及或吗呢吧啊我你他她它们这那个之什么怎哪";
const TITLE_WEIGHT: usize = 2;
const K1: f32 = 1.2;
const B: f32 = 0.75;

/// True when lowercased `title + " " + content` contains the lowercased query.
pub(crate) fn contains_phrase(title: &str, content: &str, query: &str) -> bool {
    contains_lowered(&format!("{title} {content}").to_lowercase(), query)
}

/// True when already lowercased `title + " " + content` contains the lowercased query.
pub(crate) fn contains_lowered(lowered: &str, query: &str) -> bool {
    lowered.contains(&query.to_lowercase())
}

/// The terms of one record, with title terms counted twice, and its pairs of
/// consecutive word terms.
pub(crate) struct Document {
    counts: HashMap<String, usize>,
    length: usize,
    pairs: HashSet<u64>,
}

impl Document {
    /// Terms of a record's title and content.
    pub(crate) fn new(title: &str, content: &str) -> Self {
        let mut document = Self {
            counts: HashMap::new(),
            length: 0,
            pairs: HashSet::new(),
        };
        document.add(title, TITLE_WEIGHT);
        document.add(content, 1);
        document.counts.shrink_to_fit();
        document.pairs.shrink_to_fit();
        document
    }

    /// Estimated heap bytes held: the term table's slots and control bytes (a power of
    /// two at a 7/8 load) plus each term's own allocation (at least 16 bytes).
    pub(crate) fn heap_bytes(&self) -> usize {
        let slots = |capacity: usize| {
            if capacity == 0 {
                0
            } else {
                (capacity * 8 / 7).next_power_of_two()
            }
        };
        slots(self.counts.capacity()) * (std::mem::size_of::<(String, usize)>() + 1)
            + slots(self.pairs.capacity()) * (std::mem::size_of::<u64>() + 1)
            + self
                .counts
                .keys()
                .map(|term| term.capacity().max(16))
                .sum::<usize>()
    }

    fn add(&mut self, text: &str, weight: usize) {
        let mut previous: Option<String> = None;
        let mut previous_capital = false;
        for Run {
            kind,
            chars,
            capital,
        } in runs(text)
        {
            let word = (kind == Kind::Word).then(|| word_term(&chars)).flatten();
            if let Some(base) = word.as_deref().and_then(korean_base) {
                *self.counts.entry(korean_key(base)).or_default() += weight;
                if base.len() > HANGUL_PAIR_BYTES {
                    let ending = &base[base.len() - HANGUL_PAIR_BYTES..];
                    *self.counts.entry(korean_key(ending)).or_default() += weight;
                }
            }
            if let (Some(left), Some(right)) = (&previous, &word) {
                self.pairs.insert(pair(left, right, false));
                if previous_capital && capital {
                    self.pairs.insert(pair(left, right, true));
                }
            }
            previous_capital = capital;
            previous.clone_from(&word);
            let terms = match kind {
                Kind::Word => word.into_iter().collect(),
                Kind::Cjk => chars
                    .windows(2)
                    .map(|pair| pair.iter().collect())
                    .chain(chars.iter().filter(|c| is_han(**c)).map(|c| c.to_string()))
                    .collect(),
                Kind::Spaceless => grams(&chars, 3),
            };
            for term in terms {
                *self.counts.entry(term).or_default() += weight;
                self.length += weight;
            }
        }
    }

    fn contains(&self, term: &str) -> bool {
        self.counts.contains_key(term)
    }
}

/// A search query as words and spaceless segments, in query order.
pub(crate) struct Query {
    pieces: Vec<Piece>,
    terms: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Spelling {
    Exact,
    AnyForm,
}

/// A distinct word, or a segment of spaceless text with its overlapping grams.
struct Piece {
    grams: Vec<String>,
    /// Other regular spellings of an ordinary word. Names keep their own.
    forms: Vec<String>,
    /// Preserve the user's wording when matching on a derived key.
    surface: Option<String>,
    size: usize,
    possible: usize,
    /// For a word: its position among the query's runs, and whether it began
    /// with an uppercase letter.
    word: Option<(usize, bool)>,
}

impl Piece {
    fn word(word: String, run: usize, capital: bool) -> Self {
        Self {
            forms: if capital && run > 0 {
                Vec::new()
            } else {
                crate::word_forms::variants(&word)
            },
            grams: vec![word],
            surface: None,
            size: 1,
            possible: 1,
            word: Some((run, capital)),
        }
    }

    fn segment(chars: &[char], size: usize) -> Self {
        Self {
            grams: grams(chars, size),
            forms: Vec::new(),
            surface: None,
            size,
            possible: (chars.len() / size).max(1),
            word: None,
        }
    }
}

impl Query {
    /// Words and segments of a query text.
    pub(crate) fn new(text: &str) -> Self {
        let mut pieces = Vec::new();
        for (
            run,
            Run {
                kind,
                chars,
                capital,
            },
        ) in runs(text).into_iter().enumerate()
        {
            match kind {
                Kind::Word => {
                    if let Some(word) = word_term(&chars) {
                        add_new(&mut pieces, Piece::word(word, run, capital));
                    }
                }
                Kind::Cjk => {
                    let segments = chars
                        .split(|c| particle(*c))
                        .filter(|segment| !segment.is_empty());
                    for segment in segments {
                        add_new(&mut pieces, Piece::segment(segment, 2));
                    }
                }
                Kind::Spaceless => add_new(&mut pieces, Piece::segment(&chars, 3)),
            }
        }
        if pieces.len() > 1 {
            for piece in &mut pieces {
                if piece.word.is_some()
                    && let Some(base) = korean_base(&piece.grams[0])
                {
                    let key = korean_key(base);
                    piece.surface = Some(std::mem::replace(&mut piece.grams[0], key));
                }
            }
        }
        let mut terms: Vec<String> = Vec::new();
        for gram in pieces.iter().flat_map(|piece| &piece.grams) {
            if !terms.contains(gram) {
                terms.push(gram.clone());
            }
        }
        Self { pieces, terms }
    }

    /// How a document spells a term. The query's own spelling comes first.
    fn spelled<'a>(
        &'a self,
        document: &Document,
        term: &'a str,
        spelling: Spelling,
    ) -> Option<&'a str> {
        if document.contains(term) {
            return Some(term);
        }
        if spelling == Spelling::Exact {
            return None;
        }
        self.pieces
            .iter()
            .find(|p| !p.forms.is_empty() && p.grams[0] == term)?
            .forms
            .iter()
            .find(|form| document.contains(form))
            .map(String::as_str)
    }

    /// The most units any document could match.
    pub(crate) fn units(&self) -> usize {
        self.pieces.iter().map(|piece| piece.possible).sum()
    }

    /// A shorter given name and the full name can hit the same word.
    /// Credit only the longer match for both qualification and ranking.
    fn redundant_ending(&self, document: &Document, term: &str) -> bool {
        term.strip_prefix('\0').is_some_and(|base| {
            base.len() == HANGUL_PAIR_BYTES
                && self.terms.iter().any(|other| {
                    other.starts_with('\0')
                        && other.len() > term.len()
                        && other.ends_with(base)
                        && document.contains(other)
                })
        })
    }
}

const HANGUL_PAIR_BYTES: usize = "한글".len();

fn korean_key(base: &str) -> String {
    format!("\0{base}")
}

/// Strip one common particle only when at least two syllables remain.
fn korean_base(word: &str) -> Option<&str> {
    if word.len() < HANGUL_PAIR_BYTES || !word.chars().all(|c| matches!(c, '가'..='힣')) {
        return None;
    }
    let base = [
        "에서", "으로", "은", "는", "이", "가", "을", "를", "의", "에",
    ]
    .iter()
    .find_map(|suffix| {
        word.strip_suffix(suffix)
            .filter(|s| s.len() >= HANGUL_PAIR_BYTES)
    });
    Some(base.unwrap_or(word))
}

/// Adds a piece unless the query already has the same one.
fn add_new(pieces: &mut Vec<Piece>, piece: Piece) {
    if !pieces.iter().any(|existing| existing.grams == piece.grams) {
        pieces.push(piece);
    }
}

/// A qualifying record's score and the query terms it matched.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Match {
    pub score: f32,
    pub words: Vec<String>,
    pub possible_name_only: bool,
    pub missing_name: bool,
}

/// Collection figures that BM25 needs, taken from the records being ranked.
pub(crate) struct Statistics {
    documents: usize,
    average_length: f32,
    frequency: HashMap<String, usize>,
}

impl Statistics {
    /// Figures for the given records; document frequency only for the query's terms.
    pub(crate) fn new<'a>(
        documents: impl IntoIterator<Item = &'a Document>,
        query: &Query,
    ) -> Self {
        let mut count = 0;
        let mut length = 0;
        let mut frequency: HashMap<String, usize> =
            query.terms.iter().map(|term| (term.clone(), 0)).collect();
        for document in documents {
            count += 1;
            length += document.length;
            for (term, df) in frequency.iter_mut() {
                if document.contains(term) {
                    *df += 1;
                }
            }
        }
        let average_length = if count == 0 {
            0.0
        } else {
            length as f32 / count as f32
        };
        Self {
            documents: count,
            average_length,
            frequency,
        }
    }

    /// `None` when the document does not reach the floor.
    pub(crate) fn score(&self, document: &Document, query: &Query) -> Option<Match> {
        self.score_as(document, query, Spelling::Exact)
    }

    /// For a record that `score` rejects. Counts other regular forms of a word.
    /// Such a match is a lead. "Named" can resemble a question about a name
    /// while describing somebody else, so it never counts as evidence.
    pub(crate) fn score_forms(&self, document: &Document, query: &Query) -> Option<Match> {
        if query.pieces.iter().all(|p| p.forms.is_empty()) {
            return None;
        }
        self.score_as(document, query, Spelling::AnyForm)
    }

    fn score_as(&self, document: &Document, query: &Query, spelling: Spelling) -> Option<Match> {
        let (words, possible_name_only) = matched_terms(document, query, spelling)?;
        let relative_length = if self.average_length > 0.0 {
            document.length as f32 / self.average_length
        } else {
            1.0
        };
        let documents = self.documents as f32;
        let score = query
            .terms
            .iter()
            .filter_map(|term| {
                let tf = *document
                    .counts
                    .get(query.spelled(document, term, spelling)?)? as f32;
                if query.redundant_ending(document, term) {
                    return None;
                }
                let df = self.frequency.get(term).copied().unwrap_or(0) as f32;
                let idf = ((documents - df + 0.5) / (df + 0.5)).ln_1p();
                Some(idf * tf * (K1 + 1.0) / (tf + K1 * (1.0 - B + B * relative_length)))
            })
            .sum();
        let mut names = query
            .pieces
            .iter()
            .filter(|piece| matches!(piece.word, Some((run, true)) if run > 0));
        let missing_name = names.next().is_some_and(|first| {
            if document.contains(&first.grams[0]) {
                return false;
            }
            let adjacent = names.clone().next().is_some_and(|next| {
                matches!((first.word, next.word), (Some((i, _)), Some((j, _))) if j == i + 1)
            });
            adjacent || !names.any(|piece| document.contains(&piece.grams[0]))
        });
        Some(Match {
            score,
            words,
            possible_name_only,
            missing_name,
        })
    }
}

/// The floor alone, with no statistics: the matched query terms, or `None`.
///
/// Adjacent character groups that are contiguous in the record form one span. A
/// record qualifies when one span covers every unit of the query, or when it has
/// at least two spans (one, for a one-unit query).
pub(crate) fn qualifies(document: &Document, query: &Query) -> Option<Vec<String>> {
    matched_terms(document, query, Spelling::Exact).map(|(words, _)| words)
}

/// `qualifies`, then the same floor with other regular forms of a word.
pub(crate) fn qualifies_any_form(document: &Document, query: &Query) -> Option<Vec<String>> {
    qualifies(document, query)
        .or_else(|| matched_terms(document, query, Spelling::AnyForm).map(|(words, _)| words))
}

fn matched_terms(
    document: &Document,
    query: &Query,
    spelling: Spelling,
) -> Option<(Vec<String>, bool)> {
    let possible = query.units();
    let mut words: Vec<String> = Vec::new();
    let mut units: Vec<(usize, usize)> = Vec::new();
    for (piece_index, piece) in query.pieces.iter().enumerate() {
        let mut next_free = 0;
        for (index, gram) in piece.grams.iter().enumerate() {
            if index >= next_free
                && let Some(spelled) = query.spelled(document, gram, spelling)
                && !words.iter().any(|w| w == spelled)
                && !query.redundant_ending(document, gram)
            {
                next_free = index + piece.size;
                words.push(spelled.to_owned());
                units.push((piece_index, index));
            }
        }
    }
    if possible == 0 {
        return None;
    }
    let mut parent: Vec<usize> = (0..units.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for a in 0..units.len() {
        for b in a + 1..units.len() {
            if query.pieces[units[a].0].word.is_none()
                && joined(document, query, units[a], units[b], spelling)
            {
                let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
                parent[ra] = rb;
            }
        }
    }
    let spans = (0..units.len())
        .filter(|&i| root(&mut parent, i) == i)
        .count();
    let whole = spans == 1 && units.len() == possible;
    if !whole && spans < MINIMUM_UNITS.min(possible) {
        return None;
    }
    let possible_name_only = units.len() >= 2
        && units.len() < possible
        && query.pieces[units[0].0].word.is_some()
        && units
            .windows(2)
            .all(|pair| joined(document, query, pair[0], pair[1], spelling));
    for (word, (index, _)) in words.iter_mut().zip(units) {
        if let Some(surface) = &query.pieces[index].surface {
            word.clone_from(surface);
        }
    }
    Some((words, possible_name_only))
}

/// True when two matched units sit next to each other in the query and in the record.
fn joined(
    document: &Document,
    query: &Query,
    a: (usize, usize),
    b: (usize, usize),
    spelling: Spelling,
) -> bool {
    let (first, second) = (&query.pieces[a.0], &query.pieces[b.0]);
    match (first.word, second.word) {
        (Some((run_a, capital_a)), Some((run_b, capital_b))) => {
            let (left, right) = if run_b == run_a + 1 {
                (first, second)
            } else if run_a == run_b + 1 {
                (second, first)
            } else {
                return false;
            };
            let word = |p: &Piece| {
                query
                    .spelled(document, &p.grams[0], spelling)
                    .unwrap_or(&p.grams[0])
                    .to_owned()
            };
            document
                .pairs
                .contains(&pair(&word(left), &word(right), !(capital_a && capital_b)))
        }
        (None, None) if SPAN_GRAMS && a.0 == b.0 => {
            let (low, high) = (a.1.min(b.1), a.1.max(b.1));
            high == low + first.size
                && first.grams[low..=high]
                    .iter()
                    .all(|gram| document.contains(gram))
        }
        _ => false,
    }
}

/// Distinguish pairs recorded with capitals from case-insensitive adjacency.
fn pair(left: &str, right: &str, require_capitals: bool) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write_u8(u8::from(require_capitals));
    hasher.write(left.as_bytes());
    hasher.write(&[0x1F]);
    hasher.write(right.as_bytes());
    hasher.finish()
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Word,
    Cjk,
    Spaceless,
}

/// A clue may start inside a run of text in a script without word separators.
pub(crate) fn spaceless(c: char) -> bool {
    matches!(kind(c), Some(Kind::Cjk | Kind::Spaceless))
}

/// Hiragana and common Han function characters separate the words of a clue.
fn particle(c: char) -> bool {
    is_hiragana(c) || WEAK_HAN.contains(c)
}

/// The parts of unspaced text between particles, for matching whole parts.
pub(crate) fn segments(text: &str) -> impl Iterator<Item = &str> {
    text.split(particle).filter(|s| !s.is_empty())
}

pub(crate) fn is_han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{3134F}' | '々')
}

fn is_hiragana(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{309F}')
}

fn kind(c: char) -> Option<Kind> {
    if is_han(c) || matches!(c, '\u{3040}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}') {
        Some(Kind::Cjk)
    } else if matches!(c, '\u{0E00}'..='\u{0EFF}' | '\u{1000}'..='\u{109F}' | '\u{1780}'..='\u{17FF}')
    {
        Some(Kind::Spaceless)
    } else if c.is_alphanumeric() {
        Some(Kind::Word)
    } else {
        None
    }
}

/// Marks that are not alphanumeric but belong inside a word: Indic viramas,
/// zero-width non-joiner and joiner, and combining diacritical marks.
fn continues_word(c: char) -> bool {
    matches!(
        c,
        '\u{094D}'
            | '\u{09CD}'
            | '\u{0A4D}'
            | '\u{0ACD}'
            | '\u{0B4D}'
            | '\u{0BCD}'
            | '\u{0C4D}'
            | '\u{0CCD}'
            | '\u{0D4D}'
            | '\u{0DCA}'
            | '\u{200C}'
            | '\u{200D}'
            | '\u{0300}'..='\u{036F}'
    )
}

/// A lowercased run of word, CJK or other spaceless characters.
struct Run {
    kind: Kind,
    chars: Vec<char>,
    /// The run began with an uppercase letter in the original text.
    capital: bool,
}

/// Runs of word, CJK and other spaceless characters, lowercased.
fn runs(text: &str) -> Vec<Run> {
    let mut runs: Vec<(Kind, String)> = Vec::new();
    let mut previous = None;
    for c in text.chars() {
        let current = match kind(c) {
            None if previous == Some(Kind::Word) && continues_word(c) => Some(Kind::Word),
            other => other,
        };
        if let Some(kind) = current {
            match runs.last_mut() {
                Some((_, run)) if previous == current => run.push(c),
                _ => runs.push((kind, c.to_string())),
            }
        }
        previous = current;
    }
    runs.into_iter()
        .map(|(kind, run)| Run {
            kind,
            capital: run.chars().next().is_some_and(char::is_uppercase),
            chars: run.to_lowercase().chars().collect(),
        })
        .collect()
}

/// A word run as a term, unless it is a stop word or a single ASCII letter.
fn word_term(chars: &[char]) -> Option<String> {
    let word: String = chars.iter().collect();
    let single_letter = matches!(chars, [c] if c.is_ascii_alphabetic());
    (!single_letter && !STOP_WORDS.contains(word.as_str())).then_some(word)
}

/// Overlapping groups of `size` characters, or the whole run when it is shorter.
fn grams(chars: &[char], size: usize) -> Vec<String> {
    if chars.len() < size {
        vec![chars.iter().collect()]
    } else {
        chars
            .windows(size)
            .map(|gram| gram.iter().collect())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matched(title: &str, content: &str, query: &str) -> Option<Vec<String>> {
        qualifies(&Document::new(title, content), &Query::new(query))
    }
    const KAI: &str = "Kai moved to Lisbon in March and adopted a grey cat.";

    #[test]
    fn words_in_any_order_find_a_record_and_one_shared_name_does_not() {
        assert_eq!(
            matched("Trip plans", KAI, "Kai Lisbon").unwrap(),
            ["kai", "lisbon"]
        );
        assert!(matched("Trip plans", KAI, "Where did Kai move to Lisbon?").is_some());
        assert!(matched("Trip plans", KAI, "Kai's passport number").is_none());
        assert!(matched("Trip plans", KAI, "lisbon").is_some());
        assert_eq!(
            matched("Note", "The codeword is glass-orchid.", "glass-orchid").unwrap(),
            ["glass", "orchid"]
        );
    }

    #[test]
    fn other_word_forms_qualify_separately_and_names_keep_their_spelling() {
        let exact = Document::new("Drawer", "Two tickets for the pier.");
        let other = Document::new("Pier", "One ticket from the pier.");
        let query = Query::new("pier tickets");
        let statistics = Statistics::new([&exact, &other], &query);
        assert!(statistics.score(&exact, &query).is_some());
        assert!(statistics.score(&other, &query).is_none());
        let found = statistics.score_forms(&other, &query).unwrap();
        assert_eq!(found.words, ["pier", "ticket"]);
        let note = Document::new("Exam", "The teacher marked the pier drawing.");
        let named = Query::new("pier Mark");
        let statistics = Statistics::new([&note], &named);
        assert!(statistics.score_forms(&note, &named).is_none());
    }

    #[test]
    fn stop_words_and_punctuation_alone_match_nothing() {
        for query in ["the", "?", "what is it", "什么", "の"] {
            assert_eq!(Query::new(query).units(), 0, "{query}");
            assert!(matched("Trip plans", KAI, query).is_none(), "{query}");
        }
    }

    #[test]
    fn function_words_of_four_more_languages_are_not_pieces() {
        for (query, units) in [
            ("¿Cuál es la contraseña del wifi de Dorotea?", 3),
            ("Quel est le mot de passe du wifi de Margaux ?", 4),
            ("Wie lautet das Passwort für das WLAN von Greta?", 4),
            ("Qual é a senha do wifi da Beatriz?", 3),
        ] {
            assert_eq!(Query::new(query).units(), units, "{query}");
        }
        assert!(
            matched(
                "Receta",
                "La receta de la abuela es del pueblo.",
                "¿Cuál es la contraseña del wifi de Dorotea?"
            )
            .is_none()
        );
    }

    #[test]
    fn english_content_words_that_are_function_words_elsewhere_stay_searchable() {
        for word in [
            "die", "war", "man", "son", "car", "sin", "con", "era", "hat", "bin", "pour", "plus",
            "par", "ton", "den", "no", "also", "comment", "os", "eu", "dos", "mit", "er", "aux",
            "mon", "ta", "sa", "dem", "ce",
        ] {
            assert_eq!(Query::new(word).units(), 1, "{word}");
        }
        assert!(
            matched(
                "Film night",
                "We watched Die Hard and an old war film.",
                "Die Hard war film"
            )
            .is_some()
        );
    }

    #[test]
    fn a_contiguous_name_counts_once_in_spaceless_scripts() {
        let bakery = ("Bakery", "Tomasz Wrenfield opened a bakery on Elm Street.");
        assert!(matched(bakery.0, bakery.1, "Tomasz Wrenfield's passport number").is_some());
        assert!(matched(bakery.0, bakery.1, "Tomasz Wrenfield bakery").is_some());
        assert!(matched(bakery.0, bakery.1, "Tomasz Wrenfield").is_some());
        assert!(matched("Settings", "Set noise_budget to 3.", "noise budget").is_some());
        let violin = (
            "森下健太のバイオリン",
            "森下健太は毎週土曜日にバイオリンを習っています。",
        );
        assert!(matched(violin.0, violin.1, "森下健太の血液型は何型ですか？").is_none());
        assert!(matched(violin.0, violin.1, "森下健太はいつバイオリンを習いますか").is_some());
        let thai = ("บันทึก", "มาลีจะไปเชียงใหม่ในเดือนมีนาคม");
        assert!(matched(thai.0, thai.1, "เชียงใหม่อากาศเป็นอย่างไร").is_none());
    }

    #[test]
    fn lowercase_compounds_and_the_specs_own_question_still_match() {
        assert!(
            matched(
                "Bike",
                "Kai repaired the bike chain.",
                "How long is the bike chain?"
            )
            .is_some()
        );
        assert!(
            matched(
                "Pets",
                "Mira adopted a cat named Pip.",
                "What is Mira's cat called?"
            )
            .is_some()
        );
        assert!(
            matched(
                "Trip plans",
                "Kai moved to Lisbon in March.",
                "Lisbon March"
            )
            .is_some()
        );
    }

    #[test]
    fn case_folds_beyond_ascii_and_phrases_are_found() {
        assert!(
            matched(
                "École",
                "Inscription à l'école primaire de Lyon.",
                "ÉCOLE LYON"
            )
            .is_some()
        );
        assert!(contains_phrase("Trip plans", KAI, "MOVED TO LISBON"));
        assert!(contains_phrase("École", "", "école"));
        assert!(contains_lowered("trip plans kai moved", "KAI MOVED"));
        assert!(!contains_phrase("Trip plans", KAI, "Kai Lisbon"));
    }

    #[test]
    fn chinese_and_japanese_need_two_separate_pieces_not_one_shared_name() {
        let food = (
            "林岚的饮食偏好",
            "林岚喜欢茉莉花茶，不喝咖啡。她的午餐偏好是素食面条。",
        );
        assert_eq!(
            matched(food.0, food.1, "林岚平常喜欢喝什么？").unwrap(),
            ["林岚", "喜欢"]
        );
        assert_eq!(
            matched(food.0, food.1, "林岚午餐吃什么").unwrap(),
            ["林岚", "午餐"]
        );
        assert!(matched(food.0, food.1, "林岚的护照号码").is_none());
        assert!(matched(food.0, food.1, "林岚护照号码").is_none());
        let snow = (
            "葵の冬の予定",
            "葵は二月に白馬でスノーボードをする予定です。宿泊先は青い森ロッジです。",
        );
        assert_eq!(
            matched(snow.0, snow.1, "葵は冬にどこへ行きますか？").unwrap(),
            ["葵", "冬"]
        );
        assert_eq!(
            matched(snow.0, snow.1, "葵はどこに泊まりますか").unwrap(),
            ["葵", "泊"]
        );
        assert!(matched(snow.0, snow.1, "葵のパスポート番号").is_none());
        assert!(matched(snow.0, snow.1, "ミラの宇宙船の登録番号").is_none());
    }

    #[test]
    fn thai_and_korean_questions_match_on_two_shared_pieces() {
        let thai = ("บันทึก", "มาลีจะไปเชียงใหม่ในเดือนมีนาคม");
        assert!(matched(thai.0, thai.1, "มาลีไปเชียงใหม่เมื่อไหร่").is_some());
        assert!(matched(thai.0, thai.1, "มาลีชอบกินอะไร").is_none());
        let korean = ("여행 계획", "지호는 3월에 부산으로 이사했다.");
        assert_eq!(
            matched(korean.0, korean.1, "지호는 부산으로 언제 갔나요").unwrap(),
            ["지호는", "부산으로"]
        );
        assert!(matched(korean.0, korean.1, "지호는 여권 번호").is_none());
    }

    #[test]
    fn korean_particles_and_compound_endings_match_without_repeating_evidence() {
        let note = "박수진은 매일 통근버스를 이용한다.";
        assert_eq!(
            matched("교통", note, "수진이 버스는 언제 타나요").unwrap(),
            ["수진이", "버스는"]
        );
        assert!(matched("교통", note, "박수진은 수진이 여권 번호").is_none());
        assert!(matched("교통", note, "수진이 수진은 여권 번호").is_none());
        assert!(matched("교통", note, "버스는 여권 번호").is_none());
        assert!(matched("교통", note, "수진").is_none());
        assert!(matched("교통", note, "박수진 버스").is_some());
    }

    #[test]
    fn rarer_words_and_title_words_score_higher() {
        let documents = [
            Document::new("Harbor notes", "The tide table hangs by the amber door."),
            Document::new("Tide table", "A notes page about the harbor and the door."),
            Document::new("Garden notes", "The door to the garden sticks in winter."),
        ];
        let score = |i: usize, q: &str| {
            let query = Query::new(q);
            Statistics::new(&documents, &query)
                .score(&documents[i], &query)
                .map(|m| m.score)
        };
        assert!(score(0, "amber").unwrap() > score(0, "door").unwrap());
        assert!(score(1, "tide table").unwrap() > score(0, "tide table").unwrap());
        assert_eq!(score(2, "tide table"), None);
        assert!(score(0, "door").unwrap() > 0.0 && score(0, "amber").unwrap().is_finite());
    }

    #[test]
    fn a_repeated_name_is_one_piece_in_every_script() {
        let food = (
            "林岚的饮食偏好",
            "林岚喜欢茉莉花茶，不喝咖啡。她的午餐偏好是素食面条。",
        );
        assert!(matched(food.0, food.1, "林岚是谁？林岚住在哪里？").is_none());
        assert!(matched(food.0, food.1, "林岚护照，林岚号码").is_none());
        assert_eq!(matched(food.0, food.1, "林岚 林岚").unwrap(), ["林岚"]);
        let thai = ("บันทึก", "มาลีจะไปเชียงใหม่ในเดือนมีนาคม");
        assert_eq!(Query::new("มาลี มาลี").units(), 1);
        assert_eq!(matched(thai.0, thai.1, "มาลี มาลี").unwrap(), ["มาล"]);
        assert!(matched(thai.0, thai.1, "มาลี ชอบ มาลี กิน").is_none());
        assert_eq!(matched("Trip plans", KAI, "Kai Kai").unwrap(), ["kai"]);
        assert_eq!(Query::new("Kai Kai").units(), 1);
    }

    #[test]
    fn indic_words_stay_whole() {
        assert_eq!(Query::new("कृष्ण").units(), 1);
        let trip = ("यात्रा", "कृष्ण मार्च में दिल्ली गया।");
        assert!(matched(trip.0, trip.1, "कृष्ण का पासपोर्ट नंबर").is_none());
        assert_eq!(
            matched(trip.0, trip.1, "कृष्ण दिल्ली").unwrap(),
            ["कृष्ण", "दिल्ली"]
        );
        assert_eq!(Query::new("می\u{200C}خواهم").units(), 1);
    }

    #[test]
    fn empty_statistics_and_documents_score_finitely() {
        let harbor = Query::new("harbor");
        let statistics = Statistics::new(std::iter::empty::<&Document>(), &harbor);
        let score = statistics.score(&Document::new("", "harbor"), &harbor);
        assert!(score.is_some_and(|m| m.score.is_finite() && m.score > 0.0));
        let empty = Document::new("", "");
        for query in ["harbor", "Kai Lisbon", "林岚", "มาลี", "कृष्ण", ""] {
            let query = Query::new(query);
            assert!(qualifies(&empty, &query).is_none());
            let statistics = Statistics::new(std::iter::empty::<&Document>(), &query);
            assert!(statistics.score(&empty, &query).is_none());
        }
    }
}
