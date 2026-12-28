//! Complete opening intervals. Keep spoken hours in the source language.
//! Recognition never fills in a missing meridiem or rewrites a local clock.
use super::phrasing::{prefix, suffix};
use crate::search::attribute::clock_token;

const CLOCKS: &[(&str, &str, &str)] = &[
    (" is open from | opens from ", " to | until ", ""),
    (" abre de | está abierto de | está abierta de ", " a ", ""),
    (" est ouvert de | est ouverte de | ouvre de ", " à ", ""),
    (" ist von | hat von ", " bis ", " geöffnet"),
    (" abre das | funciona das ", " às ", ""),
    (
        " dibuka dari pukul | buka dari pukul ",
        " hingga pukul | sampai pukul ",
        "",
    ),
    ("は", "から", "まで営業しています|まで開いています|まで営業"),
    ("从|從", "到|至", "营业|營業|开放|開放"),
    (
        "은 |는 ",
        "부터 |부터",
        "까지 영업합니다|까지 문을 엽니다|까지 영업한다",
    ),
    ("เปิดตั้งแต่|เปิดเวลา", "จนถึง|ถึง", ""),
];

const NUMBERS: [&str; 12] = [
    "one|una|un|une|eins|ein|uma|satu|一|한|หนึ่ง",
    "two|dos|deux|zwei|duas|dua|二|两|兩|두|สอง",
    "three|tres|trois|drei|três|tiga|三|세|สาม",
    "four|cuatro|quatre|vier|quatro|empat|四|네|สี่",
    "five|cinco|cinq|fünf|lima|五|다섯|ห้า",
    "six|seis|sechs|enam|六|여섯|หก",
    "seven|siete|sept|sieben|sete|tujuh|七|일곱|เจ็ด",
    "eight|ocho|huit|acht|oito|lapan|八|여덟|แปด",
    "nine|nueve|neuf|neun|nove|sembilan|九|아홉|เก้า",
    "ten|diez|dix|zehn|dez|sepuluh|十|열|สิบ",
    "eleven|once|onze|elf|sebelas|十一|열한|สิบเอ็ด",
    "twelve|doce|douze|zwölf|doze|dua belas|十二|열두|สิบสอง",
];

fn hour(s: &str) -> Option<usize> {
    if (1..=2).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()) {
        return s.parse().ok();
    }
    small_number(s)
}

pub(in crate::search) fn small_number(s: &str) -> Option<usize> {
    NUMBERS
        .iter()
        .position(|words| words.split('|').any(|word| s == word))
        .map(|i| i + 1)
}

fn thai(s: &str) -> bool {
    if matches!(s, "เที่ยง" | "เที่ยงวัน" | "เที่ยงคืน" | "บ่ายโมง" | "ทุ่มหนึ่ง")
    {
        return true;
    }
    let s = s.strip_suffix("ครึ่ง").unwrap_or(s);
    [
        ("ตี", "", 1..=5),
        ("", "โมงเช้า", 1..=11),
        ("บ่าย", "โมง", 1..=5),
        ("", "โมงเย็น", 4..=6),
        ("", "ทุ่ม", 1..=5),
        ("", "นาฬิกา", 0..=23),
    ]
    .into_iter()
    .any(|(head, tail, range)| {
        s.strip_prefix(head)
            .and_then(|v| v.strip_suffix(tail))
            .and_then(hour)
            .is_some_and(|n| range.contains(&n))
    })
}

pub(super) fn time(value: &str) -> bool {
    let value = value.trim();
    if clock_token(value) || thai(value) {
        return true;
    }
    let head = prefix(value, "午前|午後|上午|下午|早上|傍晚|晚上|凌晨|오전 |오후 ");
    let s = head.unwrap_or(value);
    let tail = suffix(
        s,
        concat!(
            " am| pm| in the morning| in the afternoon| in the evening| at night|",
            " de la mañana| de la tarde| de la noche| du matin| de l'après-midi| du soir|",
            " morgens| nachmittags| abends| da manhã| da tarde| da noite| pagi| petang| malam"
        ),
    );
    if head.is_some() && tail.is_some() {
        return false;
    }
    let half_day = head.is_some() || tail.is_some();
    let s = tail.unwrap_or(s);
    let before = prefix(
        s,
        "half past |quarter past |quarter to |a quarter past |a quarter to |halb |viertel nach |viertel vor |setengah ",
    );
    let after = suffix(
        s,
        " y media| y cuarto| menos cuarto| et demie| et quart| moins le quart| e meia| e quinze| setengah| suku| 반|半",
    );
    if before.is_some() && after.is_some() {
        return false;
    }
    let core = before.or(after).unwrap_or(s);
    let value = suffix(
        core,
        " o'clock| o’clock| uhr| heure| heures| horas| hora|時|点|點|시",
    )
    .unwrap_or(core)
    .trim_end();
    if let Some((number, _)) = value.split_once(':') {
        return before.is_none()
            && after.is_none()
            && clock_token(value)
            && value.ends_with(|c: char| c.is_ascii_digit())
            && (!half_day || hour(number).is_some_and(|n| (1..=12).contains(&n)));
    }
    hour(value).is_some_and(|n| {
        if half_day || before.is_some() {
            (1..=12).contains(&n)
        } else {
            n <= 23
        }
    })
}

pub(super) fn stated(rest: &str) -> bool {
    CLOCKS.iter().any(|(lead, joins, tail)| {
        let Some(times) = prefix(rest, lead).and_then(|s| suffix(s, tail)) else {
            return false;
        };
        joins.split('|').any(|join| {
            times.split_once(join).is_some_and(|(opens, closes)| {
                opens.trim() != closes.trim() && time(opens) && time(closes)
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::{stated, time};

    #[test]
    fn a_day_period_requires_a_real_twelve_hour_clock() {
        for value in [
            "11:15 am",
            "half past seven",
            "a quarter to ten at night",
            "ocho y media de la noche",
            "trois heures et quart",
            "halb sieben",
            "onze e meia da manhã",
            "午後三時半",
            "上午九点半",
            "오전 열 시 반",
            "enam setengah petang",
            "เก้าโมงเช้าครึ่ง",
        ] {
            assert!(time(value), "{value}");
        }
        for bad in [
            "11:75 am",
            "00:15 pm",
            "23:00 am",
            "half past 17",
            "half past 9:30",
            "half past seven y media",
            "12:30am pm",
            "24:00",
            "午後八時 pm",
            "午後零時半",
            "8 in the morning if possible",
            "seven days",
            "early afternoon",
        ] {
            assert!(!time(bad), "{bad}");
        }
    }

    #[test]
    fn intervals_need_two_complete_clock_values() {
        for range in [
            " is open from seven am to two pm",
            " abre de siete de la mañana a dos de la tarde",
            " est ouvert de neuf heures à dix heures",
            " hat von 07:00 bis 14:00 geöffnet",
            " abre das oito às dez",
            "は午前七時から午後二時まで営業しています",
            "从上午八点到下午五点营业",
            "는 오전 여덟 시부터 오후 세 시까지 영업합니다",
            " dibuka dari pukul tujuh pagi hingga pukul tiga petang",
            "เปิดตั้งแต่เก้าโมงเช้าจนถึงสี่โมงเย็น",
        ] {
            assert!(stated(range), "{range}");
        }
        for bad in [
            " is open from 09:80 to 11:00",
            " is open from nine to maybe ten",
            " is open from eight to eight",
            " is open from April to June",
            " is open from seven to fourteen people",
            " abre de 11:00 a 12:00 o 13:00",
            "从三月到十月营业",
            "は午前二時から午後14時まで営業しています",
            "เปิดตั้งแต่แปดโมงเช้า",
            "เปิดตั้งแต่ตีสิบถึงห้องสมุด",
            "เปิดตั้งแต่เก้าโมงเช้าจนถึงบ่ายแปดโมง",
        ] {
            assert!(!stated(bad), "{bad}");
        }
    }
}
