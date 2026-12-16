//! Separate a retraction of the statement just read from a note explaining
//! why the previous version was wrong.

fn starts(text: &str, prefixes: &str) -> bool {
    prefixes.split('|').any(|s| text.starts_with(s))
}

pub(in crate::search) fn withdrawal(statement: &str) -> bool {
    if starts(
        statement,
        "correction:|corrección:|rectification:|korrektur:|correção:|pembetulan:|แก้ไข|更正|訂正|修正|정정",
    ) || starts(
        statement,
        "cancelled|canceled|rescheduled|postponed|annulé|cancelad|abgesagt|dibatalkan|ยกเลิก|取消|改期|已取消|已改期|延期|中止|취소|연기되",
    ) {
        return true;
    }
    if starts(
        statement,
        "this |that |it |that's |that’s |it's |it’s |esto |eso |esa |esta |c'est |c’est |c'était |c’était |cela |ça |das |es |isso |isto |itu |ini ",
    ) {
        let markers = "wrong incorrect mistake error false mistaken unconfirmed unverified cancelled canceled postponed rescheduled
            falso falsa incorrecto incorrecta equivocado equivocada cancelado cancelada aplazado aplazada
            faux fausse incorrecte erreur annulé annulée reporté reportée
            falsch fehler abgesagt verschoben errado errada erro salah silap dibatalkan";
        return statement
            .split(|c: char| !c.is_alphabetic())
            .any(|word| markers.split_ascii_whitespace().any(|s| word == s))
            || [
                "not true",
                "no longer true",
                "no es cierto",
                "no es verdad",
                "stimmt nicht",
                "não é verdade",
                "tidak benar",
            ]
            .iter()
            .any(|s| statement.contains(s));
    }
    [
        ("这|這|那|此", "错误|錯誤|有误|有誤|错了|錯了|取消|改期|不对|不對|不正确|不正確|不实|不實|未经确认|未經確認"),
        ("それ|これ|その|この", "間違|誤り|違います|取り消|中止|変更|延期"),
        ("그건|그것|이건|이것|그 |이 ", "틀렸|잘못|취소|변경|연기되"),
        ("นี่|นั่น|ข้อมูลนี้|เรื่องนี้", "ผิด|ไม่จริง|ไม่ถูกต้อง|ยกเลิก"),
    ]
    .iter()
    .any(|(prefix, marks)| {
        starts(statement, prefix) && marks.split('|').any(|s| statement.contains(s))
    })
}

pub(in crate::search) fn qualified(statement: &str) -> bool {
    crate::search::evidence::uncertain(statement)
        || statement.contains([';', '；'])
        || [
            " if ",
            " unless ",
            " si ",
            " wenn ",
            " se for ",
            " but ",
            " however ",
            " actually ",
            " or ",
            " o ",
            " ou ",
            " oder ",
            " unconfirmed",
            " unverified",
            " unclear",
            " incorrect",
            " mistaken",
            " wrong",
            " error",
            " i think",
            " i guess",
            " i believe",
            " allegedly",
            " apparently",
            " supposedly",
            " probably",
            " creo",
            " je crois",
            " je pense",
            " pero ",
            " mais ",
            " aber ",
            " mas ",
            " mungkin ",
            " jika ",
            " kalau ",
            " tidak ",
            " bukan ",
            " belum ",
            " atau ",
            "ไม่",
            "อาจจะ",
            "ถ้า",
            "ยกเลิก",
            "หรือ",
            "未定",
            "可能",
            "也许",
            "也許",
            "取消",
            "錯誤",
            "错误",
            "有误",
            "有誤",
            "如果",
            "但是",
            "或者",
            "尚未",
            "尚不",
            "也可能",
            "不确定",
            "不確定",
            "没确认",
            "還沒確認",
            "尚未確認",
            "并未",
            "并非",
            "的话",
            "じゃない",
            "ではない",
            "ではありません",
            "でしょうか",
            "と思う",
            "と思い",
            "かもしれ",
            "予定変更",
            "미정",
            "아마",
            "취소",
        ]
        .iter()
        .any(|s| statement.contains(s))
}
