//! For a named routine, require the activity, participant and requested
//! measure or schedule in a single statement. Never infer a unit.
use super::{
    Claim, SENTENCE_END, Subject,
    account::{self, Statement},
    calendar, canonical, dates, interval, narrative,
    phrasing::{prefix, suffix},
    qualified, schedule,
};

#[derive(Clone, Copy, PartialEq)]
enum Detail {
    When,
    Day,
    Clock,
    Place,
    Distance,
    Duration,
    Frequency,
}

use Detail::*;

const REQUESTS: &[(Detail, &str)] = &[
    (
        Day,
        "on what day |on which day |what day |which day |what days |which days |qué día |quel jour |an welchem tag |hari apa ",
    ),
    (
        Clock,
        "what time |at what time |a qué hora |à quelle heure |um wie viel uhr |pukul berapa ",
    ),
    (When, "when |cuándo |quand |wann |quando |bila "),
    (Place, "where |dónde |où |wo |onde |di mana "),
    (
        Distance,
        "how far |how many miles |how many kilometers |how many kilometres |quelle distance |wie weit |sejauh mana ",
    ),
    (
        Duration,
        "how long |for how long |combien de temps |cuánto tiempo |wie lange |berapa lama ",
    ),
    (
        Frequency,
        "how often |con qué frecuencia |à quelle fréquence |wie oft |berapa kerap ",
    ),
];

// The longest matching activity wins. A bike ride and a run both describe
// movement but cannot supply a distance for each other.
const ACTIVITIES: &[&str] = &[
    "ride her bike|ride his bike|rides his bike|rides her bike|rides a bike|ride a bike|go cycling|goes cycling|cycle|cycles|cycled|bike|bikes|biked|fait du vélo|va en bici|fährt rad|berbasikal|骑车|騎車",
    "go running|goes running|go for a run|goes for a run|go jogging|goes jogging|run|runs|ran|jog|jogs|jogged|correr|corre|court|läuft|berlari|跑步",
    "go hiking|goes hiking|go on hikes|goes on hikes|hike|hikes|hiked|fait de la randonnée|hace senderismo|wandert|mendaki|徒步|爬山",
    "go for a walk|goes for a walk|walk|walks|walked|camina|marche|geht spazieren|berjalan kaki|散步",
    "work out|works out|worked out|exercise|exercises|exercised|fait du sport|hace ejercicio|bersenam|锻炼|鍛煉",
    "train|trains|trained|s'entraîne|entrena|trainiert|berlatih|训练|訓練",
    "go swimming|goes swimming|swim|swims|swam|nage|nada|schwimmt|berenang|游泳",
    "work|works|worked|travaille|trabaja|arbeitet|trabalha|bekerja|工作",
    "volunteer|volunteers|volunteered|fait du bénévolat|做志愿者|做志願者",
    "meet up|meets up|meet|meets|met|se reúne|se réunit|trifft sich|berkumpul|聚会|聚會",
    "rehearse|rehearses|rehearsed|ensaya|répète|probt|排练|排練",
    "dance|dances|danced|baila|danse|tanzt|menari|跳舞",
    "sing|sings|sang|canta|chante|singt|menyanyi|唱歌",
    "have breakfast|has breakfast|had breakfast|eat breakfast|eats breakfast|desayuna|prend son petit déjeuner|frühstückt|吃早饭|吃早餐",
    "have lunch|has lunch|had lunch|eat lunch|eats lunch|almuerza|déjeune|吃午饭|吃午餐",
    "have dinner|has dinner|had dinner|eat dinner|eats dinner|cena|dîne|吃晚饭|吃晚餐",
];

pub(super) struct Request<'a> {
    subject: Subject<'a>,
    activity: &'static str,
    detail: Detail,
}

pub(super) fn request(text: &str) -> Option<Request<'_>> {
    let q = text
        .trim_start_matches('¿')
        .trim_end_matches(['?', '？'])
        .trim_end();
    if let Some(routine) = mandarin(q) {
        return Some(routine);
    }
    let (detail, clause) = REQUESTS
        .iter()
        .find_map(|&(kind, forms)| Some((kind, prefix(q, forms)?)))?;
    // Possessive questions such as “Where is May's bike?” ask for an
    // object, even when the last noun can also be a verb.
    if prefix(clause, "is |are |was |were ").is_some() || clause.contains("'s ") {
        return None;
    }
    // In German a detached particle changes the meaning of the verb,
    // e.g. "läuft ... ab" means "expires" rather than "runs".
    if clause.starts_with("läuft ") && suffix(clause, " ab| aus| ein| an| auf| mit| weg").is_some()
    {
        return None;
    }
    let clause = prefix(clause, "does |did |do ").unwrap_or(clause);
    let (name, activity) = ACTIVITIES
        .iter()
        .flat_map(|&row| {
            row.split('|').filter_map(move |verb| {
                let person = clause
                    .strip_suffix(verb)
                    .and_then(|s| s.strip_suffix(' '))
                    .or_else(|| clause.strip_prefix(verb)?.strip_prefix(' '))?;
                Some((person, row))
            })
        })
        .min_by_key(|(name, _)| name.len())?;
    let name = suffix(name, " usually| normally| regularly| typically").unwrap_or(name);
    if !account::explicit_actor(name)
        || name.split_whitespace().any(|s| {
            matches!(
                s,
                "and" | "or" | "the" | "my" | "does" | "did" | "do" | "not" | "no" | "for" | "with"
            )
        })
    {
        return None;
    }
    Some(Request {
        subject: Subject::new(name)?,
        activity,
        detail,
    })
}

fn mandarin(q: &str) -> Option<Request<'_>> {
    for (detail, words) in [
        (Place, "在哪里|在哪裡|在哪儿|在哪兒"),
        (Clock, "几点|幾點"),
        (When, "什么时候|什麼時候"),
        (Day, "星期几|星期幾|周几|週幾"),
    ] {
        for word in words.split('|') {
            if let Some((name, action)) = q.split_once(word)
                && let Some(&activity) = ACTIVITIES
                    .iter()
                    .find(|row| row.split('|').any(|verb| verb == action.trim()))
                && account::explicit_actor(name.trim())
            {
                return Some(Request {
                    subject: Subject::new(name.trim())?,
                    activity,
                    detail,
                });
            }
        }
    }
    None
}

fn measure(raw: &str, kind: Detail) -> bool {
    let text = prefix(raw, "for |pendant |durante |selama ").unwrap_or(raw);
    let text = prefix(text, "about |around |approximately ").unwrap_or(text);
    let Some((number, unit)) = text.rsplit_once(' ') else {
        return false;
    };
    let duration = matches!(
        unit,
        "minute"
            | "minutes"
            | "min"
            | "mins"
            | "minutos"
            | "minuten"
            | "minit"
            | "hour"
            | "hours"
            | "hr"
            | "hrs"
            | "heure"
            | "heures"
            | "hora"
            | "horas"
            | "stunde"
            | "stunden"
            | "jam"
    );
    let distance = matches!(
        unit,
        "km" | "kilometer"
            | "kilometers"
            | "kilometre"
            | "kilometres"
            | "kilomètres"
            | "kilómetros"
            | "kilometern"
            | "mile"
            | "miles"
            | "metres"
            | "meters"
            | "m"
    );
    ((kind == Distance && distance) || (kind == Duration && duration))
        && (number.parse::<u32>().is_ok_and(|n| n > 0)
            || interval::small_number(number).is_some()
            || matches!(
                number,
                "fifteen" | "twenty" | "thirty" | "forty" | "fifty" | "sixty"
            ))
}

fn frequency(value: &str) -> bool {
    matches!(
        value,
        "daily"
            | "weekly"
            | "monthly"
            | "every morning"
            | "every evening"
            | "every weekend"
            | "every other day"
    ) || suffix(value, " per week| a week| a day| a month| per month").is_some_and(|n| {
        matches!(n, "once" | "twice")
            || n.strip_suffix(" times").is_some_and(|s| {
                matches!(s, "three" | "four" | "five" | "six" | "seven")
                    || matches!(s.parse::<u8>(), Ok(1..=31))
            })
    })
}

impl Detail {
    fn before_action(self, text: &str) -> Option<&'static str> {
        match self {
            Day | When | Frequency if calendar::recurrence(text) || calendar::frequency(text) => {
                Some("routine_schedule")
            }
            Clock | When
                if text.ends_with(['点', '點', '半'])
                    && interval::time(text.strip_prefix("中午").unwrap_or(text)) =>
            {
                Some("routine_time")
            }
            Place
                if text.strip_prefix('在').is_some_and(|s| {
                    !s.contains(['的', '或', '和', '说', '說', '了', '不', '没', '沒'])
                        && schedule::location(s)
                }) =>
            {
                Some("routine_location")
            }
            _ => None,
        }
    }

    fn value(self, rest: &str) -> Option<&'static str> {
        if let Some(answer) = self.single(rest) {
            return Some(answer);
        }
        if rest.len() > 192 {
            return None;
        }
        // A schedule can qualify a distance or place. Consume both parts,
        // including the second unit, so another action cannot supply either.
        for (at, _) in rest.match_indices(' ').skip(1) {
            let (before, after) = rest.split_at(at);
            if !calendar::recurrence(after) && !frequency(after.trim()) {
                continue;
            }
            let detail = [Distance, Duration, Clock, Place]
                .into_iter()
                .find(|d| d.single(before).is_some())?;
            if detail == self || self == When && detail == Clock {
                return detail.single(before);
            }
            return self.single(after);
        }
        None
    }

    fn single(self, rest: &str) -> Option<&'static str> {
        let bare = rest.trim();
        if bare.is_empty() {
            return None;
        }
        if matches!(self, When | Day | Frequency) && calendar::recurrence(rest) {
            return Some("routine_schedule");
        }
        if matches!(self, When | Clock)
            && prefix(bare, "at |a las |à |um |às |pada pukul ").is_some_and(interval::time)
        {
            return Some("routine_time");
        }
        if self == When && prefix(bare, "on |el |le |am |pada ").is_some_and(dates::valid_date) {
            return Some("routine_date");
        }
        match self {
            Frequency if frequency(bare) => Some("routine_frequency"),
            Duration if measure(bare, self) => Some("routine_duration"),
            Distance if measure(bare, self) => Some("routine_distance"),
            Place
                if prefix(
                    bare,
                    "at |in |near |along |around |en |dans |au |im |em |di ",
                )
                .is_some_and(schedule::place) =>
            {
                Some("routine_location")
            }
            _ => None,
        }
    }
}

impl Request<'_> {
    pub(super) fn locate(&self, title: &str, body: &str) -> Option<Claim> {
        let heading = canonical(title);
        let requested = self.subject.literal();
        let spelling = super::heading(&heading).and_then(|(owner, _)| {
            let super::Owner::Named(name) = owner else {
                return None;
            };
            self.subject.with_title(name, &heading)
        });
        let person = spelling.as_ref().map_or(requested, |s| s.owner);
        let story = canonical(narrative(body).1);
        if !story.contains(person) || !self.activity.split('|').any(|v| story.contains(v)) {
            return None;
        }
        let result = account::inspect(
            body,
            |s| s.split_inclusive(SENTENCE_END),
            |text| {
                let Some(tail) = text.strip_prefix(person) else {
                    return Statement::Other;
                };
                let Some(kind) = self.activity.split('|').find_map(|verb| {
                    if verb.starts_with(crate::lexical::spaceless) {
                        return self.detail.before_action(tail.strip_suffix(verb)?);
                    }
                    let action = prefix(tail, " usually | regularly | normally | typically | ")?;
                    let value = action.strip_prefix(verb)?;
                    self.detail.value(value.starts_with(' ').then_some(value)?)
                }) else {
                    return Statement::Other;
                };
                if qualified(text) {
                    return Statement::Disputed;
                }
                Statement::Direct(kind)
            },
        );
        match result {
            Claim::Direct { .. } => Some(result.attributed(spelling.and_then(|s| s.reason), true)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unambiguous_activities_can_require_a_routine() {
        for q in [
            "where is lee's bike?",
            "when is jo's train?",
            "where is the run?",
            "wann läuft das ticket ab?",
            "wann läuft der film an?",
        ] {
            assert!(request(q).is_none());
        }
        assert!(request("wann läuft nina?").is_some());
    }

    #[test]
    fn a_question_about_a_routine_needs_the_matching_measure() {
        for (question, answer, other) in [
            (
                "how long does ruben jog?",
                "Ruben runs for 40 minutes.",
                "Ruben runs for 10 miles.",
            ),
            (
                "how long does xavier swim?",
                "Xavier nage pendant deux heures.",
                "Xavier nage pendant deux kilomètres.",
            ),
            (
                "where does emma swim?",
                "Emma nage au lac.",
                "Emma swims at noon.",
            ),
            (
                "where does adela swim?",
                "Adela swims at the town pool every Tuesday.",
                "Adela swims in the morning.",
            ),
            (
                "how far does nils run?",
                "Nils jogs 10 km every morning.",
                "Nils jogs 10 minutes on Sundays.",
            ),
            (
                "what day does nalini cycle?",
                "Nalini cycles 11 km on Saturdays.",
                "Nalini cycles for 30 minutes.",
            ),
            (
                "how often does tariq work out?",
                "Tariq exercises twice a week.",
                "Tariq works twice a week.",
            ),
            (
                "what time does mila have lunch?",
                "Mila中午十二点吃午饭。",
                "Mila每天吃早餐。",
            ),
            (
                "rosa星期几唱歌？",
                "Rosa sings every Monday.",
                "Rosa dances every Monday.",
            ),
            (
                "which day does jules cycle?",
                "Jules每周五骑车。",
                "Jules每周五跑步。",
            ),
        ] {
            let asked = request(question).unwrap();
            assert!(asked.locate("Journal", answer).is_some(), "{answer}");
            assert!(asked.locate("Journal", other).is_none(), "{other}");
        }
    }
}
