//! Common menu terms in market accounts. Never expand a person's name.
use super::prefix;
use crate::search::claims::vocabulary;

pub(super) fn product(word: &str) -> Option<&'static str> {
    vocabulary::lookup(match word {
        "ส้มตำ" | "ส้มตำมะละกอ" => "green papaya salad",
        "สลัดผลไม้" => "fruit salad",
        "สลัดมันฝรั่ง" => "potato salad",
        "สลัดทูน่า" => "tuna salad",
        "สลัดไก่" => "chicken salad",
        "ไอติม" => "ice cream",
        "ไอศกรีมชาเขียว" => "green tea ice cream",
        "หมูสามชั้น" => "pork belly",
        "น้ำปลา" => "fish sauce",
        _ => return None,
    })
}

// A condition on the hours is disqualifying. An independent recipe note
// must consume the entire last two clauses and end in a known ingredient.
pub(super) fn without_order_note<'a>(body: &'a str, seller: &str) -> Option<&'a str> {
    let (rest, preparation) = body.trim_end().rsplit_once(char::is_whitespace)?;
    let (before, condition) = rest.trim_end().rsplit_once(char::is_whitespace)?;
    let customer = prefix(condition, "ถ้า|หาก")?;
    let request = prefix(customer, "ลูกค้า|คนซื้อ|ผู้ซื้อ")?;
    if !matches!(request, "ไม่ขอ" | "ไม่สั่ง" | "ไม่ได้ขอ" | "ไม่ได้สั่ง")
    {
        return None;
    }
    let action = preparation.strip_prefix(seller).or_else(|| {
        ["ป้า", "ลุง", "ยาย", "ย่า", "ตา", "ปู่"]
            .into_iter()
            .filter(|title| seller.starts_with(title))
            .find_map(|title| preparation.strip_prefix(title))
    })?;
    let ingredient = prefix(action, "จะไม่ใส่|ไม่ใส่|จะไม่เติม|ไม่เติม")?;
    matches!(
        ingredient,
        "พริก"
            | "น้ำตาล"
            | "เกลือ"
            | "น้ำปลา"
            | "ปลาร้า"
            | "กุ้งแห้ง"
            | "ถั่วลิสง"
            | "กระเทียม"
            | "ผงชูรส"
    )
    .then_some(before)
}
