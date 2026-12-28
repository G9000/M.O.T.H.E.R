//! Decisions inside project journals and meeting minutes. A heading may
//! identify the project, but the decision and its value must occur together.

use super::{
    Claim, SENTENCE_END, TERMS, calendar, canonical, narrative,
    phrasing::{normalize_question, prefix, suffix},
    qualified, term_row, withdrawal,
};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
enum Detail {
    Tiles,
    Paint,
    Charge(&'static str),
}

pub(super) struct Request {
    context: Option<&'static str>,
    object: String,
    detail: Detail,
}

fn one_of(text: &str, terms: &str) -> bool {
    terms.split('|').any(|term| term == text)
}

fn entry(word: &str, rows: &[&'static str]) -> Option<&'static str> {
    rows.iter().copied().find(|terms| one_of(word, terms))
}

fn contains(text: &str, terms: &str) -> bool {
    text.split(|c: char| !c.is_alphabetic())
        .any(|w| one_of(w, terms))
}

const PROJECTS: &[&str] = &[
    "cottage|小屋",
    "house|房子",
    "apartment|flat|公寓",
    "barge|péniche",
    "ship|navire",
    "boat|bateau",
];

fn finish(subject: &str, detail: Detail) -> Option<Request> {
    let mut subject = subject.strip_prefix("the ").unwrap_or(subject);
    let mut context = None;
    for &project in PROJECTS {
        if let Some(rest) = prefix(subject, project)
            && (rest.starts_with(' ') || subject.starts_with(crate::lexical::spaceless))
        {
            context = Some(project);
            subject = rest.trim_start().trim_start_matches('的');
            break;
        }
    }
    let object = if let Some(part) = entry(
        subject,
        &[
            "hull|coque",
            "deck|pont",
            "roof|toit",
            "door|porte",
            "facade|façade",
        ],
    ) {
        if !matches!(detail, Detail::Paint) {
            return None;
        }
        part.to_owned()
    } else {
        let (room, surface) = [
            ("floor", "floor|地板|地面"),
            ("wall", "wall|墙面|牆面"),
            ("ceiling", "ceiling|天花板"),
        ]
        .into_iter()
        .find_map(|(part, endings)| Some((suffix(subject, endings)?, part)))?;
        let room = term_row(TERMS, room.trim_end().trim_end_matches('的'))?
            .split(['\t', '|'])
            .next()?;
        if !matches!(room, "kitchen" | "bedroom" | "bathroom" | "office") {
            return None;
        }
        format!("{room} {surface}")
    };
    Some(Request {
        context,
        object,
        detail,
    })
}

fn repair(asset: &str, unit: &str) -> Option<Request> {
    let object = entry(
        asset,
        &[
            "elevator|lift|ascensor|엘리베이터|승강기",
            "roof|tejado|지붕",
            "door|puerta|문",
            "stairs|escalera|계단",
            "boiler|caldera|보일러",
        ],
    )?;
    let unit = entry(
        unit,
        &[
            "household|home|vivienda|hogar|집집마다|가구마다|가구당",
            "person|persona|한 사람당|1인당",
            "owner|propietario|소유자마다",
        ],
    )?;
    Some(Request {
        context: None,
        object: object.to_owned(),
        detail: Detail::Charge(unit),
    })
}

pub(super) fn request(question: &str) -> Option<Request> {
    let q = normalize_question(question);
    let q = q
        .trim_start_matches('¿')
        .trim_end_matches(['?', '？'])
        .trim_end();
    let which = prefix(q, "what |which ");
    if let Some(rest) = which.and_then(|s| prefix(s, "colour was |color was ")) {
        let target = suffix(rest, " finally painted| painted")
            .or_else(|| prefix(rest, "chosen for |selected for "))?;
        return finish(target, Detail::Paint);
    }
    if let Some(target) =
        which.and_then(|s| prefix(s, "tiles were chosen for |tiles did they choose for "))
    {
        return finish(target, Detail::Tiles);
    }
    if let Some(head) = suffix(q, "什么瓷砖|什麼瓷磚|哪种地砖|哪種地磚|哪种瓷砖|哪種瓷磚")
    {
        let target = suffix(head, "选择了|選擇了|选了|選了")?;
        return finish(
            suffix(target, "最后|最後|最终|最終").unwrap_or(target),
            Detail::Tiles,
        );
    }
    if let Some(rest) = prefix(q, "how much must each |how much does each ") {
        let (unit, object) = rest.split_once(" pay for ")?;
        let item = suffix(object, " repairs| repair")?;
        return repair(
            item.strip_prefix("the ").unwrap_or(item),
            unit.strip_suffix(" have to").unwrap_or(unit),
        );
    }
    if let Some(rest) = q.strip_prefix("cuánto debe pagar cada ") {
        let (unit, target) = rest.split_once(" por reparar ")?;
        return repair(prefix(target, "el |la ")?, unit);
    }
    let (item, rest) = q.split_once(" 수리비로 ")?;
    repair(
        item,
        suffix(rest, " 얼마를 내야 해| 얼마를 내야 하나요| 얼마씩 내야 해")?,
    )
}

// A date may introduce a complete diary statement. Don't drop an arbitrary
// lead-in such as "Rejected option:" or "What if:".
fn dated(text: &str) -> &str {
    if let Some((date, statement)) = text.split_once(": ")
        && let Some((day, month)) = date.split_once(' ')
        && day.parse::<u8>().is_ok_and(|d| (1..=31).contains(&d))
        && one_of(
            month,
            "january|february|march|april|may|june|july|august|september|october|november|december",
        )
    {
        statement
    } else {
        text
    }
}

fn confirmation(text: &str) -> Option<&str> {
    let (speaker, report) = text.split_once(" confirmed that ")?;
    if matches!(speaker, "we" | "i") {
        return Some(report);
    }
    let role = speaker.strip_prefix("the ")?;
    let role = if let Some(visit) = role.strip_suffix(" and") {
        let (role, action) = visit.split_once(' ')?;
        if !action.ends_with("ed") || !action.chars().all(char::is_alphabetic) {
            return None;
        }
        role
    } else {
        role
    };
    (!role.is_empty() && role.chars().all(char::is_alphabetic)).then_some(report)
}

fn chosen_tiles(text: &str, object: &str) -> bool {
    let value =
        if let Some(rest) = prefix(text, "we chose |we selected |they chose |they selected ") {
            rest.split_once(" for the ")
                .filter(|(_, part)| *part == object)
                .map(|(value, _)| value)
        } else {
            let confirmed = confirmation(text);
            let report = confirmed.unwrap_or(text);
            let Some(rest) = report
                .strip_prefix("the ")
                .and_then(|s| s.strip_prefix(object))
            else {
                return false;
            };
            prefix(
                rest,
                " was tiled with | was laid with | has been tiled with ",
            )
            .or_else(|| {
                confirmed.and_then(|_| prefix(rest, " will be laid with | will be tiled with "))
            })
        };
    let Some(value) = value else {
        return false;
    };
    if let Some((_, tail)) = value.split_once(", ")
        && prefix(tail, "finished with |grouted with |with ").is_none()
    {
        return false;
    }
    let finish = value
        .split([',', ';'])
        .next()
        .unwrap_or_default()
        .split(" from ")
        .next()
        .unwrap_or_default();
    let Some((description, shape)) = finish.rsplit_once(' ') else {
        return false;
    };
    one_of(shape, "tile|tiles|hexagons|squares|mosaics|pavers")
        && (1..=5).contains(&description.split_whitespace().count())
        && description
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, '-' | ' '))
        && !one_of(description, "the|some|new|different|other|unspecified")
        && !contains(
            value,
            "sample|samples|temporary|test|pending|except|instead|unless|undecided|unconfirmed",
        )
}

fn colour(value: &str) -> bool {
    let value = prefix(value, "un |une |du |de la ").unwrap_or(value);
    let shade = value
        .split_once(" avec ")
        .or_else(|| value.split_once(" with "))
        .map_or(value, |(s, _)| s);
    let mut tokens = shade.split_whitespace();
    let Some(first) = tokens.next() else {
        return false;
    };
    let next = tokens.next();
    let valid = |word| {
        one_of(
            word,
            "blue|green|red|yellow|black|white|brown|orange|purple|grey|gray|pink|bleu|vert|rouge|jaune|noir|blanc|brun|gris|rose|violet",
        )
    };
    tokens.next().is_none()
        && match next {
            None => valid(first),
            Some(second) => {
                second.chars().all(char::is_alphabetic)
                    && ((valid(first)
                        && !valid(second)
                        && !one_of(
                            second,
                            "or|ou|and|et|sample|test|maybe|perhaps|temporarily|provisoire",
                        ))
                        || (one_of(first, "dark|light|pale|deep|navy") && valid(second)))
            }
        }
}

fn painted(text: &str, object: &str) -> bool {
    if let Some(rest) = prefix(
        text,
        "décision finale pour la |décision finale pour le |choix final pour la |choix final pour le |final choice for the ",
    ) {
        let Some((part, answer)) = rest.split_once(": ") else {
            return false;
        };
        if !one_of(part, object)
            || contains(
                answer,
                "provisoire|échantillon|essai|potentiel|test|sample|provisional|temporary",
            )
        {
            return false;
        }
        if let Some((excluded, chosen)) = answer
            .strip_prefix("ni ")
            .and_then(|s| s.split_once(", mais "))
        {
            return excluded
                .split_once(" ni ")
                .is_some_and(|(a, b)| colour(a) && colour(b))
                && !qualified(chosen)
                && !contains(chosen, "ni")
                && colour(chosen);
        }
        return !qualified(text) && colour(answer);
    }
    prefix(text, "the |la |le ").is_some_and(|rest| {
        object.split('|').any(|part| {
            rest.strip_prefix(part)
                .and_then(|s| {
                    prefix(
                        s,
                        " was painted | was finally painted | a été peinte en | a été peint en ",
                    )
                })
                .is_some_and(|value| !qualified(text) && colour(value))
        })
    })
}

fn amount(value: &str) -> bool {
    let Some(number) = suffix(value, " euros| euro| dollars| pounds| pesos| €") else {
        return false;
    };
    if number.len() <= 9 && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) {
        return true;
    }
    let ones = "uno|dos|tres|cuatro|cinco|seis|siete|ocho|nueve";
    let tens = "treinta|cuarenta|cincuenta|sesenta|setenta|ochenta|noventa";
    one_of(number, ones)
        || one_of(number, tens)
        || one_of(number, "diez|once|doce|trece|catorce|quince|veinte|cien")
        || number
            .split_once(" y ")
            .is_some_and(|(a, b)| one_of(a, tens) && one_of(b, ones))
}

fn approved_charge(text: &str, asset: &str, unit: &str) -> bool {
    let text = prefix(text, "tras la votación, |after the vote, ").unwrap_or(text);
    let Some(rest) = prefix(
        text,
        "se acordó |se aprobó |we approved |the owners approved ",
    ) else {
        return false;
    };
    let Some(cost) = prefix(rest, "una derrama de |una cuota de |a charge of |a fee of ") else {
        return false;
    };
    let Some((price, rest)) = cost
        .split_once(" por ")
        .or_else(|| cost.split_once(" per "))
    else {
        return false;
    };
    let Some((payer, action)) = rest
        .split_once(" para reparar ")
        .or_else(|| rest.split_once(" to repair "))
    else {
        return false;
    };
    let item = prefix(action, "el |la |the ").unwrap_or(action);
    let target = if let Some((target, terms)) = item.split_once(", ") {
        if prefix(terms, "que deberá pagarse |pagadera |payable |due ").is_none() {
            return false;
        }
        target
    } else {
        item
    };
    amount(price)
        && one_of(payer, unit)
        && one_of(target, asset)
        && !contains(
            text,
            "provisional|provisionalmente|proposed|conditional|si|pendiente|salvo|subject",
        )
}

fn amended(text: &str, same_subject: bool) -> bool {
    withdrawal(text)
        || calendar::revised(text)
        || contains(text, "rescinded|withdrawn|reversed|revoked|superseded|revocó|anuló|annulée|abandonnée")
        || prefix(text, "correction:|rectification:|corrección:|actually |actually, |en réalité, |en realidad, ").is_some()
        || (same_subject && prefix(text, "that |this |it |cela |eso ").is_some() && qualified(text))
}

impl Request {
    pub(super) fn locate(&self, title: &str, body: &str) -> Option<Claim> {
        let (mut end, story) = narrative(body);
        let heading = canonical(title);
        if qualified(&heading)
            || contains(
                &heading,
                "draft|proposal|proposed|tentative|borrador|propuesta|brouillon|provisoire",
            )
        {
            return None;
        }
        if let Some(terms) = self.context
            && (!contains(&heading, terms)
                || PROJECTS
                    .iter()
                    .any(|&other| other != terms && contains(&heading, other)))
        {
            return None;
        }
        let mut found = None;
        let mut related = false;
        let mut follows = false;
        for raw in story.split_inclusive(SENTENCE_END) {
            end += raw.len();
            let sentence = raw.trim_start();
            if sentence.is_empty() {
                continue;
            }
            let text = canonical(sentence.trim_end_matches(['.', '!', '。', '！']));
            let text = dated(&text);
            let relevant = self
                .object
                .split('|')
                .any(|word| crate::search::question::whole_phrase(text, word));
            if (relevant || found.is_some()) && amended(text, relevant || follows) {
                return Some(Claim::Review("uncertain_account"));
            }
            follows = relevant;
            if !relevant {
                continue;
            }
            related = true;
            if text.contains(['?', '？']) {
                return Some(Claim::Review("uncertain_account"));
            }
            let kind = match self.detail {
                Detail::Tiles if !qualified(text) && chosen_tiles(text, &self.object) => {
                    "selected_material"
                }
                Detail::Paint if painted(text, &self.object) => "paint_colour",
                Detail::Charge(unit)
                    if !qualified(text) && approved_charge(text, &self.object, unit) =>
                {
                    "charge_per_unit"
                }
                _ => {
                    if found.is_some() && qualified(text) {
                        return Some(Claim::Review("uncertain_account"));
                    }
                    continue;
                }
            };
            if found.is_some() {
                return Some(Claim::Review("uncertain_account"));
            }
            found = Some(Claim::Direct {
                start: end - sentence.len(),
                end,
                kind,
                name_match: None,
            });
        }
        found.or_else(|| related.then_some(Claim::Review("missing_attribute")))
    }
}
