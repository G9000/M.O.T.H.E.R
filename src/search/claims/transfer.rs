//! Compare both participants of a transfer. Borrowing reverses a loan,
//! while sending an item does not establish its receipt.
use super::{
    Claim, SENTENCE_END, Subject, TERMS,
    account::{self, Statement},
    canonical, narrative,
    phrasing::{prefix, without_article},
    qualified, term_row,
};

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Give,
    Send,
    Lend,
    Borrow,
    Receive,
}

impl Action {
    fn event(self) -> Self {
        if self == Self::Borrow {
            Self::Lend
        } else {
            self
        }
    }

    fn reversed(self) -> bool {
        matches!(self, Self::Borrow | Self::Receive)
    }
}

const VERBS: &[(Action, &str, &str)] = &[
    (Action::Give, " gave ", " to "),
    (Action::Send, " sent ", " to "),
    (Action::Lend, " lent ", " to "),
    (Action::Borrow, " borrowed ", " from "),
    (Action::Receive, " received ", " from "),
    (Action::Give, " a donné ", " à "),
    (Action::Send, " a envoyé ", " à "),
    (Action::Lend, " a prêté ", " à "),
    (Action::Borrow, " a emprunté ", " à "),
    (Action::Receive, " a reçu ", " de "),
    (Action::Give, " le dio ", " a "),
    (Action::Give, " dio ", " a "),
    (Action::Send, " le envió ", " a "),
    (Action::Send, " envió ", " a "),
    (Action::Lend, " le prestó ", " a "),
    (Action::Lend, " prestó ", " a "),
    (Action::Receive, " recibió ", " de "),
];

pub(super) struct Request<'a> {
    event: Action,
    item: &'a str,
    person: &'a str,
    ask_sender: bool,
}

fn participant(name: &str) -> bool {
    const EXCLUDE: &str = "i me my us him them you someone somebody unknown nobody who and or
        the to from maybe perhaps probably apparently allegedly reportedly supposedly
        je moi toi nous vous et qui personne yo tú mí nosotros quién y alguien nadie
        either neither anyone everybody everyone some one";
    Subject::new(name).is_some()
        && name.split_whitespace().all(|w| {
            account::explicit_actor(w) && !EXCLUDE.split_ascii_whitespace().any(|v| v == w)
        })
}

fn item(s: &str) -> &str {
    prefix(s, "the |an |un |une |una ").unwrap_or_else(|| without_article(s))
}

pub(super) fn request(q: &str) -> Option<Request<'_>> {
    let q = q
        .trim_start_matches('¿')
        .trim_end_matches(['?', '？'])
        .trim_end();
    let (action, person, object, ask_sender) = if let Some(rest) = q.strip_prefix("who did ") {
        [
            (Action::Give, " give ", " to"),
            (Action::Send, " send ", " to"),
            (Action::Lend, " lend ", " to"),
            (Action::Borrow, " borrow ", " from"),
            (Action::Receive, " receive ", " from"),
        ]
        .into_iter()
        .find_map(|(verb, middle, end)| {
            let (person, object) = rest.strip_suffix(end)?.split_once(middle)?;
            Some((verb, person, object, verb.reversed()))
        })?
    } else {
        let rest = prefix(q, "who|quién|qui")?;
        VERBS.iter().find_map(|&(verb, middle, link)| {
            let (object, person) = rest.strip_prefix(middle)?.rsplit_once(link)?;
            Some((verb, person, object, !verb.reversed()))
        })?
    };
    let object = item(object);
    if !participant(person)
        || !(1..=5).contains(&object.split_whitespace().count())
        || !object
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, ' ' | '-'))
        || object
            .split_whitespace()
            .any(|w| matches!(w, "my" | "our" | "mi" | "mon" | "ma" | "and" | "or"))
    {
        return None;
    }
    Some(Request {
        event: action.event(),
        item: term_row(TERMS, object).unwrap_or(object),
        person,
        ask_sender,
    })
}

impl Request<'_> {
    fn participants<'a>(&self, text: &'a str) -> Option<(&'a str, &'a str)> {
        VERBS.iter().find_map(|&(verb, middle, link)| {
            if self.event != verb.event() {
                return None;
            }
            let (actor, rest) = text.split_once(middle)?;
            let (object, other) = rest.rsplit_once(link)?;
            if !self.item.split(['\t', '|']).any(|s| s == item(object)) {
                return None;
            }
            let (sender, recipient) = if verb.reversed() {
                (other, actor)
            } else {
                (actor, other)
            };
            let known = if self.ask_sender { recipient } else { sender };
            (known == self.person).then_some((actor, other))
        })
    }

    pub(super) fn locate(&self, body: &str) -> Option<Claim> {
        if !canonical(narrative(body).1).contains(self.person) {
            return None;
        }
        let result = account::inspect(
            body,
            |s| s.split_inclusive(SENTENCE_END),
            |text| {
                let Some((actor, other)) = self.participants(text) else {
                    return Statement::Other;
                };
                if actor == other || !participant(actor) || !participant(other) || qualified(text) {
                    return Statement::Disputed;
                }
                Statement::Direct(if self.ask_sender {
                    "transfer_sender"
                } else {
                    "transfer_recipient"
                })
            },
        );
        if let Claim::Direct { start, end, .. } = result {
            // Check original capitalization so incidental words such as
            // "probably" or "yesterday" cannot extend a participant's name.
            let quote = body
                .get(start..end)?
                .trim()
                .trim_end_matches(['.', '!', '。', '！']);
            let lower = canonical(quote);
            let (left, right) = self.participants(&lower)?;
            let proper =
                |w: &str| w.starts_with(char::is_uppercase) || !w.contains(char::is_lowercase);
            let words = quote.split_whitespace();
            if !words
                .clone()
                .take(left.split_whitespace().count())
                .all(proper)
                || !words
                    .rev()
                    .take(right.split_whitespace().count())
                    .all(proper)
            {
                return Some(Claim::Review("uncertain_account"));
            }
        }
        (!matches!(result, Claim::Review("missing_attribute"))).then_some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loans_preserve_direction_and_original_bytes() {
        let fact = "Ana María le prestó la bicicleta a Jules.";
        let body = format!("Una visita. {fact}");
        for q in [
            "who lent the bike to jules?",
            "who borrowed the bicycle from ana maría?",
            "who did jules borrow the bike from?",
            "who did ana maría lend the bike to?",
            "qui a prêté le vélo à jules ?",
        ] {
            let Some(Claim::Direct { start, end, .. }) = request(q).unwrap().locate(&body) else {
                panic!("{q}");
            };
            assert_eq!(&body[start..end], fact);
        }
        let ask = request("¿quién le prestó la bicicleta a jules?").unwrap();
        assert!(matches!(
            ask.locate("Jules borrowed a bike from Luc."),
            Some(Claim::Direct { .. })
        ));
    }

    #[test]
    fn sender_needs_a_named_participant_and_an_uncontested_transfer() {
        let q = request("who sent the camera to noor?").unwrap();
        assert!(matches!(
            q.locate("Luz a envoyé l’appareil photo à Noor."),
            Some(Claim::Direct { .. })
        ));
        for body in [
            "Noor sent the camera to Luz.",
            "Luz sent the camera to Noora.",
            "Luz sent the wallet to Noor.",
            "Luz gave the camera to Noor.",
            "Noor received the camera from Luz.",
            "She sent the camera to Noor.",
            "Luz might have sent the camera to Noor.",
            "Luz sent the camera to Noor?",
            "Luz sent the camera to Noor. That was incorrect.",
            "Luz sent the camera to Noor. Ravi sent the camera to Noor.",
            "## Details\nLuz sent the camera to Noor.",
        ] {
            assert!(
                !matches!(q.locate(body), Some(Claim::Direct { .. })),
                "{body}"
            );
        }
        assert!(request("who did i give the wallet to?").is_none());
        assert!(request("who lent the camera to me?").is_none());
    }
}
