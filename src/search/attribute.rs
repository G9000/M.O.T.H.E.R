//! Veto a lexical hit when a direct question needs more than its shared topic.
//! This never adds evidence. Translated, name-only leads still need corroboration.

pub(super) fn unsupported(
    record: &super::Record,
    question: &str,
    span: Option<(usize, usize)>,
) -> bool {
    if record
        .lexical
        .as_ref()
        .is_none_or(|m| m.possible_name_only || m.missing_name)
    {
        return false;
    }
    if !question.contains("是什么")
        && !question.contains(['\'', '’'])
        && !question
            .get(..10)
            .is_some_and(|s| s.eq_ignore_ascii_case("what time "))
    {
        return false;
    }
    let raw = record.value["content"].as_str().unwrap_or_default();
    let content = crate::capture::search_content(raw);
    // Encoder ranges address title + newline + raw content, never projected text.
    let offset = record.value["title"].as_str().unwrap_or_default().len() + 1;
    let range = span.filter(|_| content == raw).and_then(|(start, end)| {
        (end > offset).then(|| (start.saturating_sub(offset), end - offset))
    });
    reject(question, &content, range)
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}

fn clock(text: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric() && c != ':')
        .any(|token| {
            if matches!(token, "noon" | "midnight") {
                return true;
            }
            let meridiem = token
                .strip_suffix("am")
                .or_else(|| token.strip_suffix("pm"));
            let reading = meridiem.unwrap_or(token);
            let hour = if let Some((h, m)) = reading.split_once(':') {
                if m.len() != 2 || !matches!(m.parse::<u8>(), Ok(0..=59)) {
                    return false;
                }
                h
            } else if meridiem.is_some() {
                reading
            } else {
                return false;
            };
            hour.len() <= 2
                && if meridiem.is_some() {
                    matches!(hour.parse::<u8>(), Ok(1..=12))
                } else {
                    matches!(hour.parse::<u8>(), Ok(0..=23))
                }
        })
}

fn reject(question: &str, body: &str, span: Option<(usize, usize)>) -> bool {
    let q = question
        .trim_end_matches(['?', '？'])
        .to_lowercase()
        .replace('’', "'");
    // For a direct 的…是什么… question the object precedes the interrogative.
    // Require a predicate or attribute outside that object in the same claim.
    if let Some((object, attribute)) = q.split_once("是什么")
        && object.contains('的')
        && let Some(suffix) = attribute.chars().next_back()
    {
        return !any_claim(body, span, |claim| {
            claim.trim().strip_prefix(object).is_some_and(|detail| {
                (detail.starts_with('是') || detail.contains(suffix))
                    && !["未知", "不详", "未定", "不知道", "不是"]
                        .iter()
                        .any(|s| detail.contains(s))
            })
        });
    }
    let asks_clock = q.starts_with("what time ");
    let abbreviated = q.strip_prefix("what's ");
    let asks_property = abbreviated.map_or_else(
        || {
            (q.starts_with("what ") || q.starts_with("which "))
                && q.contains("'s ")
                && (q.contains(" is ") || q.contains(" was "))
        },
        |rest| rest.contains("'s "),
    );
    if !(asks_clock || asks_property) || q.contains(" and ") || q.contains(" or ") {
        return false;
    }
    // Use the original question, not just words that happened to match the record.
    let filler = |w: &str| {
        matches!(
            w,
            "what" | "which" | "is" | "was" | "s" | "the" | "a" | "an"
        ) || asks_clock && matches!(w, "time" | "does" | "do" | "did" | "will")
    };
    // Normalize inflected naming predicates, but retain the object and attribute.
    fn normalize(w: &str) -> &str {
        match w {
            "called" | "named" => "name",
            _ => w,
        }
    }
    let required: Vec<_> = words(&q).filter(|w| !filler(w)).map(normalize).collect();
    if !(2..=6).contains(&required.len()) {
        return false;
    }
    !any_claim(body, span, |claim| {
        let claim = claim.to_lowercase().replace('’', "'");
        let terms: Vec<_> = words(&claim).map(normalize).collect();
        if claim.contains("n't")
            || terms.iter().any(|w| {
                matches!(
                    *w,
                    "no" | "not"
                        | "never"
                        | "unknown"
                        | "unspecified"
                        | "undecided"
                        | "cancelled"
                        | "canceled"
                        | "postponed"
                        | "tentative"
                        | "tbd"
                )
            })
        {
            return false;
        }
        required.iter().all(|&word| {
            terms.contains(&word)
                || asks_clock && terms.iter().any(|t| t.strip_suffix('s') == Some(word))
        }) && if asks_clock {
            clock(&claim)
        } else {
            terms.iter().any(|t| !filler(t) && !required.contains(t))
        }
    })
}

/// Bound work on attachments and never treat a clipped clause as a claim.
fn any_claim(body: &str, span: Option<(usize, usize)>, accepts: impl Fn(&str) -> bool) -> bool {
    const LIMIT: usize = 2048;
    const BREAKS: [char; 11] = ['.', '!', '?', '。', '！', '？', '\n', ';', '；', ',', '，'];
    let (from, to) = span
        .filter(|_| body.len() > LIMIT)
        .unwrap_or((0, body.len()));
    let spare = LIMIT.saturating_sub(to.saturating_sub(from));
    let left = body.ceil_char_boundary(from.saturating_sub(spare / 2).min(body.len()));
    let right = body.floor_char_boundary((left + LIMIT).min(body.len()));
    let mut end = left;
    body[left..right].split_inclusive(BREAKS).any(|claim| {
        let start = end;
        end += claim.len();
        start < to
            && end > from
            && (start == 0 || start > left)
            && (end == body.len() || claim.ends_with(BREAKS))
            && !claim.ends_with(['?', '？'])
            && accepts(claim)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subject_and_object_alone_cannot_supply_a_requested_attribute() {
        for q in [
            "What is Mira’s studio address?",
            "What address is Mira’s studio?",
            "What’s Mira’s studio address?",
        ] {
            for weak in [
                "Mira’s studio rent is 600.",
                "Mira’s studio moved. Sol’s studio address is 8 Rue Verte.",
                "Mira’s studio moved, but Sol’s studio address is 8 Rue Verte.",
                "Mira’s studio address is unknown.",
                "Mira’s studio address was not recorded.",
                "Mira’s studio address?",
            ] {
                assert!(reject(q, weak, None), "{q} {weak}");
            }
            assert!(!reject(q, "Mira's studio address is 8 Rue Verte.", None));
        }
        assert!(!reject(
            "What is Jo's cat called?",
            "Jo’s cat is named Moon.",
            None
        ));
    }

    #[test]
    fn clocks_must_belong_to_the_claim() {
        let q = "What time is Keira Lin's appointment?";
        for weak in [
            "Keira Lin’s appointment is on June 9.",
            "Keira Lin’s appointment is at 12:75.",
            "Keira Lin's appointment at 13:40 was cancelled.",
            "Keira Lin’s appointment is booked. Sol is free at 09:30.",
            "Keira Lin’s appointment is booked; the shop opens at 11:00.",
        ] {
            assert!(reject(q, weak, None), "{weak}");
        }
        for strong in [
            "Keira Lin’s appointment is at 9:30.",
            "Keira Lin's appointment is at noon.",
        ] {
            assert!(!reject(q, strong, None));
        }
        let q = "What time does the depot open?";
        assert!(reject(q, "The depot closes at 7pm.", None));
        assert!(!reject(q, "The depot opens at 7pm.", None));
    }

    #[test]
    fn an_unsegmented_object_is_not_its_attribute() {
        let q = "林青的手表是什么颜色？";
        assert!(reject(q, "林青的手表很贵。", None));
        assert!(reject(q, "林青的手表价格是三百元。", None));
        assert!(reject(q, "林青的手表颜色未知。", None));
        assert!(!reject(q, "林青的手表是蓝色的。", None));
    }

    #[test]
    fn late_source_ranges_and_unrelated_questions() {
        let q = "What is Mira's studio address?";
        let lead = "Mira's studio rent is 600.";
        let mut text = format!("{}\n{lead}", "波".repeat(850));
        let span = Some((text.len() - lead.len(), text.len()));
        text.push_str(" Mira's studio address is 8 Rue Verte.");
        assert!(reject(q, &text, span));
        let end = text.len();
        assert!(!reject(q, &text, Some((end - 10, end))));
        assert!(!reject("Who has a studio?", lead, None));
    }
}
