//! Check the two independent parts of a journey question. A departure
//! time never supplies an event time. A destination named only by place
//! needs the caller to corroborate it against the other account.
use super::{
    Claim, Field, Owner, SENTENCE_END, Subject, TERMS, calendar, canonical, dates, heading,
    narrative, normalize_question,
    phrasing::{prefix, suffix},
    qualified, term_row,
};

pub(super) struct Request {
    person: String,
    event: &'static str,
    transport: Transport,
}

#[derive(Clone, Copy)]
enum Transport {
    Bus,
    Train,
    Either,
}

pub(super) fn request(question: &str) -> Option<Request> {
    let q = normalize_question(question);
    let q = q.trim_end_matches(['?', '？']).trim_end();
    let (when, how) = q.split_once(" and ")?;
    let (Owner::Named(person), event, Field::When | Field::EventTime) =
        dates::question(when.trim_end_matches(','))?
    else {
        return None;
    };
    Subject::new(person)?;
    let (mode, action) = prefix(how, "which |what ")?.split_once(' ')?;
    let transport = match mode {
        "bus" => Transport::Bus,
        "train" => Transport::Train,
        "route" => Transport::Either,
        _ => return None,
    };
    let action = suffix(action, " to get there| there| to it")?;
    let rider = prefix(action, "is |are ")
        .and_then(|s| s.strip_suffix(" taking"))
        .or_else(|| prefix(action, "does |do |will ")?.strip_suffix(" take"))?;
    (matches!(rider, "she" | "he" | "they") || rider == person).then_some(Request {
        person: person.to_owned(),
        event: term_row(TERMS, event)?,
        transport,
    })
}

fn participant(text: &str) -> Option<(&str, &str)> {
    let (name, rest) = text.split_once(' ')?;
    Some((suffix(name, "은|는|이|가")?, rest))
}

fn clock(text: &str) -> bool {
    let (hour, minutes) = text
        .split_once("시 ")
        .map_or((text, None), |(h, m)| (h, Some(m)));
    if let Some(minutes) = minutes
        && !minutes.strip_suffix('분').is_some_and(|m| {
            m.len() <= 2
                && m.bytes().all(|b| b.is_ascii_digit())
                && matches!(m.parse::<u8>(), Ok(0..=59))
        })
    {
        return false;
    }
    let hour = hour.strip_suffix('시').unwrap_or(hour);
    let time = prefix(hour, "저녁 |아침 |밤 |오전 |오후 ");
    let value = time.unwrap_or(hour);
    value.len() <= 2
        && value.bytes().all(|b| b.is_ascii_digit())
        && value.parse::<u8>().is_ok_and(|h| {
            if time.is_some() {
                (1..=12).contains(&h)
            } else {
                h <= 23
            }
        })
        && (minutes.is_some() || text.ends_with('시'))
}

fn scheduled(text: &str) -> bool {
    let Some((date, rest)) = text.split_once("일 ") else {
        return clock(text);
    };
    dates::valid_date(&format!("{date}일"))
        && clock(
            prefix(
                rest,
                "월요일 |화요일 |수요일 |목요일 |금요일 |토요일 |일요일 ",
            )
            .unwrap_or(rest),
        )
}

fn venue_name(s: &str) -> bool {
    (2..=64).contains(&s.chars().count())
        && s.split(' ')
            .all(|part| !part.is_empty() && part.chars().all(char::is_alphabetic))
        && !matches!(s, "unknown" | "pending" | "tba" | "미정" | "없음")
}

fn venue_line(line: &str) -> Option<&str> {
    let venue = prefix(line, "공연장은 |행사장은 |장소는 |개최지는 ")
        .and_then(|s| suffix(s, "입니다|이다|이에요|예요"))
        .or_else(|| prefix(line, "the venue is |the location is |venue: "))?;
    venue_name(venue).then_some(venue)
}

fn route_number(code: &str) -> bool {
    let digits = code.trim_matches(|c: char| c.is_ascii_alphabetic());
    (1..=5).contains(&digits.len())
        && code.len() - digits.len() <= 2
        && digits.bytes().all(|b| b.is_ascii_digit())
}

impl Transport {
    fn accepts(self, vehicle: &str) -> bool {
        match vehicle {
            "bus" | "버스" | "광역버스" | "시내버스" | "마을버스" | "고속버스" | "급행버스" => {
                !matches!(self, Self::Train)
            }
            "train" | "열차" | "기차" | "전철" | "지하철" => !matches!(self, Self::Bus),
            "route" => matches!(self, Self::Either),
            _ => false,
        }
    }

    fn destination<'a>(self, name: &str, text: &'a str) -> Option<&'a str> {
        if let Some(rest) = text
            .strip_prefix(name)
            .and_then(|s| prefix(s, " takes | is taking | will take "))
        {
            let (ride, destination) = rest.split_once(" to ")?;
            let (mode, code) = ride.strip_prefix("the ").unwrap_or(ride).split_once(' ')?;
            return (self.accepts(mode) && route_number(code)).then_some(destination);
        }
        let (owner, rest) = participant(text)?;
        if owner != name {
            return None;
        }
        let (place, ride) = rest
            .split_once("까지 ")
            .or_else(|| rest.split_once("에 "))?;
        let ride = if let Some((departure, ride)) = ride.split_once("에 출발하는 ") {
            clock(departure).then_some(ride)?
        } else {
            ride
        };
        let object = suffix(ride, " 타고 간다| 타고 갑니다| 타고 가요| 탄다| 탑니다")?;
        let (code, mode) = suffix(object, "을|를")?.split_once("번 ")?;
        (self.accepts(mode) && route_number(code)).then_some(place)
    }
}

impl Request {
    fn topic(&self, text: &str) -> bool {
        self.event.split(['\t', '|']).any(|term| term == text)
    }

    fn booking(&self, name: &str, text: &str) -> bool {
        let Some((owner, rest)) = participant(text) else {
            return false;
        };
        let Some((when, ticket)) = rest
            .split_once("에 열리는 ")
            .or_else(|| rest.split_once("에 시작하는 "))
        else {
            return false;
        };
        if name != owner || !scheduled(when) {
            return false;
        }
        let Some((show, order)) = ticket
            .split_once(" 표를 ")
            .or_else(|| ticket.split_once(" 티켓을 "))
        else {
            return false;
        };
        let Some(count) = suffix(
            order,
            "예매했다|예약했다|구매했다|샀다|예매했습니다|예약했습니다",
        ) else {
            return false;
        };
        if !count.is_empty()
            && !count.strip_suffix(" 장 ").is_some_and(|n| {
                matches!(n, "한" | "두" | "세" | "네" | "다섯" | "여섯")
                    || n.len() <= 2 && matches!(n.parse::<u8>(), Ok(1..=99))
            })
        {
            return false;
        }
        self.topic(show)
            || show.rsplit_once(' ').is_some_and(|(artist, event)| {
                self.topic(event)
                    && suffix(artist, " 밴드| 오케스트라| 합창단| 교향악단").is_some_and(venue_name)
            })
    }

    pub(super) fn parse(&self, title: &str, body: &str) -> Option<(Claim, Option<String>)> {
        let title = canonical(title.trim());
        let (label, description) = match heading(&title) {
            Some((Owner::Named(person), event)) => (Some(person), event),
            Some(_) => return None,
            None => (None, title.as_str()),
        };
        let route = suffix(description, "에 가는 길| 가는 길| 교통편| route| transport")
            .or_else(|| prefix(description, "getting to the |way to the |route to the "));
        let event = route.unwrap_or_else(|| {
            suffix(
                description,
                " 예매| 예약| 표| 티켓| tickets| ticket| booking",
            )
            .unwrap_or(description)
        });
        if !self.topic(event) {
            return None;
        }
        let (offset, story) = narrative(body);
        let mut sentences = story
            .split_inclusive(SENTENCE_END)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let first = sentences.next()?;
        let tail = sentences.next();
        let text = canonical(first.trim_end_matches(['.', '。', '!', '！']));
        let next = canonical(tail.unwrap_or("").trim_end_matches(['.', '。', '!', '！']));
        if sentences.next().is_some()
            || [&title, &text, &next]
                .into_iter()
                .any(|s| qualified(s) || calendar::revised(s))
        {
            return None;
        }
        let subject = Subject::new(&self.person)?;
        let local = label
            .or_else(|| participant(&text).map(|(name, _)| name))
            .unwrap_or(&self.person);
        let spelling = subject.align(local).or_else(|| {
            // A three-syllable Korean name may prefix a two-syllable
            // given name with a family name. Require the complete name
            // in both the heading and the participant position.
            if route.is_some()
                || label.is_none()
                || local.chars().count() != 3
                || !local.chars().all(|c| matches!(c, '가'..='힣'))
            {
                return None;
            }
            let mut syllables = local.chars();
            syllables.next()?;
            subject.align(syllables.as_str())
        })?;
        let (kind, venue, length) = if route.is_some() {
            let destination = self.transport.destination(local, &text)?;
            let returning = prefix(&next, "돌아올 때는 |돌아오는 길에는 ")
                .is_some_and(|s| suffix(s, " 탄다| 탑니다| 타고 온다").is_some_and(venue_name));
            if !next.is_empty() && !returning {
                return None;
            }
            let noun = destination.strip_prefix("the ").unwrap_or(destination);
            let venue = if self.topic(noun) {
                None
            } else {
                if term_row(TERMS, noun).is_some() {
                    return None;
                }
                Some(venue_name(destination).then_some(destination)?)
            };
            ("transport_route", venue, first.len())
        } else {
            if label.is_none()
                || !(self.booking(local, &text)
                    || matches!(
                        dates::standalone(first, local, self.event, Field::EventTime),
                        Claim::Direct {
                            kind: "event_time",
                            ..
                        }
                    ))
            {
                return None;
            }
            let venue = if next.is_empty() {
                None
            } else {
                Some(venue_line(&next)?)
            };
            ("event_time", venue, story.trim().len())
        };
        let start = offset + story.len() - story.trim_start().len();
        Some((
            Claim::Direct {
                start,
                end: start + length,
                kind,
                name_match: spelling.reason,
            },
            venue.map(str::to_owned),
        ))
    }

    #[cfg(test)]
    fn locate(&self, title: &str, body: &str) -> Option<Claim> {
        self.parse(title, body).map(|(claim, _)| claim)
    }

    #[cfg(test)]
    fn venue(&self, title: &str, body: &str) -> Option<String> {
        self.parse(title, body)?.1
    }
}

#[cfg(test)]
mod tests {
    use super::{Claim, request};

    const QUESTION: &str = "When is Ji-min’s festival and which train is he taking there?";
    const TICKET: &str = "박지민은 6월 14일 일요일 오후 2시에 열리는 축제 티켓을 한 장 구매했다. 행사장은 새빛 공원이다.";
    const TRIP: &str = "지민은 새빛 공원까지 오전 11시 25분에 출발하는 27번 열차를 타고 간다.";

    #[test]
    fn event_and_departure_have_separate_citations_and_a_shared_place() {
        let ask = request(QUESTION).unwrap();
        for (title, statement, tail, property) in [
            ("박지민의 축제 예약", TICKET, "", "event_time"),
            (
                "축제에 가는 길",
                TRIP,
                " 돌아올 때는 동생 차를 얻어 탄다.",
                "transport_route",
            ),
        ] {
            let body = format!("Source: 검증\n  {statement}{tail}\n## Details\nA different time");
            let Some(Claim::Direct {
                start, end, kind, ..
            }) = ask.locate(title, &body)
            else {
                panic!("no independent support from {title}");
            };
            assert_eq!(kind, property);
            assert_eq!(&body[start..end], statement);
            assert_eq!(ask.venue(title, &body).as_deref(), Some("새빛 공원"));
        }
    }

    #[test]
    fn performance_and_route_can_use_different_clock_forms() {
        let ask = request("When is Su-jin's concert and what route will they take there?").unwrap();
        let event = "최수진은 2028년 3월 3일 저녁 8시에 시작하는 봄빛 오케스트라 음악회 표를 세 장 예매했다. 공연장은 중앙 대극장입니다.";
        let ride = "수진은 중앙 대극장까지 18시 12분에 출발하는 8번 급행버스를 타고 갑니다.";
        let place = "중앙 대극장";
        assert_eq!(
            ask.venue("최수진의 음악회 예매", event).as_deref(),
            Some(place)
        );
        assert_eq!(ask.venue("음악회 가는 길", ride).as_deref(), Some(place));
        let other = ride.replace(place, "동쪽 체육관");
        assert_ne!(ask.venue("음악회 가는 길", &other).as_deref(), Some(place));
    }

    #[test]
    fn an_event_label_never_substitutes_for_the_rider_ticket_or_time() {
        let ask = request(QUESTION).unwrap();
        for (title, text) in [
            ("축제 가는 길", TRIP.replace("지민은", "지민의 동생은")),
            ("김지민의 축제 교통편", TRIP.replace("지민은", "김지민은")),
            ("축제 교통편", TRIP.replace("지민은", "지빈은")),
            ("회의 가는 길", TRIP.to_owned()),
            ("축제 교통편", TRIP.replace("열차", "버스")),
            ("축제 교통편", TRIP.replace("27번", "몇 번")),
            ("축제 교통편", TRIP.replace("25분", "75분")),
            ("축제 교통편", TRIP.replace("타고 간다", "탈지도 모른다")),
            ("축제 교통편", TRIP.replace("타고 간다", "타지 않는다")),
            ("축제 교통편", format!("{TRIP} {TRIP}")),
            ("박지민의 축제 예약", TICKET.replace("박지민은", "김지민은")),
            ("박지민의 축제 예약", TICKET.replace("축제", "공연")),
            ("박지민의 축제 예약", TICKET.replace("14일", "31일")),
            ("박지민의 축제 예약", TICKET.replace("2시", "17시")),
            (
                "박지민의 축제 예약",
                TICKET.replace("구매했다", "구매하려고 한다"),
            ),
            (
                "박지민의 축제 예약",
                TICKET.replace("행사장은 새빛 공원이다.", "그건 취소되었다."),
            ),
            ("박지민의 축제 예약", TRIP.to_owned()),
        ] {
            assert!(ask.locate(title, &text).is_none(), "{text}");
        }
    }

    #[test]
    fn explicit_destinations_and_subjects_also_work_without_a_venue() {
        let ask =
            request("What time is Mina's rehearsal, and what bus does Mina take to get there?")
                .unwrap();
        let title = "Getting to the rehearsal";
        let trip = "Mina takes bus B12 to the rehearsal.";
        assert!(matches!(
            ask.locate(title, trip),
            Some(Claim::Direct {
                kind: "transport_route",
                ..
            })
        ));
        assert!(ask.venue(title, trip).is_none());
        assert!(matches!(
            ask.locate("Mina's rehearsal", "Mina's rehearsal starts at 15:40."),
            Some(Claim::Direct {
                kind: "event_time",
                ..
            })
        ));
        for text in [
            "Mira takes bus B12 to the rehearsal.",
            "Mina might take bus 10 to the rehearsal.",
            "Mina takes bus B12 to the rehearsal. That was wrong.",
            "Mina takes bus 3 to the exam.",
        ] {
            assert!(ask.locate(title, text).is_none());
        }
        assert!(
            request("When is Mina's rehearsal and which train is Paul taking there?").is_none()
        );
        assert!(request("When is Mina's rehearsal and how long is the bus ride?").is_none());
    }
}
