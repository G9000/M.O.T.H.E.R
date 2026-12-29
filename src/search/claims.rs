//! Independent checks for short multilingual claims. Parse the question and
//! the statement separately. Only a matching owner, object and answer type
//! can corroborate a lead. A glossary entry by itself is never evidence.

use super::{Mode, Query, Record, dialogue};
use serde_json::{Value, json};

mod account;
mod activity;
mod calendar;
mod colour;
mod dates;
mod events;
mod interval;
mod journey;
mod long_form;
mod names;
mod pair;
mod parts;
mod payment;
mod phrasing;
mod pivot;
mod places;
mod preferences;
mod qualification;
mod readings;
mod recurring;
mod retail;
mod routines;
mod schedule;
mod storage;
mod transducer;
mod transfer;
mod transport;
mod vocabulary;
pub(super) use calendar::weekdays;
pub(super) use colour::has_colour;
pub(super) use interval::small_number;
use names::Subject;
pub(super) use names::latin;
pub(super) use parts::Parts;
use phrasing::{Owner, canonical, detail, heading, normalize_question, parse};
pub(super) use qualification::{qualified, withdrawal};

const TERMS: &str = include_str!("concepts.tsv");
const SENTENCE_END: [char; 7] = ['.', '!', '?', '。', '！', '？', '\n'];
#[derive(PartialEq, Eq, Clone, Copy)]
enum Field {
    Name,
    Location,
    Opens,
    Closes,
    Venue,
    Weekday,
    LessonDay,
    When,
    EventDate,
    RescheduledDate,
    EventTime,
    ActivityPlace(places::Activity),
    Recurring(recurring::Role),
    Action(activity::Action),
}

impl Field {
    fn label(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Location => "location",
            Self::Opens => "opening_hours",
            Self::Closes => "closing_hours",
            Self::Venue => "venue",
            Self::EventDate | Self::RescheduledDate | Self::When => "event_date",
            Self::EventTime => "event_time",
            Self::ActivityPlace(_) => "activity_location",
            Self::Weekday | Self::LessonDay | Self::Recurring(_) => "weekday",
            Self::Action(action) => action.label(),
        }
    }
}

pub(super) fn requested_owner(q: &str) -> Option<&str> {
    match parse(q)?.0 {
        Owner::Named(name) => Some(name),
        Owner::Writer => None,
    }
}

const SHORT: usize = 2048;
const JOURNAL: usize = 32 * 1024;

pub(super) fn transcription(latin_name: &str, local: &str) -> bool {
    latin(latin_name)
        && !latin(local)
        && Subject::new(latin_name)
            .and_then(|s| s.align(local))
            .is_some()
}

fn eligible(title: &str, body: &str, max: usize) -> bool {
    title.len() <= 512 && body.len() <= max && !body.trim_start().starts_with(['{', '['])
}

#[derive(Clone, Copy)]
pub(super) enum Requirement {
    None,
    Role,
    Bounded(usize),
}

impl Requirement {
    pub(super) fn applies(self, record: &Record) -> bool {
        record.value["kind"] == "memory"
            && match self {
                Self::None => false,
                Self::Role => true,
                Self::Bounded(max) => eligible(
                    record.value["title"].as_str().unwrap_or_default(),
                    record.value["content"].as_str().unwrap_or_default(),
                    max,
                ),
            }
    }
}

/// A keyword hit can describe a plan, a rejected choice or a different
/// participant. Only require a bounded parser's verdict within its scope.
pub(super) fn requirement(query: &Query) -> Requirement {
    if !can_compare(query) {
        return Requirement::None;
    }
    let q = normalize_question(dialogue::core_question(&query.text));
    if pair::parse(&q).is_some() {
        return Requirement::Bounded(JOURNAL);
    }
    if let Some(request) = Specific::parse(&q) {
        // A free-form description can answer a property without using a
        // short declarative pattern. Only enforce these two checks when
        // the account itself identifies a supported construction.
        if matches!(request, Specific::Colour(_) | Specific::Payment(_)) {
            return Requirement::None;
        }
        return Requirement::Bounded(request.limit());
    }
    if routines::request(&q).is_some()
        || preferences::request(&q).is_some_and(|p| p.requires_check())
    {
        return Requirement::Bounded(SHORT);
    }
    // Even an unrecognized activity needs the right participant.
    match parse(&q) {
        Some((_, _, Field::When)) if q.starts_with("when does ") => Requirement::Bounded(SHORT),
        Some((
            _,
            _,
            Field::Recurring(_)
            | Field::EventDate
            | Field::RescheduledDate
            | Field::EventTime
            | Field::ActivityPlace(_),
        )) => Requirement::Role,
        Some((Owner::Named(_), object, Field::Opens | Field::Closes))
            if retail::Shop::parse(object).is_some() =>
        {
            Requirement::Role
        }
        _ => Requirement::None,
    }
}

enum Specific<'a> {
    Colour(colour::Request<'a>),
    Payment(payment::Request<'a>),
    Journey(journey::Request),
    Decision(long_form::Request),
    Storage(storage::Request<'a>),
    Transfer(transfer::Request<'a>),
    Transport(transport::Request<'a>),
}

impl<'a> Specific<'a> {
    fn limit(&self) -> usize {
        if matches!(self, Self::Decision(_)) {
            JOURNAL
        } else {
            SHORT
        }
    }

    fn parse(q: &'a str) -> Option<Self> {
        journey::request(q)
            .map(Self::Journey)
            .or_else(|| long_form::request(q).map(Self::Decision))
            .or_else(|| storage::request(q).map(Self::Storage))
            .or_else(|| transfer::request(q).map(Self::Transfer))
            .or_else(|| transport::request(q).map(Self::Transport))
            .or_else(|| colour::request(q).map(Self::Colour))
            .or_else(|| payment::request(q).map(Self::Payment))
    }
}

/// A model may find a value even when it belongs to a different owner.
/// Keep the same identity and first-person requirements as direct claims.
pub(super) fn compatible_speaker(q: &str, statement: &str, owner_statement: bool) -> bool {
    let normalized = normalize_question(q);
    match parse(&normalized) {
        Some((Owner::Writer, ..)) => owner_statement,
        Some((Owner::Named(requested), ..)) => {
            let Some(person) = Subject::new(requested) else {
                return false;
            };
            let text = canonical(statement);
            super::question::whole_phrase(&text, requested)
                || super::working::words(&text).any(|word| person.align(word).is_some())
        }
        None => true,
    }
}

/// An overlap consisting entirely of an owner and an object cannot answer a
/// request for its name. Reuse the direct-claim grammar even with a generic title.
pub(super) fn only_subject_and_object(q: &str, matched: &[String], body: &str) -> bool {
    let normalized = normalize_question(q);
    let Some((owner, object, Field::Name)) = parse(&normalized) else {
        return false;
    };
    let Owner::Named(name) = owner else {
        return false;
    };
    if !matched.iter().all(|t| {
        super::working::words(name)
            .chain(super::working::words(object))
            .any(|w| w == t)
    }) {
        return false;
    }
    let entry = term_row(TERMS, object).unwrap_or(object);
    !narrative(body).1.split_inclusive(SENTENCE_END).any(|s| {
        matches!(
            assertion(s, Owner::Named(name), entry, object, Field::Name, false),
            Assertion::Direct
        )
    })
}

fn valid_name(value: &str) -> bool {
    let value = value.split(',').next().unwrap_or("").trim();
    !value.is_empty()
        && !value.ends_with(['吗', '嗎', '吧', '呢'])
        && !matches!(
            value,
            "unknown"
                | "unverified"
                | "unconfirmed"
                | "unavailable"
                | "unnamed"
                | "undisclosed"
                | "unspecified"
                | "tba"
                | "pending"
                | "undecided"
                | "something"
                | "someone"
                | "tbd"
                | "unclear"
                | "inconnu"
                | "inconnue"
                | "desconocido"
                | "desconhecido"
                | "unbekannt"
                | "belum"
                | "tiada"
                | "อะไร"
                | "ที่ไหน"
                | "ยังไม่ทราบ"
                | "未定"
                | "未知"
                | "不详"
                | "不詳"
                | "不知道"
                | "不清楚"
                | "待定"
                | "什么"
                | "什麼"
                | "不明"
                | "미정"
        )
        && value.chars().all(names::letter)
}

fn says(rest: &str, field: Field) -> bool {
    match field {
        Field::Action(_)
        | Field::Recurring(_)
        | Field::When
        | Field::EventDate
        | Field::RescheduledDate
        | Field::EventTime
        | Field::ActivityPlace(_) => false,
        Field::Opens | Field::Closes => schedule::hours(rest, field),
        Field::Venue => schedule::venue(rest),
        Field::Weekday | Field::LessonDay => calendar::weekday(rest),
        Field::Name => [
            " is called ",
            " is named ",
            "'s name is ",
            " se llama ",
            " s'appelle ",
            " s’appelle ",
            " se chama ",
            " heißt ",
            " bernama ",
            "ชื่อ",
            "叫",
            "的名字是",
            "の名前は",
            "의 이름은 ",
        ]
        .iter()
        .filter_map(|s| rest.strip_prefix(s))
        .any(valid_name),
        Field::Location => {
            if calendar::weekday(rest) {
                return false;
            }
            let korean = ["는 ", "은 "]
                .iter()
                .filter_map(|p| rest.strip_prefix(p))
                .any(|s| s.strip_suffix("에 있다").is_some_and(valid_name));
            let japanese = rest.strip_prefix('は').is_some_and(|s| {
                ["にある", "にあります"]
                    .iter()
                    .filter_map(|end| s.strip_suffix(end))
                    .any(valid_name)
            });
            korean
                || japanese
                || phrasing::prefix(rest, concat!(
                    " is under | is underneath | is beside | is behind | is inside | is next to |",
                    " está debajo de | está dentro de | está junto a | est dans | est sous | est derrière |",
                    " is on the | is in the | is at the "
                )).is_some_and(schedule::place)
                || [
                    " is in ",
                    " is at ",
                    " is located in ",
                    " is located at ",
                    " está en ",
                    " est à ",
                    " fica em ",
                    " ist in ",
                    " terletak di ",
                    " berada di ",
                    "อยู่ที่",
                    "在",
                ]
                .iter()
                .filter_map(|s| rest.strip_prefix(s))
                .any(|place| {
                    let noun =
                        phrasing::without_article(place.strip_prefix("the ").unwrap_or(place));
                    valid_name(place) || term_row(TERMS, noun).is_some()
                })
        }
    }
}

struct Property<'a> {
    subject: Owner<Subject<'a>>,
    entry: &'a str,
    field: Field,
    shop: Option<retail::Shop<'a>>,
}

impl Property<'_> {
    fn limit(&self) -> usize {
        if matches!(self.subject, Owner::Named(_)) && self.entry.contains('\t') {
            JOURNAL
        } else {
            SHORT
        }
    }

    fn find(&self, title: &str, body: &str) -> Option<Claim> {
        if body.len() <= SHORT {
            return locate(self, title, body);
        }
        // Keep the short-account limit for structured properties. A journal
        // with a general heading must establish the full relationship in
        // its narrative, with every statement inside the inspection limit.
        if heading(&canonical(title)).is_some_and(|(_, topic)| {
            term_row(TERMS, topic).is_some() || schedule::lesson(topic).is_some()
        }) || narrative(body)
            .1
            .split_inclusive(SENTENCE_END)
            .any(|s| s.len() > SHORT)
        {
            return None;
        }
        account::standalone(self, body)
    }
}

fn term_row<'a>(terms: &'a str, object: &str) -> Option<&'a str> {
    terms
        .lines()
        .find(|row| row.split(['\t', '|']).any(|w| w == object))
}

fn property<'a>(terms: &'a str, query: &'a str) -> Option<Property<'a>> {
    parse_property(terms, query, Subject::new)
}

fn parse_property<'a>(
    terms: &'a str,
    query: &'a str,
    named: fn(&'a str) -> Option<Subject<'a>>,
) -> Option<Property<'a>> {
    let (subject, object, field) = parse(query)?;
    let subject = match subject {
        Owner::Writer => Owner::Writer,
        Owner::Named(name) if matches!(field, Field::Name | Field::Location) => {
            Owner::Named(named(name)?)
        }
        Owner::Named(name) => Owner::Named(Subject::new(name)?),
    };
    let (object, field) = match (field, schedule::lesson(object)) {
        (Field::Weekday, Some(activity)) => (activity, Field::LessonDay),
        _ => (object, field),
    };
    let shop =
        if matches!(field, Field::Opens | Field::Closes) && matches!(subject, Owner::Named(_)) {
            retail::Shop::parse(object)
        } else {
            None
        };
    let entry = term_row(terms, object)
        .or_else(|| match field {
            Field::ActivityPlace(_)
            | Field::LessonDay
            | Field::Recurring(recurring::Role::Learner) => vocabulary::lookup(object),
            _ => None,
        })
        .or_else(|| shop.map(|_| object))
        .or_else(|| {
            let minimum = if matches!(field, Field::Recurring(_)) {
                1
            } else {
                2
            };
            (!matches!(field, Field::Action(_) | Field::LessonDay)
                && (minimum..=48).contains(&object.chars().count())
                && object.chars().all(names::letter))
            .then_some(object)
        })?;
    Some(Property {
        subject,
        entry,
        field,
        shop,
    })
}

#[derive(Debug)]
pub(crate) enum Claim {
    Direct {
        start: usize,
        end: usize,
        kind: &'static str,
        name_match: Option<&'static str>,
    },
    Unconfirmed(&'static str),
    Review(&'static str),
}

impl Claim {
    pub(super) fn citation(&self) -> Result<Value, &'static str> {
        match self {
            Self::Direct {
                start, end, kind, ..
            } => Ok(json!({
                "kind":kind, "source":"content", "startByte":start, "endByte":end
            })),
            Self::Unconfirmed(_) => Err("missing_name"),
            Self::Review(reason) => Err(reason),
        }
    }
}

/// Only the narrative can make a claim. Keep a slice of the original so
/// offsets in the citation still refer to the full stored UTF-8 content.
pub(super) fn narrative(body: &str) -> (usize, &str) {
    let text = super::without_source_credit(body.trim_start());
    let text = if text.starts_with("Source:") {
        text.split_once('\n').map_or("", |(_, rest)| rest)
    } else {
        text
    };
    let mut len = 0;
    for line in text.split_inclusive('\n') {
        if line.trim() == "## Details" {
            break;
        }
        len += line.len();
    }
    (body.len() - text.len(), &text[..len])
}

enum Assertion {
    Other,
    IntroducesPlace,
    RefersBack,
    Direct,
    Disputed,
}

fn assertion(
    sentence: &str,
    owner: Owner<&str>,
    entry: &str,
    topic: &str,
    field: Field,
    previous: bool,
) -> Assertion {
    let raw = sentence.trim().trim_end_matches(['.', '。', '!', '！']);
    let lower = canonical(raw);
    if previous && withdrawal(&lower) {
        return Assertion::Disputed;
    }
    let text = lower.strip_prefix("correction: ").unwrap_or(&lower);
    let direct = detail(text, owner, entry);
    let found = match (field, owner, direct) {
        (Field::Name, Owner::Named(name), None) => {
            let Some((_, rest)) = text
                .strip_prefix(name)
                .and_then(|s| phrasing::has_item(s, entry))
            else {
                return Assertion::Other;
            };
            let Some(value) = phrasing::prefix(
                rest,
                concat!(
                    " named | called | que se llama | llamado | llamada | qui s'appelle | qui s’appelle |",
                    " namens | chamado | chamada | bernama |叫"
                ),
            ) else {
                return Assertion::Disputed;
            };
            if !valid_name(value) {
                return Assertion::Disputed;
            }
            true
        }
        (
            Field::Location,
            _,
            Some(
                " is at risk" | " is at stake" | " is on sale" | " is on loan" | " is on display"
                | " is in use" | " is in trouble" | " está en oferta" | " está en venta"
                | " est en panne",
            ),
        ) => {
            return Assertion::Disputed;
        }
        (Field::Action(action), Owner::Named(name), _) => action.confirms(text, name, entry),
        (_, _, Some(rest)) => says(rest, field),
        (Field::Venue, Owner::Named(name), _) => schedule::hosts(text, name, topic),
        (Field::Opens | Field::Closes, Owner::Named(name), _) => {
            if let Some(rest) = text.strip_prefix("it").filter(|s| s.starts_with(' ')) {
                if previous && qualified(rest) {
                    return Assertion::Disputed;
                }
                if says(rest, field) {
                    return Assertion::RefersBack;
                }
            }
            if schedule::introduces(raw, name, topic) && !qualified(text) {
                return Assertion::IntroducesPlace;
            }
            false
        }
        _ => false,
    };
    if (direct.is_some() || found) && qualified(text) {
        Assertion::Disputed
    } else if found {
        Assertion::Direct
    } else {
        Assertion::Other
    }
}

fn locate(property: &Property<'_>, original_title: &str, body: &str) -> Option<Claim> {
    let Property {
        ref subject,
        entry,
        field,
        shop,
    } = *property;
    let title = canonical(original_title);
    if let (Field::Recurring(role), Owner::Named(name)) = (field, subject) {
        return recurring::locate(role, name, entry, &title, body);
    }
    let Some((label, topic)) = heading(&title) else {
        return account::standalone(property, body);
    };
    // A preposition in a journal title can resemble possession. Only
    // fall back when the heading describes no known object or lesson.
    let journal = || {
        if term_row(TERMS, topic).is_none() && schedule::lesson(topic).is_none() {
            account::standalone(property, body)
        } else {
            None
        }
    };
    if let (Some(business), Owner::Named(requested), Owner::Named(local)) = (shop, subject, label) {
        return business.locate(field, requested, local, topic, &title, body);
    }
    if let (Field::ActivityPlace(activity), Owner::Named(person), Owner::Named(local)) =
        (field, subject, label)
    {
        if !entry.split(['\t', '|']).any(|term| topic.contains(term)) {
            return journal();
        }
        return Some(account::named(
            person,
            local,
            person.in_claim(local, &title),
            |owner| places::locate(body, owner, entry, activity),
        ));
    }
    let noun = if field == Field::LessonDay {
        schedule::lesson(topic)
    } else {
        Some(topic)
    };
    let on_topic = entry.split(['\t', '|']).any(|term| Some(term) == noun);
    let event = matches!(
        field,
        Field::When | Field::EventDate | Field::RescheduledDate | Field::EventTime
    );
    if event && !on_topic {
        return journal();
    }
    let scheduled = matches!(
        field,
        Field::Opens | Field::Closes | Field::Venue | Field::Weekday | Field::LessonDay
    );
    let (mut end, story) = narrative(body);
    let describes = |owner| {
        story.split_inclusive(SENTENCE_END).any(|sentence| {
            let text = canonical(sentence.trim_start());
            let text = text.strip_prefix("correction: ").unwrap_or(&text);
            detail(text, owner, topic).is_some()
                || matches!(
                    assertion(sentence, owner, entry, topic, field, false),
                    Assertion::Direct | Assertion::IntroducesPlace | Assertion::Disputed
                )
        })
    };
    if !on_topic && (scheduled || matches!(subject, Owner::Writer)) {
        let conflicting_lesson = field == Field::LessonDay && noun.is_some() && describes(label);
        return conflicting_lesson.then_some(Claim::Review("missing_topic"));
    }
    // A heading alone cannot invalidate an independent match in the story.
    // A conflicting statement about the requested object can.
    let conflict = || {
        (on_topic
            && (describes(label) || matches!(subject, Owner::Writer) && describes(Owner::Writer)))
        .then_some(Claim::Review("missing_name"))
    };
    let (owner, name_match, confirmed) = match (subject, label) {
        (Owner::Writer, Owner::Writer) => (Owner::Writer, None, true),
        (Owner::Named(name), Owner::Named(label)) => {
            match name.in_claim(label, &title).or_else(|| {
                if event {
                    name.first_component(label, original_title)
                } else {
                    None
                }
            }) {
                Some(s) => (Owner::Named(s.owner), s.reason, true),
                None if on_topic && name.uses_different_script(label) => {
                    (Owner::Named(label), None, false)
                }
                None => return conflict(),
            }
        }
        _ => return conflict(),
    };
    if event {
        return Some(dates::locate(body, owner, entry, field).attributed(name_match, confirmed));
    }
    let entry = if field == Field::LessonDay {
        topic
    } else {
        entry
    };
    let mut clue = None;
    let mut introduced = None;
    for sentence in story.split_inclusive(SENTENCE_END) {
        end += sentence.len();
        let at = end - sentence.trim_start().len();
        let prior = introduced.take();
        let start = match assertion(sentence, owner, entry, topic, field, clue.is_some()) {
            Assertion::Other => continue,
            Assertion::Disputed => return Some(Claim::Review("uncertain_account")),
            Assertion::IntroducesPlace => {
                introduced = Some(at);
                continue;
            }
            Assertion::RefersBack if prior.is_none() && clue.is_none() => continue,
            Assertion::RefersBack => prior.unwrap_or(at),
            Assertion::Direct => at,
        };
        if clue.is_some() {
            return Some(Claim::Review("uncertain_account"));
        }
        clue = Some(if confirmed {
            Claim::Direct {
                start,
                end,
                kind: field.label(),
                name_match,
            }
        } else {
            Claim::Unconfirmed(field.label())
        });
    }
    clue.or_else(|| {
        (on_topic || matches!(field, Field::Action(_)))
            .then_some(Claim::Review("missing_attribute"))
    })
}

#[cfg(test)]
fn check(
    terms: &str,
    query: &str,
    title: &str,
    body: &str,
) -> Option<(usize, usize, &'static str)> {
    match locate(&property(terms, &normalize_question(query))?, title, body)? {
        Claim::Direct {
            start, end, kind, ..
        } => Some((start, end, kind)),
        Claim::Review(_) | Claim::Unconfirmed(_) => None,
    }
}

fn can_compare(query: &Query) -> bool {
    query.mode == Mode::Hybrid
        && query.text.len() <= 512
        && !query.is_identifier()
        && !super::tokens(&query.text)
            .any(|t| super::identifier(t) && t.contains(|c: char| c.is_ascii_digit()))
}

/// Match a complete statement even when the query and account use different
/// words for the object. Only compare sources inside this authorized search.
pub(crate) fn include_cross_language(query: &Query, records: &mut [Record]) {
    if !can_compare(query) {
        return;
    }
    let question = dialogue::core_question(&query.text);
    let lower = normalize_question(question);
    if let Some(parts) = pair::parse(&lower) {
        pair::include(query, records, parts);
        return;
    }
    let matched = match Specific::parse(&lower) {
        Some(request) => {
            let first_person = matches!(&request, Specific::Storage(item) if item.first_person());
            include_direct_claims(
                query,
                records,
                request.limit(),
                first_person,
                |title, body| match &request {
                    Specific::Journey(trip) => trip.parse(title, body),
                    Specific::Decision(decision) => Some((decision.locate(title, body)?, None)),
                    Specific::Storage(item) => Some((item.locate(body)?, None)),
                    Specific::Transfer(exchange) => Some((exchange.locate(body)?, None)),
                    Specific::Transport(trip) => Some((trip.locate(body)?, None)),
                    Specific::Colour(colour) => Some((colour.locate(body)?, None)),
                    Specific::Payment(payment) => Some((payment.locate(body)?, None)),
                },
            )
        }
        None => property(TERMS, &lower).is_some_and(|request| {
            include_direct_claims(
                query,
                records,
                request.limit(),
                matches!(request.subject, Owner::Writer),
                |t, b| Some((request.find(t, b)?, None)),
            )
        }),
    };
    if matched {
        return;
    }
    if let Some(preference) = preferences::request(&lower)
        && include_direct_claims(query, records, SHORT, preference.first_person(), |_, b| {
            Some((preference.screen(b)?, None))
        })
    {
        return;
    }
    if let Some(activity) = routines::request(&lower)
        && include_direct_claims(query, records, SHORT, false, |t, b| {
            Some((activity.locate(t, b)?, None))
        })
    {
        return;
    }
    // Never let a looser event match overrule a specialised parser's veto.
    if let Some(event) = events::request(question, &lower)
        && !records
            .iter()
            .any(|r| matches!(r.support, Some(dialogue::Support::Claim(_))))
        && include_direct_claims(query, records, SHORT, false, |_, b| {
            Some((event.locate(b)?, None))
        })
    {
        return;
    }
    super::translated::include_translated_leads(query, records, &lower);
}

fn include_direct_claims(
    query: &Query,
    records: &mut [Record],
    max: usize,
    first_person: bool,
    inspect: impl Fn(&str, &str) -> Option<(Claim, Option<String>)>,
) -> bool {
    let mut matches = 0;
    let mut routes = 0;
    let mut venue = None;
    let mut destination = None;
    for r in records.iter_mut().filter(|r| query.includes(r)) {
        if r.value["kind"] != "memory" {
            continue;
        }
        let title = r.value["title"].as_str().unwrap_or_default();
        let body = r.value["content"].as_str().unwrap_or_default();
        if !eligible(title, body, max) {
            continue;
        }
        if let Some((mut account, place)) = inspect(title, body) {
            if first_person && r.value["basis"] != "owner_statement" {
                account = Claim::Review("unverified_speaker");
            } else if !matches!(
                r.value["basis"].as_str(),
                Some("owner_statement" | "source")
            ) {
                account = Claim::Review("inferred_account");
            } else if let Claim::Direct { kind, .. } = account {
                r.literal = true;
                if kind == "transport_route" {
                    routes += 1;
                    destination = place;
                } else {
                    matches += 1;
                    venue = place;
                }
            }
            r.support = Some(dialogue::Support::Claim(account));
        }
    }
    for r in records {
        match &mut r.support {
            Some(dialogue::Support::Claim(account @ Claim::Direct { .. })) => {
                let route = matches!(
                    account,
                    Claim::Direct {
                        kind: "transport_route",
                        ..
                    }
                );
                if matches > 1 || route && routes > 1 {
                    *account = Claim::Review("multiple_accounts")
                } else if route && destination.is_some() && destination != venue {
                    *account = Claim::Review("missing_topic")
                }
            }
            Some(dialogue::Support::Claim(Claim::Unconfirmed(_))) if matches == 0 => {
                r.literal = true
            }
            _ => {}
        }
    }
    matches > 0 || routes > 0
}

pub(super) fn corroborate(record: &super::Record, q: &str) -> Option<Value> {
    let title = record.value["title"].as_str()?;
    let body = record.value["content"].as_str()?;
    if record.value["basis"] == "model_inference"
        || body.len() > 2048
        || title.len() > 512
        || q.len() > 512
        || body.trim_start().starts_with(['{', '['])
    {
        return None;
    }
    let question = normalize_question(q);
    let request = property(TERMS, &question)?;
    if matches!(request.subject, Owner::Writer) && record.value["basis"] != "owner_statement" {
        return None;
    }
    locate(&request, title, body)?.citation().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_standalone_retraction_takes_precedence_over_an_earlier_statement() {
        let q = "What is Iwan's dog named?";
        for (title, fact, retraction) in [
            (
                "Iwan's dog",
                "Iwan's dog is called Bolt.",
                "That description was incorrect.",
            ),
            (
                "El perro de Iwan",
                "El perro de Iwan se llama Oro.",
                "Eso es falso.",
            ),
            (
                "Le chien de Iwan",
                "Le chien de Iwan s'appelle Pomme.",
                "C’était une erreur.",
            ),
            ("Iwanの犬", "Iwanの犬の名前はユキ。", "それは間違いでした。"),
            ("Iwan的狗", "Iwan的狗叫旺旺。", "这条信息有误。"),
            ("Iwan의 개", "Iwan의 개의 이름은 봄.", "그건 틀렸어요."),
            (
                "Anjing milik Iwan",
                "Anjing milik Iwan bernama Bintang.",
                "Itu tidak benar.",
            ),
            ("สุนัขของIwan", "สุนัขของIwanชื่อดาว", "ข้อมูลนี้ผิด"),
            (
                "Der Hund von Iwan",
                "Der Hund von Iwan heißt Rex.",
                "Das stimmt nicht.",
            ),
            (
                "O cão de Iwan",
                "O cão de Iwan se chama Figo.",
                "Isso estava errado.",
            ),
        ] {
            assert!(check(super::TERMS, q, title, fact).is_some(), "{fact}");
            let story = format!("{fact}\n{retraction}");
            assert!(check(super::TERMS, q, title, &story).is_none(), "{story}");
        }
        let fact = "Correction: Iwan's dog is called Velvet.";
        let corrected = format!("{fact} The earlier spelling was wrong.");
        assert_eq!(
            check(super::TERMS, q, "Iwan's dog", &corrected),
            Some((0, fact.len(), "name"))
        );
        assert!(
            check(
                super::TERMS,
                q,
                "Iwan's dog",
                "Iwan's dog is named Unconfirmed."
            )
            .is_none()
        );
    }

    #[test]
    fn unrelated_headings_cannot_override_independent_word_or_passage_matches() {
        for (query, title, note) in [
            (
                "Where is Maya's dog?",
                "Luca's dog",
                "While we were looking for Luca's pet, Maya took her dog to the park.",
            ),
            (
                "What day is Bruno's meeting?",
                "Tariq's meeting",
                "Bruno and Tariq agreed to hold Bruno's meeting on Tuesday.",
            ),
            (
                "Where is my violin?",
                "Lotte's violin",
                "I stored my violin in the case next to hers.",
            ),
            (
                "Where is my bicycle?",
                "Tina's house",
                "I left my bicycle in her shed.",
            ),
            (
                "Where is Julia's cat?",
                "The weekend",
                "Julia took the cat to the vet.",
            ),
            (
                "Where is Kota's rehearsal held?",
                "Kota's diary",
                "Kota rehearses at the village hall.",
            ),
            (
                "What day is Lynn's lesson?",
                "Lynn's new teacher",
                "Lynn has swimming lessons every Monday.",
            ),
        ] {
            let normalized = normalize_question(query);
            let property = property(super::TERMS, &normalized).expect("recognized question");
            assert!(super::locate(&property, title, note).is_none(), "{title}");
        }
    }

    #[test]
    fn a_claim_about_a_different_subject_still_blocks_a_coincidental_match() {
        let request = property(super::TERMS, "where is moa's dog?").unwrap();
        for statement in [
            "Mona's dog is in Paris.",
            "Mona's dog is at home with Moa.",
            "Mona's dog was last seen in the park.",
        ] {
            assert!(matches!(
                locate(&request, "Mona's dog", statement),
                Some(Claim::Review("missing_name"))
            ));
        }
    }

    #[test]
    fn vocabulary_is_a_partition_of_complete_terms() {
        let mut seen = std::collections::HashMap::new();
        for (index, row) in super::TERMS.lines().enumerate() {
            assert_eq!(row.split('\t').count(), 10);
            for term in row.split(['\t', '|']) {
                assert!(!term.is_empty() && term.trim() == term);
                assert_eq!(term, term.to_lowercase());
                assert_eq!(*seen.entry(term).or_insert(index), index, "{term}");
            }
        }
    }

    const TERMS: &str = "boat\tbarco\tbateau\tboot\tbarco\t船\t船\t배\nshop\ttienda\tmagasin\tladen\tloja\t店\t商店\t가게";

    #[test]
    fn corroboration_requires_the_whole_relation() {
        let ask = |q, body| check(TERMS, q, "Sora's diary", body);
        let q = "ソラの船の名前は何ですか？";
        let claim = "Sora's boat is called Indigo.";
        assert_eq!(ask(q, claim), Some((0, claim.len(), "name")));
        assert_eq!(ask("Sora 的船叫什么名字？", claim), ask(q, claim));
        for text in [
            "Sora's shop is named Topaz.",
            "Sora's boat was expensive.",
            "Sora's boat is not named Indigo.",
            "Sora's boat is named Indigo?",
            "Sora's boat is named Indigo. Sora's boat is called Ruby.",
            "Sora likes sailing. Gina's boat is called Indigo.",
            "Sora's boat is named Indigo but that was an error.",
            "Sora's boat is named Indigo, but the entry was wrong.",
            "Sora's boat is named Unknown.",
            "Sora's boat is named.",
        ] {
            assert_eq!(ask(q, text), None, "{text}");
        }
        for question in [
            "ソラの店の名前は何ですか？",
            "ミキの船の名前は何ですか？",
            "ソラの船の色は何ですか？",
            "ソラの古い船の名前は何ですか？",
        ] {
            assert_eq!(ask(question, claim), None);
        }
    }

    #[test]
    fn property_words_and_subject_order_are_independent_of_the_answer_language() {
        let title = "El barco de Naoko";
        let body = "昨日。El barco de Naoko se llama Azul.";
        for question in [
            "What is Naoko's boat named?",
            "Naoko的船叫什么 이름？",
            "Comment s’appelle le bateau de Naoko ?",
            "¿Cómo se llama el barco de Naoko?",
        ] {
            assert_eq!(
                check(TERMS, question, title, body),
                Some(("昨日。".len(), body.len(), "name")),
                "{question}"
            );
        }
        for bad in [
            "El barco de Naoko no se llama Azul.",
            "El barco de Naokomi se llama Azul.",
            "La tienda de Naoko se llama Azul.",
            "El barco de Naoko se llama Azul. Naoko's boat is not called Azul.",
            "El barco de Naoko se llama Azul. Naoko's boat is called Amber.",
        ] {
            assert_eq!(
                check(TERMS, "What is Naoko's boat named?", title, bad),
                None,
                "{bad}"
            );
        }
        let location = "Naokoの店は東京にあります。";
        assert_eq!(
            check(TERMS, "Où est le magasin de Naoko ?", "Naokoの店", location),
            Some((0, location.len(), "location"))
        );
        assert_eq!(
            check(
                TERMS,
                "Where is Naoko's shop?",
                "Naokoの店",
                "Naokoの店は東京にありません。"
            ),
            None
        );
    }

    #[test]
    fn the_name_must_modify_the_requested_pet() {
        let q = "What is Lena's cat called?";
        for text in [
            "Lena has a cat named Moon.",
            "Lena tiene una gata que se llama Luna.",
            "Lena a un chat qui s'appelle Lune.",
            "Lena有一只猫叫月亮。",
        ] {
            assert_eq!(
                check(super::TERMS, q, "Journal", text),
                Some((0, text.len(), "name")),
                "{text}"
            );
        }
        for text in [
            "Lena has a cat and a dog named Moon.",
            "Lena has a catamaran named Moon.",
            "Lena has a cat called something.",
            "Lena has a cat called Moon. That was wrong.",
            "Lena has a cat named Moon. Lena has a cat named Milo.",
            "Lena has a pet named Milo.",
        ] {
            assert!(check(super::TERMS, q, "Journal", text).is_none(), "{text}");
        }
    }

    #[test]
    fn locations_require_a_direct_locative_and_matching_subject() {
        let query = "지민 shop은 어디에 있어?";
        let ask = |body| check(TERMS, query, "지민의 가게", body);
        let text = "지민의 가게는 서울에 있다.";
        assert_eq!(ask(text), Some((0, text.len(), "location")));
        assert!(ask("지민의 가게는 작다.").is_none());
        assert!(ask("지민의 배는 서울에 있다.").is_none());
        assert!(ask("정민의 가게는 서울에 있다.").is_none());
        assert!(ask("지민의 가게는 서울에 없다.").is_none());
    }
}
