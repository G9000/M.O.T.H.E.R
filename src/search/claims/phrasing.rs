//! Parse ownership, question phrasing and the object of a statement.
use super::{Field, activity};
use unicode_normalization::UnicodeNormalization;

const OWNER_FIRST: [&str; 5] = ["'s ", "’s ", "の", "的", "의 "];
const OBJECT_FIRST: [&str; 8] = [
    " de ",
    " d'",
    " d’",
    " do ",
    " da ",
    " von ",
    " milik ",
    "ของ",
];

pub(super) fn prefix<'s>(s: &'s str, forms: &str) -> Option<&'s str> {
    forms.split('|').find_map(|p| s.strip_prefix(p))
}

pub(super) fn suffix<'s>(s: &'s str, forms: &str) -> Option<&'s str> {
    forms.split('|').find_map(|p| s.strip_suffix(p))
}

pub(super) fn without_article(text: &str) -> &str {
    [
        "el ", "la ", "le ", "l'", "l’", "o ", "a ", "der ", "die ", "das ",
    ]
    .iter()
    .find_map(|prefix| text.strip_prefix(prefix))
    .unwrap_or(text)
}

fn object_first(text: &str) -> Option<(&str, &str)> {
    OBJECT_FIRST
        .iter()
        .filter_map(|word| without_article(text).rsplit_once(word))
        .max_by_key(|(noun, _)| noun.len())
}

/// A first-person possessive is meaningful only in the owner's own words.
/// Keep it separate from names such as "Mi".
#[derive(Clone, Copy)]
pub(super) enum Owner<T> {
    Writer,
    Named(T),
}

fn writer_noun(text: &str) -> Option<(&str, &str)> {
    for prefix in [
        "my ",
        "mi ",
        "mon ",
        "ma ",
        "mein ",
        "meine ",
        "meu ",
        "minha ",
        "我的",
        "私の",
        "わたしの",
        "내 ",
        "제 ",
    ] {
        if let Some(rest) = text.strip_prefix(prefix) {
            return Some((rest, ""));
        }
    }
    [" saya", "ของฉัน", "ของผม"]
        .into_iter()
        .find_map(|suffix| text.split_once(suffix))
}

/// Compare canonically equivalent text, retaining accents and word breaks.
/// Offsets always come from the original sentence before normalization.
pub(super) fn canonical(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    text.to_lowercase().nfc().collect()
}

pub(super) fn normalize_question(question: &str) -> String {
    let lower = canonical(question.trim()).replace('’', "'");
    for (contraction, full) in [
        ("what's ", "what is "),
        ("where's ", "where is "),
        ("when's ", "when is "),
    ] {
        if let Some(rest) = lower.strip_prefix(contraction) {
            return format!("{full}{rest}");
        }
    }
    lower
}

pub(super) fn parse(q: &str) -> Option<(Owner<&str>, &str, Field)> {
    let q = q
        .trim()
        .trim_start_matches('¿')
        .trim_end_matches(['?', '？'])
        .trim_end();
    if let Some((name, object, field)) = activity::parse(q) {
        return Some((Owner::Named(name), object, field));
    }
    if let Some((name, object, role)) = super::recurring::parse(q) {
        return Some((Owner::Named(name), object, Field::Recurring(role)));
    }
    if let Some(request) = super::dates::question(q) {
        return Some(request);
    }
    if let Some(person) = prefix(q, "qué día |cuándo |quand |when ")
        .and_then(|s| prefix(s, "se muda |cambia de casa |cambia de domicilio |déménage "))
        .or_else(|| prefix(q, "when is |what date is ")?.strip_suffix(" moving house"))
    {
        return Some((Owner::Named(person), "move", Field::EventDate));
    }
    if let Some((name, object, activity)) = super::places::question(q) {
        return Some((Owner::Named(name), object, Field::ActivityPlace(activity)));
    }
    if let Some(rest) = q.strip_prefix("where does ")
        && let Some((subject, activity)) = rest
            .split_once(" hold ")
            .or_else(|| rest.split_once(" host "))
        && let Some(object) = ["the ", "his ", "her ", "their "]
            .into_iter()
            .find_map(|p| activity.strip_prefix(p))
    {
        return Some((Owner::Named(subject), object, Field::Venue));
    }
    for (prefix, suffix, field) in [
        ("what day is ", "", Field::Weekday),
        ("which day is ", "", Field::Weekday),
        ("qué día es ", "", Field::Weekday),
        ("quel jour a lieu ", "", Field::Weekday),
        ("an welchem tag ist ", "", Field::Weekday),
        ("em que dia é ", "", Field::Weekday),
        ("hari apa ", "", Field::Weekday),
        ("", "在星期几", Field::Weekday),
        ("", "在星期幾", Field::Weekday),
        ("", "是星期几", Field::Weekday),
        ("", "是星期幾", Field::Weekday),
        ("", "は何曜日ですか", Field::Weekday),
        ("", "은 무슨 요일이야", Field::Weekday),
        ("", "는 무슨 요일이야", Field::Weekday),
        ("", "วันอะไร", Field::Weekday),
        ("what time does ", " open", Field::Opens),
        ("what time does ", " close", Field::Closes),
        ("what time ", " opens", Field::Opens),
        ("what time ", " closes", Field::Closes),
        ("a qué hora abre ", "", Field::Opens),
        ("a qué hora cierra ", "", Field::Closes),
        ("à quelle heure ouvre ", "", Field::Opens),
        ("à quelle heure ferme ", "", Field::Closes),
        ("um wie viel uhr öffnet ", "", Field::Opens),
        ("um wie viel uhr schließt ", "", Field::Closes),
        ("a que horas abre ", "", Field::Opens),
        ("a que horas fecha ", "", Field::Closes),
        ("pukul berapa ", " dibuka", Field::Opens),
        ("pukul berapa ", " ditutup", Field::Closes),
        ("pukul berapa ", " buka", Field::Opens),
        ("pukul berapa ", " tutup", Field::Closes),
        ("", "เปิดกี่โมง", Field::Opens),
        ("", "ปิดกี่โมง", Field::Closes),
        ("", "は何時に開きますか", Field::Opens),
        ("", "は何時に閉まりますか", Field::Closes),
        ("", "几点开门", Field::Opens),
        ("", "几点关门", Field::Closes),
        ("", "幾點開門", Field::Opens),
        ("", "幾點關門", Field::Closes),
        ("", "은 몇 시에 열어", Field::Opens),
        ("", "는 몇 시에 열어", Field::Opens),
        ("", "은 몇 시에 닫아", Field::Closes),
        ("", "는 몇 시에 닫아", Field::Closes),
        ("where is ", " held", Field::Venue),
        ("where does ", " meet", Field::Venue),
        ("dónde se celebra ", "", Field::Venue),
        ("où a lieu ", "", Field::Venue),
        ("wo findet ", " statt", Field::Venue),
        ("onde acontece ", "", Field::Venue),
        ("di mana ", " diadakan", Field::Venue),
        ("", "จัดที่ไหน", Field::Venue),
        ("", "在哪里举办", Field::Venue),
        ("", "在哪里举行", Field::Venue),
        ("", "在哪裡舉行", Field::Venue),
        ("", "在哪裡舉辦", Field::Venue),
        ("", "在哪裏舉行", Field::Venue),
        ("", "在哪裏舉辦", Field::Venue),
        ("", "はどこで開かれますか", Field::Venue),
        ("", "은 어디서 해", Field::Venue),
        ("", "는 어디서 해", Field::Venue),
        ("what is ", " called", Field::Name),
        ("what is ", " named", Field::Name),
        ("what is ", "'s name", Field::Name),
        ("what is the name of ", "", Field::Name),
        ("where is ", " located", Field::Location),
        ("where is ", "", Field::Location),
        ("cómo se llama ", "", Field::Name),
        ("comment s'appelle ", "", Field::Name),
        ("como se chama ", "", Field::Name),
        ("wie heißt ", "", Field::Name),
        ("dónde está ", "", Field::Location),
        ("où est ", "", Field::Location),
        ("onde fica ", "", Field::Location),
        ("wo ist ", "", Field::Location),
        ("di mana ", "", Field::Location),
        ("siapa nama ", "", Field::Name),
        ("apa nama ", "", Field::Name),
        ("nama ", " apa", Field::Name),
        ("", "ชื่ออะไร", Field::Name),
        ("", "อยู่ที่ไหน", Field::Location),
        ("", "の名前は何ですか", Field::Name),
        ("", "の名前は", Field::Name),
        ("", "はどこですか", Field::Location),
        ("", "的名字是什么", Field::Name),
        ("", "的名字是什麼", Field::Name),
        ("", "叫什么", Field::Name),
        ("", "叫什麼", Field::Name),
        ("", "在哪里", Field::Location),
        ("", "在哪儿", Field::Location),
        ("", "在哪裡", Field::Location),
        ("", "在哪裏", Field::Location),
        ("", "在哪兒", Field::Location),
        ("", "의 이름은 뭐야", Field::Name),
        ("", " 이름이 뭐야", Field::Name),
        ("", "은 어디에 있어", Field::Location),
        ("", "는 어디에 있어", Field::Location),
        ("", "은 어디야", Field::Location),
        ("", "는 어디야", Field::Location),
    ] {
        // A question may switch languages for the property as well as the noun.
        let text = if matches!(suffix, "叫什么" | "叫什麼") {
            ["名字", "name", "名前", "이름"]
                .iter()
                .find_map(|s| q.strip_suffix(s))
                .map(str::trim_end)
                .unwrap_or(q)
        } else {
            q
        };
        if let Some(inner) = text
            .strip_prefix(prefix)
            .and_then(|s| s.strip_suffix(suffix))
        {
            let parts = heading(inner).or_else(|| {
                suffix
                    .contains(['어', '몇'])
                    .then(|| inner.split_once(' '))
                    .flatten()
                    .map(|(name, noun)| (Owner::Named(name), noun))
            });
            if let Some((owner, object)) = parts {
                return Some((owner, object.trim(), field));
            }
        }
    }
    None
}

pub(super) fn heading(title: &str) -> Option<(Owner<&str>, &str)> {
    if let Some((noun, "")) = writer_noun(title) {
        return Some((Owner::Writer, noun));
    }
    OWNER_FIRST
        .iter()
        .find_map(|marker| title.split_once(marker))
        .or_else(|| object_first(title).map(|(noun, name)| (name, noun)))
        .map(|(name, noun)| (Owner::Named(name.trim()), noun.trim()))
}

/// Consume the full requested noun before looking for a name or schedule.
/// "Has a cat and a dog named ..." cannot establish the cat's name.
pub(super) fn has_item<'a>(tail: &'a str, entry: &str) -> Option<(&'static str, &'a str)> {
    for (prefixes, predicate) in [
        (" has a | has an ", " is"),
        (" tiene un | tiene una ", " es"),
        (" a un | a une ", " a lieu"),
        (" hat ein | hat eine | hat einen ", " ist"),
        (" tem um | tem uma ", " é"),
        (" ada | mempunyai ", ""),
        ("有一只|有一隻|有一个|有一個|有|将有|將有|มี", ""),
    ] {
        if let Some(noun) = prefix(tail, prefixes) {
            let rest = entry
                .split(['\t', '|'])
                .filter_map(|term| noun.strip_prefix(term))
                .min_by_key(|s| s.len())?;
            return (rest.is_empty()
                || rest.starts_with(' ')
                || rest.starts_with(crate::lexical::spaceless))
            .then_some((predicate, rest));
        }
    }
    None
}

pub(super) fn detail<'a>(text: &'a str, owner: Owner<&str>, entry: &str) -> Option<&'a str> {
    let longest = |text: &'a str| {
        entry
            .split(['\t', '|'])
            .filter_map(|word| text.strip_prefix(word))
            .min_by_key(|s| s.len())
    };
    let Owner::Named(owner) = owner else {
        let (noun, rest) = writer_noun(text)?;
        return if rest.is_empty() {
            longest(noun)
        } else {
            entry
                .split(['\t', '|'])
                .any(|term| term == noun)
                .then_some(rest)
        };
    };
    if let Some(tail) = text.strip_prefix(owner) {
        return OWNER_FIRST
            .iter()
            .find_map(|p| tail.strip_prefix(p))
            .and_then(longest);
    }
    // Parse the known noun before its owner. A later preposition can be
    // part of the value, as in a day followed by "de abril".
    let tail = longest(without_article(text))?;
    let rest = OBJECT_FIRST.iter().find_map(|p| tail.strip_prefix(p))?;
    rest.trim_start()
        .strip_prefix(owner)
        .filter(|s| s.starts_with(' ') || s.starts_with(|c| matches!(c, 'ก'..='๎')))
}
