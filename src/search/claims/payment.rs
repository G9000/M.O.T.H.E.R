//! A payment is one relationship between a payer, a price and a purchase.
//! Bind all three in the same affirmative statement.
use super::{
    Claim, Owner, Subject, TERMS,
    account::{self, Statement},
    canonical, narrative,
    phrasing::{prefix, suffix, without_article},
    qualified, term_row, vocabulary,
};
use unicode_segmentation::UnicodeSegmentation;

pub(super) struct Request<'a> {
    payer: Owner<&'a str>,
    items: &'static str,
    repair: bool,
}

fn noun(s: &str) -> &str {
    without_article(prefix(s, "the |an |un |una |une |den |ein |eine |einen ").unwrap_or(s))
}

fn payer_and_item(q: &str) -> Option<(Owner<&str>, &str)> {
    let q = q
        .trim_start_matches('¿')
        .trim_end_matches(['?', '？'])
        .trim_end();
    if let Some(item) = prefix(q,
        "how much did i pay for |how much did i spend on |cuánto pagué por |combien ai-je payé pour |quanto paguei por |quanto paguei pelo |quanto paguei pela |quanto ho pagato per ")
        .or_else(|| q.strip_prefix("wie viel habe ich für ")?.strip_suffix(" bezahlt"))
    {
        return (item != "it").then_some((Owner::Writer, item));
    }
    let (payer, item) = [
        ("how much did ", " pay for ", ""),
        ("how much did ", " spend on ", ""),
        ("cuánto pagó ", " por ", ""),
        ("combien ", " a payé pour ", ""),
        ("combien ", " a-t-elle payé pour ", ""),
        ("combien ", " a-t-il payé pour ", ""),
        ("quanto ", " pagou por ", ""),
        ("quanto ", " pagou pelo ", ""),
        ("quanto ", " pagou pela ", ""),
        ("wie viel hat ", " für ", " bezahlt"),
        ("quanto ha pagato ", " per ", ""),
    ]
    .iter()
    .find_map(|(start, middle, end)| {
        q.strip_prefix(start)?.strip_suffix(end)?.split_once(middle)
    })?;
    Subject::new(payer)?;
    if payer.split_whitespace().any(|w| {
        !account::explicit_actor(w)
            || matches!(
                w,
                "i" | "my"
                    | "and"
                    | "or"
                    | "y"
                    | "et"
                    | "und"
                    | "e"
                    | "yo"
                    | "je"
                    | "eu"
                    | "ich"
                    | "io"
            )
    }) {
        return None;
    }
    Some((Owner::Named(payer), item))
}

pub(super) fn request(q: &str) -> Option<Request<'_>> {
    clause(q).filter(|r| !r.first_person())
}

pub(super) fn clause(q: &str) -> Option<Request<'_>> {
    let (payer, item) = payer_and_item(q)?;
    let (item, repair) = purchase(item, matches!(payer, Owner::Writer));
    let items = term_row(TERMS, item).or_else(|| vocabulary::lookup(item))?;
    Some(Request {
        payer,
        items,
        repair,
    })
}

// Work on an object and buying that object are different expenses.
fn purchase(text: &str, writer: bool) -> (&str, bool) {
    let noun = |s| {
        let item = noun(s);
        if writer {
            prefix(item, "my |mi |mon |ma |mein |meine |meu |minha |mio |mia ").unwrap_or(item)
        } else {
            item
        }
    };
    let text = noun(text);
    let service = prefix(text,
        "repair of |repairs to |repairing |to repair |reparar |reparación de |reparación del |arreglo de |réparation de |réparation du |faire réparer |faire rénover |rénovation du |reparatur von |reparatur des |conserto do |conserto da |reforma do |reforma da |riparazione del |riparazione della ")
        .or_else(|| suffix(text, " repair| repairs"));
    (noun(service.unwrap_or(text)), service.is_some())
}

fn money(s: &str) -> bool {
    let Some(amount) = prefix(s, "$|€|£|¥|r$|rm|usd |eur |gbp ").or_else(|| {
        suffix(
            s,
            " euros| euro| dollars| dollar| pounds| pesos| reais| ringgit| usd| eur| €|€|£",
        )
    }) else {
        return false;
    };
    let number = amount.trim();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    number.len() <= 16
        && number.split_once(['.', ',']).map_or_else(
            || digits(number),
            |(whole, part)| digits(whole) && matches!(part.len(), 1..=3) && digits(part),
        )
}

impl Request<'_> {
    pub(super) fn first_person(&self) -> bool {
        matches!(self.payer, Owner::Writer)
    }

    pub(super) fn follow_up(q: &str, items: &'static str) -> Option<Self> {
        matches!(
            q.trim_end_matches(['?', '？']).trim(),
            "how much did i pay for it" | "how much did i spend on it"
        )
        .then_some(Self {
            payer: Owner::Writer,
            items,
            repair: false,
        })
    }

    fn matches(&self, rest: &str) -> Option<bool> {
        let item = |s: &str| {
            let (object, repair) = purchase(s, self.first_person());
            self.repair == repair && self.items.split(['\t', '|']).any(|v| v == object)
        };
        let german = if self.first_person() {
            "ich habe "
        } else {
            " hat "
        };
        if let Some(tail) = rest
            .strip_prefix(german)
            .and_then(|s| s.strip_suffix(" bezahlt"))
            && let Some((price, purchase)) = tail.split_once(" für ")
        {
            return money(price).then(|| item(purchase));
        }
        let verbs: &[(&str, &str)] = if self.first_person() {
            &[
                ("i paid ", " for "),
                ("i spent ", " on "),
                ("pagué ", " por "),
                ("yo pagué ", " por "),
                ("j'ai payé ", " pour "),
                ("j’ai payé ", " pour "),
                ("paguei ", " por "),
                ("paguei ", " pelo "),
                ("paguei ", " pela "),
                ("ho pagato ", " per "),
            ]
        } else {
            &[
                (" paid ", " for "),
                (" spent ", " on "),
                (" pagó ", " por "),
                (" a payé ", " pour "),
                (" pagou ", " por "),
                (" pagou ", " pelo "),
                (" pagou ", " pela "),
                (" ha pagato ", " per "),
            ]
        };
        verbs.iter().find_map(|(verb, link)| {
            let (price, purchase) = rest.strip_prefix(verb)?.split_once(link)?;
            money(price).then(|| item(purchase))
        })
    }

    pub(super) fn locate(&self, body: &str) -> Option<Claim> {
        self.inspect(body, false)
    }

    pub(super) fn locate_part(&self, body: &str) -> Option<Claim> {
        self.inspect(body, true)
    }

    fn inspect(&self, body: &str, separate_purchases: bool) -> Option<Claim> {
        let story = canonical(narrative(body).1);
        if matches!(self.payer, Owner::Named(name) if !story.contains(name))
            || self.first_person()
                && !self
                    .items
                    .split(['\t', '|'])
                    .any(|item| story.contains(item))
        {
            return None;
        }
        let result = account::inspect(
            body,
            |s| s.split_sentence_bounds(),
            |text| {
                let clause = text
                    .split_once(", ")
                    .filter(|(s, _)| {
                        prefix(
                            s,
                            "after |après |después de |depois de |depois do |depois da |nach ",
                        )
                        .is_some()
                            && s.split_whitespace().count() <= 4
                    })
                    .map_or(text, |(_, rest)| rest);
                let rest = match self.payer {
                    Owner::Named(name) => {
                        let Some(rest) = clause.strip_prefix(name) else {
                            return Statement::Other;
                        };
                        rest
                    }
                    Owner::Writer => clause,
                };
                let Some(same_purchase) = self.matches(rest) else {
                    let plans = if self.first_person() {
                        "i planned to pay |i might pay |i may pay |i agreed to pay |i intend to pay |i want to pay "
                    } else {
                        " planned to pay | might pay | may pay | agreed to pay | intends to pay | wants to pay "
                    };
                    if prefix(rest, plans).is_some() {
                        return Statement::Disputed;
                    }
                    // A payment for a different item must not be paired
                    // with a separate mention of the requested purchase.
                    if prefix(rest, " paid | spent | pagó | a payé | pagou | ha pagato ").is_some()
                        && !self
                            .items
                            .split(['\t', '|'])
                            .any(|item| crate::search::question::whole_phrase(rest, item))
                    {
                        return Statement::Disputed;
                    }
                    return Statement::Other;
                };
                if !same_purchase && separate_purchases {
                    Statement::Other
                } else if !same_purchase || qualified(text) {
                    Statement::Disputed
                } else {
                    Statement::Direct("purchase_price")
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
    fn a_service_cost_is_distinct_from_the_purchase_price() {
        let repair = request("how much did lucas pay for the bicycle repair?").unwrap();
        let bike = request("how much did lucas pay for the bicycle?").unwrap();
        let receipt = "Lucas pagó 20 euros por la reparación de la bicicleta.";
        assert!(matches!(repair.locate(receipt), Some(Claim::Direct { .. })));
        assert!(matches!(bike.locate(receipt), Some(Claim::Review(_))));
        assert!(matches!(
            repair.locate("Lucas paid £240 for the bike."),
            Some(Claim::Review(_))
        ));
    }

    #[test]
    fn a_service_can_follow_a_time_adjunct() {
        let repair = request("combien lucía a-t-elle payé pour faire rénover le canapé ?").unwrap();
        let sample =
            repair.locate("Depois do desconto, Lucía pagou 450 reais pela reforma do sofá.");
        assert!(matches!(sample, Some(Claim::Direct { .. })), "{sample:?}");
    }

    #[test]
    fn payments_require_a_paid_price_and_the_whole_item() {
        for question in [
            "how much did sam pay for the camera?",
            "¿cuánto pagó sam por la cámara?",
            "wie viel hat sam für die kamera bezahlt?",
        ] {
            let q = request(question).unwrap();
            for body in [
                "Sam paid $12.50 for the camera.",
                "Sam pagó 25 euros por la cámara.",
                "Sam hat 33 Euro für die Kamera bezahlt.",
                "Sam pagou R$ 47 pela câmera.",
            ] {
                assert!(
                    matches!(q.locate(body), Some(Claim::Direct { .. })),
                    "{body}"
                );
            }
            for body in [
                "Sam never paid $5 for the camera.",
                "Sam paid $5 for the camera strap.",
                "Sam paid 12:30 for the camera.",
                "Sam paid 23 euros for the camera. That was incorrect.",
                "Sam paid 44 euros for the camera?",
            ] {
                assert!(
                    !matches!(q.locate(body), Some(Claim::Direct { .. })),
                    "{body}"
                );
            }
        }
    }
}
