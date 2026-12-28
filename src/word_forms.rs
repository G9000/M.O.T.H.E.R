//! Regular English endings for clue words. A clue about "ferries" can find "the ferry".
//! The rules only add spellings to look for. Exact words always rank first.
//! `web/garden/src/garden/word-forms.js` follows the same rules for offline Gardens,
//! and both read `contracts/word-forms.json` in their tests.

/// Spellings that resemble an ending but name something else.
const SEPARATE: &[&str] = &[
    "earring",
    "earrings",
    "evening",
    "evenings",
    "herring",
    "herrings",
    "lens",
    "news",
    "outing",
    "outings",
    "stocking",
    "stockings",
    "united",
    "wicked",
];

fn vowel(c: u8) -> bool {
    matches!(c, b'a' | b'e' | b'i' | b'o' | b'u')
}

/// Vowel groups approximate syllables. A `y` counts except at the start.
fn syllables(word: &str) -> usize {
    let mut previous = false;
    let mut count = 0;
    for (i, c) in word.bytes().enumerate() {
        let current = vowel(c) || c == b'y' && i > 0;
        count += usize::from(current && !previous);
        previous = current;
    }
    count
}

/// "hop" and "plan" double the last letter before an ending. "visit" and "play" do not.
fn short_close(word: &str) -> bool {
    matches!(word.as_bytes(), [.., a, b, c]
        if !vowel(*a) && vowel(*b) && !vowel(*c) && !matches!(c, b'w'..=b'y'))
}

fn hisses(word: &str) -> bool {
    ["s", "x", "z", "ch", "sh"]
        .iter()
        .any(|s| word.ends_with(s))
}

fn verb_bases(stem: &str, out: &mut Vec<String>) {
    let bytes = stem.as_bytes();
    let Some(&last) = bytes.last() else { return };
    if bytes.len() > 2 && bytes[bytes.len() - 2] == last && !vowel(last) {
        out.push(stem.to_owned());
        if !matches!(last, b'l' | b's' | b'z' | b'f') || last == b'l' && syllables(stem) > 1 {
            out.push(stem[..stem.len() - 1].to_owned());
        }
    } else if short_close(stem) && syllables(stem) == 1 {
        out.push(format!("{stem}e"));
    } else {
        out.push(stem.to_owned());
        if !vowel(last) && last != b'y' || last == b'u' {
            out.push(format!("{stem}e"));
        }
    }
}

fn bases(word: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(stem) = word.strip_suffix("ies") {
        out.push(format!("{stem}ie"));
        out.push(format!("{stem}y"));
    } else if let Some(stem) = word.strip_suffix('s')
        && !stem.ends_with(['s', 'u', 'i'])
    {
        out.push(stem.to_owned());
        if let Some(short) = stem.strip_suffix('e')
            && (hisses(short) || short.ends_with('o'))
        {
            out.push(short.to_owned());
        }
    } else if let Some(stem) = word.strip_suffix("ied") {
        out.push(format!("{stem}y"));
    } else if let Some(stem) = word.strip_suffix("ed")
        && !stem.ends_with('e')
    {
        verb_bases(stem, &mut out);
    } else if let Some(stem) = word.strip_suffix("ing") {
        verb_bases(stem, &mut out);
    }
    out.retain(|s| s.len() > 2 && syllables(s) > 0 && !s.ends_with("yy"));
    out
}

fn plural(word: &str, out: &mut Vec<String>) {
    let ending = word.as_bytes();
    if let [.., before, b'y'] = ending
        && !vowel(*before)
    {
        out.push(format!("{}ies", &word[..word.len() - 1]));
    } else if hisses(word) {
        out.push(format!("{word}es"));
    } else {
        out.push(format!("{word}s"));
        if word.ends_with('o') {
            out.push(format!("{word}es"));
        }
    }
}

fn endings(word: &str, out: &mut Vec<String>) {
    plural(word, out);
    if let Some(stem) = word.strip_suffix('e') {
        // "see" must not find "seed".
        if !stem.ends_with('e') {
            out.push(format!("{word}d"));
        }
        if stem.ends_with(['e', 'o', 'y']) {
            out.push(format!("{word}ing"));
        } else {
            out.push(format!("{stem}ing"));
        }
        return;
    }
    if let [.., before, b'y'] = word.as_bytes()
        && !vowel(*before)
    {
        out.push(format!("{}ied", &word[..word.len() - 1]));
        out.push(format!("{word}ing"));
        return;
    }
    let short = short_close(word);
    if short {
        let last = &word[word.len() - 1..];
        out.push(format!("{word}{last}ed"));
        out.push(format!("{word}{last}ing"));
    }
    if !short || syllables(word) > 1 {
        out.push(format!("{word}ed"));
        out.push(format!("{word}ing"));
    }
}

/// Other spellings of a lowercase word, or nothing for names in other scripts,
/// codes and words too short to change safely.
pub(crate) fn variants(word: &str) -> Vec<String> {
    if word.len() < 3 || !word.bytes().all(|c| c.is_ascii_lowercase()) || syllables(word) == 0 {
        return Vec::new();
    }
    let separate = SEPARATE.contains(&word);
    let mut out = bases(word);
    out.retain(|s| SEPARATE.contains(&s.as_str()) == separate);
    let found = out.clone();
    if found.is_empty() {
        endings(word, &mut out);
    } else if word.ends_with("ing") {
        plural(word, &mut out);
    }
    for base in &found {
        endings(base, &mut out);
    }
    out.retain(|s| s != word && SEPARATE.contains(&s.as_str()) == separate);
    out.sort_unstable();
    out.dedup();
    out
}

/// A clue word prepared once and then looked up in many records.
pub(crate) struct Term {
    pub(crate) word: String,
    variants: Vec<String>,
    prefix: usize,
}

/// Where a term first appears in lowercased text, and how it is spelled there.
pub(crate) struct Found<'a> {
    pub(crate) at: usize,
    pub(crate) text: &'a str,
    pub(crate) exact: bool,
}

impl Term {
    pub(crate) fn new(word: &str) -> Self {
        let variants = variants(word);
        let shared =
            |a: &str, b: &str| a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
        let prefix = variants
            .iter()
            .map(|v| shared(v, &variants[0]))
            .min()
            .unwrap_or(0);
        Self {
            word: word.to_owned(),
            variants,
            prefix,
        }
    }

    /// Whole words only, so "red" stays out of "prepared". Scripts without
    /// word separators match anywhere.
    pub(crate) fn find<'a>(&self, lower: &'a str) -> Option<Found<'a>> {
        if let Some(at) = position(lower, &self.word) {
            return Some(Found {
                at,
                text: &lower[at..at + self.word.len()],
                exact: true,
            });
        }
        let start = self
            .variants
            .first()?
            .get(..self.prefix)
            .filter(|s| !s.is_empty())?;
        lower.match_indices(start).find_map(|(at, _)| {
            if lower[..at].chars().next_back().is_some_and(word_char) {
                return None;
            }
            let rest = &lower[at..];
            let end = rest.find(|c| !word_char(c)).unwrap_or(rest.len());
            self.variants
                .iter()
                .any(|v| v == &rest[..end])
                .then_some(Found {
                    at,
                    text: &rest[..end],
                    exact: false,
                })
        })
    }
}

pub(crate) struct Located<'a> {
    pub(crate) text: &'a str,
    pub(crate) exact: bool,
    pub(crate) in_title: bool,
    pub(crate) body_at: Option<usize>,
}

/// Keep a title boost for a variant even when the exact spelling is in the body.
pub(crate) fn locate<'a>(term: &Term, title: &'a str, body: &'a str) -> Option<Located<'a>> {
    let heading = term.find(title);
    let in_title = heading.is_some();
    let body_hit = if heading.as_ref().is_some_and(|f| f.exact) {
        None
    } else {
        term.find(body).filter(|f| f.exact || !in_title)
    };
    let body_at = body_hit.as_ref().map(|f| f.at);
    let found = body_hit.or(heading)?;
    Some(Located {
        text: found.text,
        exact: found.exact,
        in_title,
        body_at,
    })
}

pub(crate) fn word_char(c: char) -> bool {
    c.is_alphanumeric() || (!c.is_ascii() && unicode_normalization::char::is_combining_mark(c))
}

/// Byte position in the lowercased text. Avoid accidental matches such as "red" in
/// "prepared", while allowing a phrase within Chinese, Japanese or Thai prose.
pub(crate) fn position(lower: &str, word: &str) -> Option<usize> {
    if word.chars().any(crate::lexical::spaceless) {
        return lower.find(word);
    }
    lower.match_indices(word).find_map(|(at, _)| {
        let before = lower[..at].chars().next_back();
        let after = lower[at + word.len()..].chars().next();
        (!before.is_some_and(word_char) && !after.is_some_and(word_char)).then_some(at)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(value: &serde_json::Value) -> Vec<(String, String)> {
        serde_json::from_value(value.clone()).unwrap()
    }

    #[test]
    fn shared_examples_match_in_both_directions_and_lookalikes_stay_apart() {
        let examples: serde_json::Value =
            serde_json::from_str(include_str!("../contracts/word-forms.json")).unwrap();
        for (a, b) in pairs(&examples["same"]) {
            for (clue, text) in [(&a, &b), (&b, &a)] {
                let found = Term::new(clue)
                    .find(text)
                    .map(|f| (f.text.to_owned(), f.exact));
                assert_eq!(found, Some((text.clone(), false)), "{clue} in {text}");
            }
        }
        for (a, b) in pairs(&examples["separate"]) {
            assert!(Term::new(&a).find(&b).is_none(), "{a} in {b}");
            assert!(Term::new(&b).find(&a).is_none(), "{b} in {a}");
        }
        for (word, expected) in
            serde_json::from_value::<Vec<(String, Vec<String>)>>(examples["variants"].clone())
                .unwrap()
        {
            assert_eq!(variants(&word), expected, "{word}");
        }
    }

    #[test]
    fn exact_spelling_wins_and_whole_words_are_required() {
        let term = Term::new("tickets");
        let found = term.find("a ticket beside two tickets").unwrap();
        assert!(found.exact);
        assert_eq!(found.at, 20);
        let found = term.find("the ticketing desk kept one ticket.").unwrap();
        assert_eq!((found.text, found.exact), ("ticketing", false));
        assert!(term.find("aticket ticketless").is_none());
        assert_eq!(
            Term::new("柠檬树").find("种了一棵柠檬树").unwrap().text,
            "柠檬树"
        );
    }
}
