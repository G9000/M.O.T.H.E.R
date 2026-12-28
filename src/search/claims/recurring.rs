//! Weekday questions about an activity. Parse the two roles separately:
//! a person who studies a subject and a named group that rehearses.
//! A generic journal heading requires the exact actor in the dated clause.
use super::{
    Claim, Owner, SENTENCE_END, Subject,
    account::explicit_actor,
    calendar, heading, narrative,
    phrasing::{prefix, suffix, without_article},
    qualification::supersedes,
    qualified, schedule, withdrawal,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    Learner,
    Ensemble,
}

fn between<'s>(s: &'s str, forms: &str) -> Option<(&'s str, &'s str)> {
    forms.split('|').find_map(|p| s.split_once(p))
}

/// Parse the participant and the subject as independent arguments. Never
/// treat the word "class" alone as an activity or a teacher as the student.
fn learner(text: &str, asking: bool) -> Option<(&str, &str)> {
    if asking && let Some(rest) = prefix(text, "toma |faz |prend |suit ") {
        return between(rest, " clases de | aulas de | des cours de | ses cours de ");
    }
    // Subject, predicate, object. Several languages keep the same word
    // order and verb in both the question and the statement.
    const COMMON: &[(&str, &str, &str)] = &[
        (
            "",
            " toma clases de | asiste a clases de | aprende | estudia ",
            "",
        ),
        (
            "",
            " prend des cours de | suit des cours de | suit ses cours de | apprend | étudie ",
            "",
        ),
        ("", " faz aulas de | tem aulas de | aprende | estuda ", ""),
        ("", " belajar | mengikuti kelas ", ""),
        ("", "学习|學習|学|學", ""),
        ("", "เรียน", ""),
    ];
    const QUESTIONS: &[(&str, &str, &str)] = &[
        ("does ", " take | have | attend ", " lessons| classes"),
        ("does ", " learn to play | study | learn ", ""),
        (
            "",
            " suit-il ses cours de | suit-elle ses cours de | prend-il des cours de | prend-elle des cours de ",
            "",
        ),
        ("lernt |studiert ", " ", ""),
        (
            "",
            "は|が",
            "を習いますか|を習っていますか|を学びますか|を勉強しますか",
        ),
        (
            "",
            "은 |는 |이 |가 ",
            "을 배워|를 배워|을 배워요|를 배워요|을 배우나요|를 배우나요",
        ),
    ];
    const STATEMENTS: &[(&str, &str, &str)] = &[
        (
            "",
            " takes | has | attends | goes to ",
            " lessons| classes| lesson| class",
        ),
        ("", " learns | studies | lernt | studiert ", ""),
        (
            "",
            "は|が",
            "を習う|を習います|を習っている|を習っています|を学ぶ|を学んでいる|を学んでいます|を勉強している|を勉強しています",
        ),
        (
            "",
            "은 |는 |이 |가 ",
            "을 배운다|를 배운다|을 배워요|를 배워요|을 배웁니다|를 배웁니다",
        ),
    ];
    let forms = if asking { QUESTIONS } else { STATEMENTS };
    forms.iter().chain(COMMON).find_map(|(start, verb, end)| {
        let text = suffix(prefix(text, start)?, end)?;
        let (name, topic) = between(text, verb)?;
        let topic = prefix(
            topic,
            "the |les |a beginner |an advanced |a weekly |a regular ",
        )
        .unwrap_or(topic);
        (!name.is_empty() && !topic.is_empty()).then_some((name, without_article(topic)))
    })
}

fn ensemble(text: &str, asking: bool) -> Option<(&str, &str)> {
    let group = if asking {
        text.strip_prefix("does ").and_then(|s| suffix(s, " rehearse| practice| practise"))
            .or_else(|| prefix(text, "ensaya |répète |probt |übt |ensaia "))
            .or_else(|| suffix(text, concat!(
                " répète| ensaia| berlatih|は練習しますか|が練習しますか|排练|排練|练习|練習|",
                "은 연습해|는 연습해|은 연습해요|는 연습해요|ซ้อม"
            )))
    } else {
        suffix(
            text,
            concat!(
                " rehearses| practices| practises| ensaya| répète| probt| übt| ensaia| berlatih|",
                "は練習します|は練習している|は練習しています|排练|排練|练习|練習|",
                "은 연습한다|는 연습한다|은 연습해요|는 연습해요|ซ้อม"
            ),
        )
    }?;
    let group = group.strip_prefix("the ").unwrap_or(group);
    if let Some((topic, person)) = group.split_once(" of ") {
        return Some((person, topic));
    }
    match heading(group)? {
        (Owner::Named(name), topic) => Some((name, topic)),
        _ => None,
    }
}

pub(super) fn parse(q: &str) -> Option<(&str, &str, Role)> {
    let clause;
    let bare = if let Some(rest) = prefix(
        q,
        concat!(
            "on what day |on which day |what day |which day |when |",
            "qué día |en qué día |cuándo |quel jour |quand |an welchem tag |an welchem wochentag |wann |",
            "que dia |em que dia |quando |hari apa |hari apakah |bila "
        ),
    ) {
        rest
    } else if let Some(rest) = suffix(q, "วันอะไร|วันไหน") {
        rest
    } else {
        let (before, after) = between(q, "何曜日に|星期几|星期幾|周几|무슨 요일에 |어느 요일에 ")?;
        // Preserve the original positions of both arguments for the caller.
        clause = format!("{before}{after}");
        let (name, topic, role) = arguments(&clause, true)?;
        return Some((original(q, name)?, original(q, topic)?, role));
    };
    arguments(bare, true)
}

fn original<'a>(q: &'a str, part: &str) -> Option<&'a str> {
    let start = q.find(part)?;
    q.get(start..start + part.len())
}

fn arguments(text: &str, asking: bool) -> Option<(&str, &str, Role)> {
    if let Some((name, topic)) = ensemble(text, asking) {
        return Some((name, topic, Role::Ensemble));
    }
    let (name, topic) = learner(text, asking)?;
    Some((name, topic, Role::Learner))
}

fn heading_name<'s>(
    role: Role,
    title: &'s str,
    entry: &str,
    actor: &'s str,
    topic: &str,
) -> Option<&'s str> {
    if let Some((Owner::Named(label), noun)) = heading(title) {
        let subject = schedule::lesson(noun)
            .or_else(|| noun.strip_suffix("教室"))
            .unwrap_or(noun);
        if entry.split(['\t', '|']).any(|s| {
            s == subject
                || noun.ends_with("unterricht")
                    && subject.strip_suffix('n') == Some(s)
                    && s.ends_with('e')
        }) {
            return Some(label);
        }
    }
    if role == Role::Ensemble {
        // A group can also be identified by a name in apposition to its
        // noun. Require both complete terms in the heading, including case.
        let mut words = title.split(|c: char| !c.is_alphanumeric());
        let present = words.any(|s| s == topic || s.strip_suffix('s') == Some(topic));
        if present && crate::search::question::whole_phrase(title, actor) {
            return Some(actor);
        }
    }
    None
}

pub(super) fn locate(
    role: Role,
    requested: &Subject<'_>,
    entry: &str,
    title: &str,
    body: &str,
) -> Option<Claim> {
    let (mut end, story) = narrative(body);
    let standalone = !entry.split(['\t', '|']).any(|term| title.contains(term));
    let class_heading = role == Role::Learner
        && heading(title).is_some_and(|(owner, topic)| {
            matches!(owner, Owner::Named(name) if name == requested.literal())
                && matches!(
                    topic,
                    "cours"
                        | "clase"
                        | "clases"
                        | "aula"
                        | "aulas"
                        | "class"
                        | "lesson"
                        | "lessons"
                        | "unterricht"
                )
        });
    if standalone
        && (!entry.contains(['\t', '|'])
            || !class_heading && (heading(title).is_some() || schedule::lesson(title).is_some())
            || !explicit_actor(requested.literal())
            || !super::canonical(story).contains(requested.literal()))
    {
        return None;
    }
    let mut found = None;
    let mut disputed = false;
    for sentence in story.split_inclusive(SENTENCE_END) {
        end += sentence.len();
        let raw = sentence.trim().trim_end_matches(['.', '。', '!', '！']);
        let text = super::canonical(raw);
        disputed |= qualified(&text)
            || withdrawal(&text)
            || calendar::revised(&text)
            || standalone && found.is_some() && supersedes(&text);
        let clause = match calendar::clause(&text) {
            calendar::Day::Absent => continue,
            calendar::Day::Unclear => {
                disputed = true;
                continue;
            }
            calendar::Day::Dated(clause) => clause,
        };
        let Some((actor, topic, stated)) = arguments(&clause, false) else {
            disputed = true;
            continue;
        };
        if stated != role || !entry.split(['\t', '|']).any(|term| term == topic) {
            disputed = true;
            continue;
        }
        let name_match = if standalone {
            (actor == requested.literal()).then_some(())?;
            None
        } else {
            let label = heading_name(role, title, entry, actor, topic)?;
            let Some(spelling) = requested.participant(actor, label, title) else {
                return Some(Claim::Review("missing_name"));
            };
            spelling.reason
        };
        if found.is_some() {
            return Some(Claim::Review("uncertain_account"));
        }
        found = Some(Claim::Direct {
            start: end - sentence.trim_start().len(),
            end,
            kind: "weekday",
            name_match,
        });
    }
    found.map(|claim| {
        if disputed {
            Claim::Review("uncertain_account")
        } else {
            claim
        }
    })
}

#[cfg(test)]
mod tests {
    use super::super::{Claim, TERMS, locate, normalize_question, property};

    #[test]
    fn a_general_class_heading_still_needs_the_exact_student_and_subject() {
        let ask = |title, note| {
            super::super::check(
                TERMS,
                "What day does Nina learn to play the violin?",
                title,
                note,
            )
        };
        let note = "Nina apprend le violon chaque vendredi.";
        assert!(ask("Le cours de Nina", note).is_some());
        assert!(ask("Le cours de Lola", note).is_none());
        assert!(ask("Le cours de Nina", "Lola apprend le violon le vendredi.").is_none());
        assert!(ask("Le cours de Nina", "Nina apprend la danse chaque vendredi.").is_none());
        assert!(
            super::super::check(
                TERMS,
                "Which day does Lena study chess?",
                "Le cours de Lena",
                "Lena apprend les échecs chaque lundi."
            )
            .is_some()
        );
    }

    #[test]
    fn questions_and_statements_can_vary_independently() {
        let examples = [
            (
                "Which day does Elena study guitar?",
                "Elena's guitar class",
                "Elena takes guitar lessons on Fridays.",
            ),
            (
                "¿Qué día toma Elena clases de guitarra?",
                "La clase de guitarra de Elena",
                "Elena toma clases de guitarra cada miércoles.",
            ),
            (
                "Quel jour Elena apprend la guitare ?",
                "Cours de guitare de Elena",
                "Elena suit des cours de guitare le jeudi.",
            ),
            (
                "An welchem Tag lernt Elena Gitarre?",
                "Gitarrenunterricht von Elena",
                "Elena lernt jeden Mittwoch Gitarre.",
            ),
            (
                "Em que dia Elena faz aulas de violão?",
                "Aula de violão de Elena",
                "Elena faz aulas de violão toda sexta-feira.",
            ),
            (
                "Elenaは何曜日にギターを習いますか？",
                "Elenaのギター",
                "Elenaは毎週水曜日にギターを習っています。",
            ),
            (
                "Elena星期几学吉他？",
                "Elena的吉他课",
                "Elena每周三学吉他。",
            ),
            (
                "Elena는 무슨 요일에 기타를 배워요?",
                "Elena의 기타 수업",
                "Elena는 매주 목요일에 기타를 배워요.",
            ),
            (
                "Hari apa Elena belajar gitar?",
                "Kelas gitar milik Elena",
                "Elena belajar gitar setiap hari Khamis.",
            ),
            (
                "Elenaเรียนกีตาร์วันไหน?",
                "บทเรียนกีตาร์ของElena",
                "Elenaเรียนกีตาร์ทุกวันพฤหัสบดี",
            ),
        ];
        cross_product(&examples, "Elena", "Carolina");
    }

    #[test]
    fn ensembles_have_their_own_predicate_and_calendar() {
        let examples = [
            (
                "Which day does Verona's choir rehearse?",
                "Verona's choir",
                "Verona's choir rehearses every Thursday.",
            ),
            (
                "¿Qué día ensaya el coro de Verona?",
                "El coro de Verona",
                "El coro de Verona ensaya los viernes.",
            ),
            (
                "Quel jour répète la chorale de Verona ?",
                "La chorale de Verona",
                "La chorale de Verona répète chaque dimanche.",
            ),
            (
                "An welchem Tag probt der Chor von Verona?",
                "Der Chor von Verona",
                "Der Chor von Verona probt am Samstag.",
            ),
            (
                "Em que dia ensaia o coro de Verona?",
                "O coro de Verona",
                "O coro de Verona ensaia toda terça-feira.",
            ),
            (
                "Veronaの合唱団は何曜日に練習しますか？",
                "Veronaの合唱団",
                "Veronaの合唱団は毎週月曜日に練習します。",
            ),
            (
                "Verona的合唱团星期几排练？",
                "Verona的合唱团",
                "Verona的合唱团每星期二排练。",
            ),
            (
                "Verona의 합창단은 무슨 요일에 연습해요?",
                "Verona의 합창단",
                "Verona의 합창단은 매주 월요일에 연습해요.",
            ),
            (
                "Hari apa koir milik Verona berlatih?",
                "Koir milik Verona",
                "Koir milik Verona berlatih setiap hari Isnin.",
            ),
            (
                "คณะนักร้องประสานเสียงของVeronaซ้อมวันไหน?",
                "คณะนักร้องประสานเสียงของVerona",
                "คณะนักร้องประสานเสียงของVeronaซ้อมทุกวันพุธ",
            ),
        ];
        cross_product(&examples, "Verona", "Roma");
    }

    fn cross_product(examples: &[(&str, &str, &str)], who: &str, different: &str) {
        for &(q, _, _) in examples {
            let normalized = normalize_question(q);
            let request = property(TERMS, &normalized).unwrap_or_else(|| panic!("{q}"));
            for &(_, title, statement) in examples {
                assert!(
                    matches!(locate(&request,title,statement),
                    Some(Claim::Direct{start:0,end,kind:"weekday",..}) if end==statement.len()),
                    "{q} / {title} / {statement}"
                );
                assert!(
                    matches!(locate(&request, "Diary", statement),
                        Some(Claim::Direct{start:0,end,kind:"weekday",name_match:None}) if end==statement.len()),
                    "{q} / Diary / {statement}"
                );
                for other in [
                    statement.replace(who, different),
                    format!("{statement}\nThat was cancelled."),
                ] {
                    assert!(
                        !matches!(locate(&request, title, &other), Some(Claim::Direct { .. })),
                        "{q} / {other}"
                    );
                    assert!(
                        !matches!(
                            locate(&request, "Diary", &other),
                            Some(Claim::Direct { .. })
                        ),
                        "{q} / Diary / {other}"
                    );
                }
            }
        }
    }

    #[test]
    fn recurring_journal_claims_cannot_infer_an_actor_from_other_clues() {
        let question = "What day does Elena take guitar lessons?";
        let fact = "Elena toma clases de guitarra cada miércoles.";
        let ask = |q, title, body| super::super::check(TERMS, q, title, body);
        let prefix = "🗓️ Notes.\n";
        let story = format!("{prefix}{fact}");
        assert_eq!(
            ask(question, "Diary", &story),
            Some((prefix.len(), story.len(), "weekday"))
        );
        for title in [
            "Elena's violin class",
            "Carla's guitar class",
            "Violin class",
        ] {
            assert!(ask(question, title, fact).is_none(), "{title}");
        }
        for body in [
            "Elena called. She takes guitar lessons on Wednesdays.",
            "Elena Garcia takes guitar lessons on Wednesdays.",
            "Elena teaches guitar lessons on Wednesdays.",
            "Elena takes guitar lessons on Wednesdays. Now the schedule has changed.",
            "Elena takes guitar lessons on Wednesdays. Elena studies guitar every Thursday.",
            "Elena takes violin lessons on Wednesdays.",
            "Elenaは水曜日にギターを習っていますか？",
        ] {
            assert!(ask(question, "Diary", body).is_none(), "{body}");
        }
        assert!(
            ask(
                "What day does she learn guitar?",
                "Diary",
                "She learns guitar on Fridays."
            )
            .is_none()
        );
    }
}
