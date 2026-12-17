//! The same participant, role, audience and activity must hold at one
//! explicit place. Neither the title nor an adjacent sentence supplies it.
use super::{
    Claim, Field, SENTENCE_END, TERMS,
    account::{self, Statement},
    calendar,
    phrasing::{prefix, suffix, without_article},
    qualified, schedule, term_row,
};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Teach,
    Learn,
    Practice,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Audience {
    Children,
    Adults,
    Students,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Skill {
    Make,
    Play,
    Grow,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Activity {
    role: Role,
    audience: Option<Audience>,
    skill: Option<Skill>,
}

// Inflections are local to a word order. A role has the same meaning
// whether the verb precedes the activity or follows it.
const VERBS: &[(Role, &str, &str, &str)] = &[
    (
        Role::Teach,
        " teach | teaches | enseña | enseigne | unterrichtet | ensina | mengajar ",
        "教授|教|สอน",
        "を教えていますか|を教えますか|を教えています|を教えます|を教える|을 가르쳐|를 가르쳐|을 가르쳐요|를 가르쳐요|을 가르친다|를 가르친다",
    ),
    (
        Role::Learn,
        " learn | study | learns | studies | aprende | estudia | apprend | étudie | lernt | studiert | estuda | belajar ",
        "学习|學習|学|學|เรียน",
        "を習っていますか|を学んでいますか|を学びますか|を習っています|を学んでいます|を学びます|を学ぶ|을 배워|를 배워|을 배워요|를 배워요|을 배운다|를 배운다",
    ),
    (
        Role::Practice,
        " practice | practise | practices | practises | practica | pratique | übt | pratica | berlatih ",
        "练习|練習|ฝึก",
        "を練習しますか|を練習します|を練習している|을 연습해|를 연습해|을 연습한다|를 연습한다",
    ),
];

const AUDIENCES: &[(Audience, &str)] = &[
    (
        Audience::Children,
        "children |kids |a los niños |aux enfants |kindern |crianças |kanak-kanak |子供たちに|子どもに|子供に|孩子们|孩子們|小朋友|孩子|儿童|兒童|아이들에게 |어린이에게 |เด็ก ๆ|เด็กๆ|เด็ก",
    ),
    (
        Audience::Adults,
        "adults |a los adultos |aux adultes |erwachsenen |adultos |orang dewasa |大人に|成年人|成人|어른들에게 |성인에게 |ผู้ใหญ่",
    ),
    (
        Audience::Students,
        "students |a los alumnos |aux élèves |schülern |alunos |pelajar |生徒に|学生に|学生|學生|학생들에게 |นักเรียน",
    ),
];

const SKILLS: &[(Skill, &str, &str)] = &[
    (
        Skill::Make,
        "how to make |to make |make |a hacer |à fabriquer |a fazer |membuat |制作|製作|做|ทำ",
        " making|-making|を作ること|作り| 만들기",
    ),
    (
        Skill::Play,
        "how to play |to play |play |a tocar |à jouer de |a tocar |bermain |弹|彈|เล่น",
        " playing|を弾くこと| 연주하기| 치기",
    ),
    (
        Skill::Grow,
        "how to grow |to grow |grow |a cultivar |à cultiver |menanam |种植|種植|ปลูก",
        " growing|を育てること| 키우기",
    ),
];

fn activity(role: Role, object: &str) -> Option<(&str, Activity)> {
    let audience = AUDIENCES
        .iter()
        .find_map(|&(group, forms)| prefix(object, forms).map(|s| (group, s)));
    if audience.is_some() && role != Role::Teach {
        return None;
    }
    let mut noun = audience.map_or(object, |(_, s)| s);
    let skill = SKILLS.iter().find_map(|&(kind, before, after)| {
        prefix(noun, before)
            .or_else(|| suffix(noun, after))
            .map(|s| (kind, s))
    });
    if let Some((_, s)) = skill {
        noun = s;
    }
    noun = without_article(noun.strip_prefix("the ").unwrap_or(noun));
    term_row(TERMS, noun).or_else(|| super::vocabulary::lookup(noun))?;
    Some((
        noun,
        Activity {
            role,
            audience: audience.map(|a| a.0),
            skill: skill.map(|a| a.0),
        },
    ))
}

fn between<'a>(s: &'a str, forms: &str) -> Option<(&'a str, &'a str)> {
    forms
        .split('|')
        .filter_map(|v| s.split_once(v))
        .min_by_key(|(a, _)| a.len())
}

fn verb_last(s: &str) -> Option<(&str, Activity)> {
    VERBS
        .iter()
        .find_map(|&(verb, _, _, forms)| activity(verb, suffix(s, forms)?))
}

fn verb_first(s: &str) -> Option<(&str, Activity)> {
    VERBS.iter().find_map(|&(verb, spaced, compact, _)| {
        activity(verb, prefix(s, spaced).or_else(|| prefix(s, compact))?)
    })
}

pub(super) fn question(q: &str) -> Option<(&str, &str, Activity)> {
    let pack = |actor, (noun, activity)| Some((actor, noun, activity));
    if let Some((actor, rest)) = between(q, "在哪里|在哪裡|在哪儿|在哪兒|在哪裏") {
        return pack(actor, verb_first(rest)?);
    }
    if let Some((actor, rest)) = between(
        q,
        "はどこで|がどこで|는 어디서 |은 어디서 |는 어디에서 |은 어디에서 ",
    ) {
        return pack(actor, verb_last(rest)?);
    }
    if let Some(s) = q.strip_suffix("ที่ไหน") {
        for &(verb, _, forms, _) in VERBS {
            if let Some((name, rest)) = between(s, forms) {
                return pack(name, activity(verb, rest)?);
            }
        }
    }
    let text = prefix(
        q,
        "where does |dónde |où est-ce que |où |wo |onde |di mana ",
    )?;
    for &(verb, forms, _, _) in VERBS {
        for form in forms.split('|') {
            if let Some((name, rest)) = text.split_once(form) {
                return pack(name, activity(verb, rest)?);
            }
            if let Some(rest) = text.strip_prefix(form.trim_start()) {
                let (name, object) = rest.split_once(' ')?;
                return pack(name, activity(verb, object)?);
            }
        }
    }
    None
}

fn site(text: &str) -> bool {
    let text = without_article(text);
    if !schedule::location(text)
        || text.contains(['或', '和', '与', '與', '、', '在', '说', '說', '的', 'で'])
        || text.contains("กับ")
    {
        return false;
    }
    const FACILITIES: &str = "school|university|library|classroom|office|club|community center|playground|park|garden|home|kitchen|café|bookstore|museum|market|shop|restaurant|hotel|hospital|community garden";
    // Activity venues only. These words indicate the type of a place,
    // without asserting that different facilities are equivalent.
    const VENUES: &[&str] = &[
        "gym|gymnasium|sports hall|sports center|sports centre|court|field|pool|studio|theater|theatre|arena",
        "gimnasio|polideportivo|cancha|campo|piscina|estudio|teatro|estadio",
        "gymnase|salle de sport|centre sportif|terrain|piscine|studio|théâtre|stade",
        "turnhalle|sporthalle|sportzentrum|sportplatz|schwimmbad|atelier|theater|stadion",
        "ginásio|academia|centro esportivo|quadra|campo|piscina|estúdio|teatro|estádio",
        "体育館|スポーツセンター|競技場|グラウンド|プール|スタジオ|劇場|道場",
        "体育馆|體育館|运动中心|運動中心|球场|球場|操场|操場|游泳池|工作室|剧院|劇院",
        "체육관|스포츠센터|운동장|수영장|스튜디오|극장|경기장|도장",
        "gimnasium|dewan|pusat sukan|gelanggang|padang|kolam renang|studio|teater|stadium",
        "โรงยิม|ศูนย์กีฬา|สนาม|สระว่ายน้ำ|สตูดิโอ|โรงละคร|สนามกีฬา",
    ];
    TERMS
        .lines()
        .filter(|row| {
            row.split(['\t', '|'])
                .next()
                .is_some_and(|k| FACILITIES.split('|').any(|label| label == k))
        })
        .chain(VENUES.iter().copied())
        .flat_map(|row| row.split(['\t', '|']))
        .any(|noun| {
            let compact = noun.starts_with(crate::lexical::spaceless);
            text.strip_suffix(noun).is_some_and(|lead| {
                lead.is_empty() || compact && lead.chars().count() <= 4 || lead.ends_with(' ')
            }) || text
                .strip_prefix(noun)
                .is_some_and(|tail| tail.starts_with(' '))
        })
}

fn statement(rest: &str) -> Option<(&str, Activity)> {
    if let Some(tail) = prefix(rest, "は|が|는 |은 ") {
        let (place, object) = between(tail, "で|에서 ")?;
        return site(place).then(|| verb_last(object)).flatten();
    }
    if let Some((time, tail)) = rest.split_once('在') {
        if !time.is_empty() && !calendar::frequency(time) && !calendar::recurrence(time) {
            return None;
        }
        // A character of the location may also spell a verb. Require
        // exactly one split that parses the whole place and activity.
        let mut result = None;
        for (at, _) in tail.char_indices().skip(1) {
            if let Some(value) = verb_first(&tail[at..])
                && site(&tail[..at])
            {
                if result.is_some() {
                    return None;
                }
                result = Some(value);
            }
        }
        return result;
    }
    let (lesson, place) = between(rest, " at | in | en | à | au | im | em | na | no | di |ที่")?;
    site(place).then(|| verb_first(lesson)).flatten()
}

pub(super) fn locate(body: &str, owner: &str, entry: &str, wanted: Activity) -> Claim {
    account::inspect(
        body,
        |s| s.split_inclusive(SENTENCE_END),
        |text| {
            let Some(rest) = text.strip_prefix(owner) else {
                return Statement::Other;
            };
            if qualified(text) {
                return Statement::Disputed;
            }
            if let Some((topic, activity)) = statement(rest)
                && activity == wanted
                && entry.split(['\t', '|']).any(|term| term == topic)
            {
                return Statement::Direct(Field::ActivityPlace(wanted).label());
            }
            Statement::Other
        },
    )
}
