//! A journey needs a mode and a destination in the same statement.
//! Treat an unspecified station separately from a railway station.
use super::{
    Claim, SENTENCE_END, Subject, TERMS,
    account::{self, Statement},
    canonical, narrative,
    phrasing::{prefix, without_article},
    qualified, term_row,
};

pub(super) struct Request<'a> {
    person: &'a str,
    destination: &'static str,
    past: bool,
}

fn destination(text: &str) -> Option<&'static str> {
    let noun = without_article(text.strip_prefix("the ").unwrap_or(text));
    if matches!(noun, "station" | "estación") {
        return Some("station|estación");
    }
    let terms = term_row(TERMS, noun)?;
    let label = terms.split(['\t', '|']).next()?;
    const PLACES: &str = "school|university|library|office|shop|community center|playground|park|airport|train station|market|bookstore|museum|movie theater|supermarket|bakery|restaurant|café|pharmacy|post office|bank|hotel|hospital";
    PLACES
        .split('|')
        .any(|place| place == label)
        .then_some(terms)
}

fn route(text: &str) -> Option<(&str, &str)> {
    [" to ", " a ", " al "]
        .iter()
        .find_map(|s| text.split_once(s))
}

pub(super) fn request(q: &str) -> Option<Request<'_>> {
    let q = q
        .trim_start_matches('¿')
        .trim_end_matches(['?', '？'])
        .trim_end();
    let (person, place, past) = if let Some(rest) = prefix(q, "how does |how did ") {
        let (person, place) = [" get to ", " go to ", " travel to "]
            .iter()
            .find_map(|s| rest.split_once(s))?;
        (person, place, q.starts_with("how did "))
    } else {
        let rest = prefix(q, "cómo va |cómo llega |cómo fue |cómo llegó ")?;
        let (person, place) = route(rest)?;
        (
            person,
            place,
            q.starts_with("cómo fue ") || q.starts_with("cómo llegó "),
        )
    };
    Subject::new(person)?;
    if person.split_whitespace().any(|w| {
        !account::explicit_actor(w)
            || matches!(
                w,
                "i" | "yo"
                    | "tú"
                    | "and"
                    | "y"
                    | "or"
                    | "usually"
                    | "normally"
                    | "always"
                    | "hoy"
                    | "ayer"
            )
    }) {
        return None;
    }
    Some(Request {
        person,
        destination: destination(place)?,
        past,
    })
}

fn mode(text: &str) -> bool {
    let word = without_article(prefix(text, "the |an |un ").unwrap_or(text));
    matches!(
        word,
        "tram" | "tramway" | "tranvía" | "ferry" | "ferri" | "coche" | "auto"
    ) || term_row(TERMS, word).is_some_and(|terms| {
        matches!(
            terms.split(['\t', '|']).next(),
            Some(
                "bus" | "train" | "car" | "bicycle" | "motorcycle" | "subway" | "taxi" | "airplane"
            )
        )
    })
}

fn transport_to(tail: &str, past: bool) -> Option<&str> {
    let (self_propelled, takes, goes) = if past {
        (
            "walked to |cycled to |biked to |drove to |caminó a |caminó al ",
            "took |tomó ",
            "went |got |traveled |travelled |fue |llegó ",
        )
    } else {
        (
            "walks to |cycles to |bikes to |drives to |camina a |camina al ",
            "takes |toma ",
            "goes |gets |travels |va |llega ",
        )
    };
    if let Some(place) = prefix(tail, self_propelled) {
        return Some(place);
    }
    if let Some(rest) = prefix(tail, takes) {
        let (vehicle, place) = route(rest)?;
        return mode(vehicle).then_some(place);
    }
    let rest = prefix(tail, goes)?;
    if let Some(place) = prefix(rest, "on foot to |a pie a |a pie al ") {
        return Some(place);
    }
    if let Some(rest) = prefix(rest, "by |en ") {
        let (vehicle, place) = route(rest)?;
        return mode(vehicle).then_some(place);
    }
    let path = prefix(rest, "to |a |al ")?;
    path.strip_suffix(" on foot")
        .or_else(|| path.strip_suffix(" a pie"))
        .or_else(|| {
            let (place, vehicle) = path
                .rsplit_once(" by ")
                .or_else(|| path.rsplit_once(" en "))?;
            mode(vehicle).then_some(place)
        })
}

impl Request<'_> {
    pub(super) fn locate(&self, body: &str) -> Option<Claim> {
        if !canonical(narrative(body).1).contains(self.person) {
            return None;
        }
        let result = account::inspect(
            body,
            |s| s.split_inclusive(SENTENCE_END),
            |text| {
                let Some(tail) = text
                    .strip_prefix(self.person)
                    .and_then(|s| s.strip_prefix(' '))
                else {
                    return Statement::Other;
                };
                if qualified(text) {
                    return Statement::Disputed;
                }
                if transport_to(tail, self.past).and_then(destination) == Some(self.destination) {
                    Statement::Direct("travel_mode")
                } else {
                    Statement::Other
                }
            },
        );
        (!matches!(result, Claim::Review("missing_attribute"))).then_some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_and_destination_stay_with_the_traveler() {
        let q = request("how does sara get to the station?").unwrap();
        let fact = "Sara va en tranvía a la estación.";
        let body = format!("Un día soleado. {fact}");
        let Some(Claim::Direct { start, end, .. }) = q.locate(&body) else {
            panic!()
        };
        assert_eq!(&body[start..end], fact);
        for other in [
            "Sara rides from the station by tram.",
            "Sara goes to the station.",
            "Sara went to the station by bus.",
            "Sara gets to the station by bus or car.",
            "Sara takes the bus to the airport. Eva cycles to the station.",
            "Sara's sister walks to the station.",
            "Sara walks to the station. That was wrong.",
            "Sara walks to the station. Sara drives to the station.",
            "## Details\nSara drives to the station.",
        ] {
            assert!(
                !matches!(q.locate(other), Some(Claim::Direct { .. })),
                "{other}"
            );
        }
        assert!(request("how does sara go to the station on fridays?").is_none());
        assert!(request("how did she get to the school?").is_none());
    }

    #[test]
    fn questions_preserve_tense_and_the_type_of_station() {
        let q = request("¿cómo fue eva a la biblioteca?").unwrap();
        assert!(matches!(
            q.locate("Eva took the bus to the library."),
            Some(Claim::Direct { .. })
        ));
        let q = request("¿cómo va sara a la estación?").unwrap();
        assert!(matches!(
            q.locate("Sara gets to the station by train."),
            Some(Claim::Direct { .. })
        ));
        let q = request("how does sara travel to the railway station?").unwrap();
        assert!(matches!(
            q.locate("Sara va a la estación de tren en metro."),
            Some(Claim::Direct { .. })
        ));
        assert!(q.locate("Sara walks to the station.").is_none());
    }
}
