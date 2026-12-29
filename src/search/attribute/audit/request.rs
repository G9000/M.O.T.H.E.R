//! Independent constraints for a single question. None can create evidence.
use super::super::{
    value::{self, Value},
    verifier::{self, Detail},
    words,
};
use crate::search::{claims, question::whole_phrase, time_clue};

pub(super) struct Request {
    detail: Option<Required>,
    period: u8,
    parties: Option<Parties>,
}

enum Required {
    Value(Value),
    Detail(Detail),
    Weekday,
}

fn contains(text: &str, patterns: &str) -> bool {
    patterns.split('|').any(|s| text.contains(s))
}

pub(in crate::search::attribute) fn price(q: &str) -> bool {
    contains(
        q,
        "what was the cost|what did it cost|wie viel bezahlte |quanto pagou |quanto ha pagato |cuánto pagó |berapa harganya",
    ) || q.starts_with("wie viel ") && q.contains("gekostet")
        || q.starts_with("quanto ") && words(q).any(|w| matches!(w, "pagou" | "gastou" | "custou"))
        || q.starts_with("combien ") && words(q).any(|w| matches!(w, "payé" | "coûté"))
        || q.starts_with("how much ")
            && words(q).any(|w| {
                matches!(
                    w,
                    "raise" | "raised" | "donate" | "donated" | "owe" | "owed"
                )
            })
}

impl Required {
    fn parse(q: &str) -> Option<Self> {
        if contains(
            q,
            "몇 초|กี่ชั่วโมง|cuántos minutos |cuántas horas |combien de minutes |combien d’heures |how many minutes |how many hours ",
        ) {
            return Some(Self::Detail(Detail::Duration));
        }
        if contains(
            q,
            "몇 봉지|几张|幾張|何手|berapa ramai |几本|幾本|几次|幾次|几位|幾位",
        ) {
            return Some(Self::Value(Value::Count));
        }
        if price(q) {
            return Some(Self::Value(Value::Price));
        }
        if contains(
            q,
            "what day of the week|which weekday|what weekday |qué día |quel jour |welchem tag |welchen tag |wochentag |哪一天|星期几|星期幾|周几|週幾|何曜日|무슨 요일",
        ) {
            return Some(Self::Weekday);
        }
        if contains(q, "qual é a cor |welke kleur |che colore |apakah warna ") {
            return Some(Self::Detail(Detail::Colour));
        }
        Detail::request(q)
            .map(Self::Detail)
            .or_else(|| value::request(q).map(Self::Value))
    }

    fn supported(&self, body: &str) -> bool {
        match *self {
            Self::Detail(detail) => {
                detail.present(body)
                    || match detail {
                        // A descriptive shade can be outside the palette.
                        Detail::Colour => words(body).any(|word| {
                            "wit zwart rood geel groen blauw paars oranje bruin grijs roze"
                                .split_whitespace()
                                .any(|shade| {
                                    word.ends_with(shade)
                                        || word
                                            .strip_suffix('e')
                                            .is_some_and(|w| w.ends_with(shade))
                                })
                                || matches!(
                                    word,
                                    "color"
                                        | "colour"
                                        | "shade"
                                        | "painted"
                                        | "farbe"
                                        | "couleur"
                                        | "kleur"
                                        | "colore"
                                        | "warna"
                                        | "cor"
                                )
                        }),
                        Detail::Duration => contains(
                            body,
                            "週間|週|か月|ヶ月|日間|年間|星期|个月|個月|주일|개월|일간|ปี|สัปดาห์",
                        ),
                        _ => false,
                    }
            }
            Self::Value(Value::Price) => body
                .split(['!', '?', '。', '！', '？', '\n', ';', '；'])
                .flat_map(|s| s.split(". "))
                .any(|s| verifier::monetary(s) && value::plausible(Value::Price, s)),
            Self::Value(v) => value::plausible(v, body),
            Self::Weekday => claims::weekdays(body) != 0 || time_clue(body),
        }
    }
}

pub(in crate::search::attribute) fn period(text: &str) -> u8 {
    words(text).fold(value::day_parts(text), |mask, word| {
        mask | match word {
            "mattina" | "ochtend" => 1,
            "petang" | "pomeriggio" | "middag" => 2,
            "sera" | "avond" => 4,
            _ => 0,
        }
    })
}

// Only parse explicit two-party questions. A reversed active verb can
// describe the same object and people but cannot prove the requested transfer.
struct Parties {
    from: String,
    to: String,
    verbs: &'static [&'static str],
    inverse: &'static [&'static str],
}
impl Parties {
    fn parse(text: &str) -> Option<Self> {
        let mut tokens = words(text);
        let first = tokens.next()?;
        if first.eq_ignore_ascii_case("how") && tokens.next()? != "much" {
            return None;
        }
        if !["what", "how", "where", "when"]
            .iter()
            .any(|w| first.eq_ignore_ascii_case(w))
            || tokens.next()? != "did"
        {
            return None;
        }
        let person = |name: &str| {
            (name.starts_with(char::is_uppercase) && name.chars().count() >= 2)
                .then(|| name.to_lowercase())
        };
        let mut from = person(tokens.next()?)?;
        let verb = tokens.next()?;
        let verbs: &'static [&str] = match verb {
            "borrow" | "lend" => &["lent", "loaned"],
            "give" => &["gave", "handed"],
            "pay" => &["paid"],
            "meet" => &[],
            _ => return None,
        };
        if verb == "borrow" && tokens.next()? != "from" {
            return None;
        }
        let mut to = person(tokens.next()?)?;
        if verb == "borrow" {
            std::mem::swap(&mut from, &mut to);
        }
        let inverse: &'static [&str] = match verb {
            "borrow" | "lend" => &["borrowed"],
            "give" => &["received"],
            _ => &[],
        };
        Some(Self {
            from,
            to,
            verbs,
            inverse,
        })
    }

    fn conflicts(&self, body: &str) -> bool {
        if !whole_phrase(body, &self.from) || !whole_phrase(body, &self.to) {
            return true;
        }
        let active = |name: &str, verbs: &[&str]| {
            verbs
                .iter()
                .any(|verb| whole_phrase(body, &format!("{name} {verb}")))
        };
        (active(&self.to, self.verbs) || active(&self.from, self.inverse))
            && !active(&self.from, self.verbs)
            && !active(&self.to, self.inverse)
    }
}

impl Request {
    pub(super) fn new(text: &str, lower: &str) -> Self {
        Self {
            detail: Required::parse(lower),
            period: period(lower),
            parties: Parties::parse(text),
        }
    }
    pub(super) fn reject(&self, body: &str) -> Option<&'static str> {
        if self.detail.as_ref().is_some_and(|d| !d.supported(body)) {
            return Some("missing_attribute");
        }
        if self.period.is_power_of_two() {
            let actual = period(body);
            if actual != 0 && actual & self.period == 0 {
                return Some("missing_time");
            }
        }
        if self.parties.as_ref().is_some_and(|p| p.conflicts(body)) {
            return Some("participant_mismatch");
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rejects(question: &str, body: &str) -> bool {
        Request::new(question, &question.to_lowercase())
            .reject(&body.to_lowercase())
            .is_some()
    }

    #[test]
    fn check_the_requested_quantity_in_the_same_statement() {
        for (q, bad, good) in [
            (
                "How much did Jo pay for the lessons?",
                "Jo paid on Monday. She took 12 lessons.",
                "Jo paid €12.50.",
            ),
            (
                "How much did Jo pay for the lessons?",
                "Jo paid at 10:45.",
                "There was no charge.",
            ),
            ("车票多少钱？", "上午九点发车。", "车票三百元。"),
            (
                "Wie viel hat die Reise gekostet?",
                "Wir waren 8 Tage dort.",
                "Die Reise hat 800 Euro gekostet.",
            ),
            (
                "How many minutes did the trip take?",
                "Train 17.",
                "About 17 minutes.",
            ),
            ("修理用了多久？", "木曜日に受け取った。", "二週間かかった。"),
            (
                "Welke kleur had de fiets?",
                "Hij kocht een fiets.",
                "De fiets was donkerblauw.",
            ),
        ] {
            assert!(rejects(q, bad), "{q} {bad}");
            assert!(!rejects(q, good), "{q} {good}");
        }
    }

    #[test]
    fn check_specific_participants_and_direction() {
        let q = "What did Lia borrow from Emil?";
        assert!(rejects(q, "Emil borrowed a book from Lia."));
        assert!(rejects(q, "Lia lent Emil a fountain pen."));
        assert!(rejects(q, "Emilia lent Lia a bicycle."));
        assert!(!rejects(q, "Lia borrowed a book from Emil."));
        assert!(!rejects(q, "Emil lent Lia his fountain pen."));
        let q = "How much did Kira pay Sam?";
        assert!(rejects(q, "Sam paid Kira $12."));
        assert!(!rejects(q, "Kira paid Sam $12."));
    }

    #[test]
    fn a_missing_time_of_day_does_not_imply_a_conflict() {
        let q = "Which bus does Nico take in the morning?";
        assert!(rejects(q, "Nico takes bus 35 in the afternoon."));
        assert!(!rejects(q, "Nico takes bus 16."));
        assert!(!rejects(
            q,
            "Nico takes bus 17 in the morning and bus 35 in the evening."
        ));
    }
}
