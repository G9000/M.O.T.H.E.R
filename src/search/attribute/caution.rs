//! Short, explicit mismatches worth showing alongside a suggested source.
//! These annotations never change which records are returned or cited.
use super::{
    audit,
    value::{self, Value},
    verifier,
};
use crate::search::{Record, dialogue, question::whole_phrase};

fn has(text: &str, terms: &str) -> bool {
    terms.split('|').any(|term| {
        text.contains(term)
            && (term.ends_with(|c| matches!(c, '가'..='힣')) || whole_phrase(text, term))
    })
}

fn opposed(question: &str, story: &str, a: &str, b: &str) -> bool {
    match (has(question, a), has(question, b)) {
        (true, false) => has(story, b) && !has(story, a),
        (false, true) => has(story, a) && !has(story, b),
        _ => false,
    }
}

fn service(text: &str) -> bool {
    has(
        text,
        concat!(
            "train|bus|ferry|shuttle|coach|tram|flight|platform|station|",
            "navette|vol|gare|quai|tren|autobús|vuelo|andén|estación|",
            "zug|flug|fähre|bahnhof|gleis|treno|volo|autocarro|ônibus|voo|bas|feri|kereta api|",
            "駅|電車|列車|特急|バス|番線|空港|火车|车站|站台|航班|飞机|火車|車站|月台|飛機"
        ),
    )
}

fn day_parts(text: &str) -> u8 {
    let mut periods = audit::period(text);
    if !text.is_ascii() {
        for (flag, terms) in [
            (1, "午前|上午|早上|오전|아침|ตอนเช้า"),
            (2, "午後|下午|오후|ตอนบ่าย"),
            (4, "夕方|晚上|저녁|ตอนเย็น"),
        ] {
            if terms.split('|').any(|s| text.contains(s)) {
                periods |= flag;
            }
        }
    }
    periods
}

fn conflict(question: &str, story: &str) -> Option<&'static str> {
    if !audit::single(question) {
        return None;
    }
    if opposed(
        question,
        story,
        "on the way to work|commute to work|en allant au travail|de camino al trabajo|출근길",
        "on the way home from work|commute home|en rentrant du travail|de regreso del trabajo|퇴근길",
    ) {
        return Some("different_direction");
    }
    let request = value::request(question);
    if (matches!(request, Some(Value::Price)) || audit::price(question))
        && (!verifier::monetary(story) || !value::plausible(Value::Price, story))
    {
        return Some("missing_amount");
    }
    let clock = matches!(request, Some(Value::Clock))
        || question
            .trim_end_matches(dialogue::QUESTION_MARKS)
            .ends_with("何時");
    let trip = (clock || service(question)) && service(story);
    if trip
        && (opposed(
            question,
            story,
            "outbound|outward|on the way there|trajet aller|à l'aller|à l’aller|de ida|hinfahrt|hinflug|往路|去程",
            "return|on the way back|retour|de vuelta|de regreso|rückfahrt|rückflug|復路|帰り|返程",
        ) || opposed(
            question,
            story,
            "departure|departs|departed|departing|leaves from|départ|partira|sale de|salida|abfahrt|出発|から出る|出发|始发",
            "arrival|arrives|arriving|arrived|arrive|arrivée|arrivera|llega|llegada|ankunft|到着|に着く|到达|到達",
        ))
    {
        return Some("different_direction");
    }
    if !trip && !clock {
        return None;
    }
    let asked = day_parts(question);
    if asked.is_power_of_two()
        && !has(
            question,
            "before|after|until|avant|après|antes|después|sebelum|selepas",
        )
    {
        let stated = day_parts(story);
        if stated != 0 && asked & stated == 0 {
            return Some("missing_time");
        }
    }
    None
}

pub(in crate::search) fn caution(record: &Record, question: &str) -> Option<&'static str> {
    if question.len() > 512
        || !dialogue::question(question)
        || record.value["content"].as_str()?.len() > 2048
    {
        return None;
    }
    conflict(&question.to_lowercase(), &audit::story(record)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn require_an_explicit_opposite_and_keep_round_trips_open() {
        for (question, other) in [
            (
                "which platform does the train arrive at?",
                "The train departs from platform four.",
            ),
            (
                "à quelle heure prendre la navette au retour ?",
                "La navette du trajet aller est à 9 h.",
            ),
            ("どの駅に着くの？", "京都駅から出発します。"),
            (
                "when is the outbound flight?",
                "El vuelo de vuelta sale a las seis.",
            ),
            (
                "what do i read on the way to work?",
                "On the way home from work I read a novel.",
            ),
            ("출근길에 뭘 먹어?", "퇴근길에 빵을 산다."),
        ] {
            assert_eq!(
                conflict(question, &other.to_lowercase()),
                Some("different_direction"),
                "{question}"
            );
        }
        assert_eq!(
            conflict("bas mana pada waktu pagi?", "bas 8 pada waktu petang."),
            Some("missing_time")
        );
        assert_eq!(
            conflict("午後の演奏は何時？", "午前の演奏は10時です。"),
            Some("missing_time")
        );
        for (question, note) in [
            (
                "what time is the return train?",
                "the outbound and return train run hourly.",
            ),
            (
                "what platform is the train on?",
                "the departure platform is 4.",
            ),
            (
                "what time is the train after the morning show?",
                "the train runs in the afternoon.",
            ),
            ("下午的钢琴课几点开始？", "钢琴课有上午和下午两场。"),
            ("午後の演奏は何時？", "演奏は14時です。"),
            (
                "which morning bus?",
                "bus 5 runs in the morning and evening.",
            ),
            (
                "when is the outbound train and who takes it?",
                "our return train is at noon.",
            ),
            (
                "what is the return value?",
                "the outbound request uses a queue.",
            ),
        ] {
            assert_eq!(conflict(question, note), None);
        }
    }
}
