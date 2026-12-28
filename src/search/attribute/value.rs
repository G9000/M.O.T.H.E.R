//! A number anywhere in a narrative is too weak to prove a fact. Its
//! absence can rule out a match for an explicit price, count or clock time.
use super::{count, verifier, words};
use crate::search::{Record, claims, dialogue};

#[derive(Clone, Copy)]
pub(super) enum Value {
    Price,
    Count,
    Clock,
}

fn contains(text: &str, phrases: &str) -> bool {
    phrases.split('|').any(|p| text.contains(p))
}

pub(super) fn compound(q: &str) -> bool {
    contains(
        q,
        " and | or | und | et | y | e | dan |以及|还有|還有|それと|そして|그리고|하고 |이고 ",
    ) || q
        .trim_end_matches(dialogue::QUESTION_MARKS)
        .contains(dialogue::QUESTION_MARKS)
}

pub(super) fn request(q: &str) -> Option<Value> {
    if compound(q) {
        return None;
    }
    let q = q.trim_start_matches('¿');
    if q.starts_with("combien de temps ") || q.starts_with("how much time ") {
        return None;
    }
    if contains(
        q,
        "多少钱|多少錢|価格はいくら|値段は|얼마예요|얼마였|ราคาเท่า",
    ) || [
        "what price ",
        "what is the price ",
        "what was the price ",
        "combien coûte ",
        "wie viel kostet ",
        "cuánto cuesta ",
        "cuánto costó ",
        "quanto custa ",
        "quanto custou ",
        "quanto costa ",
        "quanto ha speso ",
        "berapa harga ",
        "berapa kos ",
        "berapa upah ",
    ]
    .iter()
    .any(|s| q.starts_with(s))
        || q.starts_with("how much ")
            && words(q).any(|w| {
                matches!(
                    w,
                    "price"
                        | "pay"
                        | "paid"
                        | "charge"
                        | "charged"
                        | "charging"
                        | "cost"
                        | "costs"
                        | "spend"
                        | "spent"
                        | "fee"
                        | "rent"
                        | "fare"
                )
            })
    {
        return Some(Value::Price);
    }
    if contains(
        q,
        "几点|幾點|何時に|何時から|何時まで|몇 시|กี่โมง|quelle heure |a qué hora |a que horas |um wie viel uhr |pukul berapa",
    ) || q.starts_with("what time ")
        && !q.starts_with("what time of ")
        && !q.starts_with("what time zone")
    {
        return Some(Value::Clock);
    }
    ([
        "how many ",
        "wie viele ",
        "cuántos ",
        "cuántas ",
        "combien de ",
        "quantos ",
        "quantas ",
        "quante ",
        "quanti ",
        "berapa banyak ",
        "berapa orang ",
    ]
    .iter()
    .any(|s| q.starts_with(s))
        || contains(
            q,
            "多少个|多少個|几个|幾個|何個|何枚|몇 개|몇 장|몇 명|몇 번",
        ))
    .then_some(Value::Count)
}

pub(super) fn plausible(value: Value, text: &str) -> bool {
    // A clock reading is not a quantity. Remove the whole token before
    // testing either side of the colon as a number.
    if !matches!(value, Value::Clock) && text.contains(char::is_numeric) {
        let mut filtered = String::new();
        let mut tokens = text.split_whitespace().peekable();
        while let Some(token) = tokens.next() {
            let bare = token.trim_matches(|c: char| !c.is_alphanumeric());
            if matches!(value, Value::Price)
                && matches!(bare.parse::<u8>(), Ok(1..=12))
                && tokens
                    .next_if(|s| matches!(s.trim_end_matches(['.', ',']), "am" | "pm"))
                    .is_some()
            {
                continue;
            }
            if !super::clock_token(bare) {
                filtered.push_str(token);
                filtered.push(' ');
            }
        }
        return has_value(value, &filtered);
    }
    has_value(value, text)
}

fn has_value(value: Value, text: &str) -> bool {
    if text.contains(char::is_numeric)
        || text.contains([
            '零', '一', '二', '三', '四', '五', '六', '七', '八', '九', '十', '百', '千', '万',
            '兩', '两',
        ])
    {
        return true;
    }
    let terms = words(text).collect::<Vec<_>>();
    if count(&terms)
        || terms
            .iter()
            .any(|word| claims::small_number(word).is_some())
    {
        return true;
    }
    const NUMBERS: &str = "venti vingt cent eine hundert uno cien dois cem seratus
        due tre quattro cinque sei sette otto nove dieci undici dodici cento";
    let other = match value {
        Value::Price => {
            "free complimentary nothing gratis gratuit gratuite kostenlos grátis percuma"
        }
        Value::Count => {
            "no none once twice thrice couple dozen pair single both several daily weekly monthly
            double aucun aucune keine ninguno nenhuma nessuno ambos chaque jeden cada"
        }
        Value::Clock => {
            "noon midday midnight dawn dusk sunrise sunset morning evening afternoon
            midi minuit mittag mitternacht mediodía medianoche mezzogiorno mezzanotte tengah"
        }
    };
    terms.iter().any(|w| {
        NUMBERS
            .split_ascii_whitespace()
            .chain(other.split_ascii_whitespace())
            .any(|v| w == &v)
    }) || match value {
        Value::Price => contains(
            text,
            "no charge|no cost|no fee|無料|免费|免費|공짜|무료|ไม่เสียเงิน",
        ),
        Value::Count => {
            text.matches(", ").count() >= 2
                || contains(
                    text,
                    "ひとつ|ふたつ|ひとり|ふたり|한 |두 |세 |네 |다섯|없|なし|没有|沒有|、|\n- ",
                )
        }
        Value::Clock => contains(text, "正午|午夜|中午|半夜|정오|자정|시 반|ตอนเที่ยง"),
    }
}

// Compare only explicit, conflicting day parts. A matinee can be in the
// morning or afternoon. A time with no named period cannot rule either out.
pub(super) fn day_parts(text: &str) -> u8 {
    words(text).fold(0, |mask, word| {
        mask | match word {
            "morning" | "mornings" | "matin" | "vormittag" | "morgens" | "pagi" => 1,
            "afternoon" | "afternoons" | "nachmittag" | "nachmittags" => 2,
            "matinee" | "matinée" => 3,
            "evening" | "evenings" | "soir" | "soirée" | "abend" | "abends" | "malam" => 4,
            _ => 0,
        }
    })
}

pub(in crate::search) fn missing_value(r: &Record, question: &str) -> bool {
    if r.value["kind"] != "memory" || question.len() > 512 || !dialogue::question(question) {
        return false;
    }
    let q = question.to_lowercase();
    // Different records may answer individual parts of a compound question.
    if compound(&q) {
        return false;
    }
    let detail = verifier::Detail::request(q.trim_start_matches('¿'));
    let value = request(&q);
    let asked = claims::weekdays(&q);
    if detail.is_none() && value.is_none() && asked.count_ones() != 1 {
        return false;
    };
    let Some(raw) = r.value["content"].as_str() else {
        return false;
    };
    if raw.len() > 4096 || raw.trim_start().starts_with(['{', '[']) {
        return false;
    }
    let (_, story) = claims::narrative(raw);
    let story = story.to_lowercase();
    if asked.count_ones() == 1 {
        let stated = claims::weekdays(&story);
        if stated != 0 && stated & asked == 0 {
            return true;
        }
        if stated == asked {
            let period = day_parts(&q);
            if period != 0 {
                let actual = day_parts(&story);
                if actual != 0 && period & actual == 0 {
                    return true;
                }
            }
        }
    }
    // Restrict negative checks to short plain accounts of an explicit
    // participant. Do not veto a match already bound by the project,
    // dialogue or translation policies.
    let mut participants = words(question)
        .skip(1)
        .filter(|w| w.starts_with(char::is_uppercase) && w.chars().count() >= 3)
        .map(str::to_lowercase)
        .filter(|w| claims::weekdays(w) == 0 && crate::search::question::whole_phrase(&story, w));
    let participant = participants
        .next()
        .filter(|_| participants.next().is_none());
    let terms = r.lexical.as_ref().map_or(&[][..], |m| &m.words);
    if story.len() > 2048
        || r.support.is_some()
        || r.alias.is_some()
        || r.phrase
        || r.value["status"] != "active"
        || !matches!(
            r.value["basis"].as_str(),
            Some("source" | "owner_statement")
        )
        || participant.is_none() && !matches!(detail, Some(verifier::Detail::Winner))
    {
        return value.is_some_and(|kind| !plausible(kind, &story));
    }
    if let Some(detail) = detail {
        // An unknown synonym cannot disprove a claim. For open vocabularies
        // only check whether a recognised cue belongs to the right sentence.
        if detail.open_vocabulary() && !detail.present(&story) {
            return false;
        }
        return !verifier::supports(participant.as_deref(), &story, terms, |s| detail.present(s));
    }
    if matches!(value, Some(Value::Price)) {
        return !verifier::supports(participant.as_deref(), &story, terms, |s| {
            verifier::monetary(s) && plausible(Value::Price, s)
        });
    }
    value.is_some_and(|kind| !plausible(kind, &story))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compound_requests_may_need_a_second_source_without_a_colour() {
        assert!(compound("어떤 색으로 하고 무엇을 사기로 했지?"));
        assert!(!compound("어떤 색으로 골랐어?"));
    }

    #[test]
    fn an_explicit_value_needs_more_than_a_shared_subject() {
        for (q, weak, strong) in [
            (
                "how much did the repair cost?",
                "repair confirmed",
                "repair was free",
            ),
            ("机票多少钱？", "订了机票", "机票三百元"),
            (
                "wie viele gäste kommen?",
                "gäste kommen",
                "zwei gäste kommen",
            ),
            (
                "à quelle heure arrive le train ?",
                "le train est en retard",
                "le train arrive à midi",
            ),
            ("how many trips remain?", "trips planned", "no trips remain"),
            (
                "how much did it cost?",
                "paid at 11:40.",
                "paid €35 at 11:40.",
            ),
            (
                "what is the price of entry?",
                "entry confirmed",
                "no charge",
            ),
            ("몇 장 필요해?", "사진을 보내야 해.", "사진 3장"),
        ] {
            let value = request(q).unwrap();
            assert!(!plausible(value, weak));
            assert!(plausible(value, strong));
        }
        for q in [
            "how much flour is left?",
            "how much time did we spend waiting?",
            "combien de temps a duré la promenade ?",
            "他是何人？",
            "what time of year?",
            "where and what time do we meet?",
            "how many seats? where is the gate?",
            "how many seats and which gate?",
        ] {
            assert!(request(q).is_none());
        }
    }
}
