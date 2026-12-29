//! Veto a lexical hit when a direct question needs more than its shared topic.
//! This never adds evidence. Translated, name-only leads still need corroboration.

mod audit;
pub(super) use audit::Audit;
mod caution;
pub(super) use caution::caution;
mod value;
mod verifier;
pub(super) use value::missing_value;

pub(super) fn unsupported(
    record: &super::Record,
    question: &str,
    span: Option<(usize, usize)>,
    multilingual: bool,
) -> bool {
    if !matches!(
        record.support,
        Some(super::dialogue::Support::Related { .. })
    ) && record
        .lexical
        .as_ref()
        .is_none_or(|m| m.possible_name_only || m.missing_name)
    {
        return false;
    }
    if !(multilingual && question.contains("是什么")
        || question.contains(['\'', '’'])
        || question
            .get(..10)
            .is_some_and(|s| s.eq_ignore_ascii_case("what time "))
        || question
            .get(..9)
            .is_some_and(|s| s.eq_ignore_ascii_case("how many ")))
    {
        return false;
    }
    let completed = record.matched_completion();
    let raw = completed
        .or_else(|| record.value["content"].as_str())
        .unwrap_or_default();
    let content = crate::capture::search_content(raw);
    let offset = record.value["title"].as_str().unwrap_or_default().len() + 1;
    let range = span
        .filter(|_| completed.is_none() && content == raw)
        .and_then(|(start, end)| {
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
        .any(clock_token)
}

pub(super) fn clock_token(token: &str) -> bool {
    if matches!(token, "noon" | "midnight") {
        return true;
    }
    let meridiem = token
        .strip_suffix("am")
        .or_else(|| token.strip_suffix("pm"));
    let reading = meridiem.unwrap_or(token);
    let hour = if let Some((h, m)) = reading.split_once(':') {
        if m.len() != 2
            || !m.bytes().all(|c| c.is_ascii_digit())
            || !matches!(m.parse::<u8>(), Ok(0..=59))
        {
            return false;
        }
        h
    } else if meridiem.is_some() {
        reading
    } else {
        return false;
    };
    hour.len() <= 2
        && hour.bytes().all(|c| c.is_ascii_digit())
        && if meridiem.is_some() {
            matches!(hour.parse::<u8>(), Ok(1..=12))
        } else {
            matches!(hour.parse::<u8>(), Ok(0..=23))
        }
}

fn count(terms: &[&str]) -> bool {
    const NUMBERS: &str = "zero one two three four five six seven eight nine ten eleven twelve
        thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty thirty forty fifty
        sixty seventy eighty ninety hundred thousand million";
    terms.iter().any(|word| {
        word.chars().all(char::is_numeric) || NUMBERS.split_ascii_whitespace().any(|n| n == *word)
    })
}

fn reject(question: &str, body: &str, span: Option<(usize, usize)>) -> bool {
    let q = question
        .trim_end_matches(['?', '？'])
        .to_lowercase()
        .replace('’', "'");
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
    let asks_count = q.starts_with("how many ");
    let asks_date = q.starts_with("when ")
        && (q.starts_with("when is ")
            || q.starts_with("when was ")
            || q.ends_with(" is")
            || q.ends_with(" was"))
        && q.contains("'s ")
        && super::time_clue(body);
    let asks_location = q.starts_with("where ") && q.contains("'s ");
    let abbreviated = q.strip_prefix("what's ");
    let asks_property = abbreviated.map_or_else(
        || {
            (q.starts_with("what ") || q.starts_with("which "))
                && q.contains("'s ")
                && (q.contains(" is ") || q.contains(" was "))
        },
        |rest| rest.contains("'s "),
    );
    if !(asks_clock || asks_property || asks_location || asks_count || asks_date)
        || q.contains(" and ")
        || q.contains(" or ")
    {
        return false;
    }
    let filler = |w: &str| {
        matches!(
            w,
            "what" | "which" | "is" | "was" | "s" | "the" | "a" | "an"
        ) || asks_clock && matches!(w, "time" | "does" | "do" | "did" | "will")
            || asks_location && matches!(w, "where" | "located")
            || asks_count && matches!(w, "how" | "many" | "does" | "do" | "did" | "have" | "has")
            || asks_date && w == "when"
    };
    fn normalize(w: &str) -> &str {
        match w {
            "called" | "named" => "name",
            _ => super::dialogue::noun(w),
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
                        | "unconfirmed"
                        | "pending"
                        | "unavailable"
                        | "unclear"
                        | "maybe"
                        | "perhaps"
                        | "unsure"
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
        } else if asks_date {
            super::time_clue(&claim)
        } else if asks_count || required.contains(&"number") {
            count(&terms)
        } else if asks_location {
            terms.windows(3).any(|triple| {
                matches!(
                    triple[0],
                    "is" | "was" | "located" | "stands" | "sits" | "kept" | "stored"
                ) && matches!(
                    triple[1],
                    "in" | "at" | "near" | "by" | "on" | "under" | "beside" | "behind"
                )
            })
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
    fn counts_and_dates_need_a_value_in_the_right_clause() {
        let count = "How many chairs does Leyla's desk have?";
        for weak in [
            "Leyla's desk has chairs.",
            "Leyla's desk has chairs. There are 9 tables elsewhere.",
        ] {
            assert!(reject(count, weak, None));
        }
        for strong in ["Leyla's desk has 4 chairs.", "Leyla's desk has two chairs."] {
            assert!(!reject(count, strong, None));
        }
        let when = "When is Kai's pottery class?";
        assert!(reject(
            when,
            "Kai's pottery class is pending. Mayra's class is on Sunday.",
            None
        ));
        assert!(!reject(when, "Kai's pottery class is on Saturday.", None));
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
