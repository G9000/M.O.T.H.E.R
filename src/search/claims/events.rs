//! Recognise a translated event only when the same participant governs
//! the action and the requested detail is attached to that action.
use super::{
    Claim, SENTENCE_END,
    account::{self, Statement},
    canonical, interval, narrative,
    phrasing::{prefix, without_article},
    qualified, weekdays,
};
use crate::search::{
    question::whole_phrase,
    translated::{self, Topic},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Detail {
    Day,
    Time,
    Place,
    Route,
    Quantity,
}

#[derive(Clone, Copy)]
struct Action {
    question: &'static str,
    assertion: &'static str,
}

const ACTIONS: &[Action] = &[
    Action {
        question: "rehearse|rehearses|répète|répètent|ensaya|ensayan|probt|proben|ensaia|berlatih",
        assertion: "rehearses|rehearse|rehearsed|répète|répètent|a répété|ensaya|ensayan|ensayó|acabó ensayando|probt|proben|ensaia|berlatih",
    },
    Action {
        question: "sell|sells|vend|vende|vendió|verkauft|verkaufte|vendeu|menjual|berjualan|卖|賣",
        assertion: "sells|sold|vend|a vendu|vende|vendió|verkauft|verkaufte|vendeu|menjual|berjualan",
    },
    Action {
        question: "open|opens|ouvre|abre|öffnet|buka|dibuka|apre",
        assertion: "opens|ouvre|abre|öffnet|buka|dibuka|apre",
    },
    Action {
        question: "close|closes|ferme|cierra|schließt|fecha|tutup|chiude",
        assertion: "closes|ferme|cierra|schließt|fecha|tutup|chiude",
    },
    Action {
        question: "take|takes|ride|rides|prend|prends|nimmt|toma|pega|naik",
        assertion: "takes|took|rides|rode|prend|a pris|nimmt|nahm|toma|tomó|pega|pegou|naik",
    },
    Action {
        question: "deliver|delivered|entregó|livré|a livré|kirim|consegnato|lieferte|entregou",
        assertion: "delivered|entregó|entregou|a livré|ha consegnato|lieferte|mengirim",
    },
    Action {
        question: "donate|donated|donó|donné|doou|spendete|sumbang",
        assertion: "donated|donó|a donné|doou|spendete|menyumbang",
    },
    Action {
        question: "meet|meets|se réunit|se reúne|trifft sich|bertemu|se encontra",
        assertion: "meets|meet|met|se réunit|se reúne|se reunió|trifft sich|bertemu|se encontra",
    },
];

pub(super) struct Request<'a> {
    who: String,
    question: &'a str,
    topics: Vec<Topic>,
    action: Action,
    detail: Detail,
}

fn has(text: &str, words: &str) -> bool {
    words.split('|').any(|word| whole_phrase(text, word))
}

fn question_detail(q: &str) -> Option<Detail> {
    if q.contains("在哪里") || q.contains("在哪裡") {
        return Some(Detail::Place);
    }
    const FORMS: &[(Detail, &str)] = &[
        (
            Detail::Day,
            "what day |which day |on what day |on which day |qué día |quel jour |an welchem wochentag |an welchem tag |que dia |hari apa ",
        ),
        (
            Detail::Time,
            "what time |at what time |a qué hora |à quelle heure |um wie viel uhr |a que horas |pukul berapa |a che ora ",
        ),
        (Detail::Place, "where |dónde |où |wo |onde |di mana |dove "),
        (
            Detail::Route,
            "which bus number |what bus number |which train number |what train number |qué número de autobús |quel numéro de bus |nombor bas ",
        ),
        (
            Detail::Quantity,
            "how many |cuántos |cuántas |combien de |quante |quanti |quantas |quantos |wie viele |berapa banyak ",
        ),
    ];
    FORMS
        .iter()
        .find_map(|(detail, terms)| prefix(q, terms).map(|_| *detail))
}

pub(super) fn request<'a>(original: &str, q: &'a str) -> Option<Request<'a>> {
    let detail = question_detail(q.trim_start_matches('¿'))?;
    if has(q, "and|or|not|before|after|y|et|und|oder|dan") || q.matches(['?', '？']).count() > 1 {
        return None;
    }
    let mut actions = ACTIONS.iter().filter(|a| has(q, a.question));
    let action = *actions.next()?;
    if actions.next().is_some() {
        return None;
    }
    // In Portuguese “time” denotes a team. In a clock question
    // the interrogative itself cannot also identify the activity.
    let mut topics = translated::topics(q);
    if detail == Detail::Time
        && let Some(rest) = prefix(q, "what time |at what time ")
    {
        topics.retain(|t| t.span.start >= q.len() - rest.len());
    }
    if !(1..=4).contains(&topics.len()) {
        return None;
    }
    let who = canonical(translated::shared_name(original, q, &topics)?);
    if !account::explicit_actor(&who) || !whole_phrase(q, &who) {
        return None;
    }
    Some(Request {
        who,
        question: q,
        topics,
        action,
        detail,
    })
}

fn location(s: &str, topics: &[Topic], asked: &[Topic]) -> bool {
    const PLACE: &str = " at | in | on | by | near | en | dans | au | à | am | im | auf | em | na | di | dekat | ke ";
    const NON_PLACE: &str = "morning|afternoon|evening|night|time|advance|secret|public|sale|weekends|pagi|malam|siang|ligne|online|purpose|accident|mistake";
    PLACE.split('|').any(|p| {
        s.rsplit_once(p).is_some_and(|(before, value)| {
            // A place name that happens to contain an object does not
            // establish what the person was selling or practising.
            if let Some(topic) = topics
                .iter()
                .find(|t| asked.iter().any(|a| a.label == t.label))
                && topic.span.end > before.trim_start().len()
            {
                return false;
            }
            let place = value.split_once(" setiap ").map_or(value, |(s, _)| s);
            place.contains(char::is_alphabetic)
                && !interval::time(place)
                && weekdays(place) == 0
                && !has(place, NON_PLACE)
        })
    })
}

fn quantity(text: &str) -> bool {
    const COUNTS: &str = "dozen|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|trece|catorce|quince|dieciséis|diecisiete|dieciocho|diecinueve|veinte|treize|quatorze|quinze|seize|dix-sept|dix-huit|dix-neuf|vingt";
    text.parse::<u32>().is_ok()
        || super::small_number(text).is_some()
        || COUNTS.split('|').any(|n| n == text)
}

fn compatible_time(q: &str, text: &str) -> bool {
    let day = weekdays(q);
    if day != 0 && weekdays(text) != day {
        return false;
    }
    let periods = [
        "morning|mornings|mañana|matin|vormittag|morgens|pagi|早上",
        "afternoon|après-midi|nachmittag|petang|下午",
        "evening|evenings|soir|abend|malam|晚上",
    ];
    periods.iter().all(|p| !has(q, p) || has(text, p))
}

impl Request<'_> {
    fn route(&self, predicate: &str, terms: &[Topic]) -> bool {
        let Some(first) = terms.first() else {
            return false;
        };
        let rest = &predicate[first.span.end..];
        let number = prefix(rest, " number | numéro | número | nr. | nomor | nombor | ")
            .and_then(|t| t.split_whitespace().next());
        if !matches!(first.label, "bus" | "train")
            || number.is_none_or(|n| n.parse::<u32>().is_err())
        {
            return false;
        }
        // A stop is not a destination if the service runs in the other direction.
        [
            "to|towards|hasta|vers|nach|para|ke",
            "from|desde|depuis|von|dari",
        ]
        .iter()
        .all(|direction| !has(self.question, direction) || has(rest, direction))
    }

    fn answer(&self, predicate: &str, terms: &[Topic]) -> Option<&'static str> {
        let text = predicate.trim();
        match self.detail {
            Detail::Day if weekdays(text).count_ones() == 1 && !text.contains(char::is_numeric) => {
                Some("weekday")
            }
            Detail::Time
                if prefix(text, "at |à |a las |um |às |pukul |mulai pukul |alle |dès ")
                    .is_some_and(interval::time) =>
            {
                Some("event_time")
            }
            Detail::Place if location(predicate, terms, &self.topics) => Some("activity_location"),
            Detail::Quantity
                if terms.first().is_some_and(|t| {
                    t.label == self.topics[0].label && quantity(text[..t.span.start].trim())
                }) =>
            {
                Some("quantity")
            }
            Detail::Route if self.route(text, terms) => Some("route_number"),
            _ => None,
        }
    }

    // A sentence can begin with the actor, an explicitly owned group, or
    // a time adjunct. Never take a name from an unrelated clause.
    fn bind<'s>(&self, text: &'s str) -> Option<(&'s str, &'s str)> {
        let (before, rest) = text.split_once(&self.who)?;
        if !before.is_empty() && !before.ends_with(' ') {
            return None;
        }
        let intro = before
            .rsplit_once(", ")
            .map_or(before, |(_, tail)| tail)
            .trim();
        let intro = match intro {
            "today" | "now" | "currently" | "ahora" | "hoy" | "maintenant" | "actuellement"
            | "heute" | "jetzt" | "agora" | "hoje" | "sekarang" | "kini" | "oggi" => "",
            _ => intro,
        };
        let owned = prefix(rest, "'s |’s ");
        let rest = owned.or_else(|| rest.strip_prefix(' '))?;
        let (before_verb, after) = self.action.assertion.split('|').find_map(|verb| {
            rest.strip_prefix(verb)
                .filter(|s| s.starts_with(' '))
                .map(|s| ("", s))
                .or_else(|| {
                    let (noun, tail) = rest.split_once(&format!(" {verb}"))?;
                    tail.starts_with(' ').then_some((noun, tail))
                })
        })?;
        let event = match (intro, before_verb) {
            ("", "") if owned.is_none() => "",
            ("", noun) if owned.is_some() && !noun.is_empty() => noun,
            (noun, "") => without_article(
                noun.strip_suffix(" de")
                    .or_else(|| noun.strip_suffix(" von"))?,
            ),
            _ => return None,
        };
        Some((event, after))
    }

    fn statement(&self, text: &str) -> Statement {
        let Some((event, after)) = self.bind(text) else {
            return Statement::Other;
        };
        if !compatible_time(self.question, text)
            || has(
                text,
                "and|then|et|puis|y|und|dan|lalu|instead|allegedly|according",
            )
            || text.contains(['“', '”', '"'])
        {
            return Statement::Other;
        }
        let actor = translated::topics(event);
        if !event.is_empty()
            && !actor.iter().any(|t| {
                t.span == (0..event.len()) && self.topics.iter().any(|a| a.label == t.label)
            })
        {
            return Statement::Other;
        }
        let predicate = after.trim();
        let right = translated::topics(predicate);
        let mut translated = false;
        for asked in &self.topics {
            let Some(word) = actor
                .iter()
                .find(|t| t.label == asked.label)
                .map(|t| &event[t.span.clone()])
                .or_else(|| {
                    right
                        .iter()
                        .find(|t| t.label == asked.label)
                        .map(|t| &predicate[t.span.clone()])
                })
            else {
                return Statement::Other;
            };
            translated |= &self.question[asked.span.clone()] != word;
        }
        if !translated {
            return Statement::Other;
        }
        let Some(kind) = self.answer(after, &right) else {
            return Statement::Other;
        };
        if qualified(text) {
            Statement::Disputed
        } else {
            Statement::Direct(kind)
        }
    }

    pub(super) fn locate(&self, body: &str) -> Option<Claim> {
        let text = canonical(narrative(body).1);
        if !text.contains(&self.who)
            || self.detail == Detail::Day && weekdays(&text).count_ones() != 1
        {
            return None;
        }
        let result = account::inspect(
            body,
            |s| s.split_inclusive(SENTENCE_END),
            |s| self.statement(s),
        );
        (!matches!(result, Claim::Review("missing_attribute"))).then_some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_details_require_one_explicit_action_and_independent_topics() {
        for (q, yes, no) in [
            (
                "Where does Jacob sell milk in the mornings?",
                "Sekarang Jacob berjualan susu di pasar setiap pagi.",
                "Sekarang Jacob berjualan susu di pasar setiap malam.",
            ),
            (
                "Where does Rina sell soap?",
                "Rina vende jabón en el mercado.",
                "Rina vende jabón.",
            ),
            (
                "What day does Hana's choir rehearse?",
                "La chorale de Hana répète le lundi.",
                "La chorale de Hana joue le lundi.",
            ),
            (
                "What time does Paolo's bakery open?",
                "La boulangerie de Paolo ouvre à 7:00.",
                "La boulangerie de Paolo ferme à 7:00.",
            ),
            (
                "Which bus number does Ram take?",
                "Ram naik bas nombor 37.",
                "Ram naik bas pukul 8.",
            ),
            (
                "How many boxes did Manuel deliver?",
                "Manuel entregó seis cajas.",
                "Manuel entregó cajas a las seis.",
            ),
        ] {
            let lower = canonical(q);
            let req = request(q, &lower).unwrap();
            assert!(
                matches!(req.locate(yes), Some(Claim::Direct { .. })),
                "{yes}"
            );
            assert!(
                !matches!(req.locate(no), Some(Claim::Direct { .. })),
                "{no}"
            );
        }
    }

    #[test]
    fn route_requires_the_direction_and_time_of_day() {
        let q = "Which bus number does Mila take to the airport in the morning?";
        let lower = canonical(q);
        let req = request(q, &lower).unwrap();
        assert!(matches!(
            req.locate("Mila toma el autobús número 5 hasta el aeropuerto por la mañana."),
            Some(Claim::Direct { .. })
        ));
        for s in [
            "Mila toma el autobús número 5 desde el aeropuerto por la mañana.",
            "Mila toma el autobús número 5 hasta el aeropuerto por la noche.",
        ] {
            assert!(!matches!(req.locate(s), Some(Claim::Direct { .. })));
        }
    }

    #[test]
    fn a_mention_cannot_supply_the_participant() {
        let q = "Where does Rina sell soap?";
        let req = request(q, "where does rina sell soap?").unwrap();
        for s in [
            "Sabrina vende jabón en el mercado.",
            "Rina dijo que Luis vende jabón en el mercado.",
            "Rina vende jabón. Rita vende pan en el mercado.",
            "Rina vende fruta en la tienda de jabón.",
            "Rina no vende jabón en el mercado.",
            "Rina vende jabón en el mercado. That was incorrect.",
            "Rina vende jabón en el mercado. Rina vende jabón en la estación.",
            "Rina vende jabón en enero?",
            "Rina vende jabón el martes.",
        ] {
            assert!(!matches!(req.locate(s), Some(Claim::Direct { .. })), "{s}");
        }
    }
}
