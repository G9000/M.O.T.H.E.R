//! Validate a complete calendar value. Preserve the written date and leave
//! missing years unspecified. Numeric dates need an unambiguous order.
use chrono::NaiveDate;

const MONTHS: [&str; 12] = [
    "january|enero|janvier|januar|janeiro|januari|มกราคม",
    "february|febrero|février|februar|fevereiro|februari|กุมภาพันธ์",
    "march|marzo|mars|märz|março|mac|มีนาคม",
    "april|abril|avril|เมษายน",
    "may|mayo|mai|maio|mei|พฤษภาคม",
    "june|junio|juin|juni|junho|jun|มิถุนายน",
    "july|julio|juillet|juli|julho|julai|กรกฎาคม",
    "august|agosto|août|ogos|สิงหาคม",
    "september|septiembre|septembre|setembro|กันยายน",
    "october|octubre|octobre|oktober|outubro|ตุลาคม",
    "november|noviembre|novembre|novembro|พฤศจิกายน",
    "december|diciembre|décembre|dezember|dezembro|disember|ธันวาคม",
];

pub(super) fn month(word: &str) -> Option<u32> {
    MONTHS
        .iter()
        .position(|names| names.split('|').any(|m| m == word))
        .map(|n| n as u32 + 1)
}

fn number(s: &str) -> Option<u32> {
    if s.is_empty() || s.chars().count() > 4 {
        return None;
    }
    s.chars().try_fold(0, |acc, c| {
        let digit = match c {
            '0'..='9' => c as u32 - '0' as u32,
            '๐'..='๙' => c as u32 - '๐' as u32,
            '０'..='９' => c as u32 - '０' as u32,
            _ => return None,
        };
        Some(acc * 10 + digit)
    })
}

fn small(s: &str) -> Option<u32> {
    number(s).filter(|_| s.chars().count() <= 2)
}

fn day_of_month(token: &str) -> Option<u32> {
    let (value, ending) =
        token.split_at(token.find(|c: char| !c.is_numeric()).unwrap_or(token.len()));
    let day = small(value)?;
    let ordinal = match day {
        1 | 21 | 31 => "st",
        2 | 22 => "nd",
        3 | 23 => "rd",
        _ => "th",
    };
    (matches!(ending, "" | "." | "º" | "ª") || day == 1 && ending == "er" || ending == ordinal)
        .then_some(day)
}

fn named(text: &str) -> Option<(Option<&str>, u32, u32)> {
    let mut words = text.split_whitespace();
    let first = words.next()?;
    let (m, d) = if let Some(m) = month(first) {
        let day = words.next()?;
        let day = if let Some(prefix) = day.strip_suffix(',') {
            words.clone().next()?;
            prefix
        } else {
            day
        };
        (m, day_of_month(day)?)
    } else {
        let day = day_of_month(first)?;
        let mut name = words.next()?;
        if name == "de" {
            name = words.next()?;
        }
        (month(name)?, day)
    };
    let year = match words.next() {
        Some("de") => Some(words.next()?),
        year => year,
    };
    words.next().is_none().then_some((year, m, d))
}

fn parts(text: &str) -> Option<(Option<&str>, u32, u32)> {
    if text.contains('-') {
        let (year, rest) = text.split_once('-')?;
        let (m, d) = rest.split_once('-')?;
        return (m.len() == 2 && d.len() == 2).then_some((Some(year), small(m)?, small(d)?));
    }
    for (y, m, d) in [('年', '月', '日'), ('년', '월', '일')] {
        if let Some(s) = text.strip_suffix(d) {
            let (year, rest) = s
                .split_once(y)
                .map_or((None, s), |(year, rest)| (Some(year), rest));
            let (month, day) = rest.split_once(m)?;
            return Some((year, small(month.trim())?, small(day.trim())?));
        }
    }
    named(text)
}

pub(super) fn valid(text: &str) -> bool {
    day_month(text).is_some()
}

pub(super) fn day_month(text: &str) -> Option<(u32, u32)> {
    let (year, m, d) = parts(text.trim())?;
    let validation_year = match year {
        // A leap day is possible when the original did not specify a year.
        None => 2000,
        Some(y) => match number(y) {
            Some(n) if y.chars().count() == 4 && n > 0 => n as i32,
            _ => return None,
        },
    };
    NaiveDate::from_ymd_opt(validation_year, m, d).map(|_| (d, m))
}

#[cfg(test)]
mod tests {
    use super::valid;

    #[test]
    fn calendar_validation_includes_script_digits_and_leap_years() {
        for s in [
            "๒๙ กุมภาพันธ์",
            "２０２４年２月２９日",
            "2000-02-29",
            "2월 29일",
            "29 de fevereiro de 2028",
            "July 31st, 2028",
            "1er mai",
            "22nd April",
            "11th September",
            "23rd June",
        ] {
            assert!(valid(&s.to_lowercase()), "{s}");
        }
        for s in [
            "๒๙ กุมภาพันธ์ 2023",
            "２０２３年２月２９日",
            "1900-02-29",
            "2026년 2월 29일",
            "29 de fevereiro de 2027",
            "03/04/24",
            "11st June",
            "April 13rd",
            "June 1th",
            "June 4er",
            "1 May 2 June",
            "2月",
            "March 0",
            "May 1,",
            "0-09-31",
            "0 April",
            "31. April",
            "0000-01-01",
        ] {
            assert!(!valid(&s.to_lowercase()), "{s}");
        }
    }
}
