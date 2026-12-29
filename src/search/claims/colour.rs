//! A colour belongs to the named person's object only when the whole
//! possessive phrase is the subject of the colour statement.
use super::{
    Claim, Owner, SENTENCE_END, Subject, TERMS,
    account::{self, Statement},
    canonical, narrative,
    phrasing::{detail, heading, prefix, suffix},
    qualified, term_row, vocabulary,
};

pub(super) struct Request<'a> {
    owner: Owner<&'a str>,
    item: &'static str,
    past: bool,
}

fn property(q: &str, past: bool) -> Option<&str> {
    let (before, after) = if past {
        (
            "what colour was |what color was |de qué color era |de quelle couleur était |quelle couleur avait |welche farbe hatte |de que cor era |qual era a cor de ",
            "は何色でしたか|は何色だった|以前是什么颜色|以前是什麼顏色|은 무슨 색이었어|는 무슨 색이었어|은 무슨 색이었나요|는 무슨 색이었나요",
        )
    } else {
        (
            "what colour is |what color is |de qué color es |de quelle couleur est |quelle est la couleur de |quelle couleur a |welche farbe hat |de que cor é |qual é a cor de |apa warna ",
            "は何色ですか|は何色|是什么颜色的|是什麼顏色的|是什么颜色|是什麼顏色|은 무슨 색이야|는 무슨 색이야|은 무슨 색인가요|는 무슨 색인가요|은 무슨 색이에요|는 무슨 색이에요",
        )
    };
    prefix(q, before).or_else(|| suffix(q, after))
}

pub(super) fn request(q: &str) -> Option<Request<'_>> {
    let request = clause(q)?;
    let Owner::Named(name) = request.owner else {
        return None;
    };
    Subject::new(name)?;
    Some(request)
}

pub(super) fn clause(q: &str) -> Option<Request<'_>> {
    let q = q
        .trim_start_matches('¿')
        .trim_end_matches(['?', '？'])
        .trim_end();
    let (subject, past) = [true, false]
        .into_iter()
        .find_map(|past| Some((property(q, past)?, past)))?;
    let (owner, noun) = heading(subject)?;
    if let Owner::Named(name) = owner {
        Subject::possessive(name)?;
        if name.split_whitespace().any(|w| {
            !account::explicit_actor(w)
                || matches!(
                    w,
                    "my" | "your"
                        | "i"
                        | "me"
                        | "his"
                        | "and"
                        | "or"
                        | "y"
                        | "et"
                        | "und"
                        | "e"
                        | "dan"
                        | "yo"
                        | "moi"
                        | "ich"
                        | "mir"
                        | "eu"
                        | "saya"
                        | "우리"
                        | "我们"
                        | "我們"
                )
        }) {
            return None;
        }
    }
    let item = term_row(TERMS, noun).or_else(|| vocabulary::lookup(noun))?;
    // The shared vocabulary also contains people and activities. Match a
    // concrete concept once, independently of the wording on either side.
    const OBJECTS: &str = concat!(
        "kitchen|bedroom|bathroom|garden|balcony|refrigerator|washing machine|sofa|chair|table|",
        "dog|cat|rabbit|hamster|horse|parrot|turtle|textbook|library|classroom|office|shop|",
        "car|bicycle|motorcycle|bus|train|subway|taxi|airplane|guitar|piano|violin|painting|",
        "bonsai|kite|stall|book|home|apartment|bakery|passport|suitcase|calendar|umbrella|",
        "wallet|backpack|mobile phone|computer|headphones|camera|house key|eyeglasses|",
        "bag|boot|shoe|hat|scarf|sweater|coat|jacket|dress|shirt|blouse|skirt|helmet|cap|",
        "gloves|handbag|socks|blanket|mug|plate|bowl|bottle|pot|lamp|watch|pen"
    );
    if !item
        .split(['\t', '|'])
        .any(|label| OBJECTS.split('|').any(|object| label == object))
    {
        return None;
    }
    Some(Request { owner, item, past })
}

const COLOURS: &str = "
    black white red blue green yellow pink brown grey gray purple orange violet gold silver
    navy maroon cream beige ivory teal indigo amber turquoise lavender crimson coral
    negro negra blanco blanca rojo roja azul verde amarillo amarilla rosa rosado rosada marrón
    gris morado morada naranja violeta dorado dorada plateado plateada
    noir noire blanc blanche rouge bleu bleue vert verte jaune brun brune grise violet violette
    mauve argenté argentée doré dorée
    schwarz weiß weiss rot blau grün gelb braun grau lila violett silber gold
    preto preta branco branca vermelho vermelha amarelo amarela marrom castanho castanha cinza
    roxo roxa laranja dourado dourada prateado prateada
    hitam putih merah biru hijau kuning coklat kelabu ungu jingga oren emas perak
    빨간색 빨강 붉은색 파란색 파랑 노란색 노랑 초록색 녹색 검은색 검정색 검정 흰색 하얀색
    보라색 자주색 주황색 분홍색 핑크색 갈색 회색 남색 하늘색 은색 금색
";
const EAST_ASIAN: &str = "
    赤 赤色 赤い 青 青色 青い 緑 緑色 黄色 黄色い 黒 黒色 黒い 白 白色 白い 茶色 灰色
    紫 紫色 桃色 ピンク オレンジ オレンジ色 水色 紺色 金色 銀色
    红 红色 紅 紅色 蓝 蓝色 藍 藍色 绿 绿色 綠 綠色 黄 黃 黃色 黑 黑色 棕色 灰 灰色
    橙色 粉色 粉红色 粉紅色 银色
";

fn shade(value: &str) -> bool {
    value == "merah jambu"
        || COLOURS
            .split_whitespace()
            .chain(EAST_ASIAN.split_whitespace())
            .any(|s| value == s)
}

fn korean(value: &str, past: bool) -> Option<&str> {
    let endings = if past {
        "이었다|였다|이었어요|였어요|이었습니다|였습니다"
    } else {
        "이다|입니다|이야|이에요|예요"
    };
    suffix(value, endings)
}

/// A colour word is only a clue. Never use this loose test as a citation.
pub(in crate::search) fn has_colour(text: &str) -> bool {
    text.split(|c: char| !c.is_alphabetic()).any(|w| {
        !w.is_empty()
            && (shade(w)
                || korean(w, false)
                    .or_else(|| korean(w, true))
                    .or_else(|| suffix(w, "으로|로|을|를|은|는|이|가"))
                    .is_some_and(shade))
    }) || EAST_ASIAN.split_whitespace().any(|w| {
        text.match_indices(w).any(|(at, _)| {
            w.chars().count() > 1
                || text[..at].ends_with(['は', '是'])
                    && text[at + w.len()..].starts_with(['で', 'だ', '的', '。'])
        })
    })
}

fn value(tail: &str, past: bool) -> Option<&str> {
    let copula = if past {
        " was | era | était | war "
    } else {
        " is | es | est | ist | é | berwarna "
    };
    if let Some(s) = prefix(tail, copula) {
        return Some(s);
    }
    if let Some(s) = prefix(tail, "은 |는 ") {
        return korean(s, past);
    }
    if let Some(s) = tail.strip_prefix('は') {
        return suffix(
            s,
            if past {
                "でした|だった"
            } else {
                "です|だ"
            },
        );
    }
    let s = tail.strip_prefix(if past { "以前是" } else { "是" })?;
    Some(s.strip_suffix('的').unwrap_or(s))
}

impl Request<'_> {
    pub(super) fn writers_item(&self) -> Option<&'static str> {
        matches!(self.owner, Owner::Writer).then_some(self.item)
    }

    pub(super) fn locate(&self, body: &str) -> Option<Claim> {
        let story = canonical(narrative(body).1);
        if matches!(self.owner, Owner::Named(name) if !story.contains(name))
            || self.writers_item().is_some()
                && !self
                    .item
                    .split(['\t', '|'])
                    .any(|item| story.contains(item))
        {
            return None;
        }
        let result = account::inspect(
            body,
            |s| s.split_inclusive(SENTENCE_END),
            |text| {
                let Some(tail) = detail(text, self.owner, self.item) else {
                    return Statement::Other;
                };
                if qualified(text) {
                    return Statement::Disputed;
                }
                let Some(answer) = value(tail, self.past) else {
                    return if value(tail, !self.past).is_some() {
                        Statement::Disputed
                    } else {
                        Statement::Other
                    };
                };
                if !shade(answer) {
                    // An unknown shade is outside this grammar. Only a
                    // competing colour or a missing value is conclusive.
                    return if has_colour(answer) || answer.is_empty() {
                        Statement::Disputed
                    } else {
                        Statement::Other
                    };
                }
                Statement::Direct("colour")
            },
        );
        (!matches!(result, Claim::Review("missing_attribute"))).then_some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_needs_the_same_owner_and_object_across_languages() {
        let examples = [
            (
                "what colour is zoé's umbrella?",
                "Zoé’s umbrella is purple.",
            ),
            (
                "¿de qué color es el paraguas de zoé?",
                "El paraguas de Zoé es morado.",
            ),
            (
                "de quelle couleur est le parapluie de zoé ?",
                "Le parapluie de Zoé est violet.",
            ),
            (
                "welche farbe hat der regenschirm von zoé?",
                "Der Regenschirm von Zoé ist lila.",
            ),
            (
                "de que cor é o guarda-chuva de zoé?",
                "O guarda-chuva de Zoé é roxo.",
            ),
            (
                "apa warna payung milik zoé?",
                "Payung milik Zoé berwarna ungu.",
            ),
            ("zoéの傘は何色ですか？", "Zoéの傘は紫色です。"),
            ("zoé的雨伞是什么颜色？", "Zoé的雨傘是紫色的。"),
            ("zoé의 우산은 무슨 색이야?", "Zoé의 우산은 보라색이다."),
        ];
        for (q, _) in examples {
            let req = request(q).unwrap();
            for (_, fact) in examples {
                let text = format!("📓 Notes.  {fact}");
                let Some(Claim::Direct { start, end, .. }) = req.locate(&text) else {
                    panic!("{q} {fact}");
                };
                assert_eq!(&text[start..end], fact);
                assert!(has_colour(&canonical(fact)));
            }
        }
    }

    #[test]
    fn unrelated_colours_and_disputed_or_outdated_answers_do_not_supply_a_fact() {
        let q = request("what color is ivo's bike?").unwrap();
        for body in [
            "Ivo's bike was red.",
            "Ivo's bike is beside the red truck.",
            "Ivo's bike is red or purple.",
            "Ivo's bike is not red.",
            "Ivo's bike is red. That was incorrect.",
            "Ivo's bike is blue. Ivo's bike is black.",
            "Ivo's bike is red?",
            "Ivo's father's bike is red.",
            "Ivo's bike helmet is red.",
            "Ivo's camera is red. Ana's bike is red.",
            "## Details\nIvo's bike is red.",
        ] {
            assert!(
                !matches!(q.locate(body), Some(Claim::Direct { .. })),
                "{body}"
            );
        }
        let past = request("de quelle couleur était le vélo d'ivo ?").unwrap();
        assert!(matches!(
            past.locate("Ivo's bike was red."),
            Some(Claim::Direct { .. })
        ));
        assert!(request("what color is my bike?").is_none());
        assert!(request("what color is your bike?").is_none());
        assert!(request("what colour is ivo's job interview?").is_none());
        assert!(!has_colour("Fred ordered blueberries."));
        assert!(has_colour("밝은 초록색을 선택했다."));
        assert!(has_colour("하늘색으로 정했어."));
        assert!(!has_colour("검색을 시작했다."));
    }

    #[test]
    fn writer_possession_stays_separate_from_a_name() {
        for q in [
            "what color is my bike?",
            "私の自転車は何色ですか？",
            "quelle couleur a mon vélo ?",
        ] {
            let request = clause(q).unwrap();
            assert!(request.writers_item().is_some());
            for text in [
                "My bicycle is red.",
                "Mi bicicleta es roja.",
                "私の自転車は赤色です。",
            ] {
                assert!(
                    matches!(request.locate(text), Some(Claim::Direct { .. })),
                    "{text}"
                );
            }
            for text in [
                "My friend's bike is red.",
                "My bike helmet is red.",
                "Ena's bike is red.",
            ] {
                assert!(!matches!(request.locate(text), Some(Claim::Direct { .. })));
            }
        }
    }
}
